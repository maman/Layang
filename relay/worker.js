// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

import { encryptNotification, vapidHeaders } from '@block65/webcrypto-web-push';
import { base64url, createRemoteJWKSet, jwtVerify } from 'jose';

const google = createRemoteJWKSet(new URL('https://www.googleapis.com/oauth2/v3/certs'));
const utf8 = new TextEncoder();
const normalize = value => typeof value === 'string' ? value.trim().toLowerCase() : '';
const allowed = (email, env) => (env.ALLOWED_EMAILS ?? '').split(',').map(normalize).includes(email);

async function authenticate(request, audience) {
  const token = /^Bearer (\S+)$/i.exec(request.headers.get('Authorization'))?.[1];
  if (!token || !audience) return null;
  try {
    const { payload } = await jwtVerify(token, google, {
      algorithms: ['RS256'],
      issuer: ['https://accounts.google.com', 'accounts.google.com'],
      audience,
      requiredClaims: ['exp'],
    });
    return payload.email_verified === true && payload.aud === audience && normalize(payload.email);
  } catch {
    return null;
  }
}

function checkBytes(value, size) {
  if (typeof value !== 'string' || value.length !== Math.ceil(size * 4 / 3)) throw new Error();
  const bytes = base64url.decode(value);
  if (bytes.length !== size || base64url.encode(bytes) !== value) throw new Error();
  return bytes;
}

async function storage(env, email) {
  const lookup = checkBytes(env.LOOKUP_KEY, 32);
  const encryption = checkBytes(env.STORAGE_KEY, 32);
  if (env.LOOKUP_KEY === env.STORAGE_KEY) throw new Error('Independent storage keys required');
  const hmac = await crypto.subtle.importKey('raw', lookup, { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
  const tag = async value => base64url.encode(new Uint8Array(await crypto.subtle.sign('HMAC', hmac, utf8.encode(value))));
  const account = await tag(`account:${email}`);
  const key = await crypto.subtle.importKey('raw', encryption, 'AES-GCM', false, ['encrypt', 'decrypt']);
  return { account, key, tag };
}

function parameters(iv, account, regId, endpointTag, expiresAt) {
  const additionalData = utf8.encode(JSON.stringify([account, regId, endpointTag, expiresAt]));
  return { name: 'AES-GCM', iv, additionalData };
}

function checkEndpoint(endpoint, env) {
  if (typeof endpoint !== 'string' || utf8.encode(endpoint).length > 1000) throw new Error();
  const url = new URL(endpoint);
  const origins = (env.PUSH_ORIGINS ?? 'https://unifiedpush.kde.org').split(',').map(s => s.trim());
  if (url.protocol !== 'https:' || url.href.length > 1000 || url.username || url.password || endpoint.includes('#') ||
      !origins.includes(url.origin)) throw new Error();
  return url.href;
}

async function register(request, env, email) {
  let regId, endpoint, p256dh, auth, timing;
  const remove = request.method === 'DELETE';
  try {
    const data = await request.json();
    regId = data.reg_id;
    checkBytes(regId, 16);
    if (!remove) {
      timing = data.timing === true;
      endpoint = checkEndpoint(data.endpoint, env);
      auth = data.auth;
      checkBytes(auth, 16);
      p256dh = data.p256dh;
      const point = checkBytes(p256dh, 65);
      if (point[0] !== 4) return 400;
      await crypto.subtle.importKey('raw', point, { name: 'ECDH', namedCurve: 'P-256' }, false, []);
    }
  } catch {
    return 400;
  }
  const { account, key, tag } = await storage(env, email);
  if (remove) {
    await env.DB.prepare('DELETE FROM registrations WHERE account = ? AND reg_id = ?')
      .bind(account, regId).run();
  } else {
    // A fresh nonce changes the ciphertext on each renewal. Keep backoff for the same endpoint.
    const endpointTag = await tag(`endpoint:${account}:${regId}:${endpoint}`);
    const expiresAt = Date.now() + 14 * 86400000;
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const ciphertext = await crypto.subtle.encrypt(parameters(iv, account, regId, endpointTag, expiresAt),
      key, utf8.encode(JSON.stringify({ endpoint, p256dh, auth, timing })));
    const sealed = `${base64url.encode(iv)}.${base64url.encode(new Uint8Array(ciphertext))}`;
    await env.DB.prepare(`INSERT INTO registrations (account, reg_id, endpoint_tag, sealed, expires_at)
      VALUES (?, ?, ?, ?, ?) ON CONFLICT(account, reg_id) DO UPDATE SET
      endpoint_tag = excluded.endpoint_tag, sealed = excluded.sealed, expires_at = excluded.expires_at,
      retry_at = CASE WHEN endpoint_tag = excluded.endpoint_tag THEN retry_at ELSE 0 END`)
      .bind(account, regId, endpointTag, sealed, expiresAt).run();
  }
  return 204;
}

function retryAt(value) {
  const now = Date.now();
  const time = /^\d+$/.test(value) ? now + Number(value) * 1000 : Date.parse(value);
  return Number.isSafeInteger(time) ? time : now + 60000;
}

async function send(env, key, { account, reg_id, endpoint_tag, sealed, expires_at }, received, published) {
  const [nonce, ciphertext] = sealed.split('.');
  const params = parameters(checkBytes(nonce, 12), account, reg_id, endpoint_tag, expires_at);
  const clear = await crypto.subtle.decrypt(params, key, base64url.decode(ciphertext));
  const { endpoint, p256dh, auth, timing } = JSON.parse(new TextDecoder().decode(clear));
  const url = checkEndpoint(endpoint, env);
  const wake = { v: 1, r: [reg_id] };
  if (timing) wake.timing = { published, received, prepared: Date.now() };
  const plaintext = utf8.encode(JSON.stringify(wake));
  const subscription = { endpoint, keys: { p256dh, auth } };
  const { headers } = await vapidHeaders(subscription, {
    ...JSON.parse(env.VAPID_KEYS), subject: 'https://github.com/maman/Layang/issues',
  });
  const body = await encryptNotification(subscription, plaintext, { pad: false });
  const response = await fetch(url, {
    method: 'POST', redirect: 'manual', signal: AbortSignal.timeout(5000),
    headers: { ...headers, 'Content-Type': 'application/octet-stream', 'Content-Encoding': 'aes128gcm', TTL: '300' },
    body,
  });
  await response.body?.cancel();
  // An in-flight response for an old endpoint must not invalidate its replacement.
  const match = 'WHERE account = ? AND reg_id = ? AND endpoint_tag = ?';
  if (response.status === 404 || response.status === 410) {
    await env.DB.prepare(`DELETE FROM registrations ${match}`).bind(account, reg_id, endpoint_tag).run();
  } else if (response.status === 429) {
    const until = retryAt(response.headers.get('Retry-After'));
    await env.DB.prepare(`UPDATE registrations SET retry_at = max(retry_at, ?) ${match}`)
      .bind(until, account, reg_id, endpoint_tag).run();
  }
}

async function notice(request, env, received) {
  let email, published;
  try {
    const { message } = await request.json();
    if (typeof message.publishTime === 'string') published = Date.parse(message.publishTime);
    const encoded = message.data.replace(/\+/g, '-').replace(/\//g, '_');
    const data = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(base64url.decode(encoded)));
    email = normalize(data.emailAddress);
    if (!email || !['string', 'number'].includes(typeof data.historyId) || !/^\d+$/.test(data.historyId)) return 204;
  } catch {
    return 204;
  }
  if (!allowed(email, env)) return 204;
  const { account, key } = await storage(env, email);
  const now = Date.now();
  const { results } = await env.DB.prepare('SELECT * FROM registrations WHERE account = ? AND retry_at <= ? AND expires_at > ?')
    .bind(account, now, now).all();
  // Pub/Sub retries would duplicate successful deliveries to other devices.
  await Promise.allSettled(results.map(row => send(env, key, row, received, published)));
  return 204;
}

async function route(request, env) {
  const received = Date.now();
  const path = new URL(request.url).pathname;
  const pubsub = path === '/pubsub';
  if (!pubsub && path !== '/register') return 404;
  if (request.method !== 'POST' && (pubsub || request.method !== 'DELETE')) return 405;
  const email = await authenticate(request, pubsub ? env.PUBSUB_AUDIENCE : env.DESKTOP_CLIENT_ID);
  if (!email) return 401;
  if (pubsub) {
    if (email !== normalize(env.PUBSUB_SERVICE_ACCOUNT)) return 403;
    return notice(request, env, received);
  }
  if (!allowed(email, env)) return 403;
  return register(request, env, email);
}

export default {
  async scheduled(_event, env) {
    await env.DB.prepare('DELETE FROM registrations WHERE expires_at <= ?').bind(Date.now()).run();
  },

  async fetch(request, env) {
    try {
      return new Response(null, { status: await route(request, env) });
    } catch {
      return new Response(null, { status: 503 });
    }
  },
};

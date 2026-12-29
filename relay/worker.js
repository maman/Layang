import { encryptNotification } from '@block65/webcrypto-web-push';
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

function checkEndpoint(endpoint, env) {
  if (typeof endpoint !== 'string' || utf8.encode(endpoint).length > 1000) throw new Error();
  const url = new URL(endpoint);
  const origins = (env.PUSH_ORIGINS ?? 'https://unifiedpush.kde.org').split(',').map(s => s.trim());
  if (url.protocol !== 'https:' || url.href.length > 1000 || url.username || url.password || endpoint.includes('#') ||
      !origins.includes(url.origin)) throw new Error();
  return url.href;
}

async function register(request, env, email) {
  let regId, endpoint, p256dh, auth;
  const remove = request.method === 'DELETE';
  try {
    const data = await request.json();
    regId = data.reg_id;
    checkBytes(regId, 16);
    if (!remove) {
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
  if (remove) {
    await env.DB.prepare('DELETE FROM registrations WHERE email = ? AND reg_id = ?')
      .bind(email, regId).run();
  } else {
    await env.DB.prepare(`INSERT INTO registrations (email, reg_id, endpoint, p256dh, auth)
      VALUES (?, ?, ?, ?, ?) ON CONFLICT(email, reg_id) DO UPDATE SET
      endpoint = excluded.endpoint, p256dh = excluded.p256dh, auth = excluded.auth,
      retry_at = CASE WHEN endpoint = excluded.endpoint THEN retry_at ELSE 0 END`)
      .bind(email, regId, endpoint, p256dh, auth).run();
  }
  return 204;
}

function retryAt(value) {
  const now = Date.now();
  const time = /^\d+$/.test(value) ? now + Number(value) * 1000 : Date.parse(value);
  return Number.isSafeInteger(time) ? time : now + 60000;
}

async function send(env, { email, reg_id, endpoint, p256dh, auth }) {
  const url = checkEndpoint(endpoint, env);
  const plaintext = utf8.encode(JSON.stringify({ v: 1, r: [reg_id] }));
  const body = await encryptNotification({ endpoint, keys: { p256dh, auth } }, plaintext, { pad: false });
  const response = await fetch(url, {
    method: 'POST', redirect: 'manual', signal: AbortSignal.timeout(5000),
    headers: { 'Content-Type': 'application/octet-stream', 'Content-Encoding': 'aes128gcm', TTL: '300' },
    body,
  });
  await response.body?.cancel();
  // An in-flight response for an old endpoint must not invalidate its replacement.
  const match = 'WHERE email = ? AND reg_id = ? AND endpoint = ?';
  if (response.status === 404 || response.status === 410) {
    await env.DB.prepare(`DELETE FROM registrations ${match}`).bind(email, reg_id, endpoint).run();
  } else if (response.status === 429) {
    const until = retryAt(response.headers.get('Retry-After'));
    await env.DB.prepare(`UPDATE registrations SET retry_at = max(retry_at, ?) ${match}`)
      .bind(until, email, reg_id, endpoint).run();
  }
}

async function notice(request, env) {
  let email;
  try {
    const { message } = await request.json();
    const encoded = message.data.replace(/\+/g, '-').replace(/\//g, '_');
    const data = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(base64url.decode(encoded)));
    email = normalize(data.emailAddress);
    if (!email || !['string', 'number'].includes(typeof data.historyId) || !/^\d+$/.test(data.historyId)) return 400;
  } catch {
    return 400;
  }
  if (!allowed(email, env)) return 204;
  const { results } = await env.DB.prepare('SELECT * FROM registrations WHERE email = ? AND retry_at <= ?')
    .bind(email, Date.now()).all();
  // Pub/Sub retries would duplicate successful deliveries to other devices.
  await Promise.allSettled(results.map(row => send(env, row)));
  return 204;
}

async function route(request, env) {
  const path = new URL(request.url).pathname;
  const pubsub = path === '/pubsub';
  if (!pubsub && path !== '/register') return 404;
  if (request.method !== 'POST' && (pubsub || request.method !== 'DELETE')) return 405;
  const email = await authenticate(request, pubsub ? env.PUBSUB_AUDIENCE : env.DESKTOP_CLIENT_ID);
  if (!email) return 401;
  if (pubsub) {
    if (email !== normalize(env.PUBSUB_SERVICE_ACCOUNT)) return 403;
    return notice(request, env);
  }
  if (!allowed(email, env)) return 403;
  return register(request, env, email);
}

export default {
  async fetch(request, env) {
    try {
      return new Response(null, { status: await route(request, env) });
    } catch {
      return new Response(null, { status: 503 });
    }
  },
};

// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

import assert from 'node:assert/strict';
import { createDecipheriv, createECDH, hkdfSync, randomBytes } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import { test } from 'node:test';
import { exportJWK, generateKeyPair, jwtVerify, SignJWT } from 'jose';
import worker from './worker.js';

const { publicKey, privateKey } = await generateKeyPair('RS256');
const jwks = { keys: [{ ...await exportJWK(publicKey), kid: 'local' }] };
const alice = 'alice@example.org';
const bob = 'bob@example.org';
const desktop = 'desktop.apps.googleusercontent.com';
const audience = 'https://relay.example.org/pubsub';
const service = 'push@test.iam.gserviceaccount.com';
const origin = 'https://unifiedpush.kde.org';
const vapid = await generateKeyPair('ES256', { extractable: true });
const publicPoint = Buffer.from(await crypto.subtle.exportKey('raw', vapid.publicKey));
const { d } = await exportJWK(vapid.privateKey);
const receiver = createECDH('prime256v1');
const registration = {
  reg_id: randomBytes(16).toString('base64url'),
  endpoint: origin + '/a',
  auth: randomBytes(16).toString('base64url'),
  p256dh: receiver.generateKeys().toString('base64url'),
};

function sign(claims, key = privateKey) {
  return new SignJWT({
    iss: 'https://accounts.google.com', aud: desktop, email: alice, email_verified: true,
    exp: Math.floor(Date.now() / 1000) + 300, ...claims,
  }).setProtectedHeader({ alg: 'RS256', kid: 'local' }).sign(key);
}
const user = await sign({ email: alice.toUpperCase() });
const publisher = await sign({ email: service, aud: audience });

function setup(t, respond = () => new Response(null, { status: 201 })) {
  const db = new DatabaseSync(':memory:');
  t.after(() => db.close());
  db.exec(readFileSync(new URL('./schema.sql', import.meta.url), 'utf8'));
  const env = {
    VAPID_KEYS: JSON.stringify({
      publicKey: publicPoint.toString('base64url'), privateKey: d,
    }),
    LOOKUP_KEY: randomBytes(32).toString('base64url'),
    STORAGE_KEY: randomBytes(32).toString('base64url'),
    ALLOWED_EMAILS: `${alice}, ${bob}`, DESKTOP_CLIENT_ID: desktop,
    PUBSUB_AUDIENCE: audience, PUBSUB_SERVICE_ACCOUNT: service,
    DB: {
      prepare(sql) {
        const stmt = db.prepare(sql);
        return { bind: (...args) => ({
          run: () => stmt.run(...args), all: () => ({ results: stmt.all(...args) }),
        }) };
      },
    },
  };
  const pushes = [];
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    if (url === 'https://www.googleapis.com/oauth2/v3/certs') return Response.json(jwks);
    pushes.push({ url, ...init });
    return respond(url);
  });
  async function call(path, token, body, method = 'POST') {
    const request = new Request('https://relay.example.org/' + path, {
      method, headers: { Authorization: `Bearer ${token}` }, body: JSON.stringify(body),
    });
    return (await worker.fetch(request, env)).status;
  }
  function notify(emailAddress = alice, token = publisher) {
    const data = Buffer.from(JSON.stringify({ emailAddress, historyId: '12345' })).toString('base64');
    return call('pubsub', token, { message: { data } });
  }
  return { env, db, pushes, call, notify };
}

// Independent RFC 8291 receiver using Node's crypto primitives, not the sender library.
function decrypt(bytes) {
  const body = Buffer.from(bytes);
  const salt = body.subarray(0, 16);
  assert.equal(body.readUInt32BE(16), 4096);
  assert.equal(body[20], 65);
  const sender = body.subarray(21, 86);
  const info = Buffer.concat([Buffer.from('WebPush: info\0'), receiver.getPublicKey(), sender]);
  const auth = Buffer.from(registration.auth, 'base64url');
  const ikm = hkdfSync('sha256', receiver.computeSecret(sender), auth, info, 32);
  const derive = (name, n) => hkdfSync('sha256', ikm, salt, `Content-Encoding: ${name}\0`, n);
  const aes = createDecipheriv('aes-128-gcm', derive('aes128gcm', 16), derive('nonce', 12));
  aes.setAuthTag(body.subarray(-16));
  const plaintext = Buffer.concat([aes.update(body.subarray(86, -16)), aes.final()]);
  assert.equal(plaintext.at(-1), 2);
  return JSON.parse(plaintext.subarray(0, -1));
}

test('both routes authenticate Google claims and restrict identities', async t => {
  const { call, notify, pushes } = setup(t);
  const forged = await sign({}, (await generateKeyPair('RS256')).privateKey);
  for (const token of ['', forged, publisher, await sign({ exp: 1 }), await sign({ exp: undefined }),
    await sign({ iss: 'other' }), await sign({ email_verified: false })]) {
    assert.equal(await call('register', token, registration), 401);
  }
  assert.equal(await call('register', await sign({ email: 'other@example.org' }), registration), 403);
  assert.equal(await call('register', user, registration), 204);
  assert.equal(await notify(alice, user), 401);
  assert.equal(await notify(alice, await sign({ aud: audience })), 403);
  assert.equal(await notify(alice, await sign({ email: service })), 401);
  const invalid = Buffer.from(JSON.stringify({ emailAddress: alice, historyId: 'bad' })).toString('base64');
  for (const data of ['!!', invalid]) {
    assert.equal(await call('pubsub', publisher, { message: { data } }), 204);
  }
  assert.equal(pushes.length, 0);
});

test('a missing VAPID key cannot downgrade a wake to unsigned delivery', async t => {
  const { call, env, notify, pushes } = setup(t);
  assert.equal(await call('register', user, registration), 204);
  delete env.VAPID_KEYS;
  await notify();
  assert.equal(pushes.length, 0);
});

test('registration validates endpoint, canonical bytes and P-256 point', async t => {
  const { call } = setup(t);
  for (const endpoint of ['http://unifiedpush.kde.org/a', origin + '.evil.test', origin + ':8443/a',
    'https://user@unifiedpush.kde.org/a', origin + '/a#x', origin + '/' + 'é'.repeat(490)]) {
    assert.equal(await call('register', user, { ...registration, endpoint }), 400);
  }
  for (const bad of [{ reg_id: registration.reg_id + '=' }, { auth: 'bad' },
    { p256dh: Buffer.alloc(65, 4).toString('base64url') }]) {
    assert.equal(await call('register', user, { ...registration, ...bad }), 400);
  }
});

test('upsert, routing, encrypted payload and deletion are scoped by verified email', async t => {
  const { call, notify, pushes, env } = setup(t);
  const other = await sign({ email: bob });
  const { reg_id } = registration;
  for (const token of [user, other]) assert.equal(await call('register', token, registration), 204);
  const endpoint = origin + '/replacement';
  assert.equal(await call('register', user, { ...registration, endpoint }), 204);
  assert.equal(await notify(alice.toUpperCase()), 204);
  assert.equal(pushes.length, 1);
  const push = pushes[0];
  assert.equal(push.url, endpoint);
  assert.equal(push.method, 'POST');
  assert.equal(push.redirect, 'manual');
  const { authorization, ...headers } = push.headers;
  assert.deepEqual(headers, { 'Content-Encoding': 'aes128gcm', 'Content-Type': 'application/octet-stream', TTL: '300' });
  const [, token, point] = /^vapid t=([^,]+), k=([\w-]+)$/.exec(authorization);
  assert.equal(point, publicPoint.toString('base64url'));
  const { payload } = await jwtVerify(token, vapid.publicKey, { audience: origin, algorithms: ['ES256'] });
  assert.equal(payload.sub, 'https://github.com/maman/Layang/issues');
  assert.ok(payload.exp <= Math.floor(Date.now() / 1000) + 86400);
  assert.deepEqual(decrypt(push.body), { v: 1, r: [reg_id] });
  assert.equal(await call('register', user, { reg_id }, 'DELETE'), 204);
  assert.equal(await notify(), 204);
  assert.equal(await notify(bob), 204);
  assert.equal(pushes.length, 2);
  assert.equal(pushes[1].url, registration.endpoint);
  env.PUSH_ORIGINS = 'https://other.example.org';
  assert.equal(await notify(bob), 204);
  assert.equal(pushes.length, 2);
});

test('only opted-in devices get timing inside the encrypted wake', async t => {
  const { call, pushes } = setup(t);
  const published = Date.now() - 1777;
  const received = Date.now();
  t.mock.method(Date, 'now', () => received);
  const data = Buffer.from(JSON.stringify({ emailAddress: alice, historyId: '87654' })).toString('base64');
  const message = { data, publishTime: new Date(published).toISOString(), messageId: 'private' };
  for (const timing of [true, false]) {
    assert.equal(await call('register', user, { ...registration, timing }), 204);
    assert.equal(await call('pubsub', publisher, { message }), 204);
    const expected = { v: 1, r: [registration.reg_id] };
    if (timing) expected.timing = { published, received, prepared: received };
    assert.deepEqual(decrypt(pushes.at(-1).body), expected);
  }
});

test('missing, malformed or reused storage keys fail closed', async t => {
  const { call, env, db } = setup(t);
  for (const key of [undefined, 'bad', env.LOOKUP_KEY]) {
    env.STORAGE_KEY = key;
    assert.equal(await call('register', user, registration), 503);
  }
  assert.equal(db.prepare('SELECT count(*) AS n FROM registrations').get().n, 0);
});

test('renewals reseal private fields and copied records cannot redirect delivery', async t => {
  const { call, db, notify, pushes } = setup(t);
  const read = db.prepare('SELECT * FROM registrations');
  assert.equal(await call('register', user, registration), 204);
  const row = read.get();
  for (const value of [alice, registration.endpoint, registration.auth, registration.p256dh]) {
    assert.ok(!JSON.stringify(row).includes(value));
  }
  assert.equal(await call('register', user, registration), 204);
  assert.notEqual(read.get().sealed.split('.')[0], row.sealed.split('.')[0]);
  assert.equal(await call('register', await sign({ email: bob }), registration), 204);
  db.prepare('UPDATE registrations SET sealed = ?, endpoint_tag = ?, expires_at = ? WHERE account != ?')
    .run(row.sealed, row.endpoint_tag, row.expires_at, row.account);
  assert.equal(await notify(bob), 204);
  db.exec('UPDATE registrations SET expires_at = expires_at + 1');
  assert.equal(await notify(), 204);
  assert.equal(pushes.length, 0);
});

test('expiry stops wakes before cleanup and renewal extends only that device', async t => {
  const { call, db, env, notify, pushes } = setup(t);
  const start = Date.now();
  const clock = t.mock.method(Date, 'now', () => start);
  const next = { ...registration, reg_id: randomBytes(16).toString('base64url'), endpoint: origin + '/b' };
  for (const device of [registration, next]) assert.equal(await call('register', user, device), 204);
  const expiry = start + 14 * 86400000;
  clock.mock.mockImplementation(() => expiry - 1);
  assert.equal(await call('register', user, next), 204);
  assert.equal(await notify(), 204);
  assert.equal(pushes.length, 2);
  clock.mock.mockImplementation(() => expiry);
  assert.equal(await notify(), 204);
  assert.deepEqual(pushes.slice(2).map(push => push.url), [next.endpoint]);
  await worker.scheduled({}, env);
  assert.deepEqual(db.prepare('SELECT reg_id FROM registrations').all().map(r => r.reg_id), [next.reg_id]);
});

test('429 persists across registration refresh and suppresses sends until Retry-After', async t => {
  let delay = '120';
  const { call, db, notify, pushes } = setup(t, () => new Response(null, {
    status: 429, headers: { 'Retry-After': delay },
  }));
  assert.equal(await call('register', user, registration), 204);
  const before = Date.now();
  assert.equal(await notify(), 204);
  assert.equal(await call('register', user, registration), 204);
  const retry = db.prepare('SELECT retry_at FROM registrations');
  assert.ok(retry.get().retry_at >= before + 120000);
  assert.equal(await notify(), 204);
  assert.equal(pushes.length, 1);
  db.exec('UPDATE registrations SET retry_at = 1');
  delay = new Date(before + 300000).toUTCString();
  assert.equal(await notify(), 204);
  assert.equal(retry.get().retry_at, Date.parse(delay));
});

test('fanout acknowledges failures, deleting only 404/410 endpoints', async t => {
  const { call, notify, db, pushes } = setup(t, url => {
    const status = Number(new URL(url).pathname.slice(1));
    if (!status) throw new Error('offline');
    return new Response(null, { status });
  });
  const retained = [];
  for (const status of [404, 410, 503, 302, 0]) {
    const reg_id = randomBytes(16).toString('base64url');
    if (![404, 410].includes(status)) retained.push(reg_id);
    assert.equal(await call('register', user, { ...registration,
      endpoint: `${origin}/${status}`, reg_id,
    }), 204);
  }
  assert.equal(await notify(), 204);
  assert.equal(pushes.length, 5);
  const rows = db.prepare('SELECT reg_id FROM registrations ORDER BY reg_id').all();
  assert.deepEqual(rows.map(row => row.reg_id), retained.sort());
});

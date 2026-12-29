# Layang personal wake relay

This Worker turns authenticated Gmail notifications into encrypted UnifiedPush
wake-ups. It never receives a Gmail access or refresh token. D1 contains the
account email, registration ID, push endpoint, public key, auth secret and
backoff deadline. Restrict database access and treat endpoints and auth values
as secrets. Do not log bodies, authorization headers or outbound URLs.

## Local checks

From `relay/`, with Node 22.19+ (or current LTS):

```sh
npm ci
node --test
WRANGLER_SEND_METRICS=false npx wrangler deploy --dry-run
```

These checks need no cloud credentials or real subscriptions. `worker.test.js`
uses generated signing and receiver keys, intercepts JWKS and push requests,
and runs the actual schema and queries against in-memory SQLite. Its `decrypt`
helper verifies the RFC 8291 body independently with Node crypto. For local
Wrangler development, put the four settings below in an ignored `.dev.vars`,
then run `npx wrangler d1 execute layang-relay --local --file=schema.sql`
and `npx wrangler dev`. Unlike tests, dev uses real Google keys and push URLs.

## Personal deployment

These steps change cloud resources. Run them yourself only when ready.

1. Authenticate Wrangler, run `npx wrangler d1 create layang-relay`, and
   replace the placeholder `database_id` in `wrangler.toml` with the returned
   ID. Run `npx wrangler d1 execute layang-relay --remote --file=schema.sql`.
2. Choose the Worker's HTTPS URL. Create a dedicated Google service account
   for authenticated Pub/Sub push. Restrict who can act as it or mint its
   tokens. Set these Worker secrets with `npx wrangler secret put NAME` (or
   via the dashboard). A first `npx wrangler deploy` can create the Worker
   before adding secrets; missing configuration denies access.

   | Name | Value |
   | --- | --- |
   | `DESKTOP_CLIENT_ID` | Exact desktop OAuth client ID, not its secret |
   | `ALLOWED_EMAILS` | Comma-separated personal Google account emails |
   | `PUBSUB_SERVICE_ACCOUNT` | Dedicated push service account email |
   | `PUBSUB_AUDIENCE` | Exact OIDC audience, e.g. `https://relay.example.org/pubsub` |

   `PUSH_ORIGINS` in `wrangler.toml` is a comma-separated list of exact
   HTTPS origins, without trailing slashes. Keep the KDE default unless you
   trust another distributor that accepts Web Push without VAPID. Run
   `npx wrangler deploy` to publish the configured Worker.
3. In the Google project used for Gmail `users.watch`, enable Gmail and
   Pub/Sub, create a topic and grant `gmail-api-push@system.gserviceaccount.com`
   Pub/Sub Publisher on that topic. Restrict other publishers. Create a
   **wrapped** push subscription to the Worker's `/pubsub` URL with authentication
   enabled, using the dedicated service account and the exact audience above.
   Ensure the Pub/Sub service agent can mint OIDC tokens for that account.
   The desktop app must start and renew its Gmail watch on this topic.

## Linux prototype

Run `gmail watch` on an unlocked Plasma desktop with the KDE UnifiedPush
distributor running. The build needs the OpenSSL development files for `ece`.
Set `LAYANG_PUSH_RELAY` to your trusted Worker's HTTPS origin and
`LAYANG_PUSH_TOPIC` to `projects/PROJECT_ID/topics/TOPIC_ID` in the OAuth
client's project. The relay receives a Google ID token proving account
ownership. Never set its URL to an untrusted service. A Flatpak needs D-Bus
access to `org.unifiedpush.Distributor.kde` and must own its application ID.

The watcher registers this device and renews the Inbox watch daily. It polls
every minute until an encrypted wake arrives, then every 15 minutes as a
safety check. Two missed wakes in an hour restore one-minute polling for an
hour. Only committed unread Inbox additions produce a notification. Keep the
watcher running: this CLI has no desktop autostart or D-Bus activation.

To stop push on this device, stop the watcher, run `gmail unregister-push`
with the original relay URL and unset both variables before restarting.
This deletes the registration and unregisters with KDE. It leaves Gmail's
account-wide watch to expire unless another client renews it.

## Wire contract

Use JSON and `Authorization: Bearer <Google ID token>`. Both routes check
Google JWKS signatures (RS256), issuer, expiry, audience and verified email.
Email matching trims whitespace and lowercases; aliases are not rewritten.

- `POST /register` uses a desktop ID token and `{reg_id,endpoint,p256dh,auth}`.
  Encode 16 random registration bytes, a 65-byte uncompressed P-256 point
  and 16 auth bytes as unpadded base64url. The endpoint is an ordinary HTTPS
  URL (maximum 1000 bytes). Repeat with the same email and ID to update it.
- `DELETE /register` uses the same proof and `{reg_id}`. Both return 204 on
  success, including a repeat delete.
- `POST /pubsub` uses the pinned service account token. `message.data` is
  base64 of UTF-8 JSON `{emailAddress,historyId}`. For each eligible registration
  the Worker sends one binary POST (`Content-Encoding: aes128gcm`,
  `Content-Type: application/octet-stream`, `TTL: 300`) containing only encrypted
  `{"v":1,"r":["<reg_id>"]}`. No redirects, VAPID, history ID or email in the push.

Valid notices return 204 even if delivery fails. A 404/410 removes the stale
registration. A 429 suppresses future sends until `Retry-After` (seconds or HTTP
date; 60 seconds if missing or invalid). There is no queued replay or merge
window. The client must still reconcile mail when it reconnects.

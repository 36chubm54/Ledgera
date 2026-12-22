# Sync relay (cloud)

Devices of one ledger that are not on the same network sync through a small
server of their own: the relay. It is **blind**: it sees accounts, their
devices and a feed of changes that are already encrypted with the group key,
the same way they travel over the local network (`docs/sync-p2p.md`). Entity
ids are HMACs, payloads are sealed by the devices, and the group key never
reaches the server.

Status: the server (`rust/ledgera_engine/relay`, binary `ledgera-relay`) and
the cloud transport in the engine (`ledgera_engine_sync::relay`, Kotlin:
`LedgeraEngine.relay_*`) are done, and so are the Kotlin sign-in page in
the first-launch wizard and the "Account" card in Settings
(`AccountViewModel`, `AccountSection`). Google sign-in and the recovery key
come next. The plan and decisions:
one account is one ledger; sign-in by a 6-digit email code, Google later,
Apple once there is a developer account; no passwords; local mode without an
account stays the default.

## What the relay keeps

| Table | What | Lifetime |
| --- | --- | --- |
| `accounts` | email, optional wrapped group key (recovery key) | until "Delete account" |
| `login_codes` | hash of the current code, attempts | 10 min, 5 attempts, a new one after 60 s |
| `devices` | device id (its sync id), name, hash of its device token, feed cursor | until sign-out or revoke |
| `access_tokens` | hashes of short tokens | 1 hour |
| `changes` | `entity`, `hlc`, `deleted`, sealed `blob`, author device | until every device confirmed it, at most 90 days |
| `messages` | opaque device-to-device messages (pairing) | 10 min |

Only hashes of codes and tokens are stored, so a copy of the database signs
nobody in. Quotas: 100 MB (changes + key backup) and 5 devices per account.
Limits: 20 sign-in requests per address per 10 min, 15 code checks per email
per hour, 600 requests per device per minute.

## API

JSON over HTTP/1.1; TLS is the reverse proxy's job. Errors are
`{"error": "<code>"}` with the HTTP status (`retry_after` in seconds on 429).

| Request | Answer |
| --- | --- |
| `POST /v1/auth/email/start {email}` | 202 `{expires_in, resend_after}`; 403 `email_not_allowed`; 429 `code_sent_recently` |
| `POST /v1/auth/email/verify {email, code, device_id, device_name}` | `{account_id, email, device_id, device_token, access_token, expires_in}`; 401 `code_invalid` / `code_expired` / `code_attempts_exceeded`; 409 `device_limit` |
| `POST /v1/auth/refresh {device_token}` | `{access_token, expires_in}`; 401 `signed_out` when the device was revoked |
| `POST /v1/auth/logout` | 204: this device is removed |
| `GET /v1/account` | `{email, devices[{id, name, created_at, last_seen, current}], used_bytes, quota_bytes, max_devices, has_key_backup}` |
| `DELETE /v1/account` | 204: everything of the account is deleted |
| `DELETE /v1/devices/{id}` | 204: that device is signed out |
| `GET` / `PUT {blob}` / `DELETE /v1/account/key-backup` | the group key wrapped by the recovery key (≤ 4 KB) |
| `POST /v1/changes {changes[{entity, hlc, deleted, blob}]}` | `{seq}`; up to 500 per page, body ≤ 1 MiB; 413 `quota_exceeded` |
| `GET /v1/changes?since=&limit=&wait=` | `{changes[{seq, author, entity, hlc, deleted, blob}], next, more}`; other devices' changes only; `wait` (≤ 30 s) holds the request until something arrives |
| `POST /v1/changes/ack {seq}` | 204: this device applied everything up to `seq` |
| `POST /v1/messages {to, body}` | 201; `to` is a device id or `*` (every other device) |
| `GET /v1/messages?since=&wait=` | `{messages[{id, sender, body, created_at}]}`; direct ones are handed out once |
| `GET /v1/health` | `{ok, version}` |

Sign-in: the app keeps the device token in the OS secure storage and trades it
for an access token (`Authorization: Bearer …`) when the last one expires. A
new device starts at the end of the feed: the ledger itself comes from another
device when they pair (through `/v1/messages`), as on the local network.

## In the app

`ledgera_engine_sync::relay` runs next to local-network sync and shares its
group key, device id and ledger lock (`p2p::HostLink`), so the two never
write at once. Local-network sync must be running first.

- **Sign-in.** `relay_request_code(server, email)`, then
  `relay_sign_in(server, email, code)` returns the device token; Kotlin keeps
  it in secure storage and passes it to `relay_start(server, token)` on every
  launch. Only `https://` servers are accepted (plain `http://` for
  `localhost` only).
- **Exchange.** Changes are encrypted exactly as on the network
  (`p2p::transport::encrypt_change`). A pusher sends this device's journal
  2 s after an edit, in pages within the network's body budget; a puller
  long-polls the feed (25 s), applies pages under the ledger lock and acks
  them. Two cursors in `sync_state`: `relay_push_lseq` and `relay_pull_seq`
  (both reset when the ledger meets another account, `relay_account`). What
  came from the relay is not sent back: when nothing of this device's own was
  waiting, the push cursor moves past what was just applied. Failures back
  off 5 s / 30 s / 2 min / 5 min; `signed_out` (revoked device) stops the
  service and the app forgets the token.
- **Pairing a new device.** The device with the group key calls
  `relay_open_pairing()` and shows the 10-character code (2 minutes, 5 wrong
  attempts close it). The new device calls `relay_join(code, replace)`: it
  sends `{"t":"pair-request", proof, name}` to `*`; the proof is
  `pairing_proof_tls(Argon2id(code, salt of the account), device id,
  "ledgera-relay", account id)`. The host checks it and answers that device
  directly with `{"t":"pair-accept", wrapped, name}`, the group key and base
  currency wrapped by the code's key (`pair-reject` for a wrong code). The
  relay sees neither the code nor the key. Both devices then send their whole
  journal again, so the newcomer gets the ledger; `replace` swaps the
  newcomer's entries for the group's after a backup, as on the network.
- **A new group key.** Revoking a device on the local network moves the
  group to a new key (`docs/sync-p2p.md`). Each device leaves a marker in
  the feed when it starts using a key (`entity` = `key:` + 16 hex digits of
  SHA-256 of the key, empty blob). A device that sees another key's marker
  is left out: its status says `needs_pairing` (code `other_group`) until it
  pairs again through the cloud. Changes sealed with a key a device does not
  have are skipped, never blocking the feed (code `stale_device` on the
  others); after the new pairing everything is sent again.
- **Errors** reach Kotlin with ` [relay:<code>]` at the end: `signed_out`,
  `email_not_allowed`, `code_invalid`, `code_expired`, `code_attempts`,
  `rate_limited`, `device_limit`, `quota`, `server_address`, `unreachable`,
  `wrong_code`, `no_answer`, `not_paired`, `other_group`, `stale_device`, `stopped`, and the
  local-network codes otherwise.

In Kotlin, `AccountViewModel` drives it: the device token in secure storage
(`Ledgera.Cloud.DeviceToken`), the server and email in preferences, the
build's default server from the Gradle property `ledgera.relayServer`
(`-Dledgera.relay.server`; empty in the beta, so the page asks for one).
Signing in turns local-network sync on if it was off. The account's first
device creates the group key; a later device shows a code field until it
joins.

Tests: `sync/tests/relay_cloud.rs` runs two devices against the relay in the
same process (pairing, both-way exchange, no echo, wrong code, revoke).

## Running it

Configuration is environment variables:

| Variable | Default | Meaning |
| --- | --- | --- |
| `LEDGERA_RELAY_BIND` | `0.0.0.0:8787` | listen address |
| `LEDGERA_RELAY_DB` | `relay.db` (`/data/relay.db` in Docker) | SQLite file |
| `LEDGERA_RELAY_ALLOWED_EMAILS` | empty | who may sign in, comma-separated; empty means nobody |
| `LEDGERA_RELAY_OPEN_REGISTRATION` | `false` | anyone may sign in (a public server) |
| `LEDGERA_RELAY_MAIL` | `log` | `log` prints codes to the server log (testing only); `smtp` mails them |
| `LEDGERA_RELAY_SMTP_HOST`, `_PORT`, `_USER`, `_PASSWORD` | port 587 | SMTP server; STARTTLS, or `LEDGERA_RELAY_SMTP_TLS=implicit` for port 465 |
| `LEDGERA_RELAY_MAIL_FROM` | — | sender, e.g. `Ledgera <ledgera@example.com>` |
| `LEDGERA_RELAY_TRUST_FORWARDED_FOR` | `false` | take the client address from `X-Forwarded-For` (behind a proxy) |
| `LEDGERA_RELAY_QUOTA_MB`, `_MAX_DEVICES`, `_RETENTION_DAYS` | 100, 5, 90 | limits per account |

Locally, for development (codes appear in the console):

```bash
cd rust/ledgera_engine
LEDGERA_RELAY_ALLOWED_EMAILS=me@example.com cargo run -p ledgera_relay
```

In Docker, behind Caddy for HTTPS: see `rust/ledgera_engine/relay/compose.example.yml`.
The image is built from the workspace root:

```bash
docker build -f relay/Dockerfile -t ledgera-relay rust/ledgera_engine
```

The workflow `Relay Image` builds it on every change under `relay/` and
publishes `ghcr.io/36chubm54/ledgera-relay` when run by hand or on a
`relay-v*` tag.

Back up `/data/relay.db` like any SQLite file (`sqlite3 relay.db ".backup copy.db"`).
Losing it loses nothing of the ledgers: every device keeps its full copy; the
devices sign in again.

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
(`AccountViewModel`, `AccountSection`), Google sign-in and the recovery key.
All of it is in `v3.0.0-beta.1`. Sign in with Apple is put off. The plan and decisions:
one account keeps all profiles of a person, each a ledger of its own; sign-in by a 6-digit email code or with Google,
Apple once there is a developer account; no passwords; local mode without an
account stays the default.

## What the relay keeps

| Table | What | Lifetime |
| --- | --- | --- |
| `accounts` | email | until "Delete account" |
| `key_backups` | per ledger, its group key wrapped by the recovery key | until the key is deleted or the ledger erased |
| `erased_ledgers` | devices that still have to hear that a ledger was erased | until that device turns the cloud on for it again |
| `logins` | per code asked for: hashes of its sign-in id, of the asking address and of the code, attempts | 10 min, 5 attempts, a new one for the same address after 60 s |
| `devices` | device id (its sync id), name, hash of its device token, feed cursor | until sign-out or revoke |
| `access_tokens` | hashes of short tokens | 1 hour |
| `changes` | `entity`, `hlc`, `deleted`, sealed `blob`, author device | until every device confirmed it, at most 90 days |
| `ledger_expiry` | per ledger, the last change dropped by age | until "Delete account" |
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
| `POST /v1/auth/email/start {email}` | 202 `{login_id, expires_in, resend_after}`; 403 `email_not_allowed`; 429 `code_sent_recently` / `rate_limited` (8 codes an hour per email, 5 of them for one address) |
| `POST /v1/auth/email/verify {email, login_id, code, device_id, device_name}` | `{account_id, email, device_id, device_token, access_token, expires_in}`; 400 `login_id_missing`; 401 `code_invalid` / `code_expired` / `code_attempts_exceeded`; 409 `device_limit` |
| `GET /v1/auth/methods` | `{email: true, google: {client_id, auth_url} \| null}`; the app ignores `auth_url` and opens only Google's own page |
| `POST /v1/auth/google {code, code_verifier, redirect_uri, device_id, device_name}` | as `email/verify`; 404 `google_disabled`; 400 `google_request_invalid` (the redirect must be `http://127.0.0.1:<port>`); 401 `google_refused`; 403 `google_email_unverified` / `email_not_allowed`; 502 `google_unavailable` |
| `POST /v1/auth/refresh {device_token}` | `{access_token, expires_in}`; 401 `signed_out` when the device was revoked |
| `POST /v1/auth/logout` | 204: this device is removed |
| `GET /v1/account` | `{email, devices[{id, name, created_at, last_seen, current}], used_bytes, quota_bytes, max_devices, has_key_backup}` |
| `DELETE /v1/account` | 204: everything of the account is deleted |
| `DELETE /v1/devices/{id}` | 204: that device is signed out |
| `GET` / `PUT {blob}` / `DELETE /v1/account/key-backup` | the group key of one ledger wrapped by the recovery key (≤ 4 KB) |
| `GET /v1/account/key-backups` | `{backups[{ledger, blob}]}`: those of all ledgers |
| `DELETE /v1/account/ledger?ledger=` | 204: everything of that ledger is deleted, and each device gets 410 `ledger_erased` for it |
| `PUT /v1/account/ledger {ledger}` | `{erased}`: this device may send the ledger again; `true` when it had been erased |
| `POST /v1/changes {changes[{entity, hlc, deleted, blob}]}` | `{seq}`; up to 500 per page, body ≤ 1 MiB; 413 `quota_exceeded` |
| `GET /v1/changes?since=&limit=&wait=` | `{changes[{seq, author, entity, hlc, deleted, blob}], next, more, missed}`; other devices' changes only; `missed`: some expired before this device took them; `wait` (≤ 30 s) holds the request until something arrives |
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
  `localhost`, `127.0.0.1` and `[::1]` only), without a user name, a query
  or a fragment. The certificate is checked by the operating system, so a
  relay under a private CA works on computers that trust that CA. Wrong codes
  count only against the `login_id` the engine got with the mailed code: who
  knows only the email cannot spend the owner's attempts. Whoever keeps asking
  for codes from several addresses can still use up the hourly limit of codes
  for that email; devices already signed in are not affected.
- **Exchange.** Changes are encrypted exactly as on the network
  (`p2p::transport::encrypt_change`). A pusher sends this device's journal
  2 s after an edit, in pages within the network's body budget; a puller
  long-polls the feed (25 s), applies pages under the ledger lock and acks
  them. Pages go through the same `sync/src/intake.rs` as on the network
  ("Taking pages and ending an exchange" in `sync-p2p.md`): a page read with a
  key this device gave up meanwhile is not taken but read again. Two cursors in `sync_state`: `relay_push_lseq` and `relay_pull_seq`
  (both reset when the ledger meets another account, `relay_account`). What
  came from the relay is not sent back: when nothing of this device's own was
  waiting, the push cursor moves past what was just applied. Failures back
  off 5 s / 30 s / 2 min / 5 min; `signed_out` (revoked device) stops the
  service and the app forgets the token.
- **Pairing a new device.** The device with the group key calls
  `relay_open_pairing()` and shows the 10-character code (2 minutes, 5 wrong
  attempts close it). The new device calls `relay_join(code, replace)`: it
  sends `{"t":"pair-request", proof, name, "ledgers": true}` to `*`; the proof is
  `pairing_proof_tls(Argon2id(code, salt of the account), device id,
  "ledgera-relay", account id)`. The host checks it and answers that device
  directly with `{"t":"pair-accept", wrapped, name}`, the group key, base
  currency and number of the ledger wrapped by the code's key (`pair-reject`
  for a wrong code, and for a build that does not send `ledgers` when the
  ledger has a number). Requests from before the host started are skipped. The
  relay sees neither the code nor the key. Both devices then send their whole
  journal again, so the newcomer gets the ledger; `replace` swaps the
  newcomer's entries for the group's after a backup, as on the network.
- **The first load.** Changes sealed one by one do not compress and take one
  write each, so a load goes in packed pages: up to 2000 changes compressed
  first and then sealed as a whole, inside one change of the feed with the
  entity `key:page:<nonce>`. The seal covers that entity. The relay sees one
  more opaque blob and needs no change. A build that does not know packed
  pages takes them for a marker without a signature and passes over them, so
  they are used only where no such build misses anything:
  - the newcomer says `"packed": true` in its `pair-request`; the host packs
    everything when the two are alone in the account, otherwise only what it
    has already sent one by one (the third device has that);
  - a `resync:` marker that ends with `:packed` asks for packed pages;
  - a device alone in its account packs its first upload.

  A page says how many changes are left after it. The newcomer gathers the
  pages in memory and writes them in one transaction
  (`intake::take_whole`), and `relay_join` returns when that is done. While it
  waits, `sync_loading` gives the percent (half download, half writing, as on
  the network) and `sync_cancel_load` puts back the ledger and the group from
  before the join. After 60 s without a new page `relay_join` returns with
  `unfinished`: nothing is half written, and the puller goes on by itself.
  With a host of an earlier build the join returns at once and the ledger
  comes page by page, as before.
- **Starting over.** What the exchange remembers is in one module,
  `sync/src/relay/position.rs`. Requests run without the ledger lock, so a
  restart ("send everything again": a newcomer, a `resync:` marker, another
  account, a new key) can come while a page is on its way. Every restart
  begins a new turn (`relay_turn`), and an answer to a page of an earlier turn
  does not count. A device that already had a group key and takes a new one
  through the cloud also asks for everything (`resync:`): it was reading the
  feed with the old key and may have passed over what was already sealed with
  the new one. Builds before this one could lose entries in both cases, so
  the first start of a newer one sends the whole ledger once (`relay_repaired`).
- **Away for too long.** When changes a device had not confirmed expire, its
  next `GET /v1/changes` says `missed: true`. The device leaves
  `resync:<fingerprint>` in the feed, so each device with that key sends its
  whole journal again, and sends its own again too (it may have missed such a
  request itself). The cursor moves past the expired changes only after that,
  so a lost connection repeats the request. A device that joins later has
  missed nothing: pairing brings it the ledger.
- **Signing in again.** The relay forgets a device that signs out and starts
  it at the end of the feed when it comes back. A device that already has the
  group key does not pair, so it asks for the ledger itself: when `created_at`
  of its registration differs from the one it remembers (`relay_joined`), it
  sends its journal again and leaves `resync:<fingerprint>` in the feed.
- **A new group key.** Revoking a device, from the paired devices or from the
  account's, moves the group to a new key (`docs/sync-p2p.md`) and signs that
  device out of the account; a sign-out that did not reach the relay waits in
  `sync_state` (`group_sign_outs`) and goes first in the next exchange. Each device leaves a marker in
  the feed when it starts using a key (`entity` = `key:` + 16 hex digits of
  SHA-256 of the key). A device that moved from one key to another leaves the
  new key's marker signed with the old key too. A device that sees another
  key's marker signed with its own key is left out: its status says `needs_pairing` (code `other_group`) until it
  pairs again, through the cloud or on the local network. A device that enters
  another group leaves no such marker for its old one. Changes sealed with a key a device does not
  have are skipped, never blocking the feed (code `stale_device` on the
  others); after the new pairing everything is sent again.
- **Signed markers.** The blob of a `key:` or `resync:` marker holds its
  HMAC under the group key (`GroupKeys::sign_mark`). A marker without a
  signature of this device's own key is ignored, so neither the relay nor a
  revoked device that is still signed in can send the group to pairing or make
  it upload everything. A `resync:` marker is answered once, also when it is
  sent again. The relay itself can still answer `missed: true`. Markers of
  builds before this one are not signed and are ignored: update every device.
- **Recovery key.** `ledger_new_recovery_key()` makes a key of 24
  characters of the pairing alphabet (120 bits, shown as six groups of four),
  and `relay_save_recovery_key(server, token, key, ledgers)` keeps for each
  profile in the cloud (`PUT /v1/account/key-backup`)
  `{"v":1, fp, salt, wrapped}`: the group key, base currency, number and name of the profile wrapped by
  Argon2id(key, random salt), and the key's fingerprint in the clear (the
  relay already sees it in the key marker). The key itself is returned once
  and kept nowhere; a new key replaces the copy. `relay_recovery_state()` says
  `none`, `saved` or `stale` (the copy holds an older group key). Only the
  device that revoked another one deletes the old copy; leaving a group or
  starting a new one never touches the copy of the others. On a new
  device `relay_saved_ledgers(server, token, key)` lists the ledgers the key
  opens. `relay_restore(saved, replace)` puts the open ledger into the group of one of them, and
  `profile_draft_join` makes a new profile of it. Either takes the group key
  as after pairing, then leaves `resync:<fingerprint>` in the feed (the pusher
  repeats that until the relay takes it, so a lost connection does not fail
  the restore): no device
  handed the ledger over, so each device with that key sends its whole journal
  again when it sees the marker (the feed keeps it until every device took
  it, unlike messages, which live 10 minutes). Until another device of the
  account goes online the newcomer has only what it had. A device that moves
  to a new group key deletes a copy of the key it left (only that one: a
  device left behind on the old key never deletes a newer copy). Codes
  `recovery_invalid` (not 24 characters of the alphabet), `recovery_wrong`,
  `recovery_missing`.
- **Errors** use the same list of codes as the local network (`ErrorCode`, see
  "Errors" in `docs/sync-p2p.md`). The client maps the server's own codes
  (`{"error": "<code>"}`) to it in one place (`check` in `relay/client.rs`); a
  certificate that fails the check is `server_certificate`, not
  `server_unreachable`.

In Kotlin, `AccountViewModel` drives it: the device token in secure storage
(`Ledgera.Cloud.DeviceToken`), the server and email in preferences, the
build's default server from the Gradle property `ledgera.relayServer`
(`-Dledgera.relay.server`; empty in the beta, so the page asks for one).
Signing in turns local-network sync on if it was off. The account's first
device creates the group key; a later device shows a code field until it
joins, and a recovery key field when the account keeps a copy. A device that
is in a group already joins another one with "Join a group" in the same card. The "Account"
card (and the wizard on the account's first device) offers to create a
recovery key; it is shown once in a dialog with "Copy" and "Save to file"
and is never stored by the app.

Tests: `sync/tests/relay_cloud.rs` runs two devices against the relay in the
same process (pairing, both-way exchange, no echo, wrong code, revoke,
recovery key, several ledgers in one account, an older relay).

### Ledgers (profiles)

An account syncs several ledgers (profiles, each its own database,
base currency and group key). The relay keeps them apart by an opaque
`ledger` id the devices choose (up to 64 letters, digits, `-`, `_`): in the
body of `POST /v1/changes`, `POST /v1/changes/ack` and `PUT
/v1/account/key-backup`, in the query of `GET /v1/changes` and `GET`/`DELETE
/v1/account/key-backup`. Without it a request is about the ledger `""`, the one
from before profiles, which is what earlier apps use. The app sends the number of
the open ledger (`docs/adr/0014-profiles.md`). Cursors (`ledger_cursors`) and purging of confirmed
changes are per device and ledger; a device that confirmed nothing of a ledger
counts from where it joined the account. Quotas, devices and messages stay per
account: a device has one mailbox, so only the open profile runs cloud sync, and
making a profile out of a cloud group stops it for that moment.

- **Whose group it is.** The account's first device with a ledger starts its
  group. When another device of the account may have the same one, starting is refused
  (`group_exists`) and the app asks for a code. The ledger of a new profile has
  a random number, so nobody else can have it before it was shared.
- **Two ledgers without a number** in one account: "That device keeps another
  ledger" (or "Start a new group") gives this one a number that follows from its
  group key. Its devices on the network notice it at the next exchange and take the same number.
- **Erasing one ledger.** The relay deletes its changes, copies of the key and
  cursors, and remembers which devices still have to hear of it. Each gets
  `ledger_erased`, and the app turns the cloud off for that profile. Turning it
  on by hand sends the whole ledger again.
- **Revoking** signs the device out of the account at once, whatever profile is
  open, also one that does not use the cloud (`relay_sign_out_device`). The other
  profiles get a new group key when they are opened (`sync_follow_revokes`).
- **An older relay** (0.1.1) keeps ledgers apart too, but has no list of copies
  and cannot erase one: the app then knows only the copy of the ledger `""`, and
  erasing answers `server_outdated`.

### Sign in with Google

The app opens Google's consent page in the system browser with PKCE (S256)
and a loopback redirect to a one-time listener on `127.0.0.1` (RFC 8252). The
browser comes back there with the authorization code; the app sends the code,
its PKCE verifier and the redirect address to `POST /v1/auth/google`. The relay
trades the code at Google's token endpoint with its OAuth client secret, so the
secret never ships with the app, and reads the verified email from the ID
token it got straight from Google over TLS (OpenID Connect Core 3.1.3.7: no
signature check is needed then; issuer, audience and expiry are checked). The
email is the account: signing in with Google and by a mailed code to the same
address reach the same account, and the allow-list applies to both.

Setting it up, once per server:

1. In the [Google Cloud console](https://console.cloud.google.com/) create a
   project, then under *Google Auth Platform* fill in *Branding* (app name,
   support email) and add the scopes `openid` and `email` under *Data access*.
   While the app is in *Testing*, add the people who may sign in under
   *Audience → Test users*.
2. Under *Clients* create an OAuth client of type **Desktop app**. Loopback
   redirects on any port are allowed for this type; nothing else to register.
3. Give the server `LEDGERA_RELAY_GOOGLE_CLIENT_ID` and
   `LEDGERA_RELAY_GOOGLE_CLIENT_SECRET`. The app learns the client id from
   `/v1/auth/methods`; a server without them hides nothing but answers
   "this server does not offer signing in with Google".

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
| `LEDGERA_RELAY_GOOGLE_CLIENT_ID`, `_CLIENT_SECRET` | — | "Sign in with Google" (an OAuth client of type Desktop app); both or neither |
| `LEDGERA_RELAY_GOOGLE_TOKEN_URL` | Google's | token endpoint, for tests |
| `LEDGERA_RELAY_TRUST_FORWARDED_FOR` | `false` | take the client address from `X-Forwarded-For` (behind a proxy): the last one in the header, which the proxy nearest to the relay must write itself. Leave it off when the relay is reachable without the proxy |
| `LEDGERA_RELAY_QUOTA_MB`, `_MAX_DEVICES`, `_RETENTION_DAYS` | 100, 5, 90 | limits per account |

Fixed limits per account: 100 ledgers, 100 waiting device-to-device messages
(1 MB in all). A page of changes ends near 4 MB. Addresses are limited as a
whole IPv6 /64.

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

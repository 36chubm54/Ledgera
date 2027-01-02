# Local-network sync (P2P, protocol v1)

Ledgera syncs the ledger between one person's devices directly over the local
network, without a cloud, the way LocalSend moves files: devices find each
other with multicast announcements, pair once with a short code and exchange
end-to-end encrypted changes over HTTPS with pinned self-signed certificates.
A relay server may come later; the
change format already suits it (the server would store only encrypted rows).

Status: beta.1. Rust engine, network layer, the UniFFI / Kotlin adapter
(`LocalSyncEngine`) and the Kotlin Desktop UI (Settings → "Sync between
devices", `settings/SyncViewModel.kt` + `SyncSection.kt`) are in place.
The group key lives in OS secure storage (`Ledgera.Sync.GroupKey`: Windows
Credential Manager, libsecret, Keychain); the on/off choice in user
preferences, and sync resumes at launch when it was on. The UI polls the
status every 2 s. Changes received from another device advance the ledger
revision, and the screens reload by it (ADR 0010); `changes_received`
(counted for every pull, background ones included) stays in the status.

## Layers

| Layer | Module | Role |
| --- | --- | --- |
| Schema (migration 003) | `storage/src/sync_metadata.rs` | `uuid`, HLC `updated_at`, triggers → `sync_outbox` |
| Clock | `sync/src/p2p/hlc.rs` | hybrid logical clock, merging remote stamps |
| Tables | `sync/src/p2p/schema.rs` | what syncs, foreign keys, natural keys |
| Engine | `sync/src/p2p/engine.rs`, `engine/` | `sync_entities` journal, serving and applying changes (LWW) |
| Crypto | `sync/src/p2p/crypto.rs` | group key, XChaCha20-Poly1305, request signing, pairing |
| Transport | `sync/src/p2p/http.rs`, `transport.rs` | minimal HTTP/1.1 over TCP or TLS, wire format, client |
| TLS | `sync/src/p2p/tls.rs` | self-signed certificate, fingerprint pinning (rustls, TLS 1.3) |
| Discovery | `sync/src/p2p/discovery.rs` | UDP multicast `239.255.76.67:53318` |
| Service | `sync/src/p2p/service.rs`, `mod.rs` | server, pairing, background sync, process-wide service |
| FFI | `kotlin_ffi/src/sync_ffi.rs` | `LedgeraEngine.sync_*` for Kotlin |

## Schema (migration 003)

Sync metadata is **opt-in**: it is added the first time sync starts for a
ledger, not on every open, so ledgers that never sync keep the exact v2.6
schema and the frozen Tkinter app sees no change.

- Every synced table gets `uuid` (UUIDv7), `created_at_utc`, `updated_at`
  (HLC `<ms:13>-<counter:4 hex>-<device_id>`, ordered as a string),
  `updated_by` and the reserved `deleted_at`.
- Triggers fill them and log every insert, content update and delete into
  `sync_outbox`, whichever code wrote the row (Rust storage, Python, tools).
- **Deletion journal:** deletes stay physical; each leaves a tombstone
  (`op = 'delete'`, by uuid) that travels to peers.
- Derived columns (debt remaining/status/closed_at, tag usage) are not
  changes; peers recompute them.
- Local id renumbering in Rust storage (records, transfers, debts, mandatory
  templates) runs with capture paused: rows keep their uuid and stamps and
  peers see no spurious edits.
- Full JSON backups leave the sync columns out, so the backup format is
  unchanged. Restoring a backup on a synced ledger replaces data on every
  device (all rows are re-created with new identities); the restore
  dialog warns about it when the ledger has paired devices or a group in the
  cloud.

## Protocol

1. **Journal.** `SyncEngine::ingest` moves `sync_outbox` into
   `sync_entities`: one row per entity with its HLC, tombstone flag and
   `lseq`, a local sequence bumped on local edits and on applied remote
   changes, so a device relays what it got from a third device.
2. **Pull.** `GET /v1/changes?since=<cursor>` returns encrypted changes with
   `lseq > cursor`, 500 per page; the cursor per peer lives in `sync_peers`.
2. **Push.** After pulling, the same device sends its own changes over its
   own connection: `GET /v1/push` returns how far the peer has this device's
   feed (the same per-peer cursor pulls use), then `POST /v1/push` sends
   pages of up to 200 changes (under 768 KiB) from there. The peer never has
   to connect back, so a device behind NAT (a virtual machine) or a firewall
   still delivers its edits. A page that starts after the peer's cursor (the
   peer forgot this device) gets `409` with the cursor and is resent from it.
   A peer of an older build without `/v1/push` gets `POST /v1/notify` and
   pulls back. Hearing a same-group announcement triggers the same exchange
   (pull, then push).
4. **Apply.** A page is applied in one transaction with capture paused. The
   newer HLC wins per row, deletions included (records: see "Edits of
   different fields" below). A change that references a row not yet
   received waits in `sync_pending`. Debts and tag usage are recomputed
   after a page only when it touched them. At the end of the feed a waiting
   change stops waiting for a tag or a debt deleted here (`settle_waiting`):
   the operation comes without it, and a payment of a deleted debt goes, as
   they do on the device where the deletion arrives second. Not before the
   end: the same tag may have been made again and be on a later page.
5. **Acknowledge.** A pull ends with signed `POST /v1/ack {"cursor"}`: the
   serving device counts its last page as delivered only then, not when it
   served it.

## Pairing by one tap

A tap on a nearby device pairs without typing anything; the code and the
address stay as the other way in. The rules are in `p2p/ask.rs`, the requests
in `p2p/service/asking.rs`, the screens in `settings/TapPairing.kt`.

- **Finding.** The open "Synchronization" page (and that step of the
  first-launch wizard) looks for devices even with the switch off: the
  service runs only while the page is open and nothing is stored. The first
  pairing turns the switch on. A device with a stored group key whose sync
  the person switched off is not started. Starting the service adds the sync
  metadata to the ledger file, as the switch does. Announcements carry `asks`;
  a build without it is offered the code dialog.
- **Direction.** Who taps does not matter. `GET /v1/ask` returns a `Side`
  (has entries, base currency, group hint, fingerprints of the key and of the
  keys before it) and `Side::plan` decides: a device without entries takes the
  other's ledger, two devices without entries go to the one that has peers,
  and with entries on both the asking person chooses to take, to give or to
  merge. Merging needs one base currency. A device that only missed the new
  key of its group gets the key and nothing else.
- **The number.** Both screens show the same six digits. The asking device
  sends a commitment to its random part (`POST /v1/ask`), gets the other's,
  then reveals its own (`/v1/ask/show`); the number is a hash of both parts,
  both TLS certificates, both device ids and the direction. Someone in the
  middle has other certificates and one guess in a million. The number is
  compared on the asked device before "Allow", and on the asking one too when
  its entries are about to leave it (give, merge).
- **Answer.** One question at a time, for 60 s, over any screen. The key goes
  out in `/v1/ask/state` only after "Allow"; with "give" the asking device
  hands its key over in `/v1/ask/give`, and the asked one saves a backup and
  enters the group. A declined device (by id and address) cannot ask again
  until the page is opened there.
- **The first load on screen.** While the ledger is on its way, the button that
  was tapped stays blocked and says how far it is ("Loading: 45%"). Before
  that it waits for "Allow", and there is no percent. See "The first load".
- **Leaving a group.** A device that enters another group forgets the devices
  of the old one; both dialogs name them before. The fingerprints of the keys
  it held stay in `sync_state`, so the devices left behind can be told from
  strangers.

## Joining by address

"Join a group" takes an address (`192.168.1.20`, or `host:port`) and the
code. Discovery fills the address in when multicast reaches the device.
With the code left empty, the address must belong to an already paired
device: it is checked by its signed answer, remembered and synced at once,
and "Exchange" uses it from then on. This is how a host reaches a guest it
cannot discover, such as a VirtualBox VM behind NAT with a forwarded port
(host `53320` → guest `53319`; the host's own Ledgera already holds `53319`),
entered as `127.0.0.1:53320`.

## Who answers

The group signs with one key, so a signature says that a device of the group
answered, not which one. How far each side has read (`sync_peers.cursor`,
`sent_lseq`) belongs to one device, so every exchange first asks `/v1/info` for
the id (`PeerClient::expect_device`). The answer is not signed itself, but comes
over the connection whose certificate the group vouches for, and the client
keeps to that certificate until the exchange ends. Every build sends the id.

Another device of the group at the address means `unreachable`, and nothing is
written down. This device itself there (a guest behind NAT on the same computer
is heard from the computer's address) means `self_address`: the address is
forgotten, no error is shown, and the guest begins the exchanges. When another ledger is open over there, or the
device has left the group, a signed request brings that reason instead.

Builds before this check could write down the place in one feed as the place in
another and skip entries for good. `SyncEngine::read_peers_once` therefore sets
all places to 0 once (`peer_feeds_read` in `sync_state`), and the feeds are read
from the start; versions already here, deleted ones included, change nothing.
The cloud has one feed per account and no places of single devices.

## Journal numbers only grow

The others ask for entries after the last `lseq` they have read, so a number
given out once must not be given out again. A new entry gets the larger of the
last number and the clock in milliseconds, plus one: an older copy of the file
put back by hand goes on above what was read before. After "Cancel" puts the
ledger back, `SyncEngine::renumber_after` moves the whole journal above what the
host may have read meanwhile; devices of the old group read it once more. A
restored JSON backup is an ordinary edit of the same journal.

Entries made after an old copy of the file and lost with it stay on the other
devices. Peers do not send a device its own versions back, only placeholders
that move its place, so the device notices the loss itself: a placeholder
stands for an entry its journal does not know (`has_lost`), or a peer asks for
what comes after a number its journal has not reached (`notice_older_copy`,
once for a number). It then reads that peer's feed from the start, where its
own versions are included on every page (`&whole=1`; a build that does not know
it includes them on the first page only); a peer that pushes to a place of 0 includes them as
well. Joining by code also reads the host from the start. Not noticed: a peer
that pushes first, after a new entry was made in the old copy; joining by code
helps then. The cloud feed has no such check.

## Exchanges and what the user sees

There is one action, "Exchange": pull the peer's changes, then push this
device's (`/v1/push`). It always goes both ways because every row is merged
by its stamp; a one-way action would only leave a device behind.

- **Counters.** Received = changes that took effect here (`ApplyReport::
  received_by_table`, echoes of versions already held do not count); sent =
  pushed changes except the peer's own versions coming back. A peer's own
  versions are not sent back to it at all, pulled or pushed: they go as
  `-skip` placeholders that only move its cursor (except a pull from 0,
  when the peer starts over). A push leaves the placeholders out: the page's
  `next` moves the cursor by itself. Both sides keep
  the last exchange in `sync_peers` (`last_exchange_at`, `last_received`,
  `last_sent`, `last_breakdown`); requests of one peer within 20 s form one
  exchange on the serving side.
- **Waiting to be sent.** `sync_peers.sent_lseq` is how far into this
  device's journal the peer holds (the place it asked its last page from, an
  acknowledged last page or an accepted push);
  pending = journal entries after it not stamped by the peer, plus local
  edits not in the journal yet. Unknown (not shown) until the first exchange.
- **Reach.** `direct`: heard in announcements or answered within 2 min;
  `inbound`: cannot be reached, but connected here within 2 min (a guest
  behind NAT; the host's manual exchange reports `waits_for_peer` instead of
  an error); `offline` otherwise.
- **Automatic exchanges.** On by default; "Sync automatically" in the card
  turns them off (stored per device, `sync_set_auto`), and then only the
  "Exchange" buttons and incoming requests move changes (a notify is
  ignored). When on:
  - announcements carry `head`, the last `lseq` of the sender's journal
    (`0` from older builds = always news); a heard peer is exchanged with
    only when its `head` grew since the last successful exchange, or when it
    is heard for the first time or after 90 s of silence (caught up at once,
    without the 5 s throttle);
  - every 30 s a device visits the paired peers it has not heard for 60 s at
    their remembered address (a 3 s probe first, failures stay quiet);
  - local edits go to every reachable peer 2 s after the last one;
  - a peer whose automatic exchange or probe failed is left alone for
    5 s, 30 s, 2 min, then 5 min between attempts; a success, the peer
    coming back after silence, or a manual "Exchange" resets the pause.
- **Status.** `syncing` (an exchange is running) and `last_sync_s` (last
  successful exchange with anyone) give "Syncing…" / "Synced N min ago"
  under the switch. Changes received in the background advance the ledger
  revision, so the open tab reloads and the others do when they are opened
  (ADR 0010): open dialogs, drafts, the message on screen and a filter or
  period still being typed stay as they are.

## Base currency

Amounts are stored in the ledger's base currency, which itself does not
sync, so all devices of a group must use the same one. `GET /v1/pair`
names the host's: a joining ledger without entries takes it (this also
completes its first-launch setup; the change happens before
`join_existing_group`, so the group's system wallet still wins), and one
with entries in another currency is refused before the code is tried (the
host also refuses a `POST /v1/pair` naming another currency). Change pages
(`/v1/changes`) and pushed pages carry `base_currency` as well; a device
whose ledger differs (say, after restoring a backup of another ledger)
refuses to apply them with "the devices use different base currencies".

## Joining with entries of its own

Joining a group by code from a ledger that already has entries asks first
(`sync_ledger_has_entries`): **Merge** keeps them and sends them to the
group, as before; **Replace with the group's data**
(`sync_join_replacing`) saves a full JSON backup next to the ledger
(`backups/ledgera-before-sync-<unix s>.json`, its path is in the result and
in the notice), then, once the code has been accepted, removes every synced
row except the system wallet and forgets the journal with change capture
off, so no deletion reaches the group. Its base currency does not hold the
join back: the emptied ledger takes the group's.

A restore on one device deletes entries on all of them. Before a page deletes
many operations here (50, or half of a small ledger; `keep_before_deletion`),
the device makes `backups/ledgera-before-deletion-<unix s>.json`, by whichever
way the page came. A page that ends among deletions counts the changes still to
come as well, so the copy is made before the first of them. Through the cloud
the sender seals that number into the last change of each page it pushes
(`left`), since the receiver may read one page before the next is sent. A build
before that does not tell it, and its copy may miss the first page. One copy serves all
pages of one deletion (the same feed, until its last page or ten minutes of
silence). The next deletion makes another one if anything entered the journal
since the last copy and is still in the ledger: its numbers tell, not a clock.
The newest three are kept, and copies of other names are never removed. When the copy fails, the exchange goes on.
"Delete all" on this device makes such a copy as well, whether it syncs or not
(`delete_all_operations_keeping_copy`), and deletes nothing when it fails.

The main wallet has one identity in every ledger, so merging would lose the
starting balance of the joining device. When a ledger is merged into a group
it was not in, its main wallet with a balance or operations is first set
aside as an ordinary wallet "Main Wallet (device name)" with all of them, and
the goals that counted it go on counting that one; an
empty one simply becomes the group's.

## Ledgers with a number

The ledger of a profile made after the first one has a number (`schema_meta.ledger_id`,
`docs/adr/0014-profiles.md`); older ledgers have none and never get one. Every request to a peer
carries it in `X-Ledgera-Ledger`. A device that has another ledger open answers `503` with
`{"code":"stopped","ledger":"other"}`: this build says that another profile is open there, an earlier
one that sync is being turned off. `POST /v1/pair` with `"ledgers": true` gets the number wrapped
like the group key (`wrapped_ledger`), and the joining ledger takes it. Without that field a numbered
group refuses with `409 insecure`, before a pairing attempt is spent. Tests: `sync/tests/p2p_ledgers.rs`.

`GET /v1/pair` also carries `group`, a hint that tells the group only to those who have its key. A
device that has that ledger in another profile stops there with `ledger_elsewhere`, before the code is
spent. When an old ledger gets a number after all (`docs/sync-relay.md`, "Ledgers"), it follows from the
group key: a device of the group that meets the number takes it, whichever of the two asked, and the
`renumbered` mark in the `503` is signed with the group key.

## Ledgers an older build cannot read

A row goes out with the lowest payload version that tells all of it
(`PAYLOAD_VERSION` in `schema.rs`), and a build that reads less pauses with
"update". A device that enters a group would hit that in the middle of the
first load, so it says what it reads before: `reads` in `POST /v1/pair`, in the
side of `/v1/ask` and in the cloud's `pair-request`. A host whose ledger needs
more (`SyncEngine::needs_version`) refuses with `409 insecure` and `needs`,
before a pairing attempt is spent or a question is shown. `insecure` is the
one answer builds without `needs` put as "update Ledgera on both devices";
a newer one reads `needs` and asks for an update here. Through the cloud an
older build can only be told `pair-reject` ("wrong code"), and the host's
Account card asks to update.

No `reads` counts as version 1. The first builds with `goal_sources`
(3.0.224, Android 0.1.35) do not send it either: they are refused as well when
they join such a group, though they could read it. Devices already in the
group are not asked.

## A copied ledger file

The app keeps an installation id in its user settings (not in the ledger)
and passes it to `sync_start` (`install_id`). The ledger records the first
one in `sync_state.install_id`. A file copied to another computer arrives
with another id and becomes a new device: a new device id and TLS
certificate, no paired devices (the group key stayed on the original). The
original keeps its identity.

## Locking

The sync lock serialises writes to this ledger only: ingesting edits,
applying one fetched or pushed page, saving a cursor. Requests to the peer
run without it, so two devices exchanging with each other at the same time
never wait on each other's lock. One exchange runs per peer at a time: the
user's "Exchange" and a notify wait for a running one, a background
exchange is skipped.

## The first load

A device whose cursor for a peer is 0 takes the peer's whole journal at once,
not page by page:

- **All or nothing.** The pages are downloaded and checked first, then written
  in one transaction (`intake::accept_load`, `SyncEngine::apply_load`), kept in
  memory until the commit so that the screens can read the ledger. A line
  that breaks leaves the ledger as it was and the cursor at 0; the next
  exchange starts over. The devices are paired by then, so the result of the
  pairing says `unfinished`. The screen offers "Retry" until the entries are
  there, and the first-launch wizard asks before it goes on without them; the
  ledger is then empty and in the group's base currency.
- **Pushed** (the tapping person gives their ledger): the pages wait in memory
  (`Stage`) and are written together with the last one. A sender silent for
  20 s loses its place: `409` with cursor 0, and it begins again.
- **`left`.** `GET /v1/changes` and `POST /v1/push` pages carry how many
  journal rows follow the page. An older build does not send it: its pushed
  pages are applied one by one, as before, and the size is unknown. An older
  build ignores the field.
- **"Cancel"** (`sync_cancel_load`) works on the device that takes a ledger,
  until the commit. A copy of the ledger file is kept next to it while a group
  is entered (`LedgerBefore`, `ledger.db.before-join`, with the same key when
  the ledger is encrypted) and is put back in one transaction, so the entries,
  the group and the paired devices are what they were, also after "Replace".
  The same copy is put back when entering a ledger given by another device
  fails half way.
  The waiting call fails with `load_cancelled`. When the person has made an
  entry meanwhile, putting the copy back would lose it: the device stays in the
  group then, with the load `unfinished`. While the group is entered and
  while the copy is put back, what the person saves waits
  (`hold_ledger_writes`), so that no entry falls between the look at the ledger
  and its return. The same copy is put back when
  entering the group fails half-way.
  The device then sends a signed `POST /v1/left` with the key of the group it
  has just been in, and the host takes it off its list. It is not sent when the
  device was in that group before. The host goes on listing it when it cannot be
  reached at that moment or its build does not know the request.
  From before the group is entered until the load is over, the device holds the
  lock of this peer, so an announcement heard meanwhile cannot begin the same
  load in the background. "Cancel" also stops the load whose percent is on the
  screen, whoever began it.
- **No waiting for the disk.** A commit waits for the disk several times.
  `ingest` writes nothing when the journal is complete, and the serving device
  notes what it has sent with the last page, not with every one.
- **Packed pages.** Changes sealed one by one do not compress, and a ledger of
  14 000 entries took 14 MB. `GET /v1/changes?...&packed=1` asks for the page
  compressed first and then sealed as a whole (`packed` in the answer, with an
  empty `changes`), about a tenth of that. The seal covers the page's place in
  the feed. A build that does not know `packed` ignores it and answers with
  single changes; one that does not ask gets them. Pushed
  pages are packed the same way, up to 500 changes each, when the receiver says
  `"packed": true` in its answer to `GET /v1/push`; an older one gets single
  changes, 200 at most.
- **Nothing goes back.** The push that follows a whole load leaves out the
  versions the load brought, whoever made them (`changes_unknown_to`). A
  device's own versions were never returned to it, but entries of a third
  device were, so the whole ledger travelled twice.
- **Percent.** Half for the download, half for the writing, both counted in
  changes, never by a timer; it does not go back (`p2p/loading.rs`). The
  sending side counts the pages the peer has taken. `sync_loading` gives it to
  the screens: nothing under way, size unknown, or percent.

`cargo run --release -p ledgera_engine_sync --example first_sync -- 5000`
measures it on made-up data. The first load through the cloud is packed and
written the same way ("The first load" in `sync-relay.md`); `--example
first_cloud_sync -- 5000 60 20` measures it over a line of 60 ms and 20 Mbit/s.

## Taking pages and ending an exchange

Pages asked from a peer, pages a peer pushes and pages from the cloud relay go
into the ledger through one module, `sync/src/intake.rs`. Before every page,
sent ones included, it asks under the sync lock whether the exchange may go
on: sync still runs, and the group key is the one the exchange began with. So
stopping sync waits for the page being written and nothing is written after
it; a revoke, leaving the group or a new key ends the exchange at once, and
the other device does not come back into the list. Pages taken before stay,
and the next exchange goes on from the same place. One page already on its way
to a device while it is revoked may still arrive. An exchange that ended
because the group changed is not reported as an error. A signed request that
was overtaken by the change gets `401`, one overtaken by a stop `503`.

On the network a page with a change that does not open is refused as a whole;
in the cloud feed such a change is skipped (see `sync-relay.md`).

## Special cases

- **Natural keys** get deterministic UUIDv5: the system wallet, tags and
  distribution items by name, subitems, asset snapshots (asset + date),
  monthly distribution snapshots and auto-generated mandatory payments
  (type, wallet, category, note, period, date — the storage's own
  "already generated" key). Rows with UNIQUE constraints that still collide
  are merged (smaller uuid wins, the other becomes an alias and a tombstone).
  Records are never merged by content: two identical manual records stay two.
- Auto-payment decisions (`mandatory_decisions`, one row per template and
  planned date) follow last-writer-wins with three exceptions: "paid" here is
  kept and re-published against a newer "skipped"; when both devices booked the
  date as different records, the later decision wins and the device whose record
  lost deletes it with a tombstone; a decision whose template is deleted is
  dropped, not parked. The first start with this table resets the peer cursors
  to 0, because a build without it skipped the decisions it received.
- **Commission markers** (`note = "[transfer:<id>]"`) travel as
  `[transfer-uuid:<uuid>]` and are mapped back to the local transfer id.
- **Delete of a still-referenced row** (wallet deleted on one device while
  the other added records to it) keeps the row and re-publishes it, so it is
  restored everywhere. Money never silently disappears.
- **A deleted asset** keeps its row and snapshots for the capital history, so its
  deletion travels as an edit (`assets.deleted_on`), not as a tombstone. A
  later edit of the asset on another device brings it back; a snapshot added
  there stays with the deleted asset. `assets.deactivated_on` travels the same way.
  An asset erased with its history is deleted as any other row, by tombstones.
  A build without these columns takes such an edit without the day. After its
  update it reads the journals of its peers once more and asks the others to
  send theirs to the cloud again (`asset_dates_read` in `sync_state`), and takes
  the day from the version it already holds: same stamp, no new edit, no
  replaced edit in the list. For that an asset with a day goes back to the
  author of its version too, which other changes do not.
- **Replaced local edits** (a peer's later version or deletion of a row this
  device edited last, made without seeing that edit) are kept for 30 days
  in `sync_conflicts`. Each journal entry carries `base`, the version its
  author had before the edit (sent inside the sealed payload); when it
  equals this device's version the peer saw it and edited on purpose, and
  nothing is listed. Versions from builds without `base` are listed as
  before. The card lists the newest 100 with the total, and handles all at
  once with "Keep all as is" (`sync_dismiss_all_conflicts`) and "Restore all
  mine" (`sync_restore_all_conflicts`: the newest lost version of each
  entry; those referring to deleted entries stay listed). The user can
  restore one: the old payload is applied again with a fresh stamp of this
  device, so it wins everywhere at the next exchange (refused when it refers
  to a row deleted since). A transfer comes back whole: with any of its lines
  the transfer, both its operations and the commission return as they were in
  that edit, and a line that was only merged follows the transfer. "Keep as is" sets `dismissed_at`.
- **Edits of different fields.** Each journaled record version keeps short
  hashes of its fields (`sync_entities.fields`, about 140 bytes) and the
  fields it changed relative to its base (`changed`, sent sealed with the
  change). Two versions of a record or a transfer made from the same base that changed
  different fields (one the amount, the other the category; tags count as
  one field) are merged on every device into the same row: the stamp is
  `<newer>~<older>`, which sorts after both, and the author is the newer
  one's. It goes to that author too, who knows only its own edit. Nothing is
  listed as replaced. Edits of the same field, chains of
  several unsynced edits and versions from older builds fall back to the
  newer version winning. Two edits that would leave a transfer in the wallet it
  comes from do too.
- **A transfer and its operations** are entries of their own, and each finds
  its version by itself: where the transfer was replaced, its commission may
  have been merged. A transfer changed on two devices without one seeing the
  other is noted (`transfers_to_settle` in `sync_state`), and at the end of the
  feed its operations take over what it says, as an edit of this device.
- **A clock put right.** The HLC never goes back, so after a clock that ran
  more than a day ahead every later edit would have a stamp that the peers
  hold back. Once a witness shows that the clock is right now (a peer that
  checked the time of a signed request, or the `Date` of the relay's answers,
  both within 5 minutes), entries stamped so get new stamps in the same order
  and the clock goes on from now (`clock_is_right`). Without a witness nothing
  changes: a clock that is behind looks the same from inside. A peer drops the
  held back version when a later one of the same author arrives.
- **New device:** `join` calls `join_existing_group`, so the group's versions
  of shared rows (system wallet, …) win over the new device's defaults. A
  device joining again a peer it already synced with (after a key change)
  only takes the new key.
- **The system wallet is never replaced by another row.** Restoring a backup
  edits it in place, so it keeps its uuid. Earlier builds deleted it and
  inserted a new one: their groups have a tombstone for the uuid every device
  starts with and a system wallet with another one. A joining device gives its
  own row that uuid (`take_group_system_wallet`) and skips the tombstone. The
  local id of the system wallet means nothing; look for `system = 1`.

## Errors

Whoever finds an error names its code there and then: `SyncError { code, detail }`
in `sync/src/error.rs`, one list (`ErrorCode`) for local-network and cloud sync.
The app shows its own words for the code (`settings/SyncErrorText.kt`; a code
without words does not compile) and never the detail, which is English and only
for diagnostics. In Kotlin a failed call is a `SyncException(code)`, and the
status and a peer's result carry the code as a field. "Sync failed" is left for
`other`: damaged data, a full disk, a request nobody understood.

Devices tell each other the code next to the text, as `{"error": "…", "code":
"wrong_code"}`. Builds before the field ignore it; their own answers are
understood by the text (`said_without_code`). The receiver turns the answer
into what it means from its side (`SyncError::from_peer`): the other device's
`stopped` is `peer_stopping`, its `not_paired` (or a `401` whose `group` is null)
is `peer_left`, its `update_app` is `peer_outdated`. An answer is not always
signed, so it only picks the words, never an action. Codes a peer has no
business sending count as `other`.

Network failures are
told apart by `io::ErrorKind`, never by the system's text (Windows words it
in the user's language): a silent or dropped connection is `unreachable`,
not a missing TLS.

## Discovery and the firewall

Discovery joins the multicast group on every IPv4 interface that is up and
sends announcements through one socket per interface, re-reading the list
every 30 s, so a VirtualBox, Hyper-V or VPN adapter on the default route no
longer hides the Wi-Fi. A paired device signs its announcements with the
group's auth key and a timestamp; an announcement that claims the group or
a paired device without a valid, fresh and newer signature is ignored (it
could otherwise redirect exchanges or push a real peer into backoff).

The per-user installer cannot add a firewall rule (no administrator
rights), and on Windows a dismissed firewall prompt blocks the ports. When
sync has run for a minute without hearing any device or reaching a paired
one, the card asks to allow Ledgera on private networks: UDP 53318
(discovery) and TCP 53319 (exchange).

The server serves at most 32 connections at once; more are closed at once
instead of getting a thread each.

## Security

- The group key (32 random bytes) never touches SQLite: Kotlin stores it in
  secure storage and passes it to `sync_start`; pairing returns it.
- HKDF-SHA256 derives the data (XChaCha20-Poly1305), index (HMAC entity id)
  and auth (request HMAC) keys. Entity id, HLC and tombstone flag are bound
  as AAD; the network sees only opaque ids and stamps.
- Requests are signed with a timestamp (±5 min) and a one-time nonce; the
  signature also covers the sender's `X-Ledgera-Device`, so a request cannot
  be passed off as another device's (and move that device's cursor).
- **Pairing:** the existing device shows a 10-character code (Crockford
  base32), valid 2 minutes and 5 attempts. The new device proves the code
  (Argon2id + HMAC) and receives the group key wrapped with the code key.
  Announcements say when a device accepts pairing, so the new device can
  list it.

## TLS (like LocalSend)

Payloads were already end-to-end encrypted; TLS hides the metadata (device
ids, entity ids, stamps, the pairing exchange) from the rest of the LAN.

- **Certificate.** Each device makes a self-signed ECDSA P-256 certificate
  the first time sync starts and keeps it in the ledger's `sync_state`
  (`tls_cert`, `tls_key`), next to the device id: the same on every
  platform, and the key protects only metadata. TLS 1.3 only, rustls with
  the `ring` provider (no cmake/NASM on Windows).
- **Pins.** `sync_peers.cert` holds each peer's SHA-256 fingerprint. A pinned
  peer is reached only with that certificate.
- **Pairing.** The guest binds the fingerprint it saw into its proof of the
  code (`pairing_proof_tls`: device id, host fingerprint, guest
  fingerprint) and sends its own fingerprint; the host checks the proof
  against its real certificate, so a machine in the middle fails it and
  spends one of the 5 attempts. Both sides pin each other. As an extra
  check the user compares a short fingerprint (`7F3A-91C2`, its first 32
  bits) shown next to the code on the host with the one the guest shows
  after joining; the host's is also always shown on the sync card.
- **Changed certificate** (reinstall, restored ledger, damaged key) or a peer
  with no pin yet (paired before TLS): before anything else the client asks
  signed `GET /v1/cert`; the answer, signed with the group key, must name
  the fingerprint this connection saw. Then it is pinned without asking the
  user. A stranger cannot sign it and is refused; the old pin stays.
- **TLS only.** Every request, pairing included, goes over TLS. The server
  peeks at the first byte of each connection: `0x16` (TLS handshake) goes
  to rustls; plain HTTP gets the public `GET /v1/info` and `426` ("update
  Ledgera on both devices", code `insecure`) for everything else. There is
  no plain fallback, so an unsigned `/v1/info` can no longer talk a device
  out of TLS. Builds before TLS cannot sync with this one.

## Limits

- One sync service per process (one open ledger).
- Leaving the group (`sync_leave_group`) does not change the group key and
  changes nothing for the others; the device forgets its key and peers, signs
  out of the cloud account and keeps its ledger.
- For a lost or given-away device there is "Revoke" (`sync_revoke_device`,
  also for a device known only from the cloud account): it forgets the
  device, moves this one to a new group key, returned to the app for
  secure storage, and signs the device out of the cloud account. Without a
  connection the key changes at once and the sign-out is repeated until it
  succeeds. There is no "Forget": a device that still holds the key would go
  on exchanging (ADR 0011). The revoked device keeps only the old key and gets
  nothing new. The other devices join again with a pairing code from this
  one: a 401 from a paired device carries its group hint, so they show
  `key_changed` ("join its group again") instead of a bare refusal. The new
  key is not handed to them automatically, because the revoked device holds
  the same old key and could not be told apart. A device that enters its own
  group again takes only the new key: the pairing answer lists fingerprints
  of the group's past keys (`past`), and the device recognises the one it
  holds. Its later edits win as in any exchange.
- Showing a pairing code without a key starts a group, except when the cloud
  account has other devices (`group_exists`): then the device joins one of
  them, or the person starts a new group by choice (`sync_start_group`).
- Without OS secure storage (Linux without `secret-tool`) the key is kept in
  memory only and pairing is lost on exit; it is never written to a file.
  The `.deb` depends on `libsecret-tools` for that reason. When a paired
  device starts without its key, the card asks to join the group again.
- Received changes that cannot be applied yet wait in `sync_pending`; the
  card shows how many, and names the cause when it is a device clock more
  than a day ahead.
- Two devices can each pay off the rest of a debt while apart: both
  payments stay. The Debts tab marks such a debt "Overpaid by" so the extra
  payment can be deleted.
- An edit dialog open while another device changes its entry says so and
  offers the new version (operations, transfers, debts); saving anyway
  replaces that change.
- The device name is the host name and cannot be edited yet (planned with
  the Android client). The UI polls the status every 2 s (the
  service answers from one kept connection); a push callback from Rust is
  left for mobile.

## Tests

```
cd rust/ledgera_engine
cargo test -p ledgera_engine_storage sync_metadata
cargo test -p ledgera_engine_sync --lib --test p2p_engine --test p2p_network
./gradlew :ledgera-ui:desktopTest --tests 'app.ledgera.bridge.RustSyncAdapterTest'
```

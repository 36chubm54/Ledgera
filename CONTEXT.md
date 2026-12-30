# Ledgera domain glossary

Terms that name seams in the code. Read before restructuring a module; add a term when a refactor introduces a concept that is not here.

## Storage

**Write unit**: one change to the database, as storage makes it. It is a single IMMEDIATE SQLite transaction (`storage/src/write_unit.rs`). The operation body says which **id sequences** it disturbed. The commit renumbers those sequences inside the same transaction, with sync change capture paused, and then drops the cached read connections. A failed body rolls back and leaves the cache alone. Nothing else in storage opens a transaction for writing or clears the read cache.
_Avoid_: "write connection", "transaction helper".

**Id sequence**: a table whose local integer ids are kept dense and ordered (`records`, `transfers`, `debts`, `mandatory_expenses`). This matches the legacy Python contract: ids are shown to the user (for example "transfer #N") and change after inserts back in time or deletes. Sync addresses rows by uuid, so renumbering is local only. Callers translate ids they inserted through the write unit's id maps.

**Read cache**: the per-thread map of open read connections keyed by database path (`with_cached_read_connection`). Only the write unit, and the Python bridge after its own writes, clear it.

**Ledger revision** (версия учёта): a number the engine advances after every commit that changed rows and after every page of changes received from another device (`storage/src/ledger_revision.rs`). It lives in process memory per database path, starts at 0 and is never stored or synced. The UI compares the revision (and the day) it read a screen at with the current one; a screen that shows an older one is out of date and reloads (ADR 0010). It says that something changed, not what.
_Avoid_: "changes counter", "dirty flag", "data version" (the file's own version number is `user_version`).

**Wallet funds** (средства кошелька): the rule that a wallet which may not go below zero stays at zero or above (`storage/src/wallet_funds.rs`). A change says what its records hold in each wallet before and after (`WalletMoney`); only a wallet it takes money out of is looked at. A written change that breaks the rule is refused and rolled back, a deletion is only warned about. Every new way to spend calls `ensure_funded` after writing its records and gets a row in the module's table of cases.
_Avoid_: a check of `allow_negative` against a balance anywhere else.

**Current total** (сумма по текущему курсу): a sum at today's rates together with the currencies it had to leave out because this device has no rate for them (`storage/src/current_rates.rs`). Rates do not sync, so a missing one is an ordinary state and not an error: the rest is counted, the figure is **incomplete** (неполная), and the screen or the exported file names the currencies. A figure of which nothing could be counted is shown as a dash, never as zero.
_Avoid_: refusing a screen because of a rate, multiplying by a rate anywhere else. Writing is another matter: a payment that needs a rate is refused without it.

**Record filter** (отбор): the conditions that say which records a list holds and a figure adds up (`storage/src/record_filter.rs`). The engine sends a figure together with its filter, so both come from the same conditions; a figure no filter can repeat has none and is not a link (ADR 0015).
_Avoid_: "query", "selection" (that is the ticked rows), conditions put together in Kotlin.

**Place** (место): what Back and Forward return to: the section, for the journal its record filter, how far the list was scrolled and the row it was left from (`shell/LedgerNavigation.kt`, ADR 0015). It lives in memory for as long as the ledger is open.
_Avoid_: "route", "URL", "screen" for it.

**Link key** (ключ связи): what names the operation, debt or template at the other end of a link (`storage/src/record_links.rs`, ADR 0015): the uuid, or `#` and the local id in a ledger that never synced. One with a local id is kept only together with the ledger revision it was read at: `current_row_key` gives the key of now (`storage/src/id_moves.rs`).
_Avoid_: "id" for it (local ids are renumbered).

**Open form** (открытая форма): an edit form of an existing entry while the ledger can change under it (`ui/OpenForm.kt`, ADR 0010). It holds the entry as the form last saw it and goes field by field: an untouched field takes the new value, a touched one keeps what was typed. A field changed on both sides is **disputed** (спорное поле), and only then the form asks. What cannot be split, such as an amount with its currency and rate, is one field.
_Avoid_: "conflict" for a disputed field (sync conflicts are about changes already saved).

**Open ledger** (открытый учёт): one ledger while the app has it open: the models of its screens, the order they start in, its sync, cloud and rates, the pause before an update and the closing (`shell/OpenLedger.kt`, ADR 0012). The window, the tray and the updater use it and know nothing about the order.
_Avoid_: "session", "engine" for the whole of it (the engine is what it works on), "profile" (a profile is a ledger the app can open).

**Profile** (профиль): a ledger the app can open, with what belongs to it outside the file: its name, colour and place in the archive (`profiles/src`, the list in `profiles.json`), its sync settings and group key (`runtime/ProfileSettings.kt`). One is open at a time. The **first profile** is the ledger from before profiles: it keeps its place and the old names of its settings (ADR 0014).
**Carrying over** (перенос) starts a new profile with the balances of the open one's wallets, without its history (`storage/src/carry_over.rs`).
The **archive** (архив) holds profiles that are only for viewing: the engine refuses to change their ledgers (`storage/src/view_only.rs`). Nothing in it opens by itself.
**In the cloud** (в облаке) is said of a profile, not of the device: the sign-in is shared by all profiles, taking part is each one's own choice (`ProfileCloudStore`).
The **ledger host** (`profiles/LedgerHost.kt`) puts one in the place of another.
_Avoid_: "account" (that is the cloud), "user", "workspace"; `DesktopProfile` / `-Dledgera.profile` is not one (it is a copy of all the app's data for tests).

## Protection

**Protection** (защита): the ledger file and its automatic copies are encrypted (`lock/LedgerProtection.kt`, ADR 0013). It is said of one ledger on one computer; sync does not carry it.
_Avoid_: "password" for it (only a copy can have one).

**Locked** (заперт): an encrypted ledger whose key this computer does not have at hand. The **ledger gate** (`lock/LedgerGate.kt`) stands before every opening and finds the key, or says that the ledger is locked.
_Avoid_: "closed" (a closed ledger opens by itself), "damaged".

**Ledger key**, **person key**, **recovery key** (ключ восстановления): the first encrypts one ledger file, the second opens the ledger keys of all profiles, the third opens the person key and is the only one a person sees (crate `vault`). The first two are in the system's password store; the recovery key is nowhere.
_Avoid_: "password" for any of them, "group key" (that is sync).

**Key file** (файл ключа): `<ledger>.key`, the ledger key and the person key wrapped for the recovery key. Without it the recovery key opens nothing.

**Protected copy** (защищённая копия): a `.ledgera` backup, sealed under a password, the ledger key or both (`storage/src/protected_backup.rs`).
_Avoid_: "encrypted backup" for a plain JSON one lying beside an encrypted ledger.

**Key agreement** (согласие ключей, `lock/RecoveryKeyAgreement.kt`): whether one recovery key opens both the encrypted ledger and its copy in the cloud, and what to do when it does not. It alone decides which side is behind; the cards show its answer. It compares **key ids** (the salt a copy is saved with), never keys.
_Avoid_: "key sync" (no key is ever sent).

**Ledger marks** (`LedgerMarks`): what the app remembers about a ledger file outside it, by its path: which key opened it last, when to remind of the recovery key, what a change left undone. No secrets.

## Sync

**Sync group** (группа синхронизации): the devices that hold one **group key** and so exchange one ledger, over the local network, through the cloud, or both. `sync/src/group.rs` is the only place that decides membership: starting a group, entering one, entering again after the key changed, revoking a device, leaving. The network and the relay ask it; the app only stores the key it returns (ADR 0011). The cloud account is not the group: signing in gives no key.
_Avoid_: "paired devices" for the group, "sync network", "account" for the group.

**Left out**: a device of the group that has not got its new key yet. Its ledger is still the group's, so it takes the key by a pairing code and is not asked to merge or replace.
_Avoid_: "unpaired" (that device has no key at all).

**Revoke** (отозвать): the only way to put another device out of the group. The group gets a new key, the device is signed out of the cloud account, and the old recovery key stops working. The other profiles follow when they are opened next (`sync_follow_revokes`).
_Avoid_: "forget", "sign out" for another device.

**Exchange position** (позиция обмена): how far this ledger's exchange with the cloud relay has come: how far into the relay's feed it has read, how far into its own journal the relay has, and what it still has to tell the others. Only `sync/src/relay/position.rs` reads and writes it; the rest of the relay code names events (another account, a newcomer, a new key). A **turn** is the stretch between two restarts: an answer to a request from an ended turn does not move the position.
_Avoid_: "cursor" for the whole of it (a cursor is one of its two places).

**Intake** (приём): taking a page of changes from another device into the ledger, whichever way it came: asked from a peer, pushed by a peer, or read from the cloud relay. The rules are in `sync/src/intake.rs`; the ways only deliver pages. Every step of an exchange on the ledger, sending included, needs a **permit**: sync still runs and the group key is the one the exchange began with.
_Avoid_: "import" (that is a file), "pull" for all of it (a pull is one of the three ways).

## Engine seam

**Money**: an amount in minor units (cents) together with its currency code. It crosses the UniFFI seam as `MoneyDto { minor, currency }` in every read DTO and lives in Kotlin as `app.ledgera.model.Money`. Kotlin shows it with `regionAmount()`, adds or compares only amounts of one currency, and uses `toDouble()` only for chart geometry and ratios. Write requests still send decimal text (ADR 0008). Rates and percentages are not Money.
_Avoid_: "amount string", "`*_minor` field next to a formatted amount".

# ADR 0013: An encrypted ledger

## Status

Accepted. Reading encrypted ledgers and encrypting them come out together in 3.0.0-beta.2. The
first plan was to publish reading one version earlier; instead, a ledger encrypted in beta.2 does
not open in 3.0.0-beta.1. To go back, turn encryption off first or restore a plain JSON copy.

## Context

The ledger is a plain SQLite file: whoever copies it reads it. Sync, the updater, backups, currency
rates and the dashboard each opened that file by its path, in fifteen places. A key that is lost
means a ledger that is lost, and the password store of the system does get lost: a new Windows
profile, a reinstalled Linux, a keyring that does not answer.

## Decision

- **SQLCipher**, through rusqlite's `bundled-sqlcipher-vendored-openssl`, behind the feature
  `encryption` of the storage crate. Only `kotlin_ffi` turns it on. The Python module and the relay
  stay on plain SQLite. It opens plain ledgers as before.
- **The file says what it is.** The header of a plain ledger is SQLite's; anything else of a
  ledger's size is encrypted. No setting can disagree with the file.
- **One door.** `storage::ledger_access::open_ledger` is the only place that opens a ledger; a test
  refuses `Connection::open` elsewhere. A key is given once, with `unlock_ledger`, and stays in the
  memory of the process until `lock_ledger`. Every other module still knows only the path.
- **Three keys** (crate `vault`). The *ledger key* is random and encrypts one file. The *person key*
  is random and opens the ledger keys of all ledgers of one person, ready for profiles. The
  *recovery key*, 24 characters to write down, opens the person key through Argon2id; it has the
  same form as the one of the cloud account.
- **`<ledger>.key`** lies beside the ledger: the ids of the ledger and the person, the salt and both
  wrapped keys. Without the recovery key it opens nothing. It is copied, moved and set aside
  together with the ledger.
- **The password store** holds the ledger key as `Ledgera.Ledger.<id>` and the person key as
  `Ledgera.Person.<id>`. Preferences remember which id was last opened at a path, so a lost `.key`
  file does not lock out a computer that still has the key. The recovery key is useless then, so the
  file is made anew: by itself from another encrypted profile, whose recovery key it shares, or with
  a new recovery key, which the card and a notice at every start ask for.
- **Conversion** writes an encrypted copy beside the ledger, checks it and renames it into place.
  A crash at any point leaves either the old ledger or the new one, whole. What it leaves beside
  them may be plain, so the app deletes `.converting` and `.restored` of every profile at the start,
  and a mark in the preferences brings it back to automatic copies and to copies of the updater that
  are still plain. The updater keeps those of an update that is not over: the way back needs them.
- **The ledger of a version that was taken back** (`<ledger>.from-update-<id>`) may have entries found
  nowhere else, so it is not deleted but encrypted with the keys of the ledger, with its own `.key`.
- **`LedgerGate`** (Kotlin, `lock/`, no Compose) stands before every opening: file, stored ledger key,
  person key, and only then the locked screen. That screen offers the recovery key, a backup, or a
  new ledger. A locked ledger is never deleted: it becomes `ledgera.db.locked-<time>` with its key
  file and its journal. The new ledger starts with sync off, without the group key and out of the
  cloud, or it would exchange with the group of the locked one. A mark set before the replacement
  finishes this at the next opening if the app ends in between. A backup is restored into `.restored`
  before the locked ledger leaves its place, so a start that finds only that file puts it there.
- **Turning it on and off** (`LedgerProtection`, `ProtectionViewModel` in `lock/`, the card on the
  Data page). The window closes the ledger, the change is made, and the ledger opens again, as after
  a restart. A save that has begun gets 30 seconds, as before an update; if it takes longer, nothing
  is changed. The key is put in the password store and read back before anything is written; then
  come `.key`, the encrypted copy, its check and the rename. Without a working password store the
  ledger cannot be encrypted: it would ask for the recovery key at every start. Turning it off
  needs only a confirmation, because the ledger is open already.
- **The recovery key is shown once** and confirmed by typing one of its groups. It is not saved into
  a folder of Ledgera, where it would lie beside the ledger it opens. If the cloud account has a
  recovery key already, the ledger takes the same one. After 30 days a notice asks once whether it
  is still at hand, and the card keeps asking until the key is checked or the reminder is turned
  off; the card can check the key at any time. A profile in the archive has no card and is not asked.
- **A new key** replaces all three keys. `.key` holds the old and the new wrapping until the renamed
  file is in place, and the gate tries both, so a crash in between locks nobody out. Copies made
  before keep the old key. The cloud gets the new key first, because the server is what fails most
  often. If the ledger then does not get it, a mark keeps the card saying so until a new key, or the
  key of the ledger entered in the account, makes them the same again. A key made while nobody is
  signed in leaves the opposite mark, one for all profiles: once the account answers and has a copy,
  its card asks for the key of the ledger.
- **Protected copies** (`storage/src/protected_backup.rs`, extension `.ledgera`) are the JSON backup,
  compressed and sealed with a random key. That key is wrapped under a password (Argon2id), under
  the ledger key, or both; with the ledger key goes the `.key` file of that moment, so the recovery
  key opens the copy on any computer. Restore looks at the contents, not at the extension.
  Automatic copies of an encrypted ledger are protected without a password, the ones already in
  `backups/` are encrypted in place, and the plain ones the updater kept are deleted.
- **A locked ledger does not fail an update.** The locked screen confirms the new version and never
  calls `reportFailedStart`: the previous version would not have the key either.

## Consequences

- `PRAGMA cache_size` must stay at 64 MB. With SQLCipher's default the first screen of a real
  31 MB ledger took 364 ms instead of 264; with 64 MB it takes 295.
- The library grows by 4 MB. The first build on Windows takes about 16 minutes instead of 4, because
  OpenSSL is compiled. It needs a native Perl (`OPENSSL_SRC_PERL`; the one in Git Bash does not work),
  and NASM in `PATH`: without NASM, AES runs without the processor's instructions.
- Encryption protects the file, not a running session: whoever is signed in to the system account
  gets the key from the password store.
- Exports (CSV, XLSX, PDF) and a copy saved as JSON are plain files; the dialog says so.
- The old plain file is deleted, not overwritten: on an SSD its traces may be recoverable for a
  while. The dialog says that too.
- A device of the same sync group is encrypted on its own; sync does not carry the setting.
- "Make a new key" reaches the ledgers of all profiles: see ADR 0014.
- To try the locked screen: `cargo run -p ledgera_engine_storage --features encryption --example
  encrypt_copy -- <ledger.db> <copy.db>`, then start the app with `--db-path <copy.db>`.

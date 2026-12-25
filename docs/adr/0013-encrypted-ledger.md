# ADR 0013: An encrypted ledger

## Status

Accepted. The first build reads encrypted ledgers; the button that encrypts one comes in the
next build, so that nobody has a ledger their previous build cannot open.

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
  file does not lock out a computer that still has the key.
- **Conversion** writes an encrypted copy beside the ledger, checks it and renames it into place.
  A crash at any point leaves either the old ledger or the new one, whole.
- **`LedgerGate`** (Kotlin, `lock/`, no Compose) stands before every opening: file, stored ledger key,
  person key, and only then the locked screen. That screen offers the recovery key, a backup, or a
  new ledger. A locked ledger is never deleted: it becomes `ledgera.db.locked-<time>` with its key
  file and its journal. The new ledger starts with sync off and signed out of the cloud, or it would
  at once exchange with the group of the locked one.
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
- Backups and exports are still plain files. Protected copies come with the encryption button.
- "Create a new key" will have to reissue the `.key` file of every ledger of the person. It is not
  designed yet.
- To try the locked screen: `cargo run -p ledgera_engine_storage --features encryption --example
  encrypt_copy -- <ledger.db> <copy.db>`, then start the app with `--db-path <copy.db>`.

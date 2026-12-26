# ADR 0014: Profiles

## Status

Accepted. This version has the list of profiles and the settings of each. Switching, creating,
carrying wallets over, the archive and the cloud follow; until then the app opens the first profile.

## Context

A person who moves to another country starts to count in another base currency and wants to keep
the old ledger. The base currency of a ledger cannot change: every operation stores its amount in
it. So one installation has to open several ledgers. Sync settings, the group key and the days
before a distribution is frozen existed once per user of the computer. With two ledgers in one
currency, a shared group key would have mixed them.

## Decision

- **A profile is a ledger file**, not a column in one. Its currency, sync group and encryption key
  are its own, and nothing in the queries of the engine changes.
- **The first ledger stays where it is**: `v3/ledgera.db`, profile id `main`. Others lie in
  `v3/profiles/<id>/ledgera.db`, the id is 32 lowercase hex digits. An update moves no files, and an
  earlier version still finds its ledger.
- **The folders are the truth, `v3/profiles.json` describes them**: name, colour, the date of
  archiving, the last one opened. A lost or damaged list is put together again from the folders, and
  the damaged one is kept as `profiles.json.damaged`. An entry whose ledger is gone is not shown but
  stays in the file. Reading writes nothing. A list of a newer format is read only.
- **The crate `profiles`** owns the list; Kotlin reaches it through `profile_*` in UniFFI. It opens
  no ledger, so it works before there is an engine or a key.
- **`ProfileSettings`** (Kotlin) is what belongs to one profile outside its ledger: sync on or off,
  automatic sync, a discarded group key, the group key itself, the days before a distribution is
  frozen. The first profile reads the names from before profiles, so its sync group survives the
  update; the others have a preferences node `profiles/<id>` and `Ledgera.Sync.GroupKey.<id>`.
- **Shared by all profiles**: the theme, language, region, tray, keys of rate providers, the cloud
  sign-in, and the id of the installation.
- `--db-path` opens a ledger outside the list, with the settings of the first profile, as before.
- `-Dledgera.profile` is a separate thing, a copy of all the app's data for tests. Profiles lie
  inside it.

## Consequences

- One profile is open at a time. A closed one does not sync or remind of payments.
- Names, colours and the archive are of this computer and do not sync.
- After the list is lost, profiles have no names until they are read from the ledgers, which will
  hold them too once profiles can be created.
- Every new setting needs a decision: the user's, or the profile's and then in `ProfileSettings`.

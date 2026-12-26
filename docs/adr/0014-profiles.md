# ADR 0014: Profiles

## Status

Accepted. Done: the list of profiles, the settings of each, creating an empty one and switching.
Carrying wallets over, the archive, deleting and the cloud for other profiles than the first follow.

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
- **`LedgerHost`** (Kotlin) keeps one ledger open and puts another in its place: the old one stops
  its sync and rates, waits for begun writes and closes its file before the next one goes through
  `LedgerGate`. It outlives the ledger, as do `ProfilesViewModel` and the tray. When the next one
  does not open, the previous one comes back and the update is not blamed: only the first opening
  after the start may bring the previous version back. At the start no other profile opens by itself.
- **A new profile is built aside**, in `profiles/.new-<id>`, set up and encrypted there. Renaming the
  folder is the moment it exists; what a crash leaves behind is removed at the next start. It is
  encrypted when the open one is, with a ledger key of its own behind the same person key.
- **A ledger has a number** (`schema_meta.ledger_id`): none for ledgers from before profiles, for
  good, and a random one for the ledger of a new profile. A device that joins a group takes the
  number with the group key. Requests carry it (`X-Ledgera-Ledger`), and a device with another ledger
  open answers `503` with `"ledger":"other"`, which earlier builds read as "being turned off". A
  build that does not send `"ledgers": true` at pairing cannot join a numbered group.
- **The name is in the ledger too** (`schema_meta.profile_name`), so a lost list gets it back.
- **One recovery key per person**. A new one is given to the open ledger; its `.key` notes which
  person key it replaced, so the `.key` files of the closed ones follow without opening them, now or
  at a later start. Each closed ledger gets a new key of its own when it is opened next. The old
  person key stays in the password store until no profile needs it.
- **An update copies every ledger**, the open one checked, the others as they lie, and `profiles.json`.
- **Shared by all profiles**: the theme, language, region, tray, keys of rate providers, the cloud
  sign-in, and the id of the installation.
- `--db-path` opens a ledger outside the list, with the settings of the first profile, as before.
- `-Dledgera.profile` is a separate thing, a copy of all the app's data for tests. Profiles lie
  inside it.

## Consequences

- One profile is open at a time. A closed one does not sync or remind of payments.
- Names, colours and the archive are of this computer and do not sync.
- After the list is lost, the name of an encrypted profile comes back when it is opened next.
- The cloud keeps one ledger per account, the one without a number. In another profile the Account
  card says so, and a new recovery key is made in the first profile while the account is signed in,
  because the cloud copy of the group key opens with it.
- All profiles of an installation have one device id. A data folder copied whole to another computer
  gives each of its ledgers a different new one.
- Every new setting needs a decision: the user's, or the profile's and then in `ProfileSettings`.

# ADR 0014: Profiles

## Status

Accepted. Done: the list of profiles, the settings of each, creating one
(empty, with the wallets of the open one, from a backup, or out of a sync group), switching, the
archive, deleting, and the cloud for every profile.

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
- **Carrying wallets over takes balances, not history** (`storage::begin_with_carry_over`). The old
  ledger is only read. A wallet begins with its balance now, in its own currency; the person can
  correct it first, and a balance below zero becomes zero, because an opening balance cannot be
  negative. The first chosen wallet becomes the system one. Rates are worked out from those of the
  old ledger, and one it lacks is asked for: when only the new base currency is unknown to it, one
  rate is enough for all. They are kept as a refresh (`carried_over`), not as rates set by hand, so
  the next refresh replaces them. Debts and auto payments are not carried.
- **Carried tags stay without operations**: tags that no operation has are removed after each
  change, except those up to the id in `schema_meta.carried_tags`. Restoring a backup replaces the
  tags and clears the mark.
- **A backup can become a profile**: it is read with the key of the open ledger, or a password or
  recovery key, and gets a ledger number of its own, so it does not sync with the devices of the
  ledger it was made from.
- **An archived profile is only for viewing**, and the engine sees to it, not the buttons
  (`storage::view_ledger`). While such a ledger is open, `write_unit` refuses every change and each
  connection has `PRAGMA query_only`, which also stops what does not go through it, such as sync.
  The window hides the buttons that change something. An archived ledger does not sync, refresh
  rates, freeze months or ask about payments, and is never opened by itself, at the start either.
- **The schema of an archived ledger is still brought up to date** when it is opened, or a later
  version could not read it. When that is due, a copy goes first to
  `backups/ledgera-archive-before-update.db` beside it. Encrypting the ledger deletes that copy.
- **The archive is a date in the list**, so putting a profile there and back changes nothing in its
  ledger. At least one profile stays outside.
- **Deleting needs a copy first**: it is written to a file the person chooses, outside the data of
  the app, and read back; without it nothing is deleted. Renaming the folder to `profiles/.old-<id>`
  is the moment the profile is gone, and what a crash leaves is removed at the next start. Then go
  its keys, its settings and the person key when no other profile needs it. Other devices of its
  sync group keep their ledgers.
- **The first profile cannot be deleted**, only archived: earlier versions and the updater look for
  its file.
- **A ledger has a number** (`schema_meta.ledger_id`): none for ledgers from before profiles, and
  a random one for the ledger of a new profile. An old ledger gets one only when its place in the
  account is taken by another old ledger and the person starts a new group: the number follows from
  the group key, so the devices of that group work it out by themselves. A device that joins a group takes the
  number with the group key. Requests carry it (`X-Ledgera-Ledger`), and a device with another ledger
  open answers `503` with `"ledger":"other"`, which earlier builds read as "being turned off". A
  build that does not send `"ledgers": true` at pairing cannot join a numbered group.
- **The name is in the ledger too** (`schema_meta.profile_name`), so a lost list gets it back.
- **One recovery key per person**. A new one is given to the open ledger; its `.key` notes which
  person key it replaced, so the `.key` files of the closed ones follow without opening them, now or
  at a later start. Each closed ledger gets a new key of its own when it is opened next. The old
  person key stays in the password store until no profile needs it.
- **An update copies every ledger**, the open one checked, the others as they lie, and `profiles.json`.
- **The cloud keeps every ledger under its number**, in one account. The sign-in belongs to the
  installation, whether a profile takes part is its own (`ProfileMemory.inCloud`): the first one
  does after signing in, a new one when the box in its window is ticked, as it is when the open
  profile takes part. Leaving a group turns the cloud off for that profile, and the device signs out
  when no profile outside the archive uses the cloud any more. Only the open profile exchanges.
- **A ledger of a group can become a new profile** (`profile_draft_join`): by the code of a device on
  the network or of the account, or from the recovery key. The draft takes the group's number, key
  and base currency before it gets its place in the list. A group whose ledger is here already is
  refused before the code is spent, and that profile is offered instead, out of the archive too.
- **One recovery key opens all profiles of the account.** Each has a copy of its own on the server,
  with its name and currency inside the sealed part. On a new computer the key shows them all and
  the person chooses; the open ledger, when it waits for its group, takes its own one.
- **The ledger and the cloud keep one recovery key** (`RecoveryKeyAgreement`). A copy names its key by
  its salt: saving again with the same key keeps the salt, so another device sees a change without
  knowing the key and without a change of the server. The app remembers the id its ledgers agree
  with, bound to the person key, so a new key ends what was known. A change is marked before it
  is sent, then goes to the cloud, then to the ledger. When the answer is lost, the person is told
  to keep both keys, and the ids tell later which one the cloud has. Whenever the two differ, one
  window takes the key the person keeps and moves the other side to it; a key that opens neither
  changes nothing. Until the keys were compared once on a computer, nothing is said. A profile
  beside an encrypted one makes no key of its own. Builds before this one take a new salt at each
  save, so after them the question may come though the key is the same.
- **A revoke reaches every profile.** The devices revoked are kept in one list of the installation,
  with a number each, and a profile remembers how far it has followed it. A closed one gets a new
  group key at its next opening, before its sync starts. Its other devices then pair again.
- **What closed profiles need to say is kept outside their ledgers** (`ProfileMemory`): the number
  and the currency, as the last sync saw them. It is what a new recovery key and the check "already
  here" go by without opening the ledgers.
- **Shared by all profiles**: the theme, language, region, tray, keys of rate providers, the cloud
  sign-in, and the id of the installation.
- `--db-path` opens a ledger outside the list, with the settings of the first profile, as before.
- `-Dledgera.profile` is a separate thing, a copy of all the app's data for tests. Profiles lie
  inside it.

## Consequences

- One profile is open at a time. A closed one does not sync or remind of payments.
- Names, colours and the archive are of this computer and do not sync.
- After the list is lost, the name of an encrypted profile comes back when it is opened next.
- A build from before this joins only the ledger without a number, and keeps exchanging it.
- Erasing one profile from the cloud and the list behind the recovery key need a relay newer than
  0.1.1. An older one still exchanges every profile; then the key opens only the first one there.
- A profile that is never opened again keeps its old group key: a revoked device can still read what
  was sent with it, but gets nothing new, because a closed profile sends nothing.
- All profiles of an installation have one device id. A data folder copied whole to another computer
  gives each of its ledgers a different new one.
- Every new setting needs a decision: the user's, or the profile's and then in `ProfileSettings`.

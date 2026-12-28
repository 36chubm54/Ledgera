# ADR 0010: The engine reports that the ledger changed

## Status

Accepted

## Context

Every Kotlin tab shows numbers read from the same ledger, so a change made on one tab can make
all of them out of date. Which screens to reload was written down in six places: after a sync
round, after a currency refresh, after a wallet change, after an import or restore, on F5 and
on a new day. Each list was kept by hand and each was a little different. Saving an operation
was on none of them: Dashboard, Budget, Analytics and Distribution kept the old numbers until
F5. A new screen, or a new way to change the ledger, had to be added to every list, and
nothing failed when it was not.

## Decision

- The engine says that the ledger changed. A **ledger revision** advances after every write
  unit commit that changed rows and after every page of changes applied from another device.
  It is a counter in process memory per database path; it is never stored or synced.
- There is one signal, "the ledger changed", without topics. Which screens an operation
  touches (tags, limits, debts, balances) is a business rule, and a second copy of it in the
  UI would go stale the way the lists did.
- `RustEngineAdapter` reads the revision after every engine call and publishes it as
  `LedgerSource.ledgerRevision`. No screen reports its own changes.
- `LatestLoad` remembers the version (revision and day) its data was read at.
  `LedgerRefresh` reloads the open tab at once and a hidden one when it is opened. A tab whose
  version did not change opens without reading the database.
- An automatic reload is quiet: no loading state, no disabled buttons; dialogs, drafts,
  filters, selection and messages stay. If it fails, the old numbers stay, it is tried again
  after a few seconds, and only the second failure is shown.
- An edit form stays open too, and follows its entry field by field (`ui/OpenForm.kt`): what
  nobody touched here takes the new value, because saving the old one would undo the other
  device's change in silence. It asks only when both changed the same field. A window whose
  entry was deleted closes and says so. A save reads the ledger again first if it is out of date.
- A built report is a document the user asked for, so it is not replaced: a line says that the
  ledger has changed, with a button that builds it again.
- While the window is hidden in the tray, only the number of waiting payments follows the
  ledger.

## Consequences

- A new write path needs nothing in the UI, as long as it goes through the write unit. A new
  screen implements `LedgerScreen` and is added to one map in `OpenLedger` (ADR 0012).
- Reading a screen must not write: a read that commits changes would make that screen reload
  again and again. A test in `kotlin_ffi` holds this.
- A change on one tab reloads the open tab even when it does not concern it. That is one
  extra read, and cheaper than a wrong number.
- Changes that another program writes into the ledger file are not seen. F5 still reads
  everything again.
- Future reviews should not propose topics for the signal, or screens that tell each other
  what to reload, without a measured cost.

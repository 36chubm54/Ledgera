# Ledgera domain glossary

Terms that name seams in the code. Read before restructuring a module; add a term when a refactor introduces a concept that is not here.

## Storage

**Write unit**: one change to the database, as storage makes it. It is a single IMMEDIATE SQLite transaction (`storage/src/write_unit.rs`). The operation body says which **id sequences** it disturbed. The commit renumbers those sequences inside the same transaction, with sync change capture paused, and then drops the cached read connections. A failed body rolls back and leaves the cache alone. Nothing else in storage opens a transaction for writing or clears the read cache.
_Avoid_: "write connection", "transaction helper".

**Id sequence**: a table whose local integer ids are kept dense and ordered (`records`, `transfers`, `debts`, `mandatory_expenses`). This matches the legacy Python contract: ids are shown to the user (for example "transfer #N") and change after inserts back in time or deletes. Sync addresses rows by uuid, so renumbering is local only. Callers translate ids they inserted through the write unit's id maps.

**Read cache**: the per-thread map of open read connections keyed by database path (`with_cached_read_connection`). Only the write unit, and the Python bridge after its own writes, clear it.

**Ledger revision** (версия учёта): a number the engine advances after every commit that changed rows and after every page of changes received from another device (`storage/src/ledger_revision.rs`). It lives in process memory per database path, starts at 0 and is never stored or synced. The UI compares the revision (and the day) it read a screen at with the current one; a screen that shows an older one is out of date and reloads (ADR 0010). It says that something changed, not what.
_Avoid_: "changes counter", "dirty flag", "data version" (the file's own version number is `user_version`).

## Engine seam

**Money**: an amount in minor units (cents) together with its currency code. It crosses the UniFFI seam as `MoneyDto { minor, currency }` in every read DTO and lives in Kotlin as `app.ledgera.model.Money`. Kotlin shows it with `regionAmount()`, adds or compares only amounts of one currency, and uses `toDouble()` only for chart geometry and ratios. Write requests still send decimal text (ADR 0008). Rates and percentages are not Money.
_Avoid_: "amount string", "`*_minor` field next to a formatted amount".

# Architecture Guide

This document keeps the technical map of the project outside the compact release-oriented `README.md` / `README_EN.md`.

It is intended for contributors who need to understand where logic lives, how the runtime is composed, and which modules usually change together.

## 1. System Overview

The application is a Tkinter desktop app backed by SQLite at runtime.

At a high level:

1. `main.py` starts the GUI
2. `bootstrap.py` validates and prepares runtime storage
3. `gui/tkinter_gui.py` builds the application shell and delegates runtime/startup/status/tab lifecycle work
4. `gui/controllers.py` exposes app-level operations to the UI
5. `app/use_cases_pkg/*` and `services/*` implement business flows
6. `infrastructure/sqlite_repository.py` and `storage/sqlite_storage.py` persist runtime data

Supported business areas include:

- records, transfers, wallets
- tags and record-tag assignments
- budgets
- debts and loans
- monthly distribution
- strategic assets and goals
- runtime UI preferences, theming, and localization
- desktop shell layout and themed widget composition
- analytics, reports, and audit
- import / export / backup / migration

## 2. Layer Map

| Layer | Purpose | Main modules |
| --- | --- | --- |
| `domain` | Immutable entities, enums, validation rules, report DTOs | `records.py`, `tags.py`, `wallets.py`, `budget.py`, `debt.py`, `asset.py`, `goal.py`, `reports.py`, `audit.py`, `validation.py` |
| `app` | Use cases, application contracts, and orchestration | `use_cases_pkg/*`, `data/*`, `importing/*`, `runtime/*`, `currency/*`, `services.py` |
| `services` | Focused business subsystems and read-only engines | `import_service.py`, `importing/*`, `analytics/*`, `planning/*`, `portfolio/*`, `support/*` |
| `infrastructure` | Runtime repository implementation | `sqlite_repository.py`, `repositories.py` |
| `storage` | Low-level persistence adapters and schema bootstrap | `sqlite_storage.py`, `json_storage.py`, `base.py` |
| `gui` | Tkinter presentation layer | `tkinter_gui.py`, `controllers.py`, `runtime_coordinator.py`, `startup_coordinator.py`, `status_bar_coordinator.py`, `tab_lifecycle.py`, `tabs/*`, `exporters.py`, `importers.py`, `tooltip.py`, `logging_utils.py`, `ui_theme.py`, `i18n.py`, `ui_dialogs.py` |
| `utils` | Format-specific helpers and shared technical helpers | `backup_utils.py`, `import_core.py`, `csv_utils.py`, `excel_utils.py`, `pdf_utils.py`, `charting.py`, `backup/*`, `export/*`, `spreadsheets/*`, `finance/*`, `records/*` |
| `tests` | Regression, contract, and integration-like coverage | `test_*` modules across all subsystems |

Current implementation note:

- the table above describes the intended ownership boundaries
- application-side repository capabilities are now expressed through `app/data/protocols.py`
- the desktop runtime still depends primarily on `infrastructure/sqlite_repository.py` as the only fully featured backend for preferences, audit, analytics, planning, and shell-facing workflows
- treat JSON storage and other adapters as narrower persistence backends, not as drop-in replacements for the full runtime feature set

### Rust engine bridge

`rust/ledgera_engine` is the v3 Rust workspace. It is loaded by Python only through
`bridge.ledgera_bridge`, which performs environment gating, extension loading, and
capability checks for the PyO3 `ledgera_core` module.

Current rules:

- `LEDGERA_ENABLE_RUST_CORE=1` enables Rust-backed bridge loading
- `LEDGERA_FORCE_PYTHON_FALLBACK=1` forces Python fallback and wins over the enable flag
- Python remains the owner of public service APIs, dataclasses, GUI/controller contracts, user-facing validation, and fallback paths
- Rust surfaces exchange primitive payloads only: `int`, `float`, `str`, `bool`, `dict`, and `list`
- seam-level logs are diagnostic only and must not include full DB paths, descriptions, tags, amounts, or financial payloads

### Kotlin Desktop track

`kotlin/ledgera-ui` is the Kotlin Compose Multiplatform Desktop client track
for v3. It is intentionally parallel to the Tkinter application during beta:
Tkinter remains the primary production UI, while Kotlin grows from the first
Operations screen toward full Desktop feature parity over Rust UniFFI.

Current Kotlin/Rust contract:

- `rust/ledgera_engine/kotlin_ffi` owns the UniFFI-exported `LedgeraEngine`
  facade used by Kotlin
- generated bindings live under the Kotlin package `app.ledgera.engine`
- handwritten Kotlin adapter code lives under `app.ledgera.bridge` to avoid
  namespace collisions with generated UniFFI code
- the crate `profiles` keeps the list of ledgers the app can open, and Kotlin
  `runtime/ProfileSettings.kt` the settings of each; `profiles/LedgerHost.kt`
  keeps one of them open and switches; an archived one is opened through
  `storage/src/view_only.rs`, where nothing can change it.
  `runtime/ProfileMemory.kt` (`OpenProfileGroups`) tells the sync and the account of the open
  one about the groups of the others: see
  `docs/adr/0014-profiles.md`
- Kotlin calls Rust through `RustEngineAdapter`; ViewModels depend on grouped
  capability interfaces such as runtime status and operations instead of the
  full native adapter
- `AppShellViewModel` owns the open Settings page and engine status/error state
  for the Kotlin Desktop shell; `LedgerNavigation` owns the open section, the way
  from a figure to its records and the Back/Forward history. Which records a
  figure adds up is one filter from the engine (`storage/src/record_filter.rs`):
  see `docs/adr/0015-places-and-record-filter.md`
- `PlaceTransition` moves one place into another by the side it lies on. A phone
  shows the sections of "More" as tabs (`MORE_SECTIONS`); turning them adds no
  history. The list of Settings pages is a place of its own there
- every form and filter picks a wallet with `WalletSelector`: a bottom sheet on a
  phone, a list under the field in a wide window
- the current Kotlin shell exposes all 9 roadmap sections, while Operations
  supports standalone `income` and `expense` record listing, creation, update,
  delete, tag replacement, basic wallet/date/type filters, and base-currency
  transfer creation/editing/deletion with optional base-currency commission
  records, safe delete-all and selective-delete flows for Operations-owned
  standalone/generated mandatory records, transfers, and debt-linked cashflow
  rows, and CSV/XLSX import/export for Operations-owned standalone, generated
  mandatory, transfer, and debt-linked records
- Operations create/edit dialogs also use a persistent fixed tag palette stored in
  `tags.color`; Rust assigns first-free colors and validates manual assignments,
  while the existing CSV/XLSX row contract remains unchanged
- Kotlin Settings supports wallet listing, active base-currency wallet
  creation/deletion, and read-only AuditEngine v2 report runs through
  Rust/Kotlin UniFFI; wallet edit, runtime currency, sync, updater controls,
  audit repair actions, and migrations remain separate beta.1 slices
- Kotlin Debts uses Rust/Kotlin UniFFI for debt/loan listing, selected payment
  history, base-currency debt/loan creation with Rust-owned linked cashflow
  rows, payment registration, write-offs, close-by-payment flows, debt-card
  deletion, and payment deletion; debt import/export and debt-card editing
  remain separate beta.1 slices
- Kotlin Mandatory uses Rust/Kotlin UniFFI for template listing, creation,
  update, deletion, delete-all, add-to-records, auto-pay confirmation, and
  previewed CSV/XLSX replace-import/export. `.xls`, JSON backup/export,
  current-rate import, and wallet creation from import remain outside the
  beta.1 Mandatory slice.
- Kotlin Reports now uses a Rust-owned reporting contract for inclusive period
  generation, opening balances, wallet/category/tag filters, fixed/current
  totals, monthly/category/tag breakdowns, and overlapping debt summaries.
  CSV, XLSX, and PDF are export-only from the generated report; Reports does
  not introduce a second import contract.
- Debts payment, write-off, and close actions keep remaining-balance validation,
  linked cashflow row writes, debt payment inserts, and debt status updates in a
  single Rust storage transaction; closing an already closed debt remains
  idempotent to match the Python legacy contract
- Debts deletion preserves the Python legacy contract: deleting a debt card
  removes the card and payment history while preserving linked operation rows as
  standalone records, and deleting a payment can optionally remove its linked
  cashflow row
- Kotlin Operations rejects transfer-linked and debt-linked record edits at the
  Rust storage boundary; transfer-linked mirror rows are grouped into one
  transfer journal row with source/target wallet direction and transfer-level
  editing/deletion through modal dialogs; selective delete and delete-all can
  remove debt-linked cashflow rows, deleting the matching `debt_payments`
  history row and restoring debt remaining/status when such history exists;
  unsupported linked rows are preserved and reported as skipped; CSV/XLSX import
  uses a previewed replace flow over Operations-owned standalone
  records/transfers/debt-linked rows, remaps `debt_payments.record_id` for
  same-database debt-linked round-trips, rejects debt-linked rows whose debt
  card/source record/history contract cannot be verified, and exports transfers
  as aggregate `type=transfer` rows; XLSX export mirrors the Python/Tkinter records `Data`
  sheet contract and shares reusable Rust CSV and Excel tabular utilities for
  later tabs; transfer list parity, `.xls`/JSON import/export, current-rate
  import, and full inline editor keyboard parity remain separate beta.1 slices
- Rust storage normalizes `records.id`, `transfers.id`, and `debts.id` after
  Kotlin-facing write/delete paths that can create gaps, remapping dependent
  rows such as record tags, transfer links, debt payment links, and debt-linked
  operation rows inside the same transaction; every storage write runs in one
  write unit (`storage/src/write_unit.rs`): an IMMEDIATE transaction where the
  operation names the id sequences it disturbed, and the commit renumbers them,
  then drops the cached read connections. `storage/src/lib.rs` keeps the
  shared types and connection helpers; the operations live in `wallets`,
  `records`, `transfers`, `operations` (bulk deletion), `mandatory`,
  `currency`, `tags`, `tabular_io` (CSV/XLSX), `renumber` and `dates`
- transfer commissions are represented as standalone expense records adjacent
  to the transfer, so commission amount/category edits use standalone
  operation editing rather than a separate transfer-level commission contract;
  deleting the transfer also deletes its commission marker records
- wallet balances exposed to Kotlin include both wallet initial balance and
  record delta
- Kotlin does not create production databases implicitly; manual smoke testing
  needs an existing SQLite ledger database with at least one active wallet
- the Gradle Desktop gate is `:ledgera-ui:desktopJar :ledgera-ui:desktopTest`
  and CI runs it through the executable `gradlew` wrapper

Deferred Kotlin scope:

- all 9-tab Desktop feature parity is the beta.1 target
- analytics, dashboard, budget, distribution, wallet edit, runtime settings,
  sync, updater, transfer list parity, remaining import/export slices, and
  broader operations workflows still need Rust UniFFI capability wiring before
  beta.1 parity can be claimed
- iOS, CRDT sync, and Tkinter deprecation remain later beta/RC milestones

### Android client

`kotlin/ledgera-android` is a Gradle build of its own, so the desktop build needs
neither the Android SDK nor its plugins. It has no copy of the UI:

- `ledgera-ui/src/commonMain`: screens and view models, compiled for both
- `ledgera-ui/src/jvmShared`: the engine adapters, added to both platforms as a
  source folder
- `ledgera-ui/src/androidMain`: what only Android does; `src/desktopMain` is its
  counterpart
- `:shared` compiles these and turns the SVG icons into vector drawables, which
  Compose needs on Android; `:app` builds the Rust engine with the NDK and packs
  the APK

The version of the Android client counts from 0.1.0, apart from the desktop one.
Released builds are `app.ledgera`, trial ones `app.ledgera.debug`, side by side with
a ledger each. The key of releases stays with the person who releases the app:
`assembleRelease` without it leaves an unsigned APK, which
`kotlin/ledgera-android/signing/sign-apk.ps1` signs on their computer.
Secrets are encrypted with a key of the Android Keystore (`AndroidSecretStore`).
The engine cannot read the certificates of the system there, so the app hands
them over before the first request (`trust_root_certificates`).

Profiles work as on the desktop: both platforms share `ProfileLedgerOpener` and
`ProfileMemory` in `jvmShared` and add only where keys and settings are kept
(`AndroidProfileSettings`: the first profile has the names from before profiles, the
others have their id at the end). The first ledger is `ledger.db` there, not the
`ledgera.db` the engine expects, so `RustProfiles` is told its place. The copy made
before a deletion is written privately, copied to the chosen document and read back;
only then the profile goes (`SaveTarget`). A round in the background is for the
profile that was open last.

Sync and the cloud run while the app is in front. In the background Android may
pause the process at any moment, so on return `OpenLedger.wake()` exchanges at
once instead of waiting out timers and pauses after failures. Announcements of
other devices arrive only while the app holds a Wi-Fi multicast lock: it does so
in front, or in a round in the background, and with sync on.

About once an hour `JobScheduler` starts `BackgroundService`, in a new process when
the app is closed. It opens the ledger, runs `OpenLedger.backgroundRound()` for 40
seconds and lets the phone sleep; a locked ledger is left alone. `AndroidBackground`
schedules it while "Work in the background" is on and there is something to do: sync
or notifications. The notifications are those of the desktop tray (`TrayNotices`);
what was announced is kept in the settings, because the process does not outlive a
round. Notifications are off until the person turns them on, which asks for the
permission of the system. `-Pledgera.relayServer=https://…` gives the build a
cloud server, as on the desktop.

### Runtime currency configuration

`CurrencyService` treats runtime currency/provider settings as persisted application policy layered on top of the repository-owned accounting base currency.

Current contract:

- `base_currency` remains a repository-owned concern after bootstrap
- runtime updates to `display_currency`, provider mode, provider selection, API key, auto-update, and refresh interval are persisted before the in-memory runtime is reconfigured
- failed config persistence must not leave partially applied runtime currency state in memory
- `exchange_rate_api_key` should be persisted through OS-backed secure storage rather than plaintext `currency_config.json`
- env var `LEDGERA_EXCHANGE_RATE_API_KEY` is now the primary runtime override, while `FINACCOUNTING_EXCHANGE_RATE_API_KEY` remains a compatibility fallback rather than the preferred default persistence path

Automatic refresh compatibility:

- `refresh_backend` accepts `python`, `rust`, and `shadow`; Python remains the default until the parity gate is complete, and `LEDGERA_FORCE_PYTHON_FALLBACK=1` always wins
- Rust stores provider observations in `currency_rate_snapshots` and refresh diagnostics in `currency_refresh_runs`; the manual `currency_rates` table remains authoritative for the same effective date, and the rate with the newer date wins otherwise
- UniFFI exposes refresh requests/results/status, provider statuses, and snapshots without changing the existing manual rate CRUD methods
- a Kotlin `CurrencyRefreshCoordinator` owns cancellation and serializes automatic/manual refresh calls; it is intentionally independent from the existing manual rate editor
- old databases and legacy JSON cache values remain usable because historical operation rates are never recalculated and snapshot storage is additive

## 3. Key Runtime Flows

### 3.0 Resource and runtime path ownership

The desktop runtime now distinguishes packaged read-only resources from mutable user data through a shared path contract in `app_paths.py`.

Current rules:

- packaged resources such as `gui/assets/icons`, `locales`, and `db/schema.sql` resolve from the bundle resource root
- mutable runtime files such as `finance.db`, currency config/cache, and backup output resolve from a user-scoped data directory
- in Windows packaged mode, that mutable runtime state is expected to live under `AppData\Ledgera`, not inside the install tree
- in Linux packaged mode, mutable runtime state is expected to live under `XDG_DATA_HOME` or `~/.local/share/Ledgera`, not inside the AppImage mount, extracted bundle, or `/opt/Ledgera` install tree
- startup now performs a best-effort migration from legacy `FinAccountingApp` runtime roots into the new `Ledgera` runtime root before opening SQLite-backed state
- dev checkouts still resolve runtime files from the source tree unless an explicit override is provided
- updater downloads are treated separately from the general source-tree dev contract and resolve to a dedicated Windows `AppData\updates` cache even in source mode

Packaging note:

- the checked-in `Ledgera.spec` builds the main `PyInstaller --onedir` app bundle
- `Ledgera.linux.spec` builds the Linux `PyInstaller --onedir` bundle that is then wrapped into `Ledgera-linux.AppImage` and Linux `.deb` / `.rpm` system packages
- the current Linux GUI contract distinguishes `system-package`, `AppImage`, and source runtime: `deb` / `rpm` packaged Linux stays on native `ttk.Combobox` popdowns by default with guard logic, while `AppImage` and source-mode Linux can fall back to the app-managed compatibility popup path for problematic selector flows
- Linux tag autocomplete follows the same split: `AppImage` and source-mode Linux can use the custom popup path, while `deb` / `rpm` packaged Linux, Windows, and other non-Linux runtimes stay on native `ttk.Combobox` behavior
- `migrate_json_to_sqlite.py` and `migrations/migration_002_rename_amount_kzt_to_base.py` are shipped inside that bundle as raw Python utility scripts rather than separate executable tools
- the Windows release workflow can optionally sign `Ledgera.exe` and the installer if certificate secrets are configured; otherwise the release remains unsigned
- the Windows installer-facing brand and bundled executable are now both `Ledgera`: setup artifacts are emitted as `Ledgera-<version>-setup.exe`, and the packaged executable is `Ledgera.exe`
- the Linux release workflow smoke-builds the AppImage and system-package paths on PRs and publishes `Ledgera-linux.AppImage`, `.deb`, and `.rpm` artifacts on tagged releases
- Linux system packages install the read-only bundle into `/opt/Ledgera`, expose `/usr/bin/ledgera`, and register a desktop entry plus icon through standard system paths
- Linux package metadata is now owned by `packaging/linux/appstream_metadata.json`; `nFPM` package description is rendered from the same source, and the resulting metadata is validated in CI through `appstreamcli --pedantic`
- Linux package/AppStream display identity and internal bundle paths are now both `Ledgera`; migration safety is handled through runtime data-root and credential fallback logic instead of keeping the old internal bundle name
- `GNOME Software` may still omit license details or release notes for locally installed third-party packages even when the package ships valid AppStream metadata; this has been observed to differ between Ubuntu GNOME and Fedora GNOME

### 3.0.1 Application update flow

The Kotlin desktop client has its own updater in `rust/ledgera_engine/updater`: see `docs/updater.md`.
The rest of this section is about the frozen Tkinter build.

The desktop app now has a packaged-runtime updater surface in `Settings`.

Current flow:

- `gui.tabs.settings.update_section` initiates the check and download UX
- `gui.controllers.FinancialController` exposes the thin updater facade to the UI
- `services.support.app_update.AppUpdateService` queries GitHub Releases, applies prerelease-aware release filtering, selects the runtime-matching asset, and streams the download to the updater cache
- `gui.shell.windowing.window.launch_installer_and_exit(...)` performs the final installer/package handoff after user confirmation

Design rules:

- updater logic is separate from currency `auto_update`
- the running app only checks and downloads; it does not patch binaries in place
- packaged updater runtimes persist a downloaded-update state in `schema_meta` so the primary CTA can survive restart as `Install update`
- cleanup of downloaded installer/package artifacts is deferred until the next successful launch of the target-or-newer version
- Windows still delegates the real update to the installer, while packaged Linux delegates it to a terminal-launched package-manager command
- packaged Linux `.deb` / `.rpm` runtime is the only Linux environment with in-app update download/handoff support in this wave
- packaged Linux updater selects artifacts via the install-root `.linux-package-kind` marker and never guesses `.deb` vs `.rpm` heuristically
- Linux package handoff runs through a supported terminal executable and a terminal-kept-open `sudo apt install ...` / `sudo dnf install ...` command, not through `xdg-open` or direct package-manager execution in the app process
- terminal chooser startup now waits until the dialog becomes viewable before applying the modal grab, which avoids the Linux/Wayland-style `grab failed` path seen in packaged runs
- Linux terminal spawn arguments are now terminal-specific rather than shared across the whole supported list; the current mapping distinguishes `GNOME Terminal` / `Ptyxis`, `GNOME Console`, `Tilix`, `QTerminal`, `Xfce Terminal`, `MATE Terminal`, and `x-terminal-emulator`-style wrappers
- terminal handoff now also preflights the required package manager (`apt` / `dnf`) before spawning the terminal UX
- local Linux package smoke verification can now validate `--deb` and `--rpm` independently, and missing tooling is surfaced as an explicit verification error rather than a raw subprocess traceback
- source-mode Windows/Linux and `AppImage` remain explicit manual-release-page paths rather than pretending to support in-app installation
- stable builds ignore GitHub prerelease releases, while prerelease builds can see newer prereleases and then transition to the final stable release

### 3.1 Startup

- `main.py` launches the app
- `bootstrap.py` prepares runtime SQLite state
- `storage/sqlite_storage.py` initializes schema and compatibility migrations
- `gui/tkinter_gui.py` creates the main window shell
- `gui.startup_coordinator.DeferredStartupCoordinator` may run post-startup maintenance after the first window paint

Important startup concerns:

- SQLite integrity and schema readiness
- JSON export/backup synchronization
- OneDrive-aware export timing and WAL/SHM coherence
- applying saved runtime theme/language preferences before shell build
- applying shell-wide theme styling to cards, tables, canvases, and popdown controls
- optional currency refresh
- auto-application of mandatory payments
- early reconciliation of persisted updater install/cleanup state before the full shell build
- staged post-startup refresh sequencing plus early keyboard-focus restore so the main shell becomes interactive before slower refresh passes complete
- deferred GUI work and safe `after(...)` scheduling through `gui.runtime_coordinator.UiRuntimeCoordinator`
- eager build of `Infographics` and `Operations`, with the remaining tabs composed lazily on first activation
- online-mode status refresh through `gui.status_bar_coordinator.StatusBarCoordinator`
- lazy tab build and rebuild routing through `gui.tab_lifecycle`

### 3.2 Creating or Editing Financial Data

Typical path:

`GUI tab -> FinancialController -> use case / service -> SQLiteRecordRepository -> SQLiteStorage`

This remains the practical runtime path even after the recent contract cleanup:

- upper layers use narrower repository protocols where possible
- the main app runtime is still composed around the SQLite repository as the concrete provider of those capabilities
- contributors should read `app/data/protocols.py` as the application-facing contract surface and `infrastructure/sqlite_repository.py` as the concrete runtime implementation behind it

Examples:

- operations and transfers are initiated through the `gui.tabs.operations` package, with the implementation split across `core/` and `support/`
- debts/loans are initiated through `gui.tabs.debts`
- assets/goals are initiated through `gui.tabs.dashboard`
- theme/language preference changes are initiated from the app shell and persisted via `app.runtime.preferences`

### 3.3 Reports and Analytics

There are three main read-only analytics layers:

- `BalanceService` — balances and net worth
- `MetricsService` — rates, category summaries, tag coverage, month summaries
- `TimelineService` — month-by-month historical aggregates

The Rust engine provides optional analytics paths beneath those Python services.
Runtime ownership remains Python-first: callers keep using
`MetricsService`, `TimelineService`, and the analytics controller facade, while
`bridge.ledgera_bridge` loads the PyO3 `ledgera_core` extension only when the
Rust feature gate is enabled and the required symbols are available.

Current Rust analytics contract:

- `MetricsService` can delegate savings rate, burn rate, category aggregates,
  tag aggregates, tag coverage, monthly summaries, and period snapshots to
  `rust/ledgera_engine/storage`
- `TimelineService` can delegate monthly cashflow, cumulative totals, and
  net-worth monthly deltas to Rust while Python still reconstructs public
  dataclasses and keeps currency conversion ownership
- the analytics tab can use a compact `AnalyticsRefreshSnapshot` for the GUI
  refresh path, but it falls back to existing per-method calls when a controller
  does not expose the snapshot method
- `LEDGERA_FORCE_PYTHON_FALLBACK=1` must keep the Python path fully usable for
  tests, local development, and safe rollout
- Rust analytics reads are read-only; schema changes, migrations, and writes
  remain outside this Rust path
- seam-level bridge and service logs can report backend selection, fallback, and
  elapsed timing for diagnostics, but not full query payloads or local DB paths

Benchmarking note:

- `tools/bench_alpha2_analytics.py` measures the GUI-like analytics refresh
  path and prints the installed extension timestamp before timing so stale
  `ledgera_core` wheels are visible before interpreting results
- analytics speedup evidence depends on running against a freshly built and
  installed wheel, not just modified Rust sources in the checkout

Report UI uses:

- `gui.tabs.reports`
- `gui.tabs.reports.core.*`
- `gui.tabs.reports.support.*`
- `services.analytics.report.ReportService`

Export uses:

- `gui/exporters.py`
- `utils/csv_utils.py`
- `utils/excel_utils.py`
- `utils/pdf_utils.py`

Current report/export contract:

- statement-style report views and exported statement rows are ordered newest first, with `record.id` used as the same-day tie-breaker so the effective ordering contract is `date + record.id`
- export headers are localized through shared report-export i18n helpers
- base-amount columns explicitly include the actual base code, for example `Amount (KZT)` / `Сумма (KZT)`
- localized statement exports must stay compatible with the generic import parser, not only with direct `report_from_*` helpers
- Linux export popup helpers must treat app-level focus loss as a real close condition so custom popup surfaces do not survive after app switching
- Kotlin beta.1 Reports exports use English presentation labels and a fixed five-column Transactions statement (`Date`, `Type`, `Category`, `Amount (BASE)`, `Tags`); Rust owns CSV width consistency, XLSX sections, and PDF rendering while Reports import remains out of scope
- Rust PDF statement export uses an A4 landscape layout with an Overview, separate Operations and Transfers sections, repeated headers, Unicode-safe amount formatting, and metadata; it consumes the same fixed/current `ReportResult` snapshot as CSV/XLSX

### Money and transfer semantics

Services that calculate income, expense, or cashflow totals must identify transfers structurally through `transfer_id`, not by checking whether the category label equals `Transfer`.

Current tag-specific behavior:

- `services.analytics.report.ReportService` builds tag-aware grouped export payloads
- `services.analytics.metrics.MetricsService` provides tag coverage aggregates for analytics
- export helpers treat tag grouping as overlapping coverage, not as an additive partition of expenses

### 3.4 Import / Backup / Migration

Main application import entry:

- `FinancialController.import_records(...)`
- `app.importing.support.run_import_transaction(...)`
- `services.import_service.ImportService.import_file(...)`
- `FinanceService.get_import_capabilities()`

Low-level backup helpers:

- `utils.backup_utils.export_full_backup_to_json(...)`
- `utils.backup_utils.import_full_backup_from_json(...)`

Migration entry:

- `migrate_json_to_sqlite.py`

Important details:

- dry-run and real import share the same validation pipeline
- readonly snapshots require `force=True`
- imported JSON/CSV/XLSX payloads should be treated as untrusted input, with file-size guardrails and explicit validation before persistence
- JSON full backups can contain extended runtime entities such as budgets, debts, assets, goals, and distribution payloads
- partial `JSON` imports are section-aware and should not treat omitted sections as implicit deletion
- debt-aware imports must preserve `records.related_debt_id` and `debt_payments.record_id` links across normalization and bulk replace paths
- JSON repositories are compatibility backends: they preserve record-tag assignments during full restore, but standalone tag metadata rollback is not a first-class runtime contract there the way it is in SQLite
- generic CSV/XLSX import is expected to accept localized report exports as statement files and strip presentation rows such as report titles, opening balance, subtotals, and final balance
- compatibility logic in `storage/sqlite_storage.py` protects older SQLite databases during schema initialization
- rollback-safe import orchestration lives in `app/importing/support.py`
- payload parsing, replacement, execution, and mandatory-template paths are split across `services.importing.*`

### 3.5 Security posture

Current practical security model:

- runtime data lives in a user-scoped platform data directory, separate from the installed binaries
- SQLite data, JSON backups, and exported reports remain plaintext files at rest in the Tkinter app; the Kotlin client can encrypt the ledger with SQLCipher and protect its JSON backups (`rust/ledgera_engine/vault`, `storage/src/{ledger_access,ledger_encryption,protected_backup}.rs`, Kotlin `lock/`): see `docs/adr/0013-encrypted-ledger.md`
- uninstall removes installed files or bundles, but not user data in the platform data directory
- recommended host protections are OS-level (full-disk encryption, account password, trusted-machine-only use), not custom application crypto (Tkinter app)

### Repository compatibility notes

The SQLite repository remains the authoritative runtime backend for `schema_meta`, including `base_currency`.

The JSON compatibility repository supports full dataset replacement for backup and restore scenarios. In that path it now preserves top-level tag metadata, including:

- tag color
- usage count
- last-used date

## 4. Subsystem Map

### 4.1 Records / Wallets / Transfers

Core modules:

- `domain/records.py`
- `domain/wallets.py`
- `domain/transfers.py`
- `infrastructure/sqlite_repository.py`
- `storage/sqlite_storage.py`

These form the base event history used by reports and analytics.

### 4.1.1 Tags

Core modules:

- `domain/tags.py`
- `utils/records/tags.py`
- `infrastructure/sqlite_repository.py`
- `storage/sqlite_storage.py`

This subsystem is responsible for:

- normalizing tag names and validating invalid inputs such as numeric-only tags
- storing tag metadata (`color`, `usage_count`, `last_used_at`)
- maintaining `record_tags` assignments for operation records
- exposing tag search/list/rename/delete/color APIs to controllers and UI

### Application package boundaries

`app` now uses direct package-local imports across `use_cases_pkg`, `data`, `importing`, and `runtime` instead of top-level compatibility facades. This keeps the application surface explicit while avoiding wrapper-module drift.

Current scope:

- tags are attached to `records` only
- transfers, budgets, assets, goals, and debts are not tagged as standalone entities
- tag analytics and tag budgets build on top of record-tag assignments

This area also owns the most sensitive import/relink logic:

- repository-level bulk replacement through `replace_records_and_transfers(...)`
- preservation of explicit imported IDs where required
- remapping of debt-linked records during import normalization

### 4.2 Budgets

Core modules:

- `domain/budget.py`
- `services/planning/budget/`
- `gui/tabs/budget/`

Budgets are date-ranged limits with live execution tracking.

As of the current working tree, the subsystem supports:

- `scope_type="category"`
- `scope_type="tag"`

Tag budgets reuse the same pace/forecast pipeline, but their spend queries are resolved through `record_tags` rather than direct category predicates.

`BudgetService` has an optional Rust-backed BudgetEngine write path. Python
keeps date parsing, scope/tag normalization, positive limit validation,
`Budget` / `BudgetResult` reconstruction, and forecast/status assembly. Rust
owns selected atomic SQLite mutations and read helpers for budget
create/list/delete/update-limit/replace, overlap checks, and spent-minor
calculation when the bridge is enabled.

The beta.1 Kotlin Budget screen uses the Rust/Kotlin UniFFI BudgetEngine for
the same category/tag scope, mandatory-expense inclusion, overlap, pace, and
forecast semantics. Full JSON backup/restore is also exposed through the
Rust/Kotlin bridge: budgets are part of the atomic full-database snapshot,
with preview validation and compatibility for legacy category-only rows. No
standalone CSV/XLSX Budget contract is introduced.

### 4.3 Debts and Loans

Core modules:

- `domain/debt.py`
- `services/planning/debts/`
- `gui/tabs/debts/`
- `utils/finance/debt_report.py`

This subsystem links debt payments to cashflow records and affects net worth and report exports.

`DebtService` has an optional Rust-backed DebtEngine write path. Python keeps
wallet lookup, balance checks, payment validation, record semantics, and
`Debt` / `DebtPayment` reconstruction. Rust performs the atomic SQLite write
for debt/loan creation, cash payment, write-off, payment deletion, debt
deletion, row replacement, and history reads when the bridge is enabled.
Debt-created cashflow records are the only record writes intentionally included
in this Rust path because they must stay atomic with debt/payment rows.

### 4.4 Mandatory Expenses

Core modules:

- `domain/records.py`
- `app/use_cases_mandatory.py`
- `services/importing/mandatory_support.py`
- `gui/tabs/mandatory/`

This subsystem owns reusable mandatory-payment templates, add-to-records flows, startup auto-application, and the dedicated `Mandatory` desktop tab introduced during the final `2.0.0` GUI cleanup wave.

The beta.1 Kotlin Mandatory track exposes live template CRUD, add-to-records,
auto-pay confirmation, and CSV/XLSX template migration through Rust/Kotlin UniFFI
without a Kotlin-to-Python runtime bridge. Rust storage owns validation, wallet
checks, generated `mandatory_expense` records, duplicate prevention for
auto-pay, atomic replace-import, template id normalization, Excel styling, and
cache invalidation. Kotlin owns only screen state, fast form validation, modal
confirmation, file-picker dispatch, preview confirmation, and Toast feedback.
Mandatory `.xls`, JSON backup/export, current-rate import, and wallet creation
from import remain out of this beta.1 slice.

### 4.5 Distribution

Core modules:

- `domain/distribution.py`
- `services/planning/distribution/`
- `gui/tabs/distribution/`

This subsystem calculates monthly net-income allocation and supports frozen snapshot rows.

`DistributionService` has an optional Rust-backed DistributionEngine write
path. Python keeps public models and validation helpers, while Rust can own
item/subitem CRUD, structure replacement, monthly payload reads, frozen-row
operations, freeze/unfreeze checks, and history reads through atomic SQLite
operations.

### 4.6 Assets / Goals / Dashboard

Core modules:

- `domain/asset.py`
- `domain/goal.py`
- `domain/dashboard.py`
- `services/portfolio/assets.py`
- `services/portfolio/goals.py`
- `services/analytics/dashboard.py`
- `gui/tabs/dashboard/`

This subsystem adds a strategic wealth-management layer above the transactional ledger.

### 4.7 Audit

Core modules:

- `domain/audit.py`
- `services/analytics/audit/`
- `app/runtime/audit.py`

Audit is intentionally read-only and validates runtime integrity without mutating data.

`AuditService` has an optional Rust-backed AuditEngine v2 batch path. The Rust
path returns the same ordered 15-check finding contract as the Python
implementation, including OK findings. Python still owns
`AuditReport`, `AuditFinding`, `AuditSeverity`, GUI dialogs, and
`FinancialController.run_audit()`. Rust audit remains strictly read-only and
does not run migrations, repair actions, or cache writes.

### 4.7.1 Local Sync

Core modules:

- `services/sync/service.py`
- `gui/controllers_pkg/delegates.py`
- `rust/ledgera_engine/sync`

Local sync currently provides the first Desktop-to-Desktop MVP for instances on
the same LAN.

Current sync contract:

- `SyncService` exposes start/stop/status, peer discovery, and one-shot push
- `FinancialController` exposes the same sync operations to GUI/controller callers
- Rust sync uses newline-delimited JSON over TCP plus lightweight UDP discovery
- only standalone `records` rows are synchronized: `transfer_id IS NULL`,
  `related_debt_id IS NULL`, and type is `income` or `expense`
- remote records are inserted as new local IDs; duplicate detection uses
  canonical fingerprint counts so repeated pushes skip records already present
  on the receiver without collapsing distinct identical records in one inbound
  batch
- transfers, debt-linked records, mandatory templates, budgets, distribution,
  tags, assets, goals, updates, deletes, conflict resolution, CRDT, cloud relay,
  credentials, and pairing UI are out of the current sync scope
- if discovery is enabled and the UDP discovery port cannot be bound, daemon
  startup fails instead of reporting a listening but undiscoverable instance

### 4.7.2 Local-network P2P sync (beta.1 engine slice)

Core modules: `rust/ledgera_engine/storage/src/sync_metadata.rs`,
`rust/ledgera_engine/sync/src/p2p/`, `rust/ledgera_engine/kotlin_ffi/src/sync_ffi.rs`,
`app.ledgera.bridge.LocalSyncEngine`.

Kotlin's sync path, replacing the alpha MVP for the v3 client: full-ledger
sync with uuid identity, HLC last-writer-wins per row, a deletion journal,
pairing and end-to-end encryption. Sync metadata is opt-in per ledger, and
Rust id renumbering pauses change capture. The alpha MVP above stays for the
Python bridge. Details: `docs/sync-p2p.md`.

### 4.8 Import / Backup Reliability

Core modules:

- `app/importing/support.py`
- `services/import_service.py`
- `services/importing/models.py`
- `services/importing/payload_support.py`
- `services/importing/replace_support.py`
- `services/importing/execution_support.py`
- `services/importing/mandatory_support.py`
- `utils/backup_utils.py`
- `backup.py`
- `bootstrap.py`
- `infrastructure/repositories.py`

This subsystem is responsible for:

- payload parsing and `json_sections_present` awareness
- tag-aware import/export of `tags` and `record_tags`
- capability negotiation via `ImportCapabilities`
- rollback-safe import transactions
- strict separation between app-level transaction orchestration and service-level import handlers
- corruption quarantine and save-failure handling for JSON repositories
- startup export discipline for SQLite, especially on OneDrive-managed paths

### 4.9 Runtime UI Preferences

Core modules:

- `gui/ui_theme.py`
- `gui/i18n.py`
- `gui/tkinter_gui.py`
- `gui/ui_dialogs.py`
- `gui/controllers.py`
- `app/runtime/preferences.py`

This subsystem is responsible for:

- light/dark theme palettes and runtime palette switching
- persisted language/theme preferences stored in SQLite schema metadata
- live rebuilding of shell strings and theme-aware widgets/dialogs
- keeping Tk styling, localized strings, and shell state synchronized during runtime preference changes

Current implementation note:

- persisted runtime preferences require schema-meta support, which is currently provided by the SQLite runtime repository

It also owns the shared desktop-shell design primitives:

- spacing tokens and card-style section composition
- Treeview zebra-striping and palette-aware list/table styling
- shell-level theme application for `Canvas` and Combobox dropdown widgets

Tag-heavy UI also lives close to this layer:

- operations tag entry with suggestions and color selection
- analytics tag coverage mode
- tag-aware report filters

### 4.10 Desktop Shell Layout

Core modules:

- `gui/tkinter_gui.py`
- `gui/shell/*`
- `gui/ui_theme.py`
- `gui/runtime_coordinator.py`
- `gui/startup_coordinator.py`
- `gui/status_bar_coordinator.py`
- `gui/tab_lifecycle.py`
- `gui/tabs/operations/`
- `gui/tabs/debts/`
- `gui/tabs/mandatory/`
- `gui/tabs/settings/`

This subsystem is responsible for:

- composing the main shell, status area, notebook, and tab containers
- keeping tab layouts visually consistent through shared card helpers and spacing tokens
- coordinating shell rebuilds when runtime theme/language state changes
- surfacing shell-owned updater handoff actions without embedding updater network logic into the shell itself
- applying redesign conventions across form-heavy and table-heavy tabs
- isolating background polling, deferred startup, status refresh, and lazy tab lifecycle outside the main shell class
- keeping first paint responsive by deferring charts/budget/distribution refresh work until after the shell becomes interactive
- ensuring Tk-heavy popup managers and widget helpers cancel pending `after(...)` callbacks on teardown so shutdown and test flows do not leak orphaned callbacks

Current implementation note:

- `gui/tkinter_gui.py` is now treated as a composition shell, while `gui/shell/*` owns most shell-specific lifecycle, status, notebook, refresh, preferences, records, and startup orchestration
- major tab implementations now live under dedicated `gui/tabs/<tab_name>/` packages with direct package entrypoints and internal `core/` + `support/` ownership
- the `Settings` tab now uses a multi-panel layout where wallets stay full-width, while currency settings, updater, backup, and audit are composed as separate card sections
- keep new feature details out of `gui/tkinter_gui.py`: tab-specific and shell-policy behavior should continue to land in `gui/tabs/*` or `gui/shell/*`

### 4.11 Hotkeys

Core modules:

- `gui/hotkeys.py`
- `gui/tkinter_gui.py`
- `gui/tabs/operations/`
- `gui/tabs/reports/`
- `gui/tabs/analytics/`
- `gui/tabs/budget/`
- `gui/tabs/debts/`
- `gui/tabs/mandatory/`

`gui.hotkeys` is the single registration point for application-wide shortcuts. `register_hotkeys(app)` binds the global sequences once per `FinancialApp` instance, while handlers resolve the active tab and the latest tab binding objects at event time.

Important design rules:

- hotkeys are bound at the shell level, not inside individual tabs
- actions are executed only when the matching tab is active
- destructive or input-conflicting shortcuts also check current focus and skip when focus is inside `Entry`, `Combobox`, or `Text`
- the design is compatible with lazy tab build and `_reset_tab_bindings()` because handlers read current `app._*_bindings` references on each keypress
- packaged startup should not rely on Tk modifier-state masks alone for `Ctrl` / `Ctrl+Shift` shortcuts; the binding sequence itself is the stable source of truth across packaged Windows runs

### 4.12 Currency Provider System

Core modules:

- `app/services.py`
- `domain/currency.py`
- `infrastructure/currency_providers.py`
- `infrastructure/currency_aggregator.py`
- `currency_config.json` + OS-backed secret storage for API credentials

This subsystem is responsible for:

- preserving the public `CurrencyService` adapter interface used by application services and UI
- fetching exchange rates through ordered providers instead of a single hardcoded RSS implementation
- building provider chains through `CurrencyProviderRegistry` and `ProviderBuildContext`
- routing `KZT`-base online refresh through `NBKProvider`, then `ExchangeRateProvider`, then `StaticProvider`
- optionally enabling `CBRProvider` for `RUB`-base or explicit provider-order configurations
- keeping offline defaults and cached rates available when online providers fail
- exposing a whitelist-aware `display_currency` selector instead of blindly surfacing every cached currency code

`CurrencyService` has an optional Rust-backed currency core below the Python
service contract. Rust currently handles safe deterministic helper behavior:
currency-code normalization, rate selection, provider-order decisions, and
default-rate derivation. Python still owns provider HTTP requests, API keys,
runtime config persistence, cache files, and user-facing service contracts.

Provider hierarchy:

- `NBKProvider` parses the National Bank of Kazakhstan RSS feed and remains the primary source for `KZT`
- `CBRProvider` parses the Rambler mirror of the Central Bank of Russia rates table and exposes `RUB`-base rates for environments where direct `cbr.ru` access is blocked
- `ExchangeRateProvider` normalizes `USD`-base JSON quotes from [ExchangeRate-API](https://www.exchangerate-api.com/) into the app's target base currency
- `StaticProvider` returns hardcoded defaults and never performs network I/O

Configuration model:

- `provider_order` overrides the whole chain explicitly when present
- otherwise `provider_mode` chooses between `fallback_provider` and `commercial_fallback_provider`
- `exchange_rate_api_key` should resolve from OS-backed secure storage first, with env var `LEDGERA_EXCHANGE_RATE_API_KEY` as the primary override path and `FINACCOUNTING_EXCHANGE_RATE_API_KEY` as legacy compatibility fallback
- `display_currency_whitelist` constrains which codes appear in the status-bar switcher
- `auto_update` and `update_interval_minutes` control recurring rate refresh while online mode is enabled
- first-run setup may seed the initial provider/display config through a dedicated GUI wizard, but `base_currency` remains a bootstrap-only choice that is persisted into SQLite `schema_meta`

Aggregation rules:

- `CurrencyAggregator` tries providers in configured order and logs fallback when a provider raises `ProviderFetchError`
- successful non-static provider results are cached to `currency_rates.json`
- static fallback still yields a safe result, but cached rates take precedence when available

## 5. Data Model Overview

Main SQLite tables:

- `wallets`
- `records`
- `tags`
- `record_tags`
- `transfers`
- `mandatory_expenses`
- `budgets`
- `debts`
- `debt_payments`
- `distribution_items`
- `distribution_subitems`
- `distribution_snapshots`
- `assets`
- `asset_snapshots`
- `goals`

Important data-model notes:

- money values often use dual storage: human-readable values plus exact `*_minor`
- multicurrency storage is now two-layered: `base_currency` lives in `schema_meta` and defines persisted `amount_base` / `limit_base` values, while `display_currency` is a runtime-only presentation choice in `CurrencyService`
- records may reference `transfer_id` and `related_debt_id`
- debt, asset, and goal data affect read-only wealth calculations
- tag groups are overlapping coverage views, not mutually exclusive accounting partitions
- schema/bootstrap compatibility must be preserved for older SQLite databases
- full-backup payloads may omit sections intentionally, so import code must distinguish "section absent" from "section present but empty"

## 6. Change Patterns

When adding a new domain concept, the usual sequence is:

1. Add immutable domain models and validation
2. Extend SQLite schema and storage/repository mapping
3. Add service and/or `app/use_cases_pkg/*` logic
4. Expose it through `FinancialController`
5. Wire it into a tab or export flow
6. Add tests across domain, service, controller, and integration paths
7. Update `README.md`, `README_EN.md`, and `CHANGELOG.md`

When changing import/export behavior, review together:

- `app/importing/support.py`
- `services/import_service.py`
- `services/importing/models.py`
- `services/importing/payload_support.py`
- `services/importing/replace_support.py`
- `services/importing/execution_support.py`
- `services/importing/mandatory_support.py`
- `utils/backup_utils.py`
- `gui/exporters.py`
- `migrate_json_to_sqlite.py`
- `infrastructure/repositories.py`
- `storage/sqlite_storage.py`
- the related contract tests

When changing GUI startup/deferred work, review together:

- `gui/tkinter_gui.py`
- `gui/runtime_coordinator.py`
- `gui/startup_coordinator.py`
- `gui/status_bar_coordinator.py`
- `gui/tab_lifecycle.py`
- `gui/ui_theme.py`
- `gui/i18n.py`
- `gui/logging_utils.py`
- `gui/ui_helpers.py`
- `bootstrap.py`
- Tk-related regression tests

## 7. Packaging Notes

Base runtime dependencies live in `requirements.txt`.

Optional PDF support is separated into:

- `requirements-pdf.txt`
- `pyproject.toml` optional dependency group `pdf`

This keeps the default install lighter while preserving PDF export as an add-on.

## 8. Where to Start

If you are new to the codebase:

- start with `README.md`
- open `gui/controllers.py`
- inspect the concrete `app/use_cases_pkg/*` modules directly
- then move into the service or tab that matches your feature area

For data-format issues:

- start with `app/importing/support.py`
- then inspect `services/import_service.py`, `services/importing/*`, `utils/backup_utils.py`, and `migrate_json_to_sqlite.py`

For net-worth/report issues:

- start with `services/analytics/balance.py`
- then `services/analytics/timeline.py`, `services/analytics/report.py`, and report exporters

For runtime durability issues:

- inspect `infrastructure/repositories.py`
- then `storage/sqlite_storage.py`, `backup.py`, and `bootstrap.py`

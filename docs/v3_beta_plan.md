# Ledgera v3 Beta Plan

## Status

The `v3.0.0-alpha` cycle is complete. Alpha delivered the Rust engine
workspace, Python bridge, analytics/currency hot paths, planning write paths,
local Desktop sync MVP, AuditEngine v2 parity, and the first Kotlin Operations
screen over Rust UniFFI.

The beta cycle turns those foundations into a feature-complete cross-platform
client track. Tkinter remains the primary production UI until Kotlin Desktop
feature parity is demonstrated. The roadmap target is still a Rust-centered
architecture with Kotlin Compose Multiplatform UI for Desktop, Android, and
iOS, while Python remains available for migrations, tests, tooling, bridge
compatibility, and controlled fallback during the beta cycle.

## Beta.1 - Kotlin Desktop Feature Parity

Goal: make Kotlin Compose Desktop feature-complete with the current Tkinter
desktop app while preserving Rust/Python fallback boundaries.

Current status:

- Foundation shell is started: Kotlin Desktop has beta.1 runtime framing,
  navigation entries for all 9 roadmap sections, shared engine status/error
  state, and Operations is the active functional workflow.
- Operations standalone record CRUD is wired for income/expense rows, including
  create/list/update/delete, tag replacement, and Rust-side rejection for
  transfer/debt-linked edits.
- Operations transfer creation, editing and deletion are wired between wallets
  in any currencies, with an optional commission marker record.
- Operations safe bulk deletion is wired for delete-all and selective-delete
  flows over Operations-owned standalone records, generated mandatory rows,
  transfers, and debt-linked cashflow rows; matching debt history rows are removed
  synchronously when present, while unsupported linked records are preserved and
  reported as skipped. Rust storage normalizes `records.id` after Operations
  write/delete flows and keeps record tags plus debt payment record links
  remapped.
- Operations CSV/XLSX import/export is wired for standalone records, generated
  mandatory rows, aggregate transfer rows, and debt-linked operation rows while
  preserving debt payment record links during same-database replace-import.
  Debt-linked import is strict: rows whose existing debt card, source record,
  or matching payment history cannot be verified are rejected instead of
  detached or recreated.
  Links of mandatory payments with their templates follow the imported rows.
  Tkinter files have no debt column: there a row that repeats a debt operation
  of the ledger stands for it.
  The files keep the Tkinter column names (`description` for the note; `note`
  is still read). Columns `target_amount`, `target_currency`, `target_rate`,
  `target_amount_base` and `conversion_rate` after them carry the receiving
  side of a transfer between currencies, which Tkinter does not have. Tags are
  written as `a, b` where Tkinter writes `#a #b`; both builds read either form.
  Transfer list parity, current-rate import, and commission editing remain
  later Operations slices.
- Operations wallet list shows 30-day balance sparklines (base currency at
  current rates, last point = shown balance) from Rust
  `wallet_balance_series`; the Operations date filter does not affect them.
- Operations create/edit dialogs now use the fixed 32-color tag palette plus
  `no color`; tag colors are persisted in SQLite and manual reassignment is
  validated by Rust/Kotlin UniFFI without changing migration headers.
  Unlike in Tkinter, tags may share a color
  (`docs/adr/0016-tags-may-share-a-color.md`).
- Settings wallet listing and active base-currency wallet creation are wired,
  which unlocks manual transfer-creator smoke testing on copied ledger DBs.
- Debts wiring is moving in phased slices: Kotlin Desktop can list debts/loans,
  show selected debt payment history, create debts/loans, register
  payments, register write-offs, close debts/loans, edit debt cards (contact,
  opening date, total amount with the opening record kept in step), delete debt
  cards, and delete payments through Rust/Kotlin UniFFI while import/export
  stays a pending follow-up slice. Rust storage normalizes
  `debts.id` after debt create/delete flows and remaps debt-linked operation
  rows plus payment history links in the same transaction.
  A debt in another currency is booked at the rate of the operation date and
  its funds check runs in the wallet's currency. This intentionally differs
  from the frozen Python `DebtService`, which books every debt at rate 1.
  Deleting the extra payment of a debt that was paid off on two devices leaves
  the debt closed while the other payments cover it. This intentionally differs
  from the frozen Python, which opens a debt again whenever one of its payments
  is deleted.
- Editing an operation or a transfer is refused when it takes money out of a
  wallet that may not go below zero and leaves it there; edits that take
  nothing pass. A disabled wallet follows the same rule, for debts too, and
  the refusal names the wallet. This intentionally differs from the frozen Python, whose
  record edit has no funds check.
- Mandatory wiring has started: Kotlin Desktop can list/create/update/delete
  mandatory templates, add a template to Operations records, confirm
  or skip waiting auto-payments, and run CSV/XLSX previewed replace-import/export through
  Rust/Kotlin UniFFI. An auto-payment in another currency is booked at the
  rate of its date, and waits while there is none. A payment added from a template
  by hand counts at the rate of its date too. This intentionally differs
  from the frozen Python, which books both at the rate saved in the template.
  Editing the amount of a template in another currency changes its original
  amount and counts the base one at the template's own rate. This
  intentionally differs from the frozen Python, which changes only the base
  amount and leaves the original as it was.
  Current-rate import and
  wallet creation from import stay pending follow-up slices.
- Dashboard goals differ from the frozen Python in two ways, both intentional.
  A goal may name the wallets and assets it counts
  (`docs/adr/0017-money-of-a-goal.md`); in Python it always counts all the money
  in its currency. A goal with enough money counts as completed and is marked
  "Reached"; in Python it counts only after "Complete" is pressed.
- Full-backup restore accepts overlapping budgets of one category or tag: sync
  brings them together from two devices. Creating one is still refused.
- Full-backup restore also reads the JSON backup of the Tkinter build (plain
  payload or `{meta, data}` snapshot, checksum verified) by turning it into the
  native payload first. This intentionally differs from Python in two ways: a
  row that cannot be read stops the restore instead of being skipped, and a
  read-only snapshot needs no separate confirmation: Settings asks before
  every restore, and the first-launch wizard has nothing to overwrite. A row in
  the base currency with a rate other than 1 (Tkinter leaves one when the amount
  of a template is changed) takes `amount_base` as its amount and a rate of 1 if
  the other operations confirm the base currency, and stops the restore if not.
- Reports foundation is wired through Rust/Kotlin UniFFI: Kotlin Desktop can
  generate read-only period reports with Python-compatible wallet/category/tag,
  fixed/current, monthly, category, tag, and debt summaries, and export the
  generated view as CSV, XLSX, or PDF. Reports import is deliberately not part
  of beta.1. The report CSV intentionally differs from Python: a fifth column
  holds the tags, and dates follow the region's format instead of ISO.
- Local-network P2P sync engine slice is in Rust with a Kotlin adapter
  (`LocalSyncEngine`): opt-in sync metadata (migration 003), per-row LWW with
  a deletion journal, discovery, code pairing and encrypted exchange
  (`docs/sync-p2p.md`). Kotlin Desktop Settings has the "Sync between
  devices" card: on/off, pairing by code, joining a nearby device or an
  address, "Exchange with all devices" and per-device "Exchange" with
  received/sent counters, pending changes and reach (direct / from its side /
  offline), replaced edits with "Restore mine", leaving the group; the group
  key is kept in OS secure storage.
- Cloud sync is in beta.1 as well (`docs/sync-relay.md`): the relay server, the
  engine's cloud transport, sign-in by an emailed code or with Google, pairing
  through the cloud and the recovery key, with the "Account" card in Settings
  and an account page in the first-launch wizard. Using Ledgera without an
  account stays the default.
- Remaining beta.1 work is capability wiring and screen parity for the other
  Operations flows and the other sections through Rust/Kotlin UniFFI, not a
  Kotlin-to-Python runtime bridge.

Scope:

- Kotlin Desktop implements all 9 main tabs: Operations, Reports, Analytics,
  Dashboard, Budget, Debts, Distribution, Mandatory, and Settings.
- Operations uses `RecordEngine`, `TransferEngine`, and `TagEngine` surfaces.
- Reports uses `ReportEngine` and `ExportEngine` surfaces for CSV/XLSX/PDF
  workflows.
- Analytics uses `MetricsEngine` and `TimelineEngine` surfaces.
- Dashboard uses `AssetEngine`, `GoalEngine`, and `NetWorthEngine` surfaces.
  "Refresh assets" saves only the assets a value or a note was typed for. The
  frozen Python version saves every prefilled row; with sync such a row would
  replace a newer value entered on another device.
  Rates do not travel with sync, so a currency in use may have no rate on this
  device. The Dashboard, Analytics and Reports then leave its amounts out of the
  totals and name it (`missing_rates`), a figure without a rate is a dash, and a
  wallet that needs the rate says so instead of a balance. An exported report
  carries the same note. This intentionally differs from the frozen Python, which
  refuses the whole report. Writing still needs the rate (`current_rates.rs`).
- Budget, Debts, Distribution, and Mandatory screens use their Rust-backed
  planning service surfaces.
- Analytics counts the opening balance of a deactivated wallet in the capital, as Reports
  do: its records are counted too. The frozen Python Analytics leaves it out.
- A rate refresh asks only the chosen providers. Built-in and cached rates are used only when
  chosen in Settings; the frozen Python falls back to them by itself.
- Distribution auto-fixes a closed month only after a reserve, 3 days by
  default (`DEFAULT_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS`): May is fixed from
  June 4, so late entries for the month can still land. Users set the reserve
  in Settings within 0–7 days (`MAX_DISTRIBUTION_AUTO_FREEZE_GRACE_DAYS`); it is
  a desktop preference of each profile, not stored in the database. This intentionally
  differs from the frozen Python `freeze_closed_months`, which fixes on June 1.
- Settings exposes `SettingsEngine`, `UpdaterEngine`, `AuditEngine`,
  persistence, and runtime configuration controls without moving business rules
  into Kotlin.
  Done: the updater for Windows and for the Linux `.deb`
  (`rust/ledgera_engine/updater`, `docs/updater.md`), both tried on real
  computers with the releases 3.0.0-test.1 to 3.0.0-test.4. With stable
  3.0.0: an install folder other than `%LOCALAPPDATA%\Ledgera`, because the MSI
  wipes its own folder and the ledger lives there.
- Kotlin navigation supports back-stack behavior and deep links where workflows
  cross screens.
- Kotlin Desktop uses native file dialogs, system tray behavior, and keyboard
  handling appropriate for repeated desktop use.
  Done: history of places (`shell/LedgerNavigation`) and the tray
  (`shell/WindowTrayModel`, `runtime/DesktopTray`). A hidden Compose window does
  not recompose, so everything about the tray lives in the application scope of
  `Main.kt`. Later: autostart, a small quick-entry window, `ledgera://` links.
- Windows and Linux Kotlin Desktop artifacts build reproducibly in CI,
  including the beta.1 installer/package formats chosen for the branch.

Exit criteria:

- All 9 Kotlin Desktop tabs pass smoke testing on Windows and Linux.
- Kotlin Desktop build runs in CI without manual local dependencies.
- Windows `.msi` and Linux package outputs, initially `.deb` where supported by
  the chosen packager, are produced or explicitly deferred with an owner.
- Tkinter still launches as the production UI and rollback path without
  regressions.
- Any `--legacy-ui` flag or equivalent launcher behavior is documented before
  Tkinter is presented as legacy.

Out of scope:

- Android and iOS clients.
- CRDT v2 conflict handling.
- Tkinter removal or hard deprecation before Kotlin parity is proven.

## Beta.2 - Android Client

Desktop work carried by the same branch: an encrypted ledger
(`docs/adr/0013-encrypted-ledger.md`). Done: opening one, the switch that
encrypts it, protected copies and new keys. Beta.1 cannot open an encrypted
ledger; the release notes of beta.2 have to say so.

Also on this branch: profiles, several ledgers in one installation
(`docs/adr/0014-profiles.md`). Done: the list and the settings of each,
a new profile (empty, with carried wallets, from a backup, or out of a sync
group), switching, the archive (viewing only), deleting after a copy, and the
cloud for every profile. The list behind the recovery key and erasing one
profile from the cloud need a new relay image (`relay-v*`).

Also on this branch: going from a figure to the operations behind it. Four steps:
the journal filter (category, tag, conditions with their totals), links from
Analytics and Budget, links with debts and mandatory templates, and "Back" to
the selected row (`docs/adr/0015-places-and-record-filter.md`). All four are
done. This intentionally differs from Python in two ways: "Expense" includes
mandatory payments, as Analytics counts them, and "Delete all" is refused while
the journal is filtered, because it deletes every record and not only those shown.

Goal: bring the shared Kotlin UI and Rust engine to Android.

Status (2027-01-01): the client is version 0.1.39, numbered apart from the
desktop, and shares its screens and engine with the desktop app. Done: every section
of the desktop in phone and tablet layouts, the first-launch wizard, backups and
files through the windows of the system, the encrypted ledger with keys in the
Android Keystore, exchange rates, profiles, sync over Wi-Fi and through the
cloud, hourly work in the background with notifications. APKs for arm64 and
x86_64 are built in CI (`android-build.yml`) and signed after the owner's
approval. The code of `androidMain` has tests that run without a phone
(`:shared:testAndroidHostTest`).

Open: an AAB and the publication in Google Play, `armeabi-v7a`, permission for
the local network once the target is API 37, and a check on a real device of
what an emulator cannot show (discovery over Wi-Fi, background work over days).

Scope:

- Rust engine builds for Android ABIs through `cargo-ndk` or an equivalent
  mobile build pipeline.
- Android loads the Rust engine and calls the shared Kotlin/Rust interface.
- Android supports the required Android targets, including
  `aarch64-linux-android`, `x86_64-linux-android`, and any additional ABI kept
  in the release matrix.
- Android UI adapts the beta.1 flows to phone/tablet navigation patterns.
- Android storage and secure preferences integrate with platform facilities
  while preserving Rust-owned persistence contracts.
- Desktop and Android can sync standalone records over the local network.
- Android packaging produces APK/AAB artifacts suitable for test distribution.

Exit criteria:

- APK starts on Android API 26+ on an emulator and at least one real-device
  class.
- A new standalone record created on Desktop or Android appears on the other
  device over LAN within 3 seconds.
- LWW conflict behavior is deterministic for the fields still covered by the
  beta.2 sync contract.
- APK/AAB build is reproducible in CI.

Out of scope:

- iOS client.
- Full operation-aware CRDT v2.
- Cloud relay, external sync service, or account server in the beta.2 exit
  criteria. Desktop already has them (`docs/sync-relay.md`).

## Beta.3 - iOS and CRDT v2

Goal: add the iOS target and mature sync conflict handling.

Scope:

- Rust engine builds into the iOS distribution format needed by the Kotlin/iOS
  client, with an `xcframework` or equivalent artifact for device and simulator
  targets.
- Kotlin/iOS integrates with native platform storage/preferences where needed,
  including secure storage.
- Compose/iOS or native interop covers the platform-specific dialogs and
  navigation that cannot be shared cleanly.
- Sync conflict handling moves beyond the alpha additive-only MVP and beta.2
  LWW behavior toward operation-aware CRDT behavior.
- CRDT v2 covers tag set operations and record-level vector-clock or equivalent
  operation metadata.
- Kotlin provides a merge UI for critical conflicts that should not be resolved
  silently, especially amount-like financial fields.
- Python becomes a narrower bridge/tooling layer for migrations, scripts,
  documentation, parity tests, optional development APIs, and beta fallback
  where it is still explicitly retained.

Exit criteria:

- iOS build artifacts are produced for device and simulator targets required by
  the chosen test distribution path.
- Desktop, Android, and iOS can participate in the local sync contract covered
  by beta.3 tests.
- CRDT v2 convergence tests cover deterministic merge behavior and manual merge
  handoff for critical conflicts.
- Python-owned fallback paths are either retained intentionally with tests or
  marked for later removal with a documented owner and target milestone.

Out of scope:

- General cloud sync.
- Removing Python as a migration, testing, scripting, or compatibility layer.
- Releasing v3.0.0 without the beta.4 stabilization gates.

## Beta.4 / Release Candidate

Goal: stabilize the v3 release across supported platforms.

Scope:

- Full regression suite covers v2.6.1 behavior plus Rust/Python and
  Kotlin/Rust parity.
- Tkinter is explicitly treated as legacy UI while remaining available for
  rollback.
- Security, performance, packaging, and migration checks are release gates.
- Release artifacts are produced for the Desktop and mobile targets planned for
  v3.0.0.
- Migration guide and final release documentation are ready before RC.

Exit criteria:

- v2.6.1 regression suite and v3 parity suites are green.
- FFI boundaries catch and map Rust panics/errors without crashing Python or JVM
  callers.
- Performance gates are measured against the roadmap targets: startup under
  300ms where applicable and local sync delta under 100ms on LAN.
- Security audit covers Rust dependencies, Kotlin/Gradle dependencies, and the
  release packaging surface, including `cargo audit`, `cargo deny`, and Kotlin
  SAST coverage where the branch enables it.
- Release artifacts are reproducible for all supported v3.0.0 targets: Windows,
  Linux, Android, and any macOS/iOS outputs retained for the release candidate.
- Migration notes, API changes, and breaking-change documentation are complete.

Out of scope:

- New feature work unrelated to release stabilization.
- Tkinter deletion.
- Expanding sync beyond the local-first contract without a separate roadmap.

## Carry-Forward Constraints

- The local sync contract needs no external cloud service; the relay is optional.
- Local sync duplicate detection must preserve record multiplicity; two
  distinct identical-looking records are not the same operation unless a later
  CRDT/source-identity layer proves that relationship explicitly.
- Kotlin UI must not own business rules that belong in Rust or Python service
  contracts.
- Rust FFI boundaries must keep panic/error handling explicit and test-covered.
- Rust modules that replace Python behavior need parity tests before they become
  the default path.
- Python fallback remains available during beta unless a path has an explicit
  deprecation decision, tests, and rollback plan.
- Tkinter deprecation must not happen before Kotlin Desktop feature parity is
  demonstrated.
- Historical alpha acceptance docs live in `docs/archive/v3-alpha/`.

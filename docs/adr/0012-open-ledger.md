# ADR 0012: The open ledger is one module

## Status

Accepted

## Context

`Main.kt` drew the window and, in the same composable, made the models of every screen, decided
when sync, the cloud and the hourly rates start, stopped some of them before an update, and
closed two of them at the end. None of it could be tested without starting the app.

Before an update the app copies the ledger, and a version that does not work is taken back
together with that copy. So nothing may be written between the copy and the exit. Three things
could: sync that was still waiting for a slow keyring when it was paused, the hourly rate
refresh, and the person at the window, which stayed usable.

## Decision

- `OpenLedger` (`shell/OpenLedger.kt`, no Compose) is one open ledger: the models of its screens
  and everything that runs on it in the background. The window draws it; the tray and the
  updater use it. Window, tray, language and theme stay outside.
- It has two jobs. What a person or a screen began ends by itself, so closing can wait for it.
  What runs for as long as the ledger is open is stopped. A new loop belongs to the second, or
  it has to be stopped in `holdBackground`; otherwise closing would wait for it in vain.
- Start: the Operations screen, a second later the hidden tabs, local-network sync, the cloud on
  top of it, and the rates, which also wait for the first-launch setup.
- `handOver` holds the background, waits up to 30 s for what was begun, stops the cloud and then
  sync, and only then lets the updater copy. If the installation does not begin, or the wait was
  too long, everything runs again and forms are as they were. The window takes no input
  meanwhile.
- An ordinary exit waits up to 5 s for what was begun. It does not wait for a cancelled status
  poll, which may hang in the network.
- `close` ends everything and lets go of the ledger file. The app does not need it today: it
  exits. Profiles will open another ledger in the same window.

## Consequences

- A new screen is added to `OpenLedger`: its model gets the module's scope, never one of its own.
- With connection pooling on, a read takes its connection from the pool instead of keeping one
  per thread: a thread outlives the ledger and would hold the file open.
- The order of starting and stopping is held by `OpenLedgerTest` on a clock the test moves.

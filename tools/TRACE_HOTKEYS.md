# Hotkey tracing

Run the registry self-check without opening the application:

```bat
tools\trace-hotkeys.bat
```

Run the application with interactive tracing for a test database:

```bat
tools\trace-hotkeys.bat --db-path C:\Temp\ledgera-test\ledger.db
```

The registry self-check report is written to `kotlin\ledgera-ui\build\reports\hotkeys\registry-trace.txt`.

The live trace is written to `%TEMP%\ledgera-hotkeys-trace.log` by default. Override it with `LEDGERA_TRACE_HOTKEYS_FILE`.

Each line records the raw key, normalized stroke, active tab, modal state, active scope (`GLOBAL`, `TAB`, `DIALOG`, or `FORM`), focused input kind (`NONE`, `TEXT`, or `DATE`), resolved binding, whether the dispatcher handled it, and an optional failure reason. `binding=unresolved`, `handled=false`, or a non-empty `failure=` identifies a candidate for investigation.

The dispatcher treats a resolved command that returns `false` as a recoverable failure: pending commands and stale focus are cleared, a user-visible toast is shown, and the failure is written to the trace. This avoids silent keyboard failures during long-running sessions.

Run the dispatcher stability soak for the acceptance interval:

```bat
tools\hotkeys-soak.bat
```

Pass a shorter duration for a quick check, for example `tools\hotkeys-soak.bat 30`. The default is 3600 seconds and the report is written to `kotlin\ledgera-ui\build\reports\hotkeys\soak.txt`.

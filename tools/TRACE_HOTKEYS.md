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

Each line records the raw key, normalized stroke, active tab, modal/text-input context, resolved binding, and whether the root dispatcher handled it. `binding=unresolved` or `handled=false` identifies a candidate for investigation.

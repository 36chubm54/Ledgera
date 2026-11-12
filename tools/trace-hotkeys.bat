@echo off
setlocal EnableExtensions

set "ROOT=%~dp0.."
for %%I in ("%ROOT%") do set "ROOT=%%~fI"
set "TRACE_FILE=%TEMP%\ledgera-hotkeys-trace.log"
if not "%LEDGERA_TRACE_HOTKEYS_FILE%"=="" set "TRACE_FILE=%LEDGERA_TRACE_HOTKEYS_FILE%"

set "LEDGERA_TRACE_HOTKEYS=true"
set "LEDGERA_TRACE_HOTKEYS_FILE=%TRACE_FILE%"

echo [1/2] Running shortcut registry self-check...
call "%ROOT%\gradlew.bat" :ledgera-ui:traceHotkeys
if errorlevel 1 exit /b %ERRORLEVEL%

if "%~1"=="" (
    echo Registry trace completed. Report: %ROOT%\kotlin\ledgera-ui\build\reports\hotkeys\registry-trace.txt
    exit /b 0
)

echo [2/2] Starting Ledgera with interactive hotkey tracing...
call "%ROOT%\gradlew.bat" :ledgera-ui:desktopRun "-Pledgera.trace.hotkeys=true" "-Pledgera.trace.hotkeys.file=%TRACE_FILE%" --args="%*"
set "EXIT_CODE=%ERRORLEVEL%"
echo Interactive trace file: %TRACE_FILE%
exit /b %EXIT_CODE%

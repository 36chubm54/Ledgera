@echo off
setlocal EnableExtensions

set "ROOT=%~dp0.."
for %%I in ("%ROOT%") do set "ROOT=%%~fI"
set "SECONDS=%~1"
if "%SECONDS%"=="" set "SECONDS=3600"

echo Running hotkey dispatcher soak for %SECONDS% seconds...
call "%ROOT%\gradlew.bat" :ledgera-ui:soakHotkeys "-Pledgera.hotkeys.soak.seconds=%SECONDS%"
exit /b %ERRORLEVEL%

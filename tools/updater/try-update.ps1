# Updates one real Ledgera installer to the next on this computer, then lets the
# new version fail and checks that the previous one comes back with its ledger.
# For a throwaway machine (CI): it uses the real program and data folders.
#
# The two installers trust a key made here and a server on this computer, so
# they are never published. Run from the repository root.
param([int] $OldBuild = 901, [int] $NewBuild = 902)

$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This script replaces the installed Ledgera beta and its data: CI only.' }

$work = Join-Path $env:RUNNER_TEMP 'try-update'
$served = Join-Path $work 'served'
$engine = 'rust/ledgera_engine'
$program = Join-Path $env:LOCALAPPDATA 'LedgeraBeta'
$launcher = Join-Path $program 'LedgeraBeta.exe'
$data = Join-Path $env:LOCALAPPDATA 'Ledgera'
$ledger = Join-Path $data 'v3\ledgera.db'
$updates = Join-Path $data 'updates'
$lock = Join-Path $data 'ledgera-desktop.lock'
$appLog = Join-Path $work 'app.log'
$source = 'http://127.0.0.1:8765/'
New-Item $served -ItemType Directory -Force | Out-Null

function Report([string] $title, [string] $text) { Write-Host "::notice title=$title::$text" }

function Invoke-Checked([scriptblock] $command) {
    & $command
    if ($LASTEXITCODE -ne 0) { throw "exit code $LASTEXITCODE from: $command" }
}

function Get-InstalledBuild {
    $settings = Join-Path $program 'app\LedgeraBeta.cfg'
    if (-not (Test-Path $launcher) -or -not (Test-Path $settings)) { return 0 }
    [int]([regex]::Match((Get-Content $settings -Raw), 'app-version=3\.0\.(\d+)').Groups[1].Value)
}

function Get-DataFiles {
    @(Get-ChildItem $data -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName.Substring($data.Length + 1) } | Select-Object -First 20) -join ', '
}

# What the app started by this script wrote to its error stream.
function Get-AppLog {
    (@(Get-Content $appLog -Tail 8 -ErrorAction SilentlyContinue) -join ' | ')
}

function Wait-Until([string] $what, [int] $seconds, [scriptblock] $condition) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while (-not (& $condition)) {
        if ($watch.Elapsed.TotalSeconds -gt $seconds) {
            $job = Join-Path $updates 'job.json'
            $stage = if (Test-Path $job) { (Get-Content $job -Raw | ConvertFrom-Json | Select-Object stage, starts, reason, installer_code | ConvertTo-Json -Compress) } else { 'no job' }
            $running = @(Get-Process LedgeraBeta, ledgera-update-helper, msiexec -ErrorAction SilentlyContinue | ForEach-Object Name) -join ','
            Write-Host "::error title=$what::not within $seconds s; installed=$(Get-InstalledBuild) job=$stage running=$running files=$(Get-DataFiles) log=$(Get-AppLog)"
            exit 1
        }
        Start-Sleep -Milliseconds 500
    }
    [int]$watch.Elapsed.TotalSeconds
}

function Stop-App {
    # The bundled javaw.exe too: it records the class archive and keeps the program's files in use.
    Get-Process LedgeraBeta, javaw -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -like "$program\*" } | Stop-Process -Force
    Start-Sleep -Seconds 2
}

function Install-Old {
    Stop-App
    $msi = Join-Path $served "LedgeraBeta-3.0.$OldBuild.msi"
    $process = Start-Process msiexec.exe -ArgumentList '/i', "`"$msi`"", '/passive', '/norestart' -PassThru -Wait
    if ($process.ExitCode -ne 0 -or (Get-InstalledBuild) -ne $OldBuild) { throw "installing the old build: $($process.ExitCode)" }
}

# The key and the installers that trust it.
$env:LEDGERA_UPDATE_KEY_PASSWORD = 'only for this run'
$secret = Join-Path $work 'secret.key'
$public = Join-Path $work 'public.key'
$tool = { param([string[]] $arguments) cargo run -q --release --manifest-path "$engine/Cargo.toml" -p ledgera_engine_updater --features release-tool --bin ledgera-release -- @arguments }
Invoke-Checked { & $tool @('keygen', $secret, $public) }
$env:LEDGERA_UPDATE_KEY = Get-Content $secret -Raw
$env:LEDGERA_UPDATE_TEST_KEY = (Get-Content $public -Raw).Trim()
$env:LEDGERA_UPDATE_TEST_SOURCE = $source
foreach ($build in $OldBuild, $NewBuild) {
    Invoke-Checked { ./gradlew.bat ':ledgera-ui:packageMsi' "-Pledgera.packageVersion=3.0.$build" "-Pledgera.version=3.0.0-test.$build" --no-daemon }
    Copy-Item "kotlin/ledgera-ui/build/compose/binaries/main/msi/LedgeraBeta-3.0.$build.msi" $served
}

# The feed, as the release job writes it.
$notes = Join-Path $work 'notes.json'
'{"notes":{"ru":["Проверка"],"en":["Test"],"kk":["Тексеру"]}}' | Set-Content $notes -Encoding utf8NoBOM
$feed = Join-Path $served 'beta.json'
foreach ($build in $OldBuild, $NewBuild) {
    $arguments = @('publish', '--channel', 'beta', '--version', "3.0.0-test.$build", '--build', "$build",
        '--page', "${source}page", '--files-url', $source, '--published', (Get-Date -Format o),
        '--notes', $notes, '--file', "windows-x64-msi=$(Join-Path $served "LedgeraBeta-3.0.$build.msi")", '--out', $feed)
    if ($build -ne $OldBuild) { $arguments += @('--feed', $feed) }
    Invoke-Checked { & $tool $arguments }
}
Invoke-Checked { cargo build -q --release --manifest-path "$engine/Cargo.toml" -p ledgera_engine_updater --example try_update }
$driver = "$engine/target/release/examples/try_update.exe"
$server = Start-Process python -ArgumentList '-m', 'http.server', '8765', '--bind', '127.0.0.1', '--directory', "`"$served`"" -PassThru

try {
    # The old version makes a ledger of its own.
    Install-Old
    Start-Process $launcher -RedirectStandardError $appLog
    $seconds = Wait-Until 'first start' 90 { Test-Path $ledger }
    Start-Sleep -Seconds 10
    if (-not (Get-Process LedgeraBeta -ErrorAction SilentlyContinue)) { throw 'the old version did not stay open' }
    Stop-App
    Report 'old version' "build=$(Get-InstalledBuild) ledger after $seconds s"

    # A good update: installed, started, confirmed by the app itself.
    Invoke-Checked { & $driver $updates $launcher $ledger $lock }
    $installed = Wait-Until 'update installed' 180 { (Get-InstalledBuild) -eq $NewBuild }
    $confirmed = Wait-Until 'update confirmed by the app' 120 { -not (Test-Path (Join-Path $updates 'job.json')) }
    if (-not (Get-Process LedgeraBeta -ErrorAction SilentlyContinue)) { throw 'the new version is not running' }
    Report 'update' "installed after $installed s, confirmed after $confirmed s, build=$(Get-InstalledBuild)"

    # A bad one: the new version cannot open the ledger.
    Install-Old
    Invoke-Checked { & $driver $updates $launcher $ledger $lock 'spoil' }
    $back = Wait-Until 'previous version brought back' 300 {
        $aside = @(Get-ChildItem (Split-Path $ledger) -Filter 'ledgera.db.from-update-*' -ErrorAction SilentlyContinue)
        $aside.Count -gt 0 -and (Get-InstalledBuild) -eq $OldBuild
    }
    $seen = Wait-Until 'old version reports the return' 120 { -not (Test-Path (Join-Path $updates 'job.json')) }
    $version = python -c "import sqlite3,sys; print(sqlite3.connect(sys.argv[1]).execute('pragma user_version').fetchone()[0])" $ledger
    $skipped = (Get-Content (Join-Path $updates 'state.json') -Raw | ConvertFrom-Json).skipped
    if ($version -ne '1' -or $skipped -ne $NewBuild) { throw "ledger version $version, skipped $skipped" }
    Report 'rollback' "back after $back s, reported after $seen s, build=$(Get-InstalledBuild), ledger restored"
} catch {
    Write-Host "::error title=update check::$($_.Exception.Message)"
    exit 1
} finally {
    Stop-App
    Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue
}

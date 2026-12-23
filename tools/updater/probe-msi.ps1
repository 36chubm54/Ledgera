<#
.SYNOPSIS
  Installs, upgrades, breaks and restores a small jpackage MSI built with the
  options of the Ledgera installer, and reports what happened.
  Meant for a disposable CI machine: it kills every msiexec process.
#>
param(
    [Parameter(Mandatory)]
    [ValidateSet('build', 'upgrade', 'folder', 'failure', 'killed', 'running', 'leftovers')]
    [string] $Step
)

$ErrorActionPreference = 'Stop'
$name = 'LedgeraProbe'
$work = Join-Path $env:RUNNER_TEMP 'updater-probe'
$defaultDir = Join-Path $env:LOCALAPPDATA $name
$customDir = Join-Path $env:RUNNER_TEMP 'Custom Folder\Ledgera Probe'

function Report([string] $title, [string] $text) {
    Write-Host "::notice title=$title::$text"
}

function Msi([string] $version) { Join-Path $work "out\$name-$version.msi" }

function Start-Msi([string] $action, [string] $msi, [string[]] $extra = @()) {
    $arguments = @($action, "`"$msi`"", '/passive', '/norestart') + $extra
    Start-Process msiexec.exe -ArgumentList $arguments -PassThru
}

function Invoke-Msi([string] $action, [string] $msi, [string[]] $extra = @()) {
    $process = Start-Msi $action $msi $extra
    if (-not $process.WaitForExit(300000)) {
        Get-Process msiexec -ErrorAction SilentlyContinue | Stop-Process -Force
        return 'timeout'
    }
    $process.ExitCode
}

# What a user would find: the version the program reports, or why it does not start.
function Get-Program([string] $dir) {
    $exe = Join-Path $dir "$name.exe"
    if (-not (Test-Path $exe)) {
        $files = @(Get-ChildItem $dir -Recurse -File -ErrorAction SilentlyContinue).Count
        return "missing($files files)"
    }
    $output = (& $exe 2>&1 | Out-String).Trim()
    if ($LASTEXITCODE -eq 0) { $output } else { "broken(exit $LASTEXITCODE)" }
}

function Get-Registered {
    $keys = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
        'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
    $entries = @(Get-ItemProperty $keys -ErrorAction SilentlyContinue |
        Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -eq $name })
    if ($entries.Count -eq 0) { 'none' } else { ($entries.DisplayVersion | Sort-Object) -join '+' }
}

function Get-State([string] $dir = $defaultDir) {
    "program=$(Get-Program $dir) registered=$(Get-Registered)"
}

function Reset-Probe {
    Get-Process $name -ErrorAction SilentlyContinue | Stop-Process -Force
    foreach ($version in '3.0.1', '3.0.2') { [void](Invoke-Msi '/x' (Msi $version)) }
    foreach ($dir in $defaultDir, $customDir) {
        if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
    }
    if ((Get-Registered) -ne 'none') { Report 'reset' "leftover registration: $(Get-Registered)" }
}

switch ($Step) {
    'build' {
        if (-not (Get-Command candle.exe -ErrorAction SilentlyContinue)) {
            if ($env:WIX -and (Test-Path (Join-Path $env:WIX 'bin\candle.exe'))) {
                $env:PATH = "$(Join-Path $env:WIX 'bin');$env:PATH"
            } else {
                $wix = Join-Path $work 'wix'
                New-Item $wix -ItemType Directory -Force | Out-Null
                $zip = Join-Path $work 'wix.zip'
                Invoke-WebRequest 'https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip' -OutFile $zip
                Expand-Archive $zip $wix
                $env:PATH = "$wix;$env:PATH"
            }
        }
        $source = Join-Path $work 'src'
        $classes = Join-Path $work 'classes'
        $payload = Join-Path $work 'in'
        New-Item $source, $classes, $payload -ItemType Directory -Force | Out-Null
        @'
public class Probe {
    public static void main(String[] args) throws Exception {
        System.out.println(System.getProperty("jpackage.app-version"));
        if (args.length > 0) Thread.sleep(Long.parseLong(args[0]));
    }
}
'@ | Set-Content (Join-Path $source 'Probe.java')
        javac -d $classes (Join-Path $source 'Probe.java')
        jar --create --file (Join-Path $payload 'probe.jar') -C $classes .
        # Incompressible ballast keeps the installer busy long enough to interrupt it.
        $random = [System.Random]::new(1)
        $chunk = [byte[]]::new(4MB)
        foreach ($i in 1..60) {
            $random.NextBytes($chunk)
            [IO.File]::WriteAllBytes((Join-Path $payload "ballast$i.bin"), $chunk)
        }
        foreach ($version in '3.0.1', '3.0.2') {
            jpackage --type msi --name $name --app-version $version --vendor Ledgera `
                --input $payload --main-jar probe.jar --main-class Probe `
                --add-modules java.base --dest (Join-Path $work 'out') --win-console `
                --win-per-user-install --win-dir-chooser --win-menu --win-shortcut `
                --win-upgrade-uuid '0b3b0c5e-7a55-4f0c-9d0f-5d8f3c1b7a42'
            if ($LASTEXITCODE -ne 0) { throw "jpackage failed for $version" }
        }
        Report 'build' ((Get-ChildItem (Join-Path $work 'out')) | ForEach-Object { "$($_.Name)=$([int]($_.Length / 1MB))MB" } | Join-String -Separator ' ')
    }
    'upgrade' {
        Reset-Probe
        Report 'install 3.0.1' "code=$(Invoke-Msi '/i' (Msi '3.0.1')) $(Get-State)"
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $code = Invoke-Msi '/i' (Msi '3.0.2')
        Report 'upgrade to 3.0.2' "code=$code seconds=$([int]$watch.Elapsed.TotalSeconds) $(Get-State)"
        Report 'downgrade to 3.0.1' "code=$(Invoke-Msi '/i' (Msi '3.0.1')) $(Get-State)"
        Report 'same version again' "code=$(Invoke-Msi '/i' (Msi '3.0.1')) $(Get-State)"
    }
    'folder' {
        $target = "INSTALLDIR=`"$customDir`""
        Reset-Probe
        Report 'install into a custom folder' "code=$(Invoke-Msi '/i' (Msi '3.0.1') $target) custom: $(Get-State $customDir)"
        $code = Invoke-Msi '/i' (Msi '3.0.2')
        Report 'upgrade without INSTALLDIR' "code=$code custom=$(Get-Program $customDir) default=$(Get-Program $defaultDir) registered=$(Get-Registered)"
        Reset-Probe
        [void](Invoke-Msi '/i' (Msi '3.0.1') $target)
        $code = Invoke-Msi '/i' (Msi '3.0.2') $target
        Report 'upgrade with INSTALLDIR' "code=$code custom=$(Get-Program $customDir) default=$(Get-Program $defaultDir) registered=$(Get-Registered)"
    }
    'failure' {
        Reset-Probe
        [void](Invoke-Msi '/i' (Msi '3.0.1'))
        $broken = Join-Path $work 'truncated.msi'
        $bytes = [IO.File]::ReadAllBytes((Msi '3.0.2'))
        [IO.File]::WriteAllBytes($broken, $bytes[0..([int]($bytes.Length / 2))])
        Report 'truncated installer' "code=$(Invoke-Msi '/i' $broken) $(Get-State)"
        # A file where the target folder should be: the installation cannot write.
        $blocked = Join-Path $work 'blocked'
        Set-Content $blocked 'not a folder'
        $code = Invoke-Msi '/i' (Msi '3.0.2') "INSTALLDIR=`"$blocked\app`""
        Report 'target cannot be written' "code=$code $(Get-State)"
        Report 'restore 3.0.1 after it' "code=$(Invoke-Msi '/i' (Msi '3.0.1')) $(Get-State)"
    }
    'killed' {
        Reset-Probe
        [void](Invoke-Msi '/i' (Msi '3.0.1'))
        $process = Start-Msi '/i' (Msi '3.0.2')
        $exe = Join-Path $defaultDir "$name.exe"
        $watch = [Diagnostics.Stopwatch]::StartNew()
        while ((Test-Path $exe) -and $watch.Elapsed.TotalSeconds -lt 120) { Start-Sleep -Milliseconds 20 }
        $removed = -not (Test-Path $exe)
        Get-Process msiexec -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        [void]$process.WaitForExit(30000)
        Start-Sleep -Seconds 3
        Report 'killed after removal began' "removed=$removed $(Get-State)"
        Report 'restore 3.0.1 after the kill' "code=$(Invoke-Msi '/i' (Msi '3.0.1')) $(Get-State)"
        Report 'upgrade again after the kill' "code=$(Invoke-Msi '/i' (Msi '3.0.2')) $(Get-State)"
    }
    'running' {
        Reset-Probe
        [void](Invoke-Msi '/i' (Msi '3.0.1'))
        $app = Start-Process (Join-Path $defaultDir "$name.exe") -ArgumentList '600000' -PassThru
        Start-Sleep -Seconds 5
        $code = Invoke-Msi '/i' (Msi '3.0.2')
        $alive = @(Get-Process $name -ErrorAction SilentlyContinue).Count
        Get-Process $name -ErrorAction SilentlyContinue | Stop-Process -Force
        Report 'upgrade while the program runs' "code=$code processesLeft=$alive after: $(Get-State)"
        Reset-Probe
    }
    'leftovers' {
        # Would user data next to the program survive an upgrade and an uninstall?
        Reset-Probe
        [void](Invoke-Msi '/i' (Msi '3.0.1'))
        $data = Join-Path $defaultDir 'v3\ledgera.db'
        New-Item (Split-Path $data) -ItemType Directory -Force | Out-Null
        Set-Content $data 'user data'
        [void](Invoke-Msi '/i' (Msi '3.0.2'))
        $afterUpgrade = Test-Path $data
        New-Item (Split-Path $data) -ItemType Directory -Force | Out-Null
        Set-Content $data 'user data'
        [void](Invoke-Msi '/x' (Msi '3.0.2'))
        Report 'foreign files in the program folder' "keptByUpgrade=$afterUpgrade keptByUninstall=$(Test-Path $data)"
    }
}
exit 0

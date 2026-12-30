<#
Signs an unsigned release APK with the key from create-key.ps1 and checks the result. Asks for the password itself.
  powershell -ExecutionPolicy Bypass -File sign-apk.ps1 -Apk <name>-unsigned.apk [-Keystore <path>] [-BuildTools <path>]
#>
param(
    [Parameter(Mandatory)][string]$Apk,
    [string]$Keystore = (Join-Path $env:USERPROFILE 'ledgera-signing\ledgera-release.p12'),
    [string]$BuildTools
)
$ErrorActionPreference = 'Stop'

if (-not $BuildTools) {
    $sdk = @($env:ANDROID_HOME, (Join-Path $env:LOCALAPPDATA 'Android\Sdk')) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
    if (-not $sdk) { throw 'The Android SDK is not found: set ANDROID_HOME' }
    $BuildTools = Get-ChildItem -LiteralPath (Join-Path $sdk 'build-tools') -Directory |
        Where-Object Name -Match '^\d+(\.\d+)+$' | Sort-Object { [version]$_.Name } | Select-Object -Last 1 -ExpandProperty FullName
}
$apksigner = Join-Path $BuildTools 'apksigner.bat'
if (-not (Test-Path -LiteralPath $apksigner)) { throw "apksigner is not in $BuildTools" }
if (-not (Test-Path -LiteralPath $Keystore)) { throw "There is no key at ${Keystore}: run create-key.ps1 first" }
if ($Apk -notlike '*-unsigned.apk') { throw 'The name of the APK has to end with -unsigned.apk' }

$signed = $Apk -replace '-unsigned\.apk$', '.apk'
& $apksigner sign --ks $Keystore --ks-key-alias ledgera --v4-signing-enabled false --out $signed $Apk
if ($LASTEXITCODE -ne 0) { throw 'The APK was not signed' }
& $apksigner verify --print-certs $signed
if ($LASTEXITCODE -ne 0) { throw 'The signature is wrong' }
Write-Host "`nSigned: $signed"

<#
Makes the key that signs released builds of the Android client. Run it once, on the computer of the
person who releases the app; it asks for a password itself. The key never goes into the repository.
  powershell -ExecutionPolicy Bypass -File create-key.ps1 [-Keystore <path>]
#>
param([string]$Keystore = (Join-Path $env:USERPROFILE 'ledgera-signing\ledgera-release.p12'))
$ErrorActionPreference = 'Stop'

$keytool = if ($env:JAVA_HOME) { Join-Path $env:JAVA_HOME 'bin\keytool.exe' } else { 'keytool' }
if (-not (Get-Command $keytool -ErrorAction SilentlyContinue)) { throw 'keytool is not found: set JAVA_HOME to a JDK' }
if (Test-Path -LiteralPath $Keystore) { throw "There is a key already: $Keystore. It is never made anew: apps signed with it could not be updated." }

New-Item -ItemType Directory -Force (Split-Path -Parent $Keystore) | Out-Null
# Without -storepass keytool asks for the password, so it is in no command line and no history.
& $keytool -genkeypair -storetype PKCS12 -keystore $Keystore -alias ledgera -keyalg RSA -keysize 4096 -validity 18250 -dname 'CN=Ledgera'
if ($LASTEXITCODE -ne 0) { throw 'keytool did not make the key' }

Write-Host "`nThe key: $Keystore"
Write-Host 'Copy this file and its password to a place outside this computer now.'
Write-Host 'Without them the app can never be updated, only installed anew with an empty ledger.'

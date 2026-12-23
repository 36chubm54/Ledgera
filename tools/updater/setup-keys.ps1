# Makes the two keys that sign updates: the working one and a spare one.
# Run once by the owner; nothing leaves this computer. The secret keys go to
# Documents\Ledgera-update-keys, only the two public lines are to be shared.
$ErrorActionPreference = 'Stop'
$folder = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'Ledgera-update-keys'
if (Test-Path $folder) { throw "Ключи уже есть: $folder. Новые не созданы, чтобы не потерять старые." }

function Read-Password([string] $prompt) {
    $secure = Read-Host $prompt -AsSecureString
    [Net.NetworkCredential]::new('', $secure).Password
}

$password = Read-Password 'Придумай пароль для ключей (не меньше 12 знаков)'
if ($password.Length -lt 12) { throw 'Пароль короче 12 знаков.' }
if ($password -cne (Read-Password 'Повтори пароль')) { throw 'Пароли не совпали.' }

$root = Split-Path (Split-Path $PSScriptRoot)
$manifest = Join-Path $root 'rust/ledgera_engine/Cargo.toml'
New-Item $folder -ItemType Directory | Out-Null
$env:LEDGERA_UPDATE_KEY_PASSWORD = $password
try {
    foreach ($name in 'working', 'spare') {
        cargo run -q --release --manifest-path $manifest -p ledgera_engine_updater --features release-tool --bin ledgera-release -- keygen (Join-Path $folder "$name.key") (Join-Path $folder "$name.pub") | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Не удалось создать ключ $name. Удали папку $folder и запусти ещё раз." }
    }
} finally {
    Remove-Item Env:LEDGERA_UPDATE_KEY_PASSWORD
}

Write-Host ''
Write-Host 'Эти две строки можно прислать в чат, они не секретные:'
foreach ($name in 'working', 'spare') {
    Write-Host ((Get-Content (Join-Path $folder "$name.pub") -Raw).Trim())
}
Write-Host ''
Write-Host "Секретные ключи: $folder"
Write-Host 'working.key нужен для GitHub, spare.key убери на флешку. Их и пароль никому не показывай, в том числе в чате.'

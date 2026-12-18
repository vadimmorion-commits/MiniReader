# Собирает установщик: dist\MiniReader-Setup-<версия>.exe
# Нужны: Rust, Inno Setup 6 (winget install JRSoftware.InnoSetup), pdfium.dll
# (лежит в target\release или installer\deps; libdjvulibre.dll — необязательно, installer\deps).
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
$ver = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
cargo build --release --offline
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
$pdfium = @("$root\installer\deps\pdfium.dll", "$root\target\release\pdfium.dll") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $pdfium) { throw 'pdfium.dll не найден (положите в installer\deps)' }
$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 не найден' }
$args = @("/DAppVersion=$ver", "/DPdfiumDll=$pdfium")
$djvu = "$root\installer\deps\libdjvulibre.dll"
if (Test-Path $djvu) { $args += "/DDjvuDll=$djvu" }
& $iscc @args "$root\installer\minireader.iss"
if ($LASTEXITCODE -ne 0) { throw 'ISCC failed' }
Write-Host "Готово: dist\MiniReader-Setup-$ver.exe"

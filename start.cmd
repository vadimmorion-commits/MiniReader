@echo off
rem MiniReader (Rust, Win32) — двойной клик: пересобирает (если были правки) и запускает.
rem Закройте запущенный MiniReader перед запуском, иначе exe занят и новая сборка не запишется.
cd /d "%~dp0"
cargo build --release --offline
if errorlevel 1 (
  echo Сборка не удалась. Закройте MiniReader и запустите снова.
  pause
  exit /b 1
)
if not exist target\release\pdfium.dll copy /y third_party\pdfium\pdfium.dll target\release\pdfium.dll >nul
start "" target\release\minireader.exe

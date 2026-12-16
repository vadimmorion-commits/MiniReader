@echo off
rem MiniReader (Rust, Win32) — двойной клик для запуска нативного приложения.
rem Если бинарника нет, он собирается локально через cargo (vendored-зависимости, без интернета).
cd /d "%~dp0"
if not exist target\release\minireader.exe (
  echo Первая сборка может занять около минуты...
  cargo build --release
)
start "" target\release\minireader.exe

@echo off
setlocal
where cargo >nul 2>nul
if errorlevel 1 (
  echo Khong tim thay cargo trong PATH.
  exit /b 1
)
if not exist target\release\kai.exe (
  cargo build --release --bin kai
)
target\release\kai.exe %*

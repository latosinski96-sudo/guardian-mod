@echo off
setlocal
cd /d "%~dp0"
if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo >nul 2>&1
if errorlevel 1 (
  echo Rust/Cargo nao encontrado. Instale em https://rustup.rs/ e reabra este arquivo.
  pause
  exit /b 1
)
cargo run --release --locked
if errorlevel 1 pause

@echo off
setlocal
cd /d "%~dp0"
if exist "%USERPROFILE%\.cargo\bin\cargo.exe" set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
cargo build --release --locked
if errorlevel 1 (
  echo Compilacao falhou. Confira os erros acima.
) else (
  echo Executavel: target\release\guardian-mod.exe
)
pause

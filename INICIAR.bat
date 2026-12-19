@echo off
setlocal
cd /d "%~dp0"
set "APP=guardian-mod.exe"
if not exist "%APP%" goto localbuild
if not exist "target\release\guardian-mod.exe" goto launch
rem A previous executable may still be open after an update.
powershell.exe -NoProfile -NonInteractive -Command "if ((Get-Item -LiteralPath '.\target\release\guardian-mod.exe').LastWriteTimeUtc -gt (Get-Item -LiteralPath '.\guardian-mod.exe').LastWriteTimeUtc) {exit 0} else {exit 1}"
if errorlevel 1 goto launch
:localbuild
set "APP=target\release\guardian-mod.exe"
if not exist "%APP%" goto build
:launch
start "" "%~dp0%APP%"
exit /b
:build
call TESTAR.bat

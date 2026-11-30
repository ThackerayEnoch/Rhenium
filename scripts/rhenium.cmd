@echo off
setlocal
chcp 65001 >nul 2>&1

where pwsh >nul 2>&1
if %errorlevel%==0 (
  pwsh -NoProfile -ExecutionPolicy Bypass -File "%~dp0rhenium.ps1" %*
  exit /b %errorlevel%
)

powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0rhenium.ps1" %*
exit /b %errorlevel%

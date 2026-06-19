@echo off
REM Launches the Startup Loading Bar overlay and keeps it up until you click OK.
REM Double-click this file, or run it from a terminal.

set "EXE=%~dp0..\src-tauri\target\debug\startup-loading-bar.exe"

if not exist "%EXE%" (
  echo Debug build not found at:
  echo   %EXE%
  echo.
  echo Build it first from the repo root:
  echo   npm run tauri build -- --debug
  echo.
  pause
  exit /b 1
)

powershell -ExecutionPolicy Bypass -NoProfile -Command ^
  "$p = Start-Process '%EXE%' -PassThru;" ^
  "Add-Type -AssemblyName System.Windows.Forms;" ^
  "[void][System.Windows.Forms.MessageBox]::Show('Overlay is running at the top-center of your PRIMARY monitor (~50px down). Take your screenshot, then click OK to close it.','Startup Loading Bar');" ^
  "Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue;" ^
  "Get-Process -Name startup-loading-bar -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue"

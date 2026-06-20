@echo off
REM Disable early launch (removes the scheduled task). Prompts for admin once.
set "EXE=%~dp0..\src-tauri\target\release\startup-loading-bar.exe"
if not exist "%EXE%" set "EXE=%~dp0..\src-tauri\target\debug\startup-loading-bar.exe"
if not exist "%EXE%" (
  echo Build the app first: npm run tauri build
  pause
  exit /b 1
)
"%EXE%" --revoke-early-launch
echo Approve the UAC prompt to disable early launch.

@echo off
REM One-click "Enable early launch": prompts for admin once, then registers a
REM high-priority logon scheduled task so the overlay starts near the front.
set "EXE=%~dp0..\src-tauri\target\release\startup-loading-bar.exe"
if not exist "%EXE%" set "EXE=%~dp0..\src-tauri\target\debug\startup-loading-bar.exe"
if not exist "%EXE%" (
  echo Build the app first: npm run tauri build
  pause
  exit /b 1
)
"%EXE%" --request-early-launch
echo Approve the UAC prompt to enable early launch.

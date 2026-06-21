@echo off
REM DEPRECATED. This used to create an elevated/onlogon scheduled task to launch
REM the overlay "first" -- but that loaded the heavy WebView2 app ahead of the
REM Windows shell and badly slowed logon (black/grey screen, very slow desktop).
REM
REM Launch-at-login is now AUTOMATIC and lightweight: the app registers an HKCU
REM Run-key entry (fires AFTER the desktop is up) and drops itself to below-normal
REM priority, so it never delays the desktop. No action needed here.
REM
REM Do NOT use this script -- it is kept only so old shortcuts don't error.
echo Early launch is now automatic (Run-key, after desktop, low priority).
echo This script is deprecated and intentionally does nothing.
pause

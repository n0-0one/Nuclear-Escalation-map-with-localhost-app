@echo off
rem Last step of "Uninstall" in the settings of Nuclear Thunder Live.
rem
rem A program cannot delete itself while it runs, so the app writes this file to
rem the temporary folder, starts it and closes. It waits for the app to be gone,
rem removes what is left, and finally deletes itself. The app passes the places
rem in these variables; it checks beforehand that they are its own:
rem
rem   NTL_PROGRAM   folder the program was in
rem   NTL_APP       full path of the program
rem   NTL_EXE       the same, for a portable copy only: delete it here
rem   NTL_OWN_1 to 6   the other files of a portable copy, if they are still there
rem   NTL_DATA      settings, downloaded map data and battle recordings
rem   NTL_PROFILE_1, NTL_PROFILE_2   the app's folders in your user profile
rem   NTL_UPDATES   downloaded installers
rem   NTL_PIN_1 to 3   its icon where you pinned it
rem   NTL_BROWSERS  numbers of the WebView2 processes that drew the app's window
rem   NTL_KEY       the installer's own registry key (installed copy only)
rem   NTL_PUBLISHER the key above it, removed only when nothing else is in it

call :rest
if defined NTL_KEY if exist "%NTL_PROGRAM%\uninstall.exe" start "" /wait "%NTL_PROGRAM%\uninstall.exe" /S _?=%NTL_PROGRAM%

for /L %%i in (1,1,60) do (
  call :sweep
  if not defined NTL_LEFT goto :registry
  if %%i GEQ 3 call :browsers
  call :rest
)

:registry
if defined NTL_KEY (
  reg delete "%NTL_KEY%" /f >nul 2>nul
  reg query "%NTL_PUBLISHER%" 2>nul | findstr /R "." >nul || reg delete "%NTL_PUBLISHER%" /f >nul 2>nul
)
rem What Windows itself noted about this program: its name and when it was used.
set "NTL_ID=io.github.n0-0one.nuclear-thunder-live"
set "NTL_CV=HKCU\Software\Microsoft\Windows\CurrentVersion"
for %%n in (FriendlyAppName ApplicationCompany) do reg delete "HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache" /v "%NTL_APP%.%%n" /f >nul 2>nul
reg delete "HKCU\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Compatibility Assistant\Store" /v "%NTL_APP%" /f >nul 2>nul
reg delete "%NTL_CV%\Search\JumplistData" /v "%NTL_ID%" /f >nul 2>nul
for %%k in (AppBadgeUpdated AppLaunch AppSwitched ShowJumpView TrayButtonClicked) do (
  reg delete "%NTL_CV%\Explorer\FeatureUsage\%%k" /v "%NTL_ID%" /f >nul 2>nul
  reg delete "%NTL_CV%\Explorer\FeatureUsage\%%k" /v "%NTL_APP%" /f >nul 2>nul
)
rem The copy of its icon that the search of Windows 10 keeps.
for /d %%p in ("%LOCALAPPDATA%\Packages\Microsoft*Windows*") do for /d %%d in ("%%p\LocalState\AppIconCache\*") do del /f /q "%%d\io_github_n0-0one_nuclear-thunder-live*" 2>nul
(goto) 2>nul & del /f /q "%~f0"
exit /b

:sweep
set "NTL_LEFT="
if defined NTL_KEY if exist "%NTL_PROGRAM%\uninstall.exe" del /f /q "%NTL_PROGRAM%\uninstall.exe" 2>nul
if defined NTL_EXE if exist "%NTL_EXE%" del /f /q "%NTL_EXE%" 2>nul
if defined NTL_EXE if exist "%NTL_EXE%" set "NTL_LEFT=1"
for %%v in (NTL_DATA NTL_PROFILE_1 NTL_PROFILE_2 NTL_UPDATES NTL_OWN_1 NTL_OWN_2 NTL_OWN_3 NTL_OWN_4 NTL_OWN_5 NTL_OWN_6) do call :remove %%v
if defined NTL_PIN_1 del /f /q "%NTL_PIN_1%" 2>nul
if defined NTL_PIN_2 del /f /q "%NTL_PIN_2%" 2>nul
if defined NTL_PIN_3 del /f /q "%NTL_PIN_3%" 2>nul
rem without /s: the program's folder only goes when nothing of yours is in it
if exist "%NTL_PROGRAM%\" rmdir "%NTL_PROGRAM%" 2>nul
rem empty, but something is still looking into it: once more in a moment
if exist "%NTL_PROGRAM%\" (dir /b /a "%NTL_PROGRAM%" 2>nul | findstr "^" >nul || set "NTL_LEFT=1")
if defined NTL_KEY if exist "%NTL_PROGRAM%\uninstall.exe" set "NTL_LEFT=1"
exit /b

:remove
if not defined %1 exit /b
setlocal EnableDelayedExpansion
if exist "!%1!\" (rmdir /s /q "!%1!" 2>nul) else if exist "!%1!" del /f /q "!%1!" 2>nul
if exist "!%1!" (endlocal & set "NTL_LEFT=1") else endlocal
exit /b

rem The browser component of Windows 10 can take a minute to notice that its app
rem is gone, and holds on to its files until then. It drew nothing but this app.
:browsers
for %%b in (%NTL_BROWSERS%) do taskkill /f /t /fi "PID eq %%b" /fi "IMAGENAME eq msedgewebview2.exe" >nul 2>nul
exit /b

:rest
timeout /t 1 /nobreak >nul 2>nul || waitfor /t 1 ntl-uninstall >nul 2>nul
exit /b

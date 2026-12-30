@echo off
rem Last step of "Uninstall" in the settings of Nuclear Thunder Live.
rem
rem A program cannot delete itself while it runs, so the app writes this file to
rem the temporary folder, starts it and closes. It waits for the app to be gone,
rem removes what is left, and finally deletes itself. The app passes the places
rem in these variables; it checks beforehand that they are its own:
rem
rem   NTL_PROGRAM   folder the program was in
rem   NTL_EXE       the program itself (portable copy only)
rem   NTL_DATA      settings, downloaded map data and battle recordings
rem   NTL_PROFILE_1, NTL_PROFILE_2   the app's folders in your user profile
rem   NTL_UPDATES   downloaded installers
rem   NTL_KEY       the installer's own registry key (installed copy only)
rem   NTL_PUBLISHER the key above it, removed only when nothing else is in it

call :rest
if defined NTL_KEY if exist "%NTL_PROGRAM%\uninstall.exe" start "" /wait "%NTL_PROGRAM%\uninstall.exe" /S _?=%NTL_PROGRAM%

for /L %%i in (1,1,40) do (
  call :sweep
  if not defined NTL_LEFT goto :registry
  call :rest
)

:registry
if defined NTL_KEY (
  reg delete "%NTL_KEY%" /f >nul 2>nul
  reg query "%NTL_PUBLISHER%" 2>nul | findstr /R "." >nul || reg delete "%NTL_PUBLISHER%" /f >nul 2>nul
)
(goto) 2>nul & del /f /q "%~f0"
exit /b

:sweep
set "NTL_LEFT="
if defined NTL_KEY if exist "%NTL_PROGRAM%\uninstall.exe" del /f /q "%NTL_PROGRAM%\uninstall.exe" 2>nul
if defined NTL_EXE if exist "%NTL_EXE%" del /f /q "%NTL_EXE%" 2>nul
if defined NTL_EXE if exist "%NTL_EXE%" set "NTL_LEFT=1"
for %%v in (NTL_DATA NTL_PROFILE_1 NTL_PROFILE_2 NTL_UPDATES) do call :folder %%v
rem without /s: the program's folder only goes when nothing of yours is in it
if exist "%NTL_PROGRAM%\" rmdir "%NTL_PROGRAM%" 2>nul
if defined NTL_KEY if exist "%NTL_PROGRAM%\uninstall.exe" set "NTL_LEFT=1"
exit /b

:folder
if not defined %1 exit /b
setlocal EnableDelayedExpansion
if exist "!%1!\" rmdir /s /q "!%1!" 2>nul
if exist "!%1!\" (endlocal & set "NTL_LEFT=1") else endlocal
exit /b

:rest
timeout /t 1 /nobreak >nul 2>nul || waitfor /t 1 ntl-uninstall >nul 2>nul
exit /b

# Looks for anything Nuclear Thunder Live has left on this computer after it was
# uninstalled: files and folders in the user's profile and the program folders,
# and entries in the registry. Fails when there is something.
#
# Windows also keeps notes of its own about every program that was ever started.
# The uninstaller clears the ones a program can reach. The others are Windows',
# hold no data of the app, and are only listed here.

$name = "nuclear.?thunder.?live|io\.github\.n0-0one"
$places = @($env:USERPROFILE, $env:ProgramData, $env:ProgramFiles, ${env:ProgramFiles(x86)}) | Where-Object { $_ -and (Test-Path $_) }

function Find-Files {
  foreach ($place in $places) {
    # dir is many times faster here than Get-ChildItem
    & cmd.exe /d /c "dir /s /b /a `"$place\*nuclear*thunder*live*`" `"$place\*io.github.n0-0one*`" 2>nul"
  }
}
function Find-Registry {
  foreach ($word in "Nuclear Thunder Live", "nuclear-thunder-live", "n0-0one") {
    & reg.exe query HKCU\Software /f $word /s 2>$null | Where-Object { $_ -match "^HKEY_" -or $_ -match $name }
  }
  # the app installs for one user only; these are the places a program for everybody would use
  foreach ($key in "HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall", "HKLM\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall", "HKLM\Software\Classes\Applications") {
    & reg.exe query $key /f "Nuclear Thunder Live" /s 2>$null | Where-Object { $_ -match "^HKEY_" -or $_ -match $name }
  }
  & reg.exe query "HKLM\Software\n0-0one" /s 2>$null
}

# the app removes the last things a moment after it has closed
$deadline = (Get-Date).AddSeconds(60)
do { Start-Sleep -Seconds 3; $files = @(Find-Files) } while ($files.Count -and (Get-Date) -lt $deadline)
if ($files.Count) { $files | ForEach-Object { Write-Host "LEFT: $_" }; throw "Uninstalling left $($files.Count) files or folders." }
Write-Host "No files or folders are left."

$found = @(Find-Registry | Select-Object -Unique)
$windows = "UserAssist|\\bam\\|Tracing|RADAR|WindowsRuntime|CloudStore|Notifications"
$key = ""; $ours = @()
foreach ($line in $found) {
  if ($line -match "^HKEY_") { $key = $line }
  if ($key -match $windows) { Write-Host "Windows' own note: $line" } else { $ours += $line }
}
if ($ours.Count) { $ours | ForEach-Object { Write-Host "LEFT: $_" }; throw "Uninstalling left entries in the registry." }
Write-Host "No registry entries are left."
$global:LASTEXITCODE = 0 # "reg query" reports 1 when it finds nothing, which is what we want

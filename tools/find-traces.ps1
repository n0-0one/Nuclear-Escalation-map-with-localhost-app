# Looks for anything Nuclear Thunder Live has left on this computer after it was
# uninstalled: files and folders in the user's profile and the program folders,
# and entries in the registry. Fails when there is something.
#
# Windows also keeps notes of its own about every program that was ever started.
# The uninstaller clears the ones a program can reach. The others are Windows',
# hold no data of the app, and are only listed here.

$name = "nuclear.?thunder.?live|io\.github\.n0-0one"
$shared = @($env:ProgramData, "$env:ProgramData\Microsoft\Windows\Start Menu\Programs", $env:ProgramFiles, ${env:ProgramFiles(x86)}) | Where-Object { $_ -and (Test-Path $_) }

function Find-Files {
  # everything in the user's profile; "dir" is many times faster here than Get-ChildItem
  $home_ = $env:USERPROFILE
  & cmd.exe /d /c "dir /s /b /a `"$home_\*nuclear*thunder*live*`" `"$home_\*io.github.n0-0one*`" 2>nul"
  # where programs for all users go, each has a folder or shortcut of its own at the top
  Get-ChildItem $shared -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -match $name } | ForEach-Object { $_.FullName }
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
$start = Get-Date
do { Start-Sleep -Seconds 2; $files = @(Find-Files) } while ($files.Count -and ((Get-Date) - $start).TotalSeconds -lt 60)
$browsers = @(Get-Process msedgewebview2 -ErrorAction SilentlyContinue).Count
Write-Host "    $([int]((Get-Date) - $start).TotalSeconds) s after the app has closed; $browsers processes of the browser component still run"
if ($files.Count) {
  foreach ($file in $files) {
    Write-Host "LEFT: $file"
    Get-ChildItem $file -Recurse -Force -ErrorAction SilentlyContinue | Select-Object -First 30 | ForEach-Object { Write-Host "      with $($_.FullName)" }
  }
  throw "Uninstalling left $($files.Count) files or folders."
}
Write-Host "No files or folders are left."

$rules = @(Get-NetFirewallRule -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -match $name })
if ($rules.Count) { $rules | ForEach-Object { Write-Host "LEFT: firewall entry $($_.DisplayName)" }; throw "Uninstalling left entries in Windows' firewall." }
Write-Host "No firewall entries are left."

$windows = "UserAssist|\\bam\\|Tracing|RADAR|WindowsRuntime|CloudStore|Notifications"
$key = ""; $ours = @(); $notes = @()
foreach ($line in @(Find-Registry)) {
  if ($line -match "^HKEY_") {
    $key = $line # the values follow; the key itself only counts when it is named after the app
    if ($key -match $name -or $key -match "\\n0-0one(\\|$)") { $ours += $key }
  }
  # the build also starts the program straight from its own folder, which is not an installation
  elseif ($line -match "\\target\\release\\") { $notes += "About the build's own program file: $($line.Trim())" }
  elseif ($key -match $windows) { $notes += "Windows' own note: $($line.Trim())" }
  else { $ours += "$key : $($line.Trim())" }
}
$notes | Select-Object -Unique | ForEach-Object { Write-Host $_ }
if ($ours.Count) { $ours | Select-Object -Unique | ForEach-Object { Write-Host "LEFT: $_" }; throw "Uninstalling left entries in the registry." }
Write-Host "No registry entries are left."
$global:LASTEXITCODE = 0 # "reg query" reports 1 when it finds nothing, which is what we want

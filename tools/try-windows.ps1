# Tries the finished downloads in ./out on a fresh Windows (see .github/workflows/ci.yml).
#
#   ./tools/try-windows.ps1 installed | portable | recovery | update
#
# "released" is for the moment after a release: it downloads the version before,
# presses Update in it and expects the new one to come up.
param([Parameter(Mandatory)][ValidateSet("installed", "portable", "recovery", "update", "released")][string]$What)
$ErrorActionPreference = "Stop"
if ($What -eq "released") {
  $before = @(gh api "repos/$env:GITHUB_REPOSITORY/releases?per_page=2" -q ".[].tag_name")[1]
  Write-Host "The version before is $before."
  New-Item -ItemType Directory -Force out | Out-Null
  foreach ($file in "Nuclear-Thunder-Live-Setup.exe", "Nuclear-Thunder-Live-Portable.zip") {
    Invoke-WebRequest "https://github.com/$env:GITHUB_REPOSITORY/releases/download/$before/$file" -OutFile "out/$file"
  }
}
# The build machine's own console would cover the app's window, which does not push
# itself to the front when it comes back after a crash.
(New-Object -ComObject Shell.Application).MinimizeAll()
Start-Sleep -Seconds 1
$setup = (Resolve-Path out/Nuclear-Thunder-Live-Setup.exe).Path
$zip = (Resolve-Path out/Nuclear-Thunder-Live-Portable.zip).Path
$installed = Join-Path $env:LOCALAPPDATA "Nuclear Thunder Live"

# Waits for the installer itself only: "Start-Process -Wait" would also wait for
# the app the installer restarts, and that never ends.
function Run-Setup([string[]]$Switches) {
  $p = Start-Process -FilePath $setup -ArgumentList $Switches -PassThru
  if (-not $p.WaitForExit(300000)) { $p | Stop-Process -Force; throw "The installer ($Switches) did not finish within 5 minutes." }
  Write-Host "Installer ($Switches) finished with code $($p.ExitCode)."
}
function Installed-Program {
  $exe = (Get-ChildItem $installed -Filter *.exe | Where-Object { $_.Name -ne "uninstall.exe" } | Select-Object -First 1).FullName
  if (-not $exe) { throw "There is no program in $installed." }
  $exe
}
function Try-App([string]$Exe, [string[]]$Todo) {
  Push-Location tools
  try {
    node try-windows-app.mjs $Exe "../out/screenshots" @Todo
    if ($LASTEXITCODE -ne 0) { throw "The app did not pass ($Todo)." }
  } finally { Pop-Location }
}
function Unpack([string]$Place) {
  New-Item -ItemType Directory -Force $Place | Out-Null
  Expand-Archive $zip $Place
  Join-Path $Place "Nuclear-Thunder-Live\Nuclear-Thunder-Live.exe"
}

switch ($What) {
  "installed" {
    Run-Setup @("/S")
    $exe = Installed-Program
    $link = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Nuclear Thunder Live.lnk"
    if (-not (Test-Path $link)) { throw "The first install did not create the Start menu shortcut." }
    $env:NTL_DEMO = "archipelago"
    $running = Start-Process -FilePath $exe -PassThru
    Start-Sleep -Seconds 8
    # What the app does on "Update": no window at all, keep shortcuts and pins, restart the app.
    Run-Setup @("/S", "/UPDATE", "/R")
    if (-not (Test-Path $exe)) { throw "The update removed the app." }
    if (-not (Test-Path $link)) { throw "The update removed the Start menu shortcut (that unpins the app)." }
    Start-Sleep -Seconds 8
    $again = Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($exe)) -ErrorAction SilentlyContinue
    if (-not $again) { throw "The app did not restart by itself after the update." }
    if ($again.Id -contains $running.Id) { throw "The old app was still running after the update." }
    Write-Host "The app was restarted after the update."
    $again | Stop-Process -Force -ErrorAction SilentlyContinue
    # The same when the app has only just been started and is still opening its window.
    # If it crashed on being closed, find-traces.ps1 would find the crash dump below.
    foreach ($seconds in 1, 2, 4) {
      Start-Process -FilePath $exe
      Start-Sleep -Seconds $seconds
      Run-Setup @("/S", "/UPDATE", "/R")
      Start-Sleep -Seconds 1
      Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($exe)) -ErrorAction SilentlyContinue | Stop-Process -Force
    }
    Start-Sleep -Seconds 3
    Try-App $exe @("--restarts", "8")
    Try-App $exe @("--use", "--uninstall")
    ./tools/find-traces.ps1
  }
  "portable" {
    $place = Join-Path $env:USERPROFILE "Downloads\my things"
    $exe = Unpack $place
    Set-Content (Join-Path $place "holiday.txt") "mine"
    Try-App $exe @("--use", "--uninstall")
    ./tools/find-traces.ps1
    if (-not (Test-Path (Join-Path $place "holiday.txt"))) { throw "Uninstalling deleted a file that is not the app's." }
    Write-Host "The other file in that folder is still there."
  }
  "recovery" {
    $exe = Unpack (Join-Path $env:RUNNER_TEMP "recovery")
    Try-App $exe @("--recover")
    # the version people have now, still closing while this one starts on the same data
    $old = Join-Path $env:RUNNER_TEMP "old"
    Invoke-WebRequest "https://github.com/$env:GITHUB_REPOSITORY/releases/latest/download/Nuclear-Thunder-Live-Portable.zip" -OutFile "$old.zip"
    Expand-Archive "$old.zip" $old
    $before = Join-Path (Split-Path $exe) "before.exe"
    Copy-Item (Join-Path $old "Nuclear-Thunder-Live\Nuclear-Thunder-Live.exe") $before
    Try-App $exe @("--takeover", $before)
    # a Windows without its browser component: no window is possible, so the map comes up in the browser
    $policy = "HKLM\Software\Policies\Microsoft\Edge\WebView2\BrowserExecutableFolder"
    reg.exe add $policy /v "*" /t REG_SZ /d "C:\nowhere" /f | Out-Null
    $app = Start-Process -FilePath $exe -PassThru
    $hello = $null
    foreach ($try in 1..30) {
      Start-Sleep -Seconds 1
      try { $hello = Invoke-RestMethod "http://127.0.0.1:8112/api/hello" -TimeoutSec 5; break } catch { $trouble = $_ }
    }
    reg.exe delete $policy /f | Out-Null
    if (-not $hello.version) {
      Get-NetTCPConnection -State Listen -OwningProcess $app.Id -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "    it listens at $($_.LocalAddress):$($_.LocalPort)" }
      throw "Without WebView2 the app did not show itself in the browser ($trouble)."
    }
    if ($app.HasExited) { throw "Without WebView2 the app ended at once." }
    $page = Invoke-WebRequest "http://127.0.0.1:8112/" -TimeoutSec 10
    if ($page.Content -notmatch "Nuclear Thunder Live") { throw "The page in the browser is not the app's." }
    Write-Host "ok  without WebView2 the app shows itself in the browser (version $($hello.version))"
    $app | Stop-Process -Force
  }
  "released" {
    Run-Setup @("/S")
    Try-App (Installed-Program) @("--update-now")
    Try-App (Unpack (Join-Path $env:RUNNER_TEMP "released")) @("--update-now")
  }
  "update" {
    Try-App (Unpack (Join-Path $env:RUNNER_TEMP "update")) @("--update")
    Run-Setup @("/S")
    Try-App (Installed-Program) @("--update")
  }
}

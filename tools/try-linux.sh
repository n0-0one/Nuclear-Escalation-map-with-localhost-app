#!/bin/bash
# Uses the finished Linux download the way a person would, on a screen nobody sees:
#   tools/try-linux.sh out/Nuclear-Thunder-Live-Linux.AppImage out/screenshots
# Opens the window, looks whether something is drawn, makes a problem report, opens
# the map in a "browser", lets a "phone" in, and lets a copy that takes itself for an
# old version install the newest one from GitHub.
# Needs: Xvfb, a window manager (openbox), dbus-run-session, ImageMagick, curl, python3.
set -u
APP=$(realpath "$1"); SHOTS=$(mkdir -p "$2" && realpath "$2"); NAME=${3:-linux}
HERE=$(mktemp -d); export HOME=$HERE/home; mkdir -p "$HOME/Downloads"
unset XDG_DATA_HOME XDG_CONFIG_HOME XDG_CACHE_HOME
# containers and build machines have no FUSE: the AppImage unpacks itself then
[ -e /dev/fuse ] || export APPIMAGE_EXTRACT_AND_RUN=1
export LIBGL_ALWAYS_SOFTWARE=1 NO_AT_BRIDGE=1 GTK_A11Y=none
DATA=$HOME/.local/share/io.github.n0-0one.nuclear-thunder-live
failed=0
# (a process name is cut after fifteen letters; its command line would match this script too)
ok() { echo "  ok    $1"; }
bad() { echo "  FAIL  $1"; failed=1; }
check() { if eval "$2"; then ok "$1"; else bad "$1"; fi; }
# how many different colours a picture of the screen has: a white or black window has a few
screen() { convert "$1" -resize 400x -format "%k" info:; }

echo "== $NAME: $(grep PRETTY_NAME /etc/os-release | cut -d= -f2)"
VERSION=$("$APP" --version 2>&1 | tail -1); check "says its version ($VERSION)" 'echo "$VERSION" | grep -qE "^[0-9]+[.][0-9]+[.][0-9]+$"'

# its own window
D=:$((90 + RANDOM % 900)); Xvfb $D -screen 0 1600x1000x24 >/dev/null 2>&1 & XVFB=$!; export DISPLAY=$D; sleep 1
openbox >/dev/null 2>&1 & WM=$!
NTL_DEMO=kamchatka dbus-run-session -- "$APP" >"$HERE/out.txt" 2>&1 & RUN=$!
for _ in $(seq 60); do sleep 1; grep -q '"waiting":false' "$DATA/start.json" 2>/dev/null && break; done
check "the window came to life" 'grep -q "\"waiting\":false" "$DATA/start.json"'
sleep 9; import -window root "$SHOTS/$NAME-window.png"
colours=$(screen "$SHOTS/$NAME-window.png"); check "something is drawn ($colours colours)" '[ "$colours" -gt 10000 ]'
check "it works in the usual way" 'grep -q "\"mode\":0" "$DATA/start.json"'
pkill -x nuclear-thunder; sleep 1; wait $RUN 2>/dev/null; kill $WM $XVFB; unset DISPLAY

# a report without any window
"$APP" --report "tried by a script" >"$HERE/report.txt" 2>&1
ZIP=$(ls "$HOME"/Downloads/Nuclear-Thunder-Live-report-*.zip 2>/dev/null | head -1)
check "makes a problem report" '[ -n "$ZIP" ] && python3 -m zipfile -l "$ZIP" | grep -q report.json'
check "the report knows this system" 'python3 -c "import zipfile,json,sys; r=json.loads(zipfile.ZipFile(sys.argv[1]).read(\"report.json\")); assert r[\"app\"][\"computer\"][\"os\"] and r[\"what_happened\"]==\"tried by a script\"" "$ZIP"'

# in a browser tab; without a screen it goes there by itself
mkdir -p "$HERE/bin"; printf '#!/bin/sh\necho "$1" > "%s"\n' "$HERE/opened" > "$HERE/bin/xdg-open"; chmod +x "$HERE/bin/xdg-open"
PATH=$HERE/bin:$PATH "$APP" >"$HERE/tab.txt" 2>&1 & TAB=$!
for _ in $(seq 40); do sleep 0.5; [ -s "$HERE/opened" ] && break; done
URL=$(cat "$HERE/opened" 2>/dev/null); check "opens itself in the browser ($URL)" '[[ $URL == http://127.0.0.1:* ]]'
check "the page is there" 'curl -sf "$URL" | grep -q "Nuclear Thunder Live"'
check "the phone page is there" 'curl -sf "${URL}phone" | grep -q "apple-mobile-web-app"'
STATUS=$(curl -sf -X POST -d '{"cmd":"share_open"}' "${URL}api/cmd" || (sleep 1; curl -sf -X POST -d '{"cmd":"share_status"}' "${URL}api/cmd"))
PHONE=$(echo "$STATUS" | python3 -c 'import json,sys; a=json.load(sys.stdin)["ok"]; print(a["addresses"][0]["url"] if a["addresses"] else "")' 2>/dev/null)
if [ -n "$PHONE" ]; then
  check "a phone gets in with the key" 'curl -sf -H "X-Key: ${PHONE#*#k=}" "${PHONE%%#*}api/lite" | grep -q "\"now\""'
  check "and not without it" '[ "$(curl -s -o /dev/null -w "%{http_code}" "${PHONE%%#*}api/lite")" = 401 ]'
else
  echo "  --    no local network here, so no phone"
fi
pkill -x nuclear-thunder; sleep 1; wait $TAB 2>/dev/null

# updating: a copy that is told that it is an old one gets the newest published version
OLD=$APP; case $APP in *.AppImage) OLD=$HOME/Downloads/Copy.AppImage; cp "$APP" "$OLD"; echo "not the published file" >>"$OLD";; esac
BEFORE=$(sha256sum <"$OLD")
PATH=$HERE/bin:$PATH NTL_PRETEND_VERSION=1.0.0 "$OLD" --update >"$HERE/update.txt" 2>&1
NEWEST=$(grep -oE "newest version is [0-9.]+[0-9]" "$HERE/update.txt" | grep -oE "[0-9.]+$")
check "reaches GitHub and finds the newest version ($NEWEST)" '[ -n "$NEWEST" ]'
if grep -q "does not list a checksum" "$HERE/update.txt"; then
  echo "  --    $NEWEST has no download for Linux yet, so there is nothing to install"
else
  check "installs it ($(tail -1 "$HERE/update.txt"))" 'grep -q "The new version is starting" "$HERE/update.txt"'
  check "it is $NEWEST now" '[ "$("$OLD" --version 2>/dev/null | tail -1)" = "$NEWEST" ]'
  [ "$OLD" = "$APP" ] || check "the file has been replaced" '[ "$BEFORE" != "$(sha256sum <"$OLD")" ]'
  # started by the old one, which is gone by now: it has to stand on its own feet
  for _ in $(seq 30); do sleep 1; curl -sf -m 2 http://127.0.0.1:8112/api/hello >/dev/null && break; done
  sleep 4
  check "it started by itself and works" 'curl -sf -m 2 http://127.0.0.1:8112/api/hello | grep -q "\"$NEWEST\""'
  pkill -x nuclear-thunder; sleep 1
  "$APP" --report "after the update" >/dev/null 2>&1
  copies=$(ls -d /tmp/appimage_extracted_*/usr/bin/nuclear-thunder-live 2>/dev/null | wc -l)
  check "older unpacked copies are gone ($copies left)" '[ "$copies" -le 1 ]'
fi
echo "  files it made: $(cd "$HOME" && find . -mindepth 1 -maxdepth 4 | grep -i nuclear | sort | tr '\n' ' ')"
[ $failed = 0 ] || { echo "--- output"; tail -20 "$HERE/out.txt" "$HERE/report.txt" "$HERE/tab.txt" "$HERE/update.txt" "$DATA/app.log" 2>/dev/null; }
rm -rf "$HERE"
exit $failed

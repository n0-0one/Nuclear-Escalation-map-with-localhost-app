# User guide

New here? *Settings → Start a demo battle* plays a simulated battle built from the real mission data, so you can learn the app without the game.

## The screen

- **Top left:** the battle. Connection, map, your team and BR bracket. The app works these out by itself; click to change any of them or to read how it decided. If it says *check side*, pick your team there.
- **Filters:** click *SAM sites* (or any other group) to see only that. Click *All* to see everything again. Hold Ctrl to combine groups. *Enemy only* hides your own side.
- **Top right:** follow me, map symbols and overlays (weapon reach, terrain cover, radar reach, names, grid), [your phone](#on-your-phone-or-tablet), the side panel, Settings.
- **Side panel:** *Strike* (alerts and best targets), *Air defence* (what is left of every enemy SAM site, and the ten nearest that still stand), *Convoys*, *Log*.
- **Messages at the top of the map:** red while you are in range of an enemy SAM site, blue or green for the [target guide](#target-guide), amber when many enemy vehicles are together. Click one to see the place.

## The map

- Drag to move, scroll to zoom. **Double-click** flies straight to the vehicles at that spot.
- **Point at** a site, column, ship or building to see what it is made of, with pictures, and what has been destroyed. Click a site for everything about it.
- Zoomed out, sites that would cover each other share one symbol with a count such as `+2`. Point at it for the list.
- A red cross means destroyed, an orange dot damaged. A dashed ring marks a ship that is not on the map right now, placed where it should be by now. An amber band on a road shows how far off an estimated column may be.
- Every call says how sure it is: *confirmed*, *probable* or *marked by you*. The kill feed names a type of vehicle but never which one. The app keeps every such line with all places it can be, and settles it as soon as one is likely enough; until then those places get a `?`, and *Log* says how likely the first of them is. You can mark sites and vehicles yourself in a site's details.

## Target guide

Put your **point of interest** on the game's tactical map near an enemy target. The app shows the direction and distance to the nearest standing enemy vehicle or building, `← 35 m  ↑ 20 m`, as on the game's map with north at the top. From 15 m it says **On target**.

Click a site in the app first to be guided through that one, however far away the point still is: to its radars first, because they guide the missiles, then to the launchers, then to the rest. Rest the point on a target for a second, launch, and move on; the app already points to the next one.

The game does not tell other programs where your yellow **aiming points** are. Two of its own controls help:

- *Link Point of Interest to Aiming Point:* the point of interest moves to the selected aiming point.
- *Select Next / Previous Aiming Point:* go through the ones you have placed.

With both, place your aiming points roughly, then go through them while the app tells you how far each one is off.

## On your phone or tablet

The live map next to your screen, on an iPhone, iPad or Android device. Nothing has to be installed there.

1. Click the **phone** at the top right of the app and then **Connect a phone**. The first time, Windows asks whether it may let devices in: answer **Yes**.
2. Put the phone in the **same Wi-Fi** as the PC.
3. Open the phone's **camera**, point it at the code and tap the link.

No camera at hand? Type the address shown there into the phone's browser, then the six digits.

It stays switched on until you switch it off, so the next time the phone finds the app by itself. Add the page to the phone's home screen to open it like an app. On the phone, tap a site for its details and to mark it, pull the panel up for targets, air defence, convoys and the log, and use the round button to follow your aircraft.

**It does not connect?** Mobile data and a router's guest network do not work, a VPN on either device gets in the way, and some routers keep devices apart (*client isolation*). ESET, Norton, Kaspersky and the like have a firewall of their own, where the app has to be allowed. If the PC is in several networks, the app offers a code for each. On Linux, a firewall may be in the way; the app says which command opens it.

## In the browser

**With the app:** click the phone at the top right, then *In a browser tab → Open*. The same map opens in your own browser, for example on a second screen.

**Without the app:** open the [browser version](https://n0-0one.github.io/Nuclear-Escalation-map-with-localhost-app/) on the PC that runs War Thunder and click **Connect to War Thunder**. Your browser asks whether the page may reach apps on this device; choose **Allow**. It works in Chrome, Edge and Firefox. Safari does not allow it to any page. What only the app can do: your phone, the mini map, earlier battles, and following the battle while the page is closed.

On a phone or tablet the same address shows every map, side and BR bracket to study, and a demo battle. Your own battle comes to it from the [app on your PC](#on-your-phone-or-tablet).

## Earlier battles

The app keeps your last twelve battles by itself, about one or two megabytes each. When no battle is running, the side panel lists them; during one they are at the end of *Log*. Click one to watch it again: play it, or drag along the line at the bottom. The marks on it show when things were destroyed.

## Sizes

- **Whole app:** Settings, or Ctrl and `+` or `−`. Ctrl `0` for normal size.
- **Symbols on the map:** the slider in Settings.
- **Single vehicles appear:** *Sooner*, *Normal* or *Later* while zooming in.

## Keys

| Key | |
|---|---|
| `F` | follow me |
| `1` to `9`, with `Shift` to combine | filters |
| `0` | show everything |
| `E` | enemy only |
| `P` | side panel |
| `Esc` | close |
| `Ctrl` `+`, `Ctrl` `−`, `Ctrl` `0` | size of the app |

## Mini map

*Settings → Mini map window* opens a small map that stays on top of other windows: 40 km around you, north at the top. Run War Thunder in borderless or windowed mode to see it over the game. *Click-through* lets the mouse go to the game, *Movable* lets you drag it again.

On Linux this works where the desktop allows windows to stay on top (KDE, GNOME and most others do).

## Updates

The app asks GitHub for a new version once a minute, so it knows about one about a minute after it is out. A message then offers **Update now** or **Later**; during a battle only a small blue button appears at the top right. One click downloads the new version, compares it with the checksum published with the release, installs it and starts the app again. Your settings are kept, a battle that is going on is picked up again, and the changelog opens once. If a security program stops the update, the app tells you and opens the download page for you.

On Linux, the AppImage replaces itself the same way. The package is installed by your system, which asks for your password.

Version 2.9.0 and older cannot find updates any more, because this project has moved to a new address. Download the newest version once by hand and run it.

Map data is separate: it is rebuilt every day from the public datamine when the game's files changed. The app fetches it by itself and uses it from its next start.

## Folders

| | Installed | Portable |
|---|---|---|
| Program and map data | `%LOCALAPPDATA%\Nuclear Thunder Live` | the folder you unpacked |
| Settings, recordings, newer map data | `%APPDATA%\io.github.n0-0one.nuclear-thunder-live` | `user-data` in that folder |
| What the window remembers | `%LOCALAPPDATA%\io.github.n0-0one.nuclear-thunder-live` | `user-data` in that folder |

On Linux everything is in `~/.local/share/io.github.n0-0one.nuclear-thunder-live`.

Want to change from the installed to the portable version? [`tools/move-to-one-folder.ps1`](../tools/move-to-one-folder.ps1) sets it up in a folder you choose and copies your settings and recordings over.

## Uninstalling

*Settings → Uninstall* shows everything that will be deleted, with its folder and size: the program, map data, settings, your battle recordings, shortcuts, downloaded updates, and the entries in Windows' list of apps and in its firewall. Nothing happens until you confirm, and it cannot be undone, so copy recordings you want to keep. War Thunder and your replays are not touched. A portable copy only deletes its own files, even if you unpacked it next to others.

Removing it in Windows' own settings works too, but keeps your settings and recordings unless you tick the box for them.

## Linux

- **It does not start or the window stays white?** Close it and start it again: the app notices that the last start came to nothing and tries a safer way by itself, in the end a tab in your browser. You can go there directly with `--safe` or `--browser` behind the program's name in a terminal. `--window` makes it forget that.
- **"Permission denied"** when you open the AppImage: it has to be allowed to run first, `chmod +x Nuclear-Thunder-Live-Linux.AppImage`.
- **Steam Deck:** use it in Desktop Mode, or open it on your phone and keep the Deck's screen for the game.
- `--report` writes a [problem report](#if-something-looks-wrong) without opening a window, and `--update` installs the newest version.

## If something looks wrong

*Settings → Report a problem* makes one file with everything needed to find the cause: what you wrote, screenshots you add, the app's own notes, your system, and what the game's page reported in the last ten minutes. With it the same battle can be played back and looked at. So report best right after it happened. The file is saved on your computer and the app opens the form on GitHub; you drag the file in and send it. Nothing is sent by itself. It contains player names from the kill feed, but not your name and no files of yours.

| | |
|---|---|
| **Stays on "Game not running"** | Open <http://127.0.0.1:8111> in a browser while the game runs. If nothing appears there either, a firewall or another program is blocking the game's page. |
| **Friends and enemies are the wrong way round** | The app finds out by itself which colour is yours. If it is wrong, set *Settings → Colour of your side*, and please report it. |
| **Wrong side or bracket** | Click the battle at the top left and choose them. |
| **The window turned white, black or stiff** | The app brings it back by itself, usually within a few seconds, and the battle goes on in the meantime. |
| **It opens in the browser instead of a window** | On Windows the window is drawn by Microsoft Edge WebView2. Windows 10 and 11 normally have it, the installer fetches it if not, and the portable version then uses your browser instead. The map is the same there. For the window, install [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) from Microsoft and start the app again. |

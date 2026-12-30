# User guide

New here? *Settings → Start a demo battle* plays a simulated battle built from the real mission data, so you can learn the app without the game.

## The screen

- **Top left:** the battle. Connection, map, your team and BR bracket. The app works these out by itself; click to change any of them or to read how it decided. If it says *check side*, pick your team there.
- **Filters:** click *SAM sites* (or any other group) to see only that. Click *All* to see everything again. Hold Ctrl to combine groups. *Enemy only* hides your own side.
- **Top right:** follow me, map symbols and overlays (weapon reach, terrain cover, radar reach, names, grid), the side panel, Settings.
- **Side panel:** *Strike* (alerts and best targets), *Air defence* (the ten nearest standing SAM sites), *Convoys*, *Log*.
- **Messages at the top of the map:** red while you are in range of an enemy SAM site, blue or green for the [target guide](#target-guide), amber when many enemy vehicles are together. Click one to see the place.

## The map

- Drag to move, scroll to zoom. **Double-click** flies straight to the vehicles at that spot.
- **Point at** a site, column, ship or building to see what it is made of, with pictures, and what has been destroyed. Click a site for everything about it.
- Zoomed out, sites that would cover each other share one symbol with a count such as `+2`. Point at it for the list.
- A red cross means destroyed, an orange dot damaged. A dashed ring marks a ship that is not on the map right now, placed where it should be by now. An amber band on a road shows how far off an estimated column may be.
- Every call says how sure it is: *confirmed*, *probable* or *marked by you*. When the kill feed names a type of vehicle but not which one, the places it can still be get a `?`. You can mark sites and vehicles yourself in a site's details.

## Target guide

Put your **point of interest** on the game's tactical map near an enemy target. The app shows the direction and distance to the nearest standing enemy vehicle or building, `← 35 m  ↑ 20 m`, as on the game's map with north at the top. From 15 m it says **On target**. Click a site in the app first to be guided to that one, however far away the point still is.

The game does not tell other programs where your yellow **aiming points** are. Two of its own controls help:

- *Link Point of Interest to Aiming Point:* the point of interest moves to the selected aiming point.
- *Select Next / Previous Aiming Point:* go through the ones you have placed.

With both, place your aiming points roughly, then go through them while the app tells you how far each one is off.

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

## Updates

The app asks GitHub for a new version once a minute, so it knows about one about a minute after it is out. A message then offers **Update now** or **Later**; during a battle only a small blue button appears at the top right. One click downloads the new version, compares it with the checksum published with the release, installs it and starts the app again. Your settings are kept, and the changelog opens once. If a security program stops the update, the app tells you and opens the download page for you.

Version 2.9.0 and older cannot find updates any more, because this project has moved to a new address. Download the newest version once by hand and run it.

Map data is separate: it is rebuilt every day from the public datamine when the game's files changed. The app fetches it by itself and uses it from its next start.

## Folders

| | Installed | Portable |
|---|---|---|
| Program and map data | `%LOCALAPPDATA%\Nuclear Thunder Live` | the folder you unpacked |
| Settings, recordings, newer map data | `%APPDATA%\io.github.n0-0one.nuclear-thunder-live` | `user-data` in that folder |
| What the window remembers | `%LOCALAPPDATA%\io.github.n0-0one.nuclear-thunder-live` | `user-data` in that folder |

Want to change from the installed to the portable version? [`tools/move-to-one-folder.ps1`](../tools/move-to-one-folder.ps1) sets it up in a folder you choose and copies your settings and recordings over.

## Uninstalling

*Settings → Uninstall* shows everything that will be deleted, with its folder and size: the program, map data, settings, your battle recordings, shortcuts, downloaded updates and the entry in Windows' list of apps. Nothing happens until you confirm, and it cannot be undone, so copy recordings you want to keep. War Thunder and your replays are not touched. A portable copy only deletes its own files, even if you unpacked it next to others.

Removing it in Windows' own settings works too, but keeps your settings and recordings unless you tick the box for them.

## If something looks wrong

Open *Settings → Copy diagnostics* during the battle and paste the text into an [issue](https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/issues). It lists what the game reported and how the app read it. *Record this battle* saves everything the game reports to a file on your computer, which helps even more.

| | |
|---|---|
| **Stays on "Game not running"** | Open <http://127.0.0.1:8111> in a browser while the game runs. If nothing appears there either, a firewall or another program is blocking the game's page. |
| **Friends are red and enemies blue** | Turn on *Settings → Swapped team colours*. |
| **Wrong side or bracket** | Click the battle at the top left and choose them. |
| **The window turned white, black or stiff** | The app brings it back by itself, usually within a few seconds, and the battle goes on in the meantime. If it keeps happening, *Copy diagnostics* also lists what failed. |
| **The window stays empty** | The app needs Microsoft Edge WebView2, which Windows 10 and 11 normally have. The installer fetches it; the portable version does not. |

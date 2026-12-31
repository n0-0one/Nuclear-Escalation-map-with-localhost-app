# Nuclear Thunder Live

**A live map for War Thunder's Nuclear Escalation event.** It shows which SAM sites, depots and ships are still standing, where enemy columns are, and how many metres your point of interest is off the target. For Windows and Linux, on your phone or tablet next to the screen, or in the browser with nothing to install. Free, open source, no account.

**[Download](https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/releases/latest)** · [Open in the browser](https://n0-0one.github.io/Nuclear-Escalation-map-with-localhost-app/) · [User guide](docs/guide.md) · [Is it safe?](#is-it-safe) · [Is it allowed?](#is-it-allowed) · [Report a problem](https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/issues)

![Zooming in on a SAM site and moving the point of interest until it is on the launcher](docs/demo.webp)

*The built-in demo battle. You can try everything in it without starting the game.*

## What it does

- **Tracks what is destroyed.** The kill feed only says what was hit, not where. The app works out which one it was: from what vanished, what is missing, where your point of interest had been resting and what else the same player hit. Join halfway through and it still finds much of what was destroyed before you came.
- **Guides your aim.** Put your point of interest near a target and the app says `← 35 m  ↑ 20 m` until it is on it, then leads you to the next one, radars first.
- **Comes along on your phone.** Scan a code and the live map is on your iPhone, iPad or Android device, in the same Wi-Fi, with nothing to install there.
- **Follows enemy columns**, also after they drop off your map, and tells you when many vehicles are in one place and worth a nuke.
- **Knows every vehicle.** All four maps, every BR bracket, both sides, with pictures from the game, weapon reach and radar reach.
- **Shows where you are hidden.** Terrain cover against enemy air defence at your altitude.
- **Finds your battle by itself.** Map, side and BR bracket are recognised within seconds of spawning, whatever colours you have set for friends and enemies.
- **Keeps your last battles**, to watch them again on the map.

![The whole map during a battle](docs/screenshot.webp)

![The same battle on a phone: the map with the target guide, what is left of the enemy's SAM sites, and the details of one of them](docs/phone.webp)

## Download

| You have | Click to download the [latest version](https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/releases/latest) |
|---|---|
| **Windows 10 or 11** | **[Nuclear-Thunder-Live-Setup.exe](https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/releases/latest/download/Nuclear-Thunder-Live-Setup.exe)**, the installer. It installs for your user only and needs no administrator rights. |
| **Windows**, but you do not want to install anything | **[Nuclear-Thunder-Live-Portable.zip](https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/releases/latest/download/Nuclear-Thunder-Live-Portable.zip)**. Unpack it and start the program in it. |
| **Linux or Steam Deck**, any distribution from 2022 or newer | **[Nuclear-Thunder-Live-Linux.AppImage](https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/releases/latest/download/Nuclear-Thunder-Live-Linux.AppImage)**. Allow it to run (right click → Properties → *executable*, or `chmod +x`) and open it. |
| **Ubuntu, Debian or Mint**, and you prefer a package | **[Nuclear-Thunder-Live-Linux.deb](https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/releases/latest/download/Nuclear-Thunder-Live-Linux.deb)** |
| **iPhone, iPad or Android** | Nothing. Start the app on the PC, click the phone at the top right and scan the code. |
| **Just a browser** | Nothing. Open the **[browser version](https://n0-0one.github.io/Nuclear-Escalation-map-with-localhost-app/)** in Chrome, Edge or Firefox on the PC that runs the game and click *Connect* ([how it works](docs/guide.md#in-the-browser)). |

Then start War Thunder. The app connects by itself.

Windows will say *"Windows protected your PC"*, because the installer has no paid signing certificate. *More info → Run anyway* starts it. If you want to check the file first, see below.

## Is it safe?

You should not have to take a stranger's word for it, so here is what you can check.

| | |
|---|---|
| **It only reads** | The app reads the small web page War Thunder itself serves on your computer, `127.0.0.1:8111`, the same one behind the game's browser map. It does not open the game's memory or files, add anything to the game, or press keys and buttons for you. |
| **It talks to GitHub and nobody else** | `raw.githubusercontent.com` for new map data and `github.com` for new versions, which it asks about once a minute. No account, no ads, no statistics. Nothing about you or your battles leaves your computer. (The window itself is drawn by Microsoft WebView2, a part of Windows that may contact Microsoft on its own, as Edge does.) |
| **Your phone talks to your PC only** | The page for phones is off until you switch it on. Then it answers devices in your own network that have the code, shows them the battle and lets them mark targets, nothing else. It never goes over the internet. |
| **It is built in public** | Every release is built from this source code by [GitHub Actions](https://github.com/n0-0one/Nuclear-Escalation-map-with-localhost-app/actions), not on somebody's own computer. Before anything is published, the build installs the app on a clean Windows, uses it, crashes its window on purpose, updates it, uninstalls it and looks for leftovers. The Linux files are opened and used on Ubuntu, Debian, Fedora, Arch and openSUSE. |
| **You can prove your copy is that build** | `gh attestation verify Nuclear-Thunder-Live-Setup.exe --repo n0-0one/Nuclear-Escalation-map-with-localhost-app` (needs [GitHub's command line tool](https://cli.github.com)). Or compare its SHA-256 with `SHA256SUMS.txt` in the release. |
| **It leaves when you ask** | *Settings → Uninstall* lists every file and folder it will delete, then removes all of it, settings, registry and firewall entry included. |

Found a security problem? See [SECURITY.md](SECURITY.md).

## Is it allowed?

Gaijin does not approve or certify any third-party tool, this one included, and could change its rules at any time. This is what its community managers have said in public:

> Usage of such exposed data endpoints is generally permissible in forms that cannot be considered an ESP-like overlay.

[OrsonES, June 2026](https://forum.warthunder.com/t/custom-localhost-map-for-air-sim/331827/8), about a map that reads the same local page and shows the heading and range to a clicked objective. That map "seems permissible and shouldn't result in account suspension".

> Generally speaking, using localhost data to display overlays is considered fine and not a bannable offense. However, displaying enemy markers in a markerless mode incorporated into a compass-heading-style UI overlay, which our map tool doesn't do, gives advantage over others players. [...] we do not approve using this data in such way even if it is publicly available.

[Stona_WT, May 2024](https://forum.warthunder.com/t/tools-using-data-provided-on-port-8111/106664/197), [repeated in August 2026](https://forum.warthunder.com/t/possible-cheats-developed-for-telemetry-interface/348208/2).

So this app stays a map. It marks nothing in your cockpit view, shows nothing relative to the nose of your aircraft, and does nothing in the game for you. The small mini map window is a plain map with north at the top, like the game's own. If you want to be on the safe side, use the app on a second screen.

## Aiming with it

1. In the app, zoom in on a site or double-click it, and note which launcher or radar you want.
2. In the game, open the tactical map and mark that spot as your **point of interest**.
3. The app shows how far off you are. Correct the mark until it says **On target**.

The game does not tell other programs where your yellow aiming points are, only the point of interest. Bind **Link Point of Interest to Aiming Point** in the game's controls: the point of interest then jumps to whichever aiming point you select, and the app guides you onto each one in turn.

More in the [user guide](docs/guide.md).

## Good to know

- Enemy units are on your map only while your team detects them. The app calls something destroyed when the kill feed says so, or when it is missing while everything around it is visible, and it tells you which of the two it was.
- Positions of columns and ships that are out of sight are estimates, and are drawn as such.
- The game's files give a bomb's yield but not its blast radius, so you set the radius yourself.
- War Thunder has to run in borderless or windowed mode for the mini map to stay on top of it.
- The game's page only answers on the computer the game runs on. That is why a phone needs the app on the PC, and why the browser version only works there. PlayStation and Xbox have no such page.

## Where the data comes from

Unit positions, names and battle ratings come from the public [War Thunder Datamine](https://github.com/gszabi99/War-Thunder-Datamine) by gszabi99 and are refreshed every day by themselves. Weapon ranges, terrain, roads, map pictures and most vehicle pictures come from the [Nuclear Thunder Interactive Map](https://github.com/majorlier/nuclear-thunder-interactive-map) by majorlier, which this project builds on. [NOTICE.md](NOTICE.md) has the full credits.

This is a fan project. It is not affiliated with or endorsed by Gaijin Entertainment.

## Licence

The code is free under the [MIT licence](LICENSE). The game's maps, names and pictures in `data/` belong to Gaijin Entertainment and are not covered by it; see [NOTICE.md](NOTICE.md).

**For developers:** [how it works](docs/how-it-works.md) · [map data and updates](docs/data-updates.md) · [building from source](docs/development.md)

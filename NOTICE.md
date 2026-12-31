# Credits and notices

The code of this project is under the [MIT licence](LICENSE): use it, change it and share it, as long as the licence text stays with it. That does not cover what the game's makers and other people own and what is only used here with credit: everything in `data/` (positions, names, maps, terrain, vehicle artwork) and the pictures in `pipeline/photos/`. Their owners are named below.

**Nuclear Thunder Live** continues two earlier projects:

- [Nuclear Thunder Interactive Map](https://github.com/majorlier/nuclear-thunder-interactive-map) by **majorlier** - the original interactive map. This app uses data that project produces: unit placements, mission rules and unit ranges extracted from the datamine, plus terrain heights, road networks, navigation meshes and tactical map pictures extracted from the game client. Only data is used; the map interface here is new.
- the first live version of this app by the same author, whose field notes on the game's local web interface shaped this one.

Game data comes from the public [War Thunder Datamine](https://github.com/gszabi99/War-Thunder-Datamine) by gszabi99. The exact revisions used are recorded in `data/manifest.json`.

War Thunder, its maps, vehicle names, vehicle artwork and all extracted game data belong to Gaijin Entertainment. This is an unofficial fan project. It is not affiliated with or endorsed by Gaijin Entertainment.

## Pictures of vehicles and ships

The files of the game have no picture of these. The list is also in `pipeline/photos/photos.json`. If one of them is yours and you would rather not see it here, open an issue and it will be removed.

Screenshots of the game, cropped and scaled down:

- Bal, Rubezh, Harpoon launcher - [Gaijin Entertainment](https://warthunder.com/en/news/10373-development-nuclear-escalation-coastal-missile-systems-en)
- Fujian, Type 052D, Gerald R. Ford, Nimitz, Halsey, Oliver Hazard Perry, M939 - [Gaijin Entertainment](https://warthunder.com/en/news/10332-development-nuclear-escalation-new-models-for-ai-vehicles-en)
- Type 054A - [小企鹅咕咕嘎嘎之我的刀盾比比拉布](https://live.warthunder.com/post/1199655/en/)
- M35A2 - [Caff_](https://live.warthunder.com/post/1026752/en/)
- ZIL-131 fuel truck (a ZiS-6 in the game) - [Caff_](https://live.warthunder.com/post/1027352/en/)

Photographs of the real vehicle from Wikimedia Commons, until there is a picture from the game. They were cropped, scaled down and converted to WebP; the changed versions of the CC BY-SA photographs are available under the same licence as the original:

- [9P78-1 TEL Iskander-M.JPG](https://commons.wikimedia.org/wiki/File:9P78-1_TEL_Iskander-M.JPG) - Boevaya mashina - [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)
- [HEMTT M978A4 Colorado National Guard.jpg](https://commons.wikimedia.org/wiki/File:HEMTT_M978A4_Colorado_National_Guard.jpg) - U.S. National Guard, Tech. Sgt. Wolfram M. Stumpf - public domain
- [ZiL 131 picture1.JPG](https://commons.wikimedia.org/wiki/File:ZiL_131_picture1.JPG) - Alf van Beem - [CC0](https://creativecommons.org/publicdomain/zero/1.0/)
- [КамАЗ-43101.JPG](https://commons.wikimedia.org/wiki/File:КамАЗ-43101.JPG) - Milhouse35 - [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/)
- [Army fuel tanker based on KamAZ-63501 chassis during the "Armiya 2020" exhibition.jpg](https://commons.wikimedia.org/wiki/File:Army_fuel_tanker_based_on_KamAZ-63501_chassis_during_the_%22Armiya_2020%22_exhibition.jpg) - Kirill Borisenko - [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)
- [M116 howitzer and M49 truck.jpg](https://commons.wikimedia.org/wiki/File:M116_howitzer_and_M49_truck.jpg) - Greg Goebel - [CC BY-SA 2.0](https://creativecommons.org/licenses/by-sa/2.0/)

## Software

- [Tauri](https://tauri.app) - MIT or Apache-2.0
- [Preact](https://preactjs.com) and [@preact/signals](https://github.com/preactjs/signals) - MIT
- [serde](https://serde.rs), [ureq](https://github.com/algesten/ureq), [sha2](https://github.com/RustCrypto/hashes), [native-tls](https://github.com/sfackler/rust-native-tls), [flate2](https://github.com/rust-lang/flate2-rs), [if-addrs](https://github.com/messense/if-addrs), [windows-rs](https://github.com/microsoft/windows-rs) - MIT, Apache-2.0 or BSD
- [zip](https://github.com/zip-rs/zip2) and [qrcodegen](https://www.nayuki.io/page/qr-code-generator-library) - MIT
- The Linux AppImage also carries libraries of Ubuntu 22.04 so that it runs everywhere, among them [WebKitGTK](https://webkitgtk.org), [GTK](https://gtk.org) and [GLib](https://gitlab.gnome.org/GNOME/glib) - LGPL 2.1 or later, unchanged; their source code is in [Ubuntu's archive](https://packages.ubuntu.com/jammy/)

Exact versions are pinned in `Cargo.lock` and `ui/package-lock.json`.

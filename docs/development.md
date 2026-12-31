# Building from source

## Layout

| Folder | What it is |
|---|---|
| `crates/engine` | The engine (Rust): reads the game, recognises the battle, tracks units and columns. No user interface. Includes a battle simulator. |
| `crates/web` | The same engine as WebAssembly, for the version that needs no download. |
| `desktop` | The app shell for Windows and Linux (Tauri 2): windows, updates, uninstalling, the firewall entry. |
| `ui` | The interface (TypeScript, Preact, plain canvas). `src/phone` is the light page for phones, `src/web` the page without a download. |
| `pipeline` | Builds the data pack from the datamine (Python). |
| `data` | The built data pack. |

## Requirements

Rust (stable), Node.js 22, and

- for the Windows app the Visual Studio C++ build tools and WebView2,
- for the Linux app `libwebkit2gtk-4.1-dev librsvg2-dev patchelf libssl-dev` (names on Ubuntu).

## Test

```bash
cargo test --release -p ntl-engine --features dev
```

This plays simulated battles on every map, side and BR bracket and checks the engine's picture against what really happened in the simulation. It also covers what the real game does and a simulation does not by itself: lost answers, "no map" in the middle of a battle, coming back to a battle, a restarted game.

```bash
cargo run --release -p ntl-engine --example measure
```

This measures how good the engine is rather than whether it works: how fast and how surely battles are recognised (also with swapped or home-made colours, and when joining late), how many destroyed targets are found, how soon, and how many calls are wrong. Run it before and after a change to `ident.rs`, `ledger.rs` or `world.rs`. `why` behind it explains every wrong call.

```bash
cargo test --release -p ntl-desktop --features custom-protocol
cd ui && node --test "test/*.test.ts"
```

The first checks updating, window recovery and uninstalling, the second the map's geometry. On every push the build also tries the finished downloads on a clean Windows (`tools/try-windows.ps1`): it uses the app like a person would, uninstalls it from its own settings and looks for anything left behind (`tools/find-traces.ps1`), ends and freezes the processes that draw the window one after the other and waits for the map to come back on the screen, and installs the newest published version from inside the app. For that last part `NTL_PRETEND_VERSION=1.0.0` makes a copy believe that it is an old one. The pictures it takes are attached to the run as `windows-screenshots`.

`tools/try-linux.sh` does the same for Linux: the AppImage and the package are opened, used, asked for a report and visited by a "phone" on six distributions.

## Run in a browser (no game needed)

```bash
cd ui && npm ci && npm run build && cd ..
cargo run --release -p ntl-engine --features dev --bin ntl-dev
```

Open `http://127.0.0.1:8777` and start the demo battle from Settings. `--phone` lets phones in your network in and prints the address.

## Look into a problem report

```bash
cargo run --release -p ntl-engine --features dev --bin ntl-dev -- --replay report.zip
```

This plays back what the player's game reported, so the engine sees exactly the same battle. `report.json` in the ZIP has the rest: what the player wrote, the system, the settings and what the app had made of the battle.

## The browser version

```bash
rustup target add wasm32-unknown-unknown
tools/build-web.sh
```

`ui/dist-web` can then be served by any web server. The **Browser version** workflow puts it on the project's GitHub Pages after every release and whenever there is new map data; the owner switches Pages on once (*Settings → Pages → Source: GitHub Actions*).

## Build the app

```bash
cd ui && npm ci && npm run build && cd ../desktop
npx @tauri-apps/cli@2 build
```

The result is in `target/release/bundle/`: an installer on Windows, an AppImage and a package on Linux. To publish a release, run the **Build and test** workflow from the Actions tab and type the version tag (for example `v2.0.1`) into the *release* box, or push a tag that starts with `v`. The release gets the installer, a portable ZIP, the two Linux files, checksums and a signed statement about how they were built. Right after that, the build installs the version before on a clean Windows, presses *Update* in it and checks that the new one comes up, because that is how everybody else gets it.

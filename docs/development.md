# Building from source

## Layout

| Folder | What it is |
|---|---|
| `crates/engine` | The engine (Rust): reads the game, recognises the battle, tracks units and columns. No user interface. Includes a battle simulator. |
| `desktop` | The Windows app shell (Tauri 2): window, mini map window, data updates. |
| `ui` | The interface (TypeScript, Preact, plain canvas). |
| `pipeline` | Builds the data pack from the datamine (Python). |
| `data` | The built data pack. |

## Requirements

Rust (stable), Node.js 22, and for the Windows app the Visual Studio C++ build tools and WebView2.

## Test

```bash
cargo test --release -p ntl-engine
```

This plays simulated battles on every map, side and BR bracket and checks the engine's picture against what really happened in the simulation. It also covers what the real game does and a simulation does not by itself: lost answers, "no map" in the middle of a battle, coming back to a battle, a restarted game.

```bash
cargo test --release -p ntl-desktop --features custom-protocol
cd ui && node --test "test/*.test.ts"
```

The first checks updating, window recovery and uninstalling, the second the map's geometry. On every push the build also tries the finished downloads on a clean Windows (`tools/try-windows.ps1`): it uses the app like a person would, uninstalls it from its own settings and looks for anything left behind (`tools/find-traces.ps1`), ends and freezes the processes that draw the window one after the other and waits for the map to come back on the screen, and installs the newest published version from inside the app. For that last part `NTL_PRETEND_VERSION=1.0.0` makes a copy believe that it is an old one. The pictures it takes are attached to the run as `windows-screenshots`.

## Run in a browser (no game needed)

```bash
cd ui && npm ci && npm run build && cd ..
cargo run --release -p ntl-engine --features dev --bin ntl-dev
```

Open `http://127.0.0.1:8777` and start the demo battle from Settings.

## Build the Windows app

```bash
cd ui && npm ci && npm run build && cd ../desktop
npx @tauri-apps/cli@2 build
```

The installer is written to `target/release/bundle/nsis/`. To publish a release, run the **Build and test** workflow from the Actions tab and type the version tag (for example `v2.0.1`) into the *release* box, or push a tag that starts with `v`. The release gets the installer, a portable ZIP, checksums and a signed statement about how they were built. Right after that, the build installs the version before on a clean Windows, presses *Update* in it and checks that the new one comes up, because that is how everybody else gets it.

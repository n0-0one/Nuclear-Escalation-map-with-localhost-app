#!/bin/bash
# Builds the version without a download into ui/dist-web: the interface, the
# engine as WebAssembly and the map data. Any web server can serve the folder.
#   rustup target add wasm32-unknown-unknown; (cd ui && npm ci); tools/build-web.sh
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release -p ntl-web --target wasm32-unknown-unknown
(cd ui && npm run build:web)
cp target/wasm32-unknown-unknown/release/ntl_web.wasm ui/dist-web/engine.wasm
rm -rf ui/dist-web/pack && cp -r data ui/dist-web/pack
cp LICENSE NOTICE.md ui/dist-web/
rm -f ui/dist-web/awake.mp4 ui/dist-web/touch-icon.png
touch ui/dist-web/.nojekyll
du -sh ui/dist-web

#!/usr/bin/env bash
# Compila la versione web (WebAssembly + PWA installabile) in dist/web.
# Requisiti: rustup target add wasm32-unknown-unknown
#            cargo install wasm-bindgen-cli --version <stessa versione di wasm-bindgen nel Cargo.lock>
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=dist/web
# strip=false: wasm-bindgen ha bisogno della sezione target_features.
CARGO_PROFILE_RELEASE_STRIP=false cargo build --release -p npt-app --lib --target wasm32-unknown-unknown
rm -rf "$OUT" && mkdir -p "$OUT"
wasm-bindgen --target web --no-typescript --out-dir "$OUT" target/wasm32-unknown-unknown/release/npt_app.wasm
if command -v wasm-opt >/dev/null; then
  wasm-opt -Oz -o "$OUT/npt_app_bg.wasm" "$OUT/npt_app_bg.wasm"
fi
cp web/index.html web/manifest.webmanifest web/vercel.json web/*.png "$OUT/"
VERSIONE="$(git rev-parse --short HEAD 2>/dev/null || date +%s)-$(date +%s)"
sed "s/VERSIONE/$VERSIONE/" web/sw.js > "$OUT/sw.js"
echo "Versione web pronta in $OUT"
echo "Prova in locale:  python3 -m http.server 8080 --directory $OUT   e apri http://localhost:8080"

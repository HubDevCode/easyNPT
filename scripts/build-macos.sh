#!/usr/bin/env bash
# Crea "NPT easy.app" (binario universale Apple Silicon + Intel) in dist/. Da eseguire su un Mac.
# Requisiti: Xcode Command Line Tools, rustup target add aarch64-apple-darwin x86_64-apple-darwin
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="$(grep -m1 '^version' npt-app/Cargo.toml | cut -d'"' -f2)"
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo build --release -p npt-app --bin npt-app --target "$t"
done
APP="dist/NPT easy.app"
rm -rf "$APP" && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create -output "$APP/Contents/MacOS/npt-app" \
  target/aarch64-apple-darwin/release/npt-app target/x86_64-apple-darwin/release/npt-app
ICONSET="$(mktemp -d)/icona.iconset" && mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s web/icona-512.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) web/icona-512.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/icona.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>NPT easy</string>
  <key>CFBundleDisplayName</key><string>NPT easy</string>
  <key>CFBundleIdentifier</key><string>it.netpacket.npteasy</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleExecutable</key><string>npt-app</string>
  <key>CFBundleIconFile</key><string>icona</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
# Firma "ad hoc": senza un certificato Apple il primo avvio va autorizzato con tasto destro → Apri.
codesign --force --deep -s - "$APP"
(cd dist && ditto -c -k --keepParent "NPT easy.app" "npt-easy-macos.zip")
echo "Pronto: $APP e dist/npt-easy-macos.zip"

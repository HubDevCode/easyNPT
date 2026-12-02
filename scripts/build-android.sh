#!/usr/bin/env bash
# Compila l'APK Android di NPT easy in dist/npt-easy.apk.
# Requisiti: Android SDK (build-tools + una piattaforma) e NDK, JDK (keytool),
#            rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
#            cargo install cargo-ndk
# Installazione sul telefono (debug USB attivo):  adb install -r dist/npt-easy.apk
set -euo pipefail
cd "$(dirname "$0")/.."
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
NDK="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* | sort -V | tail -1)}"
BT="$(ls -d "$SDK"/build-tools/* | sort -V | tail -1)"
JAR="$(ls -d "$SDK"/platforms/android-*/android.jar | sort -V | tail -1)"
VERSION="$(grep -m1 '^version' npt-app/Cargo.toml | cut -d'"' -f2)"
CODE="$(echo "$VERSION" | awk -F. '{print $1*10000 + $2*100 + $3}')"
OUT=build/android
export ANDROID_NDK_HOME="$NDK"

rm -rf "$OUT" && mkdir -p "$OUT/apk" dist
# ABIS="x86_64" per una build veloce da provare sull'emulatore.
TARGETS=""
for a in ${ABIS:-arm64-v8a armeabi-v7a x86_64}; do TARGETS="$TARGETS -t $a"; done
cargo ndk $TARGETS -P 26 -o "$OUT/apk/lib" build --release -p npt-app --lib

"$BT/aapt2" compile --dir android/res -o "$OUT/res.zip"
"$BT/aapt2" link -o "$OUT/unaligned.apk" -I "$JAR" --manifest android/AndroidManifest.xml \
    --min-sdk-version 26 --target-sdk-version 35 --version-code "$CODE" --version-name "$VERSION" "$OUT/res.zip"
(cd "$OUT/apk" && zip -q -r -0 ../unaligned.apk lib)
"$BT/zipalign" -P 16 -f 4 "$OUT/unaligned.apk" "$OUT/aligned.apk"

# Firma: con una chiave di rilascio stabile gli aggiornamenti si installano sopra la versione
# precedente (senza perdere i progetti salvati). Variabili (es. secret di GitHub Actions):
#   ANDROID_KEYSTORE_B64 (keystore in base64), ANDROID_KEYSTORE_PASSWORD, ANDROID_KEY_ALIAS
# Senza, si usa la chiave di debug standard di Android (creata se manca).
if [ -n "${ANDROID_KEYSTORE_B64:-}" ]; then
  KS="$OUT/release.keystore"
  echo "$ANDROID_KEYSTORE_B64" | base64 -d > "$KS"
  KS_PASS="${ANDROID_KEYSTORE_PASSWORD:?manca ANDROID_KEYSTORE_PASSWORD}"
  ALIAS="${ANDROID_KEY_ALIAS:-npteasy}"
else
  echo "Attenzione: firma con la chiave di debug (gli aggiornamenti richiedono di disinstallare l'app)."
  KS="$HOME/.android/debug.keystore"
  KS_PASS=android
  ALIAS=androiddebugkey
  if [ ! -f "$KS" ]; then
    mkdir -p "$(dirname "$KS")"
    keytool -genkeypair -keystore "$KS" -storepass android -keypass android -alias androiddebugkey \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
  fi
fi
"$BT/apksigner" sign --ks "$KS" --ks-pass "pass:$KS_PASS" --key-pass "pass:$KS_PASS" --ks-key-alias "$ALIAS" \
    --out dist/npt-easy.apk "$OUT/aligned.apk"
echo "APK pronto: dist/npt-easy.apk"

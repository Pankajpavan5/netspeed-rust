#!/usr/bin/env bash
# Builds netspeed-debug.apk: Rust cdylib (arm64) + tiny Java activity.
# Requires: ANDROID_JAR (platform android.jar), ANDROID_NDK_HOME, JDK 17+,
# aapt2, d8, zipalign, apksigner, zip on PATH. Rust target
# aarch64-linux-android must be installed.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ANDROID_JAR="${ANDROID_JAR:?set ANDROID_JAR to platforms/android-*/android.jar}"
NDK="${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME to the NDK directory}"
OUT="$ROOT/netspeed-debug.apk"
WORK="$ROOT/build-apk"
API=23

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android${API}-clang"

echo ">> cargo build (aarch64-linux-android, cdylib)"
cargo build --release --target aarch64-linux-android --manifest-path "$ROOT/Cargo.toml"

rm -rf "$WORK"
mkdir -p "$WORK/classes" "$WORK/stage/lib/arm64-v8a"
cp "$ROOT/target/aarch64-linux-android/release/libnetspeed.so" "$WORK/stage/lib/arm64-v8a/"

echo ">> javac + d8"
javac --release 17 -cp "$ANDROID_JAR" -d "$WORK/classes" \
  "$ROOT/android/src/com/pankajpavan5/netspeed/"*.java
d8 --min-api "$API" --output "$WORK/stage" "$WORK"/classes/com/pankajpavan5/netspeed/*.class

echo ">> aapt2 link + pack"
aapt2 link -o "$WORK/unsigned.apk" -I "$ANDROID_JAR" \
  --manifest "$ROOT/android/AndroidManifest.xml" \
  --min-sdk-version "$API" --target-sdk-version 34
(cd "$WORK/stage" && zip -qr "$WORK/unsigned.apk" classes.dex lib)

echo ">> zipalign + sign (debug key)"
zipalign -f 4 "$WORK/unsigned.apk" "$WORK/aligned.apk"
KEY="$WORK/debug.keystore"
if [ ! -f "$KEY" ]; then
  keytool -genkeypair -keystore "$KEY" -storepass android -keypass android \
    -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 \
    -dname "CN=Android Debug,O=Android,C=US" >/dev/null 2>&1
fi
apksigner sign --ks "$KEY" --ks-pass pass:android --out "$OUT" "$WORK/aligned.apk"
apksigner verify "$OUT"
echo ">> built: $OUT"

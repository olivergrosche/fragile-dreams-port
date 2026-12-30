#!/usr/bin/env bash
# Builds fragiledreams.apk without Gradle: android/build-apk.sh [--no-rust]. See README.md here for what it needs.
# The result contains your game's translated code: it is for your own devices only, do not share it.
set -euo pipefail; unset MSYS_NO_PATHCONV
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"; cd "$ROOT/port"; . android/env.sh
VERSION=${VERSION:-0.2.0}; CODE=${CODE:-7}; LIBS="${FD_LIBS:-$ROOT/android-libs}"; DRIVER="${FD_DRIVER:-$ROOT/treiber/v39}"
KS="${FD_KEYSTORE:-$LIBS/fd.keystore}"; PASS="${FD_KEYSTORE_PASS:-fragiledreams}"
BT="$(cygpath -u "$SDK")/build-tools/${BUILD_TOOLS:-35.0.0}"; JAR="$SDK/platforms/android-35/android.jar"
[ -n "${JAVA_HOME:-}" ] && export PATH="$(cygpath -u "$JAVA_HOME")/bin:$PATH"
[ "${1:-}" = --no-rust ] || cargo build --release -p fragiledreams-android --target aarch64-linux-android
CODELIB=$(ls -t "$ROOT"/data/code-android/*.code | head -1)
B="$ROOT/work/apk"; L="$B/lib/arm64-v8a"; rm -rf "$B"; mkdir -p "$B/res/drawable" "$B/classes" "$L"
if [ -f "$LIBS/icon.png" ]; then cp "$LIBS/icon.png" "$B/res/drawable/icon.png"; else cp android/icon.png "$B/res/drawable/icon.png"; fi
sed -e "s/@VERSION@/$VERSION/;s/@CODE@/$CODE/" android/AndroidManifest.xml > "$B/AndroidManifest.xml"
"$BT/aapt2.exe" compile --dir "$B/res" -o "$B/res.zip"
"$BT/aapt2.exe" link -o "$B/unsigned.apk" -I "$JAR" --manifest "$B/AndroidManifest.xml" "$B/res.zip" --min-sdk-version 31 --target-sdk-version 35
SDL="$(cygpath -m "$LIBS/sdl3.jar")"
javac -nowarn --release 11 -cp "$JAR;$SDL" -d "$B/classes" $(find android/java -name '*.java')
"$BT/d8.bat" --release --min-api 31 --lib "$JAR" --output "$(cygpath -m "$B")" $(find "$B/classes" -name '*.class') "$SDL"
"$NDK/bin/llvm-strip.exe" -o "$L/libmain.so" target/aarch64-linux-android/release/libmain.so
"$NDK/bin/llvm-strip.exe" -o "$L/libgamecode.so" "$CODELIB"
cp "$LIBS/"*.so "$L/"
if [ -f "$DRIVER/meta.json" ]; then mkdir -p "$B/assets/driver"; cp "$DRIVER/"* "$B/assets/driver/"; fi
(cd "$B" && jar --update --file unsigned.apk --no-manifest classes.dex lib $([ -d assets ] && echo assets))
"$BT/zipalign.exe" -f -P 16 4 "$B/unsigned.apk" "$B/aligned.apk"
[ -f "$KS" ] || keytool -genkeypair -keystore "$KS" -storepass "$PASS" -keypass "$PASS" -alias fd -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Fragile Dreams" >/dev/null 2>&1
"$BT/apksigner.bat" sign --ks "$KS" --ks-pass "pass:$PASS" --key-pass "pass:$PASS" --out "$ROOT/fragiledreams.apk" "$B/aligned.apk"
"$BT/apksigner.bat" verify "$ROOT/fragiledreams.apk"; rm -f "$ROOT/fragiledreams.apk.idsig"; ls -l "$ROOT/fragiledreams.apk"

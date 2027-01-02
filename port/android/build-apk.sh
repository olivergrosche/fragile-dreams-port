#!/usr/bin/env bash
# Builds fragiledreams.apk without Gradle: android/build-apk.sh [--no-rust]. See README.md here for what it needs.
# There is nothing of the game in it: the app makes the game's code on the device, from the player's own disc image.
set -euo pipefail; unset MSYS_NO_PATHCONV
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"; cd "$ROOT/port"; . android/env.sh
VERSION=${VERSION:-0.6.2}; CODE=${CODE:-16}; LIBS="${FD_LIBS:-$ROOT/android-libs}"; DRIVER="${FD_DRIVER:-$ROOT/treiber/v39}"
KS="${FD_KEYSTORE:-$LIBS/fd.keystore}"; PASS="${FD_KEYSTORE_PASS:-fragiledreams}"
BT="$(cygpath -u "$SDK")/build-tools/${BUILD_TOOLS:-35.0.0}"; JAR="$SDK/platforms/android-35/android.jar"
[ -n "${JAVA_HOME:-}" ] && export PATH="$(cygpath -u "$JAVA_HOME")/bin:$PATH"
# No paths of this PC in the app.
CH="$(cygpath -m "${CARGO_HOME:-$HOME/.cargo}")"; RT="$(cygpath -m "$ROOT")"
for from in "$RT=fragiledreams" "$CH=cargo" "$(cygpath -w "$RT")=fragiledreams" "$(cygpath -w "$CH")=cargo"; do CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS+=" --remap-path-prefix=$from"; done
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS CFLAGS_aarch64_linux_android="-ffile-prefix-map=$CH=cargo -ffile-prefix-map=$RT=fragiledreams"
[ "${1:-}" = --no-rust ] || cargo build --release -p fragiledreams-android --target aarch64-linux-android
B="$ROOT/work/apk"; L="$B/lib/arm64-v8a"; rm -rf "$B"; mkdir -p "$B/res/drawable" "$B/classes" "$L"
cp android/icon.png "$B/res/drawable/icon.png"
sed -e "s/@VERSION@/$VERSION/;s/@CODE@/$CODE/" android/AndroidManifest.xml > "$B/AndroidManifest.xml"
"$BT/aapt2.exe" compile --dir "$B/res" -o "$B/res.zip"
"$BT/aapt2.exe" link -o "$B/unsigned.apk" -I "$JAR" --manifest "$B/AndroidManifest.xml" "$B/res.zip" --min-sdk-version 31 --target-sdk-version 35
SDL="$(cygpath -m "$LIBS/sdl3.jar")"
javac -nowarn -encoding UTF-8 --release 11 -cp "$JAR;$SDL" -d "$B/classes" $(find android/java -name '*.java')
"$BT/d8.bat" --release --min-api 31 --lib "$JAR" --output "$(cygpath -m "$B")" $(find "$B/classes" -name '*.class') "$SDL"
"$NDK/bin/llvm-strip.exe" -o "$L/libmain.so" target/aarch64-linux-android/release/libmain.so
for lib in "$LIBS/"*.so; do "$NDK/bin/llvm-strip.exe" -o "$L/$(basename "$lib")" "$(cygpath -m "$lib")"; done
# What the compiler needs on the device (see README.md): musl's loader, libgcc_s and Android's libraries to link with.
cp "$LIBS/musl/ld-musl-aarch64.so.1" "$L/libmusl.so"
S="$B/assets/support"; SYS=sysroot/usr/lib/aarch64-linux-android/31; CL=lib/clang/21/lib/linux; mkdir -p "$S/$SYS" "$S/$CL/aarch64" "$S/musl" "$B/assets/start"
for f in crtbegin_so.o crtend_so.o libc.so libm.so libdl.so liblog.so; do cp "$NDK/$SYS/$f" "$S/$SYS/"; done
cp "$NDK/$CL/libclang_rt.builtins-aarch64-android.a" "$S/$CL/"; cp "$NDK/$CL/aarch64/libunwind.a" "$S/$CL/aarch64/"; cp "$LIBS/musl/libgcc_s.so.1" "$S/musl/"
(cd "$S" && find . -type f | sed 's|^\./||' | sort) > "$B/assets/support.txt"
cp app/start/hintergrund.jpg app/start/titel.ttf "$B/assets/start/"; [ -f "$LIBS/LICENCES.txt" ] && cp "$LIBS/LICENCES.txt" "$B/assets/"
if grep -laiE "users[\\\\/]+$(id -un)" "$L"/*.so; then echo "paths of this PC in the app"; exit 1; fi
if unzip -l "$B/unsigned.apk" | grep -q gamecode; then echo "game code in the app"; exit 1; fi
if [ -f "$DRIVER/meta.json" ]; then mkdir -p "$B/assets/driver"; cp "$DRIVER/"* "$B/assets/driver/"; fi
(cd "$B" && jar --update --file unsigned.apk --no-manifest classes.dex lib $([ -d assets ] && echo assets))
"$BT/zipalign.exe" -f -P 16 4 "$B/unsigned.apk" "$B/aligned.apk"
[ -f "$KS" ] || keytool -genkeypair -keystore "$KS" -storepass "$PASS" -keypass "$PASS" -alias fd -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Fragile Dreams" >/dev/null 2>&1
"$BT/apksigner.bat" sign --ks "$KS" --ks-pass "pass:$PASS" --key-pass "pass:$PASS" --out "$ROOT/fragiledreams.apk" "$B/aligned.apk"
"$BT/apksigner.bat" verify "$ROOT/fragiledreams.apk"; rm -f "$ROOT/fragiledreams.apk.idsig"; ls -l "$ROOT/fragiledreams.apk"

# The Android app

A finished app is with the [releases](https://github.com/olivergrosche/fragile-dreams-port/releases): how to play with it is in the
[README](../../README.md). There is nothing of the game in it. At its first start it copies the files out of the
player's own disc image, translates the game's code and compiles it on the device, with the Rust compiler from rust-lang.org.

This page is for those who want to build the app. The scripts run in Git Bash on Windows.

**Needed:** Rust 1.100 or newer and a C compiler (see [here](../../README.md)), with `rustup target add aarch64-linux-android`, JDK 17, and the
Android SDK with platform 35, build-tools 35.0.0, platform-tools (adb) and NDK 29.0.14206865; for Adreno chips also CMake and Ninja.

1. In the top folder of this repository, make `android-libs` with

   | File | Where from |
   | --- | --- |
   | `libSDL3.so`, `sdl3.jar` | [SDL 3.4.22](https://github.com/libsdl-org/SDL/releases), `SDL3-devel-…-android.zip`: in its `.aar`, `prefab/modules/SDL3-shared/libs/android.arm64-v8a/libSDL3.so` and `classes.jar` |
   | `musl/ld-musl-aarch64.so.1`, `musl/libgcc_s.so.1` | Alpine Linux for aarch64, packages `musl` (1.2.6) and `libgcc` (15.2.0). The Rust compiler for the device is made for musl, and Android cannot start it without them |
   | `libsb4_adrenotools.so`, `libhook_impl.so`, `libmain_hook.so`, `libfile_redirect_hook.so`, `libgsl_alloc_hook.so` | Only for Adreno chips: clone [libadrenotools](https://github.com/bylaws/libadrenotools) with its submodules into `port/android/adrenotools/libadrenotools` and build that folder's parent with the NDK's CMake file (`arm64-v8a`, `android-31`) |

2. Only for Adreno chips: put a Turnip driver (its `meta.json` and library) into `treiber/v39`, or set
   `FD_DRIVER`. The Adreno 840's own driver refuses the shaders; Turnip Gen8 V39 works. Without
   one, the app uses the device's driver.
3. In `port`:

   ```sh
   export ANDROID_HOME=C:/path/to/android-sdk JAVA_HOME=C:/path/to/jdk17
   android/build-apk.sh
   ```

   The key it signs with is made the first time (`android-libs/fd.keystore`). Keep it: without it, a later
   version cannot be installed over this one. An app with your key cannot be installed over the one from the releases either.

Saves are in `Android/data/io.super7.fragiledreams/files/nand`. Android deletes them with the app, so
copy that folder before you uninstall it.

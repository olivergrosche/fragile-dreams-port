# The Android app

There is no finished APK: it contains the translated code of the game, which nobody may share. You
build it on your PC from your own copy, for your own device. These scripts run in Git Bash on Windows.

**Needed:** an arm64 device of about 2021 or newer (it is built for the Cortex-A78, ARMv8.2) with Android 12 or newer and Vulkan 1.3. On the PC: Rust 1.100 or
newer and a C compiler (see the [README](../../README.md)), with `rustup target add aarch64-linux-android`, JDK 17, and the Android SDK with platform 35,
build-tools 35.0.0, platform-tools (adb) and NDK 29.0.14206865; for Adreno chips also CMake and Ninja.

1. Set up the game on the PC first (see the [README](../../README.md)). You need the folder `data/game` from it.
2. In the top folder of this repository, make `android-libs` with

   | File | Where from |
   | --- | --- |
   | `libSDL3.so`, `sdl3.jar` | [SDL 3.4.22](https://github.com/libsdl-org/SDL/releases), `SDL3-devel-…-android.zip`: in its `.aar`, `prefab/modules/SDL3-shared/libs/android.arm64-v8a/libSDL3.so` and `classes.jar` |
   | `libsb4_adrenotools.so`, `libhook_impl.so`, `libmain_hook.so`, `libfile_redirect_hook.so`, `libgsl_alloc_hook.so` | Only for Adreno chips: clone [libadrenotools](https://github.com/bylaws/libadrenotools) with its submodules into `port/android/adrenotools/libadrenotools` and build that folder's parent with the NDK's CMake file (`arm64-v8a`, `android-31`) |

3. Only for Adreno chips: put a Turnip driver (its `meta.json` and library) into `treiber/v39`, or set
   `FD_DRIVER`. The Adreno 840's own driver refuses the shaders; Turnip Gen8 V39 works. Without
   one, the app uses the device's driver.
4. Build the game's code for Android, then the app, in `port`:

   ```sh
   export ANDROID_HOME=C:/path/to/android-sdk JAVA_HOME=C:/path/to/jdk17
   . android/env.sh
   cargo build --release -p fd-code
   FD_NDK=$NDK ./target/release/fd-code PATH/TO/data/game ../data/code-android
   android/build-apk.sh
   ```

   The key it signs with is made the first time (`android-libs/fd.keystore`). Keep it: without it, a later
   version cannot be installed over this one.
5. `adb install ../fragiledreams.apk`, start the app once, then copy the game:
   `MSYS_NO_PATHCONV=1 adb push C:/path/to/data/game /sdcard/Android/data/io.super7.fragiledreams/files/game`
   Then let the app read it, or it says that the game's data is missing:
   `MSYS_NO_PATHCONV=1 adb shell chmod -R a+rwX /sdcard/Android/data/io.super7.fragiledreams/files/game`

Saves are in `Android/data/io.super7.fragiledreams/files/nand`. Android deletes them with the app, so
copy that folder before you uninstall it.

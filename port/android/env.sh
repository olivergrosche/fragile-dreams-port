# The compilers for Android, from the SDK in ANDROID_HOME and its NDK. `local.sh` here, if there is one, sets them (it is not in Git).
_here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"; [ -f "$_here/local.sh" ] && . "$_here/local.sh"
SDK="$(cygpath -m "${ANDROID_HOME:?set ANDROID_HOME to your Android SDK}")"; NDK_VERSION="${NDK_VERSION:-29.0.14206865}"
export ANDROID_NDK_HOME="$SDK/ndk/$NDK_VERSION"; NDK="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/windows-x86_64"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$NDK/bin/aarch64-linux-android31-clang.cmd
export CC_aarch64_linux_android=$NDK/bin/aarch64-linux-android31-clang.cmd CXX_aarch64_linux_android=$NDK/bin/aarch64-linux-android31-clang++.cmd AR_aarch64_linux_android=$NDK/bin/llvm-ar.exe
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C target-cpu=cortex-a78 -C link-arg=-Wl,-z,max-page-size=16384"

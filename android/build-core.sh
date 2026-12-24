#!/bin/sh
# Builds the Rust part for each kind of processor: ./build-core.sh [arm64-v8a armeabi-v7a x86_64]
set -e
cd "$(dirname "$0")/core"
: "${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to the folder of the Android NDK}"
bin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
[ $# -gt 0 ] || set -- arm64-v8a armeabi-v7a
for abi in "$@"; do
  case $abi in
    arm64-v8a) t=aarch64-linux-android; cc=aarch64-linux-android29-clang ;;
    armeabi-v7a) t=armv7-linux-androideabi; cc=armv7a-linux-androideabi29-clang ;;
    x86_64) t=x86_64-linux-android; cc=x86_64-linux-android29-clang ;;
  esac
  up=$(echo $t | tr 'a-z-' 'A-Z_')
  # 16 KB pages: newer phones need them.
  env "CARGO_TARGET_${up}_LINKER=$bin/$cc" "CARGO_TARGET_${up}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,--gc-sections" \
    cargo build --release --lib --locked --target $t
  mkdir -p "../app/src/main/jniLibs/$abi"
  cp "target/$t/release/libblinkr.so" "../app/src/main/jniLibs/$abi/"
done

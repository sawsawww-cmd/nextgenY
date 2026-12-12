#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
set -euo pipefail

script_dir=$(cd "$(dirname "$0")" && pwd)
case "${1:-}" in
  arm64-v8a) abi=$1; arch=aarch64; triple=aarch64-linux-android; ssl_arch=android-arm64 ;;
  x86_64) abi=$1; arch=x86_64; triple=x86_64-linux-android; ssl_arch=android-x86_64 ;;
  *) echo "Usage: build-ffmpeg.sh <arm64-v8a|x86_64> [output directory]" >&2; exit 2 ;;
esac

ndk="${ANDROID_NDK_ROOT:-${ANDROID_HOME:?Set ANDROID_HOME}/ndk/28.2.13676358}"
toolchain="$ndk/toolchains/llvm/prebuilt/linux-x86_64"
export ANDROID_NDK_ROOT="$ndk"
export PATH="$toolchain/bin:$PATH"
test -x "$toolchain/bin/${triple}29-clang"

mkdir -p "${2:-out}"
output=$(cd "${2:-out}" && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work/downloads" "$work/src" "$work/prefix"
prefix="$work/prefix"
jobs="${JOBS:-4}"

while read -r digest archive url; do
  curl --fail --location --silent --show-error --retry 3 --connect-timeout 20 \
    --max-time 180 --proto '=https' --proto-redir '=https' "$url" -o "$work/downloads/$archive"
  (cd "$work/downloads" && printf '%s  %s\n' "$digest" "$archive" | sha256sum --check)
  tar -xf "$work/downloads/$archive" -C "$work/src"
done < "$script_dir/sources.tsv"

(
  cd "$work/src/openssl-3.5.10"
  ./Configure "$ssl_arch" -D__ANDROID_API__=29 no-shared no-tests no-apps no-module \
    --prefix="$prefix" --libdir=lib
  make -j"$jobs" build_libs
  make install_dev
)

export CC="$toolchain/bin/${triple}29-clang"
export CXX="$toolchain/bin/${triple}29-clang++"
export AR="$toolchain/bin/llvm-ar"
export RANLIB="$toolchain/bin/llvm-ranlib"
export STRIP="$toolchain/bin/llvm-strip"

(
  cd "$work/src/lame-3.100"
  ./configure --host="$triple" --prefix="$prefix" --disable-shared --enable-static --disable-frontend \
    --disable-gtktest CFLAGS='-O2 -fPIC'
  make -j"$jobs"
  make install
)

(
  cd "$work/src/x264-4613ac3c15fd75cebc4b9f65b7fb95e70a3acce1"
  ./configure --host="$triple" --prefix="$prefix" --enable-static --enable-pic \
    --disable-cli --disable-opencl --disable-asm --cross-prefix="$toolchain/bin/$triple-"
  make -j"$jobs"
  make install
)

(
  cd "$work/src/ffmpeg-7.1.5"
  export PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig"
  ./configure --target-os=android --arch="$arch" --enable-cross-compile \
    --cc="$CC" --cxx="$CXX" --ar="$AR" --ranlib="$RANLIB" --strip="$STRIP" \
    --nm="$toolchain/bin/llvm-nm" --enable-pic --enable-static --disable-shared \
    --disable-autodetect --disable-ffplay --disable-doc --disable-debug --disable-x86asm \
    --enable-gpl --enable-version3 --enable-libx264 --enable-libmp3lame --enable-openssl --enable-zlib \
    --pkg-config-flags=--static --extra-libs='-lm -ldl' \
    --extra-cflags="-O2 -I$prefix/include" --extra-ldflags="-L$prefix/lib -pie -Wl,-z,max-page-size=16384"
  make -j"$jobs" ffmpeg ffprobe
  for binary in ffmpeg ffprobe; do
    "$STRIP" --strip-unneeded -o "$output/lib$binary.so" "$binary"
    "$toolchain/bin/llvm-readelf" --program-headers "$output/lib$binary.so" | awk '
      $1 == "LOAD" { count++; if ($NF != "0x4000") bad=1 }
      END { exit (bad || !count) }
    '
  done
  cp COPYING.GPLv3 "$output/FFmpeg-GPLv3.txt"
  cp ffbuild/config.log "$output/ffmpeg-config.log"
  "$CC" --version > "$output/compiler.txt"
)
cp "$work/src/lame-3.100/COPYING" "$output/LAME-LGPL.txt"
cp "$work/src/x264-4613ac3c15fd75cebc4b9f65b7fb95e70a3acce1/COPYING" "$output/x264-GPL.txt"
cp "$work/src/openssl-3.5.10/LICENSE.txt" "$output/OpenSSL-LICENSE.txt"
(cd "$output" && sha256sum libffmpeg.so libffprobe.so > SHA256SUMS)
printf '%s\n' "$abi" > "$output/ABI"

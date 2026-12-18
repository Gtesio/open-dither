#!/usr/bin/env bash
# Builds ffmpeg and ffprobe for Android arm64 (with x264, GPL) and writes them as
# libffmpeg.so / libffprobe.so into the given folder: Android only lets an app run
# programs from its native-library folder, and only files named lib*.so land there.
#
# usage: build-ffmpeg-android.sh <out dir> [abi]     (abi: arm64-v8a or x86_64)
# needs: ANDROID_NDK_HOME, git, make, pkg-config (x86_64 builds skip assembly)
set -euo pipefail

OUT=$(realpath -m "$1")
ABI=${2:-arm64-v8a}
API=26
case "$ABI" in
  arm64-v8a) TRIPLE=aarch64-linux-android; ARCH=aarch64 ;;
  x86_64) TRIPLE=x86_64-linux-android; ARCH=x86_64 ;;
  *) echo "unknown ABI $ABI" >&2; exit 1 ;;
esac
TC="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64"
CC="$TC/bin/${TRIPLE}${API}-clang"
WORK=${WORK:-$PWD/ffmpeg-android-build}
PREFIX="$WORK/prefix-$ABI"
JOBS=$(nproc)
mkdir -p "$WORK"
cd "$WORK"

# Newest stable FFmpeg release tag (nX.Y or nX.Y.Z), unless FFMPEG_TAG is set.
TAG=${FFMPEG_TAG:-$(git ls-remote --tags --refs https://github.com/FFmpeg/FFmpeg 'n*' \
  | sed 's|.*refs/tags/||' | grep -E '^n[0-9]+\.[0-9]+(\.[0-9]+)?$' | sort -V | tail -1)}
echo "FFmpeg $TAG for $ABI"
[ -d ffmpeg ] || git clone -q --depth 1 --branch "$TAG" https://github.com/FFmpeg/FFmpeg ffmpeg
[ -d x264 ] || git clone -q --depth 1 --branch stable https://code.videolan.org/videolan/x264.git x264 \
  || git clone -q --depth 1 --branch stable https://github.com/mirror/x264 x264

# x264 (static library).
(
  cd x264
  make distclean >/dev/null 2>&1 || true
  CC="$CC" ./configure --prefix="$PREFIX" --host="$TRIPLE" --enable-static --enable-pic \
    --disable-cli --cross-prefix="$TC/bin/llvm-" $([ "$ARCH" = x86_64 ] && echo --disable-asm)
  make -j"$JOBS" && make install
)

# FFmpeg: programs only, statically linked against its own libraries and x264.
(
  cd ffmpeg
  make distclean >/dev/null 2>&1 || true
  PKG_CONFIG_PATH="$PREFIX/lib/pkgconfig" ./configure \
    --prefix="$PREFIX" --target-os=android --arch="$ARCH" --enable-cross-compile \
    --cc="$CC" --cxx="$CC++" --nm="$TC/bin/llvm-nm" --ar="$TC/bin/llvm-ar" \
    --ranlib="$TC/bin/llvm-ranlib" --strip="$TC/bin/llvm-strip" \
    --pkg-config=pkg-config --pkg-config-flags=--static \
    --extra-cflags="-I$PREFIX/include -fPIC" --extra-ldflags="-L$PREFIX/lib" \
    --enable-gpl --enable-version3 --enable-libx264 \
    --enable-static --disable-shared --enable-pic \
    --disable-ffplay --disable-doc --disable-debug --disable-network \
    --disable-jni --disable-mediacodec --disable-vulkan --disable-autodetect --enable-zlib \
    $([ "$ARCH" = x86_64 ] && echo --disable-x86asm)
  make -j"$JOBS" ffmpeg ffprobe
  "$TC/bin/llvm-strip" ffmpeg ffprobe
  # The output folder appears only on success (CI caches it).
  mkdir -p "$OUT"
  cp ffmpeg "$OUT/libffmpeg.so"
  cp ffprobe "$OUT/libffprobe.so"
)
ls -l "$OUT"

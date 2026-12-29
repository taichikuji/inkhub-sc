#!/usr/bin/env bash
set -euo pipefail
. /repo/mainline/listen-audio.lock
work=/build/listen/audio
mkdir -p "$work" /out/listen/audio /dl/listen
zarchive="/dl/listen/zlib-${ZLIB_VERSION}.tar.xz"
if [ ! -f "$zarchive" ]; then
    curl --fail --location --retry 3 "https://github.com/madler/zlib/releases/download/v${ZLIB_VERSION}/zlib-${ZLIB_VERSION}.tar.xz" -o "${zarchive}.part"
    mv "${zarchive}.part" "$zarchive"
fi
printf '%s  %s\n' "$ZLIB_SHA256" "$zarchive" | sha256sum -c -
if [ ! -f "$work/zlib-target/lib/libz.a" ]; then
    tar -xf "$zarchive" -C "$work"
    (cd "$work/zlib-${ZLIB_VERSION}" && CC=arm-linux-gnueabihf-gcc AR=arm-linux-gnueabihf-ar ./configure --static --prefix="$work/zlib-target" && make -j2 && make install)
fi
cp "$work/zlib-${ZLIB_VERSION}/LICENSE" /out/listen/audio/ZLIB-LICENSE
archive="/dl/listen/ffmpeg-${FFMPEG_VERSION}.tar.xz"
if [ ! -f "$archive" ]; then
    curl --fail --location --retry 3 "https://ffmpeg.org/releases/ffmpeg-${FFMPEG_VERSION}.tar.xz" -o "${archive}.part"
    mv "${archive}.part" "$archive"
fi
printf '%s  %s\n' "$FFMPEG_SHA256" "$archive" | sha256sum -c -
if [ ! -d "$work/ffmpeg-${FFMPEG_VERSION}" ]; then tar -xf "$archive" -C "$work"; fi
cd "$work/ffmpeg-${FFMPEG_VERSION}"
./configure --prefix=/out/listen/audio --enable-cross-compile \
    --target-os=linux --arch=arm --cpu=cortex-a9 \
    --cross-prefix=arm-linux-gnueabihf- --extra-ldflags="-static -L$work/zlib-target/lib" \
    --extra-cflags="-I$work/zlib-target/include" --enable-zlib \
    --disable-shared --enable-static --disable-autodetect --disable-everything \
    --disable-doc --disable-debug --disable-network --disable-avdevice \
    --enable-swscale --disable-postproc --enable-ffmpeg --enable-ffprobe \
    --enable-protocol=file,pipe --enable-demuxer=image2,mov,mp3,ogg,wav \
    --enable-decoder=png,mjpeg,aac,aac_fixed,mp3,mp3float,opus,vorbis,pcm_s16le \
    --enable-parser=png,mjpeg,aac,mpegaudio,opus,vorbis --enable-encoder=pcm_s16le,pgm \
    --enable-muxer=pcm_s16le,image2 \
    --enable-filter=scale,abuffer,abuffersink,aresample,aformat,atempo,anull
make -j2
for b in ffmpeg ffprobe; do
    arm-linux-gnueabihf-strip "$b"
    file "$b" | grep -q 'statically linked'
    cp "$b" "/out/listen/audio/$b"
done
cp COPYING.LGPLv2.1 LICENSE.md /out/listen/audio/
cp ffbuild/config.log /out/listen/audio/config.log
sha256sum /out/listen/audio/ffmpeg /out/listen/audio/ffprobe > /out/listen/audio/SHA256SUMS

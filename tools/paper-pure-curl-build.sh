#!/usr/bin/env bash
# Build only the missing native HTTP client; never the workspace or engine.
# libcurl is linked into the executable, avoiding stock libcurl ABI drift.
# TLS uses the firmware's maintained OpenSSL 3 and system CA certificates.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
in_container --root -- bash -ec '
    . /repo/mainline/paper-pure-curl.lock
    mkdir -p /out/downloads /out/paper-pure/curl-assets /build/paper-pure-curl
    archive=/out/downloads/curl-$CURL_VERSION.tar.xz
    if [ ! -f "$archive" ]; then
        curl -fL --retry 3 "https://github.com/curl/curl/releases/download/curl-${CURL_VERSION//./_}/curl-$CURL_VERSION.tar.xz" -o "$archive.part"
        mv "$archive.part" "$archive"
    fi
    printf "%s  %s\n" "$CURL_ARCHIVE_SHA256" "$archive" | sha256sum -c -
    cd /build/paper-pure-curl
    if [ ! -d curl-$CURL_VERSION ]; then tar -xJf "$archive"; fi
    cd curl-$CURL_VERSION
    if [ ! -f Makefile ]; then
        ./configure --disable-shared --enable-static --with-openssl --without-libpsl \
            --without-libidn2 --without-libssh2 --without-libssh \
            --without-nghttp2 --without-nghttp3 --without-ngtcp2 --without-brotli \
            --without-zstd --without-zlib --disable-ldap --disable-ldaps \
            --disable-manual --disable-docs --disable-dependency-tracking
    fi
    make -j1 -C lib libcurl.la
    make -j1 -C src curl
    install -m755 src/curl /out/paper-pure/curl-assets/curl
    strip /out/paper-pure/curl-assets/curl
    install -m644 COPYING /out/paper-pure/curl-assets/LICENCE-curl
    /out/paper-pure/curl-assets/curl --version
    readelf -d /out/paper-pure/curl-assets/curl | grep NEEDED
    if readelf -d /out/paper-pure/curl-assets/curl | grep -q "Shared library: \[libcurl"; then exit 1; fi
    cd /out/paper-pure/curl-assets
    sha256sum curl LICENCE-curl > SHA256SUMS
'

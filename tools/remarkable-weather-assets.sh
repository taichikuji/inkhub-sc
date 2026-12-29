#!/usr/bin/env bash
# Copy the existing static ARM HTTP client into the port's private artifacts.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
in_container --root -- bash -ec '
    source=/build/buildroot/target/usr/bin/curl
    file "$source" | grep -q "ARM.*statically linked"
    mkdir -p /out/remarkable-weather-assets
    install -m755 "$source" /out/remarkable-weather-assets/curl
    qemu-arm-static "$source" --version > /out/remarkable-weather-assets/curl-version.txt
    sha256sum "$source" > /out/remarkable-weather-assets/curl.sha256
    install -m644 /build/buildroot/build/libcurl-*/COPYING /out/remarkable-weather-assets/LICENCE-curl
'

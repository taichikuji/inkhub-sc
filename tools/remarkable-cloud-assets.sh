#!/usr/bin/env bash
# The Cloud folder's rclone, out of its pinned upstream release and into
# out/remarkable-cloud-assets, for the reMarkable payload.
#
# The Kobo mounts rclone as an optional card image built by
# scripts/in-container/build-cloud.sh. A port has no card and no image
# loop: bin/rclone is staged in the payload beside every other binary, so
# this is the fetch half of that image script and nothing else. Same
# release, same pin, same verification.
#
# THE PIN IS mainline/rclone.lock, which is what docs/cloud-folder.md
# describes when it says the image "pins the official ARMv7 rclone
# release and verifies its SHA-256". Three values:
#
#   RCLONE_VERSION         the release
#   RCLONE_SHA256          the official archive's checksum
#   RCLONE_BINARY_SHA256   the binary inside it, which is what the
#                          payload actually carries and what
#                          tools/remarkable2-deploy.sh verifies at stage
#
# NOTHING FETCHED IS COMMITTED. The archive is cached under
# out/downloads and the binary lands in out/, both of which are ignored;
# out/ is what tools/remote-build.sh brings back from the Max.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
in_container --root -- bash -ec '
    set -euo pipefail
    . /repo/mainline/rclone.lock
    out=/out/remarkable-cloud-assets
    mkdir -p "$out" /out/downloads
    archive="rclone-v${RCLONE_VERSION}-linux-arm-v7.zip"
    zip="/out/downloads/$archive"
    if [ ! -f "$zip" ]; then
        curl --fail --location --retry 3 \
            "https://downloads.rclone.org/v${RCLONE_VERSION}/$archive" -o "$zip.part"
        mv "$zip.part" "$zip"
    fi
    printf "%s  %s\n" "$RCLONE_SHA256" "$zip" | sha256sum -c -
    work=$(mktemp -d /tmp/inkhub-remarkable-cloud.XXXXXX)
    trap "rm -rf $work" EXIT
    unzip -q "$zip" -d "$work"
    inner="$work/rclone-v${RCLONE_VERSION}-linux-arm-v7"
    install -m755 "$inner/rclone" "$out/rclone"
    install -m644 "$inner/README.txt" "$out/README-rclone.txt"
    # The licence travels with the binary: the payload ships somebody
    # else MIT-licensed work and has to say so on the device.
    curl --fail --location --retry 3 \
        "https://raw.githubusercontent.com/rclone/rclone/v${RCLONE_VERSION}/COPYING" \
        -o "$out/LICENCE-rclone"
    file "$out/rclone" | grep -q "ARM"
    file "$out/rclone" | grep -q "statically linked"
    printf "%s\n" "$RCLONE_VERSION" > "$out/rclone-version.txt"
    sha256sum "$out/rclone" > "$out/rclone.sha256"
    # AND THE BINARY IS PINNED TOO, not just the archive it came out of.
    # The archive is gone by the time the payload is staged; what the
    # deploy script can weigh there is the file it is about to copy, so
    # the lock carries that checksum and this refuses if it moved.
    got=$(cut -d" " -f1 < "$out/rclone.sha256")
    if [ "${RCLONE_BINARY_SHA256:-}" != "$got" ]; then
        echo "remarkable-cloud-assets: rclone is sha256 $got, and mainline/rclone.lock pins ${RCLONE_BINARY_SHA256:-nothing}" >&2
        exit 1
    fi
    echo "remarkable-cloud-assets: rclone $RCLONE_VERSION, $(stat -c %s "$out/rclone") bytes, sha256 $got"
'

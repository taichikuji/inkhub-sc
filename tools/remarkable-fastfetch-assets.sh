#!/usr/bin/env bash
# fastfetch, out of its pinned upstream release and into
# out/remarkable-fastfetch-assets, for the reMarkable payload.
#
# The Kobo builds fastfetch itself, as a Buildroot package
# (br2-external/package/fastfetch): that image is static musl with no dynamic
# loader, so nothing upstream ships would run on it. This board is glibc 2.39
# with /lib/ld-linux-armhf.so.3, so the official linux-armv7l release runs as
# shipped and the two tablets report through the same detection code as the
# Kobo does. mainline/fastfetch.lock carries which, the three checksums, and
# the whole of the argument.
#
# This is tools/remarkable-cloud-assets.sh's shape and nothing else: fetch,
# verify, install into out/, and let tools/remarkable2-deploy.sh's stage() copy
# it. It also builds the two things the payload's config needs beside the
# binary - the logo and the licence - because they come out of the same fetch
# and the same container.
#
# NOTHING FETCHED IS COMMITTED. The archive is cached under out/downloads and
# the products land in out/, both of which are ignored; out/ is what
# tools/remote-build.sh brings back from the Max.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
in_container --root -- bash -ec '
    set -euo pipefail
    . /repo/mainline/fastfetch.lock
    out=/out/remarkable-fastfetch-assets
    mkdir -p "$out" /out/downloads
    archive="fastfetch-linux-armv7l.tar.gz"
    tarball="/out/downloads/fastfetch-${FASTFETCH_VERSION}-$archive"
    if [ ! -f "$tarball" ]; then
        curl --fail --location --retry 3 \
            "https://github.com/fastfetch-cli/fastfetch/releases/download/${FASTFETCH_VERSION}/$archive" \
            -o "$tarball.part"
        mv "$tarball.part" "$tarball"
    fi
    printf "%s  %s\n" "$FASTFETCH_SHA256" "$tarball" | sha256sum -c -
    work=$(mktemp -d /tmp/inkhub-remarkable-fastfetch.XXXXXX)
    trap "rm -rf $work" EXIT
    tar xzf "$tarball" -C "$work"
    inner="$work/fastfetch-linux-armv7l/usr/bin/fastfetch"
    [ -f "$inner" ] || { echo "remarkable-fastfetch-assets: the archive has no usr/bin/fastfetch" >&2; exit 1; }
    install -m755 "$inner" "$out/fastfetch"
    # THE LICENCE TRAVELS WITH THE BINARY. fastfetch is somebody else MIT
    # licensed work and the payload has to say so ON THE DEVICE, which is what
    # the Kobo image does for rclone and what this payload already does for it.
    curl --fail --location --retry 3 \
        "https://raw.githubusercontent.com/fastfetch-cli/fastfetch/${FASTFETCH_VERSION}/LICENSE" \
        -o "$out/LICENCE-fastfetch"
    # What it is, checked rather than assumed: the ELF has to be ARM and it has
    # to ask for the loader this tablet has.
    file "$out/fastfetch" | grep -q "ARM"
    file "$out/fastfetch" | grep -q "ld-linux-armhf.so.3"
    arm-linux-gnueabihf-readelf -d "$out/fastfetch" | grep -q "libc.so.6"
    printf "%s\n" "$FASTFETCH_VERSION" > "$out/fastfetch-version.txt"
    sha256sum "$out/fastfetch" > "$out/fastfetch.sha256"
    # AND THE BINARY IS PINNED TOO, not just the archive it came out of. The
    # archive is gone by the time the payload is staged; what the deploy script
    # can weigh there is the file it is about to copy.
    got=$(cut -d" " -f1 < "$out/fastfetch.sha256")
    if [ "${FASTFETCH_BINARY_SHA256:-}" != "$got" ]; then
        echo "remarkable-fastfetch-assets: fastfetch is sha256 $got, and mainline/fastfetch.lock pins ${FASTFETCH_BINARY_SHA256:-nothing}" >&2
        exit 1
    fi
    # THE LOGO, generated rather than copied: tools/gen-fastfetch-logo.py is an
    # export of the splash mark tools/gen-splash.py describes, so the terminal
    # mark follows the boot mark. It runs in the container, which is where its
    # own header says it must run.
    python3 /repo/tools/gen-fastfetch-logo.py --repo /repo --out "$out/logo.txt" > /dev/null
    install -m644 /repo/tools/remarkable-fastfetch/config.jsonc "$out/config.jsonc"
    echo "remarkable-fastfetch-assets: fastfetch $FASTFETCH_VERSION, $(stat -c %s "$out/fastfetch") bytes, sha256 $got"
    echo "remarkable-fastfetch-assets: logo $(wc -l < "$out/logo.txt") rows, widest $(awk "{ if (length(\$0) > w) w = length(\$0) } END { print w }" "$out/logo.txt") columns"
'

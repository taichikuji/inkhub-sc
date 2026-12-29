#!/usr/bin/env bash
# Fetch verified architecture variants, no workspace compilation.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
in_container --root -- bash -ec '
    mkdir -p /out/paper-pure/tools /out/downloads
    while read -r name version digest url; do
        case "$name" in ""|\#*) continue ;; esac
        archive="/out/downloads/$name-$version-${url##*/}"
        if [ ! -f "$archive" ]; then
            curl -fL --retry 3 "$url" -o "$archive.part"
            mv "$archive.part" "$archive"
        fi
        printf "%s  %s\n" "$digest" "$archive" | sha256sum -c -
        work=$(mktemp -d)
        case "$archive" in *.zip) unzip -q "$archive" -d "$work" ;; *) tar -xzf "$archive" -C "$work" ;; esac
        case "$name" in
            fastfetch) binary="$work/fastfetch-linux-aarch64/usr/bin/fastfetch" ;;
            *) binary=$(find "$work" -type f -name "$name") ;;
        esac
        test "$(printf "%s\n" "$binary" | wc -l)" -eq 1
        file "$binary" | grep -q aarch64
        install -m755 "$binary" "/out/paper-pure/tools/$name"
        sha256sum "/out/paper-pure/tools/$name"
        "/out/paper-pure/tools/$name" --version | head -n 1
    done < /repo/mainline/paper-pure-tools.lock
    for licence in MIT APACHE; do
        curl -fsSL --retry 3 "https://raw.githubusercontent.com/sigoden/dufs/v0.46.0/LICENSE-$licence" \
            -o "/out/paper-pure/tools/LICENCE-dufs-$licence"
    done
'

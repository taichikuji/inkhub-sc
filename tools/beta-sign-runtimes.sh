#!/bin/sh
# Run interactively: minisign asks for the existing key's passphrase locally.
set -eu
cd "$(dirname "$0")/.."
key=${1:-$HOME/.config/inkhub/keys/primary.key}
for target in armv7-unknown-linux-gnueabihf aarch64-unknown-linux-gnu; do
    case "$target" in
        armv7-*) platform=remarkable-1; name=remarkable-armv7 ;;
        aarch64-*) platform=remarkable-paper-pure; name=paper-pure ;;
    esac
    output="out/beta-runtime/$name-0.9.0-beta.1.tar"
    if [ -e "$output" ]; then
        printf 'Already exists; not replacing: %s\n' "$output"
        continue
    fi
    python3 tools/beta-runtime-package.py "out/beta-runtime/$target" "$output" \
        --key "$key" --build 2026092001 --platform "$platform"
done
printf 'Signed runtime candidates created. Full device releases and physical acceptance remain pending.\n'

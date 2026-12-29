#!/usr/bin/env bash
# Resolve both release workspaces from vendored sources and an empty Cargo home.
# No compilation, device access or registry downloads.
set -euo pipefail
if [ "$#" -ne 2 ]; then
    echo 'Usage: release-source-resolve.sh EXTRACTED_PROJECT RUST_VENDOR_DIRECTORY' >&2
    exit 2
fi
project=$(cd "$1" && pwd -P)
vendor=$(cd "$2" && pwd -P)
export CARGO_HOME
CARGO_HOME=$(mktemp -d "${TMPDIR:-/tmp}/inkhub-source-cargo.XXXXXX")
vendor_toml=$(python3 -c 'import json,sys; print(json.dumps(sys.argv[1]))' "$vendor")
for workspace in libra2-launcher2 crengine-rs; do
    echo "Resolving $workspace from supplied source"
    cargo --config 'source.crates-io.replace-with="release-vendor"' \
        --config "source.release-vendor.directory=$vendor_toml" \
        metadata --manifest-path "$project/mainline/src/$workspace/Cargo.toml" \
        --offline --locked --format-version 1 |
        python3 -c 'import json,sys; data=json.load(sys.stdin); print("Resolved", len(data["packages"]), "packages;",len(data["workspace_members"]),"workspace members")'
done
echo 'Dependency resolution passed. No software was compiled.'

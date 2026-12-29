#!/usr/bin/env bash
# Targeted native Linux probe build and parsing tests, run on Max.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
in_container --root -- bash -ec '
    test "$(uname -m)" = aarch64
    sh /repo/tools/paper-pure-probe-test.sh
    mkdir -p /out/paper-pure
    cc -std=c11 -Wall -Wextra -Werror -O2 \
        /repo/tools/paper-pure-probe.c -o /out/paper-pure/paper-pure-probe
    file /out/paper-pure/paper-pure-probe
    sha256sum /out/paper-pure/paper-pure-probe
'

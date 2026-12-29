#!/usr/bin/env bash
# Two small installer helpers with the existing cross compiler, no image build.
set -euo pipefail
cd "$(dirname "$0")/.."
source lib/common.sh
source lib/docker.sh
in_container --root -- bash -ec '
 set -eu
 mkdir -p /out/release-0.9.1-controls
 for name in control receive; do
  /build/buildroot/host/bin/arm-buildroot-linux-musleabihf-gcc \
   -std=gnu99 -Wall -Wextra -Werror -O2 -static -s \
   /repo/mainline/phase2/install/$name.c -o /out/release-0.9.1-controls/inkhub-install-$name
 done
 cd /out/release-0.9.1-controls
 sha256sum inkhub-install-control inkhub-install-receive > SHA256SUMS
'

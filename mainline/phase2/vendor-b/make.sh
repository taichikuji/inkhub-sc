#!/bin/bash
export ARCH=arm CROSS_COMPILE=arm-linux-gnueabihf- KBUILD_BUILD_TIMESTAMP='1970-01-01 00:00:00 UTC' KBUILD_BUILD_USER=inkhub KBUILD_BUILD_HOST=ram
exec make -j3 HOSTCFLAGS="-O2 -fcommon" KCFLAGS="-Wno-error -fgnu89-inline -fno-pie -march=armv7-a -Wa,-march=armv7-a" "$@"

#!/bin/bash
# Host replay against the actual patched GPL mixer, without device access.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
kernel=$(realpath "$1")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
sed -n '141,163p' "$kernel/arch/arm/mach-imx/ntx_firmware.h" >table.h
bl=$kernel/drivers/video/backlight
sed -n '/^static struct lamp light;/,$p' "$bl/guard.h" >mixer.h
sed -n '/^int fl_lm3630a_percentageEx(/,/^}/p; /^int fl_lm3630a_set_colorEx(/,/^}/p' "$bl/lm3630a_bl.c" >>mixer.h
sed -n '98,140p' "$bl/ntx_bl.c" >>mixer.h
io="$kernel/arch/arm/mach-imx/imx_ntx_io.c"
sed -n '100p;946p' "$io" >arg.h
sed -n '1208,1216p' "$io" >dispatch.h
cc -std=gnu11 -O2 -Wall -Wextra -Werror -I. "$here/test-light.c" -o mixer
./mixer
for compiler in cc arm-linux-gnueabihf-gcc; do
    "$compiler" -static -std=c11 -O2 -Wall -Wextra -Werror -iquote "$kernel/include/uapi/linux" "$here/test-fb.c" -o "$compiler"
done
./cc
qemu-arm ./arm-linux-gnueabihf-gcc
echo "MXCFB UAPI and synthetic portrait surface OK on host and emulated ARM"
sed -n '/set_current_state(TASK_INTERRUPTIBLE);/,/mq->mqrq_cur->req = req;/{
    /set_current_state/d
    /mq->mqrq_cur->req = req;/d
    p
}' "$kernel/drivers/mmc/card/queue.c" >fetch.h
cc -std=c11 -O2 -Wall -Wextra -Werror -I. "$here/test-ro.c" -o readonly
./readonly
set -o pipefail
rustc --edition 2021 -A dead_code "$here/test-table.rs" -o reference
arm-linux-gnueabihf-gcc -static -std=gnu11 -O2 -Wall -Wextra -Werror -I. "$here/test-light.c" -o arm-mixer
PYTHONPATH="$here/../../../tests/libra2-b" python3 -B -c 'import light,sys; sys.stdout.buffer.write(light.signed_windows())' |
    ./reference | qemu-arm ./arm-mixer
arm-linux-gnueabihf-gcc -static -std=gnu11 -O2 -Wall -Wextra -Werror "$here/test-handoff.c" -o handoff
python3 -B "$here/test-handoff.py" "$kernel/arch/arm/boot/dts/imx6sll-e70k14b00.dtb" "$tmp/handoff"

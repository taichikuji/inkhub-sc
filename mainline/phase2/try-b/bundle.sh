#!/bin/bash
# bash bundle.sh KERNEL_TREE NEW_OUTPUT_DIR [cached .deb directory] [prepared touch tree] [panel|ui|integrated|radio|air|power|handoff]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
kernel=$(realpath "$1")
mkdir "$2"
out=$(realpath "$2")
touch_tree=
if [ -n "${4:-}" ]; then touch_tree=$(realpath "$4"); fi
case "${5:-}" in
    radio|air|power|handoff) test -z "$touch_tree" ;;
    integrated) test "$kernel" = "$touch_tree"
        (cd "$kernel" && sha256sum -c "$here/mmc-ro.sha256")
        grep -qx CONFIG_RD_XZ=y "$kernel/.config"
        grep -qx CONFIG_XZ_DEC_ARM=y "$kernel/.config" ;;
    ""|panel|ui) ;;
    *) echo 'Unknown or retired Try mode' >&2; exit 2 ;;
esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cache=${3:-$work}
mkdir "$out/notices"
locks=("$here/armhf.lock")
board=imx6sll-kobo-libra2-b
if [ "${5:-}" = air ] || [ "${5:-}" = integrated ]; then
    locks+=("$here/air.lock" "$here/audio.lock")
    if [ "$5" = air ]; then board=$board-air; fi
elif [ "${5:-}" = power ]; then
    board=$board-power
    for option in I2C_IMX=m I2C_CHARDEV=y MODULE_UNLOAD=y; do
        grep -qx "CONFIG_$option" "$kernel/.config"
    done
fi
while read -r sha name url; do
    deb=$cache/$name.deb
    [ -f "$deb" ] || curl -fsSL "$url" -o "$deb"
    echo "$sha  $deb" | sha256sum -c -
    dpkg-deb -x "$deb" "$work/root"
    cp "$work/root/usr/share/doc/$name/copyright" "$out/notices/$name"
done < <(cat "${locks[@]}")
cp "$repo/mainline/src/libra2-launcher2/libra2-ui/src/libra2_b.rs" "$out/"
sed '/^#\[path = /d' "$repo/tools/libra2-b-light.rs" >"$out/libra2-b-light.rs"
cp "$repo"/{NOTICE,LICENSE} "$here"/{armhf.lock,prepare.sh,stock.py,profile_b.py,inspect_stock.py,boot-ram.sh} "$repo"/tools/mk{bootimg,cpio}.py "$out/"
cp "$kernel/arch/arm/boot/zImage" "$kernel/arch/arm/boot/dts/nxp/imx/${board}.dtb" "$out/"
cp "$kernel/.config" "$out/kernel.config"
cp "$repo/mainline/phase2/"{backup,fastboot}.conf "$out/"
cd "$work"
echo 'root:x:0:0:RAM:/root:/bin/sh' >passwd
echo 'root:x:0:' >group
echo '/bin/sh' >shells
echo 'InkHub USB Try' >name
sed 's/^WIFI_TEST_EXPECT_BPMIC=6$/WIFI_TEST_EXPECT_BPMIC=1/' "$here/../wifi-test.conf" >profile
echo 'WIFI_TEST_PROFILE=libra2-b' >>profile
cat >spec <<SPEC
dev dir mode=0755
dev/console char mode=0600 major=5 minor=1
bin dir mode=0755
lib dir mode=0755
sys dir mode=0755
proc dir mode=0755
tmp dir mode=0700
root dir mode=0700
root/.ssh dir mode=0700
etc dir mode=0755
etc/dropbear dir mode=0700
etc/libra2-linux dir mode=0755
etc/libra2-linux/wifi-test.conf file src=profile
etc/libra2-linux/layout.conf file src=$repo/layout.conf
etc/libra2-linux/gadget.conf file src=$here/../gadget.conf
etc/passwd file src=passwd
etc/group file src=group
etc/shells file src=shells
var dir mode=0755
var/run dir mode=0755
usr dir mode=0755
usr/share dir mode=0755
usr/share/libra2-linux dir mode=0755
usr/share/libra2-linux/os-name file src=name
init file mode=0755 src=$here/init
bin/rescue file mode=0755 src=$here/rescue
bin/gadget file mode=0755 src=$repo/mainline/rootfs/etc/init.d/S05libra2-usbgadget
bin/ram-boot-gate file mode=0755 src=$here/../backup/ram-boot-gate
bin/hwcfg-gate file mode=0755 src=$here/../wifi-test/hwcfg-gate
bin/dropbear file mode=0755 src=root/usr/sbin/dropbear
bin/busybox file mode=0755 src=root/usr/bin/busybox
SPEC
for app in sh od ip blockdev tr head readlink logger wc rm dmesg usleep grep dd sleep cat ln mkdir reboot mount sed sha256sum; do
    echo "bin/$app symlink mode=0777 target=busybox" >>spec
done
for lib in ld-linux-armhf.so.3 libtomcrypt.so.1 libtommath.so.1 libz.so.1 libcrypt.so.1 libc.so.6 libgmp.so.10; do
    echo "lib/$lib file mode=0755 src=root/usr/lib/arm-linux-gnueabihf/$lib" >>spec
done
python3 "$out/mkcpio.py" from-spec spec -o "$out/base.cpio.gz"
build_gate() {
    "${CROSS_COMPILE:-arm-linux-gnueabihf-}gcc" ${CFLAGS:-} -Os -Wall -Werror -static-libgcc -s \
        -I"$fdt" "$here/radio-check.c" "$fdt"/{fdt,fdt_ro}.c -o radio-check
}
build_ricoh() {
    "${CROSS_COMPILE:-arm-linux-gnueabihf-}gcc" ${CFLAGS:-} -Os -Wall -Werror -static-libgcc -s \
        "$here/ricoh-read.c" -o ricoh-read
}
if [ "${5:-}" = radio ] || [ "${5:-}" = air ] || [ "${5:-}" = power ] || [ "${5:-}" = handoff ]; then
    if [ "$5" != air ]; then
        grep -qx '# CONFIG_WLAN is not set' "$kernel/.config"
        grep -qx '# CONFIG_BT is not set' "$kernel/.config"
    fi
    fdt=$kernel/scripts/dtc/libfdt
    build_gate
    cp "$fdt"/{fdt,fdt_ro}.c "$out/notices/"
    cp "$kernel/LICENSES/preferred/GPL-2.0" "$out/notices/kernel-GPL-2.0"
    sed 's@-c /bin/rescue@-c /bin/radio-command@' "$here/init" >radio-init
    grep -q ' -c /bin/radio-command$' radio-init
    echo bin >dirs
    cat >extra <<SPEC
init file mode=0755 src=radio-init
bin/radio-command file mode=0755 src=$here/radio-command
bin/radio-check file mode=0755 src=radio-check
SPEC
    if [ "$5" = air ]; then . "$here/air/pack.sh"; fi
    if [ "$5" = handoff ]; then
        grep -aq 'libra-handoff HWEN mux=' "$kernel/vmlinux"
        grep -aq 'libra-handoff %s output=' "$kernel/vmlinux"
        rustc --edition 2021 --target armv7-unknown-linux-gnueabihf \
            -C linker="${CROSS_COMPILE:-arm-linux-gnueabihf-}gcc" \
            ${CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABIHF_RUSTFLAGS:--C target-feature=+crt-static} \
            -C opt-level=s -C strip=symbols "$here/handoff/audit.rs" -o light-audit
        echo 'bin/light-audit file mode=0755 src=light-audit' >>extra
    fi
    if [ "$5" = power ]; then
        sed -i 's@-c /bin/radio-command@-c /bin/power-command@' radio-init
        build_ricoh
        cat >>extra <<SPEC
bin/power-command file mode=0755 src=$here/power-command
bin/ricoh-read file mode=0755 src=ricoh-read
i2c-imx.ko file mode=0400 src=$kernel/drivers/i2c/busses/i2c-imx.ko
SPEC
    fi
    python3 "$out/mkcpio.py" from-spec extra --provided dirs -o "$out/$5.cpio.gz"
elif [ -n "$touch_tree" ]; then
    grep -qx CONFIG_I2C_IMX=m "$touch_tree/.config"
    cp "$touch_tree/arch/arm/boot/zImage" "$out/zImage.touch"
    cp "$touch_tree/.config" "$out/touch.config"
    sed 's@-c /bin/rescue@-c /bin/touch-command@' "$here/init" >touch-init
    grep -q ' -c /bin/touch-command$' touch-init
    printf 'bin\n' >dirs
    cat >extra <<SPEC
init file mode=0755 src=touch-init
bin/touch-command file mode=0755 src=$here/touch-command
i2c-imx.ko file mode=0400 src=$touch_tree/drivers/i2c/busses/i2c-imx.ko
SPEC
    dts=$touch_tree/arch/arm/boot/dts/nxp/imx
    cp "$dts/imx6sll-kobo-libra2-b-touch.dtb" "$out/"
    "${CROSS_COMPILE:-arm-linux-gnueabihf-}gcc" ${CFLAGS:-} -Os -Wall -Werror -static-libgcc -s \
        "$here/touch-events.c" -o touch-events
    echo 'bin/touch-events file mode=0755 src=touch-events' >>extra
    python3 "$out/mkcpio.py" from-spec extra --provided dirs -o "$out/touch.cpio.gz"
    if [ -n "${5:-}" ]; then
        fdt=$touch_tree/scripts/dtc/libfdt
        "${CROSS_COMPILE:-arm-linux-gnueabihf-}gcc" ${CFLAGS:-} -Os -Wall -static-libgcc -s \
            -I"$fdt" "$here/panel/check-stock.c" "$fdt"/{fdt,fdt_ro}.c -o check-stock
        cp "$fdt"/{fdt,fdt_ro}.c "$out/notices/"
        cp "$touch_tree/LICENSES/preferred/GPL-2.0" "$out/notices/kernel-GPL-2.0"
        echo lib >>dirs
        cat >>extra <<SPEC
lib/firmware dir mode=0700
bin/check-stock file mode=0755 src=check-stock
SPEC
        cp "$dts/imx6sll-kobo-libra2-b-panel.dtb" "$out/"
        echo "libra_panel.ko file mode=0400 src=$touch_tree/libra-panel/libra_panel.ko" >>extra
        python3 "$out/mkcpio.py" from-spec extra --provided dirs -o "$out/panel.cpio.gz"
        if [ "$5" = ui ] || [ "$5" = integrated ]; then
            cp "$dts/imx6sll-kobo-libra2-b-$5.dtb" "$out/imx6sll-kobo-libra2-b-ui.dtb"
            grep -qx CONFIG_I2C_CHARDEV=y "$touch_tree/.config"
            build_gate
            build_ricoh
            bash "$here/launcher.sh" "$cache" "$out" "$repo"
            echo 'inkhub:x:1000:1000:InkHub:/tmp/inkhub:/bin/false' >>passwd
            echo 'inkhub:x:1000:' >>group
            printf 'usr\netc\n' >>dirs
            cat >>extra <<SPEC
etc/passwd file src=passwd
etc/group file src=group
etc/libra2-linux-release file src=release
usr/bin dir mode=0755
usr/bin/libra2-launcher2 file mode=0755 src=launcher
bin/radio-check file mode=0755 src=radio-check
bin/ricoh-read file mode=0755 src=ricoh-read
bin/ui-start file mode=0755 src=$here/ui-start
SPEC
            if [ "$5" = integrated ]; then
                . "$here/air/pack.sh"
                python3 "$out/mkcpio.py" from-spec extra --provided dirs -o ui.cpio
                { gzip -dc "$out/base.cpio.gz"; cat ui.cpio; } |
                    xz -T1 --check=crc32 --arm --lzma2=preset=9 >"$out/integrated.cpio.xz"
            else
                python3 "$out/mkcpio.py" from-spec extra --provided dirs -o "$out/ui.cpio.gz"
            fi
        fi
    fi
fi
cd "$out"
sha256sum *.* LICENSE NOTICE zImage notices/* >SHA256SUMS

#!/bin/sh
# Run in the verified bundle directory with ONE local Ed25519 public key.
set -eu
if [ -f integrated.cpio.xz ]; then [ "${2:-}" = ui ] || exit 2; fi
if [ -f radio.cpio.gz ]; then [ "${2:-}" = radio ] || exit 2; fi
if [ -f air.cpio.gz ]; then [ "${2:-}" = air ] || exit 2; fi
if [ -f power.cpio.gz ]; then [ "${2:-}" = power ] || exit 2; fi
if [ -f handoff.cpio.gz ]; then [ "${2:-}" = handoff ] || exit 2; fi
umask 077
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
ssh-keygen -lf "$1" >/dev/null
awk 'NR!=1 || $1!="ssh-ed25519" || NF<2 {exit 1} {print $1,$2}' "$1" >"$work/key"
test -s "$work/key"
printf 'root\nroot/.ssh\n' >"$work/dirs"
echo "root/.ssh/authorized_keys file mode=0600 src=$work/key" >"$work/spec"
kernel=zImage
dtb=imx6sll-kobo-libra2-b.dtb
: >"$work/extra"
case "${2:-try}" in
    try) ;;
    touch|panel|ui|radio|air|handoff|power)
        test "$#" -eq 3
        python3 -B profile_b.py load "$3" "$work/key" "$work"
        if [ "$2" = power ]; then
            dtb=imx6sll-kobo-libra2-b-power.dtb
        elif [ "$2" = air ]; then
            dtb=imx6sll-kobo-libra2-b-air.dtb
        elif [ "$2" != radio ] && [ "$2" != handoff ]; then
            kernel=zImage.touch
            dtb=imx6sll-kobo-libra2-b-$2.dtb
        fi
        if [ ! -f integrated.cpio.xz ]; then cp "$2.cpio.gz" "$work/extra"; fi
        echo etc >>"$work/dirs"
        for name in unit stock-dtb hw catalogue wave; do
            echo "etc/$name file mode=0400 src=$work/$name" >>"$work/spec"
        done ;;
    system|personal)
        echo "$2" >"$work/mode"
        echo etc >>"$work/dirs"
        echo "etc/export-mode file mode=0400 src=$work/mode" >>"$work/spec" ;;
    *) exit 1 ;;
esac
python3 mkcpio.py from-spec "$work/spec" --provided "$work/dirs" -o "$work/key.cpio.gz"
if [ -f integrated.cpio.xz ]; then
    cat integrated.cpio.xz "$work/key.cpio.gz" >"$work/ram.gz"
else
    cat base.cpio.gz "$work/extra" "$work/key.cpio.gz" >"$work/ram.gz"
fi
. ./fastboot.conf
. ./backup.conf
test $((FASTBOOT_KERNEL_ADDR + $(wc -c <"$kernel"))) -lt $((FASTBOOT_SECOND_ADDR))
test $((FASTBOOT_SECOND_ADDR + $(wc -c <"$dtb"))) -lt $((BACKUP_RAMDISK_ADDR))
test $((BACKUP_RAMDISK_ADDR + $(wc -c <"$work/ram.gz"))) -lt $((BACKUP_CEILING))
python3 mkbootimg.py --kernel "$kernel" --ramdisk "$work/ram.gz" --second "$dtb" \
    --cmdline "$BACKUP_CMDLINE" --name libra2-b-try --page-size "$FASTBOOT_PAGE_SIZE" \
    --kernel-addr "$FASTBOOT_KERNEL_ADDR" --ramdisk-addr "$BACKUP_RAMDISK_ADDR" \
    --second-addr "$FASTBOOT_SECOND_ADDR" --tags-addr "$FASTBOOT_TAGS_ADDR" -o "$work/try.img"
test $((FASTBOOT_LOAD_ADDR + $(wc -c <"$work/try.img"))) -lt $((FASTBOOT_KERNEL_ADDR))
mv "$work/try.img" "${2:-try}.img"

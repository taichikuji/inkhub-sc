#!/bin/sh
# Run in the verified bundle directory with ONE local Ed25519 public key.
set -eu
umask 077
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
ssh-keygen -lf "$1" >/dev/null
awk 'NR!=1 || $1!="ssh-ed25519" || NF<2 {exit 1} {print $1,$2}' "$1" >"$work/key"
test -s "$work/key"
printf 'root\nroot/.ssh\n' >"$work/dirs"
echo "root/.ssh/authorized_keys file mode=0600 src=$work/key" >"$work/spec"
case "${2:-try}" in
    try) ;;
    system|personal)
        echo "$2" >"$work/mode"
        echo etc >>"$work/dirs"
        echo "etc/export-mode file mode=0400 src=$work/mode" >>"$work/spec" ;;
    *) exit 1 ;;
esac
python3 mkcpio.py from-spec "$work/spec" --provided "$work/dirs" -o "$work/key.cpio.gz"
cat base.cpio.gz "$work/key.cpio.gz" >"$work/ram.gz"
. ./fastboot.conf
. ./backup.conf
dtb=imx6sll-kobo-libra2-b.dtb
test $((FASTBOOT_KERNEL_ADDR + $(wc -c <zImage))) -lt $((FASTBOOT_SECOND_ADDR))
test $((FASTBOOT_SECOND_ADDR + $(wc -c <"$dtb"))) -lt $((BACKUP_RAMDISK_ADDR))
test $((BACKUP_RAMDISK_ADDR + $(wc -c <"$work/ram.gz"))) -lt $((BACKUP_CEILING))
python3 mkbootimg.py --kernel zImage --ramdisk "$work/ram.gz" --second "$dtb" \
    --cmdline "$BACKUP_CMDLINE" --name libra2-b-try --page-size "$FASTBOOT_PAGE_SIZE" \
    --kernel-addr "$FASTBOOT_KERNEL_ADDR" --ramdisk-addr "$BACKUP_RAMDISK_ADDR" \
    --second-addr "$FASTBOOT_SECOND_ADDR" --tags-addr "$FASTBOOT_TAGS_ADDR" -o "$work/try.img"
test $((FASTBOOT_LOAD_ADDR + $(wc -c <"$work/try.img"))) -lt $((FASTBOOT_KERNEL_ADDR))
mv "$work/try.img" "${2:-try}.img"

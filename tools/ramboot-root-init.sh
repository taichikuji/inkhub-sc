#!/bin/busybox sh
# shellcheck shell=dash
# Temporary fastboot initramfs entry point. The NTX fastboot path ignores the
# Android header's root= argument; explicitly mount the existing InkHub root.
# This does not install a kernel, modules, DTB, or bootloader environment.
export PATH=/bin:/sbin:/usr/bin:/usr/sbin
BB=/bin/busybox
fail() {
	echo "InkHub RAM boot: $*; returning to installed kernel in 15 seconds" >/dev/console
	$BB sleep 15
	$BB reboot -f
	while :; do $BB sleep 60; done
}
$BB mount -t devtmpfs devtmpfs /dev || fail 'cannot mount device filesystem'
$BB mount -t proc proc /proc || fail 'cannot mount proc'
$BB mount -t sysfs sysfs /sys || fail 'cannot mount sysfs'
attempt=0
while [ ! -b /dev/mmcblk0p1 ]; do
	attempt=$((attempt + 1))
	[ "$attempt" -lt 30 ] || fail 'root partition did not appear'
	$BB sleep 1
done
# Validate the expected installation before allowing its normal writable boot.
$BB mount -t ext4 -o ro /dev/mmcblk0p1 /newroot || fail 'cannot mount root'
if [ ! -x /newroot/sbin/init ] || [ ! -x /newroot/usr/bin/libra2-launcher2 ]; then fail 'not an InkHub root'; fi
# Diagnostic kernels may carry their own module release. Keep it entirely in
# RAM and move the tmpfs over the installed module directory; switch_root can
# then free the original initramfs without deleting the live module files.
# The installed module tree becomes visible again at the next normal boot.
if [ -d /modules ]; then
	release="$($BB uname -r)"
	[ -f "/modules/$release/modules.dep" ] || fail 'diagnostic module release mismatch'
	$BB mkdir -p /module-store || fail 'cannot create module staging directory'
	$BB mount -t tmpfs -o size=64m tmpfs /module-store || fail 'cannot mount module storage'
	$BB cp -a /modules/. /module-store/ || fail 'cannot stage diagnostic modules'
	$BB mount --move /module-store /newroot/lib/modules || fail 'cannot move diagnostic modules'
fi
$BB mount -o remount,rw /newroot || fail 'cannot enable normal root writes'
echo 'InkHub RAM boot: starting installed userspace with temporary kernel' >/dev/kmsg
$BB umount /proc
$BB umount /sys
$BB mount --move /dev /newroot/dev || fail 'cannot move device filesystem'
exec $BB switch_root /newroot /sbin/init

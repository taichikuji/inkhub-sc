#!/usr/bin/env bash
#
# out/rootfs.ext4 is what gets dd'd over the device's rootfs partition. The
# filesystem has to be one a 4.1.15 kernel will mount, and it has to be the
# size layout.conf says, because that is the number the installer's preflight
# compares against the real partition.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"
# shellcheck source=/dev/null
. "${REPO}/layout.conf"

img="${OUT}/rootfs.ext4"

heading "image exists and is the configured size"

assert_file "out/rootfs.ext4 exists" "${img}"
[ -f "${img}" ] || {
	finish
	exit
}
assert_file "out/rootfs.ext4.sha256 exists" "${img}.sha256"

bytes="$(stat -c%s "${img}")"
assert_eq "size is ROOTFS_SIZE_MIB MiB" "$((ROOTFS_SIZE_MIB * 1024 * 1024))" "${bytes}"
assert_eq "size is a whole number of MiB" "0" "$((bytes % 1048576))"

recorded="$(cut -d' ' -f1 <"${img}.sha256")"
actual="$(sha256sum "${img}" | cut -d' ' -f1)"
assert_eq "recorded checksum matches the image" "${recorded}" "${actual}"

heading "it is an ext filesystem the stock kernel can mount"

assert_eq "ext superblock magic at 0x438" "53ef" "$(hex_at "${img}" 1080 2)"

sb="$(dumpe2fs -h "${img}" 2>/dev/null)"
features="$(sed -n 's/^Filesystem features:[[:space:]]*//p' <<<"${sb}")"
label="$(sed -n 's/^Filesystem volume name:[[:space:]]*//p' <<<"${sb}")"
blocksize="$(sed -n 's/^Block size:[[:space:]]*//p' <<<"${sb}")"

assert_eq "volume label" "${ROOTFS_LABEL}" "${label}"
assert_eq "block size" "${ROOTFS_BLOCK_SIZE}" "${blocksize}"
assert_contains "journalled" "${features}" "has_journal"
assert_contains "extents" "${features}" "extent"

# e2fsprogs 1.47 turns these on by default and Linux 4.1 refuses to mount a
# filesystem carrying them. Round 1 boots the stock kernel, so they must be off.
for f in metadata_csum metadata_csum_seed orphan_file 64bit; do
	assert_not_contains "${f} is off (4.1.15 cannot mount it)" "${features}" "${f}"
done

heading "the things a boot needs are inside the filesystem"

for p in /bin/busybox /usr/bin/fbink /usr/sbin/dropbear \
	/usr/sbin/wpa_supplicant /usr/sbin/wpa_cli /usr/sbin/wpa_passphrase \
	/usr/sbin/wifi /usr/share/libra2-linux/wpa_supplicant.conf.example \
	/etc/init.d/S00libra2-logs /etc/init.d/S30libra2-usbnet \
	/etc/init.d/S40libra2-wifi \
	/etc/init.d/S50dropbear \
	/etc/default/dropbear \
	/etc/libra2-linux/layout.conf /etc/libra2-linux-release \
	/etc/inittab /mnt/onboard; do
	if debugfs -R "stat ${p}" "${img}" >/dev/null 2>&1; then
		pass "image contains ${p}"
	else
		fail "image does not contain ${p}"
	fi
done

heading "fbink inside the image is a static ARM binary"

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
debugfs -R "dump /usr/bin/fbink ${work}/fbink" "${img}" >/dev/null 2>&1
if [ -s "${work}/fbink" ]; then
	desc="$(file -b "${work}/fbink")"
	assert_contains "fbink is ARM" "${desc}" "ARM"
	assert_contains "fbink is statically linked" "${desc}" "statically linked"
else
	fail "could not read /usr/bin/fbink out of the image"
fi

heading "the installer payload is assembled"

inst="${OUT}/installer"
for f in flash-rootfs.sh preflight.sh layout.conf rootfs.ext4 \
	rootfs.ext4.sha256 MANIFEST.txt FLASHING.md \
	tools/busybox tools/dropbear tools/dropbearkey; do
	assert_file "installer payload has ${f}" "${inst}/${f}"
done

for t in busybox dropbear dropbearkey; do
	desc="$(file -b "${inst}/tools/${t}" 2>/dev/null || echo missing)"
	assert_contains "installer tool ${t} is ARM" "${desc}" "ARM"
	assert_contains "installer tool ${t} is static" "${desc}" "statically linked"
done

heading "the shipped busybox carries every applet the installer stages"

# Stage 2 runs with PATH pointing at one tmpfs directory, filled with an applet
# link per command it can run. The installer refuses to write if the busybox it
# staged has no such applet, which is the right thing to do but a miserable
# place to find out, so the shipped ARM binary is checked here instead.
#
# busybox keeps its applet names as one NUL separated table in .rodata. Reading
# it needs nothing to run, which is the point: this container cannot execute a
# 32-bit ARM binary.
applet_table="$(python3 - "${inst}/tools/busybox" <<'PY'
import re, sys
try:
    data = open(sys.argv[1], "rb").read()
except OSError:
    sys.exit(0)
token = re.compile(rb"^[a-z0-9_.\[\]+-]{1,20}$")
best, run = [], []
for part in data.split(b"\0"):
    if part and token.match(part):
        run.append(part)
    else:
        best, run = (run if len(run) > len(best) else best), []
best = run if len(run) > len(best) else best
print("\n".join(p.decode() for p in best))
PY
)"
applet_count="$(printf '%s' "${applet_table}" | grep -c . || true)"

if [ "${applet_count}" -gt 100 ] && grep -qx sha256sum <<<"${applet_table}"; then
	pass "read ${applet_count} applet names out of the shipped ARM busybox"

	required="$(sed -n 's/^STAGE2_APPLETS="\(.*\)"$/\1/p' "${REPO}/installer/flash-rootfs.sh")"
	optional="$(sed -n 's/^STAGE2_APPLETS_OPTIONAL="\(.*\)"$/\1/p' "${REPO}/installer/flash-rootfs.sh")"
	absent=""
	for a in ${required} ${optional}; do
		grep -qxF -- "${a}" <<<"${applet_table}" || absent="${absent} ${a}"
	done
	if [ -z "${absent}" ]; then
		pass "it has all of them, so staging will not refuse on the device"
	else
		fail "the shipped busybox has no applet for:${absent}"
	fi
else
	fail "could not read the applet table out of ${inst}/tools/busybox (${applet_count} candidates)"
fi

if cmp -s "${REPO}/installer/flash-rootfs.sh" "${inst}/flash-rootfs.sh"; then
	pass "the shipped installer matches installer/flash-rootfs.sh"
else
	fail "the shipped installer has drifted from installer/flash-rootfs.sh"
fi
if cmp -s "${REPO}/layout.conf" "${inst}/layout.conf"; then
	pass "the shipped layout.conf matches the repository's"
else
	fail "the shipped layout.conf has drifted"
fi

finish

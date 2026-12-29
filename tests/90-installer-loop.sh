#!/usr/bin/env bash
#
# End to end run of installer/flash-rootfs.sh against a synthetic card attached
# to a loop device: real block devices, real partition nodes, a real tmpfs
# staging step, a real dd and a real read-back verification. No hardware.
#
# Needs a privileged container for losetup and for mounting the staging tmpfs.
# If loop devices are unavailable the whole file reports SKIP rather than
# quietly passing.
#
# The staged busybox here is the container's own native one rather than the ARM
# one we build: this exercises the installer's logic, and 40-rootfs-image.sh
# separately proves the shipped tools really are static ARM binaries.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

work=/build/test-installer
rm -rf "${work}"
mkdir -p "${work}"
card="${work}/card.img"
loop=""

cleanup() {
	umount /tmp/libra2-test-stage 2>/dev/null
	if [ -n "${loop}" ]; then
		rm -f "${loop}"p[0-9]
		losetup -d "${loop}" 2>/dev/null
	fi
	rm -rf "${work}" /tmp/libra2-test-stage
	return 0
}
trap cleanup EXIT

heading "attaching a synthetic card to a loop device"

if [ "$(id -u)" != "0" ]; then
	skip "not root, cannot use loop devices"
	finish
	exit
fi

if ! "${REPO}/tests/make-synthetic-card.sh" "${card}" 2 >/dev/null 2>&1; then
	fail "could not build the synthetic card"
	finish
	exit
fi

if ! loop="$(losetup -f --show -P "${card}" 2>/dev/null)"; then
	loop=""
	skip "losetup is unavailable in this container, cannot run the end to end installer test"
	skip "run with a privileged container to cover it"
	finish
	exit
fi
pass "attached ${card} to ${loop}"

# The kernel scans the partition table and creates the sysfs entries, but a
# container's /dev is a private tmpfs, so the partition nodes never appear in
# it. Create them from what sysfs reports.
base="$(basename "${loop}")"
for n in 1 2 3; do
	sysdev="/sys/class/block/${base}p${n}/dev"
	if [ ! -r "${sysdev}" ]; then
		fail "the kernel did not scan partition ${n} of ${loop}"
		continue
	fi
	if [ ! -b "${loop}p${n}" ]; then
		mknod "${loop}p${n}" b "$(cut -d: -f1 <"${sysdev}")" "$(cut -d: -f2 <"${sysdev}")"
	fi
	if [ -b "${loop}p${n}" ]; then
		pass "partition node ${loop}p${n} available"
	else
		fail "could not make a device node for ${loop}p${n}"
	fi
done

heading "building an installer payload aimed at the loop device"

payload="${work}/payload"
mkdir -p "${payload}/tools"
install -m 0755 "${REPO}/installer/flash-rootfs.sh" "${payload}/flash-rootfs.sh"
install -m 0644 "${REPO}/installer/preflight.sh" "${payload}/preflight.sh"
install -m 0755 /bin/busybox "${payload}/tools/busybox"

sed -e "s|^TARGET_DISK=.*|TARGET_DISK=${loop}|" \
	-e "s|^TARGET_ROOTFS_PART=.*|TARGET_ROOTFS_PART=${loop}p1|" \
	-e "s|^RECOVERY_PART=.*|RECOVERY_PART=${loop}p2|" \
	-e "s|^LOG_PART=.*|LOG_PART=${loop}p3|" \
	"${REPO}/layout.conf" >"${payload}/layout.conf"

# A small image, so the test moves megabytes rather than a quarter of a gigabyte.
# The synthetic card's first partition is 16 MiB.
img="${payload}/rootfs.ext4"
mkdir -p "${work}/content/etc"
printf 'libra2-linux test image\n' >"${work}/content/etc/libra2-test"
truncate -s 8M "${img}"
mke2fs -q -t ext4 -b 1024 -L libra2root \
	-O "^64bit,^metadata_csum,^metadata_csum_seed,^orphan_file" \
	-E lazy_itable_init=0,lazy_journal_init=0 \
	-d "${work}/content" -F "${img}" 8192
sha="$(sha256sum "${img}" | cut -d' ' -f1)"
printf '%s  rootfs.ext4\n' "${sha}" >"${img}.sha256"
pass "built an 8 MiB test image"

run() {
	sh "${payload}/flash-rootfs.sh" --stage-dir /tmp/libra2-test-stage "$@" 2>&1
}

heading "the rescue port is checked before the write"

# KOReader's dropbear runs from the FAT partition, survives the userspace kill,
# and holds its port; when the rescue daemon asked for the same one it silently
# never bound and the lifeline was not there.
port="$(sed -n 's/^RESCUE_SSH_PORT=//p' "${payload}/layout.conf")"
assert_eq "the payload carries the new default port" "2323" "${port}"
assert_ne "the default is not KOReader's 2222" "2222" "${port}"

busybox nc -l -p "${port}" >/dev/null 2>&1 &
hog=$!
sleep 1
if kill -0 "${hog}" 2>/dev/null; then
	out="$(run --preflight-only --i-have-a-verified-backup --target "${loop}p1" || true)"
	assert_contains "an occupied rescue port is refused" "${out}" \
		"already listening on port ${port}"
	assert_contains "the refusal names the way past it" "${out}" "--rescue-port"

	out="$(run --preflight-only --i-have-a-verified-backup --target "${loop}p1" \
		--rescue-port 2324 || true)"
	assert_contains "a free port passes" "${out}" "port 2324 is free"

	out="$(run --preflight-only --i-have-a-verified-backup --target "${loop}p1" \
		--no-rescue-ssh || true)"
	assert_contains "--no-rescue-ssh skips the check" "${out}" "not checking the port"

	kill "${hog}" 2>/dev/null
	wait "${hog}" 2>/dev/null
else
	skip "could not occupy port ${port} to test the collision check"
fi

heading "preflight refuses what it should"

out="$(run --preflight-only --target "${loop}p1" || true)"
assert_contains "no backup flag means refusal" "${out}" "--i-have-a-verified-backup was not given"

out="$(run --preflight-only --i-have-a-verified-backup --target "${loop}p2" || true)"
assert_contains "p2 is refused as the recovery filesystem" "${out}" "RECOVERY filesystem"

out="$(run --preflight-only --i-have-a-verified-backup --target "${loop}p3" || true)"
assert_contains "p3 is refused" "${out}" "REFUSE"
assert_contains "p3 refusal mentions the FAT partition" "${out}" "FAT"

out="$(run --preflight-only --i-have-a-verified-backup --target "${loop}" || true)"
assert_contains "the whole disk is refused" "${out}" "is the whole disk"

# A corrupted checksum sidecar must stop it.
cp "${img}.sha256" "${work}/sha.bak"
printf '%s  rootfs.ext4\n' "0000000000000000000000000000000000000000000000000000000000000000" >"${img}.sha256"
out="$(run --preflight-only --i-have-a-verified-backup --target "${loop}p1" || true)"
assert_contains "a wrong checksum stops it" "${out}" "image checksum mismatch"
cp "${work}/sha.bak" "${img}.sha256"

heading "preflight accepts the real rootfs partition"

out="$(run --preflight-only --i-have-a-verified-backup --target "${loop}p1" || true)"
assert_contains "all checks pass" "${out}" "all checks passed"
assert_contains "it read the hwconfig block off the card" "${out}" "bSysPartType=2"
assert_contains "it derived the roles rather than trusting layout.conf" "${out}" \
	"is the rootfs for bSysPartType=2"
assert_contains "it reported the recovery partition it is protecting" "${out}" "recovery is p2"

heading "an oversized image is refused"

big="${work}/big.ext4"
truncate -s 32M "${big}"
mke2fs -q -t ext4 -b 1024 -O "^64bit,^metadata_csum,^orphan_file" -F "${big}" 32768
printf '%s  big.ext4\n' "$(sha256sum "${big}" | cut -d' ' -f1)" >"${big}.sha256"
out="$(run --preflight-only --i-have-a-verified-backup --target "${loop}p1" --image "${big}" || true)"
assert_contains "32 MiB into a 16 MiB partition is refused" "${out}" \
	"but the target partition is only"

heading "dry run writes nothing"

pristine="$(dd if="${loop}p1" bs=1M count=8 2>/dev/null | sha256sum | cut -d' ' -f1)"
out="$(run --i-have-a-verified-backup --target "${loop}p1" --yes --dry-run --no-rescue-ssh || true)"
assert_contains "the dry run said so" "${out}" "dry run: not writing"
after_dry="$(dd if="${loop}p1" bs=1M count=8 2>/dev/null | sha256sum | cut -d' ' -f1)"
assert_eq "the dry run left the partition alone" "${pristine}" "${after_dry}"
umount /tmp/libra2-test-stage 2>/dev/null || true

heading "the write itself"

before_p2="$(sha256sum <(dd if="${loop}p2" bs=1M count=8 2>/dev/null) | cut -d' ' -f1)"
before_p3="$(sha256sum <(dd if="${loop}p3" bs=1M count=8 2>/dev/null) | cut -d' ' -f1)"
before_raw="$(sha256sum <(dd if="${loop}" bs=1M count=8 2>/dev/null) | cut -d' ' -f1)"

out="$(run --i-have-a-verified-backup --target "${loop}p1" --yes --no-reboot --no-rescue-ssh || true)"

assert_contains "it staged into a tmpfs" "${out}" "tmpfs on /tmp/libra2-test-stage"
assert_contains "it linked busybox applets beside it" "${out}" \
	"busybox applets into /tmp/libra2-test-stage/bin"
assert_contains "stage 2 ran from the staging directory" "${out}" "stage 2 running from /tmp/libra2-test-stage"
assert_contains "stage 2 checked it was self-contained first" "${out}" \
	"self-contained: every command stage 2 runs comes from /tmp/libra2-test-stage/bin"
assert_contains "it wrote the image" "${out}" "writing"
assert_contains "it read the image back and compared checksums" "${out}" "checksum matches"
assert_contains "it did not reboot" "${out}" "not rebooting"

# The optional applets are the ones behind a "command -v" guard. This
# container's busybox has no fuser, which is exactly the case that has to be
# said out loud rather than discovered after the write.
# Captured, not piped. This is the one site in the sweep measured misreporting
# in situ: `busybox --list | grep -qx` on an applet that matches early returned
# 141 in 21 of 600 runs, on 1,673 bytes of output, because busybox is slow
# enough per byte for grep to overtake it (tests/lib.sh, DEVIATIONS 208/210).
applets="$(busybox --list)"
if grep -qx fuser <<<"${applets}"; then
	assert_not_contains "nothing optional was missing" "${out}" \
		"has no applet for"
else
	assert_contains "a missing optional applet is named out loud" "${out}" \
		"WARNING the staged busybox has no applet for: fuser"
fi

heading "the reboot path depends on neither sysrq nor PATH"

# The stock kernel has CONFIG_MAGIC_SYSRQ unset, so /proc/sysrq-trigger does
# not exist; and /sbin/reboot lives on the partition just overwritten, so it is
# no longer a real binary. A device once sat unrebooted after a good write and
# had to be power-cycled by hand.
installer_src="$(cat "${REPO}/installer/flash-rootfs.sh")"
assert_contains "notes that sysrq may be absent" "${installer_src}" "CONFIG_MAGIC_SYSRQ unset"
# shellcheck disable=SC2016  # matching literal script text, not expanding it
assert_contains "calls the STAGED busybox by absolute path" "${installer_src}" \
	'"${STAGE_DIR}/bin/reboot" -f'
assert_contains "says what to do if even that fails" "${installer_src}" "Power-cycle by hand"
if grep -qE '^[[:space:]]*reboot -f[[:space:]]*$' <<<"${installer_src}"; then
	fail "a bare 'reboot -f' would resolve through PATH to the overwritten partition"
else
	pass "no bare reboot that would resolve through PATH"
fi

written="$(dd if="${loop}p1" bs=1M count=8 2>/dev/null | sha256sum | cut -d' ' -f1)"
assert_eq "the partition now holds exactly the image" "${sha}" "${written}"

heading "the whole of stage 2 with the host's own commands unreachable"

# The defect this covers, from the device's own /mnt/onboard/flash2.log: the dd
# completed, and then "tr: not found", "wc: not found", "cut: not found" and
# "sha256sum: not found". Stage 2 had resolved them through a PATH pointing at
# the partition it had just overwritten, so the write was never verified, the
# reboot never happened, and every SSH auth path was gone with /etc/passwd.
#
# Arguing that PATH is now set correctly is not proof. This runs the real
# stage 2, over a real partition, in a mount namespace where /bin, /sbin,
# /usr/bin and /usr/sbin are empty: the same emptiness the device has the
# instant the dd finishes. If stage 2 reaches for anything it did not stage,
# it dies here the way it died there.
stage=/tmp/libra2-test-stage

if ! command -v unshare >/dev/null 2>&1; then
	skip "no unshare, cannot make the host's commands unreachable"
else
	# Stage everything the way a real flash does, and stop before the write.
	# The write above left its tmpfs mounted, so this also covers re-running the
	# installer, which is what an operator does after a refusal.
	out="$(run --i-have-a-verified-backup --target "${loop}p1" --yes --dry-run \
		--no-rescue-ssh || true)"
	assert_contains "a second run reuses the staging tmpfs" "${out}" \
		"already on a tmpfs from an earlier run"
	assert_contains "staged, then stopped before writing" "${out}" "dry run: not writing"

	if [ ! -x "${stage}/bin/sha256sum" ]; then
		fail "staging did not leave a sha256sum applet link behind"
	else
		pass "staging left an applet link for sha256sum"
	fi

	# Stub the reboot so the suite can prove it is REACHED without rebooting
	# the machine running the tests. The shebang points at the staged busybox,
	# so the stub itself needs nothing from the masked directories.
	#
	# Remove the applet link first. Redirecting into it would follow it and
	# truncate busybox itself, which is a fine way to spend twenty minutes.
	rm -f "${stage}/bin/reboot"
	cat >"${stage}/bin/reboot" <<EOF
#!${stage}/bin/busybox sh
echo "STUB-REBOOT-REACHED args:\$*"
exit 0
EOF
	chmod 0755 "${stage}/bin/reboot"

	# What the sysrq writes land in instead of the kernel.
	printf 'SINK' >"${work}/sysrq-sink"

	cat >"${work}/hostile.sh" <<EOF
#!/bin/sh
# Runs as PID 1 of its own PID and mount namespaces. The PID namespace is the
# second safety net: if the reboot stub were somehow bypassed, reboot(2) from
# inside a PID namespace tears down that namespace instead of the machine.
bb="${stage}/bin/busybox"

# sysrq is NOT namespaced. reboot_now tries /proc/sysrq-trigger first, and in a
# privileged container that file is the real one, so an unmasked run would hard
# reboot the machine running the tests. Bind an ordinary file over both, and
# refuse to go any further unless reading the path back returns that file's
# contents, which is positive proof the write can no longer reach the kernel.
for f in /proc/sysrq-trigger /proc/sys/kernel/sysrq; do
	[ -e "\${f}" ] || continue
	"\${bb}" mount -o bind "${work}/sysrq-sink" "\${f}" 2>/dev/null
	if [ "\$("\${bb}" cat "\${f}" 2>/dev/null)" != "SINK" ]; then
		echo "HOSTILE-SETUP-FAILED \${f} is not masked"
		exit 92
	fi
done

for d in /usr/bin /usr/sbin /sbin /bin; do
	"\${bb}" mount -t tmpfs -o size=64k none "\${d}" || exit 90
done
for probe in /bin/sha256sum /usr/bin/sha256sum /bin/tr /usr/bin/tr /bin/dd; do
	if [ -e "\${probe}" ]; then
		echo "HOSTILE-SETUP-FAILED \${probe} is still there"
		exit 91
	fi
done
PATH=/nonexistent-by-design
export PATH
exec "\${bb}" sh "${stage}/flash-rootfs.sh" --stage2 \\
	--stage-dir "${stage}" \\
	--target "${loop}p1" \\
	--image "${stage}/rootfs.ext4" \\
	--i-have-a-verified-backup \\
	--no-rescue-ssh \\
	--yes
EOF
	chmod 0755 "${work}/hostile.sh"

	hostile="$(unshare --mount --pid --fork /bin/sh "${work}/hostile.sh" 2>&1)"
	status=$?

	assert_not_contains "the masking itself worked" "${hostile}" "HOSTILE-SETUP-FAILED"
	assert_eq "stage 2 ran to completion" "0" "${status}"
	assert_contains "it proved it was self-contained before touching anything" \
		"${hostile}" "self-contained: every command stage 2 runs comes from"
	assert_contains "it wrote the image" "${hostile}" "written"
	assert_contains "VERIFY RAN with nothing but the staged tools" "${hostile}" \
		"checksum matches"
	assert_contains "and the reboot was reached" "${hostile}" "STUB-REBOOT-REACHED"
	assert_contains "the reboot was called with -f" "${hostile}" "args:-f"
	assert_eq "the sysrq attempt went to the sink, not to the kernel" "b" \
		"$(cat "${work}/sysrq-sink")"
	assert_not_contains "nothing went looking outside the staging directory" \
		"${hostile}" "not found"

	hostile_written="$(dd if="${loop}p1" bs=1M count=8 2>/dev/null | sha256sum | cut -d' ' -f1)"
	assert_eq "and the partition holds exactly the image" "${sha}" "${hostile_written}"

	umount "${stage}" 2>/dev/null || true
fi

heading "nothing else on the card was touched"

after_p2="$(sha256sum <(dd if="${loop}p2" bs=1M count=8 2>/dev/null) | cut -d' ' -f1)"
after_p3="$(sha256sum <(dd if="${loop}p3" bs=1M count=8 2>/dev/null) | cut -d' ' -f1)"
after_raw="$(sha256sum <(dd if="${loop}" bs=1M count=8 2>/dev/null) | cut -d' ' -f1)"

assert_eq "the recovery partition is untouched" "${before_p2}" "${after_p2}"
assert_eq "the FAT partition is untouched" "${before_p3}" "${after_p3}"
assert_eq "the raw front region is untouched" "${before_raw}" "${after_raw}"

# And the raw region still identifies the device.
# shellcheck source=/dev/null
. "${REPO}/layout.conf"
assert_eq "the serial number survived" "SN-N418000000000001" \
	"$(str_at "${card}" "$((SERIAL_OFFSET))" 19)"
assert_eq "the hwconfig block survived" "HW CONFIG " \
	"$(str_at "${card}" "$((HWCONFIG_OFFSET))" 10)"

finish

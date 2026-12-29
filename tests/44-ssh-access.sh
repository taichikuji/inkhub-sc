#!/usr/bin/env bash
#
# Round 6c. SSH is the device's only channel, and the bench lost it: key
# exchange completed, a bad public key was refused in milliseconds, and
# every password attempt, the right password and a deliberately wrong one
# alike, got no reply at all. This file guards the three things that were
# changed so the next flash comes back reachable.
#
#   1. The key rides the image. /root/.ssh/authorized_keys is baked in with
#      modes dropbear will accept, and S49libra2-authkeys reinstalls it at
#      every boot after S00libra2-logs has had its way with the file.
#   2. The FAT drop-in still works, and now MERGES rather than replaces, so
#      adding a key from another computer cannot delete the baked one.
#   3. dropbear runs with -E. It logs through syslog() before it answers a
#      userauth request, and musl's syslog() blocks with no timeout on a
#      /dev/log nobody is draining. That path is taken by a successful KEY
#      login too, so the key alone would not have been enough.
#
# The merge is RUN here, not grepped for: a script that only reads right is
# how the permission trap got shipped in the first place.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

overlay="${REPO}/mainline/rootfs"
builder="${REPO}/scripts/in-container/build-p1-image.sh"
baked="${overlay}/usr/share/libra2-linux/authorized_keys"
authkeys_init="${overlay}/etc/init.d/S49libra2-authkeys"
dropbear_def="${overlay}/etc/default/dropbear"

heading "the key rides the image"

assert_file "the overlay carries the baked authorized_keys" "${baked}"
assert_file "the overlay carries S49libra2-authkeys" "${authkeys_init}"
assert_file "the overlay carries its own /etc/default/dropbear" "${dropbear_def}"

# One well-formed public key at least, and no private key material ever.
if [ -f "${baked}" ]; then
	key_lines="$(grep -cE '^(ssh-ed25519|ssh-rsa|ecdsa-sha2-nistp|sk-)' "${baked}" || true)"
	if [ "${key_lines}" -ge 1 ]; then
		pass "the baked file holds ${key_lines} SSH public key line(s)"
	else
		fail "the baked file holds no recognisable SSH public key line"
	fi
	if grep -q 'PRIVATE KEY' "${baked}"; then
		fail "the baked file contains private key material - it must be public keys only"
	else
		pass "the baked file is public key material only"
	fi
fi

# S49, not S51. rcS runs these in name order, so the number IS the ordering
# contract: after S00libra2-logs has copied the card's file over the top,
# before S50dropbear can answer anyone.
if [ "$(basename "${authkeys_init}")" \< "S50dropbear" ]; then
	pass "S49libra2-authkeys sorts before S50dropbear in rcS"
else
	fail "the authkeys script does not sort before S50dropbear - dropbear would start first"
fi

heading "the merge, run rather than read"

# A scratch root standing in for the device filesystem. LIBRA2_ROOT is the
# script's one test hook and is empty on the device.
sandbox="$(mktemp -d)"
trap 'rm -rf "${sandbox}"' EXIT
mkdir -p "${sandbox}/usr/share/libra2-linux" \
	"${sandbox}/etc/libra2-linux" \
	"${sandbox}/mnt/onboard/libra2-linux"
cp "${REPO}/layout.conf" "${sandbox}/etc/libra2-linux/layout.conf"

BAKED_KEY="ssh-ed25519 AAAATESTBAKEDKEY baked"
CARD_KEY="ssh-ed25519 AAAATESTCARDKEY card"
{
	echo "# a comment, which must not reach the installed file"
	echo ""
	echo "${BAKED_KEY}"
} >"${sandbox}/usr/share/libra2-linux/authorized_keys"

run_authkeys() {
	LIBRA2_ROOT="${sandbox}" sh "${authkeys_init}" start >/dev/null 2>&1
}

target="${sandbox}/root/.ssh/authorized_keys"

# 1. Baked key only. This is a fresh flash with nothing on the card.
run_authkeys
if [ -f "${target}" ]; then
	pass "a fresh boot writes ${target#"${sandbox}"}"
else
	fail "a fresh boot wrote no authorized_keys at all"
fi
assert_eq "the baked key is installed verbatim" "${BAKED_KEY}" "$(cat "${target}" 2>/dev/null)"

# Modes are the whole ballgame: dropbear refuses a loose key in silence.
assert_eq "authorized_keys is 0600" "600" "$(stat -c%a "${target}" 2>/dev/null)"
assert_eq ".ssh is 0700" "700" "$(stat -c%a "${sandbox}/root/.ssh" 2>/dev/null)"
assert_eq "the home directory is 0700" "700" "$(stat -c%a "${sandbox}/root" 2>/dev/null)"

# 2. A card drop-in arrives. S00libra2-logs copies it OVER the target, which
#    on its own deletes the baked key; S49 runs after and must put it back.
echo "${CARD_KEY}" >"${sandbox}/mnt/onboard/libra2-linux/authorized_keys"
cp "${sandbox}/mnt/onboard/libra2-linux/authorized_keys" "${target}"
run_authkeys
if grep -qxF "${BAKED_KEY}" "${target}" 2>/dev/null; then
	pass "a card drop-in does not delete the baked key"
else
	fail "the card drop-in deleted the baked key - this is the lockout, repeated"
fi
if grep -qxF "${CARD_KEY}" "${target}" 2>/dev/null; then
	pass "the card drop-in is installed alongside it"
else
	fail "the card drop-in was not installed - the no-reflash path is broken"
fi
assert_eq "the merged file is 0600" "600" "$(stat -c%a "${target}" 2>/dev/null)"

# 3. Idempotent. Boots do not accumulate duplicates.
run_authkeys
run_authkeys
assert_eq "three boots leave two keys, not six" "2" "$(wc -l <"${target}" | tr -d ' ')"
assert_eq "no comment lines reach the installed file" "0" \
	"$(grep -c '^#' "${target}" || true)"

# 4. Loose modes left by anything else are repaired, not inherited.
chmod 0666 "${target}"
chmod 0777 "${sandbox}/root/.ssh"
run_authkeys
assert_eq "a group-writable key is repaired to 0600" "600" "$(stat -c%a "${target}")"
assert_eq "a world-writable .ssh is repaired to 0700" "700" \
	"$(stat -c%a "${sandbox}/root/.ssh")"

# 5. No keys anywhere is reported, not swallowed.
rm -f "${sandbox}/usr/share/libra2-linux/authorized_keys" \
	"${sandbox}/mnt/onboard/libra2-linux/authorized_keys" "${target}"
noise="$(LIBRA2_ROOT="${sandbox}" sh "${authkeys_init}" start 2>&1)"
assert_contains "an image with no key says so loudly" "${noise}" "NO KEYS"

heading "USB SSH is independent of DNS"
assert_contains "Dropbear disables reverse DNS before the SSH greeting" \
    "$(cat "${REPO}/br2-external/configs/kobo_libra2_defconfig")" \
    "BR2_PACKAGE_DROPBEAR_DISABLE_REVERSEDNS=y"

assert_contains "incremental rootfs discards stale Dropbear options" \
    "$(cat "${REPO}/scripts/in-container/build-rootfs.sh")" "dropbear-dirclean"

heading "dropbear is not on the blocking syslog path"

if [ -f "${dropbear_def}" ]; then
	d="$(cat "${dropbear_def}")"
	if grep -qE '^DROPBEAR_ARGS="[^"]*-E' "${dropbear_def}"; then
		pass "DROPBEAR_ARGS carries -E (log to stderr, never syslog)"
	else
		fail "DROPBEAR_ARGS does not carry -E - a stalled syslogd would hang key logins too"
	fi
	if grep -qE '^DROPBEAR_ARGS="[^"]*-w' "${dropbear_def}"; then
		fail "DROPBEAR_ARGS carries -w, which refuses root logins including by key (DEVIATIONS 21)"
	else
		pass "DROPBEAR_ARGS does not carry -w (root is the only account here)"
	fi
	assert_contains "the file says why -E is there, for whoever removes it" \
		"${d}" "syslog"
fi

heading "the p1 builder installs it all, and asserts what it installed"

b="$(cat "${builder}" 2>/dev/null || true)"
assert_contains "the builder installs the baked key" "${b}" \
	"usr/share/libra2-linux/authorized_keys"
assert_contains "the builder sets the authorized_keys mode itself" "${b}" \
	"chmod 0600"
assert_contains "the builder sets the .ssh and home modes itself" "${b}" \
	"chmod 0700"
assert_contains "the builder asserts the modes it just set" "${b}" \
	"dropbear refuses the key"
assert_contains "the builder pins root's home, where dropbear looks" "${b}" \
	"root:x:0:0:root:/root:"
assert_contains "the builder requires S49libra2-authkeys" "${b}" \
	"S49libra2-authkeys"
assert_contains "the builder makes /etc/dropbear a real directory on p1" "${b}" \
	"host keys would land on tmpfs"
assert_contains "the builder refuses to ship a private host key" "${b}" \
	"images must not ship one"
assert_contains "the builder requires -E" "${b}" \
	'DROPBEAR_ARGS="[^"]*-E'

heading "the artefact, where it exists"

img="${OUT}/p1-mainline.ext4"
if [ ! -f "${img}" ]; then
	skip "out/p1-mainline.ext4 is not on this machine (built by ./mainline/mkp1.sh on the Mac)"
	finish
	exit
fi
if ! command -v debugfs >/dev/null 2>&1; then
	skip "no debugfs here to inspect the image contents"
	finish
	exit
fi

# debugfs exits 0 even when it prints "File not found" (42-p1-image.sh's
# lesson), so every check below demands a positive signal instead.
img_stat() {
	debugfs -R "stat $1" "${img}" 2>/dev/null
}
img_mode() {
	img_stat "$1" | sed -n 's/.*Mode: *0*\([0-7][0-7][0-7]\).*/\1/p' | head -1
}
# Captured rather than piped into `grep -q`: under pipefail that pipeline can
# report 141 when grep matches and exits with debugfs still writing, and every
# use below reads a 141 as "absent" (tests/lib.sh, DEVIATIONS 208/210).
img_has() {
	case "$(img_stat "$1")" in
	*"Inode:"*) return 0 ;;
	*) return 1 ;;
	esac
}

for path in /root/.ssh /root/.ssh/authorized_keys \
	/usr/share/libra2-linux/authorized_keys \
	/etc/init.d/S49libra2-authkeys /etc/default/dropbear; do
	if img_has "${path}"; then
		pass "image contains ${path}"
	else
		fail "image does not contain ${path} - a pre-6c image; rebuild with ./mainline/mkp1.sh on the Mac"
	fi
done

assert_eq "image /root is 0700" "700" "$(img_mode /root)"
assert_eq "image /root/.ssh is 0700" "700" "$(img_mode /root/.ssh)"
assert_eq "image /root/.ssh/authorized_keys is 0600" "600" \
	"$(img_mode /root/.ssh/authorized_keys)"
assert_eq "image S49libra2-authkeys is executable" "755" \
	"$(img_mode /etc/init.d/S49libra2-authkeys)"

img_keys="$(debugfs -R "cat /root/.ssh/authorized_keys" "${img}" 2>/dev/null)"
if grep -qE '^(ssh-ed25519|ssh-rsa|ecdsa-sha2-nistp|sk-)' <<<"${img_keys}"; then
	pass "image /root/.ssh/authorized_keys holds a public key"
else
	fail "image /root/.ssh/authorized_keys holds no public key - the flash would land unreachable"
fi
if [ -f "${baked}" ]; then
	want="$(grep -E '^(ssh-ed25519|ssh-rsa|ecdsa-sha2-nistp|sk-)' "${baked}" | head -1)"
	assert_contains "the image's key is the overlay's key" "${img_keys}" "${want}"
fi
assert_not_contains "no comments were baked into the installed key file" \
	"${img_keys}" "#"

case "$(img_stat /etc/dropbear)" in
*"Type: directory"*)
	pass "image /etc/dropbear is a real directory (host keys persist on p1)"
	;;
*)
	fail "image /etc/dropbear is not a directory - host keys would land on the /run tmpfs and known_hosts would go stale on every boot"
	;;
esac
# The silent direction, so captured rather than piped: a 141 out of
# `debugfs | grep -q host_key` would announce that no private host key ships
# when one does (tests/lib.sh, DEVIATIONS 208/210).
img_dropbear_ls="$(debugfs -R "ls /etc/dropbear" "${img}" 2>/dev/null)"
case "${img_dropbear_ls}" in
*host_key*)
	fail "image ships a private host key in /etc/dropbear - every device built from this tree would share one identity"
	;;
*)
	pass "image ships no private host key (dropbear -R makes one on first use)"
	;;
esac

img_dropbear_def="$(debugfs -R "cat /etc/default/dropbear" "${img}" 2>/dev/null)"
if grep -qE '^DROPBEAR_ARGS="[^"]*-E' <<<"${img_dropbear_def}"; then
	pass "image /etc/default/dropbear passes -E"
else
	fail "image /etc/default/dropbear does not pass -E - rebuild with ./mainline/mkp1.sh on the Mac"
fi

finish

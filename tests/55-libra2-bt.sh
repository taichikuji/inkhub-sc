#!/usr/bin/env bash
#
# Round 8c, /usr/sbin/libra2-bt: the Bluetooth verbs the launcher will call.
#
# Driven against a STUB bluetoothctl, because the interesting part is not
# BlueZ, it is the folding of bluetoothctl's several-lines-per-device
# transcript into one line per device, and the reading of failure out of a
# client that has been known to print "Failed to pair" and exit 0.
#
# The stub prints real transcript shapes, colour escapes and all: a page turner
# that only ever announced itself as its own dashed address, a keyboard that
# renamed itself halfway through the scan, a device called "Connected Widget"
# whose name looks exactly like a property line, and one that left the room
# before the scan ended.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

BT="${REPO}/mainline/rootfs/usr/sbin/libra2-bt"
LAYOUT="${REPO}/layout.conf"

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
mkdir -p "${work}/bin"

# The stub. Its arguments are inspected the way the real client's would be, so
# the calls libra2-bt makes are part of what is under test: a run that asked
# for "paired-devices" (removed in bluez 5.79) would fall through to the empty
# default and the assertions below would notice.
cat >"${work}/bin/bluetoothctl" <<'STUB'
#!/bin/sh
printf '%s\n' "$*" >>"${STUB_CALLS}"
case "$*" in
*"scan on"*)
	printf 'Discovery started\n'
	printf '\033[0;93m[CHG]\033[0m Controller AA:BB:CC:DD:EE:FF Discovering: yes\n'
	printf '[NEW] Device 11:22:33:44:55:66 Some Keyboard\n'
	printf '[CHG] Device 11:22:33:44:55:66 RSSI: -72\n'
	printf '[CHG] Device 11:22:33:44:55:66 Name: A Better Name\n'
	printf '[NEW] Device 22:33:44:55:66:77 22-33-44-55-66-77\n'
	printf '[CHG] Device 22:33:44:55:66:77 ManufacturerData Key: 0x004c\n'
	printf '[CHG] Device 22:33:44:55:66:77 RSSI: -91\n'
	printf '[NEW] Device 33:44:55:66:77:88 Connected Widget\n'
	printf '[NEW] Device 44:55:66:77:88:99 Passing Phone\n'
	printf '[DEL] Device 44:55:66:77:88:99 Passing Phone\n'
	printf '[CHG] Device AA:22:33:44:55:66 ManufacturerData.Key: 0x004c\n'
	printf '[CHG] Device AA:22:33:44:55:66 RSSI: -30\n'
	# bt_shell ends a --timeout run through mainloop_exit_failure().
	exit 1
	;;
devices)
    printf 'Device AA:22:33:44:55:66 Cached Headphones\n'
    printf 'Device BB:22:33:44:55:66 Absent Cached Device\n'
    ;;
*"devices Paired"*)
	printf 'Device 11:22:33:44:55:66 A Better Name\n'
	printf 'Device 55:66:77:88:99:AA Old Remote\n'
	;;
*"devices Connected"*)
	printf 'Device 11:22:33:44:55:66 A Better Name\n'
	;;
*show*)
	printf 'Controller AA:BB:CC:DD:EE:FF (public)\n'
	printf '\tPowered: yes\n\tDiscoverable: no\n'
	;;
*info*)
	# What round 15c-2 reads the bond out of. STUB_BONDED is the file that
	# says bluetoothd kept keys, so a test can pair and then say whether it
	# worked - which is the one thing the transcript cannot be trusted for.
	printf 'Device %s (public)\n' "$2"
	printf '\tName: A Better Name\n'
	if [ -e "${STUB_BONDED:-/nonexistent}" ]; then
		printf '\tPaired: yes\n'
		printf '\tBonded: yes\n'
	else
		printf '\tPaired: no\n'
		printf '\tBonded: no\n'
	fi
	printf '\tTrusted: no\n'
	;;
*pair*)
	printf 'Attempting to pair with 11:22:33:44:55:66\n'
	case "${STUB_PAIR:-refused}" in
	timeout)
		# The bench's own shape: thirty seconds of nothing, and
		# bt_shell ending a --timeout run through
		# mainloop_exit_failure(). Not one word about why.
		exit 1
		;;
	successful)
		# The other shape a pairing fails in: the client says it
		# worked and the keys are not there afterwards, which is what
		# a device with no profile this system can serve does.
		printf 'Pairing successful\n'
		exit 0
		;;
	*)
		printf 'Failed to pair: org.bluez.Error.AuthenticationCanceled\n'
		# Exit 0 on a failure, on purpose: this is the shape that makes an
		# exit-status-only reader call a failed pairing a success.
		exit 0
		;;
	esac
	;;
*disconnect*)
	printf 'Successful disconnected\n'
	;;
*connect*)
	printf 'Attempting to connect to 11:22:33:44:55:66\nConnection successful\n'
	;;
*trust*) printf 'Changing 11:22:33:44:55:66 trust succeeded\n' ;;
*remove*) printf 'Device has been removed\n' ;;
esac
exit 0
STUB
chmod 0755 "${work}/bin/bluetoothctl"

# A stub bluealsa-cli, round 34a. The volume belongs to the thing that owns the
# stream, and that is bluealsa: this is the client BlueALSA ships for its own
# D-Bus interface, exactly as bluetoothctl is the client BlueZ ships for its.
#
# The transcript shapes are upstream's own, read out of utils/cli at 4.3.1:
# "list-pcms" prints one object path per line, and "volume PCM-PATH" prints
# "Volume: L: n R: n" for a stereo stream (cli.c's print_pcm_volume). The paths
# carry a second device with NO audio at all - a page turner, which enumerates
# as HID and has no PCM object of any kind - so the leg that has to find
# nothing is exercised by a listing that is not empty.
cat >"${work}/bin/bluealsa-cli" <<'STUB'
#!/bin/sh
printf '%s\n' "$*" >>"${BACLI_CALLS}"
case "$1" in
list-pcms)
	printf '/org/bluealsa/hci0/dev_11_22_33_44_55_66/a2dpsrc/sink\n'
	printf '/org/bluealsa/hci0/dev_11_22_33_44_55_66/a2dpsrc/source\n'
	printf '/org/bluealsa/hci0/dev_AA_BB_CC_DD_EE_FF/a2dpsrc/sink\n'
	;;
volume)
	if [ -n "${3:-}" ]; then
		printf '%s\n' "$3" >"${BACLI_LEVEL}"
	fi
	printf 'SoftVolume: false\n'
	printf 'Volume: L: %s R: %s\n' "$(cat "${BACLI_LEVEL}")" "$(cat "${BACLI_LEVEL}")"
	;;
esac
exit 0
STUB
chmod 0755 "${work}/bin/bluealsa-cli"

# A stub init script, so "power" can be exercised without a running system.
cat >"${work}/bin/S47" <<'INIT'
#!/bin/sh
printf '%s\n' "$1" >>"${INIT_CALLS}"
exit 0
INIT
chmod 0755 "${work}/bin/S47"

export STUB_CALLS="${work}/calls"
export INIT_CALLS="${work}/init-calls"
export BACLI_CALLS="${work}/bacli-calls"
# The sink's own level, 0 to 127, which is the range bluealsa checks A2DP
# against (utils/cli/cmd-volume.c). 64 is a hair over half, which is what makes
# the rounding either way visible: 64 of 127 reads back as 50 percent.
export BACLI_LEVEL="${work}/bacli-level"
# Round 15c-2's two switches: what the pair transcript looks like, and whether
# bluetoothd kept keys afterwards. Both start where the round 8c tests left
# them - a refusal, and no bond - so every assertion written before this round
# is looking at exactly the client it was written against.
export STUB_PAIR=refused
export STUB_BONDED="${work}/bonded"
: >"${STUB_CALLS}"
: >"${INIT_CALLS}"
: >"${BACLI_CALLS}"
printf '64\n' >"${BACLI_LEVEL}"

export LIBRA2_BT_LAYOUT="${LAYOUT}"
export LIBRA2_BT_SWITCH="${work}/switch"
export LIBRA2_BT_INIT="${work}/bin/S47"
export PATH="${work}/bin:${PATH}"

# The adapter's address, which "power on" reads before it decides anything
# (round 15b). The bench unit's own, so this file and DEVIATIONS 384 are
# looking at the same six bytes.
#
# ROUND 15b-2: IT IS THE DEBUGFS IDENTITY FILE, NOT A SYSFS "address" FILE.
# There is no /sys/class/bluetooth/hci0/address on this kernel and there never
# was; the address is the FIRST FIELD of the one line in
# /sys/kernel/debug/bluetooth/hci0/identity, which the kernel prints as
# "%pMR (type %u) %*phN %pMR" - address, address type, IRK, RPA
# (identity_show(), net/bluetooth/hci_debugfs.c). So the fixture is that whole
# line, in lower case as %pMR prints it, and a helper that read the line
# rather than the field would fail the assertions below.
BENCH_ADDRESS="58:b0:d4:cc:c2:30"
IDENTITY_LINE="${BENCH_ADDRESS} (type 0) 4d9a3f0e1b6c27584a0f3e8d5c1b7a26 00:00:00:00:00:00"
ZERO_IDENTITY_LINE="00:00:00:00:00:00 (type 0) 00000000000000000000000000000000 00:00:00:00:00:00"
export LIBRA2_BT_HCI_ADDRESS="${work}/hci-identity"
printf '%s\n' "${IDENTITY_LINE}" >"${LIBRA2_BT_HCI_ADDRESS}"

TAB="$(printf '\t')"

heading "the file itself"

assert_file "libra2-bt exists" "${BT}"

# Round 15b-2, and the reason this round exists: the file round 15b read is
# not on this kernel. Mainline dropped the per-adapter sysfs attributes long
# ago, so /sys/class/bluetooth/hci0/ holds device, power, reset, rfkill2,
# subsystem and uevent and nothing else, and "power on" refused for ever over
# a chip whose firmware had landed. Comments are stripped first, because the
# header explains the old path at length.
bt_code="$(grep -v '^[[:space:]]*#' "${BT}" 2>/dev/null)"
assert_not_contains "it does not read /sys/class/bluetooth/hci0/address" \
	"${bt_code}" "/sys/class/bluetooth/"
assert_contains "it reads the identity file under debugfs instead" \
	"${bt_code}" "/sys/kernel/debug/bluetooth/\${BT_HCI}/identity"

heading "scan folds a transcript into one line per device"

scan="$(sh "${BT}" scan 3 2>"${work}/scan.err")"
status=$?
assert_eq "scan succeeds even though bt_shell's timeout exits non-zero" "0" "${status}"

assert_contains "the renamed keyboard carries its later name and its RSSI" \
	"${scan}" "11:22:33:44:55:66${TAB}A Better Name${TAB}-72"
# bluetoothctl writes the dashed address where it has no name. Saying "-" is
# the same fact without pretending to be a name.
assert_contains "a device with no name reads as -" \
	"${scan}" "22:33:44:55:66:77${TAB}-${TAB}-91"
# The parser must not mistake this for a "Connected: yes" property line.
assert_contains "a name that looks like a property survives" \
	"${scan}" "33:44:55:66:77:88${TAB}Connected Widget${TAB}-"
assert_not_contains "a device that left before the end is not offered" \
	"${scan}" "44:55:66:77:88:99"
assert_not_contains "no colour escapes reach the caller" "${scan}" "["
assert_not_contains "the controller is not a device" "${scan}" "AA:BB:CC:DD:EE:FF"

lines="$(printf '%s\n' "${scan}" | grep -c .)"
assert_eq "four devices, one line each" "4" "${lines}"

fields="$(printf '%s\n' "${scan}" | head -n 1 | awk -F'\t' '{print NF}')"
assert_eq "three tab separated fields" "3" "${fields}"

calls="$(cat "${STUB_CALLS}")"
assert_contains "the scan is bounded by --timeout" "${calls}" "--timeout 3 scan on"

heading "paired lists the pairings and says which one is up"

: >"${STUB_CALLS}"
paired="$(sh "${BT}" paired)"
assert_contains "the connected one says so" "${paired}" \
	"11:22:33:44:55:66${TAB}A Better Name${TAB}connected"
assert_contains "the other one says so too" "${paired}" \
	"55:66:77:88:99:AA${TAB}Old Remote${TAB}disconnected"

calls="$(cat "${STUB_CALLS}")"
# bluez 5.79 dropped paired-devices for "devices [Paired/...]"
# (client/main.c:3084). Asking for the old spelling would get nothing at all.
assert_contains "it asks for the paired set" "${calls}" "devices Paired"
assert_contains "and for the connected set" "${calls}" "devices Connected"
assert_not_contains "it does not use the removed paired-devices command" \
	"${calls}" "paired-devices"

heading "status answers four questions"

st="$(sh "${BT}" status)"
assert_contains "the switch, which is absent and therefore off" "${st}" "switch${TAB}off"
assert_contains "the daemon" "${st}" "daemon${TAB}running"
assert_contains "the adapter" "${st}" "adapter${TAB}AA:BB:CC:DD:EE:FF"
# A tab-indented property line. Read with [[:blank:]] and not [ \t], which in a
# BRE bracket expression matches a backslash and a letter t and never a tab.
assert_contains "and whether it is powered" "${st}" "powered${TAB}yes"

heading "a failure is a failure even when the client exits 0"

if out="$(sh "${BT}" pair 11:22:33:44:55:66 2>&1)"; then
	fail "pair reported success for a transcript that says it failed"
else
	pass "pair exits non-zero"
fi
assert_contains "and repeats bluetoothctl's own reason" "${out}" \
	"Failed to pair: org.bluez.Error.AuthenticationCanceled"

: >"${STUB_CALLS}"
if out="$(sh "${BT}" connect 11:22:33:44:55:66 2>&1)"; then
	pass "connect succeeds when the transcript says it did"
else
	fail "connect reported failure for a successful connection: ${out}"
fi
assert_ok "disconnect succeeds without removing the bond" sh "${BT}" disconnect 11:22:33:44:55:66
calls="$(cat "${STUB_CALLS}")"
assert_contains "disconnect is bounded and addresses the saved accessory" "${calls}" "--timeout 30 disconnect 11:22:33:44:55:66"
if [[ "${calls}" == *remove* ]]; then fail "disconnect must not forget"; else pass "disconnect preserves the bond"; fi
assert_ok "trust succeeds" sh "${BT}" trust 11:22:33:44:55:66
assert_ok "forget succeeds" sh "${BT}" forget 11:22:33:44:55:66
calls="$(cat "${STUB_CALLS}")"
assert_contains "forget is bluetoothctl's remove" "${calls}" "remove 11:22:33:44:55:66"

heading "a pairing is believed only when the keys are there (round 15c-2)"

# THE BENCH: a tap ended with "Paired: no, Trusted: yes" and a stray address
# in the paired list. bluetoothctl printed no complaint, the helper read no
# further, and the launcher went on to trust a device it had not paired with.
# So the bond is read back, and a pairing that did not bond is undone.
: >"${STUB_CALLS}"
rm -f "${STUB_BONDED}"
STUB_PAIR=timeout
export STUB_PAIR
if out="$(sh "${BT}" pair 11:22:33:44:55:66 2>&1)"; then
	fail "pair reported success for a pairing that left no keys behind"
else
	pass "a pairing that never bonded exits non-zero"
fi
calls="$(cat "${STUB_CALLS}")"
assert_contains "the keys are read back rather than inferred" \
	"${calls}" "info 11:22:33:44:55:66"
# Nothing is left behind: whatever bluetoothd recorded on the way through goes
# with the refusal, because the next thing the reader sees is the paired list.
assert_contains "and what did not pair is removed again" \
	"${calls}" "remove 11:22:33:44:55:66"
assert_not_contains "nothing was trusted" "${calls}" "trust"
assert_contains "the reason is the timeout, in words a reader can act on" \
	"${out}" "the pairing did not finish within 30 seconds"
assert_contains "and the transcript is there for the log" \
	"${out}" "Attempting to pair with"

# The other way a pairing fails without complaining: the client says it worked
# and the keys are gone by the time anybody looks. That is a profile fault and
# the sentence has to send whoever reads it at the profiles.
: >"${STUB_CALLS}"
STUB_PAIR=successful
export STUB_PAIR
if out="$(sh "${BT}" pair 11:22:33:44:55:66 2>&1)"; then
	fail "pair believed a transcript over the keys"
else
	pass "a pairing whose keys did not last exits non-zero"
fi
assert_contains "and says exactly that" "${out}" "the keys did not last"
assert_contains "and it is removed too" "$(cat "${STUB_CALLS}")" \
	"remove 11:22:33:44:55:66"

# AND A PAIRING THAT WORKED IS NOT TOUCHED. This is the leg that must never
# get it wrong: `remove` on a device that IS paired would destroy the bond the
# reader just made.
: >"${STUB_CALLS}"
: >"${STUB_BONDED}"
out="$(sh "${BT}" pair 11:22:33:44:55:66 2>&1)"
status=$?
assert_eq "a pairing with keys behind it succeeds" "0" "${status}"
assert_eq "and says the one word the launcher reads" "pair ok" "${out}"
assert_not_contains "nothing is removed" "$(cat "${STUB_CALLS}")" "remove"

# A second tap on a device that is already paired is the same test from the
# other side: bluetoothctl refuses with AlreadyExists, the keys are there, and
# the helper must call that a success rather than removing them.
: >"${STUB_CALLS}"
STUB_PAIR=refused
export STUB_PAIR
out="$(sh "${BT}" pair 11:22:33:44:55:66 2>&1)"
status=$?
assert_eq "a device that already has keys pairs again harmlessly" "0" "${status}"
assert_not_contains "and keeps them" "$(cat "${STUB_CALLS}")" "remove"
rm -f "${STUB_BONDED}"

heading "a scan the launcher kills leaves nothing behind"

# The launcher stops a running scan the moment the reader taps a device: it
# signals the process group, because a discovery session belongs to the client
# that started it and no other client can stop it. So this script is killed
# part way through in ordinary use, and its temporary file has to go with it -
# /tmp on the device is RAM.
cat >"${work}/bin/slow-ctl" <<'SLOW'
#!/bin/sh
sleep 5
SLOW
chmod 0755 "${work}/bin/slow-ctl"
mkdir -p "${work}/tmp"
(
	# Job control on, so the background job is its own process group leader
	# and the kill below is the launcher's kill and not a kill of this test.
	set -m
	env TMPDIR="${work}/tmp" LIBRA2_BT_CTL="${work}/bin/slow-ctl" \
		sh "${BT}" scan 5 >/dev/null 2>&1 &
	scan=$!
	n=0
	while [ -z "$(ls -A "${work}/tmp" 2>/dev/null)" ] && [ "${n}" -lt 50 ]; do
		sleep 0.1
		n=$((n + 1))
	done
	ls -A "${work}/tmp" >"${work}/tmp-during" 2>/dev/null
	kill -TERM -"${scan}" 2>/dev/null
	wait "${scan}" 2>/dev/null
	printf '%s\n' "$?" >"${work}/scan-status"
) >/dev/null 2>&1
if [ -s "${work}/tmp-during" ]; then
	pass "the scan had a temporary file while it ran"
else
	fail "the scan made no temporary file, so this proves nothing"
fi
left="$(find "${work}/tmp" -mindepth 1 | wc -l | tr -d ' ')"
assert_eq "and nothing is left in TMPDIR after it was killed" "0" "${left}"
# A killed run must not report success either. The trap EXITS rather than
# returning: a handler that only tidied up would hand the script back to its
# next command, and a scan that was killed would print an empty device list and
# exit 0 - which the launcher would read as a room with nothing in it.
assert_ne "and a killed scan does not report success" "0" "$(cat "${work}/scan-status")"

heading "pairing asks for an agent it can actually honour"

: >"${STUB_CALLS}"
sh "${BT}" pair 11:22:33:44:55:66 >/dev/null 2>&1
calls="$(cat "${STUB_CALLS}")"
# NoInputNoOutput is the honest description of a page turner and of this device
# before the launcher has a passkey dialog. Named here so that changing it is a
# decision rather than a drift.
assert_contains "the agent capability is NoInputNoOutput" "${calls}" \
	"--agent NoInputNoOutput"

heading "power writes the switch and drives the init script"

: >"${INIT_CALLS}"
out="$(sh "${BT}" power on 2>&1)"
status=$?
assert_eq "power on succeeds when the daemon answers" "0" "${status}"
assert_file "the switch file exists" "${LIBRA2_BT_SWITCH}"
assert_eq "and says on, one word on one line" "on" "$(cat "${LIBRA2_BT_SWITCH}")"
assert_contains "the init script was started" "$(cat "${INIT_CALLS}")" "start"
if [ -e "${LIBRA2_BT_SWITCH}.new" ]; then
	fail "the temporary file was left behind, so a reader can see a half written switch"
else
	pass "no temporary file left behind"
fi

: >"${INIT_CALLS}"
out="$(sh "${BT}" power off 2>&1)"
status=$?
assert_eq "power off succeeds" "0" "${status}"
assert_eq "the switch says off" "off" "$(cat "${LIBRA2_BT_SWITCH}")"
assert_contains "the init script was stopped" "$(cat "${INIT_CALLS}")" "stop"

st="$(sh "${BT}" status)"
assert_contains "status reads the switch back" "${st}" "switch${TAB}off"

heading "power on refuses when the chip never reported an address (round 15b)"

# The bench state this round exists for: hci0 registered, no address, because
# btrtl's firmware download failed. S47 leaves bluetoothd down for it on
# purpose, so the helper has to say THAT rather than blame the daemon, or the
# reader is sent to the wrong log with the wrong sentence on the glass.
: >"${INIT_CALLS}"
printf '%s\n' "${ZERO_IDENTITY_LINE}" >"${LIBRA2_BT_HCI_ADDRESS}"
if out="$(sh "${BT}" power on 2>&1)"; then
	fail "power on reported success over an adapter with no address"
else
	pass "power on exits non-zero"
fi
# All zeroes is not an address. It is what sysfs answers for a controller that
# was never read out, and reporting it as one would put six bytes of nothing
# on the page.
assert_contains "the first line is the helper's own sentence" "${out}" \
	"the switch is on but hci0 never reported an address."
assert_contains "and it names the dmesg line to look for" "${out}" \
	"RTL: download fw command failed"
assert_contains "and the fix that cleared it on the bench" "${out}" \
	"resets the chip through the driver"
assert_not_contains "it does not blame the daemon" "${out}" \
	"bluetoothd is not answering"
assert_contains "the init script was still asked to start, so the log has the rest" \
	"$(cat "${INIT_CALLS}")" "start"
assert_eq "and the switch still says on, which is what was asked for" \
	"on" "$(cat "${LIBRA2_BT_SWITCH}")"

rm -f "${LIBRA2_BT_HCI_ADDRESS}"
assert_refuses "no address file at all is the same refusal" sh "${BT}" power on

# Off is the safe word here too: it is what somebody reaches for when the
# radio is in this state, and it must not need an address to work.
assert_ok "power off does not ask the adapter anything" sh "${BT}" power off
assert_eq "and the switch says off" "off" "$(cat "${LIBRA2_BT_SWITCH}")"
printf '%s\n' "${IDENTITY_LINE}" >"${LIBRA2_BT_HCI_ADDRESS}"

# And the whole line is read for its first field only. This is the assertion
# that would have caught round 15b's real fault if the fixture had been the
# device's own file: a reader that took the line whole would hand the launcher
# "58:b0:d4:cc:c2:30 (type 0) ..." and call it an address.
: >"${INIT_CALLS}"
out="$(sh "${BT}" power on 2>&1)"
assert_eq "power on accepts an identity line and takes its first field" "0" "$?"
assert_eq "and says only the one word the launcher reads" "on" "${out}"

# "on" is refused outright when there is no client to carry it out, and the
# switch is NOT written: an image with no bluetoothctl would otherwise persist
# an intention nothing can act on and retry it at every boot. "off" is the safe
# word and must work anywhere, client or no client.
rm -f "${LIBRA2_BT_SWITCH}"
if LIBRA2_BT_CTL="${work}/bin/no-such-client" sh "${BT}" power on >/dev/null 2>&1; then
	fail "power on succeeded with no client"
else
	pass "power on with no client exits non-zero"
fi
if [ -e "${LIBRA2_BT_SWITCH}" ]; then
	fail "it wrote the switch anyway, so the next boot would try to start nothing"
else
	pass "and wrote no switch file"
fi
assert_ok "power off works with no client at all" \
	env LIBRA2_BT_CTL="${work}/bin/no-such-client" sh "${BT}" power off
assert_eq "and the switch says off" "off" "$(cat "${LIBRA2_BT_SWITCH}")"

# A switch file nobody can explain is reported, not rewritten and not guessed
# at. The init script treats "unknown" as off; the helper says so out loud so
# the launcher can put a real sentence on the glass.
printf 'maybe\n' >"${LIBRA2_BT_SWITCH}"
st="$(sh "${BT}" status)"
assert_contains "a switch file that is neither word reads as unknown" "${st}" \
	"switch${TAB}unknown"
assert_eq "and is left exactly as it was found" "maybe" "$(cat "${LIBRA2_BT_SWITCH}")"
rm -f "${LIBRA2_BT_SWITCH}"

heading "it refuses what it cannot do, with a reason"

assert_refuses "no subcommand" sh "${BT}"
assert_refuses "a subcommand it does not have" sh "${BT}" wibble
assert_refuses "pair with no address" sh "${BT}" pair
assert_refuses "pair with something that is not an address" sh "${BT}" pair nope
assert_refuses "an address with the wrong number of pairs" sh "${BT}" pair 11:22:33:44:55
assert_refuses "an address that is really a flag" sh "${BT}" connect -- --help
assert_refuses "scan with no seconds" sh "${BT}" scan
assert_refuses "scan with something that is not a number" sh "${BT}" scan soon
assert_refuses "scan for no time at all" sh "${BT}" scan 0
assert_refuses "power with neither word" sh "${BT}" power maybe

out="$(sh "${BT}" pair nope 2>&1)"
assert_contains "the reason names the shape it wanted" "${out}" "AA:BB:CC:DD:EE:FF"

heading "with no bluetoothctl at all it says so rather than guessing"

if out="$(LIBRA2_BT_CTL="${work}/bin/no-such-client" sh "${BT}" scan 2 2>&1)"; then
	fail "scan succeeded with no client to run"
else
	pass "scan exits non-zero"
fi
assert_contains "and says what it looked for" "${out}" "no-such-client"

# status still answers, because "there is no client" is itself an answer the
# launcher can render, and half a status is worse than none.
out="$(LIBRA2_BT_CTL="${work}/bin/no-such-client" sh "${BT}" status 2>/dev/null)"
assert_contains "status still reports the switch" "${out}" "switch${TAB}"
assert_contains "and reports there is no client" "${out}" "daemon${TAB}no-client"

heading "volume reads and writes the sink's own level (round 34a)"

# THE HELPER SPEAKS PERCENT AND THE SINK SPEAKS 0 TO 127. Neither the launcher
# nor the .slint ever sees the sink's range: the page draws a percentage
# because that is what a person reads, and the conversion lives in one place.
out="$(sh "${BT}" volume 11:22:33:44:55:66 2>"${work}/vol.err")"
status=$?
assert_eq "volume succeeds against a connected sink" "0" "${status}"
assert_contains "it prints the level as whole percent" "${out}" "volume${TAB}50"
# The object path is printed too, for the log and for somebody at a terminal.
# It is not the page's business and src/bt.rs reads only the first line.
assert_contains "and names the PCM it asked" "${out}" \
	"pcm${TAB}/org/bluealsa/hci0/dev_11_22_33_44_55_66/a2dpsrc/sink"

# THE PATH IS FOUND IN THE LISTING AND NOT COMPOSED. All three tail segments
# are bluealsa's to name, and composing them here would give a path that
# resolves to nothing while looking exactly right.
assert_contains "it asks bluealsa what PCMs there are" \
	"$(cat "${BACLI_CALLS}")" "list-pcms"
# The SOURCE end of the same transport is the microphone side and is not what
# this device writes into.
assert_not_contains "and never takes the source end of the transport" \
	"$(cat "${BACLI_CALLS}")" "a2dpsrc/source"

: >"${BACLI_CALLS}"
out="$(sh "${BT}" volume 11:22:33:44:55:66 80 2>"${work}/vol.err")"
status=$?
assert_eq "setting a level succeeds" "0" "${status}"
assert_eq "and 80 percent reaches the sink as 102 of 127" "102" \
	"$(cat "${BACLI_LEVEL}")"
# BOTH CHANNELS, because A2DP here is stereo and a level written to one of them
# is a speaker playing louder on one side.
assert_contains "both channels are written" "$(cat "${BACLI_CALLS}")" \
	"volume /org/bluealsa/hci0/dev_11_22_33_44_55_66/a2dpsrc/sink 102 102"
# AND IT READS BACK. The number the page ends on is the one the sink holds, so
# a device that clamped the value cannot leave a slider showing something
# untrue.
assert_contains "and the answer is what the sink says afterwards" "${out}" \
	"volume${TAB}80"

# BLUEALSA SPELLS AN ADDRESS IN UPPER CASE AND THE PAGE MAY NOT. bluetoothctl
# prints controllers and devices upper case, but an address typed at a terminal
# or arriving from anywhere else is as likely to be lower, and address_ok
# accepts both. A lookup that matched only one spelling would answer "has no
# audio stream" about a speaker that is playing.
out="$(sh "${BT}" volume aa:bb:cc:dd:ee:ff 2>"${work}/vol.err")"
status=$?
assert_eq "a lower-case address finds the same PCM" "0" "${status}"
assert_contains "and names the object path in bluealsa's own spelling" "${out}" \
	"pcm${TAB}/org/bluealsa/hci0/dev_AA_BB_CC_DD_EE_FF/a2dpsrc/sink"

# The refusals, each with a reason a reader can act on.
if out="$(sh "${BT}" volume 22:33:44:55:66:77 2>&1)"; then
	fail "volume succeeded for a device with no audio stream"
else
	pass "a device with no audio stream is a refusal"
fi
assert_contains "and it says what that means" "${out}" "has no audio stream"
assert_contains "in words a page turner's owner can act on" "${out}" "page turner"

if out="$(sh "${BT}" volume 11:22:33:44:55:66 400 2>&1)"; then
	fail "volume took 400 percent"
else
	pass "a level outside 0 to 100 is refused"
fi
assert_contains "and names the range" "${out}" "0 to 100"

if out="$(sh "${BT}" volume nonsense 2>&1)"; then
	fail "volume took something that is not an address"
else
	pass "volume needs an address like every other verb about one device"
fi
assert_contains "and names the shape it wanted" "${out}" "AA:BB:CC:DD:EE:FF"

if out="$(LIBRA2_BT_BACLI="${work}/bin/no-such-bacli" sh "${BT}" volume 11:22:33:44:55:66 2>&1)"; then
	fail "volume succeeded with no bluealsa-cli to run"
else
	pass "no bluealsa-cli is a refusal"
fi
assert_contains "and says what it looked for" "${out}" "no-such-bacli"
assert_contains "and what that image is missing" "${out}" \
	"BR2_PACKAGE_BLUEZ_ALSA_STATIC"

# Capturing both output streams must not wait for the watchdog's sleep.
if python3 - "$BT" <<'PYTEST'
import subprocess, sys
result = subprocess.run(["sh", sys.argv[1], "scan", "1"], capture_output=True, text=True, timeout=5)
assert result.returncode == 0, result.stderr
assert "AA:22:33:44:55:66\tCached Headphones\t-30" in result.stdout, result.stdout
assert "BB:22:33:44:55:66" not in result.stdout, result.stdout
assert "ManufacturerData" not in result.stdout, result.stdout
PYTEST
then pass "scan returns promptly and enriches only observed devices"; else fail "scan watchdog or cached names"; fi

heading "central idle activity guards"
export LIBRA2_BT_ACTIVITY="${work}/idle-activity"
printf 'sentinel\n' >"${LIBRA2_BT_ACTIVITY}"
sh "${BT}" status >/dev/null
assert_eq "status polling does not renew idle grace" "$(cat "${LIBRA2_BT_ACTIVITY}")" sentinel
sh "${BT}" volume 11:22:33:44:55:66 >/dev/null
assert_eq "reading volume does not renew idle grace" "$(cat "${LIBRA2_BT_ACTIVITY}")" sentinel
sh "${BT}" volume 11:22:33:44:55:66 50 >/dev/null
if [ "$(cat "${LIBRA2_BT_ACTIVITY}")" != sentinel ]; then pass "volume change records activity"; else fail "volume activity missing"; fi
printf '%s\n' "$$" >"${LIBRA2_BT_ACTIVITY}"
if sh "${BT}" idle-off >/dev/null 2>&1; then fail "idle off interrupted a live operation"; else pass "idle off protects a live operation"; fi
export LIBRA2_BT_CLASS="${work}/idle-class"
mkdir -p "${LIBRA2_BT_CLASS}/hci0"
printf 'not-a-pid\n' >"${LIBRA2_BT_ACTIVITY}"
if sh "${BT}" idle-off >/dev/null 2>&1; then fail "idle off claimed success with controller remaining"; else pass "surviving controller is a shutdown failure"; fi
rmdir "${LIBRA2_BT_CLASS}/hci0"
assert_ok "idle off succeeds after controller disappears" sh "${BT}" idle-off

finish

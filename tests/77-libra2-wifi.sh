#!/usr/bin/env bash
#
# Round 9d, /usr/sbin/libra2-wifi: the WiFi verbs the launcher's page will call.
#
# Driven against a STUB wpa_cli and a STUB wpa_passphrase, for two reasons.
# The dev unit's radio is dead silicon (DEVIATIONS 228) so there is no live
# association to be had on the only device this round can be flown on; and the
# interesting parts are not the radio anyway. They are the folding of
# scan_results into one line per network, telling a wrong password apart from a
# slow one, and the passphrase never touching a command line.
#
# The stub keeps state - networks added, keys set, whether the key was the
# right one - so a join is exercised end to end: add_network, the SSID as hex,
# the PSK, select_network, the wait, enable_network all, save_config. It
# records every argument vector it is handed, which is how the assertions about
# what is NOT in an argument vector can be made at all.
#
# Several assertions match literal script text, so single quotes are the point
# and SC2016 is off for the whole file.
# shellcheck disable=SC2016
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

OVERLAY="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay"
WIFI="${OVERLAY}/usr/sbin/libra2-wifi"
S40="${OVERLAY}/etc/init.d/S40libra2-wifi"

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT
mkdir -p "${work}/bin" "${work}/state" "${work}/card/libra2-linux/wifi"

TAB="$(printf '\t')"

# The layout the helper reads. A copy of the real one with the two waits taken
# down to nothing, which also proves the helper takes them from layout.conf
# rather than carrying its own numbers: a scan that still slept four seconds
# below would show up as a test file that takes a minute.
sed -e 's/^WIFI_SCAN_SECONDS=.*/WIFI_SCAN_SECONDS=0/' \
	-e 's/^WIFI_JOIN_TIMEOUT_SECONDS=.*/WIFI_JOIN_TIMEOUT_SECONDS=2/' \
	"${REPO}/layout.conf" >"${work}/layout.conf"

# The passphrase used throughout, and the one the stub calls wrong. Written
# down once here so the "it is in no argument vector and no log" assertions can
# look for exactly these bytes.
GOOD_PASS='correct horse battery staple'
BAD_PASS='not the password at all'
GOOD_PSK="$(printf 'a%.0s' $(seq 64))"
BAD_PSK="$(printf 'b%.0s' $(seq 64))"

# --- the stubs ---------------------------------------------------------------

cat >"${work}/bin/wpa_passphrase" <<STUB
#!/usr/bin/env bash
# The real one takes the SSID in argv and the passphrase on STDIN when it is
# not given as a second argument, and refuses anything outside 8..63
# characters. Both behaviours are the point of the tests below.
printf '%s\n' "\$*" >>"\${STUB_PASS_CALLS}"
ssid="\${1:-}"
if [ \$# -gt 1 ]; then
	# argv passphrase: the shape this helper must never use.
	pass="\$2"
	printf 'ARGV-PASSPHRASE\n' >>"\${STUB_PASS_CALLS}"
else
	IFS= read -r pass
fi
printf '%s' "\${pass}" >"\${STUB_PASS_STDIN}"
if [ "\${#pass}" -lt 8 ] || [ "\${#pass}" -gt 63 ]; then
	echo "Passphrase must be 8..63 characters" >&2
	exit 1
fi
echo "network={"
echo "	ssid=\"\${ssid}\""
echo "	#psk=\"\${pass}\""
if [ "\${pass}" = "${GOOD_PASS}" ]; then
	echo "	psk=${GOOD_PSK}"
else
	echo "	psk=${BAD_PSK}"
fi
echo "}"
STUB
chmod 0755 "${work}/bin/wpa_passphrase"

cat >"${work}/bin/wpa_cli" <<STUB
#!/usr/bin/env bash
# wpa_cli -i IFACE -p CTRL COMMAND [ARGS]
printf '%s\n' "\$*" >>"\${STUB_CALLS}"
shift 4
cmd="\${1:-}"
shift || true

nets="\${STUB_STATE}/networks"
nextid="\${STUB_STATE}/nextid"
state="\${STUB_STATE}/state"
[ -f "\${nextid}" ] || echo 0 >"\${nextid}"
[ -f "\${state}" ] || echo INACTIVE >"\${state}"
[ -f "\${nets}" ] || : >"\${nets}"

# id <TAB> ssid <TAB> psk <TAB> flags, one per line.
field() { awk -F'\t' -v want="\$1" -v col="\$2" '\$1 == want { print \$col }' "\${nets}"; }

case "\${cmd}" in
ping) [ -n "\${STUB_DEAF:-}" ] && exit 1; echo PONG ;;
status)
	echo "bssid=aa:bb:cc:dd:ee:01"
	echo "wpa_state=\$(cat "\${state}")"
	if [ "\$(cat "\${state}")" = COMPLETED ]; then
		echo "ssid=\$(cat "\${STUB_STATE}/current" 2>/dev/null)"
		echo "ip_address=192.168.1.44"
	fi
	;;
signal_poll) echo "RSSI=-42" ;;
disconnect) [ -n "\${STUB_DISCONNECT_EXIT:-}" ] && exit 1; [ -n "\${STUB_DISCONNECT_FAIL:-}" ] && echo FAIL && exit 0; echo DISCONNECTED >"\${state}"; echo OK ;;
scan) [ -n "\${STUB_SCAN_BUSY:-}" ] && echo "FAIL-BUSY" && exit 0; echo OK ;;
scan_results)
	echo "bssid / frequency / signal level / flags / ssid"
	printf 'aa:bb:cc:dd:ee:01\t2437\t-58\t[WPA2-PSK-CCMP][ESS]\tHome\n'
	printf 'aa:bb:cc:dd:ee:02\t5180\t-42\t[WPA2-PSK-CCMP][ESS]\tHome\n'
	printf 'aa:bb:cc:dd:ee:03\t2412\t-71\t[ESS]\tThe Cafe\n'
	printf 'aa:bb:cc:dd:ee:04\t2462\t-80\t[WPA2-SAE-CCMP][ESS]\tNeighbour\n'
	printf 'aa:bb:cc:dd:ee:05\t2437\t-54\t[WPA2-PSK-CCMP][SAE][ESS]\tTransition\n'
	printf 'aa:bb:cc:dd:ee:05\t2437\t-66\t[WEP][ESS]\tOld Router\n'
	printf 'aa:bb:cc:dd:ee:06\t2437\t-49\t[WPA2-PSK-CCMP][ESS]\t\n'
	printf 'aa:bb:cc:dd:ee:07\t2437\t-90\t[WPA-PSK-TKIP][ESS]\tCoffee Shop\n'
	;;
list_networks)
	echo "network id / ssid / bssid / flags"
	while IFS=\$'\t' read -r id ssid _ flags; do
		[ -n "\${id}" ] || continue
		printf '%s\t%s\tany\t%s\n' "\${id}" "\${ssid}" "\${flags}"
	done <"\${nets}"
	;;
add_network)
	id="\$(cat "\${nextid}")"
	echo \$((id + 1)) >"\${nextid}"
	printf '%s\t\t\t\n' "\${id}" >>"\${nets}"
	echo "\${id}"
	;;
set_network)
	id="\$1"; key="\$2"; value="\$3"
	case "\${key}" in
	ssid)
		# hex, the way the helper sends it. Decoded here so
		# list_networks can answer with a name.
		ssid="\$(printf "\$(printf '%s' "\${value}" | sed 's/../\\\\x&/g')")"
		awk -F'\t' -v id="\${id}" -v s="\${ssid}" 'BEGIN{OFS="\t"} \$1==id{\$2=s} {print}' \
			"\${nets}" >"\${nets}.new" && mv "\${nets}.new" "\${nets}"
		;;
	psk | key_mgmt)
		awk -F'\t' -v id="\${id}" -v v="\${value}" 'BEGIN{OFS="\t"} \$1==id{\$3=v} {print}' \
			"\${nets}" >"\${nets}.new" && mv "\${nets}.new" "\${nets}"
		;;
	esac
	echo OK
	;;
enable_network) echo OK ;;
select_network)
	id="\$1"
	if [ "\$(field "\${id}" 3)" = "${BAD_PSK}" ]; then
		# What wpa_supplicant does with a wrong key: the handshake
		# fails and the network is marked temporarily disabled.
		awk -F'\t' -v id="\${id}" 'BEGIN{OFS="\t"} \$1==id{\$4="[TEMP-DISABLED]"} {print}' \
			"\${nets}" >"\${nets}.new" && mv "\${nets}.new" "\${nets}"
		echo SCANNING >"\${state}"
	elif [ -n "\${STUB_NEVER_JOINS:-}" ]; then
		echo SCANNING >"\${state}"
	else
		echo COMPLETED >"\${state}"
		field "\${id}" 2 >"\${STUB_STATE}/current"
	fi
	echo OK
	;;
remove_network)
	awk -F'\t' -v id="\$1" '\$1 != id' "\${nets}" >"\${nets}.new" && mv "\${nets}.new" "\${nets}"
	echo OK
	;;
save_config)
	if [ -n "\${STUB_SAVE_FAILS:-}" ]; then
		echo FAIL
		exit 0
	fi
	{
		echo "ctrl_interface=/var/run/wpa_supplicant"
		echo "update_config=1"
		while IFS=\$'\t' read -r _ ssid psk _; do
			[ -n "\${ssid}" ] || continue
			echo "network={"
			echo "	ssid=\"\${ssid}\""
			echo "	psk=\${psk}"
			echo "}"
		done <"\${nets}"
	} >"\${STUB_CONF}"
	echo OK
	;;
*) echo "UNKNOWN COMMAND" ;;
esac
exit 0
STUB
chmod 0755 "${work}/bin/wpa_cli"

cat >"${work}/bin/S40" <<'INIT'
#!/bin/sh
printf '%s\n' "$1" >>"${INIT_CALLS}"
exit "${STUB_INIT_EXIT:-0}"
INIT
chmod 0755 "${work}/bin/S40"

export STUB_CALLS="${work}/calls"
export STUB_PASS_CALLS="${work}/pass-calls"
export STUB_PASS_STDIN="${work}/pass-stdin"
export STUB_STATE="${work}/state"
export STUB_CONF="${work}/card/libra2-linux/wifi/wpa_supplicant.conf"
export INIT_CALLS="${work}/init-calls"
: >"${STUB_CALLS}"
: >"${STUB_PASS_CALLS}"
: >"${INIT_CALLS}"

export LIBRA2_WIFI_ACTIVITY="${work}/activity"
export LIBRA2_WIFI_LOCK="${work}/operation.lock"
export LIBRA2_WIFI_LAYOUT="${work}/layout.conf"
export LIBRA2_WIFI_SWITCH="${work}/card/libra2-linux/wifi/switch"
export LIBRA2_WIFI_CONF="${STUB_CONF}"
export LIBRA2_WIFI_INIT="${work}/bin/S40"
export LIBRA2_WIFI_PROC_MODULES="${work}/proc-modules"
export LIBRA2_WIFI_SYS_NET="${work}/sys-net"
export PATH="${work}/bin:${PATH}"

: >"${work}/proc-modules"
mkdir -p "${work}/sys-net"

reset_stub() {
	: >"${STUB_CALLS}"
	: >"${STUB_PASS_CALLS}"
	rm -f "${STUB_STATE}/networks" "${STUB_STATE}/nextid" \
		"${STUB_STATE}/state" "${STUB_STATE}/current"
}

# ---------------------------------------------------------------------------

heading "the file itself"

assert_file "libra2-wifi exists in the overlay" "${WIFI}"
if [ -x "${WIFI}" ]; then
	pass "and is executable"
else
	fail "libra2-wifi is not executable (mode $(stat -c%a "${WIFI}"))"
fi

heading "layout.conf carries what the helper reads"

# shellcheck source=/dev/null
. "${REPO}/layout.conf"
for v in WIFI_SWITCH_NAME WIFI_SCAN_SECONDS WIFI_JOIN_TIMEOUT_SECONDS; do
	if [ -n "${!v:-}" ]; then
		pass "layout.conf defines ${v}=${!v}"
	else
		fail "layout.conf does not define ${v}"
	fi
done
assert_eq "the switch sits beside the config it belongs to" "switch" "${WIFI_SWITCH_NAME}"

heading "scan folds the band into one line per network"

reset_stub
# A network the device already remembers, so "known" has something to mark.
printf '0\tHome\t%s\t\n' "${GOOD_PSK}" >"${STUB_STATE}/networks"
echo 1 >"${STUB_STATE}/nextid"

scan="$(sh "${WIFI}" scan 2>"${work}/scan.err")"
status=$?
assert_eq "scan succeeds" "0" "${status}"

assert_contains "the remembered network is marked known, at its strongest signal" \
	"${scan}" "Home${TAB}-42${TAB}wpa2${TAB}known"
assert_contains "an open network says open" "${scan}" "The Cafe${TAB}-71${TAB}open${TAB}new"
# Named rather than folded into "secured": this wpa_supplicant has no SAE, so
# the page can say the network cannot be joined instead of failing at the
# password sheet.
assert_contains "a WPA3-only network is named as one" "${scan}" "Neighbour${TAB}-80${TAB}wpa3${TAB}new"
assert_contains "a WPA2/WPA3 transition network is a WPA2 network to this supplicant" "${scan}" "Transition${TAB}-54${TAB}wpa2${TAB}new"
assert_contains "WEP is named too" "${scan}" "Old Router${TAB}-66${TAB}wep${TAB}new"
assert_contains "plain WPA is not read as WPA2" "${scan}" "Coffee Shop${TAB}-90${TAB}wpa${TAB}new"
assert_not_contains "the second, weaker Home is folded away" "${scan}" "-58"
assert_not_contains "a hidden network is not offered" "${scan}" "ee:06"
assert_not_contains "the header line does not reach the caller" "${scan}" "bssid"

lines="$(printf '%s\n' "${scan}" | grep -c .)"
assert_eq "six networks, one line each" "6" "${lines}"
fields="$(printf '%s\n' "${scan}" | head -n 1 | awk -F'\t' '{print NF}')"
assert_eq "four tab separated fields" "4" "${fields}"
first="$(printf '%s\n' "${scan}" | head -n 1 | cut -f1)"
assert_eq "strongest first, so the page can draw the list in order" "Home" "${first}"

calls="$(cat "${STUB_CALLS}")"
assert_contains "it asks the card to sweep" "${calls}" "scan"
assert_contains "and reads the results back" "${calls}" "scan_results"
assert_contains "wpa_cli is pointed at the pinned socket" "${calls}" "-p /var/run/wpa_supplicant"

# A scan already running answers FAIL-BUSY, which is not an error: its results
# are the results we wanted.
reset_stub
if STUB_SCAN_BUSY=1 sh "${WIFI}" scan >/dev/null 2>&1; then
	pass "FAIL-BUSY is not treated as a failure"
else
	fail "a scan already in flight was reported as an error"
fi

heading "join, with the passphrase on stdin and nowhere else"

reset_stub
rm -f "${STUB_CONF}"
out="$(printf '%s' "${GOOD_PASS}" | sh "${WIFI}" join 'Home' 2>&1)"
status=$?
assert_eq "join succeeds" "0" "${status}"
assert_contains "and says so in one line" "${out}" "join ok"

calls="$(cat "${STUB_CALLS}")"
assert_contains "the network was added" "${calls}" "add_network"
# The SSID goes as hex, which is the one spelling with no quoting rules at all.
assert_contains "the SSID is set as hex" "${calls}" "set_network 0 ssid 486f6d65"
assert_contains "the derived PSK is set" "${calls}" "set_network 0 psk ${GOOD_PSK}"
assert_contains "the network is selected, which is what makes it the one tried" \
	"${calls}" "select_network 0"
# select_network disables the others for the duration. Without this line a
# device that remembers three networks would walk out of the house remembering
# one.
assert_contains "the other networks are enabled again" "${calls}" "enable_network all"
assert_contains "and the config is saved" "${calls}" "save_config"
assert_file "the config file was written" "${STUB_CONF}"
assert_contains "with the network in it" "$(cat "${STUB_CONF}")" 'ssid="Home"'

heading "the passphrase is in no argument vector and no log"

calls="$(cat "${STUB_CALLS}")"
pass_calls="$(cat "${STUB_PASS_CALLS}")"
assert_not_contains "not in wpa_cli's arguments" "${calls}" "${GOOD_PASS}"
assert_not_contains "not in wpa_passphrase's arguments either" "${pass_calls}" "${GOOD_PASS}"
assert_not_contains "wpa_passphrase was not given a passphrase in argv at all" \
	"${pass_calls}" "ARGV-PASSPHRASE"
assert_contains "wpa_passphrase was given the SSID, which is not a secret" \
	"${pass_calls}" "Home"
# The other half of the same claim: it DID arrive, on stdin.
assert_eq "the passphrase reached wpa_passphrase on stdin" \
	"${GOOD_PASS}" "$(cat "${STUB_PASS_STDIN}")"
# And the file on the card holds the hash, not the words.
assert_not_contains "the saved config holds no plain passphrase" \
	"$(cat "${STUB_CONF}")" "${GOOD_PASS}"
assert_contains "it holds the derived key instead" "$(cat "${STUB_CONF}")" "${GOOD_PSK}"

heading "saved secure networks reconnect without creating an open duplicate"
: >"${STUB_CALLS}"
before_saved="$(cat "${STUB_STATE}/networks")"
out="$(sh "${WIFI}" join Home </dev/null 2>&1)"
assert_eq "saved secure reconnect succeeds" "0" "$?"
assert_contains "saved reconnect reports success" "${out}" "join ok"
assert_eq "saved credentials are unchanged" "${before_saved}" "$(cat "${STUB_STATE}/networks")"
assert_not_contains "no duplicate network is created" "$(cat "${STUB_CALLS}")" "add_network"
assert_not_contains "saved security is not overwritten" "$(cat "${STUB_CALLS}")" "key_mgmt NONE"
# A saved entry whose authentication now fails must remain available for retry.
printf '0\tHome\t%s\t\n' "${BAD_PSK}" >"${STUB_STATE}/networks"
: >"${STUB_CALLS}"
out="$(sh "${WIFI}" join Home </dev/null 2>&1)"
assert_ne "failed saved reconnect reports failure" "0" "$?"
assert_contains "saved network survives a failed attempt" "$(cat "${STUB_STATE}/networks")" "Home"
assert_not_contains "failed reconnect does not remove saved credentials" "$(cat "${STUB_CALLS}")" "remove_network"

heading "a wrong password says so, and leaves nothing behind"

reset_stub
if out="$(printf '%s' "${BAD_PASS}" | sh "${WIFI}" join 'Home' 2>&1)"; then
	fail "join reported success for a key the handshake refused"
else
	pass "join exits non-zero"
fi
assert_contains "and says it was the password" "${out}" "password was not accepted"
assert_contains "naming the network" "${out}" "Home"
calls="$(cat "${STUB_CALLS}")"
assert_contains "the half-configured network is removed" "${calls}" "remove_network 0"
assert_contains "the others are enabled again even on the failing path" \
	"${calls}" "enable_network all"
nets="$(cat "${STUB_STATE}/networks")"
assert_not_contains "so nothing is remembered that was never joined" "${nets}" "Home"
assert_not_contains "and the password is still in no argument vector" \
	"${calls}" "${BAD_PASS}"

heading "a password the tool will not take is refused before the radio is touched"

reset_stub
if out="$(printf 'short' | sh "${WIFI}" join 'Home' 2>&1)"; then
	fail "join accepted a five character passphrase"
else
	pass "join exits non-zero"
fi
assert_contains "and repeats wpa_passphrase's own reason" "${out}" "8..63"
assert_not_contains "no network was added for it" "$(cat "${STUB_CALLS}")" "add_network"

heading "an open network needs no passphrase"

reset_stub
if out="$(sh "${WIFI}" join 'The Cafe' </dev/null 2>&1)"; then
	pass "join succeeds with nothing on stdin"
else
	fail "join failed on an open network: ${out}"
fi
calls="$(cat "${STUB_CALLS}")"
assert_contains "and asks for key_mgmt NONE" "${calls}" "set_network 0 key_mgmt NONE"
assert_not_contains "no key is set" "${calls}" "psk"
assert_eq "wpa_passphrase was never run" "" "$(cat "${STUB_PASS_CALLS}")"

heading "a join that never completes is bounded and undone"

reset_stub
if out="$(STUB_NEVER_JOINS=1 printf '%s' "${GOOD_PASS}" |
	STUB_NEVER_JOINS=1 sh "${WIFI}" join 'Home' 2>&1)"; then
	fail "join reported success for a network it never associated with"
else
	pass "join exits non-zero"
fi
assert_contains "and says how long it waited" "${out}" "within 2s"
assert_contains "the network is removed again" "$(cat "${STUB_CALLS}")" "remove_network 0"

heading "a network that cannot be saved is not called a success"

reset_stub
if out="$(STUB_SAVE_FAILS=1 printf '%s' "${GOOD_PASS}" |
	STUB_SAVE_FAILS=1 sh "${WIFI}" join 'Home' 2>&1)"; then
	fail "join said ok for a network wpa_supplicant could not write down"
else
	pass "join exits non-zero"
fi
# The one mistake that makes every join look like it worked and then forgets
# it: a config file without update_config=1 in it.
assert_contains "and names update_config=1, which is the usual reason" \
	"${out}" "update_config=1"

heading "known, and forget"

reset_stub
printf '0\tHome\t%s\t\n1\tThe Cafe\tNONE\t\n' "${GOOD_PSK}" >"${STUB_STATE}/networks"
echo 2 >"${STUB_STATE}/nextid"

known="$(sh "${WIFI}" known)"
assert_contains "known lists the first" "${known}" "Home"
assert_contains "and the second" "${known}" "The Cafe"
assert_eq "one per line and nothing else" "2" "$(printf '%s\n' "${known}" | grep -c .)"

reset_stub
printf '0\tHome\t%s\t\n1\tThe Cafe\tNONE\t\n' "${GOOD_PSK}" >"${STUB_STATE}/networks"
if out="$(sh "${WIFI}" forget 'The Cafe' 2>&1)"; then
	pass "forget succeeds for a network the device remembers"
else
	fail "forget failed: ${out}"
fi
calls="$(cat "${STUB_CALLS}")"
assert_contains "it removes the right one, by id" "${calls}" "remove_network 1"
assert_contains "and saves the config" "${calls}" "save_config"
assert_not_contains "it did not remove the other one" "${calls}" "remove_network 0"

if out="$(sh "${WIFI}" forget 'Somewhere Else' 2>&1)"; then
	fail "forget succeeded for a network the device does not know"
else
	pass "forget exits non-zero for a network it does not know"
fi
assert_contains "and says which one" "${out}" "Somewhere Else"

heading "known works with the radio off, which is when the page needs it"

reset_stub
cat >"${STUB_CONF}" <<'CONF'
ctrl_interface=/var/run/wpa_supplicant
update_config=1

network={
	ssid="Home"
	psk=aaaa
}

network={
	ssid="The Cafe"
	key_mgmt=NONE
}
CONF
known="$(STUB_DEAF=1 sh "${WIFI}" known)"
assert_contains "the config file answers when the socket cannot" "${known}" "Home"
assert_contains "both of them" "${known}" "The Cafe"

heading "status answers, and keeps answering with nothing running"

reset_stub
printf '0\tHome\t%s\t\n' "${GOOD_PSK}" >"${STUB_STATE}/networks"
echo COMPLETED >"${STUB_STATE}/state"
printf 'Home\n' >"${STUB_STATE}/current"
st="$(sh "${WIFI}" status)"
assert_contains "the switch, which is absent and says so" "${st}" "switch${TAB}absent"
assert_contains "the radio" "${st}" "radio${TAB}unloaded"
assert_contains "the supplicant" "${st}" "supplicant${TAB}running"
assert_contains "the association state" "${st}" "state${TAB}COMPLETED"
assert_contains "the network" "${st}" "ssid${TAB}Home"

assert_contains "live RSSI is reported" "${st}" "signal${TAB}-42"
before_saved="$(cat "${STUB_STATE}/networks")"
sh "${WIFI}" disconnect >/dev/null
assert_eq "disconnect leaves association" "$(cat "${STUB_STATE}/state")" "DISCONNECTED"
assert_eq "disconnect preserves saved credentials" "$(cat "${STUB_STATE}/networks")" "${before_saved}"
STUB_DISCONNECT_FAIL=1 sh "${WIFI}" disconnect >/dev/null 2>&1
assert_eq "failed disconnect reports failure" "$?" "1"
STUB_DISCONNECT_EXIT=1 sh "${WIFI}" disconnect >/dev/null 2>&1
assert_eq "transport disconnect failure is not success" "$?" "1"

# A stopped supplicant is a state to draw, not an error: half a status is worse
# than none.
st="$(STUB_DEAF=1 sh "${WIFI}" status)"
status=$?
assert_eq "status still exits 0 with nothing running" "0" "${status}"
assert_contains "and says the supplicant is stopped" "${st}" "supplicant${TAB}stopped"
assert_contains "with the other fields still there" "${st}" "state${TAB}-"

# The radio reads "loaded" from the module list, whichever driver this kernel
# wants: the mainline module, since the container is not Kobo's 4.1.15.
printf 'rtw88_8723ds 12345 0 - Live 0x0\n' >"${work}/proc-modules"
st="$(sh "${WIFI}" status)"
assert_contains "a loaded module is seen" "${st}" "radio${TAB}loaded"
: >"${work}/proc-modules"

heading "on and off write the switch and drive the init script"

reset_stub
: >"${INIT_CALLS}"
out="$(sh "${WIFI}" on 2>&1)"
status=$?
assert_eq "on succeeds when the supplicant answers" "0" "${status}"
assert_file "the switch file exists" "${LIBRA2_WIFI_SWITCH}"
assert_eq "and says on, one word on one line" "on" "$(cat "${LIBRA2_WIFI_SWITCH}")"
assert_contains "the init script was started" "$(cat "${INIT_CALLS}")" "start"
if [ -e "${LIBRA2_WIFI_SWITCH}.new" ]; then
	fail "the temporary file was left behind, so a reader can see a half written switch"
else
	pass "no temporary file left behind"
fi

: >"${INIT_CALLS}"
out="$(sh "${WIFI}" off 2>&1)"
status=$?
assert_eq "off succeeds" "0" "${status}"
assert_eq "the switch says off" "off" "$(cat "${LIBRA2_WIFI_SWITCH}")"
assert_contains "the init script was stopped" "$(cat "${INIT_CALLS}")" "stop"

STUB_INIT_EXIT=1 sh "${WIFI}" off >/dev/null 2>&1
assert_eq "failed stop is not reported as success" "$?" "1"
STUB_INIT_EXIT=1 sh "${WIFI}" on >/dev/null 2>&1
assert_eq "failed start is not hidden by an answering supplicant" "$?" "1"
printf 'rtw88_8723ds 12345 0 - Live 0x0\n' >"${work}/proc-modules"
out="$(sh "${WIFI}" off 2>&1)"
assert_eq "a surviving radio module makes off fail" "$?" "1"
assert_contains "incomplete shutdown explains the problem" "${out}" "did not turn off completely"
assert_eq "the requested off switch is retained for next boot" "$(cat "${LIBRA2_WIFI_SWITCH}")" "off"
: >"${work}/proc-modules"
mkdir "${work}/sys-net/wlan0"
sh "${WIFI}" off >/dev/null 2>&1
assert_eq "a surviving interface also makes off fail" "$?" "1"
rmdir "${work}/sys-net/wlan0"
assert_ok "off succeeds again once the radio is actually gone" sh "${WIFI}" off

st="$(sh "${WIFI}" status)"
assert_contains "status reads the switch back" "${st}" "switch${TAB}off"

# A switch file nobody can explain is reported, not rewritten and not guessed
# at, exactly as the Bluetooth one is.
printf 'maybe\n' >"${LIBRA2_WIFI_SWITCH}"
st="$(sh "${WIFI}" status)"
assert_contains "a switch file that is neither word reads as unknown" "${st}" \
	"switch${TAB}unknown"
assert_eq "and is left exactly as it was found" "maybe" "$(cat "${LIBRA2_WIFI_SWITCH}")"
rm -f "${LIBRA2_WIFI_SWITCH}"

# "on" is refused outright when there is no client to carry it out, and the
# switch is NOT written: an image with no wpa_cli would otherwise persist an
# intention nothing can act on and retry it at every boot. "off" is the safe
# word and must work anywhere.
if LIBRA2_WIFI_CLI="${work}/bin/no-such-client" sh "${WIFI}" on >/dev/null 2>&1; then
	fail "on succeeded with no client"
else
	pass "on with no client exits non-zero"
fi
if [ -e "${LIBRA2_WIFI_SWITCH}" ]; then
	fail "it wrote the switch anyway, so the next boot would try to start nothing"
else
	pass "and wrote no switch file"
fi
assert_ok "off works with no client at all" \
	env LIBRA2_WIFI_CLI="${work}/bin/no-such-client" sh "${WIFI}" off
assert_eq "and the switch says off" "off" "$(cat "${LIBRA2_WIFI_SWITCH}")"
rm -f "${LIBRA2_WIFI_SWITCH}"

heading "a storage failure is readable and preserves the saved switch"
printf 'off\n' >"${LIBRA2_WIFI_SWITCH}"
mkdir "${LIBRA2_WIFI_SWITCH}.new"
out="$(sh "${WIFI}" on 2>&1)"
assert_ne "a failed write refuses the radio change" "0" "$?"
assert_eq "the old switch survives" "off" "$(cat "${LIBRA2_WIFI_SWITCH}")"
assert_eq "no shell filename or line number leaks onto the screen" \
    "libra2-wifi: Wi-Fi settings could not be saved. Check the device storage, then try again." "${out}"
rmdir "${LIBRA2_WIFI_SWITCH}.new"
rm "${LIBRA2_WIFI_SWITCH}"

heading "it refuses what it cannot do, with a reason"

reset_stub
assert_refuses "no subcommand" sh "${WIFI}"
assert_refuses "a subcommand it does not have" sh "${WIFI}" wibble
assert_refuses "join with no network name" sh "${WIFI}" join
assert_refuses "forget with no network name" sh "${WIFI}" forget
# An SSID that is really a flag would reach wpa_cli's own option parser.
assert_refuses "a network name that is really an option" sh "${WIFI}" join --help
assert_refuses "the same for forget" sh "${WIFI}" forget -i

out="$(STUB_DEAF=1 sh "${WIFI}" scan 2>&1)"
status=$?
assert_ne "scan with no supplicant exits non-zero" "0" "${status}"
assert_contains "and says what to do about it" "${out}" "libra2-wifi on"

out="$(LIBRA2_WIFI_LAYOUT="${work}/no-such-layout.conf" sh "${WIFI}" status 2>&1)"
status=$?
assert_ne "with no layout.conf it exits non-zero" "0" "${status}"
assert_contains "and says which file it wanted" "${out}" "no-such-layout.conf"

heading "S40libra2-wifi: the switch decides, and the old rule still holds"

s40="$(cat "${S40}")"
assert_contains "the switch is built from layout.conf" "${s40}" \
	'WIFI_SWITCH="${WIFI_DIR}/${WIFI_SWITCH_NAME}"'
assert_contains "start reads it first" "${s40}" 'case "$(switch_state)" in'
assert_contains "off leaves the radio alone" "${s40}" \
	'say "the WiFi switch is off, leaving the radio alone"'
assert_contains "a switch that is neither word is read as off" "${s40}" \
	"says neither on nor off"
assert_contains "with no switch at all, a config is still enough" "${s40}" \
	'no switch file, and ${WPA_CONF} is there'
assert_contains "and with neither, nothing is touched" "${s40}" \
	"no switch and no \${WPA_CONF}, leaving the radio alone"
assert_contains "the switch on writes a config if there is none" "${s40}" "ensure_conf"
# The one line that makes a network the page joins survivable.
assert_contains "and that config carries update_config=1" "${s40}" \
	'echo "update_config=1"'
assert_contains "written to a neighbour and renamed" "${s40}" \
	'mv "${WPA_CONF}.new" "${WPA_CONF}"'

# rcS runs start() directly, so a non-zero return is a boot that stops halfway
# with no console to say so. This is the same guard tests/45 keeps.
start_body="$(awk '/^start\(\) \{/{f=1} f{print} /^\}/{if(f)exit}' <<<"${s40}")"
if grep -qE '^[[:space:]]*return 1$' <<<"${start_body}"; then
	fail "start() can return non-zero and stop the boot sequence"
else
	pass "start() still always returns success"
fi

# Idle shutdown uses the same serialized, verified off path as a user command.
printf 'sentinel\n' >"${LIBRA2_WIFI_ACTIVITY}"
sh "${WIFI}" known >/dev/null
assert_eq "known networks do not renew idle grace" sentinel "$(cat "${LIBRA2_WIFI_ACTIVITY}")"
cat >"${work}/bin/radio-probe" <<'PROBE'
#!/bin/sh
exit "${PROBE_STATUS:-0}"
PROBE
chmod +x "${work}/bin/radio-probe"
export LIBRA2_RADIOD="${work}/bin/radio-probe"
if PROBE_STATUS=1 sh "${WIFI}" idle-off >/dev/null 2>&1; then
 fail "active network work must prevent idle off"
else
 pass "active network work prevents idle off"
fi
printf 'off\n' >"${LIBRA2_WIFI_SWITCH}"
: >"${LIBRA2_WIFI_PROC_MODULES}"
rmdir "${LIBRA2_WIFI_SYS_NET}/wlan0" 2>/dev/null || true
if sh "${WIFI}" idle-off >/dev/null 2>&1; then
 pass "idle off uses the verified shutdown path"
else
 fail "idle off uses the verified shutdown path"
fi
if (
 flock -x 9
 sh "${WIFI}" idle-off >/dev/null 2>&1
) 9>"${LIBRA2_WIFI_LOCK}"; then
 fail "an existing Wi-Fi operation must exclude idle shutdown"
else
 pass "an existing Wi-Fi operation excludes idle shutdown"
fi

finish

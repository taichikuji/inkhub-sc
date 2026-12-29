#!/usr/bin/env bash
#
# /usr/sbin/libra2-weather is the only thing on the device that opens a socket,
# and the launcher draws whatever it finds in the two files it writes. So the
# ways it can go wrong are all silent ones: writing a captive portal's login
# page over a good forecast, half a file caught by a reader woken mid-write, a
# location it only half read, or a signal sent for a reading that has not
# changed - which on this panel is a full-screen flash for nothing.
#
# None of that can be asserted about as text, so the script is DRIVEN, against
# a tree this file builds and a curl it writes itself. Every path through it is
# exercised with no network anywhere in sight, which is also the only way it
# could be exercised on the development unit: that unit's radio is dead silicon
# (DEVIATIONS 228).
#
# It is driveable because it takes every root from the environment, the same
# way S15libra2-cpufreq and koreader-launch.sh do and for the same reason.
# None of those overrides exists on the device.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

script="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/usr/sbin/libra2-weather"
# Round 50 made the launcher a workspace and moved both of these into the
# libra2-ui crate; this file was still looking for them where they used to be,
# so every assertion that needed a fixture body or the launcher's own renderer
# had been failing since. Round 67 repaired the two paths, which is the only
# reason the new assertions below can mean anything.
fixtures="${REPO}/mainline/src/libra2-launcher2/libra2-ui/fixtures"

heading "the fetcher is where the overlay puts it, and it is executable"

assert_file "the fetcher exists" "${script}"
[ -f "${script}" ] || {
	finish
	exit
}
if [ -x "${script}" ]; then
	pass "it is executable, so the overlay carries the bit"
else
	fail "the fetcher is not executable - crond would find nothing to run"
fi

heading "crond is pointed somewhere that survives a boot"

# The trap this pins: /var/spool is a symlink to /tmp on this rootfs and /tmp
# is a tmpfs, so busybox crond's DEFAULT table directory is wiped before crond
# ever starts. A table shipped there would look installed and would never run.
crond_default="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/default/crond"
crontab="${REPO}/br2-external/board/kobo/libra2/rootfs-overlay/etc/crontabs/root"
assert_file "there is a crond default file" "${crond_default}"
assert_file "there is a root crontab" "${crontab}"
assert_contains "crond is told to read /etc/crontabs" \
	"$(cat "${crond_default}" 2>/dev/null || true)" 'CROND_ARGS="-c /etc/crontabs"'
# The SETTING, not the file: the comment beside it names the path it is
# avoiding, on purpose, so that the next person reads the trap rather than
# rediscovering it.
assert_not_contains "and the table is not under /var/spool, which is a tmpfs" \
	"$(grep '^CROND_ARGS=' "${crond_default}" 2>/dev/null || true)" "/var/spool"
assert_contains "the table runs the fetcher" \
	"$(cat "${crontab}" 2>/dev/null || true)" "/usr/sbin/libra2-weather fetch"
assert_contains "every half hour" \
	"$(cat "${crontab}" 2>/dev/null || true)" "*/30 * * * *"

heading "the rootfs is configured to be able to fetch anything at all"

defconfig="$(cat "${REPO}/br2-external/configs/kobo_libra2_defconfig" 2>/dev/null || true)"
assert_contains "curl is in the image" "${defconfig}" "BR2_PACKAGE_LIBCURL_CURL=y"
# The one that is easy to leave out and impossible to notice until an HTTPS
# fetch fails in the field: with no trust store every fetch fails, and the cure
# everybody reaches for is --insecure.
assert_contains "and so is a trust store" "${defconfig}" "BR2_PACKAGE_CA_CERTIFICATES=y"
# wolfssl is "depends on !BR2_STATIC_LIBS" and this rootfs is static, and the
# other two are megabytes on a 256 MiB partition. If this ever changes, it
# should change on purpose.
assert_contains "with the small TLS back end a static musl rootfs can use" \
	"${defconfig}" "BR2_PACKAGE_LIBCURL_MBEDTLS=y"
# Comments stripped first: the note beside the trust store names the flag it
# exists to avoid, on purpose, so that the next person reads the argument
# rather than rediscovering it. What must never appear is a LINE OF CODE
# carrying it.
assert_not_contains "and curl is never called with --insecure" \
	"$(sed 's/#.*$//' "${script}")" "--insecure"

# ---------------------------------------------------------------------------
# The rig: a tree with a home.conf, a state directory, a /proc/net/route and a
# curl that is a shell script.
# ---------------------------------------------------------------------------

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

# A stub curl that records exactly what it was asked and answers with whatever
# it has been told to answer with. Two files drive it: one holding the body to
# write, one holding the exit code.
make_curl() {
	cat >"${work}/curl" <<'STUB'
#!/bin/sh
# The stub curl. Records its whole argument list, then either writes the body
# it has been given to --output or fails with the code it has been given.
out=""
prev=""
for a in "$@"; do
	if [ "${prev}" = "--output" ]; then
		out="${a}"
	fi
	prev="${a}"
done
printf '%s\n' "$*" >>"${CURL_LOG}"
code=$(cat "${CURL_CODE}" 2>/dev/null || echo 0)
if [ "${code}" != "0" ]; then
	echo "curl: (${code}) stub failure" >&2
	exit "${code}"
fi
if [ -n "${out}" ] && [ -f "${CURL_BODY}" ]; then
	cat "${CURL_BODY}" >"${out}"
fi
exit 0
STUB
	chmod +x "${work}/curl"
}
make_curl

# A default route, and one without.
mkdir -p "${work}/net"
cat >"${work}/net/route-up" <<'EOF'
Iface	Destination	Gateway 	Flags	RefCnt	Use	Metric	Mask		MTU	Window	IRTT
wlan0	00000000	0102A8C0	0003	0	0	0	00000000	0	0	0
wlan0	0002A8C0	00000000	0001	0	0	0	00FFFFFF	0	0	0
EOF
cat >"${work}/net/route-down" <<'EOF'
Iface	Destination	Gateway 	Flags	RefCnt	Use	Metric	Mask		MTU	Window	IRTT
usb0	0002A8C0	00000000	0001	0	0	0	00FFFFFF	0	0	0
EOF

mkdir -p "${work}/state" "${work}/card"
# A stand-in trust store. The fetcher refuses to fetch without one, which is
# the whole point of the block below.
printf -- '-----BEGIN CERTIFICATE-----\n' >"${work}/ca-certificates.crt"
cat >"${work}/card/home.conf" <<'EOF'
reader=koreader
terminal=terminal
widget=battery
weather-place=Waddesdon
weather-lat=51.8450
weather-lon=-0.9430
weather-units=metric
EOF

# A synthetic /proc, with a cmdline that is NUL separated exactly as the kernel
# writes it, and the pid is this shell's own - so the kill the fetcher does is
# a real one and it lands somewhere harmless. SIGUSR1's DEFAULT disposition
# terminates the process, so the trap goes on here, in the rig, and stays on
# for the whole file: taking it off again after one block is how this test
# first killed itself three sections later.
mkdir -p "${work}/proc/$$"
printf '/usr/bin/libra2-launcher2\0' >"${work}/proc/$$/cmdline"
signalled=0
trap 'signalled=$((signalled + 1))' USR1

export CURL_LOG="${work}/curl.log"
export CURL_BODY="${work}/body"
export CURL_CODE="${work}/code"
: >"${CURL_LOG}"
echo 0 >"${CURL_CODE}"
cp "${fixtures}/open-meteo-forecast.json" "${CURL_BODY}"

# run ROUTE ARGS... - the fetcher, against this rig.
run() {
	local route="$1"
	shift
	LIBRA2_WEATHER_LAYOUT=/nonexistent \
		LIBRA2_WEATHER_HOME="${work}/card/home.conf" \
		LIBRA2_WEATHER_STATE="${work}/state" \
		LIBRA2_WEATHER_ROUTE="${work}/net/${route}" \
		LIBRA2_WEATHER_PROC="${work}/proc" \
		LIBRA2_WEATHER_CURL="${work}/curl" \
		LIBRA2_WEATHER_NOW=1000000 \
		LIBRA2_WEATHER_CA_BUNDLE="${work}/ca-certificates.crt" \
		LIBRA2_WEATHER_WIFI="${work}/libra2-wifi" \
		LIBRA2_WEATHER_WIFI_IDLED="${work}/wifi-idled" \
		LIBRA2_WEATHER_BORROWED="${work}/weather-borrowed" \
		LIBRA2_WEATHER_IDLE_WORK="${work}/no-idle-work" \
		LIBRA2_WEATHER_ROUTE_WAIT=2 \
		sh "${script}" "$@" 2>&1
}

# A stub libra2-wifi: records each call, and on borrow brings the route up the
# way a radio coming back would (the route-dyn file becomes route-up).
cat >"${work}/libra2-wifi" <<'STUB'
#!/bin/sh
echo "$*" >>"${WIFI_LOG}"
case "$1" in
borrow) cp "${ROUTE_UP}" "${ROUTE_DYN}"; echo borrowed ;;
idle-off) cp "${ROUTE_DOWN}" "${ROUTE_DYN}" ;;
esac
STUB
chmod +x "${work}/libra2-wifi"
export WIFI_LOG="${work}/wifi.log"
export ROUTE_UP="${work}/net/route-up" ROUTE_DOWN="${work}/net/route-down" ROUTE_DYN="${work}/net/route-dyn"

heading "it reads the file the launcher actually writes"

# TWO PROGRAMS, ONE FILE, and this is the only place the agreement between
# them can be checked. src/prefs.rs renders home.conf in Rust and this script
# reads it with sed, so a key renamed on either side is a weather cell that
# silently stops fetching - the launcher would still show the place, because
# it has its own copy in memory, and only the age would creep up.
#
# The heredoc below is prefs.rs's render() output verbatim, comment block
# included, because the comment block is the part a naive parser trips on.
cat >"${work}/card/rendered.conf" <<'EOF'
# libra2-linux home screen, written by the launcher.
# Safe to edit here: this file is read at every launcher start.
#
# reader/terminal name an app by its DIRECTORY under /apps or
# /apps-user, not by the label on its tile. Leave one empty and
# the launcher picks a suitable installed app for that cell.
# widget is battery or storage.
#
# The weather cell asks about weather-lat and weather-lon, in
# decimal degrees, and calls the answer weather-place. All three
# or none: two of them is no location at all. weather-units is
# metric or imperial.
reader=koreader
terminal=terminal
widget=battery
weather-place=Waddesdon
weather-lat=51.8450
weather-lon=-0.9430
weather-units=metric
EOF
: >"${CURL_LOG}"
out="$(LIBRA2_WEATHER_LAYOUT=/nonexistent \
	LIBRA2_WEATHER_HOME="${work}/card/rendered.conf" \
	LIBRA2_WEATHER_STATE="${work}/state" \
	LIBRA2_WEATHER_ROUTE="${work}/net/route-up" \
	LIBRA2_WEATHER_PROC="${work}/proc" \
	LIBRA2_WEATHER_CURL="${work}/curl" \
	LIBRA2_WEATHER_CA_BUNDLE="${work}/ca-certificates.crt" \
	sh "${script}" fetch 2>&1)"
asked="$(cat "${CURL_LOG}")"
assert_contains "the comment block does not confuse the coordinates" "${asked}" \
	"latitude=51.8450"
assert_contains "nor the longitude" "${asked}" "longitude=-0.9430"
assert_contains "and the place is read for the log line" "${out}" "Waddesdon"

# And the other end of the same agreement: the keys this script greps for are
# the keys the launcher writes.
prefs_rs="$(cat "${REPO}/mainline/src/libra2-launcher2/libra2-ui/src/prefs.rs" 2>/dev/null || true)"
for key in weather-place weather-lat weather-lon; do
	assert_contains "prefs.rs writes ${key}" "${prefs_rs}" "${key}={"
	assert_contains "and the fetcher reads ${key}" "$(cat "${script}")" \
		"conf_value ${key}"
done
# weather-units is the one key that stays on the launcher's side of the file,
# and that is a design decision rather than an omission: Open-Meteo answers in
# Celsius whatever is asked, the scale is arithmetic in src/weather.rs, and
# fetching again because somebody switched to Fahrenheit would be a network
# round trip and a full-panel repaint for a division.
assert_contains "prefs.rs writes weather-units" "${prefs_rs}" "weather-units={"
assert_not_contains "and the fetcher deliberately does not read it" \
	"$(sed 's/#.*$//' "${script}")" "weather-units"

heading "a fetch with a default route asks the right question"

: >"${CURL_LOG}"
out="$(run route-up fetch)"
status=$?
assert_eq "it succeeds" "0" "${status}"
asked="$(cat "${CURL_LOG}")"
assert_contains "it asks Open-Meteo's forecast endpoint" "${asked}" \
	"https://api.open-meteo.com/v1/forecast"
assert_contains "for the latitude in home.conf" "${asked}" "latitude=51.8450"
assert_contains "and the longitude" "${asked}" "longitude=-0.9430"
# The parameter set transcribed from joan-dashboard. Each of these feeds
# something the launcher draws, and a silently dropped one is an empty row on
# the Weather page rather than an error anywhere.
assert_contains "the current conditions the cell shows" "${asked}" \
	"current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m"
assert_contains "the daily arrays the page's rows are" "${asked}" \
	"daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset"
# timezone=auto is what makes "Today" mean the reader's today rather than
# UTC's, which matters most to the reader furthest from UTC.
assert_contains "in the reader's own timezone" "${asked}" "timezone=auto"
assert_contains "today and five more" "${asked}" "forecast_days=6"
assert_contains "with a timeout, so a crond run cannot hang for ever" "${asked}" \
	"--max-time 20"
assert_contains "and it refuses an HTTP error rather than saving the body" "${asked}" \
	"--fail"

heading "and it names the trust store, because curl does not know where it is"

# THE FAULT THIS BLOCK EXISTS FOR, and it would have shipped.
#
# Buildroot's package/libcurl/libcurl.mk gives curl a default CA location for
# three of its four TLS back ends and NOT for mbedtls, which is the one this
# static musl rootfs has to use. MEASURED on the built tree: curl_config.h
# leaves CURL_CA_BUNDLE, CURL_CA_PATH and CURL_CA_FALLBACK all #undef. Such a
# curl fails every HTTPS fetch with a certificate error, and the cure everybody
# reaches for at that point is --insecure.
assert_contains "curl is given the bundle explicitly" "${asked}" 	"--cacert ${work}/ca-certificates.crt"
assert_contains "which is where ca-certificates puts it on the device" 	"$(cat "${script}")" "/etc/ssl/certs/ca-certificates.crt"

: >"${CURL_LOG}"
out="$(LIBRA2_WEATHER_LAYOUT=/nonexistent 	LIBRA2_WEATHER_HOME="${work}/card/home.conf" 	LIBRA2_WEATHER_STATE="${work}/state" 	LIBRA2_WEATHER_ROUTE="${work}/net/route-up" 	LIBRA2_WEATHER_PROC="${work}/proc" 	LIBRA2_WEATHER_CURL="${work}/curl" 	LIBRA2_WEATHER_CA_BUNDLE="${work}/no-such-bundle.crt" 	sh "${script}" fetch 2>&1)"
status=$?
assert_ne "with no trust store it refuses to fetch at all" "0" "${status}"
assert_contains "and says what is missing" "${out}" "no trust store at"
assert_eq "curl is never run without one" "" "$(cat "${CURL_LOG}")"

heading "and what it writes is what the launcher reads"

assert_file "the forecast is on disk" "${work}/state/weather.json"
assert_file "and so is a stamp" "${work}/state/weather.stamp"
if cmp -s "${fixtures}/open-meteo-forecast.json" "${work}/state/weather.json"; then
	pass "the response is stored RAW, byte for byte"
else
	fail "the stored forecast is not the response that came back"
fi
assert_eq "the stamp is when it was fetched" "1000000" \
	"$(cat "${work}/state/weather.stamp")"
# Nothing may be left behind mid-rename: a reader woken by the signal must not
# be able to open a half-written file.
if [ -e "${work}/state/weather.json.new" ] || [ -e "${work}/state/weather.stamp.new" ]; then
	fail "a .new file survived the write - the rename is not doing its job"
else
	pass "no half-written file is left behind"
fi

heading "a response that is not one leaves the last forecast alone"

# The case this exists for: a captive portal answering every request with its
# own login page, with a 200 in front of it.
printf '<html><body>Sign in to use this network</body></html>\n' >"${CURL_BODY}"
out="$(run route-up fetch)"
status=$?
assert_ne "it fails rather than saving that" "0" "${status}"
assert_contains "and says so" "${out}" "not a response"
if cmp -s "${fixtures}/open-meteo-forecast.json" "${work}/state/weather.json"; then
	pass "the forecast that was there is still there"
else
	fail "a login page was written over a good forecast"
fi
cp "${fixtures}/open-meteo-forecast.json" "${CURL_BODY}"

heading "a fetch that fails is loud and changes nothing"

echo 7 >"${CURL_CODE}"
out="$(run route-up fetch)"
status=$?
assert_ne "it fails" "0" "${status}"
assert_contains "and says the forecast could not be fetched" "${out}" \
	"could not be fetched"
assert_eq "the old stamp is untouched" "1000000" \
	"$(cat "${work}/state/weather.stamp")"
echo 0 >"${CURL_CODE}"

heading "with no default route it asks nothing at all"

: >"${CURL_LOG}"
out="$(run route-down fetch)"
status=$?
assert_eq "it is not an error, it is a device that is not on a network" "0" "${status}"
assert_contains "and it says why" "${out}" "no default route"
assert_eq "curl was never run" "" "$(cat "${CURL_LOG}")"

heading "an idled radio is borrowed once an hour for the forecast, then given back"

# 23 September 2026: with the radio idled off between uses the weather froze.
: >"${CURL_LOG}"; : >"${WIFI_LOG}"
cp "${work}/net/route-down" "${work}/net/route-dyn"
rm -f "${work}/weather-borrowed"
: >"${work}/wifi-idled"
out="$(run route-dyn fetch)"
assert_eq "it borrowed the radio, then gave it back with idle-off" \
	"borrow idle-off" "$(tr '\n' ' ' <"${WIFI_LOG}" | sed 's/ $//')"
assert_contains "and it said so" "${out}" "borrowed the idled radio"
assert_contains "the forecast was asked for with the borrowed route" "$(cat "${CURL_LOG}")" "latitude="
assert_eq "the borrow is stamped with the time" "1000000" "$(cat "${work}/weather-borrowed")"

heading "within the hour it does not borrow again"
: >"${CURL_LOG}"; : >"${WIFI_LOG}"
cp "${work}/net/route-down" "${work}/net/route-dyn"
out="$(run route-dyn fetch)"
assert_eq "the radio was left alone" "" "$(cat "${WIFI_LOG}")"
assert_contains "and nothing was asked" "${out}" "no default route"
assert_eq "curl was never run" "" "$(cat "${CURL_LOG}")"

heading "a radio that was not idled off is never borrowed"
# The reader's own Wi-Fi off leaves no idled marker, so it is never overruled.
rm -f "${work}/wifi-idled" "${work}/weather-borrowed"
: >"${CURL_LOG}"; : >"${WIFI_LOG}"
out="$(run route-dyn fetch)"
assert_eq "no borrow without the idled marker" "" "$(cat "${WIFI_LOG}")"
assert_eq "and curl was never run" "" "$(cat "${CURL_LOG}")"

heading "with no location set it asks nothing either"

: >"${CURL_LOG}"
cat >"${work}/card/half.conf" <<'EOF'
reader=koreader
weather-place=Waddesdon
EOF
out="$(LIBRA2_WEATHER_LAYOUT=/nonexistent \
	LIBRA2_WEATHER_HOME="${work}/card/half.conf" \
	LIBRA2_WEATHER_STATE="${work}/state" \
	LIBRA2_WEATHER_ROUTE="${work}/net/route-up" \
	LIBRA2_WEATHER_PROC="${work}/proc" \
	LIBRA2_WEATHER_CURL="${work}/curl" \
	sh "${script}" fetch 2>&1)"
status=$?
# HALF a location is no location, which is the same answer prefs.rs gives: a
# name with no coordinates would otherwise be fetched for the middle of the
# Atlantic and drawn under the reader's own town's name.
assert_eq "a name with no coordinates is not a location" "0" "${status}"
assert_contains "and it says so" "${out}" "no location set"
assert_eq "curl was never run" "" "$(cat "${CURL_LOG}")"

heading "the signal is sent when the forecast changed, and not when it did not"

# A different response from the one on disk: today one degree warmer.
sed 's/"temperature_2m":14.9/"temperature_2m":15.9/' \
	"${fixtures}/open-meteo-forecast.json" >"${CURL_BODY}"
signalled=0
out="$(run route-up fetch)"
# The kill happens in a child, so give the signal a moment to be delivered to
# this shell before it is counted.
sleep 0.2
assert_eq "a new forecast tells the launcher" "1" "${signalled}"
assert_contains "and says which place it is for" "${out}" "new forecast for Waddesdon"

# The same bytes again. SIGUSR1 means "the panel is not where you left it", so
# the launcher answers it with a whole-frame repaint, which on this panel is a
# visible flash. A fetch that came back with what was already on disk has
# nothing to show and must not cost one.
#
# ROUND 67: nor a write. The 17 KB body was copied and renamed on every fetch,
# changed or not, 48 times a day on the card - so the inode of weather.json is
# taken either side of an unchanged fetch, which is the only way to tell a file
# that was left alone from one that was replaced with itself.
before_inode="$(stat -c %i "${work}/state/weather.json")"
before_stamp="$(stat -c %i "${work}/state/weather.stamp")"
signalled=0
out="$(run route-up fetch)"
sleep 0.2
assert_eq "an unchanged forecast does not" "0" "${signalled}"
assert_contains "and says so" "${out}" "has not changed"
assert_eq "and the forecast on disk was not rewritten with itself" \
	"${before_inode}" "$(stat -c %i "${work}/state/weather.json")"
# It is still current, though, so the stamp moves.
assert_eq "but the stamp still moves, because the reading is current" "1000000" \
	"$(cat "${work}/state/weather.stamp")"
# And that one really is written and renamed, unchanged body or not: the
# launcher reads the stamp's CONTENTS rather than its mtime, so freshness has
# to keep meaning "when we last asked".
assert_ne "the stamp is written and renamed on every fetch" \
	"${before_stamp}" "$(stat -c %i "${work}/state/weather.stamp")"
if [ -e "${work}/state/weather.json.new" ]; then
	fail "the unchanged fetch left a temporary body behind"
else
	pass "and no temporary body was written at all"
fi

# AND A CHANGED FORECAST STILL LANDS, which is what keeps the assertion above
# honest: it must be the bytes deciding, not the write being gone.
sed 's/"temperature_2m":14.9/"temperature_2m":16.9/' \
	"${fixtures}/open-meteo-forecast.json" >"${CURL_BODY}"
before_inode="$(stat -c %i "${work}/state/weather.json")"
signalled=0
out="$(run route-up fetch)"
sleep 0.2
assert_eq "a moved forecast signals again" "1" "${signalled}"
assert_ne "and the file on disk really was replaced" \
	"${before_inode}" "$(stat -c %i "${work}/state/weather.json")"
assert_contains "and it is the new reading that is on disk" \
	"$(cat "${work}/state/weather.json")" '"temperature_2m":16.9'

# AND THE SERVER'S OWN NOISE IS NOT A CHANGE. Every answer carries the time
# the server took to make it ("generationtime_ms"), different on every
# request, so a byte comparison of two identical forecasts never said
# unchanged: the bench found the whole unchanged path dead against the live
# endpoint, and a signal plus a whole-panel repaint going out every half
# hour for a forecast that had not moved. The same reading with a different
# generation time must count as the same reading.
sed 's/"generationtime_ms":[^,}]*/"generationtime_ms":9.999/' \
	"${work}/state/weather.json" >"${CURL_BODY}"
before_inode="$(stat -c %i "${work}/state/weather.json")"
signalled=0
out="$(run route-up fetch)"
sleep 0.2
assert_eq "a forecast that differs only in generation time does not signal" \
	"0" "${signalled}"
assert_contains "and is said not to have changed" "${out}" "has not changed"
assert_eq "and the file on disk was left alone" \
	"${before_inode}" "$(stat -c %i "${work}/state/weather.json")"

# Back to the body the sections below expect to find on disk.
cp "${fixtures}/open-meteo-forecast.json" "${CURL_BODY}"

heading "a place search asks the geocoder and never signals"

: >"${CURL_LOG}"
cp "${fixtures}/open-meteo-geocoding.json" "${CURL_BODY}"
signalled=0
out="$(run route-up geocode "Cambridge")"
status=$?
sleep 0.2
assert_eq "it succeeds" "0" "${status}"
asked="$(cat "${CURL_LOG}")"
assert_contains "it asks the geocoding endpoint" "${asked}" \
	"https://geocoding-api.open-meteo.com/v1/search"
assert_contains "for the name that was typed" "${asked}" "name=Cambridge"
assert_contains "and at most six of them, which is what fits on the page" \
	"${asked}" "count=6"
# --data-urlencode with --get is what percent-encodes the name, so a town with
# a space or an accent in it is asked about correctly and this script needs no
# encoder of its own.
assert_contains "percent-encoded by curl rather than by hand" "${asked}" \
	"--data-urlencode"
assert_file "the place list is on disk" "${work}/state/geocode.json"
if cmp -s "${fixtures}/open-meteo-geocoding.json" "${work}/state/geocode.json"; then
	pass "stored raw, like the forecast"
else
	fail "the stored place list is not what came back"
fi
# The launcher started this one itself and watches the child for it, so a
# signal here would be a full-panel flash for a list that is drawn on the next
# frame anyway.
assert_eq "a search does not signal the launcher" "0" "${signalled}"

heading "a name with a space in it survives the trip"

: >"${CURL_LOG}"
out="$(run route-up geocode "Newcastle upon Tyne")"
assert_contains "the whole name reaches curl as one parameter" \
	"$(cat "${CURL_LOG}")" "name=Newcastle upon Tyne"

heading "--fixture is the dev unit's whole path, and it asks nothing"

: >"${CURL_LOG}"
rm -f "${work}/state/weather.json" "${work}/state/weather.stamp"
out="$(run route-down fetch --fixture "${fixtures}/open-meteo-forecast.json")"
status=$?
# Note the route: DOWN. --fixture exists because the development unit cannot
# reach a network at all, so it has to work with no route as well as no curl.
assert_eq "it works with no route at all" "0" "${status}"
assert_eq "and never runs curl" "" "$(cat "${CURL_LOG}")"
if cmp -s "${fixtures}/open-meteo-forecast.json" "${work}/state/weather.json"; then
	pass "the fixture lands exactly where a fetch would have put it"
else
	fail "--fixture did not write the forecast"
fi

out="$(run route-down fetch --fixture "${work}/nothing-here.json" 2>&1)"
status=$?
assert_ne "a fixture that is not there is an error" "0" "${status}"
assert_contains "and says which one" "${out}" "no such fixture"

heading "it refuses what it does not understand"

out="$(run route-up 2>&1)"
status=$?
assert_ne "no subcommand at all is refused" "0" "${status}"
assert_contains "with the usage" "${out}" "usage: libra2-weather"
out="$(run route-up forecast 2>&1)"
assert_ne "and so is a subcommand it does not have" "0" "$?"
out="$(run route-up geocode 2>&1)"
assert_ne "geocode with no name is refused" "0" "$?"
assert_contains "and says what is missing" "${out}" "needs a name"

finish

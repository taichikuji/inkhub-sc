#!/usr/bin/env bash
#
# tests/78-books-and-apps.sh - the books and apps round (round 10).
#
# Patch 0015 seeds four things into the KOReader payload, and every one of
# them is a DEFAULT rather than a forced value, so the thing worth testing is
# that the default is actually in the assembled tree:
#
#   1. The OPDS catalogue list, four catalogues, in the OPDS plugin's own
#      default_servers table. Two of upstream's six are dead for everybody
#      (docs/books-and-apps-survey.md section 4) and this asserts they are
#      gone as well as that the good ones are there: a list that gained the
#      new entries and kept ManyBooks would pass a weaker test.
#   2. Downloads on the card under the books folder, from LIBRA2_BOOKS_DIR
#      rather than a second hardcoded copy of the path.
#   3. The news downloader's folder and its three example feeds.
#
# Round 10 had a fourth: a "Get books" icon on the SimpleUI home screen, a
# custom quick action wired to the OPDS plugin's own dispatcher id. Round 25
# took the plugin out of the payload (docs/koreader-port.md section 8) and the
# icon went with the screen it sat on, so patch 0015 lost that hunk and this
# file lost its assertions. Everything else about the round is untouched: the
# catalogues, the downloads folder and the news feeds are KOReader's own
# settings, reached from KOReader's own menus.
#
# And then the half a static check cannot do: the seeded URLs are fetched.
# That is a NETWORK test and it SKIPS without one, because a test suite that
# fails on a train is a test suite people learn to ignore. The URLs are read
# out of the assembled tree rather than repeated here, so this file tests the
# list that ships instead of a copy of it that could drift.
#
# The assembled payload is a gitignored cache. A machine that has never run
# scripts/fetch-koreader.sh has not got one, so that whole half SKIPS with
# the one action named rather than failing for the wrong reason.
#
# No pipeline ends in `grep -q` anywhere below: see the note in tests/lib.sh.
set -uo pipefail
# shellcheck source=tests/lib.sh
. "$(dirname "$0")/lib.sh"

koapp="${REPO}/mainline/apps/koreader"
patch15="${koapp}/patches/0015-opds-catalogues-and-news-feeds.patch"
kotree="${OUT}/dl/koreader/app-tree"
ko="${kotree}/koreader"
opdsmain="${ko}/plugins/opds.koplugin/main.lua"
newsmain="${ko}/plugins/newsdownloader.koplugin/main.lua"
newsfeeds="${ko}/plugins/newsdownloader.koplugin/feed_config.lua"

# The catalogues and feeds this round settled on. Named here so a silent
# deletion from the tree is caught; the URLs themselves are read back out of
# the tree below and it is those that get fetched.
want_catalogues=(
	"https://www.gutenberg.org/ebooks.opds/"
	"https://standardebooks.org/feeds/opds"
	"https://www.textos.info/catalogo.atom"
	"https://gallica.bnf.fr/opds"
)
# Upstream's defaults that the survey measured as broken. None of these may
# come back without somebody seeing it answer first.
dead_catalogues=(
	"manybooks.net"
	"bookserver.archive.org"
	"m.gutenberg.org"
)

heading "round 10: patch 0015 is in the series"

assert_file "the patch is where the assembler globs for it" "${patch15}"
p15="$(cat "${patch15}" 2>/dev/null || true)"
assert_contains "it says why it is 0015 and not 0014" "${p15}" \
	"THIS IS PATCH 0015, NOT 0014"
assert_contains "it names the survey it acts on" "${p15}" \
	"docs/books-and-apps-survey.md"
for f in plugins/opds.koplugin/main.lua \
	plugins/newsdownloader.koplugin/main.lua \
	plugins/newsdownloader.koplugin/feed_config.lua; do
	assert_contains "it patches ${f}" "${p15}" "+++ b/${f}"
done
# And no longer the plugin's, because there is no plugin (round 25).
assert_not_contains "and no file of the plugin round 25 removed" "${p15}" \
	"+++ b/plugins/simpleui.koplugin"
assert_contains "and it says what it lost and why" "${p15}" \
	"ROUND 25 TOOK ONE THING OUT OF THIS PATCH"

# ---------------------------------------------------------------------------
# The assembled tree
# ---------------------------------------------------------------------------

heading "round 10: the seeded defaults are in the assembled payload"

have_tree=0
if [ -f "${opdsmain}" ]; then
	have_tree=1
else
	skip "no assembled payload at ${kotree} (run scripts/fetch-koreader.sh)"
fi

seeded_urls=()
line=""
if [ "${have_tree}" -eq 1 ]; then
	# The catalogue list, read out of the tree. sed rather than a Lua
	# parser: default_servers is a flat table of title/url pairs and the
	# only https URLs above OPDS:init are the ones in it.
	# A read loop and not mapfile: this file has to run on the maintainer's
	# Mac as well as in the container, and bash 3.2 has neither mapfile nor
	# a safe "${empty[@]}" under set -u.
	while IFS= read -r line; do
		[ -n "${line}" ] || continue
		seeded_urls+=("${line}")
	done < <(
		sed -n '/default_servers = {/,/^}/p' "${opdsmain}" |
			sed -n 's/^ *url *= *"\([^"]*\)".*/\1/p'
	)
	assert_eq "the seeded list has four catalogues" "4" "${#seeded_urls[@]}"

	opds_src="$(cat "${opdsmain}" 2>/dev/null || true)"
	for u in "${want_catalogues[@]}"; do
		assert_contains "the list carries ${u}" "${opds_src}" "\"${u}\""
	done
	# Checked against the URLs actually seeded rather than against the whole
	# file: the patch's own header names every one of these hosts in prose,
	# explaining why it went, so a substring search over the source would
	# fail on the explanation.
	for d in "${dead_catalogues[@]}"; do
		hit=0
		for u in ${seeded_urls[@]+"${seeded_urls[@]}"}; do
			case "${u}" in
			*"${d}"*) hit=1 ;;
			esac
		done
		if [ "${hit}" -eq 0 ]; then
			pass "${d} is not in the seeded list"
		else
			fail "${d} is back in the seeded catalogue list"
		fi
	done

	# The download folder: on the card, under books, from the launcher's
	# own environment variable, and only written when absent.
	assert_contains "downloads are seeded under the books folder" \
		"${opds_src}" 'books .. "/Downloads"'
	assert_contains "the books folder comes from the launcher's env" \
		"${opds_src}" 'os.getenv("LIBRA2_BOOKS_DIR")'
	assert_contains "and falls back to the path the launcher passes" \
		"${opds_src}" '"/mnt/onboard/books"'
	assert_contains "download_dir is seeded only when it is absent" \
		"${opds_src}" \
		'if G_reader_settings:readSetting("download_dir") ~= nil then return end'
	assert_contains "a failed mkdir is said out loud, not swallowed" \
		"${opds_src}" "leaving download_dir unset"
	assert_contains "the list is still written through readSetting's default" \
		"${opds_src}" 'readSetting("servers", self.default_servers)'

	news_src="$(cat "${newsmain}" 2>/dev/null || true)"
	assert_contains "the news downloader writes under the books folder" \
		"${news_src}" 'books .. "/News/"'
	assert_contains "from the same environment variable" "${news_src}" \
		'os.getenv("LIBRA2_BOOKS_DIR")'
	assert_contains "a reader's own custom_dl_dir still wins" "${news_src}" \
		"self.settings:has(self.config_key_custom_dl_dir)"
	assert_contains "and a failed mkdir is said out loud" "${news_src}" \
		"NewsDownloader: libra2-linux: cannot create"

	feeds_src="$(cat "${newsfeeds}" 2>/dev/null || true)"
	assert_contains "the feed template says where the reader's copy lives" \
		"${feeds_src}" "/mnt/onboard/books/News/feed_config.lua"
	assert_contains "and how to edit it on the device" "${feeds_src}" \
		"Edit feed config"
	assert_contains "and how to edit it from a computer" "${feeds_src}" \
		"plug the reader in"
	assert_contains "the sentinel the plugin's own editor expects, opening" \
		"${feeds_src}" "return {--do NOT change this line"
	assert_contains "and closing" "${feeds_src}" "}--do NOT change this line"

	# The dispatcher id the Get books icon used to call. The plugin that
	# carried the icon is gone (round 25) and this stays asserted: OPDS
	# registers the action for its own gesture and profile bindings, and a
	# release that stopped registering it would take those with it.
	assert_contains "the OPDS plugin registers its own dispatcher action" \
		"${opds_src}" 'Dispatcher:registerAction("opds_show_catalog"'
	# And nothing in the tree seeds a quick action any more.
	if [ -e "${ko}/plugins/simpleui.koplugin" ]; then
		fail "the assembled tree still carries simpleui.koplugin"
	else
		pass "the assembled tree carries no simpleui.koplugin (round 25)"
	fi
fi

heading "round 10: the four plugins ship enabled"

if [ "${have_tree}" -eq 1 ]; then
	for plug in opds newsdownloader calibre wallabag; do
		meta="${ko}/plugins/${plug}.koplugin/_meta.lua"
		if [ -f "${meta}" ]; then
			metasrc="$(cat "${meta}" 2>/dev/null || true)"
			assert_not_contains \
				"${plug} is not disabled by its own _meta.lua" \
				"${metasrc}" "disabled"
		else
			fail "the payload has no ${plug}.koplugin"
		fi
	done
else
	skip "the four plugins (no payload)"
fi

heading "round 10: the patched files still load under the payload's own luajit"

loader="${kotree}/glibc/ld-linux-armhf.so.3"
luajit="${ko}/luajit"
if [ "${have_tree}" -eq 0 ]; then
	skip "luajit load check (no payload)"
elif ! command -v qemu-arm-static >/dev/null 2>&1; then
	skip "luajit load check (no qemu-arm-static on this machine)"
elif [ ! -x "${loader}" ] || [ ! -f "${luajit}" ]; then
	skip "luajit load check (the payload has no loader or no luajit)"
else
	for f in "${opdsmain}" "${newsmain}" "${newsfeeds}"; do
		rel="${f#"${ko}"/}"
		if out="$(qemu-arm-static "${loader}" \
			--library-path "${kotree}/glibc:${ko}/libs" \
			"${luajit}" -e "assert(loadfile('${f}'))" 2>&1)"; then
			pass "luajit loads ${rel}"
		else
			fail "luajit refuses ${rel}: ${out}"
		fi
	done
	# The feed list is data, not just syntax: it has to come back as a
	# table with three feeds in it, or the plugin has nothing to fetch.
	if out="$(qemu-arm-static "${loader}" \
		--library-path "${kotree}/glibc:${ko}/libs" \
		"${luajit}" -e "local t = dofile('${newsfeeds}'); print(#t)" 2>&1)"; then
		assert_eq "the feed template returns three feeds" "3" "${out}"
	else
		fail "the feed template does not load as data: ${out}"
	fi
fi

# ---------------------------------------------------------------------------
# The network half
# ---------------------------------------------------------------------------

heading "round 10: the seeded URLs answer, live"

# KOReader's own two headers, so this asks the way the device asks.
# frontend/socketutil.lua:22 builds the User-Agent; opdsbrowser.lua:40 is the
# Accept. Gallica 403s a request with neither, which is exactly the kind of
# thing a test with curl's default headers would miss.
ko_ua="KOReader/2026.07.1 (Kobo_io; Linux; arm; https://github.com/koreader/koreader) LuaSocket/3.1.0"
ko_accept="application/opds+json, application/atom+xml;profile=opds-catalog, */*"

# probe URL -> prints "CODE|CONTENT_TYPE" on stdout, empty on a transport
# failure. Up to three attempts: Project Gutenberg 504s on a cold request,
# measured, both URL forms alike (docs/books-and-apps-survey.md section 4),
# and one sample is not a measurement.
probe() {
	local url="$1" attempt out code
	for attempt in 1 2 3; do
		# The counter is the loop, not a variable anything reads: three
		# tries and then the last answer, whatever it was.
		: "${attempt}"
		out="$(curl --silent --show-error --location --max-time 30 \
			--output /dev/null \
			--user-agent "${ko_ua}" \
			--header "Accept: ${ko_accept}" \
			--header "Accept-Encoding: identity" \
			--write-out '%{http_code}|%{content_type}' \
			"${url}" 2>/dev/null)"
		code="${out%%|*}"
		if [ "${code}" = "200" ]; then
			printf '%s' "${out}"
			return 0
		fi
	done
	printf '%s' "${out}"
	return 1
}

# An OPDS catalogue is served as one of these. The list is an allowlist and
# not a substring match on "xml", because "text/html" contains no xml and a
# 200 page of HTML is exactly what a blocked catalogue returns.
ok_content_type() {
	case "$1" in
	application/atom+xml*) return 0 ;;
	application/opds+json*) return 0 ;;
	application/xml*) return 0 ;;
	text/xml*) return 0 ;;
	application/rss+xml*) return 0 ;;
	esac
	return 1
}

net=0
if ! command -v curl >/dev/null 2>&1; then
	skip "the live catalogue checks (no curl on this machine)"
elif curl --silent --show-error --location --max-time 20 --output /dev/null \
	--user-agent "${ko_ua}" "https://www.gutenberg.org/" >/dev/null 2>&1; then
	net=1
else
	skip "the live catalogue checks (no network from this machine)"
fi

if [ "${net}" -eq 1 ]; then
	# Prefer the list the tree actually ships. With no payload there is no
	# list to read, so fall back to the four this round settled on, which
	# still catches a catalogue that died since the survey.
	probe_urls=("${want_catalogues[@]}")
	if [ "${#seeded_urls[@]}" -gt 0 ]; then
		probe_urls=("${seeded_urls[@]}")
	fi
	for u in ${probe_urls[@]+"${probe_urls[@]}"}; do
		if res="$(probe "${u}")"; then
			ctype="${res#*|}"
			if ok_content_type "${ctype}"; then
				pass "200 and ${ctype% *} from ${u}"
			else
				fail "${u} answered 200 with content type '${ctype}', which is not an OPDS one"
			fi
		else
			fail "${u} did not answer 200 in three attempts (last: '${res}')"
		fi
	done

	# And the three example news feeds, read out of the shipped template
	# for the same reason.
	feed_urls=()
	if [ -f "${newsfeeds}" ]; then
		while IFS= read -r line; do
			[ -n "${line}" ] || continue
			feed_urls+=("${line}")
		done < <(sed -n 's/^ *{ *"\(http[^"]*\)".*/\1/p' "${newsfeeds}")
	fi
	if [ "${#feed_urls[@]}" -eq 0 ]; then
		skip "the live feed checks (no feed template to read)"
	else
		assert_eq "the template offers three example feeds" "3" \
			"${#feed_urls[@]}"
		for u in ${feed_urls[@]+"${feed_urls[@]}"}; do
			if res="$(probe "${u}")"; then
				ctype="${res#*|}"
				if ok_content_type "${ctype}"; then
					pass "200 and ${ctype% *} from ${u}"
				else
					fail "${u} answered 200 with content type '${ctype}', which is not a feed one"
				fi
			else
				fail "${u} did not answer 200 in three attempts (last: '${res}')"
			fi
		done
	fi

	# The measurement the whole Standard Ebooks entry rests on, asserted
	# from both sides because only the pair is the finding. Their full
	# OPDS feed is 200 to a request whose User-Agent contains "koreader"
	# and 401 to one that does not, which is their open-source-project
	# arrangement rather than a paywall KOReader happens to slip past. If
	# either half ever changes, the catalogue this image ships either
	# stops working or stops needing the explanation, and both of those
	# should be loud. Deliberately NOT through probe(): a 401 is the
	# expected answer here and probe() retries anything that is not 200.
	se_with="$(curl --silent --show-error --location --max-time 30 \
		--output /dev/null --user-agent "${ko_ua}" \
		--write-out '%{http_code}' \
		"https://standardebooks.org/feeds/opds" 2>/dev/null)"
	assert_eq "Standard Ebooks serves its full OPDS feed to KOReader" \
		"200" "${se_with}"
	se_without="$(curl --silent --show-error --location --max-time 30 \
		--output /dev/null --user-agent "Mozilla/5.0 (X11; Linux x86_64)" \
		--write-out '%{http_code}' \
		"https://standardebooks.org/feeds/opds" 2>/dev/null)"
	assert_eq "and 401s a request that is not KOReader" "401" "${se_without}"
fi

# ---------------------------------------------------------------------------
# Written down, not just built
# ---------------------------------------------------------------------------

heading "round 10: the survey, the memo, the brief and DEVIATIONS"

survey="$(cat "${REPO}/docs/books-and-apps-survey.md" 2>/dev/null || true)"
assert_contains "the survey exists" "${survey}" "Books and apps"
assert_contains "it answers the Libby question plainly" "${survey}" \
	"Libby is not coming to"
assert_contains "it says what Cobalt's Gutenbird is" "${survey}" \
	"Gutenbird is an OPDS client"
assert_contains "it records the Standard Ebooks User-Agent finding" \
	"${survey}" "Patrons Circle"
assert_contains "and that KOReader is allowlisted by name" "${survey}" \
	"User-Agent contains"
assert_contains "and the Internet Archive catalogue being unreachable" \
	"${survey}" "bookserver.archive.org"
assert_contains "and that Open Library is a lending catalogue" "${survey}" \
	"lending catalogue, not a download catalogue"
assert_contains "and what Plato has that KOReader does not" "${survey}" \
	"Plato has no OPDS at all"

memo="$(cat "${REPO}/docs/koreader-port.md" 2>/dev/null || true)"
assert_contains "the port memo has section 11" "${memo}" \
	"## 11. Getting books"
assert_contains "it names the patch" "${memo}" \
	"0015-opds-catalogues-and-news-feeds.patch"
assert_contains "and tells a reader how to reach the catalogues" "${memo}" \
	"Get books"

brief="$(cat "${REPO}/docs/plans/round-10-books.md" 2>/dev/null || true)"
assert_contains "the launcher brief exists" "${brief}" "Round 10"
assert_contains "it covers the My Library entry" "${brief}" "My Library"
assert_contains "and hosting Cobalt as separate processes" "${brief}" \
	"separate process"

dev="$(cat "${REPO}/DEVIATIONS.md" 2>/dev/null || true)"
assert_contains "DEVIATIONS carries the round" "${dev}" "### 309."
assert_contains "and records the renumber to 0015" "${dev}" \
	"0015-opds-catalogues-and-news-feeds.patch"

finish

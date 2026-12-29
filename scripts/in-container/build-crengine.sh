#!/usr/bin/env bash
#
# Runs INSIDE the build container (docker/Dockerfile, the modern one).
#
# Builds the reading engine, crengine-ng, and its eight dependencies, TWICE:
#
#   target   armv7-unknown-linux-gnueabihf, static glibc, with the image's
#            arm-linux-gnueabihf-g++ (GCC 12.2). This is what the reader will
#            carry. mainline/reader/toolchain-armv7-gnueabihf.cmake says why
#            that target and not the Buildroot musl toolchain in the volume.
#   native   the container host (arm64 glibc here), because the headless test
#            has to actually run somewhere, and an armv7 binary needs an
#            emulator to say anything about behaviour.
#
# Both builds come from the SAME lock (mainline/reader/sources.lock) and the
# SAME options, so the only difference between them is the compiler.
#
# Nothing is downloaded here. mainline/reader/fetch.sh does that and verifies
# every hash; this refuses to start if the sources are not in the volume.
#
# The layout in the volume:
#   /build/reader/src/<name>          the unpacked sources
#   /build/reader/build/<name>-<mode> out of tree build directories
#   /build/reader/prefix-<mode>       the staging prefix each build installs to
#   /build/reader/test                the generated EPUB and the test output
#
# What lands on the host, in /out/crengine, is the TARGET side only: the
# archives, the headers, the pkg-config and CMake files, the runtime data, the
# cross built test binary, and a copy of the native test's output so a person
# can look at the pages.
#
# NOTHING HERE TOUCHES A DEVICE.
set -euo pipefail

root=/build/reader
src="${root}/src"
builds="${root}/build"
testdir="${root}/test"
repo=/repo
out=/out/crengine
lock="${repo}/mainline/reader/sources.lock"
toolchain="${repo}/mainline/reader/toolchain-armv7-gnueabihf.cmake"
shim_src="${repo}/mainline/src/crengine-shim"
# ROUND 50 MOVED THIS. The launcher's package became a workspace of fourteen
# crates and `fonts/` went with `ui/` and `fixtures/` into the shared member,
# libra2-ui, with a symlink in each of the others. The workspace root has no
# fonts directory at all any more, so this pointed at nothing and
# build-crengine.sh failed at its own precondition check. Round 64 needed the
# engine built, which is how it was found. DEVIATIONS item 518 deviation 1.
fonts="${repo}/mainline/src/libra2-launcher2/libra2-ui/fonts"

host_triple=arm-linux-gnueabihf
target_arch_flags="-march=armv7-a+fp -mfloat-abi=hard"

jobs="$(nproc)"

die() {
	printf 'build-crengine: error: %s\n' "$*" >&2
	exit 1
}

step() { printf '\n==> %s\n' "$*"; }

# --- what must already be here ------------------------------------------------

[ -f "${lock}" ] || die "missing ${lock}"
[ -f "${toolchain}" ] || die "missing ${toolchain}"
[ -d "${src}" ] || die "no sources at ${src}. Run ./mainline/reader/fetch.sh first."
[ -d "${fonts}" ] || die "no fonts at ${fonts}"
command -v cmake >/dev/null 2>&1 || die "cmake is not in this image. Rebuild it: ./build.sh docker"
command -v ninja >/dev/null 2>&1 || die "ninja is not in this image. Rebuild it: ./build.sh docker"
command -v "${host_triple}-g++" >/dev/null 2>&1 || die "${host_triple}-g++ is missing"

# lock_field NAME FIELD - print one field of one record. Fields are numbered as
# in the lock's own header: 1 kind, 2 name, 3 version, 4 digest, 5 url.
lock_field() {
	awk -v n="$1" -v f="$2" '$1 !~ /^#/ && $2 == n { print $f; found = 1 } END { exit found ? 0 : 1 }' "${lock}" ||
		die "${lock} has no record for $1"
}

for name in crengine-ng zlib libpng libjpeg-turbo freetype harfbuzz fribidi libunibreak utf8proc; do
	[ -d "${src}/${name}" ] || die "no ${name} source at ${src}/${name}. Run ./mainline/reader/fetch.sh."
done

# The engine's pin is a commit id, so check the checkout is still at it. A
# stale tree here would be built and shipped without a word otherwise.
pinned="$(lock_field crengine-ng 4)"
have="$(git -c safe.directory='*' -C "${src}/crengine-ng" rev-parse HEAD 2>/dev/null || echo none)"
[ "${have}" = "${pinned}" ] ||
	die "crengine-ng is at ${have} but the lock pins ${pinned}. Run ./mainline/reader/fetch.sh."

cre_version="$(lock_field crengine-ng 3)"
step "crengine-ng ${cre_version} at ${pinned}"

# The version crengine's own CMakeLists declares must equal the tag the lock
# names. A lightweight tag can be moved; the numbers in the tree cannot.
declared="$(awk '
	/^set\(VERSION_MAJOR/ { gsub(/[^0-9]/, "", $0); maj = $0 }
	/^set\(VERSION_MINOR/ { gsub(/[^0-9]/, "", $0); min = $0 }
	/^set\(VERSION_PATCH/ { gsub(/[^0-9]/, "", $0); pat = $0 }
	END { printf "%s.%s.%s", maj, min, pat }
' "${src}/crengine-ng/CMakeLists.txt")"
[ "${declared}" = "${cre_version}" ] ||
	die "the checkout calls itself ${declared}, the lock says ${cre_version}"
echo "    the tree agrees: it calls itself ${declared}"

# --- the engine's own patches -------------------------------------------------
#
# ROUND 44b. The engine is fetched at a pinned commit and never edited by hand,
# so a change to it lives here, as a patch in the shim's own tree, and is
# applied to the checkout before every build.
#
# The checkout is put back to that commit FIRST. That is what makes this
# idempotent and what makes the built engine exactly the pin plus these files:
# a patch left applied from a previous run, or a half applied one, would
# otherwise be built and shipped without a word. HEAD does not move, so the
# check above still holds, and `git status` after this says what was added.
#
# A patch that will not apply is fatal. There is no "apply what applies".
patches_dir="${shim_src}/patches"
if [ -d "${patches_dir}" ]; then
	step "the engine's patches"
	git -c safe.directory='*' -C "${src}/crengine-ng" checkout --quiet -- . ||
		die "could not put ${src}/crengine-ng back to ${pinned}"
	applied=0
	for patch in "${patches_dir}"/*.patch; do
		[ -e "${patch}" ] || continue
		git -c safe.directory='*' -C "${src}/crengine-ng" apply --whitespace=nowarn "${patch}" ||
			die "${patch##*/} would not apply to crengine-ng at ${pinned}"
		echo "    applied ${patch##*/}"
		applied=$((applied + 1))
	done
	changed="$(git -c safe.directory='*' -C "${src}/crengine-ng" status --porcelain | wc -l | tr -d ' ')"
	echo "    ${applied} patch(es), ${changed} file(s) changed against the pin"
	[ "${applied}" -eq 0 ] || [ "${changed}" -gt 0 ] ||
		die "patches were applied but the tree matches the pin, so nothing was changed"
fi

# --- the options, written once and used by both builds ------------------------
#
# What is switched OFF and why:
#   WITH_LIBWEBP   a picture format no book on this device needs, and a whole
#                  library to carry for it.
#   WITH_ZSTD      the document cache compresses with zlib, which is already
#                  here for the EPUB container. zstd would be a second one.
#   USE_FONTCONFIG the reader is handed a font directory. There is no font
#                  database on this rootfs to enumerate, and Fontconfig is
#                  REQUIRED once it is on, so leaving it would fail the
#                  configure rather than degrade quietly.
#   CRE_BUILD_SHARED nothing on the device offers a dynamic loader.
#   ENABLE_UNITTESTING  googletest, and a test binary that cannot run on the
#                  target anyway. The engine's own CI runs these upstream.
#   BUILD_TOOLS    debug utilities for a desktop.
#   USE_CMARK_GFM  md4c is the other Markdown reader and is already on; the
#                  engine refuses both at once.
#
# There is no libjxl option in 0.9.13 at all, so nothing to switch off there.
#
# What is switched ON and is not the default:
#   GRAY_BACKBUFFER_BITS=8   the panel's own depth, and the one LVGrayDrawBuf
#                            width whose row stride is exactly its pixel width,
#                            so the shim can render straight into a caller
#                            buffer with no copy. The engine's default is 4.
cre_opts=(
	-DCRE_BUILD_SHARED=OFF
	-DCRE_BUILD_STATIC=ON
	-DGRAY_BACKBUFFER_BITS=8
	-DUSE_COLOR_BACKBUFFER=ON
	-DWITH_LIBPNG=ON
	-DWITH_LIBJPEG=ON
	-DWITH_FREETYPE=ON
	-DWITH_HARFBUZZ=ON
	-DWITH_FRIBIDI=ON
	-DWITH_LIBUNIBREAK=ON
	-DWITH_UTF8PROC=ON
	-DWITH_LIBWEBP=OFF
	-DWITH_ZSTD=OFF
	-DUSE_FONTCONFIG=OFF
	-DUSE_CMARK_GFM=OFF
	-DUSE_MD4C=ON
	-DBUILD_TOOLS=OFF
	-DENABLE_UNITTESTING=OFF
	-DENABLE_LTO=OFF
)

# --- per mode setup -----------------------------------------------------------

mode=""
prefix=""
cmake_common=()

set_mode() {
	mode="$1"
	prefix="${root}/prefix-${mode}"
	mkdir -p "${prefix}/lib/pkgconfig" "${prefix}/include" "${prefix}/share"

	# pkg-config must see the staging prefix and NOTHING else. Left at its
	# default it would answer questions about the container's own arm64
	# libraries, and a cross configure would come back full of "found".
	export PKG_CONFIG_LIBDIR="${prefix}/lib/pkgconfig"
	export PKG_CONFIG_PATH="${prefix}/lib/pkgconfig"
	unset PKG_CONFIG_SYSROOT_DIR || true

	cmake_common=(
		-G Ninja
		-DCMAKE_BUILD_TYPE=Release
		-DCMAKE_INSTALL_PREFIX="${prefix}"
		-DCMAKE_INSTALL_LIBDIR=lib
		-DCMAKE_INSTALL_INCLUDEDIR=include
		-DCMAKE_INSTALL_DATADIR=share
		-DCMAKE_INSTALL_BINDIR=bin
		-DBUILD_SHARED_LIBS=OFF
		-DCMAKE_POSITION_INDEPENDENT_CODE=ON
		-DCMAKE_PREFIX_PATH="${prefix}"
	)
	if [ "${mode}" = "target" ]; then
		cmake_common+=(
			-DCMAKE_TOOLCHAIN_FILE="${toolchain}"
			-DCRE_STAGE_PREFIX="${prefix}"
		)
		# Exported as well as passed with -D: see the toolchain file's own
		# note on try_compile and the cache.
		export CRE_STAGE_PREFIX="${prefix}"
		export CC="${host_triple}-gcc"
		export CXX="${host_triple}-g++"
		export AR="${host_triple}-ar"
		export RANLIB="${host_triple}-ranlib"
		export STRIP="${host_triple}-strip"
		export CFLAGS="${target_arch_flags} -O2"
		export CXXFLAGS="${target_arch_flags} -O2"
		export LDFLAGS=""
	else
		unset CRE_STAGE_PREFIX || true
		export CC=gcc
		export CXX=g++
		export AR=ar
		export RANLIB=ranlib
		export STRIP=strip
		export CFLAGS="-O2"
		export CXXFLAGS="-O2"
		export LDFLAGS=""
	fi
}

# A blanket rule after every install: no shared object may survive in the
# staging prefix. Some of these projects build a shared library whatever the
# options say, and one .so left behind is a find_library() that picks it and a
# link that is no longer static.
prune_shared() {
	find "${prefix}/lib" -maxdepth 1 \( -name '*.so' -o -name '*.so.*' -o -name '*.la' \) |
		while read -r f; do
			echo "    dropping ${f##*/} (this build is static only)"
			rm -f "${f}"
		done
}

# build_cmake NAME SRCDIR [extra cmake args...]
build_cmake() {
	local name="$1" dir="$2"
	shift 2
	local b="${builds}/${name}-${mode}"
	step "${name} (${mode})"
	rm -rf "${b}"
	mkdir -p "${builds}"
	cmake -S "${dir}" -B "${b}" "${cmake_common[@]}" "$@" >"${b}.log" 2>&1 ||
		{ tail -40 "${b}.log" >&2; die "${name} (${mode}): cmake configure failed, see ${b}.log"; }
	cmake --build "${b}" --parallel "${jobs}" >>"${b}.log" 2>&1 ||
		{ tail -40 "${b}.log" >&2; die "${name} (${mode}): build failed, see ${b}.log"; }
	cmake --install "${b}" >>"${b}.log" 2>&1 ||
		{ tail -40 "${b}.log" >&2; die "${name} (${mode}): install failed, see ${b}.log"; }
	prune_shared
}

# build_autotools NAME SRCDIR [extra configure args...]
#
# FriBidi and libunibreak are the only two here without a CMake build. Both
# ship a pre-generated configure in their release tarball, so no autoconf,
# automake or libtool is needed in the image, which is why none is installed.
build_autotools() {
	local name="$1" dir="$2"
	shift 2
	local b="${builds}/${name}-${mode}"
	step "${name} (${mode})"
	rm -rf "${b}"
	mkdir -p "${builds}" "${b}"
	local host_args=()
	if [ "${mode}" = "target" ]; then
		host_args=(--host="${host_triple}")
	fi
	(
		cd "${b}"
		"${dir}/configure" \
			--prefix="${prefix}" \
			--libdir="${prefix}/lib" \
			--enable-static \
			--disable-shared \
			"${host_args[@]}" \
			"$@"
		make -j"${jobs}"
		make install
	) >"${b}.log" 2>&1 ||
		{ tail -40 "${b}.log" >&2; die "${name} (${mode}): build failed, see ${b}.log"; }
	prune_shared
}

# --- the dependency chain, in the order each needs the one before -------------

build_deps() {
	# zlib. Needed by libpng, by FreeType and by the engine's EPUB container
	# reader and its document cache.
	build_cmake zlib "${src}/zlib" \
		-DZLIB_BUILD_SHARED=OFF \
		-DZLIB_BUILD_STATIC=ON \
		-DZLIB_BUILD_TESTING=OFF

	# libpng, for PNG images inside books and for FreeType's colour bitmap
	# glyphs.
	build_cmake libpng "${src}/libpng" \
		-DPNG_SHARED=OFF \
		-DPNG_STATIC=ON \
		-DPNG_TESTS=OFF \
		-DPNG_TOOLS=OFF \
		-DPNG_FRAMEWORK=OFF \
		-DZLIB_ROOT="${prefix}"

	# libjpeg-turbo, for JPEG images and covers. Its own regression tests are
	# off: they cannot run on the target at all, and the same options are used
	# for both builds on purpose, so turning them on for one would make the two
	# builds different things.
	build_cmake libjpeg-turbo "${src}/libjpeg-turbo" \
		-DENABLE_SHARED=OFF \
		-DENABLE_STATIC=ON \
		-DWITH_TURBOJPEG=OFF \
		-DWITH_TOOLS=OFF \
		-DWITH_TESTS=OFF \
		-DWITH_FUZZ=OFF

	# FreeType, with HarfBuzz DISABLED, and that is a decision rather than an
	# oversight. FreeType uses HarfBuzz only inside its auto-hinter, to group
	# glyphs for complex scripts. HarfBuzz needs FreeType. Turning both edges
	# on makes libfreetype.a and libharfbuzz.a mutually dependent, which a
	# static link resolves only with careful ordering or --start-group, and
	# neither pkg-config nor CMake's exported targets promise that ordering.
	# The shaping crengine actually does goes through HarfBuzz directly and is
	# unaffected. Recorded in docs/reader/round-1-engine.md.
	build_cmake freetype "${src}/freetype" \
		-DFT_DISABLE_HARFBUZZ=ON \
		-DFT_DISABLE_BROTLI=ON \
		-DFT_DISABLE_BZIP2=ON \
		-DFT_REQUIRE_ZLIB=ON \
		-DFT_REQUIRE_PNG=ON

	# HarfBuzz, WITH FreeType, which crengine insists on: its configure
	# compiles a probe for hb-ft.h and stops with a fatal error without it.
	# Everything that is not shaping is off: no subsetting, no rasteriser, no
	# vector or GPU backend, no Cairo, no GLib, no ICU.
	build_cmake harfbuzz "${src}/harfbuzz" \
		-DHB_HAVE_FREETYPE=ON \
		-DHB_HAVE_GLIB=OFF \
		-DHB_HAVE_ICU=OFF \
		-DHB_HAVE_CAIRO=OFF \
		-DHB_HAVE_GRAPHITE2=OFF \
		-DHB_HAVE_GOBJECT=OFF \
		-DHB_HAVE_INTROSPECTION=OFF \
		-DHB_BUILD_SUBSET=OFF \
		-DHB_BUILD_RASTER=OFF \
		-DHB_BUILD_VECTOR=OFF \
		-DHB_BUILD_GPU=OFF \
		-DHB_BUILD_UTILS=OFF \
		-DHB_BUILD_TESTS=OFF

	# FriBidi, for right to left text.
	build_autotools fribidi "${src}/fribidi" --disable-debug

	# libunibreak, for line breaking to the Unicode rules. crengine wants 6.0
	# or later and says so; this is 7.0.
	build_autotools libunibreak "${src}/libunibreak"

	# utf8proc, for case folding and normalisation in search and comparison.
	build_cmake utf8proc "${src}/utf8proc" \
		-DUTF8PROC_INSTALL=ON \
		-DUTF8PROC_ENABLE_TESTING=OFF
}

build_engine() {
	build_cmake crengine-ng "${src}/crengine-ng" "${cre_opts[@]}"
}

# build_shim [test on|off]
build_shim() {
	local want_test="$1"
	build_cmake crengine-shim "${shim_src}" \
		-DCRE_SHIM_BUILD_TEST="${want_test}" \
		-DCRE_SHIM_ENGINE_SOURCE="${src}/crengine-ng/crengine"
}

# --- the target build ---------------------------------------------------------

set_mode target
build_deps
build_engine
# The test program is built for the target too. It is not the test: it is the
# proof that a real program links these archives statically and comes out an
# ARM binary with nothing left undefined, which is the question round 2 needs
# answered before it writes a line of Rust.
build_shim ON
target_prefix="${prefix}"

# --- the native build ---------------------------------------------------------

set_mode native
build_deps
build_engine
build_shim ON
native_prefix="${prefix}"

# --- the headless test --------------------------------------------------------

step "the test book"
mkdir -p "${testdir}"
rm -f "${testdir}/book.epub" "${testdir}/book-nocover.epub" "${testdir}/book-links.epub" \
	"${testdir}/book-big.epub" "${testdir}/book-large.epub" "${testdir}/book-plates.epub" \
	"${testdir}/book-opener.epub" "${testdir}/book-pagetypes.epub"
"${shim_src}/test/make-book.sh" "${testdir}/book.epub"
# The same four chapters with no cover in the OPF. The headless test opens it
# after the first one and cre_cover_image has to refuse it with
# CRE_ERR_NO_COVER, which is the other half of round 17c B1.
"${shim_src}/test/make-book.sh" --no-cover "${testdir}/book-nocover.epub"
# And reader round 12's own: three generated chapters carrying an internal
# link, an external link and four note references, one for each of the rules
# the reader tells a footnote by. It is a separate book rather than four more
# paragraphs in the one above because every page count in this test is measured
# against that one.
"${shim_src}/test/make-book.sh" --links "${testdir}/book-links.epub"
# And round 43's: four chapters, one per answer cre_page_sole_image can give -
# a plate on its own, a plate with a caption, two plates and prose. A separate
# book for the links book's reason, and it is found by the headless test BESIDE
# book.epub rather than passed in, so the native run and the qemu run take the
# same command line.
"${shim_src}/test/make-book.sh" --plates "${testdir}/book-plates.epub"
# And round 44's: two chapter openers carrying the bench book's own CSS, the
# second with the border taken off the numeral's span. Found beside book.epub
# by the headless test, as the plates book is.
"${shim_src}/test/make-book.sh" --opener "${testdir}/book-opener.epub"
# And round 57's: one chapter per kind of page - a section break, a block
# quote, a verse, lists, a table, note references, a drop cap, a figure with a
# caption and the six heading levels. NOTHING HERE OPENS IT: it is the READER's
# fixture, rendered by `tests/89c-reader.sh` with the armv7 binary and measured
# with `tools/reader-compare.py`, because what the round asks about is where
# the ink lands on the page and not what the engine returns. It is built here
# because this is the one place that builds a book.
"${shim_src}/test/make-book.sh" --pagetypes "${testdir}/book-pagetypes.epub"
# And round 38's two, which are the same four chapters with the prose repeated
# and stored rather than deflated. They exist for one number: crengine writes
# no document cache file for a book under 30,000 bytes and the book above is
# 16,816, so the cache has nothing to prove itself on without them. TWO of
# them, because the engine keeps the most recently used entry whatever the
# budget says, so an eviction cannot be shown with one. Their names are chosen
# so that neither is a substring of the other: the test asks which of them is
# still in the cache by looking at the cache file's name.
"${shim_src}/test/make-book.sh" --big "${testdir}/book-big.epub"
"${shim_src}/test/make-book.sh" --big --no-cover "${testdir}/book-large.epub"

step "EPUB directory identity regression"
"${native_prefix}/bin/crengine_epub_identity_test"
qemu-arm-static "${target_prefix}/bin/crengine_epub_identity_test"
"${native_prefix}/bin/crengine_cache_budget_test"
qemu-arm-static "${target_prefix}/bin/crengine_cache_budget_test"

step "the headless test, natively"
rm -f "${testdir}"/*.pgm
"${native_prefix}/bin/crengine_shim_test" \
	"${testdir}/book.epub" \
	"${fonts}" \
	"${native_prefix}/share/crengine-ng" \
	"${testdir}" \
	"${testdir}/book-nocover.epub" \
	"${testdir}/book-links.epub" \
	"${testdir}/book-big.epub" \
	"${testdir}/book-large.epub" | tee "${testdir}/report.txt"

# tee hides the program's status behind its own, so take it from PIPESTATUS
# rather than from the pipeline. A green report from a failed run is exactly
# the kind of quiet lie this repository has a rule about.
test_status="${PIPESTATUS[0]}"
[ "${test_status}" -eq 0 ] || die "the headless test exited ${test_status}"

# The cross built one, under the image's own qemu-user. This proves the armv7
# archives are not merely linkable but runnable: same book, same fonts, same
# data, same report. Timings from it mean nothing and are not recorded.
step "the same test, cross built, under qemu-arm-static"
mkdir -p "${testdir}/arm"
rm -f "${testdir}/arm"/*.pgm
if qemu-arm-static "${target_prefix}/bin/crengine_shim_test" \
	"${testdir}/book.epub" \
	"${fonts}" \
	"${target_prefix}/share/crengine-ng" \
	"${testdir}/arm" \
	"${testdir}/book-nocover.epub" \
	"${testdir}/book-links.epub" \
	"${testdir}/book-big.epub" \
	"${testdir}/book-large.epub" >"${testdir}/arm/report.txt" 2>&1; then
	echo "    the armv7 binary ran and agreed:"
	grep -E '^(engine|pagecount|pagecount2|paragraph-match|cover-size|nocover-rc|word-text|select-count|links-pagecount|link-goto-moved|inpage-footnote-on-page-1|cache-second-from-cache|plates-pagecount|plates-ink|opener-numeral-top|opener-first-baseline|opener-inline-borders|opener-part-pages|opener-part-line-widths|fragment-rule-failures|failures):' \
		"${testdir}/arm/report.txt" | sed 's/^/      /'
else
	tail -20 "${testdir}/arm/report.txt" >&2
	die "the cross built test binary would not run under qemu-arm-static"
fi

# The two runs are different compilers over the same sources, so the page
# counts have to agree. If they do not, one of the two builds is wrong and the
# native one is the one we would have believed.
# Reader round 6's own four are in the list too: the styled document proves
# that a chosen face and a chosen alignment override a book that states its
# own, and a search that found a different place on one compiler than on the
# other would be a real difference rather than a rounding one.
# Reader round 7 adds the selection's three. The word the point lands on and
# the rectangle it covers are the strongest pair in the list: they say the two
# compilers put the same text in the same place on the page AND mapped the same
# finger to it.
# Reader round 8 adds the book's own page list. Its count and its first entry's
# page are in the list; the entry's LABEL is not, because a label can carry a
# space and this loop reads the second field of a line.
for key in pagecount pagecount2 toc-count cover-size cover-ink cover-levels nocover-rc \
	styled-a-flush styled-c-flush find-first find-absent-rc \
	word-text word-start select-count select-covers-the-point range-text \
	word-at-margin-rc page-list-count page-list-pos[0] \
	links-pagecount link-role-fn1 link-sup-fn1 link-target-tag-fn1 link-target-role-fn1 \
	link-sup-fn2 link-chain-fn3 link-role-fn4 link-sup-fn4 link-target-tag-target \
	link-goto-moved link-goto-external-rc link-goto-missing-rc link-at-margin-rc \
	inpage-footnote-on-page-1 \
	cache-first-from-cache cache-second-from-cache cache-first-pages cache-second-pages \
	cache-files-after-first cache-second-book-from-cache cache-after-shrink-agrees \
	fragment-rule-failures opener-inline-borders opener-part-pages \
	opener-part-bands opener-part-rule-bands opener-part-text-bands; do
	a="$(awk -v k="${key}:" '$1 == k { print $2 }' "${testdir}/report.txt")"
	b="$(awk -v k="${key}:" '$1 == k { print $2 }' "${testdir}/arm/report.txt")"
	[ -n "${a}" ] || die "the native report has no ${key}"
	[ "${a}" = "${b}" ] ||
		die "${key} differs between the builds: native ${a}, armv7 ${b}"
done
echo "    page counts, toc, the cover, the overrides, the search, the selection, the links and round 44b's inline borders agree between the native and armv7 builds"

# And the cover pixels themselves, which is the stronger statement: two
# compilers over the same engine scaled the same PNG into the same plate.
cmp "${testdir}/cover.pgm" "${testdir}/arm/cover.pgm" ||
	die "the native and armv7 builds rendered different cover pixels"
echo "    and the cover renders to the same bytes in both"

# The Standard Ebooks regressions use real computed styles, layout and glyph
# fallback. Keep their native and arm runs beside the main shim report.
step "Standard Ebooks CSS, table fitting and arrow fallback"
python3 "${shim_src}/test/make-anchor-book.py" "${testdir}/anchors.epub"
for regression in css_compat table_fit font_fallback numeric_variant epub_tables has_type prose_alignment anchor_position semantic_list_breaks; do
	args=("${fonts}")
	if [ "${regression}" = font_fallback ]; then
		args+=("${root}/fonts")
	elif [ "${regression}" = epub_tables ]; then
		args+=("${native_prefix}/share/crengine-ng/epub.css")
	elif [ "${regression}" = anchor_position ]; then
		args+=("${testdir}/anchors.epub")
	fi
	"${native_prefix}/bin/crengine_${regression}_test" "${args[@]}" \
		>"${testdir}/${regression}.txt" 2>&1 || {
		cat "${testdir}/${regression}.txt" >&2
		die "native ${regression} regression failed"
	}
	qemu-arm-static "${target_prefix}/bin/crengine_${regression}_test" "${args[@]}" \
		>"${testdir}/arm/${regression}.txt" 2>&1 || {
		cat "${testdir}/arm/${regression}.txt" >&2
		die "armv7 ${regression} regression failed"
	}
	tail -1 "${testdir}/${regression}.txt"
	tail -1 "${testdir}/arm/${regression}.txt"
done

# --- publish ------------------------------------------------------------------

step "publishing to /out/crengine"
rm -rf "${out}"
mkdir -p "${out}"

cp -a "${target_prefix}/lib" "${out}/lib"
cp -a "${target_prefix}/include" "${out}/include"
cp -a "${target_prefix}/share" "${out}/share"
mkdir -p "${out}/bin"
cp -f "${target_prefix}/bin/crengine_shim_test" "${out}/bin/crengine_shim_test"

mkdir -p "${out}/test"
cp -f "${testdir}"/*.pgm "${out}/test/"
cp -f "${testdir}/report.txt" "${out}/test/report.txt"
cp -f "${testdir}/arm/report.txt" "${out}/test/report-armv7.txt"
for regression in css_compat table_fit font_fallback numeric_variant epub_tables has_type prose_alignment anchor_position semantic_list_breaks; do
	cp -f "${testdir}/${regression}.txt" "${out}/test/${regression}.txt"
	cp -f "${testdir}/arm/${regression}.txt" "${out}/test/${regression}-armv7.txt"
done
cp -f "${testdir}/book.epub" "${out}/test/book.epub"
cp -f "${testdir}/book-nocover.epub" "${out}/test/book-nocover.epub"
cp -f "${testdir}/book-links.epub" "${out}/test/book-links.epub"
cp -f "${testdir}/book-pagetypes.epub" "${out}/test/book-pagetypes.epub"

# The number that answers "what does the reader carry": not the sum of the
# archives, which counts every object the linker will throw away, but the size
# of a real statically linked program that uses the engine.
# The static link has to CLOSE. A fully linked static executable with an
# undefined symbol left in it is a program that would fail at load, and the
# question round 2 needs answered before it writes a line of Rust is exactly
# this one. nm -u on the cross built binary is the whole answer.
undef="$("${host_triple}-nm" --undefined-only "${out}/bin/crengine_shim_test" 2>/dev/null |
	grep -v ' w ' || true)"
[ -z "${undef}" ] ||
	die "the cross built binary has undefined symbols, so the static link did not close:
${undef}"
echo "    nm finds no undefined symbol in the cross built binary"

# The published binary is left UNSTRIPPED on purpose: tests/89-crengine.sh
# repeats the nm question above, and nm on a stripped static binary says "no
# symbols" and exits, which would make that assertion pass by saying nothing.
# The stripped size is measured on a copy.
linked="$(stat -c%s "${out}/bin/crengine_shim_test")"
cp -f "${out}/bin/crengine_shim_test" "${builds}/strip-probe"
"${host_triple}-strip" --strip-all "${builds}/strip-probe"
linked_stripped="$(stat -c%s "${builds}/strip-probe")"
rm -f "${builds}/strip-probe"

{
	echo "crengine-ng ${cre_version}, cross built for armv7-unknown-linux-gnueabihf"
	echo ""
	echo "commit:          ${pinned}"
	echo "built:           $(date -u +%Y-%m-%dT%H:%M:%SZ)"
	echo "compiler:        $("${host_triple}-g++" --version | head -1)"
	echo "arch flags:      ${target_arch_flags}"
	echo "build type:      Release, static only, no LTO"
	echo ""
	echo "pinned sources (mainline/reader/sources.lock):"
	awk '$1 == "git" || $1 == "tar" { printf "  %-14s %-8s %s\n", $2, $3, $5 }' "${lock}"
	echo ""
	echo "archives (-type f: libpng.a and liblinebreak.a are symlinks to the"
	echo "two above them, and are not counted twice):"
	find "${out}/lib" -maxdepth 1 -type f -name '*.a' -printf '  %-28f %10s bytes\n' | sort
	echo ""
	echo "sum of archives:            $(find "${out}/lib" -maxdepth 1 -type f -name '*.a' -printf '%s\n' | awk '{s+=$1} END {print s}') bytes"
	echo "  Not the footprint. An archive holds every object the compiler made,"
	echo "  and the linker takes only the ones something reaches."
	echo "one statically linked user: ${linked} bytes, ${linked_stripped} stripped"
	echo "  (bin/crengine_shim_test, the headless test, cross built and static.)"
	echo "  The stripped number is what the reader will actually carry from the"
	echo "  engine side, because the linker takes only what is reached."
	echo ""
	echo "runtime data the engine reads from disk (share/crengine-ng):"
	echo "  $(find "${out}/share" -name '*.css' | wc -l) stylesheets, one per document format"
	echo "  $(find "${out}/share" -name '*.pattern' | wc -l) hyphenation pattern files"
	echo ""
	echo "NOT FLASHED. Nothing in this repository writes to the device."
} >"${out}/PROVENANCE.txt"

sed 's/^/  /' "${out}/PROVENANCE.txt"

step "done"
echo "  out/crengine/lib      the static archives, armv7"
echo "  out/crengine/include  the engine headers and crengine_shim.h"
echo "  out/crengine/share    the stylesheets and hyphenation patterns"
echo "  out/crengine/test     the pages and the cover as PGM, and the report"
echo "  the native build stays in the volume at ${native_prefix}"

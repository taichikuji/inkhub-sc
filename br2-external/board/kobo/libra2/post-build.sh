#!/usr/bin/env bash
#
# Buildroot post-build hook for board kobo/libra2.
#
# Runs with $1 = TARGET_DIR, after all packages have installed and the overlay
# has been copied in, before the rootfs images are generated.
#
# Environment it requires (build.sh sets these):
#   LIBRA2_LAYOUT_CONF   path to the repo's layout.conf
#   LIBRA2_VERSION       version string for /etc/libra2-linux-release
# Optional:
#   LIBRA2_MODULES_DIR   a directory holding <kernelrelease>/ module trees,
#                        grafted into /lib/modules. Round 1 boots the stock
#                        kernel, so its modules have to come from the backup
#                        image rather than from anything we built.
set -euo pipefail

target="${1:?post-build.sh needs TARGET_DIR}"

die() {
	printf 'post-build.sh: error: %s\n' "$*" >&2
	exit 1
}

[ -n "${LIBRA2_LAYOUT_CONF:-}" ] ||
	die "LIBRA2_LAYOUT_CONF is not set"
[ -f "${LIBRA2_LAYOUT_CONF}" ] ||
	die "LIBRA2_LAYOUT_CONF points at a file that does not exist: ${LIBRA2_LAYOUT_CONF}"
[ -n "${LIBRA2_VERSION:-}" ] ||
	die "LIBRA2_VERSION is not set"

install -d -m 0755 "${target}/etc/libra2-linux"
install -m 0644 "${LIBRA2_LAYOUT_CONF}" "${target}/etc/libra2-linux/layout.conf"

# The mountpoint has to exist in the image; the init script only creates it if
# the rootfs happens to be writable at that moment.
install -d -m 0755 "${target}/mnt/onboard"

cat >"${target}/etc/libra2-linux-release" <<EOF
LIBRA2_LINUX_VERSION="${LIBRA2_VERSION}"
LIBRA2_LINUX_BUILD_DATE="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
LIBRA2_LINUX_BUILDROOT="$(cat /usr/src/buildroot.version 2>/dev/null || echo unknown)"
EOF
chmod 0644 "${target}/etc/libra2-linux-release"

# And /usr/lib/os-release, which Buildroot writes as NAME=Buildroot and which
# fastfetch's OS module reads. Branded here so that the Buildroot image is not
# mislabelled either; the p1 builder rewrites it again on its own side, where
# the build number exists to go in it. The name comes from the overlay's
# os-name file, the one place it lives (tests/36-splash.sh enforces that).
repo="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../../.." && pwd)"
"${repo}/scripts/in-container/write-os-release.sh" \
	"${target}" \
	"${repo}/br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/os-name" \
	"${LIBRA2_VERSION}" ||
	die "could not write /usr/lib/os-release"

# The overlay copy does not always carry the execute bit through, and an init
# script that is not executable fails silently at boot.
#
# The udhcpc hook is in this list for a sharper version of the same reason:
# busybox's own default.script runs a hook only if it is a file AND executable
# ("[ -f ${hook} -a -x ${hook} ] || continue"), so a lost execute bit there is
# not an error message, it is a clock that stays at 1970 and a weather cell
# that never fills, with nothing anywhere saying why.
for s in "${target}"/etc/init.d/S*libra2-* \
	"${target}/usr/sbin/wifi" "${target}/usr/sbin/pm" \
	"${target}/usr/sbin/battery" \
	"${target}"/usr/sbin/libra2-* \
	"${target}"/usr/share/udhcpc/default.script.d/*; do
	[ -e "${s}" ] || continue
	chmod 0755 "${s}"
done

# The dbus package installs its own /etc/init.d/S30dbus, which starts the
# system bus at every boot. This image ships with Bluetooth off, the way stock
# does, and D-Bus exists here for exactly one client: bluetoothd. So the bus
# comes up with bluetoothd and goes down with it, both under
# S47libra2-bluetooth, and the unconditional starter is removed here rather
# than left to run a daemon nothing will talk to.
#
# Removed rather than never installed: DBUS_INSTALL_INIT_SYSV is inside
# Buildroot's own package, which this tree does not patch.
#
# Silence on the second run is correct, not suspicious: Buildroot's target/
# directory persists between builds and the package's install step does not
# re-run, so the file is already gone. What guards against this quietly
# becoming a no-op that matters is the assertion on the finished rootfs.tar -
# dbus-daemon present, /etc/init.d/S30dbus absent - in tests/53-bluetooth-userland.sh,
# which reads the shipped tarball rather than this script's intentions.
if [ -e "${target}/etc/init.d/S30dbus" ]; then
	rm -f "${target}/etc/init.d/S30dbus"
	printf 'post-build.sh: removed /etc/init.d/S30dbus (S47libra2-bluetooth owns the bus)\n'
fi

# What came in behind BlueZ, and is not going out with it.
#
# BR2_PACKAGE_BLUEZ5_STATIC pulls libglib2, dbus, readline and pcre2. Their
# libraries are the point; their command-line tools are not, and static musl
# makes each one two to three and a half megabytes of its own. Left alone they
# added 27 MB to an 11 MB rootfs, for a set of programs this device cannot use:
#
#   gio, gsettings, gresource, gapplication   GSettings, GIO modules and
#                                             desktop-file activation. There is
#                                             no dconf backend, no desktop file
#                                             and no session here.
#   gio-querymodules                          indexes loadable GIO modules.
#                                             This rootfs is static and has no
#                                             dynamic loader, so there can
#                                             never be one to index.
#   gi-compile-repository, gi-decompile-typelib, gi-inspect-typelib
#                                             GObject introspection tooling,
#                                             and Buildroot builds glib with
#                                             -Dintrospection=disabled, so
#                                             there are no typelibs on this
#                                             image to inspect.
#   pcre2grep, pcre2test                      pcre2 is here as a glib
#                                             dependency; busybox provides grep.
#   dbus-launch, dbus-run-session, dbus-update-activation-environment,
#   dbus-cleanup-sockets, dbus-test-tool      session-bus and desktop plumbing.
#                                             The only bus on this device is
#                                             the system bus S47libra2-bluetooth
#                                             starts.
#
# KEPT, deliberately: dbus-daemon and dbus-uuidgen, which S47libra2-bluetooth
# runs, and dbus-send and dbus-monitor, which are the only way to ask the bus
# what it is doing from a terminal. That is the same argument the defconfig
# makes for keeping iw: an appliance with no way to interrogate the thing that
# is misbehaving is a debugging dead end.
#
# Not done with a Buildroot hook on our own package, because none of these
# files is ours: they belong to three upstream packages that this board happens
# to select. Removing them here, once, is the honest place for a decision about
# what the image ships.
image_extras_removed=0
image_extras_bytes=0
for f in gio gsettings gresource gapplication gdbus gio-querymodules \
	gi-compile-repository gi-decompile-typelib gi-inspect-typelib \
	pcre2grep pcre2test \
	dbus-launch dbus-run-session dbus-update-activation-environment \
	dbus-cleanup-sockets dbus-test-tool; do
	path="${target}/usr/bin/${f}"
	[ -f "${path}" ] || continue
	image_extras_bytes=$((image_extras_bytes + $(stat -c%s "${path}")))
	rm -f "${path}"
	image_extras_removed=$((image_extras_removed + 1))
done
if [ "${image_extras_removed}" -gt 0 ]; then
	printf 'post-build.sh: removed %d unusable library tool(s) from /usr/bin, %d bytes\n' \
		"${image_extras_removed}" "${image_extras_bytes}"
fi

# gdbus is on that list and dbus-send is not, and the pair is worth a line: on
# a static musl build gdbus is 3.3 MB and dbus-send is 0.3 MB, and everything
# an interactive question needs can be asked with the small one.

# Buildroot's target/ directory is reused between builds, so a graft from an
# earlier run survives into the next one unless it is cleared. That is how a
# stale /lib/modules/4.1.15 from a synthetic test image ended up inside an
# image built from a real backup. Neither directory is created by any Buildroot
# package, so removing them here only ever removes a previous graft.
rm -rf "${target}/lib/modules" "${target}/drivers"

if [ -n "${LIBRA2_MODULES_DIR:-}" ]; then
	[ -d "${LIBRA2_MODULES_DIR}" ] ||
		die "LIBRA2_MODULES_DIR is not a directory: ${LIBRA2_MODULES_DIR}"

	# The graft is a rootfs overlay fragment rooted at /, so it can carry both
	# the stock layout (/drivers/<soc>/...) and the one depmod expects
	# (/lib/modules/<release>/...). A directory holding <release>/ directories
	# directly is also accepted, for images that really do use /lib/modules.
	overlay="${LIBRA2_MODULES_DIR}"
	if [ ! -d "${overlay}/lib/modules" ] && [ ! -d "${overlay}/drivers" ]; then
		shopt -s nullglob
		legacy=("${overlay}"/*/)
		shopt -u nullglob
		[ "${#legacy[@]}" -gt 0 ] ||
			die "LIBRA2_MODULES_DIR has no lib/modules, no drivers and no <kernelrelease>/ directory: ${overlay}"
		staged="$(mktemp -d)"
		install -d -m 0755 "${staged}/lib/modules"
		cp -a "${overlay}"/. "${staged}/lib/modules/"
		overlay="${staged}"
		printf 'post-build.sh: treating %s as /lib/modules content\n' "${LIBRA2_MODULES_DIR}"
	fi

	# An empty /lib/modules version directory is exactly what a stock Libra 2
	# ships, and it is not a graft. Count real modules, and refuse without.
	ko_count="$(find "${overlay}" -name '*.ko' | wc -l | tr -d ' ')"
	[ "${ko_count}" -gt 0 ] ||
		die "the module graft at ${LIBRA2_MODULES_DIR} contains no .ko files.
Round 1 boots the stock kernel; a rootfs that cannot load a module cannot bring
up USB gadget ethernet, which is the only debug lifeline. Refusing to build it."

	cp -a "${overlay}"/. "${target}/"

	{
		echo "# Kernel modules grafted from a stock backup, not built here."
		echo "# Source: ${LIBRA2_MODULES_DIR}"
		echo "# Grafted: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
		echo "# Total .ko files: ${ko_count}"
		echo
		if [ -d "${target}/lib/modules" ]; then
			echo "/lib/modules:"
			for r in "${target}"/lib/modules/*/; do
				[ -d "${r}" ] || continue
				printf '  %s  %s modules\n' "$(basename "${r}")" \
					"$(find "${r}" -name '*.ko' | wc -l | tr -d ' ')"
			done
		fi
		if [ -d "${target}/drivers" ]; then
			echo "/drivers (stock paths, kept for fidelity):"
			for r in "${target}"/drivers/*/; do
				[ -d "${r}" ] || continue
				printf '  %s  %s modules\n' "$(basename "${r}")" \
					"$(find "${r}" -name '*.ko' | wc -l | tr -d ' ')"
			done
		fi
		echo
		echo "# Modules present, by name:"
		find "${target}/lib/modules" -name '*.ko' -printf '  %f\n' 2>/dev/null | sort
	} >"${target}/etc/libra2-linux/modules-provenance"
	chmod 0644 "${target}/etc/libra2-linux/modules-provenance"

	printf 'post-build.sh: grafted %s kernel module(s)\n' "${ko_count}"
else
	cat >"${target}/etc/libra2-linux/modules-provenance" <<'EOF'
# NO KERNEL MODULES GRAFTED.
#
# This image was built without --modules-from, so /lib/modules is empty.
# Round 1 boots the STOCK kernel, which means USB gadget ethernet - the only
# debug lifeline - will not come up unless the stock kernel has the gadget
# drivers built in.
#
# Do not flash this image to the device. Rebuild with:
#   ./mkrootfs.sh --modules-from <backup.img>
EOF
	chmod 0644 "${target}/etc/libra2-linux/modules-provenance"
	printf 'post-build.sh: WARNING no LIBRA2_MODULES_DIR, /lib/modules will be empty\n' >&2
fi

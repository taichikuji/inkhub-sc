################################################################################
#
# bluez5_static
#
# BlueZ 5.79, built the way this image needs it: fully static against musl,
# bluetoothd, bluetoothctl and btmon, HID, HoG, A2DP and AVRCP on, everything
# else off.
#
# WHY THIS IS NOT package/bluez5_utils. Buildroot's own bluez5_utils carries
#
#     depends on !BR2_STATIC_LIBS # uses dlfcn
#
# in its Config.in, and this defconfig sets BR2_STATIC_LIBS=y, so the in-tree
# package is invisible to us. The guard is real for the default upstream build
# and wrong for ours, and docs/bluetooth-static-prototype.md is the proof
# rather than the opinion: dlopen is reached only through
# external_plugin_init(), which sits behind IS_ENABLED(EXTERNAL_PLUGINS), a
# compile-time 0 here; -Wl,--export-dynamic and the version script are both
# inside "if EXTERNAL_PLUGINS" in Makefile.am, so a static link never sees
# either; and PLUGINDIR is empty in this configuration, which makes that
# function return before it can do anything anyway.
#
# WHY THE NAME IS NOT bluez5_utils EITHER. Buildroot includes every
# package/*/*.mk unconditionally, so a br2-external package sharing a name
# with an in-tree one gives duplicate make targets and the build dies before
# it starts. Learned in the prototype; see that document's second deviation.
#
# The four patches are Buildroot's own, copied byte for byte from
# package/bluez5_utils/ at 2025.02.6 (the musl MAX_INPUT fix, the writable
# config files, and the two that let HID and HoG be compiled independently).
# Copied rather than referenced because a br2-external package cannot reach
# into the Buildroot tree for its patch directory, and the hash file is
# Buildroot's too, so the same tarball bytes are demanded here.
#
################################################################################

BLUEZ5_STATIC_VERSION = 5.79
BLUEZ5_STATIC_SOURCE = bluez-$(BLUEZ5_STATIC_VERSION).tar.xz
BLUEZ5_STATIC_SITE = $(BR2_KERNEL_MIRROR)/linux/bluetooth
BLUEZ5_STATIC_INSTALL_STAGING = YES
BLUEZ5_STATIC_LICENSE = GPL-2.0+, LGPL-2.1+
BLUEZ5_STATIC_LICENSE_FILES = COPYING COPYING.LIB
BLUEZ5_STATIC_CPE_ID_VENDOR = bluez
BLUEZ5_STATIC_CPE_ID_PRODUCT = bluez

# Required because 0002-Leave-config-files-writable-for-owner.patch touches
# Makefile.am. Buildroot's own package says the same thing for the same reason.
BLUEZ5_STATIC_AUTORECONF = YES

BLUEZ5_STATIC_DEPENDENCIES = dbus libglib2 readline

# THE ONE LINK FLAG. Static libreadline.a leaves the terminfo entry points
# unresolved - tputs, tgetflag, and the PC/BC/UP globals - because on a static
# link there is no DT_NEEDED to drag libncurses in behind it. BlueZ sets
# READLINE_LIBS to "-lreadline" and nothing else, so every readline-linked
# program in the tree fails to link: client/bluetoothctl, and also the noinst
# tools BlueZ builds whenever the client is on and never installs
# (bluetooth-player, btmgmt, obexctl, obex-client-tool), which are built
# regardless of --disable-tools and --disable-obex.
#
# Automake appends $(LIBS) last on every link line, which is exactly where the
# terminfo library has to go. The target ncurses here is the non-wide build, so
# the name is -lncurses and not -lncursesw.
BLUEZ5_STATIC_CONF_ENV = LIBS="-lncurses"

# The option set, exhaustive on purpose and in the same spirit as the
# fastfetch package's list of OFFs: what this image ships must be a property of
# this file, not of what happened to be found in the container.
#
# --enable-client   bluetoothctl, which the launcher drives through
#                   /usr/sbin/libra2-bt (docs/apps.md section 9).
# --enable-hid      the input plugin: classic HID keyboards and page turners.
# --enable-hog      HID over GATT: the BLE half of the same job. The two are
#                   separable only because of patches 0003 and 0004.
# --enable-a2dp     round 34a, and the reversal of this file's oldest
#                   sentence. See below.
# --enable-avrcp    not a choice beside it; see below.
# --enable-monitor  btmon, round 34a. See below.
# --disable-network no BNEP, no PAN. There is nothing on this device that
#                   wants to route over Bluetooth.
# --disable-obex    no file transfer profile, and no libical dependency.
# --disable-mesh    no mesh, and no ell dependency.
# --disable-external-plugins  the whole reason the static link works.
#
# ROUND 34a: AUDIO WAS ABSENT BY INTENT, AND THE INTENT IS REVERSED.
#
# What this file used to say was true and was never the whole reason: "a2dp,
# avrcp, bap, bass, mcp and vcp are all off because this board has no codec, no
# speaker and no source of sound". The board still has none of those and never
# will. What changed is the ruling of 5 September 2026: audiobooks and podcasts
# through a Bluetooth speaker or a pair of headphones, which Kobo refuses
# outside its own store (docs/plans/round-34-audio.md). The SINK is the codec.
# There is nothing to play through on the board and everything to play through
# over the radio, and an image with the A2DP plugin off cannot offer a speaker
# a profile to connect at all.
#
# That was not an abstraction on the bench. On 7 September 2026 a UE Wonderboom
# 2 paired, exchanged keys, and was dropped by the remote side with mgmt reason
# 3 a moment later: with a2dp disabled bluetoothd had no profile to give it.
# The kernel half of the same failure is mainline/patches/0040.
#
# A2DP IS WHAT bluealsa NEEDS, AND IT NEEDS ALL THREE OF ITS INTERFACES.
# profiles/audio/media.c is org.bluez.Media1 and org.bluez.MediaEndpoint1, and
# profiles/audio/transport.c is org.bluez.MediaTransport1; both are built under
# "if A2DP" in Makefile.plugins, and bluealsa registers an endpoint through the
# first and takes its transport through the third. Without this flag there is
# no bluez_alsa_static.
#
# AVRCP IS NOT A SECOND CHOICE. It is a link-time requirement of the first:
# transport.c calls avrcp_set_volume() and media.c calls
# avrcp_register_player(), avrcp_unregister_player(), avrcp_player_event() and
# avrcp_get_target_player_by_device(), every one of which is defined only in
# profiles/audio/avrcp.c and built only under "if AVRCP". avrcp.h carries no
# stubs, so --enable-a2dp --disable-avrcp does not link. Buildroot's own
# package turns the whole audio set on as one block for this reason; ours names
# each flag because what this image ships must be a property of this file.
#
# It is also what the volume row is made of: bluealsa writes the sink's level
# to org.bluez.MediaTransport1's Volume property, and BlueZ turns that into an
# AVRCP SetAbsoluteVolume (profiles/audio/transport.c).
#
# AND NEITHER ARE asha, bap AND bass, WHICH IS NOT WHAT THIS ROUND INTENDED.
# The intention was classic A2DP alone: LE Audio is a different stack for a
# different generation of hardware, it is more binary and more attack surface,
# and every speaker and every pair of headphones a reader already owns speaks
# A2DP. The first build with --enable-a2dp and those three off did not link,
# and the reason is a fact about BlueZ 5.79 rather than a preference:
#
#     profiles/audio/bluetoothd-transport.o: in function
#     `transport_asha_set_volume': undefined reference to
#     `bt_asha_device_set_volume'
#     ... and eleven more bt_asha_device_* symbols, and `bass_req_bcode'
#
# profiles/audio/transport.c is ONE file serving the A2DP, ASHA and BAP
# transports, and Makefile.plugins builds it under "if A2DP" alone. It calls
# thirteen bt_asha_device_* functions, defined only in profiles/audio/asha.c
# under "if ASHA", and bass_req_bcode(), defined only in profiles/audio/bass.c
# under "if BASS"; bass.c in turn is built on bap's stream type. There are no
# stubs for any of them. So --enable-a2dp --disable-asha --disable-bass does
# not produce a bluetoothd, whatever the help text implies, and Buildroot's own
# package turning the whole audio block on as one is not laziness.
#
# The three are on because A2DP cannot be had without them, and that is said
# here rather than left to look like a choice. mcp, vcp and the rest stay off:
# nothing in transport.c or media.c reaches for them, and the build proves it.
# If a later BlueZ separates transport.c, this is the comment to come back to.
#
# NEITHER FLAG ADDS A DEPENDENCY. BlueZ does not encode: it negotiates codec
# capabilities over AVDTP and hands the transport to whoever asked for it, so
# there is no libsbc here and no new entry in BLUEZ5_STATIC_DEPENDENCIES.
# bluez_alsa_static is the package that pulls sbc, because it is the one that
# turns samples into a stream.
#
# --enable-monitor IS btmon, AND ROUND 34a IS WHERE THE DEVICE EARNS AN EYE.
# The bonding diagnosis of 7 September was made from bluetoothd's debug output
# and kernel source alone, because this image has no HCI-level trace at all: a
# question as plain as "what did the controller actually answer" could not be
# asked on the device. btmon is BlueZ's own monitor, it reads the kernel's
# hci_mon channel and needs no library this build does not already have, and it
# is one binary rather than a second package. It is a diagnostic and nothing on
# this device runs it by itself.
BLUEZ5_STATIC_CONF_OPTS = \
	--enable-library \
	--disable-cups \
	--disable-manpages \
	--disable-asan \
	--disable-lsan \
	--disable-ubsan \
	--disable-pie \
	--with-dbusconfdir=/usr/share \
	--disable-external-plugins \
	--enable-client \
	--enable-hid \
	--enable-hog \
	--disable-network \
	--disable-obex \
	--disable-mesh \
	--disable-external-ell \
	--enable-monitor \
	--disable-tools \
	--disable-experimental \
	--enable-a2dp \
	--enable-asha \
	--enable-avrcp \
	--enable-bap \
	--enable-bass \
	--disable-mcp \
	--disable-vcp \
	--disable-health \
	--disable-midi \
	--disable-nfc \
	--disable-sap \
	--disable-sixaxis \
	--disable-deprecated \
	--disable-test \
	--disable-hid2hci \
	--disable-udev \
	--disable-systemd

# No BLUEZ5_STATIC_INSTALL_INIT_SYSV, deliberately. Buildroot's bluez5_utils
# ships an S40bluetoothd that starts the daemon at every boot; this image ships
# with the radio off, as stock does, and S47libra2-bluetooth starts bluetoothd
# only when the switch file on the card says on. See docs/apps.md section 9.

# /var/lib/bluetooth is where the pairing keys go, and bluetoothd creates it
# itself on first run. It is made here as well so the directory exists with the
# right mode in a fresh image rather than being created 0755 by a daemon
# running as root at some later moment.
define BLUEZ5_STATIC_MAKE_STATE_DIR
	$(INSTALL) -d -m 0700 $(TARGET_DIR)/var/lib/bluetooth
endef
BLUEZ5_STATIC_POST_INSTALL_TARGET_HOOKS += BLUEZ5_STATIC_MAKE_STATE_DIR

# This rootfs has no dynamic loader at all, so a dynamically linked binary here
# is not a slower binary, it is one that cannot start. Checked rather than
# assumed, the same way the fastfetch package checks it: readelf -d on a static
# ELF prints no NEEDED entry.
define BLUEZ5_STATIC_LINKAGE_CHECK
	$(Q)for b in $(TARGET_DIR)/usr/libexec/bluetooth/bluetoothd \
		$(TARGET_DIR)/usr/bin/bluetoothctl \
		$(TARGET_DIR)/usr/bin/btmon; do \
		if $(TARGET_READELF) -d "$$b" 2>/dev/null | grep -q NEEDED; then \
			echo "bluez5_static: $$b is dynamically linked, and this" \
				"rootfs has no loader to run it with" >&2; \
			exit 1; \
		fi; \
	done
endef
BLUEZ5_STATIC_POST_INSTALL_TARGET_HOOKS += BLUEZ5_STATIC_LINKAGE_CHECK

$(eval $(autotools-package))

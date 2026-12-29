################################################################################
#
# bluez_alsa_static
#
# BlueALSA 4.3.1, built the way this image needs it: fully static against musl,
# the daemon and its command-line client, SBC and nothing else.
#
# WHAT IT IS FOR. BlueZ negotiates an A2DP transport and never encodes a
# sample; something has to turn PCM frames into an SBC stream and put them on
# the L2CAP socket BlueZ hands over. bluealsa is that something. Round 34's
# ruling of 5 September 2026 is audiobooks and podcasts over a Bluetooth
# speaker or headphones, and this package is the whole of the encoding half.
#
# WHY THIS IS NOT package/bluez-alsa. Buildroot's own carries
#
#     depends on !BR2_STATIC_LIBS # bluez5
#
# and this defconfig sets BR2_STATIC_LIBS=y, so the in-tree package is
# invisible to us. Read the annotation: the guard is not bluez-alsa's, it is
# INHERITED from package/bluez5_utils, whose Config.in says
# "depends on !BR2_STATIC_LIBS # uses dlfcn". It arrived with the package in
# its first commit (36f2d55, "bluez-alsa: new package", April 2018) beside four
# other lines annotated "# bluez5", and nobody has revisited it since. This
# tree already retired the premise: br2-external/package/bluez5_static is that
# same BlueZ built static and running on the bench.
#
# bluez-alsa's own source has no dynamic loading in it at all. The whole tree
# names dlsym once, in configure.ac, inside the --enable-test leg:
#
#     AC_SEARCH_LIBS([dlsym], [dl], ...)
#
# and --disable-test is passed below.
#
# WHY THE NAME IS NOT bluez-alsa EITHER. Buildroot includes every
# package/*/*.mk unconditionally, so a br2-external package sharing a name with
# an in-tree one gives duplicate make targets and the build dies before it
# starts. Same lesson, same shape, as bluez5_static and avahi_static.
#
# WHAT IS NOT SHIPPED, AND WHY THAT IS NOT A COMPROMISE. bluez-alsa's usual
# front door is an ALSA PCM plugin, libasound_module_pcm_bluealsa.so, which
# alsa-lib dlopens by name. That cannot work here twice over: this rootfs has
# no dynamic loader, and Buildroot's own alsa-lib passes --without-libdl under
# BR2_STATIC_LIBS, which compiles the body of snd_dlopen() out so that it
# returns NULL for every module name. So the plugin is not installed and no
# ALSA device is ever opened.
#
# The daemon's OTHER interface is the one this project uses, and it is the
# first-class one rather than a fallback: org.bluealsa on the system bus.
# A client calls Open() on the PCM object and gets back two descriptors - the
# write end of a pipe for interleaved S16_LE frames, and a SOCK_SEQPACKET
# socket that takes the words Drain, Drop, Pause and Resume. That is what round
# 34b's player will write to, and what the Bluetooth page's volume row reads
# and writes as the PCM's Volume property. docs/bluetooth-audio-survey.md has
# the object paths, the property signatures and the sources they were read out
# of.
#
# THE VERSION IS BUILDROOT'S, 4.3.1, AND NOT UPSTREAM'S 5.0.0. Same reason the
# hash file is Buildroot's: 4.3.1 is the release Buildroot 2025.02.6 pins and
# whose bytes it vouches for, and the tarball fetched in the build container on
# 7 September 2026 hashed to exactly that. 5.0.0 landed on 27 August 2026,
# renames the daemon to bluealsad, renames Sampling to Rate and changes Volume
# from a packed uint16 to a byte array, and is worth taking later on its own
# terms rather than as an unpinned side effect of this round.
#
################################################################################

BLUEZ_ALSA_STATIC_VERSION = 4.3.1
BLUEZ_ALSA_STATIC_SITE = $(call github,Arkq,bluez-alsa,v$(BLUEZ_ALSA_STATIC_VERSION))
BLUEZ_ALSA_STATIC_LICENSE = MIT
BLUEZ_ALSA_STATIC_LICENSE_FILES = LICENSE

# The release is a git tag with no configure script in it.
BLUEZ_ALSA_STATIC_AUTORECONF = YES

# What configure.ac asks for, in its own order: alsa, bluez >= 5.51,
# dbus-1 >= 1.6, gio-unix-2.0, glib-2.0 >= 2.58.2 and sbc >= 1.5.
#
# alsa-lib is here because the configure script demands it unconditionally
# (PKG_CHECK_MODULES([ALSA], [alsa])), not because this image opens an ALSA
# device: there is no sound hardware on this board and no CONFIG_SOUND in the
# kernel fragment. With --disable-midi the daemon's only ALSA symbols go away
# and a static link pulls nothing in behind them.
#
# sbc is the encoder, and it is the one dependency that is really about audio.
# BlueZ does not need it and does not have it; this package does, because this
# is the program that turns samples into a stream.
BLUEZ_ALSA_STATIC_DEPENDENCIES = \
	host-pkgconf \
	alsa-lib \
	bluez5_static \
	dbus \
	libglib2 \
	sbc

# The option set, exhaustive on purpose, in the same spirit as bluez5_static's
# and fastfetch's: what this image ships must be a property of this file.
#
# --enable-cli        bluealsa-cli, which is how a bench session reads and sets
#                     a sink's volume by hand and is the reference for what
#                     /usr/sbin/libra2-bt does through D-Bus.
# --disable-aplay     bluealsa-aplay plays a bluealsa PCM OUT to an ALSA
#                     device, which is the A2DP SINK role: the device being the
#                     speaker. This device is the source, and there is no ALSA
#                     device here to play to.
# --disable-a2dpconf  a codec-capability decoder for a developer's desk.
# --disable-hcitop    a curses top for HCI traffic; wants libbsd and ncurses.
# --disable-rfcomm    the HFP/HSP console; wants readline, and this device is
#                     not a headset.
# --disable-test      the unit tests, which are the one thing in this tree that
#                     names dlsym, and which want check and sndfile.
# --disable-manpages  no man pages in this image at all.
# --disable-systemd   there is no systemd here; S47libra2-bluetooth starts and
#                     stops this the way it starts and stops bluetoothd.
# --disable-midi      drops the ALSA sequencer path, which is the daemon's only
#                     real use of alsa-lib.
# --disable-msbc      wideband speech for HFP, which wants spandsp. This device
#                     is not a headset and has no microphone.
# --disable-ofono     no oFono on this image, so no external HFP.
# --disable-upower    no UPower either; the battery is libra2-powerd's.
# --disable-payloadcheck, --disable-debug-time  developer instrumentation.
#
# THE CODECS, AND THE ONE THAT IS NOT OPTIONAL. SBC is mandatory in A2DP and
# bluealsa will not let it be turned off. Everything else is off:
#
# --disable-aac  FDK AAC IS NOT SHIPPED, AND THAT IS A LICENCE DECISION BEFORE
#                it is a size one. The Fraunhofer FDK AAC licence forbids
#                charging a copyright licence fee for redistribution and grants
#                no patent licence at all ("NO EXPRESS OR IMPLIED LICENSES TO
#                ANY PATENT CLAIMS ... ARE GRANTED"). Debian holds it non-free,
#                Fedora reclassified it as not-allowed in August 2022, and the
#                FSF lists it as incompatible with every version of the GPL.
#                This image is statically linked throughout and ships BlueZ
#                under GPL-2.0+, so a GPL-incompatible codec in it would be an
#                argument nobody needs to have. It also costs about 848 kB
#                installed on armhf and drags static libstdc++ behind it.
#
#                And it buys nothing here. SBC at bluealsa's default quality of
#                "high" is 198 kbps mono and 345 kbps stereo, well above the 32
#                to 128 kbps an audiobook or a podcast is distributed at in the
#                first place: the source file is the ceiling, not the encode.
#
# --disable-aptx, --disable-aptx-hd, --disable-ldac, --disable-lc3plus,
# --disable-lc3-swb, --disable-opus, --disable-faststream: proprietary or
#                unnecessary, every one of them a dependency this image does
#                not have and a codec no speaker requires.
# --disable-mp3lame, --disable-mpg123: MP3 is a HFP/HSP-side decoder here and
#                this device is not a headset.
BLUEZ_ALSA_STATIC_CONF_OPTS = \
	--enable-cli \
	--disable-aplay \
	--disable-a2dpconf \
	--disable-hcitop \
	--disable-rfcomm \
	--disable-test \
	--disable-manpages \
	--disable-systemd \
	--disable-midi \
	--disable-msbc \
	--disable-ofono \
	--disable-upower \
	--disable-payloadcheck \
	--disable-debug \
	--disable-debug-time \
	--disable-aac \
	--disable-aptx \
	--disable-aptx-hd \
	--disable-faststream \
	--disable-lc3plus \
	--disable-lc3-swb \
	--disable-ldac \
	--disable-mp3lame \
	--disable-mpg123 \
	--disable-opus \
	--without-bash-completion

# THE D-BUS POLICY FILE, AND IT IS NOT WHERE BlueZ PUTS ITS OWN. bluez5_static
# passes --with-dbusconfdir=/usr/share because BlueZ appends "/dbus-1/system.d"
# to it; bluez-alsa appends nothing, so the same value would leave the policy at
# /usr/share/bluealsa.conf, which is what the first build of this package did.
# The system bus denies every name it has no rule for, so without the file in
# the directory dbus-daemon actually reads, bluealsa cannot own org.bluealsa and
# nothing can reach it. The whole path is given here for that reason.
BLUEZ_ALSA_STATIC_CONF_OPTS += \
	--with-dbusconfdir=/usr/share/dbus-1/system.d

# THE ALSA PLUGIN DIRECTORY IS NAMED AND IS NEVER READ. src/Makefile.am has
# "SUBDIRS = asound" with no condition on it, so the plugin sources are entered
# whatever this package wants; under BR2_STATIC_LIBS the autotools
# infrastructure passes --disable-shared, and libtool's -module with shared
# linking off produces a .a and a .la and no loadable object at all - measured,
# 7 September 2026, and the reason the drop hook below removes those two
# suffixes and not .so. The directories are named so that what has to be
# removed is in a place this file chose.
BLUEZ_ALSA_STATIC_CONF_OPTS += \
	--with-alsaplugindir=/usr/lib/alsa-lib \
	--with-alsaconfdir=/etc/alsa/conf.d

# No BLUEZ_ALSA_STATIC_INSTALL_INIT_SYSV, deliberately, and for
# bluez5_static's reason: this image ships with the radio off and
# S47libra2-bluetooth starts what the switch file asks for. A daemon started at
# every boot would hold a D-Bus name on a device whose owner has never turned
# Bluetooth on.

# This rootfs has no dynamic loader at all, so a dynamically linked binary here
# is not a slower binary, it is one that cannot start. Checked rather than
# assumed, exactly as bluez5_static checks it, and this package is where the
# check earns its keep: nothing upstream has ever documented a static build of
# bluealsa, so this is the assertion that says whether ours is one.
define BLUEZ_ALSA_STATIC_LINKAGE_CHECK
	$(Q)for b in $(TARGET_DIR)/usr/bin/bluealsa \
		$(TARGET_DIR)/usr/bin/bluealsa-cli; do \
		if [ ! -f "$$b" ]; then \
			echo "bluez_alsa_static: $$b was not installed" >&2; \
			exit 1; \
		fi; \
		if $(TARGET_READELF) -d "$$b" 2>/dev/null | grep -q NEEDED; then \
			echo "bluez_alsa_static: $$b is dynamically linked, and this" \
				"rootfs has no loader to run it with" >&2; \
			exit 1; \
		fi; \
	done
endef
BLUEZ_ALSA_STATIC_POST_INSTALL_TARGET_HOOKS += BLUEZ_ALSA_STATIC_LINKAGE_CHECK

# And the plugin that cannot be loaded is not left lying about. What the build
# leaves in /usr/lib/alsa-lib is a static archive and a libtool descriptor for a
# module nothing can ever load, and /etc/alsa/conf.d/20-bluealsa.conf is an ALSA
# configuration file that defines a "bluealsa" PCM in terms of it. Three files
# that can only mislead the next person to look, on a rootfs where the only door
# into this daemon is D-Bus. The two directories go with them when they are
# empty; the rmdir is allowed to fail, because another package may put something
# else there.
define BLUEZ_ALSA_STATIC_DROP_ALSA_PLUGIN
	$(Q)rm -f $(TARGET_DIR)/usr/lib/alsa-lib/libasound_module_ctl_bluealsa.* \
		$(TARGET_DIR)/usr/lib/alsa-lib/libasound_module_pcm_bluealsa.* \
		$(TARGET_DIR)/etc/alsa/conf.d/20-bluealsa.conf
	$(Q)rmdir $(TARGET_DIR)/usr/lib/alsa-lib $(TARGET_DIR)/etc/alsa/conf.d \
		2>/dev/null || true
endef
BLUEZ_ALSA_STATIC_POST_INSTALL_TARGET_HOOKS += BLUEZ_ALSA_STATIC_DROP_ALSA_PLUGIN

# The policy file is where dbus-daemon reads them, or this package has produced
# a daemon that cannot own its name. Checked here rather than discovered on a
# device, where the symptom is a speaker that pairs, connects and plays nothing.
define BLUEZ_ALSA_STATIC_POLICY_CHECK
	$(Q)if [ ! -f $(TARGET_DIR)/usr/share/dbus-1/system.d/bluealsa.conf ]; then \
		echo "bluez_alsa_static: no bluealsa.conf under" \
			"/usr/share/dbus-1/system.d, so the system bus will refuse" \
			"org.bluealsa to the daemon" >&2; \
		exit 1; \
	fi
endef
BLUEZ_ALSA_STATIC_POST_INSTALL_TARGET_HOOKS += BLUEZ_ALSA_STATIC_POLICY_CHECK

$(eval $(autotools-package))

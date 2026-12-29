################################################################################
#
# avahi_static
#
# Avahi 0.8, built the way this image needs it: fully static against musl,
# avahi-daemon plus the two client tools that are worth carrying, IPv4 only,
# and nothing else at all.
#
# WHY THIS IS NOT package/avahi. Buildroot's own avahi carries
#
#     depends on !BR2_STATIC_LIBS
#
# in its Config.in, and this defconfig sets BR2_STATIC_LIBS=y, so the in-tree
# package is invisible to us. The guard is about the parts of avahi that are
# loadable modules or bindings for a runtime that loads them - the Bonjour
# compatibility library, the Python bindings, the GTK, Qt and Mono front ends -
# and every one of those is off in the option set below. What is left is a
# daemon, two command line clients and the libraries they link, none of which
# calls dlopen at all: the only dlopen in the whole 0.8 tree is in the Python
# and Mono bindings. Proven rather than assumed, the way bluez5_static's guard
# was: the linkage check at the foot of this file refuses an image whose
# avahi-daemon carries a NEEDED entry.
#
# WHY THE NAME IS NOT avahi EITHER. Buildroot includes every package/*/*.mk
# unconditionally, so a br2-external package sharing a name with an in-tree one
# gives duplicate make targets and the build dies before it starts. That is the
# lesson br2-external/package/bluez5_static records at length.
#
# ONE PATCH RIDES WITH IT, Buildroot's own
# 0001-Fix-NULL-pointer-crashes-from-175.patch, copied byte for byte from
# package/avahi/ at 2025.02.6. It is upstream commit 9d31939e and it is
# CVE-2021-36217: "ping .local" crashes avahi-daemon on an assertion. Copied
# rather than referenced because a br2-external package cannot reach into the
# Buildroot tree for its patch directory. Buildroot's second patch,
# 0002-remove-imp-from-py-compile.patch, is NOT copied: it touches
# py-compile, and the Python bindings are off here, so there is nothing for it
# to patch.
#
################################################################################

AVAHI_STATIC_VERSION = 0.8
AVAHI_STATIC_SOURCE = avahi-$(AVAHI_STATIC_VERSION).tar.gz
AVAHI_STATIC_SITE = https://github.com/lathiat/avahi/releases/download/v$(AVAHI_STATIC_VERSION)
AVAHI_STATIC_LICENSE = LGPL-2.1+
AVAHI_STATIC_LICENSE_FILES = LICENSE
AVAHI_STATIC_CPE_ID_VENDOR = avahi
AVAHI_STATIC_CPE_ID_PRODUCT = avahi
AVAHI_STATIC_INSTALL_STAGING = YES

# CVE-2021-26720 is an issue in avahi-daemon-check-dns.sh, which is part of the
# Debian packaging and not part of upstream avahi. Buildroot's own package says
# the same thing for the same reason.
AVAHI_STATIC_IGNORE_CVES += CVE-2021-26720

# Fixed by 0001-Fix-NULL-pointer-crashes-from-175.patch, above.
AVAHI_STATIC_IGNORE_CVES += CVE-2021-36217

AVAHI_STATIC_DEPENDENCIES = host-pkgconf dbus expat libdaemon $(TARGET_NLS_DEPENDENCIES)

# DISABLE_SYSTEMD, because this image has busybox init and no systemd, and
# without it avahi compiles in a sd_notify path for a manager that is not there.
# Buildroot's own package sets exactly this pair.
AVAHI_STATIC_CONF_ENV = \
	avahi_cv_sys_cxx_works=yes \
	DATADIRNAME=share \
	CFLAGS="$(TARGET_CFLAGS) -DDISABLE_SYSTEMD"

AVAHI_STATIC_MAKE_OPTS += LIBS=$(TARGET_NLS_LIBS)

# The option set, exhaustive on purpose and in the same spirit as the
# bluez5_static and fastfetch packages' lists of OFFs: what this image ships
# must be a property of this file, not of what happened to be found in the
# container.
#
# --with-xml=expat        the daemon parses its static service files with it,
#                         and expat is the smaller of the two choices.
# --with-dbus-sys=...     where the bus policy file goes. dbus-daemon on this
#                         image reads /usr/share/dbus-1/system.d, which is
#                         where bluez5_static puts its own policy too.
# --disable-autoipd       no IPv4LL. This device gets its address from DHCP on
#                         a home network; a 169.254 address configured behind
#                         the reader's back is not a thing this round asks for.
# --disable-compat-libdns_sd, --disable-compat-howl
#                         the Bonjour and Howl shims. Nothing on this image
#                         links against either, and they are the parts of avahi
#                         that a static build has any question about.
# --disable-python, --disable-python-dbus, --disable-pygobject, --disable-mono,
# --disable-monodoc       bindings for runtimes this image does not have.
# --disable-glib, --disable-gobject
#                         libglib2 IS in this image, for BlueZ, and avahi is
#                         still built without it: the glib main loop bindings
#                         are for programs that have a glib main loop, and
#                         avahi-daemon has its own.
# --disable-gtk, --disable-gtk3, --disable-qt3, --disable-qt4, --disable-qt5
#                         there is no toolkit on this device.
# --disable-libevent      the same argument as glib.
# --disable-gdbm, --disable-dbm
#                         the service type database avahi-browse can print
#                         friendly names out of. It is a nicety in a debugging
#                         tool, and it would be a database file on a 256 MiB
#                         partition.
# --disable-introspection, --disable-stack-protector, --disable-tests,
# --disable-core-docs, --disable-manpages
#                         Buildroot's own set, for Buildroot's own reasons.
# --with-distro=none      no distribution init scripts. This image's daemon is
#                         started by /usr/sbin/libra2-mdns and by nothing else.
# --with-systemdsystemunitdir=no
#                         and no unit file either.
AVAHI_STATIC_CONF_OPTS = \
	--with-xml=expat \
	--with-dbus-sys=/usr/share/dbus-1/system.d \
	--with-avahi-user=avahi \
	--with-avahi-group=avahi \
	--with-autoipd-user=avahi \
	--with-autoipd-group=avahi \
	--with-distro=none \
	--with-systemdsystemunitdir=no \
	--disable-autoipd \
	--disable-compat-libdns_sd \
	--disable-compat-howl \
	--disable-python \
	--disable-python-dbus \
	--disable-pygobject \
	--disable-mono \
	--disable-monodoc \
	--disable-glib \
	--disable-gobject \
	--disable-gtk \
	--disable-gtk3 \
	--disable-qt3 \
	--disable-qt4 \
	--disable-qt5 \
	--disable-libevent \
	--disable-gdbm \
	--disable-dbm \
	--disable-introspection \
	--disable-stack-protector \
	--disable-tests \
	--disable-core-docs \
	--disable-manpages

# The unprivileged user avahi-daemon drops to once it has its sockets. Copied
# from Buildroot's package/avahi/avahi.mk, which is where the numbers -1 -1
# ("pick a uid and a gid") and the empty password field come from.
define AVAHI_STATIC_USERS
	avahi -1 avahi -1 * - - -
endef

# Two things avahi installs that this image must not carry.
#
# THE INIT SCRIPT. Buildroot's package installs an S50avahi-daemon that starts
# the daemon at every boot. This one comes up with the Wi-Fi link and goes down
# with it, under /usr/sbin/libra2-mdns, because a responder announcing a device
# that has no address on any network is a daemon answering questions nobody can
# ask. --with-distro=none already stops avahi's own; this sweeps whatever the
# install step leaves behind, exactly as Buildroot's package does.
#
# THE DEFAULT SERVICES. avahi ships ssh.service and sftp-ssh.service, which
# would advertise this device's dropbear to every machine on the network the
# moment the daemon started. SSH here is the debug lifeline over the USB cable
# (docs/apps.md), not something a reader asked to publish, and nothing in this
# round's brief publishes it. The only service files on this image are the ones
# a running program writes and takes away again.
#
# THE DNSCONFD. avahi-dnsconfd rewrites /etc/resolv.conf from DNS servers it
# hears announced on the network. This device's resolver is configured by
# udhcpc from its own lease and by nothing else, and a daemon that edits the
# resolver behind that is a fault nobody would find. It has no configure
# switch, so it goes here.
define AVAHI_STATIC_REMOVE_WHAT_THIS_IMAGE_DOES_NOT_RUN
	rm -rf $(TARGET_DIR)/etc/init.d/avahi-*
	rm -f $(TARGET_DIR)/etc/avahi/services/ssh.service
	rm -f $(TARGET_DIR)/etc/avahi/services/sftp-ssh.service
	rm -f $(TARGET_DIR)/usr/sbin/avahi-dnsconfd
	rm -f $(TARGET_DIR)/etc/avahi/avahi-dnsconfd.action
endef
AVAHI_STATIC_POST_INSTALL_TARGET_HOOKS += AVAHI_STATIC_REMOVE_WHAT_THIS_IMAGE_DOES_NOT_RUN

# The two client tools this image keeps, and the two it does not.
#
# KEPT: avahi-resolve, which /usr/sbin/libra2-resolve drives through its
# avahi-resolve-host-name name and which is the whole point of the round; and
# avahi-browse, for the same reason the defconfig keeps iw - an appliance with
# no way to ask what is on the network is a debugging dead end.
#
# GONE: avahi-publish and avahi-set-host-name, with their symlinked spellings.
# Every static binary here is its own copy of libavahi-client and
# libavahi-common, so each is most of half a megabyte, and neither is reachable
# from anything this image runs: services are published by writing a file into
# the services directory, and the host name comes from the daemon's own
# configuration file.
define AVAHI_STATIC_REMOVE_UNUSED_TOOLS
	rm -f $(TARGET_DIR)/usr/bin/avahi-publish
	rm -f $(TARGET_DIR)/usr/bin/avahi-publish-address
	rm -f $(TARGET_DIR)/usr/bin/avahi-publish-service
	rm -f $(TARGET_DIR)/usr/bin/avahi-set-host-name
endef
AVAHI_STATIC_POST_INSTALL_TARGET_HOOKS += AVAHI_STATIC_REMOVE_UNUSED_TOOLS

# The services directory is in RAM, and that is the round's rule rather than a
# convenience.
#
# A service file on this device says "this program is running and it is
# answering on this port". Every program that publishes one - today, the Wi-Fi
# share and nothing else - is off after a reboot, so a service file that
# survived a reboot would be an advertisement for a door that is shut. Pointing
# the directory at tmpfs makes that impossible to get wrong rather than
# something a stop has to remember, and it is the same trick Buildroot's own
# avahi plays with /var/lib/avahi-autoipd and its dbus package plays with
# /var/lib/dbus.
#
# It is a symlink rather than a mount because avahi's service directory is a
# compile-time path. /usr/sbin/libra2-mdns creates the target before it starts
# the daemon, which it has to: avahi watches this directory with inotify and a
# watch cannot be added to a directory that is not there yet.
define AVAHI_STATIC_SERVICES_IN_RAM
	rm -rf $(TARGET_DIR)/etc/avahi/services
	ln -sf /tmp/avahi-services $(TARGET_DIR)/etc/avahi/services
endef
AVAHI_STATIC_POST_INSTALL_TARGET_HOOKS += AVAHI_STATIC_SERVICES_IN_RAM

# This rootfs has no dynamic loader at all, so a dynamically linked binary here
# is not a slower binary, it is one that cannot start. Checked rather than
# assumed, the same way bluez5_static and fastfetch check it: readelf -d on a
# static ELF prints no NEEDED entry.
define AVAHI_STATIC_LINKAGE_CHECK
	$(Q)for b in $(TARGET_DIR)/usr/sbin/avahi-daemon \
		$(TARGET_DIR)/usr/bin/avahi-resolve \
		$(TARGET_DIR)/usr/bin/avahi-browse; do \
		if $(TARGET_READELF) -d "$$b" 2>/dev/null | grep -q NEEDED; then \
			echo "avahi_static: $$b is dynamically linked, and this" \
				"rootfs has no loader to run it with" >&2; \
			exit 1; \
		fi; \
	done
endef
AVAHI_STATIC_POST_INSTALL_TARGET_HOOKS += AVAHI_STATIC_LINKAGE_CHECK

$(eval $(autotools-package))

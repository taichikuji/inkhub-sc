################################################################################
#
# fbink
#
################################################################################

FBINK_VERSION = v1.25.0
FBINK_SITE = https://github.com/NiLuJe/FBInk.git
FBINK_SITE_METHOD = git
FBINK_GIT_SUBMODULES = YES
FBINK_LICENSE = GPL-3.0+
FBINK_LICENSE_FILES = LICENSE

# libunibreak is an autotools submodule that FBInk reconfigures during its own
# build, so the autotools have to be on PATH.
FBINK_DEPENDENCIES = host-autoconf host-automake host-libtool host-pkgconf

# CROSS_TC is what makes FBInk pass --host to the submodule configure scripts.
# Without it libunibreak's configure decides it is a native build and tries to
# run ARM test binaries on the build machine.
#
# EXTRA_LDFLAGS=-static gives a fully static fbink: the splash has to work even
# when the rest of userspace does not.
#
# MINIMAL, plus the two features the splash actually needs. A full FBInk build
# pulls in fbink_button_scan.c, which uses struct input_event's
# input_event_sec/input_event_usec members. Those arrived in the Linux 4.16
# uapi headers and this toolchain is built against Kobo's own 4.1.15 headers on
# purpose, so the full build does not compile. BITMAP gives the built-in fonts
# the splash prints with and DRAW gives the screen clear. See DEVIATIONS.md.
#
# -static goes through LDFLAGS, not EXTRA_LDFLAGS: FBInk's own Makefile does
# "EXTRA_LDFLAGS += -L$(OUT_DIR)" to find the libfbink.a it just built, and a
# command line assignment would override that append and break the link.
# LDFLAGS is declared with ?= there, so overriding it is the supported route.
#
# No EXTRA_CFLAGS either: Buildroot's toolchain wrapper already injects
# -mcpu=cortex-a9 and the float ABI, so passing TARGET_CFLAGS would only risk
# clobbering another += in the same Makefile.
FBINK_MAKE_OPTS = \
	CROSS_TC=$(GNU_TARGET_NAME) \
	KOBO=true \
	MINIMAL=true \
	BITMAP=true \
	DRAW=true \
	LDFLAGS="-Wl,--as-needed -static"

# FBInk takes its version from "git describe", and a Buildroot git download has
# no .git. Its last fallback is a VERSION file, so write one.
define FBINK_WRITE_VERSION
	echo "$(FBINK_VERSION)" > $(@D)/VERSION
endef
FBINK_POST_EXTRACT_HOOKS += FBINK_WRITE_VERSION

define FBINK_BUILD_CMDS
	$(TARGET_MAKE_ENV) $(MAKE) -C $(@D) $(FBINK_MAKE_OPTS) static
endef

define FBINK_INSTALL_TARGET_CMDS
	$(INSTALL) -D -m 0755 $(@D)/Release/fbink $(TARGET_DIR)/usr/bin/fbink
endef

$(eval $(generic-package))

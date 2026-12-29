################################################################################
#
# libra2-orientd
#
# Built from source in this repository rather than downloaded, so the site
# method is "local" and Buildroot rsyncs src/ into its own build directory.
# That keeps Buildroot's out-of-tree rule intact: nothing is compiled inside
# the repository working copy.
#
################################################################################

# 0.1.0, round 8d, the first one. A field session identifies the binary with
# "libra2-orientd -V", so two builds that take different arguments must never
# answer with the same number.
LIBRA2_ORIENTD_VERSION = 0.1.0
LIBRA2_ORIENTD_SITE = $(BR2_EXTERNAL_KOBO_LIBRA2_PATH)/package/libra2-orientd/src
LIBRA2_ORIENTD_SITE_METHOD = local
LIBRA2_ORIENTD_LICENSE = GPL-3.0+
LIBRA2_ORIENTD_LICENSE_FILES = COPYING

# -static explicitly as well as through the toolchain wrapper, for the reason
# libra2-powerd.mk gives: the defconfig sets BR2_STATIC_LIBS, which already
# puts -static in TARGET_CFLAGS, but the rootfs has no dynamic loader at all
# and the daemon test asserts "statically linked" on the built binary, so it is
# said here rather than depended on.
define LIBRA2_ORIENTD_BUILD_CMDS
	$(TARGET_MAKE_ENV) $(MAKE) -C $(@D) \
		CC="$(TARGET_CC)" \
		CFLAGS="$(TARGET_CFLAGS) -static" \
		LDFLAGS="$(TARGET_LDFLAGS) -static" \
		VERSION="$(LIBRA2_ORIENTD_VERSION)"
endef

define LIBRA2_ORIENTD_INSTALL_TARGET_CMDS
	$(INSTALL) -D -m 0755 $(@D)/libra2-orientd \
		$(TARGET_DIR)/usr/sbin/libra2-orientd
endef

$(eval $(generic-package))

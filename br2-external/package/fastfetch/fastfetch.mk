################################################################################
#
# fastfetch
#
# Buildroot 2025.02.6 carries no package/fastfetch, so the package is this
# tree's own: an upstream release tarball, pinned by SHA-256 in
# fastfetch.hash, built with cmake against the same static musl toolchain
# every other binary in this image is built with.
#
# The version is pinned rather than tracked. fastfetch releases about
# fortnightly and each one moves detection code under our feet; the image is
# reproducible or it is nothing, so a bump is an edit and a rebuild.
#
################################################################################

FASTFETCH_VERSION = 2.68.1
FASTFETCH_SITE = $(call github,fastfetch-cli,fastfetch,$(FASTFETCH_VERSION))
FASTFETCH_LICENSE = MIT
FASTFETCH_LICENSE_FILES = LICENSE

# EVERY OPTIONAL BACK END IS OFF, and the list is exhaustive on purpose.
#
# fastfetch's CMakeLists turns most of these ON by default on Linux and then
# looks for the library with pkg-config, so a default build is a build whose
# feature set depends on what happens to be installed in the container. Naming
# each one here makes the shipped feature set a property of this file: nothing
# can arrive because a host package appeared, and nothing can vanish because
# one went away.
#
# It is also the only way this builds at all. The rootfs is static musl with no
# dynamic loader (BR2_STATIC_LIBS), so fastfetch's default dlopen link type has
# nothing to open, and none of X11, Wayland, DRM, Vulkan, OpenGL, D-Bus,
# ImageMagick, sqlite, rpm, lua or quickjs is in this image to link against
# either. What is left is the part that reads /proc and /sys, which is the
# whole of what this device can answer anyway.
#
# BINARY_LINK_TYPE=static rather than the dlopen default: with every optional
# library off there is nothing to open, and a static musl dlopen would fail at
# run time rather than at build time, which is the wrong end.
#
# IS_MUSL is set explicitly rather than left to fastfetch's own probe. The
# probe runs `$CC -print-file-name=libc.so` and matches "-musl" in the path,
# and Buildroot's toolchain wrapper is not obliged to answer that question the
# way a distribution compiler does. Getting it wrong only costs a warning flag,
# but the answer is known here and a known answer beats a probe.
FASTFETCH_CONF_OPTS = \
	-DBINARY_LINK_TYPE=static \
	-DIS_MUSL=ON \
	-DSET_TWEAK=OFF \
	-DBUILD_FLASHFETCH=OFF \
	-DBUILD_TESTS=OFF \
	-DINSTALL_LICENSE=OFF \
	-DENABLE_SYSTEM_YYJSON=OFF \
	-DENABLE_LTO=OFF \
	-DENABLE_VULKAN=OFF \
	-DENABLE_WAYLAND=OFF \
	-DENABLE_XCB_RANDR=OFF \
	-DENABLE_XRANDR=OFF \
	-DENABLE_DRM=OFF \
	-DENABLE_VADRM=OFF \
	-DENABLE_VAX11=OFF \
	-DENABLE_VDPAU=OFF \
	-DENABLE_GIO=OFF \
	-DENABLE_DCONF=OFF \
	-DENABLE_EET=OFF \
	-DENABLE_DBUS=OFF \
	-DENABLE_SQLITE3=OFF \
	-DENABLE_RPM=OFF \
	-DENABLE_IMAGEMAGICK7=OFF \
	-DENABLE_IMAGEMAGICK6=OFF \
	-DENABLE_CHAFA=OFF \
	-DENABLE_EGL=OFF \
	-DENABLE_GLX=OFF \
	-DENABLE_OPENCL=OFF \
	-DENABLE_FREETYPE=OFF \
	-DENABLE_PULSE=OFF \
	-DENABLE_DDCUTIL=OFF \
	-DENABLE_ELF=OFF \
	-DENABLE_ZLIB=OFF \
	-DENABLE_LUA=OFF \
	-DENABLE_QUICKJS=OFF \
	-DENABLE_LIBZFS=OFF \
	-DENABLE_EMBEDDED_PCIIDS=OFF \
	-DENABLE_EMBEDDED_AMDGPUIDS=OFF \
	-DENABLE_WCWIDTH=OFF

# The Display module still works with -DENABLE_DRM=OFF, and that is the reason
# the option can be off rather than an accident: fastfetch's DRM detection has
# two halves, libdrm ioctls and a sysfs reader, and the sysfs half
# (src/detection/displayserver/linux/drm.c, drmParseSysfs) is compiled on Linux
# whatever ENABLE_DRM says. It reads /sys/class/drm/*/modes, which on this
# device is card0-Unknown-1 reporting 1680x1264. Measured on the dev unit,
# 2026-09-01, read only.

# What upstream's install target puts in the image beside the binary, and why
# none of it stays: shell completions for three shells this image does not
# have (the shell is busybox ash), and 204 KB of preset configs for a device
# whose one config is the one the overlay ships. The parents are removed only
# if they end up empty, because bash-completion and zsh are shared addresses
# and another package's file must not disappear with ours.
define FASTFETCH_REMOVE_DESKTOP_EXTRAS
	rm -f $(TARGET_DIR)/usr/share/bash-completion/completions/fastfetch \
		$(TARGET_DIR)/usr/share/zsh/site-functions/_fastfetch \
		$(TARGET_DIR)/usr/share/fish/vendor_completions.d/fastfetch.fish
	rm -rf $(TARGET_DIR)/usr/share/fastfetch
	rmdir --ignore-fail-on-non-empty -p \
		$(TARGET_DIR)/usr/share/bash-completion/completions \
		$(TARGET_DIR)/usr/share/zsh/site-functions \
		$(TARGET_DIR)/usr/share/fish/vendor_completions.d 2>/dev/null || true
endef
FASTFETCH_POST_INSTALL_TARGET_HOOKS += FASTFETCH_REMOVE_DESKTOP_EXTRAS

define FASTFETCH_INSTALL_STATIC_CHECK
	$(Q)if $(TARGET_READELF) -d $(TARGET_DIR)/usr/bin/fastfetch 2>/dev/null | \
		grep -q NEEDED; then \
		echo "fastfetch: the built binary is dynamically linked, and this" \
			"rootfs has no loader to run it with" >&2; \
		exit 1; \
	fi
endef
FASTFETCH_POST_INSTALL_TARGET_HOOKS += FASTFETCH_INSTALL_STATIC_CHECK

$(eval $(cmake-package))

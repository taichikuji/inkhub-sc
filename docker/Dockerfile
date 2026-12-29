# libra2-linux build environment.
#
# One image for everything: Buildroot (which builds its own cross toolchain for
# the rootfs), a Debian ARM cross toolchain for the vendor kernel and U-Boot,
# and the filesystem/image tools used by mkrootfs.sh, mkimage.sh and test.sh.
#
# Built natively for the host architecture. On an Apple Silicon Mac under
# OrbStack this is arm64, which is why the ARM cross toolchain comes from
# Debian (the vendors' x86-only prebuilt toolchains are not an option here).
FROM debian:bookworm-slim

ARG DEBIAN_FRONTEND=noninteractive

# Buildroot LTS. Pinned by version and SHA-256; the build fails loud on a
# mismatch rather than carrying on with an unknown tree.
ARG BUILDROOT_VERSION=2025.02.6
ARG BUILDROOT_SHA256=a49881ff3042f458e8dbff8173bf0e5c53a84e426ec58f7343eda5e6fec76d89

# UID/GID for the unprivileged build user. Buildroot refuses to run as root.
ARG BUILDER_UID=1000
ARG BUILDER_GID=1000

RUN set -eux; \
	apt-get update; \
	apt-get install --yes --no-install-recommends \
		bash bc binutils bison build-essential busybox bzip2 ca-certificates \
		cmake cpio curl device-tree-compiler diffutils dosfstools e2fsprogs \
		file findutils flex g++ gawk gcc git gzip kmod libncurses-dev \
		libssl-dev locales lzop make meson mtools ninja-build parted patch \
		perl pkg-config \
		python3 rsync sed shellcheck tar u-boot-tools unzip util-linux \
		wget which xz-utils \
		gcc-arm-linux-gnueabihf g++-arm-linux-gnueabihf \
		gcc-arm-linux-gnueabi g++-arm-linux-gnueabi \
		; \
	rm -rf /var/lib/apt/lists/*; \
	sed -i 's/^# *\(en_US.UTF-8\)/\1/' /etc/locale.gen; \
	locale-gen

# Two ARM cross toolchains, on purpose:
#   arm-linux-gnueabi-    soft float. U-Boot and the kernel are built soft
#                         float, and Debian's hard-float compiler defaults to
#                         -mfloat-abi=hard, which makes U-Boot's
#                         "-march=armv7-a" probe fail with "selected
#                         architecture lacks an FPU" and silently fall back to
#                         -march=armv5, which GCC 12 no longer accepts at all.
#   arm-linux-gnueabihf-  hard float, kept for anything targeting userspace.
# The rootfs does not use either: Buildroot builds its own toolchain.

# cmake, ninja-build and meson are for the reader engine (reader round 1).
# crengine-ng needs CMake 3.14 or later, and so do six of its eight
# dependencies; the other two (FriBidi and libunibreak) ship a pre-generated
# configure script in their release tarballs, so no autoconf, automake or
# libtool is needed here. meson is installed because the round's brief names
# it; nothing in scripts/in-container/build-crengine.sh calls it today.

# Buildroot lives in the image so the tree is identical for every build.
RUN set -eux; \
	cd /usr/src; \
	curl --fail --location --silent --show-error \
		--output buildroot.tar.xz \
		"https://buildroot.org/downloads/buildroot-${BUILDROOT_VERSION}.tar.xz"; \
	echo "${BUILDROOT_SHA256}  buildroot.tar.xz" | sha256sum --check --strict -; \
	mkdir -p /usr/src/buildroot; \
	tar --extract --file buildroot.tar.xz --directory /usr/src/buildroot \
		--strip-components=1; \
	rm -f buildroot.tar.xz; \
	echo "${BUILDROOT_VERSION}" > /usr/src/buildroot.version

RUN set -eux; \
	groupadd --gid "${BUILDER_GID}" builder 2>/dev/null || true; \
	useradd --uid "${BUILDER_UID}" --gid "${BUILDER_GID}" \
		--create-home --shell /bin/bash builder 2>/dev/null || true; \
	mkdir -p /build /out /dl /vendor

# Rust, for the launcher v2 (Slint). Pinned like everything else here.
#
# Target armv7-unknown-linux-gnueabihf rather than a musl target: the p1 rootfs
# is static musl (br2-external/configs/kobo_libra2_defconfig:23-24), so nothing
# on the device offers a dynamic loader, and the answer is the same one
# libra2-input already uses - link the binary fully static and let it stop
# caring what the rootfs libc is. The gnueabihf cross toolchain is already in
# this image and is the linker Cargo is pointed at below.
ARG RUST_VERSION=1.98.0

ENV RUSTUP_HOME=/usr/local/rustup \
	CARGO_HOME=/usr/local/cargo \
	PATH=/usr/local/cargo/bin:$PATH

RUN set -eux; \
	curl --fail --location --silent --show-error \
		--output /tmp/rustup-init.sh https://sh.rustup.rs; \
	sh /tmp/rustup-init.sh -y --no-modify-path \
		--profile minimal \
		--default-toolchain "${RUST_VERSION}" \
		--target armv7-unknown-linux-gnueabihf; \
	rm -f /tmp/rustup-init.sh; \
	chmod -R a+w "${CARGO_HOME}" "${RUSTUP_HOME}"; \
	printf '%s\n' \
		'[target.armv7-unknown-linux-gnueabihf]' \
		'linker = "arm-linux-gnueabihf-gcc"' \
		'rustflags = ["-C", "target-feature=+crt-static"]' \
		> "${CARGO_HOME}/config.toml"; \
	rustc --version; cargo --version

# qemu-user-static, for running the ARM binaries this image builds without a
# device. Round 7i uses it to run fastfetch against the staged rootfs and check
# that its output fits the terminal's 68 columns by 21 rows, which is a
# question about the built binary rather than about the panel, and therefore
# one the bench can answer. It is the user-mode emulator only: there is still
# no qemu boot gate here (DEVIATIONS item 16), because qemu-system-arm cannot
# emulate this board's EPDC and never could.
RUN set -eux; \
	apt-get update; \
	apt-get install --yes --no-install-recommends qemu-user-static; \
	rm -rf /var/lib/apt/lists/*; \
	qemu-arm-static --version | head -1

ENV LANG=en_US.UTF-8 \
	LC_ALL=en_US.UTF-8 \
	BUILDROOT_DIR=/usr/src/buildroot \
	BR2_DL_DIR=/dl \
	FORCE_UNSAFE_CONFIGURE=1

COPY entrypoint.sh /usr/local/bin/entrypoint.sh
RUN chmod 0755 /usr/local/bin/entrypoint.sh

WORKDIR /repo
ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
CMD ["bash"]

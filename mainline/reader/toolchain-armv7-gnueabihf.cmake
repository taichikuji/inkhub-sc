# CMake toolchain for the reader engine's cross build (reader round 1).
#
# Target: armv7-unknown-linux-gnueabihf, STATIC GLIBC, not musl.
#
# That is the launcher's target, chosen for the launcher's reason: the p1
# rootfs is static musl, so nothing on the device offers a dynamic loader, and
# the answer is to link the binary fully static and let it stop caring what
# the rootfs libc is. Cargo is pointed at "arm-linux-gnueabihf-gcc" as the
# linker (docker/Dockerfile writes that config.toml), so the engine and every
# dependency under it must be compiled by the matching g++ from the same
# toolchain. Building against the Buildroot musl toolchain in the volume
# instead would produce archives the Rust side cannot link at all.
#
# Debian's cross toolchain here is GCC 12.2. Its own defaults for this triple
# are "-march=armv7-a+fp -mfloat-abi=hard -mthumb"; they are written out below
# rather than inherited so this file says what it builds. NEON is deliberately
# not turned on: +fp is what the compiler guarantees for the triple, hard float
# is the ABI, and both are link compatible with the NEON code rustc emits for
# armv7-unknown-linux-gnueabihf, so mixing the two in one binary is safe.

set(CMAKE_SYSTEM_NAME Linux)
set(CMAKE_SYSTEM_PROCESSOR arm)

set(CMAKE_C_COMPILER   arm-linux-gnueabihf-gcc)
set(CMAKE_CXX_COMPILER arm-linux-gnueabihf-g++)
set(CMAKE_AR           arm-linux-gnueabihf-gcc-ar)
set(CMAKE_RANLIB       arm-linux-gnueabihf-gcc-ranlib)
set(CMAKE_STRIP        arm-linux-gnueabihf-strip)

set(CRE_TARGET_ARCH_FLAGS "-march=armv7-a+fp -mfloat-abi=hard")

set(CMAKE_C_FLAGS_INIT   "${CRE_TARGET_ARCH_FLAGS}")
set(CMAKE_CXX_FLAGS_INIT "${CRE_TARGET_ARCH_FLAGS}")

# Nothing here is ever loaded at runtime, so every target is a static archive
# and any test executable CMake links along the way is linked static too.
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
set(CMAKE_EXE_LINKER_FLAGS_INIT "-static")

# CRE_STAGE_PREFIX is where each dependency installs before the next one looks
# for it. scripts/in-container/build-crengine.sh both exports it and passes it
# with -D, and BOTH are needed: CMake re-includes this file inside the little
# try_compile projects it builds to work out the compiler ABI, and those
# projects inherit the environment but not the parent's cache. Reading the
# environment as the fallback is what stops the ABI probe failing before the
# real configure has even started.
if(NOT DEFINED CRE_STAGE_PREFIX)
    if(DEFINED ENV{CRE_STAGE_PREFIX})
        set(CRE_STAGE_PREFIX "$ENV{CRE_STAGE_PREFIX}")
    else()
        message(FATAL_ERROR
            "CRE_STAGE_PREFIX is not set. Pass -D CRE_STAGE_PREFIX=<prefix> or export it.")
    endif()
endif()
list(APPEND CMAKE_TRY_COMPILE_PLATFORM_VARIABLES CRE_STAGE_PREFIX)

# Two roots and no more: our staging prefix, and the cross toolchain's own
# arch directory. LIBRARY and INCLUDE are set to ONLY so a find_library() can
# never pick up an arm64 .so from the container's /usr/lib, which is the one
# mistake in a cross build that produces a configure log full of "found" and a
# link that fails a thousand lines later.
set(CMAKE_FIND_ROOT_PATH "${CRE_STAGE_PREFIX}" "/usr/arm-linux-gnueabihf")
set(CMAKE_PREFIX_PATH "${CRE_STAGE_PREFIX}")
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_PACKAGE ONLY)

# The C shim over crengine-ng, and the headless test that drives it.
#
# Built twice by scripts/in-container/build-crengine.sh: once for
# armv7-unknown-linux-gnueabihf with mainline/reader/toolchain-armv7-gnueabihf.cmake,
# which is what the reader will carry, and once natively for the container
# host, which is what the headless test runs against. Both consume the same
# staging prefix, so the only difference between them is the compiler.
#
# The shim is a static archive on purpose. Nothing on the device offers a
# dynamic loader, so a shared object here would be dead weight.

cmake_minimum_required(VERSION 3.14)
project(crengine-shim VERSION 1.0.0 LANGUAGES C CXX)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 11)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

option(CRE_SHIM_BUILD_TEST "Build the headless test program" ON)

include(GNUInstallDirs)

find_package(crengine-ng REQUIRED)
find_package(Threads REQUIRED)

# crengine-ng's install(TARGETS) carries no INCLUDES DESTINATION, so its
# exported target does not know where its own headers went. Its config file
# does: CRENGINE_NG_INCLUDE_DIR. Named here rather than guessed.
if(NOT CRENGINE_NG_INCLUDE_DIR)
    message(FATAL_ERROR "crengine-ng was found but CRENGINE_NG_INCLUDE_DIR is empty")
endif()

# Full image validation uses the callback interface from our pinned engine.
set(CRE_SHIM_ENGINE_SOURCE "" CACHE PATH "Pinned crengine-ng/crengine source directory")
if(NOT EXISTS "${CRE_SHIM_ENGINE_SOURCE}/src/lvimg/lvimagedecodercallback.h")
    message(FATAL_ERROR "CRE_SHIM_ENGINE_SOURCE must name the pinned engine source")
endif()
add_library(crengine_shim STATIC crengine_shim.cpp jpeg_scaled.c)
target_include_directories(crengine_shim
    PUBLIC
        $<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}>
        $<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}>
    PRIVATE
        ${CRENGINE_NG_INCLUDE_DIR}
        ${CMAKE_INSTALL_PREFIX}/include
        ${CRE_SHIM_ENGINE_SOURCE}/src
)
target_compile_options(crengine_shim PRIVATE -Wall -Wextra)
# crengine-ng_static carries its own dependencies through as LINK_ONLY, so
# freetype, harfbuzz, fribidi, libunibreak, utf8proc, png, jpeg and zlib all
# arrive on the link line from here without being named twice.
target_link_libraries(crengine_shim
    PUBLIC
        crengine-ng::crengine-ng_static
        Threads::Threads
        ${CMAKE_DL_LIBS}
        m
)

install(TARGETS crengine_shim ARCHIVE DESTINATION ${CMAKE_INSTALL_LIBDIR})
install(FILES crengine_shim.h DESTINATION ${CMAKE_INSTALL_INCLUDEDIR})

if(CRE_SHIM_BUILD_TEST)
    add_subdirectory(test)
endif()

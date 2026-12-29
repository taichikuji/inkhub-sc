#!/usr/bin/env python3
"""mkbootimg.py - write an Android boot image, version 0.

Why this exists rather than a dependency: the only consumer is Kobo's 2016
Freescale U-Boot, which understands exactly one layout, the original
`struct andr_img_hdr`. AOSP's own mkbootimg has since grown header versions 1
to 4, vendor_boot images and a signing story, none of which that bootloader can
read, and the Python package that ships it is not in the build container. This
is a hundred lines that emit the one format the target parses, deterministically
and with no imports outside the standard library.

Licence note. The header layout implemented here is the public Android boot
image format. Its canonical description is AOSP's `bootimg.h`, which is
reproduced verbatim in the vendor tree this project builds against, at
`/vendor/boot/include/android_image.h`, under BSD-2-Clause and copyright The
Android Open Source Project. No AOSP code was copied: the field order, the
page-alignment rule and the id/SHA-1 convention are the interoperability facts
that make an image readable, and they are implemented here from that
description. This file itself is part of libra2-linux and carries the
project's licence.

The layout, from that header:

    +-----------------+
    | boot header     | 1 page
    +-----------------+
    | kernel          | n pages
    +-----------------+
    | ramdisk         | m pages
    +-----------------+
    | second stage    | o pages   <- the device tree, on this bootloader
    +-----------------+

`second` holding the device tree is not AOSP's use of that slot. It is what
this U-Boot does: `do_boota()` in `drivers/usb/gadget/f_fastboot.c` moves
`second` to `hdr->second_addr` under `#ifdef CONFIG_OF_LIBFDT` and hands that
address to `bootm` as its third argument, which is the fdt argument.
"""

import argparse
import hashlib
import struct
import sys

MAGIC = b"ANDROID!"
NAME_SIZE = 16
ARGS_SIZE = 512

# android_image_get_kernel_addr() treats exactly this value as "execute the
# kernel where it already lies" rather than as a load address. An image built
# for a specific load address must not carry it by accident.
ANDROID_IMAGE_DEFAULT_KERNEL_ADDR = 0x10008000


def die(msg):
    sys.stderr.write("mkbootimg: error: %s\n" % msg)
    raise SystemExit(2)


def read(path):
    if path is None:
        return b""
    with open(path, "rb") as f:
        return f.read()


def pad_to_page(data, page_size):
    if len(data) % page_size == 0:
        return b""
    return b"\0" * (page_size - (len(data) % page_size))


def auto_int(text):
    return int(text, 0)


def image_id(kernel, ramdisk, second):
    """The id field, computed the way every other tool computes it.

    SHA-1 over each section followed by its own little endian length, so that a
    zero-length section still contributes its length and cannot be confused
    with a missing one. The first 20 bytes of id[8] hold the digest and the
    rest is zero. This bootloader never checks it: the comment in
    `android_image.h` says the field is "timestamp / checksum / sha1 / etc" and
    `android_image_get_kernel()` explicitly does not verify it. It is filled in
    anyway so the image is not a special case for any other reader.
    """
    h = hashlib.sha1()
    for section in (kernel, ramdisk, second):
        h.update(section)
        h.update(struct.pack("<I", len(section)))
    digest = h.digest()
    return digest + b"\0" * (32 - len(digest))


def build(args):
    kernel = read(args.kernel)
    ramdisk = read(args.ramdisk)
    second = read(args.second)

    if not kernel:
        die("the kernel is empty or missing: %s" % args.kernel)
    if args.page_size <= 0 or (args.page_size & (args.page_size - 1)) != 0:
        die("page size must be a power of two, got %d" % args.page_size)

    cmdline = args.cmdline.encode("ascii")
    if len(cmdline) >= ARGS_SIZE:
        die(
            "the kernel command line is %d bytes and the header holds %d "
            "including its terminator" % (len(cmdline), ARGS_SIZE)
        )
    name = args.name.encode("ascii")
    if len(name) >= NAME_SIZE:
        die(
            "the image name is %d bytes and the header holds %d including its "
            "terminator" % (len(name), NAME_SIZE)
        )

    # Refusing this is the whole point of naming it. An image whose kernel_addr
    # is the AOSP default is booted in place at header+page_size, silently
    # ignoring the address the caller asked for.
    if kernel_addr_is_default(args.kernel_addr) and not args.allow_boot_in_place:
        die(
            "kernel address 0x%08x is the AOSP default, which this bootloader "
            "reads as 'boot in place' and not as a load address "
            "(common/image-android.c:16 and :33-36). Pass a real address, or "
            "--allow-boot-in-place if that is what you meant."
            % args.kernel_addr
        )

    if ramdisk and args.ramdisk_addr == 0:
        die("a ramdisk was given but its load address is 0")
    if second and args.second_addr == 0:
        die("a second-stage image was given but its load address is 0")

    header = struct.pack(
        "<8s10I16s512s32s",
        MAGIC,
        len(kernel),
        args.kernel_addr,
        len(ramdisk),
        args.ramdisk_addr,
        len(second),
        args.second_addr,
        args.tags_addr,
        args.page_size,
        0,  # unused[0]
        0,  # unused[1]
        name,
        cmdline,
        image_id(kernel, ramdisk, second),
    )
    if len(header) != 8 + 40 + NAME_SIZE + ARGS_SIZE + 32:
        die("internal: header is %d bytes" % len(header))

    parts = [header, pad_to_page(header, args.page_size)]
    for section in (kernel, ramdisk, second):
        if section:
            parts.append(section)
            parts.append(pad_to_page(section, args.page_size))

    image = b"".join(parts)
    with open(args.output, "wb") as f:
        f.write(image)
    return image


def kernel_addr_is_default(addr):
    return addr == ANDROID_IMAGE_DEFAULT_KERNEL_ADDR


def main(argv):
    p = argparse.ArgumentParser(
        description="write an Android boot image, header version 0"
    )
    p.add_argument("--kernel", required=True, help="the zImage")
    p.add_argument("--ramdisk", default=None, help="optional initramfs")
    p.add_argument(
        "--second",
        default=None,
        help="the second-stage slot; on this bootloader, the device tree",
    )
    p.add_argument("--cmdline", default="", help="kernel command line")
    p.add_argument("--name", default="", help="product name, at most 15 bytes")
    p.add_argument("--page-size", type=auto_int, default=2048)
    p.add_argument("--kernel-addr", type=auto_int, required=True)
    p.add_argument("--ramdisk-addr", type=auto_int, default=0)
    p.add_argument("--second-addr", type=auto_int, default=0)
    p.add_argument("--tags-addr", type=auto_int, default=0)
    p.add_argument(
        "--allow-boot-in-place",
        action="store_true",
        help="permit the AOSP default kernel address",
    )
    p.add_argument("-o", "--output", required=True)
    args = p.parse_args(argv)

    image = build(args)
    sys.stderr.write(
        "mkbootimg: %s, %d bytes, page size %d\n"
        % (args.output, len(image), args.page_size)
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))

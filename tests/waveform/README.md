# What is in here, and why these bytes are safe to commit

Two fixtures, both measured off the development unit on 2026-09-02, both used
by `tests/81-waveform-from-device.sh` to prove the length rule that
`mainline/rootfs/usr/sbin/libra2-waveform` uses at boot.

## `dev-unit-slot-record.bin` (512 bytes)

Sector 14335 of the dev unit's eMMC: the sector immediately BEFORE the raw
waveform slot. Its last 16 bytes are the NTX bin record the vendor U-Boot
reads the blob's length out of, and the other 496 are zero. Nothing E Ink
wrote is in this file. The record format is Netronix's, it is documented in
`docs/boot-chain.md` section 2, and `tools/ntx-bin-header.py` generates the
same 512 bytes from a payload.

The three fields it carries:

    0x1F0  ff f5 af ff   magic
    0x1F4  78 56 34 12   the swap pattern
    0x1F8  39 74 20 00   the length, little endian: 2126905

## `dev-unit-wbf-header.bin` (48 bytes)

The first 48 bytes of the dev unit's waveform, which is exactly
`sizeof(struct waveform_data_header)` in
`vendor/src/kernel/drivers/video/fbdev/mxc/mxc_epdc_fb.c:226-249`. It carries
the blob's metadata only: a checksum, a serial, the panel lot, version bytes,
the frame rate, and the two counts the driver reads (`mc`, the mode count less
one, and `trc`, the temperature range count less one).

**It stops at 48 on purpose, and the round 11a brief's suggested 512 would
have been too much.** The driver's own arithmetic puts the waveform data at
`sizeof(wdh) + trt_entries + 1` (`:4324-4326`), and with `trc` at 13 that is
byte 63. The temperature range table runs from 48 to 62, so a 512 byte fixture
would have carried 449 bytes of E Ink's actual drive data. Forty eight bytes
carries none: the header stops where the panel's data starts, and the tests
need nothing past it.

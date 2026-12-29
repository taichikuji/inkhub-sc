# The second stage over USB: designed, not built

**Round 25d note, and read it before the rest.** The world under this design
moved twice. Round 25 took KOReader off p1 and made it an ext4 image on the
card; round 25b made that image optional, added from Settings after an install.
So the 97.2 MB member this file is about is not in the staging tree to stream,
`/apps/koreader` is not where the app lives, and the stub tile the shape below
mounts over is gone: its one line promised that an install brings the reader,
and an install does not. What survives is the mechanism, which is still the
right one if a later round ever wants an app image on a live session: a
filesystem streamed in over the cable after Linux is up pays neither the
address window nor the resident cost. Read the rest as a design for that, with
`/apps-user` and `koreader.img` in place of the paths it names.

Round 8a-2, deliverable 2. The brief said to design this and to build it
**only if the cuts could not get Live under the line with the launcher, the
terminal, the weather cell and the Bluetooth userland aboard**.

They could, with room to spare. The cut image is 19.1 MiB downloaded and
15.0 MiB resident, against budgets of 48 MiB each, and all four of those things
are in it. So **nothing here is built**. This file is the design, written down
while the constraints were fresh, so that the next round that wants KOReader on
Live starts from a plan rather than from a blank page.

## What it is for

Two different problems, and it is worth being clear that they are different,
because only the first one is what round 8a-2 was about.

1. **The address window.** The bootloader holds the payload in RAM twice while
   it starts: the downloaded copy at `0x80800000` and the copy it unpacks to.
   Both have to end below `0x87800000`, which leaves about 48 MiB for each.
   Anything streamed in AFTER Linux is up does not pay that toll at all,
   because it never passes through the bootloader.
2. **The resident cost.** initramfs pages are ramfs: neither reclaimable nor
   swappable, and they are held for the life of the session. A second stage
   can be a filesystem that is mounted, and a filesystem can be unmounted.

KOReader is 97.2 MB and would fail both tests as an initramfs member. As a
second stage it fails neither.

## The shape

    host                                  device
    ----                                  ------
                                          fastboot boot fastboot-live.img
                                          gate passes, S30libra2-usbnet up
                                          launcher on the panel, KOReader
                                          tile says "Comes with the card
                                          install"
    ./mainline/phase2.sh live-stage2
      builds out/phase2/live/stage2.sqfs
    ./mainline/phase2.sh live-push
      ssh root@192.168.2.2 \
        'cat >/tmp/stage2.sqfs'
                                          mount -o loop,ro /tmp/stage2.sqfs \
                                            /apps/koreader
                                          launcher rescans, real tile appears

There is no new protocol and no new daemon. The gadget network and dropbear
are already up by the time the launcher draws, and `ssh 'cat >file'` is a
stream. The one piece of device-side code is a script that waits for the file
to stop growing, mounts it, and says so.

## Why the launcher needs nothing new

`main.rs:3032` rescans `/apps` every time an app exits and the launcher takes
the panel back. So the handover is already in the product:

- before the stage lands, the reader taps KOReader, `not-on-live.sh` exits at
  once, the launcher rescans, and the tile is still the stub;
- after the stage is mounted over `/apps/koreader`, the next return to home
  rescans and finds the real `app.conf` underneath, `opens=` and all, so My
  Library starts routing books to it;
- if the reader is sitting on home and nothing has been tapped, `kill` the
  launcher: inittab runs it `::respawn:` (`/etc/inittab:43`), so init starts a
  fresh one that scans from scratch.

Mounting **over** `/apps/koreader` rather than beside it is the whole trick.
The stub manifest and the real manifest are the same path, so the tile changes
from "Comes with the card install" to a working reader without the launcher
learning that a live session exists.

## What has to change to build it, and it is not nothing

**`CONFIG_SQUASHFS` is not set in this kernel.** `out/mainline/kernel.config`
says so; `CONFIG_BLK_DEV_LOOP=y` is already there and `CONFIG_ZLIB_INFLATE=y`
is already there, so the missing piece is `CONFIG_SQUASHFS=y` plus
`CONFIG_SQUASHFS_ZLIB=y` and a decompressor choice. That is a kernel rebuild,
which is exactly the cost that ruled xz out for the ramdisk in this round: a
new kernel means the wifi test image is no longer the same kernel as Live and
stops being a control for DEVIATIONS 287. **So this is a round that starts
AFTER Live has booted once**, not one that runs beside it.

There is a version that needs no kernel change, and it is worth writing down
because it may be the right first step:

| | squashfs on loop | tar into /tmp |
| --- | --- | --- |
| kernel change | `CONFIG_SQUASHFS` | none |
| resident RAM | the compressed size, about 40 MB for KOReader | the unpacked size, 97 MB |
| decompressed pages | page cache, reclaimable under pressure | tmpfs pages, not reclaimable without swap |
| reversible | `umount` gives it all back | `rm -rf` gives it all back |
| transfer | one file | one file |

The tar version works on the kernel that exists today and costs 97 MB of the
361 MB a live session has. That is affordable and it is the honest way to try
the idea before spending a kernel on it.

## What it must not become

- **It may not write to the device.** The stage lands in `/tmp`, which is
  tmpfs, which is RAM. Nothing about this touches the card, and the no-write
  rule that `tests/76-live-image.sh` enforces over every init script has to
  cover the stage script too, on the same terms.
- **It may not be required.** A live session with no host attached has to keep
  working exactly as it does now, tile and all. The stage is something a
  reader opts into after the session is already up, which also means the
  runbook keeps its current shape and gains a section rather than changing.
- **It may not be silent.** If the mount fails, the tile stays the stub and the
  script says why over ssh. A half-mounted reader that starts and crashes is
  worse than a tile that says where the reader lives.

## What would have to be measured

Nothing here has been run, so these are the numbers the round that builds it
owes:

- the transfer time for 40 MB over the gadget link, which the second-device
  runbook measured at 2 MB/s over WiFi and has never measured over USB;
- `MemAvailable` before and after the mount, on the device, with the launcher
  up, against the 361 MB this build states;
- whether squashfs page-cache pressure on a 361 MB machine actually behaves
  the way the table above assumes, or whether it thrashes with a book open.

<!--
  The backup pass runbook, written for the owner of a device that has never
  had anything of ours on it.

  THIS IS A TEMPLATE. scripts/in-container/build-backup-image.sh substitutes
  the @NAMES@ below from the image it just built and writes the result to
  out/phase2/backup/RUNBOOK.md, which is the copy to hand anybody. The
  substitution is a literal string replace, and the build refuses if a
  placeholder is left over, so a number in the shipped runbook can never be a
  number somebody typed in and forgot.

  The product's name is @OS_NAME@ here rather than spelled out because
  tests/36 keeps the name in exactly one shipped file, so that a rename cannot
  leave a stale copy behind in a payload nobody thought to grep.
-->

# The backup pass: copy your Kobo before anything is installed

This runs from memory on your Libra 2 and copies the device onto its own
memory card, before one byte of it has been changed. It is the first step of
an install from the browser, and it is the reason that install now has a way
back.

**Nothing on your device is overwritten.** The only thing written is one new
folder on the partition your books are on. Your Kobo system, Kobo's recovery
copy and the part of the storage that starts the device are all read, never
written.

The image is `@IMAGE_FILE@`, @IMAGE_BYTES@ bytes (@IMAGE_MIB@ MiB),
sha256 `@IMAGE_SHA256@`.

## Why the button sequence happens twice

This payload ends with your device running Linux out of memory, and from there
there is no way back into fastboot. The bootloader has a hook that would do it
on a flag Linux can set, and the hook is broken by an off-by-one in the
vendor's own code: it calls `fastboot` with no argument, gets a usage message,
and boots on (`docs/fastboot-entry.md` section 2.7). So the sequence is:

1. button sequence, backup pass, hold power until the device switches off;
2. button sequence again, install.

The page tells you when. It is the one cost of having a backup at all on this
route, and it is worth it: fastboot cannot read, so without this pass nothing
on a browser install has ever been copied off a device first.

## 0. Before you start

- Cable **directly into the host**. Not through a hub: the bootloader's gadget
  does not survive one (`docs/kernel-boot-experiments.md` section 11).
- `fastboot` on the host: `android-tools-fastboot` on Debian and Ubuntu,
  `android-tools` on Arch and Fedora.
- **About a gigabyte free** on the device. The copy is @TOTAL_MB@ MB and the
  payload refuses, with a sentence on the screen, if there is less than a
  gibibyte free. Nothing is written in that case.
- Charge it first. This reads and writes for a few minutes.
- Do not hold power together with a page key. That is Kobo's factory-restore
  gesture and it is destructive (`docs/fastboot-entry.md` section 2.4).

## 1. Into fastboot

1. Power the device fully off.
2. Hold the **TOP** page button.
3. Short-press power, and keep holding the top button through the first
   seconds.

```sh
fastboot devices              # one line: <serial> Android Fastboot
fastboot getvar max-download-size   # expect 0x19000000
```

If nothing enumerates within about 40 seconds, power cycle and try again. A
failed enumeration burns nothing.

## 2. Boot it

```sh
fastboot boot out/phase2/backup/@IMAGE_FILE@
```

The host prints `Sending 'boot.img' (@IMAGE_KB@ KB) OKAY` and then
`Booting OKAY`.

## 3. What you see, and when

The screen stays as it was for a few seconds, then the payload draws its own
lines on it, one under the last, as each region is copied and checked:

- the part that starts the device, @HEAD_MIB@ MiB;
- the Kobo system, @P1_MIB@ MiB;
- Kobo's own restore copy, @P2_MIB@ MiB;
- the two files Bluetooth needs;
- **Backup complete**, and then what to do next. The frontlight comes up at
  that point, so the page is readable whatever the reader had it set to.

**How long it takes.** @TOTAL_MB@ MB is read off the card, written back to the
card, and then read again to be checked, so about three times that much moves
across a bus that both ends share. The internal storage is a high speed SDHC
card (`mmcblk0: mmc0:aaaa SS32G 29.7 GiB`, `docs/fastboot-entry.md` section
1), whose four-bit 50 MHz bus tops out at 25 MB/s and which will not sustain
that with a read and a write interleaved. **Expect two to four minutes.** No
figure for this card's own throughput has ever been measured in this project:
the only number anybody has is 142 s for the same three regions pulled over
the USB network on 2026-08-31, which was the link's speed and not the card's
(`docs/kernel-boot-experiments.md` section 29). So the payload times itself
and prints what it actually got, in the log described below, and the next
round can use a real number.

If the screen never draws anything, the session is still reachable: the
payload brings up the USB network and ssh before it touches the card.

```sh
ssh root@@USB_NET_ADDR@ cat @BACKUP_REPORT@
```

## 4. What you are left with

On the partition your books are on:

```
@LOG_MOUNTPOINT@/@LOG_SUBDIR@/@BACKUP_SUBDIR@/<date>-<serial>/
    mmcblk0-head.img     the first @HEAD_MIB@ MiB of the storage
    p1.img               the Kobo system as it was
    p2.img               Kobo's own recovery copy
    MD5SUMS              what each of them should hash to
    README.txt           what they are, in plain words
    @OS_NAME@-backup.txt   every line of this session
```

**Check them on a computer**, which is the whole point of the MD5SUMS file:

```sh
cd <the folder>
md5sum -c MD5SUMS
```

**Copy the folder off the device.** It is currently on the same card it is a
copy of, which protects you against a bad install and not against a bad card.

The two Realtek Bluetooth files land separately, under
`@LOG_MOUNTPOINT@/@LOG_SUBDIR@/firmware/rtl_bt/`, with their own MD5SUMS.
That is where `S47libra2-bluetooth` looks for them on the first boot of the
installed system, and it is what makes Bluetooth work after a browser install.
Leave them there.

## 5. Then the install

The last page tells you. Hold the power button until the page says **Powered
off** - about four seconds, which is where this chip decides a hold is a hold.
Then unplug the cable, wait a few seconds and plug it back in. Then hold the
TOP page button, press power once BRIEFLY, and keep holding the top button for
fifteen seconds. Then go back to the page.

Every part of that is a bench result, taken on the dev unit on build 300, and
the two that look optional are the two that decide it. The cable has to come
out and go back in: holding the top button through the charger's own automatic
restart boots the installed system rather than the bootloader, and the whole
sequence with the cable out reaches fastboot not at all. The power press has to
be brief: the bootloader keeps fastboot open for thirty seconds only while the
power key is not held. Done that way, fastboot was on the host in 51 seconds.

If the device restarts on you, nothing is lost - the backup is on the card, and
the page says to run the sequence again.

Nothing about the install changes because of this pass: it writes the same
three things and the check runs afterwards as before.

## 6. If it refuses

Every refusal is a sentence on the screen and a line in the log, and every one
of them means nothing was written:

- **the storage is not laid out the way this expects** - the partition table
  or `bSysPartType` is not this device's. Do not install; the factory restore
  is the way out;
- **there is not enough room** - free up about a gigabyte of books;
- **the books partition could not be opened** - it is not a FAT partition, or
  it is damaged. A computer will say more about it than this payload can;
- **a copy did not come back the same** - what was read off the card and what
  landed on it disagree. Do not install: that is a card saying something about
  itself.

The payload never reboots the device on any path. It powers off once, at the
end, as the answer to your own hold on the power button, with the card
unmounted first; on every refusal it stops and says so and holding the power
button is the way out. Nothing it has written is in the way of a normal Kobo
boot.

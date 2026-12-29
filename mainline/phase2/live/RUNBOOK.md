<!--
  The Live runbook, written for the owner of a device this has never been
  installed on.

  THIS IS A TEMPLATE. scripts/in-container/build-live-image.sh substitutes the
  @NAMES@ below from the image it just built and writes the result to
  out/phase2/live/RUNBOOK.md, which is the copy to hand anybody. The
  substitution is a literal string replace, and the build refuses if a
  placeholder is left over, so a number in the shipped runbook can never be a
  number somebody typed in and forgot.

  The product's name is @OS_NAME@ here rather than spelled out because
  tests/36 keeps the name in exactly one shipped file, so that a rename cannot
  leave a stale copy behind in a payload nobody thought to grep. The build
  reads it out of the staging tree.
-->

# @OS_NAME@ Live: try the whole system without installing it

This runs @OS_NAME@ on your Libra 2 from RAM. The launcher, the reader, the
terminal, the display, the frontlight, WiFi, Bluetooth, the weather on your
home screen, and your own books. It is the real system: the same files an
installed device runs, minus a handful of things that a five-minute try does
not reach, and the next section is the list.

**Nothing is written to your device.** No partition, no bootloader environment,
not one sector. Your FAT partition is mounted READ ONLY so your books show up;
everything else lives in memory. Hold the power button, turn it back on, and
your Kobo is exactly as it was.

The image is `@IMAGE_FILE@`, @IMAGE_BYTES@ bytes (@IMAGE_MIB@ MiB),
sha256 `@IMAGE_SHA256@`.

## What a live session cannot do

Say this out loud before you start, because it is the deal:

- **nothing you do is saved.** Reading position, a WiFi password, a setting:
  all of it is in RAM and goes when the power does;
- **your books are readable and not writable.** They open in the reader and
  they are listed in My Library; nothing you do to one can be saved back;
- **you cannot put a book on it during a session.** The cable carries the
  network and no drive: connect to computer is not offered, so nothing can
  write to a device you have only lent us. An install has it;
- **KOReader is not in this image.** It is not part of an install either. It
  is a separate app that is added from the card once the system is on the
  device, from Settings and then Add apps. Your books open in this system's
  own reader here;
- **there is no dictionary.** Holding a word on a page looks a word up on an
  installed device, out of a 21 MB copy of WordNet that would have been two
  thirds of this payload. In a live session nothing opens;
- **your books are the only files you can reach.** The Files app, which browses
  the card itself, is not here: the card is mounted read only, so every rename,
  delete and new folder in it would have been refused;
- **books cannot be shared over Wi-Fi.** Connect over Wi-Fi is still in
  Settings and it will tell you the file server is not on this image. It would
  have had nowhere to put an upload in any case;
- **this device has no name on the network** for the same reason, so nothing
  will find it as a `.local` address during a session;
- **one typeface instead of six.** The reader sets a book in Gelasio, which is
  what an installed device picks by default anyway. The other five went with
  the dictionary;
- **Kobo's own software is not running.** No Kobo sync, no store, no Overdrive,
  for as long as the session lasts.

Everything on the device survives untouched, because none of it is written to.
All of it comes back with an install, and an install is a separate decision.

## 0. Before you start

- Cable **directly into the host**. Not through a hub: the bootloader's gadget
  does not survive one (docs/kernel-boot-experiments.md section 11).
- `fastboot` on the host: `android-tools-fastboot` on Debian and Ubuntu,
  `android-tools` on Arch and Fedora.
- The private key at `~/.ssh/libra2_ed25519` if you want a shell. Its public
  half is baked into the image, the same key the installed system uses.
- Do not hold power together with a page key. That is Kobo's factory-restore
  gesture and it is destructive (docs/fastboot-entry.md section 2.4).
- Charge it first. A live session runs the panel and the radio, and a device
  that dies mid-session is a power cycle, which is also the way out.

## 1. Into fastboot

1. Power the device fully off.
2. Hold the **TOP** page button.
3. Short-press power, and keep holding the top button through the first seconds.

```sh
fastboot devices              # one line: <serial> Android Fastboot
fastboot getvar max-download-size   # expect 0x19000000
```

If nothing enumerates within about 40 seconds, power cycle and try again. A
failed enumeration burns nothing.

## 2. Boot it

```sh
fastboot boot out/phase2/live/@IMAGE_FILE@
```

The host prints `Sending 'boot.img' (@IMAGE_KB@ KB) OKAY` and then
`Booting OKAY`. **Start counting from `Booting OKAY`.**

## 3. What you see, and when

| From `Booting OKAY` | What should happen |
| --- | --- |
| about @UNPACK_SECONDS@ s | the kernel unpacks @RAMDISK_MIB@ MiB of ramdisk into @TREE_MIB@ MiB of system. Nothing on the glass yet |
| by 20 s | the @OS_NAME@ **splash**: the name on a white screen |
| by 60 s | the **home screen**: the status bar, the app tiles, the version along the bottom |
| by 60 s | the USB link, if you have the cable in: `ssh -i ~/.ssh/libra2_ed25519 root@@USB_NET_ADDR@` |

Only the first row is measured. It comes from a real boot of the wifi test
payload on a working unit, which unpacked its ramdisk at 13.4 MB a second
(DEVIATIONS 229). The other three are budgets with room in them, not stopwatch
readings: no live session has ever reached the home screen, and a runbook that
implied otherwise would be lying to you.

**What success looks like:** the @OS_NAME@ launcher's home screen, portrait,
page keys on the right, your books across the top, and the version along the
bottom. My Apps holds the Terminal. Tap a book and it opens in the reader,
which is the thing this session is really for.

## 4. When dark means hold power

E Ink holds whatever was last on it, so "dark" here means the screen has not
changed since you started counting.

- **at 90 s, still nothing:** plug the cable in, if it is not already, and look
  for the device on the USB link. If ssh answers, the system is up and the
  panel is the problem, and section 5 says what to read;
- **at 150 s, no screen and no USB link either:** hold the power button for
  about ten seconds until the device goes off. That is the end of the session.

150 seconds is not an arbitrary number: it is exactly how long the first Live
boot was given on 2026-09-02 before it was powered off (DEVIATIONS 287), so a
second dark boot at the same mark is directly comparable with the first.

**Holding power is safe at any point.** Nothing has been written, there is
nothing to interrupt and nothing to undo. The device comes back on its own
firmware.

## 5. If the screen stays blank but ssh answers

```sh
ssh -i ~/.ssh/libra2_ed25519 root@@USB_NET_ADDR@
cat @LIVE_REPORT@
dmesg | grep -i 'hwcfg-gate\|vcom\|epdc'
```

Two refusals are designed in and both say so in that file:

| What it says | What it means |
| --- | --- |
| `hwcfg-gate: VERDICT: FAIL` | this is not the board revision the device tree was derived from. Nothing beyond ssh was started. Power off |
| `libra2-vcom: REFUSING` | this panel's own calibration could not be read out of the device, so the display was left down rather than driven on a guess. Power off |

Neither of those has written anything to the device.

## 6. Your books

The FAT partition is mounted read only at `@LOG_MOUNTPOINT@`, which is where My
Library looks. Your books are listed there and they open, in this system's own
reader, laid out the way an installed device would lay them out. What is not
kept is where you got to: close the book, or turn the device off, and the page
you were on goes with everything else in RAM.

## 7. WiFi

**The WiFi page works in a live session**, and it did not before round 9d. The
radio is switched on for you at boot, so Settings > WiFi lists the networks in
range: tap one, type the password, and the device joins it. The clock is set
from the network a moment later, and the weather cell fills in once you have
picked a place.

None of it is written to your device. Our own directory on the card,
`libra2-linux`, is a RAM disk for the length of the session: the WiFi password,
the network it remembers, the place you chose for the weather and every setting
you change all live there, and all of it goes with the power. If this device
has run @OS_NAME@ before, whatever was already on the card is copied into that
RAM disk at boot, so a network it already knew is joined by itself.

The shell over USB is still there if you would rather:

```sh
ssh -i ~/.ssh/libra2_ed25519 root@@USB_NET_ADDR@
libra2-wifi scan
printf '%s' 'your password' | libra2-wifi join 'your ssid'
libra2-wifi status
```

## 8. The way out

Hold power until it goes off, then power on normally.

**The device returns to its own stock firmware, untouched.** There is nothing
to undo and nothing to restore.

## What this is for

If you like it, the installation is a separate procedure that DOES write to the
device: `docs/second-device.md` is the runbook, and it starts with a full
backup. An installed device has the dictionary, the six typefaces, the Files
app, sharing over Wi-Fi and a name on the network, and it can add KOReader from
Settings whenever you want it. Nothing about this live session commits you to
any of it.

# Kobo Libra 2 revision B — compatibility specification

**Status:** USB-only RAM candidate built. No physical acceptance or installation.
**Evidence date:** 2026-12-31.  
**Baseline:** InkHub 1.0.1, [source import `18e254cc`](https://github.com/taichikuji/inkhub-sc/commit/18e254cc0e0eee1b2f78d8205f35f5b18b8c3145), mainline kernel pinned to [`8c68d420`](https://github.com/akemnade/linux/tree/8c68d420f2a30cfdd6673d971e8ae325e9835fe6).

## Scope

Build a complete, stable, independent personal port of InkHub for **E70K10B0x00**, retaining all available InkHub features and the original supported hardware profile. No commercial release is planned. Respect upstream licenses and notices, work in the fork, and reuse existing mechanisms where they fit. Further Kobo models can be considered after this port works; different device families such as Kindle require their own hardware, boot and recovery investigation.

The local procedure below is for temporary RAM boot only. A previous RAM experiment demonstrated display and touch only; it does not establish acceptance of the revised kernel or remaining features.

## Hardware identity and evidence

Evidence was collected read-only from the original Nickel firmware using temporary NickelMenu diagnostics: the active FDT, live device tree, relevant sysfs device/driver bindings, selected boot messages, and eleven completed stock hardware captures at nine distinct brightness/warmth conditions. No register or firmware writes were performed. Original captures remain private.

- Stock kernel: Linux `4.1.15-00868-g58a2758be07`, build #106, ARMv7, 2025-08-07.
- Active FDT: valid FDT magic, 36,864 bytes; root model `Freescale i.MX6SLL NTX Board`; compatible `fsl,imx6sll-lpddr3-arm2`, `fsl,imx6sll`.
- Live device-tree archive: 1,382 entries. Relevant nodes match the active FDT.

All eleven captures agree on the following verified NTX HWCONFIG identity:

| HWCONFIG field | Value | Meaning |
| --- | ---: | --- |
| bPCB | 101 | E70K10 |
| bCPU | 10 | mx6sll |
| bPCB_REV | 0 | 0x00 |
| bPCB_LVL | 1 | B |
| bPMIC | 1 | RICOH619, corroborated by the bound driver |

### Confirmed hardware differences

| Function | This stock device (bound driver) | InkHub 1.0.1 DTS/config |
| --- | --- | --- |
| System PMIC / battery | Ricoh RICOH619, I²C bus 2 address `0x32`, `ricoh619-battery` | ROHM BD71828 at `0x4b` |
| Frontlight | TI LM3630A, I²C bus 0 address `0x36`, `lm3630a_bl` | Two Awinic AW99703 devices (one per bus) |
| E-Ink panel PMIC | Silergy SY7636, I²C bus 1 address `0x62`, `sy7636` | Fitipower JD9930 / FP9931 at `0x18` |

This is a hardware variant, not a cosmetic board-name mismatch. The existing InkHub [board gate](../mainline/phase2/wifi-test/hwcfg-gate) intentionally expects `bPCB=101` and `bPMIC=6` ([configuration](../mainline/phase2/wifi-test.conf)). Add a separate, verified profile for the identity above; do not bypass the gate, apply the existing power tree to the RICOH619 device, or accept unknown combinations.

## System PMIC, regulators and battery

- Live tree: `/soc/aips-bus@02100000/i2c@021a8000/ricoh619-i2c@32`, compatible `ricoh,ricoh619`; children battery (`ricoh,ricoh619-battery`), RTC, power key, and regulators (Ricoh type 619).
- Vendor DT GPIO cells resolve to: interrupt GPIO4_19 active-low, charger GPIO4_20 active-low, battery-low GPIO3_28 active-low. These are **vendor binding observations**, not ready-made mainline bindings.
- The stock battery node includes `ricoh,fg-sus-curr=0x445c`, `ricoh,fg-hiber-curr=0x2ee`, and `ricoh,monitor-time=60`. Several charger fields have value `0xff`; do not interpret those as literal charge limits without checking the vendor driver.
- CPU ARM/SOC regulator references and the vendor regulator/suspend constraints are in the captured DT.

### Observed regulator state

RICOH regulator snapshots across eight captures were consistent. Values are stock sysfs readings in µV. A disabled rail's reported voltage does **not** mean it is energized; a 0/0 constraint does **not** establish an allowed voltage range. Some vendor values may be cached or reflect selector-to-voltage translation. Never turn observations directly into a mainline voltage programming table or inherit the BD71828 rail values.

| Rail(s) | State | Reported µV | Constraint range, if nonzero |
| --- | --- | ---: | --- |
| DC1, DC3, DC4 | enabled | 600000 | unspecified |
| DC2 | enabled | 987500 | 662500–1000000 |
| DC5 | enabled | 1062500 | 712500–1100000 |
| LDO2, LDO3, LDO7, LDO8 | enabled | 900000 | unspecified |
| LDO5, LDO6 | enabled | 600000 | unspecified |
| LDO1, LDO4, LDO9, LDO10 | disabled | 900000 | unspecified |
| LDORTC1 | enabled | 1700000 | unspecified |
| LDORTC2 | disabled | 900000 | unspecified |
| vdd3p0 | enabled | 3200000 | 2625000–3400000 |
| SD3_SPWR | not exposed | 3000000 | unspecified |

### Battery and charger

| Stock sysfs supply | Type |
| --- | --- |
| `acpwr` | Mains |
| `usbpwr` | USB |
| `mc13892_bat` | Battery |
| `mc13892_charger` | Battery (charger alias) |

All attach to the RICOH619 battery platform driver. Do not select the charger alias as the battery. Two samples while discharging: 98% / 4,152,600 µV and 99% / 4,156,200 µV (latter temperature 223 in the stock sysfs ABI). Mains/USB supplies indicated offline; charge behavior under a cable and battery design capacity were not established.

### Mainline implementation

The [B tree](../mainline/dts/imx6sll-kobo-libra2-b.dts) describes the devices separately. The three I²C controllers and clients, external power switches and GPIO keys are disabled. The kernel probes hardware before userspace can validate HWCONFIG. No external regulator constraints, CPU supplies or suspend states are applied in this stage. Kobo's GPL imx6sll-e70k14b00-base.dts points ARM at DCDC5 and SOC at DCDC2. Confirm these references and suspend states against the actual unit before enabling DVFS. The original board's values do not apply.

The pinned kernel has candidate Kconfig support: `MFD_RN5T618` (includes RC5T619), `REGULATOR_RN5T618`, `RN5T618_POWER` (requires ADC/IIO support) and `RTC_DRV_RC5T619`. Translate the stock regulator constraints, GPIO/pinctrl, power key, RTC, charging and suspend semantics through the correct mainline bindings. Do not reuse the BD71828 battery curve. Driver presence is not proof of correct binding, power sequencing or battery behavior.

The RC5T619 MFD creates regulator, watchdog, power, ADC and RTC children. The power driver requests IIO vusb/vadp and may enable a stopped fuel gauge during probe. It warns of inaccurate readings after a stock shutdown that disabled the gauge. Keep the USB test brief, then check battery level back in Nickel. The launcher skips mc13892_charger and uses the Ricoh gauge without BD71828 OCV fallback. The regulator, RTC, IRQ and power-off callbacks have not run on B.

## Frontlight

Stock node `/soc/aips-bus@02100000/i2c@021a0000/lm3630a-i2c@36`, compatible `ti,lm3630a_bl`. Vendor `gpios` resolves to GPIO2_10, `pwron` to GPIO5_13 (active-high in the captured cells); the two signals are distinct and their sequence must be checked against the stock driver.

| Stock sysfs node | Function | Maximum |
| --- | --- | ---: |
| `lm3630a_led` | aggregate UI brightness | 100 |
| `lm3630a_leda` | channel A, warm | 255 |
| `lm3630a_ledb` | channel B, cool | 255 |
| `mxc_msp430.0` | NTX wrapper | 100 |

### Stock brightness transfer points

All measured actual brightness values matched the respective brightness value for the LM3630A nodes. The NTX wrapper's `actual_brightness` matched the aggregate brightness but its `brightness` attribute remained 0. Nine distinct conditions are backed by eleven captures (two repeats). The owner positioned the centre of the warmth slider by eye: **Centre means approximately neutral**, not a verified exact 50% warmth setting.

| Nickel brightness | Warmth | Raw A (warm) | Raw B (cool) | Captures |
| ---: | --- | ---: | ---: | --- |
| 0% | Centre | 0 | 0 | 10 |
| 20% | Cold | 0 | 149 | 1, 3 |
| 20% | Warm | 148 | 0 | 2 |
| 50% | Cold | 0 | 194 | 4, 6 |
| 50% | Warm | 194 | 0 | 5 |
| 50% | Centre | 168 | 169 | 9 |
| 100% | Cold | 0 | 246 | 7 |
| 100% | Warm | 246 | 0 | 8 |
| 100% | Centre | 220 | 221 | 11 |

An additional initial snapshot (warmth slider not recorded) measured aggregate 13%, A=0, B=133, actual values equal to brightness, and NTX wrapper brightness=0, actual=13.

These are stock driver/sysfs codes observed during normal UI operation, **not** optical output or a complete calibration table. The nonlinear transfer and mixed-channel behavior rule out simply multiplying brightness by 255 or applying a linear split of the two channels. For example, 50% neutral uses 168/169 rather than 97/97, and 100% neutral uses 220/221 rather than 123/123. Intermediate intensities/warmth settings remain unsampled.

### Mainline implementation

The pinned kernel includes `BACKLIGHT_LM3630A`. Its [mainline binding](https://github.com/akemnade/linux/blob/8c68d420f2a30cfdd6673d971e8ae325e9835fe6/Documentation/devicetree/bindings/leds/backlight/lm3630a-backlight.yaml) uses `ti,lm3630a` with LED-bank child nodes, unlike the vendor compatible. Prefer the device's stock, revision-appropriate calibration data and verify mainline's mapping/mode; use the above samples as acceptance reference points, not untested raw hardware commands. The AW99703 lookup table and two-device naming assumptions must not be reused. Mainline light-power sequencing and both brightness channels require hardware acceptance.

The [B decoder](../mainline/src/libra2-launcher2/libra2-ui/src/libra2_b.rs) reads the system head locally. It checks PCB identity, NTX item chain, types 6/7, 844-byte colour rows and all recorded pairs. It infers direction from the endpoints and requires a common row for the two approximate centre samples. It uses discrete percentages and the nearest stock colour row. Selectors resolve per point, per colour, then per header. Stock selector 255 enables a bank at selector zero. Absent calibration is refused. The expected catalogue location is a hypothesis until validated on the private copy.

Kobo's lm3630a_bl.c, _lm3630a_set_FL, raises FL_POWER_ON then HWEN and waits 50 ms before setup. It lowers HWEN before FL_POWER_ON when off. The pinned driver only requests HWEN, sets both current fields to 0x1f and disables codes below four. A raw brightness write cannot reproduce the vendor sequence or currents. The decoder is available for offline verification. There is no live LM3630A writer in the Try image.

## E-Ink panel

The stock DT describes **both** `ti,tps6518x` at `0x68` and `Silergy,sy7636` at `0x62`. The static EPDC supply phandles reference TPS6518x regulator nodes; that alone does not establish which device is physically fitted. Live driver binding resolves the ambiguity:

- `/sys/bus/i2c/devices/1-0062/driver` points to `sy7636`; device name `sy7636`.
- `1-0068` exists as a declared `tps6518x` device, but no driver link was returned.
- Stock boot log: `sy7636_detect success`, `sy7636 1-0062: PMIC SY7636 for eInk display`, `sy7636_probe success`, four regulators, and successful sensor probe.
- Vendor node supplies: DISPLAY_SY7636, VCOM_SY7636, V3P3_SY7636, TMST_SY7636. The capture records `gpio_pmic_pwrall=46` (GPIO2_14), `gpio_pmic_powerup=40` (GPIO2_8), pwrgood GPIO2_13 and VCOM control GPIO2_3. Vendor delay and voltage selector fields are recorded in the original FDT; do not transplant them blindly into mainline.
- All four EPD regulator nodes were registered through the SY7636 driver. DISPLAY, VCOM and V3P3 were disabled at rest; TMST sample 20–21 (temperature readout is exposed through a vendor regulator abstraction). VCOM constraint bounds from stock sysfs: -4,325,000 to -500,000 µV.
- The driver reported an initial VCOM of -2.500 V, then loaded the device-specific calibration from HWCONFIG: -1.470 V on this unit. **Neither value is a universal default, nor are the constraint bounds settings.** Preserve per-device VCOM and waveform handling. Earlier temperature readings reached 18–19 °C.
- Stock logs contained GPIO request failures (-16) for VCOM/powerup. Do not copy those conflicts into the new DTS just because stock continued to boot.

The pinned kernel includes `MFD_SY7636A` and `REGULATOR_SY7636A`. Validate the vendor-to-mainline binding, EPDC supply links, power sequencing and per-device calibration rather than assuming it is safe because SY7636A support is present.

The SY7636A driver in this pin provides get_voltage and ONOFF on a single VCOM regulator. Patch 0019 requires a programmable linear regulator plus DISPLAY and V3P3. The vendor SY7636_SET_VCOM_MV macro places selector bit 8 in bit 7 of the high register. The pinned reader shifts that register left eight and masks to nine bits, effectively taking bit 0. Check the actual silicon and register semantics before adding a setter. Never use a global fallback or alias three supplies onto one output.

## Other observed hardware and software

| Subsystem | Stock enumeration |
| --- | --- |
| Accelerometer | KX122, I²C 0-001e, driver `kx122` |
| Touch | Elan EKTH3500, I²C 1-0010, driver `elan_ktf`; input name Elan Touchscreen |
| Physical buttons | input0 `gpio-keys`, vendor `ntx_event0` platform driver |
| RTC | rtc0 `rtc_ricoh619`; rtc1 SNVS |
| Framebuffer | `mxc_epdc_fb`, driver `imx_epdc_v2_fb`, **virtual** framebuffer size 1280×1792, 32 bpp (not the physical panel resolution) |
| Wi-Fi | wlan0, SDIO Realtek RTL8723DS driver `rtl8723ds`; stock module 8723ds and sdio_wifi_pwr |
| Storage / SDIO hosts | mmc0 and mmc1, `sdhci-esdhc-imx` |
| USB device controller | ci_hdrc.0, driver ci_hdrc, not attached during the sweep |
| CPU | 198 / 396 / 792 / 996 MHz available; stock interactive governor |
| Sleep | freeze, standby, mem available (advertised, not exercised by this sweep) |

Bluetooth functionality, charging under cable, suspend/resume and the other runtime capabilities still require acceptance on the new build. Preserve the device-owned Bluetooth firmware using the existing recovery/backup mechanism.

## Implementation and delivery requirements

### Hardware profiles and build

Maintain the existing supported BD71828/AW99703/JD9930 hardware configuration and add the E70K10B variant separately. Select it from verified hardware identity and refuse unknown combinations. Use vendor and mainline sources plus captured evidence to translate each binding and verify the resulting DTB and kernel config. Relevant baseline files:

- [DTS](../mainline/dts/imx6sll-kobo-libra2.dts)
- [Kernel config](../mainline/config/libra2.fragment)
- [Launcher sysfs access](../mainline/src/libra2-launcher2/libra2-ui/src/sysfs.rs)

Build on Linux with ARM hard-float GCC 14, binutils, bc, flex, bison, m4, dtc, libssl-dev, make, xz, dpkg-deb, Python 3, OpenSSH and curl. Use fresh output directories. The scripts use the pinned Git archive, its embedded commit, the project patch series except 0062 (references the suspend-only gSleep_Mode_Suspend from gpio_keys_shutdown), and SHA-256 locked Debian armhf packages. The original build retains 0062. The USB kernel keeps the boot clock and omits suspend, mass storage, graphics and radios. Its two board DTBs are compared offline. Only B is bundled.

```sh
pin=$(awk '$1=="kernel" {print $2}' mainline/sources.lock)
curl -fL "https://codeload.github.com/akemnade/linux/tar.gz/$pin" -o linux.tar.gz
bash mainline/phase2/try-b/kernel.sh linux.tar.gz /tmp/ink-kernel
bash mainline/phase2/try-b/bundle.sh /tmp/ink-kernel /tmp/libra2-b-usb
python3 tests/libra2-b/images.py /tmp/libra2-b-usb
python3 tests/libra2-b/stock.py
python3 tests/libra2-b/probe.py
```

The optional integration test runs with QEMU 10 and host dropbearconvert. Pass `python3 tests/libra2-b/qemu.py ROOT BUNDLE` an extracted Debian trixie armhf root with linux-image-6.12.117+deb13-armmp, iproute2, dropbear-bin and dependencies. A separate test init runs the gate fixtures, S05, dummy_hcd, cdc_ether and a client in another network namespace. It retrieves logs twice across UDC unbind/rebind. This exercises the packaged ARM userspace with a different kernel, simulated host controller and synthetic identity. It cannot verify the production init, MMC path, ci_hdrc or Kobo bootloader.
 Report measurements, unsupported functionality and physical-test requirements honestly. QEMU/host checks complement but do not replace device testing.

### Local, reversible test path (Try)

Provide a documented local **Try** path for macOS/Linux using the existing fastboot-based live payload: the correct kernel, DTB and initramfs boot into RAM. Distinguish it from **Install** and from any diagnostic kernel that boots an already-installed InkHub root. The latter is not a safe stock-device test.

- Do not write, repartition, mount stock partitions read-write, replace boot components, or offer writable mass storage backed by the card. Use tmpfs for temporary state; if books or stock firmware data are needed, access read-only where appropriate and avoid exposing private content.
- Keep the RAM-boot and hardware identity guards. Fail closed if identity, platform or boot mode is unknown; never bring up unfamiliar power rails.
- **USB lifeline is the first acceptance milestone.** After a valid RAM/board check and before display initialization, verify host recognition of the USB gadget, local USB Ethernet and SSH, kernel/boot log retrieval and reconnect after unplugging/replugging. Do not depend on frontlight/UI or Wi-Fi to diagnose a broken boot. Preserve network-only RAM setup and avoid unauthenticated network exposure. Verify that powering off/rebooting returns to the intact stock OS.
- Use the existing [USB gadget script](../mainline/rootfs/etc/init.d/S05libra2-usbgadget) and [RAM boot gate](../mainline/phase2/backup/ram-boot-gate). The existing [backup init](../mainline/phase2/backup/init) documents the intended sequence: RAM gate, board gate, USB lifeline, display, then backup. Test behavior, not just scripts or fake configfs.
- Only then validate display, touch, brightness/warmth (including off and the stock mapping above), all inputs, battery/charging, RTC, suspend/resume and shutdown, Wi-Fi, Bluetooth, USB storage where appropriate, plus all existing InkHub apps and workflows. Record concrete real-hardware outcomes and regressions.

#### Owner procedure (macOS or Linux)

Use only the USB candidate on the characterized E70K10B. Do not use the installed-root ramboot tool, upstream installer, bootenv patches or any flash command. Charge in Nickel first. Use a direct data cable, no hub, with other fastboot devices disconnected. Check that the host has no competing route for 192.168.2.0/24. Install Android platform-tools, Python 3 and OpenSSH. Verify the archive SHA-256 against the handoff before extracting it. In a fresh private directory run

```sh
tar -xzf libra2-b-usb.tar.gz
cd libra2-b-usb
shasum -a 256 -c SHA256SUMS     # Linux can use sha256sum -c SHA256SUMS
umask 077
ssh-keygen -t ed25519 -f ./owner
sh prepare.sh ./owner.pub
```

Only the public key enters the RAM image. Stop on any error. Fully power off, hold the **top page button**, tap power briefly and release power immediately. Keep holding only the page button for the first seconds. **Never hold power and a page key together** (factory reset). Release the page key before testing.

```sh
fastboot devices
fastboot getvar max-download-size
# Proceed only for one reader and 0x19000000
fastboot boot try.img
```

If absent after 40 seconds, disconnect and return to normal boot. After Booting OKAY expect a static screen and USB 1d6b:0104, ECM only. No disk should appear. Use `ip -br link` on Linux or `networksetup -listallhardwareports` on macOS to identify the new interface (host address de:ad:be:ef:04:17). Replace IFACE below with its name. Run only the matching line.

```sh
sudo ip address replace 192.168.2.1/24 dev IFACE && sudo ip link set IFACE up  # Linux
sudo ifconfig IFACE inet 192.168.2.1 netmask 255.255.255.0 up                  # macOS
```

The host key is generated in RAM. Trust first use only on this direct link. Keep try.hosts through reconnect. For another cold RAM boot use a fresh known-hosts file. No password, forwarding or interactive shell.

```sh
kobo() { ssh -T -o IdentitiesOnly=yes -o UserKnownHostsFile=./try.hosts -i ./owner root@192.168.2.2 "$@"; }
kobo status
kobo logs > boot-private.log
# Unplug, reconnect, identify the interface and reapply its address.
kobo status
kobo logs > reconnect-private.log
kobo reboot
```

Require configured UDC, ro=1 on disk and all partitions, both gates passed and no card mount. Keep logs private. Disconnect after reboot and verify Nickel, books and annotations. On timeout, unexpected storage or errors, stop, disconnect and hold **power alone** until off, then start normally. A failed gate requests reboot. Report phase, host OS, USB enumeration, SSH/reconnect and Nickel result without identifiers. This build cannot demonstrate charging, battery safety, display or radio operation.

### Stock backup, restore and installation gate

Reuse the existing [upstream backup implementation](../mainline/phase2/backup/libra2-backup), validating its coverage on this revision. It copies raw bytes of the entire 24 MiB head region, partition 1 (stock system), and partition 2 (recovery). The head includes the partition table, bootloader, HWCONFIG, device-specific VCOM/waveform and boot slots. It harvests the device-owned Bluetooth blobs, checks source/copy MD5 values and verifies the manifest before reporting success. It writes backup files to the books/FAT partition, not the source system or recovery partitions. This is a **stock-system recovery backup**, not a byte-for-byte image of the whole disk or a backup of all personal files.

Our requirements:

- Validate partition layout, target device and image sizes; create a backup from a quiescent stock/RAM environment with read-only sources. Retain the guards, size checks, manifest and read-back verification. Where appropriate, add SHA-256 integrity verification of the off-device copy. Never copy or replace per-device hardware identity, waveform or firmware from another unit.
- Keep the system recovery backup lossless and compact. Do not make a full raw copy of the large FAT/data partition mandatory. Archive/compress the raw system regions losslessly, preferably on the host if that avoids wasting RAM/CPU and local free space; verify decompressed lengths and hashes against originals. A whole-card raw image, if offered, is a distinct optional backup and may be larger even when compressed.
- Keep books, annotations, reading database/settings, and other personal data intact. Offer a separate user-data backup to the host before installation; document what install/rollback does to that partition and verify it on a disposable image. Never require deleting books to make a backup; if local free space is insufficient, prefer streaming/copying to the host or advise freeing space only after the user has verified the off-device copy.
- Provide simple local **Backup** and **Restore stock** workflows that work independently of an installed InkHub boot. Keep a second copy off the Kobo, a manifest/checksums and verified recovery instructions. Validate backup completeness, restore compatibility for the same device, and a synthetic restore test before using any real target. Keep the original backup immutable and private. Do not label image restoration as complete until recovery and personal-data expectations are clear.
- Full real-device compatibility and backup/restore acceptance must both pass before any destructive installer action. Installation and restoration write to the real device only with separate explicit owner approval; no unattended flashing or installation. A test failure returns to Nickel.

#### Host copy and recovery rehearsal

After USB acceptance only, use the same local flow with `sh prepare.sh owner.pub system` and `fastboot boot system.img`. Confirm the fresh SSH host key with status, then run `python3 stock.py system PRIVATE_OS --key owner` and reboot. Repeat separately with `personal`, `personal.img` and `python3 stock.py personal PRIVATE_DATA --key owner` for the whole FAT partition, including unused bytes. This can require card-sized free space. Neither export is enabled in try.img.

Copy the entire private folder to a second independent drive. Keep both copies encrypted and offline. Verify each with `python3 stock.py verify FOLDER`. Preserve the manifest separately against tampering. The host checks upstream geometry, source SHA-256 from a second read, decompressed length and hash. The system head contains private device data. P1 retains the original Bluetooth files untouched. From the source checkout run `sh tools/audit-libra2-b.sh PRIVATE_OS` (Linux, Rust 1.85, debugfs and space for temporary decompression). This checks the verified archive with the upstream VCOM and waveform decoders, the LM3630A table reader and the upstream Bluetooth allowlist. The script keeps temporary files private and removes them on exit. Keep diagnostic output local. A failed component check blocks acceptance, even if archive integrity passes. The host test `python3 tests/libra2-b/stock.py --audit` exercises the calibration path and requires rejection of missing firmware. An unknown firmware hash requires investigation.

For a disposable same-unit regular image, run `python3 stock.py restore-image PRIVATE_OS --source card.img --output restored.img`. This creates a new file, checks the serial sector fingerprint, HWCONFIG and layout, verifies all restored regions and compares the entire tail starting at P3. Requires the source image to retain its original identity and partition table. No block-device writer is provided. If the partition table or identity is damaged, stop for supervised recovery. The existing factory reset erases personal data and the on-card backup. It does not restore this archive. There is no approved B installer.

### Artifact efficiency

The USB candidate uses a 3,931,672-byte LZMA zImage, 21,405-byte DTB and gzip initramfs (2,591,545 bytes from 4,438,996 before adding a key). The resulting Android image is 6,549,504 bytes with an Ed25519 key. No filesystem image or swap is included. Recompression on this Cloud host took 0.09 s at gzip level 1 (2,669,949 bytes), 0.36 s at level 9 and 1.73 s for XZ level 6 (1,935,964 bytes). The current kernel only unpacks gzip initramfs. Physical boot time remains unmeasured.


Apply the same measured resource discipline used in Flip: distribution images, RAM test artifacts, and stock backups should be as small as possible **without losing information needed for boot or restoration**. Choose reproducible lossless compression, compare size/build/boot costs and document the result. In new images, avoid shipping transient swap contents or large preallocated empty regions; if swap is genuinely needed, initialize it at runtime or via the existing image layout. Use sparse/zero-filled regions only when demonstrably disposable and only on newly generated artifacts. On stock backups, do not assume free space contains zeroes, zero the user's storage, or omit any device-specific boot/recovery region to save space. A compact system backup with separate personal data need not be a full 32 GB disk image.

### Reusable hardware reconnaissance

Add a small, production-quality, read-only hardware discovery script: one documented invocation, versioned schema/report, explicit consent/preview of collected categories, private raw attachments only if needed, graceful handling of unsupported devices, clear success/failure, no files written outside the temporary output folder, and predictable cleanup of the temporary NickelMenu entry and script. It must not depend on installation or backup or need privileged writes just to identify hardware.

- Collect machine/board identity and exact kernel version; active DTB and live node tree where exposed; platform, I²C/SPI/SDIO and USB device/driver bindings; regulator names and observed constraints; battery/charger, RTC, backlight, display, input devices, wireless drivers, storage topology and power states.
- Read NTX HWCONFIG identity only after identifying the applicable device/layout and validating its format; the fixed Libra 2 offsets must not be blindly applied to another platform. Don't collect serial numbers, MAC addresses, credentials, books, account data, or full device backups as part of this generic probe. Label unavailable fields explicitly, and keep the raw capture local/private with an owner-reviewed sanitized report for the fork.
- Include a short optional frontlight sampling procedure with the stock UI (off, low/mid/high brightness at cool/warm, approximate neutral) instead of writing raw hardware registers. Record channel warmth and actual observed brightness; distinguish driver readings from measured optical output.
- Produce a compact report and optional private raw DTB archive. Validate against captured fixtures and handle absent sysfs paths gracefully.
- Support stock Kobo variants, such as a future Clara, only after the device owner's consent. Do not assume the same SoC, bootloader, storage layout or PMIC. New support should be an evidence-backed profile, using existing board guards and per-device configuration, not a variant guessed from its marketing name. Document binding translation and tests still requiring an actual device. A probe reduces discovery work; it cannot guarantee a one-shot port to new silicon or prove safe charging, suspend, or display power sequencing.

#### Nickel owner workflow

Preview with `sh /mnt/onboard/.adds/kobo-probe.sh`. With consent, place the script there and add only this line to a temporary NickelMenu file under .adds/nm/

```text
menu_item :main :Hardware report :cmd_output :60 :/bin/sh /mnt/onboard/.adds/kobo-probe.sh --collect /mnt/onboard/.adds/probe-01
```

Use a new directory per run. Success creates report.tsv (schema inkhub.kobo/1, tab-separated path and value) plus nodes.txt and bindings.tsv when the live tree is available. The binding file contains selected hardware properties as hex bytes in device-tree order. Inspect all files locally. Missing fields are unavailable. Only for a known Libra 2 replace --collect with --libra2 to allow a gated NTX sector read. For light samples use e.g. `--sample /mnt/onboard/.adds/light-01 centre` after adjusting Nickel, recording off and 20/50/100 at cold, warm and approximate centre. Associate each folder with its UI percentage. Readings are driver codes. Optional --private-tree attempts a private FDT copy and refuses known sensitive property names. It is not a sanitizer. Never publish binary trees or unattended reports. Keep any necessary private material offline, remove only these output folders, the script and the temporary menu file, then restart Nickel.

## Acceptance checklist (execution order)

- [x] Active stock FDT and live tree captured.
- [x] Board identity, system PMIC, frontlight and panel controller verified with bound-driver evidence.
- [x] Candidate driver families identified in the pinned kernel; stock light channel mapping and representative brightness points measured.
- [ ] Translate regulator constraints, GPIOs, pinctrl, calibration and boot/suspend semantics to mainline; implement separate profile without weakening board gate or modifying original supported hardware behavior.
- [ ] Build and validate DTB, kernel configuration, relevant init code, device-independent tests and existing-profile regression tests.
- [ ] RAM-only boot: verify storage untouched, USB lifeline and safe return to Nickel.
- [ ] Physical acceptance: display, touch, light, controls, battery/charging, RTC, sleep/wake, shutdown, connectivity, applications and peripherals; regression acceptance of both profiles.
- [ ] Verified stock backup and recovery path with independent off-device copy, compact artifact measurements, and documented restore procedure.
- [ ] Only consider local installation or an installable release after the preceding gates and owner approval.

No compatibility release has been produced.

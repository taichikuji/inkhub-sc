# Kobo Libra 2 revision B — stock hardware reconnaissance

**Date:** 2026-12-31  
**Status:** read-only evidence collected; no firmware modification, build, or boot acceptance claimed.  
**Baseline:** InkHub 1.0.1, [source import `18e254cc`](https://github.com/taichikuji/inkhub-sc/commit/18e254cc0e0eee1b2f78d8205f35f5b18b8c3145), mainline kernel pinned to [`8c68d420`](https://github.com/akemnade/linux/tree/8c68d420f2a30cfdd6673d971e8ae325e9835fe6).

## Evidence

A Kobo Libra 2 identified previously as revision B (E70K10 family) was running its original Nickel firmware. Two temporary NickelMenu diagnostics read the active FDT, live device tree, relevant sysfs device/driver links, and narrowly filtered kernel logs. No register or firmware writes were performed.

- Stock kernel: Linux `4.1.15-00868-g58a2758be07`, build #106, ARMv7, 2025-08-07.
- Active FDT: valid FDT magic, 36,864 bytes; root model `Freescale i.MX6SLL NTX Board`; compatible `fsl,imx6sll-lpddr3-arm2`, `fsl,imx6sll`.
- Live device-tree archive: 1,382 entries. The relevant nodes match the active FDT.
- Both diagnostic runs completed; original raw captures remain private. Exact NTX board/PMIC bytes were subsequently verified in the follow-up deep sweep below.

## Confirmed hardware differences

| Function | This stock device (bound driver) | InkHub 1.0.1 DTS/config |
| --- | --- | --- |
| System PMIC / battery | Ricoh RICOH619, I²C bus 2 address `0x32`, `ricoh619-battery` | ROHM BD71828 at `0x4b` |
| Frontlight | TI LM3630A, I²C bus 0 address `0x36`, `lm3630a_bl` | Two Awinic AW99703 devices (one per bus) |
| E-Ink panel PMIC | Silergy SY7636 at I²C bus 1 address `0x62`, `sy7636` | Fitipower JD9930 / FP9931 at `0x18` |

This is a hardware variant, not a cosmetic board-name mismatch. InkHub's existing mainline DTS describes a BD71828/AW99703/JD9930 unit; its gate intentionally expects `bPCB=101` and `bPMIC=6`. Do not bypass this gate or use that power tree on the RICOH619 device.

### System PMIC

- Live tree: `/soc/aips-bus@02100000/i2c@021a8000/ricoh619-i2c@32`, compatible `ricoh,ricoh619`; children battery (`ricoh,ricoh619-battery`), RTC, power key, and regulators (Ricoh type 619).
- Vendor DT GPIO cells resolve to: interrupt GPIO4_19 active-low, charger GPIO4_20 active-low, battery-low GPIO3_28 active-low. These are **observations of the vendor binding**, not ready-made mainline bindings.
- Charger/fuel-gauge properties are present in the stock battery node, including `ricoh,fg-sus-curr=0x445c`, `ricoh,fg-hiber-curr=0x2ee`, and `ricoh,monitor-time=60`. Several charger fields have value `0xff`; do not interpret those as literal charge limits without checking the vendor driver.
- Sysfs: `acpwr` (Mains), `usbpwr` (USB), `mc13892_bat` (Battery), `mc13892_charger` (also Battery); all attach to the same RICOH619 battery platform driver. Sample battery status Discharging, capacity 98%, voltage 4,152,600 µV. The charger alias must not be mistaken for the actual battery.
- CPU ARM/SOC regulator references and the vendor regulator/suspend constraints are in the captured DT. Translate these only with the correct mainline binding; never inherit BD71828 rail values or its battery curve.

### Frontlight

Stock node `/soc/aips-bus@02100000/i2c@021a0000/lm3630a-i2c@36`, compatible `ti,lm3630a_bl`. Vendor `gpios` resolves to GPIO2_10, `pwron` to GPIO5_13 (active-high in the captured cells); the two signals are distinct and their sequencing must be checked against the stock driver.

| Stock sysfs node | Brightness | Actual | Maximum |
| --- | ---: | ---: | ---: |
| `lm3630a_led` | 13 | 13 | 100 |
| `lm3630a_leda` | 0 | 0 | 255 |
| `lm3630a_ledb` | 133 | 133 | 255 |
| `mxc_msp430.0` (NTX wrapper) | 0 | 13 | 100 |

Values are a single read-only snapshot, not a calibration table. Channel warmth/coolness was subsequently identified in the deep sweep below; the mainline light-power sequence remains unvalidated. The existing AW99703 frontlight lookup table and two-device naming assumptions must not be reused for LM3630A without verification.

### Panel PMIC — resolved by live driver binding

The stock DT describes **both** `ti,tps6518x` at `0x68` and `Silergy,sy7636` at `0x62`. The static EPDC supply phandles even reference the TPS6518x regulator nodes; that alone does not establish which device is physically fitted.

The second diagnostic resolved the ambiguity:

- `/sys/bus/i2c/devices/1-0062/driver` points to `sy7636`; device name `sy7636`.
- `1-0068` exists as a declared `tps6518x` device, but no driver link was returned.
- Stock boot log: `sy7636_detect success`, `sy7636 1-0062: PMIC SY7636 for eInk display`, `sy7636_probe success`, four regulators, and successful sensor probe.
- Vendor node supplies: DISPLAY_SY7636, VCOM_SY7636, V3P3_SY7636, TMST_SY7636. The capture records `gpio_pmic_pwrall=46` (GPIO2_14), `gpio_pmic_powerup=40` (GPIO2_8), pwrgood GPIO2_13 and VCOM control GPIO2_3. Vendor delay and voltage selector fields are recorded in the original FDT; do not transplant them blindly into mainline.
- The driver reported an initial VCOM of -2.500 V, then loaded the device-specific calibration from HWCONFIG: -1.470 V on this unit. **Neither value is a universal default.** Preserve the existing per-device VCOM and waveform handling. Temperature readings reached 18–19 °C.
- Stock logs also contained GPIO request failures (-16) for VCOM/powerup. Do not copy those conflicts into the new DTS just because stock continued to boot.

## Mainline path

The pinned kernel already contains the following candidate driver families (confirmed in its Kconfig): `MFD_RN5T618` (explicitly includes RC5T619), `REGULATOR_RN5T618`, `RN5T618_POWER` (requires the ADC/IIO support), `RTC_DRV_RC5T619`, `BACKLIGHT_LM3630A`, `MFD_SY7636A`, and `REGULATOR_SY7636A`. Presence is not proof of correct binding, power sequencing, or support for every vendor-specific feature of this board. The LM3630A [mainline binding](https://github.com/akemnade/linux/blob/8c68d420f2a30cfdd6673d971e8ae325e9835fe6/Documentation/devicetree/bindings/leds/backlight/lm3630a-backlight.yaml) uses `ti,lm3630a` with LED-bank child nodes, unlike the stock vendor compatible.

Implementation should retain the existing working hardware profile and add a separate device-tree variant for this revision, selected by verified hardware identity. Relevant baseline files:

- [DTS](../mainline/dts/imx6sll-kobo-libra2.dts)
- [Kernel config](../mainline/config/libra2.fragment)
- [Board gate](../mainline/phase2/wifi-test/hwcfg-gate) and [expected identity](../mainline/phase2/wifi-test.conf)
- [Launcher sysfs access](../mainline/src/libra2-launcher2/libra2-ui/src/sysfs.rs)

## Follow-up deep sweep — exact identity and stock frontlight behavior

On the same day, eleven further captures completed successfully while the owner used the standard Nickel brightness and warmth controls. Each read the HWCONFIG header and only the five relevant identity fields, sysfs device/driver bindings, regulator state, input capabilities, RTC, framebuffer, network and storage hosts, available sleep states, and selected hardware logs. These are private captures; the following is a sanitized summary.

### Verified board identity

All eleven captures agree:

| HWCONFIG field | Value | Meaning |
| --- | ---: | --- |
| bPCB | 101 | E70K10 |
| bCPU | 10 | mx6sll |
| bPCB_REV | 0 | 0x00 |
| bPCB_LVL | 1 | B |
| bPMIC | 1 | RICOH619, corroborated by the bound driver |

The stock identity is **E70K10B0x00**. The existing InkHub profile expects bPCB 101 / bPMIC 6 (BD71828). The new profile must match this distinct identity, including PMIC, and refuse unknown combinations.

### Measured frontlight transfer points

A is the warm channel (`lm3630a_leda`), B is the cool channel (`lm3630a_ledb`). The stock aggregate `lm3630a_led` reports the UI brightness on a 0–100 scale; each raw channel has a 0–255 maximum. All measured actual brightness values matched the respective brightness value. The following nine distinct conditions are backed by eleven captures (two repeats). The owner positioned the centre of the warmth slider by eye, so **Centre denotes approximately neutral**, not a verified exact 50% warmth setting:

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

These are stock driver register-level/sysfs brightness codes observed during normal UI operation, **not** optical output or a complete calibration table. The nonlinear transfer and mixed-channel behavior rule out simply multiplying brightness by 255 or applying a linear split of the two channels. For example, 50% neutral uses 168/169 rather than 97/97, and 100% neutral uses 220/221 rather than 123/123. Prefer the device's stock, revision-appropriate calibration data and verify mainline's mapping/mode; use these samples as acceptance reference points, not untested raw hardware commands. Intermediate intensities/warmth settings remain unsampled. The NTX wrapper `mxc_msp430.0` reported actual brightness matching the aggregate value but its `brightness` attribute remained 0.

### Other observed hardware and software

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

Four EPD regulator nodes were registered through the SY7636 driver. DISPLAY, VCOM and V3P3 were disabled at rest; TMST sample 20–21 (temperature readout is exposed through a vendor regulator abstraction). VCOM constraint bounds from stock sysfs: -4,325,000 to -500,000 µV. The prior boot log establishes the actual per-unit -1.470 V calibration; do not use the range endpoints as settings.

RICOH regulator snapshots across eight captures were consistent. Values below are observed stock sysfs readings in µV; a disabled rail's reported voltage does **not** mean it is energized, and a 0/0 constraint does **not** establish an allowed voltage range. Some vendor values may be cached or reflect selector-to-voltage translation. Never turn these observations directly into a mainline voltage programming table.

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

The battery reported Discharging, capacity 99, voltage 4,156,200 µV, temperature 223 in the first sweep. The two mains/USB supplies indicated offline; no charging-under-cable behavior or battery design capacity was established by this sweep.

**Conclusion:** stock reconnaissance is sufficient to begin the separate revision-B implementation. It does not replace physical acceptance of the new kernel. The remaining uncertainty is in mainline driver semantics, calibration, GPIO/power sequencing, and actual boot/suspend/charging behavior, not the identities of the three controllers.

## Acceptance checklist

- [x] Capture active stock FDT and live tree.
- [x] Confirm battery, frontlight and panel controller with bound-driver evidence.
- [x] Identify candidate driver families in the pinned kernel.
- [x] Verify NTX identity fields, stock light channel mapping, and representative brightness points.
- [ ] Map the exact stock regulator constraints, GPIOs, pinctrl, and boot/suspend semantics to the respective mainline drivers.
- [ ] Implement a distinct DTS/profile without weakening the board gate or modifying the existing supported device's behavior.
- [ ] Build and validate the DTB, kernel configuration, relevant init code, device-independent tests, and existing profile regression tests.
- [ ] First physical test must be a non-installing RAM boot: verify storage remains untouched and validate display, touch, driver binding, battery/charging readings, frontlight channels, power key, suspend/resume and shutdown. Prior RAM testing demonstrated display/touch only, not the remaining functions.
- [ ] Only consider an installable release after physical acceptance and a verified recovery path.

This document is development evidence, not an installation guide. No compatibility release has been produced.

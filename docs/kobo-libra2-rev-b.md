# Kobo Libra 2 revision B — stock hardware reconnaissance

**Date:** 2026-12-31  
**Status:** read-only evidence collected; no firmware modification, build, or boot acceptance claimed.  
**Baseline:** InkHub 1.0.1, [source import `18e254cc`](https://github.com/taichikuji/inkhub-sc/commit/18e254cc0e0eee1b2f78d8205f35f5b18b8c3145), mainline kernel pinned to [`8c68d420`](https://github.com/akemnade/linux/tree/8c68d420f2a30cfdd6673d971e8ae325e9835fe6).

## Evidence

A Kobo Libra 2 identified previously as revision B (E70K10 family) was running its original Nickel firmware. Two temporary NickelMenu diagnostics read the active FDT, live device tree, relevant sysfs device/driver links, and narrowly filtered kernel logs. No register or firmware writes were performed.

- Stock kernel: Linux `4.1.15-00868-g58a2758be07`, build #106, ARMv7, 2025-08-07.
- Active FDT: valid FDT magic, 36,864 bytes; root model `Freescale i.MX6SLL NTX Board`; compatible `fsl,imx6sll-lpddr3-arm2`, `fsl,imx6sll`.
- Live device-tree archive: 1,382 entries. The relevant nodes match the active FDT.
- Both diagnostic runs completed; original raw captures remain private. Exact NTX board/PMIC bytes must be read and validated before introducing a new board-gate profile; they were not collected by these diagnostics.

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

Values are a single read-only snapshot, not a calibration table. Channel warmth/coolness and the light-power sequence are not yet validated. The existing AW99703 frontlight lookup table and two-device naming assumptions must not be reused for LM3630A without verification.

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

## Acceptance checklist

- [x] Capture active stock FDT and live tree.
- [x] Confirm battery, frontlight and panel controller with bound-driver evidence.
- [x] Identify candidate driver families in the pinned kernel.
- [ ] Verify NTX identity fields and map the exact stock regulator constraints, GPIOs, pinctrl, and boot/suspend semantics to the respective mainline drivers.
- [ ] Implement a distinct DTS/profile without weakening the board gate or modifying the existing supported device's behavior.
- [ ] Build and validate the DTB, kernel configuration, relevant init code, device-independent tests, and existing profile regression tests.
- [ ] First physical test must be a non-installing RAM boot: verify storage remains untouched and validate display, touch, driver binding, battery/charging readings, frontlight channels, power key, suspend/resume and shutdown. Prior RAM testing demonstrated display/touch only, not the remaining functions.
- [ ] Only consider an installable release after physical acceptance and a verified recovery path.

This document is development evidence, not an installation guide. No compatibility release has been produced.

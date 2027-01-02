# Kobo Libra 2 revision B — compatibility specification

**Status:** USB RAM lifeline, verified stock backup, Elan touch and repeated E-Ink UI updates accepted on one E70K10B0x00. Page events, frontlight calibration and WPA2 association with DHCP ACK passed. Bluetooth pairing and SBC transport passed. Audible output awaits the integrated UI. An OVP event blocks live illumination. All powered light tests are suspended, including zero brightness. Physical recovery remains open. No installation.
**Evidence date:** 2027-01-01.<br>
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

The [B tree](../mainline/dts/imx6sll-kobo-libra2-b.dts) describes the devices separately. The three I²C controllers and clients, external power switches and GPIO keys are disabled. The kernel probes hardware before userspace can validate HWCONFIG. No external regulator constraints, CPU supplies or suspend states are applied in this stage. Kobo's GPL imx6sll-e70k14b00-base.dts points ARM at DCDC5 and SOC at DCDC2. With 96269a0 the owner verified the CPU phandles, reg indices, regulator-compatible strings, B00 constraints and sleep declarations for both supplies against the stock DT. The source declares 710000–1100000 and 660000–1000000 µV. With the pinned rn5t618-regulator.c base of 600000 and step of 12500 µV, the first available selectors yield the observed minima of 712500 and 662500 µV. A suspend declaration alone does not establish a safe sleep state or authorize DVFS. The original board's values do not apply.

The pinned kernel has candidate Kconfig support: `MFD_RN5T618` (includes RC5T619), `REGULATOR_RN5T618`, `RN5T618_POWER` (requires ADC/IIO support) and `RTC_DRV_RC5T619`. Translate the stock regulator constraints, GPIO/pinctrl, power key, RTC, charging and suspend semantics through the correct mainline bindings. Do not reuse the BD71828 battery curve. Driver presence is not proof of correct binding, power sequencing or battery behavior.

The RC5T619 MFD creates regulator, watchdog, power, ADC and RTC children. The power driver requests IIO vusb/vadp and may enable a stopped fuel gauge during probe. It warns of inaccurate readings after a stock shutdown that disabled the gauge. Keep the USB test brief, then check battery level back in Nickel. The launcher skips mc13892_charger and uses the Ricoh gauge without BD71828 OCV fallback. The regulator, RTC, IRQ and power-off callbacks have not run on B.

### Read-only RAM power observation

The [power DT](../mainline/dts/imx6sll-kobo-libra2-b-power.dts) enables only the I²C3 controller node and removes its client. The modular i2c-imx driver is absent at boot. The [forced command](../mainline/phase2/try-b/power-command) checks RAM, USB, all four RO flags, signed unit/HWCONFIG/DT windows, Ricoh GPIO declarations and both B00 pin tuples including input select, default group and 100 kHz before loading it once. It requires adapter 2 under 21a8000.i2c with no bound client at 0x32 and unloads the module on exit. Neither the MFD nor a power supply driver is attached.

The [reader](../mainline/phase2/try-b/ricoh-read.c) uses only combined transfers to 0x32. The first message selects a register with one byte, the second reads one or two bytes for power or seven for the calendar. It never writes register data, selects a bank, starts an ADC conversion, acknowledges an interrupt or enables the gauge. Require bank zero (0xFF) and report raw DC2/DC5 selectors (0x37/0x3A), not rail measurements. Decode 0xBD per Kobo ricoh619_battery.h and pinned rn5t618_power.c. Bits 6 and 7 indicate adapter and USB inputs. States 0/1/2/3/4/5/14 mean off, adapter ready, trickle, rapid, complete, suspended and USB ready. Stop on other states. A cable or input flag does not demonstrate battery charging.

If FG_CTRL bit 0 is clear, skip gauge values. Otherwise report SOC, voltage, signed temperature and signed average current using the pinned driver units and stable register pairs. This is a raw observation, not Nickel's filtered capacity or proof the gauge has settled. Compare BCD seconds at 0xA0 across 1.2 s, including minute wrap. No date or clock time is logged. A ticking RTC does not verify its date, alarm or wake support. A zero result means the observation and adapter cleanup completed. It does not authorize charger, DVFS, suspend or shutdown changes.

**Physical inspection accepted on [23ebcd3](https://github.com/taichikuji/inkhub-sc/commit/23ebcd3f3fb0c07abb3ac8a85ffaf9b812cf0f57).** Ricoh IRQ, charge, battery-low and I²C3 100 kHz declarations matched. DC2 selector 32 and DC5 selector 40 decode to 1,000,000 and 1,100,000 µV, the upper ends of the stock constraints. These RAM settings differ from the earlier Nickel snapshots and do not measure actual voltages. CHGSTATE=0x83 reported ADP=0, USB=1, state 3 (rapid). FG_CTRL=0x10 had enable clear, so there was no gauge sample. RTC advanced one second. Power result 0 and Nickel returned with 100% and the full indicator. These observations occurred at different times under different software. They do not validate charge current, InkHub percentage, suspend or shutdown. Keep a missing gauge unavailable rather than displaying zero, copying Nickel's value or substituting a voltage curve.

**RAM UI clock.** The UI DT enables I²C3 without any client. After the signed window and Ricoh wiring gates, the [reader](../mainline/phase2/try-b/ricoh-read.c) uses only bank and RTC reads on the verified adapter. Following Linux rtc-rc5t619.c, it checks PON, 12/24-hour mode and the century bit. Two valid calendar snapshots 1.2 seconds apart must advance by one or two seconds. Invalid data or a failed check blocks UI startup before panel initialization. Only CLOCK_REALTIME in RAM is set. No PMIC register data, alarms, gauge or charging settings are written. On [16557f6](https://github.com/taichikuji/inkhub-sc/commit/16557f681e8d7dee3606dd108fd1794b14c4ddb8) InkHub displayed 20:48, matching Fractal at 20:48 UTC to the minute (Barcelona 21:48). Shutdown of the UI finished at ten frames, busy=0 stopped=1 fault=0, all four devices read-only. Nickel returned normally. No alarm, drift or sleep validation follows from this result. The unprivileged launcher has no adapter access.

**Integrated radio power gate.** Before the first radio enable the same helper requires Ricoh bank zero before and after the read, USB input in CHGSTATE, a recognized non-fault state and a readable FG_CTRL. It follows rn5t618_power.c for charging (2 or 3), full (4), discharging (0 or 5) and ready (1 or 14). The snapshot in `kobo ui-status` reports charger state and gauge enable at activation. USB presence alone cannot establish positive battery current. The UI leaves percentage unavailable. There is no gauge start, charging policy change, regulator adjustment, suspend or PMIC shutdown.

## Frontlight

Stock node `/soc/aips-bus@02100000/i2c@021a0000/lm3630a-i2c@36`, compatible `ti,lm3630a_bl`. Vendor `gpios` resolves to GPIO2_10, `pwron` to GPIO5_13 (active-high in the captured cells); the two signals have distinct roles in the stock driver.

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

### LM3630A integration

The pinned [binding](https://github.com/akemnade/linux/blob/8c68d420f2a30cfdd6673d971e8ae325e9835fe6/Documentation/devicetree/bindings/leds/backlight/lm3630a-backlight.yaml) and driver use LED-bank children, one enable GPIO, two fixed 0x1f selectors and a low-code cutoff. The retired Try module used I²C1 (Linux bus 0) address 0x36. On cb8bd0d the owner verified HWEN and FL_POWER_ON against stock. The diagnostic guard repeated the address, GPIO and polarity checks against the signed DT slot.

The [B decoder](../mainline/src/libra2-launcher2/libra2-ui/src/libra2_b.rs) checks the board identity, NTX item chain, types 6/7, 844-byte rows, direction of the measured endpoints and a common row for the two approximate centre samples. More than one match is possible. The offline-capable [calibration helper](../mainline/phase2/try-b/light-table.rs) uses only the rehashed HWCONFIG and catalogue windows. On [64881d7](https://github.com/taichikuji/inkhub-sc/commit/64881d7c23837a217141cd302d33bca666c75a2b) the owner confirmed the real catalogue at sector 1030, 11 colour rows and exactly one match for both approximate centre samples. The stock bus and pin checks passed and the launcher opened the calibrated interface. Binding does not establish an I²C response because the chip is powered only on demand. A missing table, absent selector, out-of-range current or sample mismatch blocks startup before any light I/O. No need to remount the backup.

The calibrated UI sends brightness and warmth as a pair. It uses whole percentages and the nearest stock colour row. Selectors resolve per point, per colour, then per header. Stock 255 enables a bank at selector zero. The normal AW99703 path remains separate. The B launcher drops a repeated nonzero percentage pair after a successful write, including a drag followed by release. Changes to either percentage still pass. Explicit off always passes and resets the cached pair. Any I/O failure still closes the descriptor and prevents further attempts. Live light commands on B are retired pending electrical validation.

**Physical evidence.** The first light request on 64881d7 failed with EIO and no light. The module commanded both outputs low and latched the fault against subsequent writes. The display stopped cleanly at 19 frames. On [8315a5d](https://github.com/taichikuji/inkhub-sc/commit/8315a5d486feccd99b1412ed9fd7b0e5d2a76b2c) the same unit again passed calibration, UI and USB, with storage read-only. The first request failed at `pre-enable-status`, bus 0 address 0x36, register 0x09 expected 0 observed 0x02. No light was visible. The launcher stopped sending commands for that boot. The module reported light=0 warmth=0 hwen=0 power=0 stopped=1 fault=−5. This run reached the awake state and passed the brightness and current readbacks. It failed before the final bank-enable write.

**Manual controls in Nickel.** The owner inspected the stock library locally and traced the gesture on the E70K10B. `WhiteFrontLightChannel::setValue()` submits an integer percentage to `/dev/ntx_io`. `LM3630ChannelMixer` reads `max_color` and writes `color` on `lm3630a_led`. No proprietary code or trace files are needed in this repository.

| Operation from 0% cold | Result | Elapsed under strace (ms) |
| --- | --- | --- |
| ioctl 241, argument 24 | 0 | 68.308 |
| ioctl 241, arguments 23, 22, 21, 20 | 0 each | 5.021, 5.110, 5.125, 5.128 |
| write one ASCII byte `0` to color at 20% (warm) | 1 | 5.133 |
| ioctl 241, argument 0 | 0 | 60.567 |

The first touch selected **24%**. Probe zero-initializes frontlight_table (row 0), so a cold gesture also presupposes a colour selection before the recorded brightness change. The 20% cold register capture below belongs to a separate observation. No register pair, first nonzero bank, or selector at 24% can be inferred from that capture. These durations include scheduling and driver work. They are consistent with the additional 50 ms sleeps at power transitions and do not measure bus traffic, voltage or settling.

The GPL route is `imx_ntx_io.c:946,1208–1216` (241, scalar argument) → `ntx_bl.c:98–140` (frontlight present and FL_PWM=2) → `fl_lm3630a_percentageEx(0, percent)` → `_fl_lm3630a_percentage` → `_lm3630a_set_FL`. Nonzero percentages use the selected **raw** NTX row and column `percent - 1`. Zero bypasses indexing. The vendor has hard-coded fallbacks if all three selector sources are absent. InkHub continues to reject that case.

In `lm3630a_bl.c:1461–1486`, max_color is the last index (10 for 11 rows). A color write immediately reapplies the cached percentage, including zero. The gesture confirms row 0 is warm. The InkHub decoder normalizes rows in the opposite direction, with UI warmth 0 cold. A vendor adapter must verify raw endpoint direction before translating warmth. Two API calls can expose an intermediate colour or brightness. Never forward a normalized index directly or issue an extra percentage command for a colour-only change.

**Operating point in Nickel.** The first read of `/sys/class/backlight/lm3630a_led/regs` on this E70K10B showed steady visible light at 20% cold, Auto off, no observed flash and INT_STATUS=02. A subsequent three-read series at that setting held brightness and colour fixed. The following bytes are hexadecimal.

| Group | Common to the original capture and all three later reads |
| --- | --- |
| Device and mode | Revision 02, Control 06, Configuration 18, Boost 63, Filter 03 |
| Warm A / cool B | Brightness 00 / 95, current selectors 03 / 02 |
| Timing | On/off ramp 00, run ramp 00, PWM out low 00 and high 00 |
| Manufacturing test | FAULT 00 |

The series returned **02 at 0 s, 00 at 1 s and 00 at 3 s**. With SLEEP_STATUS clear and settings unchanged this demonstrates read-to-clear behaviour and no observed reassertion over the next three seconds. Classify this as an isolated recorded event within that window. The original capture and the start of the series both reported 02. The interval between them is undocumented. If the device stayed awake throughout, the second 02 would imply a new assertion after the earlier read. Do not combine the sessions into a continuous trace or assume every wake behaves the same.

The GPL driver (`lm3630a_bl.c`, lines 1644–1658) reads brightness first, then control and settings, then 0x09 and 0x0B in separate regmap transactions. It prints them in a different order. The attribute omits INT_EN (0x0A). No read dates the original event relative to wake. Current selectors do not measure sink current.

Both banks were enabled despite A=0. The [reference check](../tools/libra2-b-light.rs) compares both brightness codes **and both selectors** against NTX at 20% cold. Integrated RAM startup now uses the exact hash-checked HWCONFIG and catalogue windows, with no additional backup access or light I/O. Only a summary leaves the device. A mismatch or invalid table blocks light qualification independently of the launcher. Even a match cannot authorize power. The private selectors have yet to be verified this way. The observed pair is never a fallback for other points, colours or units.

**Wake diagnosis and stop policy.** [TI SNVS974B](https://www.ti.com/lit/ds/symlink/lm3630a.pdf), §7.3.3.1 and table 13, identifies bit 1 as an OVP event. The converter can stop switching and resume after discharge. An awake read clears the flags. A sleeping read does not. Table 15 defines OVP_FAULT in 0x0B for manufacturing test. FAULT=0 gives no live voltage clearance.

* A failed transfer has no valid sample. Preserve the bus error. A successful read of 0x02 is a recorded event. InkHub generated EIO because its policy required zero. This explains the software refusal, while the electrical trigger remains unknown.
* A first flag with unknown history is unclassified until there is independent evidence of what followed. On 6b87247 a zero immediately before wake bounds a **new event** to that transition. It cannot be an old flag surviving from before the zero. Its duration is unknown. A flag returning after a known awake clear in a continuous session is recurrent or persistent. It does not by itself prove continuously high voltage.
* The [retired host model](../tests/libra2-b/lm3630-b.h) records the first sample and cuts immediately on any nonzero byte. Its two possible post-read states explain why a first sample alone cannot justify waiting under power. The independent stock series supplies evidence for the loaded state only.

**Why software timing cannot clear the alarm.** TI §§6.1, 6.5 and 7.3.3.1 give 39/41/44 V minimum/typical/maximum trip levels for the nominal 40 V option, 1 V typical hysteresis and 45 V absolute maximum on SW, OVP and both LED pins. The 1 V difference between maximum trip and the stress rating is not a guaranteed overshoot margin. The converter can stop and restart in hardware before an awake I²C read. Neither the status bit nor the 1 s and 3 s Nickel samples record peaks or count switching interruptions. Even a clean re-read cannot bound stress at the pins. Keep both paths blocked, including test modes and retries.

**Sequence comparison.** The B00 DTS and signed stock DT agree on active-high GPIO5_13 (FL_POWER_ON) and GPIO2_10 (HWEN). On a direct cold request Kobo commands power before HWEN and waits 50 ms plus the chip initialization delay. TI Figure 79 specifies 1 ms after HWEN. Both paths use CONFIG=0x18 with feedback enabled and PWM off. Both program BOOST=0x63 while asleep, replacing reset 0x38. TI tables 5–6 decode this as the stock 40 V protection selection with the 600 mA boost switch limit. These are protection settings, not measured voltage or LED currents. Do not increase the threshold or disable feedback.

| Phase | Kobo GPL direct path | 8315a5d light | 6b87247 dark |
| --- | --- | --- | --- |
| Initial state | Probe drives POWER then HWEN high, sets fl_en_status and calls chip_init. A zero UI percentage alone does not establish a cold rail. | Request HWEN then POWER as low outputs | Same low initial requests |
| Cold demand | Nonzero current argument with fl_en_status clear drives POWER then HWEN, waits 50 ms, calls chip_init | Both high in that order, read back GPIOs, wait 50 ms and verify reset | Same, also check INT_EN |
| Initialization | Wait 1–2 ms, set filter, mask PWM bits, set ramps and boost, zero both selectors, arm A then B in sleep, wait 1–2 ms, issue both zero brightness writes | Verify settings, leave reset selectors until programming the pair, banks disabled | Zero selectors, arm A then B, verify zero brightness without writing it |
| Wake | Clear only SLEEP_CMD by masked update, retain both banks, wait 1–2 ms | Write CTRL=00 and poll sleep status, banks disabled | Write CTRL=06, wait 1–2 ms, sample CTRL and INT_STATUS without a nonzero request |
| Apply | A brightness, masked I_A update, B brightness, I_B write, final bank mask update | Read I_A before A, write and verify each pair byte, abort on 02 before CTRL=06 | Abort on 02 before any load |
| Already on | Skip power cycle and chip_init, still clear sleep by masked update and wait 1–2 ms, then apply the pair | A changed pair would disable both banks again | No such path |
| Off | With both current arguments zero and flag set, lower HWEN then POWER, clear flag and wait 50 ms. Code falls through into register access. | Lower HWEN then POWER and verify both low without further bus traffic | Same cut and terminal latch |

**Three timing mechanisms.** The separate 1500 ms `turnOn()` recovery animation found in Nickel was not observed in the manual trace. The chip uses a 4 ms start for a zero-to-nonzero transition and approximately 0.5 ms for a nonzero-to-nonzero change at run code 0 (TI §§7.4.1.1–2, tables 11–12). Each bank can undergo a different transition on a colour change. HWEN low cuts immediately. Separately, the GPL driver records a ramp deadline of one jiffy at code 0 (10 ms nominal in the 100 Hz reference config). The suspend callbacks check that deadline. The direct setter does not wait a jiffy for each step. None of these values is an OVP grace period.

The previous clear status sample before wake and the failed check bracket an interval with feedback enabled, both banks disabled and a nonzero brightness request. Loss of effective load or feedback in this interval is plausible. The evidence cannot distinguish it from a transient on wake, a hardware issue or another cause. It does not establish an open LED string. Do not repeat that sequence.

**Zero-brightness result and stop condition.** On [6b87247](https://github.com/taichikuji/inkhub-sc/commit/6b872479b997f944ea7259c156cbdff8840dba8c) the same reader passed calibration (11 rows, one approximate centre match). With both banks armed in sleep and both brightness registers verified at reset zero, the first awake sample failed. The module requested HWEN and power off.

```text
attempted=1 fault=-5 hwen=0 power=0 samples=4
last CTRL=0x06
last INT_STATUS=0x02
stage=awake-status op=mismatch reg=9 expected=0 observed=2
```

The [retired sequence](../tests/libra2-b/lm3630-b.h) sampled clear status at reset, after setup and after arming. Sample four followed the wake write. The event is bounded by the last sleeping sample and the first awake sample. The module aborted before any post-wake brightness readback. A nonzero request and waking with both banks disabled are therefore **not necessary** for this observation. Neither the earlier ordering hypothesis nor a persistent overvoltage, open string, faulty converter or specific transient has been established. A brightness code of zero does not isolate the boost circuit.

Selector zero is not zero current (TI §7.3.1.11). Kobo's delayed interrupt worker reads 0x09 only on its IRQ path, configured only for a nonzero client IRQ. The B00 light node specifies none. The vendor register dump also reads 0x09 and can consume an event. Stock operation without a logged warning cannot certify a clear first awake sample. There is no evidence that adding zero writes, changing timing or clearing a flag would make a retry safe.

**Stock handoff and cold starts.** Iván observed working light in Nickel, kernel `4.1.15-00868-g58a2758be07`. Mimitchi ran the [eef387d parser](../tools/libra2-b-nickel.py) on the existing 232-line Nickel excerpt. Direct requests accounted for three ON and five OFF markers. Bank callbacks accounted for zero ON and five OFF markers. All three direct starts requested nonzero A first, none were B-only or matched the 20% cold code pair. One bank sample was in the 1–3 range. The aggregate does not identify which bank or establish sink current. No I²C errors were logged. CONFIG_FTRACE is disabled on this unit. These observations constrain the software path but do not expose the boost voltage or a first-awake status sample.

The [Kobo GPL archives](https://github.com/kobolabs/Kobo-Reader/tree/master/hw/imx6sll-libra2) are source references. They do not prove an exact binary match to the running builds. In bootloader.tar.bz2, board/freescale/mx6sll_ntx/mx6sll_ntx.c:753 drives GPIO2_10 high in board_init before Linux. This does not establish the level of GPIO5_13 or the final state at fastboot handoff. On a72ffcc the signed window returned `touch=3 alternate_reset=1 ISD_light=0 active_high=1 FL_PWM=2`. In board/freescale/common/ntx_hw.c:2331 this selects GPIO4_18 for capacitive reset, excluding the GPIO5_13 alias on that path. In ntx_comm.c:1893 bit 0 is clear, so the ISD call to frontLightCtrl is skipped. Bit 2 would select active high in ntx_cmd.c:852 but cannot trigger that call. In lm3630a_bl.c:1943–1992 the GPL defaults disable PWM. FL_PWM=2 bypasses the 5/6/7 dual-chip branch and PCB 101 bypasses the 40/50 ramp override, leaving both initial ramp registers zero. These defaults agree with the retired diagnostic. On 23ebcd3 the signed stock I²C1 speed, SCL/SDA pin tuples and both enable pads matched B00 (DT only). None of these flags measures the rail at handoff.

**Counting stock starts.** The bank A callback (lines 329–373) can log OFF on suspend with no active brightness. On PCB 101 with giSuspendingState set, the non-hibernation branch can reassert POWER and HWEN, wait 50 ms and call chip_init **without logging ON**, before checking for unchanged brightness. The corresponding bank B condition at line 544 omits PCB 101. This can explain asymmetric counts in principle. Do not infer the number of electrical starts or time spent off from pairs of log markers. A logged direct ON means the driver's software flag was clear.

**Offline timing comparison (Mimitchi).** The GPL kernel archive SHA-256 is `6f8c5693a47b11ff9bcf96401a576a410dd6b13bd7df7e3700e9feaee4363b38`. Mimitchi compiled the vendor functions (lines 162–209 and 1113–1212) with simulated GPIO and regmap. The [host fixture](../tests/libra2-b/light.c) accounts for minimum bus time from the end of the wake write at B00's 100 kHz. A read costs 36 clocks, a write 27, and both paths request a 1–2 ms wait. With the minimum wait, dark completes CTRL and status reads at +1.72 ms and aborts on injected OVP. Stock writes brightness A at +1.27 ms. For the synthetic A=0, B=149 case, B follows an I_A read and optional write at +2.17 ms with the write, or +1.90 ms without it (drivers/base/regmap/regmap.c:2342 skips unchanged values). With nonzero A, the first nonzero code can precede the dark sample. These are bus-time bounds, not measured current onset or deadlines. The mock injects by read number and cannot model converter dynamics. The Nickel dump confirms a flag during lit operation but cannot establish whether wake set it. Neither order establishes a safe interval to defer a fault check.

For those three direct starts the relevant synthetic first-code bound is +1.27 ms, 0.45 ms before the synthetic dark status sample. The B-only bound describes none of them. Actual waits and transfer delays can reverse that ordering. The strongest sequence difference is the interval from waking with feedback enabled to effective sink load. Neither trace measures it. A subminimum code cannot explain the dark event by itself because that run never issued one.

With CTRL=0x06 both banks are enabled. TI §7.3.3.1 describes regulation to at least 300 mV at the active sink inputs. A register enable alone does not establish feedback current during the zero-code interval. A wake transient before the first active sink is plausible. Neither an open string nor a safe way to shorten this interval follows from these data. Disabling feedback would remove protection for that sink. Leave I²C1 disabled in the combined tree and retain the calibrated mapping offline.

**Offline implementation, still electrically gated.** The [transaction code](../mainline/phase2/try-b/light/sequence.h) has no driver registration. The [host test](../tests/libra2-b/sequence.c) exercises both startup paths, updates, shutdown, injected GPIO and bus errors and every nonzero status byte at each sample. Run `cc -Wall -Wextra -Werror tests/libra2-b/sequence.c -o /tmp/sequence && /tmp/sequence`. The normalized table indexes warmth first and percent 1–100 second. The private `--windows` check requires raw row zero at maximum warmth and the measured cold pair with both selectors. Synthetic rows do not certify another unit. Codes 1–3 remain blocked. Continuous monitoring, bounded transfer deadlines and electrical qualification remain prerequisites for binding.

1. Keep the 20% cold point as a steady-state reference. To reproduce this gesture, qualify the actual 24% cold point from the signed table first. Do not copy the 20% pair into that transition. Require the device identity, per-unit calibration, GPIO direction and levels, revision, reset state and verified stock protection settings. Reject a pre-existing alarm. Record INT_EN. The dark test measured zero at reset. Kobo writes 0x87 only on the IRQ path. TI §7.3.3 and tables 13–14 differ on masking of status versus INTN. Never change the mask to hide an event.
2. Follow the cold branch above, including both banks armed in sleep and the 1–2 ms wait after wake. Use one serialized operation with checked transfers in vendor order (A brightness, masked A selector, B brightness, B selector, bank mask). No user-space pauses or extra reads between these writes. Tables 7–8 exclude preloading nonzero brightness in sleep. No change to boost voltage, current limit, feedback or thermal protection.
3. Check status immediately after the transaction, before further writes. For the separate **20% cold** timing model at the synthetic 100 kHz minimum, B is written around +2.17 ms and I_B around +2.44 ms. A final CTRL read with unchanged mask and one status read finish around +3.16 ms, during a possible ramp through roughly +6.17 ms. These are illustrative bounds, never a blanking interval. Only on a clean first check verify readbacks and recheck after the ramp, then monitor during operation. A loaded register image alone cannot establish electrical settling.
4. Transport, GPIO, readback or deadline failures, OCP, TSD, mixed or unknown flags and any recurrence require immediate HWEN low, POWER low, low-level checks and a latched stop without retries. For now an isolated **new** OVP also requires that cut. Allow a distinct startup disposition only if the specific event and a bounded response time have been qualified independently. Never poll until clear, use a one-second grace period, or rewrite a selector after an alarm.

**Release criterion for the first powered path.** Determine whether the first awake 02 on a vendor-equivalent cold start occurs before effective sink load and whether the converter returns to regulation within a documented safe bound. The decisive evidence is a synchronized stock cold-start trace of OVP-pin voltage and LED sink current relative to HWEN, wake, B brightness and I_B, with the actual interrupt settings and event timing, or equivalent manufacturer qualification for this circuit. It must bound the peak, duration and any retriggering through ramp completion. A stable three-second series cannot bound a millisecond excursion or provide a safe software response deadline. If equivalent stock wake produces no flag, keep the zero-only check and qualify that exact sequence. If it produces an isolated flag, any future exception must be limited to that characterized transition and verified settings, with an immediate hardware-safe follow-up deadline and no intervening writes. A second assertion ends the cycle. Never extend such an exception to steady operation, a different colour row or an unmeasured starting condition. Until qualification no live path, including the previous light and dark images, is authorized.

**GPL 4.1.15 fallback on `libra2-rev-b-vendor` (build only).** The [original GPL replay](../tests/libra2-b/vendor-light.sh) demonstrated silent failure of a B write through both APIs and six register calls after each OFF, including a repeated zero. These were simulated driver calls. The [B-only changes](../mainline/phase2/vendor-b/prepare.py) return the first error through the NTX mixer, percentage dispatcher, ioctl 241 and colour store. The [serialized control](../mainline/phase2/vendor-b/guard.h) applies point, row and catalogue selectors in that order. It drops the uncalibrated 4/7 fallback. Raw colour zero selects warm. A zero percent request returns immediately after cutting power. Repeated zero requests make no bus calls. A failed colour change leaves the last accepted row intact and a latched fault clears displayed brightness. The raw setter and LM probe are disabled. Keep the general-purpose ntx_io device out of app access.

The ARM replay uses the original GPL table declarations and the patched functions with mock GPIO and regmap. All 10,201 synthetic UI combinations agree with the mainline Rust decoder, including OFF, explicit 255 selectors and reversed colour direction. The test injects transfer failures through the ioctl and colour change paths. These results validate code and ABI only. The owner's full calibration remains private. The startup OVP criterion above applies to both kernels.

**Passive handoff observation.** The [diagnostic patch](../mainline/phase2/try-b/handoff/observe.patch) is applied only to a separate rescue kernel. At ordinary Linux pinctrl probe it reads the i.MX6SLL IOMUXC mux and pad configuration of EPDC_PWR_CTRL3 (HWEN) and SD1_DATA2 (POWER). At ordinary gpio-mxc probe, with the bank clock already running, it reports the cached direction, output latch and digital sample for GPIO2_10 and GPIO5_13 only. It adds no pin request, clock transition or writes. The two probe sites are not simultaneous. Mux mode 5 selects GPIO. Interpret a latch as a commanded level only with GPIO mux and output direction. A sample is not a rail measurement, and these snapshots cannot show a prior pulse, Nickel's startup path or the converter voltage. GPIO3_29 in U-Boot's adjacent E80K02 comment is not the B00 supply pin.

On b3de817 in Fractal, RAM USB configured with all four devices read-only. The passive command exited 0 and USB disappeared after the reboot request. No powered command ran.

| GPIO | mux | pad | direction | DR | PSR |
| --- | --- | --- | --- | --- | --- |
| HWEN GPIO2_10 | 5 | 0x1b0b1 | output | 1 | 0 |
| POWER GPIO5_13 | 5 | 0x80100b0 | input | 1 | 1 |

HWEN's high command agrees with U-Boot. Both mux values lack forced input (SION bit 4, pinned pinctrl-imx.h and fsl,imx-pinctrl.txt). Input visibility depends on the selected function. PSR=0 alone cannot establish HWEN low, contention or a short. POWER sampled high as an input with an undriven latch. Its source and the actual supply state remain unknown. The GPL I²C1 default pin group specifies 0x10059 for both pads before client probe. The earlier snapshots cannot establish a mismatch during operation.

In the pinned kernel, drivers/gpio/gpio-mxc.c:481 selects GPIO_GENERIC_READ_OUTPUT_REG_SET. In gpio-mmio.c, gpio_mmio_get_set reads DR for outputs and PSR for inputs. The retired module's gpiod_get_value_cansleep checks therefore verified output latches only. They cannot establish either pin voltage during wake or discharge on shutdown.

The [ARM audit](../mainline/phase2/try-b/handoff/audit.rs) passed all 10,201 slider pairs including off, 11 rows and one approximate centre match. Across 1,100 non-off points, A was first nonzero 1,000 times and B alone 100 times. All 2,200 bank selectors differed from 31 and none decoded to zero, so both selectors are in 1–30 throughout this catalogue. At 20% cold, the observed I_A=3 is consistent with the predicted I_A change from initialization at zero and the +2.17 ms synthetic bound for B. Kobo writes B before I_B, so a final I_B=2 cannot establish the selector at the first nonzero brightness transfer. Twelve bank samples had codes 1–3 below TI's stated minimum. Preserve these entries for analysis without clamping, discarding or authorizing them for hardware.

**No further powered light tests.** Both light modes, their DTs and the loadable module are retired. Never boot an earlier light or dark package. Keep the mainline B light node, supply and I²C1 disabled. Use only offline analysis and passive SoC evidence. Do not query the LM3630A or toggle GPIOs. Any physical inspection would require qualified service with all power isolated and stored energy discharged. No such work is requested. Offline evidence cannot measure the voltage waveform.

### Page buttons

Kobo's imx6sll-e70k14b00-base.dts defines active-low PageUp on GPIO4_2 (F23) and PageDown on GPIO4_0 (F24). The key nodes take precedence over the reversed pin comments. Only those two inputs are enabled in the UI DT. Power and lid remain excluded. InkHub uses its existing orientation and page event handling. The UI grants read access to gpio-keys independently of the retired lamp device. The owner confirmed two short presses of each button on 64881d7, logged as page up and page down. Reader navigation still requires a separate app test.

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

[Issue #1](https://github.com/juicecultus/inkhub-releases/issues/1) reports successful power-good, fault-free shutdown, a clean full GC16 refresh and later UI updates in an earlier modified image. The final patch and DTS are unavailable. The active I²C2 default group uses EPDC_PWR_STAT as GPIO2_13 with pad 0x17059. Sleep uses 0x13059. The inspector follows pinctrl-0 references and rejects a sleep-only match as evidence for active use. The owner confirmed this active pad and the B00 delay byte on 96269a0.

On cb8bd0d the owner verified the waveform header and per-unit VCOM window, the four SY pins and all ten B00 fields. Selector bit 8 was clear. The two decoders agreed only for that input. The [LKML VCOM proposal](https://lists.openwall.net/linux-kernel/2026/10/26/49) and Kobo's sy7636.h agree on bit 7 of register 0x02. Bits 0–4 are VDDH_EXT. The pinned getter instead takes bit 0. Applying the proposal alone would leave regulator_get_linear_step() returning zero because the pin reads desc->uV_step directly, while the proposal describes ranges. InkHub patch 0019 would reject that regulator. The pinned probe also writes a zero delay byte instead of the four observed 2 ms codes (0xaa).

The [RAM display module](../mainline/phase2/try-b/panel/libra_panel.c) uses the [B00 sequence](../mainline/phase2/try-b/panel/cycle.h) and [SY7636 core](../mainline/phase2/try-b/panel/sy7636-b.c). The [panel DT](../mainline/dts/imx6sll-kobo-libra2-b-panel.dts) gives it exclusive ownership of the EPDC pins and the four SY signals. The generic SY client and fixed regulator remain disabled. The module claims only I²C2 address 0x62, after the signed fingerprints and a second B00 check against the live stock slot. Its code is absent from the touch-only image. No driver autoload, generic DRM client, battery, light or storage writer is involved.

Kobo GPL sy7636-core.c waits 2 ms after PWRALL, then asserts EN. This test waits the full 20 ms wake interval, exceeding the 4 ms stock minimum before setup. It repeats initialization at every wake, using the signed big-endian HWCONFIG field in 10 mV units, with no default. Configuration follows sy7636_regs_init and verifies each register. Stock V3P3 is a software flag. The module controls the physical input separately. It checks PG at both the GPIO and register 7, rejects fault bits and waits at most 20 polls of 10 ms plus I²C time. It reads temperature from register 8 with the rails on and requires 15–30 °C and a waveform bracket. This narrow range is a trial guard. VCOM_EN follows PG only for the refresh ([PG proposal](https://lists.openwall.net/linux-kernel/2026/10/26/50)). Day-mode shutdown lowers VCOM_EN, clears VPDD length, switches off rails, checks PG low, drops EN and then PWRALL. No automatic power retry.

The driver reuses the hash-checked register setup from the patched epdc_hw.c with bounded reset waits, caller-owned clocks and masked interrupts. It checks EPDC major 3 and 120 MHz, uses the ED070KH3 native timing and external 16-bit working buffer, and polls raw LUT completion for INIT and full GC16 separately. Each has a four-second deadline and checks PG, faults, VCOM enable, underrun, collision and bus error. Failure returns through power-down. The waveform comes from the signed stock window in RAM. The driver accepts the observed 14 temperature entries, and sends no scan until the live index is selected. On [c70ab0e](https://github.com/taichikuji/inkhub-sc/commit/c70ab0e5a3f76c116e679ff284856783b595bc84) Iván confirmed power-only at 19 °C and INIT plus full GC16 at 20 °C, both in range 6 with cycle result 0. Calibration readback, both LUTs and PG high/low passed. Power was off after each command. With buttons on the right the gray bands were horizontal and the white inset was at bottom left. ECM/SSH remained available, all four devices stayed read-only and Nickel returned with a normal screen.

The [UI DT](../mainline/dts/imx6sll-kobo-libra2-b-ui.dts) retains the B compatible and supplies the product name InkHub expects. This DT selects the [RAM framebuffer](../mainline/phase2/try-b/panel/ui-fb.h). Native (0,0) at bottom left implies a clockwise 90° paint transform to 1680 × 1264. Elan corner samples imply logical portrait (x,y) approximately (rawY × 1263/1300, rawX × 1679/1700). Iván confirmed upright Welcome with buttons on the right and touch navigation through Skip setup → Home → Settings → Home on [a986782](https://github.com/taichikuji/inkhub-sc/commit/a986782601ae087d50715934005fed9816627fa6). The launcher was running with four completed frames and busy=0 stopped=0 fault=0. All four refresh cycles returned 0 at 24–25 °C in waveform range 8 with PG low and no faults. Stop preserved the frame count and set stopped=1 with no error, then terminated the process. All four block devices stayed read-only and reboot returned to Nickel.

The driver snapshots 8-bit paints into 16 gray levels, merges pending requests and skips identical frames. The first frame uses INIT then full GC16. Each subsequent full GC16 uses the last completed gray as CP and the requested gray as NP. Each update repeats calibration, thermal and PG checks and powers down, with at least one second off between successful cycles. A fault or explicit stop ends updates for this boot. The completed-frame count saturates at UINT_MAX without limiting the session. No partial waveforms or generic DRM path are enabled.

**Vendor display adapter.** The [offline fbdev adapter](../mainline/phase2/vendor-b/fb.c) uses the GPL kernel's own mxcfb.h. [Cobalt](https://github.com/BandarLabs/Cobalt/tree/bfc6adcafc4b9020ceb18ae9d93326161b296305) (AGPL-3.0) informed the ABI checks and bounded worker design. [FBInk](https://github.com/NiLuJe/FBInk/blob/c5235d1ba7d6b939924cca2508ec91f2e15eec03/fbink_device_id.c#L1043-L1064) (GPL-3.0) documents the Mk7 interface, portrait rotation and unreliable waits. Neither project's code or binaries are included. The adapter requires an already configured CW 1264 × 1680 surface with the observed virtual geometry. It checks pitch and channel layout, preserves padding and requests a full NTX GC16 update using SEND_UPDATE_V2 and WAIT_FOR_UPDATE_COMPLETE_V3. A timeout retires the surface. Killing a helper cannot guarantee cancellation inside the kernel. A successful wait cannot certify optical completion or power-down. Geometry, mode setup, waveform mapping and a safe completion policy must be qualified before connecting the launcher.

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

Audible playback, charging under cable, suspend/resume and the other runtime capabilities still require acceptance on the integrated build. Preserve the device-owned Bluetooth firmware using the existing recovery/backup mechanism.

### Radio and PMIC evidence

**Physical result.** On [8486346](https://github.com/taichikuji/inkhub-sc/commit/848634678bdb8bbcd38cc6c85c4dce855db721c4) Iván verified package integrity, RAM boot over USB and all four devices read-only. HWCONFIG reported `bWifi=14 bBT=8`. All seven comparisons matched on this E70K10B unit. They cover Kobo's shared control branch, USDHC3 SDIO, the common supply declaration, WiFi power/DIS/INT, Bluetooth DIS/INT, UART2 RTS/CTS and Ricoh IRQ/charge/battery-low. This confirms declarations only. Neither silicon IDs nor battery, charging, RTC or radio operation can be inferred from those matches.

Kobo's imx6sll-e70k14b00-base.dts routes four-bit SDIO through USDHC3 and Bluetooth through UART2 with RTS/CTS. The [comparator](../mainline/phase2/try-b/radio-check.c) follows the stock host markers and default pinctrl phandles, checks all 15 mux/pad tuples against B00 and the pinned imx6sll-pinfunc.h, and resolves GPIO controllers by address. UART2 is serial@2024000 in the pinned imx6sll.dtsi. Do not infer the address from the original board's comment about 021e8000.

In arch/arm/mach-imx/ntx_hwconfig.h, bWifi and bBT are bytes 20 and 21. In imx_ntx_io.c, ntx_wifi_bt_power_init and _ntx_wifi_bt_power_ctrl use bWifi 11, 12 or 14 for the shared control branch. GPIO4_29 feeds both functions. WiFi uses GPIO5_0 and GPIO4_31, Bluetooth uses GPIO5_11 and GPIO5_8. The vendor raises the common enable before the individual lines, applies a 20 ms WiFi delay and changes card detection on the first user and last release. It drops the supply only after both users release it. The fixed regulator declares 3000000 µV and gpio-open-drain despite the vendor's 3V3 label. The vendor control path uses wifipwr-gpio as a digital output. No measured voltage or programmable setpoint follows from those declarations.

**Physical radio result.** On [32c0139](https://github.com/taichikuji/inkhub-sc/commit/32c0139933f87470e656e4cf1d42f72850503d6a) both firmware checks passed, SDIO enumerated as 024c:d723, wlan0 came up and received beacons. The Bluetooth H5 firmware download returned a local version response. The subsequent bt-controller step exited without a diagnostic. The combined result was 1 with `stopped=1 power=0 wlan=0 bt=0 fault=0`. WiFi reception is accepted.

On [a72ffcc](https://github.com/taichikuji/inkhub-sc/commit/a72ffcc575359b975ffcf721c0f2d49ef5a0a329) WPA2 association completed and DHCP ACK was verified without installing routes. H5 responded and READ_INFO recovered from transient INVALID_INDEX. The complete 289-byte response reported HCI=7, manufacturer=93, supported=0x0001beff, current=0x80, BR/EDR and LE supported. Only the expected version 8 check failed. Shutdown read back power=0 wlan=0 bt=0 fault=0, storage stayed RO and Nickel returned normally.

On [51253ab](https://github.com/taichikuji/inkhub-sc/commit/51253ab0330075a890a3a6157955ab02d28bd2a9) the same unit reported RTL8723DS UART ROM 08/000d/8723, patched revision 0xeaf475b5, runtime HCI 7, manufacturer 93 and BR/EDR + LE. Controller readiness took one attempt. Xiaomi Buds were found, bonding was confirmed and the stereo SBC path accepted PCM. Cycle result 0, power/wlan/bt=0, fault=0 and Nickel returned normally. The owner was not wearing the earbuds. Accept pairing and transport only. Check audibility in the integrated InkHub UI, without repeating the standalone radio trial.

**READ_INFO interpretation.** [BlueZ management API](https://github.com/bluez/bluez/blob/5.66/doc/mgmt-api.txt#L276) and the pinned Linux include/net/bluetooth/mgmt.h, net/bluetooth/mgmt.c and mgmt_util.c agree on 6 header bytes, 3 completion bytes and 280 packed return bytes. For opcode 0x0004 on index 0 the successful packet is 289 bytes. Version, manufacturer and supported/current masks start at offsets 15, 16, 18 and 22. Check support bits 7 and 9 independently of current power state. Do not log bytes 9–14, names, arbitrary packets or surrounding buffers.

In net/bluetooth/hci_sock.c, hci_mgmt_cmd may return mgmt_cmd_status directly during HCI_SETUP. Successfully queueing INVALID_INDEX can thus yield a zero-byte write result. The old helper exited before reading that status. The transient status is now confirmed, though the original write count on 32c0139 remains unknown. The new helper consumes a queued response, retries only a matching 0x11 index status for at most eight seconds, ignores unrelated asynchronous events and reports framing, syscall errors, timeouts or the exact profile mismatch. A valid reply outside the expected profile is reported separately from transport failure and still fails acceptance.

**ROM and running firmware.** The [pinned btrtl table](https://github.com/akemnade/linux/blob/8c68d420f2a30cfdd6673d971e8ae325e9835fe6/drivers/bluetooth/btrtl.c#L175) selects RTL8723DS on UART with ROM HCI 0x08 (4.2), revision 0x000d and LMP subversion 0x8723. The USB variant shares the numeric tuple. During setup btrtl reads the ROM version, selects the epatch, downloads it and reads local version again. Its final log packs HCI revision and LMP subversion, not the HCI version byte. In net/bluetooth/hci_event.c:hci_cc_read_local_version the setup response updates hdev->hci_ver. mgmt.c:read_controller_info returns that field. Require the exact UART ROM match, successful ROM query, approved DS files and a changed nonzero revision before checking **runtime** HCI 0x07 (4.1) measured on this unit. Reject 0x08 at that stage too. Do not assign this behaviour to every Realtek firmware or infer a specific firmware build from HCI=7.

### Radio RAM trial

The [air DT](../mainline/dts/imx6sll-kobo-libra2-b-air.dts) starts with both hosts disabled. The [forced SSH command](../mainline/phase2/try-b/air/command) runs a single [cycle](../mainline/phase2/try-b/air/cycle). It reuses the RAM, RO, USB and B identity gates and the signed unit, HWCONFIG and DT windows. All seven comparisons and the exact 14/8 codes must pass. No stock partition is mounted. There is no module autoload, launcher, installer, writable USB storage or powered light path.

* WiFi requires the [pinned linux-firmware binary and license](../mainline/phase2/firmware.lock). Verify both at build time and in RAM. Accept only the pinned driver's SDIO IDs 024c:d723 or 024c:d724 on USDHC3 before binding rtw88_8723ds. Require wlan0 under that function. The active link trial uses only the single owner-provided network. Keep USB SSH independent.
* Bluetooth uses read-only debugfs (e2fsprogs, without -w) against the protected p1 block device for only /lib/firmware/rtlbt/rtl8723d_fw and rtl8723d_config. Check each size and SHA-256 against the [existing allowlist](../installer/harvest-bt-firmware.sh) before loading H5. Neither blob ships with the bundle. An unknown pair blocks Bluetooth and leaves the WiFi check available. The approved 33-byte config specifies 1,500,000 baud and flow control off. The pinned hci_h5 driver owns BT_DIS during H5 startup (115200, even parity, 100 ms low and 500 ms wake delay). btrtl identifies the controller and selects the UART settings and firmware. Require its post-download local version response and a successful [management Read Controller Information](../mainline/phase2/try-b/air/bt-info.c) under the separate ROM and runtime checks above.
* [Audio](../mainline/phase2/try-b/air/audio) leaves wlan0 down. The board still needs the shared enable, WiFi DIS line and SDIO prerequisite. A private root-only D-Bus, BlueZ and BlueALSA run in RAM. The controller stays non-discoverable. As in libra2-bt and kernel patch 0040, enable bonding during the explicit outgoing pair and check Bonded independently of the command result. Only the supplied Classic target may receive the test pulses. Require its Audio Sink UUID, SBC stereo S16_LE at 44.1 kHz and a running PCM. The audio subprocess has a 32 s limit. No peer identifiers or discovery output belong in the shared report.
* The [RAM-only driver](../mainline/phase2/try-b/air/libra_air.c) owns the shared enable independently of MMC runtime PM. It starts with all controls low and interrupt lines as inputs. It enables WiFi after the common rail, waits 20 ms, then enables only the fixed MMC1 host through a kernel OF changeset. SDIO is non-removable with no 1.8 V switch, memory-card probe or cap-power-off-card. UART2 is enabled only in the second phase. No arbitrary DT, GPIO or voltage writes are exposed. Unlike a full suspend-capable port, this cycle does not support independent power policies.
* Shutdown removes the UART client and reclaims BT_DIS low, removes SDIO while still powered, lowers WiFi DIS, selects the B00 idle pads and drops the common enable last. These host removals allow driver teardown before loss of communication. The shell cleanup, delayed kernel work at 60 seconds and reboot notifier cover different exit paths. The deadline is a software safeguard, not a hardware watchdog. Verify all digital readbacks and the return to Nickel. Physical supply behavior, radio coexistence under load and sustained connectivity remain unconfirmed.

**Integrated UI.** The [combined tree](../mainline/dts/imx6sll-kobo-libra2-b-integrated.dts) includes the UI and both inactive hosts. InkHub 1.0.1 uses its existing LIBRA2_WIFI and LIBRA2_BT [helper interface](../mainline/phase2/try-b/air/client) as UID 1000. A [root worker](../mainline/phase2/try-b/air/ui) receives bounded launcher requests on a private FIFO. On [d607f3d](https://github.com/taichikuji/inkhub-sc/commit/d607f3d89edb84590f194ef2205e344a24a08696) both RAM boots succeeded, the UI discovered WiFi networks and initialized the Bluetooth controller. The previous 32-frame and 60-second limits interrupted human interaction. Both radios powered down, the panel remained fault-free and stock stayed read-only. Ricoh reported USB present, charger full and gauge disabled. This establishes neither a charge percentage nor autonomous runtime.

Only one radio mode may be selected at once. Each ON rechecks the signed profile, rail state, firmware, host path and controller identity. Clean OFF tears down the hosts and checks all control lines before acknowledging the request and allowing another selection. The kernel deadline remains 60 seconds. While waiting for input the active worker checks USB and renews about every 12 seconds only with a live launcher, healthy panel and successful read-only Ricoh energy check. No independent heartbeat can renew a stuck operation. Timeout, terminal stop or hardware failure prevents rearming. Cable loss ends the active cycle. Repeated host enumeration under physical load still needs validation.

The [WiFi path](../mainline/phase2/try-b/air/ui-wlan) accepts a visible, printable ASCII SSID without backslashes from a WPA2-PSK-CCMP scan. The passphrase travels via stdin and the private queue. Only a temporary root-only RAM file carries a PSK during reconfiguration. The integrated [DHCP hook](../mainline/phase2/try-b/air/ui-lease) accepts private IPv4 LANs with an on-link gateway and IPv4 DNS, excluding overlap with the rescue subnet. It maintains the address, default route and resolver in RAM until disconnect. SSH stays bound to usb0. The earlier DHCP ACK test did not verify routing, renewal or Internet access. The Bluetooth page selects a discovered Classic peer and requests pairing, trust and connection. The helper submits two test pulses after the SBC checks and removes local bonding state on cleanup. The headset may remember the pairing. Keep logs private.

**Books and timeouts.** Fastboot loads the launcher. The authenticated [session client](../mainline/phase2/try-b/session.py) streams the unmodified InkHub 1.0.1 Reader, fonts and styles separately. The archive includes the local passive NTX reference checker outside the fastboot address range. The RAM image pins the combined archive digest and checks it before extraction. No executable comes from an EPUB or a progress archive. UID 1000 loads books on a 64 MiB noexec tmpfs at /mnt/onboard. The cache and launcher log have separate 48 and 4 MiB limits. The client accepts up to 48 MiB and 1024 files combined. Progress exports include private Reader metadata and annotations only from libra2-linux/reader. They exclude WiFi settings and Bluetooth keys. Keep the original books separately. No writes survive a reboot on the reader. Timers default to Never in RAM. There is no power daemon, suspend, verified wake source or PMIC shutdown in this image. The panel rails turn off between paints. Keep the device supervised and powered over USB. Multi-day stability has not been measured.

## Implementation and delivery requirements

### Hardware profiles and build

Maintain the existing supported BD71828/AW99703/JD9930 hardware configuration and add the E70K10B variant separately. Select it from verified hardware identity and refuse unknown combinations. Use vendor and mainline sources plus captured evidence to translate each binding and verify the resulting DTB and kernel config. Relevant baseline files:

- [DTS](../mainline/dts/imx6sll-kobo-libra2.dts)
- [Kernel config](../mainline/config/libra2.fragment)
- [Launcher sysfs access](../mainline/src/libra2-launcher2/libra2-ui/src/sysfs.rs)

Build on Linux with ARM hard-float GCC 14, binutils, bc, flex, bison, m4, dtc, libssl-dev, make, xz, dpkg-deb, Python 3, OpenSSH and curl. Use fresh output directories. The scripts use the pinned Git archive, its embedded commit, the project patch series except 0062 (references the suspend-only gSleep_Mode_Suspend from gpio_keys_shutdown), and SHA-256 locked Debian armhf packages. The original build retains 0062. The base USB kernel keeps the boot clock and omits suspend, mass storage, graphics and radios. Its two board DTBs are compared offline. Only B is bundled.

```sh
pin=$(awk '$1=="kernel" {print $2}' mainline/sources.lock)
curl -fL "https://codeload.github.com/akemnade/linux/tar.gz/$pin" -o linux.tar.gz
bash mainline/phase2/try-b/kernel.sh linux.tar.gz /tmp/ink-kernel
# Integrated RAM UI. Use the same tree for all modules and the kernel.
# Requires rustc 1.85+ with armv7-unknown-linux-gnueabihf and the armhf linker.
B=mainline/phase2/try-b
K=/tmp/ink-combined
cp -a /tmp/ink-kernel "$K"
(cd "$K" && scripts/config -e RD_XZ)
bash "$B/touch-kernel.sh" "$K"
bash "$B/radio-build.sh" "$K"
bash "$B/panel/configure.sh" "$K"
mkdir -p /tmp/ink-debs
bash "$B/bundle.sh" "$K" /tmp/libra2-b-integrated /tmp/ink-debs "$K" integrated
LONG_SESSION=1 python3 -B tests/libra2-b/integrated.py /tmp/libra2-b-integrated
python3 -B tests/libra2-b/reader.py /tmp/libra2-b-integrated
# Separate passive light build. Requires rustc with armv7-unknown-linux-gnueabihf.
cp -a /tmp/ink-kernel /tmp/ink-handoff
bash mainline/phase2/try-b/handoff/build.sh /tmp/ink-handoff
mkdir -p /tmp/ink-debs
bash mainline/phase2/try-b/bundle.sh /tmp/ink-handoff /tmp/libra2-b-handoff /tmp/ink-debs "" handoff
python3 -B tests/libra2-b/panel.py /tmp/libra2-b-handoff ROOT
# Other modes for regression only
cp -a /tmp/ink-kernel /tmp/ink-touch
bash mainline/phase2/try-b/touch-kernel.sh /tmp/ink-touch
bash mainline/phase2/try-b/bundle.sh /tmp/ink-touch /tmp/libra2-b-power /tmp/ink-debs "" power
python3 -B tests/libra2-b/panel.py /tmp/libra2-b-power ROOT
cc -Wall -Werror tests/libra2-b/rtc.c -o /tmp/rtc-test && /tmp/rtc-test
cc -Wall -Werror tests/libra2-b/ricoh.c -o /tmp/ricoh-test
/tmp/ricoh-test 10
for i in 0 1 2 3 4 5 6; do
    rc=0
    /tmp/ricoh-test "$i" || rc=$?
    case "$i:$rc" in 0:0|3:0|[12456]:1) ;; *) exit 1 ;; esac
done
# Separate builds only for panel or radio regression
bash mainline/phase2/try-b/panel/configure.sh /tmp/ink-touch
cp -a /tmp/ink-kernel /tmp/ink-radio-build
bash mainline/phase2/try-b/radio-build.sh /tmp/ink-radio-build
bash mainline/phase2/try-b/bundle.sh /tmp/ink-radio-build /tmp/libra2-b-air /tmp/ink-debs "" air
# ROOT is the armhf sysroot for qemu-arm. Include mke2fs on PATH.
python3 -B tests/libra2-b/panel.py /tmp/libra2-b-air ROOT
python3 -B tests/libra2-b/air-power.py
cc -Wall -Werror tests/libra2-b/bt-info.c -o /tmp/bt-info-test && /tmp/bt-info-test
cc -Wall -Wextra -Werror -I/tmp/ink-touch/drivers/gpu/drm/mxc-epdc tests/libra2-b/refresh.c -o /tmp/refresh-test && /tmp/refresh-test
cc -Wall -Wextra -Werror tests/libra2-b/panel.c -o /tmp/panel-test && /tmp/panel-test
rustc --edition 2021 --test mainline/src/libra2-launcher2/libra2-launcher/src/libra_b_light.rs -o /tmp/latch-test && /tmp/latch-test
# Optional differential replay using only the public Kobo GPL kernel archive.
sh tests/libra2-b/vendor-light.sh /path/to/imx6sll-libra2/kernel.tar.bz2
cc -Wall -Wextra -Werror tests/libra2-b/light.c -o /tmp/light-test && /tmp/light-test
rustc --edition 2021 tools/libra2-b-light.rs -o /tmp/light-check
python3 -B tests/libra2-b/light.py /tmp/light-check
python3 tests/libra2-b/boot.py
python3 tests/libra2-b/probe.py
```

The integrated initramfs uses a single ARM-filtered XZ stream with CRC32 followed by the owner-specific gzip member. This keeps the original fastboot addresses and image ceiling. The helper fixtures need BusyBox ash on the host. The air bundle uses a separate B kernel, [additional locked armhf tools](../mainline/phase2/try-b/air.lock), [audio packages](../mainline/phase2/try-b/audio.lock) and Debian common licenses. Skip the optional touch and panel builds for this trial. Signed fixtures, a disposable ext4 image and simulated controller responses check packaging, firmware handling and error paths. The light fixture runs on the build host only.

For the separate UI clock bundle use `bash mainline/phase2/try-b/bundle.sh /tmp/ink-kernel /tmp/libra2-b-ui /tmp/ink-debs /tmp/ink-touch ui`. This requires gh, e2fsprogs and access to upstream assets. [launcher.sh](../mainline/phase2/try-b/launcher.sh) verifies pinned InkHub 1.0.1 assets and extracts the upstream launcher and metadata with read-only debugfs. The upstream partition image stays on the build host. The UI-only package also supports the touch and synthetic stock test suites. The air package accepts only air mode.

To test the prepared UI filesystem in QEMU use the extracted Debian armmp kernel tree ARMROOT and matching configured headers HEADERS. The test substitutes a guest init, synthetic Elan and a frame counter for the hardware callback, simulated keys and a percentage sink for the light. It exercises the packaged launcher and Reader, RAM framebuffer, touch navigation, page turns past 32 frames, progress export and stop command. A dummy interface checks route setup and cleanup without contacting a network. Guest init bypasses the physical RTC and adapter gates. The VM cannot verify the Kobo bootloader, clock convention, physical orientation, PG or optical quality.

```sh
T=$(mktemp -d)
cp mainline/phase2/try-b/panel/ui-fb.h tests/libra2-b/ui-test.c "$T/"
echo 'obj-m := ui-test.o' > "$T/Kbuild"
make ARCH=arm CROSS_COMPILE=arm-linux-gnueabihf- -C "$HEADERS" M="$T" modules
python3 -B tests/libra2-b/panel.py /tmp/libra2-b-integrated ROOT "$ARMROOT" "$T/ui-test.ko"
# Rebuilt launcher and virtual lamp in the VM only. No physical light image.
bash mainline/phase2/try-b/build-light.sh
PYTHONPATH=tools python3 -B tests/libra2-b/ui.py /tmp/libra2-b-ui "$ARMROOT" "$T/ui-test.ko" \
  mainline/src/libra2-launcher2/target/armv7-unknown-linux-gnueabihf/release/libra2-launcher2
```

The optional integration test runs with QEMU 10 and host dropbearconvert. Pass `python3 tests/libra2-b/qemu.py ROOT BUNDLE` an extracted Debian trixie armhf root with linux-image-6.12.117+deb13-armmp, iproute2, dropbear-bin and dependencies. A separate test init runs the gate fixtures, S05, dummy_hcd, cdc_ether and a client in another network namespace. It retrieves logs twice across UDC unbind/rebind. This exercises the packaged ARM userspace with a different kernel, simulated host controller and synthetic identity. It cannot verify the production init, MMC path, ci_hdrc or Kobo bootloader.
 Report measurements, unsupported functionality and physical-test requirements honestly. QEMU/host checks complement but do not replace device testing.

### Vendor build and RAM staging (offline only)

The [build script](../mainline/phase2/vendor-b/build.sh) checks the GPL archive hash before extraction into a new directory. Use ARM hard-float GCC 14 with static libc, native C and Rust compilers, QEMU user mode, BusyBox, Python 3 and the kernel build dependencies above. The source remains in the external build directory. No Nickel binaries or mainline kernel modules are copied.

```sh
v=mainline/phase2/vendor-b
bash "$v/build.sh" /path/to/kernel.tar.bz2 /path/to/new-build
python3 -B "$v/test-stage.py" /path/to/verified/libra2-b-session-ntx
```

**Do not boot these components.** The [private DT builder](../mainline/phase2/vendor-b/handoff.py) accepts only the pinned B00 DTB. It verifies the owner signature on the host and requires exact SHA-256 matches for the 1024-byte HWCONFIG and 131072-byte catalogue windows before adding a bounded /chosen/inkhub,ntx-v1 property. The [early kernel consumer](../mainline/phase2/vendor-b/early.h) rehashes the bytes before platform population. It checks revision, FL_PWM, catalogue structure, row count, endpoints and selector ranges before populating private copies of the NTX structures. The generic bootarg pointer parser is skipped. The signature trust boundary is the host. A digest travelling alongside data detects damage but cannot authenticate a substituted DT.

The synthetic DT round trip and ARM parser tests exercise transfer format and rejection paths. A signed profile contains hashes only. It cannot reconstruct private windows or prove that the receiving physical Kobo matches them. The generic B00 compatible string covers an SoC family. The dedicated kernel therefore stops before platform registration even with a valid capsule. It needs a separately trusted live identity source or an audited early read-only storage path before enabling board clients. No raw owner data or vendor boot image is distributed. MMC disks start RO. The queue rejects non-read and special requests even with REQ_DONTPREP. Raw MMC commands, force_ro and boot lock stores are blocked. USB mass storage is excluded.

The [staging builder](../mainline/phase2/vendor-b/stage.py) pins three inputs from the NTX session and reuses the owner signature verifier. Gzip fits the 25,165,824-byte staging gap with the kernel and DT. ConfigFS and ECM are built in. The synthetic profile produced about 2.6 MB of early userspace. A separate 34,697,327-byte archive carries Launcher and Reader. Before starting the gadget, the forced-command script checks RAM boot, HWCONFIG, all four RO flags and all five signed windows. The vendor-stage action in session.py sends the archive via SSH only after the USB and RO report passes. The receiver rechecks the gates, limits stdin to 48 MiB plus one sentinel byte with a 120-second deadline, checks the embedded digest and extracts once under tmpfs. It never launches the payload. The host fixture exercises the receiver with mocked gates and a sparse disk, including rejection of RW, wrong identity, a truncated payload and an altered profile. USB transport, Linux 4.1 runtime compatibility, application integration and return to Nickel remain unverified on this branch.

### Local, reversible test path (Try)

Provide a documented local **Try** path for macOS/Linux using the existing fastboot-based live payload: the correct kernel, DTB and initramfs boot into RAM. Distinguish it from **Install** and from any diagnostic kernel that boots an already-installed InkHub root. The latter is not a safe stock-device test.

- Do not write, repartition, mount stock partitions read-write, replace boot components, or offer writable mass storage backed by the card. Use tmpfs for temporary state; if books or stock firmware data are needed, access read-only where appropriate and avoid exposing private content.
- Keep the RAM-boot and hardware identity guards. Fail closed if identity, platform or boot mode is unknown; never bring up unfamiliar power rails.
- **USB lifeline is the first acceptance milestone.** After a valid RAM/board check and before display initialization, verify host recognition of the USB gadget, local USB Ethernet and SSH, kernel/boot log retrieval and reconnect after unplugging/replugging. Do not depend on frontlight/UI or Wi-Fi to diagnose a broken boot. Preserve network-only RAM setup and avoid unauthenticated network exposure. Verify that powering off/rebooting returns to the intact stock OS.
- Use the existing [USB gadget script](../mainline/rootfs/etc/init.d/S05libra2-usbgadget) and [RAM boot gate](../mainline/phase2/backup/ram-boot-gate). The existing [backup init](../mainline/phase2/backup/init) documents the intended sequence: RAM gate, board gate, USB lifeline, display, then backup. Test behavior, not just scripts or fake configfs.
- Only then validate display, touch, brightness/warmth (including off and the stock mapping above), all inputs, battery/charging, RTC, suspend/resume and shutdown, Wi-Fi, Bluetooth, USB storage where appropriate, plus all existing InkHub apps and workflows. Record concrete real-hardware outcomes and regressions.

#### Physical USB result and entry sequence

Iván validated [25862eb](https://github.com/taichikuji/inkhub-sc/commit/25862eb4035d253daff2078607f76a176e8889cb) on E70K10B0x00. The package digest and all file checksums passed. Fastboot reported 0x19000000 and booted the 6,549,504-byte image. Both gates passed (101:10:0:1:1), rootfs ran in RAM and the disk and p1/p2/p3 reported ro=1. macOS enumerated InkHub USB Try on en20, with configured UDC and authenticated SSH. After unplug/replug ECM returned and SSH accepted the same host key once the manual IP was restored. All four read-only flags persisted. The reboot command returned to Nickel. Logs stay private. This verifies the observed flags and boot path. No before/after forensic comparison of the whole card was performed.

**For every RAM boot on this unit**, fully power off the Kobo and disconnect USB. Start the indicated boot-ram.sh command on the computer first. Hold the **top page-turn button** and plug the data cable directly into the computer while holding the button. Release it once fastboot is detected. **Do not press power.** The generic power-button method failed here and a long simultaneous hold risks a factory reset. The [owner's confirmed method](https://github.com/juicecultus/inkhub-releases/issues/2#issuecomment-7084946546) has a short detection window. The helper waits on getvar, requires the measured limit and one device, and only issues a RAM boot. Disconnect other fastboot devices first. Cancel with Ctrl-C after 40 seconds without enumeration.

#### Owner procedure (macOS or Linux)

For future authorized RAM trials use a fresh private directory. **Reuse the signed record. With verified archives but no record use [one-time registration](#one-time-registration).** Charge in Nickel first. Use a direct data cable, no hub. Check for conflicting routes to 192.168.2.0/24. Use Python 3 and OpenSSH with ssh-keygen -Y support. boot-ram.sh finds fastboot on PATH or in `~/Documents/projects/inkhub-testing/platform-tools`. Reuse the portable tools. Check the package digest against the handoff before extraction. Stop at any unexpected result. Do not use the installed-root ramboot tool, installer, bootenv changes or flash commands.

```sh
umask 077
shasum -a 256 libra2-b-ui.tar.gz
tar -xzf libra2-b-ui.tar.gz
cd libra2-b-ui
shasum -a 256 -c SHA256SUMS     # Linux can use sha256sum -c SHA256SUMS
ssh-keygen -t ed25519 -f ./owner  # first setup only
ssh-add ./owner                 # needed for a passphrase in batch mode
sh prepare.sh ./owner.pub system
sh boot-ram.sh system
```

Only the public key enters the image. Expect a static screen and ECM only, no disk. Identify the interface with `networksetup -listallhardwareports` (macOS) or `ip -br link` (Linux). Replace IFACE with the current name. Run only the matching line.

```sh
sudo ifconfig IFACE inet 192.168.2.1 netmask 255.255.255.0 up                  # macOS
sudo ip address replace 192.168.2.1/24 dev IFACE && sudo ip link set IFACE up  # Linux
```

On macOS **reapply the address after every reconnect**. The interface number may change. Keep try.hosts through cable reconnection. A cold RAM boot generates a fresh host key. Archive the old try.hosts before the next boot. Accept first use only on this direct link. No password, forwarding or interactive shell.

```sh
kobo() { ssh -T -o IdentitiesOnly=yes -o UserKnownHostsFile=./try.hosts -i ./owner root@192.168.2.2 "$@"; }
kobo status
```

Require configured UDC and ro=1 on the disk and all three partitions before proceeding. Use `kobo logs > boot-private.log` for diagnosis. There is no need to repeat the USB acceptance sweep. At the end of each session issue `kobo reboot`, disconnect and verify Nickel, battery, books and annotations. If the interface is gone, its temporary address is gone too. If still present, first verify it is the same ECM interface and remove only the manual address with `sudo ifconfig IFACE inet 192.168.2.1 -alias` on macOS or `sudo ip addr del 192.168.2.1/24 dev IFACE` on Linux. Do not remove it before the SSH reboot. On timeout, unexpected storage or errors, stop, disconnect and hold **power alone** until off, then start normally. A failed gate requests reboot.

### Stock backup, restore and installation gate

Reuse the existing [upstream backup implementation](../mainline/phase2/backup/libra2-backup), validating its coverage on this revision. It copies raw bytes of the entire 24 MiB head region, partition 1 (stock system), and partition 2 (recovery). The head includes the partition table, bootloader, HWCONFIG, device-specific VCOM/waveform and boot slots. It harvests the device-owned Bluetooth blobs, checks source/copy MD5 values and verifies the manifest before reporting success. It writes backup files to the books/FAT partition, not the source system or recovery partitions. This is a **stock-system recovery backup**, not a byte-for-byte image of the whole disk or a backup of all personal files.

Our requirements:

- Validate partition layout, target device and image sizes; create a backup from a quiescent stock/RAM environment with read-only sources. Retain the guards, size checks, manifest and read-back verification. Where appropriate, add SHA-256 integrity verification of the off-device copy. Never copy or replace per-device hardware identity, waveform or firmware from another unit.
- Keep the system recovery backup lossless and compact. Do not make a full raw copy of the large FAT/data partition mandatory. Archive/compress the raw system regions losslessly, preferably on the host if that avoids wasting RAM/CPU and local free space; verify decompressed lengths and hashes against originals. A whole-card raw image, if offered, is a distinct optional backup and may be larger even when compressed.
- Keep books, annotations, reading database/settings, and other personal data intact. Offer a separate user-data backup to the host before installation; document what install/rollback does to that partition and verify it on a disposable image. Never require deleting books to make a backup; if local free space is insufficient, prefer streaming/copying to the host or advise freeing space only after the user has verified the off-device copy.
- Provide simple local **Backup** and **Restore stock** workflows that work independently of an installed InkHub boot. Keep a second copy off the Kobo, a manifest/checksums and verified recovery instructions. Validate backup completeness, restore compatibility for the same device, and a synthetic restore test before using any real target. Keep the original backup immutable and private. Do not label image restoration as complete until recovery and personal-data expectations are clear.
- Full real-device compatibility and backup/restore acceptance must both pass before any destructive installer action. Installation and restoration write to the real device only with separate explicit owner approval; no unattended flashing or installation. A test failure returns to Nickel.

#### Host copy and recovery rehearsal

Iván validated cb8bd0d on the target. Head 25,165,824 bytes, P1 268,435,968 bytes and P2 402,653,696 bytes matched their independent source SHA-256 passes. The OS archive occupied 364 MiB compressed. An additional encrypted copy passed verification while mounted. Archives and logs stay private.

For a first backup only, use the system session above. Reserve at least 1 GiB per OS copy. Keep both copies private and encrypted. The head includes unit data. All compression, manifest creation and readback happen on the host. The helper reads each region twice, compares source SHA-256, rechecks geometry and unit fingerprint, and verifies both compressed and decompressed data before publishing manifest.json. A partial folder without that file is unusable. Retry in a new directory. No writable disk or on-reader backup is involved.

```sh
python3 -B stock.py system PRIVATE_OS --key ./owner
kobo reboot
# Back in Nickel, disconnect. Use a different encrypted drive for COPY.
COPY=/Volumes/SECOND/libra2-os
python3 -B stock.py copy PRIVATE_OS --output "$COPY"
```

Replace SECOND with the real volume name. The copy command verifies both archives. For later readback use `python3 -B stock.py verify FOLDER`. Keep a separate trusted copy of the manifest. Do not upload head.gz, raw device trees, keys, fingerprints, logs or backups. The inspection runs locally, checks the waveform header and per-unit VCOM, resolves GPIO phandles from the stock FDT slot at sector 1286, compares the SY7636 fields with Kobo B00 and checks CPU supplies against observed Ricoh constraints. If the slot differs from the active tree, stop. A matching name alone cannot establish electrical equivalence.

For an optional local LM3630A audit with Rust 1.85+ run `rustc --edition 2021 libra2-b-light.rs -o light-check` then `gzip -dc PRIVATE_OS/head.gz | ./light-check`. This prints brightness comparisons and aggregate counts without dumping firmware or individual current selectors. P1 retains the original Bluetooth files. From the source checkout run `sh tools/audit-libra2-b.sh PRIVATE_OS` (Linux, Rust, debugfs and space for temporary decompression) for the complete component checks including the upstream firmware allowlist. Archive integrity alone cannot establish firmware compatibility. Unknown firmware, unmatched calibration or power constraints block use of the corresponding hardware.

The optional personal copy uses a separate cold boot with `sh prepare.sh owner.pub personal`, `sh boot-ram.sh personal` and `python3 -B stock.py personal PRIVATE_DATA --key ./owner`. Re-establish SSH as above first. This includes the whole FAT partition, even unused bytes, and may require card-sized space. Neither export is enabled in try.img or touch.img.

#### Offline recovery with a failed original card

On a trusted host verify the OS archive against the separately stored manifest and confirm it belongs to this reader. Work on an encrypted filesystem with hard links and free space for the original card size plus a temporary FAT image when creating blank data. Use the original 512-byte logical sectors and a replacement of at least the recorded sector count. Leave excess space unused. A smaller card, another reader's identity or a different layout is unsupported.

```sh
python3 -B stock.py verify PRIVATE_OS
python3 -c 'import json; print(json.load(open("PRIVATE_OS/manifest.json"))["sectors"][0], "sectors")'
# Choose ONE. No source card is required.
python3 -B stock.py rebuild-image PRIVATE_OS --personal PRIVATE_DATA --output recovered.img
# Or, only if personal data is unavailable, with dosfstools on Linux
python3 -B stock.py rebuild-image PRIVATE_OS --empty-data --output fresh.img
```

The tool creates a new regular file, restores MBR, bootloader, calibration, system and recovery at the original offsets, and checks identity and every region by readback before publishing. The separate personal archive must match the unit and geometry. Empty data creates and checks a new FAT32 labelled KOBOeReader. It cannot recover books, settings or annotations. The unarchived tail is zero. Neither path establishes a bootable physical replacement. With separate owner authorization, a recovery operator would identify an unmounted replacement, transfer the complete image from sector zero, compare every image byte by independent readback before initial boot, and check Nickel and personal data. No hardware writer is included.

If an intact same-unit card image exists, `python3 -B stock.py restore-image PRIVATE_OS --source card.img --output restored.img` preserves P3 and the entire tail. Factory reset erases personal data and is not archive recovery.

#### One-time registration

Extract the verified package in its own directory. Reuse the private key from the previous package. Mount both verified OS archives locally for migration from cb8bd0d, which had no signed record. Set the three paths to their actual locations. No Kobo connection is needed.

```sh
umask 077
KEY=../libra2-b-checkpoint/owner
OS=../libra2-b-checkpoint/PRIVATE_OS
COPY=/Volumes/SECOND/libra2-os
mkdir -p "$HOME/.inkhub"
RECORD="$HOME/.inkhub/libra2-b.json"
python3 -B profile_b.py register "$OS" "$COPY" "$KEY" "$RECORD"
sh prepare.sh "$KEY.pub" touch "$RECORD"
```

Registration reads and verifies both complete archives once, refuses shared files, compares manifests and inspects the head. It signs the schema-bound fingerprints for the manifest, serial sector, HWCONFIG, stock FDT, NTX catalogue and waveform window. The record is owner-only and contains no raw identifiers, backup paths, firmware or keys. Keep the key and record private outside Git. The signature authenticates the owner's verification record. It cannot prove continued archive availability. Reverify before recovery. Never fabricate a record from manifest files alone.

Unmount both archives after registration. Subsequent Try preparation needs only the public key and record. A failed signature, wrong owner, missing record or changed calibration blocks use. Investigate changes before registering a newly verified pair in a new file. Registration never replaces a record or changes the original archives. On macOS Iván validated registration and generated the 6,561,792-byte touch image on 96269a0 with the encrypted copy unmounted. No Kobo boot was needed. Physical operations require separate explicit SSH commands.

#### Integrated RAM UI

Use a fresh directory, a charged reader and the existing owner key and signed record. Verify the archive digest before extraction. No backup mount, registration or installation is required.

```sh
umask 077
shasum -a 256 libra2-b-session.tar.gz
tar -xzf libra2-b-session.tar.gz && cd libra2-b-session
shasum -a 256 -c SHA256SUMS
KEY=../libra2-b-checkpoint/owner
RECORD="$HOME/.inkhub/libra2-b.json"
sh prepare.sh "$KEY.pub" ui "$RECORD" && sh boot-ram.sh ui
```

Follow the five printed steps and assign the [USB host address](#owner-procedure-macos-or-linux). Keep USB connected. Start once per boot. Accept the new SSH host key only over the direct cable. Supply trusted DRM-free EPUBs as separate arguments or omit them. On a subsequent boot append `--resume progress-….tar` with the same books and filenames.

```sh
python3 -B session.py start "$KEY" "/path/to/book.epub"
python3 -B session.py check "$KEY"
```

Skip setup. Explore in any order, with no global deadline. After unplugging, restore the host address and use check with the same session.hosts file.

* Open the Library, read at your own pace and return Home. Check reports frames, launcher, memory, USB, all four read-only flags, charger and radio state. Try continuing beyond 32 frames during normal use.
* Use a trusted 2.4 GHz WPA2-Personal AES network with an 8–63 character ASCII passphrase. Confirm the IP remains visible after a minute. Disconnect before switching modes. Expect Radio result 0 and power=0 wlan=0 bt=0 fault=0.
* At low volume, put your headphones in pairing mode. Enable Bluetooth, select your headphones, pair and connect. Listen for two pulses. Turn Bluetooth off. Report audible output separately from SBC submission. General audio playback is outside this candidate.

After closing the book, optionally save its state privately on the computer before ending the session. Unsaved RAM changes will be lost.

```sh
python3 -B session.py save "$KEY"
python3 -B session.py finish "$KEY"
```

Finish requests a clean stop, checks the panel and radio readbacks and requests a reboot. The SSH link can drop during reboot. Confirm Nickel and remove the temporary address. If a fault blocks normal shutdown, retain the stage privately, stop testing and use the explicit recovery command `ssh -T -o IdentitiesOnly=yes -o UserKnownHostsFile=session.hosts -i "$KEY" root@192.168.2.2 reboot`. No firmware or storage changes are needed.

#### Passive handoff Try (completed, do not repeat)

Use the existing signed record and a fresh directory. Compare the archive digest to the handoff before extraction. No mounted backups are needed.

```sh
cd ~/Documents/projects/inkhub-testing
umask 077
shasum -a 256 libra2-b-handoff.tar.gz
tar -xzf libra2-b-handoff.tar.gz && cd libra2-b-handoff
shasum -a 256 -c SHA256SUMS
KEY=../libra2-b-checkpoint/owner
RECORD="$HOME/.inkhub/libra2-b.json"
sh prepare.sh "$KEY.pub" handoff "$RECORD" && sh boot-ram.sh handoff
```

Follow the five fastboot steps, then the [USB host procedure](#owner-procedure-macos-or-linux). The display and light should remain unchanged. After `kobo status` confirms configured USB and four ro=1 flags, run `kobo handoff`. Retain the short text report only. Missing or duplicate probe records invalidate the observation. Return with `kobo reboot` even on failure and remove the temporary address. Do not repeat powered candidates.

#### Power Try for regression only

Use a charged reader, a direct USB cable and a fresh directory. Compare the archive digest to the handoff before extraction. No mounted backup or new registration is needed.

```sh
cd ~/Documents/projects/inkhub-testing
umask 077
shasum -a 256 libra2-b-power.tar.gz
tar -xzf libra2-b-power.tar.gz && cd libra2-b-power
shasum -a 256 -c SHA256SUMS
KEY=../libra2-b-checkpoint/owner
RECORD="$HOME/.inkhub/libra2-b.json"
sh prepare.sh "$KEY.pub" power "$RECORD" && sh boot-ram.sh power
```

Follow the five fastboot steps, then the [USB host procedure](#owner-procedure-macos-or-linux). The display stays unchanged. After `kobo status` confirms configured USB and four ro=1 flags, run `kobo power` once. The result is cached in RAM. If interrupted restore the host IP and use only `kobo power-result`. Reboot promptly with `kobo reboot`, even on failure. Remove the temporary IP and check Nickel's battery indication. Share only the short report and confirmation of return.

#### Radio Try for regression only

Use a charged reader, a direct USB cable and room temperature (15–30 °C). Leave the archives offline. Use the existing owner key and private record. Only air.img is needed. Stop at any unexpected result.

```sh
cd ~/Documents/projects/inkhub-testing
umask 077
shasum -a 256 libra2-b-audio.tar.gz    # compare with the handoff before extraction
tar -xzf libra2-b-audio.tar.gz
cd libra2-b-audio
shasum -a 256 -c SHA256SUMS
KEY=../libra2-b-checkpoint/owner
RECORD="$HOME/.inkhub/libra2-b.json"
sh prepare.sh "$KEY.pub" air "$RECORD" && sh boot-ram.sh air
```

Follow the five [fastboot steps](#physical-usb-result-and-entry-sequence) in English. Use the [temporary IP and SSH host-key procedure](#owner-procedure-macos-or-linux). The screen should remain unchanged.

```sh
kobo() { ssh -T -o IdentitiesOnly=yes -o UserKnownHostsFile=./try.hosts -i "$KEY" root@192.168.2.2 "$@"; }
kobo status
```

Require configured UDC and four ro=1 flags. Keep the cable attached. Choose a spare Classic A2DP speaker you own with a known Bluetooth address and no important existing pairing with this reader. The receiver may retain or replace a bond after the Kobo forgets it. Use low volume, disconnect other sources and put the speaker into pairing mode. Use only this command after recording the USB host key. Enter the receiver address privately when prompted (six hex pairs with colons or hyphens). Do not share it. This mode does not request WiFi credentials.

```sh
python3 -B connect.py "$KEY" audio
```

Require pairing confirmation, two audible pulses, a clean disconnect, `stopped=1 power=0 wlan=0 bt=0 fault=0` and `Cycle result 0`. A submitted PCM alone does not confirm audible output. On interruption restore the ECM address, consult the cached report only and reboot. Prioritize reboot on incomplete power-down.

**WiFi regression only.** The previous WPA2-Personal AES/CCMP test (`python3 -B connect.py "$KEY"` without audio) uses an owner-controlled visible 2.4 GHz network with DHCP. Skip it on this checkpoint. The [local helper](../mainline/phase2/try-b/air/connect.py) derives the WPA2 key locally and passes the hex SSID and derived secret only through the verified SSH session. No key is placed in the image. [The supplicant](../mainline/phase2/try-b/air/wifi) reads a private RAM configuration, unlinked on control socket creation or cleanup. It exits before the Bluetooth phase. The [DHCP hook](../mainline/phase2/try-b/air/lease) requires the wlan0 bound event and a lease, requests release on exit and installs no address, routes or DNS. The trial does not test Internet access or sustained coexistence. The access point may retain ordinary connection records.

The controller-only command `kobo radios` skips association and audio. Each mode consumes the single attempt for that boot.

```sh
kobo radio-result   # optional, cached only
kobo reboot
```

Share the short report and whether Nickel returned normally. The USB logs may contain identifiers and must stay private. Remove the temporary ECM address as above.

#### Panel Try for regression diagnosis only

Use the verified panel package in a new directory. No backup, mounted DMG, key generation, registration or touch retest is needed. Use the same key that signed the record and substitute its real path below. Have a charged battery and a direct USB connection. Keep the reader at room temperature. The experiment changes volatile PMIC registers and physically drives the glass. Skip this accepted test unless investigating a specific regression. If any step fails, skip all remaining panel commands, save private logs and reboot.

```sh
umask 077
shasum -a 256 libra2-b-ui.tar.gz     # compare with the handoff first
tar -xzf libra2-b-ui.tar.gz
cd libra2-b-ui
shasum -a 256 -c SHA256SUMS
KEY=../libra2-b-checkpoint/owner
RECORD="$HOME/.inkhub/libra2-b.json"
sh prepare.sh "$KEY.pub" panel "$RECORD" && sh boot-ram.sh panel
```

Follow the [button sequence](#physical-usb-result-and-entry-sequence) printed by the helper. The Nickel image should persist at boot. Identify the ECM interface and assign the [temporary IP](#owner-procedure-macos-or-linux). Accept the new SSH host key only on this direct link.

```sh
kobo() { ssh -T -o IdentitiesOnly=yes -o UserKnownHostsFile=./try.hosts -i "$KEY" root@192.168.2.2 "$@"; }
kobo status
```

Require configured UDC and ro=1 on the disk and all three partitions. Run `kobo power` separately. This first operation **energizes the display rails** with external VCOM held low. It performs no scan. Expect `Power check PASS, PG low, panel power off`. Inspect `kobo logs > power-private.log` locally for PG high, a live temperature, PG low and power cycle result 0. Stop on any unexpected screen change, errors or missing confirmation.

Only after that pass, run `kobo refresh` once. Expect an initialization flash, then a 1680 × 1264 pattern with a black border, 16 gray bands and a white inset at the dark end. Orientation is native to the panel. Require `INIT and full GC16 complete, panel power off` and check visually for remnants, stripes, cropped edges and repeated flashes. LUT completion alone cannot prove optical success. No UI, light or continuous redraw is expected.

```sh
kobo logs > panel-private.log
kobo status
kobo reboot
```

Do not unplug or reboot while a command is in flight. If a command fails, do not retry. If SSH becomes unavailable, use the USB recovery procedure above. Verify the return to Nickel, including normal screen operation. Remove the manual IP if still present on the same ECM interface. Keep images, logs, fingerprints and keys private. Report only the stage, result, temperature range index if available and visual observations.

#### Touch-only Try

On cb8bd0d the two-copy gate passed, the 6,561,792-byte image booted and ECM/SSH remained available with all four read-only flags set. Elan reported X 0–1700, Y 0–1300 and 67 frames. Corner samples were approximately (56,70), (34,1251), (1653,1240), (1660,49), centre (832,661) and (840,653). Nickel reboot and IP/SSH cleanup passed. Do not repeat this test unless the relevant implementation changes.

The [touch DT](../mainline/dts/imx6sll-kobo-libra2-b-touch.dts) changes only the status of I²C2 and its Elan client. The sole kernel configuration difference is CONFIG_I2C_IMX=m. No module loader runs at boot. Only the authenticated touch command loads i2c-imx.ko, after repeating the RAM and identity gates and checking all four read-only flags and matching the five live fingerprints against the verified record. The panel PMIC on the same bus stays disabled. The other buses, light, Ricoh, CPU frequency changes and sleep remain disabled. No I²C scan is performed.

Proceed only if both archives verified, Nickel returned normally and inspect_stock.py confirmed the Elan IRQ and reset. The driver uses the observed GPIOs and the original Libra 2 HID timing as a candidate. It toggles touch reset and communicates with the controller. No external rail is programmed. A failed probe requires investigation, never a higher voltage.

```sh
sh prepare.sh "$KEY.pub" touch "$RECORD" && sh boot-ram.sh touch
# Repeat the documented cable entry and host IP assignment. Accept the new RAM key. Use "$KEY" instead of ./owner in the SSH helper.
kobo status
kobo touch
kobo logs > touch-private.log
kobo reboot
```

Wait for the Elan ranges, then touch four corners and centre, one finger at a time, during the 20-second observation. No display update is expected. Check coordinate changes, axis direction, extremes and frame count. A missing input, no frames or a dropped stream is a failure. Return to Nickel even on failure. Remove the temporary agent key with `ssh-add -d ./owner` after the last session if added. Keep touch.img private because it contains fingerprints. Share only the pass/fail stage and redacted component results.

### Artifact efficiency

The USB candidate uses a 3,931,672-byte LZMA zImage, 21,405-byte DTB and gzip initramfs (2,591,545 bytes from 4,438,996 before adding a key). The system export uses these same three components and the validated image size. The separate touch build produced 6,561,792 bytes with a synthetic Ed25519 key. No filesystem image or swap is included. Recompression on this Cloud host took 0.09 s at gzip level 1 (2,669,949 bytes), 0.36 s at level 9 and 1.73 s for XZ level 6 (1,935,964 bytes). The current kernel only unpacks gzip initramfs. Physical boot time remains unmeasured.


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
- [x] RAM boot, observed read-only storage, USB lifeline, reconnect and safe reboot to Nickel on the tested unit.
- [x] Elan touch, stock backup, independent encrypted copy and synthetic offline recovery.
- [x] One-shot SY7636 power cycle, INIT, full GC16 and return to Nickel.
- [x] Repeated display updates, portrait orientation and touch navigation in the RAM launcher.
- [x] Per-unit LM3630A catalogue decoding and both physical page key events.
- [ ] Physical acceptance: visible light, remaining controls, battery/charging, RTC, sleep/wake, shutdown, connectivity, applications and peripherals; regression acceptance of both profiles.
- [ ] Physical recovery on a replacement card, subject to separate explicit approval.
- [ ] Only consider local installation or an installable release after the preceding gates and owner approval.

No compatibility release has been produced.

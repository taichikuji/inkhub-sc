//! What the device can be asked about itself, and how to ask it.
//!
//! Everything the settings UI shows about the hardware comes through here:
//! the fuel gauge, the frontlight, the filesystems, the radio, the serial in
//! the card's raw front region, and the wall clock. One rule runs through the
//! whole file and is worth stating once rather than at every function.
//!
//! **Nothing here invents a value.** If the kernel does not expose the answer,
//! the function returns None or an Err and the caller says so on the glass.
//! The alternative - a plausible default - is what the adversarial review
//! caught: a settings app furnished with numbers that came from a mockup.
//!
//! **Nothing here panics.** This crate builds with `panic = "abort"` - in
//! Cargo.toml under `[profile.release]`, cited by section rather than by line
//! because the line moved and the citation did not - and the launcher is
//! init's respawn target, so a panic is a device that stops answering, not a
//! stack trace someone reads. Loud is `eprintln!` at the call site; fatal is
//! not available to us.
//!
//! Every reader takes its root directory as an argument rather than baking the
//! path in. That is not abstraction for its own sake: it is what lets the unit
//! tests at the bottom of this file build a fake /sys and prove the parsing on
//! a machine that has no Kobo attached.

use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

// Kobo's own frontlight lookup table, generated from a captured raw-slot image
// by tools/frontlight-table.py and checked in beside this file. Never edited by
// hand; tests/73-frontlight-table.sh regenerates it and diffs.
use crate::frontlight_table;

/// The kernel's power supply class. The node NAMES under it are not stable
/// across kernels - the stock tree called the pack `battery`, mainline's
/// bd71828 driver calls it `bd71828_bat` (docs/kernel-boot-experiments.md:1032)
/// - so nothing here hardcodes a name. The `type` attribute is the ABI
/// (Documentation/ABI/testing/sysfs-class-power) and that is what we match on.
pub const POWER_SUPPLY: &str = "/sys/class/power_supply";

/// The backlight class. It holds exactly two entries once the AW99703s bind -
/// `0-0036` and `1-0036`, the warm and cool halves of the frontlight (see
/// FRONTLIGHT_WARM) - and on the dev unit it now does: both channels bind,
/// both register and the panel lights (DEVIATIONS 223). It is empty only when
/// the aw99703 module has not been loaded, which S20libra2-display does before
/// the launcher starts. 215's shared-hwen story described the binding failure
/// that 223 then fixed, and is no longer the reason for anything.
pub const BACKLIGHT: &str = "/sys/class/backlight";

/// The network class.
pub const NET: &str = "/sys/class/net";

/// The whole card, opened raw. The serial lives ahead of the first partition
/// and there is no other way to reach it.
pub const CARD: &str = "/dev/mmcblk0";

/// Byte offset of the serial-number sector: sector 1, 512-byte sectors
/// (docs/boot-chain.md:46, from `ntx_comm.c:34-58`).
pub const SERIAL_OFFSET: u64 = 0x200;

/// The FAT partition, which carries books, fonts and logs.
pub const BOOKS_MOUNT: &str = "/mnt/onboard";

// ------------------------------------------------------------ small readers

/// The first line of a sysfs attribute, trimmed. None if it is not there or
/// cannot be read - both of which are ordinary on a device where a driver may
/// simply not have bound.
pub fn attr(dir: &Path, name: &str) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(name)).ok()?;
    let first = text.lines().next()?.trim().to_string();
    if first.is_empty() {
        None
    } else {
        Some(first)
    }
}

/// The same, parsed as a signed integer. Signed because `current_now` is: the
/// power_supply class lets a driver report discharge as a negative current.
pub fn attr_i64(dir: &Path, name: &str) -> Option<i64> {
    attr(dir, name)?.parse().ok()
}

/// Entries of a directory, sorted, so two runs of the launcher pick the same
/// device when there is more than one.
fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    out.sort();
    out
}

// ------------------------------------------------------------- the fuel gauge

/// What the gauge says, with every field optional because every field is.
#[derive(Debug, Default, PartialEq)]
pub struct Battery {
    /// Percent, 0..=100. Either read straight from the driver, or worked out
    /// from voltage against the device tree's OCV curve. `derived` says which.
    pub capacity: Option<i32>,
    /// True when `capacity` came from the voltage curve rather than from the
    /// driver's own `capacity` attribute.
    pub derived: bool,
    /// Microvolts. The bd71828 exposes this on every device, which is what
    /// makes the derived gauge possible at all.
    pub voltage_now: Option<i64>,
    /// The `status` attribute verbatim: Charging, Discharging, Full,
    /// Not charging, Unknown.
    pub status: Option<String>,
    /// Microamp-hours left, if the driver has a coulomb counter.
    pub charge_now: Option<i64>,
    /// Microamps, signed.
    pub current_now: Option<i64>,
    /// Microamp-hours the pack holds when full, as the driver learned it
    /// (mainline patch 0045). Absent on a kernel without the gauge.
    pub charge_full: Option<i64>,
    /// Seconds to empty, the driver's own estimate, and it comes from one
    /// of two standard attributes.
    ///
    /// `time_to_empty_avg` IS PREFERRED, and the preference is the reason
    /// this field exists rather than two: the average is taken over ten
    /// minutes of current, so a page turn does not swing it, where
    /// `time_to_empty_now` is the instantaneous current and walks about
    /// under load. The Kobo's bd71828 gauge publishes the average
    /// (mainline patch 0045) and so does the reMarkable 1.
    ///
    /// `time_to_empty_now` IS THE FALLBACK, and it is here because the
    /// reMarkable 2 publishes it and no average at all: max77818_battery
    /// carries time_to_empty_now and time_to_full_now and nothing else of
    /// the kind, read on the unit on 17 September 2026. Both are
    /// power_supply properties in the kernel's own ABI, so this is not the
    /// panel learning a vendor's attribute name.
    ///
    /// `None` when neither is there, which is a gauge with no estimate and
    /// not an estimate of nothing: [`runtime_text`] then falls through to
    /// charge over current, and then to the pack's own word.
    pub time_to_empty: Option<i64>,
}

impl Battery {
    /// Charge completion is authoritative for the displayed endpoint. Keep
    /// the raw capacity available for diagnostics and use it again as soon
    /// as the controller leaves Full; elapsed charging time proves nothing.
    pub fn display_capacity(&self) -> Option<i32> {
        if self.status.as_deref() == Some("Full") { Some(100) } else { self.capacity }
    }
}

/// Find the pack by `type`, not by name, and read it.
///
/// Returns the node's directory alongside the reading so the caller can name
/// it in a log line - which is the whole point of finding it at runtime.
pub fn find_battery(root: &Path) -> Option<(PathBuf, Battery)> {
    find_battery_with_curve(root, Path::new(OCV_TABLE))
}

/// The same, with the OCV table's path as an argument so the tests can point
/// it at a copy of the real device tree blob property rather than at whatever
/// the build machine has under /proc.
pub fn find_battery_with_curve(root: &Path, curve: &Path) -> Option<(PathBuf, Battery)> {
    for dir in sorted_entries(root) {
        // Nickel advertises its charger alias as another Battery.
        if dir.ends_with("mc13892_charger") || attr(&dir, "type").as_deref() != Some("Battery") {
            continue;
        }
        let voltage_now = attr_i64(&dir, "voltage_now");
        let reported: Option<i32> = attr(&dir, "capacity").and_then(|s| s.parse().ok());
        // The driver's own number wins whenever it has one. This fallback
        // exists because on this device it never does - see ocv_capacity.
        let (capacity, derived) = match reported {
            Some(c) => (Some(c), false),
            None if dir.ends_with("rn5t618-battery") || dir.ends_with("mc13892_bat") => {
                // Both Ricoh drivers supply a gauge. Never infer a missing
                // reading from the BD71828 board's discharge curve.
                (None, false)
            }
            None => match (voltage_now, read_ocv_table(curve)) {
                (Some(uv), Some(table)) => (ocv_capacity(&table, uv), true),
                _ => (None, false),
            },
        };
        let b = Battery {
            capacity,
            derived,
            voltage_now,
            status: attr(&dir, "status"),
            charge_now: attr_i64(&dir, "charge_now"),
            current_now: attr_i64(&dir, "current_now"),
            charge_full: attr_i64(&dir, "charge_full"),
            time_to_empty: attr_i64(&dir, "time_to_empty_avg")
                .or_else(|| attr_i64(&dir, "time_to_empty_now")),
        };
        return Some((dir, b));
    }
    None
}

// ------------------------------------------------- the gauge we have to derive

/// The OCV curve, as the kernel exposes our own device tree at run time.
///
/// mainline/dts/imx6sll-kobo-libra2.dts declares a `simple-battery` node with
/// `ocv-capacity-table-0`, and the kernel publishes every device tree property
/// under /proc/device-tree as its raw big-endian cells. So the curve is
/// readable on the running device with no kernel change and no reflash.
pub const OCV_TABLE: &str = "/proc/device-tree/battery/ocv-capacity-table-0";

/// Read the table as (microvolts, percent) pairs.
///
/// The property is a flat list of big-endian u32 cells, alternating voltage
/// and percentage. An odd number of cells is a malformed property and is
/// refused rather than half-read.
pub fn read_ocv_table(path: &Path) -> Option<Vec<(i64, i32)>> {
    let raw = std::fs::read(path).ok()?;
    if raw.len() < 8 || raw.len() % 8 != 0 {
        say!(
            "libra2-launcher2: battery: {} is {} bytes, which is not whole \
             microvolt/percent pairs - ignoring it",
            path.display(),
            raw.len()
        );
        return None;
    }
    let cells: Vec<u32> = raw
        .chunks_exact(4)
        .map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    Some(cells.chunks_exact(2).map(|p| (p[0] as i64, p[1] as i32)).collect())
}

/// Percentage for a voltage, interpolated between the bracketing rows.
///
/// WHY THIS EXISTS. The bd71828 pack on this device reports `status`,
/// `present`, `health`, `voltage_now`, `current_now`, `current_avg`,
/// `current_max`, `temp` and `technology`, and NO percentage of any kind: no
/// `capacity`, no `capacity_level`, no `charge_now`/`charge_full`, no
/// `energy_*`. bd71828-power.c consumes exactly one device tree fact, the
/// PMIC's sense resistor, and takes everything else from the chip's ADC. So
/// find_battery was correct to report no gauge and the status bar was correct
/// to say so, and the device still had no percentage on it.
///
/// WHAT THIS IS WORTH, stated plainly. Open-circuit voltage is only a good
/// proxy for charge AT REST. Under load the terminal voltage sags by the
/// pack's internal resistance times the current, so a device that has just
/// woken the radio or turned the frontlight up reads low and the number walks
/// back up when it settles. That is why a real fuel gauge coulomb-counts
/// instead. It is also exactly what the vendor's own driver does with this
/// same table, and a number that is a few points pessimistic under load is
/// worth a great deal more than no number at all.
///
/// THE BETTER FIX, for whoever gets a kernel round: teach bd71828-power to
/// expose POWER_SUPPLY_PROP_CAPACITY from the same curve, so every consumer on
/// the device gets it rather than just this launcher. It is not done here
/// because it needs a kernel rebuild and a kernel flash.
///
/// Interpolated rather than snapped to the nearest row: the table is coarse at
/// the top (100, 99, 95, 90) and snapping would make the first few percent of
/// a discharge jump five points at a time.
pub fn ocv_capacity(table: &[(i64, i32)], microvolts: i64) -> Option<i32> {
    if table.len() < 2 {
        return None;
    }
    // The table runs from the highest voltage down, which is how the device
    // tree writes it. Clamp outside both ends: a pack above the top row is
    // full, and one below the bottom row is empty. Neither is an error - a
    // freshly charged cell reads above 4.2 V for a while.
    let first = table[0];
    let last = table[table.len() - 1];
    if microvolts >= first.0 {
        return Some(first.1);
    }
    if microvolts <= last.0 {
        return Some(last.1);
    }
    for w in table.windows(2) {
        let (hv, hp) = w[0];
        let (lv, lp) = w[1];
        if microvolts <= hv && microvolts >= lv {
            if hv == lv {
                return Some(hp);
            }
            let span = (hv - lv) as f64;
            let up = (microvolts - lv) as f64;
            let pct = lp as f64 + up / span * (hp - lp) as f64;
            return Some(pct.round() as i32);
        }
    }
    None
}

/// The line the home screen prints after the percentage.
///
/// A remaining-time estimate is only honest when the gauge hands us BOTH a
/// charge and a current and says it is discharging. The bd71828 driver may
/// expose neither charge_now nor current_now; when it does not, this says what
/// the pack is doing instead of guessing how long it will last. "about 9 days"
/// was a mockup string and is never printed unless the arithmetic produced it.
pub fn runtime_text(b: &Battery) -> String {
    if b.status.as_deref() == Some("Discharging") {
        // The driver's own estimate first: the ten-minute average where
        // there is one, and the instantaneous one where there is not. See
        // the field's doc comment for which board publishes which.
        if let Some(secs) = b.time_to_empty {
            if secs > 0 {
                return human_hours(secs as f64 / 3600.0);
            }
        }
        if let (Some(charge), Some(current)) = (b.charge_now, b.current_now) {
            // Both are micro-units by the power_supply ABI, so the units
            // cancel and the quotient is hours. DEVIATIONS 41 records that
            // this ABI has not been checked against the bd71828 driver on
            // glass; the reading below is therefore labelled "about".
            let current = current.abs();
            if current > 0 && charge > 0 {
                return human_hours(charge as f64 / current as f64);
            }
        }
    }
    match b.status.as_deref() {
        Some(s) => s.to_ascii_lowercase(),
        None => "no battery data".to_string(),
    }
}

fn human_hours(hours: f64) -> String {
    if !hours.is_finite() || hours <= 0.0 {
        return "no estimate".to_string();
    }
    if hours < 1.0 {
        return "under an hour".to_string();
    }
    if hours < 48.0 {
        let n = hours.round() as i64;
        return if n == 1 {
            "about an hour".to_string()
        } else {
            format!("about {n} hours")
        };
    }
    let days = (hours / 24.0).round() as i64;
    format!("about {days} days")
}

// -------------------------------------------------------------- the frontlight

/// Every registered backlight device, sorted.
///
/// For LOGGING and for finding the unexpected, not for driving anything: the
/// frontlight is addressed by name through [`frontlight`], because a sorted
/// listing would happily hand the warm channel to the cool slider the first
/// time a name or a probe order changed.
///
/// Expect two entries on the dev unit, not none. Both AW99703 channels bind
/// under the round-6c device tree and register as `0-0036` and `1-0036`
/// (DEVIATIONS 223). An empty listing now means the aw99703 module was never
/// loaded, not that a probe failed.
pub fn backlights(root: &Path) -> Vec<PathBuf> {
    sorted_entries(root)
        .into_iter()
        .filter(|d| d.join("max_brightness").exists())
        .collect()
}

/// The device's current level as 0.0..=1.0, or None if either attribute is
/// missing or max_brightness is nonsense.
pub fn backlight_level(dir: &Path) -> Option<f32> {
    let max = attr_i64(dir, "max_brightness")?;
    let now = attr_i64(dir, "brightness")?;
    if max <= 0 {
        return None;
    }
    Some((now.clamp(0, max) as f32) / (max as f32))
}

/// Scale a 0.0..=1.0 fraction to this device's range. Pure, so the rounding is
/// testable without a device.
pub fn backlight_value(max: i64, fraction: f32) -> i64 {
    ((clamp01(fraction) as f64) * (max as f64)).round() as i64
}

/// Write a fraction of full scale to one backlight device. Returns the raw
/// value written, so the caller can log what actually went to the hardware
/// rather than what the slider said.
pub fn set_backlight(dir: &Path, fraction: f32) -> io::Result<i64> {
    let max = attr_i64(dir, "max_brightness").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}/max_brightness is missing or not a number", dir.display()),
        )
    })?;
    if max <= 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}/max_brightness is {max}", dir.display()),
        ));
    }
    let value = backlight_value(max, fraction);
    std::fs::write(dir.join("brightness"), format!("{value}\n"))?;
    Ok(value)
}

// ------------------------------------------- the frontlight, as warm and cool

/// The WARM channel. The kernel names an i2c backlight `<bus>-<addr>`, so this
/// is the AW99703 at 0x36 on i2c bus 0 - the node the device tree labels FL1.
///
/// **How this is known, and how well it is known.** On the night of 31 August
/// 2026 the device owner watched the panel while the channels were driven one
/// at a time. With FL2 alone lit the panel was one colour; bringing FL1 up
/// made it, in his words, "super warm". That is the whole basis. It is an
/// eyeball observation with the owner in the room, not a colourimeter reading:
/// it settles the DIRECTION - FL1 is the warm half, FL2 the cool one - and it
/// says nothing about either channel's colour temperature or its output.
///
/// DEVIATIONS 214 left this open from 29 August, and the warmth slider was
/// pulled out of the UI rather than shipped over a guess. This observation is
/// what closed it, and this is the whole of what it closed.
pub const FRONTLIGHT_WARM: &str = "0-0036";

/// The COOL channel: the same part at 0x36 on i2c bus 1, labelled FL2 in the
/// device tree. See [`FRONTLIGHT_WARM`] for the evidence and its limits.
pub const FRONTLIGHT_COOL: &str = "1-0036";

/// 0.0..=1.0, with anything that is not a finite number treated as zero. A
/// slider that hands us nonsense must not put nonsense on the hardware.
fn clamp01(f: f32) -> f32 {
    if f.is_finite() {
        f.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The code space Kobo's table is written in: the AW99703's own
/// max_brightness, 2047.
///
/// Every write still scales against the DEVICE's max_brightness, not this. A
/// table code is turned into a fraction of full scale here and back into a
/// code by [`set_backlight`] against whatever the node reports, so a channel
/// that came up with a different range is driven to the same fraction of its
/// own scale rather than to a number copied out of a different part.
pub const FRONTLIGHT_CODE_MAX: f32 = frontlight_table::CODE_MAX as f32;

/// The warmest and coolest colour rows of the table: 0 is the warm string
/// alone, 10 the cool one alone.
pub const FRONTLIGHT_WARMEST: usize = 0;
pub const FRONTLIGHT_COOLEST: usize = frontlight_table::COLOURS - 1;

/// Warmth 0.0..=1.0 as a position in the table's colour rows, 0.0..=10.0.
///
/// INVERTED, and this is the one place that inversion lives. The UI's warmth
/// is the warm channel's share - 1.0 is all amber - while the table counts the
/// other way, from the warm string alone at row 0 to the cool one alone at row
/// 10. That is also the direction upstream KOReader's `nl_inverted` describes
/// for this family (frontend/device/sysfs_light.lua:81-85), which is what
/// makes 0..10 the right scale to have taken from and not a coincidence.
///
/// The result is a POSITION, not an index: warmth 0.5 is exactly row 5, but
/// warmth 0.53 falls between rows and the caller interpolates.
pub fn frontlight_colour(warmth: f32) -> f32 {
    (1.0 - clamp01(warmth)) * (FRONTLIGHT_COOLEST as f32)
}

/// A brightness 0.0..=1.0 as the table's percent index, or None for off.
///
/// ROUNDED to a whole percent, and deliberately. The table is indexed by whole
/// percents because Nickel writes a whole percent; our own label says
/// "%.0f%%"; and rounding here means the value the reader is shown, the value
/// the table is asked for and the value that comes back off the hardware are
/// one number rather than three that nearly agree. It also puts a natural
/// floor under the live drag: a finger crossing the track asks for at most 100
/// distinct pairs, however many touch samples it produces.
///
/// Zero is not a row. The table starts at 1%, because 0% is the light off and
/// a lookup would have to invent a code for it.
fn frontlight_percent(total: f32) -> Option<usize> {
    let p = (clamp01(total) * 100.0).round() as usize;
    if p == 0 {
        None
    } else {
        Some(p.min(frontlight_table::PERCENTS))
    }
}

/// One channel's code at a fractional colour position, linearly interpolated
/// between the two rows it falls between.
fn row_code(table: &[[u16; frontlight_table::PERCENTS]; frontlight_table::COLOURS], colour: f32, p: usize) -> f32 {
    let colour = colour.clamp(0.0, FRONTLIGHT_COOLEST as f32);
    let lo = colour.floor() as usize;
    let hi = (lo + 1).min(FRONTLIGHT_COOLEST);
    let f = colour - (lo as f32);
    let a = table[lo][p - 1] as f32;
    let b = table[hi][p - 1] as f32;
    a + (b - a) * f
}

/// Split a total and a warmth into the two channels' commanded fractions,
/// returned as `(warm, cool)`.
///
/// **This is Kobo's own table, not a model of it.** Until 1 September this
/// function cross-faded linearly: `warm = total * warmth`, `cool = total * (1
/// - warmth)`, with the pair held under a combined ceiling of one channel's
/// full scale. Beside a stock unit at 20% and 50% warmth that was about twice
/// as bright, and at 100% it was 30% too dim (DEVIATIONS 230). The fault was
/// not the cross-fade, it was the belief that percent maps to code linearly at
/// all. Stock's vendor kernel loads an NTX firmware item at raw sector 1030
/// and looks the pair up; libra2-ui/src/frontlight_table.rs is that item, decoded, with
/// its image and hash in the header, and this is the lookup.
///
/// **What the lookup does.** The brightness becomes a whole percent 1..=100
/// (see [`frontlight_percent`]) and the warmth becomes a position in the
/// table's eleven colour rows (see [`frontlight_colour`]). The two codes come
/// straight out of the table at that percent, interpolated linearly between
/// the two colour rows the warmth falls between. Nothing here is fitted,
/// smoothed or scaled: at a whole percent and a colour row the numbers written
/// are the numbers Kobo wrote.
///
/// **The combined ceiling is gone, and this is what retired it.**
/// FRONTLIGHT_COMBINED_MAX held `warm + cool` to 1.0 - one channel's full
/// scale - and its own comment said it was a power budget standing in for a
/// rail measurement nobody had taken. The table is that measurement, taken by
/// the people who built the board: at 50% warmth and 100% brightness stock
/// commands 1572 + 1389 = 2961 of 2047, which is 45% past the ceiling we were
/// enforcing, and it is what the shipped device does on every unit. A budget
/// that forbids the vendor's own steady state is not a budget, it is a bug,
/// and it is exactly the 30% shortfall at the top of the slider.
///
/// **What this still does not claim.** It is not a claim about LIGHT, and it
/// does not hold perceived brightness constant as warmth moves - look at the
/// table and see that stock does not either, since the pair sums to 2961 at
/// colour 5 and 1721 at colour 0. It is a claim that we now command what stock
/// commands. The one thing stock does that we do not is bump the LED
/// full-scale current at the extremes; the table carries those fields and
/// nothing reads them, because our driver takes bl-fscal-led at probe and has
/// no sysfs for it (DEVIATIONS 233).
pub fn frontlight_mix(total: f32, warmth: f32) -> (f32, f32) {
    let Some(p) = frontlight_percent(total) else {
        return (0.0, 0.0);
    };
    let colour = frontlight_colour(warmth);
    (
        row_code(&frontlight_table::WARM_CODE, colour, p) / FRONTLIGHT_CODE_MAX,
        row_code(&frontlight_table::COOL_CODE, colour, p) / FRONTLIGHT_CODE_MAX,
    )
}

/// The same lookup for ONE channel, on the row where that channel is the whole
/// light: colour 0 for the warm string alone, colour 10 for the cool one.
///
/// With a single channel bound there is no colour to ask for, but there is
/// still a curve, and it is the same curve - the end row of the same table.
/// Driving one lamp linearly while the pair follows Kobo's table would put two
/// different meanings of "20%" in one build.
pub fn frontlight_single(total: f32, warm_channel: bool) -> f32 {
    let Some(p) = frontlight_percent(total) else {
        return 0.0;
    };
    let (table, row) = if warm_channel {
        (&frontlight_table::WARM_CODE, FRONTLIGHT_WARMEST)
    } else {
        (&frontlight_table::COOL_CODE, FRONTLIGHT_COOLEST)
    };
    (table[row][p - 1] as f32) / FRONTLIGHT_CODE_MAX
}

/// The INVERSE of [`frontlight_mix`]: a pair of commanded fractions back to
/// the `(total, warmth)` the sliders draw.
///
/// **Why it is a search.** The old mapping was arithmetic, so its inverse was
/// arithmetic: total was the sum and warmth was the warm share of it. A lookup
/// table has no closed form, so this finds the point on the table nearest the
/// pair it was handed. That is not a compromise - it is the right question,
/// because the numbers it reads back have been through two roundings on the
/// way to the hardware and one on the way back, and "which (percent, colour)
/// did this come from" is exactly a nearest-point problem.
///
/// The table is piecewise linear in colour and tabulated in percent, so the
/// search is exact rather than sampled: for each percent, and each of the ten
/// segments between adjacent colour rows, the closest point on that segment is
/// a two-line projection. 1,000 segments, once, when an app hands the screen
/// back. Nothing here runs per frame.
///
/// Returns `(0.0, 0.0)` for a dark panel: both channels at zero is a real
/// state and it carries no colour, so the only honest warmth for it is zero.
pub fn frontlight_unmix(warm: f32, cool: f32) -> (f32, f32) {
    let (a, b) = (warm.max(0.0) * FRONTLIGHT_CODE_MAX, cool.max(0.0) * FRONTLIGHT_CODE_MAX);
    if a <= 0.0 && b <= 0.0 {
        return (0.0, 0.0);
    }
    let mut best = (f32::INFINITY, 1usize, 0.0f32);
    for p in 1..=frontlight_table::PERCENTS {
        for c in 0..FRONTLIGHT_COOLEST {
            let a0 = frontlight_table::WARM_CODE[c][p - 1] as f32;
            let b0 = frontlight_table::COOL_CODE[c][p - 1] as f32;
            let da = (frontlight_table::WARM_CODE[c + 1][p - 1] as f32) - a0;
            let db = (frontlight_table::COOL_CODE[c + 1][p - 1] as f32) - b0;
            let len2 = da * da + db * db;
            // A degenerate segment is a point, and the projection is 0.
            let t = if len2 > 0.0 {
                (((a - a0) * da + (b - b0) * db) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (ea, eb) = (a0 + da * t - a, b0 + db * t - b);
            let d2 = ea * ea + eb * eb;
            if d2 < best.0 {
                best = (d2, p, (c as f32) + t);
            }
        }
    }
    let (_, p, colour) = best;
    let total = (p as f32) / 100.0;
    let warmth = 1.0 - colour / (FRONTLIGHT_COOLEST as f32);
    (total.clamp(0.0, 1.0), warmth.clamp(0.0, 1.0))
}

/// The inverse of [`frontlight_single`]: one channel's fraction back to a
/// total, on that channel's own end row.
pub fn frontlight_unsingle(code: f32, warm_channel: bool) -> f32 {
    let code = code.max(0.0) * FRONTLIGHT_CODE_MAX;
    if code <= 0.0 {
        return 0.0;
    }
    let (table, row) = if warm_channel {
        (&frontlight_table::WARM_CODE, FRONTLIGHT_WARMEST)
    } else {
        (&frontlight_table::COOL_CODE, FRONTLIGHT_COOLEST)
    };
    let mut best = (f32::INFINITY, 1usize);
    for p in 1..=frontlight_table::PERCENTS {
        let d = ((table[row][p - 1] as f32) - code).abs();
        if d < best.0 {
            best = (d, p);
        }
    }
    (best.1 as f32) / 100.0
}

/// Where the two channels are. Either may be absent.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Frontlight {
    pub warm: Option<PathBuf>,
    pub cool: Option<PathBuf>,
}

impl Frontlight {
    /// True only when both channels answered. Warmth is a mix of one against
    /// the other, so with one channel it is not a control at all.
    pub fn can_warm(&self) -> bool {
        self.warm.is_some() && self.cool.is_some()
    }

    /// True when neither channel registered. That is no longer the ordinary
    /// state of the dev unit: both AW99703s bind and the panel lights
    /// (DEVIATIONS 223), so an empty frontlight means the aw99703 module was
    /// not loaded before the launcher looked.
    pub fn is_empty(&self) -> bool {
        self.warm.is_none() && self.cool.is_none()
    }
}

/// Find the two channels BY NAME.
///
/// By name, and never by enumeration order. [`backlights`] returns whatever
/// the sorted directory listing gives, and a probe-order change, a driver that
/// renames its devices, or any third backlight device appearing would silently
/// swap warm for cool: the reader would drag warmth towards amber and get the
/// blue channel instead. The names are the i2c bus and address, both fixed by
/// the device tree, so they are the stable thing to match on.
///
/// A channel counts as present only when it carries max_brightness, the same
/// test [`backlights`] uses. Both channels report 2047 on this device, but
/// nothing here assumes that: every write scales against the device's own max.
pub fn frontlight(root: &Path) -> Frontlight {
    let present = |name: &str| {
        let dir = root.join(name);
        if dir.join("max_brightness").exists() {
            Some(dir)
        } else {
            None
        }
    };
    Frontlight { warm: present(FRONTLIGHT_WARM), cool: present(FRONTLIGHT_COOL) }
}

/// What one apply actually did, so the caller can log what the hardware took
/// rather than what the slider said.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FrontlightWrite {
    /// The raw value written to the warm channel, if it is there and took it.
    pub warm: Option<i64>,
    pub cool: Option<i64>,
    /// True when warm was written first. See [`warm_goes_first`].
    pub warm_first: bool,
    /// Every channel that refused, in its own words. Never swallowed: a
    /// frontlight that stops answering is something the reader can see.
    pub errors: Vec<String>,
}

/// Which channel to write first: the one that is going DOWN.
///
/// Two writes are not simultaneous. Raise warm before lowering cool and the
/// shared rail carries the sum of the old cool and the new warm for as long as
/// the second write takes. Lowering first can only ever undershoot, which is a
/// flicker at worst.
///
/// The combined ceiling this rule was written under is gone: Kobo's own table
/// commands 2961 of 2047 across the pair at 50% warmth and full brightness, so
/// a budget of one channel's full scale was never the vendor's (see
/// [`frontlight_mix`]). The ORDER survives it, and on its own merits. Nobody
/// has put a meter on reg_bl with both chips lit, the peak the rail sees is
/// still worth not inflating for the length of a sysfs write, and writing the
/// falling channel first costs nothing.
pub fn warm_goes_first(now_warm: f32, want_warm: f32) -> bool {
    want_warm < now_warm
}

/// Drive the frontlight, and report what happened.
///
/// With both channels this is [`frontlight_mix`]. With ONE channel there is no
/// mix to make, so that channel takes the whole `total`: brightness still
/// means brightness, and warmth means nothing - which the caller is expected
/// to say out loud rather than quietly dropping. With neither channel nothing
/// is written at all. None of those three cases panics: this crate builds
/// `panic = "abort"` and the launcher is init's respawn target, so a panic
/// here is a device that stops answering.
pub fn set_frontlight(fl: &Frontlight, total: f32, warmth: f32) -> FrontlightWrite {
    let mut out = FrontlightWrite::default();

    let (want_warm, want_cool) = match (&fl.warm, &fl.cool) {
        (Some(_), Some(_)) => frontlight_mix(total, warmth),
        // One lamp, and the reader's brightness is the whole of it - on that
        // channel's own end row of the same table, so 20% means one thing in
        // this build rather than two.
        (Some(_), None) => (frontlight_single(total, true), 0.0),
        (None, Some(_)) => (0.0, frontlight_single(total, false)),
        (None, None) => return out,
    };

    /// One channel, written or refused. Returns the raw value that reached the
    /// hardware and, if it did not, the reason in full.
    fn drive(dir: &Option<PathBuf>, fraction: f32) -> (Option<i64>, Option<String>) {
        match dir {
            None => (None, None),
            Some(dir) => match set_backlight(dir, fraction) {
                Ok(v) => (Some(v), None),
                Err(e) => (None, Some(format!("{}: {e}", dir.display()))),
            },
        }
    }

    let now_warm = fl.warm.as_deref().and_then(backlight_level).unwrap_or(0.0);
    out.warm_first = warm_goes_first(now_warm, want_warm);

    if out.warm_first {
        let (v, e) = drive(&fl.warm, want_warm);
        out.warm = v;
        out.errors.extend(e);
        let (v, e) = drive(&fl.cool, want_cool);
        out.cool = v;
        out.errors.extend(e);
    } else {
        let (v, e) = drive(&fl.cool, want_cool);
        out.cool = v;
        out.errors.extend(e);
        let (v, e) = drive(&fl.warm, want_warm);
        out.warm = v;
        out.errors.extend(e);
    }
    out
}

/// Read the frontlight back off the hardware as the pair the UI draws:
/// `(total, warmth)`.
///
/// The INVERSE of [`set_frontlight`], and it has to stay that way. The total is
/// what the two channels are commanding between them and the warmth is the warm
/// channel's share of it, so a panel someone left warm and dim comes back as
/// warm and dim rather than as the .slint defaults. The round trip is proved
/// against real writes and real reads in this file's tests, not asserted here.
///
/// **Why this is a shared question and not just ours.** KOReader drives these
/// same two directories, and it is now pointed at the SAME table through patch
/// 0008's table arrangement in sysfs_light.lua, so its 0..100 slider and this
/// lookup put the same codes on the same channels. Two writers agreeing about
/// what a percentage means is what makes reading the panel back after an app
/// worth anything at all. If either mapping moves, this round trip is where it
/// shows up.
///
/// **What it cannot recover.** A dark panel carries no colour: both channels at
/// zero is a real state, and the only honest warmth for it is zero. So the
/// launcher reads the panel back when an app hands the screen over, not on
/// every repaint, because the off switch holds the reader's level and warmth in
/// the UI while commanding the hardware to zero.
pub fn frontlight_adopt(fl: &Frontlight) -> (f32, f32) {
    let warm = fl.warm.as_deref().and_then(backlight_level);
    let cool = fl.cool.as_deref().and_then(backlight_level);
    match (warm, cool) {
        (Some(w), Some(c)) => frontlight_unmix(w, c),
        // One lamp. Its whole output is the total, and every photon on the
        // panel really is coming from that channel, so the warm share is 1 or 0
        // as a fact rather than as a default.
        (Some(w), None) => (frontlight_unsingle(w, true), 1.0),
        (None, Some(c)) => (frontlight_unsingle(c, false), 0.0),
        (None, None) => (0.0, 0.0),
    }
}

// ----------------------------------------------------------------- the radio
//
// NOTHING. Round 9d moved the radio out of this file entirely.
//
// There used to be three radio readers here - wireless_iface, set_iface_up and
// wifi_text - and every one of them existed because there was no
// wpa_supplicant control socket the launcher was allowed to assume. So the
// page said "Connected" from a carrier bit, and the switch brought an
// interface up by writing IFF_UP back into its flags word, which associates
// with nothing and could not honestly claim to.
//
// /usr/sbin/libra2-wifi is that socket now (docs/apps.md section 11), and it
// answers the questions properly: which networks are in range, which the card
// remembers, what the supplicant's own state word is, and what went wrong when
// something did. Keeping the sysfs readers beside it would leave two
// authorities on what the radio is doing, which is the one thing this UI's
// rules do not allow - so they are deleted rather than left for a caller to
// pick the wrong one. See libra2-launcher/src/wifi.rs.
//
// iface_flags moved down beside its one remaining caller, the About page's
// login line: an interface flags word is not a radio reading.

// ------------------------------------------------------------ the USB lifeline

/// The interface flags word, from the hex `flags` attribute.
pub fn iface_flags(dir: &Path) -> Option<u32> {
    let raw = attr(dir, "flags")?;
    let hex = raw.strip_prefix("0x").unwrap_or(&raw);
    u32::from_str_radix(hex, 16).ok()
}

/// IFF_UP, from `include/uapi/linux/if.h`.
pub const IFF_UP: u32 = 0x1;

/// The USB gadget interface on a board this build has no profile for.
///
/// S30libra2-usbnet loads the gadget stack, gives this interface
/// USB_NET_ADDR from layout.conf and leases the host its side, and dropbear
/// listens on it. With no wpa_supplicant.conf on the card - the state a
/// device ships in - it is the only way into the machine.
///
/// PREFER [`usb_iface`]. This name was the answer everywhere until the
/// reMarkable 2, which brings up usb0 and usb1 and answers on usb1; the
/// interface is a profile fact now (`DeviceProfile::usb_gadget_iface`) and
/// this is only what is left when there is no profile at all.
pub const USB_IFACE: &str = "usb0";

/// This board's USB gadget interface, from its profile.
///
/// One question, one authority: `inkhub-platform`'s profile carries the
/// name and everything that asks - the About login line, Device
/// information's SSH row, the cable watcher in the share helpers - asks
/// here. [`USB_IFACE`] is the fallback for a board with no profile, which
/// is a board this build was never told about rather than a board with no
/// gadget.
pub fn usb_iface() -> &'static str {
    crate::platform::current().map_or(USB_IFACE, |p| p.usb_gadget_iface)
}

/// The IPv4 address `iface` actually holds, or None.
///
/// This is the one reader in this file that does not come out of /sys, and
/// that is not an oversight. `/sys/class/net/<iface>/` carries the MAC, the
/// flags, the carrier and the MTU, and no IPv4 address at all: the kernel
/// answers that question over netlink or through SIOCGIFADDR. SIOCGIFADDR is
/// what busybox `ifconfig` asks on this very rootfs, so it is the same
/// question of the same kernel, and it is a smaller dependency than netlink.
/// The interface's PRESENCE and STATE still come from /sys, like everything
/// else here; only the four octets come from the ioctl.
///
/// What layout.conf holds (USB_NET_ADDR) is deliberately NOT a fallback. That
/// value is what the boot script tried to set. If the gadget never enumerated,
/// or ifconfig failed, printing it would send the reader to an address nothing
/// is listening on - which is worse than saying we do not know.
#[cfg(target_os = "linux")]
pub fn ipv4_addr(iface: &str) -> Option<String> {
    // include/uapi/linux/sockios.h. Written out rather than taken from the
    // libc crate so that this file compiles unchanged on the machine the unit
    // tests run on, whatever that machine is.
    const SIOCGIFADDR: libc::c_ulong = 0x8915;

    // struct ifreq: 16 bytes of interface name, then a union whose largest
    // member is 16 bytes. The tail is oversized on purpose - the kernel copies
    // its own sizeof in and out, so a larger buffer is safe where a smaller
    // one would not be - and libc::ifreq is not used because its shape differs
    // by platform.
    #[repr(C)]
    struct IfReq {
        name: [libc::c_char; libc::IF_NAMESIZE],
        addr: [u8; 24],
    }

    // The name has to fit with room for the NUL the kernel expects.
    let bytes = iface.as_bytes();
    if bytes.is_empty() || bytes.len() >= libc::IF_NAMESIZE {
        return None;
    }

    let mut req = IfReq { name: [0; libc::IF_NAMESIZE], addr: [0; 24] };
    for (slot, b) in req.name.iter_mut().zip(bytes) {
        *slot = *b as libc::c_char;
    }

    // SOCK_DGRAM on AF_INET: the socket is only a handle to ask the ioctl
    // through, and nothing is ever sent on it.
    let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM, 0) };
    if fd < 0 {
        return None;
    }
    let rc = unsafe { libc::ioctl(fd, SIOCGIFADDR as _, &mut req) };
    unsafe { libc::close(fd) };
    if rc < 0 {
        // ENODEV (no such interface) and EADDRNOTAVAIL (up, but nothing has
        // given it an address) both land here, and neither is an error worth
        // shouting about: they are the two ordinary "we do not know yet"
        // answers, and the caller turns them into words.
        return None;
    }

    // struct sockaddr_in: 2 bytes of family, 2 of port, then the address in
    // network order. Anything that is not AF_INET is not ours to print.
    let family = u16::from_ne_bytes([req.addr[0], req.addr[1]]);
    if family != libc::AF_INET as u16 {
        return None;
    }
    Some(format!("{}.{}.{}.{}", req.addr[4], req.addr[5], req.addr[6], req.addr[7]))
}

/// The same question on a machine that is not the device.
///
/// SIOCGIFADDR's request number above is Linux's, and this function has
/// exactly one caller in production: a launcher running on the Libra 2. On any
/// other platform - in practice, a workstation running `cargo test` - that
/// number means something else or nothing at all, so this answers None rather
/// than issuing it and reading whatever comes back.
#[cfg(not(target_os = "linux"))]
pub fn ipv4_addr(_iface: &str) -> Option<String> {
    None
}

/// What the About screen prints where the SSH address goes.
///
/// `addr` is the address lookup, passed in rather than called directly, for
/// the same reason every other reader here takes its root directory: it is
/// what lets the tests below drive all four outcomes on a machine with no
/// Kobo attached. On the device the caller passes [`ipv4_addr`].
///
/// The four answers are the whole truth this can tell, in order:
///   - there is no usb0 at all, so the gadget did not come up this boot;
///   - it is there but down;
///   - it is up but nothing has given it an address;
///   - it is up and this is the address, so this is the login that works.
///
/// Round 6c made this the ONLY place the address appears anywhere. The boot
/// splash used to print it, and the splash is gone: fbink draws in the
/// framebuffer's native landscape orientation while the launcher renders
/// portrait, so every boot flashed a sideways frame before the UI arrived.
pub fn usb_ssh_text(net_root: &Path, iface: &str, addr: impl Fn(&str) -> Option<String>) -> String {
    let dir = net_root.join(iface);
    if !dir.exists() {
        return format!("no {iface}");
    }
    if !iface_flags(&dir).map(|f| f & IFF_UP != 0).unwrap_or(false) {
        return format!("{iface} is down");
    }
    match addr(iface) {
        Some(ip) => format!("root@{ip}"),
        None => format!("{iface} has no address"),
    }
}

// ------------------------------------------------------------- the filesystems

/// The three numbers a storage page needs, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FsUsage {
    pub total: u64,
    /// Free to an unprivileged writer, which is the number a reader cares
    /// about. On FAT it equals the free count.
    pub avail: u64,
    pub used: u64,
}

impl FsUsage {
    /// 0.0..=1.0, for the bar on the storage page.
    pub fn used_fraction(&self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        (self.used as f64 / self.total as f64).clamp(0.0, 1.0) as f32
    }
}

/// statvfs, with the block arithmetic done once and in one place.
pub fn usage(path: &str) -> io::Result<FsUsage> {
    let c = std::ffi::CString::new(path)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    // SAFETY: c is a NUL-terminated path that outlives the call, and buf is a
    // correctly sized, zeroed statvfs which the call fills.
    let stat = unsafe {
        let mut buf: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c.as_ptr(), &mut buf) != 0 {
            return Err(io::Error::last_os_error());
        }
        buf
    };
    // f_frsize is the fragment size and is what f_blocks counts in; f_bsize is
    // the preferred IO size and is NOT the same thing on every filesystem.
    // u64::from rather than `as u64` because fsblkcnt_t is 32-bit on armv7 and
    // 64-bit on the x86_64 host that runs the tests.
    let frsize = u64::from(stat.f_frsize);
    let total = u64::from(stat.f_blocks) * frsize;
    let avail = u64::from(stat.f_bavail) * frsize;
    let free = u64::from(stat.f_bfree) * frsize;
    Ok(FsUsage { total, avail, used: total.saturating_sub(free) })
}

/// Is `target` a mount point, according to /proc/mounts?
///
/// Pure, so the parsing is tested rather than assumed. This exists because
/// statvfs on an unmounted /mnt/onboard succeeds and quietly returns the
/// ROOTFS numbers - the exact silent fallback this project refuses. The FAT
/// partition is mounted by S00libra2-logs at boot and that script has a path
/// where it fails and carries on.
pub fn is_mounted(proc_mounts: &str, target: &str) -> bool {
    proc_mounts
        .lines()
        .filter_map(|l| l.split_whitespace().nth(1))
        .any(|m| m == target)
}

/// Decimal GB, which is how the card was sold and how the mockups read.
/// Below a gigabyte the number would round to nothing useful, so it switches
/// to MB rather than printing "0.0 GB".
pub fn fmt_size(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1_000_000_000.0)
    } else {
        format!("{} MB", bytes / 1_000_000)
    }
}

// ---------------------------------------------------------------- the serial

/// Pull the serial out of the raw serial sector.
///
/// The sector holds `SN-` followed by the serial in ASCII and then NULs;
/// U-Boot's own reader looks for exactly that prefix and hands out the rest
/// (`_load_ntx_sn`, ntx_comm.c:1008-1072). Verified against this project's own
/// card backup: sector 1 reads `S N - N 4 1 8 2 B 7 0 7 7 8 3 6 \0`.
///
/// No prefix means no serial. It does NOT mean "make one up".
pub fn serial_from_sector(sector: &[u8]) -> Option<String> {
    let rest = sector.strip_prefix(b"SN-")?;
    let end = rest.iter().position(|b| !b.is_ascii_graphic()).unwrap_or(rest.len());
    let s = std::str::from_utf8(&rest[..end]).ok()?;
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

/// Read the serial sector off the raw card. Root only, which the launcher is.
pub fn read_serial(card: &Path) -> io::Result<String> {
    let mut f = std::fs::File::open(card)?;
    f.seek(SeekFrom::Start(SERIAL_OFFSET))?;
    let mut sector = [0u8; 512];
    f.read_exact(&mut sector)?;
    serial_from_sector(&sector).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("no SN- prefix at offset {SERIAL_OFFSET:#x} of {}", card.display()),
        )
    })
}

/// The masking character.
///
/// U+2022 BULLET, and the reason it is not U+25CF is worth keeping.
///
/// A glyph reaches the panel only if TWO things hold: the build embeds the
/// character for the software renderer, and the font has a glyph for it. This
/// was U+25CF BLACK CIRCLE, picked because the compiler chains it into the
/// default embedded set alongside a-z, A-Z, 0-9, a punctuation list and
/// U+2026 (i-slint-compiler-1.17.1/passes/embed_glyphs.rs:128-136). That much
/// was correct.
///
/// But none of the three fonts this project ships HAS U+25CF. Not
/// NotoSans-Regular, not NotoSerif-Regular, not NotoSerifDisplay-Regular,
/// confirmed by parsing their cmap tables after the About screen rendered the
/// serial with six characters simply missing. The old comment reasoned about
/// embedding and never checked drawability, so it rejected the bullet for
/// exactly the failure the circle then had.
///
/// U+2022 is in all three fonts. It is NOT in the compiler's default set, so
/// ui/app.slint declares it in a hidden literal, the same way it declares the
/// middle dot the build label needs.
pub const MASK: char = '\u{2022}';

/// Show the leading characters, hide the rest, exactly as the About mockup
/// does (tools/mockup-nickel.py:722 shows 7 then masks 6 of a 13-character
/// serial). The serial identifies the reader's device; the log and the glass
/// only ever see this form.
pub fn mask_serial(serial: &str) -> String {
    let n = serial.chars().count();
    let show = if n <= 4 { 0 } else { std::cmp::min(7, n - 1) };
    let mut out: String = serial.chars().take(show).collect();
    for _ in show..n {
        out.push(MASK);
    }
    out
}

/// The Serial row's two faces, and which one the glass is showing.
///
/// The row is a tap target now. A device you are holding should be able to
/// tell you what its serial is - it is what the support form, the warranty
/// claim and the side of the box all ask for - and until this it could not:
/// the page showed seven characters and six bullets and there was no way past
/// them. What it must NOT do is show the whole thing by default, because the
/// settings page is the page people photograph, and a serial in the shot goes
/// wherever the shot goes.
///
/// So the whole value lives HERE and never becomes a UI property at all. The
/// one string the UI holds is whatever this says to show: the masked form
/// until a finger asks otherwise, and the masked form again the moment the
/// reader leaves the page, so every visit opens the same safe way. The log and
/// the preferences file never see this type - they call [`mask_serial`]
/// directly - so there is no path at all by which the whole serial reaches a
/// file or a console.
pub struct SerialGlass {
    full: String,
    revealed: bool,
}

impl SerialGlass {
    /// Masked, always. The default view is the one that gives nothing away.
    pub fn new(full: impl Into<String>) -> Self {
        Self { full: full.into(), revealed: false }
    }

    /// What the row draws now.
    pub fn shown(&self) -> String {
        if self.revealed {
            self.full.clone()
        } else {
            self.masked()
        }
    }

    /// The form the log and anything written to disk keep, whatever the row
    /// happens to be showing.
    pub fn masked(&self) -> String {
        mask_serial(&self.full)
    }

    /// A tap on the row: show the whole thing, or put it away again. Returns
    /// what the row draws now.
    pub fn tapped(&mut self) -> String {
        self.revealed = !self.revealed;
        self.shown()
    }

    /// The reader has left the page. Masked afterwards whatever it was left
    /// in, which is what makes the next visit open like the first one.
    pub fn left(&mut self) -> String {
        self.revealed = false;
        self.shown()
    }
}

/// The screen the Serial row is on.
///
/// Named here, beside the state it governs, rather than typed into the loop
/// that watches navigation, so the rule and the row cannot drift apart.
pub const SERIAL_SCREEN: &str = "device";

/// Has the reader just left the page the Serial row is on?
///
/// Asked in ONE place - the navigation check in main.rs that the login page
/// and the search board already close themselves from - rather than in each
/// route that might be the one somebody forgot. The navigation bar sits over
/// every screen and sets the screen name and nothing else, so a re-mask
/// written into the page's own back chevron would miss it.
pub fn serial_page_left(from: &str, to: &str) -> bool {
    from == SERIAL_SCREEN && to != SERIAL_SCREEN
}

// ----------------------------------------------------------------- the clock

/// Days from 1970-01-01 to a civil date, by Howard Hinnant's `days_from_civil`
/// (the algorithm behind std::chrono's civil calendar). Valid for any date in
/// the proleptic Gregorian calendar, which is more than a build stamp needs.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Parse the build stamp the p1 image writes, `2026-08-31T22:34:11Z`, into
/// seconds since the epoch. Strict: anything else returns None, because this
/// value is used as a trust boundary and a sloppy parse would widen it.
pub fn epoch_from_iso8601(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' || b[19] != b'Z' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> { s.get(r)?.parse().ok() };
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    Some(days_from_civil(y, mo, d) * 86_400 + h * 3_600 + mi * 60 + sec)
}

/// The status bar clock, or None when there is no clock worth showing.
///
/// This device has no wall-clock source it can trust at boot. Its only
/// always-on RTC is the SNVS, which round 2b measured as running its own epoch
/// counting from power-on rather than wall time (docs/plans/round-2b.md, Addendum B point 3),
/// and the BD71828 RTC that does track wall time is a module
/// (CONFIG_RTC_DRV_BD70528=m, mainline/config/libra2.fragment:69) that nothing
/// guarantees is loaded before userspace starts. There is no network to ask.
///
/// So the clock is trusted only when it is LATER than the moment this image
/// was built: an image cannot legitimately be running before it existed, and
/// an SNVS-seeded clock reading 1970-plus-uptime fails that test every time.
/// A missing build stamp is also untrusted - it removes the only check we have.
///
/// THAT RULE NOW LIVES IN libra2-ui/src/clock.rs, as `clock::trusted`, and this asks it
/// rather than keeping a second copy. Round 9a gave the launcher a zone table
/// and a Date and time page, so the same question is now asked by the top bar
/// as well as by this line, and two functions answering it is two answers.
///
/// The time here is UTC and says so, rather than being presented as local.
/// This is the WEATHER's "as of" line, which reports when a fetch happened
/// rather than what time it is where the reader is standing; the top bar's
/// clock takes the reader's chosen zone (clock::bar_text). build_label() in
/// main.rs labels the build stamp the same way, for the same reason.
pub fn clock_text(now: i64, built: Option<i64>) -> Option<String> {
    if !crate::clock::trusted(now, built) {
        return None;
    }
    let secs_of_day = now.rem_euclid(86_400);
    Some(format!("{}:{:02} UTC", secs_of_day / 3_600, (secs_of_day % 3_600) / 60))
}

// ------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch directory to hang a fake /sys off. No tempfile dependency:
    /// this crate's dependency list is deliberately short and a test helper is
    /// not a reason to grow it.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir()
                .join(format!("libra2-launcher2-{}-{}", std::process::id(), name));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).expect("scratch dir");
            Scratch(p)
        }
        fn node(&self, name: &str, attrs: &[(&str, &str)]) -> PathBuf {
            let d = self.0.join(name);
            std::fs::create_dir_all(&d).expect("node dir");
            for (k, v) in attrs {
                std::fs::write(d.join(k), format!("{v}\n")).expect("attr");
            }
            d
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The real curve out of mainline/dts/imx6sll-kobo-libra2.dts, packed the
    /// way the kernel publishes it under /proc/device-tree: big-endian u32
    /// cells, voltage then percent.
    fn real_ocv_table() -> Vec<(i64, i32)> {
        vec![
            (4_200_000, 100), (4_166_349, 99), (4_114_949, 95), (4_072_016, 90),
            (4_031_575, 85), (3_995_353, 80), (3_963_956, 75), (3_935_650, 70),
            (3_910_161, 65), (3_883_395, 60), (3_845_310, 55), (3_817_535, 50),
            (3_801_354, 45), (3_789_708, 40), (3_781_393, 35), (3_774_994, 30),
            (3_765_230, 25), (3_749_035, 20), (3_726_707, 15), (3_699_147, 10),
            (3_671_953, 5), (3_607_301, 0),
        ]
    }

    fn pack_ocv(table: &[(i64, i32)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (v, p) in table {
            out.extend_from_slice(&(*v as u32).to_be_bytes());
            out.extend_from_slice(&(*p as u32).to_be_bytes());
        }
        out
    }

    #[test]
    fn the_device_tree_curve_reads_back_as_pairs() {
        let s = Scratch::new("ocv");
        let path = s.0.join("ocv-capacity-table-0");
        std::fs::write(&path, pack_ocv(&real_ocv_table())).expect("write");
        let got = read_ocv_table(&path).expect("a curve");
        assert_eq!(got.len(), 22);
        assert_eq!(got[0], (4_200_000, 100));
        assert_eq!(got[21], (3_607_301, 0));
    }

    #[test]
    fn a_malformed_curve_is_refused_rather_than_half_read() {
        // Half a pair is not a curve. Reading it would produce a percentage
        // from arithmetic on a truncated table, which is worse than none.
        let s = Scratch::new("ocv-bad");
        let path = s.0.join("ocv-capacity-table-0");
        std::fs::write(&path, [0u8; 12]).expect("write");
        assert_eq!(read_ocv_table(&path), None);
        assert_eq!(read_ocv_table(&s.0.join("nothing-here")), None);
    }

    #[test]
    fn voltage_becomes_a_percentage_on_the_real_curve() {
        let t = real_ocv_table();
        // Exactly on a boundary: the row's own percentage, not an average of
        // its neighbours.
        assert_eq!(ocv_capacity(&t, 4_200_000), Some(100));
        assert_eq!(ocv_capacity(&t, 3_883_395), Some(60));
        assert_eq!(ocv_capacity(&t, 3_607_301), Some(0));

        // Above the top of the table and below the bottom. A freshly charged
        // cell really does sit above 4.2 V for a while; neither end is an
        // error, and neither may wrap round.
        assert_eq!(ocv_capacity(&t, 4_350_000), Some(100));
        assert_eq!(ocv_capacity(&t, 3_000_000), Some(0));

        // Interpolated, not snapped: the midpoint of the 95 and 90 rows must
        // come out in the middle rather than at either end. 92 rather than 93
        // because the two voltages sum to an odd number, so the integer
        // midpoint is half a microvolt below the true one.
        let mid_95_90 = (4_114_949 + 4_072_016) / 2;
        assert_eq!(ocv_capacity(&t, mid_95_90), Some(92));
        // The reading the owner photographed on the device.
        assert_eq!(ocv_capacity(&t, 4_187_000), Some(100));
        // A quarter of the way down the 90-to-85 step.
        let q = 4_031_575 + (4_072_016 - 4_031_575) / 4;
        assert_eq!(ocv_capacity(&t, q), Some(86));

        // A table with nothing to interpolate between is not a curve.
        assert_eq!(ocv_capacity(&[], 4_000_000), None);
        assert_eq!(ocv_capacity(&[(4_200_000, 100)], 4_000_000), None);
    }

    #[test]
    fn the_pack_on_this_device_gets_a_gauge_from_its_voltage() {
        // THE FAULT THIS FIXES. bd71828_bat on the Libra 2 reports status,
        // present, health, voltage_now, current_*, temp and technology, and no
        // percentage of any kind. So the status bar drew no battery at all,
        // correctly, and the device had no gauge on it.
        let s = Scratch::new("battery-noc");
        let curve = s.0.join("ocv-capacity-table-0");
        std::fs::write(&curve, pack_ocv(&real_ocv_table())).expect("write");
        s.node("bd71828_bat", &[
            ("type", "Battery"),
            ("status", "Full"),
            ("present", "1"),
            ("health", "Good"),
            ("voltage_now", "4187000"),
            ("current_now", "0"),
        ]);
        let (_, b) = find_battery_with_curve(&s.0, &curve).expect("a battery");
        assert_eq!(b.capacity, Some(100));
        assert!(b.derived, "it came from the curve, and the UI is entitled to know");
        assert_eq!(b.voltage_now, Some(4_187_000));
    }

    #[test]
    fn displayed_full_charge_uses_the_controller_and_releases_on_unplug() {
        let mut b = Battery { capacity: Some(98), status: Some("Full".into()), ..Battery::default() };
        assert_eq!(b.display_capacity(), Some(100));
        assert_eq!(b.capacity, Some(98), "raw estimate remains available");
        for status in ["Charging", "Discharging", "Not charging", "Unknown"] {
            b.status = Some(status.into());
            assert_eq!(b.display_capacity(), Some(98), "{status} must not imply completion");
        }
        b.capacity = None;
        assert_eq!(b.display_capacity(), None);
        b.status = Some("Full".into());
        assert_eq!(b.display_capacity(), Some(100));
        b.status = None;
        assert_eq!(b.display_capacity(), None);
    }

    #[test]
    fn a_driver_that_reports_capacity_is_believed_over_the_curve() {
        // The curve is a fallback, not a replacement. A driver with a real
        // coulomb counter knows better than an open-circuit estimate taken
        // under load.
        let s = Scratch::new("battery-cap");
        let curve = s.0.join("ocv-capacity-table-0");
        std::fs::write(&curve, pack_ocv(&real_ocv_table())).expect("write");
        s.node("bd71828_bat", &[
            ("type", "Battery"),
            ("capacity", "41"),
            ("voltage_now", "4187000"),
        ]);
        let (_, b) = find_battery_with_curve(&s.0, &curve).expect("a battery");
        assert_eq!(b.capacity, Some(41));
        assert!(!b.derived);
    }

    #[test]
    fn no_voltage_and_no_capacity_is_still_no_gauge() {
        // The rule that must survive all of this: no reading means no reading.
        // A zero here would draw a flat battery on a device that is simply not
        // reporting one.
        let s = Scratch::new("battery-none");
        let curve = s.0.join("ocv-capacity-table-0");
        std::fs::write(&curve, pack_ocv(&real_ocv_table())).expect("write");
        s.node("bd71828_bat", &[("type", "Battery"), ("status", "Unknown")]);
        let (_, b) = find_battery_with_curve(&s.0, &curve).expect("a battery");
        assert_eq!(b.capacity, None);
        assert!(!b.derived);
    }

    #[test]
    fn ricoh_uses_its_own_gauge_and_skips_the_charger_alias() {
        let s = Scratch::new("ricoh");
        let curve = s.0.join("curve");
        std::fs::write(&curve, pack_ocv(&real_ocv_table())).unwrap();
        s.node("mc13892_charger", &[("type", "Battery"), ("capacity", "99")]);
        assert!(find_battery_with_curve(&s.0, &curve).is_none());
        let pack = s.node("rn5t618-battery", &[("type", "Battery"), ("voltage_now", "4152600")]);
        assert_eq!(find_battery_with_curve(&s.0, &curve).unwrap().1.capacity, None);
        std::fs::write(pack.join("capacity"), "98").unwrap();
        assert_eq!(find_battery_with_curve(&s.0, &curve).unwrap().1.capacity, Some(98));
    }

    #[test]
    fn battery_is_found_by_type_not_by_name() {
        let s = Scratch::new("battery");
        // Named as mainline's bd71828 driver names them, and deliberately in
        // an order where the mains node sorts first.
        s.node("bd71828_ac", &[("type", "Mains"), ("online", "1")]);
        s.node("bd71828_bat", &[
            ("type", "Battery"),
            ("capacity", "72"),
            ("status", "Discharging"),
            ("charge_now", "1800000"),
            ("current_now", "-200000"),
        ]);
        let (dir, b) = find_battery(&s.0).expect("a battery");
        assert!(dir.ends_with("bd71828_bat"));
        assert_eq!(b.capacity, Some(72));
        assert_eq!(b.status.as_deref(), Some("Discharging"));
        assert_eq!(b.current_now, Some(-200_000));
        assert_eq!(b.charge_full, None, "no gauge, no learned capacity");
        assert_eq!(b.time_to_empty, None, "and no estimate of its own");
    }

    #[test]
    fn the_gauge_fields_of_patch_0045_are_read_when_they_are_there() {
        let s = Scratch::new("battery-gauge");
        s.node("bd71828_bat", &[
            ("type", "Battery"),
            ("capacity", "55"),
            ("status", "Discharging"),
            ("charge_now", "1400000"),
            ("charge_full", "1612000"),
            ("current_now", "-100000"),
            ("time_to_empty_avg", "7200"),
        ]);
        let (_, b) = find_battery(&s.0).expect("a battery");
        assert_eq!(b.charge_full, Some(1_612_000));
        assert_eq!(b.time_to_empty, Some(7_200));
    }

    /// THE THREE CASES OF THE RUNTIME ESTIMATE, one per board shape.
    ///
    /// The average where there is one, the instantaneous reading where
    /// there is not, and nothing when neither is published. The middle
    /// case is the reMarkable 2: max77818_battery carries
    /// `time_to_empty_now` and no average at all, so before round 7 the
    /// Estimated row could not have been filled even with the literal
    /// above it taken away.
    #[test]
    fn the_estimate_prefers_the_average_and_falls_back_to_the_instant_one() {
        let s = Scratch::new("battery-estimate");
        // Both there: the average wins, and by enough that a mistake shows.
        s.node("both", &[
            ("type", "Battery"), ("capacity", "80"), ("status", "Discharging"),
            ("time_to_empty_avg", "7200"), ("time_to_empty_now", "3600"),
        ]);
        let (_, b) = find_battery(&s.0).expect("a battery");
        assert_eq!(b.time_to_empty, Some(7_200), "the ten-minute average is preferred");

        // The reMarkable 2's pack: no average, so the instantaneous one.
        let s = Scratch::new("battery-estimate-now");
        s.node("max77818_battery", &[
            ("type", "Battery"), ("capacity", "100"), ("status", "Discharging"),
            ("current_now", "-215000"), ("voltage_now", "4399062"),
            ("time_to_empty_now", "368634"),
        ]);
        let (dir, b) = find_battery(&s.0).expect("a battery");
        assert!(dir.ends_with("max77818_battery"));
        assert_eq!(b.time_to_empty, Some(368_634));
        assert_eq!(runtime_text(&b), "about 4 days",
            "and the row is filled from it rather than reading Not measured");

        // Neither: no estimate, and no guess made from one.
        let s = Scratch::new("battery-estimate-none");
        s.node("bd71828_bat", &[
            ("type", "Battery"), ("capacity", "60"), ("status", "Discharging"),
        ]);
        let (_, b) = find_battery(&s.0).expect("a battery");
        assert_eq!(b.time_to_empty, None);
        assert_eq!(runtime_text(&b), "discharging",
            "with no estimate and no charge or current, the pack's own word");
    }

    #[test]
    fn the_drivers_own_estimate_beats_the_quotient() {
        // charge_now / current_now says 14 hours; the driver, averaging the
        // current over ten minutes, says two. The driver's is what is shown.
        let b = Battery {
            capacity: Some(55),
            status: Some("Discharging".into()),
            charge_now: Some(1_400_000),
            current_now: Some(-100_000),
            time_to_empty: Some(7_200),
            ..Battery::default()
        };
        assert_eq!(runtime_text(&b), "about 2 hours");
        assert_ne!(runtime_text(&b), "about 14 hours");

        let without = Battery { time_to_empty: None, ..b };
        assert_eq!(runtime_text(&without), "about 14 hours");

        let charging = Battery {
            status: Some("Charging".into()),
            time_to_empty: Some(7_200),
            ..Battery::default()
        };
        assert_eq!(runtime_text(&charging), "charging", "an estimate is only for a discharging pack");
    }

    #[test]
    fn no_battery_node_is_none_not_zero() {
        let s = Scratch::new("nobattery");
        s.node("bd71828_ac", &[("type", "Mains")]);
        assert!(find_battery(&s.0).is_none());
    }

    #[test]
    fn runtime_is_an_estimate_only_when_the_gauge_gives_one() {
        // 1.8 Ah left at 200 mA = 9 hours. Negative current, as a discharging
        // driver may report it.
        let discharging = Battery {
            capacity: Some(72),
            status: Some("Discharging".into()),
            charge_now: Some(1_800_000),
            current_now: Some(-200_000),
            ..Battery::default()
        };
        assert_eq!(runtime_text(&discharging), "about 9 hours");

        // Same pack, no coulomb counter: say what it is doing, do not guess.
        let bare = Battery {
            capacity: Some(72),
            status: Some("Discharging".into()),
            ..Battery::default()
        };
        assert_eq!(runtime_text(&bare), "discharging");

        let full = Battery { status: Some("Full".into()), ..Battery::default() };
        assert_eq!(runtime_text(&full), "full");

        assert_eq!(runtime_text(&Battery::default()), "no battery data");
    }

    #[test]
    fn long_estimates_read_in_days() {
        let b = Battery {
            status: Some("Discharging".into()),
            charge_now: Some(1_800_000),
            current_now: Some(8_000),
            ..Battery::default()
        };
        // 225 hours.
        assert_eq!(runtime_text(&b), "about 9 days");
    }

    #[test]
    fn an_empty_backlight_class_finds_nothing() {
        // The unloaded-module case: nothing has registered under the class
        // at all (DEVIATIONS 223).
        let s = Scratch::new("nobacklight");
        assert!(backlights(&s.0).is_empty());
    }

    #[test]
    fn backlight_reads_and_scales_against_its_own_max() {
        let s = Scratch::new("backlight");
        let d = s.node("aw99703-1", &[("max_brightness", "255"), ("brightness", "64")]);
        assert_eq!(backlights(&s.0), vec![d.clone()]);
        let level = backlight_level(&d).expect("a level");
        assert!((level - 64.0 / 255.0).abs() < 1e-6, "{level}");

        assert_eq!(backlight_value(255, 0.0), 0);
        assert_eq!(backlight_value(255, 1.0), 255);
        assert_eq!(backlight_value(255, 0.4), 102);
        // A slider that somehow hands us nonsense must not write nonsense.
        assert_eq!(backlight_value(255, -3.0), 0);
        assert_eq!(backlight_value(255, 9.0), 255);
        assert_eq!(backlight_value(255, f32::NAN), 0);

        assert_eq!(set_backlight(&d, 0.5).expect("write"), 128);
        assert_eq!(attr(&d, "brightness").as_deref(), Some("128"));
    }

    #[test]
    fn a_backlight_with_no_max_is_an_error_not_a_guess() {
        let s = Scratch::new("badbacklight");
        let d = s.node("broken", &[("max_brightness", "0"), ("brightness", "0")]);
        assert!(backlight_level(&d).is_none());
        assert!(set_backlight(&d, 0.5).is_err());
    }


    /// A frontlight scratch: both channels, named and maxed as the device
    /// names and maxes them, plus a decoy that SORTS FIRST. Enumeration order
    /// would hand the decoy to the warm slider; name lookup cannot.
    fn two_channels(s: &Scratch) -> Frontlight {
        s.node("0-0010", &[("max_brightness", "255"), ("brightness", "255")]);
        s.node(FRONTLIGHT_WARM, &[("max_brightness", "2047"), ("brightness", "0")]);
        s.node(FRONTLIGHT_COOL, &[("max_brightness", "2047"), ("brightness", "0")]);
        frontlight(&s.0)
    }

    #[test]
    fn the_channels_are_found_by_name_and_never_by_order() {
        let s = Scratch::new("flnames");
        let fl = two_channels(&s);
        assert_eq!(fl.warm, Some(s.0.join(FRONTLIGHT_WARM)));
        assert_eq!(fl.cool, Some(s.0.join(FRONTLIGHT_COOL)));
        assert!(fl.can_warm());
        assert!(!fl.is_empty());

        // The whole point, stated as an assertion: the first device in sorted
        // order is NOT the warm channel. A launcher that drove devices[0] as
        // warm would be driving a 255-scale decoy here, and on the device it
        // would invert warm and cool the day a probe order changed.
        let sorted = backlights(&s.0);
        assert_eq!(sorted.len(), 3);
        assert!(sorted[0].ends_with("0-0010"));
    }

    #[test]
    fn a_missing_channel_is_absent_rather_than_substituted() {
        let s = Scratch::new("flonecool");
        s.node(FRONTLIGHT_COOL, &[("max_brightness", "2047"), ("brightness", "0")]);
        let fl = frontlight(&s.0);
        assert_eq!(fl.warm, None);
        assert_eq!(fl.cool, Some(s.0.join(FRONTLIGHT_COOL)));
        assert!(!fl.can_warm());
        assert!(!fl.is_empty());

        // A directory with no max_brightness is not a channel. That is what a
        // half-probed AW99703 leaves behind.
        let s = Scratch::new("flnomax");
        s.node(FRONTLIGHT_WARM, &[("brightness", "0")]);
        assert_eq!(frontlight(&s.0), Frontlight::default());
        assert!(frontlight(&s.0).is_empty());
    }

    #[test]
    fn the_mix_is_kobos_table_and_not_a_line_through_it() {
        // The six points DEVIATIONS 230 measured stock at, colour 5, typed
        // here from that entry rather than from the generated file - so this
        // fails if the decode, the interpolation or the table itself moves.
        // The old linear mix put 102, 204, 408, 694, 1022 and 2046 against
        // these, which is 2.5x too bright at 5% and 30% too dim at 100%.
        const STOCK_AT_HALF_WARM: [(usize, i64, i64); 6] = [
            (5, 21, 20),
            (10, 58, 52),
            (20, 156, 140),
            (34, 317, 283),
            (50, 538, 478),
            (100, 1572, 1389),
        ];
        for (p, want_warm, want_cool) in STOCK_AT_HALF_WARM {
            let (warm, cool) = frontlight_mix((p as f32) / 100.0, 0.5);
            let (got_warm, got_cool) = (
                (warm * FRONTLIGHT_CODE_MAX).round() as i64,
                (cool * FRONTLIGHT_CODE_MAX).round() as i64,
            );
            assert_eq!((got_warm, got_cool), (want_warm, want_cool), "at {p}%");
            // And the brief's own tolerance, stated on the SUM, which is the
            // quantity the reader perceives: within 2% of stock.
            let (sum, want) = ((got_warm + got_cool) as f32, (want_warm + want_cool) as f32);
            assert!((sum - want).abs() <= want * 0.02, "{p}%: {sum} against {want}");
        }

        // The extremes drive ONE string. Warmth 1.0 is the warm channel alone,
        // which is the table's colour 0; warmth 0.0 is colour 10.
        let (warm, cool) = frontlight_mix(1.0, 1.0);
        assert_eq!(cool, 0.0, "the cool channel is dark at full warmth");
        assert_eq!((warm * FRONTLIGHT_CODE_MAX).round() as i64, 1721);
        let (warm, cool) = frontlight_mix(1.0, 0.0);
        assert_eq!(warm, 0.0, "the warm channel is dark at no warmth");
        assert_eq!((cool * FRONTLIGHT_CODE_MAX).round() as i64, 1853);

        // Off is off on both, at every warmth, and nonsense in is off too. The
        // sliders cannot produce a NaN; a property read off a window that has
        // never been set can.
        for warmth in [0.0, 0.5, 1.0, -3.0, 9.0, f32::NAN] {
            assert_eq!(frontlight_mix(0.0, warmth), (0.0, 0.0), "warmth {warmth}");
        }
        assert_eq!(frontlight_mix(f32::NAN, 0.5), (0.0, 0.0));
        // Out of range is clamped, not wrapped: 9.0 is full brightness and
        // -3.0 is the cool end.
        assert_eq!(frontlight_mix(9.0, 0.5), frontlight_mix(1.0, 0.5));
        assert_eq!(frontlight_mix(1.0, -3.0), frontlight_mix(1.0, 0.0));
        assert_eq!(frontlight_mix(1.0, 9.0), frontlight_mix(1.0, 1.0));

        // Half a percent rounds to a whole one, because the table is indexed
        // by whole percents and the label the reader reads is a whole percent.
        assert_eq!(frontlight_mix(0.204, 0.5), frontlight_mix(0.2, 0.5));
        assert_ne!(frontlight_mix(0.206, 0.5), frontlight_mix(0.2, 0.5));
    }

    #[test]
    fn the_mix_rises_with_brightness_and_turns_with_warmth() {
        // MONOTONIC IN BRIGHTNESS, on both channels, at every warmth. This is
        // the property a brightness slider has to have and it holds
        // everywhere in Kobo's table.
        for step in 0..=20 {
            let warmth = (step as f32) / 20.0;
            let (mut last_warm, mut last_cool) = (0.0f32, 0.0f32);
            for p in 1..=100 {
                let (warm, cool) = frontlight_mix((p as f32) / 100.0, warmth);
                assert!(warm >= last_warm, "warm fell at {p}% / warmth {warmth}");
                assert!(cool >= last_cool, "cool fell at {p}% / warmth {warmth}");
                (last_warm, last_cool) = (warm, cool);
            }
        }

        // MONOTONIC IN WARMTH, and the quantity that is monotonic is the warm
        // channel's SHARE, not its code.
        //
        // This is worth stating precisely because the obvious version of the
        // claim is false in Kobo's own numbers. At 100% the warm channel
        // commands 1891 at colour 1 and only 1721 at colour 0, and the cool
        // channel does the same thing at the other end - it falls from 1942 at
        // colour 7 to 1853 at colour 10. Stock's total code DROPS at the
        // extremes rather than rising, on 326 of the 1,000 warm cells and 291
        // of the cool ones, all of them in colours 0..3 and 7..9. That is the
        // same region where the table's full-scale current field goes
        // non-zero: stock lowers the code and raises the LED current instead,
        // so the LIGHT can still rise where the code does not. We do not write
        // that field (DEVIATIONS 233), so the assertion here is the one the
        // codes actually support - the mix moves colour in one direction as
        // warmth rises - and the exception is asserted below rather than
        // discovered by somebody later.
        for p in 1..=100 {
            let mut last_share = -1.0f32;
            for step in 0..=100 {
                let warmth = (step as f32) / 100.0;
                let (warm, cool) = frontlight_mix((p as f32) / 100.0, warmth);
                let share = if warm + cool > 0.0 { warm / (warm + cool) } else { 0.0 };
                assert!(
                    share >= last_share - 1e-6,
                    "warm share fell at {p}% / warmth {warmth}: {share} after {last_share}"
                );
                last_share = share;
            }
        }

        // The named exception, from the table itself.
        let (warm_c1, _) = frontlight_mix(1.0, 0.9);
        let (warm_c0, _) = frontlight_mix(1.0, 1.0);
        assert!(
            warm_c0 < warm_c1,
            "stock's warm code falls from colour 1 to colour 0 at 100%; if this \
             ever stops being true the table has changed"
        );
    }

    #[test]
    fn the_table_carries_the_item_it_was_decoded_from() {
        // The generated file's header is the provenance, and a header that
        // does not match the layout it claims is a file somebody edited. The
        // full regeneration and diff is tests/73-frontlight-table.sh; this is
        // the part that travels with the crate.
        assert_eq!(frontlight_table::ITEM_NAME, "E70K14E00_2fl_tab_220110_1");
        assert_eq!(frontlight_table::ITEM_TYPE, 0x11);
        assert_eq!(frontlight_table::ITEM_SIZE, 11_484);
        assert_eq!(frontlight_table::SOURCE_SECTOR, 1030);
        assert_eq!(frontlight_table::CODE_MAX, 2047);
        // 11 rows of 1,044 bytes is the whole item, so nothing was dropped.
        assert_eq!(
            frontlight_table::ITEM_SIZE as usize,
            frontlight_table::COLOURS * 1044
        );

        // The two end rows are one string each. This is what makes "colour 0
        // is the warm channel alone" a reading of the table rather than a
        // convention somebody chose.
        assert!(frontlight_table::COOL_CODE[FRONTLIGHT_WARMEST].iter().all(|&c| c == 0));
        assert!(frontlight_table::WARM_CODE[FRONTLIGHT_COOLEST].iter().all(|&c| c == 0));

        // The full-scale current field: zero at colour 5, non-zero only at
        // colours 0..=3 on the warm channel and 8..=10 on the cool one. The
        // round 7b brief said 0..=4 and 7..=10; the image says otherwise, and
        // the image is what is asserted (DEVIATIONS 233). Nothing reads these
        // yet - our driver takes bl-fscal-led at probe.
        for c in 0..frontlight_table::COLOURS {
            let warm_set = frontlight_table::WARM_FSCAL[c].iter().any(|&v| v != 0);
            let cool_set = frontlight_table::COOL_FSCAL[c].iter().any(|&v| v != 0);
            assert_eq!(warm_set, c <= 3, "warm fscal at colour {c}");
            assert_eq!(cool_set, c >= 8, "cool fscal at colour {c}");
        }
    }

    #[test]
    fn one_lamp_follows_the_same_curve_and_comes_back_off_it() {
        // A single channel is driven on that channel's own end row, so the
        // meaning of a percentage does not change with how many channels
        // bound. Both ends of the trip, at every percent.
        for p in 1..=100usize {
            let total = (p as f32) / 100.0;
            for warm_channel in [true, false] {
                let f = frontlight_single(total, warm_channel);
                let back = frontlight_unsingle(f, warm_channel);
                assert!(
                    (back - total).abs() < 1e-6,
                    "{p}% on the {} string came back {back}",
                    if warm_channel { "warm" } else { "cool" }
                );
            }
        }
        // Off, and nonsense, are off.
        assert_eq!(frontlight_single(0.0, true), 0.0);
        assert_eq!(frontlight_single(f32::NAN, false), 0.0);
        assert_eq!(frontlight_unsingle(0.0, true), 0.0);

        // The end rows, quoted: 1721 warm and 1853 cool at 100%.
        assert_eq!(
            (frontlight_single(1.0, true) * FRONTLIGHT_CODE_MAX).round() as i64,
            1721
        );
        assert_eq!(
            (frontlight_single(1.0, false) * FRONTLIGHT_CODE_MAX).round() as i64,
            1853
        );
    }

    #[test]
    fn both_channels_take_the_mix_and_say_what_they_took() {
        let s = Scratch::new("flmix");
        let fl = two_channels(&s);

        // Full brightness, a quarter warm: colour 7.5, so halfway between two
        // of the table's rows and the one case here that is interpolated.
        // Colour 7 is 947/1942 and colour 8 is 638/1903.
        // Both midpoints are exact halves - 792.5 and 1922.5 - and they land
        // on opposite sides: the interpolated code becomes a fraction of full
        // scale in f32 and comes back through backlight_value in f64, so
        // whether an exact .5 survives the trip depends on the value. Written
        // out rather than papered over with a tolerance, because it is one
        // count and it is deterministic.
        let w = set_frontlight(&fl, 1.0, 0.25);
        assert_eq!(w.warm, Some(792), "halfway between 947 and 638, rounded down");
        assert_eq!(w.cool, Some(1923), "halfway between 1942 and 1903, rounded up");
        assert!(w.errors.is_empty());
        assert_eq!(attr(fl.warm.as_ref().unwrap(), "brightness").as_deref(), Some("792"));
        assert_eq!(attr(fl.cool.as_ref().unwrap(), "brightness").as_deref(), Some("1923"));

        // The extremes: one channel takes everything and the other goes dark.
        // NOT 2047 on the lit one - stock's own end rows stop at 1721 and
        // 1853, which is what a single string is good for on this panel.
        let w = set_frontlight(&fl, 1.0, 0.0);
        assert_eq!((w.warm, w.cool), (Some(0), Some(1853)));
        let w = set_frontlight(&fl, 1.0, 1.0);
        assert_eq!((w.warm, w.cool), (Some(1721), Some(0)));

        // The midpoint, and the pair that DEVIATIONS 230 measured stock at.
        // 2961 across the two channels, which is 45% past the combined
        // ceiling this file used to enforce and is what the shipped device
        // does on every unit.
        let w = set_frontlight(&fl, 1.0, 0.5);
        assert_eq!((w.warm, w.cool), (Some(1572), Some(1389)));

        // Half brightness is not half the code, and that is the whole fix.
        let w = set_frontlight(&fl, 0.5, 0.5);
        assert_eq!((w.warm, w.cool), (Some(538), Some(478)));

        // A fifth of the slider is a seventh of the light, not a fifth of it.
        let w = set_frontlight(&fl, 0.2, 0.5);
        assert_eq!((w.warm, w.cool), (Some(156), Some(140)));

        // Off is off, on both channels, not "left where it was".
        let w = set_frontlight(&fl, 0.0, 0.75);
        assert_eq!((w.warm, w.cool), (Some(0), Some(0)));
    }

    #[test]
    fn one_channel_takes_the_whole_total_and_warmth_is_gone() {
        // Cool only: brightness still means brightness, and the warmth asked
        // for is simply not achievable - it must not silently scale the lamp.
        let s = Scratch::new("flcoolonly");
        s.node(FRONTLIGHT_COOL, &[("max_brightness", "2047"), ("brightness", "0")]);
        let fl = frontlight(&s.0);
        assert!(!fl.can_warm());
        // The curve is the same curve: colour 10, the cool string alone, at
        // 50% is 623 - not half of anything.
        let w = set_frontlight(&fl, 0.5, 0.9);
        assert_eq!(w.warm, None);
        assert_eq!(w.cool, Some(623));
        assert!(w.errors.is_empty());

        // Warm only: the same, on the other channel.
        let s = Scratch::new("flwarmonly");
        s.node(FRONTLIGHT_WARM, &[("max_brightness", "2047"), ("brightness", "0")]);
        let fl = frontlight(&s.0);
        assert!(!fl.can_warm());
        // And colour 0, the warm string alone, at 50% is 577.
        let w = set_frontlight(&fl, 0.5, 0.1);
        assert_eq!(w.warm, Some(577));
        assert_eq!(w.cool, None);
        assert!(w.errors.is_empty());
    }

    #[test]
    fn what_was_written_is_what_comes_back() {
        // The round trip, through a real fake /sys: set_frontlight writes the
        // two channels, frontlight_adopt reads them back, and the launcher must
        // get out what the reader put in. This is what the return from an app
        // depends on. Until 1 September nothing re-read the panel after a
        // launch, so the sliders showed the pre-launch values while the glass
        // sat wherever KOReader had left it, and the reader's next drag jumped
        // the light to a stale number.
        //
        // It also guards the agreement with KOReader, which drives these same
        // two directories off the SAME table through patch 0008 for exactly
        // this reason. A change to either mapping breaks this test.
        let s = Scratch::new("flroundtrip");
        let fl = two_channels(&s);

        for t in 1..=20 {
            for w in 0..=20 {
                let (total, warmth) = (t as f32 / 20.0, w as f32 / 20.0);
                set_frontlight(&fl, total, warmth);
                let (got_total, got_warmth) = frontlight_adopt(&fl);

                // EXACT on the total, and it can be: both the mix and its
                // inverse work in whole percents now, so a value that went out
                // as 35% comes back as 35% rather than as 0.3502.
                assert!(
                    (got_total - total).abs() < 1e-6,
                    "total {total} at warmth {warmth} came back {got_total}"
                );

                // Warmth is where the resolution actually lives. The inverse
                // finds the nearest point on the table, and near the bottom of
                // the slider adjacent colour rows are a code or two apart - at
                // 5% the whole eleven-row span is 21 codes wide - so rounding
                // to integer codes on the way out can land nearer a
                // neighbouring row on the way back. The slack is stated in
                // COLOUR ROWS rather than as a flat fraction, because that is
                // the quantity the table is tabulated in: one row at the
                // bottom of the slider, a tenth of one at the top.
                let span = (frontlight_table::WARM_CODE[0][(total * 100.0) as usize - 1]
                    + frontlight_table::COOL_CODE[FRONTLIGHT_COOLEST]
                        [(total * 100.0) as usize - 1]) as f32;
                let slack = if span > 400.0 { 0.02 } else { 0.11 };
                assert!(
                    (got_warmth - warmth).abs() < slack,
                    "warmth {warmth} at total {total} came back {got_warmth}, \
                     outside {slack}"
                );
            }
        }

        // Total zero is the one state that cannot round trip, and it is not a
        // bug: both channels dark means there is no colour on the glass to
        // report, whatever warmth was asked for on the way in. The launcher
        // does not re-read on every repaint precisely because of this line.
        set_frontlight(&fl, 0.0, 0.75);
        assert_eq!(frontlight_adopt(&fl), (0.0, 0.0), "a dark panel reports no warmth");
    }

    #[test]
    fn adopting_one_channel_gives_it_the_whole_total() {
        // With one lamp every photon really is coming from that channel, so the
        // warm share is 1 or 0 as a fact rather than as a default. The caller
        // draws the warmth control unavailable off can_warm(), not off this.
        // 623 is what 50% commands on the cool string alone (colour 10), so
        // that is what 50% has to come back as. Under the old linear mapping
        // this node would have had to hold 1024 to mean the same thing.
        let s = Scratch::new("fladoptone");
        s.node(FRONTLIGHT_COOL, &[("max_brightness", "2047"), ("brightness", "623")]);
        let fl = frontlight(&s.0);
        let (total, warmth) = frontlight_adopt(&fl);
        assert!((total - 0.5).abs() < 1e-6, "{total}");
        assert_eq!(warmth, 0.0);

        // Neither channel present: zero, and no panic. This runs on a device
        // whose launcher is init's respawn target.
        let s = Scratch::new("fladoptnone");
        assert_eq!(frontlight_adopt(&frontlight(&s.0)), (0.0, 0.0));
    }

    #[test]
    fn a_pair_left_over_full_scale_is_held_at_the_top_of_the_slider() {
        // Each channel is a fraction of its OWN max_brightness, so a panel left
        // with both channels high reads back a sum above 1.0. brightness is a
        // 0..=1 property: it is clamped rather than allowed to drive a slider
        // off its track. Reachable here because something other than this
        // launcher can write these files.
        let s = Scratch::new("fladoptover");
        s.node(FRONTLIGHT_WARM, &[("max_brightness", "2047"), ("brightness", "2047")]);
        s.node(FRONTLIGHT_COOL, &[("max_brightness", "2047"), ("brightness", "2047")]);
        let (total, warmth) = frontlight_adopt(&frontlight(&s.0));
        assert_eq!(total, 1.0, "the top of the slider, and not past it");
        // 2047 on both channels is not a point on Kobo's table at all - the
        // most it ever asks for is 1572 + 1389 - so the inverse returns the
        // NEAREST point, which sits a shade cool of colour 5. Asserted with a
        // tolerance because there is no exact answer to a pair the table
        // cannot produce, and a tolerance is the honest way to say so.
        assert!((warmth - 0.5).abs() < 0.05, "{warmth}");
    }

    #[test]
    fn no_channel_at_all_writes_nothing_and_does_not_panic() {
        // /sys/class/backlight empty, which now means only one thing: the
        // aw99703 module was never loaded (DEVIATIONS 223).
        let s = Scratch::new("flnone");
        let fl = frontlight(&s.0);
        assert!(fl.is_empty());
        assert!(!fl.can_warm());
        let w = set_frontlight(&fl, 0.8, 0.3);
        assert_eq!(w, FrontlightWrite::default());
        assert!(w.warm.is_none() && w.cool.is_none() && w.errors.is_empty());
    }

    #[test]
    fn a_channel_that_refuses_is_reported_and_the_other_still_lights() {
        let s = Scratch::new("flrefuse");
        // max_brightness 0 is the shape a driver that registered without
        // reading its device tree leaves behind.
        s.node(FRONTLIGHT_WARM, &[("max_brightness", "0"), ("brightness", "0")]);
        s.node(FRONTLIGHT_COOL, &[("max_brightness", "2047"), ("brightness", "0")]);
        let fl = frontlight(&s.0);
        assert!(fl.can_warm());

        let w = set_frontlight(&fl, 1.0, 0.5);
        assert_eq!(w.warm, None, "the refusing channel wrote nothing");
        assert_eq!(w.cool, Some(1389), "the working channel still lit");
        assert_eq!(w.errors.len(), 1);
        assert!(w.errors[0].contains(FRONTLIGHT_WARM), "{:?}", w.errors);
        assert!(w.errors[0].contains("max_brightness is 0"), "{:?}", w.errors);
    }

    #[test]
    fn the_channel_going_down_is_written_first() {
        // The cap is a property of the PAIR and two writes are not
        // simultaneous. Raising before lowering puts the sum of the old value
        // and the new one on the shared rail for the length of a sysfs write.
        assert!(warm_goes_first(1.0, 0.0), "warm falling goes first");
        assert!(!warm_goes_first(0.0, 1.0), "warm rising waits for cool");
        assert!(!warm_goes_first(0.5, 0.5), "no change, no preference");

        let s = Scratch::new("florder");
        let fl = two_channels(&s);
        // Panel is all cool. Ask for all warm: cool must fall first.
        set_frontlight(&fl, 1.0, 0.0);
        let w = set_frontlight(&fl, 1.0, 1.0);
        assert!(!w.warm_first);
        // Now the panel is all warm. Ask for all cool: warm falls first.
        let w = set_frontlight(&fl, 1.0, 0.0);
        assert!(w.warm_first);
    }

    #[test]
    fn the_usb_address_is_what_the_interface_has_not_what_config_wanted() {
        let s = Scratch::new("usbaddr");
        // Up, with an address: the login that actually works.
        s.node("usb0", &[("flags", "0x1043")]);
        assert_eq!(
            usb_ssh_text(&s.0, "usb0", |_| Some("192.168.2.2".into())),
            "root@192.168.2.2"
        );

        // Up, but nothing has given it an address. The configured value is
        // 192.168.2.2 and it must not appear.
        let text = usb_ssh_text(&s.0, "usb0", |_| None);
        assert_eq!(text, "usb0 has no address");
        assert!(!text.contains("192.168"));
    }

    #[test]
    fn an_interface_that_is_down_says_so_rather_than_offering_a_login() {
        let s = Scratch::new("usbdown");
        // IFF_UP clear. The lookup would answer, and must not be believed:
        // an address on a down interface is not reachable.
        s.node("usb0", &[("flags", "0x1002")]);
        let text = usb_ssh_text(&s.0, "usb0", |_| Some("192.168.2.2".into()));
        assert_eq!(text, "usb0 is down");
        assert!(!text.contains("root@"));
    }

    #[test]
    fn no_interface_at_all_is_said_plainly() {
        // The gadget stack did not come up this boot, so /sys/class/net has
        // no usb0 to ask about. Naming the interface is deliberate: it is the
        // word to search the boot log for.
        let s = Scratch::new("nousb");
        s.node("lo", &[("flags", "0x9")]);
        assert_eq!(usb_ssh_text(&s.0, "usb0", |_| Some("192.168.2.2".into())), "no usb0");
    }

    /// THE SSH ROW UNDER EACH BOARD, and the fault it closes.
    ///
    /// The About login line and Device information's SSH row both ask
    /// `usb_ssh_text` about one named interface, and that name was the
    /// constant "usb0" everywhere. The reMarkable 2 brings up usb0 AND
    /// usb1, and it is usb1 that carries the cable: with the name a
    /// constant the row printed the Wi-Fi address on a plugged-in tablet
    /// and "no usb0" would have been "no gadget" on a board whose gadget
    /// was up. The name is the board's now.
    #[test]
    fn the_ssh_row_asks_about_the_interface_this_board_answers_on() {
        use crate::platform::{KOBO_LIBRA2, REMARKABLE1, REMARKABLE2};
        // This build's own answer is the profile's wherever there is one.
        assert_eq!(usb_iface(),
            crate::platform::current().map_or(USB_IFACE, |p| p.usb_gadget_iface));

        // The reMarkable 2's tree, as the unit has it: usb0 present with
        // no carrier and no address, usb1 up and holding 10.11.99.1.
        let s = Scratch::new("ssh-row-rm2");
        s.node("usb0", &[("flags", "0x1002")]);
        s.node("usb1", &[("flags", "0x1003")]);
        let addr = |name: &str| (name == "usb1").then(|| "10.11.99.1".to_string());
        assert_eq!(usb_ssh_text(&s.0, REMARKABLE2.usb_gadget_iface, addr), "root@10.11.99.1");
        // And the constant would have answered about the dead one.
        assert_eq!(usb_ssh_text(&s.0, USB_IFACE, addr), "usb0 is down");

        // The other two boards keep exactly the row they had.
        let s = Scratch::new("ssh-row-usb0");
        s.node("usb0", &[("flags", "0x1003")]);
        let addr = |_: &str| Some("192.168.2.2".to_string());
        for profile in [&KOBO_LIBRA2, &REMARKABLE1] {
            assert_eq!(usb_ssh_text(&s.0, profile.usb_gadget_iface, addr), "root@192.168.2.2");
        }
    }

    /// The ioctl path itself, on the only platform it is compiled for.
    ///
    /// `lo` is the one interface every Linux kernel brings up with a known
    /// address, so it is the one thing that can prove SIOCGIFADDR is being
    /// asked correctly - the struct layout, the name field and the octet
    /// offsets - without a Kobo. A nonexistent name proves the other half:
    /// the failure comes back as None rather than as a stale buffer read as
    /// an address.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_address_lookup_asks_the_kernel_and_reads_the_answer() {
        match ipv4_addr("lo") {
            Some(ip) => assert!(ip.starts_with("127."), "loopback read back as {ip}"),
            None => panic!("SIOCGIFADDR gave nothing for lo"),
        }
        assert_eq!(ipv4_addr("nosuchif0"), None);
        // Longer than IF_NAMESIZE - 1: refused before the ioctl, not truncated
        // into a question about some other interface.
        assert_eq!(ipv4_addr("0123456789abcdef"), None);
    }

    #[test]
    fn mount_detection_reads_the_second_field() {
        let mounts = "\
/dev/root / ext4 rw,relatime 0 0
devtmpfs /dev devtmpfs rw 0 0
/dev/mmcblk0p3 /mnt/onboard vfat rw,noatime 0 0
";
        assert!(is_mounted(mounts, "/mnt/onboard"));
        assert!(is_mounted(mounts, "/"));
        // The device name must never be mistaken for a mount point.
        assert!(!is_mounted(mounts, "/dev/mmcblk0p3"));
        assert!(!is_mounted("", "/mnt/onboard"));
    }

    #[test]
    fn the_root_filesystem_is_readable() {
        // Not a fixture: statvfs on "/" works wherever these tests run, and it
        // is the one call in this file that cannot be faked with a directory.
        let u = usage("/").expect("statvfs /");
        assert!(u.total > 0);
        assert!(u.used <= u.total);
        assert!((0.0..=1.0).contains(&u.used_fraction()));
        assert!(usage("/no/such/path/here").is_err());
    }

    #[test]
    fn used_fraction_is_bounded() {
        assert_eq!(FsUsage { total: 0, avail: 0, used: 0 }.used_fraction(), 0.0);
        let f = FsUsage { total: 1000, avail: 830, used: 170 }.used_fraction();
        assert!((f - 0.17).abs() < 1e-6, "{f}");
    }

    #[test]
    fn sizes_read_the_way_the_card_was_sold() {
        assert_eq!(fmt_size(4_600_000_000), "4.6 GB");
        assert_eq!(fmt_size(24_100_000_000), "24.1 GB");
        assert_eq!(fmt_size(312_000_000), "312 MB");
        assert_eq!(fmt_size(0), "0 MB");
    }

    #[test]
    fn the_serial_sector_parses_and_masks() {
        // The exact bytes of sector 1 from this project's own card backup.
        let mut sector = [0u8; 512];
        sector[..16].copy_from_slice(b"SN-N4182B7077836");
        let serial = serial_from_sector(&sector).expect("a serial");
        assert_eq!(serial, "N4182B7077836");
        // 7 shown, 6 masked - what the About mockup draws.
        assert_eq!(mask_serial(&serial), "N4182B7\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}");
    }

    #[test]
    fn a_sector_without_the_prefix_yields_nothing() {
        assert!(serial_from_sector(&[0u8; 512]).is_none());
        assert!(serial_from_sector(b"N4182B7077836").is_none());
        // Prefix present, payload empty.
        let mut sector = [0u8; 512];
        sector[..3].copy_from_slice(b"SN-");
        assert!(serial_from_sector(&sector).is_none());
    }

    #[test]
    fn masking_degrades_sensibly_on_short_input() {
        assert_eq!(mask_serial("ABCD"), "\u{2022}\u{2022}\u{2022}\u{2022}");
        assert_eq!(mask_serial("ABCDE"), "ABCD\u{2022}");
        assert_eq!(mask_serial("ABCDEFGH"), "ABCDEFG\u{2022}");
    }

    #[test]
    fn the_serial_row_reveals_on_a_tap_and_masks_itself_again() {
        const MASKED: &str = "N4182B7\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}";
        let mut glass = SerialGlass::new("N4182B7077836");

        // What a reader sees on arriving, every time.
        assert_eq!(glass.shown(), MASKED);

        // A tap shows the whole thing, in the same row.
        assert_eq!(glass.tapped(), "N4182B7077836");

        // A second tap puts it away.
        assert_eq!(glass.tapped(), MASKED);

        // Leaving masks whatever state the page was left in ...
        glass.tapped();
        assert_eq!(glass.left(), MASKED);
        // ... and leaving a page that was already masked is not a toggle.
        assert_eq!(glass.left(), MASKED);

        // The form the log and the disk keep does not move with the glass,
        // which is what the boot line and prefs.rs both take.
        assert_eq!(glass.tapped(), "N4182B7077836");
        assert_eq!(glass.masked(), MASKED);

        // And the departure fires for the page the row is on and nothing else.
        assert!(serial_page_left(SERIAL_SCREEN, "settings"));
        assert!(serial_page_left(SERIAL_SCREEN, "home"));
        assert!(!serial_page_left(SERIAL_SCREEN, SERIAL_SCREEN));
        assert!(!serial_page_left("settings", "home"));
    }

    #[test]
    fn the_build_stamp_parses() {
        // Derived by hand rather than by running the function under test:
        // 2000-01-01 is the well-known 946_684_800; 26 years and 7 leap days
        // later, 2026-01-01 is 1_767_225_600; Aug 31 is 242 days on, giving
        // 1_788_134_400 for midnight and 1_788_215_651 at 22:34:11.
        assert_eq!(epoch_from_iso8601("2026-08-31T22:34:11Z"), Some(1_788_215_651));
        assert_eq!(epoch_from_iso8601("1970-01-01T00:00:00Z"), Some(0));
        // A leap year, immediately after the leap day, which is where a
        // civil-date conversion goes wrong if it goes wrong at all.
        assert_eq!(epoch_from_iso8601("2000-03-01T00:00:00Z"), Some(951_868_800));
    }

    #[test]
    fn a_malformed_build_stamp_is_rejected_rather_than_half_read() {
        for bad in [
            "",
            "2026-08-31",
            "2026-08-31 22:34:11Z",
            "2026-08-31T22:34:11",
            "2026-13-01T00:00:00Z",
            "2026-08-00T00:00:00Z",
            "2026-08-31T24:00:00Z",
            "20xx-08-31T22:34:11Z",
        ] {
            assert!(epoch_from_iso8601(bad).is_none(), "{bad} should not parse");
        }
    }

    #[test]
    fn the_clock_is_blank_unless_it_beats_the_build_stamp() {
        let built = epoch_from_iso8601("2026-08-31T22:34:11Z").unwrap();

        // The SNVS case: a kernel that started counting at the epoch, one
        // hour into the boot. This is the reading the gate exists to refuse.
        assert_eq!(clock_text(3_600, Some(built)), None);
        // Exactly the build second is not later than it.
        assert_eq!(clock_text(built, Some(built)), None);
        // No stamp means no check, which means no trust.
        assert_eq!(clock_text(1_788_255_660, None), None);

        // Someone has set the date: 2026-09-01T09:41:00Z.
        assert_eq!(clock_text(1_788_255_660, Some(built)).as_deref(), Some("9:41 UTC"));
        // Midnight, and a two-digit hour.
        assert_eq!(clock_text(1_788_220_800, Some(built)).as_deref(), Some("0:00 UTC"));
        assert_eq!(clock_text(1_788_271_800, Some(built)).as_deref(), Some("14:10 UTC"));
    }
}

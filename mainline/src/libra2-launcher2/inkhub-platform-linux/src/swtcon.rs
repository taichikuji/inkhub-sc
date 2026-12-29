//! The reMarkable 2 display: InkHub's own software TCON on /dev/fb0.
//!
//! # Why there is an adapter here at all
//!
//! The reMarkable 2 has no EPDC in use. `/dev/fb0` is the LCDIF's drive
//! buffer, 260 x 1408 pixels of wire words in a ring of seventeen frames,
//! and the panel's timing controller is software: stock runs it inside
//! xochitl, at SCHED_FIFO 99 and 98, feeding the LCDIF a frame every
//! 11,761 us for the whole of every update. There is no
//! `MXCFB_SEND_UPDATE` on this device and no waveform the kernel will
//! pick for us, so `mxcfb.rs` refuses both calls on this backend
//! (see [`crate::mxcfb::send_update`]) and everything the panel is ever
//! shown comes from here.
//!
//! The controller itself is the vendored `swtcon` crate
//! (`vendor/swtcon`, GPL-3.0-or-later, its provenance in that directory
//! NOTICE). It was proved on the glass on 16 September 2026: GC16 full,
//! DU partial and GL16 partial, edge to edge, with the stock library's
//! own checkerboard as the control (docs/ports/remarkable-2.md,
//! "Session s5"). This file is the layer between it and the rest of
//! InkHub: the refusals that keep it off a panel it was not proved on,
//! the surface the UI paints into, the waveform mapping, the CPU
//! governor the generator needs for the life of the session, and the
//! sleep path.
//!
//! # What it refuses, and why each refusal is there
//!
//! Nothing here is defensive by habit. A software TCON drives the panel
//! rails directly through FBIOBLANK and feeds a fixed-rate scanout: the
//! failure modes are a ghosted or stressed panel, not a wrong pixel. So
//! [`check_device`] refuses unless
//!
//! - the model is "reMarkable 2.0" through the profile, and the profile
//!   asks for [`DisplayBackend::Remarkable2Swtcon`];
//! - fb0 is `mxs-lcdif`: the driver whose ring, pan ioctl and blank
//!   semantics the crate was written against;
//! - exactly one `.wbf` sits under /var/lib/uboot (zero means the panel
//!   tables are gone, more than one means we would be guessing which
//!   panel this is);
//! - nothing else holds /dev/fb0 (which is xochitl, whenever it is up:
//!   two writers on one LCDIF buffer is the one thing that must never
//!   happen).
//!
//! THE GEOMETRY IS NOT A PRECONDITION, and it used to be one. `260,23936`
//! at 32 bpp with stride 1040 is an OUTPUT of opening the panel, not an
//! input to it: `vendor/swtcon/src/fb.rs` sets `xres` 260, `yres` 1408,
//! `yres_virtual` 17 * 1408 and 32 bpp with FBIOPUT_VSCREENINFO, and then
//! re-reads what the kernel committed and returns `FbError::Geometry` if
//! it was re-quantised. Read on the tablet those four attributes are
//! right, but xochitl has held fb0 since boot there and is what set them.
//! On the one boot that matters, the `--select inkhub` boot where xochitl
//! never runs, fb0 carries the mxsfb probe default and nothing in the
//! record says what that is. Gating the open on it would have refused a
//! tablet the crate would have configured correctly, the session would
//! never have drawn, and three boots later the counter would have handed
//! the tablet back. So the values are read and reported, by the dry run
//! and by the log line at open, and the crate's own post-commit check is
//! what refuses.
//!
//! The panel temperature is the crate's own refusal and runs on every
//! unblank: a reading of 0 (the sy7636a asleep) or one outside 1 to 50 C
//! ends the session rather than picking a table.

use std::cell::{Cell, RefCell, UnsafeCell};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use inkhub_platform::{DeviceId, DisplayBackend};
use swtcon::{Error, Mode, OpenOptions, PassRecord, Rect, RtPriorities, RuntimeOptions, Swtcon};

use crate::mxcfb::{
    MxcfbRect, UPDATE_MODE_FULL, UPDATE_MODE_PARTIAL, WAVEFORM_MODE_AUTO, WAVEFORM_MODE_DU,
    WAVEFORM_MODE_GC16, WAVEFORM_MODE_GCK16, WAVEFORM_MODE_GLKW16,
};

/// The panel, in the orientation the UI draws in. Native portrait: no
/// rotation anywhere in this path.
pub const PANEL_WIDTH: usize = 1404;
pub const PANEL_HEIGHT: usize = 1872;
/// Two bytes a pixel, as the shared UI already paints (RGB565). The
/// crate reads the grey out of the low byte, `(low >> 1) & 0xf`, which
/// for a grey RGB565 word is the top nibble of the eight-bit value: the
/// same arithmetic the Kobo and RM1 paths rely on, with no conversion
/// pass between the renderer and the panel.
pub const SURFACE_BYTES_PER_PIXEL: usize = 2;
pub const SURFACE_LINE_LENGTH: usize = PANEL_WIDTH * SURFACE_BYTES_PER_PIXEL;

/// The framebuffer driver this crate was written against. A precondition:
/// the ring, the pan ioctl and the blank semantics are all mxsfb's.
pub const FB_NAME: &str = "mxs-lcdif";

/// What /sys/class/graphics/fb0 read on the unit the proof ran on, 16
/// September 2026, with xochitl holding the panel. Reported, never
/// required: the crate writes this geometry itself at open and refuses
/// what the kernel committed if it differs (see the module header).
pub const FB_VIRTUAL_SIZE: &str = "260,23936";
pub const FB_BITS_PER_PIXEL: &str = "32";
pub const FB_STRIDE: &str = "1040";

/// The raw sy7636a reading, before the library's 2 C offset, must fall
/// in this window with the rails up. The same window the 2026 C++
/// reference build refuses outside of.
pub const RAW_TEMP_WINDOW_C: (i32, i32) = (1, 50);

/// SCHED_FIFO for the crate's two threads. Vsync sleeps inside the pan
/// ioctl and must issue the next one the moment the previous returns, so
/// it sits where xochitl puts its own framegen; the generator holds both
/// cores for a whole pass, so it sits above every normal task and below
/// the kernel irq threads at 50 (the power-good line, the PMICs, the
/// Wacom, the touch controller, the mmc hosts).
pub const RT_VSYNC: i32 = 98;
pub const RT_GENERATOR: i32 = 49;

/// How long a drive may take before the wait gives up. A full-panel GC16
/// is 55 phases at 11.8 ms, about 700 ms, and a queue of them is still
/// seconds; anything near this bound is a fault, not a slow panel.
pub const FLUSH_TIMEOUT: Duration = Duration::from_secs(30);

/// Where this SoC keeps its one cpufreq policy.
const CPUFREQ_DIR: &str = "/sys/devices/system/cpu";

/// Where a session writes down the governor it took the clock from, for
/// whoever has to put it back without a session to ask.
///
/// `remarkable2-fb-neutral --governor NAME` reads this file and prefers
/// what is in it, falling back to NAME. It is on tmpfs, so it cannot
/// outlive the boot it describes, and it is removed as soon as the
/// session has put the clock back itself.
pub const GOVERNOR_RECORD: &str = "/run/inkhub-startup/governor-previous";

/// How long `performance` is kept after the raise that took it.
///
/// MEASURED FROM THE RAISE AND NOT FROM THE LAST DRIVE, which is what
/// the spec asks for in terms ("hold stamps it on the transition from
/// not-held to held") and what
/// `a_burst_of_updates_does_not_flap_the_governor` asserts:
/// [`Governor::hold_at`] returns at once when the clock is already held,
/// so a drive inside an existing hold re-stamps nothing. At two seconds
/// that is observable: with page turns about 700 ms apart the clock
/// drops back two seconds after the FIRST turn of a burst rather than
/// two seconds after the last, and the next turn pays the climb inside
/// its own waveform. The sitting of 17 September 2026 measured exactly
/// that arrangement and passed, so it is what ships.
///
/// Round 1 held the clock for the life of the session, and it did not
/// choose that as a default: it chose it after the deadline detector
/// aborted session s3 on the glass. This is the hold as a property of
/// the drive again, with a hold-over so a burst of small updates does
/// not flap the clock, and it is an experiment with a known failure
/// mode and a named fallback. The arithmetic: a page turn is a burst of
/// updates a few tens of milliseconds apart and a menu interaction a
/// burst a few hundred apart, so anything below about a second would
/// drop the clock inside one interaction and pay the climb again inside
/// the next waveform, which is the fault s3 photographed. Two seconds is
/// above the 95th percentile gap inside one interaction and short enough
/// that a minute of reading is spent at the board's own governor.
///
/// THE PER-REFRESH CLOCK IS THE DEFAULT SINCE THE SITTING PASSED.
///
/// Round 1 shipped the session-long hold, and this constant was a day
/// (longer than any sitting anybody will sit through) so that a session
/// with nothing in its environment behaved exactly as round 1 proved it.
/// The sitting of 17 September 2026 was the gate that decided otherwise:
/// 29 page turns at 240 to 371 ms, 16 raise and restore cycles, no
/// neutral frame, no miss charged. Its own fallback rule was "if the
/// first pass after a raise exceeds 60 ms, or its `avail_after` is below
/// 4, or a single miss is charged anywhere in the sitting, do not set
/// the variable again"; none of the three happened, so two seconds is
/// what ships and the session-long hold is what a bench asks for.
///
/// The arithmetic is unchanged and is why two: a page turn is a burst of
/// updates a few tens of milliseconds apart and a menu interaction a
/// burst a few hundred apart, so anything below about a second would
/// drop the clock inside one interaction and pay the climb again inside
/// the next waveform, which is the fault s3 photographed. Two seconds is
/// above the 95th percentile gap inside one interaction and short enough
/// that a minute of reading is spent at the board's own governor.
///
/// Finite and not `Duration::MAX`: this is added to an `Instant` in the
/// display module's poll bound and `Instant + Duration` panics on
/// overflow. Both values here are milliseconds inside an i32.
///
/// `libra2-ui`'s display module carries the same value and reads the
/// same variable for its own poll bound, because it cannot take this
/// one: it is not linked without the feature.
/// `the_hold_over_matches_the_adapter` is what stops them drifting.
pub const GOVERNOR_HOLD_OVER: Duration = Duration::from_millis(2_000);

/// What `INKHUB_GOVERNOR_HOLD_OVER_MS=0` means: the hold round 1
/// proved, kept for the life of the session.
///
/// A day rather than an eternity, for the overflow reason above, and a
/// day is longer than any sitting: the clock is taken at the first drive
/// and put back when the session ends. This is the bench's way back from
/// the per-refresh clock with no rebuild, which is what the sitting's own
/// fallback needs now that the default has moved.
pub const GOVERNOR_HOLD_OVER_SESSION: Duration = Duration::from_secs(86_400);

/// The bench-only variable that moves the hold-over, in milliseconds,
/// with `0` for the session-long hold.
///
/// `systemctl set-environment INKHUB_GOVERNOR_HOLD_OVER_MS=0` at the
/// bench, then restart the unit, and the tablet is back to round 1's
/// clock. The display module reads the same name, so one setting moves
/// the restore and the poll bound together.
pub const GOVERNOR_HOLD_OVER_VAR: &str = "INKHUB_GOVERNOR_HOLD_OVER_MS";

/// The hold-over this session is actually using, and whether it was
/// asked for. Read once.
///
/// An unparseable value is refused out loud and the default stands: a
/// silent fallback here would be a bench that measured the wrong thing
/// and said nothing. `0` is not unparseable, it is the session-long
/// hold.
fn hold_over() -> &'static (Duration, bool) {
    static HOLD_OVER: std::sync::OnceLock<(Duration, bool)> = std::sync::OnceLock::new();
    HOLD_OVER.get_or_init(|| match std::env::var(GOVERNOR_HOLD_OVER_VAR) {
        Err(_) => (GOVERNOR_HOLD_OVER, false),
        Ok(value) => match parse_hold_over(&value) {
            Some(duration) => (duration, true),
            None => {
                say!("inkhub-platform-linux: swtcon: {GOVERNOR_HOLD_OVER_VAR}={value:?} is not a \
                      hold-over in milliseconds (0 is the session-long hold, and {} ms is the \
                      longest there is); the hold-over stays at {} ms",
                    GOVERNOR_HOLD_OVER_SESSION.as_millis(), GOVERNOR_HOLD_OVER.as_millis());
                (GOVERNOR_HOLD_OVER, false)
            }
        },
    })
}

/// What one value of the variable means: `0` is the session-long hold,
/// anything else is its own milliseconds, and nothing else is a value.
///
/// AND THE SESSION-LONG HOLD IS THE LONGEST VALUE THERE IS. The
/// hold-over is added to an `Instant` in three places and
/// `Instant + Duration` panics on overflow, which is why the constants
/// above are finite; a value typed at the bench with one digit too many
/// would put that panic back and end the session at the first hold. So
/// anything longer than a day is refused here, out loud, the same way
/// any other value that is not a hold-over is. Nothing is clamped
/// quietly: `0` is how a bench asks for the day.
pub fn parse_hold_over(value: &str) -> Option<Duration> {
    match value.trim().parse::<u64>() {
        Ok(0) => Some(GOVERNOR_HOLD_OVER_SESSION),
        Ok(ms) if Duration::from_millis(ms) <= GOVERNOR_HOLD_OVER_SESSION =>
            Some(Duration::from_millis(ms)),
        Ok(_) | Err(_) => None,
    }
}

/// The hold-over this session is using.
pub fn governor_hold_over() -> Duration { hold_over().0 }

/// True when the hold-over came from the environment, which makes this
/// session a bench sitting: its restore is then said every time rather
/// than once, because that line is what an operator at the panel reads.
pub fn governor_hold_over_is_set() -> bool { hold_over().1 }

fn other<T: std::fmt::Display>(message: T) -> io::Error {
    io::Error::other(message.to_string())
}

fn unsupported<T: std::fmt::Display>(message: T) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, message.to_string())
}

// ---------------------------------------------------------------------
// The waveform mapping
// ---------------------------------------------------------------------

/// What one of the shared policy's updates is on this panel.
///
/// The policy (`libra2-ui/src/refresh.rs`) speaks the mxcfb vocabulary
/// every board here speaks, and this is the whole of its translation:
///
/// | what the tree emits | here | what asks for it |
/// |---|---|---|
/// | DU partial | [`Mode::Du`], the rect | a tap, a menu, a keyboard press: two levels already |
/// | AUTO partial | [`Mode::Gl16`], the rect | a page of text, a widget, a forecast: sixteen levels, no flash |
/// | GC16 full | [`Mode::Gc16`], the whole panel, every pixel driven | a screen change, an image, the wake |
/// | GCK16 full | [`Mode::Gc16`] | the reader in dark mode: the frame is already inverted |
/// | GLKW16 partial | [`Mode::Gl16`] | the same, inside a page |
///
/// Those five are every waveform this tree emits. The panel also has A2,
/// which is the fastest thing it does and the obvious mode for ink, and
/// DU4 and the two REGAL tables: none of them is mapped here, because
/// nothing has asked for one and inheriting a mode silently is how a
/// panel ends up showing the wrong thing with nothing in the log.
/// Whether ink takes A2 is a bench decision, in a round that has a pen
/// in it.
///
/// The cadence that decides how often a page turn is a GC16 full rather
/// than a GL16 partial is the reader's own (`libra2-reader/src/cadence.rs`,
/// the Kobo number), and it reaches this file as a GC16 FULL like any
/// other. Nothing is resolved here that the policy did not decide.
///
/// A full update drives the whole panel whatever rect it names: the
/// flash is there to clean the page before this one, not to redraw a
/// widget, and the crate's full table drives every pixel of its
/// rectangle including the ones that are not changing.
pub fn mode_for(waveform: u32, update_mode: u32) -> io::Result<(Mode, bool)> {
    let mode = match waveform {
        WAVEFORM_MODE_DU => Mode::Du,
        WAVEFORM_MODE_GC16 | WAVEFORM_MODE_GCK16 => Mode::Gc16,
        WAVEFORM_MODE_AUTO | WAVEFORM_MODE_GLKW16 => Mode::Gl16,
        other_waveform => return Err(unsupported(format!(
            "waveform {other_waveform} has no reMarkable 2 mapping"))),
    };
    let full = match update_mode {
        UPDATE_MODE_FULL => true,
        UPDATE_MODE_PARTIAL => false,
        other_mode => return Err(unsupported(format!(
            "update mode {other_mode} is neither partial (0) nor full (1)"))),
    };
    Ok((mode, full))
}

/// The panel-frame rectangle of an update, in the crate's inclusive
/// coordinates, clipped to the panel.
///
/// An update whose rect falls entirely outside the panel is an error:
/// the caller meant to draw something.
pub fn rect_for(r: MxcfbRect) -> io::Result<Rect> {
    let left = r.left as usize;
    let top = r.top as usize;
    if left >= PANEL_WIDTH || top >= PANEL_HEIGHT || r.width == 0 || r.height == 0 {
        return Err(other(format!(
            "update rect {}x{} at {},{} is outside the {PANEL_WIDTH}x{PANEL_HEIGHT} panel",
            r.width, r.height, r.left, r.top)));
    }
    let right = (left + r.width as usize).min(PANEL_WIDTH) - 1;
    let bottom = (top + r.height as usize).min(PANEL_HEIGHT) - 1;
    Ok(Rect { x1: left as u16, y1: top as u16, x2: right as u16, y2: bottom as u16 })
}

// ---------------------------------------------------------------------
// The device checks
// ---------------------------------------------------------------------

/// The paths [`Display::open`] drives, once every check has passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub fb: PathBuf,
    pub wbf: PathBuf,
    pub hwmon_dir: PathBuf,
}

/// Every check [`check_device`] makes, each one kept apart, so a report
/// can say what all of them answered instead of only the first refusal.
///
/// The dry run needs exactly this: it runs on a tablet with stock up, so
/// `holders` naming xochitl is the expected answer there and not a fault,
/// while a wrong `fb_name`, a missing `.wbf` or a missing hwmon is a
/// tablet that will not draw.
pub struct DeviceChecks {
    /// The board and the backend its profile asks for.
    pub profile: io::Result<&'static inkhub_platform::DeviceProfile>,
    /// The framebuffer driver, which is a precondition.
    pub fb_name: io::Result<String>,
    /// virtual_size, bits_per_pixel and stride, as they read now.
    /// Reported, never required: the crate writes them itself at open.
    pub geometry: io::Result<(String, String, String)>,
    /// The node itself.
    pub fb: io::Result<PathBuf>,
    /// Who else has it open. Empty is the only answer that lets a session
    /// drive the panel.
    pub holders: Vec<String>,
    pub wbf: io::Result<PathBuf>,
    pub hwmon_dir: io::Result<PathBuf>,
}

/// Every read-only check, one by one, without deciding anything.
///
/// `root` prefixes every absolute path so the checks can be run against a
/// fake tree; the device passes `/`.
pub fn check_device_parts(root: &Path, fb: Option<&Path>, wbf: Option<&Path>) -> DeviceChecks {
    let at = |absolute: &str| root.join(absolute.trim_start_matches('/'));
    let read = |absolute: &str| -> io::Result<String> {
        std::fs::read_to_string(at(absolute))
            .map(|s| s.trim().to_string())
            .map_err(|e| other(format!("{}: {e}", at(absolute).display())))
    };

    let profile = inkhub_platform::require_supported().and_then(|profile| {
        if profile.id != DeviceId::Remarkable2
            || !matches!(profile.display.backend, DisplayBackend::Remarkable2Swtcon | DisplayBackend::RemarkableVendorQt)
        {
            return Err(unsupported(format!(
                "{} does not drive its panel with the software TCON", profile.name)));
        }
        Ok(profile)
    });

    let fb_name = read("/sys/class/graphics/fb0/name").and_then(|got| {
        if got != FB_NAME {
            return Err(unsupported(format!(
                "{} reads {got:?}, not the proved {FB_NAME:?}",
                at("/sys/class/graphics/fb0/name").display())));
        }
        Ok(got)
    });
    let geometry = read("/sys/class/graphics/fb0/virtual_size").and_then(|virtual_size| {
        let bpp = read("/sys/class/graphics/fb0/bits_per_pixel")?;
        let stride = read("/sys/class/graphics/fb0/stride")?;
        Ok((virtual_size, bpp, stride))
    });

    let node = fb.map(Path::to_path_buf).unwrap_or_else(|| at("/dev/fb0"));
    let holders = if node.exists() { fb_holders(root, &node) } else { Vec::new() };
    let fb = if node.exists() {
        Ok(node)
    } else {
        Err(other(format!("{} does not exist", node.display())))
    };

    let wbf = match wbf {
        Some(named) if named.is_file() => Ok(named.to_path_buf()),
        Some(named) => Err(other(format!("{}: not a file", named.display()))),
        None => one_wbf(&at("/var/lib/uboot")),
    };

    let hwmon_root = at("/sys/class/hwmon");
    let hwmon_dir = match hwmon_named(&hwmon_root, "sy7636a_temperature") {
        Ok(_) => Ok(hwmon_root),
        Err(e) => Err(e),
    };

    DeviceChecks { profile, fb_name, geometry, fb, holders, wbf, hwmon_dir }
}

/// Every read-only check, in order, before a byte reaches the panel: the
/// first refusal is the answer.
///
/// `root` prefixes every absolute path so the refusals can be run
/// against a fake tree; the device passes `/`.
pub fn check_device(root: &Path, fb: Option<&Path>, wbf: Option<&Path>) -> io::Result<Checked> {
    let checks = check_device_parts(root, fb, wbf);
    checks.profile?;
    checks.fb_name?;
    // The geometry is read for the record and for the report; a read that
    // failed means the attribute is not there, which is a different fb0
    // from the one this was written for.
    checks.geometry?;
    let fb = checks.fb?;
    if !checks.holders.is_empty() {
        return Err(other(format!(
            "{} is held by {} (stop xochitl before InkHub drives the panel)",
            fb.display(), checks.holders.join(", "))));
    }
    let wbf = checks.wbf?;
    let hwmon_dir = checks.hwmon_dir?;
    Ok(Checked { fb, wbf, hwmon_dir })
}

/// Who else has /dev/fb0 open, by name, from the /proc walk the proof
/// supervisor uses. Empty is the only acceptable answer.
pub fn fb_holders(root: &Path, fb: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let me = std::process::id().to_string();
    let proc_dir = root.join("proc");
    let Ok(entries) = std::fs::read_dir(&proc_dir) else { return out };
    for entry in entries.flatten() {
        let pid = entry.file_name().to_string_lossy().to_string();
        if pid == me || !pid.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Ok(fds) = std::fs::read_dir(entry.path().join("fd")) else { continue };
        for fd in fds.flatten() {
            let Ok(target) = std::fs::read_link(fd.path()) else { continue };
            if target == fb || target == Path::new("/dev/fb0") {
                let comm = std::fs::read_to_string(entry.path().join("comm"))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                out.push(format!("pid {pid} ({comm})"));
                break;
            }
        }
    }
    out.sort();
    out
}

/// The one panel waveform file, or a refusal saying which way it failed.
pub fn one_wbf(dir: &Path) -> io::Result<PathBuf> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| other(format!("{}: {e}", dir.display())))?;
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "wbf") && p.is_file())
        .collect();
    found.sort();
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(other(format!("no .wbf under {}: the panel tables are not there", dir.display()))),
        n => Err(other(format!(
            "{n} .wbf files under {}: which panel this is cannot be guessed", dir.display()))),
    }
}

/// The hwmon directory carrying `name`.
pub fn hwmon_named(dir: &Path, name: &str) -> io::Result<PathBuf> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| other(format!("{}: {e}", dir.display())))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if std::fs::read_to_string(path.join("name")).is_ok_and(|n| n.trim() == name) {
            return Ok(path);
        }
    }
    Err(other(format!("no hwmon named {name} under {}", dir.display())))
}

// ---------------------------------------------------------------------
// The governor
// ---------------------------------------------------------------------

/// The CPU governor, held at `performance` for the life of the session.
///
/// # The measurement this exists for
///
/// The generator has 82 ms of buffer for an eight-phase pass and walks
/// the whole rectangle whatever it publishes. At the tablet's ondemand
/// governor the cores sit at 792 MHz, a pass takes longer than the
/// buffer, and the deadline detector parks and blanks: that is session
/// s3 of 16 September 2026. At 1.2 GHz every stage completed with margin
/// (pass max 51 ms against 82 ms of buffer), which is session s5, the
/// one on the glass. The clock is part of the drive, not a tuning
/// preference.
///
/// # What it writes, and the permission for it
///
/// One file: `scaling_governor` of the single cpufreq policy this SoC
/// has (policy0, related_cpus "0 1"; cpu1's cpufreq directory is a
/// symlink to the same policy). The previous value is read once and
/// written back on a clean end, before a suspend, on SIGTERM, and by the
/// neutral helper on every other path. It is the one sysfs write the
/// session makes outside its own tree, the operator allowed it on
/// 16 September 2026, and it is volatile: a reboot restores the board
/// default.
///
/// THE Drop IS NOT THE GUARANTEE, and the doc comment used to imply it
/// was. `panic = "abort"` in the release profile runs no destructor, and
/// neither does SIGKILL or the OOM killer. What actually holds is the
/// helper: `inkhub.service`'s ExecStopPost runs
/// `remarkable2-fb-neutral --governor ondemand` after the main process is
/// gone, whatever took it, and it prefers the value written down in
/// [`GOVERNOR_RECORD`] over the one on its command line. The Drop is the
/// tidy path, not the backstop.
///
/// # Held per refresh, with a hold-over, and what that reverses
///
/// Round 1 held `performance` for the whole session, as it was proved: a
/// clock that drops back between two taps is a clock that has to climb
/// again inside the next waveform, which is the fault session s3
/// photographed. That is right for a proof and expensive for a reader,
/// so the hold is a property of the drive again, kept for
/// [`GOVERNOR_HOLD_OVER`] past the raise that took it (and not past the
/// last drive: see the constant). THE STAMP IS TAKEN HERE,
/// inside [`Governor::hold`], and not in the caller: `hold` is
/// idempotent, so the open-time hold, the resume and every per-drive
/// raise all stamp through one line of code and nothing else has to know
/// which of them happened.
///
/// A board with no cpufreq tree leaves this disabled, once, out loud,
/// and then holds nothing, records nothing and restores nothing.
pub struct Governor {
    /// The policy files, in a stable order, and what was in the first of
    /// them before we wrote.
    policies: Vec<PathBuf>,
    previous: Option<String>,
    held: Cell<bool>,
    /// When the clock was last taken. Set on the transition from
    /// not-held to held, cleared by the restore; `None` means the clock
    /// was never ours and there is nothing to put back.
    since: Cell<Option<Instant>>,
    /// The journal must not become a log of clock changes: the first
    /// raise and the first restore are said out loud, and after that
    /// they are counted and the count is said at a quiesce and at the
    /// session's end.
    raises: Cell<u32>,
    restores: Cell<u32>,
    said_hold: Cell<bool>,
    said_restore: Cell<bool>,
    /// Where the previous value is written down for the neutral helper,
    /// which runs when this process is already gone.
    record: PathBuf,
}

impl Governor {
    /// Read the policy under `root` without writing anything.
    ///
    /// THE GUARD THE HANDOVER MADE VISIBLE. The live `scaling_governor`
    /// is not trusted as "previous" on its own: a failed restore, or a
    /// second session started by hand at the bench, leaves
    /// `performance` in that file, and a session that adopted it would
    /// have the neutral helper, the `ExecStopPost` and `--select stock`
    /// faithfully put `performance` back for ever. So a readable
    /// [`GOVERNOR_RECORD`] wins over the live read, and `performance` is
    /// refused as a previous value either way.
    ///
    /// What the refusal then costs is said out loud, because it looks
    /// like a pass and measures nothing: with no previous value this
    /// governor never raises, never stamps, never writes the record and
    /// never restores, and the board runs at whatever the last session
    /// left behind. The journal line is what the operator reads at the
    /// governor sitting before any number is taken.
    pub fn open(root: &Path) -> Self {
        let mut policies = policy_files(root);
        policies.sort();
        policies.dedup();
        let record = root.join(GOVERNOR_RECORD.trim_start_matches('/'));
        let usable = |value: &String| !value.is_empty() && value.as_str() != "performance";
        let written = std::fs::read_to_string(&record).ok()
            .map(|s| s.trim().to_string()).filter(usable);
        let live = policies.first().and_then(|p| {
            std::fs::read_to_string(p).ok().map(|s| s.trim().to_string())
        });
        let previous = written.or_else(|| live.clone().filter(usable));
        if previous.is_none() && live.as_deref() == Some("performance") {
            say!("inkhub-platform-linux: swtcon: scaling_governor already reads performance and \
                  {} has no value in it, so this session REFUSES to adopt performance as the \
                  board's own governor. It will hold nothing and restore nothing, and the clock \
                  stays wherever the last session left it. Run the neutral helper and reboot \
                  before taking any governor measurement.", record.display());
        }
        if policies.is_empty() {
            say!("inkhub-platform-linux: swtcon: no cpufreq policy under {}; the clock stays as \
                  the board set it, and a core that drops below 1.2 GHz will show as a missed \
                  frame", root.join(CPUFREQ_DIR.trim_start_matches('/')).display());
            return Self::disabled(record);
        }
        if previous.is_none() {
            return Self::disabled(record);
        }
        Self::fresh(policies, previous, record)
    }

    /// A governor that holds nothing: no policy to write, or a previous
    /// value this session refused to adopt.
    fn disabled(record: PathBuf) -> Self { Self::fresh(Vec::new(), None, record) }

    fn fresh(policies: Vec<PathBuf>, previous: Option<String>, record: PathBuf) -> Self {
        Self {
            policies,
            previous,
            held: Cell::new(false),
            since: Cell::new(None),
            raises: Cell::new(0),
            restores: Cell::new(0),
            said_hold: Cell::new(false),
            said_restore: Cell::new(false),
            record,
        }
    }

    /// Write `performance`. Idempotent; says so once.
    ///
    /// The value being replaced is written down first, on tmpfs, because
    /// the paths that put it back when this process is gone (SIGKILL, an
    /// OOM, a panic under panic=abort) have nothing else to read: see
    /// [`GOVERNOR_RECORD`] and `remarkable2-fb-neutral --governor`.
    pub fn hold(&self) -> io::Result<()> {
        self.hold_at(Instant::now())
    }

    /// The same, at an instant the caller names, so the hold-over can be
    /// driven by an injected clock rather than by a sleep.
    pub fn hold_at(&self, now: Instant) -> io::Result<()> {
        if self.previous.is_none() || self.held.get() {
            return Ok(());
        }
        let previous = self.previous.as_deref().unwrap_or("unknown");
        self.write_record(previous);
        write_all(&self.policies, "performance")?;
        self.held.set(true);
        self.since.set(Some(now));
        self.raises.set(self.raises.get() + 1);
        if !self.said_hold.replace(true) {
            say!("inkhub-platform-linux: swtcon: governor performance for this drive and \
                  {} ms after it (was {previous}), the one sysfs write outside inkhub-dev; \
                  said once, then counted",
                governor_hold_over().as_millis());
        }
        Ok(())
    }

    /// Put the board's own governor back. The sleep path, the exit, and
    /// every way out of a session run through here.
    pub fn restore(&self) {
        if !self.held.get() {
            return;
        }
        let Some(previous) = self.previous.as_deref() else { return };
        match write_all(&self.policies, previous) {
            Ok(()) => {
                self.held.set(false);
                self.since.set(None);
                self.restores.set(self.restores.get() + 1);
                let _ = std::fs::remove_file(&self.record);
                // SAID EVERY TIME WHEN THIS IS THE SITTING. Gate 13's
                // whole read is "open a book, put the tablet down, touch
                // nothing, and watch for the restore line one hold-over
                // later", and said-once spends that line at Home before
                // the operator has opened anything. A session that has
                // not been asked for a short hold-over says it once, as
                // before, and the journal stays a journal.
                if !self.said_restore.replace(true) || governor_hold_over_is_set() {
                    say!("inkhub-platform-linux: swtcon: governor {previous} restored after the \
                          {} ms hold-over (restore {} of this session)",
                        governor_hold_over().as_millis(), self.restores.get());
                }
            }
            Err(e) => say!("inkhub-platform-linux: swtcon: the governor would not go back to \
                            {previous} ({e}); run the neutral helper"),
        }
    }

    /// When the clock was taken, or none when it is not ours.
    pub fn since(&self) -> Option<Instant> { self.since.get() }

    /// How many raises and how many restores this session has made.
    pub fn counts(&self) -> (u32, u32) { (self.raises.get(), self.restores.get()) }

    /// The count, said at a quiesce and at the session's end.
    pub fn say_counts(&self) {
        let (raises, restores) = self.counts();
        if raises == 0 && restores == 0 {
            return;
        }
        say!("inkhub-platform-linux: swtcon: governor {raises} raise(s) and {restores} \
              restore(s) so far; the clock is {}",
            if self.held.get() { "performance" } else { self.previous.as_deref().unwrap_or("the board value") });
    }

    /// Has the hold-over run out on the hold this governor is holding?
    /// False when the clock was never ours, which is the board with no
    /// cpufreq tree and the session that refused to adopt `performance`.
    pub fn hold_over_elapsed(&self, now: Instant) -> bool {
        self.since.get()
            .is_some_and(|since| now.saturating_duration_since(since) >= governor_hold_over())
    }

    /// Put the board's governor back if the hold-over has run out AND
    /// nothing is in flight. `idle` is the caller's own probe of the
    /// runtime, which only [`Display`] can take; the clock is never
    /// lowered with a drive in flight.
    /// TRUE IS WHAT `restore` ACHIEVED, NOT WHAT IT WAS ASKED FOR. A
    /// sysfs write that fails leaves `held` set, `since` stamped and the
    /// record in place, and `restore` says a line and returns; an
    /// unconditional `true` here reported that as a relax, the server
    /// cleared its `hold_pending`, `wait_ms()` dropped the governor term
    /// and the child loop went back to `poll(-1)` with the clock still
    /// at `performance` and nothing left to bring it down. That is the
    /// exact shape `hold_pending &= !relaxed` was added to prevent,
    /// reached by the other door.
    pub fn relax(&self, now: Instant, idle: bool) -> bool {
        if !self.hold_over_elapsed(now) || !idle {
            return false;
        }
        self.restore();
        !self.held.get()
    }

    /// The tmpfs note the neutral helper reads. A failure here is said
    /// out loud and does not stop the session: the helper then falls back
    /// to the board default it was given on its own command line.
    fn write_record(&self, previous: &str) {
        let result = self.record.parent()
            .map(std::fs::create_dir_all)
            .unwrap_or(Ok(()))
            .and_then(|()| std::fs::write(&self.record, format!("{previous}\n")));
        if let Err(e) = result {
            say!("inkhub-platform-linux: swtcon: could not write {} ({e}); if this session dies \
                  without putting the clock back, the neutral helper will use the board default \
                  it was given rather than {previous}", self.record.display());
        }
    }

    /// Where the previous value is written down for the neutral helper.
    pub fn record_path(&self) -> &Path { &self.record }

    /// True when a policy was found and the clock is ours to hold.
    pub fn is_available(&self) -> bool { self.previous.is_some() }

    /// True while `performance` is ours.
    pub fn is_held(&self) -> bool { self.held.get() }

    /// What the policy reads now, for a test or a log line.
    pub fn current(&self) -> Option<String> {
        self.policies.first()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|s| s.trim().to_string())
    }

    /// What was there before the session took the clock.
    pub fn previous(&self) -> Option<&str> { self.previous.as_deref() }
}

impl Drop for Governor {
    fn drop(&mut self) {
        self.restore();
        self.say_counts();
    }
}

/// Every distinct `scaling_governor` on this board: the policy shape
/// first (what the i.MX7D has), the per-core shape as a fallback, with
/// symlinked duplicates resolved so one policy is written once.
fn policy_files(root: &Path) -> Vec<PathBuf> {
    let cpu_dir = root.join(CPUFREQ_DIR.trim_start_matches('/'));
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(cpu_dir.join("cpufreq")) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with("policy") {
                push_policy(&mut out, entry.path().join("scaling_governor"));
            }
        }
    }
    if out.is_empty() {
        if let Ok(entries) = std::fs::read_dir(&cpu_dir) {
            for entry in entries.flatten() {
                if entry.file_name().to_string_lossy().starts_with("cpu") {
                    push_policy(&mut out, entry.path().join("cpufreq/scaling_governor"));
                }
            }
        }
    }
    out
}

/// One policy is written once: cpu1 cpufreq is a symlink to cpu0 on this
/// SoC, so the paths are resolved before they are collected.
fn push_policy(out: &mut Vec<PathBuf>, path: PathBuf) {
    if !path.is_file() {
        return;
    }
    let real = std::fs::canonicalize(&path).unwrap_or(path);
    if !out.contains(&real) {
        out.push(real);
    }
}

fn write_all(paths: &[PathBuf], value: &str) -> io::Result<()> {
    for path in paths {
        std::fs::write(path, value).map_err(|e| other(format!("{}: {e}", path.display())))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------
// The real-time probe
// ---------------------------------------------------------------------

/// Can this process put a thread on SCHED_FIFO?
///
/// The generator and vsync threads run at 49 and 98. If the kernel
/// refuses (no CAP_SYS_NICE, or an RT runtime of zero) the crate logs a
/// warning and carries on at normal priority, and a generator that can
/// be descheduled by the renderer misses its tick: the panel then gets
/// neutral frames inside a waveform, which is the one thing the deadline
/// detector exists to stop. That combination has never run on this
/// panel, so the adapter refuses to open rather than finding out on the
/// glass.
///
/// The probe puts the calling thread on FIFO 1 and takes it straight
/// back off.
fn real_time_is_available() -> io::Result<()> {
    // SAFETY: two plain libc calls against the calling thread (pid 0).
    unsafe {
        let wanted = libc::sched_param { sched_priority: 1 };
        if libc::sched_setscheduler(0, libc::SCHED_FIFO, &wanted) != 0 {
            return Err(other(format!(
                "SCHED_FIFO is refused for this process ({}); the software TCON needs its \
                 generator and vsync threads at real-time priority and has never been run \
                 without them", io::Error::last_os_error())));
        }
        let back = libc::sched_param { sched_priority: 0 };
        if libc::sched_setscheduler(0, libc::SCHED_OTHER, &back) != 0 {
            say!("inkhub-platform-linux: swtcon: the real-time probe could not put this thread \
                  back on SCHED_OTHER: {}", io::Error::last_os_error());
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------
// The display
// ---------------------------------------------------------------------

/// The panel, open, with the generator and vsync threads running.
///
/// Owns a private 1404 x 1872 surface in the shared UI's own pixel
/// format; `libra2-ui`'s `Framebuffer` paints into it exactly as it
/// paints into an mmap on the other two boards, and every update that
/// would have been an `MXCFB_SEND_UPDATE` becomes one
/// [`Display::update`] instead.
pub struct Display {
    /// Dropped first: the panel is parked and blanked before the clock
    /// goes back.
    swtcon: RefCell<Swtcon>,
    surface: SurfaceMemory,
    governor: Governor,
    marker: Cell<u32>,
    checked: Checked,
    /// A raise has happened and its first generator pass has not been
    /// reported yet. See [`first_pass_line`]: with the clock now taken
    /// per refresh, the pass that follows a raise is the one number that
    /// says whether the climb arrived in time, and it belongs in the
    /// journal rather than in a bench sitting nobody is holding.
    pass_wanted: Cell<bool>,
    /// How many neutral frames the journal has been told about, so a
    /// drive that added none says nothing.
    misses_said: Cell<u32>,
}

/// Where the panel image lives.
///
/// It used to be a private `Vec` in this struct and nothing else. The
/// display owner round made it a sealed memfd that the session and the
/// foreground child both map `MAP_SHARED`, so a child paints through the
/// existing blit code into the same pixels the generator reads. THE
/// ADAPTER NEVER UNMAPS WHAT IT DID NOT MAP: the mapping belongs to
/// `libra2-ui`'s `display::Surface`, whose own Drop unmaps and closes.
enum SurfaceMemory {
    Heap(UnsafeCell<Vec<u16>>),
    Mapped { ptr: *mut u16, len: usize },
}

impl SurfaceMemory {
    fn ptr(&self) -> *mut u8 {
        match self {
            // SAFETY: the Vec is owned by this struct and never resized.
            SurfaceMemory::Heap(cell) => unsafe { (*cell.get()).as_mut_ptr() as *mut u8 },
            SurfaceMemory::Mapped { ptr, .. } => *ptr as *mut u8,
        }
    }

    fn bytes(&self) -> usize {
        match self {
            // SAFETY: as above.
            SurfaceMemory::Heap(cell) => (unsafe { (*cell.get()).len() }) * SURFACE_BYTES_PER_PIXEL,
            SurfaceMemory::Mapped { len, .. } => *len,
        }
    }

    fn words(&self) -> &[u16] {
        match self {
            // SAFETY: as above.
            SurfaceMemory::Heap(cell) => unsafe { &*cell.get() },
            // SAFETY: the caller of `open_over` promised the mapping
            // outlives this Display, and an mmap is page aligned, so u16
            // alignment is free.
            SurfaceMemory::Mapped { ptr, len } =>
                unsafe { std::slice::from_raw_parts(*ptr, *len / SURFACE_BYTES_PER_PIXEL) },
        }
    }
}

/// Neutral frames the detector lets into waveforms before it parks the
/// panel and ends the run, for the life of one runtime.
///
/// One ring's worth. It is a budget for the life of the runtime and not
/// per drive, because that is what the crate counts (`SharedState::misses`
/// is never reset); a session that spends it has a scheduling fault
/// worth ending on, and the journal will have said the count climbing
/// drive by drive before it does.
pub const MISS_BUDGET: u32 = 16;

/// The runtime options session s5 was driven with, and the reasons.
///
/// - `prefetch` 8, and it was 15 (the reader performance round). Vsync
///   does not start a message until this many slots are published or
///   the message is whole, so the number is a head start bought with
///   latency: at 15 the first pan waits for TWO generator passes, 91
///   ms, and at 8 for ONE, 47 ms, because a pass produces eight slots.
///   The 15 was chosen under `ondemand`, where a pass cost 85 to 101 ms
///   and a late one would have cost a frame; the clock is raised before
///   the submit now (see [`Governor`]) and the pass log of s5 under it
///   is 8, 7, 1 and then eights, which is one pass a message with a
///   one-slot pass realigning the groups. At 8 that realigning pass is
///   gone: the sequence is whole groups from the first one, which is
///   what `passes_are_whole_groups_once_vsync_drains` in
///   `vendor/swtcon/src/runtime.rs` holds. A pass that still runs long
///   is a neutral frame and not a dead session, because
///   `allowed_misses` is [`MISS_BUDGET`] rather than the 0 it was when
///   15 was chosen.
/// - `generator_threads` 2: the rectangle's columns split across the two
///   cores; one thread does not keep up with the tick at 1.2 GHz.
/// - `rt`: vsync at 98 and the generator at 49, which is where xochitl
///   puts its own pair, below the kernel irq threads at 50.
/// - `allowed_misses` [`MISS_BUDGET`]: it was 0, one neutral frame inside
///   a waveform being one too many, and on 17 September 2026 (15:53) a
///   single late pan during the first Home frame of a boot ended the
///   session and handed the tablet to stock, with the same build having
///   booted clean two hours earlier. A neutral frame is one lost phase
///   in one region, which the eye may not even find; a boot to stock is
///   the whole tablet. So the detector keeps counting and the run ends
///   only past the budget, and every drive that drained with new misses
///   says so in the journal (see `say_misses`), so the count is read
///   rather than guessed at.
/// - `row_base` 4: settled by the photograph of the ramp.
/// - `idle_blank_ms` [`IDLE_BLANK_MS`], which is 0: the idle blank is
///   written and tested and has never touched this panel. It is armed
///   at the bench with [`IDLE_BLANK_VAR`], in the governor variable's
///   shape, and the wake it depends on says what it cost and is retried
///   as a whole: the crate's own `Framebuffer::unblank` already issued
///   FBIOBLANK(0) five times internally, so the wake was never one
///   transient ioctl from a miss; what the patch added is a retry of
///   the PAIR (the pan write and the blank together) and the line that
///   says the cost, which is the number that decides whether the blank
///   can be armed at all.
pub fn proved_runtime_options() -> RuntimeOptions {
    RuntimeOptions {
        prefetch: 8,
        generator_threads: 2,
        rt: Some(RtPriorities { vsync: RT_VSYNC, generator: RT_GENERATOR }),
        allowed_misses: MISS_BUDGET,
        row_base: 4,
        idle_blank_ms: idle_blank_ms(),
        ..RuntimeOptions::default()
    }
}

/// How long vsync sits with nothing to drive before it drops the rails,
/// in milliseconds, and `0` is never.
///
/// STILL ZERO, AND THE BENCH MOVES IT. A panel that stays unblanked
/// holds VCOM, SDOE and the sy7636a up for nothing, so there is a real
/// saving here; what there is not yet is a measurement on this glass.
/// The failure mode is the wake: the first message after a blank has to
/// bring the rails back inside its own frame budget, and a refused
/// unblank is charged as a miss against `allowed_misses`, which is
/// [`MISS_BUDGET`].
pub const IDLE_BLANK_MS: u32 = 0;

/// The bench-only variable that arms the idle blank, in milliseconds.
///
/// `systemctl set-environment INKHUB_IDLE_BLANK_MS=5000` at the bench,
/// then restart the unit. The same shape as
/// [`GOVERNOR_HOLD_OVER_VAR`]: read once, refused out loud when it is
/// not a number, and the default stands.
pub const IDLE_BLANK_VAR: &str = "INKHUB_IDLE_BLANK_MS";

/// The idle blank this session is using. Read once.
pub fn idle_blank_ms() -> u32 {
    static IDLE_BLANK: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *IDLE_BLANK.get_or_init(|| match std::env::var(IDLE_BLANK_VAR) {
        Err(_) => IDLE_BLANK_MS,
        Ok(value) => match parse_idle_blank(&value) {
            Some(0) => {
                say!("inkhub-platform-linux: swtcon: {IDLE_BLANK_VAR}=0: the rails stay up while \
                      the panel is idle, which is what this build ships");
                0
            }
            Some(ms) => {
                say!("inkhub-platform-linux: swtcon: {IDLE_BLANK_VAR}={ms}: the rails go down \
                      after {ms} ms with nothing to drive, and the next message brings them \
                      back. This was asked for and is not the shipped {IDLE_BLANK_MS}.");
                ms
            }
            None => {
                say!("inkhub-platform-linux: swtcon: {IDLE_BLANK_VAR}={value:?} is not a number \
                      of milliseconds; the idle blank stays at {IDLE_BLANK_MS}");
                IDLE_BLANK_MS
            }
        },
    })
}

/// What one value of the variable means: milliseconds, with `0` for
/// never, and nothing else is a value.
pub fn parse_idle_blank(value: &str) -> Option<u32> { value.trim().parse::<u32>().ok() }

/// Set `FD_CLOEXEC` on every descriptor this process holds on `path`.
///
/// Returns how many it marked. The walk is `/proc/self/fd`, which is the
/// only way to reach a descriptor somebody else's code opened and kept
/// as a raw integer, and it is the answer to the vendored crate's
/// `open(path, O_RDWR)` that this round may not edit: the tarball hash
/// and the patch are a gate.
///
/// A board with no `/proc` says so and marks nothing. It is not an error
/// here because the fake-tree tests stand a Display up on a temporary
/// file, and the failure it would hide is loud on the tablet: the
/// holder walk would name a child.
pub fn close_across_exec(path: &Path) -> usize {
    let entries = match std::fs::read_dir("/proc/self/fd") {
        Ok(entries) => entries,
        Err(e) => {
            say!("inkhub-platform-linux: swtcon: /proc/self/fd could not be walked ({e}), so \
                  {} may cross an exec into a child; `sh startup/fb-holders.sh` is what reads \
                  that at the bench", path.display());
            return 0;
        }
    };
    let mut marked = 0usize;
    for entry in entries.flatten() {
        let Ok(target) = std::fs::read_link(entry.path()) else { continue };
        // The same comparison `fb_holders` makes, and for the same
        // reason: the walk and the mark have to agree about what counts
        // as the node, or one would answer a descriptor the other left.
        if target != path && target != Path::new("/dev/fb0") { continue }
        let Ok(name) = entry.file_name().into_string() else { continue };
        let Ok(fd) = name.parse::<libc::c_int>() else { continue };
        // SAFETY: two plain fcntls on a descriptor this process holds.
        let set = unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFD);
            if flags < 0 { -1 } else { libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC) }
        };
        if set < 0 {
            say!("inkhub-platform-linux: swtcon: FD_CLOEXEC would not go on descriptor {fd} of \
                  {} ({}); a child could inherit the panel node",
                path.display(), io::Error::last_os_error());
            continue;
        }
        marked += 1;
    }
    say!("inkhub-platform-linux: swtcon: {marked} descriptor(s) on {} will close across an exec, \
          so a child holds a socket and a memfd and never the node", path.display());
    marked
}

impl Display {
    /// Check the device, take the clock, and open the panel: the wbf is
    /// parsed, the temperature read with the rails up, the INIT clear
    /// driven (the panel flashes once, to white) and the two threads
    /// started.
    pub fn open() -> io::Result<Self> {
        Self::open_under(Path::new("/"), None, None)
    }

    /// As [`open`](Self::open), with every absolute path under `root` so
    /// the refusals can be exercised against a fake tree.
    pub fn open_under(root: &Path, fb: Option<&Path>, wbf: Option<&Path>) -> io::Result<Self> {
        Self::open_with_surface(root, fb, wbf,
            SurfaceMemory::Heap(UnsafeCell::new(vec![0u16; PANEL_WIDTH * PANEL_HEIGHT])))
    }

    /// The display owner's open: the panel image is a mapping the caller
    /// made and still owns.
    ///
    /// The length is checked FIRST, before any device check, because it
    /// is an argument and not a fact about the board. Nothing here
    /// unmaps: `libra2-ui`'s `display::Surface` owns the mapping and its
    /// own Drop closes it, which is why the field order on `Framebuffer`
    /// puts the surface after the TCON.
    ///
    /// # Safety
    ///
    /// `ptr` must stay valid for `len` bytes for the whole life of the
    /// returned `Display`.
    pub unsafe fn open_over(root: &Path, fb: Option<&Path>, wbf: Option<&Path>,
        ptr: *mut u8, len: usize) -> io::Result<Self> {
        let want = PANEL_WIDTH * PANEL_HEIGHT * SURFACE_BYTES_PER_PIXEL;
        if len != want {
            return Err(other(format!(
                "the panel surface handed to the software TCON is {len} bytes and this panel is \
                 {PANEL_WIDTH}x{PANEL_HEIGHT} at {SURFACE_BYTES_PER_PIXEL} bytes a pixel, which \
                 is {want}")));
        }
        if ptr.is_null() {
            return Err(other("the panel surface handed to the software TCON is a null pointer"));
        }
        Self::open_with_surface(root, fb, wbf, SurfaceMemory::Mapped { ptr: ptr as *mut u16, len })
    }

    fn open_with_surface(root: &Path, fb: Option<&Path>, wbf: Option<&Path>,
        surface: SurfaceMemory) -> io::Result<Self> {
        let checked = check_device(root, fb, wbf)?;
        real_time_is_available()?;
        let governor = Governor::open(root);
        governor.hold()?;
        let options = OpenOptions {
            hwmon_dir: checked.hwmon_dir.clone(),
            temp_offset_c: -2,
            raw_temp_window: Some(RAW_TEMP_WINDOW_C),
            post_unblank: None,
            runtime: proved_runtime_options(),
        };
        let swtcon = match Swtcon::open_with(&checked.fb, &checked.wbf, options) {
            Ok(swtcon) => swtcon,
            Err(e) => {
                governor.restore();
                return Err(other(format!("the software TCON would not open: {e}")));
            }
        };
        // THE NODE MUST NOT CROSS AN EXEC, and the vendored crate opens
        // it without O_CLOEXEC (vendor/swtcon/src/fb.rs, `open(cpath,
        // O_RDWR)`), keeping the raw descriptor for the life of the
        // Swtcon. `std::process::Command` closes no descriptor it did
        // not create, so without this every reader and every app would
        // inherit a live, writable descriptor on /dev/fb0: the walk in
        // `startup/fb-holders.sh` would name them beside the session,
        // and the sentence the four ways back rest on
        // (docs/platform-sdk.md, "only remarkable-session ever opens
        // /dev/fb0 on this board") would be false. Done here, in the
        // parent, after the open: a readdir is not async-signal-safe and
        // has no business in a `pre_exec`.
        close_across_exec(&checked.fb);
        say!("inkhub-platform-linux: swtcon: open on {} with {} ({} C, table {}); \
              {PANEL_WIDTH}x{PANEL_HEIGHT}, {}",
            checked.fb.display(), checked.wbf.display(), swtcon.temperature_c(),
            swtcon.temp_index(),
            phases_line(|mode| swtcon.phase_count(mode)));
        Ok(Self {
            swtcon: RefCell::new(swtcon),
            surface,
            governor,
            marker: Cell::new(0),
            checked,
            // The open-time hold is a raise like any other, so the first
            // frame of the session reports its pass too.
            pass_wanted: Cell::new(true),
            misses_said: Cell::new(0),
        })
    }

    /// The surface the UI paints into: `PANEL_WIDTH * PANEL_HEIGHT` u16
    /// words, row-major, stride [`SURFACE_LINE_LENGTH`] bytes.
    ///
    /// The same contract the mmap has on the other two boards: the
    /// caller writes pixels through this pointer, and the surface lives
    /// as long as the [`Display`].
    pub fn surface_ptr(&self) -> *mut u8 { self.surface.ptr() }

    /// Bytes of that surface.
    pub fn surface_bytes(&self) -> usize { self.surface.bytes() }

    /// Copy the surface out, raw, with no arithmetic on it at all.
    ///
    /// The nibble the panel is driven to is the screenshot's business
    /// and not this one's, so the adapter and the display module's fake
    /// sink agree by having nothing to agree about. A shorter `out` is a
    /// truncated copy; the one caller never passes one.
    pub fn read_surface(&self, out: &mut [u8]) {
        let bytes = self.surface.bytes();
        // SAFETY: the surface pointer is valid for `bytes`, by the Heap
        // Vec's own ownership or by `open_over`'s contract.
        let source = unsafe { std::slice::from_raw_parts(self.surface.ptr(), bytes) };
        let n = out.len().min(bytes);
        out[..n].copy_from_slice(&source[..n]);
    }

    /// The paths this display was opened on.
    pub fn checked(&self) -> &Checked { &self.checked }

    /// The governor this session holds.
    pub fn governor(&self) -> &Governor { &self.governor }

    /// Take the clock, without driving anything.
    ///
    /// The raise a drive takes is [`Display::update`]'s first act, which
    /// is the moment the frame is already rendered. This is the same
    /// raise, available to a caller that knows sooner: the session opens
    /// the touch node beside whichever child owns the panel and calls
    /// this when the finger lands, so the child's software half runs at
    /// 1.2 GHz instead of climbing to it after the frame is made.
    ///
    /// No stamping and no instant here, because [`Governor::hold`]
    /// stamps itself and is idempotent: a second finger inside the
    /// hold-over is not a second raise and does not move the restore.
    ///
    /// A CLOCK IS NOT A FRAME, which is why the failure is a sentence
    /// and not an error: a transient sysfs write failure must not become
    /// a refusal on a path that drives nothing at all.
    pub fn hold_now(&self) {
        let raises_before = self.governor.counts().0;
        if let Err(e) = self.governor.hold() {
            say!("inkhub-platform-linux: swtcon: the governor would not go to performance for \
                  this drive ({e}); driving at whatever the board is running at");
        }
        // A RAISE, AND THE PASS THAT FOLLOWS IT IS THE DECIDING NUMBER.
        // The sitting read it off a journal taken by hand; with the
        // per-refresh clock shipped there is no sitting and the line has
        // to be there on its own. The PASS log is cleared here so that
        // the first record after the drive really is the first pass
        // after this raise, and so the log cannot grow for the life of a
        // session that raises every couple of seconds. The PAN log and
        // its epoch are left alone: clearing those every couple of
        // seconds would quietly redefine every pan statistic as "since
        // the last raise".
        if self.governor.counts().0 != raises_before {
            self.swtcon.borrow().clear_pass_log();
            self.pass_wanted.set(true);
        }
    }

    /// Drive one update. Returns the marker the caller waits on.
    ///
    /// The clock is raised first, if it is not already held. That is the
    /// whole of the per-refresh governor on this side: no stamping and
    /// no instant here, because [`Governor::hold`] stamps itself.
    pub fn update(&self, rect: MxcfbRect, waveform: u32, update_mode: u32) -> io::Result<u32> {
        let (mode, full) = mode_for(waveform, update_mode)?;
        let area = if full { Rect::full() } else { rect_for(rect)? };
        // A CLOCK IS NOT A FRAME. Before this round the hold happened
        // once, at open, where a failure failed the open; on the drive
        // path a `?` would turn a transient sysfs write failure into a
        // refusal, the owner would answer Refused, and the panel would
        // stop updating with no fault, no exit 70 and no OnFailure: the
        // glass frozen and the journal full of refusals. A frame the
        // panel could have driven at the board's own clock is better
        // than no frame, so this is said and the drive goes ahead.
        self.hold_now();
        // THE SURFACE MAY BE WRITTEN BY ANOTHER PROCESS, which is what
        // the display owner round changed here. The old comment said
        // "one thread paints" and that stopped being true the moment the
        // surface became a shared mapping. What holds instead: the crate
        // copies the rect out synchronously inside `submit`
        // (vendor/swtcon/src/swtcon.rs:397 calls build_msg_buffer, which
        // allocates at :718 and fills at :740), and the reply to the
        // client's Update is the barrier, so a child that waits for its
        // reply before painting again cannot tear a queued message. A
        // child that does not wait tears only its own frame.
        //
        // WHICH OF THE TWO CLAIMS THIS COMMENT MAKES. It is about the
        // tearing and not about the aliasing: `words()` is a `&[u16]`
        // over a MAP_SHARED mapping another PROCESS may be writing, and
        // a shared slice promises the compiler the memory does not
        // change for the life of the borrow. Nothing observable follows
        // here, because the crate does one linear copy inside
        // `build_msg_buffer` and reloads nothing, and the only real fix
        // is a volatile read inside `vendor/swtcon`, whose hash is a
        // gate this round does not touch. Recorded so the next reader
        // neither "fixes" it by editing vendor nor reads the model as
        // permitting it.
        let image = self.surface.words();
        let swtcon = self.swtcon.borrow();
        let result = if full {
            swtcon.update_full(image, area, mode)
        } else {
            swtcon.update(image, area, mode)
        };
        if let Err(e) = result {
            return Err(submit_error(e, format!("update {mode:?} refused")));
        }
        let marker = self.marker.get().wrapping_add(1).max(1);
        self.marker.set(marker);
        Ok(marker)
    }

    /// Wait for the panel to have been driven.
    ///
    /// The crate's flush returns when the generator has encoded every
    /// queued message and vsync has panned every published slot and
    /// parked, which is the completion the rest of InkHub means by
    /// `wait_for_update_complete`. A deadline miss comes back as an
    /// error of kind [`io::ErrorKind::TimedOut`]: the detector has
    /// already parked and blanked the panel, the runtime is over, and
    /// the session ends rather than retrying blind.
    pub fn wait(&self, _marker: u32) -> io::Result<()> {
        match self.wait_slice(FLUSH_TIMEOUT)? {
            true => Ok(()),
            false => {
                say!("inkhub-platform-linux: swtcon: the update did not complete inside {} s",
                    FLUSH_TIMEOUT.as_secs());
                Err(display_error("the panel was not driven inside the flush timeout".to_string()))
            }
        }
    }

    /// One bounded look at the drained condition.
    ///
    /// This is what lets the display owner's loop answer a child's Wait
    /// without ever blocking for a whole drive: the crate's flush checks
    /// the drained condition BEFORE it tests the deadline
    /// (vendor/swtcon/src/runtime.rs:1547 to :1553), so a `Duration::ZERO`
    /// slice is one clean read of "drained yet?" and never a sleep.
    ///
    /// A flush timeout is a clean "not yet" and comes back as
    /// `Ok(false)`. A missed deadline is an error: the detector has
    /// already parked and blanked the panel. The one exception to
    /// "never blocks" is that same fault path, where the crate waits up
    /// to two seconds for `is_blanked` once the runtime has aborted
    /// (runtime.rs:1537 to :1545). It is harmless, it happens once, and
    /// it is said here so nobody measures it and files a bug.
    pub fn wait_slice(&self, slice: Duration) -> io::Result<bool> {
        let outcome = slice_outcome(self.swtcon.borrow().flush(slice));
        if matches!(outcome, Ok(true)) {
            self.say_first_pass();
            self.say_misses();
        }
        outcome
    }

    /// Say how many neutral frames have gone into waveforms, when a
    /// drive has just added some.
    ///
    /// The crate's own warning for each one goes through `log`, and this
    /// process installs no logger, so without this line a miss under the
    /// budget would be invisible: the glass would carry a lost phase and
    /// the journal nothing. The count is the crate's, for the life of the
    /// runtime, and the budget beside it says how far the run is from
    /// ending.
    fn say_misses(&self) {
        let now = self.swtcon.borrow().pan_stats().misses;
        let said = self.misses_said.get();
        if now > said {
            self.misses_said.set(now);
            say!("{}", misses_line(now, now - said));
        }
    }

    /// Say the first generator pass after the last raise, once.
    ///
    /// Taken when the drive has drained, which is the first moment the
    /// pass is in the log and the numbers are final. A drive that
    /// produced no pass at all (a message the crate answered from the
    /// ring) leaves the flag set for the next one rather than saying a
    /// line about nothing.
    fn say_first_pass(&self) {
        if !self.pass_wanted.get() {
            return;
        }
        let records = self.swtcon.borrow().pass_records();
        if let Some(line) = first_pass_line(&records) {
            self.pass_wanted.set(false);
            say!("{line}");
        }
    }

    /// Put the board's own governor back when the hold-over has run out
    /// and the runtime is idle. True when it did.
    ///
    /// The idle probe is `flush(Duration::ZERO)`, a single non-blocking
    /// check of the drained condition, and it is taken only after the
    /// hold-over has elapsed, so an ordinary pump costs one `Cell` read.
    pub fn relax(&self, now: Instant) -> bool {
        if !self.governor.hold_over_elapsed(now) {
            return false;
        }
        let idle = self.swtcon.borrow().flush(Duration::ZERO).is_ok();
        self.governor.relax(now, idle)
    }

    /// The sleep path, before systemd-suspend.service: flush, park on
    /// the neutral slot, blank (rails off), stop both threads, and put
    /// the board's governor back.
    pub fn quiesce(&self) -> io::Result<()> {
        let outcome = self.swtcon.borrow_mut().quiesce(FLUSH_TIMEOUT);
        self.governor.restore();
        self.governor.say_counts();
        match outcome {
            Ok(()) => {
                say!("inkhub-platform-linux: swtcon: quiesced: panel parked on the neutral slot, \
                      rails off, threads stopped, governor restored");
                Ok(())
            }
            Err(e) => Err(display_error(format!("the panel would not quiesce cleanly: {e}"))),
        }
    }

    /// Come back from [`quiesce`](Self::quiesce): the clock is taken
    /// again, the temperature read again with the rails up, and both
    /// threads start. `clear` drives the INIT waveform first, which
    /// leaves the panel white and forgets what it was showing; the
    /// session takes `false` and repaints with a GC16 full instead.
    pub fn resume(&self, clear: bool) -> io::Result<()> {
        let raises_before = self.governor.counts().0;
        self.governor.hold()?;
        // A wake takes the clock again, so the pass after it is reported
        // like any other raise: the first frame back is the one most
        // likely to be late.
        if self.governor.counts().0 != raises_before {
            self.swtcon.borrow().clear_pass_log();
            self.pass_wanted.set(true);
        }
        // The mutable borrow is bound and dropped before the match: a
        // borrow_mut() in the scrutinee lives for the whole match, and
        // the immutable borrow in the Ok arm then panics ("RefCell
        // already mutably borrowed"), which is what ended the first wake
        // on the glass, 16 September 2026, and handed the tablet to
        // stock through the recovery unit.
        let outcome = self.swtcon.borrow_mut().resume(clear);
        match outcome {
            Ok(()) => {
                let (temp, table) = {
                    let swtcon = self.swtcon.borrow();
                    (swtcon.temperature_c(), swtcon.temp_index())
                };
                say!("inkhub-platform-linux: swtcon: resumed at {} C (table {})", temp, table);
                Ok(())
            }
            Err(e) => Err(display_error(format!("the panel would not resume: {e}"))),
        }
    }

    /// True while the threads are stopped and the panel is blanked.
    pub fn is_quiesced(&self) -> bool { self.swtcon.borrow().is_quiesced() }

    /// The panel temperature the tables are chosen at, for a status line.
    pub fn temperature_c(&self) -> i32 { self.swtcon.borrow().temperature_c() }
}

/// The first generator pass after a governor raise, as one line.
///
/// `us` is how long the pass took and `avail_after` how many published
/// slots vsync still had to pan when it finished: the margin the pacing
/// had. The sitting's own fallback rule was a pass over 60 ms or an
/// `avail_after` below 4, so both bounds are in the line and an operator
/// reading the journal does not have to remember them.
///
/// `None` when the log holds no pass at all, which is a drive the crate
/// answered without asking the generator for anything.
pub fn first_pass_line(records: &[PassRecord]) -> Option<String> {
    let first = records.first()?;
    Some(format!(
        "inkhub-platform-linux: swtcon: first pass after the governor raise: {} us over {} \
         phase(s), {} slot(s) left for vsync (over 60000 us, or under 4 slots, is the \
         hold-over's own fallback)",
        first.us, first.phases, first.avail_after))
}

/// Every mode's phase count at the temperature the panel opened on, in
/// the pack's own table order.
///
/// ALL SEVEN AND NOT FOUR. The open line named Du, Gc16, Gl16 and A2,
/// which are the four this panel has been driven with; the pack carries
/// three more ([`Mode::Gc16Regal`], [`Mode::Gl16Regal`], [`Mode::Du4`])
/// and their phase counts are the first thing anybody asking whether
/// REGAL is worth driving would want, and the only place they could
/// have come from was a rebuild with a print in it. Every drive here is
/// phases times 11.76 ms, so this line is the price list for the whole
/// waveform pack in one sentence.
///
/// A mode the pack has no waveform for at this temperature reads 0,
/// which is what the four already did.
pub fn phases_line(count: impl Fn(Mode) -> Option<u32>) -> String {
    let mut line = String::from("phases");
    for mode in Mode::ALL {
        line.push_str(&format!(" {mode:?} {}", count(mode).unwrap_or(0)));
    }
    line
}

/// The line `say_misses` writes: the running count, what the last drive
/// added, and the budget the run ends past.
pub fn misses_line(total: u32, added: u32) -> String {
    format!(
        "inkhub-platform-linux: swtcon: {total} neutral frame(s) have gone into waveforms \
         this session (+{added} in the last drive); the run ends past {MISS_BUDGET}"
    )
}

/// A fault in the drive itself: the kind the session ends on rather than
/// paints over. Distinct from the refusals at open, which are
/// `Unsupported`, and from a bad argument, which is `InvalidInput`.
fn display_error(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, message)
}

/// How one crate submit refusal becomes this adapter's error, and it is
/// the round's "a refusal is not a fault" rule applied at the last place
/// it was not.
///
/// Only the deadline detector's abort parks and blanks the panel, and
/// only that goes through [`display_error`] to `ErrorKind::TimedOut`,
/// which is the one kind the display owner and `fb.rs`'s own send arm
/// treat as a fault. `Swtcon::submit` can also answer `NoWaveform` (a
/// (mode, temp) lookup outside the loaded pack) and `BufferSize`, and
/// neither of those is a drive failure: with every kind mapped to
/// `TimedOut` a lookup miss provoked by a child's request parked the
/// panel, exited 70 and handed the tablet to stock. `pick_temp_idx`
/// clamps, so the reachable path is narrow; the rule is written the safe
/// way round regardless, so a new crate error kind lands on the refusal
/// side.
fn submit_error(error: Error, what: String) -> io::Error {
    match error {
        e @ Error::DeadlineMissed(_) => display_error(format!("{what}: {e}")),
        e => io::Error::other(format!("{what}: {e}")),
    }
}

/// How one crate flush answer becomes this adapter's.
///
/// Separated from [`Display::wait_slice`] so the mapping can be tested
/// with no panel at all: `Swtcon` has only path constructors, so one
/// cannot be stood up off the device.
fn slice_outcome(result: Result<(), Error>) -> io::Result<bool> {
    match result {
        Ok(()) => Ok(true),
        Err(Error::FlushTimeout) => Ok(false),
        Err(e) => {
            say!("inkhub-platform-linux: swtcon: the update did not complete: {e}");
            Err(display_error(format!("the panel was not driven: {e}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_tree(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("inkhub-rm2-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["sys/class/graphics/fb0", "sys/class/hwmon/hwmon1", "var/lib/uboot", "dev", "proc"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        for (path, value) in [
            ("sys/class/graphics/fb0/name", FB_NAME),
            ("sys/class/graphics/fb0/virtual_size", FB_VIRTUAL_SIZE),
            ("sys/class/graphics/fb0/bits_per_pixel", FB_BITS_PER_PIXEL),
            ("sys/class/graphics/fb0/stride", FB_STRIDE),
            ("sys/class/hwmon/hwmon1/name", "sy7636a_temperature"),
            ("sys/class/hwmon/hwmon1/temp0", "22"),
            ("dev/fb0", ""),
            ("var/lib/uboot/320_R467_AF4731_ED103TC2C6_VB3300-KCD_TC.wbf", "not a waveform"),
        ] {
            std::fs::write(root.join(path), value).unwrap();
        }
        root
    }

    /// The tablet shape: one policy, two related cpus, cpu1 a symlink.
    fn cpufreq_tree(root: &Path, governor: &str) {
        let policy = root.join("sys/devices/system/cpu/cpufreq/policy0");
        std::fs::create_dir_all(&policy).unwrap();
        std::fs::write(policy.join("scaling_governor"), format!("{governor}\n")).unwrap();
        std::fs::write(policy.join("related_cpus"), "0 1\n").unwrap();
        for core in 0..2 {
            let cpu = root.join(format!("sys/devices/system/cpu/cpu{core}"));
            std::fs::create_dir_all(&cpu).unwrap();
            std::os::unix::fs::symlink(&policy, cpu.join("cpufreq")).unwrap();
        }
    }

    #[test]
    fn the_policy_maps_to_the_panel_table_and_nothing_else() {
        assert_eq!(mode_for(WAVEFORM_MODE_DU, UPDATE_MODE_PARTIAL).unwrap(), (Mode::Du, false));
        assert_eq!(mode_for(WAVEFORM_MODE_AUTO, UPDATE_MODE_PARTIAL).unwrap(), (Mode::Gl16, false));
        assert_eq!(mode_for(WAVEFORM_MODE_GC16, UPDATE_MODE_FULL).unwrap(), (Mode::Gc16, true));
        // Dark mode: the reader has already inverted the frame, so the
        // eclipse waveforms land on the same two modes as their
        // light-mode pair, exactly as they do on the reMarkable 1.
        assert_eq!(mode_for(WAVEFORM_MODE_GCK16, UPDATE_MODE_FULL).unwrap(), (Mode::Gc16, true));
        assert_eq!(mode_for(WAVEFORM_MODE_GLKW16, UPDATE_MODE_PARTIAL).unwrap(), (Mode::Gl16, false));
        // Every waveform the tree does not emit is refused rather than
        // driven as something else. A2 is the panel's fastest mode and
        // the obvious one for ink, and it stays refused until the bench
        // has seen it: a silent inheritance is how a panel ends up
        // showing the wrong thing with nothing in the log.
        for waveform in [0, 3, 4, 5, 6, 7, 8, 11, 256] {
            let err = mode_for(waveform, UPDATE_MODE_PARTIAL).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::Unsupported, "waveform {waveform}");
        }
        assert_eq!(mode_for(WAVEFORM_MODE_GC16, 2).unwrap_err().kind(), io::ErrorKind::Unsupported);
    }

    #[test]
    fn a_rect_arrives_in_panel_coordinates_and_is_clipped_to_the_glass() {
        let whole = rect_for(MxcfbRect { top: 0, left: 0, width: 1404, height: 1872 }).unwrap();
        assert_eq!((whole.x1, whole.y1, whole.x2, whole.y2), (0, 0, 1403, 1871));
        let box_ = rect_for(MxcfbRect { top: 736, left: 502, width: 400, height: 400 }).unwrap();
        assert_eq!((box_.x1, box_.y1, box_.x2, box_.y2), (502, 736, 901, 1135));
        let over = rect_for(MxcfbRect { top: 1800, left: 1400, width: 400, height: 400 }).unwrap();
        assert_eq!((over.x1, over.y1, over.x2, over.y2), (1400, 1800, 1403, 1871));
        for outside in [
            MxcfbRect { top: 0, left: 1404, width: 10, height: 10 },
            MxcfbRect { top: 1872, left: 0, width: 10, height: 10 },
            MxcfbRect { top: 0, left: 0, width: 0, height: 10 },
            MxcfbRect { top: 0, left: 0, width: 10, height: 0 },
        ] {
            assert!(rect_for(outside).is_err(), "{outside:?}");
        }
        // A full update is the whole panel whatever rect it names: the
        // flash is there to clean the page, not to redraw a widget.
        let full = Rect::full();
        assert_eq!((full.x1, full.y1, full.x2, full.y2), (0, 0, 1403, 1871));
    }

    #[test]
    fn a_drive_that_let_neutral_frames_in_says_the_count_and_the_budget() {
        let line = misses_line(3, 1);
        assert!(line.contains("3 neutral frame(s)"), "{line}");
        assert!(line.contains("(+1 in the last drive)"), "{line}");
        assert!(line.ends_with("the run ends past 16"), "{line}");
    }

    #[test]
    fn the_runtime_options_are_the_ones_that_ran_on_the_glass() {
        let options = proved_runtime_options();
        // EIGHT SINCE THE READER PERFORMANCE ROUND, and it was 15. One
        // generator pass publishes eight slots, so this is the number of
        // passes vsync waits for before the first pan: one at 8 (47 ms),
        // two at 15 (91 ms). See the doc comment for why 15 was right
        // under ondemand and is not right now.
        assert_eq!(options.prefetch, 8);
        assert_eq!(options.generator_threads, 2);
        // Sixteen since 17 September 2026: one late pan is a lost phase,
        // not a boot to stock.
        assert_eq!(options.allowed_misses, MISS_BUDGET);
        assert_eq!(MISS_BUDGET, 16);
        assert_eq!(options.row_base, 4);
        assert_eq!(options.idle_blank_ms, 0, "the idle blank waits for the bench");
        assert_eq!(options.rt, Some(RtPriorities { vsync: 98, generator: 49 }));
    }

    /// THE OPEN LINE PRICES THE WHOLE PACK. Seven modes, in the pack's
    /// own table order, each with the phases it costs at the temperature
    /// the panel opened on. The four the panel has been driven with were
    /// the only ones it named, so the REGAL pair and DU4 could be
    /// priced only by a rebuild with a print in it.
    #[test]
    fn the_open_line_prices_every_mode_the_pack_carries() {
        // The counts of session s5 for the four that have been driven,
        // and a pack with no REGAL pair and no DU4 at this temperature,
        // which is the case the `unwrap_or(0)` is for.
        let driven = |mode: Mode| match mode {
            Mode::Du => Some(31),
            Mode::Gc16 => Some(46),
            Mode::Gl16 => Some(46),
            Mode::A2 => Some(12),
            _ => None,
        };
        assert_eq!(phases_line(driven),
            "phases Du 31 Gc16 46 Gl16 46 Gc16Regal 0 Gl16Regal 0 A2 12 Du4 0");
        // Every mode the crate has, and in ITS order rather than one
        // written out here: a variant added to the pack appears in this
        // line without anybody remembering to add it.
        let line = phases_line(|_| Some(7));
        for mode in Mode::ALL {
            assert!(line.contains(&format!("{mode:?} 7")), "{mode:?} is not in {line}");
        }
        assert_eq!(line.split_whitespace().count(), 1 + 2 * Mode::ALL.len());
    }

    /// THE LINE THE BENCH READS THE GATE OFF. Two of gate 13's three
    /// fallback columns were never taken as a number, and this line is
    /// what fills them without a sitting; it is a pure function of the
    /// pass log, so it is checked here rather than on a tablet.
    #[test]
    fn the_first_pass_line_says_the_first_pass_and_the_two_bounds() {
        fn pass(us: u32, phases: u32, avail_after: i32) -> PassRecord {
            PassRecord { at_us: 0, phases, us, avail_before: 8, avail_after }
        }
        // A drive the crate answered out of the ring asked the generator
        // for nothing, and a line about nothing is not said.
        assert_eq!(first_pass_line(&[]), None);
        // The first record is the pass after the raise, and its three
        // numbers are the ones the fallback rule is written in.
        let line = first_pass_line(&[pass(47_123, 4, 8)]).expect("a pass was logged");
        assert!(line.contains("47123 us"), "{line}");
        assert!(line.contains("4 phase(s)"), "{line}");
        assert!(line.contains("8 slot(s)"), "{line}");
        assert!(line.contains("over 60000 us, or under 4 slots"),
            "the bounds are in the line so the operator need not remember them: {line}");
        // And only the first: what happens later in the session is not
        // the pass this line is about.
        assert_eq!(first_pass_line(&[pass(47_123, 4, 8), pass(85_542, 8, 1)]), Some(line));
    }

    /// The idle blank knob, in the governor variable's shape: zero
    /// ships, the bench moves it, and a value that is not a number of
    /// milliseconds is refused rather than guessed at.
    #[test]
    fn the_idle_blank_is_a_knob_whose_default_is_still_off() {
        assert_eq!(IDLE_BLANK_MS, 0, "the idle blank waits for the bench");
        assert_eq!(IDLE_BLANK_VAR, "INKHUB_IDLE_BLANK_MS");
        assert_eq!(parse_idle_blank("0"), Some(0));
        assert_eq!(parse_idle_blank("5000"), Some(5_000));
        assert_eq!(parse_idle_blank(" 250 "), Some(250));
        for value in ["", " ", "x", "5s", "-1", "5000ms", "1.5"] {
            assert_eq!(parse_idle_blank(value), None, "{value:?}");
        }
        // Nothing in this process's environment, so the shipped value is
        // what the options carry.
        assert!(std::env::var(IDLE_BLANK_VAR).is_err(),
            "this test runs with a clean environment");
        assert_eq!(idle_blank_ms(), IDLE_BLANK_MS);
    }

    #[test]
    fn the_device_checks_refuse_every_way_the_panel_can_be_wrong() {
        // The profile is not this board on the bench, so the first check
        // refuses before any path is read. That is the check that keeps
        // this adapter off a Kobo and off a reMarkable 1.
        let root = fake_tree("checks");
        let err = check_device(&root, None, None).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Unsupported, "{err}");

        // The rest of the checks, as pure functions, against the same
        // fake tree: what they read is what the proof read on the unit.
        let uboot = root.join("var/lib/uboot");
        assert!(one_wbf(&uboot).is_ok());
        std::fs::write(uboot.join("second.wbf"), "another panel").unwrap();
        let err = one_wbf(&uboot).unwrap_err();
        assert!(err.to_string().contains("2 .wbf files"), "{err}");
        std::fs::remove_file(uboot.join("second.wbf")).unwrap();
        std::fs::remove_file(uboot.join("320_R467_AF4731_ED103TC2C6_VB3300-KCD_TC.wbf")).unwrap();
        let err = one_wbf(&uboot).unwrap_err();
        assert!(err.to_string().contains("no .wbf"), "{err}");

        // hwmon by name and never by index: the tablet showed five nodes
        // where the record had four.
        let hwmon = root.join("sys/class/hwmon");
        assert_eq!(hwmon_named(&hwmon, "sy7636a_temperature").unwrap(), hwmon.join("hwmon1"));
        assert!(hwmon_named(&hwmon, "max77818_battery").is_err());

        // Nothing holds fb0 in a tree with no processes in it, and the
        // walk survives a /proc that is not one.
        assert!(fb_holders(&root, &root.join("dev/fb0")).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_framebuffer_name_is_the_only_sysfs_value_the_open_is_gated_on() {
        // THE COLD-BOOT CASE. On a --select inkhub boot xochitl never
        // runs, so nothing has configured fb0 and it carries the mxsfb
        // probe default. The crate writes 260 x 1408 x 17 at 32 bpp
        // itself and refuses what the kernel commits if it differs, so
        // the three geometry attributes here are a report, not a gate.
        let root = fake_tree("fb-name");
        let parts = check_device_parts(&root, None, None);
        assert!(parts.fb_name.is_ok());
        assert_eq!(parts.geometry.unwrap(),
            (FB_VIRTUAL_SIZE.to_string(), FB_BITS_PER_PIXEL.to_string(), FB_STRIDE.to_string()));
        assert!(parts.wbf.is_ok());
        assert!(parts.hwmon_dir.is_ok());
        assert!(parts.holders.is_empty());

        for (attribute, value) in [
            ("sys/class/graphics/fb0/virtual_size", "1404,1872"),
            ("sys/class/graphics/fb0/bits_per_pixel", "16"),
            ("sys/class/graphics/fb0/stride", "2808"),
        ] {
            std::fs::write(root.join(attribute), value).unwrap();
        }
        let parts = check_device_parts(&root, None, None);
        assert!(parts.fb_name.is_ok(), "a probe default is not a refusal");
        assert_eq!(parts.geometry.unwrap(),
            ("1404,1872".to_string(), "16".to_string(), "2808".to_string()),
            "and it is reported as it reads");

        // The driver is a precondition: the ring, the pan ioctl and the
        // blank semantics are all mxsfb's.
        std::fs::write(root.join("sys/class/graphics/fb0/name"), "mxc_epdc_fb").unwrap();
        let err = check_device_parts(&root, None, None).fb_name.unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Unsupported, "{err}");
        assert!(err.to_string().contains("mxs-lcdif"), "{err}");

        // A geometry attribute that is not there at all is a different
        // fb0 from this one, and that does refuse.
        std::fs::remove_file(root.join("sys/class/graphics/fb0/stride")).unwrap();
        assert!(check_device_parts(&root, None, None).geometry.is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_second_holder_of_the_node_is_named_rather_than_guessed_at() {
        // What the dry run reports on a tablet with stock up, and what
        // the open refuses on.
        let root = fake_tree("holders");
        std::fs::create_dir_all(root.join("proc/4321/fd")).unwrap();
        std::fs::write(root.join("proc/4321/comm"), "xochitl\n").unwrap();
        std::os::unix::fs::symlink("/dev/fb0", root.join("proc/4321/fd/7")).unwrap();
        let parts = check_device_parts(&root, None, None);
        assert_eq!(parts.holders.len(), 1);
        assert!(parts.holders[0].contains("4321"), "{:?}", parts.holders);
        assert!(parts.holders[0].contains("xochitl"), "{:?}", parts.holders);
        assert!(parts.fb_name.is_ok(), "a holder says nothing about the driver");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_governor_is_taken_once_for_the_session_and_always_given_back() {
        let root = fake_tree("governor");
        cpufreq_tree(&root, "ondemand");
        let policy = root.join("sys/devices/system/cpu/cpufreq/policy0/scaling_governor");
        {
            let governor = Governor::open(&root);
            assert!(governor.is_available());
            assert_eq!(governor.previous(), Some("ondemand"));
            assert!(!governor.is_held());

            governor.hold().unwrap();
            assert_eq!(governor.current().as_deref(), Some("performance"));
            assert!(governor.is_held());
            // And the value is written down where the neutral helper can
            // read it, because that helper runs when this process is
            // already gone.
            assert_eq!(std::fs::read_to_string(governor.record_path()).unwrap(), "ondemand\n");
            // Twice is once: the session takes the clock at start and
            // again after a resume, and neither is a second write.
            governor.hold().unwrap();
            assert_eq!(std::fs::read_to_string(&policy).unwrap(), "performance");

            governor.restore();
            assert_eq!(governor.current().as_deref(), Some("ondemand"), "the sleep path gives it back");
            assert!(!governor.is_held());
            assert!(!governor.record_path().exists(), "and the note goes with it");
            governor.hold().unwrap();
            assert_eq!(governor.current().as_deref(), Some("performance"), "and takes it again on resume");
        }
        assert_eq!(std::fs::read_to_string(&policy).unwrap(), "ondemand",
            "the drop leaves the board as it found it");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn one_policy_is_written_once_however_many_cores_point_at_it() {
        let root = fake_tree("governor-policy");
        cpufreq_tree(&root, "ondemand");
        let governor = Governor::open(&root);
        assert_eq!(policy_files(&root).len(), 1,
            "policy0 is the whole of this SoC: cpu1 cpufreq is a symlink to it");
        governor.hold().unwrap();
        assert_eq!(governor.current().as_deref(), Some("performance"));
        drop(governor);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_board_with_no_cpufreq_tree_disables_the_governor_rather_than_failing() {
        let root = fake_tree("governor-missing");
        let governor = Governor::open(&root);
        assert!(!governor.is_available());
        assert!(governor.current().is_none());
        governor.hold().unwrap();
        assert!(!governor.is_held());
        governor.restore();
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A governor over a fake tree, with `now` under the test's control.
    fn stamped(root: &Path) -> (Governor, Instant) {
        let governor = Governor::open(root);
        let now = Instant::now();
        governor.hold_at(now).unwrap();
        (governor, now)
    }

    #[test]
    fn the_clock_is_raised_before_a_drive_and_put_back_after_the_hold_over() {
        let root = fake_tree("hold-over");
        cpufreq_tree(&root, "ondemand");
        let policy = root.join("sys/devices/system/cpu/cpufreq/policy0/scaling_governor");
        let (governor, now) = stamped(&root);
        assert_eq!(std::fs::read_to_string(&policy).unwrap(), "performance");

        // Inside the hold-over the clock stays where the drive put it,
        // however idle the runtime is.
        assert!(!governor.relax(now + GOVERNOR_HOLD_OVER / 2, true));
        assert_eq!(std::fs::read_to_string(&policy).unwrap(), "performance");

        assert!(governor.relax(now + GOVERNOR_HOLD_OVER, true));
        assert_eq!(std::fs::read_to_string(&policy).unwrap(), "ondemand");
        assert!(!governor.is_held());
        assert!(governor.since().is_none(), "and there is nothing left to relax");
        assert!(!governor.relax(now + GOVERNOR_HOLD_OVER * 10, true), "twice is once");
        drop(governor);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_relax_the_board_refused_is_not_reported_as_one() {
        // The relax said true whatever `restore` came to, so a transient
        // sysfs failure was reported to the display owner as a clock put
        // back. The owner then cleared its own bound, `wait_ms()` went
        // to -1, the child loop blocked in poll(-1), and the clock sat
        // at performance with nothing left to bring it down: gate 13
        // reading a working implementation as a dead one, with no line
        // in the journal saying the write had failed.
        let root = fake_tree("relax-refused");
        cpufreq_tree(&root, "ondemand");
        let (governor, now) = stamped(&root);
        // Take the policy file away under it, so the restore's write
        // fails the way a transient sysfs refusal would.
        std::fs::remove_dir_all(root.join("sys/devices/system/cpu/cpufreq/policy0")).unwrap();
        assert!(!governor.relax(now + GOVERNOR_HOLD_OVER, true),
            "a restore that did not write is not a relax");
        assert!(governor.is_held(), "and the clock is still ours");
        assert!(governor.since().is_some(), "so the stamp is still there to try again from");

        // Put the file back, and the next relax is a real one.
        let policy = root.join("sys/devices/system/cpu/cpufreq/policy0");
        std::fs::create_dir_all(&policy).unwrap();
        std::fs::write(policy.join("scaling_governor"), "performance\n").unwrap();
        assert!(governor.relax(now + GOVERNOR_HOLD_OVER * 2, true));
        assert_eq!(std::fs::read_to_string(policy.join("scaling_governor")).unwrap(), "ondemand");
        assert!(!governor.is_held());
        drop(governor);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn only_a_missed_deadline_makes_a_submit_a_fault() {
        // A REFUSAL IS NOT A FAULT, at the last place it was one. Every
        // crate error from a submit used to come back as TimedOut, which
        // is the one kind the display owner and fb.rs both treat as a
        // parked panel: a (mode, temp) lookup outside the pack, provoked
        // by a child's own request, would have exited 70 and handed the
        // tablet to stock.
        let fault = submit_error(Error::DeadlineMissed("phase 25".into()), "update".into());
        assert_eq!(fault.kind(), io::ErrorKind::TimedOut);
        for refusal in [Error::NoWaveform { mode_idx: 9, temp_idx: 2 },
                        Error::BufferSize { expected: 8, got: 4 }] {
            let mapped = submit_error(refusal, "update".into());
            assert_ne!(mapped.kind(), io::ErrorKind::TimedOut,
                "a refusal must not read as a drive failure: {mapped}");
        }
    }

    #[test]
    fn the_open_time_hold_is_stamped_and_the_first_relax_can_fire() {
        // The hold Display::open_under takes before the INIT clear is
        // the one this reads: no update has happened at all, and the
        // first relax must still be able to fire. Without the stamp
        // living inside `hold` the session would sit at performance
        // until the first quiesce and resume.
        let root = fake_tree("hold-open");
        cpufreq_tree(&root, "ondemand");
        let (governor, now) = stamped(&root);
        assert!(governor.since().is_some(), "the open-time hold is stamped like any other");
        assert!(!governor.hold_over_elapsed(now));
        assert!(governor.hold_over_elapsed(now + GOVERNOR_HOLD_OVER));
        assert!(governor.relax(now + GOVERNOR_HOLD_OVER, true));
        drop(governor);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_burst_of_updates_does_not_flap_the_governor() {
        let root = fake_tree("hold-burst");
        cpufreq_tree(&root, "ondemand");
        let (governor, now) = stamped(&root);
        for step in 1..10u32 {
            // Ten drives inside the hold-over, as a page turn is.
            governor.hold_at(now + Duration::from_millis(step as u64 * 50)).unwrap();
        }
        assert_eq!(governor.counts(), (1, 0), "one raise, whatever the burst");
        assert_eq!(governor.since(), Some(now), "and the stamp is still the first one");
        assert!(governor.relax(now + GOVERNOR_HOLD_OVER, true));
        assert_eq!(governor.counts(), (1, 1), "and one restore");
        drop(governor);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_clock_is_never_lowered_with_a_drive_in_flight() {
        let root = fake_tree("hold-inflight");
        cpufreq_tree(&root, "ondemand");
        let policy = root.join("sys/devices/system/cpu/cpufreq/policy0/scaling_governor");
        let (governor, now) = stamped(&root);
        assert!(!governor.relax(now + GOVERNOR_HOLD_OVER * 5, false),
            "the runtime is not drained, so the clock stays up");
        assert_eq!(std::fs::read_to_string(&policy).unwrap(), "performance");
        assert!(governor.relax(now + GOVERNOR_HOLD_OVER * 5, true));
        assert_eq!(std::fs::read_to_string(&policy).unwrap(), "ondemand");
        drop(governor);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_record_exists_exactly_while_performance_is_held() {
        // Its meaning has to be exact: it exists while, and only while,
        // performance is ours. A SIGKILL between two drives then leaves
        // no record AND leaves the clock already correct.
        let root = fake_tree("hold-record");
        cpufreq_tree(&root, "ondemand");
        let governor = Governor::open(&root);
        assert!(!governor.record_path().exists(), "nothing is written before a drive");
        let now = Instant::now();
        governor.hold_at(now).unwrap();
        assert_eq!(std::fs::read_to_string(governor.record_path()).unwrap(), "ondemand\n");
        assert!(governor.relax(now + GOVERNOR_HOLD_OVER, true));
        assert!(!governor.record_path().exists(), "and it goes with the restore");
        governor.hold_at(now + GOVERNOR_HOLD_OVER).unwrap();
        assert!(governor.record_path().exists(), "and comes back with the next raise");
        drop(governor);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_governor_line_is_said_once_and_then_counted() {
        let root = fake_tree("hold-counts");
        cpufreq_tree(&root, "ondemand");
        let governor = Governor::open(&root);
        assert_eq!(governor.counts(), (0, 0));
        let mut now = Instant::now();
        for _ in 0..4 {
            governor.hold_at(now).unwrap();
            assert!(governor.relax(now + GOVERNOR_HOLD_OVER, true));
            now += GOVERNOR_HOLD_OVER * 2;
        }
        assert_eq!(governor.counts(), (4, 4), "the journal carries a count, not four pairs of lines");
        governor.say_counts();
        drop(governor);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_resume_restamps_the_hold_over() {
        // Instant is CLOCK_MONOTONIC, which does not advance across a
        // suspend, so a hold-over stamped before the sleep would read as
        // not elapsed after it however long the tablet was away.
        // Display::resume holds unconditionally, and that re-stamps.
        let root = fake_tree("hold-resume");
        cpufreq_tree(&root, "ondemand");
        let (governor, opened) = stamped(&root);
        governor.restore();
        assert!(governor.since().is_none());
        let woke = opened + Duration::from_secs(600);
        governor.hold_at(woke).unwrap();
        assert_eq!(governor.since(), Some(woke), "the first relax after a wake is from the wake");
        assert!(!governor.hold_over_elapsed(woke + GOVERNOR_HOLD_OVER / 2));
        assert!(governor.hold_over_elapsed(woke + GOVERNOR_HOLD_OVER));
        drop(governor);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn governor_open_prefers_the_record_and_refuses_to_adopt_performance() {
        // The trap the handover made visible, and it was live on the
        // tablet: scaling_governor read performance with a session up.
        let root = fake_tree("governor-guard");
        cpufreq_tree(&root, "performance");
        let record = root.join(GOVERNOR_RECORD.trim_start_matches('/'));
        std::fs::create_dir_all(record.parent().unwrap()).unwrap();

        // No record, and the live value is performance: adopt nothing.
        let governor = Governor::open(&root);
        assert!(!governor.is_available(),
            "adopting performance would have the neutral helper put performance back for ever");
        governor.hold().unwrap();
        assert!(!governor.is_held(), "and a governor with no previous value holds nothing");
        assert!(governor.since().is_none(), "stamps nothing");
        assert!(!record.exists(), "and writes nothing");
        assert!(!governor.relax(Instant::now() + GOVERNOR_HOLD_OVER * 10, true));

        // With the record there, it wins over the live read.
        std::fs::write(&record, "ondemand\n").unwrap();
        let governor = Governor::open(&root);
        assert_eq!(governor.previous(), Some("ondemand"));
        governor.hold().unwrap();
        assert!(governor.is_held());
        governor.restore();
        assert_eq!(governor.current().as_deref(), Some("ondemand"));

        // And a record that itself says performance is refused too, so a
        // failed restore cannot launder performance into the record and
        // back out as the board's own value.
        std::fs::write(&record, "performance\n").unwrap();
        std::fs::write(&root.join("sys/devices/system/cpu/cpufreq/policy0/scaling_governor"),
            "performance").unwrap();
        assert!(!Governor::open(&root).is_available());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn open_over_refuses_a_length_that_is_not_the_panel() {
        let root = fake_tree("open-over");
        let mut surface = vec![0u8; 64];
        for len in [0usize, 64, PANEL_WIDTH * PANEL_HEIGHT * SURFACE_BYTES_PER_PIXEL - 2,
                    PANEL_WIDTH * PANEL_HEIGHT * SURFACE_BYTES_PER_PIXEL + 2] {
            // SAFETY: refused on its length before the pointer is
            // looked at, which is what is being asserted.
            let opened = unsafe {
                Display::open_over(&root, None, None, surface.as_mut_ptr(), len)
            };
            let err = match opened { Ok(_) => panic!("{len} was accepted"), Err(e) => e };
            assert!(err.to_string().contains("bytes a pixel"), "{len}: {err}");
        }
        // And the right length gets past the argument check and into the
        // device checks, which refuse on this bench because the profile
        // is not this board.
        let right = PANEL_WIDTH * PANEL_HEIGHT * SURFACE_BYTES_PER_PIXEL;
        // SAFETY: the pointer is not dereferenced: check_device refuses
        // first, on the profile of this bench.
        let opened = unsafe { Display::open_over(&root, None, None, surface.as_mut_ptr(), right) };
        let err = match opened { Ok(_) => panic!("the fake tree opened a panel"), Err(e) => e };
        assert_eq!(err.kind(), io::ErrorKind::Unsupported, "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_panel_node_is_marked_to_close_across_an_exec() {
        // The vendored crate opens /dev/fb0 without O_CLOEXEC and keeps
        // the raw descriptor, and this round may not edit it: the
        // tarball hash and the patch are a gate. So the descriptor is
        // found again through /proc/self/fd and marked in the parent.
        // What this proves is the walk and the mark; the node itself is
        // the operator's to read with `sh startup/fb-holders.sh`.
        let dir = std::env::temp_dir().join(format!("inkhub-cloexec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("fb0");
        std::fs::write(&path, b"not a panel").unwrap();
        let other = dir.join("other");
        std::fs::write(&other, b"not the panel either").unwrap();
        let name = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        let other_name = std::ffi::CString::new(other.to_str().unwrap()).unwrap();
        // SAFETY: two opens and the fcntls that read their flags back,
        // on descriptors this test closes itself.
        unsafe {
            let fd = libc::open(name.as_ptr(), libc::O_RDWR);
            assert!(fd >= 0, "open the stand-in node");
            let untouched = libc::open(other_name.as_ptr(), libc::O_RDWR);
            assert!(untouched >= 0);
            assert_eq!(libc::fcntl(fd, libc::F_GETFD) & libc::FD_CLOEXEC, 0,
                "the crate opens it with O_RDWR and nothing else, which is the defect");
            assert_eq!(close_across_exec(&path), 1, "one descriptor, found and marked");
            assert_eq!(libc::fcntl(fd, libc::F_GETFD) & libc::FD_CLOEXEC, libc::FD_CLOEXEC,
                "so a child inherits a socket and a memfd and never the node");
            assert_eq!(libc::fcntl(untouched, libc::F_GETFD) & libc::FD_CLOEXEC, 0,
                "and nothing else in the process was touched");
            libc::close(fd);
            libc::close(untouched);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wait_slice_says_not_yet_rather_than_failing() {
        assert_eq!(slice_outcome(Ok(())).unwrap(), true);
        assert_eq!(slice_outcome(Err(Error::FlushTimeout)).unwrap(), false,
            "a short timeout is a clean not yet, so the owner never blocks for a whole drive");
    }

    #[test]
    fn wait_slice_reports_a_missed_deadline_as_an_error() {
        let err = slice_outcome(Err(Error::DeadlineMissed("phase 25, prefetch 15".into())))
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut,
            "the detector has already parked and blanked the panel");
        assert!(err.to_string().contains("phase 25"), "{err}");
    }

    #[test]
    fn the_queued_message_is_a_copy_and_not_a_borrow() {
        // THE CRATE'S HALF OF THE COPY BARRIER, and no other crate can
        // hold it: `Swtcon` has only path constructors, so one cannot be
        // stood up over a fake ring from outside. `build_msg_buffer` is
        // pub, allocates its own Vec and fills it, so it can be called
        // here with no Swtcon and no ring at all.
        let mut image = vec![0u16; PANEL_WIDTH * PANEL_HEIGHT];
        for (index, word) in image.iter_mut().enumerate() {
            *word = if index % 2 == 0 { 0x1e } else { 0x00 };
        }
        let area = rect_for(MxcfbRect { top: 0, left: 0, width: 64, height: 64 }).unwrap();
        let (_, buffer, _) = swtcon::swtcon::build_msg_buffer(&image, area);
        let before = buffer.clone();
        assert!(before.iter().any(|b| *b == 0xf), "0x1e is the white nibble");
        assert!(before.iter().any(|b| *b == 0x0), "and 0x00 the black one");
        for word in image.iter_mut() { *word = 0xffff; }
        assert_eq!(buffer, before,
            "the queued message is a copy: the caller's pixels can move under it and the bytes \
             that were taken stay taken");
    }

    #[test]
    fn the_real_time_probe_answers_this_machine() {
        // Nothing is asserted about WHICH answer: the container runs
        // this unprivileged and the device runs it as root. What is
        // asserted is that the probe leaves the thread where it found
        // it, so a refusal costs nothing and a success is not a
        // scheduling change nobody asked for.
        let _ = real_time_is_available();
        // SAFETY: a plain libc read of the calling thread policy.
        let policy = unsafe { libc::sched_getscheduler(0) };
        assert_eq!(policy, libc::SCHED_OTHER, "the probe put the thread back");
    }
}

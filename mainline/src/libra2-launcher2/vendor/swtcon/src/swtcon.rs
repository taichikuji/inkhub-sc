//! Public Rust-native API. Composes [`crate::fb::Framebuffer`] +
//! [`crate::waveform::WaveformPack`] + [`crate::runtime::Runtime`] into
//! a single ergonomic [`Swtcon`] type.
//!
//! InkHub proof patch (September 2026), on top of swtcon 0.1.0:
//!
//! - [`Swtcon::open_with`] takes [`OpenOptions`]. The temperature is read
//!   with the rails up (after a priming unblank on the neutral slot 16,
//!   as libqsgepaper's prime_display does), the library's 2 C offset is
//!   applied, and a reading of 0 or a missing node is a refusal, not a
//!   fallback index. The priming unblank also gives the caller a hook
//!   (`post_unblank`) to read the panel rails before anything is driven.
//! - init pan codes are bounded to 0..=2 before the init clear runs.
//! - drop blanks the panel (through the runtime).
//! - the deadline detector's verdict reaches the caller through
//!   [`Swtcon::flush`] ([`Error::DeadlineMissed`]) and [`Swtcon::pan_stats`].
//! - `build_msg_buffer` walks the image in 32 x 32 tiles: the crate's
//!   column-major walk read the row-major image at a 2808-byte stride
//!   and cost 76 to 104 ms per full-panel update on the tablet (measured
//!   16 September 2026); the tiled walk reads each cache line once.

use core::sync::atomic::{AtomicI32, Ordering};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::constants::{PAN_BUFFER_SIZE, PAN_BUFFERS_COUNT, PAN_LINE_SIZE, SCREEN_HEIGHT, SCREEN_WIDTH};
use crate::fb::{FbError, FbStorage, Framebuffer, fill_pan_buffer};
use crate::runtime::{PanRecord, PanStats, PanelRect, PassRecord, Runtime, RuntimeOptions, UnblankHook, UpdateMsg};
use crate::waveform::{InitPhases, WaveformPack, standard_xochitl_modes};
use crate::wbf::{Wbf, WbfError};

/// A waveform of the panel's own mode table, by the table's name.
///
/// The table is the stock library's, byte-verified against libqsgepaper
/// (rM2-stuff libs/swtcon wbf.cpp; docs/ports/remarkable-2.md, "The
/// fourth revision"): 0 INIT, 1 DU, 2 GC16, 3 GL16, 4 GC16_REGAL,
/// 5 GL16_REGAL, 6 A2, 7 DU4.
///
/// InkHub, round 1 of the reMarkable 2 port: two of the crate's own
/// names were wrong against that table and have gone. Its `Gc16Fast` is
/// GL16 and is now [`Gl16`](Self::Gl16); its `Glf` was WBF mode 6, which
/// is A2, black and white only (session s4 asked it for a mid-grey
/// square and nothing moved, 12 phases at 22 C), and is now
/// [`A2`](Self::A2); its `A2` was WBF mode 4, which is GC16 with REGAL,
/// and is now [`Gc16Regal`](Self::Gc16Regal). Every variant indexes
/// [`standard_xochitl_modes`] by the table's own number.
///
/// Proved on the glass, 16 September 2026: INIT (the open's clear),
/// [`Gc16`](Self::Gc16) full, [`Du`](Self::Du) partial and
/// [`Gl16`](Self::Gl16) partial. The REGAL pair and DU4 are loaded and
/// named but have not been driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// 1-bit black/white. Fast. The waveform table only has defined
    /// commands for `(src, tgt)` in `{0, 15}^2`; intermediate-gray
    /// targets get cmd=0 (no panel drive). Use only with pure
    /// black/white content. (WBF mode 1.)
    Du,
    /// 16-level grayscale, full quality, the flash that cleans a page.
    /// About 46 phases at room temperature. (WBF mode 2.)
    Gc16,
    /// 16 levels without the flash: the mode for a grey target that need
    /// not go through black. More ghosting than [`Gc16`](Self::Gc16) on
    /// re-painted areas. (WBF mode 3.)
    Gl16,
    /// [`Gc16`](Self::Gc16) with the panel's REGAL ghost reduction.
    /// Loaded, not yet driven on this panel. (WBF mode 4.)
    Gc16Regal,
    /// [`Gl16`](Self::Gl16) with REGAL. Loaded, not yet driven on this
    /// panel. (WBF mode 5.)
    Gl16Regal,
    /// The 1-bit "animation" waveform: black and white only, no
    /// transition to grey, and the fastest thing the panel does. What a
    /// pen stroke wants. (WBF mode 6.)
    A2,
    /// 4-level grayscale, fast. (WBF mode 7.)
    Du4,
}

impl Mode {
    /// Index into `WaveformPack::modes`, which is the WBF mode number
    /// itself when the pack was built from [`standard_xochitl_modes`].
    pub fn pack_index(self) -> usize {
        match self {
            Mode::Du        => 1,
            Mode::Gc16      => 2,
            Mode::Gl16      => 3,
            Mode::Gc16Regal => 4,
            Mode::Gl16Regal => 5,
            Mode::A2        => 6,
            Mode::Du4       => 7,
        }
    }

    /// Every mode, in table order. For a caller that wants to print the
    /// phase count of each at the temperature it opened on.
    pub const ALL: [Mode; 7] = [
        Mode::Du, Mode::Gc16, Mode::Gl16, Mode::Gc16Regal,
        Mode::Gl16Regal, Mode::A2, Mode::Du4,
    ];
}

/// User-coordinate rectangle in screen orientation (1404 wide x 1872
/// tall, origin top-left). Inclusive bottom-right.
#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x1: u16,
    pub y1: u16,
    pub x2: u16,
    pub y2: u16,
}

impl Rect {
    pub fn full() -> Self {
        Self { x1: 0, y1: 0,
               x2: SCREEN_WIDTH as u16 - 1,
               y2: SCREEN_HEIGHT as u16 - 1 }
    }
}

#[derive(Debug)]
pub enum Error {
    Fb(FbError),
    Wbf(WbfError),
    Io(std::io::Error),
    /// Image buffer length doesn't match `SCREEN_WIDTH * SCREEN_HEIGHT`.
    BufferSize { expected: usize, got: usize },
    /// (mode, temp) lookup landed outside the loaded waveform pack.
    NoWaveform { mode_idx: usize, temp_idx: usize },
    /// Returned by [`Swtcon::flush`] if the timeout elapses with msgs
    /// still pending.
    FlushTimeout,
    /// The panel temperature could not be read with the rails up, or
    /// read as 0 (the sy7636a asleep).
    Temperature(String),
    /// `resume` was asked of a runtime that is not quiesced, or that
    /// ended on a missed deadline.
    Resume(String),
    /// The init table from the wbf is out of bounds.
    InitTable(String),
    /// The deadline detector aborted the run and blanked the panel.
    DeadlineMissed(String),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Error::Fb(e)      => write!(f, "{e}"),
            Error::Wbf(e)     => write!(f, "{e}"),
            Error::Io(e)      => write!(f, "io: {e}"),
            Error::BufferSize { expected, got } =>
                write!(f, "image buffer length mismatch: expected {expected}, got {got}"),
            Error::NoWaveform { mode_idx, temp_idx } =>
                write!(f, "no waveform for mode_idx={mode_idx} temp_idx={temp_idx}"),
            Error::FlushTimeout => write!(f, "flush timed out"),
            Error::Temperature(s) => write!(f, "temperature: {s}"),
            Error::Resume(s) => write!(f, "resume: {s}"),
            Error::InitTable(s) => write!(f, "init table: {s}"),
            Error::DeadlineMissed(s) => write!(f, "deadline missed: {s}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<FbError>         for Error { fn from(e: FbError)         -> Self { Error::Fb(e) } }
impl From<WbfError>        for Error { fn from(e: WbfError)        -> Self { Error::Wbf(e) } }
impl From<std::io::Error>  for Error { fn from(e: std::io::Error)  -> Self { Error::Io(e) } }

/// Hook run with the panel unblanked on the neutral slot and nothing
/// driven yet: the caller's chance to read the panel rails before
/// anything is driven. Return `Err` to refuse; the panel is blanked
/// again and `open_with` fails with [`Error::Temperature`].
///
/// InkHub, round 1: an `Arc` rather than a `Box`, because the same hook
/// runs again on every unblank the runtime does, from the vsync thread.
pub type PostUnblankHook = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;

/// What [`Swtcon::open_with`] needs beyond the two paths.
pub struct OpenOptions {
    /// Directory holding the hwmon class entries (`/sys/class/hwmon`).
    pub hwmon_dir: PathBuf,
    /// Added to the raw sensor reading before the table is chosen. The
    /// library subtracts 2 C.
    pub temp_offset_c: i32,
    /// Runtime tuning (row base, miss budget, prefetch).
    pub runtime: RuntimeOptions,
    /// Rails check with the panel unblanked, before the first drive.
    pub post_unblank: Option<PostUnblankHook>,
    /// The raw sensor reading (before the offset) must fall inside this
    /// inclusive window or the open is refused before the init clear; the
    /// 2026 C++ proof build uses 1 to 50 C. `None` accepts any reading
    /// but 0.
    pub raw_temp_window: Option<(i32, i32)>,
}

impl Default for OpenOptions {
    fn default() -> Self {
        Self {
            hwmon_dir: PathBuf::from("/sys/class/hwmon"),
            temp_offset_c: -2,
            runtime: RuntimeOptions::default(),
            post_unblank: None,
            raw_temp_window: None,
        }
    }
}

/// What [`Swtcon::open_with`] was given and [`Swtcon::resume`] needs
/// again: everything the prime does, minus the paths that are already
/// open.
struct Settings {
    hwmon_dir: PathBuf,
    temp_offset_c: i32,
    raw_temp_window: Option<(i32, i32)>,
    post_unblank: Option<PostUnblankHook>,
}

/// The panel temperature the tables are chosen at. Written by the prime
/// and by the unblank hook, read by [`Swtcon::update`] on every message.
#[derive(Debug, Default)]
struct TempState {
    raw_c: AtomicI32,
    c: AtomicI32,
    index: AtomicI32,
}

/// Top-level handle. Owns the framebuffer, the loaded waveform pack,
/// and the generator + vsync threads.
///
/// On drop: the runtime joins both threads (which may take up to a few
/// seconds if there are msgs in flight) and blanks the panel.
pub struct Swtcon {
    runtime: Runtime,
    fb: Arc<dyn FbStorage>,
    waveforms: Arc<WaveformPack>,
    temperature: Arc<TempState>,
    settings: Arc<Settings>,
}

impl Swtcon {
    /// Open the framebuffer, parse the WBF, run the INIT clear, and
    /// spawn the generator + vsync threads, with default options.
    pub fn open(fb_path: &Path, wbf_path: &Path) -> Result<Self, Error> {
        Self::open_with(fb_path, wbf_path, OpenOptions::default())
    }

    /// As [`open`](Self::open) with explicit [`OpenOptions`].
    ///
    /// Order of operations: open and configure fb0 (all slots zeroed,
    /// nothing driven); parse the wbf; unblank on slot 16 (the neutral
    /// frame: rails up, no drive); run `post_unblank`; read the
    /// temperature; blank; pick the tables; bound the init codes; run
    /// the init clear; spawn the threads.
    pub fn open_with(fb_path: &Path, wbf_path: &Path, opts: OpenOptions) -> Result<Self, Error> {
        let fb: Arc<dyn FbStorage> =
            Arc::new(Framebuffer::open(fb_path, PAN_BUFFERS_COUNT as u32)?);

        let wbf_bytes = std::fs::read(wbf_path)?;
        let wbf = Wbf::parse(&wbf_bytes)?;
        let waveforms = Arc::new(WaveformPack::from_wbf(&wbf, &standard_xochitl_modes())?);

        let settings = Arc::new(Settings {
            hwmon_dir: opts.hwmon_dir,
            temp_offset_c: opts.temp_offset_c,
            raw_temp_window: opts.raw_temp_window,
            post_unblank: opts.post_unblank,
        });
        let temperature = Arc::new(TempState::default());

        prime(fb.as_ref(), &settings, &waveforms, &temperature)?;
        clear_to_white(fb.as_ref(), &waveforms, temperature.index.load(Ordering::SeqCst) as usize)?;

        let runtime = Runtime::with_options(fb.clone(), opts.runtime);
        runtime.state.set_unblank_hook(unblank_hook(&settings, &waveforms, &temperature));

        Ok(Self { runtime, fb, waveforms, temperature, settings })
    }

    /// Stop driving the panel and put it in the neutral state: flush what
    /// is queued, park on slot 16, blank (rails off) and stop both
    /// threads. The change tracking and the waveform pack are kept, so
    /// [`resume`](Self::resume) picks up where this left off.
    ///
    /// This is the sleep path: it is what runs before
    /// systemd-suspend.service, so that nothing holds the LCDIF or a
    /// real-time thread across the suspend.
    ///
    /// `timeout` bounds the flush. A message still in flight when it
    /// elapses is dropped, loudly: an update the panel did not finish is
    /// not something to carry across a suspend.
    pub fn quiesce(&mut self, timeout: Duration) -> Result<(), Error> {
        let flushed = self.runtime.quiesce(timeout);
        if !flushed {
            if let Some(reason) = self.runtime.state.abort_reason() {
                return Err(Error::DeadlineMissed(reason));
            }
            return Err(Error::FlushTimeout);
        }
        Ok(())
    }

    /// Come back from [`quiesce`](Self::quiesce): read the temperature
    /// again with the rails up (running the caller's rails hook as the
    /// open did), re-pick the tables, run the init clear if asked, and
    /// start both threads again.
    ///
    /// `clear` is the choice between the two ways back. `true` drives the
    /// INIT waveform, which leaves the panel white and forgets what was
    /// on it: the caller must repaint everything. `false` leaves the
    /// glass holding whatever the sleep face left on it and keeps the
    /// change tracking, so the first update after the wake drives only
    /// what actually changed. The session takes `false` and repaints with
    /// a GC16 full.
    pub fn resume(&mut self, clear: bool) -> Result<(), Error> {
        prime(self.fb.as_ref(), &self.settings, &self.waveforms, &self.temperature)?;
        if clear {
            clear_to_white(self.fb.as_ref(), &self.waveforms,
                self.temperature.index.load(Ordering::SeqCst) as usize)?;
            self.runtime.state.reset_change_tracking();
        }
        self.runtime.resume().map_err(Error::Resume)?;
        self.runtime.state.set_unblank_hook(
            unblank_hook(&self.settings, &self.waveforms, &self.temperature));
        Ok(())
    }

    /// True while the threads are stopped and the panel is blanked.
    pub fn is_quiesced(&self) -> bool { self.runtime.is_quiesced() }

    /// Submit a panel update. Async, returns once the msg is enqueued.
    /// Use [`flush`](Self::flush) to wait for completion.
    ///
    /// `image` must be exactly `SCREEN_WIDTH * SCREEN_HEIGHT` u16s in
    /// screen orientation (row-major: `image[y * SCREEN_WIDTH + x]`).
    /// The encoder reads each pixel as `(low_byte >> 1) & 0xf` to get a
    /// 4-bit gray value; the rest of the u16 is ignored.
    pub fn update(&self, image: &[u16], rect: Rect, mode: Mode) -> Result<(), Error> {
        self.update_with_limit(image, rect, mode, None)
    }

    /// A full update: every pixel of the rect is driven, changed or not.
    ///
    /// InkHub, round 1 of the reMarkable 2 port. [`update`](Self::update)
    /// takes the mode's partial table, whose (src == tgt) diagonal is
    /// zeroed, so a pixel that has not changed since the last update is
    /// not driven at all. That is right for a page of text and wrong for
    /// the flash: what a GC16 full is FOR is driving every pixel to
    /// black and back, and the pixels that carry a ghost are exactly the
    /// ones that are not changing. A screen change, an image and the
    /// first frame after a wake take this; everything else takes the
    /// partial.
    pub fn update_full(&self, image: &[u16], rect: Rect, mode: Mode) -> Result<(), Error> {
        self.submit(image, rect, mode, true, None)
    }

    /// Like [`update`], but caps the number of waveform phases the
    /// generator emits. The first `phase_limit` phases drive the
    /// panel partway toward the target state, pixels won't be fully
    /// settled, but the visible result appears `phase_count /
    /// phase_limit` × faster. The change-tracking buffer is **not**
    /// committed for phase-limited updates so a subsequent full
    /// update still drives from the original src state.
    ///
    /// Use this for a "preview ink" pass on top of which a later
    /// settled update cleans up the partial transitions.
    pub fn update_with_limit(
        &self,
        image: &[u16],
        rect: Rect,
        mode: Mode,
        phase_limit: Option<u32>,
    ) -> Result<(), Error> {
        self.submit(image, rect, mode, false, phase_limit)
    }

    fn submit(
        &self,
        image: &[u16],
        rect: Rect,
        mode: Mode,
        full: bool,
        phase_limit: Option<u32>,
    ) -> Result<(), Error> {
        let expected = SCREEN_WIDTH * SCREEN_HEIGHT;
        if image.len() != expected {
            return Err(Error::BufferSize { expected, got: image.len() });
        }
        if let Some(reason) = self.runtime.state.abort_reason() {
            return Err(Error::DeadlineMissed(reason));
        }

        let temp = self.temp_index();
        let phase_table = phase_table(&self.waveforms, mode, temp, full)?;

        let (panel_rect, buffer, width) = build_msg_buffer(image, rect);
        self.runtime.submit(UpdateMsg {
            rect: panel_rect,
            buffer,
            width,
            waveform: phase_table,
            phase_limit,
        });
        Ok(())
    }

    /// Block until all pending msgs have been encoded AND vsync has
    /// drained the slot ring. Reports a deadline abort as
    /// [`Error::DeadlineMissed`].
    pub fn flush(&self, timeout: Duration) -> Result<(), Error> {
        if self.runtime.flush(timeout) {
            Ok(())
        } else if let Some(reason) = self.runtime.state.abort_reason() {
            Err(Error::DeadlineMissed(reason))
        } else {
            Err(Error::FlushTimeout)
        }
    }

    /// Number of msgs queued but not yet drained by the generator.
    pub fn pending(&self) -> usize { self.runtime.state.pending_count() }

    /// Direct access to the loaded waveform pack, useful for diagnostics
    /// or for callers that want phase counts at a given temperature.
    pub fn waveforms(&self) -> &WaveformPack { &self.waveforms }

    /// Temperature index the tables are chosen at, as of the last read
    /// with the rails up (the open, a resume, or any unblank since).
    pub fn temp_index(&self) -> usize {
        self.temperature.index.load(Ordering::SeqCst) as usize
    }

    /// Panel temperature after the offset, in degrees C.
    pub fn temperature_c(&self) -> i32 { self.temperature.c.load(Ordering::SeqCst) }

    /// The raw sy7636a reading the tables were chosen from, in degrees C.
    pub fn raw_temperature_c(&self) -> i32 { self.temperature.raw_c.load(Ordering::SeqCst) }

    /// Phase count of `mode` at the chosen temperature.
    pub fn phase_count(&self, mode: Mode) -> Option<u32> {
        let temp = self.temp_index();
        self.waveforms.modes.get(mode.pack_index())
            .and_then(|m| m.partial.get(temp))
            .map(|t| t.phase_count)
    }

    /// Timing summary of every pan and every generator pass since the
    /// last [`clear_pan_log`].
    pub fn pan_stats(&self) -> PanStats { self.runtime.state.pan_stats() }

    /// Every pan since the last [`clear_pan_log`].
    pub fn pan_records(&self) -> Vec<PanRecord> { self.runtime.state.pan_records() }

    /// Every generator pass since the last [`clear_pan_log`].
    pub fn pass_records(&self) -> Vec<PassRecord> { self.runtime.state.pass_records() }

    /// Forget the pan and pass logs (per-update histograms).
    pub fn clear_pan_log(&self) { self.runtime.state.clear_pan_log() }

    /// Forget the generator's pass log alone, keeping the pan log and
    /// its epoch (InkHub proof patch).
    pub fn clear_pass_log(&self) { self.runtime.state.clear_pass_log() }

    /// Stop the threads and blank the panel now. Drop does the same.
    pub fn shutdown(&mut self) { self.runtime.shutdown() }
}

// ---------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------

/// The table one update drives: the mode's, at the temperature the
/// panel was last read at, full or partial.
fn phase_table(
    waveforms: &WaveformPack,
    mode: Mode,
    temp_idx: usize,
    full: bool,
) -> Result<Arc<crate::waveform::PhaseTable>, Error> {
    let mode_idx = mode.pack_index();
    let mode_wf = waveforms.modes.get(mode_idx)
        .ok_or(Error::NoWaveform { mode_idx, temp_idx })?;
    let tables = if full { &mode_wf.full } else { &mode_wf.partial };
    tables.get(temp_idx)
        .ok_or(Error::NoWaveform { mode_idx, temp_idx })
        .cloned()
}

/// Rails up on the neutral slot, the caller's rails check, the
/// temperature, rails down: what libqsgepaper's prime_display does, in
/// the same order, and the only place the temperature is read before the
/// threads are running. Leaves the panel blanked either way.
fn prime(
    fb: &dyn FbStorage,
    settings: &Settings,
    waveforms: &WaveformPack,
    temperature: &TempState,
) -> Result<(), Error> {
    fb.unblank(PAN_BUFFERS_COUNT as u32)?;
    let primed = read_temperature(settings, waveforms, temperature);
    let blank_result = fb.blank();
    primed.map_err(Error::Temperature)?;
    blank_result?;
    Ok(())
}

/// Read the sy7636a with the rails already up, run the caller's rails
/// check first, and pick the table the reading falls in. A missing node,
/// a reading of 0 (the PMIC asleep) or a reading outside the caller's
/// window is an error and never a fallback index.
fn read_temperature(
    settings: &Settings,
    waveforms: &WaveformPack,
    temperature: &TempState,
) -> Result<(), String> {
    if let Some(hook) = &settings.post_unblank {
        hook()?;
    }
    let raw = read_pmic_temperature(&settings.hwmon_dir)?;
    if raw == 0 {
        return Err("sy7636a temp0 read 0 with the rails up; refusing to pick a table".into());
    }
    check_raw_window(raw, settings.raw_temp_window)?;
    let c = raw + settings.temp_offset_c;
    let index = pick_temp_idx(&waveforms.temp_ranges, c).ok_or_else(|| format!(
        "{c} C is outside the wbf's {} temperature ranges", waveforms.temp_ranges.len()))?;
    let was = temperature.index.swap(index as i32, Ordering::SeqCst);
    temperature.raw_c.store(raw, Ordering::SeqCst);
    temperature.c.store(c, Ordering::SeqCst);
    if was != index as i32 {
        log::info!("swtcon: sy7636a raw {raw} C, offset {} C, using temp_idx {index} (range {:?})",
            settings.temp_offset_c, waveforms.temp_ranges[index]);
    }
    Ok(())
}

/// The hook the vsync thread runs after every unblank, with the rails up
/// and nothing driven: the caller's rails check and a fresh temperature.
/// An `Err` is charged as a miss, which with the default budget of zero
/// parks the panel, blanks it and ends the run: a waveform table chosen
/// for a temperature nobody has read is not something to drive with.
fn unblank_hook(
    settings: &Arc<Settings>,
    waveforms: &Arc<WaveformPack>,
    temperature: &Arc<TempState>,
) -> UnblankHook {
    let settings = settings.clone();
    let waveforms = waveforms.clone();
    let temperature = temperature.clone();
    Arc::new(move || read_temperature(&settings, &waveforms, &temperature))
}

/// The INIT clear at the temperature just read: bound the table first,
/// then drive it. Leaves the panel white and blanked.
fn clear_to_white(
    fb: &dyn FbStorage,
    waveforms: &WaveformPack,
    temp_idx: usize,
) -> Result<(), Error> {
    let init = waveforms.init.get(temp_idx)
        .ok_or_else(|| Error::InitTable(format!("no init table for temp_idx {temp_idx}")))?;
    check_init_table(init)?;
    run_init_clear(fb, init)
}

/// Pick a temperature index for the WBF waveform tables. Each range is
/// (lo, hi); the WBF convention is "lo inclusive, hi exclusive" except
/// the last which extends to 100. Returns `None` below the first range.
fn pick_temp_idx(temp_ranges: &[(u8, u8)], temp_c: i32) -> Option<usize> {
    if temp_ranges.is_empty() {
        return None;
    }
    if temp_c < temp_ranges[0].0 as i32 {
        return None;
    }
    for (i, (_lo, hi)) in temp_ranges.iter().enumerate() {
        if temp_c < *hi as i32 || i == temp_ranges.len() - 1 {
            return Some(i);
        }
    }
    None
}

/// The raw reading against the caller's window (inclusive).
fn check_raw_window(raw: i32, window: Option<(i32, i32)>) -> Result<(), String> {
    match window {
        Some((lo, hi)) if raw < lo || raw > hi => Err(format!(
            "sy7636a temp0 read {raw} C with the rails up, outside the {lo} to {hi} C window; refusing to pick a table")),
        _ => Ok(()),
    }
}

/// Walk `hwmon_dir/*` looking for a device named `sy7636a_temperature`,
/// then read its `temp0` file (plain integer degrees Celsius).
pub fn read_pmic_temperature(hwmon_dir: &Path) -> Result<i32, String> {
    let entries = std::fs::read_dir(hwmon_dir)
        .map_err(|e| format!("{}: {e}", hwmon_dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = match std::fs::read_to_string(path.join("name")) {
            Ok(n) => n,
            Err(_) => continue,
        };
        if name.trim() == "sy7636a_temperature" {
            let raw = std::fs::read_to_string(path.join("temp0"))
                .map_err(|e| format!("{}: {e}", path.join("temp0").display()))?;
            return raw.trim().parse::<i32>()
                .map_err(|e| format!("{}: {e} ({raw:?})", path.join("temp0").display()));
        }
    }
    Err(format!("no hwmon named sy7636a_temperature under {}", hwmon_dir.display()))
}

/// Bound the init table: every pan code must name one of the three init
/// slots, and the phase count must be sane. A damaged wbf could
/// otherwise pan to a data slot.
fn check_init_table(init: &InitPhases) -> Result<(), Error> {
    if init.pan_codes.is_empty() {
        return Err(Error::InitTable("empty init table".into()));
    }
    if init.pan_codes.len() > 1024 {
        return Err(Error::InitTable(format!("{} init phases is not plausible", init.pan_codes.len())));
    }
    for (i, &code) in init.pan_codes.iter().enumerate() {
        if (code & 0xf) > 2 {
            return Err(Error::InitTable(format!(
                "init phase {i} pans to slot {} (only 0, 1, 2 are init slots)", code & 0xf)));
        }
    }
    Ok(())
}

/// Run the INIT clear sequence: fill 3 slots with init patterns, walk
/// through the per-phase pan codes, blank, then zero the slots back.
fn run_init_clear(fb: &dyn FbStorage, init: &InitPhases) -> Result<(), Error> {
    if init.pan_codes.is_empty() {
        return Ok(()); // nothing to do
    }

    // Fill 3 slots with the panel's init-mode patterns. The panel
    // hardware cycles through these as the init waveform drives. SAFETY:
    // we have exclusive access to the fb here (no threads spawned yet).
    let slot_size = fb.slot_size();
    let mut s0 = vec![0u8; slot_size];
    let mut s1 = vec![0u8; slot_size];
    let mut s2 = vec![0u8; slot_size];
    fill_pan_buffer(&mut s0, 0);
    fill_pan_buffer(&mut s1, 0x5555);
    fill_pan_buffer(&mut s2, 0xaaaa);
    unsafe {
        core::ptr::copy_nonoverlapping(s0.as_ptr(), fb.slot_ptr(0).as_ptr(), slot_size);
        core::ptr::copy_nonoverlapping(s1.as_ptr(), fb.slot_ptr(1).as_ptr(), slot_size);
        core::ptr::copy_nonoverlapping(s2.as_ptr(), fb.slot_ptr(2).as_ptr(), slot_size);
    }

    // Drive the init waveform: unblank to first phase, then pan through
    // each subsequent phase, then idle + blank. On any pan error, park
    // and blank before returning.
    let drive = || -> Result<(), Error> {
        fb.unblank((init.pan_codes[0] & 0xf) as u32)?;
        fb.pan(PAN_BUFFERS_COUNT as u32)?;
        for &code in init.pan_codes.iter().skip(1) {
            fb.pan((code & 0xf) as u32)?;
        }
        fb.pan(PAN_BUFFERS_COUNT as u32)?;
        Ok(())
    };
    let driven = drive();
    let _ = fb.pan(PAN_BUFFERS_COUNT as u32);
    let blanked = fb.blank();
    driven?;
    blanked?;

    // Zero the three init slots back to the standard zero pan-buffer
    // pattern so subsequent generator writes start from a clean base.
    let zero = {
        let mut b = vec![0u8; slot_size];
        fill_pan_buffer(&mut b, 0);
        b
    };
    unsafe {
        for slot in 0..3 {
            core::ptr::copy_nonoverlapping(
                zero.as_ptr(), fb.slot_ptr(slot).as_ptr(), slot_size);
        }
    }

    Ok(())
}

/// Convert a user-space rect + image into the panel-coord rect + the
/// 4-bit packed buffer the encoder expects.
///
/// The panel hardware is rotated 90 degrees from the user's portrait view:
///
/// ```text
///     user.x (horizontal, 0..=1403) -> panel column (1403 - x)
///     user.y (vertical,   0..=1871) -> panel row    (1871 - y)
/// ```
///
/// Both axes also flip end-for-end. So the user rect's "max" corner
/// becomes the panel rect's "min" corner and vice versa. The encoder
/// requires the panel-row range to be 8-aligned (it packs 8 rows per
/// cell), so we round outward.
///
/// The walk is tiled (InkHub proof patch): a panel column is a user
/// column, so a straight column-major walk reads the row-major image
/// one u16 per cache line; 32 x 32 tiles read every line once.
pub fn build_msg_buffer(image: &[u16], r: Rect) -> (PanelRect, Vec<u8>, u16) {
    const MAX_COL: i32 = SCREEN_WIDTH  as i32 - 1;  // 1403
    const MAX_ROW: i32 = SCREEN_HEIGHT as i32 - 1;  // 1871
    const TILE: usize = 32;

    let col_min = (MAX_COL - r.x2 as i32).clamp(0, MAX_COL) as u16;
    let col_max = (MAX_COL - r.x1 as i32).clamp(0, MAX_COL) as u16;
    let row_min = ((MAX_ROW - r.y2 as i32).clamp(0, MAX_ROW) & !7) as u16;
    let row_max = ((MAX_ROW - r.y1 as i32).clamp(0, MAX_ROW) | 7) as u16;

    let width  = (row_max - row_min + 1) as usize;
    let height = (col_max - col_min + 1) as usize;
    let mut buffer = vec![0u8; width * height];

    // Buffer layout: buffer[col_offset * width + row_offset], where
    // col_offset = panel_col - col_min and row_offset = panel_row - row_min.
    // The encoder reads it back with the same indexing. Every panel
    // row/col inside the panel maps to a user pixel inside the image
    // (the alignment only rounds within 0..=MAX_ROW), so no bounds check
    // is needed per pixel.
    let (c0, c1) = (col_min as usize, col_max as usize + 1);
    let (r0, r1) = (row_min as usize, row_max as usize + 1);
    let mut cb = c0;
    while cb < c1 {
        let ce = (cb + TILE).min(c1);
        let mut rb = r0;
        while rb < r1 {
            let re = (rb + TILE).min(r1);
            for panel_col in cb..ce {
                let user_x = MAX_COL as usize - panel_col;
                let out = &mut buffer[(panel_col - c0) * width + (rb - r0) .. (panel_col - c0) * width + (re - r0)];
                for (o, panel_row) in out.iter_mut().zip(rb..re) {
                    let user_y = MAX_ROW as usize - panel_row;
                    let pixel = image[user_y * SCREEN_WIDTH + user_x];
                    *o = (((pixel & 0xff) >> 1) & 0xf) as u8;
                }
            }
            rb = re;
        }
        cb = ce;
    }

    (PanelRect { row_min, row_max, col_min, col_max }, buffer, width as u16)
}

/// Silence dead-code warning when constants are only conditionally used.
#[allow(dead_code)]
const _UNUSED: (usize, usize, usize) = (PAN_BUFFER_SIZE, PAN_BUFFERS_COUNT, PAN_LINE_SIZE);

#[cfg(test)]
mod tests {
    use super::*;

    use crate::mock::MemoryRing;
    use crate::waveform::standard_xochitl_modes;

    /// A pack with temperature ranges and init tables and nothing else:
    /// enough for the temperature and init-clear paths.
    fn bare_pack(init_codes: Vec<u8>) -> WaveformPack {
        let temp_ranges = vec![(0u8, 3u8), (3, 6), (6, 10), (10, 15), (15, 20), (20, 25), (25, 30), (30, 100)];
        let init = temp_ranges.iter().map(|_| InitPhases { pan_codes: init_codes.clone() }).collect();
        WaveformPack { temp_ranges, init, modes: Vec::new() }
    }

    fn hwmon_with(what: &str, temp: Option<&str>) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "swtcon-temp-{}-{what}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("hwmon1")).unwrap();
        std::fs::write(dir.join("hwmon1/name"), "sy7636a_temperature\n").unwrap();
        if let Some(t) = temp { std::fs::write(dir.join("hwmon1/temp0"), t).unwrap(); }
        dir
    }

    fn settings(hwmon_dir: PathBuf, post_unblank: Option<PostUnblankHook>) -> Settings {
        Settings { hwmon_dir, temp_offset_c: -2, raw_temp_window: Some((1, 50)), post_unblank }
    }

    #[test]
    fn every_mode_indexes_the_panel_table_by_its_own_wbf_number() {
        // The whole point of the rename: the index IS the table number,
        // so nothing has to remember a load order.
        assert_eq!(Mode::Du.pack_index(), 1);
        assert_eq!(Mode::Gc16.pack_index(), 2);
        assert_eq!(Mode::Gl16.pack_index(), 3);
        assert_eq!(Mode::Gc16Regal.pack_index(), 4);
        assert_eq!(Mode::Gl16Regal.pack_index(), 5);
        assert_eq!(Mode::A2.pack_index(), 6);
        assert_eq!(Mode::Du4.pack_index(), 7);
        let table = standard_xochitl_modes();
        for mode in Mode::ALL {
            let index = mode.pack_index();
            assert_eq!(table[index].mode as usize, index, "{mode:?} loads WBF mode {index}");
        }
        let mut seen: Vec<usize> = Mode::ALL.iter().map(|m| m.pack_index()).collect();
        seen.sort_unstable();
        assert_eq!(seen, vec![1, 2, 3, 4, 5, 6, 7], "seven modes, no two on the same table");
        assert_eq!(table.len(), 8, "and index 0 is INIT, which the clear drives");
    }

    #[test]
    fn the_temperature_is_read_with_the_rails_up_and_never_guessed() {
        let pack = bare_pack(vec![0, 1, 2]);
        let state = TempState::default();

        let dir = hwmon_with("reads", Some("22\n"));
        read_temperature(&settings(dir.clone(), None), &pack, &state).expect("22 C reads");
        assert_eq!(state.raw_c.load(Ordering::SeqCst), 22);
        assert_eq!(state.c.load(Ordering::SeqCst), 20, "the library's 2 C offset");
        assert_eq!(state.index.load(Ordering::SeqCst), 5, "20 C falls in the 20 to 25 range");

        // A colder panel moves the index on the next read: this is what
        // running it on every unblank is for.
        std::fs::write(dir.join("hwmon1/temp0"), "9\n").unwrap();
        read_temperature(&settings(dir.clone(), None), &pack, &state).expect("9 C reads");
        assert_eq!(state.index.load(Ordering::SeqCst), 2, "7 C falls in the 6 to 10 range");

        for (value, expected) in [("0\n", "read 0"), ("60\n", "outside the 1 to 50"), ("-5\n", "outside the 1 to 50")] {
            std::fs::write(dir.join("hwmon1/temp0"), value).unwrap();
            let err = read_temperature(&settings(dir.clone(), None), &pack, &state)
                .expect_err("{value} must be refused");
            assert!(err.contains(expected), "{err}");
        }
        // And the last good index is still the one on record: nothing
        // silently falls back to a table of its own choosing.
        assert_eq!(state.index.load(Ordering::SeqCst), 2);

        let missing = hwmon_with("missing", None);
        let err = read_temperature(&settings(missing.clone(), None), &pack, &state)
            .expect_err("a missing temp0 is an error");
        assert!(err.contains("temp0"), "{err}");
        let _ = std::fs::remove_dir_all(&missing);

        let refusing: PostUnblankHook = Arc::new(|| Err("SDOE is disabled".into()));
        std::fs::write(dir.join("hwmon1/temp0"), "22\n").unwrap();
        let err = read_temperature(&settings(dir.clone(), Some(refusing)), &pack, &state)
            .expect_err("the rails hook decides first");
        assert!(err.contains("SDOE"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_full_update_drives_every_pixel_and_a_partial_one_only_what_changed() {
        // The one difference between the two tables is the (src == tgt)
        // diagonal, and it is the whole of what a flash is for.
        use crate::waveform::{ModeWaveform, PhaseTable};
        let mut full_data = vec![0u16; 256];
        let mut partial_data = vec![0u16; 256];
        for src in 0..16usize {
            for tgt in 0..16usize {
                full_data[(src << 4) | tgt] = 0x5555;
                partial_data[(src << 4) | tgt] = if src == tgt { 0 } else { 0x5555 };
            }
        }
        let table = |data: Vec<u16>| Arc::new(PhaseTable { phase_count: 8, data });
        let mode_wf = ModeWaveform {
            full: vec![table(full_data)],
            partial: vec![table(partial_data)],
        };
        let mut pack = bare_pack(vec![0, 1, 2]);
        pack.modes = (0..8).map(|_| mode_wf.clone()).collect();

        let chosen = phase_table(&pack, Mode::Gc16, 0, true).unwrap();
        assert_eq!(chosen.data[(7 << 4) | 7], 0x5555, "a full update drives an unchanged pixel");
        let chosen = phase_table(&pack, Mode::Gc16, 0, false).unwrap();
        assert_eq!(chosen.data[(7 << 4) | 7], 0, "a partial update leaves it alone");
        assert_eq!(chosen.data[(7 << 4) | 8], 0x5555, "and drives the ones that changed");

        // A temperature or a mode the pack does not carry is an error,
        // never the nearest table.
        assert!(matches!(phase_table(&pack, Mode::Gc16, 3, true),
            Err(Error::NoWaveform { temp_idx: 3, .. })));
        pack.modes.clear();
        assert!(matches!(phase_table(&pack, Mode::Du, 0, false),
            Err(Error::NoWaveform { mode_idx: 1, .. })));
    }

    #[test]
    fn the_init_clear_pans_only_init_slots_and_leaves_the_panel_blanked() {
        let fb = MemoryRing::new(Duration::ZERO, Duration::ZERO, Duration::ZERO);
        fb.record_pans(true);
        let pack = bare_pack(vec![0x10, 0x01, 0x02, 0x11, 0x00]);
        clear_to_white(fb.as_ref(), &pack, 5).expect("the init clear runs");
        let scanned: Vec<u32> = fb.pan_snapshots().iter().map(|(idx, _)| *idx).collect();
        assert!(!scanned.is_empty(), "the init waveform drove something");
        for idx in &scanned {
            assert!(matches!(idx, 0 | 1 | 2 | 16), "the clear panned slot {idx}, which is a data slot");
        }
        assert_eq!(scanned.last(), Some(&16), "parked on the neutral slot before the blank");
        assert!(fb.blanked_now(), "and blanked");

        // A table naming a data slot is a damaged wbf and is refused
        // before a single pan.
        let fb = MemoryRing::new(Duration::ZERO, Duration::ZERO, Duration::ZERO);
        let err = clear_to_white(fb.as_ref(), &bare_pack(vec![0, 3]), 5)
            .expect_err("slot 3 is not an init slot");
        assert!(matches!(err, Error::InitTable(_)), "{err}");
        assert_eq!(fb.pans(), 0, "nothing was panned");
        assert_eq!(fb.unblanks(), 0, "and the rails were never brought up");
    }

    #[test]
    fn temp_index_follows_wbf_ranges() {
        let ranges = [(0u8, 3u8), (3, 6), (6, 10), (10, 15), (15, 20), (20, 25), (25, 30), (30, 100)];
        assert_eq!(pick_temp_idx(&ranges, -1), None);
        assert_eq!(pick_temp_idx(&ranges, 0), Some(0));
        assert_eq!(pick_temp_idx(&ranges, 2), Some(0));
        assert_eq!(pick_temp_idx(&ranges, 3), Some(1));
        assert_eq!(pick_temp_idx(&ranges, 22), Some(5));
        assert_eq!(pick_temp_idx(&ranges, 99), Some(7));
        assert_eq!(pick_temp_idx(&ranges, 150), Some(7));
        assert_eq!(pick_temp_idx(&[], 22), None);
    }

    #[test]
    fn raw_window_is_inclusive_and_optional() {
        assert!(check_raw_window(1, Some((1, 50))).is_ok());
        assert!(check_raw_window(50, Some((1, 50))).is_ok());
        assert!(check_raw_window(22, Some((1, 50))).is_ok());
        assert!(check_raw_window(0, Some((1, 50))).is_err());
        assert!(check_raw_window(51, Some((1, 50))).is_err());
        assert!(check_raw_window(-3, Some((1, 50))).is_err());
        assert!(check_raw_window(99, None).is_ok());
    }

    #[test]
    fn init_table_bounds() {
        assert!(check_init_table(&InitPhases { pan_codes: vec![] }).is_err());
        assert!(check_init_table(&InitPhases { pan_codes: vec![0, 1, 2, 0x12] }).is_ok());
        assert!(check_init_table(&InitPhases { pan_codes: vec![0, 3] }).is_err());
        assert!(check_init_table(&InitPhases { pan_codes: vec![0; 1025] }).is_err());
    }

    #[test]
    fn hwmon_reader_finds_the_named_sensor() {
        let dir = std::env::temp_dir().join(format!("swtcon-hwmon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("hwmon0")).unwrap();
        std::fs::create_dir_all(dir.join("hwmon1")).unwrap();
        std::fs::write(dir.join("hwmon0/name"), "max77818_charger\n").unwrap();
        std::fs::write(dir.join("hwmon1/name"), "sy7636a_temperature\n").unwrap();
        std::fs::write(dir.join("hwmon1/temp0"), "22\n").unwrap();
        assert_eq!(read_pmic_temperature(&dir), Ok(22));
        std::fs::write(dir.join("hwmon1/temp0"), "0\n").unwrap();
        assert_eq!(read_pmic_temperature(&dir), Ok(0));
        std::fs::remove_file(dir.join("hwmon1/name")).unwrap();
        assert!(read_pmic_temperature(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The crate's original walk, kept as the oracle for the tiled one.
    fn build_msg_buffer_naive(image: &[u16], r: Rect) -> (PanelRect, Vec<u8>, u16) {
        const MAX_COL: i32 = SCREEN_WIDTH  as i32 - 1;
        const MAX_ROW: i32 = SCREEN_HEIGHT as i32 - 1;
        let col_min = (MAX_COL - r.x2 as i32).clamp(0, MAX_COL) as u16;
        let col_max = (MAX_COL - r.x1 as i32).clamp(0, MAX_COL) as u16;
        let row_min = ((MAX_ROW - r.y2 as i32).clamp(0, MAX_ROW) & !7) as u16;
        let row_max = ((MAX_ROW - r.y1 as i32).clamp(0, MAX_ROW) | 7) as u16;
        let width  = row_max - row_min + 1;
        let height = col_max - col_min + 1;
        let mut buffer = vec![0u8; (width as usize) * (height as usize)];
        for panel_col in col_min..=col_max {
            for panel_row in row_min..=row_max {
                let user_x = MAX_COL - panel_col as i32;
                let user_y = MAX_ROW - panel_row as i32;
                if !(0..SCREEN_WIDTH as i32).contains(&user_x)
                    || !(0..SCREEN_HEIGHT as i32).contains(&user_y)
                {
                    continue;
                }
                let pixel = image[user_y as usize * SCREEN_WIDTH + user_x as usize];
                let gray = ((pixel & 0xff) >> 1) & 0xf;
                let buf_idx = (panel_col - col_min) as usize * width as usize
                            + (panel_row - row_min) as usize;
                buffer[buf_idx] = gray as u8;
            }
        }
        (PanelRect { row_min, row_max, col_min, col_max }, buffer, width)
    }

    #[test]
    fn tiled_msg_buffer_matches_the_naive_walk() {
        let mut x: u32 = 4242;
        let image: Vec<u16> = (0..SCREEN_WIDTH * SCREEN_HEIGHT).map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 16) as u16
        }).collect();
        let rects = [
            Rect::full(),
            Rect { x1: 0, y1: 0, x2: 0, y2: 0 },
            Rect { x1: 502, y1: 736, x2: 901, y2: 1135 },
            Rect { x1: 1, y1: 3, x2: 1403, y2: 1871 },
            Rect { x1: 17, y1: 9, x2: 1300, y2: 40 },
            Rect { x1: 1403, y1: 1871, x2: 1403, y2: 1871 },
        ];
        for r in rects {
            let (pa, ba, wa) = build_msg_buffer(&image, r);
            let (pb, bb, wb) = build_msg_buffer_naive(&image, r);
            assert_eq!((pa.row_min, pa.row_max, pa.col_min, pa.col_max), (pb.row_min, pb.row_max, pb.col_min, pb.col_max));
            assert_eq!(wa, wb);
            assert_eq!(ba, bb, "{r:?}");
        }
    }
}

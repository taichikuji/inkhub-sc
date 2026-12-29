//! Generator + vsync threads, the load-bearing concurrency piece.
//!
//! All cross-thread state lives in one [`SharedState`] behind an `Arc`:
//!
//! - **Slot ring** (`current_pan_phase`, `last_pan_phase`): the generator
//!   advances `last_pan_phase` (the newest published slot, inclusive) as
//!   it fills slots; vsync pans `current_pan_phase ..= last_pan_phase`.
//!   The modular slot index is `phase & 0xf`. Back-pressure caps the
//!   number of published, unpanned slots at [`RING_CAPACITY`] so the
//!   generator never writes the slot the LCDIF is scanning.
//! - **Queue**: the generator drains `Mutex<VecDeque<UpdateMsg>>`.
//!   External callers push into the queue and signal the generator.
//! - **Vsync wait**: `vsync_cond` wakes vsync on any of: new slots
//!   published, clear request, shutdown.
//! - **Generator wait**: `gen_cond` wakes the generator on any of: new
//!   msg enqueued, vsync drained the ring (back-pressure relief),
//!   shutdown.
//!
//! The fb is accessed via the [`crate::fb::FbStorage`] trait so this
//! module is testable with a mock backend that records call sequences
//! and lets tests deterministically pace "vsync".
//!
//! InkHub proof patch (September 2026), on top of swtcon 0.1.0. The
//! second revision, after run pat2 of 16 September (docs/ports/
//! remarkable-2.md): the first revision's generator encoded one phase per
//! pass over the whole panel and needed 35 to 40 ms per full-panel phase
//! against the 11,761 us panel tick, so vsync caught it at phase 19 of a
//! 38-phase Gc16 and the detector, correctly, aborted. This revision:
//!
//! - the generator encodes up to EIGHT phases per pass, the way
//!   libqsgepaper does: the waveform table already packs eight phases
//!   per u16 (lane b of the word at `(src << 4) | tgt`), so one pass
//!   over the rect gathers one word per pixel and transposes each strip's
//!   eight words into eight cells with a 2-bit 8x8 transpose in two
//!   u64s, then writes each cell into its own slot. Each content line is
//!   assembled in a cached staging line and copied whole into the
//!   write-combined framebuffer (no scattered halfword stores). The
//!   columns of the rect are split across `generator_threads` threads.
//! - the ring holds up to [`RING_CAPACITY`] published slots: after a pan
//!   returns, the slot before the one now scanning has finished and is
//!   cleared BEFORE `current_pan_phase` advances, so the newest slot the
//!   generator may reserve is the one just cleared, never the one
//!   scanning. Slots are panned inclusive of the newest published one;
//!   the first revision (and 0.1.0) never panned the last phase of a
//!   message until the next message pushed the counter on.
//! - the detector counts what the panel actually got. Every
//!   FBIOPAN_DISPLAY is timed: the ioctl returns at the flip, so the
//!   period from one pan's return to the next pan's return is one tick
//!   when the frames were back to back and two or more when the LCDIF
//!   scanned the neutral slot 16 in between (prevent-frying-pan
//!   re-points the next-buffer register at slot 16 after every flip). A
//!   period of 1.5 ticks or more counts `round(period / tick) - 1`
//!   neutral frames; so does a pan error. When vsync has panned every
//!   published slot while the generator is still inside a message
//!   (published != message_end), it WAITS for the next slots up to the
//!   point where the miss budget would be exceeded, and only then counts
//!   the neutral frames and aborts; catching up is not itself a miss.
//!   Between messages (published == message_end) neutral frames are the
//!   idle state and are never counted. Beyond `allowed_misses` the vsync
//!   thread parks on slot 16, blanks (rails off), stops the generator and
//!   exits; `flush` reports it; nothing retries.
//! - vsync starts a message once `prefetch` slots are published or the
//!   whole message is; the default is one pass (8).
//! - `row_base` (content rows start at `row_base + panel column`) stays a
//!   parameter; the runtime blanks the panel on drop after joining both
//!   threads; the vsync and generator threads can take SCHED_FIFO
//!   priorities of their own (`rt`), the caller's threads stay as they
//!   are.
//!
//! Third revision (16 September, evening), after the safety review of the
//! second: the frame-done status. On this kernel FBIOPAN_DISPLAY enables
//! the CUR_FRAME_DONE interrupt and waits for it; only the interrupt
//! handler clears the status, and the LCDIF sets the status at every
//! frame boundary whether or not the interrupt is enabled. A pan issued
//! after a boundary that no pan waited for therefore returns at once, and
//! because prevent-frying-pan re-points the next-buffer register at slot
//! 16 as the ioctl returns, the slot it named is never scanned. That is
//! the state after the unblank (the 65 ms power-good wait is five
//! boundaries) and after every idle wait between messages. So every
//! message now opens with structural pans to slot 16 until one has
//! actually waited for a boundary (at most two: the first clears the
//! stale status, the second waits), as libqsgepaper and the 2026 C++ pan
//! the init slot twice at every worker tick; and a data pan that returns
//! in under [`STALL_MARGIN_US`] when it was not issued inside the last
//! STALL_MARGIN_US before a boundary is a stale return, charged as one
//! lost phase plus the neutral frames since the previous boundary. The
//! pan log records `stale` per pan and the stats carry the count and the
//! shortest data-pan duration.

extern crate alloc;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::constants::{PAN_BUFFER_SIZE, PAN_BUFFERS_COUNT, PAN_LINE_SIZE, SCREEN_HEIGHT, SCREEN_WIDTH};
use crate::fb::{FbStorage, fill_pan_buffer};
use crate::waveform::PhaseTable;

/// Published, unpanned slots the ring may hold. The 16 data slots minus
/// the one the LCDIF is scanning. The newest reservable slot is then the
/// one panned two flips ago, which vsync clears before it advances
/// `current_pan_phase`, so the generator never sees it as free earlier.
pub const RING_CAPACITY: i32 = 15;

/// Kept for callers of the first revision: the largest gap
/// `last_pan_phase - current_pan_phase` the ring allows.
pub const MAX_RING_GAP: i32 = RING_CAPACITY - 1;

/// Index of the "spare" idle slot: vsync pans here when there is nothing
/// to drive, and the driver itself points the LCDIF here after every flip.
const IDLE_SLOT: u32 = PAN_BUFFERS_COUNT as u32;

/// How many times the wake from a blank asks the driver for its rails
/// before the refusal is charged as a miss (InkHub proof patch).
///
/// Five, which is what `Framebuffer::unblank` itself does with the
/// FBIOBLANK(0) ioctl: "the ioctl can transiently fail under load". The
/// priming unblank at open has had that retry since the crate was
/// written; the wake from an idle blank did not, so one transient
/// refusal charged a miss against a budget of zero and parked the panel.
pub const UNBLANK_ATTEMPTS: u32 = 5;

/// Phases one generator pass produces: the eight lanes of one waveform
/// table word.
pub const GROUP: i32 = 8;

/// One LCDIF frame at the proved 260 x 1408 mode (pixclock 0x7080 ps,
/// 263 x 1553 clocks with the margins the fb var carries): 85 Hz. The
/// value libqsgepaper and the 2026 C++ pace against.
pub const PANEL_TICK_US: u32 = 11_761;

/// A pan-to-pan period of this much or more means the LCDIF scanned at
/// least one neutral frame between the two data frames: 1.5 ticks.
pub const MISS_PERIOD_US: u32 = PANEL_TICK_US + PANEL_TICK_US / 2;

/// Kept for the first revision's callers: the interval threshold.
pub const MISS_INTERVAL_US: u32 = MISS_PERIOD_US;

/// How long before the frame-done the next pan must be issued, at the
/// latest, for the wait on a stalled generator to give up: the ioctl
/// needs a moment to write the next-buffer register. It is also the
/// shortest a real pan can take: vsync never issues a data pan inside
/// the last STALL_MARGIN_US before a boundary (the drain issues within a
/// millisecond of the previous return, the wait on a late generator gives
/// up STALL_MARGIN_US before the boundary), so a data pan that returns
/// faster came back on a stale frame-done status and its slot was never
/// scanned; see [`is_stale_return`].
pub const STALL_MARGIN_US: u64 = 1_000;

/// Default head start: one pass.
pub const DEFAULT_PREFETCH: i32 = GROUP;

/// Default content row base: content rows start at `row_base + column`.
/// The 2020 C++ and the crate say 4; the byte-verified library says 3.
/// The photograph decides (docs/ports/remarkable-2.md).
pub const DEFAULT_ROW_BASE: usize = 4;

/// Default number of generator threads (the rect's columns are split).
pub const DEFAULT_GENERATOR_THREADS: usize = 2;

/// SCHED_FIFO priorities for the two runtime threads (and the generator's
/// workers, which take the generator's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RtPriorities {
    pub vsync: i32,
    pub generator: i32,
}

/// Run by the vsync thread after every successful unblank, with the
/// rails up and nothing driven yet.
///
/// InkHub, round 1 of the reMarkable 2 port. The panel's temperature has
/// to be read with the rails up, and after an idle blank the next update
/// is the first moment that is true again, so the read belongs here
/// rather than in the caller. An `Err` is charged as a miss with its
/// reason, which under the default budget of zero parks the panel,
/// blanks it and ends the run: a table chosen for a temperature nobody
/// could read is not something to drive a waveform with.
pub type UnblankHook = Arc<dyn Fn() -> Result<(), std::string::String> + Send + Sync>;

/// Tuning the InkHub proof patch adds to [`SharedState`].
#[derive(Debug, Clone, Copy)]
pub struct RuntimeOptions {
    pub row_base: usize,
    /// Neutral frames an update may suffer before the run is aborted.
    pub allowed_misses: u32,
    /// Slots that must be published before vsync starts a message (a
    /// whole message always starts). 1..=RING_CAPACITY.
    pub prefetch: i32,
    /// Threads the generator splits a pass over (1 or 2).
    pub generator_threads: usize,
    /// SCHED_FIFO for the runtime threads; `None` leaves them as spawned.
    pub rt: Option<RtPriorities>,
    /// The panel tick the detector measures against, in microseconds.
    /// [`PANEL_TICK_US`] on the device; the tests use a slower one so
    /// host scheduling jitter cannot reach 1.5 ticks.
    pub tick_us: u32,
    /// How long vsync sits parked on the neutral slot with nothing to
    /// drive before it blanks the panel (rails off), in milliseconds.
    /// `0` never blanks while the runtime is up.
    ///
    /// InkHub, round 1 of the reMarkable 2 port. The rails follow
    /// FBIOBLANK on fb0 and nothing else (docs/ports/remarkable-2.md,
    /// "The panel power path and who enables it"), so an idle session
    /// that stays unblanked holds VCOM, SDOE and the sy7636a up for
    /// nothing. The next update unblanks through the existing path,
    /// which re-reads the temperature and pans slot 16 structurally
    /// until a frame boundary has been acknowledged.
    pub idle_blank_ms: u32,
}

/// Default idle blank: three seconds parked on the neutral slot.
pub const DEFAULT_IDLE_BLANK_MS: u32 = 3_000;

impl Default for RuntimeOptions {
    fn default() -> Self {
        Self {
            row_base: DEFAULT_ROW_BASE,
            allowed_misses: 0,
            prefetch: DEFAULT_PREFETCH,
            generator_threads: DEFAULT_GENERATOR_THREADS,
            rt: None,
            tick_us: PANEL_TICK_US,
            idle_blank_ms: DEFAULT_IDLE_BLANK_MS,
        }
    }
}

/// Per-pan timing record. `interval_us` is the time from the previous
/// pan's return to this pan's issue, `duration_us` how long the ioctl
/// blocked, `period_us` the time from the previous pan's return to this
/// one's (0 when there was no previous data pan in this message), and
/// `neutral_frames` how many frames the LCDIF scanned between the two
/// data frames, from the period.
#[derive(Debug, Clone, Copy)]
pub struct PanRecord {
    /// Microseconds from the last `clear_pan_log` (or the runtime's
    /// start) to this pan's issue.
    pub at_us: u32,
    pub interval_us: u32,
    pub duration_us: u32,
    pub period_us: u32,
    pub neutral_frames: u32,
    pub slot: u32,
    /// A data pan that returned on a stale frame-done status: its slot
    /// was never scanned (one phase lost).
    pub stale: bool,
}

/// One generator pass: how many phases it produced, how long it took,
/// and how many published slots were waiting for vsync before and after
/// it (the margin the pacing had).
#[derive(Debug, Clone, Copy)]
pub struct PassRecord {
    /// Microseconds from the last `clear_pan_log` to the pass's start.
    pub at_us: u32,
    pub phases: u32,
    pub us: u32,
    pub avail_before: i32,
    pub avail_after: i32,
}

/// Summary of the pan log for one run or one update.
#[derive(Debug, Clone, Default)]
pub struct PanStats {
    /// Every pan, structural ones included.
    pub pans: usize,
    /// Pans of data slots.
    pub data_pans: usize,
    pub min_interval_us: u32,
    pub mean_interval_us: u32,
    pub max_interval_us: u32,
    /// Over the measured periods (data pans that follow a pan which
    /// waited for a boundary).
    pub min_period_us: u32,
    pub mean_period_us: u32,
    pub max_period_us: u32,
    /// Periods of 1.5 ticks or more (at least one neutral frame went in).
    pub over_1_5_ticks: usize,
    /// Periods of 2.5 ticks or more (two or more neutral frames).
    pub over_2_5_ticks: usize,
    /// Neutral frames counted from the periods in the log.
    pub neutral_frames: u32,
    pub max_duration_us: u32,
    /// The shortest a data pan's ioctl blocked (0 when there was none).
    /// On the device a real pan is at least [`STALL_MARGIN_US`].
    pub min_data_duration_us: u32,
    /// Data pans that returned on a stale frame-done status (never
    /// scanned; each one a lost phase).
    pub stale_pans: usize,
    /// Misses charged against the budget in the run (periods, pan errors,
    /// stale returns, a stalled generator).
    pub misses: u32,
    pub deadline_missed: bool,
    pub reason: Option<std::string::String>,
    /// Generator passes since the log was cleared.
    pub passes: usize,
    pub max_pass_us: u32,
    pub mean_pass_us: u32,
    /// Microseconds per phase over all passes.
    pub us_per_phase: u32,
    /// The fewest published slots left for vsync when a pass finished.
    pub min_avail_after: i32,
    /// When the first data pan was issued, microseconds from the last
    /// `clear_pan_log` (0 when there was none).
    pub first_data_pan_us: u32,
}

/// Rectangle in panel coordinates (panel orientation, not user
/// orientation). The panel is 1872 rows (the "tall" axis) x 1404 cols
/// (the "wide" axis). The row range must be 8-aligned (`row_min & !7`
/// and `row_max | 7`) because the encoder packs 8 rows per cell.
#[derive(Debug, Clone, Copy)]
pub struct PanelRect {
    pub row_min: u16,
    pub row_max: u16,
    pub col_min: u16,
    pub col_max: u16,
}

/// One update enqueued by an external caller. Owns its pixel buffer and
/// holds an `Arc` to the per-phase waveform table to use.
pub struct UpdateMsg {
    pub rect: PanelRect,
    /// 4-bit grayscale pixels (one nibble per byte, packed row-major
    /// over the rect). Layout: `buffer[col_offset * width + row_offset]`,
    /// where `col_offset = panel_col - rect.col_min` and `row_offset =
    /// panel_row - rect.row_min`.
    pub buffer: Vec<u8>,
    /// Number of panel rows in the rect (`row_max - row_min + 1`).
    pub width: u16,
    /// Per-(mode, temp) phase table. Drives the encoder.
    pub waveform: Arc<PhaseTable>,
    /// Optional cap on the number of phases the generator emits.
    /// When `Some(n)`, only the first `n` phases of the waveform are
    /// driven and `commit_change_tracking` is skipped so the next
    /// update still sees the pre-preview pixel state as its source.
    /// Used for fast "preview" pen strokes that aren't fully settled.
    pub phase_limit: Option<u32>,
}

/// A `Send + Sync` wrapper around exclusive-ownership-by-slot raw
/// storage. Used for `change_tracking` (generator-only) and
/// `dirty_columns` (split per-slot between generator and vsync via the
/// ring invariant).
struct UnsafeStorage {
    ptr: *mut u8,
    len: usize,
}

unsafe impl Send for UnsafeStorage {}
unsafe impl Sync for UnsafeStorage {}

impl UnsafeStorage {
    fn new(len: usize) -> Self {
        let mut v: Vec<u8> = vec![0; len];
        let ptr = v.as_mut_ptr();
        // Move the buffer into a raw allocation we leak; freed in Drop.
        core::mem::forget(v);
        Self { ptr, len }
    }

    /// SAFETY: caller guarantees no other thread is concurrently
    /// accessing the same byte range.
    unsafe fn slice_mut(&self, offset: usize, len: usize) -> &mut [u8] {
        debug_assert!(offset + len <= self.len);
        unsafe { core::slice::from_raw_parts_mut(self.ptr.add(offset), len) }
    }

    unsafe fn slice(&self, offset: usize, len: usize) -> &[u8] {
        debug_assert!(offset + len <= self.len);
        unsafe { core::slice::from_raw_parts(self.ptr.add(offset), len) }
    }
}

impl Drop for UnsafeStorage {
    fn drop(&mut self) {
        // SAFETY: ptr came from Vec::with_capacity(len)/forget; reconstruct
        // and let Vec free.
        unsafe {
            let _ = Vec::from_raw_parts(self.ptr, self.len, self.len);
        }
    }
}

/// State shared between the generator + vsync threads + external
/// producers. Constructed once, wrapped in `Arc`, cloned to each thread.
pub struct SharedState {
    // ---- Slot ring (atomics; multi-thread read/write) ----
    /// Next slot vsync pans. Starts at 1: the generator's first slot.
    pub current_pan_phase:  AtomicI32,
    /// Newest published slot, inclusive. Starts at 0 (nothing).
    pub last_pan_phase:     AtomicI32,
    /// `last_pan_phase` as it stood when the most recent message was
    /// completely published. `last_pan_phase == message_end` means every
    /// published slot belongs to a finished message.
    pub message_end:        AtomicI32,
    pub is_blanked:         AtomicBool,
    /// True while vsync sits on the neutral slot between messages (or has
    /// not started); false from a message's first pan until the idle park
    /// after its last. `flush` waits for it so the stage's pan log is
    /// complete and the panel is parked when the call returns.
    pub vsync_parked:       AtomicBool,

    // ---- Shutdown flags ----
    pub vsync_shutdown:     AtomicBool,
    pub generator_shutdown: AtomicBool,

    // ---- Vsync's request inputs ----
    pub vsync_clear_request: AtomicBool,
    /// The live idle blank, in milliseconds, from
    /// [`RuntimeOptions::idle_blank_ms`]; `0` never blanks. Vsync reads
    /// it every time it parks, so a caller can turn it off for a burst
    /// of updates and back on afterwards.
    pub idle_blank_ms:   AtomicU32,
    /// Run after every successful unblank, with the rails up and nothing
    /// driven: see [`UnblankHook`].
    unblank_hook: Mutex<Option<UnblankHook>>,
    /// Idle blanks taken since the runtime started (InkHub proof patch).
    pub idle_blanks: AtomicU32,
    /// What the last wake from one of them cost, in milliseconds, and
    /// how many unblank attempts it took. Both are what the wake line
    /// says; they are here as well so a test can read the same numbers
    /// the journal gets.
    pub last_wake_ms: AtomicU32,
    pub last_wake_attempts: AtomicU32,

    // ---- InkHub proof patch: deadline detector ----
    /// True while the generator is inside a message.
    pub generator_busy:  AtomicBool,
    /// Set once the miss budget is exhausted; the run is over.
    pub deadline_missed: AtomicBool,
    /// Neutral frames charged so far (including the allowed ones).
    pub misses:          AtomicU32,
    /// Messages submitted and messages the generator has finished
    /// publishing; `flush` compares them.
    pub messages_submitted: AtomicU64,
    pub messages_done:      AtomicU64,
    pub options:         RuntimeOptions,
    pan_log:             Mutex<Vec<PanRecord>>,
    pass_log:            Mutex<Vec<PassRecord>>,
    log_epoch:           Mutex<Instant>,
    abort_reason:        Mutex<Option<std::string::String>>,

    // ---- Message queue ----
    msg_queue: Mutex<VecDeque<UpdateMsg>>,

    // ---- Generator wait condition ----
    /// Single condvar for all generator wakeup reasons:
    ///   - new msg enqueued (by external producer)
    ///   - vsync drained the ring (back-pressure relief)
    ///   - shutdown requested
    /// All predicates must be checked while holding `gen_lock`. This is
    /// the same `Mutex<()>` that all notifiers lock before broadcasting,
    /// so the lock-acquire fence ensures we observe all atomic predicates
    /// the notifier wrote to before notifying: no missed wakeups.
    gen_cond: Condvar,
    gen_lock: Mutex<()>,

    // ---- Vsync wait condition (same pattern) ----
    vsync_cond: Condvar,
    vsync_lock: Mutex<()>,

    // ---- Encoder-shared storage ----
    change_tracking: UnsafeStorage,  // SCREEN_WIDTH * SCREEN_HEIGHT bytes
    dirty_columns:   UnsafeStorage,  // SCREEN_WIDTH * (PAN_BUFFERS_COUNT + 1) bytes
    /// Pre-built content-template line (`fill_line(value=0)` output) used
    /// by `clear_dirty_buffer` to reset slot lines and by the generator as
    /// the base of every staged line. Carries the panel control flags in
    /// the high 16 bits of each cell; copying all-zeros would strip them.
    zero_content_line: Vec<u8>,
}

impl SharedState {
    pub fn new() -> Arc<Self> {
        Self::with_options(RuntimeOptions::default())
    }

    pub fn with_options(options: RuntimeOptions) -> Arc<Self> {
        assert!(options.row_base == 3 || options.row_base == 4,
            "row_base must be 3 or 4, got {}", options.row_base);
        assert!(options.prefetch >= 1 && options.prefetch <= RING_CAPACITY,
            "prefetch must be 1..={RING_CAPACITY}, got {}", options.prefetch);
        assert!(options.generator_threads >= 1 && options.generator_threads <= 4,
            "generator_threads must be 1..=4, got {}", options.generator_threads);
        assert!(options.tick_us >= 1000, "tick_us must be at least 1000, got {}", options.tick_us);
        let change_len = SCREEN_WIDTH * SCREEN_HEIGHT;
        let dirty_len  = SCREEN_WIDTH * (PAN_BUFFERS_COUNT + 1);
        let change_tracking = UnsafeStorage::new(change_len);
        // Post-init the panel is white. Encoder's src lookup must agree
        // with the physical panel state: initialize every byte to
        // 0xFF (gray nibble 15 in both nibbles, matching the
        // `v | (v << 4)` packing the encoder writes back).
        // SAFETY: change_tracking owned exclusively by us at construction.
        unsafe { change_tracking.slice_mut(0, change_len).fill(0xFF); }

        // Build the zero-content line by initializing a full pan buffer
        // and copying out its row 3 (the content template).
        let mut tmp = vec![0u8; PAN_BUFFER_SIZE * PAN_LINE_SIZE];
        fill_pan_buffer(&mut tmp, 0);
        let zero_content_line = tmp[3 * PAN_LINE_SIZE .. 4 * PAN_LINE_SIZE].to_vec();

        Arc::new(Self {
            current_pan_phase:  AtomicI32::new(1),
            last_pan_phase:     AtomicI32::new(0),
            message_end:        AtomicI32::new(0),
            is_blanked:         AtomicBool::new(true),
            vsync_parked:       AtomicBool::new(true),
            vsync_shutdown:     AtomicBool::new(false),
            generator_shutdown: AtomicBool::new(false),
            vsync_clear_request: AtomicBool::new(false),
            idle_blank_ms:   AtomicU32::new(options.idle_blank_ms),
            unblank_hook:    Mutex::new(None),
            idle_blanks:        AtomicU32::new(0),
            last_wake_ms:       AtomicU32::new(0),
            last_wake_attempts: AtomicU32::new(0),
            generator_busy:  AtomicBool::new(false),
            deadline_missed: AtomicBool::new(false),
            misses:          AtomicU32::new(0),
            messages_submitted: AtomicU64::new(0),
            messages_done:      AtomicU64::new(0),
            options,
            pan_log:         Mutex::new(Vec::with_capacity(4096)),
            pass_log:        Mutex::new(Vec::with_capacity(64)),
            log_epoch:       Mutex::new(Instant::now()),
            abort_reason:    Mutex::new(None),
            msg_queue: Mutex::new(VecDeque::new()),
            gen_cond:   Condvar::new(),
            gen_lock:   Mutex::new(()),
            vsync_cond: Condvar::new(),
            vsync_lock: Mutex::new(()),
            change_tracking,
            dirty_columns:   UnsafeStorage::new(dirty_len),
            zero_content_line,
        })
    }

    /// Externally enqueue a msg. Wakes the generator.
    pub fn submit(&self, msg: UpdateMsg) {
        self.messages_submitted.fetch_add(1, Ordering::SeqCst);
        self.msg_queue.lock().unwrap().push_back(msg);
        self.notify_generator();
    }

    /// Number of msgs queued but not yet drained by the generator.
    pub fn pending_count(&self) -> usize {
        self.msg_queue.lock().unwrap().len()
    }

    /// Published slots vsync has not panned yet.
    pub fn available(&self) -> i32 {
        self.last_pan_phase.load(Ordering::SeqCst) - self.current_pan_phase.load(Ordering::SeqCst) + 1
    }

    /// True once every published slot has been panned.
    pub fn drained(&self) -> bool {
        self.available() <= 0
    }

    /// Wake the generator (queue change OR back-pressure relief).
    pub fn notify_generator(&self) {
        let _g = self.gen_lock.lock().unwrap();
        self.gen_cond.notify_all();
    }

    /// Wake vsync (new pan produced OR shutdown OR clear).
    pub fn notify_vsync(&self) {
        let _g = self.vsync_lock.lock().unwrap();
        self.vsync_cond.notify_all();
    }

    /// Request shutdown of both threads. Caller is responsible for joining
    /// the JoinHandles afterward.
    pub fn request_shutdown(&self) {
        self.generator_shutdown.store(true, Ordering::SeqCst);
        self.vsync_shutdown.store(true, Ordering::SeqCst);
        self.notify_generator();
        self.notify_vsync();
    }

    /// Install the hook the vsync thread runs after every unblank.
    /// Replaces any previous one.
    pub fn set_unblank_hook(&self, hook: UnblankHook) {
        *self.unblank_hook.lock().unwrap() = Some(hook);
    }

    /// The hook, cloned, so vsync never calls it with the lock held.
    fn unblank_hook(&self) -> Option<UnblankHook> {
        self.unblank_hook.lock().unwrap().clone()
    }

    /// Forget what the panel is showing: every pixel is white again,
    /// which is what the INIT clear leaves behind.
    ///
    /// Only between a [`Runtime::quiesce`] and its [`Runtime::resume`],
    /// when neither thread is running: the generator reads this buffer
    /// on every pass.
    pub fn reset_change_tracking(&self) {
        let len = SCREEN_WIDTH * SCREEN_HEIGHT;
        // SAFETY: the caller holds the runtime quiesced, so the
        // generator thread does not exist.
        unsafe { self.change_tracking.slice_mut(0, len).fill(0xFF); }
    }

    /// Put the ring counters back where a fresh runtime starts, for a
    /// resume after a quiesce. The slots themselves are cleared by
    /// [`Runtime::quiesce`] before the threads are gone.
    fn rewind_ring(&self) {
        self.current_pan_phase.store(1, Ordering::SeqCst);
        self.last_pan_phase.store(0, Ordering::SeqCst);
        self.message_end.store(0, Ordering::SeqCst);
        self.vsync_parked.store(true, Ordering::SeqCst);
        self.generator_busy.store(false, Ordering::SeqCst);
    }

    /// Why the run was aborted, if it was.
    pub fn abort_reason(&self) -> Option<std::string::String> {
        self.abort_reason.lock().unwrap().clone()
    }

    /// Snapshot of the pan log since `clear_pan_log`.
    pub fn pan_records(&self) -> Vec<PanRecord> {
        self.pan_log.lock().unwrap().clone()
    }

    /// Snapshot of the generator's pass log since `clear_pan_log`.
    pub fn pass_records(&self) -> Vec<PassRecord> {
        self.pass_log.lock().unwrap().clone()
    }

    pub fn clear_pan_log(&self) {
        self.pan_log.lock().unwrap().clear();
        self.pass_log.lock().unwrap().clear();
        *self.log_epoch.lock().unwrap() = Instant::now();
    }

    /// Forget the generator's pass log ALONE (InkHub proof patch).
    ///
    /// `clear_pan_log` also drops the pan log and restamps the epoch, so
    /// a caller that only wants `pass_records().first()` to mean "the
    /// first pass after this moment" would silently turn every pan
    /// statistic into "since the last such moment". The adapter clears
    /// this on every governor raise, which with a two-second hold-over
    /// is every couple of seconds of reading.
    pub fn clear_pass_log(&self) {
        self.pass_log.lock().unwrap().clear();
    }

    /// Microseconds since the last `clear_pan_log`.
    fn since_epoch_us(&self, t: Instant) -> u32 {
        t.duration_since(*self.log_epoch.lock().unwrap()).as_micros().min(u32::MAX as u128) as u32
    }

    /// Summarise the pan and pass logs.
    pub fn pan_stats(&self) -> PanStats {
        let tick = self.options.tick_us;
        let log = self.pan_log.lock().unwrap();
        let passes = self.pass_log.lock().unwrap();
        let mut s = PanStats {
            pans: log.len(),
            misses: self.misses.load(Ordering::SeqCst),
            deadline_missed: self.deadline_missed.load(Ordering::SeqCst),
            reason: self.abort_reason.lock().unwrap().clone(),
            ..PanStats::default()
        };
        if !log.is_empty() {
            let mut total: u64 = 0;
            let mut ptotal: u64 = 0;
            let mut periods: u64 = 0;
            s.min_interval_us = u32::MAX;
            s.min_period_us = u32::MAX;
            s.min_data_duration_us = u32::MAX;
            for r in log.iter() {
                if r.slot != IDLE_SLOT {
                    if s.data_pans == 0 { s.first_data_pan_us = r.at_us; }
                    s.data_pans += 1;
                    s.min_data_duration_us = s.min_data_duration_us.min(r.duration_us);
                    if r.stale { s.stale_pans += 1; }
                }
                total += r.interval_us as u64;
                s.min_interval_us = s.min_interval_us.min(r.interval_us);
                s.max_interval_us = s.max_interval_us.max(r.interval_us);
                s.max_duration_us = s.max_duration_us.max(r.duration_us);
                if r.period_us > 0 {
                    periods += 1;
                    ptotal += r.period_us as u64;
                    s.min_period_us = s.min_period_us.min(r.period_us);
                    s.max_period_us = s.max_period_us.max(r.period_us);
                    if r.period_us >= tick + tick / 2 { s.over_1_5_ticks += 1; }
                    if r.period_us >= tick * 2 + tick / 2 { s.over_2_5_ticks += 1; }
                }
                s.neutral_frames += r.neutral_frames;
            }
            s.mean_interval_us = (total / log.len() as u64) as u32;
            if s.data_pans == 0 { s.min_data_duration_us = 0; }
            if periods > 0 {
                s.mean_period_us = (ptotal / periods) as u32;
            } else {
                s.min_period_us = 0;
            }
        }
        if !passes.is_empty() {
            s.passes = passes.len();
            let mut total: u64 = 0;
            let mut phases: u64 = 0;
            s.min_avail_after = i32::MAX;
            for p in passes.iter() {
                total += p.us as u64;
                phases += p.phases as u64;
                s.max_pass_us = s.max_pass_us.max(p.us);
                s.min_avail_after = s.min_avail_after.min(p.avail_after);
            }
            s.mean_pass_us = (total / passes.len() as u64) as u32;
            if phases > 0 { s.us_per_phase = (total / phases) as u32; }
        }
        s
    }

    /// Charge `count` neutral frames against the budget. Returns true when
    /// the budget is exhausted and the caller must neutralise.
    fn note_misses(&self, count: u32, reason: std::string::String) -> bool {
        let n = self.misses.fetch_add(count, Ordering::SeqCst) + count;
        log::warn!("swtcon: missed frames {n} (+{count}): {reason}");
        if n > self.options.allowed_misses {
            let mut r = self.abort_reason.lock().unwrap();
            if r.is_none() {
                *r = Some(reason);
            }
            self.deadline_missed.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    }
}

/// Modular slot index for a phase counter.
fn norm_phase(phase: i32) -> u32 { (phase & 0xf) as u32 }

/// Put the calling thread on SCHED_FIFO at `prio`. Linux only; elsewhere
/// (and on failure) it is logged and ignored.
fn set_thread_fifo(prio: i32, what: &str) {
    #[cfg(target_os = "linux")]
    {
        let param = libc::sched_param { sched_priority: prio };
        // SAFETY: plain libc call on the calling thread (pid 0).
        let rc = unsafe { libc::sched_setscheduler(0, libc::SCHED_FIFO, &param) };
        if rc != 0 {
            log::warn!("swtcon: SCHED_FIFO {prio} for the {what} thread refused: {}",
                std::io::Error::last_os_error());
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (prio, what);
    }
}

// ---------------------------------------------------------------------
// Generator thread
// ---------------------------------------------------------------------

/// Spawn the generator thread.
pub fn spawn_generator(
    state: Arc<SharedState>,
    fb: Arc<dyn FbStorage>,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("swtcon-generator".into())
        .spawn(move || {
            if let Some(rt) = state.options.rt { set_thread_fifo(rt.generator, "generator"); }
            generator_main(state, fb)
        })
        .expect("spawn generator")
}

fn generator_main(state: Arc<SharedState>, fb: Arc<dyn FbStorage>) {
    loop {
        // Wait for a msg or shutdown. The wait holds `gen_lock`, the same
        // mutex that `notify_generator` (called by `submit` and by vsync's
        // back-pressure relief) takes before broadcasting. This pairing is
        // what makes the wakeup race-free: any enqueue-then-notify that
        // happens before our wait sees the predicate already true; any that
        // happens after sees us blocked and wakes us via broadcast.
        {
            let mut g = state.gen_lock.lock().unwrap();
            while state.msg_queue.lock().unwrap().is_empty()
                && !state.generator_shutdown.load(Ordering::SeqCst)
            {
                g = state.gen_cond.wait(g).unwrap();
            }
        }

        if state.generator_shutdown.load(Ordering::SeqCst) {
            return;
        }

        // Drain queue. Pop one msg at a time so producers don't block on
        // the queue mutex while we run encoder work.
        loop {
            let msg = {
                let mut q = state.msg_queue.lock().unwrap();
                match q.pop_front() {
                    Some(m) => {
                        state.generator_busy.store(true, Ordering::SeqCst);
                        m
                    }
                    None => break,
                }
            };

            let done = process_message(&state, fb.as_ref(), &msg);
            state.generator_busy.store(false, Ordering::SeqCst);
            if !done {
                // Interrupted by shutdown mid-msg: bail out; outer loop
                // will see shutdown flag and exit.
                return;
            }

            // Commit msg's tgt pixels to change_tracking_buffer for the
            // next msg's encoder. Skip for phase-limited "preview"
            // updates: they only partially drove the pixels, so the
            // pre-preview state is what subsequent waveforms should
            // treat as src.
            if msg.phase_limit.is_none() {
                commit_change_tracking(&state, &msg);
            }
            state.messages_done.fetch_add(1, Ordering::SeqCst);
        }
    }
}

/// Raw slot pointers for one pass, handed to the workers.
#[derive(Clone, Copy)]
struct SlotPtrs {
    ptrs: [*mut u8; GROUP as usize],
    n: usize,
}
unsafe impl Send for SlotPtrs {}

/// Process one msg: encode every phase, in passes of up to eight, with
/// back-pressure between passes. Returns `false` if interrupted by
/// shutdown mid-msg.
fn process_message(state: &SharedState, fb: &dyn FbStorage, msg: &UpdateMsg) -> bool {
    let mut total_phases = msg.waveform.phase_count as i32;
    if let Some(limit) = msg.phase_limit {
        total_phases = total_phases.min(limit as i32);
    }
    if total_phases <= 0 {
        let published = state.last_pan_phase.load(Ordering::SeqCst);
        state.message_end.store(published, Ordering::SeqCst);
        return true;
    }

    let mut phase = 0;
    while phase < total_phases {
        let lane0 = phase & 7;
        let n_full = (GROUP - lane0).min(total_phases - phase);
        let (n, avail_before) = match wait_for_ring_room(state, n_full) {
            Some(v) => v,
            None => return false,
        };
        let published = state.last_pan_phase.load(Ordering::SeqCst);
        let first = published + 1;

        // SAFETY: the reserved slots first..=first+n-1 are at most
        // RING_CAPACITY ahead of current_pan_phase (wait_for_ring_room),
        // so none of them is the slot the LCDIF is scanning and vsync has
        // already cleared all of them.
        let mut slots = SlotPtrs { ptrs: [core::ptr::null_mut(); GROUP as usize], n: n as usize };
        for k in 0..n {
            slots.ptrs[k as usize] = unsafe { fb.slot_ptr(norm_phase(first + k)).as_ptr() };
        }

        let t0 = Instant::now();
        let at_us = state.since_epoch_us(t0);
        encode_group(state, msg, (phase >> 3) as usize, lane0 as u32, slots);

        // Mark the rect's columns dirty in every slot of the pass, so
        // vsync clears them after the scan.
        for k in 0..n {
            let slot_idx = norm_phase(first + k) as usize;
            // SAFETY: the slot is ours until it is published below.
            let dirty_row = unsafe {
                state.dirty_columns.slice_mut(slot_idx * SCREEN_WIDTH, SCREEN_WIDTH)
            };
            dirty_row[msg.rect.col_min as usize ..= msg.rect.col_max as usize].fill(1);
        }
        let us = t0.elapsed().as_micros().min(u32::MAX as u128) as u32;

        let last = first + n - 1;
        let last_group = phase + n == total_phases;
        if last_group {
            // Order: the boundary marker first, then the slots. A vsync
            // that sees message_end == last before last_pan_phase has
            // moved still sees last_pan_phase != message_end, i.e. a
            // message in progress, which it is.
            state.generator_busy.store(false, Ordering::SeqCst);
            state.message_end.store(last, Ordering::SeqCst);
        }
        state.last_pan_phase.store(last, Ordering::SeqCst);
        state.notify_vsync();

        let avail_after = last - state.current_pan_phase.load(Ordering::SeqCst) + 1;
        state.pass_log.lock().unwrap().push(PassRecord {
            at_us, phases: n as u32, us, avail_before, avail_after,
        });
        phase += n;
    }

    true
}

/// Block until the ring has room for `n_full` more slots, or shutdown.
/// Returns `(n, avail)`: how many slots may be reserved now and how many
/// published slots vsync still has to pan. When vsync is waiting for the
/// prefetch and the ring cannot take the whole group, a partial group is
/// allowed so the two threads never wait on each other.
fn wait_for_ring_room(state: &SharedState, n_full: i32) -> Option<(i32, i32)> {
    let mut g = state.gen_lock.lock().unwrap();
    loop {
        if state.generator_shutdown.load(Ordering::SeqCst)
            || state.deadline_missed.load(Ordering::SeqCst)
        {
            return None;
        }
        let avail = state.available();
        let room = RING_CAPACITY - avail;
        if room >= n_full {
            return Some((n_full, avail));
        }
        // A partial pass only while vsync is parked: the prefetch head
        // start of a message, so that vsync can begin. Once vsync drains,
        // a pass walks the whole rectangle whatever it publishes (on the
        // device about 27 ms plus 2.5 ms per phase at 1.2 GHz), so a pass
        // shorter than the group loses ground against the tick; the
        // generator waits for the group's worth of room instead. That
        // wait is bounded: vsync frees a slot every tick and parks only
        // at a message boundary, where the generator is not waiting.
        if room >= 1 && avail < state.options.prefetch
            && state.vsync_parked.load(Ordering::SeqCst)
        {
            return Some((room, avail));
        }
        g = state.gen_cond.wait(g).unwrap();
    }
}

/// Transpose one strip: eight waveform-table words (one per pixel row of
/// the strip, `words[r]` for row `r`) into eight cell values (one per
/// phase lane, `out[b]` for lane `b`), where `out[b]` bits
/// `[2 * (7 - r) ..= 2 * (7 - r) + 1]` are `(words[r] >> (2 * b)) & 3`.
/// This is an 8x8 transpose of 2-bit elements done as three masked swaps
/// on two u64s, the rows loaded in reverse so the lane order comes out as
/// the panel reads it (row 0 of the strip in bits 14..15).
#[inline(always)]
pub fn transpose_strip(words: &[u16; 8]) -> [u16; 8] {
    let mut a: u64 = words[7] as u64 | (words[6] as u64) << 16 | (words[5] as u64) << 32 | (words[4] as u64) << 48;
    let mut b: u64 = words[3] as u64 | (words[2] as u64) << 16 | (words[1] as u64) << 32 | (words[0] as u64) << 48;
    // 4x4 blocks of elements (bytes) between the two words.
    let t = ((a >> 8) ^ b) & 0x00ff_00ff_00ff_00ff;
    a ^= t << 8;
    b ^= t;
    // 2x2 blocks (nibbles, two lanes apart) within each word.
    let t = ((a >> 28) ^ a) & 0x0000_0000_f0f0_f0f0;
    a ^= t ^ (t << 28);
    let t = ((b >> 28) ^ b) & 0x0000_0000_f0f0_f0f0;
    b ^= t ^ (t << 28);
    // single elements (one lane apart).
    let t = ((a >> 14) ^ a) & 0x0000_cccc_0000_cccc;
    a ^= t ^ (t << 14);
    let t = ((b >> 14) ^ b) & 0x0000_cccc_0000_cccc;
    b ^= t ^ (t << 14);
    [
        a as u16, (a >> 16) as u16, (a >> 32) as u16, (a >> 48) as u16,
        b as u16, (b >> 16) as u16, (b >> 32) as u16, (b >> 48) as u16,
    ]
}

/// Encode phases `phase_byte * 8 + lane0 ..` (`slots.n` of them) of one
/// msg into `slots.n` pan-buffer slots, one pass over the rect, the
/// columns split across the configured threads.
fn encode_group(state: &SharedState, msg: &UpdateMsg, phase_byte: usize, lane0: u32, slots: SlotPtrs) {
    let phase_table = msg.waveform.phase_byte_slice(phase_byte);
    debug_assert_eq!(phase_table.len(), 256);
    let table: &[u16; 256] = phase_table.try_into().unwrap();

    let col_top = msg.rect.col_min as usize;
    let col_bot = msg.rect.col_max as usize;
    let threads = state.options.generator_threads.max(1);
    let cols = col_bot - col_top + 1;
    if threads == 1 || cols < 2 * threads {
        encode_columns(state, msg, table, lane0, slots, col_top, col_bot + 1);
        return;
    }
    let per = cols / threads;
    thread::scope(|s| {
        for i in 1..threads {
            let lo = col_top + i * per;
            let hi = if i == threads - 1 { col_bot + 1 } else { lo + per };
            let rt = state.options.rt;
            let builder = thread::Builder::new().name(std::format!("swtcon-gen-worker-{i}"));
            builder.spawn_scoped(s, move || {
                if let Some(rt) = rt { set_thread_fifo(rt.generator, "generator worker"); }
                encode_columns(state, msg, table, lane0, slots, lo, hi);
            }).expect("spawn generator worker");
        }
        encode_columns(state, msg, table, lane0, slots, col_top, col_top + per);
    });
}

/// The pass over columns `col_lo..col_hi` for one worker.
fn encode_columns(
    state: &SharedState,
    msg: &UpdateMsg,
    table: &[u16; 256],
    lane0: u32,
    slots: SlotPtrs,
    col_lo: usize,
    col_hi: usize,
) {
    let n = slots.n;
    let row_l   = msg.rect.row_min as usize;
    let row_r   = msg.rect.row_max as usize;
    let strips  = (row_r - row_l + 1) / 8;
    let width = msg.width as usize;
    let row_base = state.options.row_base;
    let cells = PAN_LINE_SIZE / 4;
    let lane0 = lane0 as usize;

    // SAFETY: change_tracking is owned by the generator alone during a
    // pass (the commit happens after the message), and the workers only
    // read it.
    let change_buf = unsafe {
        state.change_tracking.slice(0, SCREEN_WIDTH * SCREEN_HEIGHT)
    };

    // One staged line per slot of the pass, the zero template with the
    // rect's cells overwritten; the template's low halves are zero, so
    // cells outside the rect stay neutral without being touched.
    let mut staging: Vec<Vec<u32>> = (0..n).map(|_| {
        let mut line = vec![0u32; cells];
        for (i, c) in line.iter_mut().enumerate() {
            *c = u32::from_le_bytes(state.zero_content_line[4 * i .. 4 * i + 4].try_into().unwrap());
        }
        line
    }).collect();

    for col in col_lo..col_hi {
        let col_offset = col - msg.rect.col_min as usize;
        let tgt_col = &msg.buffer[col_offset * width .. (col_offset + 1) * width];
        let change_col_off = (SCREEN_WIDTH - 1 - col) * SCREEN_HEIGHT;
        let src_col = &change_buf[change_col_off + row_l .. change_col_off + row_r + 1];

        for s in 0..strips {
            let src8: &[u8; 8] = (&src_col[s * 8 .. s * 8 + 8]).try_into().unwrap();
            let tgt8: &[u8; 8] = (&tgt_col[s * 8 .. s * 8 + 8]).try_into().unwrap();
            let mut words = [0u16; 8];
            for r in 0..8 {
                // change tracking holds `v | (v << 4)`, so the high nibble
                // is the source gray already in place.
                words[r] = table[((src8[r] & 0xf0) | (tgt8[r] & 0x0f)) as usize];
            }
            let out = transpose_strip(&words);
            let cell = 26 + ((row_l >> 3) + s);
            for k in 0..n {
                let line = &mut staging[k];
                line[cell] = (line[cell] & 0xffff_0000) | out[lane0 + k] as u32;
            }
        }

        let line_off = (row_base + col) * PAN_LINE_SIZE;
        for k in 0..n {
            // SAFETY: the slot is reserved for this pass and the line is
            // inside it (rows row_base + col <= 4 + 1403 < 1408); the
            // staging line is PAN_LINE_SIZE bytes.
            unsafe {
                core::ptr::copy_nonoverlapping(
                    staging[k].as_ptr() as *const u8,
                    slots.ptrs[k].add(line_off),
                    PAN_LINE_SIZE);
            }
        }
    }
}

/// After a msg's phases are all emitted, commit the tgt pixels to
/// `change_tracking_buffer` so the next msg's encoder sees them as src.
fn commit_change_tracking(state: &SharedState, msg: &UpdateMsg) {
    let col_top = msg.rect.col_min as usize;
    let col_bot = msg.rect.col_max as usize;
    let row_l   = msg.rect.row_min as usize;
    let row_r   = msg.rect.row_max as usize;
    let width = msg.width as usize;

    // SAFETY: change_tracking is generator-owned; no concurrent readers.
    let change_buf = unsafe {
        state.change_tracking.slice_mut(0, SCREEN_WIDTH * SCREEN_HEIGHT)
    };

    for col in col_top..=col_bot {
        let col_offset = col - col_top;
        let row_pixels = &msg.buffer[col_offset * width .. (col_offset + 1) * width];
        let change_col_off = (SCREEN_WIDTH - 1 - col) * SCREEN_HEIGHT;
        let change_col = &mut change_buf[change_col_off .. change_col_off + SCREEN_HEIGHT];

        for row in row_l..=row_r {
            let tgt = row_pixels[row - row_l] & 0xF;
            change_col[row] = tgt | (tgt << 4);
        }
    }
}

// ---------------------------------------------------------------------
// Vsync thread
// ---------------------------------------------------------------------

/// Spawn the vsync thread.
pub fn spawn_vsync(
    state: Arc<SharedState>,
    fb: Arc<dyn FbStorage>,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("swtcon-vsync".into())
        .spawn(move || {
            if let Some(rt) = state.options.rt { set_thread_fifo(rt.vsync, "vsync"); }
            vsync_main(state, fb)
        })
        .expect("spawn vsync")
}

/// Pan timing bookkeeping for the vsync thread.
struct PanClock {
    /// When the previous pan that acknowledged a frame boundary returned,
    /// within the current message: a data pan, or the structural pan to
    /// slot 16 that opens the message. `None` before that, so the unblank
    /// and the idle time between messages are never measured as a period.
    last_return: Option<Instant>,
}

/// What one pan told the vsync thread.
struct PanOutcome {
    /// True when the pan waited for a frame boundary: the frame-done
    /// status is clear again. False when it returned at once on a status
    /// that was already set, or failed.
    acked_boundary: bool,
    /// Neutral frames (and a lost phase) to charge, with the reason.
    miss: Option<(u32, std::string::String)>,
}

/// Whether a pan that returned in `duration_us` came back on a stale
/// frame-done status. On this kernel FBIOPAN_DISPLAY enables the
/// frame-done interrupt and waits for it, the interrupt handler is the
/// only thing that clears the status, and the LCDIF sets the status at
/// every frame boundary whether or not the interrupt is enabled. So a pan
/// issued after a boundary that no pan waited for returns at once, and
/// the driver's prevent-frying-pan re-points the next-buffer register at
/// slot 16 before the next boundary: the slot is never scanned. A real
/// pan blocks until the boundary, at least [`STALL_MARGIN_US`] by design,
/// unless it was issued inside the last STALL_MARGIN_US before the
/// boundary; with a boundary reference (`referenced`: `interval_us` is
/// measured from the previous acknowledged boundary) the clock can tell
/// that case apart and does not call it stale.
pub fn is_stale_return(duration_us: u32, interval_us: u32, referenced: bool, tick_us: u32) -> bool {
    let margin = STALL_MARGIN_US as u32;
    if duration_us >= margin {
        return false;
    }
    if referenced {
        let phase = interval_us % tick_us;
        if phase > tick_us.saturating_sub(margin) {
            return false;
        }
    }
    true
}

impl PanClock {
    /// Issue one pan and log it. `structural` pans (the pans to slot 16
    /// that open a message and the park after it) are logged with
    /// interval and period 0 and never charged. A data pan is charged
    /// when it failed, when its period says the LCDIF scanned neutral
    /// frames since the previous boundary, or when it returned on a stale
    /// status: one phase lost, plus the neutral frames since the previous
    /// boundary (the LCDIF has shown slot 16 since the first boundary the
    /// stale status stands for).
    fn pan(&mut self, state: &SharedState, fb: &dyn FbStorage, slot: u32, structural: bool) -> PanOutcome {
        let issued = Instant::now();
        let interval_us = match self.last_return {
            Some(t) => issued.duration_since(t).as_micros().min(u32::MAX as u128) as u32,
            None => 0,
        };
        let result = fb.pan(slot);
        let returned = Instant::now();
        let duration_us = returned.duration_since(issued).as_micros().min(u32::MAX as u128) as u32;
        let tick = state.options.tick_us;
        let stale = result.is_ok()
            && is_stale_return(duration_us, interval_us, self.last_return.is_some(), tick);
        let period_us = match self.last_return {
            Some(t) if !structural => returned.duration_since(t).as_micros().min(u32::MAX as u128) as u32,
            _ => 0,
        };
        let neutral_frames = if period_us == 0 {
            0
        } else if stale {
            period_us / tick
        } else if period_us >= tick + tick / 2 {
            ((period_us + tick / 2) / tick).saturating_sub(1)
        } else {
            0
        };
        // The boundary reference for the next pan: a real return is a
        // boundary; a stale return is not, so the reference moves to the
        // last boundary before it; a stale structural pan with no
        // reference leaves it alone.
        if result.is_ok() {
            if !stale {
                self.last_return = Some(returned);
            } else if let Some(t) = self.last_return {
                let whole = (interval_us / tick) as u64 * tick as u64;
                self.last_return = Some(t + Duration::from_micros(whole));
            }
        }
        state.pan_log.lock().unwrap().push(PanRecord {
            at_us: state.since_epoch_us(issued),
            interval_us: if structural { 0 } else { interval_us },
            duration_us, period_us, neutral_frames, slot,
            stale: stale && !structural,
        });
        let miss = match &result {
            Err(e) => Some((1, std::format!("pan to slot {slot} failed: {e}"))),
            Ok(()) if structural => None,
            Ok(()) if stale => Some((neutral_frames + 1, std::format!(
                "pan to slot {slot} returned in {duration_us} us: the frame-done status was already set when it was issued (a boundary passed with no pan waiting), so the slot was never scanned: 1 phase lost, {neutral_frames} neutral frame(s) went in"))),
            Ok(()) if neutral_frames > 0 => Some((neutral_frames, std::format!(
                "pan to slot {slot} came {period_us} us after the previous flip (tick {tick} us): {neutral_frames} neutral frame(s) went into the waveform"))),
            Ok(()) => None,
        };
        PanOutcome { acked_boundary: result.is_ok() && !stale, miss }
    }
}

/// Park on slot 16, blank, stop the generator. The run is over.
fn neutralise(state: &SharedState, fb: &dyn FbStorage) {
    if !state.is_blanked.load(Ordering::SeqCst) {
        let _ = fb.pan(IDLE_SLOT);
        match fb.blank() {
            Ok(()) => state.is_blanked.store(true, Ordering::SeqCst),
            Err(e) => log::error!("swtcon: blank after a missed frame failed: {e}"),
        }
    }
    state.generator_shutdown.store(true, Ordering::SeqCst);
    state.vsync_shutdown.store(true, Ordering::SeqCst);
    state.notify_generator();
}

fn vsync_main(state: Arc<SharedState>, fb: Arc<dyn FbStorage>) {
    let mut clock = PanClock { last_return: None };
    let prefetch = state.options.prefetch;
    let tick = Duration::from_micros(state.options.tick_us as u64);
    let mut pending_clear: Option<i32> = None;
    // When vsync last had nothing to drive: the idle blank counts from
    // here, and a blank that the driver refuses turns it off rather than
    // being tried again every millisecond.
    let mut parked_at = Instant::now();
    let mut idle_blank_failed = false;
    loop {
        // Wait for a message to start: the prefetch head start or a whole
        // message published; or shutdown, or a clear request; or the idle
        // blank falling due.
        let mut blank_due = false;
        {
            let mut g = state.vsync_lock.lock().unwrap();
            loop {
                if state.vsync_shutdown.load(Ordering::SeqCst)
                    || state.vsync_clear_request.load(Ordering::SeqCst)
                    || state.deadline_missed.load(Ordering::SeqCst)
                {
                    break;
                }
                let avail = state.available();
                let published = state.last_pan_phase.load(Ordering::SeqCst);
                let complete = published == state.message_end.load(Ordering::SeqCst);
                if avail >= 1 && (avail >= prefetch || complete) {
                    break;
                }
                let idle_ms = state.idle_blank_ms.load(Ordering::SeqCst);
                let blank_at = (idle_ms > 0 && !idle_blank_failed
                    && !state.is_blanked.load(Ordering::SeqCst))
                    .then(|| parked_at + Duration::from_millis(idle_ms as u64));
                match blank_at {
                    Some(at) => {
                        let now = Instant::now();
                        if now >= at {
                            blank_due = true;
                            break;
                        }
                        let (g2, _) = state.vsync_cond.wait_timeout(g, at - now).unwrap();
                        g = g2;
                    }
                    None => { g = state.vsync_cond.wait(g).unwrap(); }
                }
            }
        }

        // Idle: rails off. The panel keeps its picture (this is e-paper);
        // the next message unblanks below. Done outside the wait lock so
        // the 65 ms the blank takes never delays a producer's notify.
        if blank_due {
            match fb.blank() {
                Ok(()) => {
                    state.is_blanked.store(true, Ordering::SeqCst);
                    let n = state.idle_blanks.fetch_add(1, Ordering::SeqCst) + 1;
                    log::info!("swtcon: idle for {} ms with nothing to drive: panel blanked, rails off (blank {n} of this run)",
                        state.idle_blank_ms.load(Ordering::SeqCst));
                }
                Err(e) => {
                    idle_blank_failed = true;
                    log::error!("swtcon: the idle blank failed ({e}); the rails stay up until the next park or shutdown");
                }
            }
            continue;
        }

        // Shutdown takes priority over clear.
        if state.vsync_shutdown.load(Ordering::SeqCst) {
            return;
        }
        if state.deadline_missed.load(Ordering::SeqCst) {
            neutralise(&state, fb.as_ref());
            return;
        }
        // INIT clear path: handled synchronously by `Swtcon::open` before
        // the runtime spawns; the request flag is only consumed here for
        // forward compatibility with future re-init flows.
        if state.vsync_clear_request.swap(false, Ordering::SeqCst) {
            continue;
        }

        // Rails up on the neutral slot. The driver rejects FBIOPAN_DISPLAY
        // while blanked, and the first data frame then waits one neutral
        // frame, which is harmless before a waveform starts.
        if state.is_blanked.load(Ordering::SeqCst) {
            // THE WHOLE WAKE IS RETRIED BEFORE IT IS CHARGED (InkHub
            // proof patch), AND SAY WHAT IT IS NOT. `Framebuffer::unblank`
            // already issues FBIOBLANK(0) five times inside itself
            // (fb.rs, the loop over 0..5) and only answers Err when all
            // five fail, so a wake here was never one transient ioctl
            // away from a miss and this loop did not fix that. What had
            // no retry at all was the PAIR: unblank sets the pan with
            // FBIOPUT_VSCREENINFO first, and a refusal of that, or five
            // refusals of the blank, charged a miss against a budget of
            // zero and parked the panel with a reader asleep in front of
            // it. So the pair is retried UNBLANK_ATTEMPTS times.
            //
            // `attempts` below therefore counts WHOLE unblank calls, and
            // each one is up to five FBIOBLANK(0) ioctls inside the
            // crate: the line says attempts, not ioctls.
            //
            // Every attempt and what the wake cost are said out loud:
            // the blank is cheap to measure and the wake is the number
            // that decides whether the idle blank can be armed at all.
            let woke_at = Instant::now();
            let mut attempts = 0u32;
            let mut refusal = None;
            while attempts < UNBLANK_ATTEMPTS {
                attempts += 1;
                match fb.unblank(IDLE_SLOT) {
                    Ok(()) => { refusal = None; break; }
                    Err(e) => {
                        log::warn!("swtcon: the unblank was refused ({e}); attempt {attempts} of {UNBLANK_ATTEMPTS}");
                        refusal = Some(e);
                    }
                }
            }
            let cost_ms = woke_at.elapsed().as_millis().min(u32::MAX as u128) as u32;
            state.last_wake_ms.store(cost_ms, Ordering::SeqCst);
            state.last_wake_attempts.store(attempts, Ordering::SeqCst);
            match refusal {
                None => {
                    state.is_blanked.store(false, Ordering::SeqCst);
                    log::info!("swtcon: woke from the blank in {cost_ms} ms, {attempts} unblank attempt(s), rails up");
                }
                Some(e) => {
                    log::error!("swtcon: the panel would not wake in {cost_ms} ms after {attempts} attempt(s): {e}");
                    if state.note_misses(1, std::format!("unblank failed after {attempts} attempts: {e}")) {
                        neutralise(&state, fb.as_ref());
                        return;
                    }
                    continue;
                }
            }
            // The rails are up and nothing is driven: the one moment the
            // panel temperature can be read, and the caller's rails check
            // can run. Before the structural pans, so the time it takes
            // is not inside any frame's budget.
            if let Some(hook) = state.unblank_hook() {
                if let Err(reason) = hook() {
                    if state.note_misses(1, std::format!("the unblank hook refused: {reason}")) {
                        neutralise(&state, fb.as_ref());
                        return;
                    }
                }
            }
        }
        clock.last_return = None;
        state.vsync_parked.store(false, Ordering::SeqCst);

        // Acknowledge the frame-done status before the first data pan.
        // The driver never clears a pending CUR_FRAME_DONE status on its
        // own, and one is pending whenever a boundary passed with no pan
        // waiting: after the unblank (the power-good wait is several
        // boundaries) and after every idle wait between messages. A data
        // pan issued on that status returns at once and its slot is never
        // scanned (`is_stale_return`). So: structural pans to slot 16
        // until one has actually waited for a boundary, at most two (the
        // first clears the stale status, the second waits), the way
        // libqsgepaper and the 2026 C++ pan the init slot twice at every
        // worker tick. A pan error here is left to the data pans to
        // report.
        let mut acked = false;
        for _ in 0..2 {
            let o = clock.pan(&state, fb.as_ref(), IDLE_SLOT, true);
            if o.acked_boundary {
                acked = true;
                break;
            }
        }
        if !acked {
            log::warn!("swtcon: no structural pan waited for a frame boundary before the message");
        }

        // Drain: pan every published slot; wait on the generator when it
        // is inside a message; stop at a message boundary.
        loop {
            if state.vsync_shutdown.load(Ordering::SeqCst)
                || state.deadline_missed.load(Ordering::SeqCst)
            {
                break;
            }
            let cur = state.current_pan_phase.load(Ordering::SeqCst);
            let published = state.last_pan_phase.load(Ordering::SeqCst);
            if cur <= published {
                let miss = clock.pan(&state, fb.as_ref(), norm_phase(cur), false).miss;
                // The slot panned before this one has finished scanning:
                // clear it BEFORE the counter moves, so the generator
                // cannot reserve it while the clear is still running.
                if let Some(p) = pending_clear.take() {
                    clear_dirty_buffer(&state, fb.as_ref(), p);
                }
                pending_clear = Some(cur);
                state.current_pan_phase.store(cur + 1, Ordering::SeqCst);
                state.notify_generator();
                if let Some((n, reason)) = miss {
                    if state.note_misses(n, reason) {
                        neutralise(&state, fb.as_ref());
                        return;
                    }
                }
                continue;
            }

            // Caught up. At a message boundary that is the end.
            if published == state.message_end.load(Ordering::SeqCst) {
                break;
            }

            // Inside a message: the generator is late. Wait for its next
            // slots until the point where the neutral frames that would
            // have gone in exceed the budget.
            let budget = state.options.allowed_misses.saturating_sub(state.misses.load(Ordering::SeqCst));
            // The deadline is the frame-done at which the budget would be
            // exceeded; an unbounded budget waits for the generator.
            let deadline = tick.checked_mul(budget.saturating_add(1))
                .and_then(|w| w.checked_sub(Duration::from_micros(STALL_MARGIN_US)))
                .and_then(|w| clock.last_return.unwrap_or_else(Instant::now).checked_add(w));
            let mut timed_out = false;
            {
                let mut g = state.vsync_lock.lock().unwrap();
                loop {
                    if state.vsync_shutdown.load(Ordering::SeqCst)
                        || state.deadline_missed.load(Ordering::SeqCst)
                    {
                        break;
                    }
                    let published = state.last_pan_phase.load(Ordering::SeqCst);
                    if published >= cur || published == state.message_end.load(Ordering::SeqCst) {
                        break;
                    }
                    match deadline {
                        Some(d) => {
                            let now = Instant::now();
                            if now >= d {
                                timed_out = true;
                                break;
                            }
                            let (g2, _) = state.vsync_cond.wait_timeout(g, d - now).unwrap();
                            g = g2;
                        }
                        None => { g = state.vsync_cond.wait(g).unwrap(); }
                    }
                }
            }
            if timed_out {
                let reason = std::format!(
                    "generator stalled at phase counter {cur}: {} neutral frame(s) went into the waveform (budget {})",
                    budget + 1, state.options.allowed_misses);
                let _ = state.note_misses(budget.saturating_add(1), reason);
                neutralise(&state, fb.as_ref());
                return;
            }
        }

        if state.vsync_shutdown.load(Ordering::SeqCst) {
            return;
        }
        if state.deadline_missed.load(Ordering::SeqCst) {
            neutralise(&state, fb.as_ref());
            return;
        }

        // Message complete: park on the neutral slot (the driver is
        // already pointing there; the pan waits one frame so the last
        // data slot has finished scanning), then clear it.
        if !state.is_blanked.load(Ordering::SeqCst) {
            let _ = clock.pan(&state, fb.as_ref(), IDLE_SLOT, true);
        }
        if let Some(p) = pending_clear.take() {
            clear_dirty_buffer(&state, fb.as_ref(), p);
            state.notify_generator();
        }
        clock.last_return = None;
        parked_at = Instant::now();
        state.vsync_parked.store(true, Ordering::SeqCst);
    }
}

/// Clear dirty columns for one slot: copy the preamble-formatted
/// content template into per-line content where the generator marked
/// them dirty during encoding. The template preserves the panel
/// control flags in the high 16 bits of each cell.
fn clear_dirty_buffer(state: &SharedState, fb: &dyn FbStorage, pan: i32) {
    let phase = norm_phase(pan);
    let row_base = state.options.row_base;

    // SAFETY: this slot has finished scanning and the generator cannot
    // reserve it until current_pan_phase advances past it, which happens
    // after this function returns.
    let slot_base = unsafe { fb.slot_ptr(phase) };

    // SAFETY: as above for the dirty row of this slot.
    let dirty_row = unsafe {
        state.dirty_columns.slice_mut(phase as usize * SCREEN_WIDTH, SCREEN_WIDTH)
    };

    let line_size = PAN_LINE_SIZE;
    debug_assert_eq!(state.zero_content_line.len(), line_size);

    for col in 0..SCREEN_WIDTH {
        if dirty_row[col] != 0 {
            unsafe {
                let dst = slot_base.as_ptr().add((row_base + col) * line_size);
                core::ptr::copy_nonoverlapping(
                    state.zero_content_line.as_ptr(), dst, line_size);
            }
        }
    }

    dirty_row.fill(0);
}

// ---------------------------------------------------------------------
// Public runtime handle
// ---------------------------------------------------------------------

/// Owns the generator + vsync thread handles. On drop, requests shutdown,
/// joins, and blanks the panel (InkHub proof patch).
pub struct Runtime {
    pub state: Arc<SharedState>,
    fb: Arc<dyn FbStorage>,
    generator: Option<JoinHandle<()>>,
    vsync: Option<JoinHandle<()>>,
}

impl Runtime {
    pub fn new(fb: Arc<dyn FbStorage>) -> Self {
        Self::with_options(fb, RuntimeOptions::default())
    }

    pub fn with_options(fb: Arc<dyn FbStorage>, options: RuntimeOptions) -> Self {
        let state = SharedState::with_options(options);
        let generator = Some(spawn_generator(state.clone(), fb.clone()));
        let vsync = Some(spawn_vsync(state.clone(), fb.clone()));
        Self { state, fb, generator, vsync }
    }

    pub fn submit(&self, msg: UpdateMsg) { self.state.submit(msg); }

    /// Wait for all queued msgs to be drained (encoded, committed and
    /// panned) and for vsync to be parked on the neutral slot again.
    /// Polls; not async. Returns false on timeout or once the deadline
    /// detector has aborted the run (check `state.deadline_missed`).
    pub fn flush(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if self.state.deadline_missed.load(Ordering::SeqCst) {
                // The detector sets the flag before it parks and blanks;
                // report only once the panel is neutral (or two seconds
                // have passed, which means the blank itself failed).
                let give_up = Instant::now() + Duration::from_secs(2);
                while !self.state.is_blanked.load(Ordering::SeqCst) && Instant::now() < give_up {
                    thread::sleep(Duration::from_millis(1));
                }
                return false;
            }
            if self.state.messages_done.load(Ordering::SeqCst)
                == self.state.messages_submitted.load(Ordering::SeqCst)
                && self.state.drained()
                && self.state.vsync_parked.load(Ordering::SeqCst)
            {
                return true;
            }
            if Instant::now() >= deadline { return false; }
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// Stop both threads and blank the panel. Idempotent; Drop calls it.
    pub fn shutdown(&mut self) {
        self.state.request_shutdown();
        self.join();
        self.park_and_blank("shutdown");
    }

    /// The framebuffer the runtime drives, for a caller that has to
    /// reach it while the threads are stopped (the init clear on a
    /// resume).
    pub fn storage(&self) -> Arc<dyn FbStorage> { self.fb.clone() }

    /// True while the threads are stopped and the panel is blanked: what
    /// [`quiesce`](Self::quiesce) leaves behind.
    pub fn is_quiesced(&self) -> bool {
        self.generator.is_none() && self.vsync.is_none()
    }

    /// The sleep path. Flush what is queued, stop both threads, clear
    /// every slot of the ring, park on the neutral slot and blank.
    ///
    /// InkHub, round 1 of the reMarkable 2 port. Unlike
    /// [`shutdown`](Self::shutdown) this keeps the state, so
    /// [`resume`](Self::resume) starts again with the same change
    /// tracking and the panel's picture still true. The slots are
    /// cleared because a slot left holding drive commands would be
    /// scanned if anything ever panned to it, and the neutral frame is
    /// what the whole sleep path is for.
    ///
    /// Returns false when the flush timed out or the run had already
    /// been aborted by the deadline detector; the panel is neutral
    /// either way, and a message still queued is dropped and named in
    /// the log.
    pub fn quiesce(&mut self, timeout: Duration) -> bool {
        let flushed = self.flush(timeout);
        self.state.request_shutdown();
        self.join();
        let dropped = {
            let mut q = self.state.msg_queue.lock().unwrap();
            let n = q.len();
            q.clear();
            n
        };
        if dropped > 0 {
            log::error!("swtcon: quiesce dropped {dropped} update(s) that had not been drawn");
        }
        self.state.messages_done.store(
            self.state.messages_submitted.load(Ordering::SeqCst), Ordering::SeqCst);
        for slot in 0..PAN_BUFFERS_COUNT as i32 {
            clear_dirty_buffer(&self.state, self.fb.as_ref(), slot);
        }
        self.state.rewind_ring();
        self.park_and_blank("quiesce");
        flushed
    }

    /// Start both threads again after a [`quiesce`](Self::quiesce). The
    /// panel stays blanked until the first update unblanks it.
    ///
    /// Refuses a runtime that is still running, and one whose last run
    /// ended on a missed deadline: that panel was neutralised for a
    /// reason, and the way back is a fresh open, not a resume.
    pub fn resume(&mut self) -> Result<(), std::string::String> {
        if !self.is_quiesced() {
            return Err("the runtime is still running".into());
        }
        if let Some(reason) = self.state.abort_reason() {
            return Err(std::format!("the last run ended on a missed deadline: {reason}"));
        }
        self.state.generator_shutdown.store(false, Ordering::SeqCst);
        self.state.vsync_shutdown.store(false, Ordering::SeqCst);
        self.state.rewind_ring();
        self.state.clear_pan_log();
        self.generator = Some(spawn_generator(self.state.clone(), self.fb.clone()));
        self.vsync = Some(spawn_vsync(self.state.clone(), self.fb.clone()));
        Ok(())
    }

    fn join(&mut self) {
        if let Some(h) = self.generator.take() { let _ = h.join(); }
        if let Some(h) = self.vsync.take() { let _ = h.join(); }
    }

    fn park_and_blank(&self, what: &str) {
        if !self.state.is_blanked.load(Ordering::SeqCst) {
            let _ = self.fb.pan(IDLE_SLOT);
            match self.fb.blank() {
                Ok(()) => self.state.is_blanked.store(true, Ordering::SeqCst),
                Err(e) => log::error!("swtcon: blank on {what} failed: {e}"),
            }
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.shutdown();
    }
}

// ---------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fb::FbError;
    use crate::mock::MemoryRing;
    use crate::strip_encoder::{build_phase_cmd_lut, encode_strip_scalar};
    use core::ptr::NonNull;
    use std::sync::atomic::AtomicUsize;

    /// The tests pace the ring at a tick four times the panel's, so a
    /// 10 ms scheduling hiccup on the host cannot look like a neutral
    /// frame (1.5 ticks); the generator delays below are scaled the same.
    const TEST_TICK_US: u32 = 4 * PANEL_TICK_US;
    const TICK: Duration = Duration::from_micros(TEST_TICK_US as u64);

    fn fake_phase_table(phase_count: u32) -> Arc<PhaseTable> {
        let phase_bytes = ((phase_count + 7) >> 3) as usize;
        let data = vec![0u16; phase_bytes * 256];
        Arc::new(PhaseTable { phase_count, data })
    }

    /// A table whose words carry every command, from a small LCG.
    fn noisy_phase_table(phase_count: u32, seed: u32) -> Arc<PhaseTable> {
        let phase_bytes = ((phase_count + 7) >> 3) as usize;
        let mut x = seed;
        let data = (0..phase_bytes * 256).map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 16) as u16
        }).collect();
        Arc::new(PhaseTable { phase_count, data })
    }

    /// 8x8 minimal-rect msg: small enough to encode in microseconds.
    fn tiny_msg(phase_count: u32) -> UpdateMsg {
        UpdateMsg {
            rect: PanelRect {
                row_min: 0, row_max: 7,
                col_min: 100, col_max: 100,
            },
            buffer: vec![0u8; 8],   // 1 col x 8 rows
            width:  8,
            waveform: fake_phase_table(phase_count),
            phase_limit: None,
        }
    }

    /// A ring whose pans take 2 ms (over STALL_MARGIN_US, as every real
    /// pan is) and whose unblank and blank are instant; the frame-done
    /// status is not modelled: these tests are about the ring, not the
    /// clock.
    fn quick_ring() -> Arc<MemoryRing> {
        MemoryRing::new(Duration::from_millis(2), Duration::ZERO, Duration::ZERO)
    }

    /// A ring paced at the test tick with the frame-done status modelled,
    /// as the device behaves; `unblank` is the unblank and blank time.
    fn modelled_ring(unblank: Duration) -> Arc<MemoryRing> {
        let fb = MemoryRing::new(TICK, unblank, unblank);
        fb.model_status_bit(true);
        fb
    }

    /// The idle blank is off in these options: every test below is
    /// about the ring or the clock, and a blank falling due in the
    /// middle of one would be a second thing under test. The idle blank
    /// has its own tests.
    fn options(prefetch: i32, allowed: u32) -> RuntimeOptions {
        RuntimeOptions {
            prefetch, allowed_misses: allowed, rt: None, tick_us: TEST_TICK_US,
            idle_blank_ms: 0, ..Default::default()
        }
    }

    /// Wait up to two seconds for a condition the vsync thread brings
    /// about, so a slow host does not decide the test.
    fn wait_until(what: &str, mut ready: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !ready() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn shutdown_idle_runtime_returns_promptly() {
        let fb: Arc<dyn FbStorage> = MemoryRing::new(Duration::ZERO, Duration::ZERO, Duration::ZERO);
        let rt = Runtime::new(fb);
        let start = Instant::now();
        drop(rt);
        assert!(start.elapsed() < Duration::from_secs(1),
            "drop took too long: {:?}", start.elapsed());
    }

    #[test]
    fn one_msg_drains() {
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(8, u32::MAX));
        let phases = 25;
        rt.submit(tiny_msg(phases));
        assert!(rt.flush(Duration::from_secs(5)),
            "msg didn't drain in 5s; pending={} cur={} last={}",
            rt.state.pending_count(),
            rt.state.current_pan_phase.load(Ordering::SeqCst),
            rt.state.last_pan_phase.load(Ordering::SeqCst));
        assert_eq!(rt.state.last_pan_phase.load(Ordering::SeqCst), phases as i32);
        assert_eq!(rt.state.current_pan_phase.load(Ordering::SeqCst), phases as i32 + 1);
        assert_eq!(fb.data_pans(), phases);
    }

    #[test]
    fn many_msgs_drain_in_order() {
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(8, u32::MAX));
        let phases_each = 8;
        let n_msgs = 50;
        for _ in 0..n_msgs {
            rt.submit(tiny_msg(phases_each));
        }
        assert!(rt.flush(Duration::from_secs(10)),
            "msgs didn't drain; pending={}", rt.state.pending_count());
        let total = phases_each as i32 * n_msgs as i32;
        assert_eq!(rt.state.last_pan_phase.load(Ordering::SeqCst), total);
        assert_eq!(fb.data_pans(), total as u32);
        assert_eq!(rt.state.misses.load(Ordering::SeqCst), 0,
            "neutral frames between messages are not misses");
    }

    #[test]
    fn back_pressure_holds_generator_within_the_ring() {
        // Pans that never return quickly: the generator fills the ring up
        // to RING_CAPACITY and blocks, and the run still shuts down.
        let fb = MemoryRing::new(Duration::from_millis(200), Duration::ZERO, Duration::ZERO);
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(8, u32::MAX));
        rt.submit(tiny_msg(100));
        thread::sleep(Duration::from_millis(150));
        let last = rt.state.last_pan_phase.load(Ordering::SeqCst);
        let cur  = rt.state.current_pan_phase.load(Ordering::SeqCst);
        assert!(last - cur + 1 <= RING_CAPACITY, "ring overrun: cur={cur} last={last}");
        assert!(last <= 100, "generator overran its msg: last={last}");
        let start = Instant::now();
        drop(rt);
        assert!(start.elapsed() < Duration::from_secs(2),
            "drop took too long: {:?}", start.elapsed());
    }

    #[test]
    fn stress_concurrent_producers() {
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(8, u32::MAX));
        let n_producers = 4;
        let per_producer = 25;
        let total_phases = AtomicUsize::new(0);
        thread::scope(|s| {
            for _ in 0..n_producers {
                s.spawn(|| {
                    for _ in 0..per_producer {
                        rt.submit(tiny_msg(8));
                        total_phases.fetch_add(8, Ordering::SeqCst);
                    }
                });
            }
        });
        assert!(rt.flush(Duration::from_secs(20)),
            "stress drain timed out; pending={}", rt.state.pending_count());
        let expected = (n_producers * per_producer * 8) as i32;
        assert_eq!(rt.state.last_pan_phase.load(Ordering::SeqCst), expected);
    }

    // ---- the encoder ----

    /// Naive definition of the transpose, straight from the lane layout.
    fn transpose_naive(words: &[u16; 8]) -> [u16; 8] {
        let mut out = [0u16; 8];
        for r in 0..8 {
            for b in 0..8 {
                out[b] |= ((words[r] >> (2 * b)) & 3) << ((7 - r) * 2);
            }
        }
        out
    }

    #[test]
    fn transpose_strip_matches_the_naive_definition() {
        let mut x: u32 = 12345;
        for _ in 0..20_000 {
            let mut words = [0u16; 8];
            for w in words.iter_mut() {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *w = (x >> 16) as u16;
            }
            assert_eq!(transpose_strip(&words), transpose_naive(&words), "{words:?}");
        }
        // Corner cases.
        assert_eq!(transpose_strip(&[0; 8]), [0; 8]);
        assert_eq!(transpose_strip(&[0xffff; 8]), [0xffff; 8]);
        let one = [1u16, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(transpose_strip(&one), [1 << 14, 0, 0, 0, 0, 0, 0, 0]);
    }

    /// The grouped encoder writes, for every phase of a message, exactly
    /// the cells the first revision's per-phase strip encoder would have,
    /// and every content line it touches is the zero template outside
    /// the rect's cells.
    #[test]
    fn grouped_encoder_matches_the_strip_encoder_phase_for_phase() {
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        // A partial rect, an odd number of phases, two threads.
        let phases = 19u32;
        let table = noisy_phase_table(phases, 7);
        let rect = PanelRect { row_min: 16, row_max: 16 + 8 * 40 - 1, col_min: 200, col_max: 300 };
        let width = (rect.row_max - rect.row_min + 1) as usize;
        let height = (rect.col_max - rect.col_min + 1) as usize;
        let mut x: u32 = 99;
        let buffer: Vec<u8> = (0..width * height).map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((x >> 20) & 0xf) as u8
        }).collect();
        // Pan slowly so all slots are inspectable: 14 slots must hold 19
        // phases, so pace the ring and inspect the slots as they pass.
        // Simpler: capture with a ring that records every panned slot's
        // bytes at pan time.
        let rt = Runtime::with_options(fbd, RuntimeOptions {
            prefetch: 8, allowed_misses: u32::MAX, generator_threads: 2, ..options(8, u32::MAX) });
        fb.record_pans(true);
        rt.submit(UpdateMsg { rect, buffer: buffer.clone(), width: width as u16, waveform: table.clone(), phase_limit: None });
        assert!(rt.flush(Duration::from_secs(10)));
        let snaps = fb.pan_snapshots();
        let data: Vec<&(u32, Vec<u8>)> = snaps.iter().filter(|(s, _)| *s != IDLE_SLOT).collect();
        assert_eq!(data.len(), phases as usize, "one data pan per phase");
        let src8 = [0xffu8; 8];
        let mut tmpl = vec![0u8; PAN_BUFFER_SIZE * PAN_LINE_SIZE];
        fill_pan_buffer(&mut tmpl, 0);
        let zero_line = &tmpl[3 * PAN_LINE_SIZE .. 4 * PAN_LINE_SIZE];
        for (phase, (slot, bytes)) in data.iter().enumerate() {
            assert_eq!(*slot, norm_phase(phase as i32 + 1), "slots in order");
            let table256: &[u16; 256] = table.phase_byte_slice(phase >> 3).try_into().unwrap();
            let lut = build_phase_cmd_lut(table256, (phase & 7) as u32);
            for col in 0..SCREEN_WIDTH {
                let line = &bytes[(4 + col) * PAN_LINE_SIZE .. (5 + col) * PAN_LINE_SIZE];
                for cell in 0..PAN_LINE_SIZE / 4 {
                    let got = u32::from_le_bytes(line[4 * cell .. 4 * cell + 4].try_into().unwrap());
                    let tmpl_cell = u32::from_le_bytes(zero_line[4 * cell .. 4 * cell + 4].try_into().unwrap());
                    let in_rect = col >= rect.col_min as usize && col <= rect.col_max as usize
                        && cell >= 26 + (rect.row_min as usize >> 3) && cell <= 26 + (rect.row_max as usize >> 3);
                    if !in_rect {
                        assert_eq!(got, tmpl_cell, "phase {phase} col {col} cell {cell} outside the rect");
                        continue;
                    }
                    let s = cell - 26 - (rect.row_min as usize >> 3);
                    let col_off = col - rect.col_min as usize;
                    let tgt8: &[u8; 8] = (&buffer[col_off * width + s * 8 .. col_off * width + s * 8 + 8]).try_into().unwrap();
                    let want = encode_strip_scalar(&src8, tgt8, &lut) as u32 | (tmpl_cell & 0xffff_0000);
                    assert_eq!(got, want, "phase {phase} col {col} cell {cell}");
                }
            }
        }
        // After the message every slot is back to the template.
        drop(rt);
        for slot in 0..PAN_BUFFERS_COUNT as u32 {
            let bytes = fb.slot_bytes(slot);
            for col in 0..SCREEN_WIDTH {
                assert_eq!(&bytes[(4 + col) * PAN_LINE_SIZE .. (5 + col) * PAN_LINE_SIZE], zero_line,
                    "slot {slot} col {col} not cleared");
            }
        }
    }

    #[test]
    fn a_second_message_reads_the_first_as_its_source() {
        // Two full-height single-column messages: the second must be
        // encoded against the first's target as source. Compare with the
        // strip encoder given the committed source.
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let table = noisy_phase_table(3, 5);
        let rect = PanelRect { row_min: 0, row_max: 7, col_min: 50, col_max: 50 };
        let rt = Runtime::with_options(fbd, options(8, u32::MAX));
        rt.submit(UpdateMsg { rect, buffer: vec![3u8; 8], width: 8, waveform: table.clone(), phase_limit: None });
        assert!(rt.flush(Duration::from_secs(5)));
        fb.record_pans(true);
        let tgt: Vec<u8> = (0..8u8).map(|r| r + 4).collect();
        rt.submit(UpdateMsg { rect, buffer: tgt.clone(), width: 8, waveform: table.clone(), phase_limit: None });
        assert!(rt.flush(Duration::from_secs(5)));
        let snaps = fb.pan_snapshots();
        let data: Vec<&(u32, Vec<u8>)> = snaps.iter().filter(|(s, _)| *s != IDLE_SLOT).collect();
        assert_eq!(data.len(), 3);
        let table256: &[u16; 256] = table.phase_byte_slice(0).try_into().unwrap();
        let src8 = [0x33u8; 8];
        let tgt8: &[u8; 8] = tgt.as_slice().try_into().unwrap();
        for (phase, (_, bytes)) in data.iter().enumerate() {
            let lut = build_phase_cmd_lut(table256, phase as u32);
            let off = (4 + 50) * PAN_LINE_SIZE + 26 * 4;
            let got = u16::from_le_bytes([bytes[off], bytes[off + 1]]);
            assert_eq!(got, encode_strip_scalar(&src8, tgt8, &lut), "phase {phase}");
        }
    }

    // ---- the detector, on a paced ring ----

    #[test]
    fn paced_update_completes_and_blanks_on_drop() {
        // Pans that return in 2 ms: the generator (8x8 rect, microseconds
        // per phase) is always ahead, so no period reaches 1.5 ticks.
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let mut rt = Runtime::with_options(fbd, options(8, 0));
        rt.submit(tiny_msg(20));
        assert!(rt.flush(Duration::from_secs(5)), "did not drain");
        let stats = rt.state.pan_stats();
        assert!(!stats.deadline_missed, "{:?}", stats.reason);
        assert_eq!(stats.misses, 0);
        assert_eq!(stats.data_pans, 20, "every phase panned, the last one included");
        assert_eq!(stats.pans, 22, "one structural pan that waited a boundary, the data pans and the park on slot 16");
        assert_eq!(stats.stale_pans, 0);
        assert!(stats.min_data_duration_us >= 2_000, "{}", stats.min_data_duration_us);
        assert_eq!(stats.over_1_5_ticks, 0);
        assert_eq!(fb.unblanks(), 1);
        assert_eq!(fb.blanks(), 0);
        rt.shutdown();
        assert_eq!(fb.blanks(), 1, "shutdown must blank");
        assert_eq!(fb.last_pan_idx(), IDLE_SLOT as i32, "parked on slot 16");
        drop(rt);
        assert_eq!(fb.blanks(), 1, "drop after shutdown must not blank twice");
    }

    #[test]
    fn a_stalled_generator_is_waited_for_then_counted_and_neutralised() {
        // 3.4 ticks charged per reserved slot (the 40 ms per phase of run
        // pat2): 27 ticks per eight-phase pass against eight ticks of
        // pans. vsync drains the first pass, waits for the second up to
        // the budget, then aborts.
        let fb = modelled_ring(Duration::ZERO);
        fb.set_generator_slot_delay(TICK * 34 / 10);
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(8, 0));
        rt.submit(tiny_msg(38));
        let ok = rt.flush(Duration::from_secs(30));
        assert!(!ok, "flush must fail after a missed frame");
        let stats = rt.state.pan_stats();
        assert!(stats.deadline_missed);
        let reason = stats.reason.clone().unwrap();
        assert!(reason.contains("stalled"), "{reason}");
        assert_eq!(stats.misses, 1, "the budget was 0: one neutral frame is one too many");
        assert_eq!(stats.data_pans, 8, "the first pass was driven whole");
        assert_eq!(fb.blanks(), 1);
        assert_eq!(fb.last_pan_idx(), IDLE_SLOT as i32);
        let start = Instant::now();
        drop(rt);
        assert!(start.elapsed() < Duration::from_secs(3));
        assert_eq!(fb.blanks(), 1, "no second blank");
    }

    #[test]
    fn allowed_misses_counts_the_neutral_frames_that_went_in() {
        // The same stalled generator with a large budget: every pass is
        // waited for, the periods count the neutral frames, and the
        // message completes with the count in the log.
        let fb = modelled_ring(Duration::ZERO);
        fb.set_generator_slot_delay(TICK * 17 / 10);
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(8, 1000));
        rt.submit(tiny_msg(16));
        assert!(rt.flush(Duration::from_secs(30)), "must complete within the budget");
        let stats = rt.state.pan_stats();
        assert!(!stats.deadline_missed);
        assert_eq!(stats.data_pans, 16);
        assert!(stats.misses >= 1, "the stall before the second pass must have been counted");
        assert_eq!(stats.misses, stats.neutral_frames + stats.stale_pans as u32,
            "misses are the neutral frames from the periods plus the phases lost to stale returns");
        assert!(stats.over_1_5_ticks >= 1);
        // The pan that ends the stall is issued after a boundary nobody
        // waited for: on the device it returns at once and its slot is
        // never scanned. The model shows it, the detector charges it.
        assert!(stats.stale_pans >= 1, "{:?}", rt.state.pan_records());
        assert_eq!(fb.data_pans() as usize, stats.data_pans - stats.stale_pans, "stale pans did not scan");
        assert_eq!(fb.blanks(), 0);
    }

    #[test]
    fn a_fast_generator_completes_a_gc16_with_no_miss() {
        // 0.34 ticks per reserved slot (4 ms per phase on the device):
        // 2.7 ticks per pass against 8 ticks of pans; a 5.5 tick unblank
        // (65 ms) and a 38-phase message.
        let fb = modelled_ring(TICK * 55 / 10);
        fb.set_generator_slot_delay(TICK * 34 / 100);
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(8, 0));
        rt.submit(tiny_msg(38));
        assert!(rt.flush(Duration::from_secs(30)), "must complete: {:?}", rt.state.pan_stats().reason);
        let stats = rt.state.pan_stats();
        assert_eq!(stats.misses, 0);
        assert_eq!(stats.neutral_frames, 0);
        assert_eq!(stats.stale_pans, 0);
        assert_eq!(stats.data_pans, 38);
        assert_eq!(fb.data_pans(), 38, "every phase scanned");
        assert_eq!(fb.stale_pans(), 1, "only the first structural pan after the unblank found the status set");
        assert_eq!(stats.passes, 5, "38 phases in passes of 8, 8, 8, 8, 6");
        assert!(stats.min_avail_after >= 1, "vsync never ran dry: {:?}", rt.state.pass_records());
        assert!(fb.data_pans() == 38);
    }

    #[test]
    fn the_generator_never_touches_the_scanning_slot() {
        // A message longer than the ring with instant generator and paced
        // pans, on a ring that panics if the generator reserves the slot
        // that is scanning. Runs to completion.
        let fb = quick_ring();
        fb.guard_scanning_slot(true);
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(8, u32::MAX));
        for _ in 0..4 {
            rt.submit(tiny_msg(45));
        }
        assert!(rt.flush(Duration::from_secs(20)));
        assert_eq!(fb.data_pans(), 180);
        assert_eq!(fb.ring_violations(), 0);
    }

    #[test]
    fn a_pan_error_is_a_miss() {
        let fb = quick_ring();
        fb.fail_pan_at(5);
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(8, 0));
        rt.submit(tiny_msg(20));
        assert!(!rt.flush(Duration::from_secs(10)));
        let stats = rt.state.pan_stats();
        assert!(stats.deadline_missed);
        assert!(stats.reason.unwrap().contains("failed"));
        assert_eq!(fb.blanks(), 1);
    }

    #[test]
    fn passes_are_whole_groups_once_vsync_drains() {
        // A pass walks the whole rectangle whatever it publishes, so once
        // vsync is draining the generator waits for a group's worth of
        // room: after the head start (8, then 7 to reach the prefetch)
        // and the one pass that realigns to the group (1), every pass but
        // the tail publishes 8.
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(15, 0));
        rt.submit(tiny_msg(38));
        assert!(rt.flush(Duration::from_secs(10)));
        assert_eq!(fb.data_pans(), 38);
        let passes: Vec<u32> = rt.state.pass_records().iter().map(|p| p.phases).collect();
        assert_eq!(passes.iter().sum::<u32>(), 38, "{passes:?}");
        assert_eq!(passes[0], 8, "{passes:?}");
        assert_eq!(passes[1], 7, "the head start fills to the prefetch: {passes:?}");
        assert_eq!(passes[2], 1, "one pass realigns to the group: {passes:?}");
        let last = passes.len() - 1;
        for (i, n) in passes.iter().enumerate().skip(3) {
            assert!(*n == 8 || i == last, "pass {i} published {n} phases once vsync was draining: {passes:?}");
        }
    }

    #[test]
    fn prefetch_and_partial_groups_do_not_deadlock() {
        // A prefetch larger than a pass: the generator takes a partial
        // group so vsync can start; the message still completes.
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(12, u32::MAX));
        rt.submit(tiny_msg(38));
        assert!(rt.flush(Duration::from_secs(10)));
        assert_eq!(fb.data_pans(), 38);
    }

    #[test]
    fn row_base_three_is_accepted_and_used() {
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, RuntimeOptions { row_base: 3, ..options(8, 0) });
        // A 1-column, 8-row message with a non-zero table writes cell 26
        // of content row (3 + 100); with row base 4 it would be row 104.
        let mut data = vec![0u16; 256];
        for d in data.iter_mut() { *d = 0xffff; }
        let msg = UpdateMsg {
            rect: PanelRect { row_min: 0, row_max: 7, col_min: 100, col_max: 100 },
            buffer: vec![0u8; 8],
            width: 8,
            waveform: Arc::new(PhaseTable { phase_count: 1, data }),
            phase_limit: None,
        };
        fb.record_pans(true);
        rt.submit(msg);
        assert!(rt.flush(Duration::from_secs(5)));
        let snaps = fb.pan_snapshots();
        let (_, slot1) = snaps.iter().find(|(s, _)| *s == 1).expect("slot 1 was panned");
        let cell = |row: usize| -> u32 {
            let off = row * PAN_LINE_SIZE + 26 * 4;
            u32::from_le_bytes(slot1[off..off + 4].try_into().unwrap())
        };
        assert_eq!(cell(103) & 0xffff, 0xffff, "row base 3 was not used");
        assert_eq!(cell(104) & 0xffff, 0, "row base 4 was used");
        drop(rt);
    }

    /// The ring mock used above must itself honour the storage trait.
    #[test]
    fn memory_ring_reports_its_geometry() {
        let fb = quick_ring();
        assert_eq!(fb.slot_count(), PAN_BUFFERS_COUNT as u32 + 1);
        assert_eq!(fb.slot_size(), PAN_BUFFER_SIZE * PAN_LINE_SIZE);
        let p = unsafe { fb.slot_ptr(16) };
        assert!(NonNull::new(p.as_ptr()).is_some());
        assert!(matches!(fb.pan(17), Err(FbError::Mock(_))));
    }

    // ---- the frame-done status (third revision) ----

    #[test]
    fn a_short_return_is_stale_unless_issued_just_before_a_boundary() {
        let tick = PANEL_TICK_US;
        let m = STALL_MARGIN_US as u32;
        // A real pan blocks at least the margin.
        assert!(!is_stale_return(m, 600, true, tick));
        assert!(!is_stale_return(tick - 600, 600, true, tick));
        // Returned at once, issued 600 us after the previous boundary:
        // stale, with or without a reference.
        assert!(is_stale_return(0, 600, true, tick));
        assert!(is_stale_return(m - 1, 600, true, tick));
        assert!(is_stale_return(0, 0, false, tick));
        // Issued just after a later boundary nobody waited for: stale.
        assert!(is_stale_return(20, tick + 200, true, tick));
        assert!(is_stale_return(20, 2 * tick + 200, true, tick));
        // Issued inside the last margin before a boundary: a short return
        // is the boundary itself, not a stale status.
        assert!(!is_stale_return(20, tick - 300, true, tick));
        assert!(!is_stale_return(20, 2 * tick - 300, true, tick));
        // Without a reference that case cannot be told apart and counts
        // as stale (vsync never issues a data pan there by design).
        assert!(is_stale_return(20, tick - 300, false, tick));
    }

    #[test]
    fn phase_one_reaches_the_ring_after_an_unblank() {
        // The device's unblank returns with the frame-done status set
        // (five boundaries passed during the power-good wait). The first
        // data pan of the second revision went straight after it and was
        // never scanned. Now the message opens with structural pans until
        // one has waited for a boundary, so every phase scans.
        let fb = modelled_ring(TICK * 55 / 10);
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(8, 0));
        fb.record_pans(true);
        rt.submit(tiny_msg(20));
        assert!(rt.flush(Duration::from_secs(30)), "{:?}", rt.state.pan_stats().reason);
        let stats = rt.state.pan_stats();
        assert_eq!(stats.misses, 0);
        assert_eq!(stats.stale_pans, 0);
        assert_eq!(stats.data_pans, 20);
        assert_eq!(fb.data_pans(), 20, "every phase scanned, phase 1 included");
        assert_eq!(fb.stale_pans(), 1, "the first structural pan after the unblank cleared the status");
        assert_eq!(stats.pans, 2 + 20 + 1, "two structural pans, the data pans, the park");
        let records = rt.state.pan_records();
        assert_eq!(records[0].slot, IDLE_SLOT);
        assert!(records[0].duration_us < STALL_MARGIN_US as u32, "the first structural pan returned at once");
        assert_eq!(records[1].slot, IDLE_SLOT);
        assert!(records[1].duration_us >= STALL_MARGIN_US as u32, "the second waited for a boundary");
        assert_eq!(records[2].slot, 1, "then phase 1");
        assert!(!records[2].stale);
        assert!(records[2].duration_us >= STALL_MARGIN_US as u32);
        let first_scanned = fb.pan_snapshots().into_iter().find(|(s, _)| *s != IDLE_SLOT).map(|(s, _)| s);
        assert_eq!(first_scanned, Some(1), "the LCDIF scanned slot 1 first");
        assert!(stats.min_data_duration_us >= STALL_MARGIN_US as u32);
    }

    #[test]
    fn a_stale_pan_is_a_lost_phase_and_a_miss() {
        // The vsync thread descheduled across a boundary before the third
        // pan (the first data pan): the ioctl returns at once and the
        // slot never scans. The detector charges one lost phase and,
        // with budget 0, parks and blanks.
        let fb = modelled_ring(TICK * 55 / 10);
        fb.force_stale_at(3);
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(8, 0));
        rt.submit(tiny_msg(20));
        assert!(!rt.flush(Duration::from_secs(30)), "a stale pan must abort with budget 0");
        let stats = rt.state.pan_stats();
        assert!(stats.deadline_missed);
        let reason = stats.reason.clone().unwrap();
        assert!(reason.contains("never scanned"), "{reason}");
        assert_eq!(stats.misses, 1);
        assert_eq!(stats.stale_pans, 1);
        assert_eq!(stats.data_pans, 1, "the one data pan that was issued");
        assert_eq!(fb.data_pans(), 0, "and it did not scan");
        assert_eq!(fb.stale_pans(), 2, "the structural one after the unblank and the forced one");
        assert!(stats.min_data_duration_us < STALL_MARGIN_US as u32);
        assert_eq!(fb.blanks(), 1);
        assert_eq!(fb.last_pan_idx(), IDLE_SLOT as i32);
        drop(rt);
        assert_eq!(fb.blanks(), 1);
    }

    // ----------------------------------------------------------------
    // The sleep path and the idle blank (InkHub, round 1 of the port)
    // ----------------------------------------------------------------

    #[test]
    fn quiesce_parks_and_blanks_and_resume_drives_again() {
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let mut rt = Runtime::with_options(fbd, options(8, 0));
        rt.submit(tiny_msg(20));
        assert!(rt.flush(Duration::from_secs(5)), "did not drain");
        assert_eq!(fb.unblanks(), 1);

        assert!(rt.quiesce(Duration::from_secs(5)), "nothing was in flight");
        assert!(rt.is_quiesced());
        assert_eq!(fb.blanks(), 1, "quiesce blanks once");
        assert_eq!(fb.last_pan_idx(), IDLE_SLOT as i32, "parked on the neutral slot");
        assert!(rt.state.is_blanked.load(Ordering::SeqCst));
        assert_eq!(rt.state.current_pan_phase.load(Ordering::SeqCst), 1, "the ring is rewound");
        assert_eq!(rt.state.last_pan_phase.load(Ordering::SeqCst), 0);

        rt.resume().expect("resume after a clean quiesce");
        assert!(!rt.is_quiesced());
        let before = fb.data_pans();
        rt.submit(tiny_msg(12));
        assert!(rt.flush(Duration::from_secs(5)), "did not drain after the resume");
        assert_eq!(fb.unblanks(), 2, "the first update after a resume unblanks again");
        assert_eq!(fb.data_pans() - before, 12, "every phase of the second message scanned");
        let stats = rt.state.pan_stats();
        assert!(!stats.deadline_missed, "{:?}", stats.reason);
        assert_eq!(stats.misses, 0);
        rt.shutdown();
        assert_eq!(fb.blanks(), 2);
    }

    #[test]
    fn quiesce_leaves_no_drive_command_anywhere_in_the_ring() {
        // The neutral state the sleep path exists for: whatever is panned
        // next, on this side of the suspend or the other, the panel is
        // shown the zero pan buffer and nothing else.
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let mut rt = Runtime::with_options(fbd, options(8, 0));
        rt.submit(UpdateMsg { waveform: noisy_phase_table(24, 99), ..tiny_msg(24) });
        assert!(rt.flush(Duration::from_secs(5)), "did not drain");
        assert!(rt.quiesce(Duration::from_secs(5)));
        let zero = crate::fb::allocate_zero_pan_buffer();
        for slot in 0..fb.slot_count() {
            assert!(fb.slot_bytes(slot) == zero, "slot {slot} still carries drive commands");
        }
    }

    #[test]
    fn resume_refuses_a_running_runtime_and_a_missed_deadline() {
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let mut rt = Runtime::with_options(fbd, options(8, 0));
        let err = rt.resume().expect_err("a running runtime cannot resume");
        assert!(err.contains("still running"), "{err}");

        fb.fail_pan_at(3);
        rt.submit(tiny_msg(20));
        assert!(!rt.flush(Duration::from_secs(10)), "the pan error must abort the run");
        assert!(!rt.quiesce(Duration::from_secs(1)), "quiesce reports the aborted run");
        let err = rt.resume().expect_err("an aborted run is not resumed");
        assert!(err.contains("missed deadline"), "{err}");
        assert!(rt.is_quiesced(), "and the panel stays neutral");
    }

    #[test]
    fn an_idle_runtime_blanks_the_panel_and_the_next_update_unblanks() {
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd,
            RuntimeOptions { idle_blank_ms: 80, ..options(8, 0) });
        rt.submit(tiny_msg(20));
        assert!(rt.flush(Duration::from_secs(5)), "did not drain");
        assert_eq!(fb.unblanks(), 1);
        assert_eq!(fb.blanks(), 0, "the panel is up while the update is drawn");

        wait_until("the idle blank", || fb.blanks() == 1);
        assert!(rt.state.is_blanked.load(Ordering::SeqCst));
        assert_eq!(fb.last_pan_idx(), IDLE_SLOT as i32, "blanked parked on the neutral slot");

        rt.submit(tiny_msg(12));
        assert!(rt.flush(Duration::from_secs(5)), "did not drain after the idle blank");
        assert_eq!(fb.unblanks(), 2, "the next update brings the rails back up");
        let stats = rt.state.pan_stats();
        assert!(!stats.deadline_missed, "{:?}", stats.reason);
        assert_eq!(stats.misses, 0, "an idle blank is not a missed frame");
    }

    #[test]
    fn a_wake_that_is_refused_is_retried_before_it_is_charged() {
        // THE FAULT THIS EXISTS FOR (InkHub proof patch). FBIOBLANK(0)
        // can fail transiently under load, which is why
        // `Framebuffer::unblank` issues it up to UNBLANK_ATTEMPTS times
        // itself; the wake from an idle blank went through the same
        // trait method on a ring that refuses once and charged a miss
        // against a budget of zero, which parks and blanks the panel and
        // ends the session. The rails going down while a reader is
        // asleep must not be able to end the run when they come back up.
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd,
            RuntimeOptions { idle_blank_ms: 80, ..options(8, 0) });
        rt.submit(tiny_msg(12));
        assert!(rt.flush(Duration::from_secs(5)), "did not drain");
        assert_eq!(rt.state.last_wake_attempts.load(Ordering::SeqCst), 1,
            "the first wake of a run takes one attempt");
        wait_until("the idle blank", || rt.state.idle_blanks.load(Ordering::SeqCst) == 1);
        assert_eq!(fb.blanks(), 1);

        // Four refusals, one short of the budget, and the run carries on.
        fb.fail_next_unblanks(UNBLANK_ATTEMPTS - 1);
        rt.submit(tiny_msg(12));
        assert!(rt.flush(Duration::from_secs(5)), "the retried wake must drain");
        assert_eq!(rt.state.last_wake_attempts.load(Ordering::SeqCst), UNBLANK_ATTEMPTS,
            "every attempt is taken before the wake succeeds");
        assert_eq!(fb.unblanks(), 1 + UNBLANK_ATTEMPTS, "one ioctl per attempt");
        assert!(!fb.blanked_now(), "the rails came back up");
        let stats = rt.state.pan_stats();
        assert!(!stats.deadline_missed, "{:?}", stats.reason);
        assert_eq!(stats.misses, 0, "a retried wake is not a missed frame");
    }

    #[test]
    fn a_wake_that_never_comes_is_one_miss_and_says_what_it_cost() {
        // And the retry is a retry, not a loop: past UNBLANK_ATTEMPTS the
        // refusal is charged exactly once, the run ends neutral with
        // budget 0, and the reason names the attempts so the journal and
        // the abort say the same thing.
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd,
            RuntimeOptions { idle_blank_ms: 80, ..options(8, 0) });
        rt.submit(tiny_msg(12));
        assert!(rt.flush(Duration::from_secs(5)), "did not drain");
        wait_until("the idle blank", || rt.state.idle_blanks.load(Ordering::SeqCst) == 1);

        fb.fail_next_unblanks(u32::MAX);
        rt.submit(tiny_msg(12));
        assert!(!rt.flush(Duration::from_secs(10)), "a wake that never comes aborts the run");
        let stats = rt.state.pan_stats();
        assert!(stats.deadline_missed);
        assert_eq!(stats.misses, 1, "one miss for the whole wake, not one for each attempt");
        let reason = stats.reason.clone().unwrap();
        assert!(reason.contains("unblank failed after 5 attempts"), "{reason}");
        assert_eq!(rt.state.last_wake_attempts.load(Ordering::SeqCst), UNBLANK_ATTEMPTS);
    }

    #[test]
    fn every_blank_is_counted_and_every_wake_carries_its_cost() {
        // The two numbers the line says, taken off the same state the
        // line reads: how long the wake took and how many attempts it
        // needed. The ring's unblank sleeps for its configured time, so
        // a wake that waited for the rails is measurably more than an
        // instant one.
        let fb = MemoryRing::new(Duration::from_millis(2), Duration::from_millis(30),
            Duration::from_millis(30));
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd,
            RuntimeOptions { idle_blank_ms: 80, ..options(8, 0) });
        rt.submit(tiny_msg(12));
        assert!(rt.flush(Duration::from_secs(5)), "did not drain");
        let first = rt.state.last_wake_ms.load(Ordering::SeqCst);
        assert!(first >= 25, "the priming wake waited for the rails: {first} ms");
        assert_eq!(rt.state.idle_blanks.load(Ordering::SeqCst), 0, "nothing has gone idle yet");

        wait_until("the idle blank", || rt.state.idle_blanks.load(Ordering::SeqCst) == 1);
        assert_eq!(fb.blanks(), 1, "and the blank is counted");
        rt.submit(tiny_msg(12));
        assert!(rt.flush(Duration::from_secs(5)), "did not drain after the idle blank");
        let second = rt.state.last_wake_ms.load(Ordering::SeqCst);
        assert!(second >= 25, "the wake after the idle blank cost the same wait: {second} ms");
        assert_eq!(rt.state.last_wake_attempts.load(Ordering::SeqCst), 1);
        // Two attempts, and the cost of the retried one is at least both
        // waits: the measurement spans the whole retry and not the last
        // ioctl alone.
        wait_until("the second idle blank", || rt.state.idle_blanks.load(Ordering::SeqCst) == 2);
        fb.fail_next_unblanks(1);
        rt.submit(tiny_msg(12));
        assert!(rt.flush(Duration::from_secs(5)), "the retried wake must drain");
        assert_eq!(rt.state.last_wake_attempts.load(Ordering::SeqCst), 2);
        let retried = rt.state.last_wake_ms.load(Ordering::SeqCst);
        assert!(retried >= 55, "the whole retry is measured, not the last attempt: {retried} ms");
    }

    #[test]
    fn the_idle_blank_is_off_at_zero() {
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(8, 0));
        rt.submit(tiny_msg(12));
        assert!(rt.flush(Duration::from_secs(5)), "did not drain");
        thread::sleep(Duration::from_millis(150));
        assert_eq!(fb.blanks(), 0, "idle_blank_ms 0 never blanks while the runtime is up");
    }

    #[test]
    fn the_unblank_hook_runs_with_the_rails_up_every_time_they_come_up() {
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd,
            RuntimeOptions { idle_blank_ms: 80, ..options(8, 0) });
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = calls.clone();
        let ring = fb.clone();
        rt.state.set_unblank_hook(Arc::new(move || {
            // The contract: the rails are up and nothing has been driven.
            assert!(!ring.blanked_now(), "the hook runs with the panel unblanked");
            counted.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }));
        rt.submit(tiny_msg(12));
        assert!(rt.flush(Duration::from_secs(5)));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        wait_until("the idle blank", || fb.blanks() == 1);
        rt.submit(tiny_msg(12));
        assert!(rt.flush(Duration::from_secs(5)));
        assert_eq!(calls.load(Ordering::SeqCst), 2, "read again every time the rails come back up");
    }

    #[test]
    fn an_unblank_hook_that_refuses_ends_the_run() {
        // The temperature could not be read with the rails up: there is
        // no table to drive with, so the run ends neutral rather than
        // driving with a stale one.
        let fb = quick_ring();
        let fbd: Arc<dyn FbStorage> = fb.clone();
        let rt = Runtime::with_options(fbd, options(8, 0));
        rt.state.set_unblank_hook(Arc::new(|| Err("sy7636a temp0 read 0".into())));
        rt.submit(tiny_msg(12));
        assert!(!rt.flush(Duration::from_secs(10)), "a refused hook must abort");
        let stats = rt.state.pan_stats();
        assert!(stats.deadline_missed);
        let reason = stats.reason.clone().unwrap();
        assert!(reason.contains("unblank hook refused") && reason.contains("temp0"), "{reason}");
        assert_eq!(fb.data_pans(), 0, "nothing was driven");
        assert_eq!(fb.blanks(), 1, "and the panel was blanked");
    }
}

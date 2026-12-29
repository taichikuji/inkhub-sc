//! The display owner: one timing controller in the session, one sealed
//! surface, and a claim that is a socket.
//!
//! # Why this module exists
//!
//! The reMarkable 2 has no EPDC. `/dev/fb0` is the LCDIF's drive buffer
//! and the timing controller is ours, so the panel is driven by a process
//! rather than by a kernel, and `inkhub-platform-linux`'s `check_device`
//! refuses a second holder of the node. Every child of the session opens
//! its own `Framebuffer`, so before this round the second opener was
//! refused and books and apps were gated off the board.
//!
//! The answer is not a hand-over. Opening the crate's controller flashes
//! the panel white every time (`vendor/swtcon/src/swtcon.rs:256`,
//! `open_with` ends with `prime` and `clear_to_white`), so a design that
//! passes the panel between processes costs a flash at every app launch
//! and every app exit. The session opens it once, at boot, and keeps it.
//!
//! What moves instead is the image. The panel surface stops being a
//! private `Vec` inside the adapter and becomes a sealed memfd that the
//! session and the foreground child both map `MAP_SHARED`, so a child
//! paints through the existing blit code into the same pixels the
//! generator reads. Updates travel over a unix socket as fixed-size
//! frames and come back as a marker.
//!
//! # Why a shared surface is safe
//!
//! The crate copies the pixels before it queues them:
//! `vendor/swtcon/src/swtcon.rs:378` `submit` calls `build_msg_buffer`
//! at `:397` before `runtime.submit` at `:398`, and `build_msg_buffer`
//! allocates its own `Vec<u8>` and fills it. So the adapter is done with
//! the caller's pixels when `update` returns, and THE REPLY TO AN UPDATE
//! IS THE BARRIER: a child that waits for its reply before painting
//! again cannot tear a queued message. A child that does not wait tears
//! only its own frame.
//!
//! # Why this file names no `swtcon::` item unconditionally
//!
//! `inkhub-platform-linux`'s `swtcon` module is behind the `remarkable2`
//! feature, because the vendored crate is GPL-3.0-or-later and only the
//! session binary links it. The reader and the twelve apps are the
//! builds that run the CLIENT half of this protocol, and they are built
//! without that feature. So the panel's geometry comes from the profile,
//! which carries it unconditionally, and `Surface::create`,
//! `Client::connect` and `Server::bind` all take it as arguments.
//! `the_geometry_matches_the_adapter` is what stops this file and the
//! adapter drifting now that they no longer share a constant, and it is
//! the one test here that the feature build runs.
//!
//! # The re-entrancy rule, and it is wider than the sink
//!
//! `Server::pump` is never called from inside ANY call into the adapter,
//! the sleep path included. `quiesce` and `resume` each take the
//! adapter's `RefCell<Swtcon>` mutably, `is_quiesced` takes it
//! immutably, and both are reached through `Framebuffer::swtcon()` from
//! the session's sleep path rather than through this trait at all. A
//! pump inside either would be the same panic by the other door.
//!
//! The adapter's own borrows are already disjoint: each is a temporary
//! in a `let outcome = ...;` initialiser, dropped at the semicolon,
//! which is the fix recorded in that file after a `borrow_mut()` in a
//! match scrutinee ended the first wake on the glass. What keeps them
//! disjoint is that the session is single threaded and nothing re-enters
//! the adapter from inside a call into it. The server is the first thing
//! in this tree that could plausibly re-enter, so the rule is written
//! here.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::mxcfb::MxcfbRect;

// ---------------------------------------------------------------------
// The geometry, and where it does NOT come from
// ---------------------------------------------------------------------

/// Two bytes a pixel, as the shared UI paints. Kept here rather than
/// taken from the adapter, because the adapter is not linked in the
/// build that runs the client. `the_geometry_matches_the_adapter` is
/// what stops the two drifting.
pub const SURFACE_BYTES_PER_PIXEL: usize = 2;

/// Bytes of one row of the surface.
pub const fn surface_line_length(width: usize) -> usize {
    width * SURFACE_BYTES_PER_PIXEL
}

/// Bytes of the whole surface. 1404 x 1872 x 2 = 5,256,576 on this board.
pub const fn surface_len(width: usize, height: usize) -> usize {
    width * height * SURFACE_BYTES_PER_PIXEL
}

// ---------------------------------------------------------------------
// The rendezvous
// ---------------------------------------------------------------------

/// Where the listener binds, and where a client looks for it.
///
/// Fixed rather than invented, because `remarkable-session --shot` runs
/// over ssh with none of the session's environment and has to find it.
/// `/run` is tmpfs on this board (205,536 kB, read on the tablet), so
/// nothing here survives a boot and there is nothing stale after a kill.
pub const SOCKET_PATH: &str = "/run/inkhub-startup/display.sock";

/// Where the owner writes a screenshot of its own surface.
///
/// tmpfs, and deliberately not under `$INKHUB_REMARKABLE_ROOT/run`: that
/// directory is on `/home`, which is ext4 on `/dev/mmcblk2p4`, and 2.63
/// MB to eMMC per shot in a module that chose a memfd expressly to keep
/// frames off eMMC would be an odd thing to do.
pub const SHOT_PATH: &str = "/run/inkhub-startup/shot.pgm";

/// The one variable that names the socket to a child. It is the whole
/// discriminator between the owner path and the client path, so it is
/// set on the child's `Command` and never on the session's own
/// environment.
pub const SOCKET_VAR: &str = "INKHUB_DISPLAY_SOCKET";

/// THE BENCH-ONLY FAULT VARIABLE, and the only thing in this module that
/// deliberately breaks it.
///
/// Two of the round's gates are refusals, and a refusal that cannot be
/// provoked cannot be gated on. `INKHUB_DISPLAY_FAULT=memfd` makes the
/// surface's `memfd_create` fail, `=seals` makes its `F_ADD_SEALS` fail,
/// and `=drive` makes the first update the owner is asked for come back
/// as a missed deadline. The first two are bench step 2 (the boot order:
/// the session must refuse BEFORE the governor is held and before a
/// pixel is driven) and the third is bench step 14 (exit 70, OnFailure,
/// stock on the glass).
///
/// It is never silent: every leg says a line naming this variable, so a
/// refusal at the bench can never be read as a real kernel refusing a
/// real call.
pub const FAULT_VAR: &str = "INKHUB_DISPLAY_FAULT";

/// Which leg the bench asked to fail.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BenchFault {
    /// `memfd_create` fails, so the surface is never created.
    Memfd,
    /// `F_ADD_SEALS` fails, so the surface is created and not sealed.
    Seals,
    /// The first drive comes back as a missed deadline.
    Drive,
}

impl BenchFault {
    fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "memfd" => Some(Self::Memfd),
            "seals" => Some(Self::Seals),
            "drive" => Some(Self::Drive),
            _ => None,
        }
    }
}

// THE TEST OVERRIDE IS PER THREAD, NOT PER PROCESS. cargo runs the
// tests of one binary in parallel threads, and a process-wide override
// set by one of these tests refused another test's surface out from
// under it. A thread-local needs no lock and cannot be seen by a test
// that did not set it; the server and its pump run in the thread that
// stood them up, so nothing here is read from another thread. 0 is
// "nothing set by a test".
thread_local! {
    static FAULT_OVERRIDE: Cell<u8> = const { Cell::new(0) };
}

/// What the bench asked to fail, or none.
pub fn bench_fault() -> Option<BenchFault> {
    match FAULT_OVERRIDE.with(|cell| cell.get()) {
        0 => {
            static FROM_ENV: std::sync::OnceLock<Option<BenchFault>> = std::sync::OnceLock::new();
            *FROM_ENV.get_or_init(|| {
                let value = std::env::var(FAULT_VAR).ok()?;
                match BenchFault::parse(&value) {
                    Some(fault) => {
                        say!("libra2-ui: display: {FAULT_VAR}={value}: THIS SESSION IS A BENCH \
                              FAULT RUN and will fail on purpose. Nothing here is a fault of the \
                              board.");
                        Some(fault)
                    }
                    None => {
                        say!("libra2-ui: display: {FAULT_VAR}={value:?} is not memfd, seals or \
                              drive; nothing is being failed on purpose");
                        None
                    }
                }
            })
        }
        1 => None,
        2 => Some(BenchFault::Memfd),
        3 => Some(BenchFault::Seals),
        _ => Some(BenchFault::Drive),
    }
}

/// Set the fault a test wants, in this thread only.
#[doc(hidden)]
pub fn set_bench_fault_for_test(fault: Option<BenchFault>) {
    let value = match fault {
        None => 1,
        Some(BenchFault::Memfd) => 2,
        Some(BenchFault::Seals) => 3,
        Some(BenchFault::Drive) => 4,
    };
    FAULT_OVERRIDE.with(|cell| cell.set(value));
}

/// Put this thread's override back, for a test that set one.
#[doc(hidden)]
pub fn clear_bench_fault_for_test() {
    FAULT_OVERRIDE.with(|cell| cell.set(0));
}

/// "IHD2", little endian. Carried by every request and every reply.
pub const INKHUB_DISPLAY_MAGIC: u32 = 0x3244_4849;

/// A client whose version does not match refuses to map and says so,
/// rather than blitting through a geometry a `--rollback` left behind.
pub const DISPLAY_PROTOCOL_VERSION: u16 = 1;

/// The request frame, in bytes. Fixed size, little endian, no length
/// prefix, no allocation, no parser.
pub const REQUEST_BYTES: usize = 28;
/// The reply frame, in bytes.
pub const REPLY_BYTES: usize = 32;

/// The longest a client waits for a reply.
///
/// Deliberately above the crate's own `FLUSH_TIMEOUT`, which is 30 s,
/// and never below it: a legitimate slow flush must never be reported to
/// a child as a frame that did not reach the glass.
pub const CLIENT_REPLY_TIMEOUT: Duration = Duration::from_secs(35);

/// How long the owner waits for an `Update` from the claim holder before
/// it takes a screenshot anyway.
///
/// The ordinary case is a reader showing a page and sending nothing, so
/// a shot that waited for an update that may never come would block to
/// `CLIENT_REPLY_TIMEOUT` and fail. This bound is also a term in
/// [`Server::wait_ms`], or it never elapses at all: with a reader on a
/// page nothing else in the session is pending either, the session
/// blocks in `poll(.., -1)`, and the shot never comes up.
pub const SHOT_QUIET_WAIT_MS: u64 = 400;

/// How long the clock stays at `performance` after the last drive, with
/// nothing in the environment to say otherwise.
///
/// TWO SECONDS, WHICH IS THE PER-REFRESH CLOCK, SHIPPED. Round 1 held
/// the clock for the life of the session and this constant was a day so
/// that the default build did exactly that. The sitting of 17 September
/// 2026 is what moved it: 29 page turns at 240 to 371 ms, 16 raise and
/// restore cycles, no neutral frame and no miss charged, against its own
/// fallback rule of a first pass over 60 ms, an `avail_after` below 4,
/// or any miss at all. So the clock is taken per refresh and put back
/// two seconds after the raise that took it, and the session-long hold
/// is what a bench asks for with `INKHUB_GOVERNOR_HOLD_OVER_MS=0`.
///
/// Finite and not `Duration::MAX`, because this is added to an `Instant`
/// in three places and `Instant + Duration` panics on overflow. Both
/// values here are milliseconds inside `ms_left`'s i32 clamp.
///
/// The adapter carries the same constant and reads the same variable for
/// its own `relax`, because it is not linked in the build that runs the
/// client; `the_hold_over_matches_the_adapter` is what stops the two
/// drifting.
pub const GOVERNOR_HOLD_OVER: Duration = Duration::from_millis(2_000);

/// What `INKHUB_GOVERNOR_HOLD_OVER_MS=0` means: round 1's hold, kept for
/// the life of the session.
///
/// A day rather than an eternity, for the overflow reason above.
pub const GOVERNOR_HOLD_OVER_SESSION: Duration = Duration::from_secs(86_400);

/// The bench-only variable that moves the hold-over, in milliseconds,
/// with `0` for the session-long hold.
///
/// `systemctl set-environment INKHUB_GOVERNOR_HOLD_OVER_MS=0`, then
/// restart the unit, and the tablet is back to round 1's clock with no
/// rebuild. The adapter reads the same name, so one setting moves the
/// restore and the poll bound together; a session that read only one of
/// them would hold the clock with nothing to bring the relax up.
pub const GOVERNOR_HOLD_OVER_VAR: &str = "INKHUB_GOVERNOR_HOLD_OVER_MS";

/// The hold-over this session is actually using, and whether it was
/// asked for.
///
/// Read once. An unparseable value is refused out loud and the default
/// stands: a silent fallback here would be a bench that measured the
/// wrong thing and said nothing. `0` is not unparseable, it is the
/// session-long hold.
fn hold_over() -> &'static (Duration, bool) {
    static HOLD_OVER: std::sync::OnceLock<(Duration, bool)> = std::sync::OnceLock::new();
    HOLD_OVER.get_or_init(|| match std::env::var(GOVERNOR_HOLD_OVER_VAR) {
        Err(_) => (GOVERNOR_HOLD_OVER, false),
        Ok(value) => match parse_hold_over(&value) {
            Some(duration) => {
                let ms = duration.as_millis();
                say!("libra2-ui: display: {GOVERNOR_HOLD_OVER_VAR}={value:?}: the clock goes back \
                      to the board's own governor {ms} ms after the raise that took it, and the \
                      poll bound carries the same number. This was asked for and is not the \
                      shipped {} ms.", GOVERNOR_HOLD_OVER.as_millis());
                (duration, true)
            }
            None => {
                say!("libra2-ui: display: {GOVERNOR_HOLD_OVER_VAR}={value:?} is not a hold-over \
                      in milliseconds (0 is the session-long hold, and {} ms is the longest \
                      there is); the hold-over stays at {} ms",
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

/// True when the hold-over came from the environment, so this session is
/// a bench sitting and its relax is worth a line every time.
pub fn governor_hold_over_is_set() -> bool { hold_over().1 }

/// How long the session may block in `poll()` while a client `Wait` is
/// outstanding. The pump's own probe is `Duration::ZERO`, so this is
/// where the 20 ms is actually spent: in the session's poll, where the
/// signal socket and the input nodes keep draining.
pub const WAIT_SLICE_POLL_MS: i32 = 20;

// memfd and the seals. Spelled here rather than taken from libc, so a
// libc revision that has not caught up with this kernel cannot quietly
// turn a sealed surface into an unsealed one. Both calls are present on
// `5.4.70-v1.6.3-rm11x`: `/proc/kallsyms` carries `sys_memfd_create` and
// `memfd_fcntl`, read on the tablet on 16 September 2026.
const MFD_CLOEXEC: libc::c_uint = 0x0001;
const MFD_ALLOW_SEALING: libc::c_uint = 0x0002;
const F_ADD_SEALS: libc::c_int = 1033;
const F_GET_SEALS: libc::c_int = 1034;
const F_SEAL_SEAL: libc::c_int = 0x0001;
const F_SEAL_SHRINK: libc::c_int = 0x0002;
const F_SEAL_GROW: libc::c_int = 0x0004;
/// Not added by `Surface::create`; the seal test adds it to prove it
/// cannot be added, which is what `F_SEAL_SEAL` is there for.
pub const F_SEAL_FUTURE_WRITE: libc::c_int = 0x0010;

// ---------------------------------------------------------------------
// The wire
// ---------------------------------------------------------------------

/// What a client asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RequestKind {
    Attach = 1,
    Update = 2,
    Wait = 3,
    Detach = 4,
    Shot = 5,
}

impl RequestKind {
    fn from_byte(byte: u8) -> Option<Self> {
        Some(match byte {
            1 => RequestKind::Attach,
            2 => RequestKind::Update,
            3 => RequestKind::Wait,
            4 => RequestKind::Detach,
            5 => RequestKind::Shot,
            _ => return None,
        })
    }
}

/// What the owner answers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReplyKind {
    Attached = 1,
    Marker = 2,
    Done = 3,
    Busy = 4,
    NotNow = 5,
    Refused = 6,
    Fault = 7,
    Shot = 8,
}

impl ReplyKind {
    fn from_byte(byte: u8) -> Option<Self> {
        Some(match byte {
            1 => ReplyKind::Attached,
            2 => ReplyKind::Marker,
            3 => ReplyKind::Done,
            4 => ReplyKind::Busy,
            5 => ReplyKind::NotNow,
            6 => ReplyKind::Refused,
            7 => ReplyKind::Fault,
            8 => ReplyKind::Shot,
            _ => return None,
        })
    }
}

/// Bit 0 of a request's flags byte: this update drives the whole panel.
///
/// INFORMATIONAL, AND SAID SO HERE. The wire carries it because the
/// protocol defines it, and the client sets it from its own
/// `UPDATE_MODE_FULL`, but the server never reads it: `Display::update`
/// derives full from `mode_for(waveform, update_mode)` itself, which is
/// the one place that decision may be taken. The two agree today; a flag
/// nothing checks can drift from the mode it duplicates, so read the
/// mode and not the bit.
pub const REQUEST_FLAG_FULL: u8 = 1;
/// Bit 0 of a reply's flags byte: the shot was taken outside the quiet
/// window, so a claim is held and this frame could be torn.
pub const REPLY_FLAG_TORN: u8 = 1;

/// One request, 28 bytes on the wire.
///
/// ```text
///    0  u32  magic
///    4  u16  version
///    6  u8   kind     1 Attach, 2 Update, 3 Wait, 4 Detach, 5 Shot
///    7  u8   flags    bit 0 = full
///    8  u16  left     10 u16 top     12 u16 width    14 u16 height
///   16  u32  waveform
///   20  u32  mode
///   24  u32  marker   (Wait only; zero elsewhere)
/// ```
///
/// The rect fields are u16 because the panel is 1404 by 1872. `waveform`
/// and `mode` are the u32s the tree already speaks, so nothing is
/// translated on the wire.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Request {
    pub kind_byte: u8,
    pub flags: u8,
    pub left: u16,
    pub top: u16,
    pub width: u16,
    pub height: u16,
    pub waveform: u32,
    pub mode: u32,
    pub marker: u32,
}

impl Request {
    pub fn of(kind: RequestKind) -> Self {
        Self { kind_byte: kind as u8, ..Self::default() }
    }

    pub fn update(rect: MxcfbRect, waveform: u32, mode: u32, full: bool) -> Self {
        Self {
            kind_byte: RequestKind::Update as u8,
            flags: if full { REQUEST_FLAG_FULL } else { 0 },
            left: rect.left as u16,
            top: rect.top as u16,
            width: rect.width as u16,
            height: rect.height as u16,
            waveform,
            mode,
            marker: 0,
        }
    }

    pub fn wait(marker: u32) -> Self {
        Self { kind_byte: RequestKind::Wait as u8, marker, ..Self::default() }
    }

    pub fn kind(&self) -> Option<RequestKind> { RequestKind::from_byte(self.kind_byte) }

    pub fn full(&self) -> bool { self.flags & REQUEST_FLAG_FULL != 0 }

    pub fn rect(&self) -> MxcfbRect {
        MxcfbRect {
            left: self.left as u32,
            top: self.top as u32,
            width: self.width as u32,
            height: self.height as u32,
        }
    }

    pub fn encode(&self) -> [u8; REQUEST_BYTES] {
        let mut out = [0u8; REQUEST_BYTES];
        out[0..4].copy_from_slice(&INKHUB_DISPLAY_MAGIC.to_le_bytes());
        out[4..6].copy_from_slice(&DISPLAY_PROTOCOL_VERSION.to_le_bytes());
        out[6] = self.kind_byte;
        out[7] = self.flags;
        out[8..10].copy_from_slice(&self.left.to_le_bytes());
        out[10..12].copy_from_slice(&self.top.to_le_bytes());
        out[12..14].copy_from_slice(&self.width.to_le_bytes());
        out[14..16].copy_from_slice(&self.height.to_le_bytes());
        out[16..20].copy_from_slice(&self.waveform.to_le_bytes());
        out[20..24].copy_from_slice(&self.mode.to_le_bytes());
        out[24..28].copy_from_slice(&self.marker.to_le_bytes());
        out
    }

    /// Refuse rather than misread. A short frame, a trailing byte, a
    /// wrong magic, a wrong version and an unknown kind byte are each an
    /// error with the reason in it.
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() != REQUEST_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
                "a display request is {REQUEST_BYTES} bytes and this one is {}", bytes.len())));
        }
        check_header(bytes)?;
        let me = Self {
            kind_byte: bytes[6],
            flags: bytes[7],
            left: u16::from_le_bytes([bytes[8], bytes[9]]),
            top: u16::from_le_bytes([bytes[10], bytes[11]]),
            width: u16::from_le_bytes([bytes[12], bytes[13]]),
            height: u16::from_le_bytes([bytes[14], bytes[15]]),
            waveform: u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
            mode: u32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]),
            marker: u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]),
        };
        if me.kind().is_none() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
                "display request kind {} is not one this protocol has", me.kind_byte)));
        }
        Ok(me)
    }
}

/// One reply, 32 bytes on the wire.
///
/// ```text
///    0  u32  magic
///    4  u16  version
///    6  u8   kind     1 Attached, 2 Marker, 3 Done, 4 Busy, 5 NotNow,
///                     6 Refused, 7 Fault, 8 Shot
///    7  u8   flags    bit 0 = the shot was taken outside the quiet window
///    8  u32  marker, or the holder's pid for Busy, or the shot's bytes
///   12  u16  xres     14 u16 yres    16 u16 bpp      18 u16 line_length
///   20  u8   rotation 21 u8 reserved 22 u16 reserved
///   24  u32  surface_len
///   28  u32  reserved
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Reply {
    pub kind_byte: u8,
    pub flags: u8,
    pub value: u32,
    pub xres: u16,
    pub yres: u16,
    pub bpp: u16,
    pub line_length: u16,
    pub rotation: u8,
    pub surface_len: u32,
}

impl Reply {
    pub fn of(kind: ReplyKind) -> Self { Self { kind_byte: kind as u8, ..Self::default() } }

    pub fn valued(kind: ReplyKind, value: u32) -> Self {
        Self { kind_byte: kind as u8, value, ..Self::default() }
    }

    pub fn kind(&self) -> Option<ReplyKind> { ReplyKind::from_byte(self.kind_byte) }

    pub fn torn(&self) -> bool { self.flags & REPLY_FLAG_TORN != 0 }

    pub fn encode(&self) -> [u8; REPLY_BYTES] {
        let mut out = [0u8; REPLY_BYTES];
        out[0..4].copy_from_slice(&INKHUB_DISPLAY_MAGIC.to_le_bytes());
        out[4..6].copy_from_slice(&DISPLAY_PROTOCOL_VERSION.to_le_bytes());
        out[6] = self.kind_byte;
        out[7] = self.flags;
        out[8..12].copy_from_slice(&self.value.to_le_bytes());
        out[12..14].copy_from_slice(&self.xres.to_le_bytes());
        out[14..16].copy_from_slice(&self.yres.to_le_bytes());
        out[16..18].copy_from_slice(&self.bpp.to_le_bytes());
        out[18..20].copy_from_slice(&self.line_length.to_le_bytes());
        out[20] = self.rotation;
        out[24..28].copy_from_slice(&self.surface_len.to_le_bytes());
        out
    }

    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() != REPLY_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
                "a display reply is {REPLY_BYTES} bytes and this one is {}", bytes.len())));
        }
        check_header(bytes)?;
        let me = Self {
            kind_byte: bytes[6],
            flags: bytes[7],
            value: u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]),
            xres: u16::from_le_bytes([bytes[12], bytes[13]]),
            yres: u16::from_le_bytes([bytes[14], bytes[15]]),
            bpp: u16::from_le_bytes([bytes[16], bytes[17]]),
            line_length: u16::from_le_bytes([bytes[18], bytes[19]]),
            rotation: bytes[20],
            surface_len: u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]),
        };
        if me.kind().is_none() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
                "display reply kind {} is not one this protocol has", me.kind_byte)));
        }
        Ok(me)
    }
}

fn check_header(bytes: &[u8]) -> io::Result<()> {
    let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if magic != INKHUB_DISPLAY_MAGIC {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
            "display frame magic {magic:#010x} is not {INKHUB_DISPLAY_MAGIC:#010x}")));
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version != DISPLAY_PROTOCOL_VERSION {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
            "display protocol version {version} is not {DISPLAY_PROTOCOL_VERSION}; this binary \
             and the session that bound the socket are not the same build")));
    }
    Ok(())
}

/// What one update or one wait came to, from the client's side.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// The owner drove it, and this is the marker to wait on.
    Marker(u32),
    /// The owner refused the request itself: a waveform with no mapping,
    /// a rect off the panel, or a claim somebody else holds. Not a
    /// fault; the panel is still there.
    Refused,
    /// The panel is quiesced. The pixels were not passed to the crate.
    NotNow,
    /// The drive itself failed. The panel is parked and blanked and the
    /// session is on its way out.
    Fault,
}

/// What the owner's panel is doing, as a client or the session sees it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Running,
    Quiesced,
    Faulted,
}

// ---------------------------------------------------------------------
// The surface
// ---------------------------------------------------------------------

/// The panel image, as a sealed memfd mapped `MAP_SHARED`.
///
/// Not a file, because the session's `run/` directory is under `/home`,
/// which is ext4 on `/dev/mmcblk2p4`: a `MAP_SHARED` file there would
/// write dirty pages back to eMMC on every frame. Not unsealed, because
/// the descriptor keeps `MFD_ALLOW_SEALING` after it crosses the socket,
/// so without `F_SEAL_SEAL` a child could add `F_SEAL_FUTURE_WRITE` and
/// freeze the surface under the session. A child cannot truncate the
/// surface under the generator, and a SIGKILL leaves nothing behind to
/// clean up.
pub struct Surface {
    fd: OwnedFd,
    ptr: *mut u8,
    len: usize,
    /// What `F_ADD_SEALS` came to. `create` never gates on it (see
    /// below); the OWNER's boot path does, which is the one place the
    /// kernel under the call is known to be this board's.
    sealed: bool,
}

impl Surface {
    /// Create, size, seal and map. The seals are added and a refusal is
    /// said; THIS CALL NEVER GATES ON THEM, because under qemu-user the
    /// `fcntl` passthrough of `F_ADD_SEALS` is the emulator's and not
    /// this board's kernel. What the refusal is read by is
    /// [`Surface::is_sealed`], and the one caller that gates on it is the
    /// owner's boot path in `fb.rs`, which runs on the board and nowhere
    /// else: a kernel that would not seal fails the boot there, before
    /// the governor is held and before a pixel is driven.
    ///
    /// [`FAULT_VAR`] makes either leg fail on purpose, which is how
    /// bench step 2 is taken: the tablet's own kernel seals, so the only
    /// way to exercise the refusal on it is to ask for one.
    pub fn create(width: usize, height: usize) -> io::Result<Self> {
        let len = surface_len(width, height);
        let name = b"inkhub-panel\0";
        if bench_fault() == Some(BenchFault::Memfd) {
            say!("libra2-ui: display: {FAULT_VAR}=memfd: refusing the panel surface on purpose, \
                  before the timing controller is opened and before the governor is held");
            return Err(io::Error::new(io::ErrorKind::PermissionDenied,
                "the bench asked for memfd_create to fail"));
        }
        // SAFETY: a plain syscall with a NUL-terminated name and the two
        // flags this surface needs.
        let raw = unsafe {
            libc::syscall(libc::SYS_memfd_create, name.as_ptr() as *const libc::c_char,
                MFD_CLOEXEC | MFD_ALLOW_SEALING)
        };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the syscall returned a fresh descriptor we now own.
        let fd = unsafe { OwnedFd::from_raw_fd(raw as RawFd) };
        // SAFETY: sizing a descriptor this call just created.
        if unsafe { libc::ftruncate(fd.as_raw_fd(), len as libc::off_t) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // THE ERRNO IS ONLY READ WHERE A SYSCALL WAS ACTUALLY MADE. The
        // bench leg makes none, so `last_os_error()` there is whatever
        // an unrelated earlier call left behind, and a made-up errno in
        // the journal at gate 2 is noise the operator has to discount.
        let sealed = if bench_fault() == Some(BenchFault::Seals) {
            say!("libra2-ui: display: {FAULT_VAR}=seals: not sealing the panel surface on \
                  purpose, so the boot order's refusal can be read on this board's own kernel");
            false
        } else {
            // SAFETY: the fcntl surface of a memfd, with the three seals
            // the module header argues for.
            let outcome = unsafe {
                libc::fcntl(fd.as_raw_fd(), F_ADD_SEALS, F_SEAL_SHRINK | F_SEAL_GROW | F_SEAL_SEAL)
            };
            if outcome != 0 {
                say!("libra2-ui: display: the panel surface would not seal ({}); the length can \
                      still be moved under the generator on this kernel",
                    io::Error::last_os_error());
            }
            outcome == 0
        };
        let mut surface = Self::map(fd, len)?;
        surface.sealed = sealed;
        Ok(surface)
    }

    /// Map a memfd that arrived over the socket, after its length has
    /// been checked. The seals are what make that one check enough: the
    /// length cannot move afterwards, so it is never checked again.
    pub fn adopt(fd: OwnedFd, width: usize, height: usize) -> io::Result<Self> {
        let want = surface_len(width, height);
        let mut stat: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: fstat of a descriptor we own, into a zeroed struct.
        if unsafe { libc::fstat(fd.as_raw_fd(), &mut stat) } != 0 {
            return Err(io::Error::last_os_error());
        }
        if stat.st_size as u64 != want as u64 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
                "the panel surface is {} bytes and this client was told {width}x{height}, which \
                 is {want}; refusing to map it", stat.st_size)));
        }
        Self::map(fd, want)
    }

    fn map(fd: OwnedFd, len: usize) -> io::Result<Self> {
        // SAFETY: mapping exactly the length the descriptor was sized to.
        let ptr = unsafe {
            libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED, fd.as_raw_fd(), 0)
        };
        if ptr == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { fd, ptr: ptr as *mut u8, len, sealed: false })
    }

    pub fn ptr(&self) -> *mut u8 { self.ptr }
    pub fn len(&self) -> usize { self.len }
    pub fn is_empty(&self) -> bool { self.len == 0 }
    pub fn as_raw_fd(&self) -> RawFd { self.fd.as_raw_fd() }

    /// What the kernel says is sealed on this descriptor, or none when
    /// `F_GET_SEALS` is refused. Read by the seal test, which skips its
    /// assertions rather than deleting them when the kernel under the
    /// test process never applied them.
    /// Whether the three seals went on.
    ///
    /// False on a kernel that refused `F_ADD_SEALS`, and false when the
    /// bench asked for a refusal. The owner's boot path refuses on it;
    /// [`Surface::adopt`] does not, because a client never sees the
    /// `F_ADD_SEALS` call at all and the length it maps has already been
    /// checked.
    pub fn is_sealed(&self) -> bool { self.sealed }

    pub fn seals(&self) -> Option<libc::c_int> {
        // SAFETY: a read-only fcntl on a descriptor we own.
        let got = unsafe { libc::fcntl(self.fd.as_raw_fd(), F_GET_SEALS) };
        if got < 0 { None } else { Some(got) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: unmapping exactly what `map` mapped.
        unsafe { libc::munmap(self.ptr as *mut libc::c_void, self.len); }
        note_drop("surface");
    }
}

// ---------------------------------------------------------------------
// The seam
// ---------------------------------------------------------------------

/// What the owner drives the panel through.
///
/// Two methods and no callback, because the seam the session actually
/// has is its own poll: the server does not take a closure and does not
/// loop.
pub trait PanelSink {
    /// Drive one update, and return the marker to wait on.
    ///
    /// Two different failures come back from here and they must not be
    /// conflated: only `ErrorKind::TimedOut` is a drive fault. Every
    /// other kind is a refusal the owner carries on after.
    fn update(&self, rect: MxcfbRect, waveform: u32, mode: u32) -> io::Result<u32>;

    /// One non-blocking probe of "drained yet?". `Ok(false)` is a clean
    /// "not yet"; `Err` is a missed deadline, which is fatal.
    fn wait_slice(&self, slice: Duration) -> io::Result<bool>;

    /// True while the threads are stopped and the panel is blanked.
    fn is_quiesced(&self) -> bool;

    /// Take the clock now, without driving anything.
    ///
    /// The raise a drive takes is inside [`PanelSink::update`], which is
    /// the moment the frame is already rendered: the reader's software
    /// half - the levels, the widen, the composite and the blit, which
    /// is most of a page turn - has already run at whatever the board
    /// was at. This is the same raise taken earlier, when the finger
    /// lands, and it drives nothing at all.
    ///
    /// Idempotent, exactly as the adapter's `Governor::hold` is: a
    /// second finger inside the hold-over is not a second raise.
    fn hold(&self);

    /// How many times this session has taken the clock, and how many
    /// times it has given it back.
    ///
    /// THE ADAPTER IS THE AUTHORITY ON WHETHER THE CLOCK IS OURS, and
    /// the server needs to ask because a raise can happen where the
    /// server cannot see it: the open-time hold, a resume, and above all
    /// the session's OWN draw path, which goes through the framebuffer's
    /// tcon arm rather than through a client `Update`. `raises >
    /// restores` is "the clock is at performance and something has to
    /// bring it back".
    fn governor_counts(&self) -> (u32, u32);

    /// Put the board's own governor back if the hold-over has run out
    /// and nothing is in flight. True when it did.
    fn relax(&self, now: Instant) -> bool;

    /// Copy the panel's surface out, raw. `out` is exactly
    /// `surface_len(width, height)` bytes, 5,256,576 of them, two per
    /// pixel as the UI paints them, and this call does no arithmetic on
    /// them at all. The nibble the panel is driven to is the server's
    /// business, so the adapter and `TestPanel` agree by having nothing
    /// to agree about. A shorter or longer `out` is a panic in debug and
    /// a truncated copy in release; the server never passes one.
    fn read_surface(&self, out: &mut [u8]);
}

/// The adapter, as the owner's sink. The trait is local, so this impl is
/// legal here; the `swtcon` module is not linked without the feature, so
/// it is gated.
#[cfg(feature = "remarkable2")]
impl PanelSink for inkhub_platform_linux::swtcon::Display {
    fn update(&self, rect: MxcfbRect, waveform: u32, mode: u32) -> io::Result<u32> {
        inkhub_platform_linux::swtcon::Display::update(self, rect, waveform, mode)
    }
    fn wait_slice(&self, slice: Duration) -> io::Result<bool> {
        inkhub_platform_linux::swtcon::Display::wait_slice(self, slice)
    }
    fn is_quiesced(&self) -> bool {
        inkhub_platform_linux::swtcon::Display::is_quiesced(self)
    }
    fn hold(&self) {
        inkhub_platform_linux::swtcon::Display::hold_now(self)
    }
    fn governor_counts(&self) -> (u32, u32) {
        inkhub_platform_linux::swtcon::Display::governor(self).counts()
    }
    fn relax(&self, now: Instant) -> bool {
        inkhub_platform_linux::swtcon::Display::relax(self, now)
    }
    fn read_surface(&self, out: &mut [u8]) {
        inkhub_platform_linux::swtcon::Display::read_surface(self, out)
    }
}

#[cfg(feature = "paper-pure")]
impl PanelSink for inkhub_platform_linux::paper_pure::Display {
    fn update(&self, rect: MxcfbRect, waveform: u32, mode: u32) -> io::Result<u32> { self.update(rect, waveform, mode) }
    fn wait_slice(&self, slice: Duration) -> io::Result<bool> { self.wait_slice(slice) }
    fn is_quiesced(&self) -> bool { self.is_quiesced() }
    fn hold(&self) { self.hold_now(); }
    fn governor_counts(&self) -> (u32, u32) { self.governor_counts() }
    fn relax(&self, now: Instant) -> bool { self.relax(now) }
    fn read_surface(&self, out: &mut [u8]) { self.read_surface(out); }
}

// ---------------------------------------------------------------------
// The clock
// ---------------------------------------------------------------------

/// Where the server reads "now".
///
/// Injected in tests rather than slept through, because
/// `tools/platform-test.sh` runs the armv7 tests under emulation and an
/// elapsed-time assertion there measures qemu.
#[doc(hidden)]
#[derive(Clone)]
pub enum Clock {
    Real,
    Injected(Rc<Cell<Instant>>),
}

impl Clock {
    fn now(&self) -> Instant {
        match self {
            Clock::Real => Instant::now(),
            Clock::Injected(cell) => cell.get(),
        }
    }
}

// ---------------------------------------------------------------------
// Where an Update's milliseconds went, on this side of the socket
// ---------------------------------------------------------------------

/// The four stamps of one client `Update`, in the order they happen.
///
/// # What this is for
///
/// The reader's own turn line prices a page turn in five spans, and on the
/// bench of 18 September the last of them - `owner`, which is the reader's
/// `Update` going out and its reply coming back - was 94 to 107 ms of a
/// 148 ms fused turn, on every turn, flash or not. Nobody knew what was in
/// it. The reader cannot see inside it: from there it is one blocking call.
/// These are the stamps this side can take.
///
/// # The zero, and the one number that is not on it
///
/// [`UpdateSpans::hold`], [`UpdateSpans::submit`] and [`UpdateSpans::reply`]
/// are measured from the moment the Update frame came off the socket, which is
/// what the line says. [`UpdateSpans::received`] cannot be: it is that moment
/// itself, so it is measured from the start of the pump pass instead and says
/// how much of this pass ran before the frame was taken.
///
/// # And what none of them can see
///
/// The wait BEFORE the pass: the client writes its frame, and the owner's poll
/// returns whenever the session's own loop gets to it. That gap is inside the
/// reader's `owner` span and outside every stamp here, so it is what is left
/// when `reply` is subtracted from the reader's own number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpdateSpans {
    /// How far into the pump's pass the frame came off the socket.
    pub received: Duration,
    /// When `PanelSink::update` was ENTERED, which on the reMarkable 2 is
    /// where the adapter takes the governor hold: it is that call's first act
    /// (`inkhub-platform-linux/src/swtcon.rs`'s `Display::update`). The
    /// adapter exposes no split of its own, so the hold and the crate's submit
    /// are one span here and this is where it starts.
    pub hold: Duration,
    /// When it returned, the marker in hand: the governor hold, the crate's
    /// `submit` and the copy `build_msg_buffer` makes inside it.
    pub submit: Duration,
    /// When the `Marker` reply was written, which is the barrier the child
    /// waits on and the end of everything this process does for the frame.
    pub reply: Duration,
}

impl UpdateSpans {
    /// The line's own shape: four names in the order the work happens,
    /// milliseconds, truncated as the reader's turn line truncates.
    pub fn tail(&self) -> String {
        format!(
            "owner: received {}, hold {}, submit {}, reply {}",
            self.received.as_millis(),
            self.hold.as_millis(),
            self.submit.as_millis(),
            self.reply.as_millis(),
        )
    }
}

// ---------------------------------------------------------------------
// The client
// ---------------------------------------------------------------------

/// The child's end: a socket, a mapping, and nothing else.
pub struct Client {
    stream: UnixStream,
    xres: usize,
    yres: usize,
    line_length: usize,
    surface_len: usize,
    /// Set the first time a reply could not be read whole.
    ///
    /// THE PAIRING IS THE WHOLE PROTOCOL. One request, one reply, in
    /// order, on one connection: that is what makes the reply the copy
    /// barrier. A reply that was written by the owner and never read by
    /// us is still in the socket, so the NEXT reply this connection
    /// reads answers the request before it, for ever, silently, and
    /// `ask` would map an old `Done` onto a new `Update` as
    /// `Verdict::Marker(request.marker)`, which is 0. The barrier would
    /// be gone with nothing said. `recv_reply_with_fd` resumes through
    /// `Interrupted`, so the reachable case is the socket's own 35 s
    /// timeout; either way the connection is finished and says so.
    poisoned: Cell<bool>,
}

impl Client {
    /// Connect, attach, and receive the surface. Refuses on any of four
    /// counts BEFORE it maps anything: a version that is not
    /// [`DISPLAY_PROTOCOL_VERSION`], a geometry that is not the one the
    /// caller's own profile reports, a memfd whose `fstat` length is not
    /// [`surface_len`] for that geometry, and a `line_length` in the
    /// reply that is not [`surface_line_length`] of the width. That
    /// fourth one is there because `line_length` has two sources and
    /// would otherwise have no check: the reply carries one and the
    /// client sets the other.
    pub fn connect(path: &Path, width: usize, height: usize) -> io::Result<(Self, Surface)> {
        let stream = UnixStream::connect(path)?;
        set_reply_timeout(&stream, CLIENT_REPLY_TIMEOUT)?;
        (&stream).write_all(&Request::of(RequestKind::Attach).encode())?;
        let (reply, fd) = recv_reply_with_fd(&stream)?;
        let Some(fd) = fd else {
            return Err(io::Error::new(io::ErrorKind::InvalidData,
                "the display owner answered an Attach with no surface descriptor"));
        };
        if reply.kind() != Some(ReplyKind::Attached) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
                "the display owner answered an Attach with {:?}", reply.kind())));
        }
        if reply.xres as usize != width || reply.yres as usize != height {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
                "the display owner is driving {}x{} and this binary's profile says {width}x{height}; \
                 refusing to map it", reply.xres, reply.yres)));
        }
        if reply.line_length as usize != surface_line_length(width) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
                "the display owner named a stride of {} bytes where {width} pixels at \
                 {SURFACE_BYTES_PER_PIXEL} bytes each is {}", reply.line_length,
                surface_line_length(width))));
        }
        if reply.surface_len as usize != surface_len(width, height) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
                "the display owner named a surface of {} bytes where {width}x{height} is {}",
                reply.surface_len, surface_len(width, height))));
        }
        let surface = Surface::adopt(fd, width, height)?;
        Ok((Self {
            stream,
            xres: width,
            yres: height,
            line_length: surface_line_length(width),
            surface_len: surface_len(width, height),
            poisoned: Cell::new(false),
        }, surface))
    }

    pub fn xres(&self) -> usize { self.xres }
    pub fn yres(&self) -> usize { self.yres }
    pub fn line_length(&self) -> usize { self.line_length }
    pub fn surface_len(&self) -> usize { self.surface_len }

    /// Ask for one update and wait for the reply, which is the barrier.
    pub fn update(&self, rect: MxcfbRect, waveform: u32, mode: u32, full: bool)
        -> io::Result<Verdict> {
        self.ask(Request::update(rect, waveform, mode, full))
    }

    /// Ask for the completion of one update.
    pub fn wait(&self, marker: u32) -> io::Result<Verdict> {
        self.ask(Request::wait(marker))
    }

    /// True once a reply was lost, after which this connection answers
    /// nothing. See [`Client::poisoned`].
    pub fn is_poisoned(&self) -> bool { self.poisoned.get() }

    fn ask(&self, request: Request) -> io::Result<Verdict> {
        if self.poisoned.get() {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe,
                "this connection lost a reply, so no later reply can be paired with the request \
                 it answers; it refuses every frame rather than reporting one it cannot vouch \
                 for"));
        }
        if let Err(e) = (&self.stream).write_all(&request.encode()) {
            self.poisoned.set(true);
            return Err(e);
        }
        let (reply, _) = match recv_reply_with_fd(&self.stream) {
            Ok(pair) => pair,
            Err(e) => {
                // FAIL LOUD AND STAY FAILED. Carrying on here is what
                // loses the barrier: the reply is still in the socket
                // and every later one answers the request before it.
                self.poisoned.set(true);
                say!("libra2-ui: display: a reply was lost ({e}); this connection can no longer \
                      pair a reply with the request it answers, so it refuses every later frame. \
                      This frame is in the surface and NOT on the glass.");
                return Err(e);
            }
        };
        Ok(match reply.kind() {
            Some(ReplyKind::Marker) => Verdict::Marker(reply.value),
            Some(ReplyKind::Done) => Verdict::Marker(request.marker),
            Some(ReplyKind::NotNow) => Verdict::NotNow,
            Some(ReplyKind::Fault) => Verdict::Fault,
            // The holder's pid is in the reply and nowhere else, and a
            // second claim on one surface is the one failure where that
            // pid is the whole diagnostic. It is said here before the
            // verdict collapses to a refusal.
            Some(ReplyKind::Busy) => {
                say!("libra2-ui: display: the claim is held by pid {}, so this update was \
                      refused. This frame is in the surface and NOT on the glass.", reply.value);
                Verdict::Refused
            }
            _ => Verdict::Refused,
        })
    }
}

impl Drop for Client {
    fn drop(&mut self) { note_drop("client"); }
}

/// Ask the owner for a screenshot of its own surface, on a connection
/// that attaches to nothing.
///
/// A shot is a read of the session's own surface into the session's own
/// file, so there is nothing for this client to be attached to: it never
/// takes the claim and it is never answered `Busy`.
pub fn shot(path: &Path) -> io::Result<Reply> {
    let stream = UnixStream::connect(path)?;
    set_reply_timeout(&stream, CLIENT_REPLY_TIMEOUT)?;
    (&stream).write_all(&Request::of(RequestKind::Shot).encode())?;
    let (reply, _) = recv_reply_with_fd(&stream)?;
    Ok(reply)
}

fn set_reply_timeout(stream: &UnixStream, timeout: Duration) -> io::Result<()> {
    stream.set_read_timeout(Some(timeout))
}

// ---------------------------------------------------------------------
// Descriptor passing
// ---------------------------------------------------------------------

fn send_reply_with_fd(stream: &UnixStream, reply: &Reply, fd: Option<RawFd>) -> io::Result<()> {
    let bytes = reply.encode();
    let Some(fd) = fd else {
        return (&*stream).write_all(&bytes);
    };
    let mut iov = libc::iovec {
        iov_base: bytes.as_ptr() as *mut libc::c_void,
        iov_len: bytes.len(),
    };
    let space = unsafe { libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as libc::c_uint) } as usize;
    let mut control = vec![0u8; space];
    // SAFETY: a msghdr built over one iovec and one control buffer, both
    // of which outlive the call, with one descriptor in the cmsg.
    let sent = unsafe {
        let mut msg: libc::msghdr = std::mem::zeroed();
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = control.as_mut_ptr() as *mut libc::c_void;
        msg.msg_controllen = space as _;
        let cmsg = libc::CMSG_FIRSTHDR(&msg);
        (*cmsg).cmsg_level = libc::SOL_SOCKET;
        (*cmsg).cmsg_type = libc::SCM_RIGHTS;
        (*cmsg).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<RawFd>() as libc::c_uint) as _;
        std::ptr::copy_nonoverlapping(&fd, libc::CMSG_DATA(cmsg) as *mut RawFd, 1);
        libc::sendmsg(stream.as_raw_fd(), &msg, 0)
    };
    if sent < 0 {
        return Err(io::Error::last_os_error());
    }
    if sent as usize != bytes.len() {
        return Err(io::Error::new(io::ErrorKind::WriteZero, format!(
            "a display reply went out in {sent} bytes of {}", bytes.len())));
    }
    Ok(())
}

fn recv_reply_with_fd(stream: &UnixStream) -> io::Result<(Reply, Option<OwnedFd>)> {
    let mut bytes = [0u8; REPLY_BYTES];
    let mut got = 0usize;
    let mut received: Option<OwnedFd> = None;
    while got < REPLY_BYTES {
        let mut iov = libc::iovec {
            iov_base: bytes[got..].as_mut_ptr() as *mut libc::c_void,
            iov_len: REPLY_BYTES - got,
        };
        let space = unsafe { libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as libc::c_uint) } as usize;
        let mut control = vec![0u8; space];
        // SAFETY: a msghdr over one iovec and one control buffer, both of
        // which outlive the call. MSG_CMSG_CLOEXEC so a descriptor that
        // arrives here does not survive the child's own exec.
        let (read, fd) = unsafe {
            let mut msg: libc::msghdr = std::mem::zeroed();
            msg.msg_iov = &mut iov;
            msg.msg_iovlen = 1;
            msg.msg_control = control.as_mut_ptr() as *mut libc::c_void;
            msg.msg_controllen = space as _;
            let read = libc::recvmsg(stream.as_raw_fd(), &mut msg, libc::MSG_CMSG_CLOEXEC);
            let mut fd = None;
            let mut cmsg = libc::CMSG_FIRSTHDR(&msg);
            while !cmsg.is_null() {
                if (*cmsg).cmsg_level == libc::SOL_SOCKET && (*cmsg).cmsg_type == libc::SCM_RIGHTS {
                    let mut raw: RawFd = -1;
                    std::ptr::copy_nonoverlapping(libc::CMSG_DATA(cmsg) as *const RawFd, &mut raw, 1);
                    if raw >= 0 { fd = Some(OwnedFd::from_raw_fd(raw)); }
                }
                cmsg = libc::CMSG_NXTHDR(&msg, cmsg);
            }
            (read, fd)
        };
        if fd.is_some() { received = fd; }
        if read < 0 {
            let error = io::Error::last_os_error();
            // EINTR IS NOT A FAILURE HERE, AND IT IS NOT RARE ON THIS
            // BOARD. The socket carries SO_RCVTIMEO
            // ([`CLIENT_REPLY_TIMEOUT`]), and signal(7) is explicit that
            // a recvmsg on a socket with a receive timeout is never
            // restarted after a handled signal, SA_RESTART or not. Every
            // signal the session sends a child is installed WITHOUT
            // SA_RESTART on purpose (`libra2-ui/src/appsleep.rs`
            // SIGUSR1 and SIGUSR2, "Interrupt input polling so even an
            // idle app hands over promptly"; the reader's own handlers
            // say the same), so a power press landing inside a frame
            // arrives here. Returning would leave the 32 byte reply
            // unread in the socket and every later request on this
            // connection would be answered by the previous request's
            // reply: the barrier would be gone, silently and for the
            // life of the connection. So the read resumes at `got`,
            // which is also why a partial frame is not lost.
            if error.kind() == io::ErrorKind::Interrupted { continue; }
            return Err(error);
        }
        if read == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof,
                "the display owner closed the connection before it answered"));
        }
        got += read as usize;
    }
    Ok((Reply::decode(&bytes)?, received))
}

fn peer_pid(stream: &UnixStream) -> u32 {
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: a getsockopt into a zeroed ucred of the size we named.
    let got = unsafe {
        libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED,
            &mut cred as *mut libc::ucred as *mut libc::c_void, &mut len)
    };
    if got != 0 { 0 } else { cred.pid as u32 }
}

// ---------------------------------------------------------------------
// The server
// ---------------------------------------------------------------------

/// What one pump did. Informational: nothing branches on it, and no loop
/// in this round may take a fatal or a control path out of it. The
/// session's decisions come from where they come from today:
/// `panel_fault_seen()`, `try_wait` and `stop::requested()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub accepted: usize,
    pub requests: usize,
    pub closed: usize,
    pub updates: usize,
    pub shots: usize,
    pub waits_answered: usize,
    pub relaxed: bool,
}

struct Conn {
    id: u64,
    stream: UnixStream,
    pid: u32,
    buffer: Vec<u8>,
    attached: bool,
}

struct Claim {
    id: u64,
    pid: u32,
}

struct PendingShot {
    id: u64,
    due: Instant,
    /// True when a claim was held when the shot arrived, so the file may
    /// be written outside the quiet window.
    under_claim: bool,
}

/// The owner's end: the listener, the claim, and the pump.
pub struct Server {
    listener: UnixListener,
    path: PathBuf,
    sink: Rc<dyn PanelSink>,
    surface_fd: OwnedFd,
    width: usize,
    height: usize,
    shot_path: PathBuf,
    clock: Clock,
    next_id: u64,
    conns: Vec<Conn>,
    claim: Option<Claim>,
    faulted: bool,
    pending_wait: Option<(u64, u32)>,
    pending_shot: Option<PendingShot>,
    hold_pending: bool,
    relax_at: Instant,
    /// The four stamps of the last `Update` this server drove, for the test
    /// that holds their arithmetic. The journal is where they are read on the
    /// tablet; nothing in the session asks for them.
    last_update: Option<UpdateSpans>,
}

impl Server {
    /// Bind the listener, mode 0600.
    ///
    /// The mode of a bound unix socket is not portable through umask
    /// alone, so the umask is set around the bind AND an explicit
    /// `fchmod` follows it. A stale inode is unlinked first: there is
    /// nothing to clean up after a kill because `/run` is tmpfs, but a
    /// reboot is not the only way a session ends.
    pub fn bind(path: &Path, sink: Rc<dyn PanelSink>, surface: &Surface,
        width: usize, height: usize) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        match std::fs::remove_file(path) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
        // SAFETY: two plain libc calls; the umask is put straight back.
        let previous = unsafe { libc::umask(0o177) };
        let listener = UnixListener::bind(path);
        unsafe { libc::umask(previous); }
        let listener = listener?;
        listener.set_nonblocking(true)?;
        let name = std::ffi::CString::new(path.as_os_str().as_encoded_bytes().to_vec())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
        // SAFETY: chmod of a path this call just bound.
        if unsafe { libc::chmod(name.as_ptr(), 0o600) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let surface_fd = surface.fd.try_clone()?;
        let clock = Clock::Real;
        let now = clock.now();
        Ok(Self {
            listener,
            path: path.to_path_buf(),
            sink,
            surface_fd,
            width,
            height,
            shot_path: PathBuf::from(SHOT_PATH),
            clock,
            next_id: 1,
            conns: Vec::new(),
            claim: None,
            faulted: false,
            pending_wait: None,
            pending_shot: None,
            hold_pending: false,
            relax_at: now + governor_hold_over(),
            last_update: None,
        })
    }

    /// Read the server's clock from a cell a test moves by hand.
    #[doc(hidden)]
    pub fn inject_clock(&mut self, clock: Rc<Cell<Instant>>) {
        self.relax_at = clock.get() + governor_hold_over();
        self.clock = Clock::Injected(clock);
    }

    /// Write the screenshot somewhere other than [`SHOT_PATH`].
    #[doc(hidden)]
    pub fn shot_path_for_test(&mut self, path: PathBuf) { self.shot_path = path; }

    /// The four stamps of the last `Update` this server drove.
    #[doc(hidden)]
    pub fn last_update_spans(&self) -> Option<UpdateSpans> { self.last_update }

    /// Say that the clock is held, so the poll bound brings the relax up.
    ///
    /// The open-time hold is taken inside `Display::open_over`, before
    /// this server exists, and the raise inside a granted `Update` is
    /// seen here; this is how the first of those two reaches the bound.
    pub fn note_governor_hold(&mut self) {
        self.hold_pending = true;
        self.relax_at = self.clock.now() + governor_hold_over();
    }

    /// Take the clock because a finger has landed, and arm the relax
    /// that will give it back.
    ///
    /// The raise a drive takes happens inside `Update`, by which time
    /// the child has already rendered its frame at whatever the board
    /// was running at. The session opens the touch node beside whichever
    /// child owns the panel and calls this on a finger down, so the
    /// child's software half - the levels, the widen, the composite and
    /// the blit, which is most of a page turn - runs at 1.2 GHz.
    ///
    /// It drives nothing and it changes no protocol: a hold is this
    /// process writing one sysfs file, and the child never hears of it.
    /// The adapter's hold is idempotent, so a second finger inside the
    /// hold-over is not a second raise; the bound is re-armed either way
    /// because the pump is what actually gives the clock back.
    pub fn hold_for_touch(&mut self) {
        if self.faulted || crate::fb::panel_fault_seen() {
            // ONCE FAULTED THE SINK IS NEVER CALLED AGAIN, which is the
            // pump's own rule and applies to a raise as much as a drive.
            return;
        }
        self.sink.hold();
        self.hold_pending = true;
        self.relax_at = self.clock.now() + governor_hold_over();
    }

    /// Arm the relax whenever the adapter says the clock is ours and
    /// nothing is armed to bring it back.
    ///
    /// THE THIRD DOOR. `hold_pending` was set in two places, the granted
    /// `Update` and [`Server::note_governor_hold`], and there is a third
    /// way the clock goes up: the session's OWN draw path - the Home
    /// repaint after a child exits, a Settings repaint, the splash, the
    /// PIN gate - reaches the adapter through the framebuffer's tcon arm
    /// and raises the governor there, where this server never sees it.
    /// With nothing armed, `wait_ms` dropped the governor term, the loop
    /// blocked in `poll(-1)` and nothing ever ran the relax: the bench
    /// of 17 September 2026 read `scaling_governor` still at
    /// `performance`, with the previous value still written down, four
    /// minutes and fifteen seconds after the last frame at Home.
    ///
    /// So the counts are the authority and this is asked on every pump.
    /// It only ever ARMS: a bound already armed is left where it is, or
    /// a raise-and-pump pair would push the deadline forward for ever.
    fn note_raises(&mut self, now: Instant) {
        let (raises, restores) = self.sink.governor_counts();
        if raises > restores && !self.hold_pending {
            self.hold_pending = true;
            self.relax_at = now + governor_hold_over();
        }
    }

    pub fn path(&self) -> &Path { &self.path }
    pub fn shot_path(&self) -> &Path { &self.shot_path }
    pub fn width(&self) -> usize { self.width }
    pub fn height(&self) -> usize { self.height }

    /// The descriptors the session's own poll has to carry. Rebuilt on
    /// every pass, because the set changes as clients connect and close.
    pub fn fds(&self) -> Vec<RawFd> {
        let mut out = Vec::with_capacity(self.conns.len() + 1);
        out.push(self.listener.as_raw_fd());
        out.extend(self.conns.iter().map(|c| c.stream.as_raw_fd()));
        out
    }

    /// Who holds the right to drive, if anybody.
    pub fn claim_pid(&self) -> Option<u32> { self.claim.as_ref().map(|c| c.pid) }

    /// The panel's state, as a client would be told it.
    ///
    /// `Faulted` is the server's own flag OR `fb::panel_fault_seen()`,
    /// not the flag alone: the session's own drive path does not go
    /// through the sink, so a fault the session took on its own frame
    /// would otherwise leave the server still willing to call the
    /// adapter.
    pub fn phase(&self) -> Phase {
        if self.faulted || crate::fb::panel_fault_seen() {
            Phase::Faulted
        } else if self.sink.is_quiesced() {
            Phase::Quiesced
        } else {
            Phase::Running
        }
    }

    /// The longest the caller may block in `poll()` before pumping
    /// again. THE SMALLEST OF THE ONES THAT APPLY, and the list is
    /// exhaustive:
    ///
    /// - 20, while a client `Wait` is outstanding: the pump's own probe
    ///   is `Duration::ZERO`, so this is where the 20 ms is actually
    ///   spent, in the session's poll, where input keeps draining;
    /// - the milliseconds left on [`SHOT_QUIET_WAIT_MS`], while a shot
    ///   is pending, without which a shot of a still page never has its
    ///   bound come up;
    /// - the milliseconds left on [`GOVERNOR_HOLD_OVER`], while a hold
    ///   is outstanding;
    /// - -1, when the server has nothing pending at all.
    ///
    /// -1 means "as long as you like", and -1 loses to every other value
    /// rather than winning the min.
    pub fn wait_ms(&self) -> i32 {
        let now = self.clock.now();
        let mut best = -1;
        if self.pending_wait.is_some() {
            best = smaller(best, WAIT_SLICE_POLL_MS);
        }
        if let Some(shot) = &self.pending_shot {
            best = smaller(best, ms_left(now, shot.due));
        }
        // AND THE ADAPTER'S OWN COUNTS, so no loop can sleep for ever
        // with the clock at `performance` whichever door the raise came
        // through. `hold_pending` is this server's arming and the counts
        // are the board's truth; when they disagree the bound comes up
        // at once and the next pump arms it properly. See
        // [`Server::note_raises`].
        let (raises, restores) = self.sink.governor_counts();
        if self.hold_pending || raises > restores {
            best = smaller(best, ms_left(now, self.relax_at));
        }
        best
    }

    /// Non-blocking. Accepts, reads what is readable, runs at most one
    /// `wait_slice(Duration::ZERO)` for an outstanding client `Wait`,
    /// serves a pending `Shot` whose bound has come up, and runs one
    /// relax check. Never blocks, never calls back into the caller.
    ///
    /// There are exactly two exceptions and both are named. The first is
    /// the fault path: the crate's own flush enters a two second wait
    /// for `is_blanked` once the runtime has aborted
    /// (`vendor/swtcon/src/runtime.rs:1537` to `:1545`), so a probe can
    /// block the pump for up to two seconds there. It is harmless, it
    /// happens once, and it is said here so nobody measures it and files
    /// a bug.
    ///
    /// The second is the screenshot. [`Server::take_shot`] allocates the
    /// whole surface, copies 5,256,576 bytes out of it and writes a
    /// 2.63 MB PGM, synchronously, inside this call. With a claim held
    /// that work lands between the drive's copy returning and the
    /// `Marker` reply going out, so it is added straight to the child's
    /// frame latency. It is operator-initiated and once per screenshot,
    /// so it is named rather than moved: nobody should measure a page
    /// turn taken during a screenshot and file a bug for it either.
    ///
    /// An `Err` is the panel fault path and nothing else. A client's
    /// misbehaviour is a `Refused` on the wire and not the session's
    /// business.
    pub fn pump(&mut self) -> io::Result<Progress> {
        let now = self.clock.now();
        let mut progress = Progress::default();
        let mut fault: Option<io::Error> = None;

        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(true)?;
                    let id = self.next_id;
                    self.next_id += 1;
                    let pid = peer_pid(&stream);
                    self.conns.push(Conn { id, stream, pid, buffer: Vec::new(), attached: false });
                    progress.accepted += 1;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }

        let ids: Vec<u64> = self.conns.iter().map(|c| c.id).collect();
        for id in ids {
            loop {
                match self.take_frame(id) {
                    FrameRead::None => break,
                    FrameRead::Closed => {
                        self.close(id);
                        progress.closed += 1;
                        break;
                    }
                    FrameRead::Frame(bytes) => {
                        progress.requests += 1;
                        // WHEN THE FRAME CAME OFF THE SOCKET, which is the
                        // zero of the Update line's own stamps. Taken here
                        // rather than in `serve_update` because by there the
                        // decode has already happened.
                        let read = self.clock.now();
                        match Request::decode(&bytes) {
                            Ok(request) => {
                                if let Err(e) = self.serve(id, request, now, read, &mut progress) {
                                    if fault.is_none() { fault = Some(e); }
                                }
                            }
                            Err(e) => {
                                say!("libra2-ui: display: a client sent a frame this owner cannot \
                                      read ({e}); refusing it and keeping the connection");
                                let _ = self.answer(id, &Reply::of(ReplyKind::Refused), None);
                            }
                        }
                    }
                }
            }
        }

        // ONCE FAULTED THE SINK IS NEVER CALLED AGAIN, and both of these
        // are sink calls: on an aborted runtime the crate's own flush
        // enters its two second wait for `is_blanked`, and this pump runs
        // every 20 ms inside `cancel_child`'s five second grace. Three of
        // those against five seconds is the whole grace gone.
        let quiet = !self.faulted && !crate::fb::panel_fault_seen();
        if fault.is_none() && quiet {
            if let Err(e) = self.probe_wait(&mut progress) {
                fault = Some(e);
            }
        }
        if fault.is_none() && quiet && !self.faulted {
            if let Err(e) = self.serve_due_shot(now, &mut progress) {
                fault = Some(e);
            }
        }
        // ONCE FAULTED THE SINK IS NEVER CALLED AGAIN, and the relax is a
        // sink call like any other: on an aborted runtime the crate's own
        // flush enters its two second wait for `is_blanked`, and
        // `cancel_child`'s grace loop pumps every 20 ms on the way out.
        // The restore itself is not lost, because the governor's Drop
        // and the unit's ExecStopPost both put the clock back.
        // AND `hold_pending` IS A TERM HERE, so the relax and the poll
        // bound read from one fact. `wait_ms()` folds the governor in
        // only while a hold is outstanding; without the same term the
        // pump called `sink.relax` on every pass past `relax_at` with
        // the server believing nothing was held. The adapter
        // short-circuits on `hold_over_elapsed`, so nothing was written,
        // but the two disagreed about when a hold exists.
        // AND THE THIRD DOOR IS ASKED ABOUT HERE, once a pass, before
        // the relax is considered: a raise the session took on its own
        // frame arms the bound here or nowhere.
        if !self.faulted && !crate::fb::panel_fault_seen() {
            self.note_raises(now);
        }
        if fault.is_none() && !self.faulted && !crate::fb::panel_fault_seen()
            && self.hold_pending && now >= self.relax_at {
            progress.relaxed = self.sink.relax(now);
            self.relax_at = now + governor_hold_over();
            // A RELAX THE ADAPTER REFUSED LEAVES THE CLOCK WHERE IT IS,
            // so the bound stays armed and this comes back one hold-over
            // later. Clearing it either way was a hole: `wait_ms()` would
            // drop the governor term, the child loop would block in
            // poll(-1) with the clock still at performance, and gate 13
            // would read that as the deliverable doing nothing.
            self.hold_pending &= !progress.relaxed;
            // AND THE ADAPTER HAS THE LAST WORD. `relaxed` is what the
            // relax RETURNED; the counts are whether the clock is
            // actually back. A relax that answered true and left
            // `performance` in the file - a second raise between the
            // probe and the write, a write that took only some of the
            // policies - would otherwise disarm the only thing that
            // comes back for it.
            let (raises, restores) = self.sink.governor_counts();
            if raises > restores {
                self.hold_pending = true;
            }
        }

        match fault {
            Some(e) => Err(e),
            None => Ok(progress),
        }
    }

    // -- the connections ------------------------------------------------

    fn index_of(&self, id: u64) -> Option<usize> {
        self.conns.iter().position(|c| c.id == id)
    }

    fn take_frame(&mut self, id: u64) -> FrameRead {
        let Some(index) = self.index_of(id) else { return FrameRead::None };
        loop {
            if self.conns[index].buffer.len() >= REQUEST_BYTES {
                let rest = self.conns[index].buffer.split_off(REQUEST_BYTES);
                let frame = std::mem::replace(&mut self.conns[index].buffer, rest);
                let mut bytes = [0u8; REQUEST_BYTES];
                bytes.copy_from_slice(&frame);
                return FrameRead::Frame(bytes);
            }
            let mut chunk = [0u8; REQUEST_BYTES * 4];
            match self.conns[index].stream.read(&mut chunk) {
                Ok(0) => return FrameRead::Closed,
                Ok(n) => self.conns[index].buffer.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return FrameRead::None,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return FrameRead::Closed,
            }
        }
    }

    fn close(&mut self, id: u64) {
        if let Some(index) = self.index_of(id) {
            self.conns.remove(index);
        }
        if self.claim.as_ref().is_some_and(|c| c.id == id) {
            let pid = self.claim.take().map(|c| c.pid).unwrap_or(0);
            say!("libra2-ui: display: the claim held by pid {pid} was released when its socket \
                  closed");
        }
        if self.pending_wait.is_some_and(|(w, _)| w == id) {
            self.pending_wait = None;
        }
        if self.pending_shot.as_ref().is_some_and(|s| s.id == id) {
            self.pending_shot = None;
        }
    }

    fn answer(&mut self, id: u64, reply: &Reply, fd: Option<RawFd>) -> io::Result<()> {
        let Some(index) = self.index_of(id) else { return Ok(()) };
        let result = send_reply_with_fd(&self.conns[index].stream, reply, fd);
        if let Err(e) = &result {
            say!("libra2-ui: display: a reply could not be written to the client on this \
                  connection ({e}); dropping it");
            self.close(id);
        }
        result
    }

    // -- the requests ---------------------------------------------------

    fn serve(&mut self, id: u64, request: Request, now: Instant, read: Instant,
        progress: &mut Progress) -> io::Result<()> {
        let Some(kind) = request.kind() else { return Ok(()) };
        // Once faulted the sink is never called again and every later
        // request is answered Fault.
        if self.phase() == Phase::Faulted {
            let _ = self.answer(id, &Reply::of(ReplyKind::Fault), None);
            return Ok(());
        }
        match kind {
            RequestKind::Attach => self.serve_attach(id),
            RequestKind::Update => self.serve_update(id, request, now, read, progress),
            RequestKind::Wait => self.serve_wait(id, request),
            RequestKind::Detach => {
                if self.claim.as_ref().is_some_and(|c| c.id == id) {
                    self.claim = None;
                }
                let _ = self.answer(id, &Reply::of(ReplyKind::Done), None);
                Ok(())
            }
            RequestKind::Shot => self.serve_shot(id, now, progress),
        }
    }

    fn serve_attach(&mut self, id: u64) -> io::Result<()> {
        let reply = Reply {
            kind_byte: ReplyKind::Attached as u8,
            flags: 0,
            value: 0,
            xres: self.width as u16,
            yres: self.height as u16,
            bpp: (SURFACE_BYTES_PER_PIXEL * 8) as u16,
            line_length: surface_line_length(self.width) as u16,
            rotation: 0,
            surface_len: surface_len(self.width, self.height) as u32,
        };
        let fd = self.surface_fd.as_raw_fd();
        let _ = self.answer(id, &reply, Some(fd));
        if let Some(index) = self.index_of(id) {
            self.conns[index].attached = true;
        }
        Ok(())
    }

    fn serve_update(&mut self, id: u64, request: Request, now: Instant, read: Instant,
        progress: &mut Progress) -> io::Result<()> {
        if self.sink.is_quiesced() {
            // Never passed to the crate: an enqueue into a stopped
            // runtime is the thirty seconds of dead glass the sleep path
            // records.
            let _ = self.answer(id, &Reply::of(ReplyKind::NotNow), None);
            return Ok(());
        }
        match &self.claim {
            Some(claim) if claim.id != id => {
                let pid = claim.pid;
                let _ = self.answer(id, &Reply::valued(ReplyKind::Busy, pid), None);
                return Ok(());
            }
            Some(_) => (),
            None => {
                let pid = self.index_of(id).map(|i| self.conns[i].pid).unwrap_or(0);
                say!("libra2-ui: display: the claim was taken by pid {pid}");
                self.claim = Some(Claim { id, pid });
            }
        }
        let sink = self.sink.clone();
        // THE STAMP BEFORE THE DRIVE. The adapter's own first act inside this
        // call is the governor hold, so this is where the hold begins as well
        // as where the call does; the adapter exposes no split of its own and
        // this side does not invent one.
        let entered = self.clock.now();
        let driven = if bench_fault() == Some(BenchFault::Drive) {
            say!("libra2-ui: display: {FAULT_VAR}=drive: failing this drive on purpose, as a \
                  missed deadline would. The panel was not asked for anything.");
            Err(io::Error::new(io::ErrorKind::TimedOut, "the bench asked for a drive fault"))
        } else {
            sink.update(request.rect(), request.waveform, request.mode)
        };
        let returned = self.clock.now();
        match driven {
            Ok(marker) => {
                progress.updates += 1;
                // The raise happened inside that call, so the poll bound
                // brings the relax up.
                self.hold_pending = true;
                self.relax_at = now + governor_hold_over();
                // The one instant the child is blocked and cannot be
                // writing pixels: after the drive's copy has returned
                // and before the Marker reply goes back.
                if self.pending_shot.as_ref().is_some_and(|s| s.id != id) {
                    self.take_shot(false, progress);
                }
                let _ = self.answer(id, &Reply::valued(ReplyKind::Marker, marker), None);
                // WHERE THIS UPDATE'S MILLISECONDS WENT, in the shape of the
                // reader's own turn line and for the same reason: the reader's
                // `owner` span is 94 to 107 ms of every page turn and this
                // side is the only one that can say what is inside it. One
                // line per Update that reached the panel; a refusal and a
                // fault say their own lines above and are not stamped.
                let spans = UpdateSpans {
                    received: read.saturating_duration_since(now),
                    hold: entered.saturating_duration_since(read),
                    submit: returned.saturating_duration_since(read),
                    reply: self.clock.now().saturating_duration_since(read),
                };
                self.last_update = Some(spans);
                say!("libra2-ui: display: {} (ms, and the last three are since the frame \
                      was read)", spans.tail());
                Ok(())
            }
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                self.faulted = true;
                crate::fb::note_panel_fault();
                say!("libra2-ui: display: the drive failed ({e}). The panel is parked and \
                      blanked; the session ends so stock can come back.");
                let _ = self.answer(id, &Reply::of(ReplyKind::Fault), None);
                Err(e)
            }
            Err(e) => {
                say!("libra2-ui: display: the software TCON refused {},{} {}x{} (waveform {}, \
                      mode {}): {e}. This frame is in the surface and NOT on the glass.",
                    request.left, request.top, request.width, request.height,
                    request.waveform, request.mode);
                let _ = self.answer(id, &Reply::of(ReplyKind::Refused), None);
                Ok(())
            }
        }
    }

    fn serve_wait(&mut self, id: u64, request: Request) -> io::Result<()> {
        if self.sink.is_quiesced() {
            let _ = self.answer(id, &Reply::of(ReplyKind::NotNow), None);
            return Ok(());
        }
        // ONE SLOT, SO A SECOND CONNECTION MAY NOT DISPLACE THE FIRST.
        // A stray Wait used to overwrite the claim holder's, and the
        // holder was then never answered: it blocked to
        // CLIENT_REPLY_TIMEOUT, 35 s, with a page half drawn. The
        // round's answer to a stray client everywhere else is a refusal,
        // and this was the one request kind with no such arm. A second
        // connection is an ordinary shape here: any binary that links
        // libra2-ui reaches this socket, and the shot client connects
        // while a child holds the claim every time the operator takes a
        // screenshot.
        if let Some(claim) = &self.claim {
            if claim.id != id {
                let pid = claim.pid;
                say!("libra2-ui: display: a wait arrived from a connection that does not hold \
                      the claim (pid {pid} holds it); refusing it rather than displacing the \
                      holder's own");
                let _ = self.answer(id, &Reply::valued(ReplyKind::Busy, pid), None);
                return Ok(());
            }
        }
        if self.pending_wait.is_some_and(|(holder, _)| holder != id) {
            say!("libra2-ui: display: a second wait arrived while another connection's is \
                  outstanding; refusing it rather than displacing that one");
            let _ = self.answer(id, &Reply::of(ReplyKind::Refused), None);
            return Ok(());
        }
        self.pending_wait = Some((id, request.marker));
        Ok(())
    }

    fn probe_wait(&mut self, progress: &mut Progress) -> io::Result<()> {
        let Some((id, marker)) = self.pending_wait else { return Ok(()) };
        let sink = self.sink.clone();
        match sink.wait_slice(Duration::ZERO) {
            Ok(true) => {
                self.pending_wait = None;
                progress.waits_answered += 1;
                let _ = self.answer(id, &Reply::valued(ReplyKind::Done, marker), None);
                Ok(())
            }
            Ok(false) => Ok(()),
            Err(e) => {
                self.pending_wait = None;
                self.faulted = true;
                crate::fb::note_panel_fault();
                say!("libra2-ui: display: the panel missed a deadline while a client waited \
                      ({e}). The panel is parked and blanked.");
                let _ = self.answer(id, &Reply::of(ReplyKind::Fault), None);
                Err(e)
            }
        }
    }

    // -- the screenshot -------------------------------------------------

    fn serve_shot(&mut self, id: u64, now: Instant, progress: &mut Progress) -> io::Result<()> {
        if self.sink.is_quiesced() {
            // A flush on a quiesced runtime returns true, so the idle
            // probe would say "go ahead" and the shot would be taken off
            // a surface the panel is parked and blanked over. The whole
            // contract of this file is that it is what the glass was
            // shown, and a shot of a panel showing nothing is the one
            // case where that is false.
            let _ = self.answer(id, &Reply::of(ReplyKind::NotNow), None);
            return Ok(());
        }
        // ONE SLOT HERE TOO, for the reason `serve_wait` has one. A
        // second Shot used to overwrite the first, and the first
        // connection was then never answered: `remarkable-session
        // --shot` blocked to CLIENT_REPLY_TIMEOUT, 35 s, with no line
        // anywhere saying why. Two shots inside the 400 ms quiet window
        // is `tools/remarkable2-screenshot.sh` run twice at once, which
        // is an operator's slip and not a client's misbehaviour, so it
        // costs the second one an arm and not the first one its reply.
        if self.pending_shot.is_some() {
            say!("libra2-ui: display: a screenshot arrived while one was still waiting for its \
                  quiet window; refusing it rather than displacing the one already pending");
            let _ = self.answer(id, &Reply::of(ReplyKind::Refused), None);
            return Ok(());
        }
        let held_by_another = self.claim.as_ref().is_some_and(|c| c.id != id);
        self.pending_shot = Some(PendingShot {
            id,
            due: now + Duration::from_millis(SHOT_QUIET_WAIT_MS),
            under_claim: held_by_another,
        });
        if !held_by_another {
            // With no claim the session is the only painter and its own
            // draw is synchronous, so any point in the pump will do; a
            // shot the claim holder asked for is inside a quiet window
            // of its own making, because the holder is blocked on this
            // request.
            self.take_shot(false, progress);
        }
        Ok(())
    }

    fn serve_due_shot(&mut self, now: Instant, progress: &mut Progress) -> io::Result<()> {
        let Some(shot) = &self.pending_shot else { return Ok(()) };
        if now < shot.due { return Ok(()); }
        // The claim holder sent nothing inside the quiet window. Take it
        // anyway if the runtime is idle, and say on the wire that it was
        // taken outside the window.
        let sink = self.sink.clone();
        match sink.wait_slice(Duration::ZERO) {
            Ok(true) => {
                let torn = shot.under_claim;
                self.take_shot(torn, progress);
                Ok(())
            }
            Ok(false) => {
                // A drive is in flight; the reply to it will serve this.
                if let Some(pending) = self.pending_shot.as_mut() {
                    pending.due = now + Duration::from_millis(SHOT_QUIET_WAIT_MS);
                }
                Ok(())
            }
            Err(e) => {
                // THE SAME THREE LINES `probe_wait` USES, and for the
                // same reason: this probe is the only thing looking at
                // the panel when a reader is sitting on a page, so a
                // detector abort seen here was going unnoticed until the
                // next drive, with the shot client blocked to its 35 s
                // timeout and no fault anywhere.
                let id = self.pending_shot.take().map(|s| s.id);
                self.faulted = true;
                crate::fb::note_panel_fault();
                say!("libra2-ui: display: the panel missed a deadline while a screenshot was \
                      pending ({e}). The panel is parked and blanked.");
                if let Some(id) = id {
                    let _ = self.answer(id, &Reply::of(ReplyKind::Fault), None);
                }
                Err(e)
            }
        }
    }

    fn take_shot(&mut self, torn: bool, progress: &mut Progress) {
        let Some(shot) = self.pending_shot.take() else { return };
        let mut raw = vec![0u8; surface_len(self.width, self.height)];
        self.sink.read_surface(&mut raw);
        let bytes = match write_pgm(&self.shot_path, self.width, self.height, &raw) {
            Ok(bytes) => bytes,
            Err(e) => {
                say!("libra2-ui: display: the screenshot could not be written to {} ({e})",
                    self.shot_path.display());
                let _ = self.answer(shot.id, &Reply::of(ReplyKind::Refused), None);
                return;
            }
        };
        progress.shots += 1;
        let mut reply = Reply::valued(ReplyKind::Shot, bytes as u32);
        if torn { reply.flags |= REPLY_FLAG_TORN; }
        let _ = self.answer(shot.id, &reply, None);
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // The owner's half of the field order, recorded the same way the
        // client's two are: the listener and any live claim have to go
        // before the TCON parks and blanks, and the TCON before the
        // mapping it was reading is unmapped.
        note_drop("server");
        let _ = std::fs::remove_file(&self.path);
    }
}

enum FrameRead {
    Frame([u8; REQUEST_BYTES]),
    None,
    Closed,
}

fn smaller(current: i32, candidate: i32) -> i32 {
    if current < 0 { candidate } else if candidate < 0 { current } else { current.min(candidate) }
}

fn ms_left(now: Instant, due: Instant) -> i32 {
    if now >= due { return 0; }
    due.saturating_duration_since(now).as_millis().min(i32::MAX as u128) as i32
}

/// Write the surface out as a binary PGM, one byte a pixel.
///
/// The byte is the nibble the panel is actually driven to,
/// `(((px & 0xff) >> 1) & 0xf) * 17`, which is the crate's own wire read
/// (`vendor/swtcon/src/swtcon.rs:740`). So the file is what the glass was
/// shown and not what the renderer produced: sixteen levels, honestly.
pub fn write_pgm(path: &Path, width: usize, height: usize, raw: &[u8]) -> io::Result<usize> {
    let want = surface_len(width, height);
    if raw.len() != want {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!(
            "a shot of {width}x{height} is {want} bytes and this one is {}", raw.len())));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let header = format!("P5\n{width} {height}\n255\n");
    let mut out = Vec::with_capacity(header.len() + width * height);
    out.extend_from_slice(header.as_bytes());
    for pair in raw.chunks_exact(SURFACE_BYTES_PER_PIXEL) {
        let pixel = u16::from_le_bytes([pair[0], pair[1]]);
        out.push(((((pixel & 0xff) >> 1) & 0xf) as u8) * 17);
    }
    let mut file = std::fs::File::create(path)?;
    file.write_all(&out)?;
    Ok(out.len())
}

// ---------------------------------------------------------------------
// The recording fake sink
// ---------------------------------------------------------------------

enum TestMemory {
    Owned(RefCell<Vec<u8>>),
    Borrowed { ptr: *mut u8, len: usize },
}

/// A sink that records what it was asked for and drives nothing.
///
/// `pub` and beside the trait rather than inside `mod tests`, because
/// the session's own tests live in `libra2-launcher`'s example target, a
/// different crate, and a `#[cfg(test)]` type here is invisible to it.
/// One `pub` type with a hidden doc costs a few hundred bytes in every
/// binary that links `libra2-ui` and is the only way both crates can
/// reach the same fake.
#[doc(hidden)]
pub struct TestPanel {
    memory: TestMemory,
    updates: RefCell<Vec<(MxcfbRect, u32, u32)>>,
    update_errors: RefCell<VecDeque<io::ErrorKind>>,
    wait_answers: RefCell<VecDeque<io::Result<bool>>>,
    wait_slices: RefCell<Vec<Duration>>,
    quiesced: Cell<bool>,
    relax_answer: Cell<bool>,
    relaxes: RefCell<Vec<Instant>>,
    reads: Cell<usize>,
    marker: Cell<u32>,
    during_update: RefCell<Option<Box<dyn Fn()>>>,
    seen_at_update: RefCell<Vec<u8>>,
    /// THE GOVERNOR, MODELLED RATHER THAN COUNTED. The adapter's
    /// `Governor::hold` is idempotent and its `relax` gives the clock
    /// back, so a stand-in that counted every call would say two raises
    /// where the board takes one. `held` is the state, `raises` counts
    /// the transitions into it and `restores` the transitions out, which
    /// is exactly what `Governor::counts` reports.
    held: Cell<bool>,
    raises: Cell<u32>,
    restores: Cell<u32>,
    holds: Cell<u32>,
}

#[doc(hidden)]
impl TestPanel {
    /// A panel over its own memory, for a test with no shared surface.
    pub fn new(len: usize) -> Self {
        Self::with(TestMemory::Owned(RefCell::new(vec![0u8; len])))
    }

    /// A panel over the mapping the server was given, which is what the
    /// adapter is.
    ///
    /// # Safety
    ///
    /// `ptr` must stay valid for `len` bytes for the life of this panel.
    pub unsafe fn over(ptr: *mut u8, len: usize) -> Self {
        Self::with(TestMemory::Borrowed { ptr, len })
    }

    fn with(memory: TestMemory) -> Self {
        Self {
            memory,
            updates: RefCell::new(Vec::new()),
            update_errors: RefCell::new(VecDeque::new()),
            wait_answers: RefCell::new(VecDeque::new()),
            wait_slices: RefCell::new(Vec::new()),
            quiesced: Cell::new(false),
            relax_answer: Cell::new(true),
            relaxes: RefCell::new(Vec::new()),
            reads: Cell::new(0),
            marker: Cell::new(0),
            during_update: RefCell::new(None),
            seen_at_update: RefCell::new(Vec::new()),
            held: Cell::new(false),
            raises: Cell::new(0),
            restores: Cell::new(0),
            holds: Cell::new(0),
        }
    }

    /// The transition into `performance`, which is the only thing the
    /// board counts as a raise.
    fn raise(&self) {
        if !self.held.replace(true) {
            self.raises.set(self.raises.get() + 1);
        }
    }

    pub fn push_update_error(&self, kind: io::ErrorKind) {
        self.update_errors.borrow_mut().push_back(kind);
    }
    pub fn push_wait(&self, answer: io::Result<bool>) {
        self.wait_answers.borrow_mut().push_back(answer);
    }
    pub fn set_quiesced(&self, value: bool) { self.quiesced.set(value); }
    pub fn set_relax(&self, value: bool) { self.relax_answer.set(value); }
    pub fn during_update(&self, f: Box<dyn Fn()>) { *self.during_update.borrow_mut() = Some(f); }

    pub fn updates(&self) -> Vec<(MxcfbRect, u32, u32)> { self.updates.borrow().clone() }
    pub fn wait_slices(&self) -> Vec<Duration> { self.wait_slices.borrow().clone() }
    pub fn relaxes(&self) -> Vec<Instant> { self.relaxes.borrow().clone() }
    /// Raises and restores, as `Governor::counts` reports them.
    pub fn governor(&self) -> (u32, u32) { (self.raises.get(), self.restores.get()) }
    /// How many times `hold` was CALLED, which is not how many raises it
    /// made: the second finger inside a hold-over calls and does not
    /// raise, and both facts are worth a test.
    pub fn holds(&self) -> u32 { self.holds.get() }
    pub fn reads(&self) -> usize { self.reads.get() }
    /// The bytes the panel copied out of the surface at the last update.
    pub fn seen_at_update(&self) -> Vec<u8> { self.seen_at_update.borrow().clone() }

    pub fn len(&self) -> usize {
        match &self.memory {
            TestMemory::Owned(v) => v.borrow().len(),
            TestMemory::Borrowed { len, .. } => *len,
        }
    }
    pub fn is_empty(&self) -> bool { self.len() == 0 }

    pub fn with_bytes<R>(&self, f: impl FnOnce(&[u8]) -> R) -> R {
        match &self.memory {
            TestMemory::Owned(v) => f(&v.borrow()),
            // SAFETY: the constructor's own contract.
            TestMemory::Borrowed { ptr, len } =>
                f(unsafe { std::slice::from_raw_parts(*ptr, *len) }),
        }
    }

    pub fn with_bytes_mut<R>(&self, f: impl FnOnce(&mut [u8]) -> R) -> R {
        match &self.memory {
            TestMemory::Owned(v) => f(&mut v.borrow_mut()),
            // SAFETY: the constructor's own contract.
            TestMemory::Borrowed { ptr, len } =>
                f(unsafe { std::slice::from_raw_parts_mut(*ptr, *len) }),
        }
    }
}

impl PanelSink for TestPanel {
    fn update(&self, rect: MxcfbRect, waveform: u32, mode: u32) -> io::Result<u32> {
        if let Some(kind) = self.update_errors.borrow_mut().pop_front() {
            return Err(io::Error::new(kind, "the test panel was told to refuse this update"));
        }
        // The adapter raises the clock as the first act of a drive, so
        // the stand-in does too: a session-side draw is a drive that the
        // server never sees, and this is what makes that visible.
        self.raise();
        self.updates.borrow_mut().push((rect, waveform, mode));
        // The copy the crate makes inside submit, before anything is
        // queued: this is the barrier the reply stands for.
        let copy = self.with_bytes(|bytes| bytes.to_vec());
        *self.seen_at_update.borrow_mut() = copy;
        if let Some(f) = self.during_update.borrow().as_ref() { f(); }
        let marker = self.marker.get().wrapping_add(1).max(1);
        self.marker.set(marker);
        Ok(marker)
    }

    fn wait_slice(&self, slice: Duration) -> io::Result<bool> {
        self.wait_slices.borrow_mut().push(slice);
        match self.wait_answers.borrow_mut().pop_front() {
            Some(answer) => answer,
            None => Ok(true),
        }
    }

    fn is_quiesced(&self) -> bool { self.quiesced.get() }

    fn hold(&self) {
        self.holds.set(self.holds.get() + 1);
        self.raise();
    }

    fn governor_counts(&self) -> (u32, u32) { self.governor() }

    fn relax(&self, now: Instant) -> bool {
        self.relaxes.borrow_mut().push(now);
        let answer = self.relax_answer.get();
        // `Governor::relax` answers true only when the write that puts
        // the board's own governor back actually went through, so a true
        // here is a restore and a false leaves the clock where it is.
        if answer && self.held.replace(false) {
            self.restores.set(self.restores.get() + 1);
        }
        answer
    }

    fn read_surface(&self, out: &mut [u8]) {
        self.reads.set(self.reads.get() + 1);
        self.with_bytes(|bytes| {
            let n = out.len().min(bytes.len());
            out[..n].copy_from_slice(&bytes[..n]);
        });
    }
}

// ---------------------------------------------------------------------
// The drop recorder
// ---------------------------------------------------------------------

#[cfg(test)]
thread_local! {
    static DROPPED: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn note_drop(what: &'static str) {
    DROPPED.with(|d| d.borrow_mut().push(what));
}

#[cfg(not(test))]
fn note_drop(_what: &'static str) {}

/// What has been dropped in this thread since the last `take_drops`.
#[cfg(test)]
pub(crate) fn take_drops() -> Vec<&'static str> {
    DROPPED.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

// --------------------------------------------------------------------- tests
//
// Every one of these runs with no feature, on the device triple under the
// emulator, the seal test excepted (see the module header and the round's
// own spec). None of them calls `require_supported()`: `Surface::create`,
// `Client::connect` and `Server::bind` take the geometry as arguments,
// so they stand up in the container as they are.
//
// AND NONE OF THEM USES A THREAD FOR THE SERVER. The pump is
// non-blocking by contract, so a fake child writes its request into the
// socket buffer, the test pumps once, and the reply is already there to
// be read. That is deterministic under an emulator in a way a pair of
// threads is not. The one exception is
// `a_client_of_another_version_refuses_to_map`, where the thing under
// test is the blocking client and the test itself is the fake owner.

#[cfg(test)]
mod tests {
    use super::*;

    /// A small panel, so the tests move kilobytes rather than megabytes.
    const W: usize = 16;
    const H: usize = 8;

    fn dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("inkhub-display-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn socket(name: &str) -> PathBuf { dir().join(format!("{name}.sock")) }
    fn shot_file(name: &str) -> PathBuf { dir().join(format!("{name}.pgm")) }

    struct Stand {
        server: Server,
        panel: Rc<TestPanel>,
        _surface: Surface,
        path: PathBuf,
    }

    fn stand(name: &str) -> Stand {
        let surface = Surface::create(W, H).expect("create the surface");
        // SAFETY: the surface is kept in the Stand, which outlives the panel.
        let panel = Rc::new(unsafe { TestPanel::over(surface.ptr(), surface.len()) });
        let path = socket(name);
        let sink: Rc<dyn PanelSink> = panel.clone();
        let mut server = Server::bind(&path, sink, &surface, W, H).expect("bind");
        server.shot_path_for_test(shot_file(name));
        let _ = std::fs::remove_file(shot_file(name));
        Stand { server, panel, _surface: surface, path }
    }

    /// A child, spoken by hand. It never blocks: it writes into the
    /// socket buffer, the test pumps, and the reply is waiting.
    struct Fake { stream: UnixStream }

    impl Fake {
        fn connect(path: &Path) -> Self {
            Self { stream: UnixStream::connect(path).expect("connect") }
        }
        fn send(&self, request: Request) {
            (&self.stream).write_all(&request.encode()).expect("send");
        }
        fn readable(&self) -> bool {
            let mut poll = libc::pollfd {
                fd: self.stream.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: a zero-timeout poll of one descriptor we own.
            unsafe { libc::poll(&mut poll, 1, 0) == 1 }
        }
        fn recv(&self) -> Reply {
            assert!(self.readable(), "the owner answered nothing");
            recv_reply_with_fd(&self.stream).expect("recv").0
        }
        fn recv_with_fd(&self) -> (Reply, Option<OwnedFd>) {
            assert!(self.readable(), "the owner answered nothing");
            recv_reply_with_fd(&self.stream).expect("recv")
        }
        fn pid(&self) -> u32 { std::process::id() }
    }

    fn a_rect() -> MxcfbRect { MxcfbRect { left: 0, top: 0, width: 4, height: 4 } }

    #[test]
    fn every_frame_encodes_and_decodes_to_itself() {
        let cases = [
            Request::of(RequestKind::Attach),
            Request::of(RequestKind::Detach),
            Request::of(RequestKind::Shot),
            Request::wait(u32::MAX),
            Request::update(MxcfbRect { left: 1403, top: 1871, width: 1, height: 1 }, 4, 1, true),
            Request::update(MxcfbRect { left: 0, top: 0, width: 1404, height: 1872 }, 257, 0, false),
        ];
        for case in cases {
            assert_eq!(Request::decode(&case.encode()).expect("round trip"), case, "{case:?}");
        }
        assert!(Request::update(a_rect(), 4, 1, true).full());
        assert!(!Request::update(a_rect(), 4, 0, false).full());

        let replies = [
            Reply { kind_byte: ReplyKind::Attached as u8, flags: 0, value: 0, xres: 1404,
                yres: 1872, bpp: 16, line_length: 2808, rotation: 0, surface_len: 5_256_576 },
            Reply::valued(ReplyKind::Marker, u32::MAX),
            Reply::valued(ReplyKind::Busy, 310),
            Reply { kind_byte: ReplyKind::Shot as u8, flags: REPLY_FLAG_TORN,
                value: 2_628_301, ..Reply::default() },
            Reply::of(ReplyKind::NotNow),
            Reply::of(ReplyKind::Refused),
            Reply::of(ReplyKind::Fault),
            Reply::of(ReplyKind::Done),
        ];
        for case in replies {
            assert_eq!(Reply::decode(&case.encode()).expect("round trip"), case, "{case:?}");
        }
        assert!(Reply { kind_byte: ReplyKind::Shot as u8, flags: REPLY_FLAG_TORN,
            ..Reply::default() }.torn());

        // And every way a frame can be wrong is refused rather than misread.
        let good = Request::of(RequestKind::Attach).encode();
        assert!(Request::decode(&good[..REQUEST_BYTES - 1]).is_err(), "a short frame");
        let mut long = good.to_vec();
        long.push(0);
        assert!(Request::decode(&long).is_err(), "a trailing byte");
        let mut wrong_kind = good;
        wrong_kind[6] = 9;
        assert!(Request::decode(&wrong_kind).is_err(), "an unknown kind");
        let mut wrong_magic = good;
        wrong_magic[0] ^= 0xff;
        assert!(Request::decode(&wrong_magic).is_err(), "a wrong magic");
        let mut wrong_version = good;
        wrong_version[4] = wrong_version[4].wrapping_add(1);
        assert!(Request::decode(&wrong_version).is_err(), "a wrong version");
        let reply = Reply::of(ReplyKind::Done).encode();
        assert!(Reply::decode(&reply[..REPLY_BYTES - 1]).is_err());
        let mut reply_kind = reply;
        reply_kind[6] = 200;
        assert!(Reply::decode(&reply_kind).is_err());
    }

    #[cfg(feature = "remarkable2")]
    #[test]
    fn the_geometry_matches_the_adapter() {
        use inkhub_platform_linux::swtcon;
        let display = crate::platform::REMARKABLE2.display;
        assert_eq!(display.width as usize, swtcon::PANEL_WIDTH);
        assert_eq!(display.height as usize, swtcon::PANEL_HEIGHT);
        assert_eq!(SURFACE_BYTES_PER_PIXEL, swtcon::SURFACE_BYTES_PER_PIXEL);
        assert_eq!(surface_line_length(display.width as usize), swtcon::SURFACE_LINE_LENGTH);
    }

    #[cfg(feature = "remarkable2")]
    #[test]
    fn the_hold_over_matches_the_adapter() {
        // The other constant this module and the adapter both need and
        // neither can take from the other: the poll bound is the
        // server's and the restore is the adapter's. The VARIABLE has to
        // match as well, or the bench would shorten one of them and hold
        // the clock with nothing to bring the relax up.
        assert_eq!(GOVERNOR_HOLD_OVER, inkhub_platform_linux::swtcon::GOVERNOR_HOLD_OVER);
        assert_eq!(GOVERNOR_HOLD_OVER_SESSION,
            inkhub_platform_linux::swtcon::GOVERNOR_HOLD_OVER_SESSION);
        assert_eq!(GOVERNOR_HOLD_OVER_VAR, inkhub_platform_linux::swtcon::GOVERNOR_HOLD_OVER_VAR);
        assert_eq!(governor_hold_over(), inkhub_platform_linux::swtcon::governor_hold_over());
        // And the two readings of the variable agree value for value,
        // the session-long hold included.
        for value in ["0", "2000", "1", "86400000", "86400001", "18446744073709551615",
                      " 0 ", "x", "", "-1"] {
            assert_eq!(parse_hold_over(value),
                inkhub_platform_linux::swtcon::parse_hold_over(value), "{value:?}");
        }
    }

    #[test]
    fn the_default_hold_over_is_the_refresh_and_zero_is_the_session() {
        // THE SITTING MOVED THIS. It was a day, which is round 1's
        // session-long hold spelled as a number; the sitting of
        // 17 September 2026 passed and two seconds is what ships.
        assert_eq!(GOVERNOR_HOLD_OVER, Duration::from_millis(2_000));
        assert_eq!(parse_hold_over("2000"), Some(GOVERNOR_HOLD_OVER));
        // Zero is the bench's way back and is a value rather than a
        // refusal: it used to be the one number the parse rejected.
        assert_eq!(parse_hold_over("0"), Some(GOVERNOR_HOLD_OVER_SESSION));
        assert_eq!(GOVERNOR_HOLD_OVER_SESSION, Duration::from_secs(86_400));
        assert_ne!(GOVERNOR_HOLD_OVER, GOVERNOR_HOLD_OVER_SESSION);
        // Anything that is not a number of milliseconds is refused and
        // the default stands, and so is anything longer than the
        // session-long hold: the hold-over is added to an Instant, and a
        // digit too many at the bench would panic at the first hold
        // rather than measure anything.
        assert_eq!(parse_hold_over("86400000"), Some(GOVERNOR_HOLD_OVER_SESSION));
        for value in ["", " ", "x", "2s", "-1", "2000ms", "1.5", "86400001",
                      "18446744073709551615"] {
            assert_eq!(parse_hold_over(value), None, "{value:?}");
        }
        // Duration::MAX would have been the obvious spelling of "never"
        // and it panics: this value is added to an Instant in three
        // places (bind, note_governor_hold and the pump) and
        // `Instant + Duration` overflows. It is also a poll bound, so it
        // has to fit the i32 `ms_left` clamps to.
        let now = Instant::now();
        assert_eq!(ms_left(now, now + GOVERNOR_HOLD_OVER), 2_000);
        assert_eq!(ms_left(now, now + GOVERNOR_HOLD_OVER_SESSION), 86_400_000);
        assert!(GOVERNOR_HOLD_OVER_SESSION.as_millis() < i32::MAX as u128);
    }

    #[test]
    fn a_client_of_another_version_refuses_to_map() {
        // The four refusals, driven by handing the real client an
        // Attached that is wrong in each way in turn. The test is the
        // fake owner, so the client is the thing in the thread, and
        // nothing but a Result crosses back.
        let cases: [(u16, u16, u16, u16, u32, &str); 4] = [
            (DISPLAY_PROTOCOL_VERSION + 1, W as u16, H as u16, surface_line_length(W) as u16,
                surface_len(W, H) as u32, "version"),
            (DISPLAY_PROTOCOL_VERSION, W as u16 + 1, H as u16, surface_line_length(W) as u16,
                surface_len(W, H) as u32, "geometry"),
            (DISPLAY_PROTOCOL_VERSION, W as u16, H as u16, surface_line_length(W) as u16 + 2,
                surface_len(W, H) as u32, "stride"),
            (DISPLAY_PROTOCOL_VERSION, W as u16, H as u16, surface_line_length(W) as u16,
                surface_len(W, H) as u32 + 2, "length"),
        ];
        for (index, (version, xres, yres, stride, len, what)) in cases.into_iter().enumerate() {
            let path = socket(&format!("version-{index}"));
            let _ = std::fs::remove_file(&path);
            let listener = UnixListener::bind(&path).unwrap();
            let surface = Surface::create(W, H).unwrap();
            let joined = std::thread::spawn({
                let path = path.clone();
                move || Client::connect(&path, W, H).map(|_| ())
            });
            let (stream, _) = listener.accept().unwrap();
            let mut request = [0u8; REQUEST_BYTES];
            (&stream).read_exact(&mut request).unwrap();
            let mut bytes = Reply {
                kind_byte: ReplyKind::Attached as u8, flags: 0, value: 0,
                xres, yres, bpp: 16, line_length: stride, rotation: 0, surface_len: len,
            }.encode();
            bytes[4..6].copy_from_slice(&version.to_le_bytes());
            send_raw_with_fd(&stream, &bytes, surface.as_raw_fd());
            let result = joined.join().unwrap();
            assert!(result.is_err(), "a wrong {what} must be refused before anything is mapped");
            let _ = std::fs::remove_file(&path);
        }
    }

    #[test]
    fn a_lost_reply_poisons_the_connection_rather_than_pairing_the_next_one_wrong() {
        // THE PAIRING IS THE BARRIER. One request, one reply, in order:
        // a reply that was written and never read leaves every later one
        // answering the request before it, for ever, and `ask` would
        // read an old `Done` as this `Update`'s marker, which is 0. The
        // copy barrier would be gone with nothing said anywhere. The
        // EINTR retry closes the reachable half of that; this closes the
        // rest of it, by refusing to carry on at all.
        let path = socket("poisoned");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let surface = Surface::create(W, H).unwrap();
        let joined = std::thread::spawn({
            let path = path.clone();
            move || {
                let (client, _mapped) = Client::connect(&path, W, H).expect("attached");
                let first = client.update(a_rect(), 4, 1, false)
                    .expect_err("the owner went away without answering");
                let poisoned = client.is_poisoned();
                let second = client.update(a_rect(), 4, 1, false)
                    .expect_err("and nothing after it is answered either");
                (first.to_string(), poisoned, second.kind(), second.to_string())
            }
        });
        let (stream, _) = listener.accept().unwrap();
        let mut request = [0u8; REQUEST_BYTES];
        (&stream).read_exact(&mut request).unwrap();
        send_raw_with_fd(&stream, &Reply {
            kind_byte: ReplyKind::Attached as u8, flags: 0, value: 0,
            xres: W as u16, yres: H as u16, bpp: 16,
            line_length: surface_line_length(W) as u16, rotation: 0,
            surface_len: surface_len(W, H) as u32,
        }.encode(), surface.as_raw_fd());
        // Read the Update and answer nothing, then close: a session
        // killed with a frame in flight is exactly this shape to a child.
        let _ = (&stream).read_exact(&mut request);
        drop(stream);

        let (first, poisoned, kind, second) = joined.join().unwrap();
        assert!(poisoned, "the first lost reply poisons it: {first}");
        assert_eq!(kind, io::ErrorKind::BrokenPipe);
        assert!(second.contains("lost a reply"),
            "and it says why rather than reporting a frame it cannot vouch for: {second}");
        let _ = std::fs::remove_file(&path);
    }

    /// The fake owner's half of the test above: raw bytes, because a
    /// wrong version cannot be put back through `Reply::encode`.
    fn send_raw_with_fd(stream: &UnixStream, bytes: &[u8], fd: RawFd) {
        let mut iov = libc::iovec {
            iov_base: bytes.as_ptr() as *mut libc::c_void, iov_len: bytes.len() };
        // SAFETY: one iovec and one control buffer, both alive for the call.
        let space = unsafe {
            libc::CMSG_SPACE(std::mem::size_of::<RawFd>() as libc::c_uint) } as usize;
        let mut control = vec![0u8; space];
        // SAFETY: as above, with one descriptor in the cmsg.
        unsafe {
            let mut msg: libc::msghdr = std::mem::zeroed();
            msg.msg_iov = &mut iov;
            msg.msg_iovlen = 1;
            msg.msg_control = control.as_mut_ptr() as *mut libc::c_void;
            msg.msg_controllen = space as _;
            let cmsg = libc::CMSG_FIRSTHDR(&msg);
            (*cmsg).cmsg_level = libc::SOL_SOCKET;
            (*cmsg).cmsg_type = libc::SCM_RIGHTS;
            (*cmsg).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<RawFd>() as libc::c_uint) as _;
            std::ptr::copy_nonoverlapping(&fd, libc::CMSG_DATA(cmsg) as *mut RawFd, 1);
            assert!(libc::sendmsg(stream.as_raw_fd(), &msg, 0) > 0);
        }
    }

    #[test]
    fn the_claim_is_taken_by_the_first_update_and_not_by_the_attach() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("claim");
        let a = Fake::connect(&stand.path);
        a.send(Request::of(RequestKind::Attach));
        stand.server.pump().unwrap();
        assert_eq!(a.recv().kind(), Some(ReplyKind::Attached));
        assert!(stand.server.claim_pid().is_none(), "an attach holds nothing");

        let b = Fake::connect(&stand.path);
        b.send(Request::of(RequestKind::Attach));
        b.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(b.recv().kind(), Some(ReplyKind::Attached));
        assert_eq!(b.recv().kind(), Some(ReplyKind::Marker), "B claimed and drove");
        assert_eq!(stand.server.claim_pid(), Some(b.pid()));

        a.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        let busy = a.recv();
        assert_eq!(busy.kind(), Some(ReplyKind::Busy));
        assert_eq!(busy.value, b.pid(), "and the holder's pid is named");

        drop(b);
        stand.server.pump().unwrap();
        assert!(stand.server.claim_pid().is_none(), "the kernel released it with the socket");

        a.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(a.recv().kind(), Some(ReplyKind::Marker), "and A holds it now");
        assert_eq!(stand.server.claim_pid(), Some(a.pid()));
        assert_eq!(stand.panel.updates().len(), 2,
            "the panel saw exactly the updates that were granted");
    }

    #[test]
    fn a_refusal_is_not_a_fault_and_only_timed_out_is() {
        let _guard = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("refusal");
        stand.panel.push_update_error(io::ErrorKind::Unsupported);
        stand.panel.push_update_error(io::ErrorKind::Other);
        stand.panel.push_update_error(io::ErrorKind::TimedOut);
        let fake = Fake::connect(&stand.path);

        for turn in 0..2 {
            fake.send(Request::update(a_rect(), 4, 1, false));
            stand.server.pump().expect("a refusal is not a fault");
            assert_eq!(fake.recv().kind(), Some(ReplyKind::Refused), "turn {turn}");
            assert_eq!(stand.server.phase(), Phase::Running);
            assert!(!crate::fb::panel_fault_seen(), "and nothing was noted process wide");
        }

        fake.send(Request::update(a_rect(), 4, 1, false));
        let err = stand.server.pump().expect_err("TimedOut is the one that is a fault");
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
        assert_eq!(fake.recv().kind(), Some(ReplyKind::Fault));
        assert_eq!(stand.server.phase(), Phase::Faulted);
        assert!(crate::fb::panel_fault_seen());

        // Once faulted the sink is never called again.
        fake.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(fake.recv().kind(), Some(ReplyKind::Fault));
        assert_eq!(stand.panel.updates().len(), 0, "the sink refused all three and saw no fourth");
        crate::fb::clear_panel_fault_for_test();
    }

    #[test]
    fn a_fault_is_sticky_and_the_panel_is_never_touched_again() {
        let _guard = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut owner = stand("sticky");
        owner.panel.push_update_error(io::ErrorKind::TimedOut);
        let fake = Fake::connect(&owner.path);
        fake.send(Request::update(a_rect(), 4, 1, false));
        owner.server.pump().unwrap_err();
        assert_eq!(fake.recv().kind(), Some(ReplyKind::Fault));
        for _ in 0..3 {
            fake.send(Request::update(a_rect(), 4, 1, false));
            owner.server.pump().unwrap();
            assert_eq!(fake.recv().kind(), Some(ReplyKind::Fault));
        }
        assert_eq!(owner.panel.updates().len(), 0, "the panel was never touched again");
        assert!(crate::fb::panel_fault_seen());
        assert_eq!(owner.server.phase(), Phase::Faulted);

        // The other side of the OR: a fault the session took on its own
        // frame stops a fresh server calling the adapter at all.
        let clean = stand("sticky-flag");
        assert_eq!(clean.server.phase(), Phase::Faulted);
        crate::fb::clear_panel_fault_for_test();
        assert_eq!(clean.server.phase(), Phase::Running);
    }

    #[test]
    fn an_update_while_quiesced_is_not_now_and_never_reaches_the_crate() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("quiesced");
        stand.panel.set_quiesced(true);
        let fake = Fake::connect(&stand.path);
        fake.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(fake.recv().kind(), Some(ReplyKind::NotNow));
        assert!(stand.panel.updates().is_empty(),
            "an enqueue into a stopped runtime is thirty seconds of dead glass");
        assert_eq!(stand.server.phase(), Phase::Quiesced);
        assert!(stand.server.claim_pid().is_none(), "and nothing was claimed");
    }

    #[test]
    fn a_wait_is_answered_in_slices_and_the_pump_never_blocks() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("slices");
        for _ in 0..9 { stand.panel.push_wait(Ok(false)); }
        stand.panel.push_wait(Ok(true));
        let fake = Fake::connect(&stand.path);
        fake.send(Request::wait(7));

        let mut bounds = Vec::new();
        for _ in 0..10 {
            stand.server.pump().unwrap();
            bounds.push(stand.server.wait_ms());
        }
        let reply = fake.recv();
        assert_eq!(reply.kind(), Some(ReplyKind::Done));
        assert_eq!(reply.value, 7);
        assert_eq!(stand.panel.wait_slices().len(), 10, "ten probes, one a pump");
        assert!(stand.panel.wait_slices().iter().all(|s| *s == Duration::ZERO),
            "the probe is one clean read of the drained condition, never a sleep: {:?}",
            stand.panel.wait_slices());
        assert_eq!(&bounds[..9], &[WAIT_SLICE_POLL_MS; 9],
            "the 20 ms is spent in the session's own poll: {bounds:?}");
        assert_eq!(bounds[9], -1,
            "no wait, no shot and no governor hold, so the server has nothing pending at all");
    }

    #[test]
    fn the_seals_refuse_a_truncation_and_a_further_seal() {
        let surface = Surface::create(W, H).expect("create the surface");
        let wanted = F_SEAL_SHRINK | F_SEAL_GROW | F_SEAL_SEAL;
        let Some(seals) = surface.seals() else {
            println!("display: F_GET_SEALS is refused under this test process on {}, so the seal \
                      assertions are skipped here; the refusal that matters is bench step 2 on \
                      the tablet's own kernel", std::env::consts::ARCH);
            return;
        };
        if seals & wanted != wanted {
            println!("display: this kernel applied seals {seals:#x} rather than shrink, grow and \
                      seal, so the seal assertions are skipped here; the refusal that matters is \
                      bench step 2 on the tablet's own kernel");
            return;
        }
        // SAFETY: two plain libc calls against a descriptor we own.
        let shrunk = unsafe { libc::ftruncate(surface.as_raw_fd(), 16) };
        assert_ne!(shrunk, 0, "a sealed surface cannot be truncated under the generator");
        // SAFETY: as above.
        let further = unsafe { libc::fcntl(surface.as_raw_fd(), F_ADD_SEALS, F_SEAL_FUTURE_WRITE) };
        assert_ne!(further, 0,
            "F_SEAL_SEAL is what stops a child freezing the surface under the session");
    }

    #[test]
    fn a_surface_of_the_wrong_length_is_refused_before_it_is_mapped() {
        let surface = Surface::create(W, H).unwrap();
        let fd = surface.fd.try_clone().unwrap();
        let err = match Surface::adopt(fd, W, H + 1) {
            Ok(_) => panic!("a surface of the wrong length was mapped"),
            Err(e) => e,
        };
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("refusing to map it"), "{err}");
    }

    #[test]
    fn both_ends_see_both_patterns() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("shared");
        let fake = Fake::connect(&stand.path);
        fake.send(Request::of(RequestKind::Attach));
        stand.server.pump().unwrap();
        let (reply, fd) = fake.recv_with_fd();
        assert_eq!(reply.kind(), Some(ReplyKind::Attached));
        assert_eq!(reply.surface_len as usize, surface_len(W, H));
        let child = Surface::adopt(fd.expect("the memfd came over the socket"), W, H).unwrap();
        // SAFETY: the child's own mapping, for its own length.
        let theirs = unsafe { std::slice::from_raw_parts_mut(child.ptr(), child.len()) };
        theirs[0] = 0xa5;
        theirs[1] = 0x5a;
        stand.panel.with_bytes_mut(|ours| {
            assert_eq!(ours[0], 0xa5, "the owner sees what the client wrote");
            assert_eq!(ours[1], 0x5a);
            ours[surface_len(W, H) - 1] = 0x3c;
        });
        assert_eq!(theirs[surface_len(W, H) - 1], 0x3c, "and the client sees what the owner wrote");
    }

    #[test]
    fn the_marker_reply_is_not_written_until_the_sink_has_returned() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("barrier");
        let fake = Fake::connect(&stand.path);
        fake.send(Request::of(RequestKind::Attach));
        stand.server.pump().unwrap();
        let (_, fd) = fake.recv_with_fd();
        let child = Surface::adopt(fd.unwrap(), W, H).unwrap();
        // SAFETY: the child's own mapping.
        let pixels = unsafe { std::slice::from_raw_parts_mut(child.ptr(), child.len()) };
        pixels[0..4].copy_from_slice(&[1, 2, 3, 4]);

        let seen = fake.stream.as_raw_fd();
        stand.panel.during_update(Box::new(move || {
            let mut poll = libc::pollfd { fd: seen, events: libc::POLLIN, revents: 0 };
            // SAFETY: a zero-timeout poll of one descriptor.
            let ready = unsafe { libc::poll(&mut poll, 1, 0) };
            assert_eq!(ready, 0, "the Marker was written before the sink returned");
        }));

        fake.send(Request::update(MxcfbRect { left: 0, top: 0, width: 2, height: 1 }, 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(fake.recv().kind(), Some(ReplyKind::Marker));
        // The fake child overwrites the rect the instant its Marker arrives.
        pixels[0..4].copy_from_slice(&[9, 9, 9, 9]);
        assert_eq!(&stand.panel.seen_at_update()[0..4], &[1, 2, 3, 4],
            "the reply is the barrier: the copy had already happened when it went out");
    }

    #[test]
    fn a_shot_with_no_claim_is_taken_in_the_pump_with_the_flag_clear() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("shot-free");
        stand.panel.with_bytes_mut(|bytes| { bytes[0] = 0x1e; bytes[1] = 0x00; });
        let fake = Fake::connect(&stand.path);
        fake.send(Request::of(RequestKind::Shot));
        stand.server.pump().unwrap();
        let reply = fake.recv();
        assert_eq!(reply.kind(), Some(ReplyKind::Shot));
        assert!(!reply.torn(), "with no claim there is no quiet window to be outside of");
        assert_eq!(stand.panel.reads(), 1);
        let written = std::fs::read(stand.server.shot_path()).unwrap();
        assert_eq!(written.len() as u32, reply.value);
        assert_eq!(written[written.len() - W * H], 255, "0x1e is white");
    }

    #[test]
    fn a_shot_on_an_unattached_connection_is_served() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("shot-unattached");
        let fake = Fake::connect(&stand.path);
        fake.send(Request::of(RequestKind::Shot));
        stand.server.pump().unwrap();
        assert_eq!(fake.recv().kind(), Some(ReplyKind::Shot),
            "a shot reads the owner's own surface, so there is nothing to be attached to");
        assert!(stand.server.claim_pid().is_none(), "and it never takes the claim");
    }

    #[test]
    fn a_shot_while_quiesced_is_not_now_and_no_file_is_written() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("shot-quiesced");
        stand.panel.set_quiesced(true);
        let fake = Fake::connect(&stand.path);
        fake.send(Request::of(RequestKind::Shot));
        stand.server.pump().unwrap();
        assert_eq!(fake.recv().kind(), Some(ReplyKind::NotNow));
        assert_eq!(stand.panel.reads(), 0, "the surface was never read");
        assert!(!stand.server.shot_path().exists(), "and nothing was written");
    }

    #[test]
    fn a_shot_is_taken_between_the_copy_and_the_reply() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("shot-quiet");
        let child = Fake::connect(&stand.path);
        child.send(Request::of(RequestKind::Attach));
        stand.server.pump().unwrap();
        let (_, fd) = child.recv_with_fd();
        let mapping = Surface::adopt(fd.unwrap(), W, H).unwrap();
        // SAFETY: the child's own mapping.
        let pixels = unsafe { std::slice::from_raw_parts_mut(mapping.ptr(), mapping.len()) };
        // Two bytes a pixel, little endian: the panel reads the LOW
        // byte, so a pattern that alternates per pixel alternates every
        // second byte and leaves the high bytes zero.
        for pixel in 0..surface_len(W, H) / SURFACE_BYTES_PER_PIXEL {
            pixels[pixel * 2] = if pixel % 2 == 0 { 0x1e } else { 0x00 };
            pixels[pixel * 2 + 1] = 0x00;
        }
        // The claim first, so the shot has a holder to wait for.
        child.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(child.recv().kind(), Some(ReplyKind::Marker));

        let shooter = Fake::connect(&stand.path);
        shooter.send(Request::of(RequestKind::Shot));
        stand.server.pump().unwrap();
        assert!(!shooter.readable(), "a pending shot waits for the claim holder's own update");

        child.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        let reply = shooter.recv();
        assert_eq!(child.recv().kind(), Some(ReplyKind::Marker));
        // The child's next write, the instant its Marker arrived.
        for byte in pixels.iter_mut() { *byte = 0xff; }
        assert_eq!(reply.kind(), Some(ReplyKind::Shot));
        assert!(!reply.torn(), "served inside the quiet window");
        let written = std::fs::read(stand.server.shot_path()).unwrap();
        let body = &written[written.len() - W * H..];
        assert_eq!(body[0], 255, "0x1e is white, and it is what was driven");
        assert_eq!(body[1], 0, "and the child's later write could not reach the file");
    }

    #[test]
    fn a_shot_of_a_still_page_is_taken_at_the_bound_and_says_so() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("shot-still");
        let clock = Rc::new(Cell::new(Instant::now()));
        stand.server.inject_clock(clock.clone());
        let child = Fake::connect(&stand.path);
        child.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(child.recv().kind(), Some(ReplyKind::Marker));

        let shooter = Fake::connect(&stand.path);
        shooter.send(Request::of(RequestKind::Shot));
        stand.server.pump().unwrap();
        assert!(!shooter.readable(), "a claim is held, so the shot waits");

        // AND THE BOUND COMES OUT OF wait_ms, not only out of the
        // injected clock: an injected clock alone would pass this test
        // on a server whose poll bound was -1, which is the exact shape
        // of the defect this deliverable exists to close.
        let first = stand.server.wait_ms();
        assert!(first > 0 && first <= SHOT_QUIET_WAIT_MS as i32, "{first}");
        clock.set(clock.get() + Duration::from_millis(SHOT_QUIET_WAIT_MS / 2));
        let second = stand.server.wait_ms();
        assert!(second > 0 && second < first, "and it falls towards zero: {first} then {second}");

        clock.set(clock.get() + Duration::from_millis(SHOT_QUIET_WAIT_MS));
        stand.server.pump().unwrap();
        let reply = shooter.recv();
        assert_eq!(reply.kind(), Some(ReplyKind::Shot));
        assert!(reply.torn(), "a claim is held and no update came, so the flag says so");
    }

    #[test]
    fn a_second_shot_while_one_is_pending_is_refused_rather_than_displacing_it() {
        // THE ONE-SLOT HOLE `serve_wait` HAD, in the other request kind.
        // A second Shot used to overwrite the first, and the first
        // connection was then never answered: `remarkable2-screenshot.sh`
        // run twice inside the 400 ms quiet window left one of them
        // blocked to CLIENT_REPLY_TIMEOUT, 35 s, with nothing in the
        // journal saying why.
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("shot-second");
        let clock = Rc::new(Cell::new(Instant::now()));
        stand.server.inject_clock(clock.clone());
        let child = Fake::connect(&stand.path);
        child.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(child.recv().kind(), Some(ReplyKind::Marker));

        let first = Fake::connect(&stand.path);
        first.send(Request::of(RequestKind::Shot));
        stand.server.pump().unwrap();
        assert!(!first.readable(), "a claim is held, so the first shot waits its window out");

        let second = Fake::connect(&stand.path);
        second.send(Request::of(RequestKind::Shot));
        stand.server.pump().unwrap();
        assert_eq!(second.recv().kind(), Some(ReplyKind::Refused),
            "the second one costs an arm, not the first one its reply");

        clock.set(clock.get() + Duration::from_millis(SHOT_QUIET_WAIT_MS * 2));
        stand.server.pump().unwrap();
        let reply = first.recv();
        assert_eq!(reply.kind(), Some(ReplyKind::Shot), "and the first is still the one served");
        assert!(reply.torn());
    }

    #[test]
    fn the_shot_file_is_a_p5_of_the_panels_shape() {
        let raw = vec![0u8; surface_len(4, 2)];
        let path = shot_file("p5");
        let bytes = write_pgm(&path, 4, 2, &raw).unwrap();
        let written = std::fs::read(&path).unwrap();
        assert_eq!(written.len(), bytes);
        assert!(written.starts_with(b"P5\n4 2\n255\n"), "{:?}", &written[..11]);
        assert_eq!(written.len(), "P5\n4 2\n255\n".len() + 8);
        assert!(write_pgm(&path, 4, 3, &raw).is_err(), "a surface of the wrong shape is refused");
    }

    #[test]
    fn the_shot_is_the_nibble_the_panel_is_driven_to() {
        // Two bytes a pixel, little endian, and the panel reads
        // (low >> 1) & 0xf. 0x00 is the black end and 0x1e the white one;
        // the ramp steps by two in the low byte.
        let mut raw = vec![0u8; surface_len(16, 1)];
        for step in 0..16usize {
            let pixel = (step as u16) * 2;
            raw[step * 2..step * 2 + 2].copy_from_slice(&pixel.to_le_bytes());
        }
        let path = shot_file("nibble");
        write_pgm(&path, 16, 1, &raw).unwrap();
        let written = std::fs::read(&path).unwrap();
        let body = &written[written.len() - 16..];
        assert_eq!(body[0], 0, "0x00 is the black end");
        assert_eq!(body[15], 255, "0x1e is the white end");
        for step in 0..16usize {
            assert_eq!(body[step], (step as u8) * 17, "step {step}");
        }
    }

    #[test]
    fn the_wait_bound_falls_as_the_hold_over_runs_down() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("hold-bound");
        let clock = Rc::new(Cell::new(Instant::now()));
        stand.server.inject_clock(clock.clone());
        assert_eq!(stand.server.wait_ms(), -1, "nothing is pending before the hold is noted");
        stand.server.note_governor_hold();
        let first = stand.server.wait_ms();
        assert_eq!(first, GOVERNOR_HOLD_OVER.as_millis() as i32);
        clock.set(clock.get() + Duration::from_millis(500));
        let second = stand.server.wait_ms();
        assert!(second > 0 && second < first, "{first} then {second}");
        clock.set(clock.get() + GOVERNOR_HOLD_OVER);
        stand.server.pump().unwrap();
        assert_eq!(stand.server.wait_ms(), -1, "and -1 once the relax has fired");
    }

    #[test]
    fn a_pump_past_the_hold_over_relaxes() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("hold-relax");
        let clock = Rc::new(Cell::new(Instant::now()));
        stand.server.inject_clock(clock.clone());
        stand.server.note_governor_hold();
        let progress = stand.server.pump().unwrap();
        assert!(stand.panel.relaxes().is_empty(), "a pump before the bound does not relax");
        assert!(!progress.relaxed);
        clock.set(clock.get() + GOVERNOR_HOLD_OVER + Duration::from_millis(1));
        let progress = stand.server.pump().unwrap();
        assert_eq!(stand.panel.relaxes().len(), 1, "and one past it does");
        assert!(progress.relaxed, "and the sink said it put the clock back");
    }

    #[test]
    fn an_exec_releases_the_claim_and_the_new_image_retakes_it() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        // THE EXEC. The reader re-execs itself in place twice
        // (libra2-reader/src/app.rs:3515 and :4205, both true
        // CommandExt::exec calls), so try_wait never fires and the
        // session does not repaint: the claim is released and retaken
        // with nothing drawn in between. What makes the release happen
        // is CLOEXEC on both descriptors, and that is asserted here
        // rather than assumed.
        let mut stand = stand("exec");
        let first = Fake::connect(&stand.path);
        first.send(Request::of(RequestKind::Attach));
        first.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        let (_, fd) = first.recv_with_fd();
        assert_eq!(first.recv().kind(), Some(ReplyKind::Marker));
        let memfd = fd.expect("the memfd arrived");
        assert!(stand.server.claim_pid().is_some());

        for (what, raw) in [("the socket", first.stream.as_raw_fd()),
                            ("the memfd", memfd.as_raw_fd())] {
            // SAFETY: a read-only fcntl on a descriptor we own.
            let flags = unsafe { libc::fcntl(raw, libc::F_GETFD) };
            assert!(flags >= 0, "{what}");
            assert_ne!(flags & libc::FD_CLOEXEC, 0,
                "{what} must not survive the child's own exec, or the claim would never free");
        }

        // The exec: the image is replaced, so both descriptors close and
        // nothing is reaped.
        drop(memfd);
        drop(first);
        stand.server.pump().unwrap();
        assert!(stand.server.claim_pid().is_none(), "the claim freed with the exec");
        assert_eq!(stand.panel.updates().len(), 1, "and the session drew nothing in between");

        let second = Fake::connect(&stand.path);
        second.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(second.recv().kind(), Some(ReplyKind::Marker), "the new image reconnects by path");
        assert!(stand.server.claim_pid().is_some());
    }

    #[test]
    fn a_grandchild_inherits_nothing() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        // A REAL EXEC, because the point is CLOEXEC and an assertion
        // about a flag is only half of it. A process started while the
        // claim is held inherits nothing of it, so the claim frees the
        // moment the holder's own socket closes however long that other
        // process runs. (A raw `fork()` would say the same thing and is
        // not used: these tests run under qemu-user, where forking a
        // threaded process is not something to rely on.)
        let mut stand = stand("grandchild");
        let holder = Fake::connect(&stand.path);
        holder.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(holder.recv().kind(), Some(ReplyKind::Marker));
        assert!(stand.server.claim_pid().is_some());

        let mut grandchild = std::process::Command::new("sh")
            .args(["-c", "exec sleep 20"]).spawn().expect("spawn the grandchild");
        drop(holder);
        let mut freed = false;
        for _ in 0..200 {
            stand.server.pump().unwrap();
            if stand.server.claim_pid().is_none() { freed = true; break }
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = grandchild.kill();
        let _ = grandchild.wait();
        assert!(freed,
            "the grandchild inherited no descriptor of the claim, so the claim freed with the \
             holder's own socket");
    }

    #[test]
    fn a_granted_update_arms_the_relax_and_the_poll_bound_with_it() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        // The raise happens inside the sink call, so the bound that
        // brings the relax up has to be armed by the grant.
        let mut stand = stand("hold-update");
        let clock = Rc::new(Cell::new(Instant::now()));
        stand.server.inject_clock(clock.clone());
        assert_eq!(stand.server.wait_ms(), -1);
        let fake = Fake::connect(&stand.path);
        fake.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(fake.recv().kind(), Some(ReplyKind::Marker));
        assert_eq!(stand.server.wait_ms(), GOVERNOR_HOLD_OVER.as_millis() as i32);
        clock.set(clock.get() + GOVERNOR_HOLD_OVER + Duration::from_millis(1));
        stand.server.pump().unwrap();
        assert_eq!(stand.panel.relaxes().len(), 1);
        assert_eq!(stand.server.wait_ms(), -1);
    }

    #[test]
    fn the_update_line_is_four_names_in_the_order_the_work_happens() {
        let spans = UpdateSpans {
            received: Duration::from_millis(1),
            hold: Duration::from_millis(2),
            submit: Duration::from_millis(97),
            reply: Duration::from_millis(98),
        };
        assert_eq!(spans.tail(), "owner: received 1, hold 2, submit 97, reply 98");
        // An Update that cost nothing still says four numbers: a line with a
        // missing name is a line nothing can read back.
        assert_eq!(UpdateSpans::default().tail(),
            "owner: received 0, hold 0, submit 0, reply 0");
        // Truncated, as the reader's own turn line truncates, so the parts of
        // one line are read on the same rule.
        let part = UpdateSpans { submit: Duration::from_micros(97_999), ..Default::default() };
        assert_eq!(part.tail(), "owner: received 0, hold 0, submit 97, reply 0");
    }

    #[test]
    fn every_update_says_where_its_milliseconds_went() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        // THE SPAN THE READER CANNOT SEE INSIDE. Its turn line prices the
        // whole round trip as `owner`, 94 to 107 ms on the bench of 18
        // September; these are the stamps this side can take of it, and the
        // eighty milliseconds below is the panel's own share of one.
        let mut stand = stand("owner-spans");
        let clock = Rc::new(Cell::new(Instant::now()));
        stand.server.inject_clock(clock.clone());
        let moving = clock.clone();
        stand.panel.during_update(Box::new(move || {
            moving.set(moving.get() + Duration::from_millis(80));
        }));
        let fake = Fake::connect(&stand.path);
        fake.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(fake.recv().kind(), Some(ReplyKind::Marker));
        let spans = stand.server.last_update_spans().expect("the Update was not stamped");
        assert_eq!(spans.received, Duration::ZERO,
            "nothing else ran in this pass before the frame came off the socket");
        assert_eq!(spans.hold, Duration::ZERO, "and nothing stands between the read and the drive");
        assert_eq!(spans.submit, Duration::from_millis(80), "the drive is what took the time");
        assert_eq!(spans.reply, Duration::from_millis(80), "and the reply goes out behind it");
        assert_eq!(spans.tail(), "owner: received 0, hold 0, submit 80, reply 80");
        // A request that never reaches the panel is not stamped: the quiesced
        // arm answers NotNow and leaves the last drive's own line standing.
        stand.panel.set_quiesced(true);
        fake.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(fake.recv().kind(), Some(ReplyKind::NotNow));
        assert_eq!(stand.server.last_update_spans(), Some(spans));
    }

    // ----------------------------------------------------------------- fix pass 1

    #[test]
    fn a_reply_read_interrupted_by_a_signal_resumes_where_it_stopped() {
        // THE DEFECT THIS IS FOR. The client's socket carries
        // SO_RCVTIMEO, and signal(7) says a recvmsg on a socket with a
        // receive timeout is never restarted after a handled signal,
        // SA_RESTART or not. Every signal the session sends a child is
        // installed without SA_RESTART on purpose, so a power press
        // landing inside a frame used to return EINTR here and leave the
        // 32 byte reply in the socket, unpairing every later request
        // from its reply on that connection.
        //
        // No thread: half a reply is written, the read takes it and
        // blocks for the rest, an interval timer fires the signal, and
        // what is asserted is that the failure that comes back is the
        // TIMEOUT and not the interruption. Without the retry the kind
        // is Interrupted and the first half of the frame is lost with it.
        static FIRED: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        extern "C" fn handler(_: libc::c_int) {
            FIRED.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        let (mine, theirs) = UnixStream::pair().expect("a pair");
        set_reply_timeout(&mine, Duration::from_millis(600)).expect("the timeout");
        let reply = Reply::valued(ReplyKind::Done, 9).encode();
        (&theirs).write_all(&reply[..REPLY_BYTES / 2]).expect("half a reply");

        // SAFETY: a handler that touches one atomic, and an interval
        // timer this test disarms before it returns.
        let old = unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            let mut old: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = handler as *const () as usize;
            libc::sigemptyset(&mut action.sa_mask);
            // sa_flags 0: no SA_RESTART, which is the children's own
            // choice and the reason this arm has to exist.
            assert_eq!(libc::sigaction(libc::SIGALRM, &action, &mut old), 0);
            let timer = libc::itimerval {
                it_interval: libc::timeval { tv_sec: 0, tv_usec: 0 },
                it_value: libc::timeval { tv_sec: 0, tv_usec: 100_000 },
            };
            assert_eq!(libc::setitimer(libc::ITIMER_REAL, &timer, std::ptr::null_mut()), 0);
            old
        };
        let outcome = recv_reply_with_fd(&mine);
        // SAFETY: disarming the timer and putting the handler back.
        unsafe {
            let off = libc::itimerval {
                it_interval: libc::timeval { tv_sec: 0, tv_usec: 0 },
                it_value: libc::timeval { tv_sec: 0, tv_usec: 0 },
            };
            libc::setitimer(libc::ITIMER_REAL, &off, std::ptr::null_mut());
            libc::sigaction(libc::SIGALRM, &old, std::ptr::null_mut());
        }
        assert!(FIRED.load(std::sync::atomic::Ordering::SeqCst),
            "the signal has to have landed for this test to mean anything");
        let error = outcome.expect_err("nobody ever wrote the other half");
        assert!(matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut),
            "the read carried on past the signal and ended at its own timeout: {error:?}");

        // And the whole frame, once it is all there, comes back whole.
        let (mine, theirs) = UnixStream::pair().expect("a pair");
        set_reply_timeout(&mine, Duration::from_millis(600)).expect("the timeout");
        (&theirs).write_all(&reply[..REPLY_BYTES / 2]).expect("half");
        (&theirs).write_all(&reply[REPLY_BYTES / 2..]).expect("the rest");
        let (whole, _) = recv_reply_with_fd(&mine).expect("a whole reply");
        assert_eq!(whole.kind(), Some(ReplyKind::Done));
        assert_eq!(whole.value, 9);
    }

    #[test]
    fn a_wait_from_a_connection_that_does_not_hold_the_claim_is_refused() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("stray-wait");
        let holder = Fake::connect(&stand.path);
        holder.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(holder.recv().kind(), Some(ReplyKind::Marker));

        // The holder's own wait registers, and stays outstanding while
        // the stray one arrives.
        stand.panel.push_wait(Ok(false));
        stand.panel.push_wait(Ok(false));
        holder.send(Request::wait(3));
        stand.server.pump().unwrap();
        assert!(!holder.readable(), "not drained yet, so nothing is answered");

        // A second connection's wait is refused and names the holder,
        // rather than taking the one slot and leaving the holder to its
        // 35 second timeout.
        let stray = Fake::connect(&stand.path);
        stray.send(Request::wait(99));
        stand.server.pump().unwrap();
        let refusal = stray.recv();
        assert_eq!(refusal.kind(), Some(ReplyKind::Busy));
        // AGAINST THE SERVER'S OWN CLAIM AND NOT AGAINST `stray.pid()`.
        // Every fake in this file is this process, so holder and stray
        // report the same pid and that assertion could not tell a
        // correct reply from one naming the wrong connection.
        assert_eq!(refusal.value, stand.server.claim_pid().expect("the holder holds it"),
            "and it says who holds it");

        // And the holder's own is still the one that is answered.
        stand.panel.push_wait(Ok(true));
        stand.server.pump().unwrap();
        let done = holder.recv();
        assert_eq!(done.kind(), Some(ReplyKind::Done));
        assert_eq!(done.value, 3);
    }

    #[test]
    fn a_missed_deadline_seen_by_the_shot_probe_faults_and_answers_the_client() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        // A reader sitting on a page sends nothing, so this probe is the
        // only thing looking at the panel. It used to drop the pending
        // shot and say nothing at all: no fault, no reply, and a shot
        // client blocked to its 35 second timeout.
        let mut stand = stand("shot-fault");
        let holder = Fake::connect(&stand.path);
        holder.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(holder.recv().kind(), Some(ReplyKind::Marker));

        let clock = Rc::new(Cell::new(Instant::now()));
        stand.server.inject_clock(clock.clone());
        let shot = Fake::connect(&stand.path);
        shot.send(Request::of(RequestKind::Shot));
        stand.server.pump().unwrap();
        assert!(!shot.readable(), "a claim is held, so the shot waits for the quiet window");

        stand.panel.push_wait(Err(io::Error::new(io::ErrorKind::TimedOut, "parked")));
        clock.set(clock.get() + Duration::from_millis(SHOT_QUIET_WAIT_MS + 1));
        let error = stand.server.pump().expect_err("a missed deadline is the fault path");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(shot.recv().kind(), Some(ReplyKind::Fault), "and the client is answered");
        assert!(crate::fb::panel_fault_seen(), "and the session is on its way out");
        assert_eq!(stand.server.phase(), Phase::Faulted);
        crate::fb::clear_panel_fault_for_test();
    }

    #[test]
    fn a_relax_that_did_not_fire_keeps_its_own_bound() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        // The adapter refuses a relax when its own stamp has not aged
        // out, and that stamp moves on paths the server never sees: the
        // session's own Home frames and the resume after a wake. The
        // bound has to stay armed when it does, or the clock sits at
        // performance with nothing left to bring it back and gate 13
        // reads a working implementation as a dead one.
        let mut stand = stand("relax-refused");
        let clock = Rc::new(Cell::new(Instant::now()));
        stand.server.inject_clock(clock.clone());
        stand.server.note_governor_hold();
        stand.panel.set_relax(false);
        clock.set(clock.get() + governor_hold_over() + Duration::from_millis(1));
        let progress = stand.server.pump().unwrap();
        assert!(!progress.relaxed, "the adapter said no");
        assert_eq!(stand.server.wait_ms(), governor_hold_over().as_millis() as i32,
            "so the bound is armed again rather than dropped");

        stand.panel.set_relax(true);
        clock.set(clock.get() + governor_hold_over() + Duration::from_millis(1));
        let progress = stand.server.pump().unwrap();
        assert!(progress.relaxed);
        assert_eq!(stand.server.wait_ms(), -1, "and only then does the term go away");
    }

    #[test]
    fn the_poll_bound_is_the_smallest_of_the_terms_that_apply() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        let mut stand = stand("bound-min");
        let clock = Rc::new(Cell::new(Instant::now()));
        stand.server.inject_clock(clock.clone());
        assert_eq!(stand.server.wait_ms(), -1, "nothing pending at all");

        stand.server.note_governor_hold();
        assert_eq!(stand.server.wait_ms(), governor_hold_over().as_millis() as i32);

        // A shot beside the hold: the shot's 400 ms wins.
        let holder = Fake::connect(&stand.path);
        holder.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap();
        assert_eq!(holder.recv().kind(), Some(ReplyKind::Marker));
        let shot = Fake::connect(&stand.path);
        shot.send(Request::of(RequestKind::Shot));
        stand.server.pump().unwrap();
        assert_eq!(stand.server.wait_ms(), SHOT_QUIET_WAIT_MS as i32);

        // A wait beside both: the 20 ms slice wins.
        stand.panel.push_wait(Ok(false));
        holder.send(Request::wait(5));
        stand.server.pump().unwrap();
        assert_eq!(stand.server.wait_ms(), WAIT_SLICE_POLL_MS);
    }

    #[test]
    fn a_pump_after_a_fault_never_relaxes() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        // "Once Faulted, the sink is never called again" is the module's
        // own rule, and the relax was outside both guards. On an aborted
        // runtime the crate's flush enters its two second wait for
        // is_blanked, and the grace loop pumps every 20 ms on the way
        // out, so the teardown was picking up blocking calls it did not
        // need to make.
        let mut stand = stand("fault-relax");
        let clock = Rc::new(Cell::new(Instant::now()));
        stand.server.inject_clock(clock.clone());
        stand.server.note_governor_hold();
        stand.panel.push_update_error(io::ErrorKind::TimedOut);
        let fake = Fake::connect(&stand.path);
        fake.send(Request::update(a_rect(), 4, 1, false));
        stand.server.pump().unwrap_err();
        assert_eq!(fake.recv().kind(), Some(ReplyKind::Fault));

        clock.set(clock.get() + governor_hold_over() + Duration::from_millis(1));
        for _ in 0..3 { stand.server.pump().unwrap(); }
        assert!(stand.panel.relaxes().is_empty(),
            "the sink was not called again, the relax included: {:?}", stand.panel.relaxes());
        crate::fb::clear_panel_fault_for_test();
    }

    #[test]
    fn the_bench_fault_refuses_the_surface_before_anything_is_mapped() {
        set_bench_fault_for_test(Some(BenchFault::Memfd));
        let refused = match Surface::create(W, H) {
            Ok(_) => panic!("the bench asked for a refusal and got a surface"),
            Err(e) => e,
        };
        set_bench_fault_for_test(None);
        assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied);
        // And with nothing asked for, the ordinary path still works.
        let surface = Surface::create(W, H).expect("create");
        assert_eq!(surface.len(), surface_len(W, H));
        clear_bench_fault_for_test();
    }

    #[test]
    fn the_bench_fault_leaves_the_surface_unsealed_for_the_boot_order_to_refuse() {
        set_bench_fault_for_test(Some(BenchFault::Seals));
        let unsealed = Surface::create(W, H).expect("the surface is still created");
        set_bench_fault_for_test(None);
        assert!(!unsealed.is_sealed(),
            "which is what the owner's boot path refuses on, before the governor is held");
        assert_eq!(unsealed.seals(), Some(0), "and the kernel really added none");
        let sealed = Surface::create(W, H).expect("create");
        // A kernel that seals nothing at all is a fact about the test
        // host and not a defect here, so this half is read rather than
        // asserted, exactly as the seal test does.
        if sealed.seals().is_some_and(|s| s != 0) {
            assert!(sealed.is_sealed(), "the ordinary surface is sealed on this kernel");
        }
        clear_bench_fault_for_test();
    }

    #[test]
    fn the_bench_fault_makes_the_first_drive_a_fault() {
        let _fault = crate::fb::panel_fault_lock();
        crate::fb::clear_panel_fault_for_test();
        // Bench step 14: exit 70, OnFailure, stock on the glass. What
        // the session sees is exactly what a missed deadline gives it,
        // and the panel is never asked for anything at all.
        let mut stand = stand("bench-drive");
        set_bench_fault_for_test(Some(BenchFault::Drive));
        let fake = Fake::connect(&stand.path);
        fake.send(Request::update(a_rect(), 4, 1, false));
        let error = stand.server.pump().expect_err("the bench asked for a fault");
        set_bench_fault_for_test(None);
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(fake.recv().kind(), Some(ReplyKind::Fault));
        assert!(stand.panel.updates().is_empty(), "and the panel was never touched");
        assert!(crate::fb::panel_fault_seen());
        assert_eq!(stand.server.phase(), Phase::Faulted);
        crate::fb::clear_panel_fault_for_test();
        clear_bench_fault_for_test();
    }
}

//! The framebuffer: discover it, map it, and put a rendered portrait frame
//! onto a panel the kernel reports in landscape.
//!
//! Nothing here assumes a pixel format. The bpp this driver reports is an open
//! question in the tree (docs/koreader-port.md section 6 item 6), and KOReader
//! adapts to whatever the fb says rather than hardcoding it. So do we.
//!
//! # Why the blit is written the way it is
//!
//! Framebuffer memory is uncached or write-combining. A write-combining buffer
//! only pays for itself when consecutive stores land in the same burst, so the
//! ONE thing this module must never do is walk the destination down a column.
//!
//! Under a quarter turn it is exactly that easy to do by accident: for Cw90
//! `map_xy` returns `(xres - 1 - y, x)`, so a single SOURCE row is a single
//! DESTINATION column, and stepping x by one steps the byte offset by
//! `line_length` - 3360 bytes at 16bpp. Every store lands on its own cache
//! line. A full 1264x1680 frame is 2,123,520 stores of two bytes each, so the
//! panel is asked to absorb 2,123,520 separate bursts to receive 4.25 MB of
//! pixels: one 64-byte line moved for every 2 bytes wanted, on one ~1 GHz
//! core, on every interaction.
//!
//! `blit_rect` walks the DESTINATION in row order instead. For the turned
//! rotations it transposes the damaged rect through a small staging tile that
//! lives in L1, then copies each destination row out of that tile in one run.
//! `blit_line` is kept for callers that have not migrated, and says so once.
//!
//! # Why nothing here can blit any more without asking the driver
//!
//! Round 16a. Until it, this module wrote bytes and stopped: fbdev's
//! deferred-io noticed which PAGES had been written, coalesced them over a
//! 50 ms window, and the driver drove the result with whatever its own default
//! resolved to. That is why the launcher's pages ghosted (`libra2-ui/src/refresh.rs` has
//! the bench observation and the whole argument), and it is why the launcher
//! now sends its own `MXCFB_SEND_UPDATE` for every paint.
//!
//! Which makes the shape of this module load-bearing rather than tidy. The
//! first ioctl LATCHES the driver: deferred-io keeps the shadow current but
//! stops driving anything at all, until the last userspace opener of /dev/fb0
//! closes it (`mainline/patches/0012`). So from the first update onwards, a
//! blit with no update behind it is pixels that never reach the glass and
//! never will - the exact failure the 31 August field bug was, arrived at from
//! the other side.
//!
//! And the latch is taken ON OPEN, not on the first paint (round 14n,
//! [`Framebuffer::take_control`]): a panel reopened after a hand-over spent
//! its first frame being driven by deferred-io, top then bottom, before its
//! own GC16 went down. One unchanged pixel on open ends that.
//!
//! [`Framebuffer::paint`] is the answer to that. It is the ONLY way into the
//! mapping: the three blits are private methods reached through [`Paint`],
//! which no caller can construct, and the scope ends in exactly one update
//! over the union of what it painted. There is no path left that writes a
//! pixel without telling the driver.

use std::cell::{Cell, RefCell};
use std::fs::{File, OpenOptions};
use std::os::unix::io::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(any(feature = "remarkable2", feature = "paper-pure"))]
use std::rc::Rc;

use crate::mxcfb;
use crate::refresh::{Refresh, Region};
use crate::twotone::{self, Ink, Quantise};

/// The reMarkable 2 software TCON, re-exported.
///
/// The session's dry run runs the adapter's own read-only device checks
/// and reads the cpufreq policy without writing it; this is how it
/// reaches them, rather than by taking a second dependency on the
/// adapter from the launcher crate. Behind the feature, like everything
/// else of that board's panel.
#[cfg(feature = "remarkable2")]
pub use inkhub_platform_linux::swtcon;

const FBIOGET_VSCREENINFO: libc::c_ulong = 0x4600;
const FBIOGET_FSCREENINFO: libc::c_ulong = 0x4602;

/// Source rows per pass, and therefore destination pixels per contiguous run
/// under a quarter turn. 64 pixels is 128 bytes at 16bpp: two full cache lines
/// per store, against one line per pixel the old way.
const TILE_ROWS: usize = 64;
/// Source columns per pass. TILE_ROWS x TILE_COLS x 2 bytes = 8 KiB, small
/// enough that the whole source window stays resident while the pass walks it
/// column by column.
const TILE_COLS: usize = 64;
/// Destination pixels per contiguous run on the un-turned rotations.
const BURST: usize = 64;
/// The widest pixel this module will write. Bounded by `supported_bpp`.
const MAX_PX_BYTES: usize = 4;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct FbBitfield {
    offset: u32,
    length: u32,
    msb_right: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct FbVarScreeninfo {
    xres: u32,
    yres: u32,
    xres_virtual: u32,
    yres_virtual: u32,
    xoffset: u32,
    yoffset: u32,
    bits_per_pixel: u32,
    grayscale: u32,
    red: FbBitfield,
    green: FbBitfield,
    blue: FbBitfield,
    transp: FbBitfield,
    nonstd: u32,
    activate: u32,
    height: u32,
    width: u32,
    accel_flags: u32,
    pixclock: u32,
    left_margin: u32,
    right_margin: u32,
    upper_margin: u32,
    lower_margin: u32,
    hsync_len: u32,
    vsync_len: u32,
    sync: u32,
    vmode: u32,
    rotate: u32,
    colorspace: u32,
    reserved: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FbFixScreeninfo {
    id: [u8; 16],
    smem_start: libc::c_ulong,
    smem_len: u32,
    type_: u32,
    type_aux: u32,
    visual: u32,
    xpanstep: u16,
    ypanstep: u16,
    ywrapstep: u16,
    line_length: u32,
    mmio_start: libc::c_ulong,
    mmio_len: u32,
    accel: u32,
    capabilities: u16,
    reserved: [u16; 2],
}

/// Has the panel itself failed a drive in this process?
///
/// On a board whose timing controller is ours there is no kernel to
/// carry on without us: when the deadline detector charges a miss it
/// parks the panel, blanks it and ends the runtime, and every update
/// after that is refused. There is nothing to paint over and nothing to
/// retry, so the session's answer is to end and let
/// inkhub-stock-recovery put the tablet back on stock. This flag is how
/// the loop finds out, wherever in a frame the failure happened.
static PANEL_FAULT: AtomicBool = AtomicBool::new(false);

/// True once a drive has failed on a panel this process drives itself.
/// The session exits on it with its own code; nothing clears it.
pub fn panel_fault_seen() -> bool { PANEL_FAULT.load(Ordering::SeqCst) }

pub(crate) fn note_panel_fault() { PANEL_FAULT.store(true, Ordering::SeqCst); }

/// Put the process-wide flag back, for a test that set it.
///
/// It is sticky by design and nothing clears it in a session; a test
/// binary is one process, so the tests that set it take
/// [`panel_fault_lock`] first and put it back after. `#[doc(hidden)]`
/// and `pub` rather than `#[cfg(test)]` because the session example's
/// own tests are in another crate and need the same pair.
#[doc(hidden)]
pub fn clear_panel_fault_for_test() { PANEL_FAULT.store(false, Ordering::SeqCst); }

/// Set it, for a test in another crate that has no panel to fail.
#[doc(hidden)]
pub fn note_panel_fault_for_test() { note_panel_fault(); }

/// Serialise the tests that read or write [`PANEL_FAULT`], so they never
/// see each other's flag.
#[doc(hidden)]
pub fn panel_fault_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Is this session a display dry run?
///
/// `INKHUB_DISPLAY_DRY_RUN=1` is the installer's verify step and the one
/// way to start a session on a tablet whose stock UI is still up: the
/// panel, the governor and /dev/fb0 are left alone, the session opens
/// its input nodes and its storage, says what it found, and exits. It is
/// read here, in one place, so no caller can spell it differently.
pub fn display_dry_run() -> bool {
    dry_run_value(std::env::var("INKHUB_DISPLAY_DRY_RUN").ok().as_deref())
}

/// One spelling and one only: `1`. An installer, a unit file and a bench
/// line cannot then disagree about what asks for a dry run.
fn dry_run_value(value: Option<&str>) -> bool { value == Some("1") }

/// How the portrait UI is turned to meet the panel.
///
/// The platform ruling is PORTRAIT with the page keys on the right, while the
/// fb reports landscape 1680x1264 (DEVIATIONS 5942). Which quarter turn gets
/// there is a fact about how the glass is mounted, and only the device can
/// settle it - so it is a runtime knob, in the tradition of launcher v1's
/// TAP_AXIS: one value to change in the field, not a rebuild.
///
/// The meaning of each variant is fixed by `map_xy`, and `touch_to_logical`
/// is its algebraic inverse. Changing either without the other puts a finger
/// and a pixel in different places, so they are tested against each other.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rotation {
    None,
    Cw90,
    Cw180,
    Cw270,
}

impl Rotation {
    pub fn from_env() -> Self {
        match std::env::var("LIBRA2_FB_ROTATE").as_deref() {
            Ok("0") => Rotation::None,
            Ok("180") => Rotation::Cw180,
            Ok("270") => Rotation::Cw270,
            Ok("90") => Rotation::Cw90,
            _ if crate::platform::native_portrait() => Rotation::None,
            _ => Rotation::Cw90,
        }
    }

    /// The portrait surface a panel of this size presents under this rotation.
    ///
    /// The arithmetic of `Framebuffer::logical_size` with no Framebuffer round
    /// it. Round 8d needed this: with auto rotate the rotation is a runtime
    /// value rather than a boot-time one, and the hit test has to be able to
    /// ask where a finger lands in each of them without mapping /dev/fb0.
    /// `Framebuffer` delegates, so there is still one definition.
    pub fn logical_size(self, xres: usize, yres: usize) -> (usize, usize) {
        match self {
            Rotation::None | Rotation::Cw180 => (xres, yres),
            Rotation::Cw90 | Rotation::Cw270 => (yres, xres),
        }
    }

    /// A point in the PANEL's frame, in the portrait UI's frame.
    ///
    /// The same delegation, and the same reason. See
    /// `Framebuffer::touch_to_logical`, which is where the argument for this
    /// being the algebraic inverse of `map_xy` lives.
    pub fn touch_to_logical(
        self,
        xres: usize,
        yres: usize,
        fx: usize,
        fy: usize,
    ) -> (usize, usize) {
        let (lw, lh) = self.logical_size(xres, yres);
        match self {
            Rotation::None => (fx, fy),
            Rotation::Cw90 => (fy, xres.saturating_sub(1 + fx)),
            Rotation::Cw180 => (lw.saturating_sub(1 + fx), lh.saturating_sub(1 + fy)),
            Rotation::Cw270 => (yres.saturating_sub(1 + fy), fx),
        }
    }
}

/// The pixel formats `encode` can actually produce.
///
/// The old code computed its byte stride as `(bpp + 7) / 8` but wrote a full
/// u32 for anything it did not recognise, so a 12bpp or 15bpp panel would
/// have scribbled two bytes past every pixel, silently. There is no correct
/// guess to make here, so we refuse instead of guessing.
fn supported_bpp(bpp: u32) -> bool {
    matches!(bpp, 8 | 16 | 24 | 32)
}

/// Said once, not once per pixel, when a caller uses the slow path.
/// Said once if a run would ever leave the mapping. It cannot, by
/// construction; if it does, that is a bug worth a line of log.
static WARNED_OUT_OF_MAP: AtomicBool = AtomicBool::new(false);

/// One update the launcher asked the driver for, as the heap stand-in records
/// it instead of sending it.
///
/// The region is in the PANEL's own frame - left, top, width, height - which
/// is what the ioctl carries and is therefore what a test has to be able to
/// check. On the shipped quarter turn that is the transpose of the logical
/// rect the caller named, which is exactly the arithmetic worth a test.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sent {
    pub region: (usize, usize, usize, usize),
    pub waveform: u32,
    pub mode: u32,
    pub marker: u32,
}

/// Exact RGB565 expansion used by encode, with a compile-time output format.
#[inline]
fn rgb565_to_native32(px: u16) -> [u8; 4] {
    let r = ((px >> 11) & 31) as u32 * 255 / 31;
    let g = ((px >> 5) & 63) as u32 * 255 / 63;
    let b = (px & 31) as u32 * 255 / 31;
    (0xff00_0000 | (r << 16) | (g << 8) | b).to_ne_bytes()
}

pub struct Framebuffer {
    /// The display owner's listener, or none in every other process.
    ///
    /// DECLARED FIRST, AND THAT IS LOAD-BEARING. Rust drops struct
    /// fields in declaration order, and for a client the field drops are
    /// the whole of the teardown (`mapped` is false, so `Drop` returns
    /// on its first line). The owner's order is server, then TCON, then
    /// surface: the listener and any live claim go first, then the TCON
    /// parks, blanks and gives the clock back, and only then is the
    /// mapping it was reading unmapped. The `RefCell` is what
    /// [`Framebuffer::take_display_server`] needs, and it is in keeping:
    /// this struct already carries five `Cell`s and two `RefCell`s.
    server: RefCell<Option<crate::display::Server>>,
    #[cfg(feature = "paper-pure")]
    pure: Option<Rc<inkhub_platform_linux::paper_pure::Display>>,
    /// The reMarkable 2's software TCON, on the one board whose panel
    /// has no kernel behind it.
    ///
    /// THE PANEL'S THIRD STATE. This file had two: an mmapped fbdev node
    /// with the mxcfb ioctls behind it, and a heap stand-in that records
    /// what it was asked to send. The reMarkable 2 is neither. Its
    /// /dev/fb0 is the LCDIF's drive buffer and its timing controller is
    /// ours (`inkhub-platform-linux::swtcon`), so the pixels go into a
    /// heap surface the adapter owns, `send` calls the adapter's update
    /// instead of an ioctl, `wait_for_update` is its flush, and Drop
    /// parks and blanks the panel.
    ///
    /// The wire format lines up with no conversion pass: the crate reads
    /// each pixel as `(low_byte >> 1) & 0xf`, which for the RGB565 grey
    /// this file already packs is the top nibble of the eight-bit value.
    ///
    /// An `Rc` since the display owner round: the server holds the same
    /// `Display` through an `Rc<dyn PanelSink>`, and `Framebuffer`
    /// already holds a `*mut u8` so it is neither `Send` nor `Sync` and
    /// the reference count costs an increment.
    #[cfg(feature = "remarkable2")]
    tcon: Option<Rc<inkhub_platform_linux::swtcon::Display>>,
    /// The fbdev node, or none for the heap stand-in.
    ///
    /// It used to be `_file`, held only so that Drop would close it. It is
    /// read now: it is the descriptor every `MXCFB_SEND_UPDATE` goes down, and
    /// its absence is what tells this module it is a stand-in and must record
    /// rather than ioctl.
    file: Option<File>,
    map: *mut u8,
    map_len: usize,
    /// True when `map` came from mmap and Drop must unmap it. False for the
    /// heap stand-in the benchmark and the mapping tests blit into.
    mapped: bool,
    /// The update marker, which the ABI has a field for. It counts from one:
    /// zero is what a client that did not bother would send.
    marker: Cell<u32>,
    /// Set by the first update the driver accepted. From that moment the
    /// driver's own auto-refresh is passive for this node, so a failure after
    /// it is a frozen panel rather than a slower one, and is said out loud
    /// every single time.
    latched: Cell<bool>,
    /// Whether the "this driver has no mxcfb surface" line has been said. It
    /// is said once, because on a kernel without patch 0012 it would otherwise
    /// be said on every frame for ever.
    refused_said: Cell<bool>,
    /// What a stand-in WOULD have sent. Empty and never allocated on a real
    /// panel: `send` looks at `file` first.
    sent: RefCell<Vec<Sent>>,
    /// How many times a stand-in was asked to wait for the panel.
    waits: Cell<usize>,
    pub xres: usize,
    pub yres: usize,
    pub bpp: u32,
    pub line_length: usize,
    pub grayscale: bool,
    pub rotation: Rotation,
    /// The shared panel image, on the one board that has one: the
    /// owner's sealed memfd, or the client's mapping of the same one.
    ///
    /// SECOND LAST, so a client's `MAP_SHARED` mapping is gone before
    /// the socket closes. The other way round the claim is released
    /// while the dying child's mapping is still live and writable, and
    /// the session's whole-panel Home repaint can then be scribbled on
    /// by a child that is on its way out.
    /// Held for its Drop and for nothing else: the mapping's address is
    /// copied into `map` at the open, and the panel is painted through
    /// that, exactly as it is on the other two boards.
    #[allow(dead_code)]
    surface: Option<crate::display::Surface>,
    /// The client's end of the display protocol. LAST, for the reason
    /// beside `surface`.
    client: Option<crate::display::Client>,
}

/// What the panel says it is, and which way up it is, with nothing
/// mapped and nothing driven.
///
/// The measurement the reader takes before it lays a page out. On this
/// board it comes out of the profile; everywhere else it is the fbdev
/// node's own two ioctls.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PanelFacts {
    pub rotation: Rotation,
    pub xres: usize,
    pub yres: usize,
}

/// Open an fbdev node and ask it the two questions, with nothing mapped.
///
/// The `File` comes back because the caller that goes on to mmap needs
/// the descriptor; the caller that only measures drops it, which closes
/// the node. Neither takes the latch: the latch is taken by the first
/// update, and nothing here sends one.
fn screeninfo(path: &str) -> std::io::Result<(File, FbVarScreeninfo, FbFixScreeninfo)> {
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    let fd = file.as_raw_fd();

    let mut var = FbVarScreeninfo::default();
    let mut fix = FbFixScreeninfo {
        id: [0; 16],
        smem_start: 0,
        smem_len: 0,
        type_: 0,
        type_aux: 0,
        visual: 0,
        xpanstep: 0,
        ypanstep: 0,
        ywrapstep: 0,
        line_length: 0,
        mmio_start: 0,
        mmio_len: 0,
        accel: 0,
        capabilities: 0,
        reserved: [0; 2],
    };

    // SAFETY: both structs are repr(C) and match linux/fb.h for this ABI.
    unsafe {
        if libc::ioctl(fd, FBIOGET_VSCREENINFO, &mut var) < 0 {
            return Err(std::io::Error::last_os_error());
        }
        if libc::ioctl(fd, FBIOGET_FSCREENINFO, &mut fix) < 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok((file, var, fix))
}

fn app_sensor_y(y: usize, height: usize, mirror: bool) -> usize {
    let end=height.saturating_sub(1);
    let y=y.min(end);
    if mirror { end-y } else { y }
}

impl Framebuffer {
    /// Open the panel this board has, whichever of the four states it is
    /// in: an mmapped fbdev node, the software TCON, a client of a
    /// session that owns the TCON, or the recording stand-in.
    ///
    /// TWO LINES, and the body is [`Framebuffer::open_for`]. In the test
    /// container `/proc/device-tree/model` answers none of the three
    /// boards, so `require_supported()` is `Unsupported` and a test that
    /// went through here would return before it reached anything this
    /// round wrote. Every test hands `open_for` a profile by name
    /// instead, and `open` and `panel_facts` are then the only two
    /// callers of `require_supported()` in this file.
    pub fn open(path: &str) -> std::io::Result<Self> {
        let profile = crate::platform::require_supported()?;
        Self::open_for(profile, path)
    }

    /// The whole body of [`Framebuffer::open`], with the profile handed
    /// in rather than read.
    pub fn open_for(profile: &crate::platform::DeviceProfile, path: &str)
        -> std::io::Result<Self> {
        // THE CLIENT BRANCH LIVES ABOVE THE BACKEND DISPATCH, and it
        // names no `swtcon::` item. Not inside `open_swtcon`, whose
        // no-feature body returns `Unsupported`: a client branch in the
        // feature arm alone would ship a reader that cannot open a book
        // on this board. One place, one spelling, identical with the
        // feature on and off.
        if matches!(profile.display.backend, crate::platform::DisplayBackend::Remarkable2Swtcon
            | crate::platform::DisplayBackend::RemarkableVendorQt) {
            // SET AND EMPTY IS NOT SET. A presence test sent a binary
            // whose environment carried `INKHUB_DISPLAY_SOCKET=` down the
            // client path with an empty path and a connect failure,
            // rather than to the owner. Nothing in the tree sets it that
            // way; the discriminator between the two paths is the one
            // thing in this round that has to be exact.
            let socket = std::env::var_os(crate::display::SOCKET_VAR)
                .filter(|value| !value.is_empty());
            if let Some(socket) = socket {
                return Self::open_display_client(profile, std::path::Path::new(&socket));
            }
            let alternative = profile.id == crate::platform::DeviceId::Remarkable2
                && crate::platform::rm2_uses_swtcon(std::env::var("INKHUB_RM2_DISPLAY").ok().as_deref())?;
            return if profile.display.backend == crate::platform::DisplayBackend::RemarkableVendorQt && !alternative {
                Self::open_paper_pure()
            } else { Self::open_swtcon() };
        }
        let (file, var, fix) = screeninfo(path)?;
        let fd = file.as_raw_fd();

        if !supported_bpp(var.bits_per_pixel) {
            say!(
                "libra2-launcher2: fb {path}: expected 8, 16, 24 or 32 bits per pixel, \
                 found {}. Refusing to write a pixel format nothing here knows how to \
                 pack.",
                var.bits_per_pixel
            );
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "unsupported framebuffer bits_per_pixel",
            ));
        }

        let bytes = ((var.bits_per_pixel as usize) + 7) / 8;
        if (fix.line_length as usize) < var.xres as usize * bytes {
            say!(
                "libra2-launcher2: fb {path}: expected line_length of at least {} bytes \
                 for {} pixels at {} bpp, found {}.",
                var.xres as usize * bytes,
                var.xres,
                var.bits_per_pixel,
                fix.line_length
            );
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "framebuffer line_length is shorter than one row",
            ));
        }

        let map_len = fix.line_length as usize * var.yres as usize;
        // SAFETY: mapping exactly what the driver says it has, shared so the
        // deferred-io path sees our writes.
        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                map_len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        if map == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error());
        }

        let fb = Framebuffer {
            server: RefCell::new(None),
            #[cfg(feature = "remarkable2")]
            tcon: None,
            #[cfg(feature = "paper-pure")]
            pure: None,
            file: Some(file),
            map: map as *mut u8,
            map_len,
            mapped: true,
            marker: Cell::new(0),
            latched: Cell::new(false),
            refused_said: Cell::new(false),
            sent: RefCell::new(Vec::new()),
            waits: Cell::new(0),
            xres: var.xres as usize,
            yres: var.yres as usize,
            bpp: var.bits_per_pixel,
            line_length: fix.line_length as usize,
            grayscale: var.grayscale != 0,
            rotation: Rotation::from_env(),
            surface: None,
            client: None,
        };
        fb.take_control();
        Ok(fb)
    }

    /// The reMarkable 2: open the software TCON and paint into the
    /// surface it owns.
    ///
    /// `INKHUB_DISPLAY_DRY_RUN=1` stops before any of that. It opens
    /// neither /dev/fb0 nor the governor file and answers with the
    /// recording stand-in at the panel's own geometry, so a session can
    /// be started on the tablet with the stock UI up, prove that it
    /// finds its input nodes and its storage, and exit without the panel
    /// ever having been touched. It is the installer's verify step.
    #[cfg(feature = "remarkable2")]
    fn open_swtcon() -> std::io::Result<Self> {
        use inkhub_platform_linux::swtcon;
        if display_dry_run() {
            say!("libra2-launcher2: fb: INKHUB_DISPLAY_DRY_RUN=1: the panel, the governor and \
                  /dev/fb0 are left alone; this session records its updates instead of driving \
                  them");
            let surface = vec![0u8; swtcon::PANEL_WIDTH * swtcon::PANEL_HEIGHT * swtcon::SURFACE_BYTES_PER_PIXEL];
            let surface = Box::leak(surface.into_boxed_slice());
            // SAFETY: the surface is leaked, so it outlives the
            // Framebuffer, which is the whole of over_slice's contract.
            // No node and no TCON: `send` records what it was asked for
            // and `sent()` is what the dry run reports.
            return Ok(unsafe {
                Framebuffer::over_slice(swtcon::PANEL_WIDTH, swtcon::PANEL_HEIGHT, 16,
                    Rotation::None, surface)
            });
        }
        // ORDER AT BOOT, AND IT IS FIXED. The surface is created, sealed
        // and mapped first; then the TCON, which runs the device checks,
        // the real-time probe, the governor hold and the INIT clear;
        // then the listener binds. A kernel that refuses memfd_create or
        // F_ADD_SEALS therefore fails BEFORE the governor is held and
        // before a pixel is driven, holding nothing.
        let surface = crate::display::Surface::create(
            swtcon::PANEL_WIDTH, swtcon::PANEL_HEIGHT)?;
        // AND THE SEALS ARE GATED HERE, WHICH IS THE ONE PLACE THE
        // KERNEL UNDER THE CALL IS KNOWN. `Surface::create` never gates
        // on them, because the tests run under qemu-user against the
        // emulator's `fcntl` passthrough and a seal the test kernel
        // never applied is not a defect in this code. This line runs on
        // the board and nowhere else: the memfd keeps MFD_ALLOW_SEALING
        // after it crosses the socket, so an unsealed surface is one a
        // child can still add F_SEAL_FUTURE_WRITE to and freeze under
        // the generator. A refusal here is before the TCON, before the
        // governor and before a pixel, and it is bench step 2.
        if !surface.is_sealed() {
            return Err(std::io::Error::new(std::io::ErrorKind::Unsupported,
                "the panel surface would not seal on this kernel, so a child could freeze or \
                 shrink it under the generator; refusing to drive the panel at all"));
        }
        let map = surface.ptr();
        let map_len = surface.len();
        // SAFETY: the Surface is moved into the Framebuffer below and
        // the field order puts it after the TCON, so the mapping outlives
        // every read the adapter makes of it.
        let display = Rc::new(unsafe {
            swtcon::Display::open_over(std::path::Path::new("/"), None, None, map, map_len)?
        });
        // The coercion needs a site: `as` does not unsize, so
        // `display.clone() as Rc<dyn PanelSink>` does not compile. A
        // `let` with the trait-object type written out is that site.
        let sink: Rc<dyn crate::display::PanelSink> = display.clone();
        let mut server = crate::display::Server::bind(
            std::path::Path::new(crate::display::SOCKET_PATH), sink, &surface,
            swtcon::PANEL_WIDTH, swtcon::PANEL_HEIGHT)?;
        // The open took the clock (Display::open_under holds the governor
        // before the INIT clear, deliberately), so the poll bound has to
        // bring the first relax up.
        server.note_governor_hold();
        say!("libra2-launcher2: fb: the display owner is up on {} ({} bytes of shared surface)",
            crate::display::SOCKET_PATH, map_len);
        Ok(Framebuffer {
            server: RefCell::new(Some(server)),
            tcon: Some(display),
            #[cfg(feature = "paper-pure")]
            pure: None,
            file: None,
            map,
            map_len,
            // The surface belongs to `display::Surface`, whose own Drop
            // unmaps and closes: Drop here unmaps nothing.
            mapped: false,
            marker: Cell::new(0),
            latched: Cell::new(false),
            refused_said: Cell::new(false),
            sent: RefCell::new(Vec::new()),
            waits: Cell::new(0),
            xres: swtcon::PANEL_WIDTH,
            yres: swtcon::PANEL_HEIGHT,
            bpp: 16,
            line_length: swtcon::SURFACE_LINE_LENGTH,
            grayscale: false,
            // Native portrait: the panel is 1404 by 1872 the way the UI
            // draws it, and nothing here turns anything.
            rotation: Rotation::None,
            surface: Some(surface),
            client: None,
        })
    }

    #[cfg(feature = "paper-pure")]
    fn open_paper_pure() -> std::io::Result<Self> {
        use inkhub_platform_linux::paper_pure::{Display, WIDTH, HEIGHT};
        let surface = crate::display::Surface::create(WIDTH, HEIGHT)?;
        if !surface.is_sealed() {
            return Err(std::io::Error::new(std::io::ErrorKind::Unsupported,
                "Paper Pure requires a sealed shared surface"));
        }
        // The surface is placed after the adapter in the struct's drop order.
        // The adapter's child is stopped before this mapping is released.
        let mut fb = unsafe {
            std::ptr::write_bytes(surface.ptr(), 0xff, surface.len());
            Self::over_slice(WIDTH, HEIGHT, 16, Rotation::None,
                std::slice::from_raw_parts_mut(surface.ptr(), surface.len()))
        };
        if !display_dry_run() {
            let adapter = Rc::new(unsafe { Display::open_over(surface.as_raw_fd(), surface.ptr(), surface.len())? });
            let sink: Rc<dyn crate::display::PanelSink> = adapter.clone();
            let server = crate::display::Server::bind(std::path::Path::new(crate::display::SOCKET_PATH),
                sink, &surface, WIDTH, HEIGHT)?;
            fb.pure = Some(adapter);
            fb.server = RefCell::new(Some(server));
        }
        fb.surface = Some(surface);
        Ok(fb)
    }
    #[cfg(not(feature = "paper-pure"))]
    fn open_paper_pure() -> std::io::Result<Self> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "Paper Pure display owner feature is not built"))
    }
    #[cfg(feature = "paper-pure")]
    pub fn paper_pure(&self) -> Option<&inkhub_platform_linux::paper_pure::Display> { self.pure.as_deref() }

    /// THE PANEL'S FOURTH STATE: a client of the session that owns the
    /// timing controller.
    ///
    /// This process paints into the same pixels the generator reads,
    /// through the same blit code, and every update that would have been
    /// an ioctl or an adapter call becomes a frame on a unix socket. It
    /// opens no node, holds no governor and links no software TCON,
    /// which is how the reader and the twelve apps reach this board
    /// without linking a GPL-3.0-or-later crate.
    fn open_display_client(profile: &crate::platform::DeviceProfile, socket: &std::path::Path)
        -> std::io::Result<Self> {
        let width = profile.display.width as usize;
        let height = profile.display.height as usize;
        let (client, surface) = crate::display::Client::connect(socket, width, height)?;
        let map = surface.ptr();
        let map_len = surface.len();
        Ok(Framebuffer {
            server: RefCell::new(None),
            // The client links no software TCON and holds no panel: this
            // attribute is here because the field itself is behind the
            // feature, and this is the one literal written in code that
            // compiles both ways.
            #[cfg(feature = "remarkable2")]
            tcon: None,
            #[cfg(feature = "paper-pure")]
            pure: None,
            file: None,
            map,
            map_len,
            // The Surface owns its own mapping.
            mapped: false,
            marker: Cell::new(0),
            latched: Cell::new(false),
            refused_said: Cell::new(false),
            sent: RefCell::new(Vec::new()),
            waits: Cell::new(0),
            xres: client.xres(),
            yres: client.yres(),
            bpp: 16,
            line_length: client.line_length(),
            grayscale: false,
            // Flat and deliberate, and not `Rotation::from_env()`: the
            // owner's own arm hard-codes it too, and the reader compares
            // the measurement's logical size against the real open's and
            // closes the book on a disagreement. All three answers on
            // this board have to be the same one.
            rotation: Rotation::None,
            surface: Some(surface),
            client: Some(client),
        })
    }

    /// The same board in a binary built without the `remarkable2`
    /// feature: there is no software TCON linked in, so there is nothing
    /// to drive the panel with, and that is said rather than guessed at.
    #[cfg(not(feature = "remarkable2"))]
    fn open_swtcon() -> std::io::Result<Self> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported,
            "this binary was built without the remarkable2 feature, so it carries no software \
             TCON and cannot drive this board's panel"))
    }

    /// Take explicit control of a freshly opened panel BEFORE a pixel is
    /// written into it.
    ///
    /// Round 14n, from the bench on the working reader, 5 September 2026:
    /// every frame that followed a panel hand-over went down in parts, the
    /// top of the page and then the bottom, and only then flashed and drew
    /// again. The landing screen after a Back, the page after a tap on a
    /// book, the sleeping face, the wake's page: all of them, and never the
    /// ordinary screen changes on a panel this process already held.
    ///
    /// The kernel log said why, to the millisecond. The latch belongs to the
    /// client that took it (patch 0015) and is released when that client
    /// closes the node, so at every hand-over the driver logged "explicit
    /// update control released; deferred-io auto-refresh resumes" - and the
    /// process that opened next did not take it back until its FIRST update,
    /// which comes after the whole frame has been composed and copied into
    /// the mapping. In between, fbdev's deferred-io did what it does with a
    /// mapping nobody has claimed: it noticed the written pages on its 50 ms
    /// timer and drove them, in the order they were written, with the
    /// driver's own waveform. For the face that gap was 1.5 seconds.
    ///
    /// So control is taken here, on open, with an update the eye cannot see:
    /// one pixel, AUTO partial, over content that has not changed, which the
    /// driver builds as empty and does not drive (patch 0022) but which sets
    /// the latch first (patch 0012). From this line on nothing reaches the
    /// glass but this module's own updates, which is the rule the rest of
    /// the file already states.
    ///
    /// Only a real panel. The stand-ins record what they are asked to send
    /// and every test counts those, so a claim on a stand-in would be one
    /// phantom update in every count. On a kernel without the mxcfb surface
    /// the ioctl is refused and this says so once, exactly as `send` does.
    fn take_control(&self) {
        // Stock reMarkable has no Kobo deferred-io takeover latch. Its first
        // update must be the composed frame, not an unchanged one-pixel drive.
        if !mxcfb::needs_explicit_takeover() { return; }
        let Some(file) = self.file.as_ref() else {
            return;
        };
        let update = mxcfb::MxcfbUpdateData::new(
            mxcfb::MxcfbRect { top: 0, left: 0, width: 1, height: 1 },
            mxcfb::WAVEFORM_MODE_AUTO,
            mxcfb::UPDATE_MODE_PARTIAL,
            self.next_marker(),
        );
        match mxcfb::send_update(file.as_raw_fd(), &update) {
            Ok(()) => {
                self.latched.set(true);
                say!(
                    "libra2-launcher2: fb: explicit update control taken on open, with one \
                     unchanged pixel, so nothing is driven before this process's first frame"
                );
            }
            Err(e) => {
                if !self.refused_said.replace(true) {
                    say!(
                        "libra2-launcher2: fb: this kernel refused MXCFB_SEND_UPDATE on open \
                         ({e}), so deferred-io will drive the first frame in parts. Said once."
                    );
                }
            }
        }
    }

    /// Size of the portrait surface the UI should render into.
    pub fn logical_size(&self) -> (usize, usize) {
        self.rotation.logical_size(self.xres, self.yres)
    }

    /// Map a pixel in the portrait surface to its place on the panel.
    ///
    /// This is the definition of what each `Rotation` MEANS. Everything else
    /// in this file, including the tiled fast path, is required to agree with
    /// it, and is checked against it by `debug_assert` and by the tests.
    #[inline]
    fn map_xy(&self, x: usize, y: usize, lw: usize, lh: usize) -> (usize, usize) {
        match self.rotation {
            Rotation::None => (x, y),
            Rotation::Cw90 => (self.xres - 1 - y, x),
            Rotation::Cw180 => (lw - 1 - x, lh - 1 - y),
            Rotation::Cw270 => (y, self.yres - 1 - x),
        }
    }

    /// Turn a point in the PANEL's frame back into the portrait UI's frame.
    ///
    /// The inverse of map_xy, and it has to stay the inverse: the touch axes
    /// are byte-identical to the fb mode (DEVIATIONS 5858), so the same
    /// quarter turn that puts a pixel on the glass puts a finger on a widget.
    /// Deriving it from the same Rotation is what stops the two drifting.
    pub fn touch_to_logical(&self, fx: usize, fy: usize) -> (usize, usize) {
        self.rotation.touch_to_logical(self.xres, self.yres, fx, fy)
    }

    /// Apps already apply their horizontal sensor mirror. Apply the device's
    /// vertical sensor direction here before the framebuffer rotation, so all
    /// apps share the reMarkable mapping. Reader and launcher map both axes
    /// themselves and continue using the geometric inverse above.
    pub fn app_touch_to_logical(&self, fx: usize, fy: usize) -> (usize, usize) {
        static MIRROR_Y: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let mirror = *MIRROR_Y.get_or_init(crate::platform::touch_mirror_y);
        self.touch_to_logical(fx, app_sensor_y(fy,self.yres,mirror))
    }

    /// A panel in ordinary memory rather than an mmap of /dev/fb0.
    ///
    /// The preview harness uses it to put a rendered portrait frame through
    /// the REAL blit, in each of the four rotations, and write out what the
    /// glass would hold. A preview that turned the image itself would be
    /// showing the owner a picture this code cannot produce.
    ///
    /// It has no fbdev node, so it must never issue an ioctl: there is no
    /// descriptor to issue one against. Every update it is asked for is
    /// RECORDED instead, which is what makes the whole of `libra2-ui/src/refresh.rs`'s
    /// choice table checkable here - see [`Framebuffer::sent`].
    ///
    /// # Safety
    ///
    /// `mem` must outlive the returned Framebuffer: the pointer is kept and
    /// nothing here borrows it. `mapped` is false, so Drop unmaps nothing.
    pub unsafe fn over_slice(
        xres: usize,
        yres: usize,
        bpp: u32,
        rotation: Rotation,
        mem: &mut [u8],
    ) -> Framebuffer {
        let bytes = ((bpp as usize) + 7) / 8;
        let layout = Layout { xres, yres, bpp, line_length: xres * bytes, rotation };
        // SAFETY: the caller's own contract, passed straight through.
        unsafe { Framebuffer::over_layout(layout, mem) }
    }

    /// The same panel in ordinary memory, at a stride the caller names.
    ///
    /// [`Native`] is the only caller that needs the stride: a surface kept in
    /// the panel's own layout has to carry the mapping's PADDING as well as
    /// its pixels, or the copy that puts it on the glass would not be one
    /// contiguous run. `over_slice` is this with the stride the pixels imply.
    ///
    /// # Safety
    ///
    /// `mem` must outlive the returned Framebuffer: the pointer is kept and
    /// nothing here borrows it. `mapped` is false, so Drop unmaps nothing.
    unsafe fn over_layout(layout: Layout, mem: &mut [u8]) -> Framebuffer {
        assert!(supported_bpp(layout.bpp), "stand-in panel has a pixel format nothing packs");
        assert!(
            layout.line_length >= layout.xres * (((layout.bpp as usize) + 7) / 8),
            "stand-in panel's stride is shorter than one row"
        );
        assert_eq!(mem.len(), layout.bytes(), "stand-in panel is the wrong size");
        Framebuffer {
            server: RefCell::new(None),
            // No panel of any kind: no node to ioctl and no TCON to
            // drive. `send` records instead: see `sent`.
            #[cfg(feature = "remarkable2")]
            tcon: None,
            #[cfg(feature = "paper-pure")]
            pure: None,
            file: None,
            map: mem.as_mut_ptr(),
            map_len: mem.len(),
            mapped: false,
            marker: Cell::new(0),
            latched: Cell::new(false),
            refused_said: Cell::new(false),
            sent: RefCell::new(Vec::new()),
            waits: Cell::new(0),
            xres: layout.xres,
            yres: layout.yres,
            bpp: layout.bpp,
            line_length: layout.line_length,
            grayscale: false,
            rotation: layout.rotation,
            surface: None,
            client: None,
        }
    }

    /// Everything a surface has to be turned into before it can be copied
    /// into this mapping in one go. See [`Native`].
    pub fn layout(&self) -> Layout {
        Layout {
            xres: self.xres,
            yres: self.yres,
            bpp: self.bpp,
            line_length: self.line_length,
            rotation: self.rotation,
        }
    }

    /// Bytes one pixel occupies on the panel. Bounded by `supported_bpp`.
    #[inline]
    fn px_bytes(&self) -> usize {
        ((self.bpp as usize) + 7) / 8
    }

    /// Pack one RGB565 source pixel into `out` in whatever the panel wants.
    ///
    /// Byte-for-byte the arithmetic the old per-pixel `put` did, so a frame
    /// blitted through the new path is indistinguishable from one blitted
    /// through the old. The tests assert exactly that.
    #[inline]
    fn encode(&self, px: u16, out: &mut [u8]) {
        // 16bpp is the identity, not an approximation of it: the widen-to-8
        // and narrow-back-to-5/6 round trip below returns every one of the
        // 65,536 source values unchanged, which
        // `sixteen_bpp_encode_is_the_identity` proves exhaustively. Skipping
        // the arithmetic is what lets the gather loop run at memory speed on
        // the format this panel actually reports.
        if self.bpp == 16 {
            out[..2].copy_from_slice(&px.to_ne_bytes());
            return;
        }
        let r = (((px >> 11) & 0x1f) as u32 * 255 / 31) as u8;
        let g = (((px >> 5) & 0x3f) as u32 * 255 / 63) as u8;
        let b = ((px & 0x1f) as u32 * 255 / 31) as u8;
        match self.bpp {
            8 => {
                // Rec.601 luma - the EPDC wants a grey, not a colour.
                out[0] = ((r as u32 * 77 + g as u32 * 150 + b as u32 * 29) >> 8) as u8;
            }
            16 => {
                // Unreachable: taken by the fast path above. Kept as the
                // definition the fast path is checked against.
                let v: u16 =
                    (((r as u16) & 0xf8) << 8) | (((g as u16) & 0xfc) << 3) | ((b as u16) >> 3);
                out[..2].copy_from_slice(&v.to_ne_bytes());
            }
            24 => {
                out[0] = b;
                out[1] = g;
                out[2] = r;
            }
            _ => {
                let v: u32 = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32) | 0xff00_0000;
                out[..4].copy_from_slice(&v.to_ne_bytes());
            }
        }
    }

    /// Copy one finished run of destination bytes onto the panel.
    ///
    /// One call is one burst the panel's memory has to absorb, which is the
    /// quantity this whole module exists to minimise, so the tests count them.
    #[inline]
    fn write_run(&self, off: usize, bytes: &[u8]) {
        #[cfg(test)]
        {
            tests::RUNS.with(|c| c.set(c.get() + 1));
            // Per run, so a run that abuts the previous one on the same
            // destination row counts its boundary line twice. That
            // overstates the new path and never the old one.
            tests::LINES.with(|c| c.set(c.get() + ((off % 64) + bytes.len()).div_ceil(64)));
        }
        if off + bytes.len() > self.map_len {
            if !WARNED_OUT_OF_MAP.swap(true, Ordering::Relaxed) {
                say!(
                    "libra2-launcher2: fb: a blit run ended at byte {} but the mapping is \
                     {} bytes ({}x{}, line {}). Expected every run to be clamped inside \
                     the panel before it got here. Dropping it; the screen will be wrong.",
                    off + bytes.len(),
                    self.map_len,
                    self.xres,
                    self.yres,
                    self.line_length
                );
            }
            return;
        }
        // SAFETY: bounds checked against the mapping length immediately above,
        // and `bytes` is a distinct stack buffer so the copy cannot overlap.
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.map.add(off), bytes.len());
        }
    }

    /// Blit a rectangle of the rendered portrait surface onto the panel.
    ///
    /// `src` is the whole logical surface, `src_stride` pixels per row, and
    /// the rect is in logical (portrait) coordinates. This is the path the
    /// render loop should use: it hands over the whole damaged rect, which is
    /// what lets the destination be walked in row order.
    ///
    /// PRIVATE since round 16a, and it has to be: a blit with no update behind
    /// it stops reaching the glass the moment the driver is latched. [`Paint`]
    /// is the way in, and it is reached only through [`Framebuffer::paint`],
    /// which always sends.
    fn blit_rect(
        &self,
        src: &[slint::platform::software_renderer::Rgb565Pixel],
        src_stride: usize,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
    ) {
        self.blit_from(src, src_stride, x, y, x, y, w, h, Quantise::Off, Ink::Normal);
    }

    /// The same blit, with the greys thrown away on the way past.
    ///
    /// The quantiser reads the SOURCE and writes the panel; the rendered
    /// surface is left exactly as Slint drew it. That is deliberate: the
    /// surface is Slint's own `ReusedBuffer` and it is entitled to hold what
    /// it last rendered, so a launcher that thresholded it in place would be
    /// telling the renderer a lie about what is on the glass and would leave
    /// hard-edged pixels behind in any region a later frame did not repaint.
    /// The cost of not doing it in place is nothing: the rotated path already
    /// touches every pixel one at a time to encode it.
    ///
    /// See libra2-ui/src/twotone.rs for which rectangles get this and why. Private for
    /// `blit_rect`'s reason.
    #[allow(clippy::too_many_arguments)]
    fn blit_rect_quantised(
        &self,
        src: &[slint::platform::software_renderer::Rgb565Pixel],
        src_stride: usize,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        quantise: Quantise,
        ink: Ink,
    ) {
        self.blit_from(src, src_stride, x, y, x, y, w, h, quantise, ink);
    }

    /// Where on the PANEL a blit of this logical rectangle lands: left, top,
    /// width, height in the framebuffer's own frame, or none if it would
    /// write nothing.
    ///
    /// # Why the panel's frame and not the UI's
    ///
    /// Because that is the frame `MXCFB_SEND_UPDATE` speaks. The driver clamps
    /// the region it is handed against `epdc_mem_width` and `epdc_mem_height`
    /// (patch 0012), which are the panel's landscape dimensions, and a
    /// launcher that sent it a portrait rectangle would be naming a region on
    /// a panel that does not exist.
    ///
    /// On this device that transpose is not a formality. The panel is
    /// 1680x1264 and the UI is portrait 1264x1680, so the shipped rotation is
    /// a quarter turn and the framebuffer's ROW axis is the logical surface's
    /// X axis. A rectangle that is short and wide in the UI is tall and narrow
    /// on the panel and the other way about. Both corners go through `map_xy`,
    /// which is the one definition of what a rotation means, so this cannot
    /// drift from the blit it describes.
    pub fn surface_rect(
        &self,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
    ) -> Option<(usize, usize, usize, usize)> {
        let (lw, lh) = self.logical_size();
        if w == 0 || h == 0 || x >= lw || y >= lh {
            return None;
        }
        let w = w.min(lw - x);
        let h = h.min(lh - y);
        let (x0, y0) = self.map_xy(x, y, lw, lh);
        let (x1, y1) = self.map_xy(x + w - 1, y + h - 1, lw, lh);
        Some((
            x0.min(x1),
            y0.min(y1),
            x0.abs_diff(x1) + 1,
            y0.abs_diff(y1) + 1,
        ))
    }

    /// Which framebuffer ROWS a blit of this logical rectangle would write
    /// to, as a half-open range, or none if it would write nothing.
    ///
    /// # Why rows, and why this is not a curiosity
    ///
    /// It is the row half of [`surface_rect`], and it is still the number that
    /// prices a paint. Until round 16a it was the WHOLE answer: nothing in
    /// this binary told the driver what had changed, so fbdev's deferred-io
    /// worked it out by watching which PAGES of the mapping were written, and
    /// the DRM helper turned a page range back into a rectangle the only way
    /// it can - full-width rows from the first touched row to the last.
    ///
    /// The launcher names its own region now, so the width is no longer thrown
    /// away on the way to the driver. What has not changed is the cost: a
    /// damaged rectangle that is short and wide in the UI is expensive because
    /// it is many panel rows, and one that is tall and narrow is cheap. The
    /// keyboard band is 1160 px wide, so a repaint of the whole band is still
    /// 1160 rows - the `0,51 1680x1161` that every update in the round 7k
    /// trace carried - and it is still why a partial blit starts with Slint's
    /// dirty region rather than with the blit.
    pub fn rows_for_rect(
        &self,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
    ) -> Option<std::ops::Range<usize>> {
        self.surface_rect(x, y, w, h).map(|(_, top, _, height)| top..top + height)
    }

    /// Blit the whole rendered portrait surface. What the return-from-an-app
    /// repaint wants: the panel holds another program's pixels and every row
    /// has to be replaced. Private for `blit_rect`'s reason.
    fn blit_frame(
        &self,
        src: &[slint::platform::software_renderer::Rgb565Pixel],
        src_stride: usize,
        ink: Ink,
    ) {
        let (lw, lh) = self.logical_size();
        self.blit_from(src, src_stride, 0, 0, 0, 0, lw, lh, Quantise::Off, ink);
    }

    /// The one blit. `src`/`src_stride`/`sx`/`sy` say where the pixels are;
    /// `dx`/`dy`/`w`/`h` say where they go in the logical surface.
    #[allow(clippy::too_many_arguments)]
    fn blit_from(
        &self,
        src: &[slint::platform::software_renderer::Rgb565Pixel],
        src_stride: usize,
        sx: usize,
        sy: usize,
        dx: usize,
        dy: usize,
        w: usize,
        h: usize,
        quantise: Quantise,
        ink: Ink,
    ) {
        if src_stride == 0 || w == 0 || h == 0 {
            return;
        }
        let (lw, lh) = self.logical_size();
        if dx >= lw || dy >= lh {
            return;
        }

        // Clamp to the panel and to what the source actually holds, so every
        // index below is in range without a per-pixel check.
        let rows_avail = (src.len() / src_stride).saturating_sub(sy);
        let cols_avail = src_stride.saturating_sub(sx);
        let dw = w.min(lw - dx).min(cols_avail);
        let dh = h.min(lh - dy).min(rows_avail);
        if dw == 0 || dh == 0 {
            return;
        }

        // Select format and direction once per rectangle. The common quarter-turn
        // path then has neither a quantiser nor a pixel-format match in its loop.
        if quantise == Quantise::Off && ink == Ink::Normal {
            match (self.bpp, self.rotation) {
                (16, Rotation::Cw90) => {
                    self.blit_quarter_rgb::<2, true>(
                        src,
                        src_stride,
                        sx,
                        sy,
                        dx,
                        dy,
                        dw,
                        dh,
                        u16::to_ne_bytes,
                    );
                    return;
                }
                (16, Rotation::Cw270) => {
                    self.blit_quarter_rgb::<2, false>(
                        src,
                        src_stride,
                        sx,
                        sy,
                        dx,
                        dy,
                        dw,
                        dh,
                        u16::to_ne_bytes,
                    );
                    return;
                }
                (32, Rotation::Cw90) => {
                    self.blit_quarter_rgb::<4, true>(
                        src,
                        src_stride,
                        sx,
                        sy,
                        dx,
                        dy,
                        dw,
                        dh,
                        rgb565_to_native32,
                    );
                    return;
                }
                (32, Rotation::Cw270) => {
                    self.blit_quarter_rgb::<4, false>(
                        src,
                        src_stride,
                        sx,
                        sy,
                        dx,
                        dy,
                        dw,
                        dh,
                        rgb565_to_native32,
                    );
                    return;
                }
                _ => {}
            }
        }
        let bytes = self.px_bytes();
        match self.rotation {
            // The panel's rows ARE the surface's rows. Copy them straight
            // across, forwards or reversed.
            Rotation::None | Rotation::Cw180 => {
                let reversed = self.rotation == Rotation::Cw180;
                let fx0 = if reversed { lw - dx - dw } else { dx };
                let mut buf = [0u8; BURST * MAX_PX_BYTES];
                // DARK MODE'S OWN ROW, and it is here because without it the
                // fold is slower than the thing it replaced. At 16 bpp with no
                // rotation and no quantiser the ordinary path is a memcpy per
                // row, and a complement threaded through the general loop
                // leaves that for a per-pixel `apply` and `encode`: measured on
                // the Max, 0.12 ms became 3.17 ms over one 1404x1872 frame,
                // against 0.34 ms for the three passes the fold was replacing.
                // So the complemented case gets the memcpy's own shape - one
                // pass of `!` into one buffer, one run a row - and the frame is
                // still never written to: 0.20 ms, which is the saving the fold
                // was for. One allocation a blit, not a row.
                let mut complemented: Vec<u8> = if !reversed && bytes == 2
                    && quantise == Quantise::Off && ink == Ink::Inverted {
                    vec![0u8; dw * 2]
                } else {
                    Vec::new()
                };
                for j in 0..dh {
                    let dyy = dy + j;
                    let fy = if reversed { lh - 1 - dyy } else { dyy };
                    debug_assert_eq!(
                        self.map_xy(if reversed { dx + dw - 1 } else { dx }, dyy, lw, lh),
                        (fx0, fy),
                        "the fast path and map_xy disagree about {:?}",
                        self.rotation
                    );
                    let base = (sy + j) * src_stride + sx;
                    let row = &src[base..base + dw];
                    if !reversed && bytes == 2 && quantise == Quantise::Off
                        && ink == Ink::Normal {
                        // Same rows, same order, and at 16bpp `encode` is the
                        // identity: this is a memcpy and nothing else.
                        // SAFETY: Rgb565Pixel is a repr(transparent) u16, and
                        // the run is inside the mapping (write_run checks).
                        let raw = unsafe {
                            std::slice::from_raw_parts(row.as_ptr() as *const u8, dw * 2)
                        };
                        self.write_run(fy * self.line_length + fx0 * bytes, raw);
                        continue;
                    }
                    if !complemented.is_empty() {
                        for (out, px) in complemented.chunks_exact_mut(2).zip(row.iter()) {
                            out.copy_from_slice(&(!px.0).to_ne_bytes());
                        }
                        self.write_run(fy * self.line_length + fx0 * bytes, &complemented);
                        continue;
                    }
                    let mut k = 0;
                    while k < dw {
                        let n = BURST.min(dw - k);
                        for t in 0..n {
                            let s = if reversed { dw - 1 - (k + t) } else { k + t };
                            // The quantiser is keyed to the pixel's place in
                            // the LOGICAL surface, never to its place in this
                            // run. See twotone::BAYER.
                            let px = twotone::apply(
                                quantise, twotone::ink(ink, row[s].0), dx + s, dy + j);
                            self.encode(px, &mut buf[t * bytes..]);
                        }
                        self.write_run(fy * self.line_length + (fx0 + k) * bytes, &buf[..n * bytes]);
                        k += n;
                    }
                }
            }
            // A quarter turn: the panel's rows are the surface's COLUMNS.
            // So walk the SOURCE column-wise, one column per destination row,
            // and hand each finished column over as a single contiguous run.
            //
            // The ib tiling is what makes the column-wise source read cheap:
            // it keeps the window to TILE_ROWS x TILE_COLS pixels (8 KiB at
            // 16bpp), so every line the first column pulls in is still
            // resident when the next 63 columns want it. Without it the read
            // would stride the whole 4.25 MB frame and trade one cache
            // problem for another.
            Rotation::Cw90 | Rotation::Cw270 => {
                let reversed = self.rotation == Rotation::Cw90;
                // One destination run, reused. TILE_ROWS pixels is 128 bytes
                // at 16bpp: two full cache lines per store, against one line
                // per pixel the old way.
                let mut run = [0u8; TILE_ROWS * MAX_PX_BYTES];

                let mut jb = 0;
                while jb < dh {
                    let th = TILE_ROWS.min(dh - jb);
                    let mut ib = 0;
                    while ib < dw {
                        let tw = TILE_COLS.min(dw - ib);
                        for i in 0..tw {
                            let dxx = dx + ib + i;
                            let (fy, fx0) = if reversed {
                                (dxx, self.xres - (dy + jb) - th)
                            } else {
                                (self.yres - 1 - dxx, dy + jb)
                            };
                            debug_assert_eq!(
                                self.map_xy(
                                    dxx,
                                    if reversed { dy + jb + th - 1 } else { dy + jb },
                                    lw,
                                    lh
                                ),
                                (fx0, fy),
                                "the fast path and map_xy disagree about {:?}",
                                self.rotation
                            );

                            let mut at = (sy + jb) * src_stride + sx + ib + i;
                            for j in 0..th {
                                debug_assert!(at < src.len());
                                // SAFETY: dh and dw were clamped against
                                // src.len() / src_stride and src_stride above,
                                // so at < src.len() for every j < th, i < tw.
                                let px = unsafe { src.get_unchecked(at) }.0;
                                at += src_stride;
                                let k = if reversed { th - 1 - j } else { j };
                                // Logical coordinates, as on the unrotated
                                // path: this column of the panel is a ROW of
                                // the surface, and the dither has to key off
                                // the surface or the same pixel would come
                                // out differently under a quarter turn.
                                let px =
                                    twotone::apply(quantise, twotone::ink(ink, px), dxx, dy + jb + j);
                                self.encode(px, &mut run[k * bytes..]);
                            }
                            self.write_run(
                                fy * self.line_length + fx0 * bytes,
                                &run[..th * bytes],
                            );
                        }
                        ib += tw;
                    }
                    jb += th;
                }
            }
        }
    }

    /// Inputs have already been clipped by blit_from. Keep the same small
    /// source tiles and contiguous destination writes as the general path.
    #[allow(clippy::too_many_arguments)]
    fn blit_quarter_rgb<const BYTES: usize, const REVERSED: bool>(
        &self,
        src: &[slint::platform::software_renderer::Rgb565Pixel],
        stride: usize,
        sx: usize,
        sy: usize,
        dx: usize,
        dy: usize,
        width: usize,
        height: usize,
        pack: impl Fn(u16) -> [u8; BYTES],
    ) {
        let mut run = [0u8; TILE_ROWS * MAX_PX_BYTES];
        for jb in (0..height).step_by(TILE_ROWS) {
            let rows = TILE_ROWS.min(height - jb);
            for ib in (0..width).step_by(TILE_COLS) {
                for i in 0..TILE_COLS.min(width - ib) {
                    let x = dx + ib + i;
                    let (fy, fx) = if REVERSED {
                        (x, self.xres - dy - jb - rows)
                    } else {
                        (self.yres - 1 - x, dy + jb)
                    };
                    let mut at = (sy + jb) * stride + sx + ib + i;
                    for j in 0..rows {
                        // SAFETY: blit_from clips width to the source stride and
                        // height to complete source rows before calling us.
                        let px = unsafe { src.get_unchecked(at) }.0;
                        at += stride;
                        let k = if REVERSED { rows - 1 - j } else { j };
                        run[k * BYTES..(k + 1) * BYTES].copy_from_slice(&pack(px));
                    }
                    self.write_run(fy * self.line_length + fx * BYTES, &run[..rows * BYTES]);
                }
            }
        }
    }

    // --------------------------------------------------- asking the driver

    /// Paint, and then tell the driver exactly once what was painted.
    ///
    /// The only way into this panel's memory. Every blit lives on [`Paint`],
    /// [`Paint`] cannot be constructed anywhere else, and this function always
    /// sends when the closure returns - so there is no arrangement of calls
    /// that writes a pixel the driver is not told about, which is the one
    /// thing the explicit-update latch makes unforgiving.
    ///
    /// One update per paint, over the union of the rectangles blitted, unless
    /// the [`Refresh`] asks for the whole panel. The terminal is why: it
    /// repaints a rectangle per changed cell and would otherwise issue one
    /// ioctl per cell, each with its own working-buffer build and its own
    /// waveform drive. The union is one build and one drive.
    ///
    /// Returns the update marker, or none when the closure painted nothing at
    /// all - which is the ordinary state of an idle pass, and is not a fault.
    pub fn paint(&self, refresh: Refresh, f: impl FnOnce(&mut Paint<'_>)) -> Option<u32> {
        let mut p = Paint {
            fb: self,
            refresh,
            union: None,
            // Vacuously true until something is painted, and `finish` refuses
            // to act on it unless something was.
            all_two_level: true,
            ink: Ink::Normal,
        };
        f(&mut p);
        p.finish()
    }

    /// Block until the panel has been driven, or say why it could not be
    /// waited for.
    ///
    /// See `mxcfb::wait_for_update_complete` for what the driver does with the
    /// marker (nothing: it waits for every outstanding update, which is a
    /// superset) and for why the bound on it is the kernel's own eight-second
    /// completion timeout rather than one this process could impose.
    pub fn wait_for_update(&self, marker: u32) -> std::io::Result<()> {
        #[cfg(feature = "paper-pure")]
        if let Some(pure) = &self.pure {
            return pure.wait(marker).inspect_err(|_| note_panel_fault());
        }
        // The reMarkable 2, as a client: the owner answers when its own
        // probe says the runtime drained. A NotNow here is Ok(()) with a
        // line and not an error: the update was accepted and the pixels
        // were copied, and only the completion wait was cut short.
        if let Some(client) = self.client.as_ref() {
            return match client.wait(marker)? {
                crate::display::Verdict::Marker(_) => Ok(()),
                crate::display::Verdict::NotNow => {
                    say!("libra2-launcher2: fb: the display owner parked the panel while this \
                          frame was still being driven; the pixels were taken and the wait was \
                          cut short.");
                    Ok(())
                }
                crate::display::Verdict::Refused => {
                    say!("libra2-launcher2: fb: the display owner refused the wait for marker \
                          {marker}.");
                    Ok(())
                }
                crate::display::Verdict::Fault => {
                    note_panel_fault();
                    Err(std::io::Error::new(std::io::ErrorKind::TimedOut,
                        "the panel failed while this frame was being driven"))
                }
            };
        }
        // The reMarkable 2: the drive is complete when the generator has
        // encoded every queued message and vsync has panned every
        // published slot and parked. A deadline miss comes back as an
        // error and is fatal to the session: the detector has already
        // blanked the panel.
        #[cfg(feature = "remarkable2")]
        if let Some(tcon) = self.tcon.as_ref() {
            return tcon.wait(marker).inspect_err(|_| note_panel_fault());
        }
        let Some(file) = self.file.as_ref() else {
            self.waits.set(self.waits.get() + 1);
            return Ok(());
        };
        mxcfb::wait_for_update_complete(file.as_raw_fd(), marker)
    }

    /// The reMarkable 2's software TCON, for the session's sleep path
    /// and its status lines. None on every other board and in a dry run.
    #[cfg(feature = "remarkable2")]
    pub fn swtcon(&self) -> Option<&inkhub_platform_linux::swtcon::Display> {
        self.tcon.as_deref()
    }

    /// True when the panel of this board is driven by a software TCON of
    /// ours rather than by a kernel: what the session gates its sleep
    /// path and its fatal display faults on.
    pub fn drives_its_own_panel(&self) -> bool {
        #[cfg(feature = "paper-pure")]
        if self.pure.is_some() { return true; }
        #[cfg(feature = "remarkable2")]
        { return self.tcon.is_some(); }
        #[cfg(not(feature = "remarkable2"))]
        { false }
    }

    /// How big the panel is and which way up it is, without opening it.
    ///
    /// The reader's measurement open: it needs the surface's size and
    /// rotation before the engine can lay a page out, and it must not be
    /// an opener of the node while it does, because the mxcfb latch
    /// belongs to the last opener. Two lines, like
    /// [`Framebuffer::open`], for the same reason.
    pub fn panel_facts(path: &str) -> std::io::Result<PanelFacts> {
        let profile = crate::platform::require_supported()?;
        Self::panel_facts_for(profile, path)
    }

    /// The whole body of [`Framebuffer::panel_facts`], with the profile
    /// handed in rather than read.
    ///
    /// On the reMarkable 2 it answers from the profile and opens and
    /// connects to nothing: the measurement is not even a connection
    /// here, and the claim is taken by the first `Update`, which is the
    /// same sentence round 38 already writes about the mxcfb latch. On
    /// every other backend it does exactly what the reader does today.
    pub fn panel_facts_for(profile: &crate::platform::DeviceProfile, path: &str)
        -> std::io::Result<PanelFacts> {
        if matches!(profile.display.backend, crate::platform::DisplayBackend::Remarkable2Swtcon
            | crate::platform::DisplayBackend::RemarkableVendorQt) {
            return Ok(PanelFacts {
                // Flat and deliberate: the owner's arm, the client's arm
                // and this one have to be the same answer, or the reader
                // closes the book on a disagreement it invented.
                rotation: Rotation::None,
                xres: profile.display.width as usize,
                yres: profile.display.height as usize,
            });
        }
        let (_file, var, _fix) = screeninfo(path)?;
        Ok(PanelFacts {
            rotation: Rotation::from_env(),
            xres: var.xres as usize,
            yres: var.yres as usize,
        })
    }

    /// True when this process paints into a panel surface somebody else
    /// drives: the reader and the apps on the reMarkable 2.
    ///
    /// Distinct from [`Framebuffer::drives_its_own_panel`], which stays
    /// FALSE in a client, so `sleep::quiesce_panel` on a child handle
    /// stays the no-op it is and the dry run's "which a dry run must
    /// never do" line keeps its meaning.
    pub fn panel_is_shared(&self) -> bool { self.client.is_some() }

    /// Take the display owner's listener out, once, for the session's
    /// own loop to pump.
    ///
    /// The session declares its local AFTER the `Framebuffer`, because
    /// locals drop in reverse declaration order and the server has to go
    /// before the `Framebuffer` that holds the other `Rc` to the TCON.
    pub fn take_display_server(&self) -> Option<crate::display::Server> {
        self.server.borrow_mut().take()
    }

    /// What a stand-in was asked to send, in order. Empty on a real panel,
    /// where the updates went to the driver instead.
    pub fn sent(&self) -> Vec<Sent> {
        self.sent.borrow().clone()
    }

    /// The same, and forget it. For a test that walks a sequence of paints.
    pub fn take_sent(&self) -> Vec<Sent> {
        std::mem::take(&mut self.sent.borrow_mut())
    }

    /// How many times a stand-in was asked to wait for the panel.
    pub fn waits(&self) -> usize {
        self.waits.get()
    }

    /// The next update marker. Counts from one: a zero is what a client that
    /// could not be bothered to track its updates would send.
    fn next_marker(&self) -> u32 {
        let next = self.marker.get().wrapping_add(1).max(1);
        self.marker.set(next);
        next
    }

    /// Send one update over a rectangle of the PANEL, or record it.
    ///
    /// The rectangle is clamped here rather than trusted. The driver clamps
    /// too and treats an empty region as a no-op rather than an error (patch
    /// 0012), but a launcher that let a rectangle off the panel reach the
    /// ioctl would be relying on the kernel to correct its arithmetic.
    fn send(&self, rect: (usize, usize, usize, usize), refresh: Refresh) -> Option<u32> {
        let (left, top, w, h) = rect;
        if left >= self.xres || top >= self.yres {
            return None;
        }
        let w = w.min(self.xres - left);
        let h = h.min(self.yres - top);
        if w == 0 || h == 0 {
            return None;
        }

        let marker = self.next_marker();
        let sent = Sent {
            region: (left, top, w, h),
            waveform: refresh.waveform,
            mode: refresh.mode,
            marker,
        };

        // The reMarkable 2, as a client: the rect is already clamped
        // above, so the owner's own `rect_for` is the second check and
        // not the first.
        if let Some(client) = self.client.as_ref() {
            let region = mxcfb::MxcfbRect {
                top: top as u32, left: left as u32, width: w as u32, height: h as u32,
            };
            let full = refresh.mode == mxcfb::UPDATE_MODE_FULL;
            let verdict = match client.update(region, refresh.waveform, refresh.mode, full) {
                Ok(verdict) => verdict,
                Err(e) => {
                    say!("libra2-launcher2: fb: the display owner did not answer {left},{top} \
                          {w}x{h}: {e}. This frame is in the surface and NOT on the glass.");
                    return None;
                }
            };
            return match verdict {
                crate::display::Verdict::Marker(marker) => { self.latched.set(true); Some(marker) }
                crate::display::Verdict::Fault => {
                    note_panel_fault();
                    say!("libra2-launcher2: fb: the panel failed while the display owner was \
                          driving {left},{top} {w}x{h}. This frame is in the surface and NOT on \
                          the glass.");
                    None
                }
                other => {
                    say!(
                        "libra2-launcher2: fb: the display owner refused {left},{top} {w}x{h} \
                         (waveform {}, mode {}): {other:?}. This frame is in the surface and NOT \
                         on the glass.",
                        refresh.waveform, refresh.mode
                    );
                    None
                }
            };
        }

        #[cfg(feature = "paper-pure")]
        if let Some(pure) = &self.pure {
            let region = mxcfb::MxcfbRect { top: top as u32, left: left as u32,
                width: w as u32, height: h as u32 };
            return match pure.update(region, refresh.waveform, refresh.mode) {
                Ok(marker) => { self.latched.set(true); Some(marker) }
                Err(e) => { say!("Paper Pure update failed: {e}"); note_panel_fault(); None }
            };
        }
        // The reMarkable 2: the update goes to our own timing
        // controller, which has already been told what the policy chose.
        // A drive that fails here is said out loud and answered with
        // None, exactly as a refused ioctl is: the frame is in the
        // surface and not on the glass.
        #[cfg(feature = "remarkable2")]
        if let Some(tcon) = self.tcon.as_ref() {
            let region = mxcfb::MxcfbRect {
                top: top as u32, left: left as u32, width: w as u32, height: h as u32,
            };
            // GATE 14 IS PROVOKED HERE AS WELL AS AT THE SERVER, because
            // the bench step is "one touch on Home" and a Home frame
            // never goes near the server: it is painted through this
            // arm. With the leg read only inside `Server::serve_update`
            // the step drove the panel normally and nothing faulted, and
            // an operator reading that honestly concludes that a drive
            // fault does not end the session, which is the wrong
            // conclusion about the way back, drawn from a gate that
            // never ran. The panel is asked for nothing on this path
            // either.
            let driven = if crate::display::bench_fault()
                == Some(crate::display::BenchFault::Drive) {
                say!("libra2-launcher2: fb: {}=drive: failing this drive on purpose, as a \
                      missed deadline would. The panel was not asked for anything.",
                    crate::display::FAULT_VAR);
                Err(std::io::Error::new(std::io::ErrorKind::TimedOut,
                    "the bench asked for a drive fault"))
            } else {
                tcon.update(region, refresh.waveform, refresh.mode)
            };
            return match driven {
                Ok(marker) => { self.latched.set(true); Some(marker) }
                // ONLY A DRIVE FAILURE IS A FAULT, and the adapter says
                // which by its kind: a waveform with no mapping is
                // `Unsupported` and a rect off the panel is an `other`
                // error, while only the drive itself comes back as
                // `TimedOut`. This arm used to call `note_panel_fault()`
                // on any error at all, so an A2 waveform would have
                // ended the session and handed the tablet to stock.
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {
                    note_panel_fault();
                    say!(
                        "libra2-launcher2: fb: the panel failed driving {left},{top} {w}x{h} \
                         (waveform {}, mode {}): {e}. This frame is in the surface and NOT on \
                         the glass.",
                        refresh.waveform, refresh.mode
                    );
                    None
                }
                Err(e) => {
                    say!(
                        "libra2-launcher2: fb: the software TCON refused {left},{top} {w}x{h} \
                         (waveform {}, mode {}): {e}. This frame is in the surface and NOT on \
                         the glass.",
                        refresh.waveform, refresh.mode
                    );
                    None
                }
            };
        }
        let Some(file) = self.file.as_ref() else {
            // The heap stand-in. It must NEVER ioctl: its `map` is a Vec and
            // there is no descriptor behind it, so an ioctl would be against
            // whatever fd 0 happens to be. Recording is what makes the whole
            // choice table testable on a bench with no device.
            self.sent.borrow_mut().push(sent);
            return Some(marker);
        };

        let update = mxcfb::MxcfbUpdateData::new(
            mxcfb::MxcfbRect {
                top: top as u32,
                left: left as u32,
                width: w as u32,
                height: h as u32,
            },
            refresh.waveform,
            refresh.mode,
            marker,
        );

        match mxcfb::send_update(file.as_raw_fd(), &update) {
            Ok(()) => {
                self.latched.set(true);
                Some(marker)
            }
            Err(e) if self.latched.get() => {
                // The loud one. The driver has already taken our first update,
                // so its own auto-refresh is passive for this node and this
                // paint is now sitting in the mapping with nothing behind it.
                // Said on EVERY failure, because every one of them is a frame
                // the reader will not see.
                say!(
                    "libra2-launcher2: fb: MXCFB_SEND_UPDATE was refused for {left},{top} \
                     {w}x{h} (waveform {}, mode {}): {e}. The driver is in explicit-update \
                     mode because it took an earlier update, so this frame is in the \
                     mapping and NOT on the glass.",
                    refresh.waveform, refresh.mode
                );
                None
            }
            Err(e) => {
                // The quiet one, said once. No update has ever been accepted,
                // so the driver was never latched and its deferred-io
                // auto-refresh is still driving the panel exactly as it did
                // before this round: the frame reaches the glass, it just
                // reaches it with the driver's own waveform and the ghosting
                // that goes with it. A kernel without patch 0012 is the whole
                // of this case.
                if !self.refused_said.replace(true) {
                    say!(
                        "libra2-launcher2: fb: this kernel refused MXCFB_SEND_UPDATE ({e}), \
                         so the launcher cannot choose its own waveforms. Deferred-io is \
                         still driving the panel, which is the behaviour before round 16a: \
                         pages will ghost. Said once."
                    );
                }
                None
            }
        }
    }
}

/// The panel's own layout: the shape, the pixel format and the stride a
/// surface has to be in before it can be copied into the mapping in one run.
///
/// Five fields and every one of them changes the bytes. The shape and the
/// rotation decide WHERE a pixel goes (`map_xy`), the bpp decides what it is
/// packed into (`encode`), and the stride decides where each destination row
/// begins. A buffer made under one layout is meaningless under another, which
/// is why [`Native`] carries the layout it was made for and refuses a panel
/// that has moved under it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layout {
    pub xres: usize,
    pub yres: usize,
    pub bpp: u32,
    pub line_length: usize,
    pub rotation: Rotation,
}

impl Layout {
    /// The portrait surface this panel presents.
    pub fn logical_size(&self) -> (usize, usize) {
        self.rotation.logical_size(self.xres, self.yres)
    }

    /// The whole panel in bytes, padding included. The same arithmetic
    /// `Framebuffer::open` maps.
    pub fn bytes(&self) -> usize {
        self.line_length * self.yres
    }
}

/// A rendered portrait surface ALREADY IN THE PANEL'S OWN LAYOUT: rotated to
/// the panel's frame, packed into the mapping's pixel format, at the mapping's
/// stride.
///
/// # What this is for, and it is the whole of round 14p part A
///
/// From the bench, 5 September 2026: the rotated blit of one frame cost 228 to
/// 332 ms on the device, on both legs of a sleep, against 47 ms for the same
/// call in the build container. That gap is not the copy. It is the transpose
/// and the widening: under a quarter turn `blit_from` walks the source column
/// by column through a staging tile and calls `encode` on every one of 2.1
/// million pixels, and a 1 GHz core does that at press time while a reader
/// stands over the panel.
///
/// None of that work depends on the moment of the press. The sleeping face is
/// composed at idle; the reader's page and the launcher's screen were on the
/// glass a moment before the press and have not moved. So the rotation and the
/// format are done THEN, once, and what the press pays is one contiguous copy
/// of the mapping's own bytes: 8.5 MB at 32 bpp, which this core does in tens
/// of milliseconds.
///
/// # The price, said plainly
///
/// One buffer the size of the whole panel per retained surface - 8,494,080
/// bytes at 1680x1264 and 32 bpp - held for as long as the surface is worth
/// keeping. `libra2-ui/src/panel.rs`'s `MEMORY_FLOOR_KB` note carries what that does to
/// the floor.
///
/// # It is the same blit
///
/// The conversion is `blit_frame` into a stand-in Framebuffer over this
/// buffer, so there is ONE definition of what a rotation and a pixel format
/// mean in this program and this is not a second one. The tests check the
/// result against `map_xy` and `encode` directly, in all four rotations and at
/// both of the depths a panel here reports.
pub struct Native {
    bytes: Vec<u8>,
    layout: Layout,
}

impl Native {
    /// The one conversion: a portrait RGB565 surface into the panel's layout.
    ///
    /// `src_stride` is the surface's pixels per row, as everywhere else in
    /// this file. A surface smaller than the panel is clamped by `blit_from`
    /// exactly as an ordinary blit of it would be, and what it does not cover
    /// stays as this buffer was allocated: paper-free zero, which is off the
    /// glass only where the mapping's padding is.
    pub fn of(
        layout: Layout,
        src: &[slint::platform::software_renderer::Rgb565Pixel],
        src_stride: usize,
    ) -> Native {
        let mut bytes = vec![0u8; layout.bytes()];
        {
            // SAFETY: `bytes` is a local that outlives the stand-in below,
            // which is dropped at the end of this block; it is exactly
            // layout.bytes() long, which is what over_layout asserts; and it
            // has no descriptor, so nothing in the call can reach an ioctl.
            let into = unsafe { Framebuffer::over_layout(layout, &mut bytes) };
            into.blit_frame(src, src_stride, Ink::Normal);
        }
        Native { bytes, layout }
    }

    /// The layout this was made for.
    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// The bytes, in the mapping's order. One run.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Is this the panel this surface was made for?
    ///
    /// Asked by every caller BEFORE it decides to copy, because the answer
    /// decides between a copy and a render rather than between a copy and a
    /// wrong picture. A turn is the way it goes false in practice: round 8d
    /// makes the rotation a runtime value, and a buffer made under Cw90 is the
    /// right number of bytes and the wrong picture under Cw270.
    pub fn fits(&self, fb: &Framebuffer) -> bool {
        self.layout == fb.layout() && self.bytes.len() == fb.map_len
    }
}

/// One paint in progress: the blits, and the single update that carries them.
///
/// There is no public constructor and the fields are private, so the only way
/// to hold one is inside [`Framebuffer::paint`]'s closure - which is the whole
/// mechanism by which a blit cannot happen without an update.
pub struct Paint<'a> {
    fb: &'a Framebuffer,
    refresh: Refresh,
    /// The union of every rectangle blitted, in LOGICAL coordinates. Mapped
    /// to the panel's frame once, at the end, rather than per rectangle: two
    /// logical rects that are far apart in Y are adjacent panel columns under
    /// a quarter turn, and unioning in the wrong frame would name a region
    /// with a hole in it.
    union: Option<(usize, usize, usize, usize)>,
    /// True while every piece painted has been quantised to two levels. One
    /// piece that was not takes it away for the whole paint, which is the
    /// conservative direction: DU over a grey is the wrong picture, and AUTO
    /// over two levels is a slower right one.
    all_two_level: bool,
    /// What every blit in this scope does to a pixel's level. Dark Mode is the
    /// only caller that moves it: see [`Paint::complemented`].
    ink: Ink,
}

impl Paint<'_> {
    /// Put every pixel of this paint on the panel complemented, WITHOUT
    /// touching the buffer it came out of.
    ///
    /// # What it replaces
    ///
    /// Dark Mode used to be three passes over the damaged box: complement it
    /// in the frame, blit, complement it back. The two extra passes existed
    /// only because the frame belongs to the software renderer, which holds it
    /// under `ReusedBuffer` and is entitled to find what it last drew in it; an
    /// inverted box left behind would make the next partial frame the inverse
    /// of itself everywhere nothing changed.
    ///
    /// The blit already reads the source and writes the panel one pixel at a
    /// time when it has anything to do to a pixel, so the complement rides in
    /// [`twotone::ink`] beside the quantiser and the renderer's buffer is
    /// never written to at all. The pixels that reach the glass are the same
    /// pixels, which `the_two_dark_routes_put_the_same_bytes_on_the_panel`
    /// holds byte for byte.
    ///
    /// It applies to every blit made after it in this scope, so it is set once
    /// at the top of a dark paint rather than passed to each rectangle.
    pub fn complemented(&mut self, ink: Ink) -> &mut Self {
        self.ink = ink;
        self
    }

    /// Blit a rectangle of the rendered portrait surface, with the greys
    /// thrown away on the way past.
    ///
    /// There is no unquantised sibling, because there is no caller for one:
    /// every rectangle in this launcher arrives from `twotone::Zones::split`
    /// already carrying what the blit owes it, and outside a zone that is
    /// `Quantise::Off`, which is the identity. A second entry point would be a
    /// second way to say the same thing, and the one that forgot to pass the
    /// mode would quietly put greys on a keyboard.
    #[allow(clippy::too_many_arguments)]
    pub fn rect_quantised(
        &mut self,
        src: &[slint::platform::software_renderer::Rgb565Pixel],
        src_stride: usize,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        quantise: Quantise,
    ) {
        if w == 0 || h == 0 {
            return;
        }
        self.fb.blit_rect_quantised(src, src_stride, x, y, w, h, quantise, self.ink);
        self.all_two_level &= quantise != Quantise::Off;
        self.grew(x, y, w, h);
    }

    /// Blit the whole rendered portrait surface.
    pub fn frame(
        &mut self,
        src: &[slint::platform::software_renderer::Rgb565Pixel],
        src_stride: usize,
    ) {
        let (lw, lh) = self.fb.logical_size();
        self.fb.blit_frame(src, src_stride, self.ink);
        // A whole page is never two levels, whatever a zone says about part
        // of it.
        self.all_two_level = false;
        self.grew(0, 0, lw, lh);
    }

    /// Copy a surface that is already in this panel's layout onto the panel.
    ///
    /// The press-time half of round 14p part A. [`Native`] carries the whole
    /// argument; what happens here is one call to `write_run`, which is one
    /// `copy_nonoverlapping` of the mapping's own length, and then the panel is
    /// marked whole exactly as [`Paint::frame`] marks it.
    ///
    /// Returns false, LOUDLY, when the buffer was not made for this panel. It
    /// is the caller's business to have asked [`Native::fits`] first and to
    /// have a render to fall back on; this refusal is the backstop, and it
    /// refuses before it marks anything, so a paint that gets false here sends
    /// no update rather than driving a panel nothing was written to.
    pub fn frame_native(&mut self, native: &Native) -> bool {
        let layout = self.fb.layout();
        if native.layout != layout || native.bytes.len() != self.fb.map_len {
            say!(
                "libra2-launcher2: fb: a surface kept in the panel's layout ({:?}, {} bytes) \
                 does not fit this panel ({:?}, {} bytes), so nothing was copied and nothing \
                 will be driven. The caller owes this frame a render.",
                native.layout,
                native.bytes.len(),
                layout,
                self.fb.map_len
            );
            return false;
        }
        let (lw, lh) = self.fb.logical_size();
        self.fb.write_run(0, &native.bytes);
        // A whole panel is never two levels, for `frame`'s reason.
        self.all_two_level = false;
        self.grew(0, 0, lw, lh);
        true
    }

    /// Drive every pixel of the panel to paper, with no surface behind it.
    ///
    /// The first of the wake's two passes, when this build asks for one
    /// (`refresh::WAKE_CLEARS_FIRST`). It is HERE rather than in the callers
    /// because it is the one blit in this program that has no source: there is
    /// no rendered frame to copy from, and building a whole white surface to
    /// copy would be four megabytes allocated to say "white".
    ///
    /// **0xff in every byte is white in all four pixel formats this file
    /// accepts.** RGB565's white is 0xffff, an 8-bit greymap's is 0xff, and 24
    /// and 32 bit are 0xff per channel with the alpha byte, where there is one,
    /// fully opaque. The padding at the end of each line goes white too, which
    /// is off the glass and drives nothing.
    ///
    /// Rotation does not enter into it: a fill that writes the same value
    /// everywhere is the same picture whichever way the panel is turned.
    pub fn white(&mut self) {
        let (lw, lh) = self.fb.logical_size();
        // SAFETY: map and map_len are the mapping this Framebuffer owns, or
        // the heap stand-in's slice, and nothing else holds a reference into
        // either while a Paint scope is open.
        unsafe { std::ptr::write_bytes(self.fb.map, 0xff, self.fb.map_len) };
        // A whole panel of paper IS two levels, but saying so would let
        // over_two_level_pixels talk an in-page partial down to DU - and this
        // is never used for one. The conservative answer is the same one
        // `frame` gives.
        self.all_two_level = false;
        self.grew(0, 0, lw, lh);
    }

    /// Has anything been blitted into this scope yet?
    ///
    /// For the one caller that has to know: a paint the tracker said was a
    /// page change must reach the glass as a flash, and a scope that painted
    /// nothing sends nothing. See main.rs's `draw_and_blit`.
    pub fn painted(&self) -> bool {
        self.union.is_some()
    }

    fn grew(&mut self, x: usize, y: usize, w: usize, h: usize) {
        let r = match self.union {
            None => (x, y, w, h),
            Some((ux, uy, uw, uh)) => {
                let x0 = ux.min(x);
                let y0 = uy.min(y);
                let x1 = (ux + uw).max(x + w);
                let y1 = (uy + uh).max(y + h);
                (x0, y0, x1 - x0, y1 - y0)
            }
        };
        self.union = Some(r);
    }

    /// The one update. Consumed by [`Framebuffer::paint`] and reachable
    /// nowhere else.
    fn finish(self) -> Option<u32> {
        let union = self.union?;
        let refresh = if self.all_two_level {
            self.refresh.over_two_level_pixels()
        } else {
            self.refresh
        };
        let rect = match refresh.region {
            Region::WholePanel => (0, 0, self.fb.xres, self.fb.yres),
            Region::Painted => {
                self.fb.surface_rect(union.0, union.1, union.2, union.3)?
            }
        };
        self.fb.send(rect, refresh)
    }
}

/// Let the panel go: unmap, then close.
///
/// BOTH halves are load-bearing, and the second one is the subtle one. An
/// mmap holds a reference to the open file description all by itself, so a
/// dropped descriptor with a live mapping leaves the fbdev node OPEN as far as
/// the kernel is concerned: the driver's `fb_release` does not run, its
/// userspace open count does not fall, and the mxcfb explicit-update latch
/// does not release. Every entry in /proc/PID/fd would look clean while the
/// panel stayed frozen. See panel.rs for the field measurement of exactly that
/// failure, arrived at by the other route.
///
/// Field order does the rest: this body runs first, then Rust drops `file`,
/// so the unmap always precedes the close.
impl Drop for Framebuffer {
    fn drop(&mut self) {
        if !self.mapped {
            return;
        }
        // SAFETY: unmapping exactly what open() mapped.
        unsafe {
            libc::munmap(self.map as *mut libc::c_void, self.map_len);
        }
    }
}

// --------------------------------------------------------------------- tests
//
// The device is not on this bench, so the panel is a heap buffer. That is
// enough to settle the two questions that matter here: does the fast path put
// every byte exactly where the old per-pixel path put it (correctness), and
// how much does walking the destination in row order actually buy
// (the benchmark - a claim of "faster" without a number is not a claim).
//
// The third question - does letting go of a Framebuffer really let go of the
// fbdev node - needs no panel at all. A temporary file answers it, because the
// kernel accounting the driver keys off (an fd, and a mapping that holds the
// file description alive on its own) is the same accounting for any file.

#[cfg(test)]
mod tests {
    use super::*;
    use slint::platform::software_renderer::Rgb565Pixel;

    /// The panel as a heap buffer. `mem` must outlive the Framebuffer, which
    /// is why every test keeps it in a local.
    fn stand_in(xres: usize, yres: usize, bpp: u32, rotation: Rotation, mem: &mut [u8]) -> Framebuffer {
        // SAFETY: every caller below keeps `mem` in a local that outlives the
        // Framebuffer, which is the one thing over_slice asks for.
        unsafe { Framebuffer::over_slice(xres, yres, bpp, rotation, mem) }
    }

    /// The blit exactly as it was before this round: one pixel at a time,
    /// through map_xy, one store per pixel. The reference for correctness AND
    /// the "old way" arm of the benchmark.
    fn old_put(fb: &Framebuffer, fx: usize, fy: usize, r: u8, g: u8, b: u8) {
        let bytes = (fb.bpp as usize + 7) / 8;
        let off = fy * fb.line_length + fx * bytes;
        if off + bytes > fb.map_len {
            return;
        }
        unsafe {
            let p = fb.map.add(off);
            match fb.bpp {
                8 => {
                    let y = ((r as u32 * 77 + g as u32 * 150 + b as u32 * 29) >> 8) as u8;
                    *p = y;
                }
                16 => {
                    let v: u16 = (((r as u16) & 0xf8) << 8)
                        | (((g as u16) & 0xfc) << 3)
                        | ((b as u16) >> 3);
                    std::ptr::write_unaligned(p as *mut u16, v);
                }
                24 => {
                    *p = b;
                    *p.add(1) = g;
                    *p.add(2) = r;
                }
                _ => {
                    let v: u32 =
                        ((r as u32) << 16) | ((g as u32) << 8) | (b as u32) | 0xff00_0000;
                    std::ptr::write_unaligned(p as *mut u32, v);
                }
            }
        }
    }

    fn old_blit_line(fb: &Framebuffer, y: usize, x0: usize, line: &[Rgb565Pixel]) {
        let (lw, lh) = fb.logical_size();
        if y >= lh {
            return;
        }
        for (i, px) in line.iter().enumerate() {
            let x = x0 + i;
            if x >= lw {
                break;
            }
            let v = px.0;
            let r = (((v >> 11) & 0x1f) as u32 * 255 / 31) as u8;
            let g = (((v >> 5) & 0x3f) as u32 * 255 / 63) as u8;
            let b = ((v & 0x1f) as u32 * 255 / 31) as u8;
            let (fx, fy) = fb.map_xy(x, y, lw, lh);
            old_put(fb, fx, fy, r, g, b);
        }
    }

    /// A frame with no repeating structure, so a transposition bug cannot
    /// hide behind a symmetry.
    fn noise(n: usize) -> Vec<Rgb565Pixel> {
        let mut s: u32 = 0x1234_5678;
        (0..n)
            .map(|_| {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                Rgb565Pixel((s >> 13) as u16)
            })
            .collect()
    }

    const ROTATIONS: [Rotation; 4] =
        [Rotation::None, Rotation::Cw90, Rotation::Cw180, Rotation::Cw270];

    #[test]
    fn specialised_rgb32_matches_every_rgb565_value() {
        let mut memory = [0u8; 4];
        let fb = stand_in(1, 1, 32, Rotation::Cw90, &mut memory);
        for px in 0..=u16::MAX {
            let mut expected = [0u8; 4];
            fb.encode(px, &mut expected);
            assert_eq!(rgb565_to_native32(px), expected, "RGB565 {px:#06x}");
        }
    }

    #[test]
    fn quarter_turns_preserve_padding_and_clip_offset_sources() {
        for rotation in [Rotation::Cw90, Rotation::Cw270] {
            for bpp in [16, 32] {
                let bytes = (bpp / 8) as usize;
                let layout = Layout {
                    xres: 149,
                    yres: 83,
                    bpp,
                    line_length: 149 * bytes + 13,
                    rotation,
                };
                let stride = 97;
                let source = noise(stride * 157 + 11);
                for (sx, sy, dx, dy, width, height) in [
                    (3, 5, 7, 11, 65, 66),
                    (4, 8, 2, 3, 200, 200),
                    (96, 156, 82, 148, 20, 20),
                    (97, 0, 0, 0, 8, 8),
                    (0, 157, 0, 0, 8, 8),
                    (0, 0, 83, 149, 8, 8),
                ] {
                    let mut got = vec![0xa5; layout.bytes()];
                    let mut expected = got.clone();
                    // SAFETY: the two buffers outlive their separate stand-ins.
                    let fb = unsafe { Framebuffer::over_layout(layout, &mut got) };
                    let reference = unsafe { Framebuffer::over_layout(layout, &mut expected) };
                    for j in 0..height {
                        for i in 0..width {
                            if dx + i >= 83
                                || dy + j >= 149
                                || sx + i >= stride
                                || sy + j >= source.len() / stride
                            {
                                continue;
                            }
                            old_blit_line(
                                &reference,
                                dy + j,
                                dx + i,
                                &source[(sy + j) * stride + sx + i..][..1],
                            );
                        }
                    }
                    fb.blit_from(
                        &source,
                        stride,
                        sx,
                        sy,
                        dx,
                        dy,
                        width,
                        height,
                        Quantise::Off,
                        Ink::Normal,
                    );
                    assert_eq!(
                        got, expected,
                        "{rotation:?} {bpp}bpp source {sx},{sy} destination {dx},{dy}"
                    );
                }
            }
        }
    }

    #[test]
    fn touch_to_logical_is_the_inverse_of_map_xy() {
        // If these two ever stop being inverses, a finger and a pixel
        // disagree, which is the one failure this file must never ship.
        for rot in ROTATIONS {
            let mut mem = vec![0u8; 23 * 2 * 17];
            let fb = stand_in(23, 17, 16, rot, &mut mem);
            let (lw, lh) = fb.logical_size();
            for y in 0..lh {
                for x in 0..lw {
                    let (fx, fy) = fb.map_xy(x, y, lw, lh);
                    assert!(fx < fb.xres && fy < fb.yres, "{rot:?} sent ({x},{y}) off-panel");
                    assert_eq!(
                        fb.touch_to_logical(fx, fy),
                        (x, y),
                        "{rot:?} round trip broke at ({x},{y})"
                    );
                }
            }
        }
    }

    #[test]
    fn blit_rect_matches_the_old_per_pixel_path() {
        // Odd sizes and odd rects on purpose: the tile loops must handle a
        // partial last tile in both directions.
        for rot in ROTATIONS {
            for bpp in [8u32, 16, 24, 32] {
                let (xres, yres) = (149usize, 83usize);
                let bytes = ((bpp as usize) + 7) / 8;
                let mut want = vec![0u8; xres * bytes * yres];
                let mut got = vec![0u8; xres * bytes * yres];
                let fb_want = stand_in(xres, yres, bpp, rot, &mut want);
                let fb_got = stand_in(xres, yres, bpp, rot, &mut got);
                let (lw, lh) = fb_want.logical_size();
                let frame = noise(lw * lh);

                for (x0, y0, w, h) in [
                    (0usize, 0usize, lw, lh),
                    (0, 0, 1, 1),
                    (7, 3, 65, 66),
                    (lw - 5, lh - 9, 5, 9),
                    (1, 1, lw - 2, 2),
                    (3, 5, 64, 64),
                    (0, 0, lw, 1),
                ] {
                    for y in y0..y0 + h {
                        old_blit_line(&fb_want, y, x0, &frame[y * lw + x0..y * lw + x0 + w]);
                    }
                    fb_got.blit_rect(&frame, lw, x0, y0, w, h);
                    assert_eq!(
                        want, got,
                        "{rot:?} at {bpp}bpp: blit_rect({x0},{y0},{w},{h}) is not the old blit"
                    );
                }
            }
        }
    }

    #[test]
    fn blit_line_still_matches_the_old_per_pixel_path() {
        for rot in ROTATIONS {
            for bpp in [8u32, 16, 24, 32] {
                let (xres, yres) = (71usize, 49usize);
                let bytes = ((bpp as usize) + 7) / 8;
                let mut want = vec![0u8; xres * bytes * yres];
                let mut got = vec![0u8; xres * bytes * yres];
                let fb_want = stand_in(xres, yres, bpp, rot, &mut want);
                let fb_got = stand_in(xres, yres, bpp, rot, &mut got);
                let (lw, lh) = fb_want.logical_size();
                let frame = noise(lw * lh);

                // The reference is the OLD row-at-a-time blit, kept in this
                // test module for exactly this: the rect blit reorders the
                // writes for the write combiner's sake and must land the same
                // bytes. Same pixels, different order, proven rather than
                // assumed.
                for y in 0..lh {
                    old_blit_line(&fb_want, y, 0, &frame[y * lw..(y + 1) * lw]);
                }
                fb_got.blit_frame(&frame, lw, Ink::Normal);
                assert_eq!(want, got, "{rot:?} at {bpp}bpp: blit_frame drifted");

                // And a partial rect, offset, which is what a damage region
                // actually hands us.
                old_blit_line(&fb_want, 3, 4, &frame[3 * lw + 4..3 * lw + 4 + 9]);
                fb_got.blit_rect(&frame, lw, 4, 3, 9, 1);
                assert_eq!(want, got, "{rot:?} at {bpp}bpp: offset blit_rect drifted");
            }
        }
    }

    #[test]
    fn the_rows_a_rect_touches_are_the_rows_it_writes() {
        // The claim rows_for_rect makes, checked against the blit itself
        // rather than against the arithmetic that produced it. deferred-io
        // watches PAGES and the DRM helper turns them into full-width rows,
        // so what this function says is exactly what the driver will be told
        // the damage was, and it must not be able to drift from the writes.
        for rotation in [Rotation::None, Rotation::Cw90, Rotation::Cw180, Rotation::Cw270] {
            let (xres, yres) = (40usize, 30usize);
            let mut mem = vec![0u8; xres * yres * 2];
            let fb = stand_in(xres, yres, 16, rotation, &mut mem);
            let (lw, lh) = fb.logical_size();
            // Every pixel non-zero, so a written byte is distinguishable from
            // an untouched one.
            let frame = vec![Rgb565Pixel(0xabcd); lw * lh];
            for r in [(0, 0, 3, 4), (5, 7, 9, 2), (lw - 4, lh - 6, 4, 6), (0, 0, lw, lh)] {
                mem.iter_mut().for_each(|b| *b = 0);
                let fb = stand_in(xres, yres, 16, rotation, &mut mem);
                fb.blit_rect(&frame, lw, r.0, r.1, r.2, r.3);
                let written: Vec<usize> = (0..yres)
                    .filter(|y| {
                        mem[y * fb.line_length..y * fb.line_length + xres * 2]
                            .iter()
                            .any(|b| *b != 0)
                    })
                    .collect();
                let claimed = fb.rows_for_rect(r.0, r.1, r.2, r.3).expect("a real rect");
                assert_eq!(
                    (*written.first().expect("wrote something"), *written.last().unwrap() + 1),
                    (claimed.start, claimed.end),
                    "{rotation:?} rect {r:?}: rows_for_rect and the blit disagree"
                );
            }
            // Nothing at all is nothing, rather than row zero.
            assert!(fb.rows_for_rect(0, 0, 0, 5).is_none());
            assert!(fb.rows_for_rect(lw, 0, 5, 5).is_none());
        }
    }

    #[test]
    fn a_quarter_turned_panel_pays_its_rows_in_the_surfaces_x_axis() {
        // The fact that decided this whole round, stated as an assertion. On
        // the device the panel is 1680x1264 and the UI is portrait, so a
        // damaged rectangle 1160 px WIDE costs 1160 framebuffer rows however
        // short it is - which is the `0,51 1680x1161` on every submit of the
        // round 7k trace - and one 116 px wide costs 116.
        let mut mem = vec![0u8; 1680 * 1264 * 2];
        let fb = stand_in(1680, 1264, 16, Rotation::Cw90, &mut mem);
        assert_eq!(fb.logical_size(), (1264, 1680));
        let band = fb.rows_for_rect(52, 1060, 1160, 120).expect("the whole band");
        assert_eq!(band.len(), 1160, "the band is as many rows as it is wide");
        let key = fb.rows_for_rect(52, 1060, 116, 120).expect("one key");
        assert_eq!(key.len(), 116, "one key cap is 116 rows and not 1160");
    }

    #[test]
    fn a_quantised_blit_writes_two_levels_and_only_two() {
        // What the driver's histogram will see. Every rotation, because the
        // dither is keyed to the LOGICAL surface and a quarter turn is
        // exactly where that could have gone wrong.
        for rotation in [Rotation::None, Rotation::Cw90, Rotation::Cw180, Rotation::Cw270] {
            for mode in [Quantise::Threshold, Quantise::Ordered] {
                let mut mem = vec![0u8; 40 * 30 * 2];
                let fb = stand_in(40, 30, 16, rotation, &mut mem);
                let (lw, lh) = fb.logical_size();
                let frame = noise(lw * lh);
                fb.blit_rect_quantised(&frame, lw, 0, 0, lw, lh, mode, Ink::Normal);
                for px in mem.chunks_exact(2) {
                    let v = u16::from_le_bytes([px[0], px[1]]);
                    assert!(
                        v == twotone::INK || v == twotone::PAPER,
                        "{rotation:?} {mode:?} put {v:#06x} on the panel"
                    );
                }
            }
        }
    }

    #[test]
    fn a_quantised_blit_puts_each_pixel_where_the_unquantised_one_does() {
        // The quantiser must change the VALUE of a pixel and never its
        // place. Checked by quantising the source first and blitting that
        // through the ordinary path: the two must agree byte for byte.
        for rotation in [Rotation::None, Rotation::Cw90, Rotation::Cw180, Rotation::Cw270] {
            for mode in [Quantise::Threshold, Quantise::Ordered] {
                let mut want = vec![0u8; 40 * 30 * 2];
                let mut got = vec![0u8; 40 * 30 * 2];
                let (lw, lh) = rotation.logical_size(40, 30);
                let frame = noise(lw * lh);
                let flat: Vec<Rgb565Pixel> = (0..lh)
                    .flat_map(|y| (0..lw).map(move |x| (x, y)))
                    .map(|(x, y)| {
                        Rgb565Pixel(twotone::apply(mode, frame[y * lw + x].0, x, y))
                    })
                    .collect();
                stand_in(40, 30, 16, rotation, &mut want).blit_rect(&flat, lw, 2, 3, 20, 15);
                stand_in(40, 30, 16, rotation, &mut got)
                    .blit_rect_quantised(&frame, lw, 2, 3, 20, 15, mode, Ink::Normal);
                assert_eq!(want, got, "{rotation:?} {mode:?}");
            }
        }
    }

    #[test]
    fn an_unquantised_blit_is_the_blit_it_always_was() {
        // Quantise::Off must not have cost the 16bpp memcpy path, which is
        // what every ordinary frame on this device goes through.
        let mut want = vec![0u8; 40 * 30 * 2];
        let mut got = vec![0u8; 40 * 30 * 2];
        let (lw, lh) = (40usize, 30usize);
        let frame = noise(lw * lh);
        stand_in(40, 30, 16, Rotation::None, &mut want).blit_rect(&frame, lw, 1, 2, 30, 20);
        stand_in(40, 30, 16, Rotation::None, &mut got)
            .blit_rect_quantised(&frame, lw, 1, 2, 30, 20, Quantise::Off, Ink::Normal);
        assert_eq!(want, got);
    }

    // ------------------------------------------- the surface kept in the
    //                                              panel's own layout
    //
    // Round 14p part A. The press-time blit is a copy, which is only true if
    // the buffer being copied really is what the rotated path would have
    // written. These check it against `map_xy` and `encode` - the two
    // definitions - rather than against the rotated path alone, so a fault
    // shared by both would still be caught.

    /// Both depths a panel in this tree reports. The device is 32; 16 is what
    /// the harnesses and an earlier reading of this driver use, and the round
    /// was asked for both.
    const DEPTHS: [u32; 2] = [16, 32];

    #[test]
    fn a_native_surface_is_where_map_xy_says_in_every_rotation_and_at_both_depths() {
        for rotation in ROTATIONS {
            for bpp in DEPTHS {
                let (xres, yres) = (40usize, 30usize);
                let bytes = (bpp as usize) / 8;
                let layout =
                    Layout { xres, yres, bpp, line_length: xres * bytes, rotation };
                let (lw, lh) = layout.logical_size();
                let frame = noise(lw * lh);
                let native = Native::of(layout, &frame, lw);
                assert_eq!(native.bytes().len(), layout.bytes());

                // A stand-in only so that `map_xy` and `encode` can be asked
                // what they mean. Nothing is blitted into it.
                let mut mem = vec![0u8; layout.bytes()];
                let fb = stand_in(xres, yres, bpp, rotation, &mut mem);
                let mut want = [0u8; MAX_PX_BYTES];
                for y in 0..lh {
                    for x in 0..lw {
                        let (fx, fy) = fb.map_xy(x, y, lw, lh);
                        fb.encode(frame[y * lw + x].0, &mut want);
                        let off = fy * layout.line_length + fx * bytes;
                        assert_eq!(
                            &native.bytes()[off..off + bytes],
                            &want[..bytes],
                            "{rotation:?} at {bpp}bpp: the pixel at {x},{y} is not where \
                             map_xy puts it"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_native_copy_puts_the_bytes_the_rotated_blit_puts_and_asks_for_one_update() {
        for rotation in ROTATIONS {
            for bpp in DEPTHS {
                let (xres, yres) = (40usize, 30usize);
                let bytes = (bpp as usize) / 8;
                let mut rotated = vec![0u8; xres * bytes * yres];
                let mut copied = vec![0u8; xres * bytes * yres];
                let slow = stand_in(xres, yres, bpp, rotation, &mut rotated);
                let fast = stand_in(xres, yres, bpp, rotation, &mut copied);
                let (lw, lh) = slow.logical_size();
                let frame = noise(lw * lh);
                let native = Native::of(fast.layout(), &frame, lw);
                assert!(native.fits(&fast), "{rotation:?} at {bpp}bpp");

                slow.paint(refresh::for_reason(Reason::Resume), |paint| {
                    paint.frame(&frame, lw);
                });
                fast.paint(refresh::for_reason(Reason::Resume), |paint| {
                    assert!(paint.frame_native(&native), "{rotation:?} at {bpp}bpp");
                });
                assert_eq!(
                    slow.take_sent(),
                    fast.take_sent(),
                    "{rotation:?} at {bpp}bpp: the copy asked the driver for something else"
                );
                assert_eq!(
                    rotated, copied,
                    "{rotation:?} at {bpp}bpp: the copy is not the frame the rotation makes"
                );
            }
        }
    }

    #[test]
    fn a_native_surface_carries_the_mappings_padding_so_the_copy_is_one_run() {
        // A stride wider than the pixels, which is what fix.line_length is
        // free to be. Every destination row must begin at the stride, and the
        // buffer must be the whole mapping so the copy is one run.
        let (xres, yres, bpp) = (40usize, 30usize, 32u32);
        let layout = Layout { xres, yres, bpp, line_length: xres * 4 + 8, rotation: Rotation::Cw90 };
        let (lw, lh) = layout.logical_size();
        let frame = noise(lw * lh);
        let native = Native::of(layout, &frame, lw);
        assert_eq!(native.bytes().len(), (xres * 4 + 8) * yres);
        let mut mem = vec![0u8; layout.bytes()];
        // SAFETY: `mem` outlives it and is exactly the size this layout asks
        // for. Nothing is blitted into it: it is here to be asked what
        // `map_xy` and `encode` mean at this stride.
        let fb = unsafe { Framebuffer::over_layout(layout, &mut mem) };
        let mut want = [0u8; MAX_PX_BYTES];
        for y in 0..lh {
            for x in 0..lw {
                let (fx, fy) = fb.map_xy(x, y, lw, lh);
                fb.encode(frame[y * lw + x].0, &mut want);
                let off = fy * layout.line_length + fx * 4;
                assert_eq!(&native.bytes()[off..off + 4], &want[..4]);
            }
        }
        // The padding is not the panel's and nothing drives it, but it is part
        // of the run, so it has to be a value rather than whatever the
        // allocator left.
        for fy in 0..yres {
            let pad = fy * layout.line_length + xres * 4;
            assert_eq!(&native.bytes()[pad..pad + 8], &[0u8; 8]);
        }
    }

    #[test]
    fn a_native_surface_made_for_another_panel_is_refused_and_nothing_is_driven() {
        let mut turned_mem = vec![0u8; 40 * 30 * 2];
        let turned = stand_in(40, 30, 16, Rotation::Cw270, &mut turned_mem);
        let (lw, lh) = turned.logical_size();
        let native = Native::of(turned.layout(), &noise(lw * lh), lw);

        // The same panel, the same size, a different rotation: the bytes are
        // the right length and the wrong picture, which is exactly the case a
        // turn between a park and a wake produces.
        let mut mem = vec![0u8; 40 * 30 * 2];
        let fb = stand_in(40, 30, 16, Rotation::Cw90, &mut mem);
        assert!(!native.fits(&fb));
        let marker = fb.paint(refresh::for_reason(Reason::Resume), |paint| {
            assert!(!paint.frame_native(&native));
        });
        assert_eq!(marker, None, "a refused copy still asked the driver for an update");
        assert!(fb.sent().is_empty());
        assert!(mem.iter().all(|b| *b == 0), "a refused copy wrote to the panel");
    }

    /// DARK MODE'S TWO ROUTES PUT THE SAME BYTES ON THE PANEL.
    ///
    /// The old one is three passes over the damaged box: complement it in the
    /// renderer's own frame, blit, complement it back. The new one is one
    /// pass with the complement folded into the blit's per-pixel step. This
    /// walks both over the same noise, on every rotation and both pixel
    /// formats, whole frames and rectangles, and requires the panel memory to
    /// come out identical - and the source frame to be untouched by the new
    /// route, which is the whole reason the old one had a third pass.
    #[test]
    fn the_two_dark_routes_put_the_same_bytes_on_the_panel() {
        for rotation in ROTATIONS {
            for bpp in [16u32, 32u32] {
                let (xres, yres) = (40usize, 24usize);
                let bytes = (bpp as usize + 7) / 8;
                let len = xres * yres * bytes;

                let mut old_mem = vec![0u8; len];
                let mut new_mem = vec![0u8; len];
                let old = stand_in(xres, yres, bpp, rotation, &mut old_mem);
                let new = stand_in(xres, yres, bpp, rotation, &mut new_mem);
                let (lw, lh) = old.logical_size();
                let frame = noise(lw * lh);

                // The whole frame, which is what a flashing paint sends.
                let mut inverted = frame.clone();
                for px in inverted.iter_mut() {
                    *px = Rgb565Pixel(!px.0);
                }
                old.blit_frame(&inverted, lw, Ink::Normal);
                new.blit_frame(&frame, lw, Ink::Inverted);
                assert_eq!(old_mem, new_mem,
                    "whole frame, {rotation:?} at {bpp}bpp");

                // And a rectangle of it, which is what a turn sends, with the
                // quantiser both off and on: the order is complement first,
                // quantise second, exactly as the two passes had it.
                for quantise in [Quantise::Off, Quantise::Threshold, Quantise::Ordered] {
                    for (x, y, w, h) in [(0, 0, lw, lh), (3, 5, 11, 7), (lw - 4, lh - 6, 9, 9)] {
                        let mut old_mem = vec![0u8; len];
                        let mut new_mem = vec![0u8; len];
                        let old = stand_in(xres, yres, bpp, rotation, &mut old_mem);
                        let new = stand_in(xres, yres, bpp, rotation, &mut new_mem);
                        let mut source = frame.clone();
                        // The old route, in full: complement the box in the
                        // frame, blit it, put it back.
                        invert_box(&mut source, lw, lh, x, y, w, h);
                        old.blit_rect_quantised(&source, lw, x, y, w, h, quantise, Ink::Normal);
                        invert_box(&mut source, lw, lh, x, y, w, h);
                        assert_eq!(source, frame, "the old route did not put the frame back");

                        new.blit_rect_quantised(&frame, lw, x, y, w, h, quantise, Ink::Inverted);
                        assert_eq!(old_mem, new_mem,
                            "{x},{y} {w}x{h}, {quantise:?}, {rotation:?} at {bpp}bpp");
                    }
                }
            }
        }
    }

    /// One rectangle of a frame, complemented in place: the reader's own
    /// `invert_frame`, here so the old route can be walked beside the new one
    /// without libra2-ui depending on the reader.
    fn invert_box(px: &mut [Rgb565Pixel], stride: usize, rows: usize,
        x: usize, y: usize, w: usize, h: usize) {
        let x1 = (x + w).min(stride);
        let y1 = (y + h).min(rows);
        for row in y..y1 {
            for i in row * stride + x..row * stride + x1 {
                px[i] = Rgb565Pixel(!px[i].0);
            }
        }
    }

    /// What Dark Mode pays for a page turn, each way, on this machine.
    ///
    /// RAM TO RAM AND SAID AS SUCH, for the benchmark below's reason: neither
    /// number is the device's. What the pair is worth is the shape - three
    /// passes over the damaged box against one - and the ratio between them.
    #[test]
    fn bench_dark_mode_against_the_invert_blit_invert() {
        // This board: 1404x1872 portrait, 16 bpp, no rotation, which is the
        // memcpy row path when nothing is complemented.
        let (xres, yres, bpp) = (1404usize, 1872usize, 16u32);
        let mut mem = vec![0u8; xres * yres * 2];
        let fb = stand_in(xres, yres, bpp, Rotation::None, &mut mem);
        let (lw, lh) = fb.logical_size();
        let mut frame = noise(lw * lh);

        let runs = 15;
        let mut plain_best = std::time::Duration::MAX;
        let mut three_best = std::time::Duration::MAX;
        let mut one_best = std::time::Duration::MAX;
        for _ in 0..runs {
            let t = std::time::Instant::now();
            fb.blit_frame(&frame, lw, Ink::Normal);
            plain_best = plain_best.min(t.elapsed());

            let t = std::time::Instant::now();
            invert_box(&mut frame, lw, lh, 0, 0, lw, lh);
            fb.blit_frame(&frame, lw, Ink::Normal);
            invert_box(&mut frame, lw, lh, 0, 0, lw, lh);
            three_best = three_best.min(t.elapsed());

            let t = std::time::Instant::now();
            fb.blit_frame(&frame, lw, Ink::Inverted);
            one_best = one_best.min(t.elapsed());
        }

        println!(
            "\n\
             dark mode, one {lw}x{lh} frame at {bpp}bpp, no rotation, best of {runs}.\n\
             \n\
             \x20 light   blit, nothing complemented              {:.2} ms\n\
             \x20 dark    invert, blit, invert back               {:.2} ms\n\
             \x20 dark    complement folded into the blit         {:.2} ms\n\
             \n\
             \x20 RAM to RAM on the build machine, not the device.\n",
            plain_best.as_secs_f64() * 1000.0,
            three_best.as_secs_f64() * 1000.0,
            one_best.as_secs_f64() * 1000.0,
        );
    }

    /// What the press pays, on this machine, for each of the two ways.
    ///
    /// RAM TO RAM AND SAID AS SUCH. Both arms here write a heap buffer on a
    /// build machine with a cache and a memory bus that are not the device's,
    /// so neither number is the device's number. What the pair is worth is the
    /// SHAPE: one is a transpose and 2.1 million calls to `encode`, the other
    /// is a single `copy_nonoverlapping`, and the ratio between them is what
    /// moves to idle when a surface is kept in the panel's own layout. The
    /// device's own figures are the reviewer's, on the bench.
    #[test]
    fn bench_native_copy_against_the_rotated_blit() {
        // The device's mode, as round 14p measured it: fb landscape
        // 1680x1264, 32 bpp, portrait 1264x1680 surface, the quarter turn.
        let (xres, yres, bpp) = (1680usize, 1264usize, 32u32);
        let layout = Layout { xres, yres, bpp, line_length: xres * 4, rotation: Rotation::Cw90 };
        let mut mem = vec![0u8; layout.bytes()];
        let fb = stand_in(xres, yres, bpp, Rotation::Cw90, &mut mem);
        let (lw, lh) = fb.logical_size();
        let frame = noise(lw * lh);

        let convert = std::time::Instant::now();
        let native = Native::of(fb.layout(), &frame, lw);
        let convert = convert.elapsed();

        let runs = 15;
        let mut rotated_best = std::time::Duration::MAX;
        let mut copied_best = std::time::Duration::MAX;
        for _ in 0..runs {
            let t = std::time::Instant::now();
            fb.blit_frame(&frame, lw, Ink::Normal);
            rotated_best = rotated_best.min(t.elapsed());
            let t = std::time::Instant::now();
            fb.paint(refresh::for_reason(Reason::Resume), |paint| {
                assert!(paint.frame_native(&native));
            });
            copied_best = copied_best.min(t.elapsed());
        }
        let _ = fb.take_sent();

        // The one assertion, and it is the round's claim rather than a
        // timing: the copy leaves the panel holding the frame the rotation
        // makes, so the two are interchangeable at the press.
        let mut rotated = vec![0u8; layout.bytes()];
        stand_in(xres, yres, bpp, Rotation::Cw90, &mut rotated).blit_frame(&frame, lw, Ink::Normal);
        assert_eq!(mem, rotated, "the copy and the rotated blit disagree");

        println!(
            "\n\
             one frame, {lw}x{lh} portrait onto {xres}x{yres} at {bpp}bpp, Cw90, best of \
             {runs}. {} bytes on the panel either way.\n\
             \n\
             \x20 rotated  transpose and encode, at the press   {:.2} ms\n\
             \x20 copy     one contiguous run                   {:.2} ms\n\
             \x20 (and the conversion that moved to idle:        {:.2} ms)\n\
             \n\
             \x20 RAM to RAM on the build machine, not the device. The device's\n\
             \x20 own figures for both are the bench's.\n",
            layout.bytes(),
            rotated_best.as_secs_f64() * 1000.0,
            copied_best.as_secs_f64() * 1000.0,
            convert.as_secs_f64() * 1000.0,
        );
    }

    #[test]
    fn a_rect_past_the_edge_is_clamped_not_dropped() {
        let mut mem = vec![0u8; 40 * 2 * 30];
        let fb = stand_in(40, 30, 16, Rotation::Cw90, &mut mem);
        let (lw, lh) = fb.logical_size();
        let frame = noise(lw * lh);
        // Asks for more than exists in both axes; must write the overlap and
        // nothing past the mapping.
        fb.blit_rect(&frame, lw, lw - 2, lh - 2, 500, 500);
        assert!(mem.iter().any(|b| *b != 0), "the clamped rect wrote nothing at all");
    }

    // One burst per call to write_run, and the tests count them, because the
    // burst count is what the panel's memory actually pays.
    thread_local! {
        pub(super) static RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        pub(super) static LINES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// Bursts issued, and 64-byte lines they landed on, for one blit.
    fn cost_of(f: impl FnOnce()) -> (usize, usize) {
        RUNS.with(|c| c.set(0));
        LINES.with(|c| c.set(0));
        f();
        (RUNS.with(|c| c.get()), LINES.with(|c| c.get()))
    }

    #[test]
    fn sixteen_bpp_encode_is_the_identity() {
        // The 16bpp fast path in `encode` skips the widen-to-8/narrow-back
        // arithmetic on the claim that it is a no-op. Every one of the 65,536
        // values, checked, so the claim is a fact and not a hope.
        let mut mem = vec![0u8; 4 * 2 * 2];
        let fb = stand_in(4, 2, 16, Rotation::None, &mut mem);
        for v in 0..=u16::MAX {
            let r = (((v >> 11) & 0x1f) as u32 * 255 / 31) as u8;
            let g = (((v >> 5) & 0x3f) as u32 * 255 / 63) as u8;
            let b = ((v & 0x1f) as u32 * 255 / 31) as u8;
            let want: u16 =
                (((r as u16) & 0xf8) << 8) | (((g as u16) & 0xfc) << 3) | ((b as u16) >> 3);
            assert_eq!(want, v, "the RGB565 round trip is not the identity at {v:#06x}");
            let mut out = [0u8; 2];
            fb.encode(v, &mut out);
            assert_eq!(u16::from_ne_bytes(out), v, "encode drifted at {v:#06x}");
        }
    }

    /// The measurement. Run it with:
    ///
    ///   cargo test --release --bin libra2-launcher2 -- --nocapture bench_full_frame_blit
    ///
    /// Two numbers, because they answer different questions.
    ///
    /// The MILLISECONDS are wall clock against a heap buffer, and a heap
    /// buffer is write-back cached. That flatters the old path badly: writing
    /// a destination column touches lw cache lines, and the next source row
    /// writes the very same lines one byte along, so the cache absorbs the
    /// scatter and the frame reaches DRAM in whole lines anyway. Cached
    /// memory is precisely the thing framebuffer memory is not. So the ms
    /// column is a floor, not the win.
    ///
    /// The BURSTS are what the panel pays. Every write_run is one run of
    /// consecutive bytes: on uncached or write-combining memory the cost is
    /// per burst, not per byte, and that is the number the fix moves.
    #[test]
    fn bench_full_frame_blit() {
        // The device's own mode: fb landscape 1680x1264 at 16bpp, portrait
        // 1264x1680 surface, the quarter turn the launcher defaults to.
        let (xres, yres, bpp) = (1680usize, 1264usize, 16u32);
        let line_length = xres * 2;
        let mut old_mem = vec![0u8; line_length * yres];
        let mut new_mem = vec![0u8; line_length * yres];
        let fb_old = stand_in(xres, yres, bpp, Rotation::Cw90, &mut old_mem);
        let fb_new = stand_in(xres, yres, bpp, Rotation::Cw90, &mut new_mem);
        let (lw, lh) = fb_old.logical_size();
        let frame = noise(lw * lh);

        let runs = 25;
        let mut old_best = std::time::Duration::MAX;
        let mut new_best = std::time::Duration::MAX;
        for _ in 0..runs {
            let t = std::time::Instant::now();
            for y in 0..lh {
                old_blit_line(&fb_old, y, 0, &frame[y * lw..(y + 1) * lw]);
            }
            old_best = old_best.min(t.elapsed());

            let t = std::time::Instant::now();
            fb_new.blit_frame(&frame, lw, Ink::Normal);
            new_best = new_best.min(t.elapsed());
        }

        // Same bytes, or the numbers below mean nothing.
        assert_eq!(old_mem, new_mem, "the two paths did not produce the same frame");

        // The old path is one store per pixel by construction: old_blit_line
        // calls old_put once per pixel and old_put writes once. The new path
        // is counted.
        // One store per pixel, at an even byte offset on an even line
        // length, so it never straddles: one 64-byte line per 2-byte pixel.
        let old_bursts = lw * lh;
        let old_lines = lw * lh;
        let (new_bursts, new_lines) = cost_of(|| fb_new.blit_frame(&frame, lw, Ink::Normal));
        let tiles = lh.div_ceil(TILE_ROWS);
        assert_eq!(
            new_bursts,
            lw * tiles,
            "blit_frame should issue one run per destination row per row-tile"
        );

        let o = old_best.as_secs_f64() * 1000.0;
        let n = new_best.as_secs_f64() * 1000.0;
        let bytes = lw * lh * 2;
        println!(
            "\n\
             full-frame blit, {lw}x{lh} portrait onto {xres}x{yres} at {bpp}bpp, Cw90, \
             best of {runs}. {bytes} bytes of pixels either way.\n\
             \n\
             \x20 old  blit_line per row, destination walked COLUMN-major\n\
             \x20        {o:.2} ms against a cached heap buffer\n\
             \x20        {old_bursts} destination bursts of 2 bytes\n\
             \x20        {old_lines} 64-byte lines touched: {oamp:.0}x write amplification\n\
             \n\
             \x20 new  blit_rect, destination walked ROW-major\n\
             \x20        {n:.2} ms against a cached heap buffer\n\
             \x20        {new_bursts} destination bursts of {mean:.0} bytes ({tiles} row-tiles)\n\
             \x20        {new_lines} 64-byte lines touched: {namp:.2}x write amplification\n\
             \n\
             \x20 {ratio:.0}x fewer bursts, {lratio:.0}x less traffic. Wall clock on\n\
             \x20 cached memory: {clock:.2}x.\n\
             \x20 The panel is uncached or write-combining, where the cost is per\n\
             \x20 burst; a heap buffer is write-back cached, which absorbs exactly\n\
             \x20 the scatter the panel cannot. The burst column is the win.\n",
            mean = bytes as f64 / new_bursts as f64,
            oamp = old_lines as f64 * 64.0 / bytes as f64,
            namp = new_lines as f64 * 64.0 / bytes as f64,
            ratio = old_bursts as f64 / new_bursts as f64,
            lratio = old_lines as f64 / new_lines as f64,
            clock = o / n,
        );
    }

    // ------------------------------------------- what the driver is asked for
    //
    // Round 16a. The stand-in has no fbdev node, so instead of issuing an
    // ioctl it records what it would have sent - which is what makes the whole
    // of libra2-ui/src/refresh.rs's choice table, and the transpose into the panel's own
    // frame, checkable on a bench with no device.

    use crate::refresh::{self, Reason, Trigger};

    /// A logical surface of flat white, the size this rotation presents.
    fn white(fb: &Framebuffer) -> (Vec<Rgb565Pixel>, usize) {
        let (lw, lh) = fb.logical_size();
        (vec![Rgb565Pixel(0xffff); lw * lh], lw)
    }

    #[test]
    fn a_paint_records_one_update_and_never_issues_an_ioctl() {
        let mut mem = vec![0u8; 40 * 30 * 2];
        let fb = stand_in(40, 30, 16, Rotation::Cw90, &mut mem);
        let (src, lw) = white(&fb);

        let marker = fb.paint(refresh::for_reason(Reason::InPage), |p| {
            p.rect_quantised(&src, lw, 2, 3, 5, 7, Quantise::Off);
        });

        let sent = fb.sent();
        assert_eq!(sent.len(), 1, "one paint, one update: {sent:?}");
        assert_eq!(sent[0].waveform, mxcfb::WAVEFORM_MODE_AUTO);
        assert_eq!(sent[0].mode, mxcfb::UPDATE_MODE_PARTIAL);
        // The marker is the paint's own, it counts from one, and it comes back
        // so a caller can fence on it.
        assert_eq!(marker, Some(1));
        assert_eq!(sent[0].marker, 1);

        // And a second paint gets a second marker rather than re-using the
        // first: a client that sent 1 for everything would be telling the
        // driver every update was the same one.
        fb.paint(refresh::for_reason(Reason::InPage), |p| {
            p.rect_quantised(&src, lw, 0, 0, 4, 4, Quantise::Off);
        });
        assert_eq!(fb.sent()[1].marker, 2);
    }

    #[test]
    fn a_paint_that_blitted_nothing_asks_for_nothing() {
        // The ordinary idle pass: Slint's damage region is empty, so the scope
        // runs and paints nothing. An update over a zero-area region would be
        // a working-buffer build and a waveform drive for no pixels.
        let mut mem = vec![0u8; 40 * 30 * 2];
        let fb = stand_in(40, 30, 16, Rotation::Cw90, &mut mem);
        let (src, lw) = white(&fb);

        assert_eq!(fb.paint(refresh::for_reason(Reason::InPage), |_| {}), None);
        // Including a rect with a zero side, which zones::split cannot produce
        // but which a damage region clamped to the surface can.
        let marker = fb.paint(refresh::for_reason(Reason::InPage), |p| {
            p.rect_quantised(&src, lw, 3, 3, 0, 9, Quantise::Off);
        });
        assert_eq!(marker, None);
        assert!(fb.sent().is_empty(), "{:?}", fb.sent());
    }

    // Round 14n: the control-taking update on open is a real panel's only.
    // A stand-in must record nothing until it is painted, or every count in
    // this file and in hittest would carry one phantom update.
    #[test]
    fn a_stand_in_takes_no_control_update_on_construction() {
        let mut mem = vec![0u8; 40 * 30 * 2];
        // SAFETY: mem outlives fb.
        let fb = unsafe { Framebuffer::over_slice(40, 30, 16, Rotation::None, &mut mem) };
        assert!(fb.sent().is_empty());
        assert!(!fb.latched.get());
    }

    #[test]
    fn the_region_is_the_panels_own_frame_in_every_rotation() {
        // THE ARITHMETIC THIS ROUND MOST HAS TO GET RIGHT. The ioctl names a
        // rectangle on the PANEL, which is landscape, and the launcher's rect
        // is on the portrait surface. Under a quarter turn the two are
        // transposed, so a region computed in the wrong frame would clean a
        // band across the page instead of down it, and would do it silently.
        for rotation in [Rotation::None, Rotation::Cw90, Rotation::Cw180, Rotation::Cw270] {
            let mut mem = vec![0u8; 40 * 30 * 2];
            let fb = stand_in(40, 30, 16, rotation, &mut mem);
            let (src, lw) = white(&fb);
            let (llw, llh) = fb.logical_size();
            let (x, y, w, h) = (2, 3, 5, 7);
            assert!(x + w <= llw && y + h <= llh);

            fb.paint(refresh::for_reason(Reason::InPage), |p| {
                p.rect_quantised(&src, lw, x, y, w, h, Quantise::Off);
            });
            let got = fb.sent()[0].region;

            // Against map_xy, which is the one definition of what a rotation
            // means and what the blit itself is checked against.
            let (ax, ay) = fb.map_xy(x, y, llw, llh);
            let (bx, by) = fb.map_xy(x + w - 1, y + h - 1, llw, llh);
            let want = (
                ax.min(bx),
                ay.min(by),
                ax.abs_diff(bx) + 1,
                ay.abs_diff(by) + 1,
            );
            assert_eq!(got, want, "{rotation:?}");
            // Area is preserved: a transpose moves pixels, it does not add or
            // lose any.
            assert_eq!(got.2 * got.3, w * h, "{rotation:?}");
            // And it is inside the panel, which is what the driver clamps
            // against.
            assert!(got.0 + got.2 <= fb.xres && got.1 + got.3 <= fb.yres, "{rotation:?}");
            // The row half is still rows_for_rect, so the two cannot drift.
            let rows = fb.rows_for_rect(x, y, w, h).expect("a real rect");
            assert_eq!((rows.start, rows.end), (got.1, got.1 + got.3), "{rotation:?}");
        }
    }

    #[test]
    fn the_quarter_turn_really_does_transpose_the_launchers_own_shape() {
        // The shipped rotation and a rectangle the shape of the status bar: a
        // band across the top of the portrait page, which on the panel is a
        // band down its left-hand side. Written out rather than derived, so
        // this test would fail if map_xy and surface_rect agreed on something
        // wrong.
        let mut mem = vec![0u8; 1680 * 1264 * 2];
        let fb = stand_in(1680, 1264, 16, Rotation::Cw90, &mut mem);
        let (lw, lh) = fb.logical_size();
        assert_eq!((lw, lh), (1264, 1680));
        // The whole width of the page, 100 px tall.
        let got = fb.surface_rect(0, 0, lw, 100).expect("a real rect");
        assert_eq!(got, (1680 - 100, 0, 100, 1264));
    }

    #[test]
    fn a_screen_change_names_every_pixel_whatever_was_blitted() {
        // Rule 1's region half. Slint's damage on a page change is often a
        // handful of rectangles rather than the page, and the flash has to
        // cover the glass rather than cover them.
        let mut mem = vec![0u8; 40 * 30 * 2];
        let fb = stand_in(40, 30, 16, Rotation::Cw90, &mut mem);
        let (src, lw) = white(&fb);

        fb.paint(refresh::for_reason(Reason::ScreenChange), |p| {
            p.rect_quantised(&src, lw, 1, 1, 2, 2, Quantise::Off);
        });
        let sent = fb.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].region, (0, 0, 40, 30));
        assert_eq!(sent[0].waveform, mxcfb::WAVEFORM_MODE_GC16);
        assert_eq!(sent[0].mode, mxcfb::UPDATE_MODE_FULL);
    }

    /// Round 14k item 3: the pass that opens the wake's frame when this build
    /// asks for one.
    #[test]
    fn the_wakes_white_pass_drives_every_byte_of_the_panel_to_paper() {
        // Every pixel format this file accepts, because the fill is one
        // memset and the claim that 0xff is white in all four is the whole of
        // why it can be.
        for bpp in [8u32, 16, 24, 32] {
            let bytes = (bpp as usize) / 8;
            let mut mem = vec![0x00u8; 40 * 30 * bytes];
            let fb = stand_in(40, 30, bpp, Rotation::Cw90, &mut mem);

            let marker = fb.paint(refresh::for_reason(Reason::WakeClear), |p| p.white());
            assert!(marker.is_some(), "{bpp} bpp: the white pass sent nothing");

            let sent = fb.sent();
            assert_eq!(sent.len(), 1, "{bpp} bpp: one update and no more");
            assert_eq!(sent[0].region, (0, 0, 40, 30), "{bpp} bpp: the whole panel");
            assert_eq!(sent[0].waveform, mxcfb::WAVEFORM_MODE_GC16);
            assert_eq!(sent[0].mode, mxcfb::UPDATE_MODE_FULL);
            drop(fb);
            assert!(
                mem.iter().all(|b| *b == 0xff),
                "{bpp} bpp: a byte of the mapping was left dark"
            );
        }
    }

    #[test]
    fn app_handoff_repaints_the_complete_frame_in_one_full_update() {
        for bpp in [8u32, 16, 24, 32] {
            let mut mem = vec![0u8; 40 * 30 * (bpp as usize / 8)];
            let fb = stand_in(40, 30, bpp, Rotation::Cw90, &mut mem);
            let (src, lw) = white(&fb);
            fb.paint(refresh::for_reason(Reason::AppPark), |p| p.frame(&src, lw));
            let sent = fb.sent();
            assert_eq!(sent.len(), 1, "no blank clearing frame before content");
            assert_eq!(sent[0].region, (0, 0, 40, 30));
            assert_eq!(sent[0].waveform, mxcfb::WAVEFORM_MODE_GC16);
            assert_eq!(sent[0].mode, mxcfb::UPDATE_MODE_FULL);
        }
    }

    #[test]
    fn weather_drives_only_its_damage_in_every_rotation() {
        for bpp in [16, 32] {
            for rotation in [Rotation::None, Rotation::Cw90, Rotation::Cw180, Rotation::Cw270] {
                let mut mem = vec![0u8; 40 * 30 * (bpp / 8) as usize];
                let fb = stand_in(40, 30, bpp, rotation, &mut mem);
                let (src, lw) = white(&fb);
                assert!(fb.paint(refresh::for_reason(Reason::Weather), |_| {}).is_none());
                fb.paint(refresh::for_reason(Reason::Weather), |p| {
                    p.rect_quantised(&src, lw, 2, 3, 4, 5, Quantise::Off);
                });
                let sent = fb.sent();
                assert_eq!(sent.len(), 1);
                assert_eq!(sent[0].region, fb.surface_rect(2, 3, 4, 5).unwrap());
                assert_eq!(sent[0].waveform, mxcfb::WAVEFORM_MODE_AUTO);
                assert_eq!(sent[0].mode, mxcfb::UPDATE_MODE_PARTIAL);
            }
        }
    }

    #[test]
    fn many_rects_in_one_paint_are_one_update_over_their_union() {
        // Rule 4, and the terminal is what it is for: a full grid repaint is
        // 40 by 33 cells, and an ioctl each would be 1320 builds and 1320
        // drives for one screenful of text.
        let mut mem = vec![0u8; 40 * 30 * 2];
        let fb = stand_in(40, 30, 16, Rotation::None, &mut mem);
        let (src, lw) = white(&fb);

        fb.paint(refresh::for_reason(Reason::InPage), |p| {
            p.rect_quantised(&src, lw, 2, 2, 3, 3, Quantise::Off);
            p.rect_quantised(&src, lw, 10, 12, 4, 2, Quantise::Off);
            p.rect_quantised(&src, lw, 6, 1, 1, 1, Quantise::Off);
        });
        let sent = fb.sent();
        assert_eq!(sent.len(), 1, "three rects, one update: {sent:?}");
        // Rotation::None, so the logical union is the panel rect: x 2..14,
        // y 1..14.
        assert_eq!(sent[0].region, (2, 1, 12, 13));
    }

    #[test]
    fn the_union_is_taken_in_the_logical_frame_and_mapped_once() {
        // Two rects far apart in logical Y are adjacent COLUMNS of the panel
        // under a quarter turn. Unioning after the map would still be one
        // rectangle, but unioning per rect and sending each would be two
        // updates, and unioning in the panel's frame corner by corner is the
        // arithmetic that is easy to get subtly wrong. One union, one map.
        let mut mem = vec![0u8; 40 * 30 * 2];
        let fb = stand_in(40, 30, 16, Rotation::Cw90, &mut mem);
        let (src, lw) = white(&fb);

        fb.paint(refresh::for_reason(Reason::InPage), |p| {
            p.rect_quantised(&src, lw, 1, 2, 3, 4, Quantise::Off);
            p.rect_quantised(&src, lw, 20, 30, 5, 6, Quantise::Off);
        });
        assert_eq!(fb.sent().len(), 1);
        let got = fb.sent()[0].region;
        // The logical union is x 1..25, y 2..36, and it goes through
        // surface_rect once.
        let want = fb.surface_rect(1, 2, 24, 34).expect("a real rect");
        assert_eq!(got, want);
        assert!(got.0 + got.2 <= fb.xres && got.1 + got.3 <= fb.yres);
    }

    #[test]
    fn a_paint_whose_every_piece_is_two_level_asks_for_du() {
        // Rule 3. The keyboard: every piece of the pass came back from
        // twotone::Zones::split quantised, so the launcher knows the union is
        // pure ink and pure paper and can ask for the waveform that is exact
        // over it.
        let mut mem = vec![0u8; 40 * 30 * 2];
        let fb = stand_in(40, 30, 16, Rotation::Cw90, &mut mem);
        let (src, lw) = white(&fb);

        fb.paint(refresh::for_reason(Reason::InPage), |p| {
            p.rect_quantised(&src, lw, 1, 1, 4, 4, Quantise::Threshold);
            p.rect_quantised(&src, lw, 6, 1, 4, 4, Quantise::Ordered);
        });
        let sent = fb.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].waveform, mxcfb::WAVEFORM_MODE_DU);
        assert_eq!(sent[0].mode, mxcfb::UPDATE_MODE_PARTIAL);
    }

    #[test]
    fn one_piece_with_greys_in_it_takes_the_whole_paint_back_to_auto() {
        // A keystroke that also puts a character in the text field: the board
        // is two level and the field is not, and DU over the field would draw
        // a picture Slint did not render. The merge goes the safe way, which
        // is the same direction the kernel's own epdc_submit_merge goes.
        let mut mem = vec![0u8; 40 * 30 * 2];
        let fb = stand_in(40, 30, 16, Rotation::Cw90, &mut mem);
        let (src, lw) = white(&fb);

        fb.paint(refresh::for_reason(Reason::InPage), |p| {
            p.rect_quantised(&src, lw, 1, 1, 4, 4, Quantise::Threshold);
            p.rect_quantised(&src, lw, 6, 1, 4, 4, Quantise::Off);
        });
        assert_eq!(fb.sent()[0].waveform, mxcfb::WAVEFORM_MODE_AUTO);

        // And a whole-frame blit is never two level, whatever a zone says
        // about a corner of it.
        fb.take_sent();
        fb.paint(refresh::for_reason(Reason::InPage), |p| {
            p.rect_quantised(&src, lw, 1, 1, 4, 4, Quantise::Threshold);
            p.frame(&src, lw);
        });
        assert_eq!(fb.sent()[0].waveform, mxcfb::WAVEFORM_MODE_AUTO);
    }

    #[test]
    fn a_two_level_keystroke_on_a_page_change_still_flashes() {
        // The board covers most of the page, so the pass that OPENS a page
        // with a keyboard on it is two level nearly everywhere. It must still
        // clean, or the page under it stays.
        let mut mem = vec![0u8; 40 * 30 * 2];
        let fb = stand_in(40, 30, 16, Rotation::Cw90, &mut mem);
        let (src, lw) = white(&fb);

        fb.paint(refresh::for_reason(Reason::ScreenChange), |p| {
            p.rect_quantised(&src, lw, 1, 1, 4, 4, Quantise::Threshold);
        });
        let sent = fb.sent();
        assert_eq!(sent[0].waveform, mxcfb::WAVEFORM_MODE_GC16);
        assert_eq!(sent[0].mode, mxcfb::UPDATE_MODE_FULL);
        assert_eq!(sent[0].region, (0, 0, 40, 30));
    }

    #[test]
    fn walking_the_four_pages_is_one_flash_each_and_no_more() {
        // The whole round, end to end, on a panel: the owner's own route
        // through Home, My Library, My Apps and Settings, with idle passes
        // between them. This is what "the ghosting is still there" was about
        // and what has to be true for it not to be.
        let mut mem = vec![0u8; 1680 * 1264 * 2];
        let fb = stand_in(1680, 1264, 16, Rotation::Cw90, &mut mem);
        let (src, lw) = white(&fb);
        let mut screens = refresh::Tracker::new();

        // Every pass paints SOMETHING, the way a real loop does when the clock
        // ticks or a row highlights, so a missing update would show up as a
        // missing entry rather than as an absent flash.
        for screen in [
            "home", "home", "library", "library", "library", "apps", "settings", "settings",
            "home",
        ] {
            let reason = screens.paint(screen, Trigger::Damage);
            fb.paint(refresh::for_reason(reason), |p| {
                p.rect_quantised(&src, lw, 0, 0, 200, 60, Quantise::Off);
            });
        }

        let sent = fb.sent();
        assert_eq!(sent.len(), 9, "one update per pass: {}", sent.len());
        let flashes: Vec<usize> = sent
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.waveform == mxcfb::WAVEFORM_MODE_GC16 && s.mode == mxcfb::UPDATE_MODE_FULL
            })
            .map(|(i, _)| i)
            .collect();
        // The first frame, then each of the four arrivals, then home again.
        assert_eq!(flashes, vec![0, 2, 5, 6, 8]);
        // Every flash names the whole panel, and every partial names less
        // than it.
        for (i, s) in sent.iter().enumerate() {
            if flashes.contains(&i) {
                assert_eq!(s.region, (0, 0, 1680, 1264), "update {i}");
            } else {
                assert_ne!(s.region, (0, 0, 1680, 1264), "update {i} flashed by accident");
                assert_eq!(s.waveform, mxcfb::WAVEFORM_MODE_AUTO, "update {i}");
                assert_eq!(s.mode, mxcfb::UPDATE_MODE_PARTIAL, "update {i}");
            }
        }
    }

    #[test]
    fn a_forecast_repaints_every_row_without_flashing_the_page() {
        // The SIGUSR1 whole-frame repaint with no resume and no turn behind
        // it. Every row of the panel is written, because that is what main.rs
        // blits, and the update names the panel - but AUTO, so the reader's
        // home screen does not invert because the weather moved.
        let mut mem = vec![0u8; 1680 * 1264 * 2];
        let fb = stand_in(1680, 1264, 16, Rotation::Cw90, &mut mem);
        let (src, lw) = white(&fb);
        let mut screens = refresh::Tracker::new();
        screens.paint("home", Trigger::Damage);

        let reason = screens.paint("home", Trigger::Weather);
        fb.paint(refresh::for_reason(reason), |p| p.frame(&src, lw));
        let sent = fb.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].region, (0, 0, 1680, 1264));
        assert_eq!(sent[0].waveform, mxcfb::WAVEFORM_MODE_AUTO);
        assert_eq!(sent[0].mode, mxcfb::UPDATE_MODE_PARTIAL);
    }

    #[test]
    fn a_region_past_the_panel_is_clamped_before_the_ioctl() {
        // The driver clamps too, and treats an empty region as a no-op rather
        // than an error (patch 0012). Relying on that would be asking the
        // kernel to correct this launcher's arithmetic.
        let mut mem = vec![0u8; 40 * 30 * 2];
        let fb = stand_in(40, 30, 16, Rotation::None, &mut mem);
        let (src, lw) = white(&fb);
        fb.paint(refresh::for_reason(Reason::InPage), |p| {
            p.rect_quantised(&src, lw, 38, 28, 500, 500, Quantise::Off);
        });
        let got = fb.sent()[0].region;
        assert_eq!(got, (38, 28, 2, 2));
        assert!(got.0 + got.2 <= fb.xres && got.1 + got.3 <= fb.yres);
    }

    #[test]
    fn a_scope_says_whether_anything_reached_it() {
        // What main.rs's page-change fail-safe reads. A scope that painted
        // nothing sends nothing, so a flash that was owed would be lost, and
        // this is the question that catches it.
        let mut mem = vec![0u8; 40 * 30 * 2];
        let fb = stand_in(40, 30, 16, Rotation::Cw90, &mut mem);
        let (src, lw) = white(&fb);

        fb.paint(refresh::for_reason(Reason::ScreenChange), |p| {
            assert!(!p.painted(), "nothing has been blitted yet");
            p.rect_quantised(&src, lw, 0, 0, 3, 3, Quantise::Off);
            assert!(p.painted());
            // A rect with no area does not count, because it writes nothing.
            p.rect_quantised(&src, lw, 0, 0, 0, 3, Quantise::Off);
            assert!(p.painted());
        });
        // And the other way round, on a scope that really did nothing.
        fb.paint(refresh::for_reason(Reason::ScreenChange), |p| {
            p.rect_quantised(&src, lw, 0, 0, 4, 0, Quantise::Off);
            assert!(!p.painted());
        });
        assert_eq!(fb.sent().len(), 1, "the empty scope sent an update");
    }

    #[test]
    fn the_stand_in_answers_a_wait_without_a_descriptor() {
        // It has no fbdev node, so an ioctl would go to whatever fd 0 happens
        // to be. The wait is counted instead, which is how handover.rs proves
        // the card is fenced on the driver.
        let mut mem = vec![0u8; 40 * 30 * 2];
        let fb = stand_in(40, 30, 16, Rotation::None, &mut mem);
        assert_eq!(fb.waits(), 0);
        fb.wait_for_update(1).expect("the stand-in always answers");
        fb.wait_for_update(2).expect("the stand-in always answers");
        assert_eq!(fb.waits(), 2);
    }
}

// ------------------------------------------------ letting go of the node
//
// These are the tests the "repaint after app exits" check could never be:
// they are about the fbdev NODE rather than about the frame. The frame was
// always correct. What was wrong was that the launcher never let the node go,
// so the driver never released the mxcfb latch and the correct frame never
// reached the glass (panel.rs).

#[cfg(test)]
mod release_tests {
    use super::*;
    use std::io::Write;

    /// A Framebuffer over a real file and a real mapping, standing in for
    /// /dev/fb0. `open()` cannot be used off the device because it asks the
    /// node for its geometry with two fbdev ioctls, and a regular file answers
    /// neither. Everything Drop touches is real here, which is what these
    /// tests are about.
    ///
    /// The descriptor comes back for a file-identity check after Drop. The mapping's ADDRESS deliberately does not: see
    /// `dropping_the_framebuffer_unmaps_the_mapping` for why no test here may
    /// ask anything of that address once the Framebuffer is gone.
    fn over_a_real_file(path: &std::path::Path, len: usize) -> (Framebuffer, i32) {
        let mut seed = File::create(path).expect("create the stand-in node");
        seed.write_all(&vec![0u8; len]).expect("size the stand-in node");
        drop(seed);

        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .expect("open the stand-in node");
        let fd = file.as_raw_fd();

        // SAFETY: mapping exactly the length the file was just given.
        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };
        assert_ne!(map, libc::MAP_FAILED, "mmap the stand-in node");

        (
            Framebuffer {
                server: RefCell::new(None),
                #[cfg(feature = "remarkable2")]
                tcon: None,
                #[cfg(feature = "paper-pure")]
                pure: None,
                file: Some(file),
                map: map as *mut u8,
                map_len: len,
                mapped: true,
                marker: Cell::new(0),
                latched: Cell::new(false),
                refused_said: Cell::new(false),
                sent: RefCell::new(Vec::new()),
                waits: Cell::new(0),
                xres: 8,
                yres: 4,
                bpp: 16,
                line_length: 16,
                grayscale: false,
                rotation: Rotation::None,
                surface: None,
                client: None,
            },
            fd,
        )
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("libra2-fb-release-{}-{}", std::process::id(), name));
        p
    }

    /// How many mappings of `path` this process still has, as the kernel
    /// itself lists them.
    ///
    /// /proc/self/maps names the backing file on the line for every
    /// file-backed mapping, so this asks about the FILE and never about an
    /// address. A line is: range, permissions, offset, device, inode, then the
    /// file. An unlinked file keeps its name there and gains a "(deleted)"
    /// field after it, so it is still counted.
    #[cfg(target_os = "linux")]
    fn mappings_of(path: &std::path::Path) -> usize {
        let name = path.to_str().expect("the stand-in node's path is UTF-8");
        assert!(
            !name.contains(char::is_whitespace),
            "the file is the last field of a maps line, so this path must have no spaces in it"
        );
        let maps = std::fs::read_to_string("/proc/self/maps").expect("read /proc/self/maps");
        maps.lines()
            .filter(|line| line.split_whitespace().nth(5) == Some(name))
            .count()
    }

    #[test]
    fn dropping_the_framebuffer_closes_the_descriptor() {
        // The count the driver keeps is a count of OPENS. A descriptor we
        // never close is an open the kernel still believes in, which is the
        // whole of the field bug.
        let path = tmp("fd");
        let (framebuffer, fd) = over_a_real_file(&path, 64);

        // SAFETY: fstat initializes these structs; the first fd is owned here.
        let mut before: libc::stat = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { libc::fstat(fd, &mut before) }, 0);
        drop(framebuffer);

        // Other test threads can reuse the descriptor immediately. Check its
        // file identity, not just whether the descriptor number is now open.
        let mut after: libc::stat = unsafe { std::mem::zeroed() };
        let result = unsafe { libc::fstat(fd, &mut after) };
        if result == -1 {
            assert_eq!(std::io::Error::last_os_error().raw_os_error(), Some(libc::EBADF));
        } else {
            assert_ne!((after.st_dev, after.st_ino), (before.st_dev, before.st_ino),
                "the framebuffer still owns its file after Drop");
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_panel_this_process_drives_itself_has_a_third_state() {
        // The reMarkable 2 surface, as the adapter lays it out and as
        // the stand-in above already proves the blitting against: 1404
        // by 1872 at 16 bpp, stride 2808, no rotation. The numbers are
        // the adapter constants so the two cannot drift apart.
        #[cfg(feature = "remarkable2")]
        {
            use inkhub_platform_linux::swtcon;
            assert_eq!((swtcon::PANEL_WIDTH, swtcon::PANEL_HEIGHT), (1404, 1872));
            assert_eq!(swtcon::SURFACE_LINE_LENGTH, 1404 * 2);
            assert_eq!(swtcon::SURFACE_BYTES_PER_PIXEL, 2);
        }
        let mut surface = vec![0u8; 1404 * 1872 * 2];
        // SAFETY: the surface outlives the stand-in in this scope.
        let fb = unsafe { Framebuffer::over_slice(1404, 1872, 16, Rotation::None, &mut surface) };
        assert_eq!(fb.logical_size(), (1404, 1872), "native portrait: nothing is turned");
        assert_eq!(fb.line_length, 2808);
        assert_eq!(fb.layout(), Layout { xres: 1404, yres: 1872, bpp: 16, line_length: 2808, rotation: Rotation::None });
        assert!(!fb.drives_its_own_panel(), "a stand-in drives nothing, which is the dry run");
        // The dry run records what it was asked for rather than driving
        // it, which is what the installer verifies with.
        let marker = fb.paint(crate::refresh::for_reason(crate::refresh::Reason::FirstFrame), |paint| paint.white());
        assert!(marker.is_some());
        let sent = fb.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].region, (0, 0, 1404, 1872));
        assert_eq!(sent[0].waveform, mxcfb::WAVEFORM_MODE_GC16);
        assert_eq!(sent[0].mode, mxcfb::UPDATE_MODE_FULL);
    }

    #[test]
    fn a_panel_fault_is_remembered_for_the_session_to_end_on() {
        // Nothing clears it: on a board whose timing controller is ours
        // there is no kernel to carry on without us, so the one honest
        // answer to a failed drive is to end the session.
        assert!(!panel_fault_seen(), "no fault before one happens");
        note_panel_fault();
        assert!(panel_fault_seen());
        PANEL_FAULT.store(false, Ordering::SeqCst);
    }

    #[test]
    fn the_dry_run_is_one_spelling_and_nothing_else() {
        assert!(dry_run_value(Some("1")));
        for value in [Some("0"), Some("yes"), Some("true"), Some(""), Some(" 1"), None] {
            assert!(!dry_run_value(value), "{value:?}");
        }
    }

    // /proc/self/maps is the kernel's own list, and only Linux keeps one.
    // Only Linux has an fbdev to hand back either, so there is nothing here
    // to prove on another kernel.
    #[cfg(target_os = "linux")]
    #[test]
    fn dropping_the_framebuffer_unmaps_the_mapping() {
        // And the half that would have looked correct while doing nothing: a
        // live mapping holds the open file description by itself, so a leaked
        // mmap keeps fb_release from ever running even with every descriptor
        // closed.
        //
        // Ask this of the FILE, never of the address it was mapped at. The
        // address is not ours once munmap has run: it is one free page, and
        // the very next mmap anywhere in this process - a thread stack, an
        // allocator arena, another test running beside this one - can be
        // handed it straight back. A test that probes the address is
        // therefore asking "has anyone mapped anything here", which the rest
        // of the suite can answer yes to whatever our Drop did, and it did
        // exactly that a few times in every hundred runs.
        //
        // The map list cannot go that way. An unrelated mapping does not
        // carry our file's name, nothing else in the process opens this path,
        // and the read below happens after munmap ON THIS THREAD, so a vma
        // that is gone cannot reappear underneath us. Please do not regress
        // this to probing an address.
        let path = tmp("map");
        let (framebuffer, _) = over_a_real_file(&path, 64);

        // The other way this could go quiet: a lookup that never finds
        // anything would "pass" below for the rest of time.
        assert_eq!(
            mappings_of(&path),
            1,
            "the stand-in node is mapped before the drop, or this proves nothing"
        );

        drop(framebuffer);

        assert_eq!(
            mappings_of(&path),
            0,
            "the mapping survived the framebuffer's Drop: {} is still in this \
             process's own map list. A mapping holds the open file description \
             on its own, so on the device the fbdev node would stay open however \
             many descriptors were closed, fb_release would never run, the mxcfb \
             latch would never release, and the panel the launcher believes it \
             handed back would stay frozen.",
            path.display()
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_heap_stand_in_is_never_unmapped() {
        // The other direction: `mapped` is what tells Drop whether there is a
        // mapping at all, and the blit tests hand it borrowed heap memory.
        // Calling munmap on that would be a wild free.
        let mut mem = vec![0u8; 64];
        let ptr = mem.as_mut_ptr();
        {
            let framebuffer = Framebuffer {
                server: RefCell::new(None),
                #[cfg(feature = "remarkable2")]
                tcon: None,
                #[cfg(feature = "paper-pure")]
                pure: None,
                file: None,
                map: ptr,
                map_len: mem.len(),
                mapped: false,
                marker: Cell::new(0),
                latched: Cell::new(false),
                refused_said: Cell::new(false),
                sent: RefCell::new(Vec::new()),
                waits: Cell::new(0),
                xres: 8,
                yres: 4,
                bpp: 16,
                line_length: 16,
                grayscale: false,
                rotation: Rotation::None,
                surface: None,
                client: None,
            };
            drop(framebuffer);
        }
        // Still ours, still readable, still the same buffer.
        assert_eq!(mem.len(), 64);
        assert_eq!(mem[0], 0);
    }
}

// ------------------------------------------------------------- the client
//
// THE PANEL'S FOURTH STATE, tested with no panel anywhere. Every one of
// these calls `open_for` or `panel_facts_for` and hands it a profile by
// name the way `remarkable/dry_run.rs` already does: in the container
// `/proc/device-tree/model` answers none of the three boards, so
// `Framebuffer::open` and `Framebuffer::panel_facts` would return
// `Unsupported` before they reached anything this round wrote.
//
// The owner side is a `display::Server` over `display::TestPanel`, and
// the client side runs in a thread: `Client::connect` blocks on its
// reply, so something has to pump while it does, and a `Framebuffer`
// holds a raw pointer and cannot cross a thread. So the thread builds
// one, uses it and drops it, and only plain data comes back.

#[cfg(test)]
mod client_tests {
    use super::*;
    use crate::display::{self, PanelSink, Server, Surface, TestPanel};
    use std::rc::Rc as TestRc;

    const W: usize = 1404;
    const H: usize = 1872;

    /// The one environment variable this round adds is process wide, so
    /// the tests that set it take this first.
    fn socket_var_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn socket(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("inkhub-fb-client-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(format!("{name}.sock"))
    }

    struct Owner {
        server: Server,
        panel: TestRc<TestPanel>,
        _surface: Surface,
        path: std::path::PathBuf,
    }

    fn owner(name: &str) -> Owner {
        let surface = Surface::create(W, H).expect("create the surface");
        // SAFETY: the surface is kept in the Owner, which outlives the panel.
        let panel = TestRc::new(unsafe { TestPanel::over(surface.ptr(), surface.len()) });
        let path = socket(name);
        let sink: TestRc<dyn PanelSink> = panel.clone();
        let server = Server::bind(&path, sink, &surface, W, H).expect("bind");
        Owner { server, panel, _surface: surface, path }
    }

    /// Run `f` in a thread with the socket variable set, pumping the
    /// owner until it finishes. Only plain data comes back.
    fn as_a_child<T: Send + 'static>(
        owner: &mut Owner, f: impl FnOnce(std::path::PathBuf) -> T + Send + 'static) -> T {
        let path = owner.path.clone();
        let handle = std::thread::spawn(move || f(path));
        loop {
            owner.server.pump().expect("the owner pumped");
            if handle.is_finished() { return handle.join().expect("the child finished"); }
            std::thread::yield_now();
        }
    }

    #[test]
    fn a_client_opens_without_the_feature() {
        // THE MACHINE-CHECKABLE HALF OF THE READER'S LICENCE POSITION.
        // The whole client path compiles, runs and passes with no
        // feature, so a reader that links no software TCON still opens a
        // book on this board.
        let _lock = socket_var_lock();
        let _fault = panel_fault_lock();
        clear_panel_fault_for_test();
        let mut owner = owner("client-open");
        let seen = as_a_child(&mut owner, |path| {
            std::env::set_var(crate::display::SOCKET_VAR, &path);
            let fb = Framebuffer::open_for(&crate::platform::REMARKABLE2, "/dev/fb0")
                .expect("the client opened");
            std::env::remove_var(crate::display::SOCKET_VAR);
            let src = vec![slint::platform::software_renderer::Rgb565Pixel(0xffff); 8 * 8];
            let marker = fb.paint(crate::refresh::Refresh {
                waveform: mxcfb::WAVEFORM_MODE_GC16,
                mode: mxcfb::UPDATE_MODE_FULL,
                region: crate::refresh::Region::WholePanel,
            }, |paint| paint.rect_quantised(&src, 8, 0, 0, 8, 8, crate::twotone::Quantise::Off));
            (fb.xres, fb.yres, fb.line_length, fb.bpp, fb.rotation,
                fb.panel_is_shared(), fb.drives_its_own_panel(), marker.is_some())
        });
        assert_eq!(seen.0, W);
        assert_eq!(seen.1, H);
        assert_eq!(seen.2, crate::display::surface_line_length(W));
        assert_eq!(seen.3, 16);
        assert_eq!(seen.4, Rotation::None, "flat, and the same as the owner's own answer");
        assert!(seen.5, "the panel is shared");
        assert!(!seen.6, "and a client drives no panel of its own");
        assert!(seen.7, "the update was granted");
        assert_eq!(owner.panel.updates().len(), 1);
    }

    #[test]
    fn the_owner_path_is_taken_when_the_socket_variable_is_absent() {
        let _lock = socket_var_lock();
        let _fault = panel_fault_lock();
        clear_panel_fault_for_test();
        std::env::remove_var(crate::display::SOCKET_VAR);
        let err = match Framebuffer::open_for(&crate::platform::REMARKABLE2, "/dev/fb0") {
            Ok(_) => panic!("with no socket named there is nothing to be a client of, and no \
                             panel on this bench to be an owner of"),
            Err(e) => e,
        };
        // With the feature off that is `open_swtcon`'s no-feature body,
        // and THAT ERROR IS THE ASSERTION: it is how this test tells the
        // owner path from the client path with no panel anywhere.
        #[cfg(not(feature = "remarkable2"))]
        {
            assert_eq!(err.kind(), std::io::ErrorKind::Unsupported, "{err}");
            assert!(err.to_string().contains("without the remarkable2 feature"), "{err}");
        }
        #[cfg(feature = "remarkable2")]
        {
            // With the feature on it reaches the adapter, which refuses
            // on the profile of this bench. Either way it is not the
            // client path.
            let _ = err;
        }
    }

    #[test]
    fn panel_facts_opens_nothing_on_this_board() {
        let nowhere = "/there/is/no/such/node/fb0";
        let facts = Framebuffer::panel_facts_for(&crate::platform::REMARKABLE2, nowhere)
            .expect("the profile answers, and the path is never opened");
        assert_eq!(facts, PanelFacts { rotation: Rotation::None, xres: 1404, yres: 1872 });

        // And the other backend really is the reader's own fbdev path
        // rather than a second copy of it: a path that is not a
        // framebuffer node fails exactly as the open fails.
        let facts_err = match Framebuffer::panel_facts_for(&crate::platform::KOBO_LIBRA2, nowhere) {
            Ok(_) => panic!("there is no node there"),
            Err(e) => e,
        };
        let open_err = match Framebuffer::open_for(&crate::platform::KOBO_LIBRA2, nowhere) {
            Ok(_) => panic!("and the open says the same"),
            Err(e) => e,
        };
        assert_eq!(facts_err.kind(), open_err.kind());
        assert_eq!(facts_err.raw_os_error(), open_err.raw_os_error());
    }

    #[test]
    fn the_surface_is_unmapped_before_the_socket_is_closed() {
        let _lock = socket_var_lock();
        let _fault = panel_fault_lock();
        clear_panel_fault_for_test();
        let mut owner = owner("drop-order");
        let order = as_a_child(&mut owner, |path| {
            std::env::set_var(crate::display::SOCKET_VAR, &path);
            let fb = Framebuffer::open_for(&crate::platform::REMARKABLE2, "/dev/fb0").unwrap();
            std::env::remove_var(crate::display::SOCKET_VAR);
            let _ = display::take_drops();
            drop(fb);
            display::take_drops()
        });
        assert_eq!(order, vec!["surface", "client"],
            "the mapping has to be gone before the claim is released, or a dying child can \
             scribble on the session's own Home repaint");
    }

    /// BENCH STEP 2'S `seals` LEG, WITH NO BENCH.
    ///
    /// `if !surface.is_sealed()` in `open_swtcon` is the whole of the
    /// seal gate: `Surface::create` deliberately does not gate, because
    /// under qemu-user the `fcntl` passthrough is the emulator's and not
    /// this board's kernel, so the refusal lives at the one place the
    /// kernel under the call is known. Nothing exercised its Err branch,
    /// and an inverted or deleted gate would have been caught by nobody
    /// but the operator at the panel with the tablet already installed.
    ///
    /// The assertion is the message as well as the kind, because
    /// `check_device`'s own holder refusal comes back from a line or two
    /// further on and would otherwise pass for this one.
    #[cfg(feature = "remarkable2")]
    #[test]
    fn the_owner_refuses_an_unsealed_surface_before_the_tcon_and_before_the_governor() {
        let _lock = socket_var_lock();
        let _fault = panel_fault_lock();
        clear_panel_fault_for_test();
        std::env::remove_var(crate::display::SOCKET_VAR);
        crate::display::set_bench_fault_for_test(Some(crate::display::BenchFault::Seals));
        let opened = Framebuffer::open_for(&crate::platform::REMARKABLE2, "/dev/fb0");
        crate::display::clear_bench_fault_for_test();
        let Err(refusal) = opened else {
            panic!("an unsealed surface must be refused before the TCON and before the governor");
        };
        assert_eq!(refusal.kind(), std::io::ErrorKind::Unsupported);
        assert!(refusal.to_string().contains("would not seal"),
            "the seal gate and not check_device's holder walk: {refusal}");
    }

    #[test]
    fn the_owners_listener_goes_before_its_tcon_and_then_its_surface() {
        // THE OTHER HALF OF THE FIELD ORDER, and the half that matters
        // more. The client's two were covered and the owner's were not,
        // so a reorder of `server` and `surface` compiled and shipped:
        // the TCON's park-and-blank on the way out would then read a
        // mapping that had already been munmapped.
        //
        // What runs off the device is `server` before `surface`. The
        // `tcon` between them cannot be stood up in the container at
        // all, because `swtcon::Display` wants a real node, a wbf and
        // two real-time threads; its place is held by the declaration
        // order in the struct and by this test failing the moment the
        // two ends move past each other.
        let _fault = panel_fault_lock();
        clear_panel_fault_for_test();
        let surface = Surface::create(W, H).expect("create the surface");
        // SAFETY: the panel is dropped with the Framebuffer below, which
        // owns the surface it reads.
        let panel = TestRc::new(unsafe { TestPanel::over(surface.ptr(), surface.len()) });
        let sink: TestRc<dyn PanelSink> = panel.clone();
        let path = socket("owner-drop-order");
        let server = Server::bind(&path, sink, &surface, W, H).expect("bind");
        let map = surface.ptr();
        let map_len = surface.len();
        let fb = Framebuffer {
            server: RefCell::new(Some(server)),
            #[cfg(feature = "remarkable2")]
            tcon: None,
            #[cfg(feature = "paper-pure")]
            pure: None,
            file: None,
            map,
            map_len,
            mapped: false,
            marker: Cell::new(0),
            latched: Cell::new(false),
            refused_said: Cell::new(false),
            sent: RefCell::new(Vec::new()),
            waits: Cell::new(0),
            xres: W,
            yres: H,
            bpp: 16,
            line_length: crate::display::surface_line_length(W),
            grayscale: false,
            rotation: Rotation::None,
            surface: Some(surface),
            client: None,
        };
        let _ = display::take_drops();
        drop(fb);
        assert_eq!(display::take_drops(), vec!["server", "surface"],
            "the listener and any live claim go first, then the TCON parks and gives the clock \
             back, and only then is the mapping it was reading unmapped");
    }

    #[test]
    fn a_second_open_in_one_process_reconnects_and_draws() {
        // THE REOPEN. The reader opens its Framebuffer three times in
        // one process and every app reopens after each park.
        let _lock = socket_var_lock();
        let _fault = panel_fault_lock();
        clear_panel_fault_for_test();
        let mut owner = owner("reopen");
        let granted = as_a_child(&mut owner, |path| {
            std::env::set_var(crate::display::SOCKET_VAR, &path);
            let first = Framebuffer::open_for(&crate::platform::REMARKABLE2, "/dev/fb0").unwrap();
            drop(first);
            let second = Framebuffer::open_for(&crate::platform::REMARKABLE2, "/dev/fb0").unwrap();
            std::env::remove_var(crate::display::SOCKET_VAR);
            let src = vec![slint::platform::software_renderer::Rgb565Pixel(0xffff); 8 * 8];
            let marker = second.paint(crate::refresh::Refresh {
                waveform: mxcfb::WAVEFORM_MODE_AUTO,
                mode: mxcfb::UPDATE_MODE_PARTIAL,
                region: crate::refresh::Region::WholePanel,
            }, |paint| paint.rect_quantised(&src, 8, 0, 0, 8, 8, crate::twotone::Quantise::Off));
            marker.is_some()
        });
        assert!(granted, "the second open reconnected and its update was granted");
        assert_eq!(owner.panel.updates().len(), 1,
            "one update, from the second open: the first never drew and never claimed");
    }

    #[test]
    fn a_panel_fault_stops_an_app_through_the_path_it_already_has() {
        // `Surface::checkpoint` opens a Framebuffer to exist at all, so
        // what is asserted is its first line, which is the whole of the
        // change: every app already breaks its loop on Stopped, so the
        // fault reaches all thirteen through a path already written and
        // already tested.
        let _guard = panel_fault_lock();
        clear_panel_fault_for_test();
        assert_eq!(crate::appsleep::panel_fault_wake(), None);
        note_panel_fault();
        assert_eq!(crate::appsleep::panel_fault_wake(), Some(crate::appsleep::Wake::Stopped));
        clear_panel_fault_for_test();
    }
}

#[cfg(test)]
mod app_sensor_tests {
    use super::*;
    #[test]
    fn remarkable_sensor_endpoints_are_reversed_before_each_rotation() {
        for rotation in [Rotation::None,Rotation::Cw90,Rotation::Cw180,Rotation::Cw270] {
            for (sensor,physical) in [(0,1871),(1871,0),(9999,0)] {
                assert_eq!(rotation.touch_to_logical(1404,1872,0,app_sensor_y(sensor,1872,true)),
                    rotation.touch_to_logical(1404,1872,0,physical));
            }
        }
    }
    #[test]
    fn kobo_keeps_its_unmirrored_vertical_mapping() {
        for y in [0,17,1263] { assert_eq!(app_sensor_y(y,1264,false),y); }
        assert_eq!(app_sensor_y(9999,1264,false),1263);
        assert_eq!(app_sensor_y(0,0,true),0);
    }
}

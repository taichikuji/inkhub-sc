//! remarkable2-pattern: the InkHub display-proof pattern program for the
//! reMarkable 2, on the patched swtcon crate.
//!
//! Stages (docs/ports/remarkable-2.md, "Display proof candidates"):
//!   white   full-panel Gc16 white
//!   ramp    16-step grey ramp inside a black border, with the corner marker
//!   marker  the corner marker alone on white
//!   du      a 400 x 400 black box in the middle, Du, partial rect
//!   gl16    a 400 x 400 mid-grey box below the middle, GL16 (the crate's Gc16Fast, WBF mode 3), partial rect;
//!           the earlier glf stage asked the crate's Glf, which is WBF mode 6, A2 in the reference's table,
//!           a black-and-white mode with no transition to grey: session s4 showed nothing for it
//!   all     white, ramp, a white clear, du, gl16, marker in one process
//!
//! Safety rules built in, all before a byte reaches the panel:
//!   - the model must read "reMarkable 2.0";
//!   - /sys/class/graphics/fb0 must be mxs-lcdif, 260x23936 virtual, 32 bpp,
//!     stride 1040 (the geometry the facts were read on), and the patched
//!     crate re-checks what the kernel commits;
//!   - exactly one .wbf under /var/lib/uboot unless --wbf names one;
//!   - the sy7636a hwmon must exist;
//!   - no other process may hold /dev/fb0;
//!   - the rails must read as recorded with xochitl stopped (SDOE, EPD_VCOM
//!     and vcom disabled, GDOE enabled, power_good OFF, no fault) before the
//!     open, and all enabled with power_good ON once the crate has unblanked
//!     on the neutral slot, or the run is refused;
//!   - the raw sy7636a reading with the rails up must be 1 to 50 C (the
//!     window the C++ reference build refuses outside of), or the open is
//!     refused before the init clear;
//!   - --i-am-at-the-panel is required to drive.
//! During the run the crate's deadline detector aborts and blanks once
//! more neutral frames went into a waveform than --allow-misses permits
//! (the count is the frames the panel actually got: from the pan-to-pan
//! periods, and one lost phase per data pan that returned on a stale
//! frame-done status); SIGTERM, SIGINT, SIGHUP and SIGPIPE stop the run
//! and blank; a normal exit blanks. Every path prints the rails afterwards.
//!
//! --bench-encode is the CPU-only dry run of the pacing: the real
//! generator and vsync threads against an in-memory ring whose pans take
//! the panel tick and which models the driver's frame-done status (a pan
//! issued after an unacknowledged boundary returns at once and does not
//! scan), a synthetic waveform of --bench-phases phases, the same timing
//! line as a stage. It opens no device node and can run with the stock UI
//! up; the supervisor runs it before it stops xochitl and refuses the
//! armed run if it misses.
//! (Rust ignores SIGPIPE by default, so a write to a dead pipe would
//! panic in println! instead; the panic unwinds through Swtcon's Drop,
//! which parks on slot 16 and blanks. The supervisor gives the program
//! a log file for stdout, so neither path is expected on the tablet.)
//!
//! --root DIR prefixes every absolute path (/proc, /sys, /dev/fb0,
//! /var/lib/uboot) so the refusals run under qemu against a fake tree.

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use swtcon::constants::{SCREEN_HEIGHT, SCREEN_WIDTH};
use swtcon::runtime::{PANEL_TICK_US, UpdateMsg};
use swtcon::{Mode, OpenOptions, PanStats, Rect, RtPriorities, RuntimeOptions, Swtcon};

/// SCHED_FIFO for the crate's threads; the main thread of this program
/// stays at normal priority. The vsync thread sits at 98 (xochitl runs
/// its vsync-flip at 99 and its framegen at 98): it sleeps in the ioctl
/// nearly all the time and must issue the next pan the moment the
/// previous one returns. The generator and its worker hold both cores
/// for a whole pass, so they sit at 49: above every normal task, below
/// the tablet's kernel irq threads at 50 (the epd power-good line, the
/// imx thermal and the two PMICs, the Wacom, the touch controller, the
/// two mmc hosts), which the second revision's 97 would have starved for
/// a pass at a time.
const RT_VSYNC: i32 = 98;
const RT_GENERATOR: i32 = 49;
/// The raw sy7636a reading, before the 2 C offset, must fall inside this
/// window with the rails up: the same 1 to 50 C the C++ reference build
/// refuses outside of (qsgepaper-test-proof.patch).
const RAW_TEMP_MIN_C: i32 = 1;
const RAW_TEMP_MAX_C: i32 = 50;
/// FBIOBLANK on the tablet: the sy7636a power-good wait.
const BENCH_BLANK_MS: u64 = 65;

const EXIT_USAGE: i32 = 2;
const EXIT_REFUSED: i32 = 3;
const EXIT_DEADLINE: i32 = 4;
const EXIT_RUNTIME: i32 = 5;
const EXIT_SIGNAL: i32 = 130;

const EXPECTED_MODEL: &str = "reMarkable 2.0";
const EXPECTED_FB_NAME: &str = "mxs-lcdif";
const EXPECTED_VIRTUAL: &str = "260,23936";
const EXPECTED_BPP: &str = "32";
const EXPECTED_STRIDE: &str = "1040";
const SY7636A_DEV: &str = "/sys/bus/i2c/devices/3-0062";

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_sig: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

fn install_signal_handlers() {
    // SAFETY: a plain flag-setting handler on the four stop signals.
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = on_signal as *const () as usize;
        libc::sigemptyset(&mut sa.sa_mask);
        sa.sa_flags = 0;
        for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP, libc::SIGPIPE] {
            libc::sigaction(sig, &sa, std::ptr::null_mut());
        }
    }
}

fn stop_requested() -> bool { STOP.load(Ordering::SeqCst) }

// ---------------------------------------------------------------------
// Options
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage { White, Ramp, Marker, Du, Gl16, Clear }

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Stage::White => "white", Stage::Ramp => "ramp", Stage::Marker => "marker",
            Stage::Du => "du", Stage::Gl16 => "gl16", Stage::Clear => "clear",
        }
    }
    fn parse(s: &str) -> Option<Vec<Stage>> {
        Some(match s {
            "white" => vec![Stage::White],
            "ramp" => vec![Stage::Ramp],
            "marker" => vec![Stage::Marker],
            "du" => vec![Stage::Du],
            "gl16" => vec![Stage::Gl16],
            "all" => vec![Stage::White, Stage::Ramp, Stage::Clear, Stage::Du, Stage::Gl16, Stage::Marker],
            _ => return None,
        })
    }
    fn expect(self) -> &'static str {
        match self {
            Stage::White => "the whole panel white with no marks (a no-op drive on a freshly cleared panel; anything that appears is a fault)",
            Stage::Ramp => "a black 24 px frame; inside it 16 horizontal bands, white at the top to black at the bottom; a black right-angle triangle in the top-left corner and a black bar along the left half of the top edge",
            Stage::Marker => "white panel with only the black triangle in the top-left corner and the black bar along the left half of the top edge",
            Stage::Du => "a 400 x 400 black square in the middle of a white panel, nothing else changed",
            Stage::Gl16 => "a 400 x 400 mid-grey square below the middle of the panel, nothing else changed (GL16, WBF mode 3)",
            Stage::Clear => "the panel cleared to white",
        }
    }
}

struct Opts {
    root: PathBuf,
    fb: Option<PathBuf>,
    wbf: Option<PathBuf>,
    stages: Vec<Stage>,
    armed: bool,
    check_only: bool,
    allow_misses: u32,
    row_base: usize,
    prefetch: i32,
    threads: usize,
    hold: u64,
    pause: bool,
    rt: bool,
    flush_timeout: u64,
    bench: bool,
    bench_phases: u32,
    bench_reps: u32,
}

fn usage() -> ! {
    eprintln!("usage: remarkable2-pattern --stage white|ramp|marker|du|gl16|all [--i-am-at-the-panel]
       [--root DIR] [--fb PATH] [--wbf PATH] [--check-only] [--allow-misses N]
       [--row-base 3|4] [--prefetch N] [--threads N] [--hold SECS] [--pause] [--no-rt]
       [--flush-timeout SECS]
       remarkable2-pattern --bench-encode [--bench-phases N] [--bench-reps N]
       [--allow-misses N] [--prefetch N] [--threads N] [--no-rt]
       remarkable2-pattern --list
Without --i-am-at-the-panel the checks run and nothing is driven.
--bench-encode opens no device: the generator against an in-memory ring paced at the panel tick.
Exit: 0 ok, 2 usage, 3 refused, 4 missed frame (panel blanked; in the bench: misses), 5 runtime error, 130 stopped by a signal.");
    std::process::exit(EXIT_USAGE);
}

fn parse_args() -> Opts {
    let mut o = Opts {
        root: PathBuf::from("/"),
        fb: None, wbf: None, stages: Vec::new(),
        armed: false, check_only: false, allow_misses: 0, row_base: 4, prefetch: 8, threads: 2,
        hold: 0, pause: false, rt: true, flush_timeout: 30,
        bench: false, bench_phases: 38, bench_reps: 3,
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    let need = |i: &mut usize, what: &str| -> String {
        *i += 1;
        match args.get(*i) { Some(v) => v.clone(), None => { eprintln!("{what} needs a value"); usage() } }
    };
    while i < args.len() {
        match args[i].as_str() {
            "--list" => {
                println!("white ramp marker du gl16 all");
                std::process::exit(0);
            }
            "--stage" => { let v = need(&mut i, "--stage"); o.stages = match Stage::parse(&v) { Some(s) => s, None => { eprintln!("unknown stage {v}"); usage() } }; }
            "--root" => { o.root = PathBuf::from(need(&mut i, "--root")); }
            "--fb" => { o.fb = Some(PathBuf::from(need(&mut i, "--fb"))); }
            "--wbf" => { o.wbf = Some(PathBuf::from(need(&mut i, "--wbf"))); }
            "--i-am-at-the-panel" => o.armed = true,
            "--check-only" => o.check_only = true,
            "--allow-misses" => { o.allow_misses = need(&mut i, "--allow-misses").parse().unwrap_or_else(|_| usage()); }
            "--row-base" => { o.row_base = need(&mut i, "--row-base").parse().unwrap_or_else(|_| usage()); if o.row_base != 3 && o.row_base != 4 { usage() } }
            "--prefetch" => { o.prefetch = need(&mut i, "--prefetch").parse().unwrap_or_else(|_| usage()); if !(1..=15).contains(&o.prefetch) { usage() } }
            "--threads" => { o.threads = need(&mut i, "--threads").parse().unwrap_or_else(|_| usage()); if !(1..=4).contains(&o.threads) { usage() } }
            "--bench-encode" => o.bench = true,
            "--bench-phases" => { o.bench_phases = need(&mut i, "--bench-phases").parse().unwrap_or_else(|_| usage()); if !(1..=1024).contains(&o.bench_phases) { usage() } }
            "--bench-reps" => { o.bench_reps = need(&mut i, "--bench-reps").parse().unwrap_or_else(|_| usage()); if !(1..=100).contains(&o.bench_reps) { usage() } }
            "--hold" => { o.hold = need(&mut i, "--hold").parse().unwrap_or_else(|_| usage()); }
            "--flush-timeout" => { o.flush_timeout = need(&mut i, "--flush-timeout").parse().unwrap_or_else(|_| usage()); }
            "--pause" => o.pause = true,
            "--no-rt" => o.rt = false,
            "-h" | "--help" => usage(),
            other => { eprintln!("unexpected argument {other}"); usage() }
        }
        i += 1;
    }
    if o.stages.is_empty() && !o.check_only && !o.bench {
        eprintln!("--stage is required (or --check-only, or --bench-encode)");
        usage();
    }
    o
}

// ---------------------------------------------------------------------
// Read-only checks
// ---------------------------------------------------------------------

struct Env { root: PathBuf }

impl Env {
    fn p(&self, abs: &str) -> PathBuf { self.root.join(abs.trim_start_matches('/')) }
    fn read(&self, abs: &str) -> Result<String, String> {
        fs::read_to_string(self.p(abs)).map(|s| s.trim().to_string())
            .map_err(|e| format!("{}: {e}", self.p(abs).display()))
    }
}

#[derive(Debug, Clone)]
struct Rails {
    sdoe: String, epd_vcom: String, vcom: String, gdoe: String,
    power_good: String, fault: String, vcom_mv: String,
}

impl Rails {
    fn read(env: &Env) -> Result<Rails, String> {
        let mut states = std::collections::HashMap::new();
        let dir = env.p("/sys/class/regulator");
        let entries = fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let name = match fs::read_to_string(path.join("name")) { Ok(n) => n.trim().to_string(), Err(_) => continue };
            let state = fs::read_to_string(path.join("state")).map(|s| s.trim().to_string()).unwrap_or_else(|_| "(no state)".into());
            states.insert(name, state);
        }
        let get = |n: &str| -> Result<String, String> {
            states.get(n).cloned().ok_or_else(|| format!("regulator {n} not found under {}", dir.display()))
        };
        let dev = SY7636A_DEV;
        Ok(Rails {
            sdoe: get("SDOE")?, epd_vcom: get("EPD_VCOM")?, vcom: get("vcom")?, gdoe: get("GDOE")?,
            power_good: env.read(&format!("{dev}/power_good"))?,
            fault: env.read(&format!("{dev}/state"))?,
            vcom_mv: env.read(&format!("{dev}/vcom")).unwrap_or_else(|_| "(unreadable)".into()),
        })
    }
    fn print(&self, label: &str) {
        println!("rails ({label}): SDOE {} | EPD_VCOM {} | vcom {} | GDOE {} | sy7636a power_good {} | state \"{}\" | vcom {} mV",
            self.sdoe, self.epd_vcom, self.vcom, self.gdoe, self.power_good, self.fault, self.vcom_mv);
    }
    /// The pattern recorded with the panel at rest (xochitl idle or stopped).
    fn is_off_pattern(&self) -> bool {
        self.sdoe == "disabled" && self.epd_vcom == "disabled" && self.vcom == "disabled"
            && self.gdoe == "enabled" && self.power_good == "OFF" && self.fault == "no fault event"
    }
    /// The sy7636a thermal zone's 30 s poll: the kernel enables vcom for
    /// about a second to read the temperature (power_good ON), SDOE and
    /// EPD_VCOM stay off. Measured 16 September 2026; it goes on with
    /// xochitl stopped, so a rest check must wait it out, not refuse.
    fn is_thermal_poll_pattern(&self) -> bool {
        self.sdoe == "disabled" && self.epd_vcom == "disabled" && self.vcom == "enabled"
            && self.gdoe == "enabled" && self.power_good == "ON" && self.fault == "no fault event"
    }
    /// Read the rails at rest: a thermal poll is announced and re-read
    /// after two seconds, up to four times; anything else is returned as is.
    fn read_at_rest(env: &Env, label: &str) -> Result<Rails, String> {
        let mut rails = Rails::read(env)?;
        for _ in 0..4 {
            if !rails.is_thermal_poll_pattern() { break; }
            rails.print(label);
            println!("rails ({label}): the sy7636a thermal poll (vcom up for a second every 30 s); re-reading in 2 s");
            std::thread::sleep(Duration::from_secs(2));
            rails = Rails::read(env)?;
        }
        Ok(rails)
    }
    /// The pattern an unblanked panel must show before anything is driven.
    fn is_on_pattern(&self) -> bool {
        self.sdoe == "enabled" && self.epd_vcom == "enabled" && self.vcom == "enabled"
            && self.gdoe == "enabled" && self.power_good == "ON" && self.fault == "no fault event"
    }
}

fn fb0_holders(env: &Env, fb_dev: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let proc_dir = env.p("/proc");
    let entries = match fs::read_dir(&proc_dir) { Ok(e) => e, Err(_) => return out };
    let me = std::process::id().to_string();
    for entry in entries.flatten() {
        let pid = entry.file_name().to_string_lossy().to_string();
        if !pid.chars().all(|c| c.is_ascii_digit()) || pid == me { continue; }
        let fd_dir = entry.path().join("fd");
        let fds = match fs::read_dir(&fd_dir) { Ok(f) => f, Err(_) => continue };
        for fd in fds.flatten() {
            if let Ok(target) = fs::read_link(fd.path()) {
                if target == fb_dev || target == Path::new("/dev/fb0") {
                    let comm = fs::read_to_string(entry.path().join("comm")).map(|s| s.trim().to_string()).unwrap_or_default();
                    out.push(format!("pid {pid} ({comm})"));
                    break;
                }
            }
        }
    }
    out
}

fn find_wbf(env: &Env, given: &Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(p) = given {
        return if p.is_file() { Ok(p.clone()) } else { Err(format!("{}: not a file", p.display())) };
    }
    let dir = env.p("/var/lib/uboot");
    let mut found = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
        let path = entry.path();
        if path.extension().map(|e| e == "wbf").unwrap_or(false) && path.is_file() {
            found.push(path);
        }
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(format!("no .wbf under {}", dir.display())),
        n => Err(format!("{n} .wbf files under {}; name one with --wbf", dir.display())),
    }
}

fn find_hwmon(env: &Env) -> Result<(PathBuf, String), String> {
    let dir = env.p("/sys/class/hwmon");
    for entry in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
        let path = entry.path();
        if fs::read_to_string(path.join("name")).map(|n| n.trim() == "sy7636a_temperature").unwrap_or(false) {
            let temp = fs::read_to_string(path.join("temp0")).map(|s| s.trim().to_string()).unwrap_or_else(|_| "(unreadable)".into());
            return Ok((path, temp));
        }
    }
    Err(format!("no hwmon named sy7636a_temperature under {}", dir.display()))
}

struct Checked { fb_dev: PathBuf, wbf: PathBuf, hwmon_dir: PathBuf }

fn refuse(msg: &str) -> ! {
    println!("REFUSED: {msg}");
    let _ = io::stdout().flush();
    std::process::exit(EXIT_REFUSED);
}

fn run_checks(o: &Opts, env: &Env) -> Checked {
    println!("remarkable2-pattern: read-only checks (root {})", env.root.display());

    let model = fs::read(env.p("/proc/device-tree/model")).map(|b| {
        String::from_utf8_lossy(&b).trim_end_matches('\0').trim().to_string()
    }).unwrap_or_else(|e| refuse(&format!("model: {e}")));
    println!("model: {model}");
    if model != EXPECTED_MODEL { refuse(&format!("model is {model:?}, expected {EXPECTED_MODEL:?}")); }

    let fb_name = env.read("/sys/class/graphics/fb0/name").unwrap_or_else(|e| refuse(&e));
    let fb_virtual = env.read("/sys/class/graphics/fb0/virtual_size").unwrap_or_else(|e| refuse(&e));
    let fb_bpp = env.read("/sys/class/graphics/fb0/bits_per_pixel").unwrap_or_else(|e| refuse(&e));
    let fb_stride = env.read("/sys/class/graphics/fb0/stride").unwrap_or_else(|e| refuse(&e));
    println!("fb0: name {fb_name}, virtual {fb_virtual}, {fb_bpp} bpp, stride {fb_stride}");
    if fb_name != EXPECTED_FB_NAME || fb_virtual != EXPECTED_VIRTUAL || fb_bpp != EXPECTED_BPP || fb_stride != EXPECTED_STRIDE {
        refuse(&format!("fb0 is not the proved geometry ({EXPECTED_FB_NAME}, {EXPECTED_VIRTUAL}, {EXPECTED_BPP} bpp, stride {EXPECTED_STRIDE})"));
    }

    let fb_dev = o.fb.clone().unwrap_or_else(|| env.p("/dev/fb0"));
    if !fb_dev.exists() { refuse(&format!("{} does not exist", fb_dev.display())); }
    let holders = fb0_holders(env, &fb_dev);
    if holders.is_empty() {
        println!("fb0 holders: none");
    } else {
        refuse(&format!("fb0 is held by {} (stop xochitl first)", holders.join(", ")));
    }

    let wbf = find_wbf(env, &o.wbf).unwrap_or_else(|e| refuse(&e));
    let wbf_bytes = fs::read(&wbf).unwrap_or_else(|e| refuse(&format!("{}: {e}", wbf.display())));
    match swtcon::wbf::Wbf::parse(&wbf_bytes) {
        Ok(w) => println!("wbf: {} ({} bytes, fpl_lot {}, {} modes, {} temperature ranges)",
            wbf.display(), wbf_bytes.len(), w.fpl_lot(), w.mode_count() as u32 + 1, w.temp_count() as u32 + 1),
        Err(e) => refuse(&format!("{}: {e}", wbf.display())),
    }

    let (hwmon, temp_now) = find_hwmon(env).unwrap_or_else(|e| refuse(&e));
    println!("hwmon: {} temp0 reads {temp_now} now (0 means the sy7636a is asleep; the crate re-reads it with the rails up)", hwmon.display());

    let rails = Rails::read_at_rest(env, "before open").unwrap_or_else(|e| refuse(&e));
    rails.print("before open");
    if !rails.is_off_pattern() {
        refuse("rails are not the recorded rest pattern (SDOE, EPD_VCOM, vcom disabled; GDOE enabled; power_good OFF; no fault event)");
    }
    println!("checks passed");
    let _ = io::stdout().flush();
    Checked { fb_dev, wbf, hwmon_dir: hwmon.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| env.p("/sys/class/hwmon")) }
}

// ---------------------------------------------------------------------
// Patterns
// ---------------------------------------------------------------------

fn gray(g: u8) -> u16 { ((g & 0xf) as u16) << 1 }

fn fill(image: &mut [u16], x0: usize, y0: usize, x1: usize, y1: usize, g: u8) {
    let px = gray(g);
    for y in y0..y1.min(SCREEN_HEIGHT) {
        for x in x0..x1.min(SCREEN_WIDTH) {
            image[y * SCREEN_WIDTH + x] = px;
        }
    }
}

/// A black right-angle triangle with 200 px legs at the top-left corner
/// and a 40 px bar along the left half of the top edge: one corner and
/// one edge, so the photograph settles the orientation.
fn draw_marker(image: &mut [u16]) {
    for y in 0..200usize {
        fill(image, 0, y, 200 - y, y + 1, 0);
    }
    fill(image, 0, 0, SCREEN_WIDTH / 2, 40, 0);
}

const BOX: usize = 400;
const DU_X: usize = (SCREEN_WIDTH - BOX) / 2;
const DU_Y: usize = (SCREEN_HEIGHT - BOX) / 2;
const GLF_X: usize = (SCREEN_WIDTH - BOX) / 2;
const GLF_Y: usize = 1300;

fn rect(x0: usize, y0: usize, x1: usize, y1: usize) -> Rect {
    Rect { x1: x0 as u16, y1: y0 as u16, x2: (x1 - 1) as u16, y2: (y1 - 1) as u16 }
}

fn build_stage(stage: Stage, image: &mut [u16]) -> (Rect, Mode) {
    match stage {
        Stage::White | Stage::Clear => {
            fill(image, 0, 0, SCREEN_WIDTH, SCREEN_HEIGHT, 15);
            (Rect::full(), Mode::Gc16)
        }
        Stage::Ramp => {
            fill(image, 0, 0, SCREEN_WIDTH, SCREEN_HEIGHT, 0);
            let (bx, by) = (24usize, 24usize);
            let inner_h = SCREEN_HEIGHT - 2 * by;
            for band in 0..16usize {
                let y0 = by + band * inner_h / 16;
                let y1 = by + (band + 1) * inner_h / 16;
                fill(image, bx, y0, SCREEN_WIDTH - bx, y1, 15 - band as u8);
            }
            draw_marker(image);
            (Rect::full(), Mode::Gc16)
        }
        Stage::Marker => {
            fill(image, 0, 0, SCREEN_WIDTH, SCREEN_HEIGHT, 15);
            draw_marker(image);
            (Rect::full(), Mode::Gc16)
        }
        Stage::Du => {
            fill(image, 0, 0, SCREEN_WIDTH, SCREEN_HEIGHT, 15);
            fill(image, DU_X, DU_Y, DU_X + BOX, DU_Y + BOX, 0);
            (rect(DU_X, DU_Y, DU_X + BOX, DU_Y + BOX), Mode::Du)
        }
        Stage::Gl16 => {
            fill(image, 0, 0, SCREEN_WIDTH, SCREEN_HEIGHT, 15);
            fill(image, GLF_X, GLF_Y, GLF_X + BOX, GLF_Y + BOX, 8);
            (rect(GLF_X, GLF_Y, GLF_X + BOX, GLF_Y + BOX), Mode::Gc16Fast)
        }
    }
}

// ---------------------------------------------------------------------
// The run
// ---------------------------------------------------------------------

fn runtime_options(o: &Opts) -> RuntimeOptions {
    RuntimeOptions {
        row_base: o.row_base,
        allowed_misses: o.allow_misses,
        prefetch: o.prefetch,
        generator_threads: o.threads,
        rt: if o.rt { Some(RtPriorities { vsync: RT_VSYNC, generator: RT_GENERATOR }) } else { None },
        ..RuntimeOptions::default()
    }
}

fn describe_rt(o: &Opts) -> String {
    if o.rt { format!("SCHED_FIFO {RT_VSYNC} vsync, {RT_GENERATOR} generator ({} thread(s)), main thread normal", o.threads) }
    else { format!("no SCHED_FIFO ({} generator thread(s))", o.threads) }
}

fn wait_for_enter(prompt: &str) -> bool {
    println!("{prompt}");
    let _ = io::stdout().flush();
    let stdin = io::stdin();
    let mut line = String::new();
    loop {
        if stop_requested() { return false; }
        match stdin.lock().read_line(&mut line) {
            Ok(0) => return false,
            Ok(_) => return !stop_requested(),
            Err(_) => return false,
        }
    }
}

/// The stage's timing line. `misses` are the neutral frames the panel
/// got inside the waveform (from the pan-to-pan periods, plus a stalled
/// generator's, plus one lost phase per stale data pan), against the
/// budget; the interval is pan return to next pan issue, the period pan
/// return to next pan return (one tick when the frames were back to
/// back). The shortest data pan must be at least 1000 us on the device
/// (a real pan blocks until the frame boundary); a shorter one returned
/// on a stale frame-done status and its slot was never scanned, which
/// `stale data pans` counts.
fn print_stats(s: &PanStats, elapsed: Duration, budget: u32) {
    println!("timing: {} ms wall, {} pans ({} data), first data pan at {} ms, interval min {} us mean {} us max {} us, period min {} us mean {} us max {} us, {} periods at or over 1.5 ticks, {} at or over 2.5 ticks, longest pan {} us, shortest data pan {} us, stale data pans {}, neutral frames {}, misses {} of {} allowed",
        elapsed.as_millis(), s.pans, s.data_pans, s.first_data_pan_us / 1000,
        s.min_interval_us, s.mean_interval_us, s.max_interval_us,
        s.min_period_us, s.mean_period_us, s.max_period_us,
        s.over_1_5_ticks, s.over_2_5_ticks, s.max_duration_us, s.min_data_duration_us, s.stale_pans,
        s.neutral_frames, s.misses, budget);
    println!("generator: {} passes, {} us per phase, pass max {} us mean {} us, fewest slots left for vsync after a pass {}",
        s.passes, s.us_per_phase, s.max_pass_us, s.mean_pass_us, s.min_avail_after);
}

fn print_passes(swtcon_passes: &[swtcon::PassRecord]) {
    let line: Vec<String> = swtcon_passes.iter()
        .map(|p| format!("{}ph {}us at {}ms ({}>{})", p.phases, p.us, p.at_us / 1000, p.avail_before, p.avail_after))
        .collect();
    println!("passes: {}", line.join(", "));
}

/// A synthetic phase table: every command present, from a small LCG, so
/// the bench does not need the panel's wbf.
fn synthetic_table(phases: u32) -> Arc<swtcon::waveform::PhaseTable> {
    let phase_bytes = ((phases + 7) >> 3) as usize;
    let mut x: u32 = 0x1234_5678;
    let data = (0..phase_bytes * 256).map(|_| {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (x >> 16) as u16
    }).collect();
    Arc::new(swtcon::waveform::PhaseTable { phase_count: phases, data })
}

/// --bench-encode: the real runtime against an in-memory ring paced at
/// the panel tick, on this CPU. Exit 0 when every rep completed with no
/// miss, 4 otherwise.
fn bench_encode(o: &Opts) -> i32 {
    use swtcon::mock::MemoryRing;
    use swtcon::runtime::Runtime;
    println!("bench-encode: {} phases, {} reps, prefetch {}, miss budget {}, {}; no device node is opened",
        o.bench_phases, o.bench_reps, o.prefetch, o.allow_misses, describe_rt(o));
    let table = synthetic_table(o.bench_phases);
    let image = vec![gray(15); SCREEN_WIDTH * SCREEN_HEIGHT];
    let mut img = image;
    // A checkerboard so the source and target differ everywhere.
    for y in 0..SCREEN_HEIGHT {
        for x in 0..SCREEN_WIDTH {
            if (x / 10) % 2 == (y / 10) % 2 { img[y * SCREEN_WIDTH + x] = gray(0); }
        }
    }
    let ring = MemoryRing::new(Duration::from_micros(PANEL_TICK_US as u64),
        Duration::from_millis(BENCH_BLANK_MS), Duration::from_millis(BENCH_BLANK_MS));
    // The driver's frame-done status: a pan issued after a boundary that
    // no pan waited for returns at once and does not scan (the unblank
    // leaves it set), as on the device.
    ring.model_status_bit(true);
    let fb: Arc<dyn swtcon::fb::FbStorage> = ring.clone();
    let rt = Runtime::with_options(fb, runtime_options(o));
    let mut code = 0;
    for rep in 0..o.bench_reps {
        let t_build = Instant::now();
        let (rect, buffer, width) = swtcon::swtcon::build_msg_buffer(&img, Rect::full());
        let build_ms = t_build.elapsed().as_millis();
        rt.state.clear_pan_log();
        let t0 = Instant::now();
        rt.submit(UpdateMsg { rect, buffer, width, waveform: table.clone(), phase_limit: None });
        let ok = rt.flush(Duration::from_secs(120));
        let elapsed = t0.elapsed();
        let s = rt.state.pan_stats();
        println!("bench rep {rep}: build_msg_buffer {build_ms} ms; {}", if ok { "completed" } else { "ABORTED" });
        print_stats(&s, elapsed, o.allow_misses);
        print_passes(&rt.state.pass_records());
        println!("bench rep {rep}: the ring scanned {} data slots and saw {} stale pan(s) (the structural pan after the unblank is one by design)",
            ring.data_pans(), ring.stale_pans());
        if let Some(r) = &s.reason { println!("bench rep {rep}: {r}"); }
        if !ok || s.misses > 0 { code = EXIT_DEADLINE; }
        if !ok { break; }
        // Invert the picture so the next rep drives every cell again.
        for p in img.iter_mut() { *p = if *p == gray(0) { gray(15) } else { gray(0) }; }
    }
    drop(rt);
    println!("bench-encode: {}", if code == 0 { "every rep completed with no miss" } else { "a rep missed or aborted (exit 4)" });
    code
}

fn main() {
    let o = parse_args();
    if o.bench {
        std::process::exit(bench_encode(&o));
    }
    let env = Env { root: o.root.clone() };
    let checked = run_checks(&o, &env);
    if o.check_only {
        std::process::exit(0);
    }
    if !o.armed {
        println!("not armed: --i-am-at-the-panel is required to drive the panel; nothing was driven");
        std::process::exit(EXIT_REFUSED);
    }

    println!("plan: stages {}; row base {}; miss budget {}; prefetch {}; {}; fb {}; wbf {}",
        o.stages.iter().map(|s| s.name()).collect::<Vec<_>>().join(", "),
        o.row_base, o.allow_misses, o.prefetch, describe_rt(&o), checked.fb_dev.display(), checked.wbf.display());
    install_signal_handlers();

    let env_for_hook = Env { root: o.root.clone() };
    let hook: swtcon::PostUnblankHook = Box::new(move || {
        let rails = Rails::read(&env_for_hook)?;
        rails.print("unblanked on the neutral slot");
        if rails.is_on_pattern() { Ok(()) } else {
            Err("rails did not come up as expected (SDOE, EPD_VCOM, vcom, GDOE enabled; power_good ON; no fault event)".into())
        }
    });
    let opts = OpenOptions {
        hwmon_dir: checked.hwmon_dir.clone(),
        temp_offset_c: -2,
        runtime: runtime_options(&o),
        post_unblank: Some(hook),
        raw_temp_window: Some((RAW_TEMP_MIN_C, RAW_TEMP_MAX_C)),
    };

    println!("opening {} (init clear follows: the panel flashes)", checked.fb_dev.display());
    let _ = io::stdout().flush();
    let t_open = Instant::now();
    let mut swtcon = match Swtcon::open_with(&checked.fb_dev, &checked.wbf, opts) {
        Ok(s) => s,
        Err(e) => {
            println!("open failed: {e}");
            let code = match e {
                swtcon::Error::Rails(_) | swtcon::Error::Temperature(_) | swtcon::Error::InitTable(_)
                    | swtcon::Error::Fb(swtcon::fb::FbError::Geometry(_)) => EXIT_REFUSED,
                _ => EXIT_RUNTIME,
            };
            after_run(&env);
            std::process::exit(code);
        }
    };
    println!("open ok in {} ms: raw temperature {} C read with the rails up (window {} to {} C), {} C after the 2 C offset, temp_idx {}, init phases {}",
        t_open.elapsed().as_millis(), swtcon.raw_temperature_c(), RAW_TEMP_MIN_C, RAW_TEMP_MAX_C, swtcon.temperature_c(), swtcon.temp_index(),
        swtcon.waveforms().init.get(swtcon.temp_index()).map(|i| i.pan_codes.len()).unwrap_or(0));
    for m in [Mode::Du, Mode::Gc16, Mode::Gc16Fast, Mode::Glf] {
        println!("phases {:?}: {}", m, swtcon.phase_count(m).map(|n| n.to_string()).unwrap_or_else(|| "?".into()));
    }

    let mut image = vec![gray(15); SCREEN_WIDTH * SCREEN_HEIGHT];
    let mut code = 0;
    let mut first = true;
    for stage in &o.stages {
        if stop_requested() { code = EXIT_SIGNAL; break; }
        if o.pause && !first && !wait_for_enter("press Enter for the next stage (Ctrl-C stops and blanks)") {
            code = EXIT_SIGNAL; break;
        }
        first = false;
        let (r, mode) = build_stage(*stage, &mut image);
        println!("stage {}: {:?} rect x {}..{} y {}..{}; expect {}", stage.name(), mode, r.x1, r.x2, r.y1, r.y2, stage.expect());
        let _ = io::stdout().flush();
        swtcon.clear_pan_log();
        let t0 = Instant::now();
        if let Err(e) = swtcon.update(&image, r, mode) {
            println!("update failed: {e}");
            code = EXIT_RUNTIME; break;
        }
        let deadline = t0 + Duration::from_secs(o.flush_timeout);
        let outcome = loop {
            match swtcon.flush(Duration::from_millis(50)) {
                Ok(()) => break Ok(()),
                Err(swtcon::Error::FlushTimeout) => {
                    if stop_requested() { break Err(swtcon::Error::FlushTimeout); }
                    if Instant::now() >= deadline { break Err(swtcon::Error::FlushTimeout); }
                }
                Err(e) => break Err(e),
            }
        };
        let elapsed = t0.elapsed();
        let stats = swtcon.pan_stats();
        match outcome {
            Ok(()) => {
                print_stats(&stats, elapsed, o.allow_misses);
                print_passes(&swtcon.pass_records());
                if stats.misses > 0 {
                    println!("stage {} done WITH {} neutral frame(s) inside the waveform (allowed {}): the picture may be weaker where they fell", stage.name(), stats.misses, o.allow_misses);
                } else {
                    println!("stage {} done", stage.name());
                }
            }
            Err(swtcon::Error::DeadlineMissed(reason)) => {
                print_stats(&stats, elapsed, o.allow_misses);
                print_passes(&swtcon.pass_records());
                println!("stage {} ABORTED, panel blanked by the detector: {reason}", stage.name());
                code = EXIT_DEADLINE; break;
            }
            Err(e) => {
                print_stats(&stats, elapsed, o.allow_misses);
                print_passes(&swtcon.pass_records());
                println!("stage {} failed: {e}", stage.name());
                code = if stop_requested() { EXIT_SIGNAL } else { EXIT_RUNTIME }; break;
            }
        }
        let _ = io::stdout().flush();
        if o.hold > 0 {
            let until = Instant::now() + Duration::from_secs(o.hold);
            while Instant::now() < until && !stop_requested() {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    if stop_requested() && code == 0 { code = EXIT_SIGNAL; }

    println!("shutting down: threads joined, panel parked on slot 16 and blanked");
    let _ = io::stdout().flush();
    swtcon.shutdown();
    drop(swtcon);
    if !after_run(&env) && code == 0 { code = EXIT_RUNTIME; }
    let _ = io::stdout().flush();
    std::process::exit(code);
}

/// Print the rails after the run; true when they read as the rest pattern.
fn after_run(env: &Env) -> bool {
    std::thread::sleep(Duration::from_millis(100));
    match Rails::read_at_rest(env, "after") {
        Ok(r) => {
            r.print("after");
            if r.is_off_pattern() { true } else {
                println!("WARNING: rails are not back at the rest pattern; run remarkable2-fb-neutral");
                false
            }
        }
        Err(e) => { println!("WARNING: could not read the rails after the run: {e}"); false }
    }
}

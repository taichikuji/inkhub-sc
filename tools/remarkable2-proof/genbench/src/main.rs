#![cfg_attr(all(target_arch = "arm", target_feature = "neon"),
            feature(stdarch_arm_neon_intrinsics))]
//! genbench: CPU-only timing of the InkHub-patched swtcon 0.1.0 generator
//! on the reMarkable 2's Cortex-A7, plus two prototype encoders that
//! produce eight phases per pass the way libqsgepaper does.
//!
//! Everything is encoded into ordinary (cacheable) memory laid out like the
//! 17-slot fb0 ring. This program opens no device node: no /dev/fb0, no
//! panel, no xochitl interaction. It reads the .wbf given on the command
//! line (read only) and writes nothing.
//!
//!   genbench <wbf> [temp_idx] [reps]

use core::ptr::NonNull;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use swtcon::constants::{PAN_BUFFER_SIZE, PAN_BUFFERS_COUNT, PAN_LINE_SIZE, SCREEN_HEIGHT, SCREEN_WIDTH};
use swtcon::fb::{allocate_zero_pan_buffer, FbError, FbStorage};
use swtcon::runtime::{PanelRect, Runtime, RuntimeOptions, UpdateMsg};
use swtcon::strip_encoder::{build_phase_cmd_lut, encode_strip};
use swtcon::waveform::{standard_xochitl_modes, PhaseTable, WaveformPack};
use swtcon::wbf::Wbf;

const SLOT_BYTES: usize = PAN_BUFFER_SIZE * PAN_LINE_SIZE;
const SLOTS: usize = PAN_BUFFERS_COUNT + 1;
const STRIPS: usize = SCREEN_HEIGHT / 8;

// ---------------------------------------------------------------------
// A framebuffer stand-in: 17 slots of ordinary memory, instant pans.
// ---------------------------------------------------------------------

struct MemFb {
    base: *mut u8,
    pans: AtomicU32,
    _keep: Vec<u8>,
}
unsafe impl Send for MemFb {}
unsafe impl Sync for MemFb {}

impl MemFb {
    fn new() -> Arc<Self> {
        let mut v = vec![0u8; SLOTS * SLOT_BYTES];
        let zero = allocate_zero_pan_buffer();
        for s in 0..SLOTS {
            v[s * SLOT_BYTES..(s + 1) * SLOT_BYTES].copy_from_slice(&zero);
        }
        let base = v.as_mut_ptr();
        Arc::new(Self { base, pans: AtomicU32::new(0), _keep: v })
    }
}

impl FbStorage for MemFb {
    fn slot_size(&self) -> usize { SLOT_BYTES }
    fn slot_count(&self) -> u32 { SLOTS as u32 }
    unsafe fn slot_ptr(&self, idx: u32) -> NonNull<u8> {
        assert!((idx as usize) < SLOTS);
        unsafe { NonNull::new_unchecked(self.base.add(idx as usize * SLOT_BYTES)) }
    }
    fn pan(&self, _idx: u32) -> Result<(), FbError> {
        self.pans.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn blank(&self) -> Result<(), FbError> { Ok(()) }
    fn unblank(&self, _idx: u32) -> Result<(), FbError> { Ok(()) }
}

// ---------------------------------------------------------------------
// The crate's own user-rect to panel-rect conversion (swtcon.rs
// build_msg_buffer, copied so its cost can be timed on its own).
// ---------------------------------------------------------------------

fn build_msg_buffer(image: &[u16]) -> (PanelRect, Vec<u8>, u16) {
    const MAX_COL: i32 = SCREEN_WIDTH as i32 - 1;
    const MAX_ROW: i32 = SCREEN_HEIGHT as i32 - 1;
    let col_min = 0u16;
    let col_max = MAX_COL as u16;
    let row_min = 0u16;
    let row_max = MAX_ROW as u16 | 7;
    let width = row_max - row_min + 1;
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

fn checkerboard() -> Vec<u16> {
    let mut img = vec![0x001eu16; SCREEN_WIDTH * SCREEN_HEIGHT];
    for y in 0..SCREEN_HEIGHT {
        for x in 0..SCREEN_WIDTH {
            if (x / 10) % 2 == (y / 10) % 2 { img[y * SCREEN_WIDTH + x] = 0; }
        }
    }
    img
}

fn ms(d: Duration) -> f64 { d.as_secs_f64() * 1000.0 }

fn cpu_freq() -> String {
    std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")
        .map(|s| s.trim().to_string()).unwrap_or_else(|_| "?".into())
}

// ---------------------------------------------------------------------
// Prototype: eight phases per pass, one LUT word per pixel per pass.
// The PhaseTable already packs eight phases per u16 (lane b at bits
// 2b..2b+1), so a pass over one phase byte needs one u16 load per pixel
// and writes eight slots. The transpose is exactly libqsgepaper's.
// ---------------------------------------------------------------------

/// (src << 4) | tgt per pixel, column-major like the crate's change tracking.
fn build_transitions(src_gray: u8, tgt: &[u8]) -> Vec<u8> {
    let mut t = vec![0u8; SCREEN_WIDTH * SCREEN_HEIGHT];
    for i in 0..t.len() {
        t[i] = ((src_gray & 0xf) << 4) | (tgt[i] & 0xf);
    }
    t
}

#[derive(Clone, Copy)]
struct SlotPtrs([*mut u8; 8]);
unsafe impl Send for SlotPtrs {}

#[inline(always)]
fn transpose_scalar(t: &[u8], table: &[u16; 256]) -> [u16; 8] {
    let mut out = [0u16; 8];
    for r in 0..8 {
        let w = table[t[r] as usize];
        let sh = (7 - r) * 2;
        for b in 0..8 {
            out[b] |= ((w >> (2 * b)) & 3) << sh;
        }
    }
    out
}

#[cfg(all(target_arch = "arm", target_feature = "neon"))]
#[inline(always)]
fn transpose_neon(t: &[u8], table: &[u16; 256]) -> [u16; 8] {
    use core::arch::arm::*;
    // SAFETY: fixed-size loads from a 256-entry table indexed by a u8.
    unsafe {
        let sh: [i16; 8] = [0, -2, -4, -6, -8, -10, -12, -14];
        let extract = vld1q_s16(sh.as_ptr());
        let three = vdupq_n_u16(3);
        let tp = table.as_ptr();
        macro_rules! row {
            ($r:expr) => {{
                let rep = vld1q_dup_u16(tp.add(t[$r] as usize));
                vandq_u16(vshlq_u16(rep, extract), three)
            }};
        }
        let mut acc = vshlq_n_u16::<14>(row!(0));
        acc = vaddq_u16(acc, vshlq_n_u16::<12>(row!(1)));
        acc = vaddq_u16(acc, vshlq_n_u16::<10>(row!(2)));
        acc = vaddq_u16(acc, vshlq_n_u16::<8>(row!(3)));
        acc = vaddq_u16(acc, vshlq_n_u16::<6>(row!(4)));
        acc = vaddq_u16(acc, vshlq_n_u16::<4>(row!(5)));
        acc = vaddq_u16(acc, vshlq_n_u16::<2>(row!(6)));
        acc = vaddq_u16(acc, row!(7));
        let mut out = [0u16; 8];
        vst1q_u16(out.as_mut_ptr(), acc);
        out
    }
}

/// Encode `nphases` (<= 8) phases of one phase byte for columns
/// `col_lo..col_hi` into the eight slot pointers.
fn encode8(slots: SlotPtrs, trans: &[u8], table: &[u16; 256], nphases: usize,
           col_lo: usize, col_hi: usize, neon: bool) {
    for col in col_lo..col_hi {
        let tcol = &trans[col * SCREEN_HEIGHT..(col + 1) * SCREEN_HEIGHT];
        let line_off = (4 + col) * PAN_LINE_SIZE + 26 * 4;
        for strip in 0..STRIPS {
            let t = &tcol[strip * 8..strip * 8 + 8];
            let out = if neon {
                #[cfg(all(target_arch = "arm", target_feature = "neon"))]
                { transpose_neon(t, table) }
                #[cfg(not(all(target_arch = "arm", target_feature = "neon")))]
                { transpose_scalar(t, table) }
            } else {
                transpose_scalar(t, table)
            };
            let cell = line_off + strip * 4;
            for k in 0..nphases {
                // SAFETY: cell is inside the slot (rows 4..1408, cells 26..260).
                unsafe { (slots.0[k].add(cell) as *mut u16).write(out[k]); }
            }
        }
    }
}

fn encode8_threads(slots: SlotPtrs, trans: &[u8], table: &[u16; 256], nphases: usize,
                   neon: bool, threads: usize) {
    if threads <= 1 {
        encode8(slots, trans, table, nphases, 0, SCREEN_WIDTH, neon);
        return;
    }
    let per = SCREEN_WIDTH / threads;
    std::thread::scope(|s| {
        for i in 0..threads {
            let lo = i * per;
            let hi = if i == threads - 1 { SCREEN_WIDTH } else { lo + per };
            let table = *table;
            s.spawn(move || encode8(slots, trans, &table, nphases, lo, hi, neon));
        }
    });
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: genbench <wbf> [temp_idx] [reps]");
        std::process::exit(2);
    }
    let temp_idx: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(8);
    let reps: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(3);
    let neon_build = cfg!(all(target_arch = "arm", target_feature = "neon"));
    println!("genbench: build {}, cpu0 at {} kHz at start", if neon_build { "NEON (nightly)" } else { "scalar (stable)" }, cpu_freq());

    let wbf_bytes = std::fs::read(&args[1]).expect("read wbf");
    let wbf = Wbf::parse(&wbf_bytes).expect("parse wbf");
    let pack = WaveformPack::from_wbf(&wbf, &standard_xochitl_modes()).expect("pack");
    let table: Arc<PhaseTable> = pack.modes[1].partial[temp_idx].clone(); // Gc16 partial
    let phases = table.phase_count as usize;
    println!("wbf {}: temp_idx {} range {:?}, Gc16 partial phases {}", args[1], temp_idx, pack.temp_ranges[temp_idx], phases);

    // 1. build_msg_buffer (the crate's update() path) on a full-panel image.
    let image = checkerboard();
    let t0 = Instant::now();
    let (rect, buffer, width) = build_msg_buffer(&image);
    println!("build_msg_buffer (full panel): {:.1} ms", ms(t0.elapsed()));

    // 2. The crate's generator, as patched, into memory slots.
    let fb = MemFb::new();
    let fbd: Arc<dyn FbStorage> = fb.clone();
    let rt = Runtime::with_options(fbd, RuntimeOptions { row_base: 4, allowed_misses: u32::MAX, prefetch: 8, ..Default::default() });
    for rep in 0..reps {
        let msg = UpdateMsg { rect, buffer: buffer.clone(), width, waveform: table.clone(), phase_limit: None };
        let pans_before = fb.pans.load(Ordering::SeqCst);
        let t0 = Instant::now();
        rt.submit(msg);
        let ok = rt.flush(Duration::from_secs(120));
        let dt = t0.elapsed();
        let pans = fb.pans.load(Ordering::SeqCst) - pans_before;
        println!("crate generator rep {}: {} phases in {:.1} ms = {:.2} ms per full-panel phase ({} pans, ok {}, cpu0 {} kHz)",
            rep, phases, ms(dt), ms(dt) / phases as f64, pans, ok, cpu_freq());
    }
    drop(rt);

    // 3. The strip encoder alone (no slot writes): pure compute per phase.
    {
        let table256: &[u16; 256] = table.phase_byte_slice(0).try_into().unwrap();
        let lut = build_phase_cmd_lut(table256, 3);
        let src8 = [15u8; 8];
        let mut sink = vec![0u16; SCREEN_WIDTH * STRIPS];
        let t0 = Instant::now();
        for col in 0..SCREEN_WIDTH {
            let row_pixels = &buffer[col * width as usize..(col + 1) * width as usize];
            for s in 0..STRIPS {
                let tgt8: &[u8; 8] = (&row_pixels[s * 8..s * 8 + 8]).try_into().unwrap();
                sink[col * STRIPS + s] = encode_strip(&src8, tgt8, &lut);
            }
        }
        let dt = t0.elapsed();
        let acc: u32 = sink.iter().map(|v| *v as u32).sum();
        println!("encode_strip only (one phase, sequential sink, no fb): {:.2} ms per full-panel phase (checksum {})", ms(dt), acc);
    }

    // 4. Prototype eight-phase encoders.
    let t0 = Instant::now();
    let trans = build_transitions(15, &buffer);
    println!("build_transitions (once per update): {:.1} ms", ms(t0.elapsed()));
    let mut slot_mem: Vec<Vec<u8>> = (0..8).map(|_| allocate_zero_pan_buffer()).collect();
    let ptrs = SlotPtrs([
        slot_mem[0].as_mut_ptr(), slot_mem[1].as_mut_ptr(), slot_mem[2].as_mut_ptr(), slot_mem[3].as_mut_ptr(),
        slot_mem[4].as_mut_ptr(), slot_mem[5].as_mut_ptr(), slot_mem[6].as_mut_ptr(), slot_mem[7].as_mut_ptr(),
    ]);
    let table256: &[u16; 256] = table.phase_byte_slice(0).try_into().unwrap();

    // Correctness: the prototype must equal encode_strip for every strip and phase.
    encode8(ptrs, &trans, table256, 8, 0, SCREEN_WIDTH, false);
    let mut mismatches = 0usize;
    for k in 0..8 {
        let lut = build_phase_cmd_lut(table256, k as u32);
        let src8 = [15u8; 8];
        for col in 0..SCREEN_WIDTH {
            let row_pixels = &buffer[col * width as usize..(col + 1) * width as usize];
            for s in 0..STRIPS {
                let tgt8: &[u8; 8] = (&row_pixels[s * 8..s * 8 + 8]).try_into().unwrap();
                let want = encode_strip(&src8, tgt8, &lut);
                let off = (4 + col) * PAN_LINE_SIZE + (26 + s) * 4;
                let got = u16::from_le_bytes([slot_mem[k][off], slot_mem[k][off + 1]]);
                if got != want { mismatches += 1; }
            }
        }
    }
    println!("prototype scalar vs encode_strip over 8 phases: {} mismatches", mismatches);
    if neon_build {
        encode8(ptrs, &trans, table256, 8, 0, SCREEN_WIDTH, true);
        let mut mm = 0usize;
        for k in 0..8 {
            let lut = build_phase_cmd_lut(table256, k as u32);
            let src8 = [15u8; 8];
            for col in 0..SCREEN_WIDTH {
                let row_pixels = &buffer[col * width as usize..(col + 1) * width as usize];
                for s in 0..STRIPS {
                    let tgt8: &[u8; 8] = (&row_pixels[s * 8..s * 8 + 8]).try_into().unwrap();
                    let want = encode_strip(&src8, tgt8, &lut);
                    let off = (4 + col) * PAN_LINE_SIZE + (26 + s) * 4;
                    let got = u16::from_le_bytes([slot_mem[k][off], slot_mem[k][off + 1]]);
                    if got != want { mm += 1; }
                }
            }
        }
        println!("prototype NEON vs encode_strip over 8 phases: {} mismatches", mm);
    }

    for &(name, neon) in &[("scalar", false), ("neon", true)] {
        if neon && !neon_build { continue; }
        for &threads in &[1usize, 2] {
            let mut best = f64::MAX;
            for _ in 0..reps.max(3) {
                let t0 = Instant::now();
                encode8_threads(ptrs, &trans, table256, 8, neon, threads);
                best = best.min(ms(t0.elapsed()));
            }
            println!("prototype {} eight phases per pass, {} thread(s): {:.1} ms per pass = {:.2} ms per full-panel phase (best of {}, cpu0 {} kHz)",
                name, threads, best, best / 8.0, reps.max(3), cpu_freq());
        }
    }
    println!("done");
}

//! An in-memory stand-in for the framebuffer ring (InkHub proof patch).
//!
//! [`MemoryRing`] implements [`FbStorage`] over ordinary memory laid out
//! as the 17-slot fb0 ring, with pans, unblanks and blanks that take a
//! configurable time. The crate's runtime tests pace the vsync thread
//! with it, and `remarkable2-pattern --bench-encode` runs the real
//! generator against it on the tablet's own CPU with the panel tick as
//! the pan time: a dry run of the pacing that opens no device node,
//! drives nothing and can run while the stock UI is up.
//!
//! Third revision: the ring can model the driver's frame-done status
//! (`model_status_bit`). The LCDIF sets CUR_FRAME_DONE at every frame
//! boundary; FBIOPAN_DISPLAY enables the interrupt and waits for it, and
//! only the interrupt handler clears the status. With the model on the
//! ring keeps a boundary clock from the unblank (boundaries every
//! `pan_time`), remembers which boundary the last pan acknowledged, and
//! treats the status as pending after the unblank (its power-good wait
//! spans several boundaries) and whenever a boundary passed with no pan
//! waiting. A pan issued on a pending status returns at once and does not
//! scan its slot: with prevent-frying-pan the next-buffer register is
//! back on slot 16 before the boundary, so that is what the LCDIF shows.
//! A pan issued with the status clear blocks until the next boundary and
//! scans its slot from there. With the model off (the default, and the
//! millisecond rings the ring tests use) every pan blocks `pan_time` and
//! scans, as the second revision's ring did.

extern crate alloc;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::ptr::NonNull;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use crate::constants::{PAN_BUFFER_SIZE, PAN_BUFFERS_COUNT, PAN_LINE_SIZE};
use crate::fb::{allocate_zero_pan_buffer, FbError, FbStorage};

const SLOT_BYTES: usize = PAN_BUFFER_SIZE * PAN_LINE_SIZE;
const SLOTS: usize = PAN_BUFFERS_COUNT + 1;
const IDLE: u32 = PAN_BUFFERS_COUNT as u32;

struct Ring {
    ptr: *mut u8,
    len: usize,
}
unsafe impl Send for Ring {}
unsafe impl Sync for Ring {}
impl Drop for Ring {
    fn drop(&mut self) {
        // SAFETY: ptr came from a Vec of len bytes that was forgotten.
        unsafe { let _ = Vec::from_raw_parts(self.ptr, self.len, self.len); }
    }
}

/// Seventeen slots of ordinary memory, every one the zero pan buffer at
/// construction, with paced ioctl stand-ins and counters.
pub struct MemoryRing {
    ring: Ring,
    pan_time: Duration,
    unblank_time: Duration,
    blank_time: Duration,
    generator_slot_delay: Mutex<Duration>,
    pans: AtomicU32,
    data_pans: AtomicU32,
    blanks: AtomicU32,
    unblanks: AtomicU32,
    last_pan_idx: AtomicI32,
    blanked: AtomicBool,
    scanning: AtomicI32,
    guard: AtomicBool,
    violations: AtomicU32,
    fail_pan_at: AtomicU32,
    /// Unblanks still to be refused (InkHub proof patch).
    fail_unblanks: AtomicU32,
    record: AtomicBool,
    snapshots: Mutex<Vec<(u32, Vec<u8>)>>,
    // The frame-done status model.
    model_status: AtomicBool,
    /// The boundary clock: boundaries fall every `pan_time` from here.
    epoch: Mutex<Option<Instant>>,
    /// Boundaries since the epoch that a pan (or the unblank) acknowledged.
    acked: AtomicU64,
    /// The status is set although no boundary count says so (after the
    /// unblank, whose wait spans boundaries the clock does not count).
    pending: AtomicBool,
    /// Pans that returned on a pending status and never scanned.
    stale_pans: AtomicU32,
    /// Make the n-th pan (from 1) find the status set, whatever the clock
    /// says: the vsync thread descheduled across a boundary.
    force_stale_at: AtomicU32,
}

impl MemoryRing {
    /// `pan_time` is how long a pan blocks (the panel tick on the device),
    /// `unblank_time` and `blank_time` how long FBIOBLANK takes (about
    /// 65 ms each on the tablet, the sy7636a power-good wait).
    pub fn new(pan_time: Duration, unblank_time: Duration, blank_time: Duration) -> Arc<Self> {
        let mut v = vec![0u8; SLOTS * SLOT_BYTES];
        let zero = allocate_zero_pan_buffer();
        for s in 0..SLOTS {
            v[s * SLOT_BYTES..(s + 1) * SLOT_BYTES].copy_from_slice(&zero);
        }
        let ptr = v.as_mut_ptr();
        let len = v.len();
        core::mem::forget(v);
        Arc::new(Self {
            ring: Ring { ptr, len },
            pan_time, unblank_time, blank_time,
            generator_slot_delay: Mutex::new(Duration::ZERO),
            pans: AtomicU32::new(0),
            data_pans: AtomicU32::new(0),
            blanks: AtomicU32::new(0),
            unblanks: AtomicU32::new(0),
            last_pan_idx: AtomicI32::new(-1),
            blanked: AtomicBool::new(true),
            scanning: AtomicI32::new(-1),
            guard: AtomicBool::new(false),
            violations: AtomicU32::new(0),
            fail_pan_at: AtomicU32::new(u32::MAX),
            fail_unblanks: AtomicU32::new(0),
            record: AtomicBool::new(false),
            snapshots: Mutex::new(Vec::new()),
            model_status: AtomicBool::new(false),
            epoch: Mutex::new(None),
            acked: AtomicU64::new(0),
            pending: AtomicBool::new(false),
            stale_pans: AtomicU32::new(0),
            force_stale_at: AtomicU32::new(u32::MAX),
        })
    }

    /// Charge the generator thread this much on every slot it reserves
    /// (a stand-in for encode time that does not depend on the host).
    pub fn set_generator_slot_delay(&self, d: Duration) {
        *self.generator_slot_delay.lock().unwrap() = d;
    }

    /// Count (and, in debug builds, panic on) a generator reservation of
    /// the slot that is scanning.
    pub fn guard_scanning_slot(&self, on: bool) { self.guard.store(on, Ordering::SeqCst); }

    pub fn ring_violations(&self) -> u32 { self.violations.load(Ordering::SeqCst) }

    /// Make the n-th pan (counting from 1) fail.
    pub fn fail_pan_at(&self, n: u32) { self.fail_pan_at.store(n, Ordering::SeqCst); }

    /// Refuse the next `n` unblanks, as the driver's FBIOBLANK(0) does
    /// transiently under load (InkHub proof patch). The rails stay down
    /// and the counter still moves, so a test can tell an attempt from a
    /// wake.
    pub fn fail_next_unblanks(&self, n: u32) { self.fail_unblanks.store(n, Ordering::SeqCst); }

    /// Model the driver's frame-done status (see the module notes). Needs
    /// a non-zero `pan_time`; ignored otherwise.
    pub fn model_status_bit(&self, on: bool) {
        self.model_status.store(on && !self.pan_time.is_zero(), Ordering::SeqCst);
    }

    /// With the status modelled: make the n-th pan (counting from 1) find
    /// the status already set, as if the caller had been descheduled
    /// across a boundary before the ioctl.
    pub fn force_stale_at(&self, n: u32) { self.force_stale_at.store(n, Ordering::SeqCst); }

    /// Pans that returned at once on a set status and never scanned.
    pub fn stale_pans(&self) -> u32 { self.stale_pans.load(Ordering::SeqCst) }

    /// Keep a copy of every scanned slot's bytes at pan time.
    pub fn record_pans(&self, on: bool) { self.record.store(on, Ordering::SeqCst); }

    pub fn pan_snapshots(&self) -> Vec<(u32, Vec<u8>)> { self.snapshots.lock().unwrap().clone() }

    pub fn pans(&self) -> u32 { self.pans.load(Ordering::SeqCst) }
    /// Data slots actually scanned (a stale pan does not count).
    pub fn data_pans(&self) -> u32 { self.data_pans.load(Ordering::SeqCst) }
    pub fn blanks(&self) -> u32 { self.blanks.load(Ordering::SeqCst) }
    pub fn unblanks(&self) -> u32 { self.unblanks.load(Ordering::SeqCst) }
    pub fn last_pan_idx(&self) -> i32 { self.last_pan_idx.load(Ordering::SeqCst) }

    /// True while the panel is blanked (rails down), as the driver's
    /// FBIOBLANK leaves it.
    pub fn blanked_now(&self) -> bool { self.blanked.load(Ordering::SeqCst) }

    /// The bytes of one slot now.
    pub fn slot_bytes(&self, idx: u32) -> Vec<u8> {
        assert!((idx as usize) < SLOTS);
        // SAFETY: the slot is inside the ring; a racing writer only makes
        // the copy stale, which the callers (tests after a flush) accept.
        unsafe { core::slice::from_raw_parts(self.ring.ptr.add(idx as usize * SLOT_BYTES), SLOT_BYTES).to_vec() }
    }

    /// The scan of `idx` begins: counters, snapshot, the flip.
    fn scan(&self, idx: u32) {
        if idx != IDLE { self.data_pans.fetch_add(1, Ordering::SeqCst); }
        if self.record.load(Ordering::SeqCst) {
            self.snapshots.lock().unwrap().push((idx, self.slot_bytes(idx)));
        }
        self.scanning.store(idx as i32, Ordering::SeqCst);
        self.last_pan_idx.store(idx as i32, Ordering::SeqCst);
    }
}

impl FbStorage for MemoryRing {
    fn slot_size(&self) -> usize { SLOT_BYTES }
    fn slot_count(&self) -> u32 { SLOTS as u32 }

    unsafe fn slot_ptr(&self, idx: u32) -> NonNull<u8> {
        assert!((idx as usize) < SLOTS, "slot {idx} out of range");
        let from_generator = thread::current().name().map(|n| n.starts_with("swtcon-gen")).unwrap_or(false);
        if from_generator {
            if self.guard.load(Ordering::SeqCst) && self.scanning.load(Ordering::SeqCst) == idx as i32 {
                self.violations.fetch_add(1, Ordering::SeqCst);
                debug_assert!(false, "generator reserved slot {idx} while it is scanning");
            }
            let d = *self.generator_slot_delay.lock().unwrap();
            if !d.is_zero() { thread::sleep(d); }
        }
        unsafe { NonNull::new_unchecked(self.ring.ptr.add(idx as usize * SLOT_BYTES)) }
    }

    fn pan(&self, idx: u32) -> Result<(), FbError> {
        if (idx as usize) >= SLOTS {
            return Err(FbError::Mock("pan out of range"));
        }
        if self.blanked.load(Ordering::SeqCst) {
            return Err(FbError::Mock("pan while blanked"));
        }
        let n = self.pans.fetch_add(1, Ordering::SeqCst) + 1;
        if n == self.fail_pan_at.load(Ordering::SeqCst) {
            return Err(FbError::Mock("pan failed on request"));
        }
        if !self.model_status.load(Ordering::SeqCst) {
            if !self.pan_time.is_zero() { thread::sleep(self.pan_time); }
            self.scan(idx);
            return Ok(());
        }
        // The status model. Boundaries since the epoch, against the ones
        // acknowledged: any unacknowledged boundary (or the pending flag)
        // means the status is set and the ioctl returns at once; the
        // next-buffer register is back on slot 16 before the boundary
        // the LCDIF would have latched this slot at, so nothing scans.
        let epoch = self.epoch.lock().unwrap().unwrap_or_else(Instant::now);
        let now = Instant::now();
        let passed = (now.duration_since(epoch).as_nanos() / self.pan_time.as_nanos()) as u64;
        let acked = self.acked.load(Ordering::SeqCst);
        let forced = n == self.force_stale_at.load(Ordering::SeqCst);
        if forced || self.pending.swap(false, Ordering::SeqCst) || passed > acked {
            self.acked.store(acked.max(passed), Ordering::SeqCst);
            self.stale_pans.fetch_add(1, Ordering::SeqCst);
            if passed > acked {
                // The LCDIF has been showing slot 16 since that boundary.
                self.scanning.store(IDLE as i32, Ordering::SeqCst);
            }
            self.last_pan_idx.store(idx as i32, Ordering::SeqCst);
            return Ok(());
        }
        let target = acked + 1;
        let at = epoch + self.pan_time * (target as u32);
        let now = Instant::now();
        if at > now { thread::sleep(at - now); }
        self.acked.store(target, Ordering::SeqCst);
        self.scan(idx);
        Ok(())
    }

    fn blank(&self) -> Result<(), FbError> {
        self.blanks.fetch_add(1, Ordering::SeqCst);
        if !self.blank_time.is_zero() { thread::sleep(self.blank_time); }
        self.blanked.store(true, Ordering::SeqCst);
        self.scanning.store(-1, Ordering::SeqCst);
        *self.epoch.lock().unwrap() = None;
        Ok(())
    }

    fn unblank(&self, idx: u32) -> Result<(), FbError> {
        if (idx as usize) >= SLOTS {
            return Err(FbError::Mock("unblank out of range"));
        }
        self.unblanks.fetch_add(1, Ordering::SeqCst);
        if !self.unblank_time.is_zero() { thread::sleep(self.unblank_time); }
        // A transient refusal: the ioctl was made and the rails did not
        // come up. See `fail_next_unblanks`.
        if self.fail_unblanks.fetch_update(Ordering::SeqCst, Ordering::SeqCst,
            |left| left.checked_sub(1)).is_ok() {
            return Err(FbError::Mock("unblank refused"));
        }
        self.blanked.store(false, Ordering::SeqCst);
        self.scanning.store(idx as i32, Ordering::SeqCst);
        self.last_pan_idx.store(idx as i32, Ordering::SeqCst);
        // The controller ran through the power-good wait: the status is
        // set when the unblank returns, and the clock starts here.
        *self.epoch.lock().unwrap() = Some(Instant::now());
        self.acked.store(0, Ordering::SeqCst);
        self.pending.store(true, Ordering::SeqCst);
        Ok(())
    }
}

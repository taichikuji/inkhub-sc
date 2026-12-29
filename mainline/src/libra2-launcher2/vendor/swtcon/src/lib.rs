//! Software TCON for the reMarkable 2 e-paper panel.
//!
//! `swtcon` is a pure-userspace driver for the rM2's EPD panel. It talks
//! `/dev/fb0` directly using the SWTCON wire format, with no dependency on
//! libqsgepaper, the rm2fb shim, or any vendor symbols, so it keeps
//! working across firmware updates that change the stock UI's
//! user-space components.
//!
//! InkHub, vendored for the reMarkable 2 port (September 2026). Two
//! layers of change, both with their reasons in the module notes of
//! `swtcon.rs`, `runtime.rs` and `fb.rs`:
//!
//! - the display proof's patch, which is what drove the glass on
//!   16 September 2026 (sessions s4 and s5, docs/ports/remarkable-2.md):
//!   the temperature read with the rails up, the deadline detector, the
//!   frame-done status, whole eight-phase passes, the blank on shutdown,
//!   `open_with`, `OpenOptions` and the `mock` module;
//! - round 1 of the port: [`Mode`] carries the panel table's own names,
//!   [`Swtcon::quiesce`] and [`Swtcon::resume`] are the sleep path, and
//!   an idle session blanks the panel rather than holding the rails up
//!   (`RuntimeOptions::idle_blank_ms`), re-reading the temperature on
//!   every unblank.
//!
//! The licence is GPL-3.0-or-later; see NOTICE for why an MIT-labelled
//! crate is treated as a derivative of a GPL-3.0 one.
//!
//! See [`Swtcon`] for the public API. Briefly:
//!
//! ```ignore
//! let swtcon = Swtcon::open(Path::new("/dev/fb0"), wbf_path)?;
//! swtcon.update(&image, Rect::full(), Mode::Gc16)?;
//! swtcon.flush(Duration::from_secs(10))?;
//! ```

#![cfg_attr(not(feature = "std"), no_std)]
// ARMv7 NEON intrinsics in `core::arch::arm` are still gated behind a feature
// flag on nightly (rust-lang/rust#111800). When stabilized, drop this and the
// crate works on stable.
#![cfg_attr(all(target_arch = "arm", target_feature = "neon"),
            feature(stdarch_arm_neon_intrinsics))]

pub mod constants;
pub mod fb;
pub mod mock;
pub mod runtime;
pub mod strip_encoder;
pub mod swtcon;
pub mod waveform;
pub mod wbf;

// Re-export the public API at the crate root for convenience.
pub use crate::swtcon::{Error, Mode, OpenOptions, PostUnblankHook, Rect, Swtcon};
pub use crate::runtime::{
    PanRecord, PanStats, PassRecord, RtPriorities, RuntimeOptions, UnblankHook,
    DEFAULT_IDLE_BLANK_MS,
};

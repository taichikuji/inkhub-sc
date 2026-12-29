//! The Reading stats card's arithmetic, under the name this crate has always
//! used it by.
//!
//! `libra2_ui::stats` is the whole of it, and it moved there in round 63 for
//! `crate::recents`'s reason: the Stats app draws its two pages out of the
//! same records the launcher's card is composed from, and a second copy of
//! what a reading record means is how the two would come to disagree about
//! what a reader has read.
//!
//! Nothing here is typed against `MainWindow` - this module never was, which
//! is why it moved whole rather than in halves - so this file is the
//! re-export and no more. `recents::publish_stats_card` is the window-facing
//! half, and it is in this crate.

pub use libra2_ui::stats::*;

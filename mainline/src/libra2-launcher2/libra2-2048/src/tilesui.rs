//! The 2048 app's generated Slint module, and nothing else.
//!
//! `ui/2048.slint` is a SEVENTH compilation root (see `build.rs`), reached the
//! way `libra2-calculator/src/calcui.rs` reaches the fourth and for the same reason.

#![allow(dead_code)]

include!(concat!(env!("OUT_DIR"), "/2048.rs"));

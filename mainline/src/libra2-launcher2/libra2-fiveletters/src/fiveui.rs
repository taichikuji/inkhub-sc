//! The Five letters app's generated Slint module, and nothing else.
//!
//! `ui/fiveletters.slint` is a TENTH compilation root (see `build.rs`), reached
//! the way `libra2-2048/src/tilesui.rs` reaches the seventh and for the same reason.

#![allow(dead_code)]

include!(concat!(env!("OUT_DIR"), "/fiveletters.rs"));

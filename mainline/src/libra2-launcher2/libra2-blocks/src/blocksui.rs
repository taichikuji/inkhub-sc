//! The Blocks app's generated Slint module, and nothing else.
//!
//! `ui/blocks.slint` is a NINTH compilation root (see `build.rs`), reached the
//! way `libra2-2048/src/tilesui.rs` reaches the seventh and for the same reason.

#![allow(dead_code)]

include!(concat!(env!("OUT_DIR"), "/blocks.rs"));

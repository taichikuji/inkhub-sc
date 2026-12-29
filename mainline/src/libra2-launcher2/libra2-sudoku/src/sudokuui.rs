//! The Sudoku app's generated Slint module, and nothing else.
//!
//! `ui/sudoku.slint` is a SIXTH compilation root (see `build.rs`), so it
//! cannot come in through `slint::include_modules!()`: that macro expands to
//! the last generated file the build script named, which is the launcher's own
//! `ui/app.slint`. `libra2-calculator/src/calcui.rs` carries the argument in full; this is
//! the same one.

#![allow(dead_code)]

include!(concat!(env!("OUT_DIR"), "/sudoku.rs"));

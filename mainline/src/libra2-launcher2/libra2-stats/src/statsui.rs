//! The Stats app's generated Slint module, and nothing else.
//!
//! `ui/stats.slint` is this crate's own compilation root (see `build.rs`), and
//! it is put inside a module of its own for `libra2-calculator/src/calcui.rs`'s
//! reason, said again because it is the same one: a generated file carries the
//! version guard slint puts in every generated module, and two of those at one
//! crate root is a duplicate definition and a compile error. A module gives
//! this one its own namespace, and `crate::statsui::` is how the rest of the
//! app names the window.

#![allow(dead_code)]

include!(concat!(env!("OUT_DIR"), "/stats.rs"));

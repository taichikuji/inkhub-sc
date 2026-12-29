//! The Files app's generated Slint module, and nothing else.
//!
//! `ui/files.slint` is a THIRD compilation root (see `build.rs`), so it cannot
//! come in through `slint::include_modules!()`: that macro expands to the last
//! generated file the build script named, which is the launcher's own
//! `ui/app.slint`. This file includes another one, by the name slint-build
//! gives it, inside a module of its own.
//!
//! # Why it is a module and not another include at the crate root
//!
//! The same reason `libra2-reader/src/readerui.rs` is one. A generated file carries more
//! than the components in it: each defines the version guard slint puts in
//! every generated module, and two of those at one crate root is a duplicate
//! definition and a compile error. A module gives this one its own namespace,
//! and `crate::filesui::` is how the rest of the app names the window.
//!
//! Pulled in by `libra2-files/src/lib.rs` alone, which is the one binary that draws
//! it.

#![allow(dead_code)]

include!(concat!(env!("OUT_DIR"), "/files.rs"));

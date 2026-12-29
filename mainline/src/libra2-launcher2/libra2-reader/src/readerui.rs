//! The reading view's generated Slint module, and nothing else.
//!
//! `ui/reader.slint` is a SECOND compilation root (see `build.rs`), so it
//! cannot come in through `slint::include_modules!()`: that macro expands to
//! the last generated file the build script named, which is the launcher's
//! own `ui/app.slint`. This file includes the other one, by the name
//! slint-build gives it, inside a module of its own.
//!
//! # Why it is a module and not another include at the crate root
//!
//! Because a generated file carries more than the components in it. Each one
//! defines the version guard slint puts in every generated module, and two of
//! those at one crate root is a duplicate definition and a compile error. A
//! module gives the second one its own namespace, and `crate::readerui::` is
//! how the rest of the reader names the window.
//!
//! Pulled in by `libra2-reader/src/app.rs`, `libra2-preview/src/main.rs` and
//! `libra2-hittest/src/main.rs`, which is the same three-way arrangement every other
//! part of this UI has: the binary that ships it, the harness that shoots it
//! and the harness that taps it all build the same scene from the same source.

#![allow(dead_code)]

include!(concat!(env!("OUT_DIR"), "/reader.rs"));

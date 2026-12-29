//! The Chess app's generated Slint module, and nothing else.
//!
//! `ui/chess.slint` is a FIFTH compilation root (see `build.rs`), so it cannot
//! come in through `slint::include_modules!()`: that macro expands to the last
//! generated file the build script named, which is the launcher's own
//! `ui/app.slint`. This file includes another one, by the name slint-build
//! gives it, inside a module of its own.
//!
//! `libra2-calculator/src/calcui.rs`'s reason, said again because it is the same one: a
//! generated file carries the version guard slint puts in every generated
//! module, and two of those at one crate root is a duplicate definition and a
//! compile error. A module gives this one its own namespace, and
//! `crate::chessui::` is how the rest of the app names the window.

#![allow(dead_code)]

include!(concat!(env!("OUT_DIR"), "/chess.rs"));

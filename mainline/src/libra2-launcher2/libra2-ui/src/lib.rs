//! Everything more than one binary on this device needs.
//!
//! # What this crate is, and what it deliberately is not
//!
//! Until round 50 the launcher, the reader, the calibre daemon and nine apps
//! were one cargo package, and every binary in it pulled the modules it wanted
//! in by path: `#[path = "../fb.rs"] mod fb;` in twelve files, so `fb.rs` was
//! compiled twelve times and one change to it retested all of them. This crate
//! is those modules, compiled once.
//!
//! It holds the panel and the input nodes, the two-tone quantiser the blit
//! goes through, the on-screen keyboard, the status strip, the card walk, the
//! preferences file, and the reading record's own arithmetic - which lives
//! here rather than with the reader because the calibre daemon and the
//! launcher's Reading Stats card read the same records the reader writes.
//!
//! WHAT IT CANNOT HOLD is anything typed against a generated Slint module.
//! Slint compiles a root into Rust, and the structs it generates - `KeyCap`,
//! `MainWindow`, `ZoneRow` - belong to the crate that compiled that root and
//! to no other. So `Board`, `clock::publish`, `twotone::for_page` and
//! `weather::publish` are in `libra2-launcher`, each in a module that
//! re-exports the shared half of itself from here. Four functions, and they
//! are the whole of the seam.
//!
//! # The macro
//!
//! `say!` is `#[macro_export]`ed, so a crate that wants the launcher's log
//! stamp writes `#[macro_use] extern crate libra2_ui;` once at its root and
//! has it in every module, exactly as `#[macro_use] mod log;` used to.

// FIRST, and it has to be: `#[macro_use]` puts `say!` in front of every module
// declared after it and of nothing declared before it. `log.rs` says what the
// stamp is and why it is CLOCK_MONOTONIC.
#[macro_use]
pub mod log;

// --- the panel, the input nodes and what goes between them -------------------
pub use inkhub_platform as platform;
pub mod appsleep;
pub mod idlework;
pub mod display;
pub mod fb;
pub mod input;
pub mod mxcfb;
pub mod orient;
pub mod panel;
pub mod refresh;
pub mod twotone;
pub mod typing;

// --- the surfaces every binary draws -----------------------------------------
pub mod clock;
pub mod face;
pub mod keyboard;
pub mod physical_keyboard;
pub mod listgeom;
pub mod png;
pub mod press;
pub mod serif;
pub mod strip;
pub mod term;
pub mod termdraw;

// --- the device, as files ----------------------------------------------------
pub mod frontlight_table;
pub mod libra2_b;
pub mod prefs;
pub mod natural;
pub mod lock;
pub mod sysfs;
pub mod weather;

// --- the card, and what is on it ---------------------------------------------
pub mod apps;
pub mod bookmeta;
pub mod browse;
pub mod files;
pub mod openkind;
pub mod words;
pub mod zip;

// --- digests and the sync protocol -------------------------------------------
pub mod kosync;
pub mod md5;
pub mod sha256;

// --- the reading record, which three binaries read and one writes -------------
pub mod bands;
pub mod conf;
pub mod geom;
pub mod grey;
pub mod cover_render;
/// A bare page turn in one pass: the engine's bytes straight into the
/// frame, with the widen and the composite over the page box taken out.
pub mod fuse;
pub mod hold;
pub mod notes;
pub mod annotexport;
/// The reader's own font table. `readerface` and not `face`, because
/// `face.rs` beside it is the sleeping device's card and both were called
/// `face` in different binaries before this crate existed.
pub mod readerface;
/// The records Home's row and the Stats app are both drawn from, and the
/// launcher's own `recents` is the half of it that names a window. Round 63.
pub mod recents;
pub mod settings;
pub mod speed;
/// The three forms of the Reading stats card, and the arithmetic the Stats
/// app's two pages take from the same records. Round 63.
pub mod stats;
pub mod store;
pub mod relocation;
pub mod typography;
pub mod zones;

// --- the seeded generator four games share -----------------------------------
pub mod sudokugen;
pub mod sudokugrid;

pub mod sleepimages;

pub mod epub;
pub mod coverfile;

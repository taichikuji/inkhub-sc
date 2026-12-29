//! libra2-reader: a book on the glass, with the bars stock draws round it.
//!
//! Reader round 3 (`docs/plans/reader-round-3-page-on-glass.md`) put a page on
//! the panel: the two page keys, two tap zones, a way out, and no chrome at
//! all. Reader round 4 (`docs/plans/reader-round-4-bars.md`) is the chrome,
//! measured off the framebuffer dumps of a stock device rather than drawn by
//! eye, and it is what turns a page on a screen into a reading view.
//!
//! # The composite, which is the shape of the whole round
//!
//! The page is an IMAGE and the chrome is SLINT. The engine renders into an 8
//! bit greyscale buffer exactly as it did in round 3; `libra2-reader/src/view.rs`
//! widens it into a `slint::Image` the size of the whole surface, the window
//! draws it at 0,0 unscaled, and every bar and band in `ui/reader.slint` draws
//! over the pockets above and below the engine's page box. The body's own
//! bytes are untouched by the trip: `page_on_glass` in `libra2-preview/src/main.rs`
//! walks all 1,170,688 pixels of the page box and requires every one of them
//! to come out as the word round 3's blit would have written.
//!
//! WHAT IT DOES NOT DO. The Aa panel (round 5), the overflow menu's sheets,
//! the table of contents, annotations, search, the dictionary and the scrub
//! preview (round 6) open nothing: their controls are drawn, they take the
//! press, the hit test walks them, and each says so in the log. Nothing is
//! greyed out to say it, because that is not this project's way of saying it -
//! with the one exception stock itself makes, which is the slider's `|<` end
//! on the first two pages (`libra2-ui/src/bands.rs`).
//!
//! # The shape of this file
//!
//! It pulls the launcher's own modules in BY PATH rather than copying them,
//! which is the idiom `libra2-hittest/src/main.rs` and `libra2-preview/src/main.rs`
//! established and the reason is the same one: a reader that reimplemented the
//! panel would be a second thing to keep right. So `fb.rs` opens the panel,
//! blits and sends the one update per paint; `refresh.rs` decides the
//! waveform; `input.rs` decodes evdev and classifies a long press;
//! `orient.rs` turns a physical key into the key at the top of the panel as it
//! is now; `clock.rs` composes the strip's time out of the zone table the
//! image ships; `sysfs.rs` reads the battery and drives the frontlight.
//! Nothing under `src/reader/` duplicates any of it.
//!
//! # Failures
//!
//! One sentence on stderr and a non-zero exit, every time. The launcher logs
//! our stderr, so a reader who cannot open a book leaves a line saying why
//! rather than a blank screen. Exit 2 means there was no book to open, exit 1
//! means anything else, and exit 0 is a reader who closed the book.

// ---------------------------------------------------------------------------
// The shared crate's, under the names this file has always used them by. A
// reader uses a fraction of what a launcher does with them, and one copy of
// each is compiled for the whole workspace.

// ROUND 37: THE STAMP ON THE FRONT OF EVERY LINE THIS PROGRAM WRITES.
//
// FIRST, and it has to be: `#[macro_use]` puts `say!` in front of every module
// declared after it and of nothing declared before it. `libra2-ui/src/log.rs` says what
// the stamp is and why it is CLOCK_MONOTONIC.
// The shared crate's macros, `say!` above all: `#[macro_use]` on the
// extern crate is what puts it in front of every module of this one,
// exactly as `#[macro_use] mod log;` did when there was one crate.
#[macro_use]
extern crate libra2_ui;
pub use libra2_ui::log;

pub use libra2_ui::mxcfb;
pub use libra2_ui::refresh;
pub use libra2_ui::twotone;
// AND THE THREE THINGS twotone.rs NEEDS THAT A READER DOES NOT.
//
// This is the boundary the brief said to name rather than duplicate, so here
// it is, named. `fb.rs` blits through `twotone::apply`, so the reader cannot
// have the panel without the quantiser; and `twotone::for_page`, which is the
// one function in that file a reader has no use for, is written against
// `crate::MainWindow` and `crate::termdraw::area()`. Nothing in this binary
// calls it. But a module is type-checked whole, so the names have to resolve,
// and the only honest way to resolve them is the real ones: the generated UI
// module and the terminal's own grid, exactly as `libra2-hittest/src/main.rs` and
// `libra2-preview/src/main.rs` pull them. `term.rs` and `keyboard.rs` come with
// `termdraw.rs` because that is what it is written against: the grid's height
// is derived from where the terminal key strip starts.
//
// The alternative was a copy of the quantiser under `src/reader/`, which the
// brief forbids and which would be a second thing to keep right for the sake
// of avoiding a compile. What it costs is measured in
// `docs/reader/round-3-page-on-glass.md`: link-time dead code elimination
// takes all of it back out, because nothing reachable from `main` names any of
// it.
pub use libra2_ui::keyboard;
pub use libra2_ui::term;
pub use libra2_ui::termdraw;
pub use libra2_ui::fb;
pub use libra2_ui::input;
// The launcher's own panel module, from the shared crate, for ONE thing: the vocabulary of
// the release. `panel::Release` is what the launcher reads out of the panel
// file, so the reader writing a word the launcher does not know would be two
// spellings of one contract. It carries no Slint and no framebuffer - it is
// the hand-over policy and its tests - so pulling it in costs nothing.
pub use libra2_ui::panel;
pub use libra2_ui::orient;
// Round 4's two: the clock in the status strip and the gauge beside it are the
// shell's own, composed by the shell's own code out of the zone table the
// image ships and the battery curve in our own device tree. A reader that
// formatted a time itself would be a second place that decides what a time
// looks like on this device. frontlight_table comes with sysfs because sysfs
// asks it for the curve.
//
// AND `listgeom` COMES WITH THE CLOCK, which is round 60's own change reaching
// this binary: `clock::ROWS` is `listgeom::ZONES.rows()` now, so the module
// that decides how many rows a list holds has to be here or the reader does
// not link. It imports nothing at all, so it costs this binary a table.
pub use libra2_ui::listgeom;
pub use libra2_ui::clock;
// A BOOK, OR A DOCUMENT (round 49). The launcher decides and this reader
// trusts the word; what the word costs is `Kind::keeps_shell_records`, which
// is the one place that answers "does this run leave the shell anything".
pub use libra2_ui::openkind;
pub use libra2_ui::frontlight_table;
pub use libra2_ui::sysfs;

// The reader's own. None of them is reachable from the launcher.
pub use libra2_ui::bands;
// THE ENGINE'S OWN THREE. `book.rs` and `page.rs` are the only modules
// here that name `crengine::`, so they are behind the same gate the
// dependency is: `cargo test -p libra2-reader` on a machine with no
// engine prefix compiles and runs the pure half, which is exactly what
// libra2-reader/tests/reader-pure.rs is about.
#[cfg(feature = "reader")]
pub mod book;
pub mod cadence;
#[allow(dead_code)]
pub mod chapter;
pub use libra2_ui::conf;
#[allow(dead_code)]
pub mod dark;
#[allow(dead_code)]
pub mod details;
#[allow(dead_code)]
pub mod links;
// ROUND 54: the inflater, because a card dictionary's body is a `.dict.dz`.
// `libra2-ui/src/zip.rs` imports nothing but std and it is already what reads an EPUB in
// the launcher, so the dictzip half of `dict.rs` calls the deflate decoder
// this tree already has rather than carrying a second one.
pub use libra2_ui::zip;
#[allow(dead_code)]
pub mod dict;
pub use libra2_ui::readerface as face;
// AND THE LAUNCHER'S OWN COMPOSER, taken from the shared crate the way `md5` and
// `kosync` are (round 37).
//
// The powered-off face used to be composed by the launcher on the way back
// from every app, which put a 1.5 MB read, a 1264 by 1680 composition and a
// 2 MB write in front of the launcher's first frame with a finger waiting on
// the glass. It is composed here now, in the background after the first frame
// and again after the panel has been handed back, because this is the process
// that has the book in its hands and all the time in the world.
//
// ONE COMPOSER AND TWO CALLERS, which is `libra2-ui/src/serif.rs`'s own head note: "the
// same picture has to reach two places". A second composition written here
// would be a second answer to what a sleeping device looks like.
pub use libra2_ui::serif;
pub use libra2_ui::face as facecard;
#[allow(dead_code)]
pub mod fonts;
pub use libra2_ui::geom;
pub use libra2_ui::grey;
// THE BARE TURN'S OWN PASS. It is beside `grey` in the shared crate
// because it is the same join written once more: the engine's byte and
// the word the blit speaks, with the two tables and the widen between
// them folded into one lookup. `libra2-preview` holds it to the route it
// replaces, frame against frame.
pub use libra2_ui::fuse;
// Round 9: the daemon's inhibitor hook and the two files of the residency
// handshake. It imports `conf` for the flat-file parser and nothing else.
pub use libra2_ui::hold;
#[allow(dead_code)]
pub mod marks;
pub use libra2_ui::notes;
// Up a level since round 20: the launcher writes the same file, so the
// encoder and the screenshot's own rules are the crate's rather than the
// reader's. See libra2-ui/src/png.rs.
pub use libra2_ui::png;
#[cfg(feature = "reader")]
pub mod page;
// The eleven page types `book-pagetypes.epub` carries, as a table. It names no
// engine, so it is outside the gate and outside the by-path arrangement that
// used to leave it declared by nothing but tests/reader-pure.rs.
#[allow(dead_code)]
pub mod pagetypes;
#[allow(dead_code)]
pub mod select;
pub use libra2_ui::settings;
pub use libra2_ui::sha256;
#[allow(dead_code)]
pub mod sheets;
pub use libra2_ui::speed;
pub use libra2_ui::store;
// ROUND 55: the words of a book, and the file they go in. The LAUNCHER's
// module, taken from the shared crate the way `md5` and `kosync` are and for exactly their
// reason: this program is the only one that can turn a book into text and the
// launcher is the one with the search page on it, so one file says what the
// format is whichever of them is asking.
pub use libra2_ui::words;
// Round 30: reading progress shared. `md5` and `kosync` are the LAUNCHER's
// modules, taken from the shared crate the way `grey.rs` and `speed.rs` go the other way -
// the launcher owns the account because it is the one with a keyboard on it,
// and this owns the pushing and the pulling, and one file has to decide what
// a document key is and what a push means. `kosidecar` is KOReader's own file
// for the same book, read and written in place, which is how the two readers
// on this card share a position with no network and no account at all.
pub use libra2_ui::md5;
pub use libra2_ui::kosync;
#[allow(dead_code)]
pub mod kosidecar;
#[allow(dead_code)]
pub mod sync;
#[allow(dead_code)]
pub mod turn;
// Where a page turn's milliseconds went. Outside the `reader` gate on
// purpose: the shape of the line is arithmetic and a format string, and it is
// held by a test on a machine with no engine prefix.
#[allow(dead_code)]
pub mod turnline;
pub use libra2_ui::typography;
// The reading view's own generated Slint module. It is a SECOND compilation
// root: see libra2-reader/src/readerui.rs and build.rs.
pub mod readerui;
#[allow(dead_code)]
pub mod view;
pub use libra2_ui::zones;

// AND THE READER ITSELF, behind the same gate as the engine it drives: the
// loop, the window, the sub-commands and every route between them.
#[cfg(feature = "reader")]
pub mod app;

pub mod wikipedia;

#[cfg(feature = "reader")]
pub mod svg;

/// Checks whether a parked document still matches its source file.
pub mod resident;

/// Bounded dimensions for cover extraction.
pub mod thumbargs;

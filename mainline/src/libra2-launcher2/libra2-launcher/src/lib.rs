//! libra2-linux launcher v2.
//!
//! Slint on a custom platform: we own the framebuffer and the input nodes, and
//! Slint's software renderer hands us finished lines. No display server, no
//! GPU, no fork per event - which is the point, because round 6a measured
//! launcher v1 paying a fork+exec chain before a single pixel moved.
//!
//! The app contract this obeys is docs/apps.md.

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

pub use libra2_ui::apps;
// And My Apps on the glass, the half of apps only this root can compile.
pub mod appsview;
pub mod idle;
pub mod developer;
// The Bluetooth switch: the page's and the card's half of docs/apps.md section
// 9. It runs /usr/sbin/libra2-bt, which writes the switch file on the card and
// loads or unloads the stack, on the same one-helper-holds-the-verbs contract
// Wi-Fi keeps. Round 15 gave that helper a radio to talk to (DEVIATIONS 366).
pub mod bt;
// The keyboard as the UI's model: one row per key, and the one row a press is
// allowed to dirty. Round 7k, and the reason the whole band no longer
// repaints behind every character.
pub mod board;
// The clock: the zone table, the daylight-saving rule, and the three surfaces
// that say what time it is. Round 9a.
// clock: `libra2_ui::clock` plus the half that names
// this crate's own generated Slint module. See the module's own head.
pub mod clock;
// The sleeping and powered-off faces: the last book's cover with a word over
// it, in the two compositions the Energy saving page's covers switch chooses
// between. Round 17c B3.
pub use libra2_ui::face;
pub use libra2_ui::fb;
pub use libra2_ui::files;
// The card walk My Library and the Files app share (round 26). It is the
// shared crate's now: one file that says what a directory looks like, compiled
// once, and its tests run once with it.
pub use libra2_ui::browse;
// The seeded generator four games share, taken for its xorshift: a game
// resumed off the card carries on with the tiles it was going to get.
pub use libra2_ui::sudokugrid;
pub use libra2_ui::sudokugen;
// ROUND 50: EVERY APP'S PURE MODULES LEFT THIS FILE. The Calculator's
// arithmetic, the rules of chess, the sudoku generator, 2048's merge rule, the
// field of falling blocks, the day's five letter word and what a note is
// called were all declared here, with `#[allow(dead_code)]`, for one reason:
// this was the only binary in the package whose `cargo test` ran, so a rule
// declared anywhere else was a rule nothing walked. Each app is its own crate
// now and `cargo test -p libra2-chess` walks the rules of chess. The launcher
// called none of it then and does not name it at all now.
// The greymap the composer draws on, as the pixel the blit speaks. The
// reader's own module, taken as it is rather than copied: it imports nothing,
// and one table has to be the join between an 8 bit picture and the RGB565
// surface fb.rs blits, whichever binary is doing the joining.
pub use libra2_ui::grey;
// The reading record's own arithmetic, taken the same way and for the same
// reason as grey.rs above: it imports nothing, and one file has to decide
// where a week starts, whichever binary is asking. Home's Reading Stats card
// is this record on the launcher's screen (round 22), so the launcher reads
// the sittings file the reader appends to and asks this module what is in it.
// dead_code because the launcher wants three items out of it and the reader
// wants the rest, which is the same allowance preview.rs and hittest.rs make.
pub use libra2_ui::speed;
// Generated: Kobo's frontlight lookup table, decoded from the raw slot by
// tools/frontlight-table.py. sysfs.rs is its only consumer.
pub use libra2_ui::frontlight_table;
// The hand-over card: the last frame the launcher draws before an app has the
// panel, and how long it has to be given to reach the glass. DEVIATIONS 350
// measured the five seconds it fills.
pub mod handover;
pub use libra2_ui::input;
pub use libra2_ui::keyboard;
// Going back to Kobo: the page's half of docs/apps.md section 14. It runs
// /usr/sbin/libra2-return-to-kobo, draws its words unedited, and owns the
// asking, because the helper does not ask.
pub mod kobo;
// The mxcfb ioctl ABI: the struct the driver copies in and the two request
// numbers it matches on, read off mainline/patches/0012 and KOReader's own
// FFI rather than out of memory. Round 16a.
pub use libra2_ui::mxcfb;
// A measurement harness, compiled only under the `keyscript` feature and
// absent from every shipped build. See libra2-launcher/src/keyscript.rs for why a device with
// no uinput needs one.
#[cfg(feature = "keyscript")]
pub mod keyscript;
// What the device is doing, and what the launcher does about it: the word
// libra2-orientd publishes, the quarter turn it means, and the page keys
// changing ends with it. docs/apps.md section 10.
pub use libra2_ui::orient;
pub use libra2_ui::panel;
// The screenshot: an 8-bit grey PNG written by hand, where a shot goes on the
// card and what it is called. Round 20 moved it up out of `src/reader/`,
// because the chord in libra2-ui/src/input.rs is answered by whichever app holds the
// panel and both of them write the same file.
pub use libra2_ui::png;
// The launcher's half of libra2-powerd's two contracts: the low-battery notice
// (docs/apps.md section 7) and the sleep card (docs/power/sleep.md section 6).
// Two files, two signals, and no drawing: main.rs owns the choreography.
pub mod power;
pub use libra2_ui::press;
pub use libra2_ui::prefs;
// The books Home draws, out of the records the system reader keeps: the row,
// the fanned stack, the two menu writes and the words on the Stats card.
// Round 21.
pub mod recents;
// Every picture this launcher has already decoded, once each and bounded by
// count: Home's four plates and My Library's page of covers come out of one
// store keyed by the file they were read from. Round 38.
pub mod imgcache;
pub mod artwork;
pub mod cover_render;
// Home's geometry and the five rows of its long-press menu. Pure, so the two
// harnesses tap and shoot the boxes the launcher believes in rather than a
// copy each. Round 21.
pub mod home;
// THE READING STATS CARD, in the three forms a reader chooses between (round
// 47): the week as seven bars, the book they are in, the year's books. Pure
// arithmetic on the records the reader writes, so every word on the card is
// walked by `cargo test` with no panel and no card.
pub mod stats;
// THE STATUS STRIP'S OWN MODEL (round 48): which of the six controls answer in
// this process, what each one opens, the four facts the strip shows and the
// frontlight the sun's sheet drives. It is here because an app's binary pulls
// it in by path and the launcher's own bar takes `strip::LIVE_ALL` from it, so
// the two spellings of the word cannot drift; `cargo test` walks it either
// way.
#[allow(dead_code)]
pub use libra2_ui::strip;
// ROUND 66: `store::digest_of` and nothing else of it. A plate in the library's
// own thumbnail directory is named after its book, with the same 64-hex stem
// the reader's `.home`, `.pos` and `.thumb.pgm` carry, so the two programs
// spell one book's name one way. See the head of `index.rs`.
pub use libra2_ui::store;
// The plates Home's records are owed and have not got, made again through the
// reader's own `--thumb` verb, one at a time at nice 19 behind whatever is on
// the glass. Round 9c-5 item 4: an install writes p1 whole, and every plate
// lives on p1.
pub mod thumbs;
// MY LIBRARY, at parity with stock's My Books (round 23). Seven modules, each
// with its own tests, and the split is the one the round asked for: what the
// launcher KNOWS about the books on the card, how it comes to know it, and
// what a reader is looking at.
//
//   zip          a minimal zip reader, because an EPUB is a zip
//   epub         the four fields out of a package document, and no XML parser
//   bookmeta     the same four out of FB2, MOBI and a file name
//   index        the records, on the card, one line a book
//   scan         one book at a time, behind whatever is on the glass
//   collections  the reader's own shelves
//   library      the tabs, the filters, the sorts and the paging
pub use libra2_ui::bookmeta;
pub mod collections;
pub mod epub;
pub mod index;
pub mod library;
mod annotation_export;
pub mod scan;
pub use libra2_ui::zip;
// ONE PAGE GEOMETRY FOR EVERY LIST (round 60): how many rows a page holds, and
// where the rail that pages them goes. Every list in this tree reads its count
// from here, and ui/theme.slint does the same arithmetic for the screens.
//
// `listgeom` and not `geom`, which is the name round 60 asked for: the reader
// has had a `libra2-ui/src/geom.rs` since round 12, and both harnesses declare it
// as `mod geom` beside this one.
pub use libra2_ui::listgeom;
// A BOOK, OR A DOCUMENT (round 49). What the launcher is telling an app it is
// handing over, and what that costs the shell. Compiled into the reader as
// well, which is why it imports nothing from this crate: the path half of the
// question is `files::indexes`, beside the walk whose predicate it is.
//
// dead_code for `md5`'s and `kosync`'s reason above: this module is the whole
// of one contract and this launcher is one end of it. The launcher DECIDES the
// kind and writes the word; parsing it, and what a document costs a run, are
// the reader's half and are never called here.
#[allow(dead_code)]
pub use libra2_ui::openkind;
// Get books, round 29: the catalogues, the Atom scanner that reads a feed off
// one, and the two pages the reader browses it on. It uses `epub`'s own tag
// primitives rather than a second copy of them, and it downloads into the same
// tree `files::walk_books` walks, so a book that lands is a book the index
// picks up. docs/opds.md is the round.
pub mod opds;
// Round 30, and both halves of it use this one: MD5, because KOReader's sync
// server names a reader by the MD5 of their password and names a book by
// `util.partialMD5`, twelve sampled kilobytes of it. Written out rather than
// pinned, for `libra2-ui/src/sha256.rs`'s reason, and held against RFC 1321's own
// seven vectors. Nothing in this tree hashes anything of its own with it.
// dead_code because the launcher wants a hex digest and the reader wants the
// sampled one, which is the same allowance `speed.rs` above already carries.
#[allow(dead_code)]
pub use libra2_ui::md5;
// Reading progress shared, round 30: the account on the card, the words on the
// page, and what a push and a pull mean. It runs /usr/sbin/libra2-sync and
// opens no socket, exactly as `opds` runs /usr/sbin/libra2-opds.
// docs/sync.md is the round.
// dead_code for md5's reason and more of it: this module is the whole of the
// protocol and this launcher makes two of its four calls. The reader makes the
// other two.
#[allow(dead_code)]
pub use libra2_ui::kosync;
// Which waveform, over which region, and when the panel flashes. The whole of
// the judgement, as two pure functions with no framebuffer in them. Round 16a,
// and the answer to the ghosting the owner reported on build 278.
pub use libra2_ui::refresh;
// A QR code, small enough to be read and large enough to be pointed at. Byte
// mode, versions 1 to 4, level M, and nothing else: the one thing this device
// ever encodes is the address of its own file server. Round 28.
pub mod qr;
// Search: the magnifier's page, and the index behind it. Round 9b.
pub mod search;
// The words of every book on the card, and the file they are kept in. Round
// 55. The READER writes these files, because the engine is the only thing that
// can turn a book into text, and this launcher reads them, because Search is
// its page; one module says what the format is whichever of them is asking,
// which is `zip` and `md5` going the same way.
// dead_code because the writing half of it belongs to the other program.
#[allow(dead_code)]
pub use libra2_ui::words;
// Connect over Wi-Fi: the page's half of the round 28 contract. It runs
// /usr/sbin/libra2-share-wifi, which puts a file server on the books
// directory bound to the Wi-Fi address, and it polls rather than assuming,
// because three other things on this device stop that server.
pub mod share;
// Calibre wireless, round 30: the page's half of the second switch on the same
// page. It runs /usr/sbin/libra2-calibre, which owns /usr/bin/libra2-calibred,
// which is the daemon that speaks calibre's own wireless device protocol. This
// launcher speaks none of it. docs/calibre.md is the round.
pub mod calibre;
pub mod cloud;
// The faces' type: the launcher's body serif at the two sizes stock's sleep
// card was measured at, baked by build.rs. Round 17c B3.
pub use libra2_ui::serif;
// The one walker over .slint literals, shared with build.rs. See the file.
pub mod slintlit;
pub use libra2_ui::sysfs;
// The terminal: the shell and the emulator in term.rs, the rasteriser in
// termdraw.rs. Two modules rather than one because the first is pure - bytes
// in, grid out - and the second is the only thing in this binary that writes
// pixels Slint did not put there.
pub use libra2_ui::term;
pub use libra2_ui::termdraw;
// Which rectangles of the page are thrown down to pure black and white on
// their way to the panel, and why that is what asks this driver for DU.
// twotone: `libra2_ui::twotone` plus the half that names
// this crate's own generated Slint module. See the module's own head.
pub mod twotone;
// Software update: the page's half of the round 9c contract. Round 9c.
pub mod update;
// Add apps: the page's half of the round 25b contract. The same helper, a
// different page, and a different meaning for what it does - an app image on
// the card rather than four partitions and a restart.
pub mod addapps;
// Connect to computer: the page's half of docs/apps.md section 15. It runs
// /usr/sbin/libra2-usb, which hands the card to a computer and takes it back,
// and it polls rather than assuming, because the card can come back without
// anybody telling the launcher.
pub mod usb;
// The weather cell and its page. Parsing and state only: the fetching is
// /usr/sbin/libra2-weather, which is the one thing on this system that opens a
// socket, and this process never links a TLS library.
// weather: `libra2_ui::weather` plus the half that names
// this crate's own generated Slint module. See the module's own head.
pub mod weather;
// The Wi-Fi page and its three companions. Parsing and state only: the verbs
// are /usr/sbin/libra2-wifi, on the same one-helper-holds-the-verbs contract
// the weather and bluetooth rounds already use (docs/apps.md section 11).
pub mod wifi;
mod radio_watch;
pub mod boot;
pub mod sleepart;

use std::cell::Cell;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use slint::platform::software_renderer::{
    MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel,
};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};

slint::include_modules!();

/// Where a reader drops their own fonts.
///
/// p3, next to the books, for the same reason the books live there: it is the
/// FAT partition any computer can write to, and nothing on it is lost when the
/// system is rebuilt. The launcher creates it so the folder is discoverable by
/// someone browsing the card, rather than something you have to know about.
const USER_FONTS: &str = "/mnt/onboard/fonts";

thread_local! {
    /// Overridable in the field without a rebuild, in the tradition of
    /// LIBRA2_FB_ROTATE: set LIBRA2_TOUCH_MIRROR_X=0 to disable.
    static TOUCH_MIRROR_X: bool =
        libra2_ui::platform::touch_mirror_x();

    /// Verified on reMarkable 1: the touch sensor is reversed on both axes.
    static TOUCH_MIRROR_Y: bool = libra2_ui::platform::touch_mirror_y();

    /// The on-glass touch read-out: raw coordinate, the axis ranges it came
    /// in, where it mapped to, and a crosshair there. Off by default, kept
    /// because it is the only instrument this device has while sshd is wedged
    /// - it settled the mirror above in one photograph after three rounds of
    /// reasoning from symptoms got it wrong.
    /// Enable with LIBRA2_TOUCH_DEBUG=1.
    static TOUCH_DEBUG: bool =
        std::env::var("LIBRA2_TOUCH_DEBUG").as_deref() == Ok("1");
}

const SYS_APPS: &str = "/apps";
const USER_APPS: &str = "/apps-user";

/// The panel. Named once, because the launcher and every app it starts have to
/// mean the same node: the app is told about it through LIBRA2_FB, and the
/// handover in panel.rs only works if the thing we close is the thing the app
/// then opens.
const FB_PATH: &str = "/dev/fb0";

// ---------------------------------------------------------------- the platform

struct LibraPlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for LibraPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> std::time::Duration {
        self.start.elapsed()
    }

    /// THE TEXT CURSOR DOES NOT BLINK ON THIS DEVICE.
    ///
    /// Slint's default is a one second visible-hidden-visible cycle, and on an
    /// LCD that is free. Here it is not: every toggle is a damaged rectangle,
    /// a deferred-io window and a panel refresh, so a caret sitting in a
    /// rename field would drive the EPDC twice a second for as long as the
    /// field is open, for no information at all. It is the exact thing the
    /// prior-art memo means by "no spinners" and "never repaint continuously".
    ///
    /// Duration::ZERO is Slint's own documented way to say so:
    /// `TextCursorBlinker::start` only arms its timer `if
    /// !cycle_duration.is_zero()` (i-slint-core-1.17.1/input.rs), and the
    /// cursor property is set true once and left there. So the caret is drawn,
    /// steadily, and costs one refresh when it moves and none when it does
    /// not.
    ///
    /// This is a property of the DEVICE rather than of the keyboard, which is
    /// why it is here on the platform and not in the rename sheet: any field
    /// this OS ever grows inherits it.
    fn cursor_flash_cycle(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

// ------------------------------------------------------------------- the apps
//
// The app model itself lives in apps.rs so the preview harness can run this
// exact scanner over the repository's own mainline/apps instead of a list of
// names typed into the harness. See that module's header for the fault that
// forced the split.

use apps::InstalledApp;

/// Every app the launcher offers: the built-in Terminal, then everything
/// installed, system apps first.
fn scan_apps() -> Vec<InstalledApp> {
    apps::offered(&[Path::new(SYS_APPS), Path::new(USER_APPS)])
}

/// Put one of My Apps' four menus on the glass.
///
/// `which` is the same word `ui/screens.slint` reads - "sort", "over", "style"
/// or "row" - and the placement is `libra2-launcher/src/library.rs`'s, which is where My
/// Library's own boxes are placed from. One function for all four, because
/// there is one box: a menu that was positioned in four places would be four
/// chances for a notch to point at nothing.
fn show_apps_menu(
    ui: &MainWindow,
    which: &str,
    rows: Vec<MenuRow>,
    ticks: bool,
    at: library::Placement,
) {
    ui.set_apps_menu(which.into());
    ui.set_apps_menu_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
    ui.set_apps_menu_ticks(ticks);
    ui.set_apps_menu_x(at.x);
    ui.set_apps_menu_y(at.y);
    ui.set_apps_menu_w(at.w);
    ui.set_apps_menu_notch(at.notch);
    ui.set_apps_menu_notch_at(at.notch_at);
}

/// And take it away, rows and all: a box left behind with its rows still in it
/// is a box that comes back with the wrong words in it next time.
fn close_apps_menu(ui: &MainWindow) {
    ui.set_apps_menu("".into());
    ui.set_apps_menu_rows(slint::ModelRc::new(slint::VecModel::<MenuRow>::from(Vec::new())));
}

/// Put My Apps' details sheet on the glass, about one app.
///
/// It is My Library's own box (`DetailsSheet`) with the app's plate in it, its
/// blurb on the Synopsis pane and `apps::details_rows` on the Details pane. The
/// rows are composed in libra2-ui/src/apps.rs for the reason My Library's are composed in
/// libra2-launcher/src/library.rs: a size and a list of extensions are numbers and a .slint
/// that joined them would be a second opinion about what a size looks like.
fn publish_app_details(ui: &MainWindow, app: &InstalledApp, pane: &str) {
    let rows = apps::details_rows(app, &apps::card_apps_dir());
    ui.set_apps_details(app.name.clone().into());
    ui.set_apps_details_blurb(app.blurb.clone().into());
    // A MANIFEST WITH NO `blurb=` IS THE SHIPPING CASE, so the pane says the
    // app carries no line rather than coming up blank, which would read as a
    // sheet that failed to load. The line under the name stays empty, because
    // that is where the app's own sentence goes and there is not one.
    ui.set_apps_details_synopsis(
        if app.blurb.trim().is_empty() { apps::NO_BLURB } else { app.blurb.as_str() }.into(),
    );
    ui.set_apps_details_pane(pane.into());
    ui.set_apps_details_icon(app.icon);
    let labels: Vec<slint::SharedString> = rows.iter().map(|(k, _)| k.clone().into()).collect();
    let values: Vec<slint::SharedString> = rows.iter().map(|(_, v)| v.clone().into()).collect();
    ui.set_apps_details_labels(slint::ModelRc::new(slint::VecModel::from(labels)));
    ui.set_apps_details_values(slint::ModelRc::new(slint::VecModel::from(values)));
}

// ---------------------------------------------------------------- My Library

// The label the card goes by on screen lives in libra2-ui/src/files.rs, beside the
// breadcrumb that uses it: round 9b's search writes the same breadcrumb under
// every book it finds, and a second definition of the reader's word for the
// card would be two words. Nothing in this file names it any more since round
// 26 took the folder screen out of the launcher.

/// The separator between a file's size and its date.
///
/// U+00B7 MIDDLE DOT. It is a named constant for the same reason the build
/// label's separator is: the software renderer only embeds characters it can
/// see in a .slint literal, so a non-ASCII character Rust composes at run time
/// draws as a blank gap unless ui/app.slint declares it. That has already gone
/// wrong once here.
const MID_DOT: char = '\u{b7}';

/// Manage books, which manages books and only books (round 26).
///
/// It used to be the card as a folder tree - the screen My Library was before
/// round 23 kept it on the overflow - and that screen has left the launcher
/// altogether: the folder browser is an app of its own now
/// (`mainline/apps/files/`, `docs/round-26-files.md`), built on this same
/// `libra2-ui/src/files.rs`. What is left here is what the row on the overflow says it
/// is: THE LIBRARY'S OWN BOOKS, every indexed file, all folders flattened,
/// in the order My Library is sorted in, with a rename and a delete on each.
///
/// No folders, no card root, no file the library does not carry. A reader who
/// wants the card itself opens Files.
struct Manage {
    /// One row a book, the file's own entry. Folders are flattened, so two
    /// books with the same name in different folders are two rows and each
    /// keeps its own place in `dirs`.
    entries: Vec<files::Entry>,
    /// The folder each row's file lives in, parallel to `entries`. Rename and
    /// delete both need it, and neither may guess: the list is flat and the
    /// books are not.
    dirs: Vec<std::path::PathBuf>,
    mounted: bool,
    /// One line saying why something did not happen, shown under the title.
    notice: String,
    /// The row a confirmation is open for, with the identity it had when the
    /// screen was drawn. Both halves matter: the index says which row, and the
    /// identity is what files::delete checks before it removes anything.
    pending_delete: Option<(usize, files::FileId)>,
}

/// Is the card under /mnt/onboard right now?
///
/// /proc/mounts and not the existence of the directory, for the reason
/// libra2-ui/src/prefs.rs gives at length: with p3 gone that path is an ordinary
/// directory on p1 and every read of it succeeds, quietly, on the wrong
/// partition.
///
/// ASKED WHENEVER IT MATTERS rather than answered once at boot. Since round 13
/// the card can leave while this launcher runs: `libra2-usb share` unmounts it
/// and hands it to a computer (docs/apps.md section 15), and `libra2-usb watch`
/// puts it back afterwards without telling anybody.
/// Is this navigation an ARRIVAL at My Library?
///
/// A rule of its own, beside the state it governs, for the reason
/// `sysfs::serial_page_left` is one: the navigation bar sits over every screen,
/// sets the screen name and knows nothing about the card, so the rule has to
/// live where every arrival is seen rather than in whichever route somebody
/// remembers to put it in.
fn manage_arrived(from: &str, to: &str) -> bool {
    to == "manage" && from != "manage"
}

/// Is this navigation an ARRIVAL at My Library?
///
/// The same question and the same reason: the card can have changed under the
/// screen while the reader was somewhere else, and the walk that answers it is
/// not something to run in the draw loop.
fn library_arrived(from: &str, to: &str) -> bool {
    to == "library" && from != "library"
}

/// Has the reader just walked onto the Bluetooth page, or off it?
///
/// The page scans for as long as it is on the glass and stops the moment it is
/// not (libra2-launcher/src/bt.rs), and BOTH edges are seen in one place for the reason the
/// login sheet and the Serial row are: the navigation bar sits over every
/// screen, sets `screen` and knows nothing about any of them, so a departure
/// handled in each route that might be the one somebody forgot is a departure
/// that eventually gets forgotten.
fn bluetooth_arrived(from: &str, to: &str) -> bool {
    to == "bluetooth" && from != "bluetooth"
}

fn bluetooth_left(from: &str, to: &str) -> bool {
    from == "bluetooth" && to != "bluetooth"
}

/// The name of the quick-settings card the Wi-Fi glyph drops.
///
/// One place, because three of them have to agree: the .slint that opens it,
/// the loop that notices it opened, and the tests.
const WIFI_CARD: &str = "wifi";

/// Has the Wi-Fi glyph in the top bar just dropped its panel?
///
/// ROUND 9D-2, AND THE WHOLE OF THE FAULT. The panel is opened by the status
/// bar in ui/app.slint, which sets `open-card` and cannot spawn anything, so
/// nothing in this launcher ever asked the radio a question when it came down.
/// It drew whatever the last scan had left behind, which on a device that had
/// not yet been to the Wi-Fi page is nothing at all: a switch, a rule and
/// `Wi Fi Settings` with an empty band between them, while `libra2-wifi scan`
/// on the same device at the same minute answered four networks.
///
/// So the panel opening is an arrival like the Bluetooth page's, seen in the
/// same place and for the same reason: the bar sits over every screen and
/// knows nothing about the radio, and this is where every arrival is seen.
fn wifi_panel_arrived(from: &str, to: &str) -> bool {
    to == WIFI_CARD && from != WIFI_CARD
}

fn card_is_mounted() -> bool {
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    sysfs::is_mounted(&mounts, sysfs::BOOKS_MOUNT)
}

/// Is a shared or ejected card still away from the device?
///
/// TWO FACTS AND NOT ONE, and the second is why. `usb::Page` remembers what the
/// last `status` said, and it is only asked while the Connect to computer page
/// is on the glass (docs/apps.md section 15): a reader who ejects on the
/// computer has their card put back by `libra2-usb watch`, which tells the
/// launcher nothing, so that memory can be stale by minutes. `/proc/mounts`
/// cannot be: it is what the kernel says at this instant.
///
/// So the memory says WHERE the card went and the mount says whether it is
/// still gone, and a launch is refused only when both agree. The other way
/// round - refusing on the mount alone - would refuse every launch on a device
/// with no card in it at all, which is a reader who cannot open their reader
/// and has no Done to press.
fn card_is_away(page: &usb::Page) -> bool {
    matches!(page.stage, usb::Stage::Shared | usb::Stage::Away) && !card_is_mounted()
}

impl Manage {
    fn new(mounted: bool) -> Self {
        Manage {
            entries: Vec::new(),
            dirs: Vec::new(),
            mounted,
            notice: String::new(),
            pending_delete: None,
        }
    }

    /// Fill the list from the library's own books.
    ///
    /// ONE WALK OF THE CARD AND ONE ORDER. The books are the shelf's, already
    /// read off the index by `libra2-launcher/src/scan.rs`, and the order is
    /// `library::arrange` with the shelf's own sort and no filter at all -
    /// this screen is about every book there is, and a reader who came here to
    /// delete something must not be shown a list a filter has cut. So a reader
    /// can never count one number on the tab and be shown another here.
    fn fill(&mut self, books: &[library::Book], sort: library::Sort) {
        // The mount is asked again here, and not taken from what was true at
        // boot. A card that has gone to a computer leaves /mnt/onboard an
        // ordinary empty directory on p1, and a listing taken from that would
        // draw "Nothing here yet" over a card that is simply somewhere else -
        // an empty shelf, with no way for the reader to tell it from a real
        // one. With the mount gone the page says so in its own words instead,
        // and says it comes back on its own, which it does.
        self.mounted = card_is_mounted();
        self.entries.clear();
        self.dirs.clear();
        if !self.mounted {
            return;
        }
        for b in library::arrange(books, library::Filter::All, sort) {
            // A book whose path has no file name or whose name is not UTF-8
            // cannot be drawn and cannot be typed into the rename sheet, and
            // dropping it silently from a screen whose whole job is to manage
            // files would be worse than saying so. libra2-ui/src/files.rs's own listing
            // reports the same case the same way.
            let (Some(name), Some(dir)) =
                (b.path.file_name().and_then(|n| n.to_str()), b.path.parent())
            else {
                say!(
                    "libra2-launcher2: manage books: skipping {}: it has no usable file name",
                    b.path.display()
                );
                continue;
            };
            self.entries.push(files::Entry {
                name: name.to_string(),
                is_dir: false,
                size: b.size,
                mtime: b.mtime,
            });
            self.dirs.push(dir.to_path_buf());
        }
    }

    /// The folder row `i`'s file lives in.
    fn dir_of(&self, i: usize) -> Option<&std::path::Path> {
        self.dirs.get(i).map(|p| p.as_path())
    }

    /// And its whole path.
    fn path_of(&self, i: usize) -> Option<std::path::PathBuf> {
        Some(self.dirs.get(i)?.join(&self.entries.get(i)?.name))
    }
}

/// Push Manage books' state at the UI.
///
/// The app list comes in because one column of every row depends on it: a file
/// is drawn with the book glyph when an installed app has said in its manifest
/// that it opens that extension, and with a plain page when nothing does. That
/// is the same `opens=` declaration a tap on the row is routed by, so the
/// glyph cannot promise something the tap will not deliver. Every row here is
/// a book the library carries, so in practice every row is claimed - and it is
/// still asked rather than assumed, because a reader who uninstalls the app
/// that opened a format must see the row change.
fn publish_manage(ui: &MainWindow, lib: &Manage, apps: &[InstalledApp]) {
    let rows: Vec<FileEntry> = lib
        .entries
        .iter()
        .map(|e| {
            // The right-hand column, and it is the type and the size rather
            // than the size and the date it used to be. Stock's rows carry
            // "EPUB . 5.1 MB" hard against the right margin and show no date
            // at all (IMG_2527): the type is what tells a reader whether
            // anything on the device will open the row, which is the question
            // a file list is asked. The date is still in the listing and can
            // come back on a detail sheet.
            //
            // U+00B7 MIDDLE DOT, which ui/app.slint declares so the software
            // renderer has a glyph for it. See the glyph coverage block there,
            // and the test in this file that holds the two together.
            let meta = e.right_column(MID_DOT);
            FileEntry {
                name: e.name.clone().into(),
                is_dir: e.is_dir,
                meta: meta.into(),
                claimed: !e.is_dir && apps::claimant(apps, &e.ext()).is_some(),
            }
        })
        .collect();
    let count = rows.len();
    ui.set_manage_entries(slint::ModelRc::new(slint::VecModel::from(rows)));
    ui.set_manage_mounted(lib.mounted);
    ui.set_manage_notice(lib.notice.clone().into());
    // THE PAGE COUNT IS RUST'S, and the rows-per-page it divides by is the
    // .slint's own (round 26). The screen used to work its own total out and
    // nothing else knew it; a vertical swipe pages this list now, and the loop
    // that reads the gesture has to know how many pages there are. Two answers
    // to that would eventually be two different answers, so there is one, and
    // the number of rows a page holds still comes from the file that draws
    // them.
    let per = ui.get_manage_rows_per_page().max(1) as usize;
    let pages = library::pages(count, per);
    ui.set_manage_pages(pages as i32);
    if ui.get_manage_page() as usize >= pages {
        ui.set_manage_page(pages as i32 - 1);
    }
}

// ------------------------------------------------------ My Library (round 23)
//
// The screen the ruling of 4 September is about: "We did not do My Library -
// it's not on par with My Books from Stock (do not change My Library to read
// My Books)". So the name is unchanged and everything else is stock's.
//
// `libra2-launcher/src/library.rs` decides what is on a row and where a menu goes,
// `libra2-launcher/src/index.rs` is what the launcher knows about the card, `libra2-launcher/src/scan.rs` is
// how it comes to know it, and this is the state a finger changes. Nothing
// below computes an order or a position of its own.

/// What is open under a tab: one author's books, one series', one shelf's.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Open {
    Author(String),
    Series(String),
    Collection(String),
}

impl Open {
    fn name(&self) -> &str {
        match self {
            Open::Author(n) | Open::Series(n) | Open::Collection(n) => n,
        }
    }
}

/// Which menu is up, and what it is about.
///
/// One value rather than five flags, for the reason `open-card` is one string:
/// two menus at once is a state nothing should be able to reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    None,
    Filter,
    Sort,
    Overflow,
    /// A book's own, by index into the rows on the glass.
    Book(usize),
    /// A shelf's own, by the same index.
    Collection(usize),
}

/// One row on the glass, so that a tap by index means something.
#[derive(Clone, Debug)]
enum Shown {
    Book(library::Book),
    /// An author, a series or a collection, by name.
    Name(String),
}

/// The details sheet, while it is up.
struct Details {
    book: library::Book,
    /// "synopsis" or "details".
    pane: String,
    synopsis: String,
}

/// The Add books sheet, while it is up.
///
/// `want` is what the shelf WOULD hold if Save were pressed, which is what
/// makes the `Adding: 2   Removing: 0` line at its foot true before anything
/// has been written.
struct Adding {
    collection: String,
    page: usize,
    want: Vec<PathBuf>,
}

/// My Library, and everything a finger can change about it.
struct Shelf {
    /// The index's own directory on the card, or none with no card.
    dir: Option<PathBuf>,
    mounted: bool,
    scanner: scan::Scanner,
    collections: collections::Collections,
    /// Every book, rebuilt whenever the index or the reader's records change.
    books: Vec<library::Book>,
    tab: library::Tab,
    view: library::View,
    filter: library::Filter,
    sort: library::Sort,
    name_sort: library::NameSort,
    coll_sort: collections::Sort,
    open: Option<Open>,
    page: usize,
    notice: String,
    menu: Menu,
    details: Option<Details>,
    adding: Option<Adding>,
    /// What is on the glass right now, in the order it is drawn.
    shown: Vec<Shown>,
    /// THE LAUNCHER'S ONE DECODED-IMAGE CACHE (round 38), shared with Home's
    /// row rather than a map of this screen's own.
    ///
    /// It used to be a `HashMap<u32, slint::Image>` here, filled as a reader
    /// paged through the cover view and emptied only when the card went away.
    /// A page of eight covers is 700 kilobytes of PGM and a reader does page
    /// back and forth, so keeping them was right; what was wrong was that
    /// NOTHING BOUNDED IT. Three hundred books paged through is three hundred
    /// widened plates, which is 78 MB on a device with 509. `imgcache::BOUND`
    /// is the bound and carries its own derivation.
    plates: Rc<RefCell<imgcache::Cache<slint::Image>>>,
    /// The book a Remove confirmation is open for.
    pending_remove: Option<PathBuf>,
    /// What the card looked like when this shelf last WALKED it (round 38).
    ///
    /// `None` is a shelf that has never walked one, or one whose last look
    /// found no card, and both mean the same thing to `library::on_open`: the
    /// next open walks.
    walked: Option<share::Stamp>,
    /// Has anything written a reading record since this shelf last read them
    /// (round 38 item 4)?
    ///
    /// True means "read them again". It is raised by everything that can move
    /// a record - the way back from an app most of all, because the way back
    /// from a BOOK is the whole reason a percentage moves, and by Home's own
    /// menu, which marks a book finished and takes one off the row - and it is
    /// the difference between a My Library that reads every reading record on
    /// a class 4 card every time it is opened and one that reads them when
    /// something has happened.
    ///
    /// A CELL SHARED WITH HOME rather than a field, because the two screens
    /// that write these records are not the two screens that draw them: Home's
    /// long-press menu is wired before this shelf exists, and it must be able
    /// to say what it has done.
    ///
    /// A STAMP WOULD HAVE BEEN WRONG HERE and it is worth saying why, because
    /// the card next door has one. The records live in the machinery
    /// directory, which `share::stamp` skips by construction, and a stamp of
    /// their own would have to be a count and a newest time - which two parks
    /// inside one of vfat's two-second granules can leave unchanged. So what
    /// invalidates this is not a measurement of the files, it is the launcher
    /// knowing that something has run which could have written them.
    records: Rc<Cell<bool>>,
    boot_pending: Rc<Cell<bool>>,
}

impl Shelf {
    fn new(
        dir: Option<PathBuf>,
        scanner: scan::Scanner,
        view: library::View,
        plates: Rc<RefCell<imgcache::Cache<slint::Image>>>,
        records: Rc<Cell<bool>>,
        boot_pending: Rc<Cell<bool>>,
    ) -> Shelf {
        let collections = match &dir {
            Some(d) => collections::Collections::load(d),
            None => collections::Collections::default(),
        };
        Shelf {
            dir,
            mounted: false,
            scanner,
            collections,
            books: Vec::new(),
            tab: library::Tab::Books,
            view,
            filter: library::Filter::All,
            sort: library::Sort::Recent,
            name_sort: library::NameSort::LastName,
            coll_sort: collections::Sort::Name,
            open: None,
            page: 0,
            notice: String::new(),
            menu: Menu::None,
            details: None,
            adding: None,
            shown: Vec::new(),
            plates,
            pending_remove: None,
            walked: None,
            records,
            boot_pending,
        }
    }

    /// Walk the card again and rebuild what the screen shows from it.
    ///
    /// It runs at the two moments `Manage::rescan` runs at - on arrival, and
    /// on the way back from an app - and never in the draw loop. The scan
    /// itself is not done here: this only says what there is to scan.
    fn rescan(&mut self, data: Option<&Path>) {
        self.mounted = card_is_mounted();
        if !self.mounted {
            self.books.clear();
            self.plates.borrow_mut().clear();
            self.shown.clear();
            // A shelf with no card has walked nothing and holds no records, so
            // the card coming back walks rather than trusting either.
            self.walked = None;
            self.records.set(true);
            return;
        }
        if self.boot_pending.get() { self.rebuild(data); return; }
        // WHAT THE CARD LOOKED LIKE AT THIS WALK (round 38), so the next open
        // of My Library can ask whether it still looks like that. A handful of
        // `readdir` calls beside a walk that stats every book on the card.
        self.walked = Some(share::stamp(Path::new(sysfs::BOOKS_MOUNT), prefs::MACHINERY));
        let on_card =
            files::walk_books(Path::new(sysfs::BOOKS_MOUNT), prefs::MACHINERY);
        // A book that has left the card leaves every shelf with it, so a
        // collection can never fill with paths to books that went away.
        if self.collections.prune(&on_card) > 0 {
            self.save_collections();
        }
        self.scanner.refresh(on_card);
        self.rebuild(data);
    }

    /// The way back from an app, where the card has very likely not moved
    /// (round 37).
    ///
    /// `moved` is round 28's own answer, taken by `refresh_books` a moment
    /// earlier: did anything on the card change while the app had the panel?
    /// On the way back from a BOOK the answer is no - the reader writes its
    /// records into the machinery directory, which the stamp skips - and the
    /// walk of every book on the card is skipped with it.
    ///
    /// WHAT IS NOT SKIPPED is the rebuild. The reader has just written a new
    /// page and may have marked the book finished, and those are exactly what
    /// My Library draws beside a title, so the list is built again out of the
    /// index that is already in memory.
    fn rescan_or_reread(&mut self, data: Option<&Path>, moved: bool) {
        if moved || !self.mounted || !card_is_mounted() {
            self.rescan(data);
            return;
        }
        self.scanner.refresh_reader_plates();
        self.rebuild(data);
    }

    /// Rebuild the book list out of the index and the reader's own records.
    ///
    /// The records are READ HERE and remembered, which is round 38's half of
    /// it: every caller of this is a moment when something could have changed
    /// them, and `Shelf::opened` is the one that asks whether anything has.
    fn rebuild(&mut self, data: Option<&Path>) {
        let read = match data {
            Some(d) => recents::list(d, cache_dir(), 0),
            None => Vec::new(),
        };
        self.books = library::build(&self.scanner.index, &read);
        self.records.set(false);
    }

    /// Something that could have written a reading record has run, so the
    /// next open reads them again (round 38).
    fn records_may_have_moved(&mut self) {
        self.records.set(true);
    }

    /// My Library has been opened (round 38 item 4).
    ///
    /// `library::on_open` is the rule and carries the argument for all three
    /// of its answers. What is here is the two measurements it needs: whether
    /// the card has moved since this shelf last walked it, and whether the
    /// reader's records are in hand.
    ///
    /// Before this round every arrival walked every book on the card and read
    /// every reading record on it, whether or not either had changed.
    fn opened(&mut self, data: Option<&Path>) {
        if self.boot_pending.get() { self.rescan(data); return; }
        let here = card_is_mounted();
        let now = if here {
            Some(share::stamp(Path::new(sysfs::BOOKS_MOUNT), prefs::MACHINERY))
        } else {
            None
        };
        let moved = share::moved(self.walked.as_ref(), now.as_ref());
        match library::on_open(self.mounted && here, moved, !self.records.get()) {
            library::Open::Walk => self.rescan(data),
            library::Open::Reread => {
                self.scanner.refresh_reader_plates();
                self.rebuild(data);
            }
            library::Open::Nothing => {}
        }
    }

    fn save_collections(&mut self) {
        let Some(dir) = &self.dir else { return };
        if let Err(e) = self.collections.save(dir) {
            say!("libra2-launcher2: library: {e}");
            self.notice = "The card would not take that change.".to_string();
        }
    }

    /// The books this tab and this filter and this sort are showing, before
    /// they are cut into pages.
    fn listing(&self) -> Vec<Shown> {
        match (&self.open, self.tab) {
            (Some(Open::Author(name)), _) => library::by_author(&self.books, name)
                .into_iter()
                .map(Shown::Book)
                .collect(),
            (Some(Open::Series(name)), _) => library::in_series(&self.books, name)
                .into_iter()
                .map(Shown::Book)
                .collect(),
            (Some(Open::Collection(name)), _) => {
                let paths = self
                    .collections
                    .get(name)
                    .map(|c| c.books.clone())
                    .unwrap_or_default();
                library::in_collection(&self.books, &paths)
                    .into_iter()
                    .map(Shown::Book)
                    .collect()
            }
            (None, library::Tab::Books) => {
                library::arrange(&self.books, self.filter, self.sort)
                    .into_iter()
                    .map(Shown::Book)
                    .collect()
            }
            (None, library::Tab::Authors) => library::authors(&self.books, self.name_sort)
                .into_iter()
                .map(|g| Shown::Name(g.name))
                .collect(),
            (None, library::Tab::Series) => library::series(&self.books)
                .into_iter()
                .map(|g| Shown::Name(g.name))
                .collect(),
            (None, library::Tab::Collections) => self
                .collections
                .sorted(self.coll_sort)
                .into_iter()
                .map(|c| Shown::Name(c.name.clone()))
                .collect(),
        }
    }

    /// How many rows fit on a page of what is currently on the glass.
    fn per_page(&self) -> usize {
        if self.open.is_some() {
            return library::LIST_ROWS;
        }
        match (self.tab, self.view) {
            (library::Tab::Books, library::View::Cover) => library::GRID_TILES,
            (library::Tab::Books, library::View::List) => library::LIST_ROWS,
            _ => library::NAME_ROWS,
        }
    }

    /// The count under a name row: books by that author, in that series, on
    /// that shelf.
    fn count_for(&self, name: &str) -> usize {
        match (self.open.is_some(), self.tab) {
            (false, library::Tab::Authors) => library::by_author(&self.books, name).len(),
            (false, library::Tab::Series) => library::in_series(&self.books, name).len(),
            (false, library::Tab::Collections) => {
                let paths =
                    self.collections.get(name).map(|c| c.books.clone()).unwrap_or_default();
                library::in_collection(&self.books, &paths).len()
            }
            _ => 0,
        }
    }

    /// This book's plate, read off the card and widened at most once.
    ///
    /// ROUND 38 PUT THE KEY ON THE FILE rather than on the plate's number, and
    /// that is not tidiness: a numbered plate was REUSED. `Index::free_plate`
    /// handed the lowest number nothing was using to the next book that wanted
    /// one, so `0007.pgm` after a Remove and a rescan was a different book's
    /// cover under the same name, and a map keyed by 7 would have drawn the
    /// old jacket beside the new title until the card went away.
    ///
    /// ROUND 66 TOOK THE NUMBER AWAY ALTOGETHER: the file is named after the
    /// book, so it is asked for by book. The key stays on the file, because a
    /// plate a reader has just improved is a new file under an old name and the
    /// cache has to see that.
    fn plate(&mut self, book: &Path) -> Option<slint::Image> {
        let dir = self.dir.clone()?;
        let path = index::plate_path(&dir, book);
        let key = imgcache::Key::of(&path)?;
        self.plates.borrow_mut().get_or_insert(key, || {
            let bytes = match std::fs::read(&path) {
                Ok(b) => b,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
                Err(e) => {
                    say!("libra2-launcher2: library: cannot read {}: {e}", path.display());
                    return None;
                }
            };
            match face::read_pgm(&bytes) {
                Ok(g) => Some(face::image(&g)),
                Err(e) => {
                    say!(
                        "libra2-launcher2: library: {} is not a picture this can read: {e}",
                        path.display()
                    );
                    None
                }
            }
        })
    }

    fn sized_plate(&mut self, book: &Path, w: f32, h: f32, contain: bool) -> Option<slint::Image> {
        let path = artwork::path(&cache_dir().join("home-art"), book).filter(|p| p.is_file())
            .unwrap_or(index::plate_path(self.dir.as_ref()?, book));
        cover_render::image(&path, w, h, contain, &mut self.plates.borrow_mut())
    }

    /// The rows of whichever menu is open, and where the box goes.
    ///
    /// `chips` is where the two chips in the filter row actually are, read off
    /// the window that has just been told what they say (round 26): both hug
    /// their words now, so the column a menu drops under is a measurement and
    /// not a constant.
    fn menu_model(
        &self,
        chips: library::Chips,
    ) -> Option<(Vec<MenuRow>, bool, library::Placement)> {
        match self.menu {
            Menu::None => None,
            Menu::Filter => {
                let counts = library::counts(&self.books);
                let rows = library::Filter::ALL
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        library::menu_row(f.label(), &counts[i].to_string(), *f == self.filter)
                    })
                    .collect();
                Some((
                    rows,
                    true,
                    library::drop_at(
                        library::EDGE,
                        chips.mid(false).0,
                        library::MENU_W_COUNT,
                        false,
                    ),
                ))
            }
            Menu::Sort => {
                let (labels, current): (Vec<String>, usize) = match self.tab {
                    library::Tab::Books => (
                        library::Sort::ALL.iter().map(|s| s.label().to_string()).collect(),
                        library::Sort::ALL.iter().position(|s| *s == self.sort).unwrap_or(0),
                    ),
                    library::Tab::Authors => (
                        library::NameSort::ALL.iter().map(|s| s.label().to_string()).collect(),
                        library::NameSort::ALL
                            .iter()
                            .position(|s| *s == self.name_sort)
                            .unwrap_or(0),
                    ),
                    _ => (
                        collections::Sort::ALL.iter().map(|s| s.label().to_string()).collect(),
                        collections::Sort::ALL
                            .iter()
                            .position(|s| *s == self.coll_sort)
                            .unwrap_or(0),
                    ),
                };
                let rows: Vec<MenuRow> = labels
                    .iter()
                    .enumerate()
                    .map(|(i, l)| library::menu_row(l, "", i == current))
                    .collect();
                // The Sort chip sits on the edge when there is no Filter chip
                // beside it, which is every tab but Books - and that is
                // `chips.sort_x`'s own answer, because the window works it out
                // of the same empty Filter string this screen is drawn with.
                Some((
                    rows,
                    true,
                    library::drop_at(
                        chips.sort_x,
                        chips.mid(true).0,
                        library::MENU_W,
                        false,
                    ),
                ))
            }
            Menu::Overflow => {
                let rows: Vec<MenuRow> = library::overflow(self.view)
                    .into_iter()
                    .map(|l| library::menu_row(&l, "", false))
                    .collect();
                Some((
                    rows,
                    false,
                    library::drop_at(
                        library::EDGE_RIGHT - library::MENU_W_WIDE,
                        library::OVER_X + library::DOTS_HALF,
                        library::MENU_W_WIDE,
                        true,
                    ),
                ))
            }
            Menu::Book(i) => {
                let rows: Vec<MenuRow> = library::BOOK_MENU
                    .iter()
                    .map(|l| library::menu_row(l, "", false))
                    .collect();
                let (ax, ay) = self.anchor_of(i);
                Some((rows, false, library::menu_at(ax, ay, library::BOOK_MENU.len(), library::MENU_W)))
            }
            Menu::Collection(i) => {
                let rows: Vec<MenuRow> = library::COLLECTION_MENU
                    .iter()
                    .map(|l| library::menu_row(l, "", false))
                    .collect();
                let (ax, ay) = library::name_row_dots(i);
                Some((
                    rows,
                    false,
                    library::menu_at(ax, ay, library::COLLECTION_MENU.len(), library::MENU_W),
                ))
            }
        }
    }

    /// Where row `i`'s ellipsis is, which is what a menu about it points at.
    fn anchor_of(&self, i: usize) -> (f32, f32) {
        if self.open.is_none()
            && self.tab == library::Tab::Books
            && self.view == library::View::Cover
        {
            library::tile_dots(i)
        } else {
            library::list_row_dots(i)
        }
    }
}

/// Put My Library on the glass.
///
/// EVERY WORD IS COMPOSED IN RUST, which is the rule this UI is built on: the
/// state line, the format line, the counts, the empty-state sentences and the
/// menu rows are all made here or in `libra2-launcher/src/library.rs` and handed over
/// finished.
fn publish_shelf(ui: &MainWindow, shelf: &mut Shelf) {
    ui.set_library_view_covers(shelf.view == library::View::Cover);
    let all = shelf.listing();
    let per = shelf.per_page();
    let pages = library::pages(all.len(), per);
    let page = shelf.page.min(pages - 1);
    shelf.page = page;
    let cut: Vec<Shown> = library::page_of(&all, page, per).to_vec();

    let rows: Vec<LibraryRow> = cut
        .iter()
        .map(|s| match s {
            Shown::Book(b) => {
                let cover = if b.thumb { shelf.plate(&b.path) } else { None };
                let mut row = library::book_row(b, cover, MID_DOT);
                let grid = shelf.view == library::View::Cover && shelf.open.is_none();
                let (w, h) = library::cover_box(row.cover_w, grid);
                if let Some(image) = shelf.sized_plate(&b.path, w, h, !grid) { row.cover = image; row.has_cover = true; }
                row
            }
            Shown::Name(name) => library::name_row(name, shelf.count_for(name)),
        })
        .collect();
    shelf.shown = cut;

    ui.set_library_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
    let tabs: Vec<slint::SharedString> =
        library::Tab::ALL.iter().map(|t| t.label().into()).collect();
    ui.set_library_tabs(slint::ModelRc::new(slint::VecModel::from(tabs)));
    ui.set_library_tab(
        library::Tab::ALL.iter().position(|t| *t == shelf.tab).unwrap_or(0) as i32,
    );
    ui.set_library_cover(shelf.view == library::View::Cover && shelf.open.is_none());
    ui.set_library_mounted(shelf.mounted);
    ui.set_library_heading(shelf.open.as_ref().map(|o| o.name()).unwrap_or("").into());
    // Which chips this tab has. The Books tab has both; Authors and
    // Collections have a sort of their own; Series has neither, because
    // stock's Series tab offers neither and a menu with one row in it would be
    // a control that does nothing.
    let (filter, sort) = if shelf.open.is_some() {
        (String::new(), String::new())
    } else {
        match shelf.tab {
            library::Tab::Books => {
                (shelf.filter.label().to_string(), shelf.sort.label().to_string())
            }
            library::Tab::Authors => (String::new(), shelf.name_sort.label().to_string()),
            library::Tab::Series => (String::new(), String::new()),
            library::Tab::Collections => {
                (String::new(), shelf.coll_sort.label().to_string())
            }
        }
    };
    ui.set_library_filter(filter.into());
    ui.set_library_sort(sort.into());
    // ROUND 55: WHILE THE WORDS ARE BEING READ, and only when the screen has
    // nothing else to say. A fault is what a reader has just asked for an
    // answer about; a progress count is what the device is doing on its own,
    // and it must never stand over the other.
    let notice = if shelf.notice.is_empty() {
        match shelf.scanner.indexing() {
            Some((done, total)) => library::indexing_line(done, total),
            None => String::new(),
        }
    } else {
        shelf.notice.clone()
    };
    ui.set_library_notice(notice.into());
    let empty = all.is_empty();
    ui.set_library_empty_head(
        if empty && shelf.open.is_none() { library::empty_heading(shelf.tab) } else { "" }.into(),
    );
    ui.set_library_empty_line(
        if empty {
            if shelf.open.is_some() {
                collections::EMPTY_SENTENCE
            } else {
                library::empty_sentence(shelf.tab)
            }
        } else {
            ""
        }
        .into(),
    );
    // Stock answers an empty collection with a button rather than a sentence
    // alone (screen_005), and it is the only empty state that has anything to
    // offer: an author with no books cannot exist.
    ui.set_library_add_button(
        empty && matches!(shelf.open, Some(Open::Collection(_))),
    );
    ui.set_library_page(page as i32);
    ui.set_library_pages(pages as i32);

    // AFTER the two chips have been told what they say, and it has to be:
    // each chip's box is the width of its own words, so the numbers this reads
    // are the numbers the row is about to be drawn with.
    match shelf.menu_model(library::Chips::of(ui)) {
        Some((rows, ticks, at)) => {
            ui.set_library_menu(
                match shelf.menu {
                    Menu::Filter => "filter",
                    Menu::Sort => "sort",
                    Menu::Overflow => "over",
                    Menu::Book(_) => "book",
                    Menu::Collection(_) => "collection",
                    Menu::None => "",
                }
                .into(),
            );
            ui.set_library_menu_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
            ui.set_library_menu_ticks(ticks);
            ui.set_library_menu_x(at.x);
            ui.set_library_menu_y(at.y);
            ui.set_library_menu_w(at.w);
            ui.set_library_menu_notch(at.notch);
            ui.set_library_menu_notch_at(at.notch_at);
        }
        None => {
            ui.set_library_menu("".into());
            ui.set_library_menu_rows(slint::ModelRc::new(slint::VecModel::<MenuRow>::from(
                Vec::new(),
            )));
        }
    }

    match shelf.details.as_ref().map(|d| (d.book.clone(), d.pane.clone(), d.synopsis.clone())) {
        Some((book, pane, synopsis)) => {
            let cover = if book.thumb { shelf.sized_plate(&book.path, 285.0, 377.0, true) } else { None };
            let names = shelf.collections.holding(&book.path);
            let rows = library::details_rows(&book, &names);
            ui.set_library_details(book.title.clone().into());
            ui.set_library_details_author(book.author.clone().into());
            ui.set_library_details_has_cover(cover.is_some());
            ui.set_library_details_cover(cover.unwrap_or_default());
            ui.set_library_details_pane(pane.into());
            ui.set_library_details_synopsis(synopsis.into());
            let labels: Vec<slint::SharedString> =
                rows.iter().map(|(k, _)| k.clone().into()).collect();
            let values: Vec<slint::SharedString> =
                rows.iter().map(|(_, v)| v.clone().into()).collect();
            ui.set_library_details_labels(slint::ModelRc::new(slint::VecModel::from(labels)));
            ui.set_library_details_values(slint::ModelRc::new(slint::VecModel::from(values)));
        }
        None => ui.set_library_details("".into()),
    }

    match &shelf.adding {
        Some(a) => {
            let all = library::arrange(&shelf.books, library::Filter::All, shelf.sort);
            let pages = library::pages(all.len(), library::ADD_ROWS);
            let page = a.page.min(pages - 1);
            let cut = library::page_of(&all, page, library::ADD_ROWS);
            let rows: Vec<LibraryRow> = cut
                .iter()
                .map(|b| LibraryRow {
                    title: b.title.clone().into(),
                    sub: b.author.clone().into(),
                    state: "".into(),
                    meta: "".into(),
                    cover: slint::Image::default(),
                    has_cover: false,
                    // The Add books sheet is a LIST with no plate on it, so
                    // this is the grid plate's own width rather than a zero.
                    cover_w: library::COVER_W,
                    is_book: true,
                    ticked: a.want.contains(&b.path),
                })
                .collect();
            let held = shelf
                .collections
                .get(&a.collection)
                .map(|c| c.books.clone())
                .unwrap_or_default();
            let adding = a.want.iter().filter(|p| !held.contains(p)).count();
            let removing = held.iter().filter(|p| !a.want.contains(p)).count();
            ui.set_library_add_to(a.collection.clone().into());
            ui.set_library_add_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
            ui.set_library_add_counts(library::adding_line(adding, removing).into());
            ui.set_library_add_page(page as i32);
            ui.set_library_add_pages(pages as i32);
        }
        None => ui.set_library_add_to("".into()),
    }
}

// ---------------------------------------------------------------- the board

/// The word on the commit key, and on the sheet's own button.
///
/// Stock's is "Go", because stock's keyboard is nearly always a search box
/// (IMG_2525, IMG_2497). Ours says what it will do, which is the house rule
/// about copy rather than a departure from parity: parity is about where a
/// control sits and how it is drawn, not about borrowing a word that means
/// something else here. libra2-ui/src/keyboard.rs takes it as a parameter, so the next
/// consumer says its own.
const RENAME_COMMIT: &str = "Rename";

/// The same key, on the Weather page's place sheet. It searches rather than
/// commits, so it says so; libra2-ui/src/keyboard.rs takes the word as a parameter for
/// exactly this.
const PLACE_COMMIT: &str = "Search";

/// And on the Wi Fi network login page, where stock's own commit key reads
/// "Join" (IMG_2649).
const WIFI_COMMIT: &str = "Join";
/// And on the search page, which is stock's own word for it (IMG_2525).
const SEARCH_COMMIT: &str = "Go";

/// What My Library is renaming, captured at the moment the sheet was raised.
struct Renaming {
    /// The identity the row had when the screen was drawn.
    ///
    /// The same guard the delete path takes, and it is here for the same
    /// reason: this panel holds its last frame with no power behind it, so the
    /// listing under the sheet can be minutes old, and the card can be written
    /// over USB while the reader is typing. files::rename refuses if this does
    /// not still match.
    id: files::FileId,
    from: String,
    is_dir: bool,
    /// The folder the file is in. Manage books is a FLAT list of books out of
    /// every folder on the card (round 26), so the sheet cannot assume one
    /// directory for the screen the way the folder browser could.
    dir: std::path::PathBuf,
}

// ------------------------------------------------------------------ weather

/// Everything the weather cell owns while the launcher runs.
///
/// Two child processes at most, and never at the same moment for the same
/// reason: each is one run of `/usr/sbin/libra2-weather`, which fetches with
/// curl and exits. They are held rather than forgotten so the loop can reap
/// them; a spawned child nobody waits for becomes a zombie, and a launcher
/// that runs for weeks would collect one per half hour.
///
/// NEITHER IS WAITED FOR IN A CALLBACK. curl against a DNS lookup on a
/// half-associated radio can sit for its whole timeout, and a callback runs
/// inside Slint's event dispatch, which is the middle of a frame. So a tap
/// starts the child and the loop picks up the result, which is the same rule
/// the launch path, the key flow and the sysfs writes already follow.
struct Weather {
    store: weather::Store,
    /// A running geocoder, while a search is in flight.
    search: Option<std::process::Child>,
    /// A running forecast fetch, after a place has just been chosen. The
    /// crontab would get there within the half hour; a reader who has just
    /// picked their town should not have to wait for it.
    fetch: Option<std::process::Child>,
    /// The pick list the last search produced, in the geocoder's own order.
    hits: Vec<weather::Hit>,
    /// One line under the search field: what happened to the last search.
    /// Empty while nothing has been asked.
    notice: String,
}

impl Weather {
    fn new() -> Self {
        Weather {
            store: weather::Store::at(weather::STATE_DIR),
            search: None,
            fetch: None,
            hits: Vec::new(),
            notice: String::new(),
        }
    }

    /// Start one run of the fetcher. Loud on failure, and never fatal: the
    /// launcher draws perfectly well with no weather in it.
    fn spawn(&self, args: &[&str]) -> Option<std::process::Child> {
        match std::process::Command::new(weather::FETCHER).args(args).spawn() {
            Ok(child) => {
                say!("libra2-launcher2: weather: {} {}", weather::FETCHER, args.join(" "));
                Some(child)
            }
            Err(e) => {
                say!(
                    "libra2-launcher2: weather: cannot run {} {}: {e}",
                    weather::FETCHER,
                    args.join(" ")
                );
                None
            }
        }
    }
}

/// Push the weather at the UI.
///
/// A wrapper, and a thin one on purpose: the publishing itself lives in
/// libra2-ui/src/weather.rs so that the preview harness calls the SAME function rather
/// than a copy of it. A harness with its own publisher would be showing the
/// owner a screen composed by code the device does not run, which is the
/// fault docs/ and that harness's own header record it committing three times.
fn publish_weather(
    ui: &MainWindow,
    w: &Weather,
    prefs: &prefs::HomePrefs,
    built: Option<i64>,
    stats: &StatsNow,
) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let state = w.store.state(prefs.place.clone(), now);
    weather::publish(
        ui,
        &state,
        prefs.units,
        &w.hits,
        &w.notice,
        now,
        built,
    );
    // AND THE CARD IT LANDS IN. Since round 21 the weather is one of the two
    // cards at the foot of Home and which slot it is in is the reader's, so
    // the two are placed together: `recents::publish_cards` reads the two
    // strings weather::publish has just composed and puts them, and the
    // reading stats, in the order home.conf asks for. The preview harness
    // calls the same pair for the same reason this wrapper exists.
    // ROUND 47: THE STATS CARD IS COMPOSED ONCE A REFRESH AND NOT ONCE A
    // PUBLISH. It is arithmetic on the reader's records, and those records
    // only move when the reader has run - which is a pass through
    // `refresh_books`, and that is where it is composed. A weather reading
    // landing does not change what somebody read this week.
    recents::publish_stats_card(ui, prefs.cards, &stats.card, stats.plate.clone());
}

/// The Reading stats card as it stands, with the picture it draws (round 47).
///
/// TWO THINGS AND NOT ONE because they come from two places: `libra2-launcher/src/stats.rs`
/// composes the words and the bars out of the reading records, and the plate
/// comes out of the launcher's decoded-image cache on p1 - which that module
/// neither has nor should have. See `recents::publish_stats_card`.
///
/// AND THE RECORDS THEY WERE COMPOSED FROM (round 62), because the card
/// FOLLOWS THE CAROUSEL: "when user flips through the Read Books on Home, the
/// widget shows the stats for the focused book". A flip changes exactly one
/// fact - which book the ring is about - and `stats::Facts::focus_on` re-reads
/// that one book's `<sha>.read` and nothing else, so the facts are held here
/// between passes rather than read again from the disk on every finger.
#[derive(Clone, Default)]
struct StatsNow {
    facts: stats::Facts,
    card: stats::Card,
    plate: Option<slint::Image>,
}

// --------------------------------------------------------------------- wi-fi

/// Everything the four Wi-Fi surfaces own while the launcher runs.
///
/// ONE CHILD AT A TIME, and never waited for. Every verb is a run of
/// /usr/sbin/libra2-wifi: a scan sleeps WIFI_SCAN_SECONDS while the card
/// sweeps the band, and a join is allowed WIFI_JOIN_TIMEOUT_SECONDS. Both of
/// those are whole seconds, and a Slint callback runs inside the event
/// dispatch, which is the middle of a frame. So a tap starts a child, the loop
/// reaps it with try_wait, and wifi::Page turns the answer into the next
/// state. The same rule the weather fetcher and the app launch already keep.
///
/// A tap that arrives while a child is out is QUEUED rather than dropped. It
/// is one slot: the reader has one intention at a time, and a scan takes four
/// seconds, which is long enough to tap a row in.
struct Radio {
    page: wifi::Page,
    link_watch: radio_watch::RadioWatch,
    /// The run that is out. Held so the loop can reap it; a spawned child
    /// nobody waits for becomes a zombie, and this launcher runs for weeks.
    child: Option<std::process::Child>,
    /// What to start when that one finishes.
    next: Option<(wifi::Job, Option<String>)>,
    /// Where the helper is. Read once, so a launcher cannot be looking at two
    /// different helpers over its lifetime.
    helper: String,
}

impl Radio {
    fn new() -> Radio {
        Radio {
            page: wifi::Page::new(),
            link_watch: radio_watch::RadioWatch::default(),
            child: None,
            next: None,
            helper: wifi::helper(),
        }
    }

    /// The argument vector for a job. The passphrase is NEVER in it: see
    /// wifi::spawn.
    fn argv(job: &wifi::Job) -> Vec<&str> {
        match job {
            wifi::Job::Switch(true) => vec!["on"],
            wifi::Job::Switch(false) => vec!["off"],
            wifi::Job::Status => vec!["status"],
            wifi::Job::Disconnect => vec!["disconnect"],
            wifi::Job::Scan => vec!["scan"],
            wifi::Job::Join { ssid, .. } => vec!["join", ssid.as_str()],
            wifi::Job::Forget(ssid) => vec!["forget", ssid.as_str()],
            wifi::Job::Known => vec!["known"],
        }
    }

    /// Ask for a job. Started now if nothing is out, queued if something is.
    fn ask(&mut self, job: wifi::Job, passphrase: Option<&str>) {
        if self.child.is_some() {
            if let Some((waiting, _)) = self.next.as_ref() {
                say!(
                    "libra2-launcher2: wi-fi: {waiting:?} was still waiting when {job:?} \
                     was asked for, so it is dropped"
                );
            }
            self.next = Some((job, passphrase.map(str::to_string)));
            return;
        }
        self.start(job, passphrase);
    }

    fn start(&mut self, job: wifi::Job, passphrase: Option<&str>) {
        let argv = Radio::argv(&job);
        match wifi::spawn(&self.helper, &argv, passphrase) {
            Ok(child) => {
                say!("libra2-launcher2: wi-fi: {} {}", self.helper, argv.join(" "));
                self.child = Some(child);
                self.page.began(job);
            }
            Err(e) => {
                // Loud, and never fatal: the launcher draws perfectly well
                // with no radio behind it, and the page has to say what
                // happened rather than sit there looking live.
                say!(
                    "libra2-launcher2: wi-fi: cannot run {} {}: {e}",
                    self.helper,
                    argv.join(" ")
                );
                self.page.began(job);
                self.page.finished(
                    false,
                    "",
                    &format!("there is no {} on this system", self.helper),
                );
            }
        }
    }

    /// Reap whatever is out, if it has finished, and act on it. Returns
    /// whether anything changed, so the caller republishes once.
    ///
    /// try_wait NEVER BLOCKS, which is the whole reason this is in the loop
    /// rather than at the call site. With nothing running it is one Option
    /// check and no syscall at all.
    fn reap(&mut self) -> bool {
        let done = match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(_))) => true,
            Some(Err(e)) => {
                say!("libra2-launcher2: wi-fi: cannot reap the helper: {e}");
                self.child = None;
                self.page.finished(false, "", "the helper could not be waited for");
                return true;
            }
            _ => false,
        };
        if !done {
            return false;
        }
        let child = self.child.take().expect("try_wait said it had exited");
        let (ok, stdout, stderr) = wifi::collect(child);
        if !ok {
            say!("libra2-launcher2: wi-fi: {}", stderr.trim_end());
        }
        // What was running, before finished() takes it.
        let was = self.page.running.clone();
        self.page.finished(ok, &stdout, &stderr);

        // What one answer leads to. Three of them do, and all three are the
        // same shape: the helper has changed something and the page must not
        // guess at the result.
        match (was, ok) {
            // "on" only means wpa_supplicant started. What it then associates
            // with is a second question.
            (Some(wifi::Job::Switch(true)), true) => self.ask(wifi::Job::Status, None),
            // A join succeeded, so the address and the state word are worth
            // having rather than assuming.
            (Some(wifi::Job::Join { .. } | wifi::Job::Disconnect), true) => self.ask(wifi::Job::Status, None),
            // The rest of a Delete, one network at a time: that is the shape
            // of the helper's verb.
            (Some(wifi::Job::Forget(_)), true) => {
                if let Some(next) = self.page.next_forget() {
                    self.ask(wifi::Job::Forget(next), None);
                }
            }
            _ => {}
        }

        if self.child.is_none() {
            if let Some((job, pass)) = self.next.take() {
                self.start(job, pass.as_deref());
            }
        }
        true
    }
}

// ----------------------------------------------------------------- bluetooth

/// Everything the two Bluetooth surfaces own while the launcher runs.
///
/// `Radio`'s shape, deliberately and to the letter: `power on` writes a file on
/// the card and then runs `S47libra2-bluetooth`, which modprobes, copies
/// firmware and starts two daemons. That is whole seconds, and a Slint callback
/// runs inside the event dispatch, which is the middle of a frame. So a tap
/// starts a child, the loop reaps it with `try_wait`, and `bt::Page` turns the
/// answer into the next state.
///
/// It is a SECOND struct rather than a second field on `Radio` because the two
/// radios are two helpers with two lifetimes: a Wi-Fi scan takes four seconds
/// and must not hold a Bluetooth switch behind it, and a Bluetooth module load
/// must not hold a scan.
struct Bluetooth {
    page: bt::Page,
    link_watch: radio_watch::RadioWatch,
    /// The run that is out. Held so the loop can reap it; a spawned child
    /// nobody waits for becomes a zombie, and this launcher runs for weeks.
    child: Option<std::process::Child>,
    /// What to start when that one finishes. One slot: the reader has one
    /// intention at a time.
    next: Option<bt::Job>,
    /// Where the helper is. Read once, so a launcher cannot be looking at two
    /// different helpers over its lifetime.
    helper: String,
}

impl Bluetooth {
    fn new() -> Bluetooth {
        Bluetooth {
            page: bt::Page::new(),
            link_watch: radio_watch::RadioWatch::default(),
            child: None,
            next: None,
            helper: bt::helper(),
        }
    }

    /// Ask for a job. Started now if nothing is out, queued if something is.
    ///
    /// AND A JOB THE READER ASKED FOR DOES NOT WAIT BEHIND A SCAN (round
    /// 15c-2). A cycle is eight seconds, so a tap used to sit there for up to
    /// eight of them before anything happened, and on the bench the scan that
    /// was in the way went on toggling discovery underneath the pairing that
    /// followed it. So the scan is stopped: `cut_scan` marks its answer as
    /// nobody's, `bt::stop` signals its process group, and the pair starts on
    /// the next pass of the loop when the child has been reaped.
    fn ask(&mut self, job: bt::Job) {
        if self.child.is_some() {
            if job.asked_for() && self.page.cut_scan() {
                if let Some(child) = self.child.as_mut() {
                    bt::stop(child);
                }
            }
            if let Some(waiting) = &self.next {
                say!(
                    "libra2-launcher2: bluetooth: {waiting:?} was still waiting when {job:?} \
                     was asked for, so it is dropped"
                );
            }
            self.next = Some(job);
            return;
        }
        self.start(job);
    }

    fn start(&mut self, job: bt::Job) {
        let argv = job.argv();
        match bt::spawn(&self.helper, &job) {
            Ok(child) => {
                // Not logged for the scan loop, which would otherwise write a
                // line every eight seconds for as long as somebody sat on the
                // page. The jobs a reader asked for are still logged, and so is
                // every refusal.
                if job.asked_for() {
                    say!(
                        "libra2-launcher2: bluetooth: {} {}",
                        self.helper,
                        argv.join(" ")
                    );
                }
                self.child = Some(child);
                self.page.began(job);
            }
            Err(e) => {
                // Loud, and never fatal: the launcher draws perfectly well with
                // no radio behind it, and the page has to say what happened
                // rather than sit there looking live.
                say!(
                    "libra2-launcher2: bluetooth: cannot run {} {}: {e}",
                    self.helper,
                    argv.join(" ")
                );
                self.page.absent(&self.helper);
            }
        }
    }

    /// Reap whatever is out, if it has finished, and act on it. Returns whether
    /// anything changed, so the caller republishes once.
    fn reap(&mut self) -> bool {
        let done = match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(_))) => true,
            Some(Err(e)) => {
                say!("libra2-launcher2: bluetooth: cannot reap the helper: {e}");
                self.child = None;
                self.page.finished(false, "", "the helper could not be waited for");
                return true;
            }
            _ => false,
        };
        if !done {
            if let (Some(child), Some(bt::Job::Pair(address))) = (&self.child, &self.page.running) {
                let path = format!("/run/libra2-bt-pair-{}", child.id());
                if let Ok(contents) = std::fs::read_to_string(path) {
                    if let Some(message) = bt::pairing_message(&contents, address) {
                        if self.page.notice != message {
                            self.page.notice = message;
                            return true;
                        }
                    }
                }
            }
            return false;
        }
        let child = self.child.take().expect("try_wait said it had exited");
        // A scan this launcher killed comes back non-zero with nothing to say,
        // and logging that as a Bluetooth failure would be the launcher
        // reporting its own signal as a fault of the radio's.
        let cut = self.page.scan_was_cut();
        let (ok, stdout, stderr) = bt::collect(child);
        if !ok && !cut {
            say!("libra2-launcher2: bluetooth: {}", stderr.trim_end());
        }
        self.page.finished(ok, &stdout, &stderr);

        // WHAT RUNS NEXT IS THE PAGE'S DECISION, not this runner's. It used to
        // be one line here - a `status` after a `power`, because a `power` that
        // worked says only that the init script ran - and round 15c gave the
        // same slot three more jobs: the rest of a pairing chain, the `paired`
        // listing after a device joined or left it, and another scan cycle for
        // as long as the page is open with the radio up. Every one of those is
        // a rule about state, so all four live in bt::Page::next_job where a
        // test can walk them, and this runner stays what it is: one child at a
        // time, one slot queued behind it.
        //
        // A job the READER asked for while this one was out wins: it is in
        // `next` already, and the page's own follow-on waits for the pass after.
        if self.child.is_none() {
            if let Some(job) = self.next.take() {
                self.start(job);
            } else if let Some(job) = self.page.next_job() {
                self.start(job);
            }
        }
        true
    }

    /// Start whatever the page wants started, with nothing out.
    ///
    /// The scan loop's own way in. `reap` covers the ordinary case - one answer
    /// leads to the next question - and this covers the two moments where
    /// nothing was running at all: the page opening, and a switch coming on
    /// while the reader is standing on it.
    fn poke(&mut self) -> bool {
        if self.child.is_some() {
            return false;
        }
        let Some(job) = self.page.next_job() else { return false };
        self.start(job);
        true
    }
}

// -------------------------------------------------------- the two idle timers

/// The Power page's "Sleep after" and "Power off after" rows, and the one child
/// a change to either of them starts.
///
/// `Bluetooth`'s shape, for `Bluetooth`'s reason: a Slint callback runs inside
/// the event dispatch, which is the middle of a frame, and `libra2-powerd
/// reload` is a fork. It is a shorter shape than the radios', because a reload
/// answers at once and there is nothing to queue behind it - the reader can
/// only be changing one row at a time, and a second change while the first is
/// still out simply starts a second reload after it.
///
/// THE FILE IS READ EVERY TIME THE PAGE OPENS, not once at startup.
/// `power.conf` is the reader's file: they can take the card to a computer,
/// edit it there, bring it back, and open the page, and a launcher showing what
/// it read at boot would be showing them the setting they had just changed away
/// from. It is also re-read immediately before every write, so a tap on one row
/// cannot throw away what a computer put in another line.
struct IdleTimers {
    page: power::Timers,
    /// Where power.conf is. `None` on a device whose card was not mounted when
    /// the launcher started, which is a device where the rows show the
    /// defaults and a choice is refused with a sentence rather than written
    /// somewhere it would not last.
    conf: Option<PathBuf>,
    /// The mount to ask about again before every write, and the table to ask
    /// it in. `prefs::Store::writable`'s question, and it has to be asked here
    /// too: `libra2-usb share` unmounts the card while this launcher runs, and
    /// /mnt/onboard is an ordinary directory on p1 for as long as it is away.
    mount: PathBuf,
    mounts: PathBuf,
    /// The reload that is out. Held so the loop can reap it; a spawned child
    /// nobody waits for becomes a zombie, and this launcher runs for weeks.
    child: Option<std::process::Child>,
    /// The daemon. Read once, so a launcher cannot be looking at two different
    /// ones over its lifetime.
    powerd: String,
    /// Was the page on the glass on the last pass?
    on_page: bool,
}

impl IdleTimers {
    fn new(onboard: &Path, mounts: &Path) -> IdleTimers {
        let table = std::fs::read_to_string(mounts).unwrap_or_default();
        let conf = if sysfs::is_mounted(&table, &onboard.to_string_lossy()) {
            Some(onboard.join(prefs::MACHINERY).join(power::CONF))
        } else {
            say!(
                "libra2-launcher2: power: {} is not mounted, so the two timer rows show \
                 what the device does with no settings file and a choice cannot be saved",
                onboard.display()
            );
            None
        };
        let mut t = IdleTimers {
            page: power::Timers::default(),
            conf,
            mount: onboard.to_path_buf(),
            mounts: mounts.to_path_buf(),
            child: None,
            powerd: power::powerd(),
            on_page: false,
        };
        t.reread();
        t
    }

    /// Read both rows out of the file again.
    fn reread(&mut self) {
        let Some(path) = self.conf.as_ref() else { return };
        let notice = std::mem::take(&mut self.page.notice);
        self.page = power::read_conf(path);
        // The sentence the daemon said about the last change survives a
        // re-read: it is about a change that HAPPENED, and the values it is
        // beside are the values it was said about.
        self.page.notice = notice;
    }

    /// Is the card still here? Asked immediately before every write, for
    /// `prefs::Store::writable`'s reason.
    fn writable(&self) -> bool {
        let table = std::fs::read_to_string(&self.mounts).unwrap_or_default();
        sysfs::is_mounted(&table, &self.mount.to_string_lossy())
    }

    /// A row was chosen. Section 7c's two steps, in order: rewrite the one
    /// line, then tell the daemon.
    ///
    /// NOTHING IS REFUSED FOR ITS VALUE. Every option came out of
    /// `power::Row::options`, the file takes any whole number of minutes, and
    /// the daemon is the thing that validates - it says in the power log what
    /// it now believes, every time it is reloaded. What IS refused is a write
    /// with no card under it, because a file written to /mnt/onboard with p3
    /// away is a file on the partition the next flash destroys.
    fn pick(&mut self, row: power::Row, word: &str) {
        let Some(timer) = power::Timer::from_word(word) else {
            // The page and this module disagree about the list, which is a
            // fault in the pair rather than a state a reader can reach.
            say!(
                "libra2-launcher2: power: the {} chooser handed back {word:?}, which is not \
                 one of its own options - nothing was written",
                row.as_str()
            );
            return;
        };

        let Some(path) = self.conf.as_ref().cloned() else {
            self.page.notice = NO_CARD.to_string();
            return;
        };
        if !self.writable() {
            say!(
                "libra2-launcher2: power: {} is not mounted just now, so {} was not written. \
                 The card is very likely on a computer.",
                self.mount.display(),
                path.display()
            );
            self.page.notice = NO_CARD.to_string();
            return;
        }

        // Read again rather than rewrite what the page opened on. Between the
        // two there may have been a computer.
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                say!(
                    "libra2-launcher2: power: cannot read {}: {e} - nothing was written, \
                     because a file we could not read may still be the reader's",
                    path.display()
                );
                self.page.notice = NOT_SAVED.to_string();
                return;
            }
        };
        let rewritten = power::rewrite(&text, row.key(), timer);

        // Through a temporary file and a rename, which is where this differs
        // from home.conf's straight write (libra2-ui/src/prefs.rs). home.conf is the
        // launcher's own and a half-written one costs a home screen at its
        // defaults; power.conf is the READER'S, comments and other settings and
        // all, and a write that stopped half way through would take those with
        // it. The rename is not atomic on vfat and does not need to be: what
        // this buys is that a failed write leaves the original standing.
        let temp = path.with_extension("conf.new");
        if let Err(e) = std::fs::write(&temp, &rewritten) {
            say!(
                "libra2-launcher2: power: cannot write {}: {e}",
                temp.display()
            );
            self.page.notice = NOT_SAVED.to_string();
            return;
        }
        if let Err(e) = std::fs::rename(&temp, &path) {
            say!(
                "libra2-launcher2: power: cannot put {} in place: {e}",
                path.display()
            );
            let _ = std::fs::remove_file(&temp);
            self.page.notice = NOT_SAVED.to_string();
            return;
        }
        say!(
            "libra2-launcher2: power: {} is now {} in {}",
            row.as_str(),
            timer.conf_value(),
            path.display()
        );
        self.page.set(row, timer);
        self.page.notice.clear();
        self.reload();
    }

    /// Step two: `libra2-powerd reload`, and NOT a restart of the init script.
    /// A restart drops the idle clock and the resume settle window, and on a
    /// device that has just woken that is the difference between a settle
    /// window and none (docs/apps.md section 7c).
    fn reload(&mut self) {
        if let Some(old) = self.child.take() {
            // One at a time. A reload that is still out was about the value
            // this one replaces, so its answer is stale before it arrives.
            let _ = power::collect(old);
        }
        match power::spawn_reload(&self.powerd) {
            Ok(child) => {
                say!("libra2-launcher2: power: {} reload", self.powerd);
                self.child = Some(child);
            }
            Err(e) => {
                // Loud, and never a failed setting: the value is in the file
                // and the daemon reads the file when it starts.
                say!(
                    "libra2-launcher2: power: cannot run {} reload: {e}",
                    self.powerd
                );
                self.page.notice = NOT_TOLD.to_string();
            }
        }
    }

    /// Reap the reload, if it has finished. Returns whether anything changed,
    /// so the caller republishes once.
    fn reap(&mut self) -> bool {
        let done = match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(_))) => true,
            Some(Err(e)) => {
                say!("libra2-launcher2: power: cannot reap the reload: {e}");
                self.child = None;
                self.page.notice = NOT_TOLD.to_string();
                return true;
            }
            _ => false,
        };
        if !done {
            return false;
        }
        let child = self.child.take().expect("try_wait said it had exited");
        let (ok, stderr) = power::collect(child);
        if ok {
            return false;
        }
        // A REFUSAL IS NOT A FAILED SETTING. On this image S45libra2-power is
        // still a stub (DEVIATIONS 172), so there is no daemon to ask and the
        // reload says so; the value has been written and will be read the
        // moment one starts. The daemon's own sentence is what says that, and
        // it goes in front of the reader unedited (docs/apps.md section 7c).
        say!("libra2-launcher2: power: {}", stderr.trim_end());
        self.page.notice = power::reason(&stderr);
        true
    }
}

/// The line when the card is not under the device, so nothing can be written.
///
/// The choice does not stand: the rows go back to what the file says the next
/// time the page opens, and saying so is the difference between a setting and
/// the appearance of one.
const NO_CARD: &str =
    "This could not be saved. The card is very likely on a computer just now.";

/// The line when the card is here but the write did not go through.
/// Deliberately says what is true rather than what went wrong: the reason is in
/// the log, and there is only one thing the reader can do about it.
const NOT_SAVED: &str = "This could not be saved. Try again in a moment.";

/// The line when the value IS in the file and the power manager could not be
/// told about it. Not a failed setting, and the sentence must not read like
/// one: it is read at every start, so the device picks it up either way.
const NOT_TOLD: &str =
    "This is saved. The device will start using it the next time it is switched on.";

// --------------------------------------------------------------------- clock

/// Everything the three time surfaces own while the launcher runs.
///
/// The same shape as `Radio` and for the same reason: setting the clock is two
/// programs, `date` and then `hwclock`, and a Slint callback runs inside the
/// event dispatch. Neither is slow; the rule is that this launcher runs its
/// children one way rather than one way per verb, and the loop reaps every one
/// of them with `try_wait`.
struct Clock {
    page: clock::Page,
    /// The run that is out. Held so the loop can reap it: a spawned child
    /// nobody waits for becomes a zombie, and this launcher runs for weeks.
    child: Option<std::process::Child>,
}

impl Clock {
    fn new(prefs: &prefs::HomePrefs) -> Clock {
        let mut page = clock::Page::new();
        page.chosen = prefs.zone.clone();
        page.twenty_four = prefs.twenty_four;
        say!(
            "libra2-launcher2: clock: {} zones, and this one is on {}",
            page.zones.len(),
            if page.chosen.is_empty() { "UTC" } else { page.chosen.as_str() }
        );
        Clock { page, child: None }
    }

    /// Start one program. Never queued: the only two jobs there are run in a
    /// fixed order, and `Page::next` is where the second one waits.
    fn start(&mut self, job: clock::Job) {
        let (program, args) = clock::argv(&job);
        match clock::spawn(&program, &args) {
            Ok(child) => {
                say!("libra2-launcher2: clock: {program} {}", args.join(" "));
                self.child = Some(child);
                self.page.began(job);
            }
            Err(e) => {
                // Loud, and never fatal. A device with no `date` on it draws
                // perfectly well; what it must not do is sit there looking as
                // if the button worked.
                say!("libra2-launcher2: clock: cannot run {program}: {e}");
                self.page.began(job);
                self.page.finished(false, "", &format!("there is no {program} on this device"));
                self.page.next = None;
            }
        }
    }

    /// Reap whatever is out, if it has finished. Returns whether anything
    /// changed, so the caller republishes once.
    fn reap(&mut self) -> bool {
        let done = match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(_))) => true,
            Some(Err(e)) => {
                say!("libra2-launcher2: clock: cannot reap: {e}");
                self.child = None;
                self.page.finished(false, "", "the program could not be waited for");
                return true;
            }
            _ => false,
        };
        if !done {
            return false;
        }
        let child = self.child.take().expect("try_wait said it had exited");
        // wifi::collect, and not a second copy of it: collecting a child that
        // has already exited is not a Wi-Fi idea, it is four lines that every
        // helper in this launcher needs, and it lives beside the first caller
        // that needed it.
        let (ok, stdout, stderr) = wifi::collect(child);
        if !ok {
            say!("libra2-launcher2: clock: {}", stderr.trim_end());
        }
        self.page.finished(ok, &stdout, &stderr);
        // The RTC write follows the set, in that order and never the other way
        // round: hwclock copies the system clock into the RTC, so a write
        // before the set would copy the wrong time.
        if let Some(next) = self.page.next.take() {
            self.start(next);
        }
        true
    }
}

/// Push the clock state at the UI.
///
/// A wrapper, and a thin one on purpose: the publishing itself lives in
/// libra2-ui/src/clock.rs so that the preview harness and the hit test call the SAME
/// function rather than a copy of it.
fn publish_time(ui: &MainWindow, c: &Clock, built: Option<i64>) {
    clock::publish(ui, &c.page, now_seconds(), built);
}

/// Seconds since the epoch, or zero when the system clock refuses to say.
///
/// One reader, so that "what time is it" is asked one way. Zero is 1970, which
/// is a time the trust rule already refuses to draw.
fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The reader's zone, in seconds east of UTC, at this instant.
///
/// Round 22, and the Stats card is the only thing that asks: a week starts on
/// the reader's Monday, and a device in Auckland reading at nine in the
/// evening is not reading tomorrow. It is `Clock`'s own answer taken the same
/// way `Clock::new` takes it, and NOT through a `Clock`: that constructor
/// writes a line to the log, and this is asked on every publish of Home's two
/// cards. With no zone chosen the offset is zero, which is the same UTC the
/// top bar draws and says it is drawing.
fn zone_offset(prefs: &prefs::HomePrefs, now: i64) -> i64 {
    let mut page = clock::Page::new();
    page.chosen = prefs.zone.clone();
    i64::from(page.offset(now))
}

// -------------------------------------------------------------------- update

/// Everything the Software update page owns while the launcher runs.
///
/// The same shape as `Radio` and `Clock`, with one addition none of the others
/// needs: THE OUTPUT IS READ WHILE THE CHILD IS STILL RUNNING. A check answers
/// in a second and a download takes minutes, and the helper narrates what it is
/// doing as it goes, so the two pipes are non-blocking and drained on every
/// pass of the loop rather than collected at exit. See update::Feed.
struct Updater {
    page: update::Page,
    child: Option<std::process::Child>,
    out: Option<update::Feed>,
    err: Option<update::Feed>,
    /// Everything the child has said on stdout, kept whole: `status` and
    /// `check` answer in key-value lines that only mean something together.
    stdout: String,
    /// And on stderr, for the one line that becomes the page's notice.
    stderr: String,
    helper: String,
}

impl Updater {
    fn new() -> Updater {
        Updater {
            page: update::Page::new(),
            child: None,
            out: None,
            err: None,
            stdout: String::new(),
            stderr: String::new(),
            helper: update::helper(),
        }
    }

    /// Ask for a job. Dropped rather than queued when one is out: the verbs
    /// here are minutes long and a reader pressing Check while a download runs
    /// means "tell me what is happening", which the page is already doing.
    fn ask(&mut self, job: update::Job) {
        if self.child.is_some() {
            say!(
                "libra2-launcher2: update: {:?} is already out, so {job:?} is not started",
                self.page.running
            );
            return;
        }
        let argv = job.word();
        match update::spawn(&self.helper, job) {
            Ok(mut child) => {
                say!("libra2-launcher2: update: {} {argv}", self.helper);
                self.out = update::Feed::new(child.stdout.take());
                self.err = update::Feed::new(child.stderr.take());
                self.stdout.clear();
                self.stderr.clear();
                self.child = Some(child);
                self.page.began(job);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // THE LIVE IMAGE HAS NO UPDATER. Not an error and not a
                // failure to report: it is a state this page has a sentence
                // for, and the page says it plainly rather than offering a
                // button that cannot work.
                say!(
                    "libra2-launcher2: update: there is no {} on this device",
                    self.helper
                );
                self.page.absent();
            }
            Err(e) => {
                say!("libra2-launcher2: update: cannot run {}: {e}", self.helper);
                self.page.began(job);
                self.page.finished(false, "", &format!("cannot run {}: {e}", self.helper));
            }
        }
    }

    /// Drain whatever has arrived, reap the child if it has gone, and act on
    /// it. Returns whether anything changed, so the caller republishes once.
    fn poll(&mut self) -> bool {
        let mut changed = false;
        // The narration first, so a child that finishes this pass still gets
        // its last lines onto the page.
        if let Some(err) = self.err.as_mut() {
            for line in err.drain() {
                self.stderr.push_str(&line);
                self.stderr.push('\n');
                self.page.narrate(&line);
                changed = true;
            }
        }
        if let Some(out) = self.out.as_mut() {
            for line in out.drain() {
                self.stdout.push_str(&line);
                self.stdout.push('\n');
                changed = true;
            }
        }

        let done = match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(status))) => Some(status.success()),
            Some(Err(e)) => {
                say!("libra2-launcher2: update: cannot reap the helper: {e}");
                Some(false)
            }
            _ => None,
        };
        let Some(ok) = done else { return changed };

        // Everything left in the pipes, now that the writer has gone.
        if let Some(mut out) = self.out.take() {
            for line in out.finish() {
                self.stdout.push_str(&line);
                self.stdout.push('\n');
            }
        }
        if let Some(mut err) = self.err.take() {
            for line in err.finish() {
                self.stderr.push_str(&line);
                self.stderr.push('\n');
                self.page.narrate(&line);
            }
        }
        self.child = None;
        if !ok {
            say!("libra2-launcher2: update: {}", self.stderr.trim_end());
        }
        let stdout = std::mem::take(&mut self.stdout);
        let stderr = std::mem::take(&mut self.stderr);
        self.page.finished(ok, &stdout, &stderr);
        if let Some(next) = self.page.next.take() {
            self.ask(next);
        }
        true
    }
}

/// Push the update state at the UI.
///
/// A wrapper, and a thin one on purpose: the publishing lives in
/// libra2-launcher/src/update.rs so the preview harness and the hit test call the same
/// function. The zone and the 12/24 switch come with it because the page dates
/// its last check in the reader's own time.
fn publish_update(ui: &MainWindow, u: &Updater, c: &Clock, built: Option<i64>) {
    let now = now_seconds();
    update::publish(ui, &u.page, c.page.offset(now), c.page.twenty_four, built);
}

// ------------------------------------------------------------------- add apps

/// Everything the Add apps page owns while the launcher runs.
///
/// `Updater`'s shape, and it is a copy of the mechanism rather than a use of it
/// for one reason: the two pages run the same program and mean different things
/// by it. A system update writes four partitions and reboots; adding an app
/// writes one file on the card and a tile appears. Folding them into one struct
/// would mean one `running` slot for two pages, and a reader who opened Add
/// apps while a 50 MB bundle came down would be told the download had been
/// dropped. They run one child each, and each drops its own job when one is
/// already out.
struct AddApps {
    page: addapps::Page,
    child: Option<std::process::Child>,
    out: Option<update::Feed>,
    err: Option<update::Feed>,
    stdout: String,
    stderr: String,
    helper: String,
}

impl AddApps {
    fn new() -> AddApps {
        AddApps {
            page: addapps::Page::new(),
            child: None,
            out: None,
            err: None,
            stdout: String::new(),
            stderr: String::new(),
            helper: update::helper(),
        }
    }

    fn ask(&mut self, job: addapps::Job) {
        if self.child.is_some() {
            say!(
                "libra2-launcher2: addapps: {:?} is already out, so {job:?} is not started",
                self.page.running
            );
            return;
        }
        let argv = job.args().join(" ");
        match addapps::spawn(&self.helper, &job) {
            Ok(mut child) => {
                say!("libra2-launcher2: addapps: {} {argv}", self.helper);
                self.out = update::Feed::new(child.stdout.take());
                self.err = update::Feed::new(child.stderr.take());
                self.stdout.clear();
                self.stderr.clear();
                self.child = Some(child);
                self.page.began(job);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // The Live image has no updater, and this page has a sentence
                // for that rather than a row that would refuse.
                say!(
                    "libra2-launcher2: addapps: there is no {} on this device",
                    self.helper
                );
                self.page.absent();
            }
            Err(e) => {
                say!("libra2-launcher2: addapps: cannot run {}: {e}", self.helper);
                self.page.began(job);
                self.page.finished(false, "", &format!("cannot run {}: {e}", self.helper));
            }
        }
    }

    /// Drain, reap, act. `Updater::poll`'s twin, and it returns the same thing
    /// for the same reason: the caller republishes once when anything moved.
    fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(err) = self.err.as_mut() {
            for line in err.drain() {
                self.stderr.push_str(&line);
                self.stderr.push('\n');
                self.page.narrate(&line);
                changed = true;
            }
        }
        if let Some(out) = self.out.as_mut() {
            for line in out.drain() {
                self.stdout.push_str(&line);
                self.stdout.push('\n');
                changed = true;
            }
        }

        let done = match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(status))) => Some(status.success()),
            Some(Err(e)) => {
                say!("libra2-launcher2: addapps: cannot reap the helper: {e}");
                Some(false)
            }
            _ => None,
        };
        let Some(ok) = done else { return changed };

        if let Some(mut out) = self.out.take() {
            for line in out.finish() {
                self.stdout.push_str(&line);
                self.stdout.push('\n');
            }
        }
        if let Some(mut err) = self.err.take() {
            for line in err.finish() {
                self.stderr.push_str(&line);
                self.stderr.push('\n');
                self.page.narrate(&line);
            }
        }
        self.child = None;
        if !ok {
            say!("libra2-launcher2: addapps: {}", self.stderr.trim_end());
        }
        let stdout = std::mem::take(&mut self.stdout);
        let stderr = std::mem::take(&mut self.stderr);
        self.page.finished(ok, &stdout, &stderr);
        if let Some(next) = self.page.next.take() {
            self.ask(next);
        }
        true
    }
}

/// Push the Add apps state at the UI, and the word on the Software update
/// page's own row with it.
///
/// One function for both, because the count on that row and the rows on this
/// page are the same answer: a page that said one update was waiting while the
/// row said none would be the launcher disagreeing with itself.
fn publish_addapps(ui: &MainWindow, a: &AddApps) {
    addapps::publish(ui, &a.page);
    ui.set_update_apps_value(addapps::row_value(&a.page).into());
}

// ---------------------------------------------------------------- back to Kobo

/// Everything the Go back to Kobo page owns while the launcher runs.
///
/// The same shape as `Updater`, and for the same reason: the helper narrates
/// what it is doing while it does it, so the pipe is drained on every pass of
/// the loop rather than collected at exit. Only stderr is kept, because that
/// is the only stream `libra2-return-to-kobo` writes.
///
/// It has no state file and nothing to read at startup. There is no state: the
/// device either has Kobo's software on it or it does not, and the way to find
/// out is to look at the screen.
struct Returner {
    page: kobo::Page,
    child: Option<std::process::Child>,
    err: Option<update::Feed>,
    /// Everything the child has said, for the one line that becomes the
    /// notice.
    stderr: String,
    helper: String,
}

impl Returner {
    fn new() -> Returner {
        Returner {
            page: kobo::Page::new(),
            child: None,
            err: None,
            stderr: String::new(),
            helper: kobo::helper(),
        }
    }

    /// Ask for a job. Dropped rather than queued when one is out, exactly as
    /// the updater drops one: the second of these erases the device and a
    /// queued copy of it is the last thing this page may hold.
    fn ask(&mut self, job: kobo::Job) {
        if self.child.is_some() {
            say!(
                "libra2-launcher2: kobo: {:?} is already out, so {job:?} is not started",
                self.page.running
            );
            return;
        }
        match kobo::spawn(&self.helper, job) {
            Ok(mut child) => {
                say!("libra2-launcher2: kobo: {} {:?}", self.helper, job.args());
                self.err = update::Feed::new(child.stderr.take());
                self.stderr.clear();
                self.child = Some(child);
                self.page.began(job);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // THE LIVE IMAGE HAS NO HELPER, because it has no recovery
                // partition to read one out of. Not an error and not a blank
                // page: it is a state with a sentence of its own.
                say!(
                    "libra2-launcher2: kobo: there is no {} on this device",
                    self.helper
                );
                self.page.absent();
            }
            Err(e) => {
                say!("libra2-launcher2: kobo: cannot run {}: {e}", self.helper);
                self.page.began(job);
                self.page.finished(false, &format!("cannot run {}: {e}", self.helper));
            }
        }
    }

    /// Drain whatever has arrived, reap the child if it has gone, and act on
    /// it. Returns whether anything changed, so the caller republishes once.
    fn poll(&mut self) -> bool {
        // The page is what knows whether a job is out, and on every pass but
        // the few where one is this is the whole of the work.
        if !self.page.busy() {
            return false;
        }
        let mut changed = false;
        // The narration first, so a child that finishes this pass still gets
        // its last lines onto the page.
        if let Some(err) = self.err.as_mut() {
            for line in err.drain() {
                self.stderr.push_str(&line);
                self.stderr.push('\n');
                self.page.narrate(&line);
                changed = true;
            }
        }

        let done = match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(status))) => Some(status.success()),
            Some(Err(e)) => {
                say!("libra2-launcher2: kobo: cannot reap the helper: {e}");
                Some(false)
            }
            _ => None,
        };
        let Some(ok) = done else { return changed };

        if let Some(mut err) = self.err.take() {
            for line in err.finish() {
                self.stderr.push_str(&line);
                self.stderr.push('\n');
                self.page.narrate(&line);
            }
        }
        self.child = None;
        if !ok {
            say!("libra2-launcher2: kobo: {}", self.stderr.trim_end());
        }
        let stderr = std::mem::take(&mut self.stderr);
        self.page.finished(ok, &stderr);
        true
    }
}

// ------------------------------------------------------- connect to computer

/// Everything the Connect to computer page owns while the launcher runs.
///
/// `Radio`'s shape rather than `Updater`'s, and for `Radio`'s reason: none of
/// these three verbs narrates as it goes, so there is no pipe to drain on every
/// pass and `update::Feed` is not used. `status` and `share` return at once,
/// `unshare` takes as long as a filesystem check and a mount take, and all
/// three are reaped with `try_wait`.
///
/// It has no state file and reads nothing at startup, because there is no state
/// to read: where the card is, is what the kernel says about the drive in the
/// gadget, and the way to find out is to ask the helper.
struct Sharer {
    page: usb::Page,
    /// The run that is out. Held so the loop can reap it; a spawned child
    /// nobody waits for becomes a zombie, and this launcher runs for weeks.
    child: Option<std::process::Child>,
    /// What to start when that one finishes. One deep, because there is only
    /// ever one card and one question worth asking about it.
    next: Option<usb::Job>,
    /// Where the helper is. Read once, so a launcher cannot be looking at two
    /// different helpers over its lifetime.
    helper: String,
    /// When the last run was STARTED, which is what the poll interval is
    /// measured from. See usb::POLL.
    asked: Instant,
    /// THE LAUNCHER'S OWN HALF OF LETTING GO OF THE CARD (round 68b).
    ///
    /// `libra2-session` starts this process with stdout and stderr both on
    /// `launcher.log`, which is on the card, so this launcher was always a
    /// holder and the share it ran always refused - naming itself as the
    /// reason. This moves those two descriptors onto tmpfs for the length of a
    /// share and puts them back with the lines written meanwhile. See
    /// `usb::Spool`.
    spool: usb::Spool,
    /// A press on Connect that is waiting for the launcher's own parked reader
    /// to be stood down (round 68d item 4).
    ///
    /// THE PRESS IS TAKEN HERE AND THE HELPER IS STARTED FROM THE LOOP, one
    /// pass later, because what has to happen in between is not this struct's
    /// to do: the resident is the main loop's and `Sharer` has never been able
    /// to reach it. The page is moved to Connecting on the press itself, so
    /// what the reader sees is a control that answered their finger, and the
    /// loop takes the reader down and calls `share_now` before it polls -
    /// which is what keeps a `status` from getting in between.
    standdown: bool,
}

impl Sharer {
    fn new() -> Sharer {
        Sharer {
            page: usb::Page::new(),
            child: None,
            next: None,
            helper: usb::helper(),
            // Far enough back that the first visit to the page asks at once
            // rather than waiting out an interval nothing has started.
            asked: Instant::now() - usb::POLL,
            spool: usb::Spool::new(),
            standdown: false,
        }
    }

    /// The reader pressed Connect.
    ///
    /// ROUND 68D ITEM 4. Not `ask(usb::Job::Share)` any more: before the
    /// helper walks /proc for anything holding the card, the launcher has to
    /// stand down the reader IT keeps parked after a book (round 64b's
    /// pre-open). That reader holds the book's own file and, because it
    /// inherited fd 1 and fd 2 from this process, launcher.log with it, so the
    /// helper classes it as an app for the reader to close - and there is
    /// nothing on the glass to close. Only the launcher can take its own
    /// resident down, and the resident is the loop's.
    ///
    /// So the press is recorded and the page is moved on at once; the loop
    /// answers `owes_a_standdown` on its next pass, takes the reader down and
    /// calls `share_now`.
    fn pressed_connect(&mut self) {
        self.standdown = true;
        // The page says Connecting from this instant, which is what the finger
        // asked for, and `can_share` goes false with it so a second tap in the
        // gap is not a second share.
        self.page.began(usb::Job::Share);
    }

    /// Is the card spoken for: a press on Connect waiting for its stand-down,
    /// a share out, or the card away and not yet back?
    ///
    /// THE PRE-OPEN READS THIS. Bench, 7 September 2026: the stand-down took
    /// the parked reader down in 260 ms, the reap freed the pre-open, and the
    /// loop's next pass started a NEW reader on the newest book 600 ms later,
    /// which the helper then found holding the card and named in its refusal.
    /// Nothing is pre-opened for as long as this answers true.
    fn card_spoken_for(&self) -> bool {
        self.standdown
            || self.page.running == Some(usb::Job::Share)
            || matches!(self.page.stage, usb::Stage::Shared | usb::Stage::Away)
    }

    /// Does the launcher owe its own resident a stand-down before the helper
    /// may run? Taken rather than read: one press is one stand-down.
    fn owes_a_standdown(&mut self) -> bool {
        std::mem::take(&mut self.standdown)
    }

    /// The reader is down. Now the helper may have the card.
    fn share_now(&mut self) {
        self.ask(usb::Job::Share);
    }

    /// THE REDIRECT IS UP EXACTLY WHILE THE CARD IS AWAY, and this is the one
    /// place that is decided.
    ///
    /// Not "on share, off unshare": the card can come back without this
    /// launcher asking for it. `libra2-usb watch` takes it back on its own
    /// when the reader ejects the drive on the computer, and the first the
    /// launcher hears of it is a poll that finds the drive idle. A rule
    /// written per verb would leave the log on tmpfs for the rest of the boot
    /// on exactly that path, which is the ordinary way a share ends.
    ///
    /// So it is reconciled against what the helper last answered, after every
    /// run. Both halves do nothing when they are already where they should be,
    /// so this is safe on every pass and a share asked for twice with no
    /// restart between is the same code path as the first.
    ///
    /// AND THE TWO HALVES ASK DIFFERENT QUESTIONS, which is round 68c. Going
    /// is decided by the share, because that is what takes the card away.
    /// Coming back is decided by the CARD, because a drive that has gone idle
    /// is not a card that is mounted: the computer's eject empties the drive
    /// at once and the card is mounted again afterwards, by a successful
    /// `unshare` or by the watcher. On the bench, with the watcher already
    /// stopped, the gap between the two lasted minutes - and every pass of the
    /// poll through it tried to put the log back on a directory that was not
    /// there and said so three times over. There is a third state, and it is a
    /// wait: the log stays where it is, and it is said once.
    fn reconcile_log(&mut self) {
        if self.page.shared() {
            self.spool.let_go();
        } else if self.page.card_is_here() {
            self.spool.take_back();
        } else {
            self.spool.not_back_yet();
        }
    }

    /// Is another poll due?
    ///
    /// Nothing is due while something is out: a second `status` behind the
    /// first would be two answers about one card, and the answer that arrived
    /// second would win for no reason.
    fn due(&self) -> bool {
        self.child.is_none() && self.asked.elapsed() >= usb::POLL
    }

    /// Ask for a job. Started now if nothing is out, queued if something is.
    fn ask(&mut self, job: usb::Job) {
        if self.child.is_some() {
            // A poll is dropped rather than queued behind anything: it is the
            // page looking rather than the reader asking, and the run that IS
            // out will ask for a fresh one itself when it lands.
            if job == usb::Job::Status {
                return;
            }
            if let Some(waiting) = self.next {
                say!(
                    "libra2-launcher2: usb: {waiting:?} was still waiting when {job:?} was \
                     asked for, so it is dropped"
                );
            }
            self.next = Some(job);
            return;
        }
        self.start(job);
    }

    fn start(&mut self, job: usb::Job) {
        self.asked = Instant::now();
        // BEFORE THE HELPER IS STARTED, not after: the first thing `share`
        // does is walk /proc for anything holding the card, and this
        // launcher's own two descriptors have to be gone by then or it names
        // itself and refuses. Nothing else is affected - the helper's own
        // output is piped (see usb::spawn), so where this process's stdout and
        // stderr point is not a thing the child reads.
        if job == usb::Job::Share {
            self.spool.let_go();
        }
        match usb::spawn(&self.helper, job) {
            Ok(child) => {
                // The poll would fill the log with one line every two seconds
                // for as long as the page is up, so only the two verbs that
                // change something are announced.
                if job.asked_for() {
                    say!("libra2-launcher2: usb: {} {}", self.helper, job.word());
                }
                self.child = Some(child);
                self.page.began(job);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // AN IMAGE BUILT WITHOUT IT. Not an error and not a blank page:
                // it is a state this page has a sentence for, and it says it
                // plainly rather than offering a button that cannot work.
                say!("libra2-launcher2: usb: there is no {} on this device", self.helper);
                self.page.absent();
                // Nothing ran, so nothing is shared and the log comes straight
                // back. This is the first of the error exits round 68b asks
                // for: a share that never started must not leave the launcher
                // writing to tmpfs.
                //
                // The spool is asked directly and not through reconcile_log,
                // and that is the honest call rather than a shortcut: no
                // helper ran, so nothing unmounted anything, so the card is
                // exactly where it was a microsecond ago when let_go moved
                // these two descriptors off it. `absent` has just cleared the
                // readings, so there is no reading left to decide from.
                self.spool.take_back();
            }
            Err(e) => {
                say!("libra2-launcher2: usb: cannot run {}: {e}", self.helper);
                self.page.began(job);
                self.page.finished(false, "", &format!("cannot run {}: {e}", self.helper));
                // As above: the helper could not be started, so the card was
                // never touched and the log goes straight back on it.
                self.spool.take_back();
            }
        }
    }

    /// Reap whatever is out, if it has finished, and act on it. Returns whether
    /// anything changed, so the caller republishes once.
    ///
    /// try_wait NEVER BLOCKS, which is why this is in the loop rather than at
    /// the call site. With nothing running it is one Option check and no
    /// syscall at all.
    fn reap(&mut self) -> bool {
        let done = match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(_))) => true,
            Some(Err(e)) => {
                say!("libra2-launcher2: usb: cannot reap the helper: {e}");
                self.child = None;
                self.page.finished(false, "", "the helper could not be waited for");
                self.reconcile_log();
                return true;
            }
            _ => false,
        };
        if !done {
            return false;
        }
        let child = self.child.take().expect("try_wait said it had exited");
        let (ok, stdout, stderr) = usb::collect(child);
        if !ok {
            say!("libra2-launcher2: usb: {}", stderr.trim_end());
        }
        let was = self.page.running;
        self.page.finished(ok, &stdout, &stderr);

        // WHERE THE LAUNCHER'S OWN LOG BELONGS, decided from where the card
        // is rather than from which verb just ran. A refused share, a Done
        // that worked, a Done the computer would not allow, and a poll that
        // finds the watcher has already taken the card back are four different
        // runs and one rule. The stderr said out loud a few lines above went
        // to the spool, and this is what carries it back into launcher.log.
        self.reconcile_log();

        // Something moved, so the readings under it are stale. The helper is
        // asked rather than the page guessing, which is the whole rule of
        // docs/apps.md section 15: the drive is the fact and a copy of it here
        // would be the copy that was wrong.
        if ok && matches!(was, Some(usb::Job::Share) | Some(usb::Job::Unshare)) {
            self.ask(usb::Job::Status);
        }

        if self.child.is_none() {
            if let Some(job) = self.next.take() {
                self.start(job);
            }
        }
        true
    }
}

/// Everything the Connect over Wi-Fi page owns while the launcher runs.
///
/// `Sharer`'s shape, verb for verb, because it is `Sharer`'s job: one helper,
/// three verbs, none of which narrates as it goes, one child at a time reaped
/// with `try_wait`, and a poll while the page is on the glass. What it adds is
/// the watch on the books directory, which runs whether or not the page is
/// open, because a book dropped from a browser has to reach My Library and the
/// reader dropping it is standing at a computer rather than at this device.
struct WifiSharer {
    page: share::Page,
    /// The run that is out. Held so the loop can reap it.
    child: Option<std::process::Child>,
    /// What to start when that one finishes. One deep, for `Sharer`'s reason:
    /// there is one server and one question worth asking about it.
    next: Option<share::Job>,
    /// Where the helper is. Read once.
    helper: String,
    /// When the last run was STARTED, which is what [`share::POLL`] is measured
    /// from.
    asked: Instant,
    /// When the books directory was last looked at, and what it looked like.
    /// `None` means nobody has looked yet, which is not the same as an empty
    /// card: the first look is a reading and never a change.
    watched: Instant,
    seen: Option<share::Stamp>,
}

impl WifiSharer {
    fn new() -> WifiSharer {
        WifiSharer {
            page: share::Page::new(),
            child: None,
            next: None,
            helper: share::helper(),
            // Far enough back that the first visit asks at once.
            asked: Instant::now() - share::POLL,
            watched: Instant::now(),
            seen: None,
        }
    }

    /// Is another poll due?
    fn due(&self) -> bool {
        self.child.is_none() && self.asked.elapsed() >= share::POLL
    }

    /// Ask for a job. Started now if nothing is out, queued if something is.
    fn ask(&mut self, job: share::Job) {
        if self.child.is_some() {
            // A poll is dropped rather than queued behind anything: it is the
            // page looking rather than the reader asking.
            if job == share::Job::Status {
                return;
            }
            if let Some(waiting) = self.next {
                say!(
                    "libra2-launcher2: share: {waiting:?} was still waiting when {job:?} was \
                     asked for, so it is dropped"
                );
            }
            self.next = Some(job);
            return;
        }
        self.start(job);
    }

    fn start(&mut self, job: share::Job) {
        self.asked = Instant::now();
        match share::spawn(&self.helper, job) {
            Ok(child) => {
                if job.asked_for() {
                    say!("libra2-launcher2: share: {} {}", self.helper, job.word());
                }
                self.child = Some(child);
                self.page.began(job);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // An image built without the server. Not an error and not a
                // blank page: the page has a sentence for it.
                say!("libra2-launcher2: share: there is no {} on this device", self.helper);
                self.page.absent();
            }
            Err(e) => {
                say!("libra2-launcher2: share: cannot run {}: {e}", self.helper);
                self.page.began(job);
                self.page.finished(false, "", &format!("cannot run {}: {e}", self.helper));
            }
        }
    }

    /// Reap whatever is out, if it has finished, and act on it. Returns whether
    /// anything changed, so the caller republishes once.
    fn reap(&mut self) -> bool {
        let done = match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(_))) => true,
            Some(Err(e)) => {
                say!("libra2-launcher2: share: cannot reap the helper: {e}");
                self.child = None;
                self.page.finished(false, "", "the helper could not be waited for");
                return true;
            }
            _ => false,
        };
        if !done {
            return false;
        }
        let child = self.child.take().expect("try_wait said it had exited");
        let (ok, stdout, stderr) = share::collect(child);
        if !ok {
            say!("libra2-launcher2: share: {}", stderr.trim_end());
        }
        let was = self.page.running;
        self.page.finished(ok, &stdout, &stderr);

        // The switch moved, so the answer under it is stale. The helper is
        // asked rather than the page guessing, which is the whole reason
        // `share::Page::finished` does not move the stage on a start of its
        // own: the address on the glass is the one the server reported.
        if ok && matches!(was, Some(share::Job::Start) | Some(share::Job::Stop)) {
            self.ask(share::Job::Status);
        }

        if self.child.is_none() {
            if let Some(job) = self.next.take() {
                self.start(job);
            }
        }
        true
    }

    /// Has a book arrived, left or been renamed since the last look?
    ///
    /// Only while the server is up, and only every [`share::WATCH`]. Off the
    /// share this is one bool and one `Instant` comparison per pass and no
    /// syscall at all.
    ///
    /// The FIRST look is never a change. Nothing has been watched before the
    /// server was started, so the stamp it comes back with describes the card
    /// as it already was, and reporting it would rescan the whole library the
    /// moment the switch went on for nothing.
    fn moved(&mut self, books: &Path) -> bool {
        if !self.page.serving() {
            // The watch resets with the server, so the next time one is
            // started the first look is a reading again rather than a
            // comparison with whatever the card looked like an hour ago.
            self.seen = None;
            return false;
        }
        if self.watched.elapsed() < share::WATCH {
            return false;
        }
        self.watched = Instant::now();
        let now = share::stamp(books, prefs::MACHINERY);
        let was = self.seen.replace(now);
        match was {
            Some(was) => was != now,
            None => false,
        }
    }
}

/// The calibre wireless connection, from the page's side.
///
/// `WifiSharer`'s shape with the watch taken out: one helper, three verbs, one
/// child at a time reaped with `try_wait`, and a poll while the page is on the
/// glass. There is no equivalent of the books watch here because the daemon
/// itself walks the card when calibre asks it to, and a book calibre sends
/// arrives through the same `share::stamp` watch the Wi-Fi share already runs
/// - one watch over one directory, whichever door the book came through.
struct CalibreLink {
    page: calibre::Page,
    child: Option<std::process::Child>,
    next: Option<calibre::Job>,
    helper: String,
    asked: Instant,
}

impl CalibreLink {
    fn new() -> CalibreLink {
        CalibreLink {
            page: calibre::Page::new(),
            child: None,
            next: None,
            helper: calibre::helper(),
            asked: Instant::now() - calibre::POLL,
        }
    }

    fn due(&self) -> bool {
        self.child.is_none() && self.asked.elapsed() >= calibre::POLL
    }

    fn ask(&mut self, job: calibre::Job) {
        if self.child.is_some() {
            // A poll is dropped rather than queued behind anything: it is the
            // page looking rather than the reader asking.
            if job == calibre::Job::Status {
                return;
            }
            if let Some(waiting) = self.next {
                say!(
                    "libra2-launcher2: calibre: {waiting:?} was still waiting when {job:?} was \
                     asked for, so it is dropped"
                );
            }
            self.next = Some(job);
            return;
        }
        self.start(job);
    }

    fn start(&mut self, job: calibre::Job) {
        self.asked = Instant::now();
        match calibre::spawn(&self.helper, job) {
            Ok(child) => {
                if job.asked_for() {
                    say!("libra2-launcher2: calibre: {} {}", self.helper, job.word());
                }
                self.child = Some(child);
                self.page.began(job);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                say!("libra2-launcher2: calibre: there is no {} on this device", self.helper);
                self.page.absent();
            }
            Err(e) => {
                say!("libra2-launcher2: calibre: cannot run {}: {e}", self.helper);
                self.page.began(job);
                self.page.finished(false, "", &format!("cannot run {}: {e}", self.helper));
            }
        }
    }

    fn reap(&mut self) -> bool {
        let done = match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(_))) => true,
            Some(Err(e)) => {
                say!("libra2-launcher2: calibre: cannot reap the helper: {e}");
                self.child = None;
                self.page.finished(false, "", "the helper could not be waited for");
                return true;
            }
            _ => false,
        };
        if !done {
            return false;
        }
        let child = self.child.take().expect("try_wait said it had exited");
        let (ok, stdout, stderr) = calibre::collect(child);
        if !ok {
            say!("libra2-launcher2: calibre: {}", stderr.trim_end());
        }
        let was = self.page.running;
        self.page.finished(ok, &stdout, &stderr);
        if ok && matches!(was, Some(calibre::Job::Start) | Some(calibre::Job::Stop)) {
            self.ask(calibre::Job::Status);
        }
        if self.child.is_none() {
            if let Some(job) = self.next.take() {
                self.start(job);
            }
        }
        true
    }
}

/// Reading progress sync, from the page's side.
///
/// The account lives on the card and the READER reads the same file
/// (`libra2-ui/src/kosync.rs`), so this holds no opinion the reader could disagree with:
/// it is a form over one file, plus the two calls that prove a user name and a
/// key are any good.
///
/// # Why a login is TRIED against a file in tmpfs
///
/// A reader typing a password gets it wrong. If this wrote the account first
/// and asked afterwards, a typo would replace a login that works with one that
/// does not - on a device whose reader is, that minute, pushing pages with it.
/// So a candidate goes into tmpfs at `kosync::scratch_dir()`, the helper is
/// pointed at THAT with `LIBRA2_SYNC_ACCOUNT`, and the card is written only
/// when the server has said yes.
struct Syncer {
    account: kosync::Account,
    last: kosync::LastSync,
    /// The last thing that happened, in the helper's or the server's words.
    notice: String,
    /// Which field the sheet is editing, if any.
    editing: Option<kosync::Field>,
    /// The MD5 of a password that has been typed and not yet proved. Held in
    /// memory only: it is never written anywhere until the server accepts it.
    pending_key: String,
    /// The account the running call is about.
    trying: Option<kosync::Account>,
    child: Option<std::process::Child>,
    running: Option<kosync::Job>,
    helper: String,
}

impl Syncer {
    fn new() -> Syncer {
        let mut s = Syncer {
            account: kosync::Account::default(),
            last: kosync::LastSync::default(),
            notice: String::new(),
            editing: None,
            pending_key: String::new(),
            trying: None,
            child: None,
            running: None,
            helper: kosync::helper(),
        };
        s.reload();
        s
    }

    /// The card, and it is asked about every time the page is opened rather
    /// than once at start (`libra2-launcher/src/opds.rs`'s rule for the catalogue shelf, for
    /// its reason): a device booted with no card in it would otherwise offer
    /// an empty account for the rest of the session and never see the one its
    /// owner had saved.
    fn reload(&mut self) {
        let onboard = Path::new(sysfs::BOOKS_MOUNT);
        self.account = kosync::Account::load_from(&kosync::account_path(onboard));
        self.last = kosync::LastSync::load_from(&kosync::state_path(onboard));
    }

    /// The word on the Connect over Wi-Fi page's third row.
    fn word(&self) -> &'static str {
        if !self.account.logged_in() {
            "Not set up"
        } else if self.account.on {
            "On"
        } else {
            "Off"
        }
    }

    /// Where a candidate account is written for the helper to try.
    fn try_path(&self) -> PathBuf {
        kosync::scratch_dir().join("try.conf")
    }

    /// The account as the form has it now: what is saved, with a password that
    /// has been typed since over the top of it.
    fn candidate(&self) -> kosync::Account {
        let mut a = self.account.clone();
        if !self.pending_key.is_empty() {
            a.userkey = self.pending_key.clone();
        }
        a
    }

    /// Write the account to the card, and say what went wrong if it would not.
    fn save(&mut self) -> bool {
        if !card_is_mounted() {
            self.notice = "The card is not here, so nothing can be saved. Take this device \
                           off the computer and try again."
                .to_string();
            return false;
        }
        let path = kosync::account_path(Path::new(sysfs::BOOKS_MOUNT));
        match self.account.save_to(&path) {
            Ok(()) => true,
            Err(e) => {
                say!("libra2-launcher2: sync: {e}");
                self.notice = format!("That could not be saved. ({e})");
                false
            }
        }
    }

    /// Start one call. `body` is a file the helper reads, for a register.
    fn start(&mut self, job: kosync::Job, args: Vec<String>) {
        let candidate = self.candidate();
        let path = self.try_path();
        if let Some(parent) = path.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                say!("libra2-launcher2: sync: cannot make {}: {e}", parent.display());
                self.notice = "This device has nowhere to work just now.".to_string();
                return;
            }
        }
        if let Err(e) = candidate.save_to(&path) {
            say!("libra2-launcher2: sync: {e}");
            self.notice = "This device has nowhere to work just now.".to_string();
            return;
        }
        match kosync::spawn(&self.helper, &path, job, &args) {
            Ok(child) => {
                say!("libra2-launcher2: sync: {} {}", self.helper, job.word());
                self.child = Some(child);
                self.running = Some(job);
                self.trying = Some(candidate);
                self.notice.clear();
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                say!("libra2-launcher2: sync: there is no {} on this device", self.helper);
                self.notice = "This device cannot share reading progress. (There is no sync \
                               client on it.)"
                    .to_string();
                let _ = std::fs::remove_file(&path);
            }
            Err(e) => {
                say!("libra2-launcher2: sync: cannot run {}: {e}", self.helper);
                self.notice = kosync::sentence(&format!("cannot run {}: {e}", self.helper));
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    /// Reap the call that is out, if it has finished. Returns whether anything
    /// changed, so the caller republishes once.
    fn reap(&mut self) -> bool {
        let done = match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(_))) => true,
            Some(Err(e)) => {
                say!("libra2-launcher2: sync: cannot reap the helper: {e}");
                self.child = None;
                self.running = None;
                self.trying = None;
                self.notice = "The sync client could not be waited for.".to_string();
                return true;
            }
            _ => false,
        };
        if !done {
            return false;
        }
        let child = self.child.take().expect("try_wait said it had exited");
        let (ok, stdout, stderr) = match child.wait_with_output() {
            Ok(out) => (
                out.status.success(),
                String::from_utf8_lossy(&out.stdout).into_owned(),
                String::from_utf8_lossy(&out.stderr).into_owned(),
            ),
            Err(e) => {
                say!("libra2-launcher2: sync: cannot collect the client: {e}");
                (false, String::new(), String::new())
            }
        };
        let _ = std::fs::remove_file(self.try_path());
        let job = self.running.take().unwrap_or(kosync::Job::Auth);
        let candidate = self.trying.take().unwrap_or_else(|| self.account.clone());
        if !ok {
            say!("libra2-launcher2: sync: {}", stderr.trim_end());
        }
        let answer = kosync::parse_answer(&stdout);

        // THE SERVER'S OWN MESSAGE IS PREFERRED TO OURS, because it is written
        // for a person and it is more specific than a status code: "that user
        // name is taken" is a fact about somebody else's database and this
        // device must not paraphrase it. Ours stands in when there was none,
        // and the helper's last sentence stands in when nothing answered at
        // all.
        let said = kosync::parse_message(&answer.body);
        self.notice = if ok {
            if said.is_empty() { kosync::status_sentence(job, answer.status) } else { said }
        } else if answer.status == 0 {
            kosync::reason(&stderr, &kosync::status_sentence(job, 0))
        } else if said.is_empty() {
            kosync::status_sentence(job, answer.status)
        } else {
            said
        };

        if ok {
            // The server said yes, so the candidate becomes the account and
            // the card is written. A DEVICE ID IS MADE HERE and only here: it
            // is what lets this device recognise its own pushes coming back,
            // and a device that never logs in never needs one.
            self.account = candidate;
            if self.account.device_id.is_empty() {
                match kosync::new_device_id() {
                    Some(id) => self.account.device_id = id,
                    None => say!(
                        "libra2-launcher2: sync: this device has no id, so its own progress \
                         coming back from the server will be offered to it as somebody \
                         else's"
                    ),
                }
            }
            self.account.on = true;
            self.pending_key.clear();
            self.save();
        }
        true
    }
}

/// The Connect over Wi-Fi page, whole.
///
/// THREE CONTROLS AND TWO HELPERS, so it is published in one place rather than
/// in three. The one thing that needs deciding here is the band at the foot:
/// there is one line and two helpers that can want it.
///
/// The rule is that **the last press wins, and a running daemon's own sentence
/// stands when nothing has been pressed.** It is kept honest at the two press
/// sites rather than by a rank here: pressing either switch clears whatever
/// the OTHER one had said, so at most one of them is ever holding a sentence
/// and this is a choice between one thing and nothing.
fn publish_share_page(
    ui: &MainWindow,
    share_page: &share::Page,
    cal: &calibre::Page,
    syncer: &Syncer,
) {
    share::publish(ui, share_page);
    ui.set_share_calibre_on(cal.connected());
    ui.set_share_sync_word(syncer.word().into());
    let from_calibre = cal.notice();
    if !from_calibre.is_empty() {
        ui.set_share_notice(from_calibre.into());
    }
}

/// The Reading progress sync page, whole.
///
/// Every string is composed in `libra2-ui/src/kosync.rs`, which is the module the READER
/// shares with this launcher, so a sentence a reader meets on this page and a
/// sentence they meet in a book are the same sentence.
fn publish_sync(ui: &MainWindow, s: &Syncer) {
    let a = &s.account;
    ui.set_sync_server(a.server.as_str().into());
    ui.set_sync_username(
        if a.username.is_empty() { kosync::NOT_SET } else { a.username.as_str() }.into(),
    );
    // SIX BULLETS AND NOT ONE PER CHARACTER. This device does not keep the
    // password - only its MD5 - so it could not draw the right number if it
    // wanted to, and a length is the one thing a mask must not leak. The
    // bullet is `wifi::MASK`, which is the character all three of this image's
    // faces actually have a glyph for (see libra2-launcher/src/wifi.rs).
    let key_or_pending = !a.userkey.is_empty() || !s.pending_key.is_empty();
    ui.set_sync_password(
        if key_or_pending { wifi::mask("......") } else { kosync::NOT_SET.to_string() }.into(),
    );
    ui.set_sync_register_word(kosync::REGISTER_WORD.into());
    ui.set_sync_register_label(kosync::register_label(a.logged_in()).into());
    ui.set_sync_login_word(
        if a.logged_in() { kosync::LOGOUT_WORD } else { kosync::LOGIN_WORD }.into(),
    );
    ui.set_sync_login_label(kosync::login_label(a.logged_in()).into());
    ui.set_sync_on(a.on);
    ui.set_sync_last(s.last.line(now_seconds()).into());
    ui.set_sync_notice(s.notice.as_str().into());
    // The sheet's own two properties are NOT set here. `close_keyboard` is the
    // one place any sheet is put away and it knows nothing about this state,
    // so a publish that reopened a sheet that function had just closed would
    // be a board nobody could get rid of.
}

/// Get books: the two children this page can have out, and the state under it.
///
/// TWO SLOTS, one for a feed and one for a book, because they are two
/// different waits. A feed is a document that arrives in a second and the page
/// cannot draw until it has; a book is a file that takes a minute and the
/// reader is meant to keep browsing while it comes. One slot would have made
/// the second impossible, and a page that froze for a minute after a press
/// would be a page nobody used twice.
struct Catalogues {
    page: opds::Page,
    helper: String,
    /// Where the helper writes a feed for this launcher to read. On p1, and
    /// cache-class: a feed is one catalogue's answer at one moment.
    feed_file: PathBuf,
    /// The library directory on the card, where the shelf is kept. None with
    /// no card mounted, and then NOTHING IS WRITTEN: a file on p1 would look
    /// durable, would be destroyed by the next flash, and would shadow the
    /// real one when the card came back (libra2-ui/src/prefs.rs's rule).
    dir: Option<PathBuf>,
    /// Where a downloaded book goes, before the catalogue's own directory.
    books: PathBuf,

    /// The feed fetch. Only its stderr is read as it goes: the feed itself is
    /// a file, so there is nothing on stdout worth streaming.
    child: Option<Child>,
    err: Option<update::Feed>,
    stderr: String,

    /// The download.
    dl: Option<Child>,
    dl_out: Option<update::Feed>,
    dl_err: Option<update::Feed>,
    dl_stderr: String,
    /// True for one pass after a book has landed, so the loop walks the card
    /// once and My Library has the book.
    landed: bool,
}

impl Catalogues {
    fn new(dir: Option<PathBuf>, books: PathBuf) -> Catalogues {
        let shelf = match &dir {
            Some(d) => opds::load(d),
            // With no card there is no file to read, so the device's own five
            // are offered. Nothing is written and nothing is lost: the card's
            // own shelf is read again the moment it comes back.
            None => opds::shipped(),
        };
        Catalogues {
            page: opds::Page::new(shelf),
            helper: opds::helper(),
            feed_file: PathBuf::from(opds::feed_file()),
            dir,
            books,
            child: None,
            err: None,
            stderr: String::new(),
            dl: None,
            dl_out: None,
            dl_err: None,
            dl_stderr: String::new(),
            landed: false,
        }
    }

    /// The card is or is not there, as of now.
    ///
    /// CALLED WHEN THE PAGE OPENS, and it has to be. This state is built once
    /// at start, and a device that booted with no card in it would otherwise
    /// offer the five it ships with for the rest of the session and never see
    /// the shelf the reader had actually saved. The other way round matters
    /// too: with the card gone there is nowhere to write, and the page says so
    /// rather than appearing to remember something it cannot.
    fn remount(&mut self, dir: Option<PathBuf>) {
        let same = match (&self.dir, &dir) {
            (Some(a), Some(b)) => a == b,
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.page.shelf = match &dir {
            Some(d) => opds::load(d),
            None => opds::shipped(),
        };
        self.dir = dir;
    }

    /// Write the shelf back, and say so when it cannot be.
    fn save(&mut self) {
        let Some(dir) = self.dir.clone() else {
            self.page.notice =
                "The card is not there, so this catalogue is only remembered until the device \
                 restarts."
                    .to_string();
            return;
        };
        if let Err(e) = opds::save(&self.page.shelf, &dir) {
            say!("libra2-launcher2: opds: {e}");
            self.page.notice = "The catalogues could not be saved to the card.".to_string();
        }
    }

    /// Ask for a feed.
    ///
    /// One at a time, and a second ask while one is out is DROPPED with a log
    /// line rather than queued: the ask is a reader pressing a row, and a
    /// reader who pressed twice meant the page to answer once.
    fn fetch(&mut self, job: opds::Job) {
        if self.child.is_some() {
            say!(
                "libra2-launcher2: opds: {:?} is already out, so {job:?} is not started",
                self.page.running
            );
            return;
        }
        let url = job.url().to_string();
        if let Err(why) = opds::check_url(&url) {
            self.page.notice = why;
            return;
        }
        let dest = self.feed_file.to_string_lossy().to_string();
        match Command::new(&self.helper)
            .arg("fetch")
            .arg(&url)
            .arg(&dest)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(mut child) => {
                say!("libra2-launcher2: opds: {} fetch {url}", self.helper);
                self.err = update::Feed::new(child.stderr.take());
                self.stderr.clear();
                self.child = Some(child);
                self.page.notice = job.line();
                self.page.running = Some(job);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // An image built without the fetcher. Said plainly, because a
                // page that offered catalogues it could never reach would be a
                // page telling a lie.
                say!("libra2-launcher2: opds: there is no {} on this device", self.helper);
                self.page.notice =
                    "This device cannot fetch catalogues. Books can still arrive over the \
                     cable, from Connect to computer."
                        .to_string();
            }
            Err(e) => {
                say!("libra2-launcher2: opds: cannot run {}: {e}", self.helper);
                self.page.notice = format!("The catalogue fetcher could not be run: {e}");
            }
        }
    }

    /// Ask for the feed page either side of the one the reader is on, if the
    /// list is near either end of what has been loaded (round 59).
    ///
    /// THE FETCH IS BEHIND THE READER and it is the same fetch a press on the
    /// end of the bar makes: one code path, so a page that arrives this way
    /// and a page that arrives by a press are joined to the list identically.
    /// `fetch` drops a second ask while one is out and says so in the log, so
    /// a reader paging quickly cannot start a queue of them.
    ///
    /// NEXT BEFORE PREVIOUS. A reader who has walked forward through a list is
    /// going to keep walking forward; the earlier page matters on the one
    /// press that entered a feed part way through, and it is still asked for
    /// on the next turn of the page if it was skipped here.
    fn top_up(&mut self) {
        if self.child.is_some() {
            return;
        }
        if let Some(url) = self.page.wants_more().map(str::to_string) {
            self.fetch(opds::Job::More(url, opds::Join::After));
            return;
        }
        if let Some(url) = self.page.wants_earlier().map(str::to_string) {
            self.fetch(opds::Job::More(url, opds::Join::Before));
        }
    }

    /// Ask for a book.
    fn download(&mut self, title: &str, url: &str, dest: PathBuf, size: Option<u64>) {
        if self.dl.is_some() {
            self.page.notice = "One book is already coming down. It will say when it has \
                                landed."
                .to_string();
            return;
        }
        let want = size.map(|n| n.to_string()).unwrap_or_else(|| "-".to_string());
        match Command::new(&self.helper)
            .arg("download")
            .arg(url)
            .arg(&dest)
            .arg(&want)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(mut child) => {
                say!(
                    "libra2-launcher2: opds: {} download {url} -> {}",
                    self.helper,
                    dest.display()
                );
                self.dl_out = update::Feed::new(child.stdout.take());
                self.dl_err = update::Feed::new(child.stderr.take());
                self.dl_stderr.clear();
                self.dl = Some(child);
                self.page.notice.clear();
                self.page.download = Some(opds::Download {
                    title: title.to_string(),
                    dest,
                    progress: opds::Progress { so_far: 0, total: size },
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                say!("libra2-launcher2: opds: there is no {} on this device", self.helper);
                self.page.notice = "This device cannot download books.".to_string();
            }
            Err(e) => {
                say!("libra2-launcher2: opds: cannot run {}: {e}", self.helper);
                self.page.notice = format!("The download could not be started: {e}");
            }
        }
    }

    /// Drain both children, reap whichever has gone, and act on it. Returns
    /// whether anything changed, so the caller republishes once.
    fn poll(&mut self) -> bool {
        let mut changed = self.poll_feed();
        changed |= self.poll_download();
        changed
    }

    fn poll_feed(&mut self) -> bool {
        let mut changed = false;
        if let Some(err) = self.err.as_mut() {
            for line in err.drain() {
                self.stderr.push_str(&line);
                self.stderr.push('\n');
            }
        }
        let done = match self.child.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(status))) => Some(status.success()),
            Some(Err(e)) => {
                say!("libra2-launcher2: opds: cannot reap the fetcher: {e}");
                Some(false)
            }
            _ => None,
        };
        let Some(ok) = done else { return changed };
        if let Some(mut err) = self.err.take() {
            for line in err.finish() {
                self.stderr.push_str(&line);
                self.stderr.push('\n');
            }
        }
        self.child = None;
        let stderr = std::mem::take(&mut self.stderr);
        let Some(job) = self.page.running.take() else {
            say!("libra2-launcher2: opds: a fetch finished that nothing had started");
            return true;
        };
        if !ok {
            say!("libra2-launcher2: opds: {}", stderr.trim_end());
            self.page.notice = opds::reason(&stderr);
            return true;
        }
        let accepted = self.arrived(job);
        // AND THE PAGE EITHER SIDE OF WHAT JUST LANDED (round 59). A feed
        // entered part way through - which is what a catalogue's `previous`
        // link says has happened - pulls the earlier page in behind the
        // reader, and a list that is still short of two pages ahead pulls the
        // next one. It stops on its own: `wants_more` is false the moment
        // there are two pages of rows past the one on the glass.
        if accepted {
            self.top_up();
        }
        changed = true;
        changed
    }

    /// A feed, or a description document, has landed. Read it.
    /// Only an accepted feed may trigger another automatic fetch.
    fn arrived(&mut self, job: opds::Job) -> bool {
        let text = match std::fs::read_to_string(&self.feed_file) {
            Ok(t) => t,
            Err(e) => {
                say!(
                    "libra2-launcher2: opds: cannot read {}: {e}",
                    self.feed_file.display()
                );
                self.page.notice =
                    "The catalogue answered, but this device could not read what it sent."
                        .to_string();
                return false;
            }
        };
        match job {
            opds::Job::Describe(_, terms) => {
                // A description document, which is not a feed: it says how the
                // catalogue is searched, and the search itself is the next
                // fetch.
                match opds::opensearch_template(&text) {
                    Ok(template) => match opds::expand(&template, &terms) {
                        Ok(url) => {
                            self.page.template = Some(template);
                            self.fetch(opds::Job::Search(url, terms));
                        }
                        Err(why) => self.page.notice = why,
                    },
                    Err(why) => self.page.notice = why,
                }
                false
            }
            opds::Job::Enter(url) => match opds::parse(&text, &url) {
                Ok(feed) => {
                    self.page.enter(&url, feed);
                    self.page.notice.clear();
                    true
                }
                Err(why) => { self.page.notice = why; false },
            },
            opds::Job::Search(url, terms) => match opds::parse(&text, &url) {
                Ok(feed) => {
                    // A SEARCH GOES ONE DEEPER rather than replacing the
                    // catalogue's own feed, so the back chevron out of a
                    // result set lands on the catalogue a reader searched
                    // rather than on the shelf. The terms come with it because
                    // the chip over these rows has to say what they are.
                    self.page.enter(&url, feed);
                    self.page.searched = terms;
                    self.page.notice.clear();
                    true
                }
                Err(why) => { self.page.notice = why; false },
            },
            opds::Job::More(url, join) => match opds::parse(&text, &url) {
                Ok(feed) => {
                    // THE CATALOGUE CONTINUES (round 59): the page that
                    // arrived is JOINED to the list rather than put on the
                    // glass in place of it, so a feed the reader has walked
                    // four pages of is one list of a hundred and twenty rows
                    // and the rail's thumb says so.
                    match join {
                        opds::Join::After => self.page.append(feed),
                        opds::Join::Before => self.page.prepend(feed),
                    }
                    self.page.notice.clear();
                    true
                }
                // A FETCH THAT FAILED SAYS SO AND THE LIST STAYS. Nothing is
                // dropped and nothing is replaced: the rows on the glass are
                // the rows that were on it, and the band under them says what
                // the catalogue did.
                Err(why) => { self.page.notice = why; false },
            },
        }
    }

    fn poll_download(&mut self) -> bool {
        let mut changed = false;
        if let Some(out) = self.dl_out.as_mut() {
            let lines = out.drain();
            for line in lines {
                if let Some(p) = opds::parse_progress(&line) {
                    if let Some(d) = self.page.download.as_mut() {
                        // THE TOTAL THE HELPER ECHOES IS THE ONE IT WAS GIVEN,
                        // so the one already on the page is kept: a catalogue
                        // that published no length must not have one invented
                        // between here and the band.
                        d.progress.so_far = p.so_far;
                        if d.progress.total.is_none() {
                            d.progress.total = p.total;
                        }
                        changed = true;
                    }
                }
            }
        }
        if let Some(err) = self.dl_err.as_mut() {
            for line in err.drain() {
                self.dl_stderr.push_str(&line);
                self.dl_stderr.push('\n');
            }
        }
        let done = match self.dl.as_mut().map(|c| c.try_wait()) {
            Some(Ok(Some(status))) => Some(status.success()),
            Some(Err(e)) => {
                say!("libra2-launcher2: opds: cannot reap the download: {e}");
                Some(false)
            }
            _ => None,
        };
        let Some(ok) = done else { return changed };
        if let Some(mut out) = self.dl_out.take() {
            for line in out.finish() {
                if let Some(p) = opds::parse_progress(&line) {
                    if let Some(d) = self.page.download.as_mut() {
                        d.progress.so_far = p.so_far;
                    }
                }
            }
        }
        if let Some(mut err) = self.dl_err.take() {
            for line in err.finish() {
                self.dl_stderr.push_str(&line);
                self.dl_stderr.push('\n');
            }
        }
        self.dl = None;
        let stderr = std::mem::take(&mut self.dl_stderr);
        let book = self.page.download.take();
        match (ok, book) {
            (true, Some(d)) => {
                let where_it_is = d.dest.parent().unwrap_or(&self.books).to_path_buf();
                // WHICH EPUB IT IS, asked of the file: a feed does not always
                // say (7 September 2026). An EPUB 2 on a device set to EPUB 3
                // only is not kept, and the band says so; `landed` stays false
                // for it, so nothing is walked for a book that is not there.
                let is_epub = d.dest.extension().and_then(|x| x.to_str()) == Some("epub");
                let version = if is_epub { epub::version(&d.dest).ok() } else { None };
                if let Some(v) = &version {
                    say!("libra2-launcher2: opds: {} is EPUB {v}", d.dest.display());
                }
                let epub2 = version.as_deref().map(|v| v.starts_with('2')).unwrap_or(false);
                if self.page.epub3_only && epub2 {
                    match std::fs::remove_file(&d.dest) {
                        Ok(()) => say!(
                            "libra2-launcher2: opds: {} removed: EPUB 2, and downloads are EPUB 3 \
                             only",
                            d.dest.display()
                        ),
                        Err(e) => say!(
                            "libra2-launcher2: opds: cannot remove {}: {e}",
                            d.dest.display()
                        ),
                    }
                    self.page.notice = opds::epub2_landed(&d.title);
                    return true;
                }
                self.page.notice = opds::arrived_line(&d.title, &where_it_is, version.as_deref());
                // The card is walked once, by the loop, on the next pass. It
                // is NOT walked here: this is inside a borrow of this state,
                // and the walk publishes three other screens.
                self.landed = true;
            }
            (true, None) => {
                say!("libra2-launcher2: opds: a download finished that nothing had started")
            }
            (false, _) => {
                say!("libra2-launcher2: opds: {}", stderr.trim_end());
                self.page.notice = opds::reason(&stderr);
            }
        }
        true
    }

    /// Has a book landed since the last look? Answers once per book.
    fn took(&mut self) -> bool {
        std::mem::take(&mut self.landed)
    }
}

/// Push the Wi-Fi state at the UI.
///
/// A wrapper, and a thin one on purpose: the publishing itself lives in
/// libra2-launcher/src/wifi.rs so that the preview harness and the hit test call the SAME
/// function rather than a copy of it. A harness with its own publisher would
/// be showing the owner a screen composed by code the device does not run,
/// which is the fault the weather round's harness records committing three
/// times.
fn publish_wifi(ui: &MainWindow, r: &Radio) {
    wifi::publish(ui, &r.page);
}

/// Raise the login page for whatever the state machine has opened.
///
/// The same three things raising a sheet does, and for the same three reasons:
/// a fresh board so a shift locked by the last thing typed does not capitalise
/// the first character of this one, the commit word the surface actually
/// wants, and touch shut off for 800 ms because the panel takes a few hundred
/// milliseconds to show the page and the reader's next tap is aimed at what
/// was on the glass when they started moving.
fn raise_wifi_login(
    ui: &MainWindow,
    board: &board::Board,
    kb: &mut keyboard::Keyboard,
    r: &Radio,
) {
    *kb = keyboard::Keyboard::new(WIFI_COMMIT);
    ui.set_commit_label(WIFI_COMMIT.into());
    publish_keyboard(ui, board, kb);
    board.highlight(board::CLEAR);
    let ssid = r.page.login.as_ref().map(|l| l.ssid.clone()).unwrap_or_default();
    ui.set_wifi_login_ssid(ssid.into());
    ui.set_wifi_password("".into());
    ui.set_wifi_mask("".into());
    ui.set_screen("wifi-login".into());
}

/// Leave the login page, which puts the board away with it.
///
/// It closes by CHANGING SCREEN rather than by clearing a flag, because it is
/// a screen: the TextInputs go with it, Slint's own focus global follows, and
/// ui/app.slint stops drawing the keyboard. The same chain the sheets walk,
/// reached from the other end.
///
/// The board goes back to the rename sheet's commit word on the way out, for
/// the reason the place sheet puts it back too: the next surface to raise the
/// board must not inherit "Join" from this one.
fn close_wifi_login(ui: &MainWindow, board: &board::Board, kb: &mut keyboard::Keyboard) {
    ui.set_wifi_login_ssid("".into());
    ui.set_wifi_password("".into());
    ui.set_wifi_mask("".into());
    *kb = keyboard::Keyboard::new(RENAME_COMMIT);
    ui.set_commit_label(RENAME_COMMIT.into());
    publish_keyboard(ui, board, kb);
    board.highlight(board::CLEAR);
    // Back to the list, which is where both routes onto this page start.
    ui.set_screen("wifi-join".into());
}

/// Does this screen own the on-screen keyboard?
///
/// TWO SCREENS DO, and the terminal has to know, which is the reason this
/// exists. Leaving the terminal page puts its board away and puts the rename
/// sheet's commit word back - and the magnifier is in the top bar of every
/// screen including that one, so "open the terminal, tap the magnifier" walked
/// straight onto the search page and then had its Go key relabelled Rename by
/// the terminal shutting down behind it.
///
/// Named here rather than tested inline, so the set is one list rather than a
/// pair of string comparisons in the middle of the loop.
fn owns_board(screen: &str) -> bool {
    screen == "search" || screen == "wifi-login"
}

/// Raise the search page, with the board and the index behind it.
///
/// The three things raising a keyboard surface always does - a fresh board so a
/// shift locked by the last thing typed does not capitalise this one, the
/// commit word this surface wants, and touch shut off for 800 ms because the
/// panel takes a few hundred milliseconds to show the page - and one more that
/// is this page's own: THE INDEX IS BUILT HERE, once, rather than per
/// keystroke. It walks the card, which is the only part of search that touches
/// a disk at all.
fn raise_search(
    ui: &MainWindow,
    board: &board::Board,
    kb: &mut keyboard::Keyboard,
    finder: &mut search::Page,
    apps: &[InstalledApp],
    root: &Path,
    mounted: bool,
) {
    let mut index = search::Index::default();
    if mounted {
        index.add_books(root);
    } else {
        // Not an error and not silent: with no card there are no books, and
        // the reader is owed the reason rather than an empty BOOKS band.
        say!("libra2-launcher2: search: no card is mounted, so there are no books to find");
    }
    index.add_apps(apps);
    index.add_settings();
    finder.index = index;
    // ROUND 55: the word indexes on the card, read ONCE when the page opens,
    // which is where the walk of the card is already paid for. It is one
    // readdir and one small header per book, and the whole of what a query
    // then needs to know is which files to ask.
    finder.shelf = if mounted {
        words::Shelf::read(&words::dir(Path::new(sysfs::BOOKS_MOUNT)))
    } else {
        words::Shelf::default()
    };
    for why in &finder.shelf.faults {
        say!("libra2-launcher2: search: {why}");
    }
    finder.typed("");
    search::publish(ui, finder);

    *kb = keyboard::Keyboard::new(SEARCH_COMMIT);
    ui.set_commit_label(SEARCH_COMMIT.into());
    publish_keyboard(ui, board, kb);
    board.highlight(board::CLEAR);
    ui.set_search_query("".into());
    // Where back goes. The magnifier is on every screen, so the answer is
    // wherever the reader was - the same arrangement the terminal page keeps.
    ui.set_search_from(ui.get_screen());
    ui.set_open_card("".into());
    ui.set_screen("search".into());
}

/// Leave the search page, which puts the board away with it.
///
/// It closes by CHANGING SCREEN rather than by clearing a flag, because it is a
/// screen: the TextInput goes with it, Slint's own focus global follows, and
/// ui/app.slint stops drawing the keyboard.
fn close_search(ui: &MainWindow, board: &board::Board, kb: &mut keyboard::Keyboard) {
    ui.set_search_query("".into());
    *kb = keyboard::Keyboard::new(RENAME_COMMIT);
    ui.set_commit_label(RENAME_COMMIT.into());
    publish_keyboard(ui, board, kb);
    board.highlight(board::CLEAR);
}

/// Push the board at the UI.
///
/// Called when the LAYER changes and not on an ordinary keystroke. That is a
/// refresh decision: replacing this model dirties all forty six key
/// rectangles, and a character that repainted the whole band would cost a
/// full-height update per letter.
///
/// It publishes the band's TOP as well as the caps, because the two move
/// together: the terminal key strip makes the band one row taller, and a paper
/// rectangle that stayed where it was would leave the strip drawn on the page
/// above it with the navigation bar showing through.
/// A whole board onto the screen, through the model the UI already holds.
///
/// The mapping and the row-wise update both live in libra2-launcher/src/board.rs, which is
/// also what libra2-hittest/src/main.rs and libra2-preview/src/main.rs use, so the board a
/// harness draws is the board the device draws.
fn publish_keyboard(ui: &MainWindow, board: &board::Board, kb: &keyboard::Keyboard) {
    board.publish(ui, kb);
}

/// Put the sheet away, which puts the board away with it.
///
/// The board's own visibility is NOT a flag of ours: ui/app.slint shows it
/// while `TextInputInterface.text-input-focused` is true, which is Slint's own
/// built-in global and the pattern its `examples/virtual_keyboard` uses. So
/// closing the sheet destroys the TextInput, focus goes, and the keyboard
/// follows without anything here having to remember to hide it. The next
/// consumer gets the same behaviour for free, which is the whole point.
/// It closes BOTH sheets, and that is not tidiness. Every path that puts a
/// sheet away - an app exiting, a screen change, a commit - calls this one
/// function, so a second sheet added later cannot be the one somebody forgot
/// to close on the route they did not think of.
fn close_keyboard(ui: &MainWindow, board: &board::Board) {
    ui.set_rename_open(false);
    ui.set_rename_notice("".into());
    ui.set_rename_text("".into());
    ui.set_place_open(false);
    ui.set_place_text("".into());
    // The third sheet, round 29's. All three are put away here rather than
    // each by its own route, so no path can leave one of them standing over a
    // page that has moved on.
    ui.set_opds_ask_open(false);
    ui.set_opds_ask_text("".into());
    ui.set_opds_ask_notice("".into());
    // The fourth, round 30's. Same reason again: one function, every sheet.
    ui.set_cloud_ask_open(false);
    ui.set_bt_name_open(false);
    ui.set_sync_ask_open(false);
    ui.set_sync_ask_text("".into());
    ui.set_sync_ask_notice("".into());
    board.highlight(board::CLEAR);
}

/// Do the rename the sheet is holding. Returns true when the sheet should
/// close.
///
/// The two classes of refusal are answered in different places, deliberately.
///
/// A NAME PROBLEM - empty, hidden, a character the card cannot store, a name
/// something else already has - is answered inside the sheet, which stays open
/// with the typing still in it. The reader is one edit away from a name that
/// works, and closing the sheet would throw away half a minute of typing on a
/// panel where every keystroke costs a repaint.
///
/// A FILE problem - it is gone, or it is not the file that was listed any
/// more - is answered on the library page, and the sheet closes. Retrying
/// cannot help: the thing being renamed is not there. That is the same place
/// and the same voice a refused delete uses.
/// Walk the card again and refill both lists from it.
///
/// A rename or a delete in Manage books changes the card, and the card is what
/// My Library IS: the index behind the tabs has to be read again or the next
/// visit draws a row for a book that is not there any more. One function, so
/// the two destructive paths cannot come to disagree about what happens after
/// a file changes.
fn refill_after_change(
    ui: &MainWindow,
    lib: &mut Manage,
    shelf: &mut Shelf,
    apps: &[InstalledApp],
) {
    let data = face::dir(card_is_mounted());
    shelf.rescan(Some(&data));
    lib.fill(&shelf.books, shelf.sort);
    publish_manage(ui, lib, apps);
    publish_shelf(ui, shelf);
}

fn commit_rename(
    ui: &MainWindow,
    lib: &mut Manage,
    shelf: &mut Shelf,
    apps: &[InstalledApp],
    renaming: &mut Option<Renaming>,
    to: &str,
) -> bool {
    let Some(r) = renaming.as_ref() else { return true };
    let here = r.dir.clone();
    match files::rename(&here, &r.from, to, r.id) {
        Ok(()) => {
            say!(
                "libra2-launcher2: library: renamed {} {:?} to {:?} in {}",
                if r.is_dir { "folder" } else { "file" },
                r.from,
                to,
                here.display()
            );
            *renaming = None;
            lib.notice.clear();
            refill_after_change(ui, lib, shelf, apps);
            true
        }
        Err(e @ (files::RenameError::Gone | files::RenameError::Changed)) => {
            say!(
                "libra2-launcher2: library: {:?} was not renamed: {e:?}",
                r.from
            );
            lib.notice = e.message();
            *renaming = None;
            refill_after_change(ui, lib, shelf, apps);
            true
        }
        Err(e) => {
            say!(
                "libra2-launcher2: library: {:?} was not renamed: {e:?}",
                r.from
            );
            ui.set_rename_notice(e.message().into());
            false
        }
    }
}

/// Render whatever changed and put it on the panel.
///
/// Pulled out of the loop because the press-feedback flow needs the same three
/// lines three times per keystroke, and a second copy of the damage-rect
/// clamping is the last thing this file needs.
/// Returns whether the render painted anywhere inside the terminal's grid.
///
/// That answer is the whole of the arrangement between Slint and
/// libra2-ui/src/termdraw.rs. The grid is written into this same surface by code Slint
/// knows nothing about, so the one thing that can go wrong is Slint painting
/// over it - a quick-settings card opening across the page, a screen change,
/// the whole window on a resume - and leaving the terminal's own idea of
/// what is on the glass a frame out of date. Rather than trying to predict
/// which of those can happen, the loop asks the render itself and redraws the
/// whole grid when the answer is yes.
fn draw_and_blit(
    window: &Rc<MinimalSoftwareWindow>,
    panel: &fb::Framebuffer,
    frame: &mut Vec<Rgb565Pixel>,
    lw: usize,
    lh: usize,
    zones: &twotone::Zones,
    refresh: refresh::Refresh,
    complete: bool,
) -> (bool, Option<u32>) {
    let (tx, ty, tw, th) = termdraw::area();
    let mut over_terminal = false;
    // One content update per pass, including full screen transitions.
    // Slint's damage region can come back as several rectangles and the zone
    // cut turns each of those into several more; sending an ioctl per piece
    // would be a working-buffer build and a waveform drive per piece. The
    // scope unions them and asks once. See fb::Framebuffer::paint.
    let marker = panel.paint(refresh, |paint| {
        window.draw_if_needed(|renderer| {
            if complete {
                // A quick panel or newly inserted list rail changes layout and coverage.
                // Settle the layout before publishing one complete, non-flashing frame.
                renderer.set_repaint_buffer_type(RepaintBufferType::NewBuffer);
                renderer.render(&mut frame[..], lw);
            }
            let region = renderer.render(&mut frame[..], lw);
            if complete {
                renderer.set_repaint_buffer_type(RepaintBufferType::ReusedBuffer);
            }
            for (origin, size) in region.iter() {
                // Clamped, not cast: see span(). A negative origin cast
                // straight to usize is a slice panic, and this binary aborts
                // on panic.
                let Some((x0, x1)) = span(origin.x, size.width, lw) else { continue };
                let Some((y0, y1)) = span(origin.y, size.height, lh) else { continue };
                if x0 < tx + tw && x1 > tx && y0 < ty + th && y1 > ty {
                    over_terminal = true;
                }
                if refresh.flashes() {
                    continue;
                }
                // Rect, not row-at-a-time: see fb::blit_rect for the
                // measurement. Cut on the zone boundaries, so the part of it
                // that repaints under a finger goes down two-tone and the rest
                // keeps its greys. The pieces tile the rectangle exactly, so
                // the same pixels are written: see libra2-ui/src/twotone.rs.
                //
                // The cut also decides the waveform. A pass whose every piece
                // came back quantised is a pass the launcher knows is two
                // level, and that is the one it can ask for DU on; one piece
                // with greys in it takes the whole pass back to AUTO.
                for ((px, py, pw, ph), mode) in zones.split((x0, y0, x1 - x0, y1 - y0)) {
                    paint.rect_quantised(frame, lw, px, py, pw, ph, mode);
                }
            }
        });
        // Clearing whitened every panel pixel, regardless of Slint damage.
        // Preserve the same zone-specific quantisation on the complete frame.
        if refresh.flashes() {
            for ((x, y, w, h), mode) in zones.split((0, 0, lw, lh)) {
                paint.rect_quantised(frame, lw, x, y, w, h, mode);
            }
            over_terminal = true;
        }
    });
    (over_terminal, marker)
}

/// The keyboard's half of the six-step press flow, wired to the real panel.
///
/// press.rs owns the ORDER and knows nothing about framebuffers; this owns the
/// framebuffer and knows nothing about the order. The split is what lets the
/// order be tested on a build host with no panel at all.
struct KeyPaint<'a> {
    board: &'a board::Board,
    window: &'a Rc<MinimalSoftwareWindow>,
    panel: &'a fb::Framebuffer,
    frame: &'a mut Vec<Rgb565Pixel>,
    lw: usize,
    lh: usize,
    /// The two-tone rectangles for the page the board is on. Computed once
    /// per pass by the loop rather than per paint, because they cannot change
    /// under a keystroke: the effect that would change them - a screen
    /// change, a sheet closing - also takes the board away.
    zones: &'a twotone::Zones,
    /// What each of this flow's paints asks the driver for.
    ///
    /// Always the in-page partial, and it does not go through
    /// `refresh::Tracker` for the same reason `zones` is computed once per
    /// pass: a keystroke cannot change the screen. The effects that would - a
    /// screen change, a sheet closing - take the board away, and the flow runs
    /// AFTER the pass's own paint, which is where the tracker has already had
    /// its say. Quantised keys then take it to DU inside the paint scope,
    /// which is where the board's own two-level pixels are known about.
    refresh: refresh::Refresh,
    /// Raised if any of this flow's three paints reached the terminal's grid,
    /// so the loop redraws it afterwards. The board is below the grid and
    /// never overlaps it today; this is here because "never overlaps" is a
    /// property of two sets of numbers rather than of the code, and the cost
    /// of being sure is one boolean.
    over_terminal: &'a Cell<bool>,
}

impl press::Press for KeyPaint<'_> {
    fn highlight(&mut self, key: i32) {
        // Two rows of the model at most - the cap coming up and the cap going
        // down - and therefore two key rectangles dirtied. Nothing is drawn
        // here and nothing may be: see press.rs.
        self.board.highlight(key);
    }

    fn flush(&mut self) {
        self.window.request_redraw();
        let hit = draw_and_blit(
            self.window,
            self.panel,
            self.frame,
            self.lw,
            self.lh,
            self.zones,
            self.refresh,
            false,
        );
        self.over_terminal.set(self.over_terminal.get() || hit.0);
    }
}

/// Run an app in the foreground with the environment the contract grants it,
/// and hand it the panel for the duration.
///
/// The panel is CONSUMED and a fresh one returned. That is the fix for the
/// field bug where nothing repainted after any app exited: while an app runs,
/// the launcher must not be an opener of /dev/fb0, or the driver's userspace
/// open count never reaches zero and the mxcfb explicit-update latch never
/// releases. panel.rs has the whole mechanism and the measurement.
///
/// The input nodes are a different story, and an earlier version of this
/// comment told it backwards: it claimed "the launcher holds no input node
/// open while it runs", which was never true and was contradicted by the
/// comment at the call site. The launcher keeps every evdev node it opened at
/// startup, for its whole life. Nothing competes for events even so, because
/// evdev gives each opener its own queue rather than handing an event to one
/// reader: the app sees every event we see. What it costs is a BACKLOG on our
/// side, which the call site discards on return so that a tap made inside the
/// app cannot relaunch something on the way home.
/// Put the hand-over card on the glass, and do not come back until it is
/// there.
///
/// It used to answer where the reader had come from as well, by reading the
/// screen at the moment the card went up. It does not any more: that moment is
/// a pass or more after the tap, and `handover::back_to` has what that cost.
/// The screen travels with the request now.
///
/// This is the launcher's LAST act before [`launch`] drops the framebuffer, and
/// the order is the whole of it: draw, wait, then hand over. libra2-launcher/src/handover.rs
/// has why the wait cannot be an ioctl on this board and what the number is
/// made of.
fn show_handover(
    ui: &MainWindow,
    window: &Rc<MinimalSoftwareWindow>,
    panel: &fb::Framebuffer,
    frame: &mut Vec<Rgb565Pixel>,
    lw: usize,
    app_name: &str,
    tracker: &mut refresh::Tracker,
) {
    handover::publish(ui, app_name);

    // TWO RENDER PASSES, ONE BLIT.
    //
    // Two passes because this screen has never been laid out before and the
    // first pass is what settles it; everywhere else in this loop the next
    // pass patches whatever moved, and here there is no next pass - the
    // process hands the panel over instead. The preview harness renders every
    // shot the same way and for the same reason.
    //
    // One blit because the update has to be one update. Both passes write into
    // the same surface and nothing goes to the panel until they are done, so
    // deferred-io sees a single run of stores inside a single window and the
    // driver is handed one damage rectangle.
    for _ in 0..2 {
        window.request_redraw();
        window.draw_if_needed(|renderer| {
            renderer.render(&mut frame[..], lw);
        });
    }

    // The whole panel, unconditionally, and NOT the damage region. Same rule
    // as the return-from-an-app repaint below: a region describes what our
    // scene changed, and what has to be true here is that every row of the
    // glass carries the card. This is also what makes the update one
    // rectangle rather than several. GC16 full, because the card replaces a
    // page and a page under a card is exactly the residue that would show
    // through it.
    let reason = tracker.paint(handover::SCREEN, refresh::Trigger::Handover);
    let marker = panel.paint(refresh::for_reason(reason), |paint| {
        paint.frame(frame, lw);
    });

    // And now the only part that can go wrong quietly. Close /dev/fb0 before
    // the card has been DRIVEN and the app opens it, takes the mxcfb latch and
    // starts drawing over an update that never happened.
    //
    // The wait answers rather than printing (round 14j), so that the sleep
    // path can say its whole order in one line. This line is the one this path
    // has always written, word for word.
    let waited = handover::wait_for_card(panel, marker, &format!("the card for {app_name}"));
    say!(
        "libra2-launcher2: handover: the card for {app_name} is on the glass, {}",
        waited.clause()
    );
}

/// The gauge, in the words the faces put on the glass.
///
/// The pack's own `status` decides which of the two lines is drawn, and the
/// split is between DISCHARGING and everything else: "Charging", "Full" and
/// "Not charging" all mean a cable is in, which is what stock's card is
/// reporting when it says `Charging: NN%` (docs/reader-survey/photos.md 3.6).
/// A driver with no `status` attribute at all is read as off a cable, because
/// that is what a device is almost all of the time and because the framed page
/// draws a line either way.
fn face_power() -> face::Power {
    let Some((_dir, b)) = sysfs::find_battery(Path::new(sysfs::POWER_SUPPLY)) else {
        say!(
            "libra2-launcher2: face: no battery node under {}, so the face says nothing \
             about the charge",
            sysfs::POWER_SUPPLY
        );
        return face::Power::Unknown;
    };
    face::Power::from_battery(b.display_capacity(), b.status.as_deref())
}

/// A composed face, as the surface `fb::Paint::frame` blits.
///
/// The face is an 8 bit greymap and the blit speaks RGB565, so the join is
/// `grey::TABLE` - the reader's own 256 entry table, whose round trip through
/// `fb::encode` its tests measure at no worse than five levels on a panel that
/// quantises to sixteen anyway.
///
/// A SURFACE OF ITS OWN and not the Slint frame. Writing our own pixels into
/// the buffer the software renderer owns would leave them behind for the next
/// partial repaint to patch around, and the resume is exactly when that would
/// show.
fn face_surface(g: &face::Grey) -> Vec<Rgb565Pixel> {
    g.px.iter().map(|&p| Rgb565Pixel(grey::TABLE[p as usize])).collect()
}

/// The sleeping face, composed and turned into a blit surface BEFORE anybody
/// presses anything (round 14o part B).
///
/// **WHAT THIS IS FOR.** From the bench, the face path cost 1.17 s from `pm`'s
/// request to the acknowledgement. 398 ms of that is the driver driving the
/// panel and cannot be moved. The rest is a two megabyte cover read off p1, a
/// 1264 by 1680 composition and 2.1 million table lookups, and not one of them
/// depends on the moment of the press: the picture a sleeping device wears is
/// decided by which book was last read, how far into it the reader is, the
/// covers switch and the gauge. So it is made in advance and kept, and the
/// press blits it.
///
/// **ABOUT 8.5 MB**, which is the whole panel at 1680 by 1264 and four bytes
/// a pixel. That is the price, it is paid once, and it is paid on a device
/// whose floor for keeping a whole parked reader alive is
/// [`panel::MEMORY_FLOOR_KB`], whose note carries the device measurements. It is
/// dropped the moment the recipe stops matching, and the recomposition that
/// replaces it allocates the new one before it frees the old.
///
/// **AND IT IS KEPT IN THE PANEL'S OWN LAYOUT** (round 14p part A), which is
/// what turns the press into a copy: the rotation and the widening to the
/// mapping's pixel format happen HERE, at idle, on the pass that composes.
/// `libra2-ui/src/fb.rs`'s [`fb::Native`] carries that argument and the device numbers
/// behind it.
struct ReadyFace {
    /// The surface, rotated to the panel's frame and packed into its pixel
    /// format, as `fb::Paint::frame_native` copies it.
    ///
    /// NONE IS AN ANSWER AND IT IS REMEMBERED. A device with no `face.conf`
    /// and a missing splash has no picture to draw, and `face::sleeping` says
    /// so with the asset that is absent. Keeping the recipe beside an empty
    /// surface is what stops that sentence being written into the log every
    /// five seconds for the life of the device.
    surface: Option<fb::Native>,
    /// What it was composed from. A face whose recipe no longer matches is a
    /// face of the wrong book, at the wrong percentage or with the wrong
    /// charge on it, and it is never blitted.
    recipe: face::Recipe,
    prepared_at: Instant,
}

impl ReadyFace {
    /// Is the surface kept here still one this panel can be handed?
    ///
    /// The recipe carries the panel's SIZE, so an ordinary turn changes it and
    /// this is the belt beside that brace: a rotation is a runtime value on
    /// this device (round 8d) and a buffer made under Cw90 is the right number
    /// of bytes and the wrong picture under Cw270. A face that is nothing at
    /// all fits any panel, because nothing is what will be drawn.
    fn fits(&self, panel: &fb::Framebuffer) -> bool {
        match &self.surface {
            Some(native) => native.fits(panel),
            None => true,
        }
    }
}

/// How often an idle launcher asks whether the face it is keeping is still the
/// face this moment wants.
///
/// Two small file reads and a sysfs read, which is what `publish_volatile`
/// already does about twice as often; the recomposition behind it is what
/// costs, and that happens only when one of the four things in
/// [`face::Recipe`] has actually moved. Five seconds rather than one because
/// nothing in the recipe can move faster than the gauge does and the gauge is
/// a percentage.
const FACE_LOOK: std::time::Duration = std::time::Duration::from_secs(5);

/// The picture this sleeping device wears, or nothing at all.
///
/// The choosing is `face::sleeping`'s, so that both harnesses and the tests
/// can walk every answer; what is here is the four things only a running
/// launcher knows - where the reader last wrote the facts, where the cache is,
/// which asset the image installs, and what the battery says right now.
fn sleep_face(lw: usize, lh: usize, _full_screen: bool, recipe: &face::Recipe) -> Option<face::Grey> {
    // P3 FIRST AND p1 AFTER IT (reader round 11). The reader keeps its book
    // on the card now, and a device that has not yet opened one under this
    // build still has last night's book on p1.
    face::sleeping(
        &face::dir(recipe.card),
        cache_dir(),
        Path::new(face::SPLASH_SLEEP),
        (lw, lh),
        recipe.options,
        recipe.power,
    )
}

/// What a sleeping face composed at this instant would be made from.
///
/// The card is asked about ONCE and the answer is used for both halves, so the
/// directory the facts come from and the fact recorded beside them cannot
/// disagree across an eject that happens between two reads.
fn face_recipe(lw: usize, lh: usize, full_screen: bool) -> face::Recipe {
    let card = card_is_mounted();
    face::recipe(card, &face::dir(card), face_options(full_screen), face_power(), (lw, lh))
}

/// Make sure the face kept in memory is the face this moment wants, and
/// compose one when it is not.
///
/// Returns true when it composed, so the caller says so once rather than on
/// every look. A composition that comes back with no picture at all - no
/// `face.conf`, no cover and no splash - leaves NOTHING kept, so the press
/// takes the slow path and says out loud what is missing, which is what
/// `face::sleeping` already does.
fn refresh_ready_face(
    ready: &mut Option<ReadyFace>,
    panel: &fb::Framebuffer,
    lw: usize,
    lh: usize,
    full_screen: bool,
    why: &str,
) -> bool {
    let recipe = face_recipe(lw, lh, full_screen);
    if ready.as_ref().is_some_and(|r| r.fits(panel) && !recipe.background_refresh_needed(&r.recipe, r.prepared_at.elapsed())) {
        return false;
    }
    let previous = ready.as_ref().map(|r| &r.recipe);
    say!("libra2-launcher2: face recipe changed: {previous:?} -> {recipe:?}");
    let began = Instant::now();
    let Some(g) = sleep_face(lw, lh, full_screen, &recipe) else {
        // Said by `face::sleeping` already, with the asset that is missing.
        // What is added here is that nothing is being kept, because the next
        // press will take the long way round and somebody reading the log
        // should not have to work that out.
        *ready = Some(ReadyFace { surface: None, recipe, prepared_at: Instant::now() });
        say!(
            "libra2-launcher2: face: {why}: there is no picture to keep, so the next sleep \
             composes at the press"
        );
        return true;
    };
    let composed = began.elapsed().as_millis();
    // AND THE ROTATION AND THE PIXEL FORMAT HAPPEN HERE (round 14p part A).
    // The surface is composed portrait and the panel is landscape at 32 bpp,
    // and turning 2.1 million pixels through `map_xy` and widening each one is
    // the 228 to 332 ms the bench watched a press pay. It is paid on this pass
    // instead, while nobody is waiting, and the press copies.
    let surface = face_native(panel, &face_surface(&g), lw);
    let made = began.elapsed().as_millis();
    *ready = Some(ReadyFace { surface: Some(surface), recipe, prepared_at: Instant::now() });
    say!(
        "libra2-launcher2: face: {why}: the sleeping face is composed and waiting, {composed} ms \
         to compose and {} ms to the panel's own layout",
        made.saturating_sub(composed)
    );
    true
}

/// The composed face in the panel's own layout, which is what the press
/// copies.
///
/// One line, and it is a function so that both places that make a ReadyFace -
/// the idle look and the press that found none waiting - make it the same way.
fn face_native(panel: &fb::Framebuffer, surface: &[Rgb565Pixel], lw: usize) -> fb::Native {
    fb::Native::of(panel.layout(), surface, lw)
}

/// The reader's cache directory, which is p1's and is the same path on every
/// device.
///
/// `face::DIR`, named through one function because round 37 gave it three new
/// tenants - `cover.pgm`, every book's `<sha>.thumb.pgm` and the record beside
/// the powered-off face - and a path spelled at a dozen call sites is a path
/// that drifts. It is not conditional the way `face::dir` is: the data
/// directory depends on whether the card is there, and p1 is always there
/// because the launcher is running off it.
fn cache_dir() -> &'static Path {
    Path::new(face::DIR)
}

fn prepare_sleep_images(advance: bool) {
    if !card_is_mounted() || !face::Options::read(Path::new(face::HOME_CONF)).my_images { return; }
    // Select from prepared plates only: never decode an original on a sleep request.
    let plate = libra2_ui::sleepimages::prepare(Path::new(libra2_ui::sleepimages::DIR), advance);
    if advance { say!("libra2-launcher2: custom sleep image: {}", plate.as_ref().map(|p|p.display().to_string()).unwrap_or_else(||"using book cover".into())); }
}

fn face_options(full_screen: bool) -> face::Options {
    face::Options { full_screen, ..face::Options::read(Path::new(face::HOME_CONF)) }
}

/// Make sure the powered-off face on disk is this book's, and compose one when
/// it is not.
///
/// THE HALT CANNOT DRAW IT ITSELF. `S21libra2-splash stop` runs from rcK, long
/// after this process is gone and with no way to compose anything: it draws a
/// PGM. So one is left where it can find it.
///
/// **ROUND 37: THE READER MAKES IT AND THIS CHECKS IT.** Until this round the
/// launcher composed it on the way back from every app, and on the way back
/// from a BOOK that was always: the reader rewrites `face.conf` on the way out
/// because the percentage has moved, so a stamp over that file said "changed"
/// every single time, and the answer was a 1.5 MB read off a vfat card, a
/// 1264 by 1680 composition and a 2 MB write, with a finger waiting on the
/// glass. The reader now pre-renders it in the background after its first
/// frame, when it has the cover in its hands anyway, and writes down what it
/// made it from. What is left here is two small file reads and a comparison
/// (`face::off_face_is_current`).
///
/// It is still the launcher's job at the three moments the reader cannot
/// cover: at start, when the covers switch moves, and on the way INTO a sleep,
/// which is the last chance before a device that may never come back up under
/// this launcher.
///
/// The battery line in it is the reading TAKEN THEN, which is honest: e-ink
/// holds its last frame with no power, so the powered-off face is a photograph
/// of a moment and not a live gauge.
fn refresh_off_face(full_screen: bool, why: &str) {
    prepare_sleep_images(false);
    let options = face_options(full_screen);
    // TWO DIRECTORIES, AND ONLY ONE OF THEM MOVED. The book's facts are read
    // from wherever the reader last wrote them, and the cover, the pre-render
    // and its record are all on p1, because `S21libra2-splash stop` reads that
    // path during a halt from a script with nobody left to ask (reader round
    // 11).
    let from = face::dir(card_is_mounted());
    let into = cache_dir();
    if face::off_face_is_current(&from, into, options) {
        return;
    }
    let said = face::prerender(&from, into, options, face_power());
    say!("libra2-launcher2: face: {why}: {said}");
}

/// Put the sleeping face on the glass, wait for the panel to take it, and tell
/// pm.
///
/// docs/power/sleep.md section 6, step by step, and the order is the whole of
/// it: draw ONE whole frame, wait, THEN create the acknowledgement - because
/// what the acknowledgement means is "the face is on the glass" and pm writes
/// to /sys/power/state the moment it sees the file.
///
/// **ONE FRAME, AND ROUND 14J IS ABOUT THE SECOND ONE.** This drew the picture
/// and then the next pass of the loop drew a text card over it, in the gap
/// between the face and the suspend, because routing to the card had left the
/// Slint window dirty and the loop's own paint had no idea a sleep was under
/// way. The text card is deleted (`ui/screens.slint`), the page the name
/// routes is empty, and the loop paints nothing at all while `Cycle::showing`
/// is true. What is left is this: one composed greymap, one GC16 full update,
/// one fence, one ack, and one line saying so.
///
/// It is `show_handover` with a different picture and a different reason to
/// wait, and the two are deliberately the same shape: both go down as a GC16
/// full update over the whole panel, and both fence on that update through
/// `handover::wait_for_card` before anything else happens. Section 6 item 3
/// says to wait the same way as the hand-over card and this is that way, which
/// since round 16a is the driver's own `MXCFB_WAIT_FOR_UPDATE_COMPLETE` rather
/// than a sleep. libra2-launcher/src/handover.rs has the whole argument, the bound on the wait
/// and the fallback for a kernel that has no such ioctl.
///
/// This frame is held for longer than any other this launcher draws: e-ink
/// keeps its last image with no power, so what is here when the suspend write
/// returns is what the device wears on a shelf for a fortnight.
fn show_sleep_card(
    ui: &MainWindow,
    panel: &fb::Framebuffer,
    lw: usize,
    cycle: &mut power::Cycle,
    reason: power::Reason,
    dir: &Path,
    tracker: &mut refresh::Tracker,
    full_screen: bool,
    ready: &mut Option<ReadyFace>,
) {
    // THE FACE MAY ALREADY BE ON THE GLASS, AND THEN THE REQUEST IS ONE FILE
    // (round 14o part B).
    //
    // A sleep that came from a book is one this launcher started itself, so
    // the picture went down at the park, before `pm` had written anything. The
    // request is still read, still answered and still acknowledged in the same
    // order - what it no longer does is wait for a composition and a drive
    // that have already happened.
    if cycle.take_drawn_ahead() {
        let began = Instant::now();
        let told = power::acknowledge(dir);
        say!(
            "libra2-launcher2: sleep: the face for this {} sleep was already on the glass \
             before pm asked, so the request costs the ack alone: ack {} ms, pm was {}",
            reason.as_str(),
            began.elapsed().as_millis(),
            if told { "told" } else { "NOT told, so it will draw the splash over this" }
        );
        return;
    }

    // A request that arrives with the face ALREADY up is a second one with no
    // resume between them: a cycle that did not sleep, or pm asking again. It
    // is redrawn and re-acknowledged rather than short-circuited, because pm
    // removes the ack at the start of every cycle and this cycle is owed one -
    // but it is worth a line, because the reader's screen is not what is under
    // the picture.
    if cycle.showing() {
        say!(
            "libra2-launcher2: sleep: the face was still up when pm asked for it again, so \
             the last cycle did not resume through this launcher"
        );
    }
    if !cycle.showing() { prepare_sleep_images(true); }
    let came_from = ui.get_screen().to_string();
    cycle.asked(&came_from);

    let drawn = draw_sleep_face(ui, panel, lw, reason, tracker, full_screen, ready);
    if !drawn {
        // NOTHING IS DRAWN AND PM IS NOT TOLD, which is round 14j's other
        // half. There is no third composition to fall back to any more, and
        // acknowledging a frame that is not on the glass would be a lie pm
        // acts on immediately. So pm waits out POWER_SLEEP_CARD_WAIT_MS and
        // takes its own splash, which is the fallback its header describes.
        return;
    }
    // THE ACK GOES AFTER THE DRIVE AND NOTHING ELSE MAY GO BETWEEN THEM. pm
    // writes to /sys/power/state the moment it sees the file, and what the file
    // means is "the face is on the glass".
    let told = power::acknowledge(dir);
    say!(
        "libra2-launcher2: sleep: pm was {}",
        if told { "told" } else { "NOT told, so it will draw the splash over this" }
    );
}

/// Put the sleeping face on the glass and wait for the panel to take it.
///
/// The picture and nothing else: no request is read here and no acknowledgement
/// is written, because this is called from BOTH ends of round 14o part B - from
/// the request, and from the park that knows a sleep is coming before `pm` has
/// said so.
///
/// Returns whether a frame really went down. False is a device with no face and
/// no asset to draw one from, which `face::sleeping` has already named.
fn draw_sleep_face(
    ui: &MainWindow,
    panel: &fb::Framebuffer,
    lw: usize,
    reason: power::Reason,
    tracker: &mut refresh::Tracker,
    full_screen: bool,
    ready: &mut Option<ReadyFace>,
) -> bool {
    let began = Instant::now();
    // THE POWERED-OFF FACE FIRST, and this is the last chance to write it.
    // A held power key goes straight from here to rcK, so a face that is out of
    // date now is the face the device wears on a shelf. It costs nothing when
    // the reader has already made it: two small file reads (round 37).
    refresh_off_face(full_screen, "on the way into a sleep");

    // THE UI GOES TO AN EMPTY PAGE, and that is the whole of what it does now.
    // Nothing here is drawn: the picture below is a greymap blitted straight to
    // the panel, and the page exists so that a finger on a sleeping glass has
    // nothing to press and neither bar is standing on the frame. It also gives
    // `Cycle::showing` something true to be, which is what stops the rest of
    // the loop painting until the resume.
    power::publish(ui);

    // THE PICTURE, AND ON A GOOD DAY IT IS ALREADY MADE. Round 17c B3: the
    // last book's cover with `Sleeping` over it, composed in libra2-ui/src/face.rs, or
    // part A's splash with the word for a device that has read no book. Round
    // 14o keeps the composed surface between sleeps, so what happens here is a
    // comparison of four fields; the composition below is the first seconds
    // after a boot and a recipe that moved between the last look and the press.
    let (_lw, lh) = panel.logical_size();
    let want = face_recipe(lw, lh, full_screen);
    let cached = ready
        .as_ref()
        .is_some_and(|r| r.recipe == want && r.surface.is_some() && r.fits(panel));
    if !cached {
        match sleep_face(lw, lh, full_screen, &want) {
            Some(g) => {
                let surface = face_native(panel, &face_surface(&g), lw);
                *ready = Some(ReadyFace { surface: Some(surface), recipe: want, prepared_at: Instant::now() })
            }
            None => {
                *ready = Some(ReadyFace { surface: None, recipe: want, prepared_at: Instant::now() });
                say!(
                    "libra2-launcher2: sleep: NO frame for a {} sleep - there is no face and \
                     no asset to draw one from, so pm was NOT told and will wait out its \
                     timeout and draw the splash",
                    reason.as_str()
                );
                return false;
            }
        }
    }
    let composed = began.elapsed().as_millis();
    let Some(surface) = ready.as_ref().and_then(|r| r.surface.as_ref()) else { return false };

    // power::publish routed the UI at power::SCREEN, and that is the screen
    // named here rather than re-read, so the tracker records the sleeping frame
    // and the pass after the resume sees the reader's own page as a change.
    let card = tracker.paint(power::SCREEN, refresh::Trigger::Sleep);
    // The whole panel, unconditionally, and NOT the damage region: what has to
    // be true here is that every row of the glass carries the face. GC16 full,
    // for show_handover's reason and one more of its own - this frame is worn
    // for a fortnight, so it is the last one that should carry a ghost.
    //
    // AND THE BLIT IS A COPY (round 14p part A). The surface is already in
    // this panel's layout, so what happens between here and the driver is one
    // contiguous run of 8.5 MB rather than a transpose of 2.1 million pixels.
    // The clause in the line below is the same clause the bench reads, and it
    // is now measuring the copy.
    let blit_began = Instant::now();
    let mut copied = false;
    let marker = panel.paint(refresh::for_reason(card), |paint| {
        copied = paint.frame_native(surface);
    });
    let blit = blit_began.elapsed().as_millis();
    if !copied {
        // `fb::Paint::frame_native` has already said which panel this surface
        // was made for and which one it was handed. Nothing was written and
        // nothing was driven, so this is the same answer a device with no face
        // gives: pm is not told, and it draws its own splash.
        say!(
            "libra2-launcher2: sleep: NO frame for a {} sleep - the face that was waiting was \
             not made for this panel, so pm was NOT told",
            reason.as_str()
        );
        return false;
    }
    let waited = handover::wait_for_card(panel, marker, "the sleeping face");

    // ONE LINE FOR THE WHOLE PATH, which is what round 14o asks the log for:
    // whether the picture was composed here or was waiting, how long the
    // surface took, how long the blit took and how long the driver took. It
    // carries round 37's stamp like every other line, so the gap between this
    // and pm's own "the launcher drew the sleep card" is readable straight off
    // the two logs.
    say!(
        "libra2-launcher2: sleep: one frame for a {} sleep: the face is on the glass, {} in \
         {composed} ms, blit {blit} ms, {}, and nothing else drew",
        reason.as_str(),
        if cached { "cached" } else { "composed and made a surface" },
        waited.clause()
    );
    true
}

/// The one app the launcher keeps alive after it has handed the panel back.
///
/// docs/apps.md section 4a. ONE AT MOST, and the bound is this field rather
/// than a rule somebody has to remember: there is nowhere to put a second.
///
/// It holds the `Child` and not just the pid, and that is not tidiness. A
/// process this launcher forked has to be REAPED when it eventually exits or
/// it becomes a zombie that `kill(pid, 0)` answers for ever, and the launcher
/// would go on believing a dead reader was parked and waiting.
struct Resident {
    child: std::process::Child,
    /// Which app it is, by directory, because the app list is rescanned on
    /// every return and an index would go stale under it.
    dir: std::path::PathBuf,
    name: String,
    /// The book it has open. A tap on the same one is a resume; a tap on
    /// another is a fresh start, which the reader does in place.
    book: Option<PathBuf>,
}

impl Resident {
    fn pid(&self) -> i32 {
        self.child.id() as i32
    }

    /// Ask it to give the panel back.
    fn ask_to_park(&self) {
        // SAFETY: kill with a signal number and the pid of our own child.
        unsafe { libc::kill(self.pid(), libc::SIGUSR1) };
    }

    /// Ask it to take the panel and open what the open file says.
    fn ask_to_wake(&self) {
        // SAFETY: as above.
        unsafe { libc::kill(self.pid(), libc::SIGUSR2) };
    }

    /// Has it gone by itself? Reaped here if it has.
    ///
    /// ROUND 68D, FROM THE BENCH ON 7 SEPTEMBER 2026. A reader parked before
    /// its first frame was sent a SIGTERM from a shell; it logged the line it
    /// logs for that - "asked to stop while parked before the first frame.
    /// Nothing was read and nothing was written." - and `pidof libra2-reader`
    /// went on listing its pid.
    ///
    /// IT HAD EXITED. That line is the last thing the reader does before
    /// `run` returns and `main` calls `std::process::exit`, and there is no
    /// loop, no thread and nothing that blocks on the way out. What was still
    /// in /proc was a ZOMBIE: a child this launcher forked and never waited
    /// for keeps its entry, and its name in it, until somebody reaps it. Until
    /// this round the only thing that ever did was the next tap on an app
    /// (`launch`, below), so a reader that ended on its own left a pid behind
    /// for as long as nobody launched anything - and the launcher went on
    /// believing a dead reader was parked, which is the exact thing the
    /// `child` field of this struct was written to prevent.
    ///
    /// A child that cannot be waited for is not one to go on counting as
    /// parked either, so it is said and then forgotten.
    fn is_gone(&mut self) -> bool {
        match self.child.try_wait() {
            Ok(None) => false,
            Ok(Some(status)) => {
                say!(
                    "libra2-launcher2: {} was parked at pid {} and has exited {status}, so it \
                     is reaped and no longer counted as parked",
                    self.name,
                    self.pid()
                );
                true
            }
            Err(e) => {
                say!(
                    "libra2-launcher2: cannot tell whether {} is still parked at pid {} ({e}), \
                     so it is no longer counted as parked",
                    self.name,
                    self.pid()
                );
                true
            }
        }
    }

    /// Take it down and reap it, saying why.
    ///
    /// SIGTERM and then a wait, never a SIGKILL: this reader saves its page on
    /// a SIGTERM and a probe run must not cost a reader their place
    /// (libra2-reader/src/app.rs installs its handler without SA_RESTART for exactly
    /// this). What it is not given is unbounded time - see
    /// [`panel::PARK_TRIES`] for the same bound on the same reasoning.
    fn stop(mut self, why: &str) {
        say!("libra2-launcher2: {} is being taken down: {why}", self.name);
        // SAFETY: kill with a signal number and the pid of our own child.
        unsafe { libc::kill(self.pid(), libc::SIGTERM) };
        for _ in 0..panel::PARK_TRIES {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    say!("libra2-launcher2: {} exited {}", self.name, status);
                    return;
                }
                Ok(None) => std::thread::sleep(panel::RESIDENT_POLL),
                Err(e) => {
                    say!("libra2-launcher2: cannot wait for {}: {e}", self.name);
                    return;
                }
            }
        }
        say!(
            "libra2-launcher2: {} did not answer a SIGTERM in {} ms, so it is being killed",
            self.name,
            panel::PARK_TRIES as u128 * panel::RESIDENT_POLL.as_millis()
        );
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Is a parked app worth keeping, given what is left of this device's memory?
///
/// `panel::MEMORY_FLOOR_KB` carries the measured reserve. What is here is the read
/// and its one rule: a device whose memory cannot be MEASURED is treated as a
/// device under the floor, because the alternative is carrying on as though it
/// were fine, and the thing being guarded against is an out-of-memory kill
/// choosing between the launcher and the reader.
/// What `/proc/meminfo` says this device can hand out, or none when it cannot
/// be read at all (round 38).
///
/// The same read `memory_allows_a_resident` makes, without the comparison,
/// because the pre-open wants the number to hand to `panel::pre_open` and the
/// floor wants the verdict. The two never both run in one pass: the floor is
/// measured only while an app is PARKED and the pre-open is asked only when
/// nothing is.
fn available_kb() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    panel::available_kb(&text).ok()
}

fn memory_allows_a_resident() -> Result<u64, String> {
    let text = std::fs::read_to_string("/proc/meminfo")
        .map_err(|e| format!("cannot read /proc/meminfo: {e}"))?;
    let kb = panel::available_kb(&text)?;
    if kb < panel::MEMORY_FLOOR_KB {
        return Err(format!(
            "{kb} kB available is under the {} kB floor",
            panel::MEMORY_FLOOR_KB
        ));
    }
    Ok(kb)
}

/// Which installed app a directory names, if it is installed at all.
fn app_at(apps: &[InstalledApp], dir: &Path) -> Option<usize> {
    apps.iter().position(|a| a.dir == dir)
}

/// The app that wrote the reader's records, if it is still installed.
///
/// FOUND BY ITS STATE DIRECTORY AND NOT BY ITS NAME. The contract's
/// `LIBRA2_STATE_DIR` is `/var/lib/libra2/<the app's directory name>` and
/// `face::DIR` is that path for our own reader, so the basename of one is the
/// basename of the other by construction. A hardcoded "Reader" would be a row
/// that stopped working the day somebody changed a manifest's `name=`.
///
/// It is how Home's row opens a book: the row's books were written by this
/// app and are opened in it, whatever My Library would route the same file to.
fn reader_app(apps: &[InstalledApp]) -> Option<usize> {
    let want = Path::new(face::DIR).file_name()?;
    apps.iter().position(|a| a.dir.file_name() == Some(want))
}

/// The same for the Reading stats app (round 63), which the card at the foot
/// of Home opens.
///
/// BY DIRECTORY AND NOT BY NAME, exactly as above: `stats.img` mounts at
/// `/apps-user/stats`, so the directory is what the app IS on this device and
/// the name is what a reader reads. `apps::STATS_DIR` is that one word, spelled
/// beside the notice the card says when the app is not there.
fn stats_app(apps: &[InstalledApp]) -> Option<usize> {
    apps.iter().position(|a| a.dir.file_name() == Some(std::ffi::OsStr::new(apps::STATS_DIR)))
}

/// Where in what is being opened to land (round 21).
///
/// The contract's own name for it, spelled here and in `libra2-reader/src/app.rs` and
/// nowhere else. It is an environment variable AND a key in the residency open
/// file, because a cold start never reads that file and every row of Home's
/// menu has to work on a device whose reader is not already parked.
/// `docs/apps.md` section 4 carries both.
const OPEN_TO_VAR: &str = "LIBRA2_OPEN_TO";

/// The launch variable that says "open this book but draw nothing until you
/// are asked" (round 38 item 2, `docs/apps.md` section 4a).
///
/// A VARIABLE AND NOT A KEY IN THE OPEN FILE, which is round 21's own split
/// read the other way round: this is a fact about a START and there is no
/// resume it could ever describe, so the only place it belongs is the
/// environment a start is given. It is spelled here and in
/// `libra2-reader/src/app.rs` and nowhere else.
const PARKED_VAR: &str = "LIBRA2_START_PARKED";

/// What the loop is waiting to launch: the app, the file, where in it, and the
/// screen the tap was made on.
///
/// `open-to` is the contract's own word (docs/apps.md section 4) and is empty
/// for every launch that is not a row of Home's menu, which is every launch
/// this launcher made before round 21.
///
/// FOUR THINGS AND NOT THREE SINCE ROUND 22, and the fourth is the round: a
/// launch is performed at the top of the pass AFTER the tap that asked for it,
/// and the screen can move in between. `handover::back_to` has the log line
/// that cost. It is a String and not a borrow because this outlives the
/// callback that fills it by design.
type Pending = Rc<RefCell<Option<Launch>>>;

/// One queued launch. Named rather than a fourth element of a tuple, because
/// seven call sites fill it and exactly one performs it, and a fourth
/// anonymous `String` beside two others is a field nobody can read.
struct Launch {
    /// Index into the whole app list, never into the visible grid.
    app: usize,
    /// The file to open, when the tap named one.
    file: Option<std::path::PathBuf>,
    /// The contract's `open-to`.
    to: String,
    /// The screen the reader was on when they asked. Where they go back to.
    from: String,
    /// ROUND 49: a book, or a document.
    ///
    /// `None` when there is no file at all, which is every tile launch: the
    /// kind is about the thing being opened, so an app started with nothing to
    /// open is handed no such variable, exactly as it is handed no
    /// `LIBRA2_OPEN`.
    ///
    /// It travels on the launch rather than being worked out inside `launch`
    /// because only the tap knows where it came from. `from` cannot answer:
    /// it is the SCREEN the launcher was on, and an app's ask arrives with
    /// the launcher sitting on Home.
    kind: Option<openkind::Kind>,
    /// ROUND 14K ITEM 2: this launch IS the wake's first frame.
    ///
    /// True on exactly one route - the resume branch, when the sleep came
    /// from a book that is still parked - and false on every tap, because a
    /// tap happens on a device that is already awake and already showing a
    /// page. It travels on the launch rather than in a cell beside it so that
    /// a finger landing on a tile in the same pass cannot inherit it.
    wake: bool,
}

/// Put the long-press menu away.
///
/// Two things and both of them every time: the scene stops drawing it and this
/// program stops believing a book is under it. Split out because four callers
/// close it - a row, the paper around it, a card, and coming back from an app
/// - and a menu whose box was hidden while `menu_on` still named a book would
/// be a menu that acted on the next tap.
fn close_menu(ui: &MainWindow, on: &Rc<Cell<Option<usize>>>) {
    ui.set_menu_open(false);
    on.set(None);
}

/// A book, or a document, for a file this launcher is about to hand over
/// (round 49).
///
/// The two halves in one line: `openkind::kind_for` owns what an origin means
/// and `files::indexes` owns what the library's own walk would have picked up.
/// Every call site in this file goes through here, so there is one place that
/// joins the card's root and the machinery directory to the question.
fn open_kind(origin: openkind::Origin, path: &Path) -> openkind::Kind {
    let indexed = files::indexes(Path::new(sysfs::BOOKS_MOUNT), prefs::MACHINERY, path);
    openkind::kind_for(origin, indexed)
}

/// The same question with no origin in it, for a file that is ALREADY OPEN.
///
/// The resume of a parked app is not a new open: what it has is what it was
/// handed, and the only thing that could have changed the answer is the path,
/// which has not. See [`openkind::Kind::of_path`].
fn parked_kind(path: &Path) -> openkind::Kind {
    openkind::Kind::of_path(files::indexes(
        Path::new(sysfs::BOOKS_MOUNT),
        prefs::MACHINERY,
        path,
    ))
}

/// Open one of Home's books in the system reader, landing where `to` says.
///
/// It sets the SAME `pending` a My Apps tile sets rather than starting a
/// second launch path: the loop below is where the panel hand-over, the
/// frontlight re-read, the resident resume and the input-backlog discard all
/// live, and a second call site would have to repeat every one of them or
/// quietly skip some.
///
/// THE READER AND NOT THE CLAIMANT. My Library routes a tapped file to the
/// first app whose manifest claims the extension; this row's books were
/// written by our own reader and are opened in it, whatever else is installed.
fn open_recent(
    apps: &[InstalledApp],
    book: &recents::Recent,
    to: &str,
    from: &str,
    pending: &Pending,
) {
    // Checked here rather than trusted from the listing: this panel holds its
    // last frame with no power, so what is on the glass can be a minute old,
    // and a card can go to a computer between the frame and the finger.
    if !book.path.is_file() {
        say!(
            "libra2-launcher2: home: {} is not there any more, so there is nothing to open",
            book.path.display()
        );
        return;
    }
    match reader_app(apps) {
        Some(i) => {
            *pending.borrow_mut() = Some(Launch {
                app: i,
                file: Some(book.path.clone()),
                to: to.to_string(),
                from: from.to_string(),
                // A BOOK, and Home cannot offer anything else: this row draws
                // the reader's own Home records and as of round 49 those are
                // written for books alone.
                kind: Some(open_kind(openkind::Origin::Home, &book.path)),
                wake: false,
            })
        }
        None => say!(
            "libra2-launcher2: home: the reader that wrote Home's records is not installed"
        ),
    }
}

/// Open a book in the system reader, by path.
///
/// [`open_recent`] with a path instead of a Home record, for My Library, which
/// has no record for a book nobody has opened. Same check first and for the
/// same reason: this panel holds its last frame with no power, so what is on
/// the glass can be a minute old and a card can go to a computer between the
/// frame and the finger.
fn open_book(apps: &[InstalledApp], path: &Path, to: &str, from: &str, pending: &Pending) {
    if !path.is_file() {
        say!(
            "libra2-launcher2: library: {} is not there any more, so there is nothing to open",
            path.display()
        );
        return;
    }
    match reader_app(apps) {
        Some(i) => {
            *pending.borrow_mut() = Some(Launch {
                app: i,
                file: Some(path.to_path_buf()),
                to: to.to_string(),
                from: from.to_string(),
                // A BOOK: everything this function is ever handed came off the
                // library's own listing, which is the walk (round 49).
                kind: Some(open_kind(openkind::Origin::Library, path)),
                wake: false,
            })
        }
        None => say!(
            "libra2-launcher2: library: the system reader is not installed, so there is \
             nothing to open a book in"
        ),
    }
}

/// Mark a book finished, or not finished, from My Library's own menu.
///
/// THE LAUNCHER COMPUTES NO DIGEST, which is round 21's rule, so the reader's
/// records for this book are found the way `libra2-launcher/src/recents.rs` finds everything
/// else: by reading the `.home` files, each of which names the book it is for.
/// A book the reader has never opened has no record at all, and marking one of
/// those finished writes a `.read` with the three counters at zero, because
/// "finished" is a fact about the book whether or not this device counted the
/// pages.
///
/// **Mark as unread does not throw away the page you were on.** It writes
/// `finished=no` and takes the percentage back to nothing, so the book says
/// Unread and leaves the Reading filter; the position stays exactly where it
/// is, so opening the book again puts the reader back on their page. A reader
/// who marks a book unread to get it out of a list has not asked to lose it.
fn mark_read_state(book: &Path, finished: bool, shelf: &mut Shelf) {
    let dir = face::dir(card_is_mounted());
    let stem = recents::list(&dir, cache_dir(), 0)
        .into_iter()
        .find(|r| r.path == book)
        .map(|r| r.stem);
    let said = match (stem, finished) {
        (Some(stem), true) => recents::mark_finished(&dir, &stem),
        (Some(stem), false) => recents::mark_unread(&dir, cache_dir(), &stem),
        // No record at all. A book nobody has opened is already unread, so
        // there is nothing to write for that half; the other half needs a
        // digest this program does not compute.
        (None, false) => Ok(()),
        (None, true) => Err(
            "this book has never been opened here, so there is no record to mark".to_string(),
        ),
    };
    match said {
        Ok(()) => shelf.rebuild(Some(&dir)),
        Err(e) => {
            say!("libra2-launcher2: library: {e}");
            shelf.notice = "That could not be written to the card.".to_string();
        }
    }
}

/// Write the refreshed `LIBRA2_OPEN` and `LIBRA2_OPEN_FROM` where a resident
/// app will read them.
///
/// A PROCESS CANNOT REWRITE ANOTHER PROCESS'S ENVIRONMENT, which is the whole
/// reason this file exists: the contract keeps "open this" in `LIBRA2_OPEN`
/// and the resident path needs to say it again to a process that was started
/// with a different value. Same flat KEY=value idiom as everything else here,
/// same keys as the variables, written whole and renamed into place so the app
/// cannot catch half of one.
fn publish_open(
    path: &Path,
    open: Option<&Path>,
    from: &str,
    to: &str,
    // ROUND 49: a book, or a document. `None` is nothing to open, and the key
    // is written EMPTY then rather than left out, for the reason every other
    // key in this file is written on every launch: a file that kept a key from
    // the launch before this one would be a resident app told about the wrong
    // thing.
    kind: Option<openkind::Kind>,
    waking: bool,
) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let body = format!(
        "# libra2-linux: LIBRA2_OPEN, LIBRA2_OPEN_FROM, LIBRA2_OPEN_TO and\n\
         # LIBRA2_OPEN_KIND, refreshed for a resident app.\n\
         # Written by the launcher before it sends SIGUSR2 (docs/apps.md 4a).\n\
         open={}\n\
         open-from={}\n\
         open-to={}\n\
         open-kind={}\n\
         wake={}\n",
        open.map(|p| p.display().to_string()).unwrap_or_default(),
        from,
        to,
        kind.map(|k| k.word()).unwrap_or_default(),
        // ROUND 14K: WHICH SIGUSR2 THIS IS. The reader cannot tell a resume
        // from behind My Library from a resume from behind an unpowered
        // panel, and the page it draws is the wake's own frame in the second
        // case. Written on EVERY launch, empty when it is not a wake, so the
        // file never carries a stale word from the resume before this one.
        //
        // The word is a literal here for the reason `panel` and `open` are
        // literals two functions down: the other end of this contract is
        // `libra2-ui/src/hold.rs`'s `WAKE_DEEP`, in a module the launcher does
        // not compile, and the pair is held together by docs/apps.md and by
        // the hit test rather than by a shared constant.
        if waking { "deep" } else { "" }
    );
    let temp = path.with_extension("new");
    if let Err(e) = std::fs::write(&temp, body.as_bytes()) {
        say!("libra2-launcher2: cannot write {}: {e}", temp.display());
        return;
    }
    if let Err(e) = std::fs::rename(&temp, path) {
        say!("libra2-launcher2: cannot put {} in place: {e}", path.display());
        let _ = std::fs::remove_file(&temp);
    }
}

/// The word a resident app wrote when it let the panel go, or nothing.
fn panel_given_back(path: &Path) -> Option<panel::Release> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(panel::Release::from_word(text.lines().next().unwrap_or("")))
}

/// Watch a resident app while it has the panel.
///
/// The policy is `panel::in_front`, which is where it can be tested without a
/// device; this is the world it looks at. Three questions, in this order and
/// for a reason each:
///
/// 1. **Has it gone?** `try_wait` reaps as it asks, so an app that exited is
///    an app the launcher stops believing in rather than a zombie.
/// 2. **Has it given the panel back?** The FILE and not the signal. The signal
///    only means "look now" - it is the launcher's own SIGUSR1, which already
///    has four senders and cannot say which - and the file is the state, which
///    is the shape every contract in this project uses.
/// 3. **Does anything else need the screen?** One thing does: `pm` asking for
///    the sleep card. That is round 3's own gap seen from the other side - the
///    launcher used to be blocked in `waitpid` while pm counted down its
///    acknowledgement, so the splash landed on top of a page - and the answer
///    is to ask the app to park and then draw the face properly.
///
/// 4. **May the device sleep behind the screen meanwhile?** Round 97: every
///    rest between looks is given to `idle::rest_in_front`, which lets the
///    idle work lock go unless one of the launcher's own helpers is running
///    (`own_hold` names it). The app's own participation decides the rest.
fn wait_in_front(
    r: Resident,
    panel_file: &Path,
    run_dir: &Path,
    idle_work: &mut libra2_ui::idlework::Work,
    own_hold: Option<&'static str>,
) -> (panel::Front<std::io::Result<std::process::ExitStatus>>, Option<Resident>) {
    let name = r.name.clone();
    let pid = r.pid();
    if let Some(hold) = own_hold {
        say!(
            "libra2-launcher2: {name} is in front while {hold} is running, so the launcher \
             keeps the idle work lock and the device will not sleep behind the screen until \
             the launcher is back"
        );
    }
    // The first failure to give up or take back the lock. It stops every
    // later attempt, so the launcher goes on holding whatever it held, and is
    // fatal once the app has let the panel go.
    let mut lost: Option<std::io::Error> = None;
    // Once the app has been asked for the panel the launcher is mid hand-over
    // and working, so it keeps the lock until the app has answered.
    let asked = std::cell::Cell::new(false);
    // A CELL, because two of the four closures below need the child and Rust
    // will not lend it to both at once. The borrows never overlap in time -
    // each closure holds one only while it runs, and `in_front` calls them one
    // at a time - so this is the shape of the API rather than shared state.
    let r = RefCell::new(r);
    let front = panel::in_front(
        || {
            match r.borrow_mut().child.try_wait() {
                Ok(Some(status)) => return panel::Look::Exited(Ok(status)),
                Ok(None) => {}
                Err(e) => return panel::Look::Exited(Err(e)),
            }
            if let Some(why) = panel_given_back(panel_file) {
                return panel::Look::Parked(why);
            }
            if power::requested(run_dir).is_some() {
                return panel::Look::Wanted("the daemon has asked for the sleep card");
            }
            panel::Look::Waiting
        },
        |why| {
            asked.set(true);
            say!("libra2-launcher2: asking {name} at pid {pid} for the panel: {why}");
            // SAFETY: kill with a signal number and the pid of our own child.
            unsafe { libc::kill(pid, libc::SIGUSR1) };
        },
        || {
            // A quarter of a second, and the app's own signal is what usually
            // ends it early. See panel::RESIDENT_POLL.
            if lost.is_some() {
                std::thread::sleep(panel::RESIDENT_POLL);
                return;
            }
            let hold = own_hold.or(asked.get().then_some("a hand-over of the panel"));
            if let Err(e) = idle::rest_in_front(&mut *idle_work, hold, || {
                std::thread::sleep(panel::RESIDENT_POLL)
            }) {
                say!("libra2-launcher2: lost idle work ownership while {name} was in front: {e}");
                lost = Some(e);
            }
        },
        |why| {
            say!(
                "libra2-launcher2: {name} was asked for the panel ({why}) and has not \
                 answered in {} ms. Taking it down rather than waiting on a panel nobody \
                 can draw to.",
                panel::PARK_TRIES as u128 * panel::RESIDENT_POLL.as_millis()
            );
            // SAFETY: kill with a signal number and the pid of our own child.
            unsafe { libc::kill(pid, libc::SIGTERM) };
            r.borrow_mut().child.wait()
        },
    );
    // The app is kept only when it is still there to keep. An `Exited` has
    // already been reaped by the `try_wait` or the `wait` that produced it.
    let keep = matches!(front, panel::Front::Parked(_));
    // A LOST LOCK IS THE MAIN LOOP'S FATAL ERROR, AND IT IS FATAL HERE TOO:
    // a launcher that cannot say when it is working would let the device
    // sleep under it. The app it parked goes first, so nothing is left behind
    // that a fresh launcher does not know about, and init respawns this one.
    if let Some(e) = lost {
        say!(
            "libra2-launcher2: FATAL: lost idle work ownership while {name} was in front \
             ({e}). Exiting so init can respawn a launcher that takes it afresh."
        );
        if keep {
            r.into_inner().stop("the launcher lost its idle work ownership");
        }
        std::process::exit(1);
    }
    // A HOLD THE APP LEFT GOES WITH IT. An app that was killed, or that
    // crashed past its own Drop, leaves the nosuspend hook naming a pid that
    // is gone; the daemon ignores such a file, but the device should not have
    // to wait for a reboot to be tidy (docs/platform-sdk.md, lifecycle).
    if !keep {
        let hook = libra2_ui::platform::session::LifecyclePaths::from_env().inhibit_file(run_dir);
        match libra2_ui::platform::session::Inhibitor::release_if_held_by(&hook, pid as u32) {
            Ok(true) => say!(
                "libra2-launcher2: {name} left {} holding sleep off at pid {pid}, so it is removed",
                hook.display()
            ),
            Ok(false) => {}
            Err(e) => say!("libra2-launcher2: could not remove {} after {name}: {e}", hook.display()),
        }
    }
    (front, if keep { Some(r.into_inner()) } else { None })
}

/// Everything an app is started WITH, worked out once (round 38).
///
/// It used to be the first forty lines of [`launch`] and the forty inside its
/// closure, which was fine while `launch` was the only thing that started an
/// app. Round 38's pre-open is the second, and an app started two ways with
/// two hand-written environments is two contracts wearing one name: the whole
/// of `docs/apps.md` section 4 is what a program is handed when it starts.
///
/// [`Launchpad::for_app`] is the directories and the three handshake files;
/// [`Launchpad::command`] is the environment. Nothing here spawns anything.
#[derive(Clone, Debug)]
struct Launchpad {
    /// `LIBRA2_STATE_DIR`, on p1, which is cache.
    state: PathBuf,
    /// `LIBRA2_DATA_DIR`, on the card, which is durable. Handed over only
    /// when `give_data`.
    data: PathBuf,
    give_data: bool,
    /// The app writes it, the launcher reads it: the panel is free.
    panel_file: PathBuf,
    /// The launcher writes it, the app reads it: open this.
    open_file: PathBuf,
    /// The app writes it, the launcher reads it: open this FOR me (round 26).
    ask_file: PathBuf,
}

impl Launchpad {
    fn for_app(app: &InstalledApp) -> Launchpad {
        let state = std::path::Path::new("/var/lib/libra2").join(
            app.dir.file_name().unwrap_or_default(),
        );
        let _ = std::fs::create_dir_all(&state);
        // THE DURABLE HOME, AND ONLY WITH THE CARD HERE (docs/apps.md section 4).
        //
        // `LIBRA2_STATE_DIR` above is cache: the next `libra2-update install`
        // writes a whole new p1 and everything in it is gone. An app that keeps
        // anything a reader would be upset to lose needs somewhere else, and until
        // reader round 11 the contract granted no such place, so each app worked
        // it out for itself and our own reader got it wrong for eight rounds.
        //
        // With p3 absent the variable is NOT SET AT ALL rather than set to a path
        // on p1: with the card away `/mnt/onboard` is an ordinary empty directory
        // on p1, so a data directory made there would look durable, would be
        // destroyed by the next flash, and would shadow the real one when the card
        // came back. That is `prefs.rs`'s own rule about `home.conf`, and the app
        // decides what to do about the absence, exactly as KOReader's wrapper does.
        let data = std::path::Path::new(sysfs::BOOKS_MOUNT)
            .join(prefs::MACHINERY)
            .join(app.dir.file_name().unwrap_or_default());
        let card_here = card_is_mounted();
        if card_here {
            if let Err(e) = std::fs::create_dir_all(&data) {
                say!(
                    "libra2-launcher2: cannot make {}: {e}. {} is being started without a data \
                     directory, so anything it keeps is on p1 and the next update takes it.",
                    data.display(),
                    app.name
                );
            }
        } else {
            say!(
                "libra2-launcher2: {} is not mounted, so {} is handed no data directory: a \
                 durable home made here would be on the partition it exists to escape",
                sysfs::BOOKS_MOUNT,
                app.name
            );
        }
        let give_data = card_here && data.is_dir();
        // ONLY WITH THE CARD HERE. With it on a computer this path is an ordinary
        // directory on p1, and creating it there would leave a books folder that is
        // not the books folder, hidden under the real one the moment the card comes
        // back (docs/apps.md sections 4 and 15).
        if card_here {
            let _ = std::fs::create_dir_all("/mnt/onboard/books");
        } else {
            say!(
                "libra2-launcher2: {} is not mounted, so the books folder is not being made: \
                 the card is somewhere else and a folder made here would be on the system \
                 partition",
                sysfs::BOOKS_MOUNT
            );
        }
        Launchpad {
            // The two files of the residency handshake, both under the app's
            // own state directory so an app started by hand finds them where
            // it would have looked anyway (libra2-ui/src/hold.rs).
            panel_file: state.join("panel"),
            open_file: state.join("open"),
            // AND THE ONE THAT GOES THE OTHER WAY (round 26, docs/apps.md
            // section 4c): where an app writes down a file it wants the
            // launcher to open. Round 26's Files app is the first thing that
            // needed it, and the reason it is a file rather than an exit code
            // is that a path does not fit in one.
            ask_file: state.join(apps::ASK_FILE),
            state,
            data,
            give_data,
        }
    }

    /// The command that starts this app, with every variable the contract
    /// grants it and nothing else. It is not spawned here.
    #[allow(clippy::too_many_arguments)]
    fn command(
        &self,
        app: &InstalledApp,
        open: Option<&Path>,
        open_to: &str,
        from: &str,
        // ROUND 49: a book, or a document, for the file `open` names.
        kind: Option<openkind::Kind>,
        auto_rotate: bool,
    ) -> std::process::Command {
        let mut cmd = std::process::Command::new(&app.exec);
        cmd.current_dir(&app.dir)
            .env("LIBRA2_FB", FB_PATH)
            .env("LIBRA2_BOOKS_DIR", "/mnt/onboard/books")
            .env("LIBRA2_STATE_DIR", &self.state)
            .env("LIBRA2_APP_DIR", &app.dir)
            // WHERE TO ASK FOR A FILE TO BE OPENED (round 26,
            // docs/apps.md section 4c). Handed to every app rather than to
            // the ones that say they want it, because it grants nothing:
            // an app that never writes the file is unaffected, and an app
            // that does is asking the launcher to do what My Library
            // already does with the same routing.
            .env(apps::ASK_VAR, &self.ask_file)
            // Where the device's orientation is published, and whether
            // the reader has asked for the screen to follow it. KOReader
            // reads neither - it takes the events off the uinput node and
            // has its own rotation lock - and an app that wants to honour
            // the reader's choice can, without probing for a daemon.
            .env("LIBRA2_ORIENTATION_FILE", orient::file_path())
            .env("LIBRA2_AUTO_ROTATE", if auto_rotate { "1" } else { "0" })
            // WHERE THE READER CAME FROM, so an app can offer a way back
            // that names it: our own reader's top bar reads "Back to My
            // Books" or "Back to Home" off this and nothing else
            // (docs/apps.md section 4, reader round 4).
            //
            // THE RULE MOVED TO handover.rs AND THE ANSWERS DID NOT. It was
            // two inline expressions here until the reMarkable session had to
            // hand its own children the same contract, and two spellings of
            // a two-word rule is how two boards come to disagree about what
            // "back" means. Same words, same order, same answers, and
            // `handover::the_origin_answers_the_same_three_things_for_every_screen`
            // holds them to the literals that used to be typed here.
            .env("LIBRA2_OPEN_FROM", handover::open_from(from))
            .env("LIBRA2_APP_BACK_LABEL", handover::back_label(from));
        // LIBRA2_OPEN is the contract's answer to "open THIS file", and
        // it is set only when My Library has one to hand over. An app
        // started from a tile gets no such variable at all rather than an
        // empty one, so a wrapper can test for it with `[ -n ]` and not
        // have to know the difference.
        if let Some(f) = open {
            cmd.env("LIBRA2_OPEN", f);
            // AND WHICH KIND OF THING IT IS (round 49), in the same shape and
            // for the same reason: an app started with nothing to open gets no
            // such variable at all rather than an empty one, so a wrapper can
            // test it with `[ -n ]` and an app that has never heard of it is
            // unaffected. It rides with `LIBRA2_OPEN` because it is about the
            // file that variable names and about nothing else.
            //
            // A launch with a file but no kind cannot happen - every site that
            // sets one sets the other - and if one ever did, the reader's own
            // default is `book`, which is what every launch before this round
            // was.
            if let Some(k) = kind {
                cmd.env(openkind::KIND_VAR, k.word());
            }
        }
        // AND WHERE IN IT TO LAND, in the same shape and for the same
        // reason: an app started with nothing to land on gets no such
        // variable at all rather than an empty one, so a wrapper can test
        // it with `[ -n ]` and an app that has never heard of it is
        // unaffected. It is a VARIABLE as well as a key in the open file
        // because a cold start never reads that file, and every row of
        // Home's menu has to work on a device whose reader is not already
        // parked.
        if !open_to.is_empty() {
            cmd.env(OPEN_TO_VAR, open_to);
        }
        // AND THE DURABLE HOME, for the same reason and in the same shape:
        // an app started with the card away gets no such variable at all
        // rather than an empty one, so a wrapper can test it with `[ -n ]`
        // and an app that has never heard of it is unaffected either way.
        if self.give_data {
            cmd.env("LIBRA2_DATA_DIR", &self.data);
        }
        // AND THE TWO RESIDENCY FILES, for an app that says it implements
        // the handshake. An app that does not is handed neither, so
        // nothing it could read tells it about a mechanism it has not
        // been written for (docs/apps.md section 4a).
        if app.resident {
            cmd.env("LIBRA2_PANEL_FILE", &self.panel_file);
            cmd.env("LIBRA2_OPEN_FILE", &self.open_file);
        }
        cmd
    }
}

/// How often the launcher looks at whether the current read should be opened
/// before it is tapped (round 38).
///
/// A second, and it is a look and not a start: what it costs on a device that
/// already has a reader parked is one `Option::is_none` and a string compare.
/// The one thing behind it that is not free is `/proc/meminfo`, which is the
/// memory floor's own read and is why this is not on every pass of a loop that
/// wakes four times a second.
const PRE_OPEN_LOOK: std::time::Duration = std::time::Duration::from_secs(1);

/// Start the system reader on the current read, parked, so that the first tap
/// on Home's plate is a resume (round 38 item 2).
///
/// THE HOME RECORD SAYS WHICH BOOK. `books` is the row Home draws, newest
/// first, and the first of it is the book this device is in the middle of. It
/// is the launcher's own record, written by this system's own reader, which is
/// the same thing the plate itself is drawn from - so the book that is opened
/// early and the plate that is tapped cannot come to disagree.
///
/// WHETHER IT SHOULD HAPPEN AT ALL IS `panel::pre_open`, which is where the
/// residency policy lives and where it can be walked with no device and no
/// child. The caller asks it; what is here is the start.
///
/// WHAT IT IS NOT: it is not a launch. The panel is not handed over, no
/// hand-over card is drawn, and this launcher goes on owning the glass and
/// drawing Home. The reader it starts is told so with `LIBRA2_START_PARKED`
/// and does the expensive half of an open with nothing on the screen: no
/// framebuffer, no sleep hook, no record written, at the lowest priority the
/// kernel has. `libra2-reader/src/app.rs` is the other half of this.
///
/// Returns true when a reader was actually started.
fn pre_open(
    apps: &[InstalledApp],
    books: &[recents::Recent],
    resident: &RefCell<Option<Resident>>,
    auto_rotate: bool,
) -> bool {
    let Some(app) = reader_app(apps).map(|i| &apps[i]).filter(|a| a.resident) else {
        return false;
    };
    let Some(book) = books.first().filter(|book| !book.new) else { return false };
    // The record names a file; whether it is still there is the card's answer
    // rather than the record's. `recents::list` drops a record whose book has
    // gone, so this is the belt to that brace and costs one `stat`.
    if !book.path.is_file() {
        return false;
    }
    let pad = Launchpad::for_app(app);
    // A STALE PANEL FILE GOES FIRST, for the reason every start clears one:
    // a release left by a session that ended badly would have this launcher
    // take a panel back from a reader it has only just started, and this
    // reader has not been given the panel at all.
    if let Err(e) = std::fs::remove_file(&pad.panel_file) {
        if e.kind() != std::io::ErrorKind::NotFound {
            say!(
                "libra2-launcher2: cannot clear {}: {e}, so the current read is not being \
                 opened early",
                pad.panel_file.display()
            );
            return false;
        }
    }
    // AND THE OPEN FILE IS WRITTEN, exactly as a launch writes it, so that the
    // resume this is preparing for reads the same two keys from the same
    // place whether the reader was pre-opened or started by a tap.
    //
    // The kind is Home's own: this is the row's current read, and Home draws
    // Home records, which as of round 49 are written for books alone.
    let kind = Some(open_kind(openkind::Origin::Home, &book.path));
    publish_open(&pad.open_file, Some(&book.path), "home", "", kind, false);
    let mut cmd = pad.command(app, Some(&book.path), "", "home", kind, auto_rotate);
    cmd.env(PARKED_VAR, "1");
    match cmd.spawn() {
        Ok(child) => {
            say!(
                "libra2-launcher2: {} is being opened before it is tapped at pid {}, parked, \
                 so the first tap on it is a resume",
                book.path.display(),
                child.id()
            );
            *resident.borrow_mut() = Some(Resident {
                child,
                dir: app.dir.clone(),
                name: app.name.clone(),
                book: Some(book.path.clone()),
            });
            true
        }
        Err(e) => {
            say!(
                "libra2-launcher2: {} would not start to pre-open {}: {e}. The book opens \
                 the way it always did.",
                app.name,
                book.path.display()
            );
            false
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn launch(
    app: &InstalledApp,
    open: Option<&Path>,
    // Where in what is being opened to land, from Home's menu. Empty is the
    // ordinary open, which is every launch this launcher made before round 21
    // (docs/apps.md section 4).
    open_to: &str,
    panel: fb::Framebuffer,
    auto_rotate: bool,
    from: &str,
    // ROUND 49: a book, or a document. It travels on the `Launch` because only
    // the tap knows where it came from, and it reaches both the environment
    // and the open file, for section 4a's own reason.
    kind: Option<openkind::Kind>,
    resident: &RefCell<Option<Resident>>,
    run_dir: &Path,
    // ROUND 14K ITEM 2: is this launch the wake's own frame? It reaches only
    // `publish_open`, which is how the parked reader is told, and it is the
    // launcher's answer because the launcher is the only process that was
    // awake for the sleep.
    waking: bool,
    // ROUND 97: the launcher's share of the idle work lock, let go while a
    // resident app is in front unless `own_hold`, one of the launcher's own
    // helpers, is running. See `idle::rest_in_front`.
    idle_work: &mut libra2_ui::idlework::Work,
    own_hold: Option<&'static str>,
) -> (fb::Framebuffer, Option<panel::Release>, Option<i32>, Option<PathBuf>) {
    // WHAT THIS APP IS STARTED WITH, worked out once (round 38). The three
    // handshake files are read here as well as inside the closure below, which
    // is `move`, so the paths are taken off the pad before it goes in.
    let pad = Launchpad::for_app(app);
    let panel_file = pad.panel_file.clone();
    let open_file = pad.open_file.clone();
    let ask_file = pad.ask_file.clone();

    // WHAT IS PARKED, AND WHETHER IT IS ANY USE HERE.
    //
    // Taken out of the cell rather than borrowed, because the body below owns
    // it for the length of the run and puts back whatever survives. One at
    // most is the rule, so a parked app that is not this one goes now: the
    // memory it is holding is the memory this launch is about to want.
    let mut keep: Option<Resident> = match resident.borrow_mut().take() {
        Some(r) if r.dir == app.dir => Some(r),
        Some(other) => {
            other.stop("another app was started, and one resident is the bound");
            None
        }
        None => None,
    };

    // The open file is written whatever happens next: a resume reads it, a
    // fresh start ignores it, and writing it either way means the two paths
    // cannot come to disagree about which book was asked for.
    publish_open(
        &open_file,
        open,
        if from == "library" { "library" } else { "home" },
        open_to,
        kind,
        waking,
    );
    // AND A STALE PANEL FILE GOES BEFORE THE APP CAN BE MISREAD BY IT. One
    // left by a session that ended badly would have the launcher take the
    // panel back from an app that has only just been handed it.
    if let Err(e) = std::fs::remove_file(&panel_file) {
        if e.kind() != std::io::ErrorKind::NotFound {
            say!(
                "libra2-launcher2: cannot clear {}: {e}. A stale release would be read as \
                 this app's.",
                panel_file.display()
            );
        }
    }
    // AND A STALE REQUEST GOES WITH IT, for exactly the same reason: one left
    // by a session that ended badly would open a book nobody has tapped.
    if let Err(e) = std::fs::remove_file(&ask_file) {
        if e.kind() != std::io::ErrorKind::NotFound {
            say!(
                "libra2-launcher2: cannot clear {}: {e}. A stale request would be read as \
                 this app's.",
                ask_file.display()
            );
        }
    }

    let (outcome, panel) = panel::hand_over(
        panel,
        move || {
            // --- the resume, which is what this whole round is for ----------
            //
            // Still alive? A parked app that has died since is simply started
            // again, which is the contract's own sentence, and try_wait is
            // what reaps it so it does not become a zombie the launcher would
            // go on believing in.
            if let Some(mut r) = keep.take() {
                match r.child.try_wait() {
                    Ok(None) => {
                        say!(
                            "libra2-launcher2: {} is parked at pid {}, so this is a signal \
                             rather than a start",
                            r.name,
                            r.pid()
                        );
                        r.ask_to_wake();
                        r.book = open.map(|p| p.to_path_buf());
                        return wait_in_front(r, &panel_file, run_dir, idle_work, own_hold);
                    }
                    Ok(Some(status)) => say!(
                        "libra2-launcher2: {} was parked and has since exited {}, so it is \
                         being started again",
                        r.name, status
                    ),
                    Err(e) => say!(
                        "libra2-launcher2: cannot tell whether {} is still parked ({e}), so \
                         it is being started again",
                        r.name
                    ),
                }
            }

            let mut cmd = pad.command(&app, open, open_to, from, kind, auto_rotate);

            // A NON-RESIDENT APP IS RUN EXACTLY AS IT ALWAYS WAS: forked, and
            // waited for until it exits. There is nothing to watch for and
            // nothing to ask, so the launcher blocks rather than looking every
            // quarter of a second at a question with one possible answer.
            if !app.resident {
                return (panel::Front::Exited(cmd.status()), None);
            }


            let child = match cmd.spawn() {
                Ok(child) => child,
                Err(e) => return (panel::Front::Exited(Err(e)), None),
            };
            wait_in_front(
                Resident {
                    child,
                    dir: app.dir.clone(),
                    name: app.name.clone(),
                    book: open.map(|p| p.to_path_buf()),
                },
                &panel_file,
                run_dir,
                idle_work,
                own_hold,
            )
        },
        |attempt| {
            // The wait lives here rather than inside hand_over so the tests
            // can run the same code without sleeping through it.
            if attempt > 0 {
                std::thread::sleep(panel::REOPEN_WAIT);
            }
            fb::Framebuffer::open(FB_PATH)
        },
        panel::REOPEN_TRIES,
    );

    let (front, still_here) = outcome;
    // AND WHAT THE APP SAID ON THE WAY OUT, which the caller needs and this
    // used to swallow into the log. An app that exits with a code the contract
    // gives a meaning to has said something to the reader, not to the log
    // (docs/apps.md section 4, `NOTHING_TO_OPEN`).
    let mut code = None;
    let released = match front {
        panel::Front::Exited(Ok(s)) => {
            say!("libra2-launcher2: {} exited {}", app.name, s);
            code = s.code();
            None
        }
        panel::Front::Exited(Err(e)) => {
            say!("libra2-launcher2: {} failed to start: {}", app.name, e);
            None
        }
        panel::Front::Parked(why) => {
            say!(
                "libra2-launcher2: {} gave the panel back saying {:?} and is still running",
                app.name,
                why.as_str()
            );
            Some(why)
        }
    };
    // Whatever is still alive goes back in the cell, and nothing else does: a
    // `None` here is an app that exited, and the launcher forgets it rather
    // than holding a pid it would later signal.
    *resident.borrow_mut() = still_here;

    // AND WHAT THE APP ASKED FOR ON THE WAY OUT (round 26). Read after the
    // app has gone, because the contract is that it writes the file and exits;
    // taken away by the read, so it cannot be read twice.
    let asked = apps::take_ask(&ask_file);

    match panel {
        Ok(panel) => (panel, released, code, asked),
        Err(e) => {
            // A launcher that has lost the panel and cannot get it back is a
            // dead device, and the ONE thing it must not do is carry on: a
            // process that runs forever and draws nothing is exactly the class
            // of bug this change exists to remove, and it is invisible from
            // the outside. So say what happened and exit. inittab runs this
            // binary as `::respawn:`, so init starts a fresh one that reopens
            // the panel from scratch, and if that fails too it fails visibly,
            // in the log, as a restart loop rather than as a frozen screen.
            say!(
                "libra2-launcher2: FATAL: {FB_PATH} would not reopen after {} exited \
                 ({} attempts over about {} ms): {e}. Exiting so init can respawn a \
                 launcher that opens the panel afresh; a launcher that kept running \
                 without a framebuffer would draw nothing and say nothing.",
                app.name,
                panel::REOPEN_TRIES,
                panel::REOPEN_TRIES as u128 * panel::REOPEN_WAIT.as_millis(),
            );
            std::process::exit(1);
        }
    }
}

/// Register every font the reader has dropped on the card.
///
/// Registered by family name, so a .slint font-family can name one and a font
/// shipped in the image can be overridden by a font of the same name here.
/// Failures are per-file and never fatal: a corrupt TTF costs its own line in
/// the log, not the launcher.
fn register_user_fonts(window: &Rc<MinimalSoftwareWindow>) -> usize {
    // The folder is made only with the card here, for the reason the books
    // folder is: this launcher can start while the card is on a computer, and a
    // fonts folder made on p1 would be one the reader can never fill.
    if card_is_mounted() {
        let _ = std::fs::create_dir_all(USER_FONTS);
    } else {
        say!("libra2-launcher2: no card here, so there are no user fonts to read");
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(USER_FONTS) else {
        return 0;
    };

    let mut paths: Vec<_> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf"))
                .unwrap_or(false)
        })
        .collect();
    paths.sort();

    let mut n = 0;
    for path in paths {
        match window.renderer().register_font_from_path(&path) {
            Ok(()) => {
                say!("libra2-launcher2: font {}", path.display());
                n += 1;
            }
            Err(e) => say!("libra2-launcher2: font {} rejected: {e}", path.display()),
        }
    }
    n
}

/// Where the product's name is written down, once, for the whole image.
///
/// The splash generator reads the same file and tests/36 fails the build if
/// the name appears anywhere else that ships, comments included - so this
/// constant is a PATH and the launcher carries no copy of the word.
const OS_NAME_FILE: &str = "/usr/share/libra2-linux/os-name";

/// The product's name, or empty when the file is not there.
///
/// Empty is not a fallback name: the two surfaces that use it - the Settings
/// root's last row and the page it opens - fall back to the word "About" on
/// its own, which is what they said before and is true either way. A missing
/// file says so in the log rather than being papered over with a guess.
fn os_name() -> String {
    match std::fs::read_to_string(OS_NAME_FILE) {
        Ok(text) => text.trim().to_string(),
        Err(e) => {
            say!("libra2-launcher2: {OS_NAME_FILE}: {e}");
            String::new()
        }
    }
}

/// Read one KEY="value" out of /etc/libra2-linux-release.
fn release_field(key: &str) -> Option<String> {
    let text = std::fs::read_to_string("/etc/libra2-linux-release").ok()?;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix(key) {
            if let Some(v) = rest.strip_prefix('=') {
                return Some(v.trim().trim_matches('"').to_string());
            }
        }
    }
    None
}

/// Format the label Device information and About show.
///
/// It reached the home screen too until round 16c, which took that line off
/// the page: the owner's word was that a gap under the grid holding a string
/// Settings already carries makes no sense. The label itself is unchanged and
/// so is this function; only the number of places it is drawn.
///
/// Split out from the file read so it can be tested. The whole point of this
/// string is that the owner reads it off the glass to know WHICH build booted,
/// and a label that lies about that is worse than no label - so the shape of
/// it is worth pinning down in a test rather than in a comment.
///
/// The version was a literal in the .slint until 6b, which meant it read the
/// same on every image ever flashed and told you nothing.
///
/// The stamp carries the DATE as well as the time. Time alone was ambiguous:
/// two builds made at the same minute on different days read identically, and
/// that is not hypothetical, since VERSION only moves once per round while
/// images get rebuilt within a round all evening.
///
/// UTC is spelled out because build-p1-image.sh stamps with `date -u`, and an
/// unlabelled time reads as local and is an hour out in British summer time.
/// That is exactly how this misled once already.
fn format_build_label(version: &str, build: Option<&str>, stamp: Option<&str>) -> String {
    // The build NUMBER first, because it is strictly better than the stamp at
    // the one job this label has. It is the commit count, so it only ever goes
    // up: two builds can be put side by side and the larger one is the later
    // one, which is arithmetic rather than reading a date backwards. The stamp
    // needed the day added to it precisely because it did not have that
    // property.
    //
    // A field that is present but is not a number is IGNORED here and reported
    // by the caller. Rendering it anyway would put whatever the release file
    // happens to hold on the glass, labelled as a build number, and the whole
    // value of this string is that it can be trusted.
    if let Some(n) = build.filter(|b| !b.is_empty() && b.chars().all(|c| c.is_ascii_digit())) {
        return format!("{version} (build {n})");
    }
    match stamp {
        // 2026-09-01T00:52:03Z -> "0.7.0 · 09-01 00:52 UTC"
        //
        // The older shape, kept as the fallback rather than deleted: an image
        // built before the release file carried a build number still boots,
        // and its label must still say which one it is.
        //
        // UTC is spelled out because build-p1-image.sh stamps with `date -u`,
        // and an unlabelled time reads as local and is an hour out in British
        // summer time. That is exactly how this misled once already.
        Some(d) if d.len() >= 16 => {
            format!("{version} · {}-{} {} UTC", &d[5..7], &d[8..10], &d[11..16])
        }
        // A short or missing stamp loses the time rather than the version.
        // The version is the part that identifies the build; a truncated
        // timestamp rendered anyway would be a worse lie than an absent one.
        _ => version.to_string(),
    }
}

/// What Device information and About show, read from the release file the
/// build writes.
fn build_label() -> String {
    let v = release_field("LIBRA2_LINUX_VERSION").unwrap_or_else(|| "unknown".into());
    let build = release_field("LIBRA2_LINUX_BUILD_NUMBER");
    if let Some(b) = build.as_deref() {
        if b.is_empty() || !b.chars().all(|c| c.is_ascii_digit()) {
            say!(
                "libra2-launcher2: LIBRA2_LINUX_BUILD_NUMBER is {b:?}, which is not a number. Falling back to the build date, and the label will not carry a build number at all."
            );
        }
    }
    format_build_label(
        &v,
        build.as_deref(),
        release_field("LIBRA2_LINUX_P1_BUILD_DATE").as_deref(),
    )
}

/// When this system was made, in epoch seconds, or None if it will not say.
///
/// The sanity gate on every absolute time this launcher prints. A device whose
/// RTC has never been set reads earlier than the day its own software was
/// made, and sysfs::clock_text refuses to name a time on such a clock. Read
/// once at startup because the release file cannot change under a running
/// launcher, and passed to the two places that need it: the status bar clock
/// and the weather cell's "as of" line.
fn build_epoch() -> Option<i64> {
    release_field("LIBRA2_LINUX_P1_BUILD_DATE")
        .as_deref()
        .and_then(sysfs::epoch_from_iso8601)
}

/// The commit the image was built from, for About's small print.
///
/// Empty when the release file does not carry one, which is what an older
/// image looks like. The row then shows the version alone rather than an
/// empty second line, because About binds this straight into a Text that is
/// only created when it is not empty.
fn build_commit() -> String {
    release_field("LIBRA2_LINUX_COMMIT").unwrap_or_default()
}

// ------------------------------------------------------------ the device

/// A system action asked for by a tap.
///
/// Performed by the loop, not by the callback, for the same reason a launch
/// is: the callback runs mid-frame. Powering off from inside it would cut the
/// panel before the frame that closes the quick-settings sheet ever reached
/// the glass, so the last thing the reader saw would be a sheet still open.
#[derive(Clone, Copy)]
enum SysAction {
    Sleep,
    PowerOff,
    /// The Restart button beside Sleep and Power off (18 September 2026).
    Restart,
}

/// Where busybox may have put poweroff. Searched rather than assumed: the
/// launcher is init's respawn child and inherits whatever PATH inittab had.
const POWEROFF_PATHS: [&str; 3] = ["/sbin/poweroff", "/usr/sbin/poweroff", "/bin/poweroff"];
/// And reboot, the same three places.
const REBOOT_PATHS: [&str; 3] = ["/sbin/reboot", "/usr/sbin/reboot", "/bin/reboot"];

/// What the Display page shows for orientation.
///
/// Reported, not chosen. LIBRA2_FB_ROTATE still sets the quarter turn the
/// launcher STARTS at - which one puts the portrait UI on a panel that reports
/// itself as landscape 1680x1264 is a fact about how the glass is mounted, and
/// fb::Rotation owns it. What round 8d added is that the turn can now change
/// while the launcher runs: libra2-orientd publishes what the device is doing
/// and, with Auto rotate on, the loop follows it between the two portraits.
/// So this is re-published on every change rather than once at startup.
fn orientation_text(rotation: fb::Rotation) -> &'static str {
    match rotation {
        // The platform ruling, and the default.
        fb::Rotation::Cw90 => "Portrait, buttons right",
        fb::Rotation::Cw270 => "Portrait, buttons left",
        fb::Rotation::None => "Landscape",
        fb::Rotation::Cw180 => "Landscape, inverted",
    }
}

/// The two things on the glass that depend on which way round the panel is.
///
/// One call, because they cannot be allowed to disagree: the Display page's
/// Orientation row and its paragraph about the page keys are both statements
/// about `framebuffer.rotation`, and a device that said "Portrait, buttons
/// left" over a paragraph promising them on the right would be worse than one
/// that said neither.
fn publish_rotation(ui: &MainWindow, rotation: fb::Rotation) {
    ui.set_orientation(orientation_text(rotation).into());
    ui.set_keys_side(orient::page_key_side(rotation).into());
}

/// Turn the panel to follow the device.
///
/// THIS IS THE SAME CHOREOGRAPHY AN APP HANDING THE SCREEN BACK ALREADY RUNS,
/// and it is here as one function so there is one copy of it: re-read the
/// geometry, resize the Slint window, reallocate the frame buffer to match,
/// and leave the caller to draw one whole frame. A rotation that resized the
/// window without reallocating the frame would render correct pixels into a
/// buffer of the wrong shape, which looks like a rendering bug and is not one.
///
/// Returns true when something changed and the caller owes the glass a full
/// repaint. False for the two landscape tokens and for a token that names the
/// rotation the launcher is already in.
fn follow_orientation(
    ui: &MainWindow,
    framebuffer: &mut fb::Framebuffer,
    window: &Rc<MinimalSoftwareWindow>,
    frame: &mut Vec<Rgb565Pixel>,
    lw: &mut usize,
    lh: &mut usize,
    want: orient::Orientation,
) -> bool {
    let Some((rotation, (nw, nh))) =
        orient::turn(framebuffer.rotation, framebuffer.xres, framebuffer.yres, want)
    else {
        if want.rotation().is_none() {
            // The launcher has no landscape layout: every page in
            // ui/screens.slint is placed on a fixed portrait, so landscape is a
            // second design that has not been drawn rather than a rotation of
            // this one. Stock does not put its home screen in landscape either.
            // Hold what we have, and say so rather than silently.
            say!(
                "libra2-launcher2: orientation: the device is {}, which the launcher \
                 has no layout for - holding {}",
                want.as_str(),
                orientation_text(framebuffer.rotation)
            );
        }
        return false;
    };

    say!(
        "libra2-launcher2: orientation: {} - turning the panel from {} to {}",
        want.as_str(),
        orientation_text(framebuffer.rotation),
        orientation_text(rotation)
    );
    framebuffer.rotation = rotation;

    // touch_to_logical reads the same field, so the finger follows the pixels
    // with nothing else to do here (fb.rs). The page keys are handled where
    // the events come off the nodes, through orient::through.
    //
    // The size is compared rather than assumed to have changed: a half turn
    // between the two portraits presents the same surface, so the common case
    // resizes nothing and reallocates nothing.
    if (nw, nh) != (*lw, *lh) {
        *lw = nw;
        *lh = nh;
        window.set_size(slint::PhysicalSize::new(nw as u32, nh as u32));
        *frame = vec![Rgb565Pixel(0xffff); nw * nh];
    }
    publish_rotation(ui, rotation);
    true
}

/// Read the published orientation, or say why not.
///
/// None is the ordinary state of a device that has been lying flat since it
/// was switched on, and of one whose reader has Auto rotate off: there is no
/// file. A file that says something this launcher does not understand is a
/// line in the log and then nothing, because turning the screen for a word
/// nobody can name is worse than not turning it.
fn published_orientation() -> Option<orient::Orientation> {
    let path = orient::file_path();
    match orient::read(Path::new(&path)) {
        Ok(o) => o,
        Err(e) => {
            say!("libra2-launcher2: orientation: {e}");
            None
        }
    }
}

/// Start or stop the orientation daemon to match the switch.
///
/// AUTO ROTATE OFF MEANS NOTHING IS MEASURING, not something measuring that
/// nobody reads. The reader asked for the screen to stay where they put it,
/// and the honest way to deliver that is to stop polling the accelerometer -
/// which also stops the file changing under an app that reads it.
///
/// Failures are logged and nothing else: the switch itself is saved either
/// way, so a device where the init script is missing still remembers what was
/// asked for and honours it at the next boot.
fn run_orientd_init(on: bool) {
    let action = if on { "start" } else { "stop" };
    if !Path::new(orient::INIT_SCRIPT).exists() {
        say!(
            "libra2-launcher2: auto rotate: {} is not on this image, so there is \
             nothing to {action}",
            orient::INIT_SCRIPT
        );
        return;
    }
    match std::process::Command::new(orient::INIT_SCRIPT).arg(action).status() {
        Ok(s) => say!(
            "libra2-launcher2: auto rotate: {} {action} exited {s}",
            orient::INIT_SCRIPT
        ),
        Err(e) => say!(
            "libra2-launcher2: auto rotate: {} {action} would not run: {e}",
            orient::INIT_SCRIPT
        ),
    }
}

/// Everything that cannot change while the launcher runs.
///
/// Read once, at startup. This is also where every "we cannot answer that" line
/// is logged, so the reasons appear once in the boot log rather than on every
/// repaint.
///
/// This used to say "read once, at startup, and never again", and the
/// frontlight made that false. It is still read from here, because the sliders
/// have to open on the panel's real state rather than on the .slint defaults,
/// but it is read AGAIN every time an app hands the screen back. See the call
/// to [`adopt_frontlight`] on the return from `launch`, which says why.
///
/// It hands back the one piece of state that outlives it: the serial, which
/// cannot change while the launcher runs but which the Device information page
/// can now be asked to show in full. None means the card would not give one up.
fn publish_static(
    ui: &MainWindow,
    framebuffer: &fb::Framebuffer,
) -> Option<sysfs::SerialGlass> {
    publish_rotation(ui, framebuffer.rotation);

    // The serial sits ahead of the first partition, so it is read from the
    // whole card. Only the masked form is ever LOGGED: it identifies the
    // reader's device, and a boot log is copied about.
    //
    // The glass is the one place that can show the whole thing, and only after
    // a finger asks. That state goes back to the caller rather than staying
    // here, because two things outside this function move it: the tap on the
    // row, and the reader leaving the page.
    let glass = match sysfs::read_serial(Path::new(sysfs::CARD)) {
        Ok(serial) => {
            let glass = sysfs::SerialGlass::new(serial);
            say!("libra2-launcher2: serial {}", glass.masked());
            ui.set_serial(glass.shown().into());
            Some(glass)
        }
        Err(e) => {
            say!("libra2-launcher2: serial: {} unreadable: {e}", sysfs::CARD);
            ui.set_serial("unreadable".into());
            // Nothing to reveal, so the row has nothing to toggle between. The
            // word in the row is the whole message either way.
            None
        }
    };

    // The two idle timers are NOT published here. They used to be, as the one
    // word "Never", because nothing on this device slept on a clock. That is
    // libra2-powerd's clock now and the rows are what power.conf says, which is
    // a file that changes while the launcher runs: see IdleTimers, which reads
    // it at startup and again every time the page opens.

    // The sleep screen used to name the book the reader was in, and there is
    // nothing to publish for it any more: round 14j deleted the text card, and
    // what a sleeping device wears is a picture composed in libra2-ui/src/face.rs from
    // the last book read in our own reader.

    // Networks stay empty because enumerating them needs nl80211, and this
    // rootfs has no `iw` and the launcher has no netlink code
    // (docs/kernel-boot-experiments.md:1045). WifiScreen already draws the
    // honest empty state for exactly this.
    ui.set_networks(slint::ModelRc::new(slint::VecModel::<NetEntry>::from(vec![])));

    adopt_frontlight(ui);

    glass
}

/// Take the frontlight's current state from the hardware, or say there is none.
///
/// Brightness and warmth are read back as the INVERSE of the mix Rust applies:
/// the total is what the two channels are commanding between them, and the
/// warmth is the warm channel's share of it. So a panel someone left warm and
/// dim comes back as warm and dim, rather than as the .slint defaults. The
/// arithmetic and its round trip live in `sysfs::frontlight_adopt`; what is
/// here is the publishing and the logging.
///
/// Called twice: once at startup from publish_static, and once every time an
/// app hands the screen back. The second is not belt and braces. KOReader
/// drives these same two backlight nodes through its own controls and does not
/// put the previous level back on the way out (DEVIATIONS 223), so without the
/// second read the panel sits at KOReader's level while the sliders show the
/// pre-launch values, nothing is written until the reader drags one, and the
/// light then jumps to a number from before the app ran.
///
/// There IS something to read now. Both AW99703 channels bind under the
/// round-6c device tree, both register under /sys/class/backlight, and the
/// panel lights (DEVIATIONS 223). 215's shared-hwen diagnosis was of the
/// BINDING failure only, and fixing it left the panel exactly as dark as
/// before; what actually kept the frontlight off on every boot was that
/// nothing loaded the module, which S20libra2-display now does before this
/// launcher starts.
///
/// Two things are still short of proven, and the code says so where it
/// matters. FL1 warm and FL2 cool is an eyeball reading with the owner
/// present, not a colourimeter, so `frontlight_mix` cross-fades on COMMANDED
/// total and claims nothing about light. And BSTCTR2 is still wrong in the
/// driver: Kobo writes 0x40 for this board's 10 uH inductor, ours never writes
/// that register at all, so the boost runs assuming 4.7 uH. It lights and
/// holds without faults; closing it needs a driver patch.
/// Natural light (round 53): the schedule's own two readings on the glass,
/// as the clock preference writes a time.
fn publish_natural(ui: &MainWindow, prefs: &prefs::HomePrefs) {
    ui.set_natural_light_auto(prefs.natural.on);
    ui.set_natural_bedtime(libra2_ui::natural::hm_clock(prefs.natural.bedtime, prefs.twenty_four).into());
    ui.set_natural_wake(libra2_ui::natural::hm_clock(prefs.natural.wake, prefs.twenty_four).into());
}

/// Natural light, once a minute: the warmth the schedule wants now, written
/// to the channel only when it has moved by a whole percent since the last
/// write. `last` is that percent, and a `None` in it is a request to write
/// whatever the schedule says next (the switch or a time moved).
///
/// Nothing happens with the schedule off, with one reading light, or with
/// the light off: a schedule is not a reason to turn a light on.
fn apply_natural(ui: &MainWindow, prefs: &prefs::HomePrefs, last: &Cell<Option<u8>>) {
    if !prefs.natural.on || !ui.get_warmth_available() || !ui.get_frontlight_on() {
        return;
    }
    let now = now_seconds();
    let offset = zone_offset(prefs, now);
    let place = prefs.place.as_ref().map(|p| (p.lat, p.lon));
    let warmth = libra2_ui::natural::warmth_now(&prefs.natural, place, now, offset);
    let step = libra2_ui::natural::step(warmth);
    if last.get() == Some(step) {
        return;
    }
    last.set(Some(step));
    ui.set_warmth(warmth);
    drive_frontlight(ui.get_brightness(), warmth, false);
    say!(
        "libra2-launcher2: natural light: warmth {step}% (bedtime {}, wake {}, morning {}%, local-time ramp)",
        libra2_ui::natural::hm(prefs.natural.bedtime),
        libra2_ui::natural::hm(prefs.natural.wake),
        libra2_ui::natural::step(prefs.natural.day),
    );
}

// ------------------------------------------------ the first run (round 53, item 4)

/// The sequence, by screen, in order. Every page but the first and the last
/// two is one Settings already has; Welcome, the layout page and Add books
/// are the sequence's own.
const SETUP_STEPS: [&str; 7] =
    ["welcome", "language", "time-zone", "wifi", "setup-layout", "weather-setup", "add-books"];

/// Where the sequence is, when it is running.
struct Setup {
    step: Option<usize>,
}

/// Put one step on the glass, with the bar's two words for it. The time zone
/// page is opened the way its own row opens it, through the clock's page.
fn setup_show(ui: &MainWindow, timepiece: &Rc<RefCell<Clock>>, built: Option<i64>, step: usize) {
    let screen = SETUP_STEPS[step.min(SETUP_STEPS.len() - 1)];
    if screen == "time-zone" {
        let mut c = timepiece.borrow_mut();
        c.page.open_zones();
        publish_time(ui, &c, built);
    }
    ui.set_screen(screen.into());
    ui.set_setup_step(step as i32);
    let last = step + 1 >= SETUP_STEPS.len();
    let (left, right) = match (step, last) {
        (0, _) => ("Skip setup", "Set up"),
        (_, true) => ("Skip", "Done"),
        _ => ("Skip", "Next"),
    };
    ui.set_setup_left(left.into());
    ui.set_setup_right(right.into());
    say!("libra2-launcher2: setup: step {} of {}, {screen}", step + 1, SETUP_STEPS.len());
}

/// The sequence is over, walked or skipped: said in home.conf so the next
/// boot does not ask, and Home.
fn setup_end(
    ui: &MainWindow,
    home: &RefCell<prefs::HomePrefs>,
    store: &prefs::Store,
    setup: &RefCell<Setup>,
    how: &str,
) {
    setup.borrow_mut().step = None;
    home.borrow_mut().setup_done = true;
    store.save(&home.borrow());
    ui.set_setup_step(-1);
    ui.set_screen("home".into());
    say!("libra2-launcher2: setup: {how}; home.conf says setup-done");
}

// ------------------------------------------------ the PIN lock (round 53, item 3)

/// What the sheet is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LockPurpose {
    /// A wake or a boot: the digits open the device.
    Unlock,
    /// Power and sleep: the first entry of a new PIN.
    Choose,
    /// And the second, which has to match.
    Confirm,
}

/// Where the glass goes when the sheet is done, and whether a parked reader
/// was owed the wake's page.
#[derive(Clone, Debug)]
struct LockAfter {
    screen: String,
    resident: bool,
}

/// The sheet's state, owned by the launcher: the sheet draws it and the
/// arithmetic is libra2-ui/src/lock.rs's.
struct LockSheet {
    purpose: LockPurpose,
    typed: String,
    first: Option<String>,
    attempts: libra2_ui::lock::Attempts,
    wrong_just_now: bool,
    mismatch: bool,
    after: Option<LockAfter>,
    /// The wait last drawn, so the countdown repaints once a second and not
    /// once a pass.
    waiting_shown: i64,
    /// A right answer, or a PIN chosen, or Cancel: the loop takes it and
    /// puts the glass where `after` says, because the parked reader and the
    /// launch queue are the loop's and not a callback's.
    opened: bool,
}

impl Default for LockSheet {
    fn default() -> Self {
        LockSheet {
            purpose: LockPurpose::Unlock,
            typed: String::new(),
            first: None,
            attempts: libra2_ui::lock::Attempts::default(),
            wrong_just_now: false,
            mismatch: false,
            after: None,
            waiting_shown: 0,
            opened: false,
        }
    }
}

impl LockSheet {
    fn begin(&mut self, purpose: LockPurpose, after: LockAfter) {
        self.purpose = purpose;
        self.typed.clear();
        self.first = None;
        self.wrong_just_now = false;
        self.mismatch = false;
        self.after = Some(after);
        self.opened = false;
    }

    fn title(&self) -> &'static str {
        match self.purpose {
            LockPurpose::Unlock => "Enter your PIN",
            LockPurpose::Choose => "Choose a PIN",
            LockPurpose::Confirm => "Enter it again",
        }
    }

    fn line(&self, now: i64) -> String {
        match self.purpose {
            LockPurpose::Unlock => self.attempts.line(now, self.wrong_just_now),
            _ if self.mismatch => "They did not match. Choose a PIN again.".to_string(),
            _ => String::new(),
        }
    }

    fn take_opened(&mut self) -> Option<LockAfter> {
        if self.opened {
            self.opened = false;
            self.after.take()
        } else {
            None
        }
    }
}

fn publish_lock(ui: &MainWindow, sheet: &LockSheet, now: i64) {
    ui.set_lock_title(sheet.title().into());
    ui.set_lock_dots(sheet.typed.len() as i32);
    ui.set_lock_line(sheet.line(now).into());
    ui.set_lock_help(
        if sheet.purpose == LockPurpose::Unlock { libra2_ui::lock::HOW_TO_CLEAR } else { "" }.into(),
    );
    ui.set_lock_can_cancel(sheet.purpose != LockPurpose::Unlock);
}

/// The way in without the PIN: a file the owner puts on the card from a
/// computer. Found, it clears the lock and is removed, and both are said.
fn lock_cleared_by_file(home: &RefCell<prefs::HomePrefs>, store: &prefs::Store) -> bool {
    let path = Path::new(sysfs::BOOKS_MOUNT)
        .join(prefs::MACHINERY)
        .join(libra2_ui::lock::UNLOCK_FILE);
    if !path.exists() {
        return false;
    }
    home.borrow_mut().lock.on = false;
    store.save(&home.borrow());
    match std::fs::remove_file(&path) {
        Ok(()) => say!(
            "libra2-launcher2: lock: {} was on the card, so the lock is off and the file is gone",
            path.display()
        ),
        Err(e) => say!(
            "libra2-launcher2: lock: {} was on the card, so the lock is off; the file could not \
             be removed ({e}) and will clear it again next time",
            path.display()
        ),
    }
    true
}

/// Eight bytes of the kernel's randomness as hex; the clock if there is none.
fn new_salt() -> String {
    use std::io::Read;
    let mut bytes = [0u8; 8];
    let read = std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .is_ok();
    if !read {
        bytes = (now_seconds() as u64).to_le_bytes();
    }
    libra2_ui::lock::salt_from(&bytes)
}

mod libra_b_light;

fn adopt_frontlight(ui: &MainWindow) {
    if libra_b_light::selected() {
        let bound = libra_b_light::bind();
        ui.set_warmth_available(bound);
        // The switch starts OFF. First explicit ON uses Nickel's 20% cold point.
        ui.set_brightness(0.2);
        ui.set_warmth(0.0);
        ui.set_frontlight_on(false);
        say!("libra2-launcher2: LM3630A calibrated interface bound={bound}");
        return;
    }
    let fl = sysfs::frontlight(Path::new(sysfs::BACKLIGHT));

    // Warmth is one channel balanced against the other. With fewer than two it
    // is not a control, and the UI is told so rather than drawing a slider
    // that answers a drag by doing nothing.
    ui.set_warmth_available(fl.can_warm());

    let (total, warmth) = sysfs::frontlight_adopt(&fl);

    ui.set_brightness(total);
    ui.set_warmth(warmth);
    ui.set_frontlight_on(total > 0.0);

    match (&fl.warm, &fl.cool) {
        (Some(_), Some(_)) => say!(
            "libra2-launcher2: frontlight: both channels bound - {} warm, {} cool - \
             adopted {:.0}% at {:.0}% warm, on {} ({} colours x {} percents, \
             sector {} of {}, sha256 {}...)",
            sysfs::FRONTLIGHT_WARM,
            sysfs::FRONTLIGHT_COOL,
            total * 100.0,
            warmth * 100.0,
            frontlight_table::ITEM_NAME,
            frontlight_table::COLOURS,
            frontlight_table::PERCENTS,
            frontlight_table::SOURCE_SECTOR,
            frontlight_table::SOURCE,
            &frontlight_table::SOURCE_SHA256[..12]
        ),
        (Some(_), None) | (None, Some(_)) => say!(
            "libra2-launcher2: frontlight: only {} is bound, so WARMTH IS UNAVAILABLE - \
             it takes both {} (warm) and {} (cool) to mix one. That channel gets the \
             whole of the brightness instead. Adopted {:.0}%",
            if fl.warm.is_some() { sysfs::FRONTLIGHT_WARM } else { sysfs::FRONTLIGHT_COOL },
            sysfs::FRONTLIGHT_WARM,
            sysfs::FRONTLIGHT_COOL,
            total * 100.0
        ),
        (None, None) => {
            say!(
                "libra2-launcher2: frontlight: neither {} nor {} is under {} - both \
                 channels SHOULD bind and register on this device tree (DEVIATIONS 223), \
                 so this means the aw99703 module was not loaded before the launcher \
                 started. There is no lamp to drive and the controls read zero",
                sysfs::FRONTLIGHT_WARM,
                sysfs::FRONTLIGHT_COOL,
                sysfs::BACKLIGHT
            );
            // Named channels and nothing else, so a device that DID register
            // under some other name is reported rather than silently ignored.
            // This is the failure mode the by-name lookup exists to make loud.
            let strays = sysfs::backlights(Path::new(sysfs::BACKLIGHT));
            if !strays.is_empty() {
                say!(
                    "libra2-launcher2: frontlight: but {} backlight device(s) ARE registered: \
                     {}. The frontlight is addressed by name, never by enumeration order, so \
                     none of these is driven. If the driver has renamed its devices, fix the \
                     names in sysfs.rs rather than reaching for devices[0].",
                    strays.len(),
                    strays
                        .iter()
                        .map(|d| d.display().to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
    }
}

thread_local! {
    /// The last frontlight (brightness, warmth) pair a log line was written
    /// for, both as whole percentages.
    ///
    /// A slider drag fires the changed callback on every commit, and stderr on
    /// this device is the boot log on the card. Deduplicating on the requested
    /// values keeps the log proportionate to what the reader did rather than
    /// to how often they touched the glass. Errors are never suppressed this
    /// way.
    static FRONTLIGHT_LOGGED: RefCell<Option<(i64, i64)>> = const { RefCell::new(None) };

    /// Whether the "there is no backlight device" line has been said. It is a
    /// fact about this kernel and it cannot change while we run, so it is said
    /// once.
    static FRONTLIGHT_ABSENT_LOGGED: RefCell<bool> = const { RefCell::new(false) };

    /// The last refusal printed. Only the live drag path consults it, and only
    /// to avoid saying the same thing once per frame for the length of a drag.
    /// Cleared as soon as a write succeeds, so the next failure is loud again.
    static FRONTLIGHT_REFUSED: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The frontlight callback carries no arguments: the sliders write straight
/// into the window's own properties and then say "something moved". So the
/// wanted values are read back out of the UI here.
///
/// Brightness is the TOTAL output and warmth is its colour, which is the
/// control pair Kobo's ComfortLight offers and the pair the reviewed mockups
/// draw. sysfs::frontlight_mix owns the lookup and the reasoning behind it;
/// this function's whole job is to read the two properties, hand them over,
/// and say out loud what reached the hardware.
fn apply_frontlight(ui: &MainWindow) {
    // Off means zero, not "leave it where it was": the switch has to do
    // something or it is a lie.
    let total = if ui.get_frontlight_on() { ui.get_brightness() } else { 0.0 };
    drive_frontlight(total, ui.get_warmth(), false);
}

/// The same drive, from an explicit pair, for the values a finger passes
/// through mid-drag.
///
/// `live` says which this is, and it changes exactly one thing: what gets
/// said. A committed change writes one line naming the codes; a drag would
/// write one per whole percent it crosses, and stderr on this device is the
/// boot log on the card. So the live path stays quiet about ordinary writes
/// and the release says where the reader left it.
///
/// Refusals are NOT silenced by it. A live write that fails prints, and the
/// only thing `live` does to that is collapse a repeat of the SAME message -
/// a channel that has stopped answering says so once per drag rather than
/// once per frame. The first occurrence always prints, which is what "never
/// swallowed" has to mean on a path that can run once per frame.
fn drive_frontlight(total: f32, warmth: f32, live: bool) {
    if libra_b_light::selected() {
        if let Err(e) = libra_b_light::drive(total, warmth) {
            say!("libra2-launcher2: LM3630A stopped for this boot: {e}");
        }
        return;
    }
    let pct = (total * 100.0).round() as i64;
    let warm_pct = (warmth * 100.0).round() as i64;

    // By NAME. Enumeration order would put whichever channel probed first
    // under the warm slider, and the reader would drag towards amber and get
    // blue the day a probe order or a driver name changed.
    let fl = sysfs::frontlight(Path::new(sysfs::BACKLIGHT));
    if fl.is_empty() {
        let already = FRONTLIGHT_ABSENT_LOGGED.with(|c| c.replace(true));
        if !already {
            say!(
                "libra2-launcher2: frontlight: {pct}% requested and neither {} nor {} is \
                 under {} to receive it - both AW99703 channels bind on this device tree \
                 (DEVIATIONS 223), so the aw99703 module was not loaded before the \
                 launcher started. Further requests are dropped silently.",
                sysfs::FRONTLIGHT_WARM,
                sysfs::FRONTLIGHT_COOL,
                sysfs::BACKLIGHT
            );
        }
        return;
    }

    let fresh = FRONTLIGHT_LOGGED.with(|c| c.replace(Some((pct, warm_pct)))) != Some((pct, warm_pct));
    let wrote = sysfs::set_frontlight(&fl, total, warmth);

    // A frontlight that stopped taking values is something the reader can see
    // happening, so this is never swallowed. On the live path it is collapsed
    // instead: the same message twice running says nothing new.
    for e in &wrote.errors {
        let repeat =
            live && FRONTLIGHT_REFUSED.with(|c| c.replace(Some(e.clone()))) == Some(e.clone());
        if !repeat {
            say!("libra2-launcher2: frontlight: refused: {e}");
        }
    }
    if wrote.errors.is_empty() {
        FRONTLIGHT_REFUSED.with(|c| *c.borrow_mut() = None);
    }

    // The drag says nothing more. What the reader settled on is said by the
    // commit that follows the release.
    if live {
        return;
    }

    if fresh {
        let raw = |v: Option<i64>| match v {
            Some(v) => v.to_string(),
            None => "-".to_string(),
        };
        if fl.can_warm() {
            say!(
                "libra2-launcher2: frontlight: {pct}% at {warm_pct}% warm -> {} <- {}, {} <- {}",
                sysfs::FRONTLIGHT_WARM,
                raw(wrote.warm),
                sysfs::FRONTLIGHT_COOL,
                raw(wrote.cool)
            );
        } else {
            say!(
                "libra2-launcher2: frontlight: {pct}% -> {} <- {}; warmth is unavailable with \
                 one channel, so the whole brightness went to it",
                if fl.warm.is_some() { sysfs::FRONTLIGHT_WARM } else { sysfs::FRONTLIGHT_COOL },
                raw(if fl.warm.is_some() { wrote.warm } else { wrote.cool })
            );
        }
    }
}

/// Values that change while the launcher is running.
///
/// Refresh policy, and the reason for it: a full GC16 on this panel costs
/// 402 ms whatever the area, so a once-a-second clock tick would spend the
/// device's whole refresh budget on a minute hand. There is no timer here.
/// This is called at startup, when the reader navigates (which is a repaint
/// that is already being paid for), and when an app hands the screen back.
///
/// Re-publishing an unchanged value is free: Slint compares before it marks a
/// property dirty (i-slint-core-1.17.1/properties.rs:1023-1025), so a value
/// that has not moved costs no repaint and no refresh.
fn publish_volatile(ui: &MainWindow) {
    // THE CLOCK IS NOT HERE ANY MORE. It used to be, because it could only
    // ever change when something else redrew the screen anyway. Round 9a gave
    // the device a clock that really runs, so it is published by clock::publish
    // - which needs the reader's zone and their choice of 12 or 24 hours, and
    // neither of those is something this function can reach - and the loop
    // republishes it on the minute. See the minute block in main().
    publish_battery(ui);
    publish_storage(ui);

    // The radio is NOT read here any more. It used to be two sysfs
    // attributes, which could be read inside a frame; it is now a run of
    // /usr/sbin/libra2-wifi, which cannot. The loop asks for a status on every
    // navigation that lands on a Wi-Fi surface and folds the answer in when it
    // arrives - see the Radio block in main.
    // The USB login, on About. Volatile rather than published once at
    // startup: the gadget re-enumerates when the cable moves, so usb0 can
    // arrive, go and come back while the launcher runs, and About must show
    // what is true when the reader is looking at it - not what was true at
    // boot. Round 6c: this is the only place the address appears at all,
    // since the boot splash that used to print it is gone.
    ui.set_ssh(
        sysfs::usb_ssh_text(Path::new(sysfs::NET), sysfs::usb_iface(), sysfs::ipv4_addr).into(),
    );
}

fn publish_battery(ui: &MainWindow) {
    match sysfs::find_battery(Path::new(sysfs::POWER_SUPPLY)) {
        Some((_dir, b)) => {
            // No capacity attribute means no percentage. Zero is the only
            // value the UI can hold for that, because `battery` is an int with
            // no unknown state - see the report accompanying this change.
            ui.set_battery(b.display_capacity().unwrap_or(-1));
            // The pack's own word for what it is doing, verbatim, for the
            // battery card the top bar now drops. Same read, same Battery
            // struct: the card asks the gauge nothing the bar and the Power
            // page were not already asking it. Empty when the driver has no
            // `status` attribute, which the card renders as "Unknown" rather
            // than guessing at "Discharging".
            ui.set_battery_status(b.status.clone().unwrap_or_default().into());
            ui.set_runtime(sysfs::runtime_text(&b).into());
        }
        None => {
            say!(
                "libra2-launcher2: battery: no node of type Battery under {}",
                sysfs::POWER_SUPPLY
            );
            // No gauge node at all: -1, not 0. Zero is a reading;
            // this is the absence of one, and the UI hides the glyph.
            ui.set_battery(-1);
            ui.set_battery_status("".into());
            ui.set_runtime("no battery data".into());
        }
    }
}

/// The storage page. Books is what is used on the FAT partition, System is
/// what is used on the rootfs, Free is what is left on the FAT partition, and
/// the bar is the FAT partition's own used fraction. Two filesystems, said
/// plainly, rather than one invented total.
fn publish_storage(ui: &MainWindow) {
    match sysfs::usage("/") {
        Ok(u) => ui.set_system_size(sysfs::fmt_size(u.used).into()),
        Err(e) => {
            say!("libra2-launcher2: storage: statvfs / failed: {e}");
            ui.set_system_size("unknown".into());
        }
    }

    // statvfs on an unmounted mount point SUCCEEDS and returns the rootfs
    // numbers, so the mount is checked first. S00libra2-logs has a path where
    // the FAT mount fails and the boot carries on, which is exactly when this
    // would otherwise print the rootfs as if it were the card.
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    if !sysfs::is_mounted(&mounts, sysfs::BOOKS_MOUNT) {
        say!(
            "libra2-launcher2: storage: {} is not mounted - books and free space are \
             unknown, not zero",
            sysfs::BOOKS_MOUNT
        );
        ui.set_books_size("not mounted".into());
        ui.set_free_size("not mounted".into());
        ui.set_used_fraction(0.0);
        // Home's storage widget says "No card" rather than a size, on the same
        // rule: an unmounted mount point statvfs's as the ROOTFS, so a number
        // here would be p1's free space wearing the card's label.
        ui.set_storage_ready(false);
        return;
    }

    match sysfs::usage(sysfs::BOOKS_MOUNT) {
        Ok(u) => {
            ui.set_books_size(sysfs::fmt_size(u.used).into());
            ui.set_free_size(sysfs::fmt_size(u.avail).into());
            ui.set_used_fraction(u.used_fraction());
            ui.set_storage_ready(true);
        }
        Err(e) => {
            say!(
                "libra2-launcher2: storage: statvfs {} failed: {e}",
                sysfs::BOOKS_MOUNT
            );
            ui.set_books_size("unknown".into());
            ui.set_free_size("unknown".into());
            ui.set_used_fraction(0.0);
            ui.set_storage_ready(false);
        }
    }
}

/// Sleep, which this device does not do.
///
/// Not an oversight and not laziness. Suspend is unvalidated on the mainline
/// kernel and explicitly parked (DEVIATIONS 172); the KOReader port removes
/// its autosuspend plugin for the same reason, so that an idle timer is not
/// the first thing to try it in the field (docs/koreader-port.md:100-103); and
/// round 2b measured, on the STOCK kernel, that `mem` wakes only on the power
/// button and that the 8723DS wedges across a suspend it was loaded through
/// (docs/plans/round-2b.md, Addendum B points 1 and 4). None of that has been
/// re-measured on this kernel.
///
/// Writing `mem` to /sys/power/state would therefore be a coin toss whose
/// losing side is a device that never comes back and cannot be recovered
/// without opening the case. So this logs and does nothing, and the button
/// stays honest by being inert rather than dangerous.
///
/// DRAWING THE SLEEP CARD IS A DIFFERENT THING AND IS BUILT. `pm` asks for it,
/// this launcher draws it and acknowledges it (`show_sleep_card`,
/// docs/power/sleep.md section 6), and `pm` is the only program in this system
/// that writes `/sys/power`. What is parked is STARTING a sleep, which is what
/// this row would do, and the gate on that is a bench run rather than a line of
/// code: sleep.md section 7. So the card being ready does not unpark the row,
/// and a round that unparks it should read section 7 first.
fn note_sleep() {
    say!(
        "libra2-launcher2: sleep requested and NOT performed: suspend is parked on this \
         kernel (DEVIATIONS 172). /sys/power/state is deliberately not written - an \
         unvalidated suspend that does not wake is an unrecoverable device."
    );
}

/// Power off, the way S46libra2-powerkey does it: sync, then busybox poweroff,
/// which signals init and lets the rcK stop scripts run.
fn power_off() {
    run_system_action("power off", &POWEROFF_PATHS);
}

/// Restart, the same way: sync, then busybox reboot, which signals init and
/// lets the rcK stop scripts run before the board comes back up.
fn restart() {
    run_system_action("restart", &REBOOT_PATHS);
}

/// One shape for both: the first of `paths` that exists is run, and a board
/// with none of them stays up and says so.
fn run_system_action(what: &str, paths: &[&str]) {
    // SAFETY: sync() takes no arguments and cannot fail.
    unsafe { libc::sync() };

    let Some(path) = paths.iter().find(|p| Path::new(p).exists()) else {
        say!(
            "libra2-launcher2: {what}: none of {paths:?} exists - the device \
             stays up and the reader has to hold the power key"
        );
        return;
    };

    say!("libra2-launcher2: {what}: running {path}");
    match std::process::Command::new(path).status() {
        // init takes it from here. If it somehow returns, the loop carries on
        // rather than leaving a launcher that has stopped drawing.
        Ok(s) => say!("libra2-launcher2: {what}: {path} exited {s}"),
        Err(e) => say!("libra2-launcher2: {what}: {path} failed to start: {e}"),
    }
}

/// Clamp one axis of a damage rect to the frame.
///
/// The bug this replaces: `origin.x as usize`. PhysicalPosition carries i32
/// (i-slint-core-1.17.1/api.rs:86-91), so a negative origin is representable,
/// and casting -1 to usize gives usize::MAX. The slice that follows,
/// `&frame[x0..x1]`, then panics with start greater than end - and this crate
/// is panic = "abort" (Cargo.toml, `[profile.release]`) on init's respawn
/// target, so that panic is a device that stops drawing rather than a
/// backtrace anyone reads.
///
/// Clamped rather than dropped: a rect that starts left of the frame still has
/// pixels inside it, and those pixels are the reader's screen. None means the
/// span lies wholly outside.
fn span(origin: i32, size: u32, limit: usize) -> Option<(usize, usize)> {
    // i64 throughout: i32::MIN plus u32::MAX overflows an i32 and nothing else.
    let end = i64::from(origin) + i64::from(size);
    if end <= 0 {
        return None;
    }
    let start = (i64::from(origin).max(0) as usize).min(limit);
    let end = (end as usize).min(limit);
    if start >= end {
        None
    } else {
        Some((start, end))
    }
}

// -------------------------------------------------------- SIGUSR1, SIGUSR2

/// Raised by the SIGUSR1 handler, cleared by the loop that acts on it.
///
/// "The panel is not where you left it." Something outside this process has
/// written to the glass and our own damage region knows nothing about it, so
/// the next frame has to be a whole one rather than the few rows Slint thinks
/// changed. The suspend splash is the case that asked for it (DEVIATIONS 237):
/// pm draws a full-screen mark before a suspend, and on resume nothing here
/// repainted, so the splash sat on the glass until the reader touched it. With
/// this, pm's resume path is one `kill -USR1` to our pid.
static PANEL_DIRTY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The handler itself, which sets a flag and returns.
///
/// Nothing is drawn here. A signal handler may only call async-signal-safe
/// functions, and rendering a frame reaches allocation, the font cache and an
/// mmap'd framebuffer - none of which is re-entrant. An atomic store is, so
/// the work happens in the loop, in order, on the next pass.
extern "C" fn on_sigusr1(_sig: libc::c_int) {
    PANEL_DIRTY.store(true, std::sync::atomic::Ordering::SeqCst);
    idle::notify();
}

/// Install it. Called once, before the loop.
fn install_panel_dirty_signal() {
    // Zeroed and then filled: sigaction carries a sigset_t and padding whose
    // layout is the platform's business, and this is the supported way to get
    // an empty mask without naming either.
    unsafe {
        let mut act: libc::sigaction = std::mem::zeroed();
        act.sa_sigaction = on_sigusr1 as usize;
        // SA_RESTART so a signal arriving while the loop is blocked in poll()
        // resumes the wait instead of returning EINTR into input.rs, which
        // reads an interrupted poll as a failure worth logging.
        act.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut act.sa_mask);
        if libc::sigaction(libc::SIGUSR1, &act, std::ptr::null_mut()) != 0 {
            // Not fatal: the launcher draws perfectly well without it, and the
            // only thing lost is an automatic repaint after a resume.
            say!(
                "libra2-launcher2: could not install the SIGUSR1 handler: {}. \
                 A resume will not repaint until the reader touches the glass.",
                std::io::Error::last_os_error()
            );
        }
    }
}

/// True exactly once per raise: a resume is an event, not a state.
fn take_panel_dirty() -> bool {
    PANEL_DIRTY.swap(false, std::sync::atomic::Ordering::SeqCst)
}

/// Raised by the SIGUSR2 handler, cleared by the loop that acts on it.
///
/// "The low-battery file has changed" (docs/apps.md section 7). libra2-powerd
/// sends one on every change - the write AND the removal - so this means
/// re-read the file, not show a warning: the file may have gone by the time
/// the read happens, and that is a cleared warning rather than an error.
///
/// UNTIL THIS EXISTED, A LOW BATTERY KILLED THE LAUNCHER. The default
/// disposition of SIGUSR2 is to terminate the process, and nothing here
/// installed a handler for it, so the first warning powerd published took the
/// launcher down and inittab respawned it (DEVIATIONS 361, and
/// docs/power/sleep.md section 6's second finding, which is also why the sleep
/// card is asked for with SIGUSR1).
static BATTERY_NEWS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The handler itself, which sets a flag and returns. An atomic store is
/// async-signal-safe; opening a file is not, so the read happens in the loop.
extern "C" fn on_sigusr2(_sig: libc::c_int) {
    BATTERY_NEWS.store(true, std::sync::atomic::Ordering::SeqCst);
    idle::notify();
}

/// Install it. Called once, beside the SIGUSR1 handler and before the loop.
fn install_low_battery_signal() {
    unsafe {
        let mut act: libc::sigaction = std::mem::zeroed();
        act.sa_sigaction = on_sigusr2 as usize;
        // SA_RESTART for the SIGUSR1 handler's reason: a signal arriving while
        // the loop is blocked in poll() resumes the wait instead of returning
        // EINTR into input.rs, which reads an interrupted poll as a failure
        // worth logging.
        act.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut act.sa_mask);
        if libc::sigaction(libc::SIGUSR2, &act, std::ptr::null_mut()) != 0 {
            // NOT FATAL, and worse than the SIGUSR1 case if it ever happens:
            // with no handler installed the default disposition stands, and
            // the next low battery ends this process. Said in as many words.
            say!(
                "libra2-launcher2: could not install the SIGUSR2 handler: {}. A low battery \
                 will end this process instead of drawing a warning.",
                std::io::Error::last_os_error()
            );
        }
    }
}

/// True exactly once per raise, for take_panel_dirty's reason: one signal is
/// one re-read.
fn take_battery_news() -> bool {
    BATTERY_NEWS.swap(false, std::sync::atomic::Ordering::SeqCst)
}

/// Read the low-battery file and put the notice up if it is news.
///
/// Called at startup AND on every SIGUSR2, because powerd can reach the
/// threshold before this process exists and can clear it while the launcher is
/// stuck inside an app (docs/apps.md section 7).
///
/// The card is the surface, and it is the battery card the top bar already
/// drops: the reader is told the battery is low over the charge, the pack's own
/// state word and the estimate that say how low, on a layer a tap outside puts
/// away. Nothing else is disturbed - the screen underneath is whatever they
/// were reading.
fn read_low_battery(ui: &MainWindow, warning: &mut power::Warning, dir: &Path) {
    let charge = power::read_charge(dir);
    match &charge {
        power::Charge::Clear => {}
        power::Charge::At(pct) => {
            say!("libra2-launcher2: battery: powerd says the charge is {pct}%")
        }
        power::Charge::Unreadable(_) => {}
    }
    let news = warning.reread(charge);
    ui.set_low_battery(warning.line().into());
    if news {
        // The gauge is read again here rather than trusted from the last
        // navigation: the card is about to draw a percentage and a status word,
        // and this is the one moment on this device where those numbers are
        // what the reader came for.
        publish_battery(ui);
        ui.set_open_card("batt".into());
        say!("libra2-launcher2: battery: the low-battery notice is on the glass");
    }
}

// ------------------------------------------------------------------- the loop

// ------------------------------------------------------------------ terminal

/// The word on the keyboard's filled key while the terminal is up.
///
/// The board is rebuilt when the page opens because the label is baked into
/// the key's cap, which is the same reason the rename sheet rebuilds it.
pub const TERM_COMMIT: &str = "Enter";

/// Everything the terminal page owns while it is open.
///
/// It is a page rather than an app, so unlike a launch there is no panel
/// handover and no process to wait for: the shell runs beside the launcher and
/// the launcher keeps drawing. What has to be kept straight instead is which
/// frame of the grid is on the glass, which is what `shown` is for.
struct Terminal {
    session: Option<term::Session>,
    /// The frame currently on the panel. The next one is diffed against it.
    shown: term::Grid,
    /// The next pass owes the whole grid rather than the difference: the page
    /// has just opened, a shell has just started, or something painted over
    /// it. Set generously; a wrong `true` costs one full-grid update and a
    /// wrong `false` leaves the reader looking at a stale screen.
    full: bool,
    /// Where the back chevron goes, captured when the page was opened, because
    /// the Terminal is reachable from Home and from My Apps and back means the
    /// one you came from.
    origin: String,
}

impl Terminal {
    fn new() -> Self {
        Terminal {
            session: None,
            shown: term::Grid::blank(term::ROWS, term::COLS),
            full: true,
            origin: "apps".into(),
        }
    }

    /// Start a shell, or say in the page why there is not one.
    fn start(&mut self, ui: &MainWindow) {
        self.shown = term::Grid::blank(term::ROWS, term::COLS);
        self.full = true;
        match term::Session::open(term::ROWS, term::COLS) {
            Ok(s) => {
                say!(
                    "libra2-launcher2: terminal: {} columns by {} rows, cells {}x{} at \
                     {} px, {} lines of history",
                    term::COLS,
                    term::ROWS,
                    termdraw::CELL_W,
                    termdraw::CELL_H,
                    termdraw::GLYPH_PX,
                    term::SCROLLBACK
                );
                self.session = Some(s);
                ui.set_terminal_exited(false);
            }
            Err(e) => {
                // Loud, and visible on the page rather than only in the log.
                // The page's one line says the shell has closed, which is the
                // truth from the reader's side whether it ended or never
                // started, and a tap tries again.
                say!("libra2-launcher2: terminal: no shell: {e}");
                self.session = None;
                ui.set_terminal_exited(true);
            }
        }
        ui.set_terminal_scrolled(false);
    }

    /// Take the shell down. Called when the page closes, by whatever route.
    fn stop(&mut self, ui: &MainWindow) {
        if let Some(s) = self.session.as_ref() {
            let (n, last) = s.unhandled();
            if n > 0 {
                // The number that decides whether the brief's fallback -
                // alacritty_terminal - is ever needed. Said on the way out
                // rather than counted in silence.
                say!(
                    "libra2-launcher2: terminal: {n} sequence(s) went unhandled, last {last}"
                );
            }
        }
        // Drop runs Session::close, which hangs up the shell and reaps it.
        self.session = None;
        self.full = true;
        ui.set_terminal_exited(false);
        ui.set_terminal_scrolled(false);
    }
}

/// Where a release is dispatched when the gesture turned out to be a swipe.
///
/// Off the panel, because Slint decides a click by where the RELEASE landed:
/// a release outside the element the press was in is a press let go of, which
/// is exactly what a swipe is. Minus a thousand is not a magic number, it is
/// simply nowhere - the surface is 1264 by 1680 and starts at the origin.
const OFF_PANEL: slint::LogicalPosition = slint::LogicalPosition { x: -1000.0, y: -1000.0 };

pub fn main() -> Result<(), String> {
    let mut idle_work = libra2_ui::idlework::Work::from_env()
        .map_err(|error| format!("cannot acquire idle work ownership: {error}"))?;
    // rcK calls this after stopping the interactive display owners. Never
    // open the panel or trust the book-only cache key on this final snapshot.
    if std::env::args().nth(1).as_deref() == Some("--prepare-off-face") {
        prepare_sleep_images(false);
        let options = face::Options::read(Path::new(face::HOME_CONF));
        let said = face::prerender(&face::dir(card_is_mounted()), cache_dir(), options, face_power());
        say!("libra2-launcher2: shutdown face: {said}");
        return Ok(());
    }
    let startup = Instant::now();
    // Mutable, and re-read after every app: the launcher gives the panel up
    // for the duration of a launch and opens it again afterwards, so this
    // binding does not name the same open node for the whole run. See launch()
    // and panel.rs.
    let mut framebuffer = fb::Framebuffer::open(FB_PATH)
        .map_err(|e| format!("{FB_PATH}: {e}"))?;
    let (mut lw, mut lh) = framebuffer.logical_size();
    say!(
        "libra2-launcher2: fb {}x{} {}bpp line={} grayscale={} -> portrait {}x{}",
        framebuffer.xres,
        framebuffer.yres,
        framebuffer.bpp,
        framebuffer.line_length,
        framebuffer.grayscale,
        lw,
        lh
    );

    let mut inputs = input::Input::open().map_err(|e| format!("/dev/input: {e}"))?;
    say!("libra2-launcher2: {} input node(s)", inputs.found());

    // ReusedBuffer: the panel keeps what we last drew, so Slint only needs to
    // hand us the region that actually changed. That is the dirty-region feed
    // DEVIATIONS 181 chose Slint for.
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(LibraPlatform {
        window: window.clone(),
        start: Instant::now(),
    }))
    .map_err(|e| format!("set_platform: {e:?}"))?;
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));

    // Before the UI is built, so the first layout already measures with them.
    let fonts = register_user_fonts(&window);
    say!("libra2-launcher2: {fonts} user font(s) from {USER_FONTS}");

    let ui = MainWindow::new().map_err(|e| format!("MainWindow: {e:?}"))?;
    developer::attach(&ui);
    ui.set_has_frontlight(libra2_ui::platform::capabilities().frontlight);
    ui.set_has_bluetooth(libra2_ui::platform::capabilities().bluetooth);

    // ALL SIX CONTROLS ANSWER IN THIS PROCESS (round 48). Every sheet and both
    // pages the status cluster opens are this program's own, so the strip is
    // drawn live end to end; an app publishes `strip::LIVE_LIGHT` instead and
    // draws four of the six. The word is published rather than written into
    // ui/app.slint so that one file spells it.
    ui.set_bar_live(strip::LIVE_ALL.into());

    let label = build_label();
    let commit = build_commit();
    say!("libra2-launcher2: build {label} {commit}");
    ui.set_version(label.into());
    ui.set_commit(commit.into());
    ui.set_os_name(os_name().into());
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .unwrap_or_default()
        .trim()
        .to_string();
    if !kernel.is_empty() {
        ui.set_kernel(kernel.into());
    }

    // Everything else the panel claims about this device. Before the first
    // frame, so no mockup default ever reaches the glass.
    // The serial comes back out because it is the one static value with a
    // control over it: the Serial row toggles between the masked form and the
    // whole thing, and the whole thing never becomes a UI property.
    let serial = Rc::new(RefCell::new(publish_static(&ui, &framebuffer)));
    publish_volatile(&ui);

    // The tap on that row. Reveal, or mask again; and with no readable serial
    // there is nothing to reveal and the row keeps saying so.
    {
        let serial = serial.clone();
        let weak = ui.as_weak();
        ui.on_serial_pressed(move || {
            let Some(ui) = weak.upgrade() else { return };
            if let Some(glass) = serial.borrow_mut().as_mut() {
                ui.set_serial(glass.tapped().into());
            }
        });
    }

    let apps = Rc::new(RefCell::new(scan_apps()));
    // WHICH ROW OF THE CURRENT TAB THE PAGE KEYS ARE ON, and whether the ring
    // has been shown at all (round 40d). The ring walks the tab a reader is
    // looking at rather than the whole model, because a ring that walked onto
    // an app on a tab nobody is looking at would be a ring nobody can see.
    let focus = Rc::new(RefCell::new(0usize));
    let ring = Rc::new(Cell::new(false));
    // WHICH OF THEM MY APPS DRAWS, as indices into `apps` (round 21).
    //
    // A system app is registered in full and is not a row: it still claims
    // files from My Library, it is still what Home's row opens, and the launch
    // site still looks it up by index. So there is ONE list and one index
    // space, and this says which of them the list, the pager, the focus ring
    // and search may see. A filtered copy of the list would have its own
    // numbering and the row a finger landed on would stop being the app the
    // loop starts.
    let grid = Rc::new(RefCell::new(apps::visible(&apps.borrow())));
    // AND THE ROWS THEMSELVES (round 40d), parallel to `grid`: one finished
    // row per app My Apps draws, with its blurb, its caps category and the
    // line under it already composed by `apps::listing`. They are rebuilt when
    // the app list changes and not on every draw, because the line under the
    // category is a stat of the card.
    let listings = Rc::new(RefCell::new(Vec::<apps::Listing>::new()));
    // Which tab, which page, and which apps are on the page that is showing -
    // by index into `listings`, so the row a finger landed on is one lookup
    // away from the app the loop starts.
    let apps_tab = Rc::new(Cell::new(apps::Tab::All));
    let apps_page = Rc::new(Cell::new(0usize));
    let page_rows = Rc::new(RefCell::new(Vec::<usize>::new()));

    let publish = {
        let ui = ui.as_weak();
        let listings = listings.clone();
        let page_rows = page_rows.clone();
        let apps_tab = apps_tab.clone();
        let apps_page = apps_page.clone();
        let focus = focus.clone();
        let ring = ring.clone();
        move || {
            let Some(ui) = ui.upgrade() else { return };
            let list = listings.borrow();
            let tab = apps_tab.get();
            // ONE PUBLISHER, which cuts the tab and the page and hands back
            // what it put on the glass. The page it used is its own answer -
            // it clamps one that is past the end of a list that shrank - so it
            // is read back here rather than assumed.
            let rows = appsview::publish(&ui, &list, tab, apps_page.get());
            apps_page.set(ui.get_home_page().max(0) as usize);
            *page_rows.borrow_mut() = rows;

            // THE RING IS A ROW OF THE PAGE SHOWN. It walks the tab, so it can
            // be on a row of another page; then nothing is marked here, which
            // is the truth about what is on the glass.
            let on_tab = apps::on_tab(&list, tab);
            let mut f = focus.borrow_mut();
            *f = (*f).min(on_tab.len().saturating_sub(1));
            let here = ring.get()
                && !on_tab.is_empty()
                && *f / library::LIST_ROWS == apps_page.get();
            ui.set_apps_focus_row(if here { (*f % library::LIST_ROWS) as i32 } else { -1 });
        }
    };

    // The rows themselves, rebuilt from the app list and then drawn.
    //
    // SEPARATE FROM `publish` BECAUSE A ROW'S OWN LINE IS A STAT OF THE CARD.
    // `apps::listing` asks the card how big this app's image is, which is what
    // a row says when its manifest names no version; a tab change or a page
    // turn must not pay for that. So this is called at startup and when an app
    // is installed or removed, and `publish` is called for everything else.
    let restack = {
        let apps = apps.clone();
        let grid = grid.clone();
        let listings = listings.clone();
        let publish = publish.clone();
        move || {
            let apps = apps.borrow();
            let shown = apps::visible(&apps);
            let card = apps::card_apps_dir();
            let rows: Vec<apps::Listing> =
                shown.iter().filter_map(|i| apps.get(*i)).map(|a| apps::listing(a, &card)).collect();
            say!(
                "libra2-launcher2: apps: {} row(s) over {} tab(s), and {} system app(s) \
                 that are registered and not shown",
                rows.len(),
                apps::tabs(&rows.iter().map(|l| l.category).collect::<Vec<_>>()).len(),
                apps.len() - shown.len()
            );
            *listings.borrow_mut() = rows;
            *grid.borrow_mut() = shown;
            drop(apps);
            publish();
        }
    };
    restack();

    // THE FOCUS RING, AND THE PAGE IT IS ON (round 40d).
    //
    // The page keys walk the ring down the tab a reader is looking at, so it
    // can walk onto a row of another page. The page follows it, which is what
    // this is: the ring is a row of the page shown and only Rust knows which
    // page a given app is on.
    let show_focus = {
        let apps_page = apps_page.clone();
        let focus = focus.clone();
        let ring = ring.clone();
        let publish = publish.clone();
        move |i: usize| {
            ring.set(true);
            *focus.borrow_mut() = i;
            apps_page.set(i / library::LIST_ROWS);
            publish();
        }
    };

    // The same closure, kept where the loop can reach it (round 25b).
    //
    // My Apps is drawn once at startup because the app list only ever changed
    // at startup: `libra2-appmount` mounts what is on the card immediately
    // before the launcher is exec'd, so the scan taken here was the whole
    // truth for the life of the process. Adding or removing an app from inside
    // the launcher is the first thing that makes it stale, and the brief's own
    // sentence is that the row arrives with no reboot. So the scan is redone
    // when one of those finishes, through THIS closure rather than a second
    // copy of it: one place composes a row and one place decides which apps
    // are shown.
    let refresh_apps: Rc<dyn Fn()> = {
        let apps = apps.clone();
        let restack = restack.clone();
        Rc::new(move || {
            *apps.borrow_mut() = scan_apps();
            restack();
        })
    };

    // Whether the finger that is coming up has been down long enough to be a
    // HOLD rather than a tap.
    //
    // Stamped by the loop below immediately before the release is dispatched,
    // so a Slint callback that fires on that release can read it. It is here
    // rather than in the .slint because the touch node is read here and
    // nowhere else, and a scene that timed its own presses would be a second
    // opinion about what a long press is.
    let held = Rc::new(Cell::new(false));

    // --- the home dashboard's four cells ------------------------------------
    //
    // Two of them hold an APP, and which app is a preference kept on the card
    // (prefs.rs). The store is opened against /proc/mounts rather than against
    // the existence of /mnt/onboard, because with p3 unmounted that path is an
    // ordinary directory on p1 and a "saved" preference there would be
    // destroyed by the next flash while looking perfectly fine.
    // Shared rather than owned by main alone: the weather callbacks below save
    // a chosen place the moment it is chosen, and the loop still hands the same
    // store to publish_home after every app. One store, one file.
    let store = Rc::new(prefs::Store::open(
        Path::new(sysfs::BOOKS_MOUNT),
        Path::new(prefs::MOUNTS),
    ));
    let home = Rc::new(RefCell::new(store.load()));
    publish_natural(&ui, &home.borrow());
    // THE PIN LOCK, AT BOOT (round 53, item 3). Armed and not cleared by the
    // card's unlock file, the first screen is the sheet and Home waits behind
    // it. Everything else the launcher does at start goes on regardless.
    let lock_sheet = Rc::new(RefCell::new(LockSheet::default()));
    if home.borrow().lock.armed() && !lock_cleared_by_file(&home, &store) {
        lock_sheet.borrow_mut().begin(
            LockPurpose::Unlock,
            LockAfter { screen: "home".to_string(), resident: false },
        );
        ui.set_screen("lock".into());
        publish_lock(&ui, &lock_sheet.borrow(), now_seconds());
        say!("libra2-launcher2: lock: the PIN is asked for at boot");
    }
    ui.set_lock_on(home.borrow().lock.on);
    match (store.durable(), store.path()) {
        (true, Some(path)) => {
            say!("libra2-launcher2: home: choices are kept at {}", path.display())
        }
        _ => say!(
            "libra2-launcher2: home: running on defaults; nothing will be saved"
        ),
    }

    // --- auto rotate --------------------------------------------------------
    //
    // The reader's choice, from the card, before anything is drawn: the
    // checkbox has to open on what they last asked for, and the first frame
    // has to be in the orientation the device is actually being held in.
    //
    // It is a Cell rather than a re-read of the file on every use because two
    // places need it inside closures that cannot borrow the store, and because
    // "what the reader asked for" is exactly the kind of value that must have
    // one holder.
    let auto_rotate = Rc::new(Cell::new(store.auto_rotate()));
    ui.set_auto_rotate(auto_rotate.get());
    say!(
        "libra2-launcher2: auto rotate is {}",
        if auto_rotate.get() { "on" } else { "off" }
    );

    // --- show book covers full screen ---------------------------------------
    //
    // Round 17c B3. Stock's own row on the Energy saving page, in stock's own
    // words, choosing between the two sleep and powered-off compositions
    // libra2-ui/src/face.rs builds. A Cell for the same two reasons auto rotate is one:
    // it is read inside closures that cannot borrow the store, and there has
    // to be one holder of what the reader asked for.
    //
    // IT IS ALSO HALF OF WHAT THE POWERED-OFF FACE IS MADE OF. See
    // refresh_off_face: the halt has no launcher to ask, so the picture it
    // draws is pre-rendered - by the reader after its first frame since round
    // 37, and here at the three moments the reader cannot cover.
    ui.global::<Appearance>().set_dark(home.borrow().dark_mode);
    {
        let home = home.clone();
        let store = store.clone();
        ui.on_dark_picked(move |on| {
            home.borrow_mut().dark_mode = on;
            store.save(&home.borrow());
        });
    }

    let covers_full_screen = Rc::new(Cell::new(home.borrow().covers_full_screen));
    // ROUND 14O PART B: SOMETHING THE SLEEPING FACE IS MADE OF HAS MOVED.
    //
    // The face is composed ahead of the press and kept, and the idle look at
    // the foot of the loop asks every few seconds whether the one being kept
    // is still the right one. This is the other half: the two moments a change
    // is KNOWN rather than noticed, so the look happens on that pass instead of
    // up to five seconds later. True at the start because nothing has been
    // composed yet.
    let face_stale = Rc::new(Cell::new(true));
    ui.set_sleep_my_images(home.borrow().sleep_my_images);
    {
        let weak=ui.as_weak(); let store=store.clone(); let home=home.clone();
        let covers=covers_full_screen.clone(); let stale=face_stale.clone();
        ui.on_sleep_my_images_toggled(move || {
            let Some(ui)=weak.upgrade() else {return};
            home.borrow_mut().sleep_my_images=ui.get_sleep_my_images(); store.save(&home.borrow());
            refresh_off_face(covers.get(), "the sleep image choice changed"); stale.set(true);
        });
    }
    ui.set_sleep_without_text(home.borrow().sleep_without_text);
    {
        let weak = ui.as_weak();
        let store = store.clone();
        let home = home.clone();
        let covers = covers_full_screen.clone();
        let stale = face_stale.clone();
        ui.on_sleep_without_text_toggled(move || {
            let Some(ui) = weak.upgrade() else { return };
            home.borrow_mut().sleep_without_text = ui.get_sleep_without_text();
            store.save(&home.borrow());
            refresh_off_face(covers.get(), "the clean sleep switch moved");
            stale.set(true);
        });
    }
    ui.set_show_battery_percentage(home.borrow().show_battery_percentage);
    {
        let weak = ui.as_weak();
        let store = store.clone();
        let home = home.clone();
        ui.on_show_battery_percentage_toggled(move || {
            let Some(ui) = weak.upgrade() else { return };
            home.borrow_mut().show_battery_percentage = ui.get_show_battery_percentage();
            store.save(&home.borrow());
        });
    }
    ui.set_covers_full_screen(covers_full_screen.get());
    say!(
        "libra2-launcher2: the sleeping face draws the cover {}",
        if covers_full_screen.get() { "full screen" } else { "in a frame" }
    );
    // AT START, and not only on the way back from an app. A device that was
    // switched off with a book open comes back up with a face-off.pgm composed
    // by the last launcher; if the image has been reflashed under it, or the
    // reader deleted the book from a computer, this is where that is noticed.
    refresh_off_face(covers_full_screen.get(), "at start");
    {
        let weak = ui.as_weak();
        let store = store.clone();
        let home = home.clone();
        let covers = covers_full_screen.clone();
        let stale = face_stale.clone();
        ui.on_covers_full_screen_toggled(move || {
            let Some(ui) = weak.upgrade() else { return };
            let on = ui.get_covers_full_screen();
            covers.set(on);
            home.borrow_mut().covers_full_screen = on;
            store.save(&home.borrow());
            // AND THE POWERED-OFF FACE WITH IT, at once. The switch changes the
            // picture, and a reader who moves it and then holds the power key
            // would otherwise be switched off into the composition they just
            // turned away from.
            refresh_off_face(on, "the covers switch moved");
            // And the sleeping face, which the switch chooses in exactly the
            // same way. The composition itself is not done inside a Slint
            // callback - that runs in the middle of a frame - so what happens
            // here is one flag and the loop's own look answers it.
            stale.set(true);
        });
    }

    // HOW THE APP TILES ARE INKED (round 35), which is one word on the card
    // and one row on Device information's SCREEN band.
    //
    // Two properties leave here and one word comes back. `app-tile-style` is
    // the file's own key and is what AppTile draws from; `app-tile-options`
    // and `app-tile-current` are the four names and the tick, and they are
    // published together so the row and the list cannot disagree. The chooser
    // hands a NAME back and this turns it into a key again, which is exactly
    // what the two timer rows on the Energy saving page do: the page cannot
    // ask for a style home.conf has no spelling for.
    //
    // It is applied AT ONCE and nothing is reloaded: the property is what the
    // tile is bound to, so the next frame is the new plate.
    let publish_app_tiles = |ui: &MainWindow, style: prefs::TileStyle| {
        ui.set_app_tile_style(style.as_str().into());
        ui.set_app_tile_options(slint::ModelRc::new(slint::VecModel::from(
            prefs::TileStyle::titles()
                .iter()
                .map(|t| slint::SharedString::from(*t))
                .collect::<Vec<_>>(),
        )));
        ui.set_app_tile_current(style.index());
    };
    publish_app_tiles(&ui, home.borrow().app_tiles);
    say!(
        "libra2-launcher2: the app tiles are drawn as {}",
        home.borrow().app_tiles.title()
    );
    {
        let weak = ui.as_weak();
        let store = store.clone();
        let home = home.clone();
        ui.on_app_tile_picked(move |name| {
            let Some(ui) = weak.upgrade() else { return };
            // A name the list did not draw cannot arrive from the page, so
            // this is a refusal and not a fallback: it says so and changes
            // nothing, rather than quietly moving the reader to some other
            // style.
            let Some(style) = prefs::TileStyle::of_title(&name) else {
                say!(
                    "libra2-launcher2: app tiles: {name:?} is not one of the four names, \
                     so nothing was changed"
                );
                return;
            };
            home.borrow_mut().app_tiles = style;
            store.save(&home.borrow());
            publish_app_tiles(&ui, style);
        });
    }

    // WHICH HOME THE READER GETS (rounds 39 and 39d), which is the fourth row
    // on the same band and is published the same way: the names and a tick
    // out, one name back, and `prefs::Layout` owns all of those.
    //
    // The layout is applied AT ONCE and nothing is reloaded, exactly as the
    // tile style is: all three Home layouts are published on every refresh and
    // the scene draws one of them, so the switch is two booleans and the next
    // frame is the other screen.
    let publish_home_layout = |ui: &MainWindow, layout: prefs::Layout| {
        ui.set_home_carousel(layout.is_carousel());
        ui.set_home_carousel_wide(layout == prefs::Layout::Wide);
        ui.set_home_layout_options(slint::ModelRc::new(slint::VecModel::from(
            prefs::Layout::titles()
                .iter()
                .map(|t| slint::SharedString::from(*t))
                .collect::<Vec<_>>(),
        )));
        ui.set_home_layout_current(layout.index());
    };
    publish_home_layout(&ui, home.borrow().home_layout);
    say!(
        "libra2-launcher2: Home is drawn as {}",
        home.borrow().home_layout.title()
    );
    {
        let weak = ui.as_weak();
        let store = store.clone();
        let home = home.clone();
        ui.on_home_layout_picked(move |name| {
            let Some(ui) = weak.upgrade() else { return };
            let Some(layout) = prefs::Layout::of_title(&name) else {
                say!(
                    "libra2-launcher2: home layout: {name:?} is not one of the \
                     names on the row, so nothing was changed"
                );
                return;
            };
            home.borrow_mut().home_layout = layout;
            store.save(&home.borrow());
            publish_home_layout(&ui, layout);
        });
    }

    // The switch, from the reader's side. Three things happen on a toggle and
    // all three have to, or the two halves of the system disagree: the choice
    // is written to the card, the daemon is started or stopped to match, and
    // the loop is asked to re-read the file - which is what makes turning auto
    // rotate back ON catch up with a device that was turned while it was off.
    let recheck_orientation = Rc::new(Cell::new(false));
    {
        let weak = ui.as_weak();
        let store = store.clone();
        let auto_rotate = auto_rotate.clone();
        let recheck = recheck_orientation.clone();
        ui.on_auto_rotate_changed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let on = ui.get_auto_rotate();
            auto_rotate.set(on);
            if !store.save_auto_rotate(on) {
                say!(
                    "libra2-launcher2: auto rotate: nothing was saved, so this choice \
                     lasts until the next boot"
                );
            }
            run_orientd_init(on);
            if on {
                recheck.set(true);
            }
        });
    }

    // --- HOME'S OWN CONTENT (round 21) --------------------------------------
    //
    // Two publishers and one list. `books` is what the row and the stack are
    // drawn from AND what the menu acts on, so a tap resolves against exactly
    // what was on the glass rather than against a fresh listing that may have
    // moved under it.
    //
    // The two slots that used to hold an app are gone with the ruling of
    // 4 September: an app is a tile in My Apps, and the reader every book
    // opens in is the system reader, which is not a tile at all.
    // ROUND 49: THE RECORDS THAT ARE NOT ABOUT BOOKS GO, ONCE, HERE.
    //
    // Until this round the reader wrote a Home record for whatever it was
    // asked to open, so the installer's own report - a `.txt` tapped in Files
    // - became this device's current read, with no jacket and no place in My
    // Library. The reader writes none for a document now, and this is the one
    // line that clears the ones already on a card. At the START and not on
    // every refresh: nothing can make one any more, so once is enough and
    // once is what a reader's history can afford.
    if card_is_mounted() {
        let dir = face::dir(true);
        let gone = recents::drop_documents(&dir, cache_dir(), |p| {
            files::indexes(Path::new(sysfs::BOOKS_MOUNT), prefs::MACHINERY, p)
        });
        if gone > 0 {
            say!(
                "libra2-launcher2: home: {gone} record(s) in {} were documents rather than \
                 books and have been dropped",
                dir.display()
            );
        }
    }
    let books: Rc<RefCell<Vec<recents::Recent>>> = Rc::new(RefCell::new(Vec::new()));
    // ROUND 38 ITEM 2: a second handle on Home's row, for the pre-open at the
    // foot of the loop. Taken here and under another name because `books` is
    // shadowed further down by My Library's saved OPDS catalogues, and the
    // book this system is in the middle of is the first row of THIS one.
    let home_books = books.clone();
    let boot_pending = Rc::new(Cell::new(card_is_mounted()));
    let cached_books = if boot_pending.get() {
        boot::cached(&index::Index::load(&index::dir(Path::new(sysfs::BOOKS_MOUNT))),
            Path::new(sysfs::BOOKS_MOUNT), prefs::MACHINERY)
    } else { Vec::new() };
    say!("libra2-launcher2: boot: Home starts from {} cached books; card reconciliation follows the first frame", cached_books.len());
    let home_on_card = Rc::new(RefCell::new(cached_books));
    let mut boot_walk: Option<boot::Walk> = None;
    let mut boot_frame_waited = false;
    // WHAT THE CARD LOOKED LIKE WHEN IT WAS LAST WALKED (round 37).
    //
    // The count under My Books and My Library's own index are both a walk of
    // every book on the card, and the way back from a BOOK moves nothing on it
    // at all: the reader writes its records into the machinery directory,
    // which round 28's stamp skips by construction. So the walk is asked for
    // rather than assumed, and the question is the one the Wi-Fi share has
    // been asking every three seconds since round 28.
    let walked: Rc<RefCell<share::Walked>> = Rc::new(RefCell::new(share::Walked::new()));
    // EVERY PICTURE THIS LAUNCHER HAS DECODED, IN ONE PLACE (round 38 item 3).
    //
    // Home's four plates and My Library's page of covers are the same kind of
    // thing - a 256 by 339 grey PGM widened for a Slint `image` property - and
    // holding them in one bounded store is what makes the memory a launcher
    // sitting on a home screen is using a number somebody can state.
    // `libra2-launcher/src/imgcache.rs` carries the key, the bound and the derivation of it.
    let plates: Rc<RefCell<imgcache::Cache<slint::Image>>> =
        Rc::new(RefCell::new(imgcache::Cache::new()));
    // AND WHETHER THE READER'S OWN RECORDS HAVE MOVED (round 38 item 4).
    //
    // True until My Library has read them, and true again whenever something
    // that could have written one has run: an app returning, Home's own menu
    // marking a book finished or taking one off the row. It is shared because
    // the screens that WRITE these records are not the screen that draws them.
    let records: Rc<Cell<bool>> = Rc::new(Cell::new(true));
    // WHICH BOOK THE CAROUSEL IS ON (round 39), by index into `books`.
    //
    // Here rather than in the .slint for the reason the long-press menu's book
    // is here: the .slint has three plates and no idea which records they came
    // out of, and only this program knows how long a finger was down or which
    // way it travelled. It is held inside the row on every publish, so a book
    // removed from Home cannot leave the hero pointing past the end.
    let carousel: Rc<Cell<usize>> = Rc::new(Cell::new(0));
    // AND THE PLATES THE RECORDS ARE OWED (round 9c-5 item 4).
    //
    // The same child process My Library's scan runs and at the same nice, over
    // the books Home's own records name. A second walker rather than a second
    // job in the scanner's queue, because the two answer different questions:
    // the scanner's list is the books ON THE CARD and its plates are the
    // index's, and this one's list is the books that have been OPENED and its
    // plates are the reader's own, on p1, which is what an install writes over.
    // libra2-launcher/src/thumbs.rs carries the whole of it, including why a plate this makes
    // serves My Library's grid without a second engine run.
    //
    // It is looked at from inside `refresh_books` below, which is the pass that
    // already knows the reader's records may have moved: an app returning, a
    // book marked finished, a book taken off the row.
    let thumbs = {
        let card = card_is_mounted();
        let data = if card { Some(face::dir(card)) } else { None };
        // The reader binary out of the installed app's own directory, exactly
        // as My Library's scanner takes it, rather than a path written here.
        let reader = reader_app(&apps.borrow())
            .map(|i| apps.borrow()[i].dir.join("libra2-reader"))
            .filter(|p| p.is_file());
        Rc::new(RefCell::new(thumbs::Thumbs::new(
            data,
            cache_dir().to_path_buf(),
            reader,
        )))
    };
    let mut home_art = reader_app(&apps.borrow())
        .and_then(|i| artwork::Covers::new(cache_dir().join("home-art"),
            apps.borrow()[i].dir.join("libra2-reader")).ok());
    let mut home_art_sources = Vec::new();
    let mut scan_activity = Instant::now();
    let mut scan_power_check = Instant::now() - std::time::Duration::from_secs(5);
    let mut scan_on_power = false;
    // THE READING STATS CARD, held between publishes (round 47). It is
    // composed inside `refresh_books` below, which is the one pass that
    // already knows the reader's records may have moved, and every publisher
    // reads it from here rather than walking the records again.
    let stats_now = Rc::new(RefCell::new(StatsNow::default()));
    let refresh_books = {
        let boot_pending = boot_pending.clone();
        let home_on_card = home_on_card.clone();
        let ui = ui.as_weak();
        let books = books.clone();
        let thumbs = thumbs.clone();
        let walked = walked.clone();
        let plates = plates.clone();
        let carousel = carousel.clone();
        let home = home.clone();
        let stats_now = stats_now.clone();
        move || {
            let Some(ui) = ui.upgrade() else { return };
            let card = card_is_mounted();
            let dir = face::dir(card);
            // NO THUMBNAILS AT ALL ARE READ HERE (round 38). This used to ask
            // for the four the row draws, which meant four 86,784 byte reads
            // off p1 and four widenings on every single refresh - on the way
            // back from every app, on every change to the reading records, on
            // the pass after a book landed over the share - of four pictures
            // that had not changed. `recents::Plates` reads them now, through
            // the launcher's one decoded-image cache, so the file is touched
            // once per plate and the widening happens once per plate.
            let mut found = recents::list(&dir, cache_dir(), 0);
            // THE COUNT IS THE CARD'S AND NOT THE ROW'S. Stock puts the
            // library's own number under My Books, so this is a walk of the
            // card - AND ONLY WHEN THE CARD HAS MOVED. With p3 away there is
            // no library to count and the line says none, which is true rather
            // than stale.
            let now = if card && !boot_pending.get() {
                Some(share::stamp(Path::new(sysfs::BOOKS_MOUNT), prefs::MACHINERY))
            } else {
                None
            };
            let count = if boot_pending.get() {
                if card { home_on_card.borrow().len() } else { 0 }
            } else {
                let mut w = walked.borrow_mut();
                match (w.due(now.as_ref()), w.books()) {
                    (false, Some(n)) => n,
                    _ => {
                        let files = if card {
                            files::walk_books(Path::new(sysfs::BOOKS_MOUNT), prefs::MACHINERY)
                        } else { Vec::new() };
                        let n = files.len();
                        *home_on_card.borrow_mut() = files;
                        w.walked(now, n);
                        n
                    }
                }
            };
            if card && found.len() < 3 {
                let index = index::Index::load(&index::dir(Path::new(sysfs::BOOKS_MOUNT)));
                recents::fill_newest(&mut found, &home_on_card.borrow(), &index, &dir);
            }
            say!(
                "libra2-launcher2: home: {} book(s) on the row out of {}, {count} on the card",
                found.len().min(recents::SHOWN),
                found.len()
            );
            // AND THE CARD MOVING EMPTIES THE PICTURES. The key catches a
            // plate that has been rewritten under its own name; this catches
            // the case it cannot see cheaply, which is a card taken away and
            // brought back with other books on it. `now` is round 28's own
            // stamp, already taken a few lines above for the count.
            plates.borrow_mut().stamped(now);
            let store = recents::Plates::in_dir(cache_dir(), plates.clone()).with_artwork(cache_dir().join("home-art")).with_cover_dither();
            recents::publish_books(&ui, &found, count, &store);
            // AND THE OTHER TWO LAYOUTS' PLATES, published on every refresh
            // whichever layout is up: the three are one screen with one set of
            // records behind it, and a carousel that were only published while
            // it was on the glass would be a blank Home for one frame after
            // the chooser closed. One call puts up both carousels' rows.
            carousel.set(recents::step(found.len(), carousel.get(), 0));
            recents::publish_carousel(&ui, &found, carousel.get(), &store);
            // AND THE READING STATS CARD, out of the same records (round 47).
            // The list has just been read, so the three forms are composed off
            // it rather than off a second walk of the directory; only the book
            // form's own `<sha>.read`, `reader.conf` and `sessions.read` are
            // opened here, and only one of each.
            {
                let at = now_seconds();
                let offset = zone_offset(&home.borrow(), at);
                let mut facts = stats::Facts::read(&dir, &found, at, offset);
                // AND THE BOOK THE CARD IS ABOUT IS THE ONE THE CAROUSEL IS ON
                // (round 62). `carousel` was held inside the row a few lines
                // above, so this index is a book or the row is empty; on a
                // Home nobody has flipped it is nought, which is the newest
                // book and the card round 47 drew.
                facts.focus_on(&dir, carousel.get());
                let card = stats::card(home.borrow().stats_card, &facts, at, offset);
                // The plate the book form draws, and only when it asks for
                // one: this is the only place that knows whether a jacket was
                // ever cached for that book. The ring form draws no plate at
                // all, so this is the fallback's picture and the focused
                // book's rather than the newest one's.
                let plate = if card.glyph == stats::GLYPH_BOOK {
                    found.get(carousel.get()).and_then(|b| store.stats_image(b))
                } else {
                    None
                };
                *stats_now.borrow_mut() = StatsNow { facts, card, plate };
            }
            *books.borrow_mut() = found;
            // AND WHATEVER HAS A RECORD AND NO PLATE IS QUEUED (round 9c-5
            // item 4). One readdir and one stat per record on a pass that has
            // just read every one of those records anyway; the making of them
            // is the loop's, one at a time, at the bottom of the run queue.
            thumbs.borrow_mut().look();
        }
    };
    refresh_books();

    // The two cards under the hairline. The weather half of them is composed
    // by libra2-ui/src/weather.rs and read back off the window, so this runs after every
    // weather publish as well as at start; publish_weather calls it.
    let publish_cards = {
        let ui = ui.as_weak();
        let home = home.clone();
        let stats_now = stats_now.clone();
        move || {
            let Some(ui) = ui.upgrade() else { return };
            let now = stats_now.borrow();
            recents::publish_stats_card(&ui, home.borrow().cards, &now.card, now.plate.clone());
        }
    };
    publish_cards();
    {
        let home = home.clone();
        let store = store.clone();
        let publish_cards = publish_cards.clone();
        ui.on_home_card_picked(move |slot, choice| {
            let Some(card) = usize::try_from(choice).ok()
                .and_then(|i| prefs::Card::ALL.get(i).copied()) else { return };
            let Ok(slot) = usize::try_from(slot) else { return };
            if slot >= 2 { return; }
            home.borrow_mut().cards[slot] = card;
            store.save(&home.borrow());
            publish_cards();
        });
    }

    // WHICH FIGURES THE READING STATS CARD SHOWS (round 47), which is the
    // fifth row on the same band and is published the same way: the names and
    // a tick out, one name back, and `prefs::StatsCard` owns all of those.
    //
    // The choice is applied AT ONCE, and unlike the layout it has to be
    // RECOMPOSED rather than switched: the three forms are three different
    // sums over the same records, so the card is composed again and put up.
    // `refresh_books` is the pass that composes it, so it is the pass that
    // runs here, and `publish_cards` puts what it composed on the glass.
    let publish_stats_choice = |ui: &MainWindow, form: prefs::StatsCard| {
        ui.set_stats_card_options(slint::ModelRc::new(slint::VecModel::from(
            prefs::StatsCard::titles()
                .iter()
                .map(|t| slint::SharedString::from(*t))
                .collect::<Vec<_>>(),
        )));
        ui.set_stats_card_current(form.index());
    };
    publish_stats_choice(&ui, home.borrow().stats_card);
    say!(
        "libra2-launcher2: the Reading stats card shows {}",
        home.borrow().stats_card.title()
    );
    {
        let weak = ui.as_weak();
        let store = store.clone();
        let home = home.clone();
        let refresh_books = refresh_books.clone();
        let publish_cards = publish_cards.clone();
        ui.on_stats_card_picked(move |name| {
            let Some(ui) = weak.upgrade() else { return };
            let Some(form) = prefs::StatsCard::of_title(&name) else {
                say!(
                    "libra2-launcher2: reading stats: {name:?} is not one of the \
                     names on the row, so nothing was changed"
                );
                return;
            };
            home.borrow_mut().stats_card = form;
            store.save(&home.borrow());
            publish_stats_choice(&ui, form);
            refresh_books();
            publish_cards();
        });
    }

    // --- the weather cell ---------------------------------------------------
    //
    // The last placeholder on Home. What it shows is fetched by
    // /usr/sbin/libra2-weather under the crontab and read back here; what it
    // shows it FOR is a place the reader chose, which is a preference and
    // lives on the card with the rest of home.conf.
    let built = build_epoch();
    // --- the radio ------------------------------------------------------------
    //
    // Asked what it is doing before the first frame, and asked again on every
    // navigation that lands on a Wi-Fi surface. Two questions at startup: what
    // the supplicant says, and which networks the card remembers - and `known`
    // answers with the radio off, which is exactly when the Edit page is most
    // likely to be opened.
    //
    // Neither of them is waited for. The first frame draws with the radio off,
    // which is what a device that has not answered yet honestly looks like,
    // and the answers land in the frame after.
    let radio = Rc::new(RefCell::new(Radio::new()));
    {
        let mut r = radio.borrow_mut();
        r.ask(wifi::Job::Status, None);
        r.ask(wifi::Job::Known, None);
    }

    // --- the other radio ------------------------------------------------------
    //
    // One question at startup, and it is the one docs/apps.md section 9 asks
    // for: "Read the switch file on startup as well as when it writes it. The
    // card can be edited from a computer between boots." `status` answers with
    // the switch file's own word in its first line, so asking the helper IS
    // reading the file, and it comes back with what the daemon says as well -
    // which is the difference between what somebody asked for and what the
    // device has.
    //
    // Not waited for either. The first frame draws with the switch off, which
    // is how a fresh image ships and what a device that has not answered yet
    // honestly looks like.
    let bluetooth = Rc::new(RefCell::new(Bluetooth::new()));
    bluetooth.borrow_mut().ask(bt::Job::Status);
    bt::publish(&ui, &bluetooth.borrow().page);
    publish_wifi(&ui, &radio.borrow());

    // --- the clock ------------------------------------------------------------
    //
    // The zone and the 12/24 switch come off the card with the rest of the
    // reader's arrangement, and the table of zone rules is compiled in. Nothing
    // is read from the network here and nothing is spawned: what time it is is
    // a syscall, and what the offset is is arithmetic on a rule.
    let timepiece = Rc::new(RefCell::new(Clock::new(&home.borrow())));
    // THE FIRST RUN (round 53, item 4): a fresh install, or one that has never
    // been through the sequence, starts on Welcome; a locked device asks for
    // its PIN first and the sequence waits for another boot.
    let setup = Rc::new(RefCell::new(Setup { step: None }));
    if ui.get_screen() != "lock" && !home.borrow().setup_done {
        setup.borrow_mut().step = Some(0);
        setup_show(&ui, &timepiece, built, 0);
    }
    publish_time(&ui, &timepiece.borrow(), built);

    // --- software update ------------------------------------------------------
    //
    // The state file is read BEFORE the first frame, because crond runs a
    // check whether or not the launcher is up and a device switched on after
    // an overnight check should already show the dot (docs/apps.md section
    // 13). It is a file on the card, so this is one read and no child at all;
    // the helper is asked for a status only when the reader opens the page.
    let updater = Rc::new(RefCell::new(Updater::new()));
    // AND WHETHER THE LAST THING THAT HAPPENED TO THIS DEVICE WAS AN INSTALL
    // (round 9c-5 item 4). The record is the only thing that knows: an install
    // that works stops the launcher and reboots, so the process that reads
    // this is never the process that ran it. p1 is written whole and every
    // plate Home draws lives on p1, so a start after an install is a start
    // where the covers have to be made again.
    let mut after_install = false;
    {
        let mut u = updater.borrow_mut();
        match update::read_state(&update::state_path()) {
            Some(state) => {
                say!(
                    "libra2-launcher2: update: the card says phase {:?}, available {}",
                    state.phase, state.available
                );
                after_install = state.phase == update::Phase::Installed;
                u.page.adopt(state);
            }
            None => say!(
                "libra2-launcher2: update: no state on the card, so nothing has been \
                 checked for on this device yet"
            ),
        }
    }
    if after_install {
        say!(
            "libra2-launcher2: home: this device has just been updated, and an update writes \
             p1 whole, so the covers on Home are made again from the records on the card"
        );
        thumbs.borrow_mut().restart();
    }
    publish_update(&ui, &updater.borrow(), &timepiece.borrow(), built);

    // --- add apps --------------------------------------------------------------
    //
    // Nothing is read and no child is started here. There is no state file for
    // this and there should not be: what a release offers is in the manifest on
    // the card and what this device has of it is the card itself, and both are
    // questions the helper answers in a millisecond when a reader asks. What is
    // published now is the empty state, so the Software update page's own row
    // has a word on it from the first frame.
    let adder = Rc::new(RefCell::new(AddApps::new()));
    publish_addapps(&ui, &adder.borrow());

    // --- going back to Kobo ----------------------------------------------------
    //
    // Nothing is read and no child is started here. The page has no state to
    // restore: opening it is what asks the helper to explain itself, and that
    // is also where a device with no helper on it finds that out.
    let returner = Rc::new(RefCell::new(Returner::new()));
    kobo::publish(&ui, &returner.borrow().page);

    let sharer = Rc::new(RefCell::new(Sharer::new()));
    usb::publish(&ui, &sharer.borrow().page);

    // --- connect over wi-fi ----------------------------------------------------
    //
    // Nothing is read and no child is started here either, and for a stronger
    // reason than the page above's: there is no state file for this at all.
    // Off is a device with no server running, which is how every device boots,
    // and the first thing that asks the helper anything is a reader opening
    // the page (docs/wifi-share.md).
    let cloud = Rc::new(RefCell::new(cloud::Cloud::new()));
    cloud.borrow().publish(&ui);
    let wifi_sharer = Rc::new(RefCell::new(WifiSharer::new()));
    // AND THE PAGE'S OTHER TWO (round 30). The calibre link is off for the
    // share's own reason and in the same way - there is no state file, off is
    // a device with no daemon running, and nothing asks the helper anything
    // until a reader opens the page. The sync account IS a file on the card,
    // because it is an account rather than a door: a reader who logged in
    // wants to be logged in tomorrow.
    let calibre_link = Rc::new(RefCell::new(CalibreLink::new()));
    let syncer = Rc::new(RefCell::new(Syncer::new()));
    publish_share_page(&ui, &wifi_sharer.borrow().page, &calibre_link.borrow().page, &syncer.borrow());
    publish_sync(&ui, &syncer.borrow());

    // --- the two idle timers --------------------------------------------------
    //
    // Read here as well as on every page open, because the rows are what the
    // device will do and the log should say so once at startup rather than
    // only when somebody walks to the page.
    let timers = Rc::new(RefCell::new(IdleTimers::new(
        Path::new(sysfs::BOOKS_MOUNT),
        Path::new(prefs::MOUNTS),
    )));
    {
        let t = timers.borrow();
        say!(
            "libra2-launcher2: power: sleep after {}, power off after {}",
            t.page.sleep.conf_value(),
            t.page.power_off.conf_value()
        );
        power::publish_timers(&ui, &t.page);
    }

    // --- search ---------------------------------------------------------------
    //
    // Empty until the magnifier is tapped: the index is the card walked, and
    // walking it at startup would be work done for a page nobody has asked
    // for. What is published now is the empty state, so the page is drawable
    // the moment it is raised.
    let finder = Rc::new(RefCell::new(search::Page::new()));
    search::publish(&ui, &finder.borrow());

    let wx = Rc::new(RefCell::new(Weather::new()));
    publish_weather(&ui, &wx.borrow(), &home.borrow(), built, &stats_now.borrow());

    // ONE FETCH AT STARTUP, and only when there is a place and the reading on
    // disk is not fresh.
    //
    // The crontab runs every half hour, which means a device switched on with
    // a two-day-old forecast in it would show that forecast, with its age, for
    // up to thirty minutes before anything asked. Half an hour of a reader
    // looking at a stale number on a device that is plainly on a network is
    // not something a schedule should be allowed to cause.
    //
    // It is guarded rather than unconditional for the panel's sake: a fetch
    // that comes back with something new is a whole-frame repaint, and doing
    // that on every boot when the cached reading is minutes old would be a
    // flash for nothing. The fetcher itself is the second guard - with no
    // default route it asks nothing at all.
    {
        let mut w = wx.borrow_mut();
        let prefs = home.borrow();
        if prefs.place.is_some() {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let fresh = w.store.read(now).is_some_and(|(_, age)| weather::is_fresh(age));
            if !fresh {
                w.fetch = w.spawn(&["fetch"]);
            }
        }
    }

    // A launch request from a tap; the loop below performs it, because running
    // a child from inside a callback would block the renderer mid-frame.
    //
    // THREE THINGS AND NOT TWO since round 21: the app, the file it is being
    // asked to open, and WHERE IN IT to land. The third is the contract's own
    // `open-to` (docs/apps.md section 4), empty for every launch that is not a
    // row of Home's menu, which is every launch there has ever been.
    let pending: Pending = Rc::new(RefCell::new(None));
    let annotation_export = Rc::new(RefCell::new(None::<annotation_export::Job>));
    {
        let job = annotation_export.clone(); let weak = ui.as_weak();
        ui.on_library_export_dismissed(move || {
            job.borrow_mut().take();
            if let Some(ui) = weak.upgrade() {
                ui.set_library_export_open(false); ui.set_library_export_busy(false);
            }
        });
    }

    // --- MY APPS, IN MY LIBRARY'S REGISTER (round 40d) ----------------------
    //
    // Seven callbacks where round 40 had three, and they are My Library's
    // seven said about apps: a tab, a row, a row's ellipsis, the Sort chip,
    // the overflow, the bar and a row of whichever menu is open. EVERY INDEX
    // OFF THE SCREEN IS A ROW OF THE PAGE SHOWN, exactly as My Library's are,
    // and `page_rows` is what turns one back into an app: the screen knows one
    // page, this knows the whole list, and neither has to know the other's.

    // Which app a row of the page shown is, as an index into `apps`, with what
    // a Remove would take off the card.
    //
    // TWO HOPS AND BOTH ARE REAL. A row is an index into the rows on the glass,
    // which is an index into `listings`, which is `grid`'s index into the whole
    // app list - because a system app is registered and is not drawn (round
    // 21). A shortcut through any of the three would be the row a finger landed
    // on drifting off the app the loop starts.
    let app_of_row: Rc<dyn Fn(i32) -> Option<(usize, InstalledApp, Option<String>)>> = {
        let page_rows = page_rows.clone();
        let grid = grid.clone();
        let apps = apps.clone();
        Rc::new(move |row: i32| {
            let model = page_rows.borrow().get(row.max(0) as usize).copied()?;
            let at = grid.borrow().get(model).copied()?;
            let app = apps.borrow().get(at).cloned()?;
            let stem = apps::removable(&app, &apps::card_apps_dir());
            Some((at, app, stem))
        })
    };

    // The menu on one row, beside the ellipsis that opened it.
    //
    // `library::menu_at`'s own rule, which is stock's: to the RIGHT of the dots
    // with the notch on the box's left edge, and to the left with the notch
    // turned over when the box would not fit. One function, so the row menu a
    // long press opens and the one the ellipsis opens are one box.
    let open_row_menu: Rc<dyn Fn(&MainWindow, i32)> = {
        let app_of_row = app_of_row.clone();
        Rc::new(move |ui: &MainWindow, row: i32| {
            let Some((_, app, stem)) = app_of_row(row) else {
                say!("libra2-launcher2: apps: there is no row {row} on this page");
                return;
            };
            let words = apps::row_menu(stem.is_some());
            let rows: Vec<MenuRow> =
                words.iter().map(|w| library::menu_row(w, "", false)).collect();
            let (ax, ay) = library::list_row_dots(row.max(0) as usize);
            let at = library::menu_at(ax, ay, words.len(), library::MENU_W);
            show_apps_menu(ui, "row", rows, false, at);
            say!(
                "libra2-launcher2: apps: the menu is up on {:?}, at {},{} ({} rows)",
                app.name,
                at.x,
                at.y,
                words.len()
            );
        })
    };

    // The Tile style chooser (round 35), which hangs off the same ellipsis the
    // overflow does: it was chosen FROM that menu, so it comes back to the
    // control that opened it rather than appearing somewhere new.
    let open_style_menu: Rc<dyn Fn(&MainWindow, prefs::TileStyle)> = Rc::new(
        move |ui: &MainWindow, current: prefs::TileStyle| {
            let rows: Vec<MenuRow> = prefs::TileStyle::titles()
                .iter()
                .enumerate()
                .map(|(i, t)| library::menu_row(t, "", i as i32 == current.index()))
                .collect();
            let at = library::drop_at(
                library::EDGE_RIGHT - library::MENU_W_COUNT,
                library::OVER_X + library::DOTS_HALF,
                library::MENU_W_COUNT,
                true,
            );
            show_apps_menu(ui, "style", rows, true, at);
        },
    );

    // Which row of the page the open menu is about, or none. It is here and not
    // in the .slint because the .slint neither knows which apps there are nor
    // how long a finger was down.
    let apps_menu_row: Rc<Cell<Option<i32>>> = Rc::new(Cell::new(None));
    // And which app the details sheet is about, by index into `apps`.
    let apps_details_on: Rc<Cell<Option<usize>>> = Rc::new(Cell::new(None));

    // A ROW, TAPPED OR HELD. ONE CALLBACK for both, which is Home's own rule
    // and for Home's own reason: the touch node is read by the loop below,
    // which stamps `held` before it dispatches the release, and a .slint that
    // timed the press would be a second opinion about what a long press is.
    {
        let pending = pending.clone();
        let app_of_row = app_of_row.clone();
        let open_row_menu = open_row_menu.clone();
        let apps_menu_row = apps_menu_row.clone();
        let held = held.clone();
        let weak = ui.as_weak();
        ui.on_apps_row_opened(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            if held.get() {
                apps_menu_row.set(Some(i));
                open_row_menu(&ui, i);
                return;
            }
            match app_of_row(i) {
                // The screen is read HERE, in the callback the finger fired,
                // and not at the hand-over a pass later. See `Launch`.
                Some((app, _, _)) => {
                    // THE PRESS, ACKNOWLEDGED IN THE FRAME THIS PASS RENDERS
                    // (round 24). The plate inverts, whole, which is how stock
                    // says a tile has been tapped; the render at the foot of
                    // this pass puts it on the glass and the hand-over card
                    // replaces it a moment later.
                    ui.set_apps_pressed_row(i);
                    *pending.borrow_mut() = Some(Launch {
                        app,
                        file: None,
                        to: String::new(),
                        from: ui.get_screen().to_string(),
                        // Nothing is being opened, so there is no kind to send.
                        kind: None,
                        wake: false,
                    })
                }
                None => say!("libra2-launcher2: apps: row {i} is not an app this launcher offers"),
            }
        });
    }

    // The ellipsis at the end of a row, which opens the same box the hold does.
    {
        let open_row_menu = open_row_menu.clone();
        let apps_menu_row = apps_menu_row.clone();
        let weak = ui.as_weak();
        ui.on_apps_row_menu(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            apps_menu_row.set(Some(i));
            open_row_menu(&ui, i);
        });
    }

    // A TAB. The page goes back to the first one and the ring goes with it: a
    // page number from one tab means nothing on another, and a ring left where
    // it was would be on an app the reader has just navigated away from.
    {
        let apps_tab = apps_tab.clone();
        let apps_page = apps_page.clone();
        let focus = focus.clone();
        let publish = publish.clone();
        let weak = ui.as_weak();
        ui.on_apps_tab_picked(move |slot| {
            let Some(ui) = weak.upgrade() else { return };
            let Some(tab) = apps::Tab::of_slot(slot.max(0) as usize) else {
                say!("libra2-launcher2: apps: there is no tab {slot}");
                return;
            };
            apps_tab.set(tab);
            apps_page.set(0);
            *focus.borrow_mut() = 0;
            close_apps_menu(&ui);
            publish();
        });
    }

    // The Sort chip, which opens a chooser with one row in it and the tick on
    // that row. ONE SORT IS STILL A SORT: the words are `apps::SORT`, the list
    // is sorted by them, and a chip that could not be pressed would be the one
    // dead control on the screen.
    {
        let weak = ui.as_weak();
        ui.on_apps_chip(move || {
            let Some(ui) = weak.upgrade() else { return };
            let rows = vec![library::menu_row(apps::SORT, "", true)];
            let at = library::drop_at(
                library::EDGE,
                library::EDGE + ui.get_apps_chip_w() / 2.0,
                library::MENU_W,
                false,
            );
            show_apps_menu(&ui, "sort", rows, true, at);
        });
    }

    // The overflow: Add apps, and the Tile style chooser.
    {
        let weak = ui.as_weak();
        ui.on_apps_overflow(move || {
            let Some(ui) = weak.upgrade() else { return };
            let rows: Vec<MenuRow> =
                apps::overflow().iter().map(|l| library::menu_row(l, "", false)).collect();
            let at = library::drop_at(
                library::EDGE_RIGHT - library::MENU_W_WIDE,
                library::OVER_X + library::DOTS_HALF,
                library::MENU_W_WIDE,
                true,
            );
            show_apps_menu(&ui, "over", rows, false, at);
        });
    }

    // The bar, and the swipe that goes through it (round 36).
    {
        let apps_page = apps_page.clone();
        let publish = publish.clone();
        ui.on_apps_paged(move |p| {
            apps_page.set(p.max(0) as usize);
            publish();
        });
    }

    // A press anywhere else puts the menu away. There is no escape key on this
    // device and no second finger, so the paper around it is the way out.
    {
        let apps_menu_row = apps_menu_row.clone();
        let weak = ui.as_weak();
        ui.on_apps_menu_dismissed(move || {
            let Some(ui) = weak.upgrade() else { return };
            close_apps_menu(&ui);
            apps_menu_row.set(None);
        });
    }

    // A ROW OF WHICHEVER MENU IS OPEN. The words drawn and the acts performed
    // are one list in every case: `apps::row_menu` with `RowAction`,
    // `apps::overflow` with `OverflowAction`, and round 35's own four titles.
    {
        let adder = adder.clone();
        let app_of_row = app_of_row.clone();
        let apps_menu_row = apps_menu_row.clone();
        let apps_details_on = apps_details_on.clone();
        let open_style_menu = open_style_menu.clone();
        let pending = pending.clone();
        let home = home.clone();
        let store = store.clone();
        let publish = publish.clone();
        let weak = ui.as_weak();
        ui.on_apps_menu_chosen(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let which = ui.get_apps_menu().to_string();
            let row = i.max(0) as usize;
            match which.as_str() {
                // One row, and it is the sort the list is already in. It still
                // acts: it puts the chooser away, which is what choosing the
                // thing you already have does everywhere else in this UI.
                "sort" => close_apps_menu(&ui),
                "over" => {
                    close_apps_menu(&ui);
                    match apps::OverflowAction::of_row(row) {
                        Some(apps::OverflowAction::AddApps) => {
                            let mut a = adder.borrow_mut();
                            a.ask(addapps::Job::List);
                            ui.set_screen("addapps".into());
                            publish_addapps(&ui, &a);
                        }
                        Some(apps::OverflowAction::TileStyle) => {
                            open_style_menu(&ui, home.borrow().app_tiles);
                        }
                        None => say!("libra2-launcher2: apps: the overflow has no row {i}"),
                    }
                }
                "style" => {
                    close_apps_menu(&ui);
                    match prefs::TileStyle::ALL.get(row).copied() {
                        Some(style) => {
                            home.borrow_mut().app_tiles = style;
                            store.save(&home.borrow());
                            publish_app_tiles(&ui, style);
                            say!("libra2-launcher2: apps: the tiles are {}", style.as_str());
                        }
                        None => say!("libra2-launcher2: apps: there is no tile style {i}"),
                    }
                }
                "row" => {
                    let Some(on) = apps_menu_row.get() else { return };
                    let found = app_of_row(on);
                    close_apps_menu(&ui);
                    apps_menu_row.set(None);
                    let Some((at, app, stem)) = found else {
                        say!("libra2-launcher2: apps: the row this menu was about has gone");
                        return;
                    };
                    match apps::RowAction::of_row(row, stem.is_some()) {
                        Some(apps::RowAction::Open) => {
                            ui.set_apps_pressed_row(on);
                            *pending.borrow_mut() = Some(Launch {
                                app: at,
                                file: None,
                                to: String::new(),
                                from: ui.get_screen().to_string(),
                                kind: None,
                                wake: false,
                            });
                        }
                        Some(apps::RowAction::Details) => {
                            apps_details_on.set(Some(at));
                            publish_app_details(&ui, &app, "synopsis");
                        }
                        Some(apps::RowAction::Remove) => match stem {
                            Some(stem) => {
                                // The page is raised BEFORE the helper is
                                // asked, so what it says while it works is
                                // somewhere a reader can read it: the row that
                                // was long-pressed is about to stop existing,
                                // and a refusal drawn on a list that no longer
                                // has the row on it would have nowhere to go.
                                ui.set_screen("addapps".into());
                                let mut a = adder.borrow_mut();
                                a.ask(addapps::Job::Remove(stem));
                                publish_addapps(&ui, &a);
                            }
                            None => say!(
                                "libra2-launcher2: apps: Remove was chosen on a row with \
                                 nothing to remove"
                            ),
                        },
                        None => say!("libra2-launcher2: apps: the row menu has no row {i}"),
                    }
                }
                other => say!("libra2-launcher2: apps: a row was chosen with {other:?} open"),
            }
            publish();
        });
    }

    // The details sheet, which is My Library's own box about an app.
    {
        let apps_details_on = apps_details_on.clone();
        let apps = apps.clone();
        let weak = ui.as_weak();
        ui.on_apps_details_pane_picked(move |pane| {
            let Some(ui) = weak.upgrade() else { return };
            let Some(at) = apps_details_on.get() else { return };
            let Some(app) = apps.borrow().get(at).cloned() else { return };
            publish_app_details(&ui, &app, &pane);
        });
    }
    {
        let apps_details_on = apps_details_on.clone();
        let weak = ui.as_weak();
        ui.on_apps_details_closed(move || {
            let Some(ui) = weak.upgrade() else { return };
            apps_details_on.set(None);
            ui.set_apps_details("".into());
        });
    }
    {
        let apps_details_on = apps_details_on.clone();
        let pending = pending.clone();
        let weak = ui.as_weak();
        ui.on_apps_details_open(move || {
            let Some(ui) = weak.upgrade() else { return };
            let at = apps_details_on.take();
            ui.set_apps_details("".into());
            let Some(at) = at else { return };
            *pending.borrow_mut() = Some(Launch {
                app: at,
                file: None,
                to: String::new(),
                from: ui.get_screen().to_string(),
                kind: None,
                wake: false,
            });
        });
    }

    // --- Home's row, its stack, its two cards and its menu ------------------
    //
    // Which book the long-press menu is open on, by index into `books`, or
    // none. It is here rather than in the .slint because the .slint neither
    // knows which books there are nor how long a finger was down.
    let menu_on: Rc<Cell<Option<usize>>> = Rc::new(Cell::new(None));

    // A press on one of the books in the row. ONE CALLBACK for a tap and a
    // hold, because only this program can tell them apart: the touch node is
    // read by the loop below, which stamps `held` before it dispatches the
    // release. A .slint that timed the press would be a second opinion about
    // what a long press is.
    {
        let books = books.clone();
        let apps = apps.clone();
        let pending = pending.clone();
        let held = held.clone();
        let menu_on = menu_on.clone();
        let weak = ui.as_weak();
        ui.on_recent_pressed(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let i = i.max(0) as usize;
            let books = books.borrow();
            let Some(book) = books.get(i) else {
                say!("libra2-launcher2: home: there is no book {i} on the row");
                return;
            };
            if held.get() {
                // Stock's own menu, at stock's own place beside the book - and
                // on either carousel, centred on the hero instead, because a
                // 514 px plate on a 1264 px page leaves neither side room for
                // the box, and because the paper beside the wide carousel's
                // hero is not paper but its four neighbours. libra2-launcher/src/home.rs has
                // the whole of that argument.
                let rows: Vec<slint::SharedString> =
                    home::MENU.iter().map(|w| (*w).into()).collect();
                let (x, y) = if ui.get_home_carousel() {
                    let at = if ui.get_home_carousel_wide() {
                        home::wide_menu_at(home::MENU.len())
                    } else {
                        home::carousel_menu_at(home::MENU.len())
                    };
                    ui.set_menu_notch(false);
                    ui.set_menu_notch_left(true);
                    at
                } else {
                    let (x, y, notch_left) = home::menu_at(i, home::MENU.len());
                    ui.set_menu_notch(true);
                    ui.set_menu_notch_left(notch_left);
                    (x, y)
                };
                ui.set_menu_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
                ui.set_menu_x(x);
                ui.set_menu_y(y);
                ui.set_menu_open(true);
                menu_on.set(Some(i));
                say!(
                    "libra2-launcher2: home: the menu is up on {:?}, at {x},{y}",
                    book.title
                );
                return;
            }
            open_recent(&apps.borrow(), book, "", &ui.get_screen(), &pending);
        });
    }

    // THE CAROUSEL MOVES BY ONE BOOK (round 39), OR BY TWO (round 39d).
    //
    // One callback for all three ways of asking - a tap on a visible
    // neighbour, a horizontal swipe, and the page keys - because they are one
    // act and the answer must not differ between them. A tap on one of the
    // wide carousel's outer plates is the same callback with a 2 in it, which
    // is the book that was under the finger. `recents::step` holds the index
    // inside the row and, from three books up, carries it round the ring
    // rather than stopping at an end (round 39c); `publish_carousel` composes
    // the plates again out of the pictures the cache already holds, so the
    // frame after a swipe is one partial update over the plates that changed.
    //
    // AND THE READING STATS CARD MOVES WITH IT (round 62), ruled on 7
    // September 2026: "when user flips through the Read Books on Home, the
    // widget shows the stats for the focused book". It is composed and
    // published INSIDE this callback, before the loop's next pass paints, so
    // the plates that changed and the card that changed with them are ONE
    // update rather than two: a second publish on a later pass would be a
    // second region handed to the driver for one finger. Only the book form
    // moves - the week and the year are the device's figures across every
    // book, which is the reconciliation of the same day - and
    // `stats::Facts::focus_on` re-reads exactly one `<sha>.read` to do it.
    {
        let weak = ui.as_weak();
        let books = books.clone();
        let carousel = carousel.clone();
        let menu_on = menu_on.clone();
        let plates = plates.clone();
        let home = home.clone();
        let stats_now = stats_now.clone();
        ui.on_carousel_stepped(move |by| {
            let Some(ui) = weak.upgrade() else { return };
            close_menu(&ui, &menu_on);
            let books = books.borrow();
            let want = recents::step(books.len(), carousel.get(), by);
            if want == carousel.get() {
                say!("libra2-launcher2: home: the carousel is already at book {want}");
                return;
            }
            carousel.set(want);
            let store = recents::Plates::in_dir(cache_dir(), plates.clone()).with_artwork(cache_dir().join("home-art")).with_cover_dither();
            recents::publish_carousel(&ui, &books, want, &store);
            {
                let at = now_seconds();
                let offset = zone_offset(&home.borrow(), at);
                let mut now = stats_now.borrow_mut();
                now.facts.focus_on(&face::dir(card_is_mounted()), want);
                now.card = stats::card(home.borrow().stats_card, &now.facts, at, offset);
                now.plate = if now.card.glyph == stats::GLYPH_BOOK {
                    books.get(want).and_then(|b| store.stats_image(b))
                } else {
                    None
                };
                recents::publish_stats_card(&ui, home.borrow().cards, &now.card, now.plate.clone());
            }
        });
    }

    // The My Books stack, which is My Library under another name.
    {
        let weak = ui.as_weak();
        let menu_on = menu_on.clone();
        ui.on_open_books(move || {
            let Some(ui) = weak.upgrade() else { return };
            close_menu(&ui, &menu_on);
            ui.set_open_card("".into());
            ui.set_screen("library".into());
        });
    }

    // The two cards under the hairline, by name. Rust turns a name into a
    // destination because only Rust knows what is behind either of them: the
    // weather has a place or it has not, and the Reading stats card opens the
    // app of the same name (round 63).
    {
        let weak = ui.as_weak();
        let apps = apps.clone();
        let pending = pending.clone();
        let menu_on = menu_on.clone();
        ui.on_card_pressed(move |which| {
            let Some(ui) = weak.upgrade() else { return };
            close_menu(&ui, &menu_on);
            match which.as_str() {
                // With no place chosen there is no forecast to open, so the
                // tap goes where a place is chosen. That is the rule the four
                // cells followed before this screen was stock's: a card with
                // nothing behind it walks to the page that puts something
                // behind it, rather than opening an empty one.
                "weather" => {
                    ui.set_open_card("".into());
                    ui.set_screen(
                        if ui.get_weather_located() { "weather" } else { "weather-setup" }
                            .into(),
                    );
                }
                // THE READING STATS ARE AN APP OF THEIR OWN (round 63), ruled
                // on 7 September 2026: "we need a separate stats app feeding
                // the widget, not each book's individual reading stats page."
                // So this card opens `libra2-stats` the way a My Apps row
                // opens anything - the same `Launch`, the same hand-over card
                // - instead of signalling the reader into a book's own sheet.
                // The reader's in-book sheet is untouched and keeps its route
                // from inside a book.
                //
                // THE DESTINATION IS THE SAME WHICHEVER FORM THE CARD IS IN,
                // which is the reconciliation of the same day: the chooser
                // picks what the card is ABOUT and never where it goes.
                //
                // With the app not installed the card still draws - it is the
                // launcher's own, out of the same records - so what is missing
                // is the pages, and the band says so rather than the tap doing
                // nothing.
                "stats" => match stats_app(&apps.borrow()) {
                    Some(at) => {
                        *pending.borrow_mut() = Some(Launch {
                            app: at,
                            file: None,
                            to: String::new(),
                            from: ui.get_screen().to_string(),
                            kind: None,
                            wake: false,
                        });
                    }
                    None => {
                        say!(
                            "libra2-launcher2: home: the Reading stats card was tapped and \
                             /apps-user/{} is not installed",
                            apps::STATS_DIR
                        );
                        ui.set_launch_notice(apps::NO_STATS_APP_NOTICE.into());
                    }
                },
                other => say!("libra2-launcher2: home: unknown card {other:?}"),
            }
        });
    }

    // A row of the menu. The words are `home::MENU` and what each one does
    // is `recents::row`, so the list drawn and the list acted on are one list.
    {
        let weak = ui.as_weak();
        let books = books.clone();
        let apps = apps.clone();
        let pending = pending.clone();
        let menu_on = menu_on.clone();
        let refresh_books = refresh_books.clone();
        // ROUND 38 ITEM 4: two of the five rows write a reading record, and My
        // Library draws what those records say, so it is told that they have
        // moved and reads them again the next time it is opened.
        let records = records.clone();
        ui.on_menu_chosen(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let Some(on) = menu_on.get() else { return };
            let Some(row) = home::row(i.max(0) as usize) else {
                say!("libra2-launcher2: home: the menu has no row {i}");
                return;
            };
            let book = books.borrow().get(on).cloned();
            let Some(book) = book else {
                close_menu(&ui, &menu_on);
                return;
            };
            close_menu(&ui, &menu_on);
            let dir = face::dir(card_is_mounted());
            match row {
                home::Row::Open(to) => {
                    open_recent(&apps.borrow(), &book, to, &ui.get_screen(), &pending);
                }
                home::Row::MarkFinished => {
                    match recents::mark_finished(&dir, &book.stem) {
                        Ok(()) => say!(
                            "libra2-launcher2: home: {:?} is marked finished",
                            book.title
                        ),
                        Err(e) => say!("libra2-launcher2: home: {e}"),
                    }
                    records.set(true);
                    refresh_books();
                }
                home::Row::Remove => {
                    match recents::forget(&dir, cache_dir(), &book.stem) {
                        Ok(()) => say!(
                            "libra2-launcher2: home: {:?} is off the row; the book itself \
                             is untouched",
                            book.title
                        ),
                        Err(e) => say!("libra2-launcher2: home: {e}"),
                    }
                    records.set(true);
                    refresh_books();
                }
            }
        });
    }

    // A press anywhere else puts Home's menu away. There is no escape key on
    // this device and no second finger, so the paper around it is the way out.
    //
    // HOME'S ALONE SINCE ROUND 40d. My Apps used to borrow this box, because
    // My Apps had tiles and a tile's menu is a book's menu said again; it is a
    // list now and its four menus are My Library's, with their own placement
    // and their own dismiss.
    {
        let weak = ui.as_weak();
        let menu_on = menu_on.clone();
        ui.on_menu_dismissed(move || {
            let Some(ui) = weak.upgrade() else { return };
            close_menu(&ui, &menu_on);
        });
    }

    // --- My Library ---------------------------------------------------------
    //
    // The card, as a place the reader can work in. Browse, open, delete AND
    // RENAME are wired now.
    //
    // Rename was deferred for exactly one reason, and it was not a reason
    // about files: nothing in this launcher could take text. It is wired this
    // round because libra2-ui/src/keyboard.rs exists, and it is wired in the same round
    // deliberately - a keyboard with nothing behind it proves nothing, and the
    // one thing that was already designed and blocked on it is this.
    //
    // Move and copy are still not here, and their reason is unchanged: each
    // needs either a destination picker or a clipboard, which is a second
    // interaction grammar rather than a second input surface. The keyboard
    // does not unblock them.
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    let card_mounted = sysfs::is_mounted(&mounts, sysfs::BOOKS_MOUNT);
    if !card_mounted {
        say!(
            "libra2-launcher2: library: {} is not mounted, so there is nothing to \
             browse. My Library says so on the page rather than showing an empty \
             folder that looks like a card with nothing on it.",
            sysfs::BOOKS_MOUNT
        );
    }
    let manage = Rc::new(RefCell::new(Manage::new(card_mounted)));

    // Touch is refused for 800 ms after a destructive dialog appears, and the
    // gate lives out here because the loop is the only place that can enforce
    // it: a TouchArea has no idea how old the frame under the finger is. See
    // input::Inhibit for the fault it exists for.
    let inhibit = Rc::new(RefCell::new(input::Inhibit::new()));

    // --- MY LIBRARY, AT PARITY WITH STOCK'S MY BOOKS (round 23) -------------
    //
    // The screen the navigation bar's second item lands on. Its state is
    // `Shelf` above; everything a finger can do to it is below, and every one
    // of those callbacks ends in `publish` so the glass and the state cannot
    // disagree.
    let shelf = {
        let card = card_is_mounted();
        let dir = if card { Some(index::dir(Path::new(sysfs::BOOKS_MOUNT))) } else { None };
        let data = face::dir(card);
        // The reader binary out of the installed app's own directory, which is
        // where its wrapper looks for it, rather than a path written down here.
        // With no reader installed the books simply have no covers and
        // everything else in the library is unaffected.
        let reader = reader_app(&apps.borrow())
            .map(|i| apps.borrow()[i].dir.join("libra2-reader"))
            .filter(|p| p.is_file());
        if reader.is_none() {
            say!(
                "libra2-launcher2: library: no reader binary is installed, so the books \
                 will have no covers. Titles, authors and series are unaffected."
            );
        }
        // ROUND 55: and where the books' own words go, which is a SIBLING of
        // the launcher's directory rather than a child of it, because the
        // launcher writes none of those files: the reader does.
        let words_dir =
            if card { Some(words::dir(Path::new(sysfs::BOOKS_MOUNT))) } else { None };
        let scanner = match dir.clone() {
            Some(d) => {
                scan::Scanner::new(d, Some(data), cache_dir().to_path_buf(), reader, words_dir)
            }
            None => scan::Scanner::idle(),
        };
        let view = library::View::parse(&home.borrow().library_view);
        // THE SAME DECODED-IMAGE CACHE HOME'S ROW USES (round 38). One bound
        // over every picture the launcher is holding.
        Rc::new(RefCell::new(Shelf::new(
            dir,
            scanner,
            view,
            plates.clone(),
            records.clone(),
            boot_pending.clone(),
        )))
    };
    {
        let card = card_is_mounted();
        let data = face::dir(card);
        shelf.borrow_mut().mounted = card;
        shelf.borrow_mut().rebuild(Some(&data));
        publish_shelf(&ui, &mut shelf.borrow_mut());
    }

    // One closure, used by every callback below, so there is exactly one route
    // from "something changed" to "the glass says so".
    let publish = {
        let ui = ui.as_weak();
        let shelf = shelf.clone();
        move || {
            let Some(ui) = ui.upgrade() else { return };
            publish_shelf(&ui, &mut shelf.borrow_mut());
        }
    };

    {
        let home = home.clone();
        let store = store.clone();
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_view_picked(move |choice| {
            let view = match choice {
                0 => library::View::List,
                1 => library::View::Cover,
                _ => return,
            };
            {
                let mut shelf = shelf.borrow_mut();
                shelf.view = view;
                shelf.page = 0;
                shelf.menu = Menu::None;
            }
            home.borrow_mut().library_view = view.as_str().to_string();
            store.save(&home.borrow());
            publish();
        });
    }

    // --- GET BOOKS: CATALOGUES OVER OPDS (round 29) -------------------------
    //
    // My Library's overflow gains a third row, and this is what is behind it: a
    // page of saved catalogues, one catalogue's feed with paging and a search,
    // and a download into the books directory. libra2-launcher/src/opds.rs is the parser, the
    // state and the drawing; docs/opds.md is the round.
    let books = {
        let card = card_is_mounted();
        let dir = if card { Some(index::dir(Path::new(sysfs::BOOKS_MOUNT))) } else { None };
        Rc::new(RefCell::new(Catalogues::new(
            dir,
            opds::books_dir(Path::new(sysfs::BOOKS_MOUNT)),
        )))
    };
    // Get books' format setting, out of home.conf (7 September 2026).
    books.borrow_mut().page.epub3_only = home.borrow().epub3_only;

    // One route from "something changed" to "the glass says so", exactly as My
    // Library has one.
    let publish_books = {
        let ui = ui.as_weak();
        let books = books.clone();
        move || {
            let Some(ui) = ui.upgrade() else { return };
            opds::publish(&ui, &books.borrow().page);
        }
    };

    // Both catalogue doors reload the saved shelf while preserving downloads.
    let open_catalogues = {
        let weak = ui.as_weak();
        let books = books.clone();
        let publish_books = publish_books.clone();
        move || {
            let Some(ui) = weak.upgrade() else { return };
            ui.set_opds_from(if ui.get_screen() == "transfer" { "transfer" } else { "library" }.into());
            let mut b = books.borrow_mut();
            b.remount(card_is_mounted().then(|| index::dir(Path::new(sysfs::BOOKS_MOUNT))));
            b.page.opened();
            drop(b);
            ui.set_screen("get-books".into());
            publish_books();
        }
    };
    ui.on_opds_open(open_catalogues.clone());

    // The tab strip. A tab change closes whatever is open under the old tab
    // and goes back to page one, because a page number from a list of thirty
    // authors means nothing in a list of four collections.
    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_tab_picked(move |i| {
            let Some(tab) = library::Tab::ALL.get(i.max(0) as usize).copied() else {
                say!("libra2-launcher2: library: there is no tab {i}");
                return;
            };
            let mut s = shelf.borrow_mut();
            s.tab = tab;
            s.open = None;
            s.page = 0;
            s.menu = Menu::None;
            s.notice.clear();
            drop(s);
            publish();
        });
    }

    // The back chevron out of an author, a series or a collection.
    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_back(move || {
            let mut s = shelf.borrow_mut();
            s.open = None;
            s.page = 0;
            s.menu = Menu::None;
            drop(s);
            publish();
        });
    }

    // A row or a tile. A book opens in the system reader; a name opens the
    // books under it.
    {
        let shelf = shelf.clone();
        let apps = apps.clone();
        let pending = pending.clone();
        let publish = publish.clone();
        let weak = ui.as_weak();
        ui.on_library_row_opened(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut s = shelf.borrow_mut();
            s.notice.clear();
            let Some(row) = s.shown.get(i.max(0) as usize).cloned() else {
                say!("libra2-launcher2: library: there is no row {i} on the glass");
                return;
            };
            match row {
                Shown::Book(b) => {
                    let from = ui.get_screen().to_string();
                    drop(s);
                    open_book(&apps.borrow(), &b.path, "", &from, &pending);
                    return;
                }
                Shown::Name(name) => {
                    s.open = Some(match s.tab {
                        library::Tab::Authors => Open::Author(name),
                        library::Tab::Series => Open::Series(name),
                        _ => Open::Collection(name),
                    });
                    s.page = 0;
                }
            }
            drop(s);
            publish();
        });
    }

    // The ellipsis on a row or under a tile.
    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_row_menu(move |i| {
            let i = i.max(0) as usize;
            let mut s = shelf.borrow_mut();
            s.notice.clear();
            let Some(row) = s.shown.get(i).cloned() else { return };
            s.menu = match row {
                Shown::Book(_) => Menu::Book(i),
                // Only a collection has a menu of its own. An author and a
                // series are groupings and there is nothing to do to one.
                Shown::Name(_) if s.tab == library::Tab::Collections && s.open.is_none() => {
                    Menu::Collection(i)
                }
                Shown::Name(_) => Menu::None,
            };
            drop(s);
            publish();
        });
    }

    // The two chips, and the overflow.
    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_chip(move |which| {
            let mut s = shelf.borrow_mut();
            let want = if which == "filter" { Menu::Filter } else { Menu::Sort };
            s.menu = if s.menu == want { Menu::None } else { want };
            drop(s);
            publish();
        });
    }
    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_overflow(move || {
            let mut s = shelf.borrow_mut();
            s.menu = if s.menu == Menu::Overflow { Menu::None } else { Menu::Overflow };
            drop(s);
            publish();
        });
    }
    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_menu_dismissed(move || {
            shelf.borrow_mut().menu = Menu::None;
            publish();
        });
    }

    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_paged(move |p| {
            shelf.borrow_mut().page = p.max(0) as usize;
            publish();
        });
    }

    // Every row of every menu, in one place, because the answer depends on
    // which menu is open and that is one value.
    {
        let shelf = shelf.clone();
        let apps = apps.clone();
        let pending = pending.clone();
        let store = store.clone();
        let home = home.clone();
        let inhibit = inhibit.clone();
        let publish = publish.clone();
        // Get books is one row of this menu, so its state and its publisher
        // come in here with the rest.
        let open_catalogues = open_catalogues.clone();
        let weak = ui.as_weak();
        let annotation_export = annotation_export.clone();
        ui.on_library_menu_chosen(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let i = i.max(0) as usize;
            let mut s = shelf.borrow_mut();
            let menu = s.menu;
            s.menu = Menu::None;
            s.notice.clear();
            match menu {
                Menu::None => {}
                Menu::Filter => {
                    if let Some(f) = library::Filter::ALL.get(i).copied() {
                        s.filter = f;
                        s.page = 0;
                    }
                }
                Menu::Sort => {
                    match s.tab {
                        library::Tab::Books => {
                            if let Some(v) = library::Sort::ALL.get(i).copied() {
                                s.sort = v;
                            }
                        }
                        library::Tab::Authors => {
                            if let Some(v) = library::NameSort::ALL.get(i).copied() {
                                s.name_sort = v;
                            }
                        }
                        _ => {
                            if let Some(v) = collections::Sort::ALL.get(i).copied() {
                                s.coll_sort = v;
                            }
                        }
                    }
                    s.page = 0;
                }
                Menu::Overflow => match library::OverflowAction::of_row(i) {
                    Some(library::OverflowAction::SwitchView) => {
                        s.view = s.view.other();
                        s.page = 0;
                        // Remembered on the card, because a reader who prefers
                        // covers prefers them tomorrow as well.
                        home.borrow_mut().library_view = s.view.as_str().to_string();
                        store.save(&home.borrow());
                    }
                    Some(library::OverflowAction::ExportNotes) => {
                        ui.set_library_export_open(true);
                        if annotation_export.borrow().is_none() {
                            match if card_is_mounted() { annotation_export::Job::start(&face::dir(true), cache_dir()) }
                                else { Err(std::io::Error::other("Connect your storage card first.")) } {
                                Ok(job) => {
                                    *annotation_export.borrow_mut() = Some(job);
                                    ui.set_library_export_busy(true);
                                    ui.set_library_export_notice("Exporting highlights and notes…".into());
                                }
                                Err(e) => ui.set_library_export_notice(format!("Could not start export: {e}").into()),
                            }
                        }
                    }
                    Some(library::OverflowAction::ManageBooks) => {
                        ui.set_screen("manage".into());
                    }
                    Some(library::OverflowAction::GetBooks) => { open_catalogues(); }
                    None => {}
                },
                Menu::Book(row) => {
                    let Some(Shown::Book(b)) = s.shown.get(row).cloned() else { return };
                    match library::BookAction::of_row(i) {
                        Some(library::BookAction::Read) => {
                            let from = ui.get_screen().to_string();
                            drop(s);
                            open_book(&apps.borrow(), &b.path, "", &from, &pending);
                            publish();
                            return;
                        }
                        Some(library::BookAction::Details) => {
                            // The synopsis is read HERE, off the book, rather
                            // than kept in the index: see libra2-launcher/src/epub.rs.
                            let synopsis = library::synopsis(&b.path);
                            s.details = Some(Details {
                                book: b,
                                pane: "synopsis".to_string(),
                                synopsis,
                            });
                        }
                        Some(library::BookAction::AddToCollection) => {
                            // With no shelf to add to, the sheet would be a
                            // page with nothing on it, so the line says what
                            // to do instead.
                            if s.collections.is_empty() {
                                s.notice =
                                    "Make a collection first, on the Collections tab."
                                        .to_string();
                            } else {
                                let name = s.collections.all()[0].name.clone();
                                let want = s
                                    .collections
                                    .get(&name)
                                    .map(|c| c.books.clone())
                                    .unwrap_or_default();
                                s.adding = Some(Adding { collection: name, page: 0, want });
                                if let Some(a) = &mut s.adding {
                                    if !a.want.contains(&b.path) {
                                        a.want.push(b.path.clone());
                                    }
                                }
                            }
                        }
                        Some(library::BookAction::MarkUnread) => {
                            mark_read_state(&b.path, false, &mut s);
                        }
                        Some(library::BookAction::MarkFinished) => {
                            mark_read_state(&b.path, true, &mut s);
                        }
                        Some(library::BookAction::Remove) => {
                            // The one destructive row, and it goes through the
                            // same confirmation the file browser's bin does,
                            // with the same 800 ms of refused touch behind it:
                            // the panel takes a few hundred milliseconds to
                            // show the box, and a second tap aimed at the menu
                            // row that was under the finger must not land on a
                            // button that was not there when it started moving.
                            s.pending_remove = Some(b.path.clone());
                            let name = b
                                .path
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default();
                            ui.set_confirm_is_dir(false);
                            ui.set_confirm_name(name.into());
                            inhibit.borrow_mut().arm(Instant::now());
                        }
                        None => {}
                    }
                }
                Menu::Collection(row) => {
                    let Some(Shown::Name(name)) = s.shown.get(row).cloned() else { return };
                    match library::CollectionAction::of_row(i) {
                        Some(library::CollectionAction::AddBooks) => {
                            let want = s
                                .collections
                                .get(&name)
                                .map(|c| c.books.clone())
                                .unwrap_or_default();
                            s.adding = Some(Adding { collection: name, page: 0, want });
                        }
                        Some(library::CollectionAction::Rename) => {
                            s.notice = "Renaming a collection is on the Collections tab's \
                                        own sheet."
                                .to_string();
                        }
                        Some(library::CollectionAction::Remove) => {
                            s.collections.remove(&name);
                            s.save_collections();
                            s.page = 0;
                        }
                        None => {}
                    }
                }
            }
            drop(s);
            publish();
        });
    }

    // An empty collection's own button, which is the same sheet the menu's
    // Add books row opens.
    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_add_books(move || {
            let mut s = shelf.borrow_mut();
            if let Some(Open::Collection(name)) = s.open.clone() {
                let want =
                    s.collections.get(&name).map(|c| c.books.clone()).unwrap_or_default();
                s.adding = Some(Adding { collection: name, page: 0, want });
            }
            drop(s);
            publish();
        });
    }

    // The details sheet.
    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_pane_picked(move |p| {
            if let Some(d) = &mut shelf.borrow_mut().details {
                d.pane = p.to_string();
            }
            publish();
        });
    }
    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_details_closed(move || {
            shelf.borrow_mut().details = None;
            publish();
        });
    }
    {
        let shelf = shelf.clone();
        let apps = apps.clone();
        let pending = pending.clone();
        let publish = publish.clone();
        let weak = ui.as_weak();
        ui.on_library_details_read(move || {
            let Some(ui) = weak.upgrade() else { return };
            let path = shelf.borrow().details.as_ref().map(|d| d.book.path.clone());
            shelf.borrow_mut().details = None;
            if let Some(path) = path {
                open_book(&apps.borrow(), &path, "", &ui.get_screen(), &pending);
            }
            publish();
        });
    }

    // The Add books sheet. Nothing is written until Save: `want` is what the
    // shelf WOULD hold, which is what makes the two counts at its foot true.
    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_add_toggled(move |i| {
            let mut s = shelf.borrow_mut();
            let sort = s.sort;
            let all = library::arrange(&s.books, library::Filter::All, sort);
            let page = s.adding.as_ref().map(|a| a.page).unwrap_or(0);
            let cut = library::page_of(&all, page, library::ADD_ROWS).to_vec();
            let Some(book) = cut.get(i.max(0) as usize) else { return };
            if let Some(a) = &mut s.adding {
                match a.want.iter().position(|p| *p == book.path) {
                    Some(at) => {
                        a.want.remove(at);
                    }
                    None => a.want.push(book.path.clone()),
                }
            }
            drop(s);
            publish();
        });
    }
    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_add_paged(move |p| {
            if let Some(a) = &mut shelf.borrow_mut().adding {
                a.page = p.max(0) as usize;
            }
            publish();
        });
    }
    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_add_cancelled(move || {
            shelf.borrow_mut().adding = None;
            publish();
        });
    }
    {
        let shelf = shelf.clone();
        let publish = publish.clone();
        ui.on_library_add_saved(move || {
            let mut s = shelf.borrow_mut();
            if let Some(a) = s.adding.take() {
                let held =
                    s.collections.get(&a.collection).map(|c| c.books.clone()).unwrap_or_default();
                for p in &a.want {
                    if !held.contains(p) {
                        s.collections.set(&a.collection, p, true);
                    }
                }
                for p in &held {
                    if !a.want.contains(p) {
                        s.collections.set(&a.collection, p, false);
                    }
                }
                s.save_collections();
            }
            drop(s);
            publish();
        });
    }

    // --- the keyboard --------------------------------------------------------
    //
    // One board, owned by the launcher, with its geometry published from
    // libra2-ui/src/keyboard.rs so that the UI, the tests and the hit test all read the
    // same table. It is raised by a consumer; today the only consumer is the
    // rename sheet below.
    let kb = Rc::new(RefCell::new(keyboard::Keyboard::new(RENAME_COMMIT)));
    let renaming = Rc::new(RefCell::new(None::<Renaming>));
    // The board's rows, handed to the UI ONCE and updated in place from here
    // on. Handing it a fresh model per press is what used to dirty all forty
    // six keys and put a whole-band repaint behind every character; see
    // libra2-launcher/src/board.rs for the measurement.
    let board = board::Board::new();
    ui.set_keys(board.model());
    // Which quantiser the two-tone zones use. Read once: it is a field
    // override rather than a setting, and a value that changed under a
    // keystroke would put a differently dithered copy of the same unchanged
    // pixels on the panel.
    let dither = twotone::shipped();
    ui.set_commit_label(RENAME_COMMIT.into());
    publish_keyboard(&ui, &board, &kb.borrow());

    // --- GET BOOKS, THE HALF THAT NEEDS THE BOARD (round 29) ----------------
    //
    // The state and the publisher are up with My Library, because the overflow
    // row that opens this page is one of My Library's menu rows. Everything
    // that raises a keyboard surface has to come after the board exists, so it
    // is here.
    // Raising the sheet: the three things every keyboard surface in this tree
    // does, and for the same three reasons - a fresh board so a shift locked by
    // the last thing typed does not capitalise this one, the commit word this
    // surface wants, and touch shut off for 800 ms because the panel takes a
    // few hundred milliseconds to show the sheet and a reader's next tap is
    // aimed at what was on the glass when they started moving.
    let raise_ask = {
        let board = board.clone();
        let kb = kb.clone();
        let inhibit = inhibit.clone();
        let books = books.clone();
        let ui = ui.as_weak();
        move |asking: opds::Asking, seed: String| {
            let Some(ui) = ui.upgrade() else { return };
            books.borrow_mut().page.asking = Some(asking);
            let mut k = kb.borrow_mut();
            *k = keyboard::Keyboard::new(asking.commit());
            ui.set_commit_label(asking.commit().into());
            publish_keyboard(&ui, &board, &k);
            drop(k);
            ui.set_opds_ask_title(asking.title().into());
            ui.set_opds_ask_notice("".into());
            ui.set_opds_ask_text(seed.into());
            board.highlight(board::CLEAR);
            ui.set_opds_ask_open(true);
            inhibit.borrow_mut().arm(Instant::now());
        }
    };

    // Putting it away again, which is the same three things undone.
    let lower_ask = {
        let board = board.clone();
        let kb = kb.clone();
        let inhibit = inhibit.clone();
        let books = books.clone();
        let ui = ui.as_weak();
        move || {
            let Some(ui) = ui.upgrade() else { return };
            books.borrow_mut().page.asking = None;
            close_keyboard(&ui, &board);
            *kb.borrow_mut() = keyboard::Keyboard::new(RENAME_COMMIT);
            ui.set_commit_label(RENAME_COMMIT.into());
            publish_keyboard(&ui, &board, &kb.borrow());
            inhibit.borrow_mut().clear();
        }
    };

    // A row. On the shelf it is a catalogue to open or the row that adds one;
    // in a feed it is a way further in or a book to fetch.
    {
        let books = books.clone();
        let publish_books = publish_books.clone();
        let raise_ask = raise_ask.clone();
        let home = home.clone();
        let store = store.clone();
        ui.on_opds_row_opened(move |i| {
            let i = i.max(0) as usize;
            let mut b = books.borrow_mut();
            // A press anywhere closes an open menu first, which is what a menu
            // over a list means everywhere else in this UI.
            if b.page.menu.take().is_some() {
                drop(b);
                publish_books();
                return;
            }
            let Some(row) = b.page.rows().get(i).cloned() else {
                say!("libra2-launcher2: opds: there is no row {i}");
                return;
            };
            match row.kind {
                opds::RowKind::Add => {
                    drop(b);
                    raise_ask(opds::Asking::Address(None), String::new());
                    return;
                }
                opds::RowKind::Format => {
                    // EPUB 3 only, or any format: the row is the switch.
                    let want = !b.page.epub3_only;
                    b.page.epub3_only = want;
                    home.borrow_mut().epub3_only = want;
                    store.save(&home.borrow());
                    say!("libra2-launcher2: opds: downloads are {}", opds::format_word(want));
                    drop(b);
                    publish_books();
                    return;
                }
                opds::RowKind::Catalogue => {
                    let Some(c) = b.page.catalogue(i).cloned() else { return };
                    b.page.open = c.name.clone();
                    b.fetch(opds::Job::Enter(c.url));
                }
                opds::RowKind::Deeper => {
                    let Some(e) = b.page.entry(i) else { return };
                    let Some(url) = e.navigation().map(|l| l.href.clone()) else {
                        b.page.notice =
                            "That row does not lead anywhere this device can follow.".to_string();
                        drop(b);
                        publish_books();
                        return;
                    };
                    b.fetch(opds::Job::Enter(url));
                }
                opds::RowKind::Book => {
                    let Some(e) = b.page.entry(i).cloned() else { return };
                    // WHICH FILE: the best one this device can open, which is
                    // opds::Entry::files' own order. An entry with none is
                    // still a row that takes a press, and what it answers with
                    // is the sentence naming what the catalogue did offer.
                    let Some(file) = e.files().first().map(|l| (*l).clone()) else {
                        b.page.notice = opds::nothing_takeable(&e);
                        drop(b);
                        publish_books();
                        return;
                    };
                    let Some(ext) = opds::ext_for(&file.kind) else { return };
                    // EPUB 3 ONLY, where the feed says a file is not: the
                    // best link is already the newest generation the feed
                    // labels, so a link marked older is the only one there is.
                    if b.page.epub3_only && opds::marked_epub2(&file) {
                        let title = if e.title.trim().is_empty() {
                            "That book".to_string()
                        } else {
                            e.title.clone()
                        };
                        b.page.notice = opds::epub2_refusal(&title);
                        drop(b);
                        publish_books();
                        return;
                    }
                    if !card_is_mounted() {
                        b.page.notice = "The card is not there, so there is nowhere to put a \
                                         book. Books live on the card."
                            .to_string();
                        drop(b);
                        publish_books();
                        return;
                    }
                    let dir = opds::dir_for(&b.books, &b.page.open);
                    let dest = dir.join(opds::book_name(&e.title, &e.author, ext));
                    let title = if e.title.trim().is_empty() {
                        "That book".to_string()
                    } else {
                        e.title.clone()
                    };
                    b.download(&title, &file.href, dest, file.length);
                }
            }
            drop(b);
            publish_books();
        });
    }

    // A catalogue's own ellipsis: Edit and Remove, which are the two things
    // there are to do to one.
    {
        let books = books.clone();
        let publish_books = publish_books.clone();
        ui.on_opds_row_menu(move |i| {
            let i = i.max(0) as usize;
            let mut b = books.borrow_mut();
            if b.page.catalogue(i).is_none() {
                say!("libra2-launcher2: opds: row {i} is not a catalogue, so it has no menu");
                return;
            }
            b.page.menu = if b.page.menu == Some(i) { None } else { Some(i) };
            drop(b);
            publish_books();
        });
    }

    {
        let books = books.clone();
        let publish_books = publish_books.clone();
        let raise_ask = raise_ask.clone();
        ui.on_opds_menu_chosen(move |i| {
            let mut b = books.borrow_mut();
            let Some(row) = b.page.menu.take() else { return };
            let Some(c) = b.page.catalogue(row).cloned() else {
                drop(b);
                publish_books();
                return;
            };
            match opds::RowAction::of_row(i.max(0) as usize) {
                Some(opds::RowAction::Edit) => {
                    drop(b);
                    raise_ask(opds::Asking::Address(Some(row)), c.url);
                    return;
                }
                Some(opds::RowAction::Remove) => {
                    b.page.shelf.remove(row);
                    b.page.notice = format!("{} is off this page.", c.name);
                    b.save();
                }
                None => {}
            }
            drop(b);
            publish_books();
        });
    }

    {
        let books = books.clone();
        let publish_books = publish_books.clone();
        ui.on_opds_menu_dismissed(move || {
            books.borrow_mut().page.menu = None;
            publish_books();
        });
    }

    // The back chevron. It walks out of the feeds one at a time and then
    // leaves the catalogue for the shelf, and one more press leaves the page
    // for My Library. Three steps and no shortcuts: a reader who went four
    // subsections deep gets each of them back on the way out.
    {
        let books = books.clone();
        let publish_books = publish_books.clone();
        let weak = ui.as_weak();
        ui.on_opds_back(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut b = books.borrow_mut();
            match b.page.stage {
                opds::Stage::Shelf => {
                    drop(b);
                    ui.set_screen(ui.get_opds_from());
                    return;
                }
                opds::Stage::Feed => {
                    if !b.page.back() {
                        b.page.to_shelf();
                    }
                    b.page.notice.clear();
                }
            }
            drop(b);
            publish_books();
        });
    }

    // The paging bar. A press inside the feed's own entries turns a page here;
    // a press at either end asks the catalogue for the page beyond it, which
    // is what opds::Page::paged decides.
    {
        let books = books.clone();
        let publish_books = publish_books.clone();
        ui.on_opds_paged(move |to| {
            let mut b = books.borrow_mut();
            let to = to.max(0) as usize;
            match b.page.paged(to) {
                opds::Paged::Local(p) => {
                    b.page.page = p;
                    // AND THE NEXT THIRTY, BEHIND THE READER (round 59): a
                    // reader who has landed on the last loaded page, or the
                    // one before it, is asking for what comes after it, so it
                    // is fetched now rather than when they press the end of
                    // the bar. `top_up` is what decides; it does nothing at
                    // all on a page in the middle of a loaded list.
                    b.top_up();
                }
                opds::Paged::Next => {
                    let Some(url) = b.page.feed.next.clone() else { return };
                    b.fetch(opds::Job::More(url, opds::Join::After));
                }
                opds::Paged::Previous => {
                    let Some(url) = b.page.feed.previous.clone() else { return };
                    b.fetch(opds::Job::More(url, opds::Join::Before));
                }
                opds::Paged::Nothing => return,
            }
            drop(b);
            publish_books();
        });
    }

    // The Search chip.
    {
        let books = books.clone();
        let raise_ask = raise_ask.clone();
        ui.on_opds_searched(move || {
            let seed = books.borrow().page.searched.clone();
            raise_ask(opds::Asking::Search, seed);
        });
    }

    {
        let lower_ask = lower_ask.clone();
        let publish_books = publish_books.clone();
        ui.on_opds_ask_cancelled(move || {
            lower_ask();
            publish_books();
        });
    }

    // Committing, from the sheet's own button or from the commit key. One
    // path, exactly as the rename has one.
    {
        let books = books.clone();
        let lower_ask = lower_ask.clone();
        let publish_books = publish_books.clone();
        let weak = ui.as_weak();
        ui.on_opds_ask_committed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let typed = ui.get_opds_ask_text().to_string().trim().to_string();
            let asking = books.borrow().page.asking;
            let Some(asking) = asking else {
                say!("libra2-launcher2: opds: the sheet committed and nothing had asked");
                lower_ask();
                return;
            };
            match asking {
                opds::Asking::Address(row) => {
                    // A BAD ADDRESS IS ANSWERED INSIDE THE SHEET, which stays
                    // open with the typing still in it: the reader is one edit
                    // away from an address that works, and closing the sheet
                    // would throw away a minute of typing on a panel where
                    // every keystroke costs a repaint. That is the rename
                    // sheet's own rule.
                    if let Err(why) = opds::check_url(&typed) {
                        ui.set_opds_ask_notice(why.into());
                        return;
                    }
                    let mut b = books.borrow_mut();
                    let name = opds::name_for(&typed);
                    match row {
                        Some(row) if row < b.page.shelf.len() => {
                            b.page.shelf[row] = opds::Catalogue::new(&name, &typed);
                            b.page.notice = format!("{name} is on this page.");
                        }
                        _ => {
                            if b.page.shelf.len() >= opds::MAX {
                                b.page.notice = opds::shelf_full();
                            } else {
                                b.page.shelf.push(opds::Catalogue::new(&name, &typed));
                                b.page.notice = format!("{name} is on this page.");
                            }
                        }
                    }
                    b.save();
                    drop(b);
                }
                opds::Asking::Search => {
                    if typed.is_empty() {
                        ui.set_opds_ask_notice(
                            "Type something to look for, or press Cancel.".into(),
                        );
                        return;
                    }
                    let mut b = books.borrow_mut();
                    // TWO SHAPES OF SEARCH, and both are in the fixtures: a
                    // catalogue that hands over a template directly, and one
                    // that points at an OpenSearch description document to be
                    // fetched and read first. The template is kept for as long
                    // as the catalogue is open, so a second search costs one
                    // request rather than two.
                    let template =
                        b.page.template.clone().or_else(|| match b.page.search.clone() {
                            Some(opds::Search::Template(t)) => Some(t),
                            _ => None,
                        });
                    match template {
                        Some(t) => match opds::expand(&t, &typed) {
                            Ok(url) => {
                                b.page.template = Some(t);
                                b.fetch(opds::Job::Search(url, typed));
                            }
                            Err(why) => b.page.notice = why,
                        },
                        None => match b.page.search.clone() {
                            Some(opds::Search::Describe(url)) => {
                                b.fetch(opds::Job::Describe(url, typed));
                            }
                            _ => {
                                b.page.notice =
                                    "This catalogue does not offer a search.".to_string();
                            }
                        },
                    }
                    drop(b);
                }
            }
            lower_ask();
            publish_books();
        });
    }


    // --- the terminal --------------------------------------------------------
    //
    // Its geometry is published from libra2-ui/src/termdraw.rs for exactly the reason the
    // board's is published from libra2-ui/src/keyboard.rs: the rasteriser that writes the
    // cells and the touch target that takes the keys must not be able to
    // disagree about where the grid is, and two sets of literals is how they
    // would.
    {
        let (x, y, w, h) = termdraw::area();
        ui.set_term_x(x as f32);
        ui.set_term_y(y as f32);
        ui.set_term_w(w as f32);
        ui.set_term_h(h as f32);
    }
    let terminal = Rc::new(RefCell::new(Terminal::new()));
    // A restart is a fork, and a fork must not happen inside Slint's event
    // dispatch: the callback runs in the middle of a frame. The tap sets this
    // and the loop does the work, which is the same rule the key flow and the
    // launch path already follow.
    let restart_terminal = Rc::new(Cell::new(false));

    {
        let terminal = terminal.clone();
        ui.on_terminal_key(move |text, ctrl| {
            let mut t = terminal.borrow_mut();
            let Some(s) = t.session.as_mut() else { return };
            let bytes = term::key_bytes(&text, ctrl, s.app_cursor());
            s.send(&bytes);
        });
    }
    {
        let terminal = terminal.clone();
        let ui_weak = ui.as_weak();
        ui.on_terminal_scrolled_by(move |pages| {
            let mut t = terminal.borrow_mut();
            let Some(s) = t.session.as_mut() else { return };
            s.scroll(pages as isize * term::SCROLL_STEP as isize);
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_terminal_scrolled(s.screen().scrollback() > 0);
            }
        });
    }
    {
        let terminal = terminal.clone();
        let ui_weak = ui.as_weak();
        ui.on_terminal_to_bottom(move || {
            let mut t = terminal.borrow_mut();
            let Some(s) = t.session.as_mut() else { return };
            s.to_bottom();
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_terminal_scrolled(false);
            }
        });
    }
    {
        let restart = restart_terminal.clone();
        ui.on_terminal_restart(move || restart.set(true));
    }
    {
        let terminal = terminal.clone();
        let ui_weak = ui.as_weak();
        ui.on_terminal_back(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let back = terminal.borrow().origin.clone();
            ui.set_open_card("".into());
            ui.set_screen(back.into());
        });
    }

    // Key presses waiting to be run through the six-step flow. They cannot run
    // inside the callback: steps 1 to 6 paint the panel three times and sleep
    // once, and a callback runs inside Slint's own event dispatch, which is the
    // middle of a frame.
    //
    // A QUEUE, not a single slot, and that is a keystroke-losing bug rather
    // than tidiness. The loop drains every event evdev has for us and
    // dispatches them all before it draws, so two taps made inside one 250 ms
    // poll window arrive as two callbacks back to back. A single slot would
    // keep the second and throw the first away, silently, and the faster
    // somebody typed the more letters would go missing.
    //
    // The whole point of the fence in press.rs is that taps ARE buffered while
    // it waits, so they have to be buffered here too.
    let pending_keys = Rc::new(RefCell::new(Vec::<usize>::new()));
    // When the last keystroke was, so the loop knows when typing has stopped
    // and the cap is owed its one unhighlight. None means there is nothing
    // outstanding.
    let last_key: Cell<Option<Instant>> = Cell::new(None);
    #[cfg(feature = "keyscript")]
    let mut script = keyscript::Script::from_env();
    // The measurement build opens the page it is going to type on, because a
    // keyboard needs a consumer and this harness has no finger to tap one up
    // with. Both routes are the ones the UI itself uses: the Terminal page
    // raises the board through its FocusScope, and the rename sheet raises it
    // by focusing a TextInput, exactly as the pencil on a library row does.
    #[cfg(feature = "keyscript")]
    match script.as_ref().map(|s| s.open()) {
        Some(keyscript::Open::Terminal) => ui.set_screen("terminal".into()),
        Some(keyscript::Open::Rename) => {
            ui.set_screen("library".into());
            ui.set_rename_is_dir(false);
            ui.set_rename_notice("".into());
            ui.set_rename_text("Andromache.epub".into());
            ui.set_rename_caret(files::stem_bytes("Andromache.epub") as i32);
            ui.set_rename_open(true);
        }
        _ => {}
    }
    {
        let pending_keys = pending_keys.clone();
        ui.on_key_tapped(move |i| {
            if i >= 0 {
                pending_keys.borrow_mut().push(i as usize);
            }
        });
    }

    // The pencil on a row. Two things happen, and both are necessary, exactly
    // as they are for the bin: the sheet is raised, AND touch is shut off for
    // 800 ms. Raising it alone is the e-ink fault the delete path documents -
    // the panel takes a few hundred milliseconds to show the sheet, and the
    // reader's next tap, aimed at what was on the glass when they started
    // moving, lands on a key that was not there yet.
    {
        let manage = manage.clone();
        let board = board.clone();
        let kb = kb.clone();
        let renaming = renaming.clone();
        let inhibit = inhibit.clone();
        let weak = ui.as_weak();
        ui.on_manage_ask_rename(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut lib = manage.borrow_mut();
            lib.notice.clear();
            let Some(entry) = lib.entries.get(i as usize).cloned() else { return };
            let Some(dir) = lib.dir_of(i as usize).map(|d| d.to_path_buf()) else { return };

            *renaming.borrow_mut() = Some(Renaming {
                id: entry.id(),
                from: entry.name.clone(),
                is_dir: entry.is_dir,
                dir,
            });

            // A fresh board every time, so a shift left locked by the last
            // rename does not capitalise the first letter of this one.
            let mut k = kb.borrow_mut();
            *k = keyboard::Keyboard::new(RENAME_COMMIT);

            ui.set_rename_is_dir(entry.is_dir);
            ui.set_rename_notice("".into());
            board.highlight(board::CLEAR);
            ui.set_rename_text(entry.name.clone().into());
            // Where the caret opens, as a UTF-8 offset because that is what
            // Slint's TextInput.set-selection-offsets takes. The end of the
            // STEM, not the end of the name: see files::stem_bytes. The
            // extension is almost never the part being changed, and
            // backspacing through ".epub" is five keystrokes at a couple of
            // hundred milliseconds each.
            ui.set_rename_caret(files::stem_bytes(&entry.name) as i32);
            publish_keyboard(&ui, &board, &k);
            // The board itself is not shown by a flag of ours. Raising the
            // sheet creates a TextInput, the sheet focuses it, and
            // ui/app.slint shows the keyboard for as long as Slint's own
            // TextInputInterface.text-input-focused says something has focus.
            ui.set_rename_open(true);
            inhibit.borrow_mut().arm(Instant::now());
        });
    }

    {
        let board = board.clone();
        let renaming = renaming.clone();
        let inhibit = inhibit.clone();
        let weak = ui.as_weak();
        ui.on_rename_cancelled(move || {
            let Some(ui) = weak.upgrade() else { return };
            *renaming.borrow_mut() = None;
            close_keyboard(&ui, &board);
            // The sheet has gone, so there is nothing left to mis-answer and a
            // reader who dismissed it must not then find the screen dead.
            inhibit.borrow_mut().clear();
        });
    }

    // Committing, from either of the two places stock offers it: the sheet's
    // own button and the keyboard's commit key. They are not two paths. The
    // commit key emits Key::Return, the focused TextInput raises `accepted`,
    // and the sheet turns that into the same callback the button raises, so
    // there is exactly one place the rename happens.
    //
    // No press-feedback flow around this one, and that is not an oversight:
    // when it arrives from the keyboard it is already INSIDE the flow, having
    // been dispatched at step 5, and when it arrives from the button it is an
    // ordinary press like Delete and Keep. What follows a commit is a
    // whole-screen repaint either way.
    {
        let board = board.clone();
        let manage = manage.clone();
        let shelf = shelf.clone();
        let apps = apps.clone();
        let renaming = renaming.clone();
        let inhibit = inhibit.clone();
        let refresh_books = refresh_books.clone();
        let publish_cards = publish_cards.clone();
        let weak = ui.as_weak();
        ui.on_rename_committed(move || {
            let Some(ui) = weak.upgrade() else { return };
            // Read out of the field, not out of a buffer of ours: the
            // TextInput is what the reader has been typing into.
            let to = ui.get_rename_text().to_string();
            let mut lib = manage.borrow_mut();
            let close = commit_rename(
                &ui,
                &mut lib,
                &mut shelf.borrow_mut(),
                &apps.borrow(),
                &mut renaming.borrow_mut(),
                &to,
            );
            if close {
                refresh_books();
                publish_cards();
                close_keyboard(&ui, &board);
                inhibit.borrow_mut().clear();
            }
        });
    }

    {
        let manage = manage.clone();
        let apps = apps.clone();
        let pending = pending.clone();
        let weak = ui.as_weak();
        // A tap on a row opens the book, which is what a row of a book list
        // does everywhere else on this device. There are no folders on this
        // screen any more (round 26), so there is nothing else a tap could
        // mean.
        ui.on_manage_open(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let installed = apps.borrow();
            let mut lib = manage.borrow_mut();
            lib.notice.clear();
            let Some(entry) = lib.entries.get(i as usize).cloned() else { return };
            let Some(path) = lib.path_of(i as usize) else { return };
            match installed.iter().position(|a| a.claims(&entry.ext())) {
                Some(which) => {
                    // Manage books is My Library's own listing of the walk, so
                    // this is the library origin (round 49).
                    let kind = Some(open_kind(openkind::Origin::Library, &path));
                    *pending.borrow_mut() = Some(Launch {
                        app: which,
                        file: Some(path),
                        to: String::new(),
                        from: ui.get_screen().to_string(),
                        kind,
                        wake: false,
                    })
                }
                None => {
                    lib.notice = "Nothing installed can open that file.".to_string();
                }
            }
            publish_manage(&ui, &lib, &installed);
        });
    }

    {
        let manage = manage.clone();
        let weak = ui.as_weak();
        // ONE WAY OUT AND IT IS ALWAYS THE SAME ONE. There is no folder above
        // this list to walk up to since round 26: Manage books is a screen
        // reached from My Library's overflow and its back chevron goes back to
        // My Library, wherever the reader is in it.
        ui.on_manage_up(move || {
            let Some(ui) = weak.upgrade() else { return };
            manage.borrow_mut().notice.clear();
            ui.set_screen("library".into());
        });
    }

    // The bin on a row. Two things happen here and BOTH are necessary: the
    // dialog is raised, and touch is shut off for 800 ms. Raising the dialog
    // alone is the classic e-ink data-loss bug - the panel takes a few hundred
    // milliseconds to show the box, and the reader's next tap, aimed at what
    // was on the glass when they started moving, lands on a button that was
    // not there yet.
    {
        let manage = manage.clone();
        let inhibit = inhibit.clone();
        let weak = ui.as_weak();
        ui.on_manage_ask_delete(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut lib = manage.borrow_mut();
            lib.notice.clear();
            let Some(entry) = lib.entries.get(i as usize).cloned() else { return };
            lib.pending_delete = Some((i as usize, entry.id()));
            ui.set_confirm_name(entry.name.clone().into());
            // Never a folder on this screen any more, and the dialog is told
            // so rather than left to read a field nothing sets: the words it
            // uses differ, and "this folder" over a book would be wrong.
            ui.set_confirm_is_dir(false);
            ui.set_manage_notice("".into());
            inhibit.borrow_mut().arm(Instant::now());
        });
    }

    {
        let manage = manage.clone();
        let shelf = shelf.clone();
        let apps = apps.clone();
        let inhibit = inhibit.clone();
        let refresh_books = refresh_books.clone();
        let publish_cards = publish_cards.clone();
        let weak = ui.as_weak();
        ui.on_manage_confirm_delete(move || {
            let Some(ui) = weak.upgrade() else { return };
            ui.set_confirm_name("".into());
            inhibit.borrow_mut().clear();
            // ONE DIALOG, TWO SCREENS. My Library's own `Remove` raises the
            // same confirmation the folder browser's bin does, because there
            // is one destructive dialog in this UI and every argument in its
            // header - the refused touch, the reversed buttons, the paper
            // dismiss - applies to both. Which of the two asked is whichever
            // has a book waiting, and My Library is asked first because its
            // Remove is the one a reader reaches from the tab they are on.
            // Taken on a line of its own: an `if let` over a borrow holds the
            // guard for the whole block, and the block below borrows again.
            let removing = shelf.borrow_mut().pending_remove.take();
            if let Some(path) = removing {
                let mut s = shelf.borrow_mut();
                match std::fs::remove_file(&path) {
                    Ok(()) => {
                        say!("libra2-launcher2: library: removed {}", path.display());
                        s.notice.clear();
                    }
                    Err(e) => {
                        say!(
                            "libra2-launcher2: library: {} was not removed: {e}",
                            path.display()
                        );
                        s.notice = "That book could not be removed.".to_string();
                    }
                }
                let data = face::dir(card_is_mounted());
                s.rescan(Some(&data));
                drop(s);
                publish_shelf(&ui, &mut shelf.borrow_mut());
                refresh_books();
                publish_cards();
                return;
            }
            let mut lib = manage.borrow_mut();
            let Some((i, id)) = lib.pending_delete.take() else { return };
            let Some(path) = lib.path_of(i) else { return };
            match files::delete(&path, id) {
                Ok(()) => {
                    say!("libra2-launcher2: manage books: deleted {}", path.display());
                    lib.notice.clear();
                }
                Err(e) => {
                    say!(
                        "libra2-launcher2: manage books: {} was not deleted: {e:?}",
                        path.display()
                    );
                    lib.notice = e.message();
                }
            }
            refill_after_change(&ui, &mut lib, &mut shelf.borrow_mut(), &apps.borrow());
            refresh_books();
            publish_cards();
        });
    }

    {
        let manage = manage.clone();
        let shelf = shelf.clone();
        let inhibit = inhibit.clone();
        let weak = ui.as_weak();
        ui.on_manage_cancel_delete(move || {
            let Some(ui) = weak.upgrade() else { return };
            manage.borrow_mut().pending_delete = None;
            shelf.borrow_mut().pending_remove = None;
            ui.set_confirm_name("".into());
            // The dialog has gone, so there is nothing left to mis-answer and
            // a reader who dismissed it must not then find the screen dead.
            inhibit.borrow_mut().clear();
        });
    }

    // The device controls. Each one reads the values the .slint wrote into the
    // window and pushes them at the hardware; none of them carries arguments.
    // The live half of a slider drag, and the reason it is a cell rather than
    // a write.
    //
    // This callback fires once per touch MOVE, and a finger crossing the track
    // produces a great many of those. Writing sysfs from inside the callback
    // would put one blocking write per event on the path, in the middle of
    // Slint's event dispatch. Instead the newest pair is parked here and the
    // loop applies it once, just before it draws - so the number of writes is
    // bounded by the number of FRAMES, not by the touch controller's report
    // rate, and the pair that reaches the hardware is always the newest one
    // rather than a backlog being worked through.
    // Natural light's last written percent (round 53); None asks for a write.
    let natural_step: Rc<Cell<Option<u8>>> = Rc::new(Cell::new(None));
    let dragging_light: Rc<Cell<Option<(f32, f32)>>> = Rc::new(Cell::new(None));
    {
        let dragging_light = dragging_light.clone();
        ui.on_frontlight_dragged(move |brightness, warmth| {
            dragging_light.set(Some((brightness, warmth)));
        });
    }
    {
        let weak = ui.as_weak();
        let dragging_light = dragging_light.clone();
        let home = home.clone();
        let store = store.clone();
        let natural_step = natural_step.clone();
        ui.on_frontlight_changed(move || {
            // A commit CANCELS whatever the drag parked. Both arrive in the
            // same pass of the loop when a finger lifts, and the parked value
            // is by definition the older of the two: applying it after the
            // release would leave the hardware one touch sample behind the
            // number the reader is now looking at.
            dragging_light.set(None);
            if let Some(ui) = weak.upgrade() {
                apply_frontlight(&ui);
                // NATURAL LIGHT (round 53): the warmth slider moved by hand
                // while the schedule runs is the DAYTIME warmth, said on the
                // page by the slider's own label. The schedule takes it from
                // the next minute, and the percent written is remembered so
                // a minute that lands on the same one writes nothing.
                if home.borrow().natural.on {
                    let warmth = ui.get_warmth();
                    home.borrow_mut().natural.day = warmth;
                    store.save(&home.borrow());
                    natural_step.set(Some(libra2_ui::natural::step(warmth)));
                    say!(
                        "libra2-launcher2: natural light: the daytime warmth is now {}%",
                        libra2_ui::natural::step(warmth)
                    );
                }
            }
        });
    }

    // --- natural light (round 53) --------------------------------------------
    //
    // The AUTO switch, from the card or the page: saved, and applied at once
    // rather than at the next minute. Keep the saved morning baseline when
    // toggling: capturing the scheduled evening value would ratchet it up.
    // Switching off leaves the light where it is.
    {
        let weak = ui.as_weak();
        let home = home.clone();
        let store = store.clone();
        let natural_step = natural_step.clone();
        ui.on_natural_light_changed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let on = ui.get_natural_light_auto();
            {
                let mut h = home.borrow_mut();
                h.natural.on = on;
            }
            store.save(&home.borrow());
            natural_step.set(None);
            say!(
                "libra2-launcher2: natural light: {}",
                if on { "on, applying the current local-time warmth" } else { "off" }
            );
            apply_natural(&ui, &home.borrow(), &natural_step);
        });
    }
    {
        let weak = ui.as_weak();
        let home = home.clone();
        let store = store.clone();
        let natural_step = natural_step.clone();
        ui.on_natural_stepped(move |which, by| {
            let Some(ui) = weak.upgrade() else { return };
            {
                let mut h = home.borrow_mut();
                match which.as_str() {
                    "bedtime" => h.natural.step_bedtime(by),
                    "wake" => h.natural.step_wake(by),
                    other => {
                        say!("libra2-launcher2: natural light: {other:?} is not a time");
                        return;
                    }
                }
            }
            store.save(&home.borrow());
            natural_step.set(None);
            publish_natural(&ui, &home.borrow());
            apply_natural(&ui, &home.borrow(), &natural_step);
        });
    }
    // --- the PIN lock (round 53, item 3) --------------------------------------
    //
    // Four callbacks and no navigation in any of them: a right answer, a
    // chosen PIN and a Cancel all set `opened`, and the loop is what moves
    // the glass, because the parked reader a wake owes its page to is the
    // loop's.
    {
        let weak = ui.as_weak();
        let home = home.clone();
        let store = store.clone();
        let lock_sheet = lock_sheet.clone();
        ui.on_lock_digit(move |d| {
            let Some(ui) = weak.upgrade() else { return };
            let now = now_seconds();
            let mut s = lock_sheet.borrow_mut();
            if !(0..=9).contains(&d) || s.typed.len() >= libra2_ui::lock::DIGITS {
                return;
            }
            if s.purpose == LockPurpose::Unlock && s.attempts.waiting(now) > 0 {
                publish_lock(&ui, &s, now);
                return;
            }
            s.wrong_just_now = false;
            s.mismatch = false;
            s.typed.push(char::from(b'0' + d as u8));
            if s.typed.len() == libra2_ui::lock::DIGITS {
                let pin = std::mem::take(&mut s.typed);
                match s.purpose {
                    LockPurpose::Unlock => {
                        let answer = s.attempts.answer(&home.borrow().lock, &pin, now);
                        match answer {
                            libra2_ui::lock::Answer::Opened => {
                                s.opened = true;
                                say!("libra2-launcher2: lock: opened");
                            }
                            libra2_ui::lock::Answer::Wrong => {
                                s.wrong_just_now = true;
                                say!(
                                    "libra2-launcher2: lock: a wrong PIN, {} in a row",
                                    s.attempts.wrong
                                );
                            }
                            libra2_ui::lock::Answer::Waiting(secs) => {
                                s.wrong_just_now = true;
                                say!("libra2-launcher2: lock: too many wrong, waiting {secs} s");
                            }
                        }
                    }
                    LockPurpose::Choose => {
                        s.first = Some(pin);
                        s.purpose = LockPurpose::Confirm;
                    }
                    LockPurpose::Confirm => {
                        if s.first.as_deref() == Some(pin.as_str()) {
                            let salt = new_salt();
                            if let Err(e) = home.borrow_mut().lock.set(&pin, &salt) {
                                say!("libra2-launcher2: lock: the PIN was refused: {e}");
                            }
                            store.save(&home.borrow());
                            ui.set_lock_on(home.borrow().lock.on);
                            say!("libra2-launcher2: lock: a PIN is set and the lock is on");
                            s.opened = true;
                        } else {
                            s.mismatch = true;
                            s.first = None;
                            s.purpose = LockPurpose::Choose;
                        }
                    }
                }
            }
            publish_lock(&ui, &s, now);
        });
    }
    {
        let weak = ui.as_weak();
        let lock_sheet = lock_sheet.clone();
        ui.on_lock_erase(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut s = lock_sheet.borrow_mut();
            s.typed.pop();
            publish_lock(&ui, &s, now_seconds());
        });
    }
    {
        let weak = ui.as_weak();
        let home = home.clone();
        let lock_sheet = lock_sheet.clone();
        ui.on_lock_cancel(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut s = lock_sheet.borrow_mut();
            if s.purpose == LockPurpose::Unlock {
                return;
            }
            ui.set_lock_on(home.borrow().lock.on);
            s.opened = true;
            say!("libra2-launcher2: lock: choosing a PIN was given up");
        });
    }
    {
        let weak = ui.as_weak();
        let home = home.clone();
        let store = store.clone();
        let lock_sheet = lock_sheet.clone();
        ui.on_lock_toggled(move || {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_lock_on() {
                let mut s = lock_sheet.borrow_mut();
                s.begin(
                    LockPurpose::Choose,
                    LockAfter { screen: ui.get_screen().to_string(), resident: false },
                );
                ui.set_screen("lock".into());
                publish_lock(&ui, &s, now_seconds());
                say!("libra2-launcher2: lock: on, asking for the digits twice");
            } else {
                home.borrow_mut().lock.on = false;
                store.save(&home.borrow());
                say!("libra2-launcher2: lock: off; the digits are kept for next time");
            }
        });
    }

    // --- the Wi-Fi surfaces, from the reader's side ---------------------------
    //
    // Nine taps, and every one of them ends in a child process, which is why
    // none of them does the work here: see the Radio struct. What a callback
    // does is decide WHICH question to ask, ask it, and republish.

    // The switch, on the page and on the top bar's panel alike: one callback
    // however the reader reached it. It was one callback for BOTH radios until
    // round 15, which was right while Bluetooth had nothing behind it and is
    // not now - see the Bluetooth switch below, and the callback's own note in
    // ui/app.slint.
    {
        let radio = radio.clone();
        let weak = ui.as_weak();
        ui.on_wifi_changed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let want = ui.get_wifi_on();
            let mut r = radio.borrow_mut();
            r.ask(wifi::Job::Switch(want), None);
            // The switch shows the intent until the helper answers, which it
            // has not yet: the page must not spring back to off for the second
            // it takes to load a module.
            publish_wifi(&ui, &r);
            ui.set_wifi_on(want);
        });
    }

    // Bluetooth's switch, and it drives a helper now rather than springing
    // back. `libra2-bt power on|off` writes the switch file on the card AND
    // runs S47libra2-bluetooth, so the persisted state and the running state
    // cannot disagree, which is why this is one exec rather than a write and a
    // service call (docs/apps.md section 9).
    //
    // The Wi-Fi switch's shape exactly, including the part that matters most on
    // this panel: the intention is drawn until there is a fact, because a
    // modprobe plus a firmware copy plus two daemons is whole seconds and a
    // control that sits at off for them reads as a control that did not take
    // the press. bt::Page::on() carries that, and drops it the moment `status`
    // answers.
    {
        let bluetooth = bluetooth.clone();
        let weak = ui.as_weak();
        ui.on_bt_idle_changed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut b = bluetooth.borrow_mut();
            b.page.notice = match bt::cycle_idle() {
                Ok(()) => "Idle power-off preserves pairings. Playing audio and connected remotes stay on.".into(),
                Err(e) => format!("Could not save idle setting: {e}"),
            };
            bt::publish(&ui, &b.page);
        });
    }

    {
        let bluetooth = bluetooth.clone();
        let weak = ui.as_weak();
        ui.on_bt_changed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let want = ui.get_bt_on();
            let mut b = bluetooth.borrow_mut();
            b.ask(bt::Job::Switch(want));
            bt::publish(&ui, &b.page);
        });
    }

    {
        let bluetooth = bluetooth.clone();
        let weak = ui.as_weak();
        ui.on_bt_scan_again(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut b = bluetooth.borrow_mut();
            b.page.rescan();
            bt::publish(&ui, &b.page);
        });
    }

    // A row of AVAILABLE DEVICES (round 15c). ONE TAP IS THE WHOLE CHAIN -
    // pair, then trust, then connect - and bt::Page decides that, hands the
    // first step back, and hands the next one back as each answer arrives. See
    // its own note for why trusting is part of what a tap means.
    {
        let bluetooth = bluetooth.clone();
        let weak = ui.as_weak();
        ui.on_bt_picked(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut b = bluetooth.borrow_mut();
            if let Some(job) = b.page.tap_available(i.max(0) as usize) {
                b.ask(job);
            }
            bt::publish(&ui, &b.page);
        });
    }

    {
        let bluetooth = bluetooth.clone();
        let weak = ui.as_weak();
        ui.on_bt_quick_picked(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut b = bluetooth.borrow_mut();
            if let Some(job) = b.page.quick_action(i.max(0) as usize) {
                b.ask(job);
            }
            bt::publish(&ui, &b.page);
        });
    }

    // A row of PAIRED DEVICES. It raises the sheet and runs nothing: a device
    // that is already paired can be meant two ways, and the page asks which.
    {
        let bluetooth = bluetooth.clone();
        let weak = ui.as_weak();
        ui.on_bt_paired_picked(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut b = bluetooth.borrow_mut();
            b.page.tap_paired(i.max(0) as usize);
            bt::publish(&ui, &b.page);
        });
    }

    {
        let bluetooth = bluetooth.clone();
        let weak = ui.as_weak();
        ui.on_bt_sheet_connect(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut b = bluetooth.borrow_mut();
            if let Some(job) = b.page.sheet_connect() {
                b.ask(job);
            }
            bt::publish(&ui, &b.page);
        });
    }

    {
        let bluetooth = bluetooth.clone();
        let weak = ui.as_weak();
        ui.on_bt_sheet_forget(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut b = bluetooth.borrow_mut();
            if let Some(job) = b.page.sheet_forget() {
                b.ask(job);
            }
            bt::publish(&ui, &b.page);
        });
    }

    {
        let bluetooth = bluetooth.clone();
        let weak = ui.as_weak();
        ui.on_bt_sheet_dismissed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut b = bluetooth.borrow_mut();
            b.page.close_sheet();
            bt::publish(&ui, &b.page);
        });
    }

    // The sheet's volume slider, round 34a. ON THE RELEASE OF THE FINGER, and
    // that is the .slint's rule rather than this one: `moved` is the reader's
    // decision and `dragged` is the finger passing through, and this end of it
    // is a fork of /usr/sbin/libra2-bt, so only the decision arrives here.
    {
        let bluetooth = bluetooth.clone();
        let weak = ui.as_weak();
        ui.on_bt_volume_set(move |pct| {
            let Some(ui) = weak.upgrade() else { return };
            let mut b = bluetooth.borrow_mut();
            if let Some(job) = b.page.sheet_volume_set(pct) {
                b.ask(job);
            }
            bt::publish(&ui, &b.page);
        });
    }

    // Adapter naming shares the existing keyboard and asynchronous helper queue.
    {
        let weak = ui.as_weak(); let bluetooth = bluetooth.clone();
        let board = board.clone(); let kb = kb.clone(); let inhibit = inhibit.clone();
        ui.on_bt_edit_alias(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut b = bluetooth.borrow_mut();
            if !b.page.radio_up() {
                b.page.notice = "Turn Bluetooth on to change its name.".into();
                bt::publish(&ui, &b.page); return;
            }
            *kb.borrow_mut() = keyboard::Keyboard::new("Save");
            ui.set_commit_label("Save".into());
            publish_keyboard(&ui, &board, &kb.borrow());
            ui.set_bt_name_text(if b.page.adapter_name.is_empty() { ui.get_os_name() } else { b.page.adapter_name.clone().into() });
            ui.set_bt_name_notice("".into());
            ui.set_bt_name_open(true);
            inhibit.borrow_mut().arm(Instant::now());
        });
    }
    {
        let weak = ui.as_weak(); let board = board.clone(); let kb = kb.clone();
        ui.on_bt_name_cancelled(move || {
            let Some(ui) = weak.upgrade() else { return };
            close_keyboard(&ui, &board);
            *kb.borrow_mut() = keyboard::Keyboard::new(RENAME_COMMIT);
            ui.set_commit_label(RENAME_COMMIT.into());
        });
    }
    {
        let weak = ui.as_weak(); let bluetooth = bluetooth.clone();
        let board = board.clone(); let kb = kb.clone();
        ui.on_bt_name_committed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let name = ui.get_bt_name_text().trim().to_string();
            if !bt::valid_alias(&name) {
                ui.set_bt_name_notice("Enter a short name without line breaks.".into()); return;
            }
            close_keyboard(&ui, &board);
            *kb.borrow_mut() = keyboard::Keyboard::new(RENAME_COMMIT);
            ui.set_commit_label(RENAME_COMMIT.into());
            let mut b = bluetooth.borrow_mut(); b.ask(bt::Job::SetAlias(name));
            bt::publish(&ui, &b.page);
        });
    }

    // Bluetooth Help. Nickel links out to its help site here and there is no
    // help site, so what the press opens is one paragraph of this page's own.
    {
        let bluetooth = bluetooth.clone();
        let weak = ui.as_weak();
        ui.on_bt_help_opened(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut b = bluetooth.borrow_mut();
            b.page.help = true;
            bt::publish(&ui, &b.page);
        });
    }

    {
        let bluetooth = bluetooth.clone();
        let weak = ui.as_weak();
        ui.on_bt_help_dismissed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut b = bluetooth.borrow_mut();
            b.page.help = false;
            bt::publish(&ui, &b.page);
        });
    }

    {
        let radio = radio.clone();
        let weak = ui.as_weak();
        ui.on_wifi_idle_changed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = radio.borrow_mut();
            r.page.notice = match wifi::cycle_idle() {
                Ok(()) => "Idle power-off keeps saved networks. Active connections and sharing stay on.".into(),
                Err(e) => format!("Could not save idle setting: {e}"),
            };
            publish_wifi(&ui, &r);
        });
    }

    // "Connect" on the Wi Fi connection page. Rust rather than `navigate`,
    // because walking to the list also starts a scan, and a .slint cannot
    // spawn anything.
    {
        let radio = radio.clone();
        let weak = ui.as_weak();
        ui.on_wifi_join_networks(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = radio.borrow_mut();
            r.ask(wifi::Job::Status, None);
            if r.page.on() {
                r.ask(wifi::Job::Scan, None);
            }
            ui.set_screen("wifi-join".into());
            publish_wifi(&ui, &r);
        });
    }

    // "Edit". The remembered names are read again on the way in, because the
    // card can be edited from a computer between two visits to this page.
    {
        let radio = radio.clone();
        let weak = ui.as_weak();
        ui.on_wifi_edit_networks(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = radio.borrow_mut();
            r.page.tick_all(false);
            r.ask(wifi::Job::Known, None);
            ui.set_screen("wifi-edit".into());
            publish_wifi(&ui, &r);
        });
    }

    {
        let radio = radio.clone();
        let weak = ui.as_weak();
        ui.on_wifi_rescan(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = radio.borrow_mut();
            r.ask(wifi::Job::Scan, None);
            publish_wifi(&ui, &r);
        });
    }

    // A row, from the list or from the panel. WHAT THE TAP DOES depends on the
    // network, and this is the one place that decides it:
    //
    //   open            joined at once, with no password to ask for
    //   remembered      joined at once, because the passphrase is on the card
    //   secured and new the login page, which is the only way to get a
    //                   passphrase without inventing one
    //   WPA3            said out loud and not attempted, because this
    //                   wpa_supplicant has no SAE and the join would fail at
    //                   the handshake after a minute of the reader's time
    {
        let radio = radio.clone();
        let board = board.clone();
        let kb = kb.clone();
        let inhibit = inhibit.clone();
        let weak = ui.as_weak();
        ui.on_wifi_picked(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = radio.borrow_mut();
            if r.page.running.is_some() { return; }
            if r.page.rows().get(i as usize).is_some_and(|row| row.connected) {
                r.ask(wifi::Job::Disconnect, None);
                publish_wifi(&ui, &r);
                return;
            }
            let net = match r.page.tapped(i) {
                wifi::Tap::Net(net) => net,
                // The row the panel drew from `status` before the scan came
                // back. The reader is already on that network, so the press
                // has nothing to do and the panel stays where it is - which
                // is what stock's own connected row does.
                wifi::Tap::Joined => return,
                wifi::Tap::Nothing => {
                    say!("libra2-launcher2: wi-fi: no network at row {i}");
                    return;
                }
            };
            if !net.security.joinable() {
                r.page.notice =
                    format!("{} needs WPA3, which this device cannot join.", net.ssid);
                publish_wifi(&ui, &r);
                return;
            }
            if net.security.secured() && !net.known {
                r.page.open_login(&net.ssid);
                publish_wifi(&ui, &r);
                // The panel comes down first. A row can be tapped from either
                // surface, and a card left hanging over the login page would
                // cover the field the reader has to type into.
                ui.set_open_card("".into());
                raise_wifi_login(&ui, &board, &mut kb.borrow_mut(), &r);
                inhibit.borrow_mut().arm(Instant::now());
                return;
            }
            r.ask(wifi::Job::Join { ssid: net.ssid, from_login: false }, None);
            // Keep the quick card open so progress and failures remain visible.
            publish_wifi(&ui, &r);
        });
    }

    // "Add network", which is the only way to reach a hidden one: it is in no
    // scan by definition, so its name is typed rather than tapped.
    {
        let radio = radio.clone();
        let board = board.clone();
        let kb = kb.clone();
        let inhibit = inhibit.clone();
        let weak = ui.as_weak();
        ui.on_wifi_add_network(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = radio.borrow_mut();
            r.page.open_add();
            publish_wifi(&ui, &r);
            raise_wifi_login(&ui, &board, &mut kb.borrow_mut(), &r);
            inhibit.borrow_mut().arm(Instant::now());
        });
    }

    // Show password. It changes nothing but what is drawn, so it asks the
    // helper nothing.
    {
        let radio = radio.clone();
        let weak = ui.as_weak();
        ui.on_wifi_show_toggled(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = radio.borrow_mut();
            if let Some(l) = r.page.login.as_mut() {
                l.show = !l.show;
            }
            publish_wifi(&ui, &r);
        });
    }

    // One bullet per character, recomposed as the reader types.
    //
    // Slint's own password mode masks with U+25CF, which none of the three
    // fonts in this image has a glyph for, so a field in that mode draws
    // nothing at all while the reader types. See wifi::mask. This is the cost:
    // one property read and one property write per keystroke, in the flow that
    // was already rendering that keystroke.
    {
        let weak = ui.as_weak();
        ui.on_wifi_password_edited(move || {
            let Some(ui) = weak.upgrade() else { return };
            ui.set_wifi_mask(wifi::mask(&ui.get_wifi_password()).into());
        });
    }

    // The back chevron on the login page. It throws the typing away, which is
    // why it is the only way off the page that does: everything else keeps it.
    {
        let radio = radio.clone();
        let board = board.clone();
        let kb = kb.clone();
        let inhibit = inhibit.clone();
        let weak = ui.as_weak();
        ui.on_wifi_login_cancelled(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = radio.borrow_mut();
            r.page.close_login();
            close_wifi_login(&ui, &board, &mut kb.borrow_mut());
            inhibit.borrow_mut().clear();
            publish_wifi(&ui, &r);
        });
    }

    // Join, from the commit key or from the field's own accept. One path, as
    // the rename has one.
    //
    // THE PASSPHRASE IS READ HERE AND HANDED STRAIGHT TO THE HELPER on stdin.
    // It is never in an argument vector, never in a log line, and the page
    // stays up until the helper says it worked.
    {
        let radio = radio.clone();
        let weak = ui.as_weak();
        ui.on_wifi_login_committed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = radio.borrow_mut();
            let adding = r.page.login.as_ref().is_some_and(|l| l.adding);
            let ssid = if adding {
                ui.get_wifi_login_ssid().trim().to_string()
            } else {
                r.page.login.as_ref().map(|l| l.ssid.clone()).unwrap_or_default()
            };
            if ssid.is_empty() {
                if let Some(l) = r.page.login.as_mut() {
                    l.notice = "Type the name of the network first.".into();
                }
                publish_wifi(&ui, &r);
                return;
            }
            if let Some(l) = r.page.login.as_mut() {
                l.ssid = ssid.clone();
            }
            let password = ui.get_wifi_password().to_string();
            // An empty password is a JOIN WITH NO PASSPHRASE, which is what an
            // open hidden network needs. The helper reads that off stdin being
            // empty, which is the same thing it does for an open row.
            let pass = if password.is_empty() { None } else { Some(password.as_str()) };
            r.ask(wifi::Job::Join { ssid, from_login: true }, pass);
            publish_wifi(&ui, &r);
        });
    }

    // The Edit page's three controls.
    {
        let radio = radio.clone();
        let weak = ui.as_weak();
        ui.on_wifi_edit_toggled(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = radio.borrow_mut();
            let Some(name) = r.page.known.get(i.max(0) as usize).cloned() else {
                say!("libra2-launcher2: wi-fi: no remembered network at row {i}");
                return;
            };
            r.page.toggle_tick(&name);
            publish_wifi(&ui, &r);
        });
    }
    {
        let radio = radio.clone();
        let weak = ui.as_weak();
        ui.on_wifi_edit_toggled_all(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = radio.borrow_mut();
            let want = !r.page.all_ticked();
            r.page.tick_all(want);
            publish_wifi(&ui, &r);
        });
    }
    {
        let radio = radio.clone();
        let weak = ui.as_weak();
        ui.on_wifi_delete_ticked(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = radio.borrow_mut();
            // Nothing ticked is a press that does nothing, which is the whole
            // of the safety here: stock greys this button out and this build
            // does not grey controls (DEVIATIONS 242).
            match r.page.begin_delete() {
                Some(first) => r.ask(wifi::Job::Forget(first), None),
                None => say!(
                    "libra2-launcher2: wi-fi: Delete with nothing ticked, so nothing is forgotten"
                ),
            }
            publish_wifi(&ui, &r);
        });
    }

    // --- software update, from the reader's side -------------------------------
    //
    // Four taps and every one of them ends in a child process. What a callback
    // does is decide which question to ask, ask it, and republish.

    // The sync glyph and the settings row alike. Opening the page asks the
    // helper what state this device is in, because the state file on the card
    // is a convenience and the helper is the authority - and because this is
    // where a Live image finds out it has no updater on it.
    {
        let updater = updater.clone();
        let timepiece = timepiece.clone();
        let weak = ui.as_weak();
        ui.on_update_open(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut u = updater.borrow_mut();
            u.ask(update::Job::Status);
            ui.set_open_card("".into());
            ui.set_screen("update".into());
            publish_update(&ui, &u, &timepiece.borrow(), built);
        });
    }

    {
        let updater = updater.clone();
        let timepiece = timepiece.clone();
        let weak = ui.as_weak();
        ui.on_update_check(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut u = updater.borrow_mut();
            u.ask(update::Job::Check);
            publish_update(&ui, &u, &timepiece.borrow(), built);
        });
    }

    // Download. Only on a tap, never on a schedule, and the size is on the
    // page before the reader is asked (docs/apps.md section 13).
    {
        let updater = updater.clone();
        let timepiece = timepiece.clone();
        let weak = ui.as_weak();
        ui.on_update_download(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut u = updater.borrow_mut();
            if !u.page.can_download() {
                say!("libra2-launcher2: update: there is nothing to download");
                return;
            }
            u.ask(update::Job::Download);
            publish_update(&ui, &u, &timepiece.borrow(), built);
        });
    }

    // Install. THE SENTENCE IS DRAWN BEFORE THIS RUNS, not after: the helper
    // stops the launcher and reboots, so after it there is no launcher to draw
    // anything. It is on the page from the moment the release is ready, which
    // is the whole time the reader is deciding.
    {
        let updater = updater.clone();
        let timepiece = timepiece.clone();
        let weak = ui.as_weak();
        ui.on_update_install(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut u = updater.borrow_mut();
            // Never without `ready`. The helper refuses anyway; a button that
            // refuses is a button that should not have been drawn.
            if !u.page.can_install() {
                say!(
                    "libra2-launcher2: update: install with nothing ready, so nothing runs"
                );
                return;
            }
            u.ask(update::Job::Install);
            publish_update(&ui, &u, &timepiece.borrow(), built);
        });
    }

    // --- add apps, from the reader's side --------------------------------------
    //
    // Two taps. Opening the page asks the helper what this release offers and
    // what is on the card, because both are its to answer and neither is worth
    // a file of ours; pressing a row runs the verb the row's own word names.

    {
        let adder = adder.clone();
        let weak = ui.as_weak();
        ui.on_addapps_open(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut a = adder.borrow_mut();
            a.ask(addapps::Job::List);
            ui.set_open_card("".into());
            ui.set_screen("addapps".into());
            publish_addapps(&ui, &a);
        });
    }

    // A row of the page. What it does is the row's own state, which is the
    // helper's: an app that is not here is installed, one with a newer version
    // waiting is updated, and one that is already current is put on again -
    // which is what a reader with a damaged image reaches for. All three are
    // one verb, because they are one act on the card.
    {
        let adder = adder.clone();
        let weak = ui.as_weak();
        ui.on_addapps_chosen(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut a = adder.borrow_mut();
            let Some(offer) = a.page.offers.get(i.max(0) as usize) else {
                say!("libra2-launcher2: addapps: there is no row {i} on the page");
                return;
            };
            let stem = offer.stem.clone();
            a.ask(addapps::Job::Install(stem));
            publish_addapps(&ui, &a);
        });
    }

    // --- going back to Kobo, from the reader's side ----------------------------
    //
    // Three taps and the last of them erases the device. The first opens the
    // page and asks the helper to explain itself; the second only puts the
    // confirmation on the glass; the third runs the program.

    {
        let returner = returner.clone();
        let weak = ui.as_weak();
        ui.on_return_open(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = returner.borrow_mut();
            // A visit starts again, so a page left armed is not one a stray
            // tap can act on. What it does not reset is a run that is out or
            // a device already on its way to Kobo's restore.
            if r.page.opened() {
                r.ask(kobo::Job::Explain);
            }
            ui.set_open_card("".into());
            ui.set_screen("return".into());
            kobo::publish(&ui, &r.page);
        });
    }

    // The first step. It starts nothing at all: it puts the second action on
    // the page, which is the whole of the two-step.
    {
        let returner = returner.clone();
        let weak = ui.as_weak();
        ui.on_return_offered(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = returner.borrow_mut();
            r.page.offered();
            kobo::publish(&ui, &r.page);
        });
    }

    // The second step, and it is the one that destroys the reader's own
    // content. NEVER WITHOUT `can_return`: the helper does not ask, there is
    // no prompt anywhere below it, and this launcher is the only thing between
    // a finger and a reformatted card (docs/apps.md section 14).
    {
        let returner = returner.clone();
        let weak = ui.as_weak();
        ui.on_return_confirmed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut r = returner.borrow_mut();
            if !r.page.can_return() {
                say!(
                    "libra2-launcher2: kobo: the second step was pressed from {:?}, \
                     so nothing runs",
                    r.page.stage
                );
                return;
            }
            r.ask(kobo::Job::Return);
            kobo::publish(&ui, &r.page);
        });
    }

    // --- connect to computer, from the reader's side ---------------------------
    //
    // Two taps and one wait: the row opens the page and asks the helper what is
    // true, one action hands the card over, and one asks for it back. Nothing
    // here waits for a child and nothing here touches the card.

    {
        let sharer = sharer.clone();
        let weak = ui.as_weak();
        ui.on_usb_open(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut sh = sharer.borrow_mut();
            // A visit does not start again, deliberately, and this is where
            // this page is the opposite of the Kobo one. What it remembers is
            // not an arming of ours: it is where somebody's card physically is,
            // and a page that forgot would offer to hand over a card that is
            // already on a desktop.
            if sh.page.opened() {
                sh.ask(usb::Job::Status);
            }
            ui.set_open_card("".into());
            ui.set_screen("usb".into());
            usb::publish(&ui, &sh.page);
        });
    }

    {
        let sharer = sharer.clone();
        let weak = ui.as_weak();
        let cloud = cloud.clone();
        ui.on_usb_hand_over(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut sh = sharer.borrow_mut();
            // The state machine decides, not the .slint. A press that arrives
            // from a frame that is one poll out of date must not start a second
            // share of a card that has already gone.
            if !sh.page.can_share() {
                say!(
                    "libra2-launcher2: usb: hand over was pressed from {:?}, so nothing runs",
                    sh.page.stage
                );
                return;
            }
            // NOT STARTED HERE (round 68d item 4). The launcher's own parked
            // reader has to be stood down before the helper walks /proc, and
            // the resident belongs to the loop rather than to this callback,
            // which was registered before it existed. See
            // `Sharer::pressed_connect`.
            cloud.borrow_mut().pause();
            sh.pressed_connect();
            usb::publish(&ui, &sh.page);
        });
    }

    {
        let sharer = sharer.clone();
        let weak = ui.as_weak();
        ui.on_usb_take_back(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut sh = sharer.borrow_mut();
            if !sh.page.can_take_back() {
                say!(
                    "libra2-launcher2: usb: take back was pressed from {:?}, so nothing runs",
                    sh.page.stage
                );
                return;
            }
            sh.ask(usb::Job::Unshare);
            usb::publish(&ui, &sh.page);
        });
    }

    // Cloud storage is an optional package with a Settings page, not a tile.
    {
        let cloud = cloud.clone(); let weak = ui.as_weak();
        let board = board.clone(); let kb = kb.clone(); let inhibit = inhibit.clone();
        let sharer = sharer.clone();
        ui.on_cloud_action(move |action| {
            let Some(ui) = weak.upgrade() else { return };
            let mut c = cloud.borrow_mut();
            let before = c.notice.clone();
            match action.as_str() {
                "open" => { c.reload(); if c.installed() { ui.set_screen("cloud".into()); } }
                "import" => c.import(),
                "account" if c.child.is_none() => c.next_account(),
                "folder" if c.child.is_none() => {
                    c.editing = true;
                    *kb.borrow_mut() = keyboard::Keyboard::new("Save");
                    ui.set_commit_label("Save".into());
                    publish_keyboard(&ui, &board, &kb.borrow());
                    ui.set_cloud_ask_text(c.config.folder.clone().into());
                    ui.set_cloud_ask_open(true);
                    inhibit.borrow_mut().arm(Instant::now());
                }
                "toggle" => {
                    let enabled = ui.get_cloud_enabled();
                    if enabled {
                        match c.config.validate() {
                            Ok(()) if !c.accounts.is_empty() => { c.config.enabled = true; c.save(); }
                            _ => c.notice = "Import an account and choose its folder first.".into(),
                        }
                    } else { c.config.enabled = false; c.stop(); c.save(); }
                }
                "sync" => c.start(cloud::online(), card_is_mounted() && !sharer.borrow().card_spoken_for()),
                "notes" => c.upload_notes(cloud::online(), card_is_mounted() && !sharer.borrow().card_spoken_for()),
                "stop" => c.stop(),
                _ => {}
            }
            if c.notice != before && (ui.get_launch_notice().is_empty() || ui.get_launch_notice().as_str() == before.as_str()) {
                ui.set_launch_notice(c.notice.clone().into());
            }
            c.publish(&ui);
        });
    }
    {
        let cloud = cloud.clone(); let weak = ui.as_weak(); let board = board.clone(); let kb = kb.clone();
        ui.on_cloud_ask_committed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut c = cloud.borrow_mut();
            let mut next = c.config.clone(); next.folder = ui.get_cloud_ask_text().trim().to_string();
            match next.validate() {
                Ok(()) => { next.enabled = false; c.config = next; c.save(); }
                Err(e) => c.notice = e,
            }
            c.editing = false; close_keyboard(&ui, &board);
            *kb.borrow_mut() = keyboard::Keyboard::new(RENAME_COMMIT);
            c.publish(&ui);
        });
    }
    {
        let cloud = cloud.clone(); let weak = ui.as_weak(); let board = board.clone(); let kb = kb.clone();
        ui.on_cloud_ask_cancelled(move || {
            let Some(ui) = weak.upgrade() else { return };
            cloud.borrow_mut().editing = false; close_keyboard(&ui, &board);
            *kb.borrow_mut() = keyboard::Keyboard::new(RENAME_COMMIT);
        });
    }

    // --- connect over wi-fi, from the reader's side ----------------------------
    //
    // Two taps: the row opens the page and asks the helper what is true, and
    // the switch starts or stops the server. There is no third action, because
    // there is nothing else to do with a door but open it and shut it.

    {
        let sharer = wifi_sharer.clone();
        let calibre = calibre_link.clone();
        let sync = syncer.clone();
        let weak = ui.as_weak();
        ui.on_share_open(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut sh = sharer.borrow_mut();
            // A visit does not start again, for the Connect to computer page's
            // reason: what this page remembers is not an arming of ours, it is
            // whether a server is running, and a page that forgot would show a
            // switch that is off over a door that is open.
            if sh.page.opened() {
                sh.ask(share::Job::Status);
            }
            // AND THE OTHER TWO ON THE SAME PAGE (round 30). The calibre link
            // is asked the same question for the same reason; the account is
            // re-read off the card, because a card that has come back since
            // the last visit may carry a login this launcher has never seen.
            let mut cal = calibre.borrow_mut();
            if cal.page.opened() {
                cal.ask(calibre::Job::Status);
            }
            let mut sy = sync.borrow_mut();
            sy.reload();
            ui.set_screen("share".into());
            publish_share_page(&ui, &sh.page, &cal.page, &sy);
        });
    }

    {
        let sharer = wifi_sharer.clone();
        let calibre = calibre_link.clone();
        let sync = syncer.clone();
        let weak = ui.as_weak();
        ui.on_share_toggled(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut sh = sharer.borrow_mut();
            // WHICH WAY THE SWITCH WENT IS NOT THE .SLINT'S TO SAY. CheckRow
            // flips its own box on a press, so a press arriving from a frame
            // one poll out of date would ask for the opposite of what is
            // wanted. The state machine is asked instead, which is the same
            // rule the two actions on the Connect to computer page keep.
            let job = if sh.page.serving() { share::Job::Stop } else { share::Job::Start };
            let allowed =
                if job == share::Job::Stop { sh.page.can_stop() } else { sh.page.can_start() };
            // THE OTHER SWITCH STOPS SAYING WHATEVER IT WAS SAYING. One band
            // at the foot, two helpers behind it: clearing the other one here
            // is what makes "the last press wins" true rather than a ranking
            // this page would have to keep getting right.
            let mut cal = calibre.borrow_mut();
            cal.page.notice.clear();
            cal.page.line.clear();
            if !allowed {
                say!(
                    "libra2-launcher2: share: the switch was pressed from {:?}, so nothing runs",
                    sh.page.stage
                );
                // Published anyway, which puts the box back where the state
                // machine says it is: a press that ran nothing must not leave
                // a ticked box over a server that was never started.
                publish_share_page(&ui, &sh.page, &cal.page, &sync.borrow());
                return;
            }
            sh.ask(job);
            publish_share_page(&ui, &sh.page, &cal.page, &sync.borrow());
        });
    }

    // --- calibre wireless, the second switch on the same page (round 30) ------
    {
        let calibre = calibre_link.clone();
        let sharer = wifi_sharer.clone();
        let sync = syncer.clone();
        let weak = ui.as_weak();
        ui.on_share_calibre_toggled(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut cal = calibre.borrow_mut();
            let mut sh = sharer.borrow_mut();
            // The share's own note goes, for the reason given at the other
            // switch: one band, two helpers, the last press wins.
            sh.page.notice.clear();
            sh.page.line.clear();
            // WHICH WAY THE SWITCH WENT IS NOT THE .SLINT'S TO SAY, exactly as
            // it is not for the switch above it.
            let job =
                if cal.page.connected() { calibre::Job::Stop } else { calibre::Job::Start };
            let allowed = if job == calibre::Job::Stop {
                cal.page.can_stop()
            } else {
                cal.page.can_start()
            };
            if !allowed {
                say!(
                    "libra2-launcher2: calibre: the switch was pressed from {:?}, so nothing \
                     runs",
                    cal.page.stage
                );
                publish_share_page(&ui, &sh.page, &cal.page, &sync.borrow());
                return;
            }
            cal.ask(job);
            publish_share_page(&ui, &sh.page, &cal.page, &sync.borrow());
        });
    }

    // --- reading progress sync (round 30) -------------------------------------
    //
    // Six taps: the row that opens the page, three rows that raise the board,
    // Register, Log in and the switch. Nothing here speaks HTTP: every one of
    // them either edits a file on the card or starts /usr/sbin/libra2-sync.

    {
        let sync = syncer.clone();
        let weak = ui.as_weak();
        ui.on_sync_open(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut sy = sync.borrow_mut();
            // The card is asked about on every visit, `libra2-launcher/src/opds.rs`'s rule:
            // a device booted with no card in it would otherwise offer an
            // empty account for the rest of the session.
            sy.reload();
            sy.notice.clear();
            sy.editing = None;
            ui.set_screen("sync".into());
            publish_sync(&ui, &sy);
        });
    }

    {
        let sync = syncer.clone();
        let board = board.clone();
        let kb = kb.clone();
        let inhibit = inhibit.clone();
        let weak = ui.as_weak();
        ui.on_sync_row(move |which| {
            let Some(ui) = weak.upgrade() else { return };
            let Some(field) = kosync::Field::parse(&which) else {
                say!("libra2-launcher2: sync: {which:?} is not a field on this page");
                return;
            };
            let mut sy = sync.borrow_mut();
            sy.notice.clear();
            sy.editing = Some(field);
            // The board, raised the way round 29's ask raises it: a keyboard of
            // its own with its own commit word, published, and the input
            // inhibition window armed so the tap that opened the sheet cannot
            // fall through onto a key.
            let mut k = kb.borrow_mut();
            *k = keyboard::Keyboard::new(kosync::COMMIT_WORD);
            ui.set_commit_label(kosync::COMMIT_WORD.into());
            publish_keyboard(&ui, &board, &k);
            drop(k);
            ui.set_sync_ask_title(field.title().into());
            ui.set_sync_ask_notice("".into());
            ui.set_sync_ask_text(field.opens_with(&sy.account).into());
            board.highlight(board::CLEAR);
            ui.set_sync_ask_open(true);
            publish_sync(&ui, &sy);
            inhibit.borrow_mut().arm(Instant::now());
        });
    }

    {
        let sync = syncer.clone();
        let board = board.clone();
        let kb = kb.clone();
        let weak = ui.as_weak();
        ui.on_sync_ask_cancelled(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut sy = sync.borrow_mut();
            sy.editing = None;
            close_keyboard(&ui, &board);
            *kb.borrow_mut() = keyboard::Keyboard::new(RENAME_COMMIT);
            ui.set_commit_label(RENAME_COMMIT.into());
            publish_sync(&ui, &sy);
        });
    }

    {
        let sync = syncer.clone();
        let board = board.clone();
        let kb = kb.clone();
        let weak = ui.as_weak();
        ui.on_sync_ask_committed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let typed = ui.get_sync_ask_text().to_string();
            let mut sy = sync.borrow_mut();
            let Some(field) = sy.editing.take() else { return };
            close_keyboard(&ui, &board);
            *kb.borrow_mut() = keyboard::Keyboard::new(RENAME_COMMIT);
            ui.set_commit_label(RENAME_COMMIT.into());
            match field {
                kosync::Field::Server => {
                    let server = kosync::tidy_server(&typed);
                    if server != sy.account.server {
                        // A DIFFERENT SERVER IS A DIFFERENT ACCOUNT, so the key
                        // goes with it. Leaving it would have this device
                        // pushing a key from one server at another and reading
                        // the refusal as a wrong password.
                        sy.account.server = server;
                        sy.account.userkey.clear();
                        sy.account.on = false;
                        sy.pending_key.clear();
                    }
                    sy.save();
                }
                kosync::Field::Username => {
                    let name = typed.trim().to_string();
                    if name != sy.account.username {
                        // And a different user name is a different account for
                        // the same reason.
                        sy.account.username = name;
                        sy.account.userkey.clear();
                        sy.account.on = false;
                        sy.pending_key.clear();
                    }
                    sy.save();
                }
                kosync::Field::Password => {
                    // THE PASSWORD ITSELF GOES NO FURTHER THAN THIS LINE. What
                    // is kept is its MD5, which is what the protocol sends as
                    // x-auth-key, and it is held in memory until a server has
                    // accepted it (libra2-ui/src/kosync.rs).
                    if typed.is_empty() {
                        sy.pending_key.clear();
                    } else {
                        sy.pending_key = md5::hex(typed.as_bytes());
                    }
                    sy.notice = "Now press Log in, or Register if this account is new."
                        .to_string();
                }
            }
            publish_sync(&ui, &sy);
        });
    }

    {
        let sync = syncer.clone();
        let weak = ui.as_weak();
        ui.on_sync_login(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut sy = sync.borrow_mut();
            if sy.child.is_some() {
                return;
            }
            // The same row is Log out once somebody is logged in, which is
            // what `kosync::LOGOUT_WORD` on it says.
            if sy.account.logged_in() {
                sy.account.userkey.clear();
                sy.account.on = false;
                sy.pending_key.clear();
                sy.save();
                sy.notice = kosync::LOGGED_OUT.to_string();
                publish_sync(&ui, &sy);
                return;
            }
            let candidate = sy.candidate();
            if candidate.username.is_empty() || candidate.userkey.is_empty() {
                sy.notice = kosync::HALF_AN_ACCOUNT.to_string();
                publish_sync(&ui, &sy);
                return;
            }
            sy.start(kosync::Job::Auth, Vec::new());
            publish_sync(&ui, &sy);
        });
    }

    {
        let sync = syncer.clone();
        let weak = ui.as_weak();
        ui.on_sync_register(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut sy = sync.borrow_mut();
            if sy.child.is_some() {
                return;
            }
            let candidate = sy.candidate();
            if candidate.username.is_empty() || candidate.userkey.is_empty() {
                sy.notice = kosync::HALF_AN_ACCOUNT.to_string();
                publish_sync(&ui, &sy);
                return;
            }
            // The body is composed here and handed over as a file, for the
            // reason libra2-ui/src/kosync.rs gives: a user name is somebody's own text
            // and quoting it into a shell would be the kind of thing that
            // works until one of them has an apostrophe in it.
            let dir = kosync::scratch_dir();
            if let Err(e) = std::fs::create_dir_all(&dir) {
                say!("libra2-launcher2: sync: cannot make {}: {e}", dir.display());
                sy.notice = "This device has nowhere to work just now.".to_string();
                publish_sync(&ui, &sy);
                return;
            }
            let body = dir.join("register.json");
            if let Err(e) = std::fs::write(
                &body,
                kosync::register_body(&candidate.username, &candidate.userkey).as_bytes(),
            ) {
                say!("libra2-launcher2: sync: cannot write {}: {e}", body.display());
                sy.notice = "This device has nowhere to work just now.".to_string();
                publish_sync(&ui, &sy);
                return;
            }
            sy.start(kosync::Job::Register, vec![body.to_string_lossy().to_string()]);
            publish_sync(&ui, &sy);
        });
    }

    {
        let sync = syncer.clone();
        let weak = ui.as_weak();
        ui.on_sync_toggled(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut sy = sync.borrow_mut();
            // DEVIATIONS 242: the switch takes a press with no account behind
            // it, and what happens is a sentence saying what is missing rather
            // than a control that ignores a finger.
            if !sy.account.logged_in() {
                sy.notice = kosync::NO_ACCOUNT.to_string();
                publish_sync(&ui, &sy);
                return;
            }
            sy.account.on = !sy.account.on;
            if sy.save() {
                sy.notice = if sy.account.on {
                    "Reading progress is shared from now on.".to_string()
                } else {
                    "Reading progress stays on this device.".to_string()
                };
            }
            publish_sync(&ui, &sy);
        });
    }

    // --- search, from the reader's side ---------------------------------------
    //
    // Three taps: the magnifier, a keystroke, and a row. The first builds the
    // index and raises the board; the second re-runs the match; the third does
    // whatever the thing that was found does, which is three different things.

    {
        let finder = finder.clone();
        let apps = apps.clone();
        let board = board.clone();
        let kb = kb.clone();
        let inhibit = inhibit.clone();
        let weak = ui.as_weak();
        ui.on_search_open(move || {
            let Some(ui) = weak.upgrade() else { return };
            // The top bar is on the search page too, so the magnifier can be
            // tapped from it. Rebuilding the index would be work for nothing
            // and rewriting `search-from` would make back a loop back to here.
            if ui.get_screen() == "search" {
                return;
            }
            // The card's own root, not a screen's idea of where it is:
            // Manage books has no path of its own since round 26 and Search
            // has always walked the whole card.
            let mounted = card_is_mounted();
            raise_search(
                &ui,
                &board,
                &mut kb.borrow_mut(),
                &mut finder.borrow_mut(),
                &apps.borrow(),
                std::path::Path::new(sysfs::BOOKS_MOUNT),
                mounted,
            );
            inhibit.borrow_mut().arm(Instant::now());
        });
    }

    // One keystroke, one search. No debounce and no timer: what a debounce
    // would save is a string comparison over a few hundred names, and what it
    // would cost is a list that lags the letters on a panel where every letter
    // is already a repaint.
    {
        let finder = finder.clone();
        let weak = ui.as_weak();
        ui.on_search_edited(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut f = finder.borrow_mut();
            f.typed(&ui.get_search_query());
            search::publish(&ui, &f);
        });
    }

    // THE COMMIT KEY, and it is the one thing on this page that reads the card
    // (round 55). It starts the sweep and puts the sentence on the glass; the
    // loop does the work, a slice of books at a time, which is
    // `libra2-reader/src/app.rs`'s own arrangement for the in-book search and its own
    // reason: this is a single threaded program and a finger has to stay
    // answerable while a hundred files are read.
    {
        let finder = finder.clone();
        let weak = ui.as_weak();
        ui.on_search_committed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut f = finder.borrow_mut();
            f.typed(&ui.get_search_query());
            f.look();
            search::publish(&ui, &f);
        });
    }

    // A row. THREE THINGS CAN BE FOUND and each one is opened the way that
    // thing is opened anywhere else on this device: a book through the app
    // that claims its extension, which is My Library's own route and its own
    // refusal; an app by name rather than by index, because the list is
    // rescanned every time one exits; a setting by walking to its page.
    {
        let finder = finder.clone();
        let apps = apps.clone();
        let pending = pending.clone();
        let board = board.clone();
        let kb = kb.clone();
        let inhibit = inhibit.clone();
        let weak = ui.as_weak();
        ui.on_search_picked(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut f = finder.borrow_mut();
            let Some(target) = f.picked(i.max(0) as usize).cloned() else { return };
            // ROUND 55: A BOOK FOUND BY ITS WORDS IS A BOOK, opened at a
            // place. The two rows differ in one string and in nothing else -
            // the same claimant, the same launch and the same refusal - so the
            // place is taken off here and the arm below is round 9b's own.
            let mut at = String::new();
            let target = match target {
                search::Target::BookAt(path, position) => {
                    at = position;
                    search::Target::Book(path)
                }
                other => other,
            };
            match target {
                search::Target::Book(path) => {
                    // The card may have changed since this results page opened.
                    if !path.is_file() {
                        f.fault = "That book is no longer on the card. Search again to refresh the results.".into();
                        search::publish(&ui, &f);
                        return;
                    }
                    let installed = apps.borrow();
                    let ext = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    match installed.iter().position(|a| a.claims(&ext)) {
                        Some(which) => {
                            close_search(&ui, &board, &mut kb.borrow_mut());
                            inhibit.borrow_mut().clear();
                            ui.set_screen(ui.get_search_from());
                            // Search searches the library's own index, so what
                            // it can offer is what the walk found (round 49).
                            let kind = Some(open_kind(openkind::Origin::Library, &path));
                            *pending.borrow_mut() = Some(Launch {
                                app: which,
                                file: Some(path),
                                // ROUND 55: empty for a book found by its
                                // name, and the word's own position for one
                                // found by its words.
                                to: at,
                                from: ui.get_screen().to_string(),
                                kind,
                                wake: false,
                            });
                        }
                        None => {
                            // The page stays up with the typing still in it,
                            // which is the rule every refusal in this UI keeps:
                            // the reader is one row away from something that
                            // does open.
                            f.fault = "Nothing installed can open that file.".into();
                            search::publish(&ui, &f);
                            say!(
                                "libra2-launcher2: search: nothing claims {:?}",
                                path.display()
                            );
                        }
                    }
                }
                search::Target::App(name) => {
                    let installed = apps.borrow();
                    match installed.iter().position(|a| a.name == name) {
                        Some(which) => {
                            close_search(&ui, &board, &mut kb.borrow_mut());
                            inhibit.borrow_mut().clear();
                            ui.set_screen(ui.get_search_from());
                            *pending.borrow_mut() = Some(Launch {
                                app: which,
                                file: None,
                                to: String::new(),
                                from: ui.get_screen().to_string(),
                                kind: None,
                                wake: false,
                            });
                        }
                        None => say!(
                            "libra2-launcher2: search: {name:?} is not installed any more"
                        ),
                    }
                }
                search::Target::Setting(screen) => {
                    close_search(&ui, &board, &mut kb.borrow_mut());
                    inhibit.borrow_mut().clear();
                    search::open_setting(&ui, screen);
                }
                // A place in a book became a book a dozen lines up, so this
                // arm cannot be reached. It is written out rather than left to
                // a wildcard, because a wildcard here would silently swallow
                // whatever a later round adds to that list, and it SAYS SO
                // rather than panicking, because a tap that opened nothing is
                // not a reason to take a reader's launcher down.
                search::Target::BookAt(path, _) => say!(
                    "libra2-launcher2: search: {} reached the launch as a place rather than                      as a book, which cannot be right",
                    path.display()
                ),
            }
        });
    }

    // --- the clock, from the reader's side -----------------------------------
    //
    // Six taps: open the zone list, walk it, choose a zone, flip the 12/24
    // switch, step a field on the Set page, and commit it. Only the last one
    // runs anything at all.

    // The Time zone row. Rust rather than `navigate`, because opening the list
    // means opening it WHERE THE READER ALREADY IS - their own region, on the
    // page their own zone is on - and that is a search through the table.
    {
        let timepiece = timepiece.clone();
        let weak = ui.as_weak();
        ui.on_time_open_zones(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut c = timepiece.borrow_mut();
            c.page.open_zones();
            ui.set_screen("time-zone".into());
            publish_time(&ui, &c, built);
        });
    }

    // --- the first run (round 53, item 4) -------------------------------------
    //
    // Skip and Next are one callback each, the bar's two words; Back on a page
    // the sequence is walking comes here through app.slint's page-back; and
    // Home and appearance's Set up again starts it over.
    {
        let weak = ui.as_weak();
        let home = home.clone();
        let store = store.clone();
        let setup = setup.clone();
        let timepiece = timepiece.clone();
        ui.on_setup_left_pressed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let step = setup.borrow().step;
            match step {
                None => {}
                Some(0) => setup_end(&ui, &home, &store, &setup, "skipped from the first page"),
                Some(s) if s + 1 >= SETUP_STEPS.len() => {
                    setup_end(&ui, &home, &store, &setup, "the last page was skipped")
                }
                Some(s) => {
                    setup.borrow_mut().step = Some(s + 1);
                    setup_show(&ui, &timepiece, built, s + 1);
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let home = home.clone();
        let store = store.clone();
        let setup = setup.clone();
        let timepiece = timepiece.clone();
        ui.on_setup_right_pressed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let step = setup.borrow().step;
            match step {
                None => {}
                Some(s) if s + 1 >= SETUP_STEPS.len() => {
                    setup_end(&ui, &home, &store, &setup, "walked to the end")
                }
                Some(s) => {
                    setup.borrow_mut().step = Some(s + 1);
                    setup_show(&ui, &timepiece, built, s + 1);
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let setup = setup.clone();
        let timepiece = timepiece.clone();
        ui.on_setup_back(move || {
            let Some(ui) = weak.upgrade() else { return };
            let step = setup.borrow().step;
            if let Some(s) = step.filter(|s| *s > 0) {
                setup.borrow_mut().step = Some(s - 1);
                setup_show(&ui, &timepiece, built, s - 1);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let setup = setup.clone();
        let timepiece = timepiece.clone();
        ui.on_setup_again(move || {
            let Some(ui) = weak.upgrade() else { return };
            setup.borrow_mut().step = Some(0);
            setup_show(&ui, &timepiece, built, 0);
        });
    }

    // The Set the time page. It opens on the clock when the clock can be
    // trusted and on the day this image was made when it cannot, which is the
    // earliest day this device can honestly be having: see clock::Set.
    {
        let timepiece = timepiece.clone();
        let weak = ui.as_weak();
        ui.on_time_open_set(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut c = timepiece.borrow_mut();
            let now = now_seconds();
            let from = if clock::trusted(now, built) {
                c.page.local(now)
            } else {
                let stamp = built.unwrap_or(0);
                stamp + i64::from(c.page.offset(stamp))
            };
            c.page.set = clock::Set::from(from);
            c.page.notice.clear();
            ui.set_screen("time-set".into());
            publish_time(&ui, &c, built);
        });
    }

    // 12 or 24 hours. It changes nothing but what is drawn, and it is saved at
    // once: a switch that forgot itself on the next boot would be a switch
    // that did not work.
    {
        let timepiece = timepiece.clone();
        let store = store.clone();
        let home = home.clone();
        let weak = ui.as_weak();
        ui.on_time_24_toggled(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut c = timepiece.borrow_mut();
            c.page.twenty_four = ui.get_time_24();
            home.borrow_mut().twenty_four = c.page.twenty_four;
            store.save(&home.borrow());
            publish_time(&ui, &c, built);
        });
    }

    // A row on the zone list. A region opens; a city is a choice, and a choice
    // is saved and walks back to the page that asked for it.
    {
        let timepiece = timepiece.clone();
        let store = store.clone();
        let home = home.clone();
        let weak = ui.as_weak();
        ui.on_zone_picked(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut c = timepiece.borrow_mut();
            if c.page.picked(i.max(0) as usize) {
                home.borrow_mut().zone = c.page.chosen.clone();
                store.save(&home.borrow());
                say!("libra2-launcher2: clock: the zone is now {}", c.page.chosen);
                ui.set_screen("time".into());
            }
            publish_time(&ui, &c, built);
        });
    }

    {
        let timepiece = timepiece.clone();
        let weak = ui.as_weak();
        ui.on_zone_turned(move |page| {
            let Some(ui) = weak.upgrade() else { return };
            let mut c = timepiece.borrow_mut();
            c.page.go_to(page.max(0) as usize);
            publish_time(&ui, &c, built);
        });
    }

    // Back out of a region into the regions, and off the page from there.
    {
        let timepiece = timepiece.clone();
        let weak = ui.as_weak();
        let setup = setup.clone();
        ui.on_zone_back(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut c = timepiece.borrow_mut();
            if !c.page.back() {
                // Walking the first run, the zone page's Back is the step
                // before it (round 53, item 4); on any other day it is the
                // Date and time page.
                let step = setup.borrow().step;
                if let Some(s) = step.filter(|s| *s > 0) {
                    publish_time(&ui, &c, built);
                    drop(c);
                    setup.borrow_mut().step = Some(s - 1);
                    setup_show(&ui, &timepiece, built, s - 1);
                    return;
                }
                ui.set_screen("time".into());
            }
            publish_time(&ui, &c, built);
        });
    }

    {
        let timepiece = timepiece.clone();
        let weak = ui.as_weak();
        ui.on_time_stepped(move |which, by| {
            let Some(ui) = weak.upgrade() else { return };
            let mut c = timepiece.borrow_mut();
            let by = i64::from(by.clamp(-1, 1));
            match which.as_str() {
                "day" => c.page.set.step_day(by),
                "hour" => c.page.set.step_hour(by),
                "minute" => c.page.set.step_minute(by),
                other => say!("libra2-launcher2: clock: {other:?} is not a field"),
            }
            publish_time(&ui, &c, built);
        });
    }

    // Set. Two programs, and the second one is started by the loop when the
    // first has finished: see Clock::reap.
    {
        let timepiece = timepiece.clone();
        let weak = ui.as_weak();
        ui.on_time_set_commit(move || {
            let Some(ui) = weak.upgrade() else { return };
            let mut c = timepiece.borrow_mut();
            if c.page.setting() {
                // Already out. A second press is not queued: there is one time
                // to set and it is the one on the page.
                say!("libra2-launcher2: clock: a set is already out");
                return;
            }
            let now = now_seconds();
            let offset = c.page.offset(c.page.set.utc(c.page.offset(now)));
            let utc = c.page.set.utc(offset);
            c.start(clock::Job::SetTime(clock::date_argument(utc)));
            publish_time(&ui, &c, built);
        });
    }

    // --- the weather, from the reader's side ---------------------------------
    //
    // Four taps: open the place sheet, search what was typed, pick a result,
    // and switch the scale. The first three all end in a child process, which
    // is why none of them does the work here: see the Weather struct.

    // The place row on the Weather settings page. The same two things a rename
    // does, for the same two reasons: raise the sheet AND shut touch off for
    // 800 ms, because the panel takes a few hundred milliseconds to show the
    // sheet and a reader's next tap is aimed at what was on the glass when
    // they started moving.
    {
        let board = board.clone();
        let kb = kb.clone();
        let inhibit = inhibit.clone();
        let weak = ui.as_weak();
        ui.on_weather_ask_place(move || {
            let Some(ui) = weak.upgrade() else { return };
            // A fresh board, so a shift left locked by the last thing typed
            // does not capitalise the first letter of this one.
            let mut k = kb.borrow_mut();
            *k = keyboard::Keyboard::new(PLACE_COMMIT);
            ui.set_commit_label(PLACE_COMMIT.into());
            publish_keyboard(&ui, &board, &k);
            ui.set_place_text("".into());
            board.highlight(board::CLEAR);
            ui.set_place_open(true);
            inhibit.borrow_mut().arm(Instant::now());
        });
    }

    {
        let board = board.clone();
        let inhibit = inhibit.clone();
        let kb = kb.clone();
        let weak = ui.as_weak();
        ui.on_place_cancelled(move || {
            let Some(ui) = weak.upgrade() else { return };
            close_keyboard(&ui, &board);
            *kb.borrow_mut() = keyboard::Keyboard::new(RENAME_COMMIT);
            ui.set_commit_label(RENAME_COMMIT.into());
            publish_keyboard(&ui, &board, &kb.borrow());
            inhibit.borrow_mut().clear();
        });
    }

    // Committing, from the sheet's own button or from the commit key. One
    // path, exactly as the rename has one: the key emits Key::Return, the
    // focused TextInput raises `accepted`, and the sheet turns that into this.
    {
        let board = board.clone();
        let wx = wx.clone();
        let stats_now = stats_now.clone();
        let home = home.clone();
        let kb = kb.clone();
        let inhibit = inhibit.clone();
        let weak = ui.as_weak();
        ui.on_place_committed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let name = ui.get_place_text().to_string();
            let name = name.trim().to_string();
            close_keyboard(&ui, &board);
            *kb.borrow_mut() = keyboard::Keyboard::new(RENAME_COMMIT);
            ui.set_commit_label(RENAME_COMMIT.into());
            publish_keyboard(&ui, &board, &kb.borrow());
            inhibit.borrow_mut().clear();

            let mut w = wx.borrow_mut();
            // The old list goes before the new search starts, so a stale pick
            // list cannot be tapped while the next one is on its way.
            w.hits.clear();
            w.store.clear_geocoding();
            if name.is_empty() {
                w.notice = "Type the name of a town to search for it.".into();
            } else {
                w.search = w.spawn(&["geocode", &name]);
                w.notice = if w.search.is_some() {
                    format!("Looking for {name}.")
                } else {
                    "Nothing on this device can search for a place.".into()
                };
            }
            publish_weather(&ui, &w, &home.borrow(), built, &stats_now.borrow());
        });
    }

    // A row of the pick list. This is where a location becomes a preference:
    // it is written to the card immediately, because a reader who chose their
    // town and then flattened the battery should not have to choose it again.
    {
        let wx = wx.clone();
        let stats_now = stats_now.clone();
        let home = home.clone();
        let weak = ui.as_weak();
        let store = store.clone();
        ui.on_weather_picked(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            let mut w = wx.borrow_mut();
            let Some(hit) = w.hits.get(i.max(0) as usize).cloned() else {
                say!("libra2-launcher2: weather: no place at row {i}");
                return;
            };
            {
                let mut prefs = home.borrow_mut();
                prefs.place = Some(hit.place());
                store.save(&prefs);
            }
            say!(
                "libra2-launcher2: weather: {} at {}, {}",
                hit.name,
                weather::fmt_coord(hit.lat),
                weather::fmt_coord(hit.lon)
            );
            w.hits.clear();
            w.store.clear_geocoding();
            w.notice.clear();
            // And ask for a forecast now rather than at the crontab's
            // convenience. It signals when it has one, and the handler at the
            // foot of the loop re-reads.
            w.fetch = w.spawn(&["fetch"]);
            publish_weather(&ui, &w, &home.borrow(), built, &stats_now.borrow());
            ui.set_screen("weather".into());
        });
    }

    {
        let wx = wx.clone();
        let stats_now = stats_now.clone();
        let home = home.clone();
        let weak = ui.as_weak();
        let store = store.clone();
        ui.on_weather_units_toggled(move || {
            let Some(ui) = weak.upgrade() else { return };
            {
                let mut prefs = home.borrow_mut();
                prefs.units = prefs.units.other();
                store.save(&prefs);
            }
            // No refetch. The response is in Celsius either way and the scale
            // is arithmetic on this side, so switching it costs one repaint
            // and never a network round trip.
            publish_weather(&ui, &wx.borrow(), &home.borrow(), built, &stats_now.borrow());
        });
    }

    // Sleep and power off go through the loop, not the callback: see SysAction.
    let sys_action = Rc::new(RefCell::new(None::<SysAction>));
    {
        let sys_action = sys_action.clone();
        ui.on_sleep_now(move || *sys_action.borrow_mut() = Some(SysAction::Sleep));
    }
    {
        let sys_action = sys_action.clone();
        ui.on_power_off(move || *sys_action.borrow_mut() = Some(SysAction::PowerOff));
    }
    {
        let sys_action = sys_action.clone();
        ui.on_restart_now(move || *sys_action.borrow_mut() = Some(SysAction::Restart));
    }

    // The two timer rows. A pick writes the one line and starts the reload
    // inside the callback, which is the middle of a frame: the write is a
    // small file on the card and the reload is a fork that returns at once, so
    // neither holds the frame the way a scan or a module load would. The
    // ANSWER is picked up in the loop, where every other child's is.
    {
        let weak = ui.as_weak();
        let timers = timers.clone();
        ui.on_sleep_after_picked(move |word| {
            let Some(ui) = weak.upgrade() else { return };
            let mut t = timers.borrow_mut();
            t.pick(power::Row::Sleep, &word);
            power::publish_timers(&ui, &t.page);
        });
    }
    {
        let weak = ui.as_weak();
        let timers = timers.clone();
        ui.on_power_off_picked(move |word| {
            let Some(ui) = weak.upgrade() else { return };
            let mut t = timers.borrow_mut();
            t.pick(power::Row::PowerOff, &word);
            power::publish_timers(&ui, &t.page);
        });
    }

    // A full frame, rendered once and then blitted.
    //
    // NOT render_by_line, which is where this started: that path silently
    // skips every Path element - no warning at build or run time - so all the
    // icons drew as nothing. Proven by rendering three probe paths through
    // both routes and measuring the ink: 0 px by line, 1536/4356/528 px by
    // buffer. render() also hands back the region it actually touched, which
    // is the damage rect the EPDC wants anyway, so this is the better shape
    // for the panel as well as the only one that draws.
    let mut frame: Vec<Rgb565Pixel> = vec![Rgb565Pixel(0xffff); lw * lh];


    // Read once: they are fixed properties of the node, and copying them frees
    // the mapping below from borrowing `inputs` while poll() mutates it.
    let (ax_min, ax_max, ay_min, ay_max) =
        (inputs.x_min, inputs.x_max, inputs.y_min, inputs.y_max);
    say!(
        "libra2-launcher2: touch axes x {}..{} y {}..{}",
        ax_min, ax_max, ay_min, ay_max
    );
    // If EVIOCGABS failed, or this panel reports ABS_X/ABS_Y rather than the
    // multitouch axes, the ranges are all zero - and the normalisation below
    // would then map EVERY touch to one corner, silently. Say so instead.
    if ax_max <= ax_min || ay_max <= ay_min {
        say!(
            "libra2-launcher2: FATAL: touch reports no usable axis range \
             (x {ax_min}..{ax_max}, y {ay_min}..{ay_max}). Every tap would \
             land in one corner. Refusing to run blind."
        );
        return Err("touch device exposes no ABS_MT_POSITION range".into());
    }

    // Which minute the clock was last drawn in. Seeded from the clock rather
    // than from zero, so the first pass does not republish for nothing.
    let mut last_minute = now_seconds().div_euclid(60);

    // What screen the reader was on last time round. A change here is the
    // signal that volatile values should be re-read: see publish_volatile for
    // why that is the whole refresh policy and why there is no clock timer.
    let mut last_nav = (ui.get_screen(), ui.get_open_card());
    let mut last_apps_layout = None;

    // Whether the gesture currently in progress was let through the inhibition
    // window. A press and its release have to be treated as one thing, or
    // Slint is handed half a gesture.
    let mut gesture_admitted = true;

    // When the finger that is down went down, so a hold can be told from a tap
    // (round 21). `held` is what a Slint callback reads; this is what stamps
    // it, and it is a plain local because the loop is the only thing that
    // touches either.
    let mut pressed_at: Option<Instant> = None;
    // Where the finger went down, in the panel's own coordinates, so that the
    // release can ask whether the gesture between them was a page swipe
    // (round 26). It is the only thing in this loop that has both ends of a
    // gesture: Slint is handed a press and a release and has no ruler between
    // them, exactly as it has no clock for the long press above.
    let mut down_at: Option<(i32, i32)> = None;
    // AND WHETHER IT WENT DOWN ON THE PAGING BAR (round 36). A drag on the
    // thumb travels much further than a swipe does, so a gesture that started
    // in the bar's own column belongs to the bar: paging on the swipe as well
    // would turn two pages, and dispatching the release off the panel would
    // take the finger's lift away from the bar and leave it mid-drag.
    let mut down_on_bar = false;

    // THE ORIENTATION THE DEVICE IS ALREADY BEING HELD IN.
    //
    // Read at startup and not only on the signal, for the reason docs/apps.md
    // gives the low-battery file: libra2-orientd starts before this process
    // and will have decided while the splash was up, so a launcher that waited
    // for a signal would draw its first frame the wrong way round and stay
    // there until the reader moved. This is before the loop and before the
    // first blit, so the resize costs nothing: no frame has been drawn yet.
    if auto_rotate.get() {
        if let Some(o) = published_orientation() {
            follow_orientation(
                &ui,
                &mut framebuffer,
                &window,
                &mut frame,
                &mut lw,
                &mut lh,
                o,
            );
        }
    }

    // WHERE LIBRA2-POWERD AND PM PUBLISH. Read once, so the launcher cannot be
    // looking at two directories over its lifetime, and held for the loop
    // because both of the files under it are read on a signal.
    let run_dir = power::run_dir();

    // The launcher's side of one sleep cycle: which screen to put back when the
    // device wakes, and whether the face ever went up. Empty until pm asks for
    // the card, or until a sleep this launcher started ends without one.
    let mut sleep_cycle = power::Cycle::new();
    // ROUND 14L ITEM 1: a sleep this launcher started itself, between the park
    // that asked for it and the face that answers it. While this is holding,
    // the only frame this launcher may draw is the face, so it draws none.
    let mut sleep_coming = power::Coming::new();
    // AND THE CHILDREN THAT BOUND IT. `pm suspend` is spawned at the park and
    // reaped by the loop on the pass it ends: while one is running the hold
    // above stands, and a pm that ended without ever asking for the face is a
    // sleep that never happened and a panel a parked reader is still waiting
    // for (docs/power/sleep.md 17.5).
    //
    // A LIST RATHER THAN ONE, because two of them really can be up at once:
    // `restore_after` puts the radios and the USB gadget back AFTER it has
    // signalled the frame (round 14k item 1), so a reader who presses the key
    // again a second after the page comes back starts a second `pm` while the
    // first is still tidying up. One cell would have dropped the first Child
    // on the floor, and a dropped Child is a zombie for the life of this
    // process. The hold is bounded by the LAST of them for the same reason it
    // is bounded by pm at all: the face may still be asked for by either.
    //
    // This is also the only thing in this loop that has ever reaped one. Until
    // round 14l the Child was dropped on the line it was spawned.
    let mut pm_runs: Vec<std::process::Child> = Vec::new();

    // THE ONE RESIDENT APP, and the two things the loop needs to know about
    // it: whether one is parked, and whether the sleep it parked for is the
    // sleep the device is now coming back from (docs/apps.md section 4a).
    let resident: RefCell<Option<Resident>> = RefCell::new(None);
    let resume_resident = Cell::new(false);
    // ROUND 14K ITEM 2: this pass, and the next one, must not paint, because
    // the frame the wake owes is the parked reader's page and the sleeping
    // face is what stands on the glass until it arrives. Raised by the resume
    // branch at the foot of the loop, read by the top of the pass after it,
    // and cleared by that same pass at the launch site whether or not a launch
    // happens.
    let waking_into_the_book = Cell::new(false);
    // ROUND 14K ITEM 4: when the wake's frame went down, whichever of the two
    // routes drew it. `refresh::WAKE_FOLD` is how long after it a SIGUSR1 is
    // folded into it rather than given a repaint of its own, and this is also
    // the launcher-side number the bench subtracts pm's `awake_at` from.
    let wake_frame_at: Cell<Option<Instant>> = Cell::new(None);
    // ROUND 14M: when a return from an app last painted the landing screen,
    // and the words for the log. An app hands the panel back with a SIGUSR1 of
    // its own, and the launch site has already painted the screen it lands
    // on by the time the flag is read; `refresh::RETURN_FOLD` is how long
    // after that frame the signal is folded into it rather than given a
    // second whole-panel flash. This is the one update a return gets.
    let return_frame_at: Cell<Option<Instant>> = Cell::new(None);
    let return_words: RefCell<String> = RefCell::new(String::new());
    // When the memory floor was last measured. Once a second and not once a
    // pass: this loop wakes four times a second and /proc/meminfo is a file
    // the kernel composes on every read.
    let mut floor_checked = Instant::now();
    // ROUND 38 ITEM 2: when the pre-open last looked, and which book it last
    // STARTED a reader on.
    //
    // The book is remembered so that a reader which will not stay up costs one
    // start per book rather than a start a second for ever: the same book is
    // not tried twice, and a different current read clears the mark. It is
    // also what makes the second half of the item true - "after a book is
    // closed for another" - because a book closed for another moves Home's row
    // and the row is where this reads the current read from.
    let mut pre_open_looked = Instant::now();
    let mut pre_opened: Option<PathBuf> = None;
    // AND THE BOOK A REAPED READER HAS ALREADY BOUGHT A SECOND START FOR
    // (round 68d item 5).
    //
    // A resident that ends by some other hand - a SIGTERM from a shell, which
    // is how the bench cleared a share on 7 September 2026 - is a reader that
    // was perfectly well and was stopped, so the pre-open is owed another go
    // at it. That is what item 5 asks for. What it must not become is the
    // thing `panel::PreOpen::AlreadyTried` exists to prevent: a reader that
    // will not stay up, started once a second for ever.
    //
    // So the mark is spent ONCE PER BOOK. A book whose reader has been reaped
    // gets one more start; if that one goes too, `pre_opened` stands and the
    // look says "a reader has already been started on it" until the current
    // read changes. Two starts a book, and never a third.
    let mut reaped_book: Option<PathBuf> = None;
    // AND THE LAST ANSWER SAID OUT LOUD, so a refusal is one line and not one
    // line a second.
    let mut pre_open_said: Option<panel::PreOpen> = None;
    let mut pre_open_held_for_card = false;

    // ROUND 14O PART B: THE SLEEPING FACE, MADE BEFORE ANYBODY PRESSES
    // ANYTHING.
    //
    // Kept across sleeps and rebuilt when what it is made of moves: the book,
    // the percentage, the covers switch, the gauge, the card and the panel
    // geometry, which is the whole of `face::Recipe`. Empty until the first
    // look, which is the first seconds after a boot: a press in that window
    // composes at the press, exactly as every press did before this round.
    let mut ready_face: Option<ReadyFace> = None;
    let mut face_looked = Instant::now();
    let mut sleep_art = sleepart::Worker::new();
    let mut sleep_art_checked = Instant::now();
    // WHICH SCREEN THE PIXELS IN `frame` WERE RENDERED FROM.
    //
    // The wake's frame is a blit rather than a render (round 14o part B), and
    // the one thing that has to be true for that is that the buffer really
    // holds a render of the screen the resume is going back to. Every render
    // in this file writes this down straight afterwards; nothing else may.
    let mut frame_screen = String::new();
    // AND THAT SAME SCREEN IN THE PANEL'S OWN LAYOUT (round 14p part A).
    //
    // Made at the sleep, when the picture in `frame` has just been covered by
    // the face and cannot change until the wake, and copied by the wake. That
    // is the whole of what the rotation and the format cost moving off the
    // press and onto a moment when nothing is waiting.
    //
    // ONLY EVER SET WHILE `frame_screen` NAMES SOMETHING, and dropped by every
    // render that replaces the buffer it was made from. 8.5 MB while it is
    // held, and it is held from the sleep to the wake and nowhere else.
    let mut screen_native: Option<fb::Native> = None;

    // WHAT THE PANEL CURRENTLY HOLDS, which is the only thing that can decide
    // whether the next paint has to flash. Empty until the first frame, which
    // is why the first frame flashes: the glass is carrying the splash.
    //
    // It is deliberately NOT `last_nav`. That answers what the reader has
    // navigated to and moves earlier in the pass, before the render; this
    // moves at the paint, which is the moment the glass changes. See
    // libra2-ui/src/refresh.rs.
    let mut screens = refresh::Tracker::new();
    let mut painted_dark = ui.global::<Appearance>().get_dark();

    // And whether a low-battery warning is outstanding. Read from the file
    // BEFORE the loop as well as on the signal, for the reason docs/apps.md
    // section 7 gives: powerd can reach the threshold before this process
    // exists, and a launcher that only listened would come up with a flat
    // battery and say nothing about it.
    let mut low_battery = power::Warning::new();
    let mut battery_checked = Instant::now();

    // From here on a SIGUSR1 means "the panel is not where you left it" or "pm
    // wants the sleep card", and a SIGUSR2 means "the low-battery file has
    // changed". Installed last, after every fallible bit of setup, so neither
    // handler can fire against a loop that is not running yet.
    let signal_wake = match idle::Wake::new() {
        Ok(wake) => Some(wake),
        Err(e) => {
            say!("libra2-launcher2: cannot open signal wake socket: {e}; keeping short waits");
            None
        }
    };
    install_panel_dirty_signal();
    install_low_battery_signal();

    // And the first read, after the handler rather than before it: a file
    // written in between is caught by the flag the handler sets, while a read
    // before the handler existed would have been a warning nothing could raise.
    read_low_battery(&ui, &mut low_battery, &run_dir);

    loop {
        if let Some(wake) = &signal_wake { wake.drain(); }
        slint::platform::update_timers_and_animations();

        // Raw touch -> the portrait UI's own coordinates.
        //
        // The axes are read off the node, normalised, scaled to the panel and
        // then turned by the same rotation that drives the blit, so a finger
        // and a pixel cannot disagree about where they are.
        let to_logical = |x: i32, y: i32| -> slint::LogicalPosition {
            let xr = (ax_max - ax_min).max(1) as f32;
            let yr = (ay_max - ay_min).max(1) as f32;
            let nx = ((x - ax_min) as f32 / xr).clamp(0.0, 1.0);
            let ny = ((y - ay_min) as f32 / yr).clamp(0.0, 1.0);
            let mut fx = (nx * (framebuffer.xres.saturating_sub(1)) as f32) as usize;
            let mut fy = (ny * (framebuffer.yres.saturating_sub(1)) as f32) as usize;
            // The touch frame is MIRRORED along X against the framebuffer's.
            // Measured, not assumed: a tap in the top-left corner reported
            // raw 72,83 on axes 0..1700,0..1300 and came out at 80,1608 when
            // it should have been 80,71 - the x was right and the y was the
            // full height minus itself. This is the same quirk the stock
            // pipeline carries as touch_mirrored_x (DEVIATIONS 5858).
            if TOUCH_MIRROR_X.with(|m| *m) {
                fx = framebuffer.xres.saturating_sub(1 + fx);
            }
            if TOUCH_MIRROR_Y.with(|m| *m) {
                fy = framebuffer.yres.saturating_sub(1 + fy);
            }
            let (lx, ly) = framebuffer.touch_to_logical(fx, fy);
            slint::LogicalPosition::new(lx as f32, ly as f32)
        };

        for ev in inputs.poll() {
            scan_activity = Instant::now();
            sleep_art.input();
            // THE TAB AND NOT THE WHOLE LIST (round 40d). The ring walks the
            // rows a reader is looking at: the apps on the current tab, in the
            // order the list shows them, so a key press moves it to the row
            // underneath rather than to an app on a tab that is not on the
            // glass. `focus` is an index into that, and the page follows it.
            let on_tab = apps::on_tab(&listings.borrow(), apps_tab.get());
            let n = on_tab.len();
            // THE PAGE KEYS ARE PHYSICAL AND THE PANEL TURNS UNDER THEM.
            //
            // Applied here, once, where the events come off the nodes, so
            // every arm below reads "the key at the top" rather than "F23".
            // Touch is already turned by the same rotation inside
            // to_logical, which is the pattern this follows.
            let ev = orient::through(ev, framebuffer.rotation);
            if libra_b_light::selected() {
                match &ev {
                    input::Event::PageUp { long: false } => say!("libra-b: page up"),
                    input::Event::PageDown { long: false } => say!("libra-b: page down"),
                    _ => {}
                }
            }
            match ev {
                // Short press moves the focus; the page keys are how this
                // device stays operable if the touchscreen ever stops
                // answering, which is a recovery path and not a nicety.
                //
                // THE FIRST PRESS SHOWS THE RING WHERE IT ALREADY IS, and
                // moves it from there (round 24). The ring used to be a
                // slightly heavier tile border, so a screen nobody had pressed
                // a key on was drawn with the first tile very faintly marked
                // and nobody could tell. It is a full inversion of the plate
                // now, which is stock's mark for a tile that has been pressed,
                // and a screen that came up with tile 0 permanently reversed
                // would read as stuck. So `focus-index` starts at -1 - no ring
                // at all - and the first key press publishes the focus the
                // launcher has been holding all along instead of moving it,
                // which is also the only way the ring can ever be seen on the
                // first tile.
                // THE PAGE KEYS MOVE THE CAROUSEL, on the layout that has one
                // (round 39). Before the two arms below, because those are the
                // My Apps focus ring and this is a different screen: the key
                // at the top asks for the book before, which is the same
                // direction a swipe to the right asks for.
                input::Event::PageUp { long: false }
                    if recents::takes_the_swipe(&ui) =>
                {
                    ui.invoke_carousel_stepped(-1);
                }
                input::Event::PageDown { long: false }
                    if recents::takes_the_swipe(&ui) =>
                {
                    ui.invoke_carousel_stepped(1);
                }
                input::Event::PageUp { long: false }
                    if ui.get_screen() == "apps" && ui.get_confirm_name().is_empty() && n > 0 => {
                    let mut f = focus.borrow_mut();
                    if ring.get() {
                        *f = if *f == 0 { n - 1 } else { *f - 1 };
                    } else {
                        // The list can have shrunk while the ring was down -
                        // an app is removed from the card and every exit
                        // rescans - so the focus this publishes is held inside
                        // the list it is about to be drawn against.
                        *f = (*f).min(n - 1);
                    }
                    let next = *f;
                    drop(f);
                    show_focus(next);
                }
                input::Event::PageDown { long: false }
                    if ui.get_screen() == "apps" && ui.get_confirm_name().is_empty() && n > 0 => {
                    let mut f = focus.borrow_mut();
                    if ring.get() {
                        *f = (*f + 1) % n;
                    } else {
                        *f = (*f).min(n - 1);
                    }
                    let next = *f;
                    drop(f);
                    show_focus(next);
                }
                // Held: launch what is focused. Two keys cannot both move and
                // select any other way.
                input::Event::PageUp { long: true } | input::Event::PageDown { long: true } => {
                    // MY APPS, not Home: Home is a dashboard of four fixed
                    // cells now and the focus ring belongs to the app grid.
                    // And never while the delete confirmation is up - the page
                    // keys are the recovery path for a dead touchscreen, not a
                    // way around a destructive dialog.
                    if ui.get_screen() == "apps"
                        && ui.get_confirm_name().is_empty()
                        && n > 0
                    {
                        // NO `apps-pressed-row` HERE, and it is not an
                        // omission: the focus ring and the press are the same
                        // mark since round 24, so the row this launches is
                        // already drawn with its plate inverted and has been
                        // since the key that moved the ring onto it.
                        let app = on_tab
                            .get(*focus.borrow())
                            .and_then(|m| grid.borrow().get(*m).copied());
                        if let Some(app) = app {
                            *pending.borrow_mut() = Some(Launch {
                                app,
                                file: None,
                                to: String::new(),
                                from: ui.get_screen().to_string(),
                                kind: None,
                                wake: false,
                            });
                        }
                    }
                }
                // BOTH PAGE BUTTONS, HELD TOGETHER: a picture of the glass
                // (round 20). `libra2-ui/src/input.rs` has the timing and swallows the
                // two presses that made it, so nothing turns under the shot.
                //
                // THE FRAME IS THE ONE THE PANEL IS CARRYING. This loop
                // renders at the foot of the pass, so `frame` here is the
                // render the last pass blitted and the glass is showing it -
                // which is what the reader was looking at when they asked.
                // Under `ReusedBuffer` it is the whole scene and not a damage
                // rectangle, so there is a picture to take at all.
                input::Event::Screenshot => {
                    let px = png::from_frame(frame.iter().map(|p| p.0), false);
                    // The page, so a directory of shots reads as a walk
                    // through the device rather than a list of times.
                    match png::save(&px, lw, lh, &ui.get_screen()) {
                        Ok(path) => {
                            say!("libra2-launcher2: screenshot: {}", path.display());
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            ui.set_launch_notice(format!("Screenshot saved as {name}").into());
                        }
                        Err(e) => {
                            say!("libra2-launcher2: screenshot: {e}");
                            // The band carries the half a reader can act on.
                            // Home and My Apps are the two screens that have
                            // one; everywhere else the flash is the whole of
                            // the acknowledgement, which is the reader's case
                            // as well.
                            ui.set_launch_notice(
                                match e {
                                    png::NotSaved::NoCard => {
                                        "The card is not here, so there is nowhere to put a \
                                         screenshot"
                                    }
                                    png::NotSaved::Failed(_) => "The screenshot was not saved",
                                }
                                .into(),
                            );
                        }
                    }
                    // THE ACKNOWLEDGEMENT, and it is the frame that was just
                    // saved rather than a new one: a GC16 full over the whole
                    // panel puts the same pixels down again, so the glass
                    // blinks once and nothing on it changes. It is the only
                    // signal a device with no shutter and no sound has. The
                    // notice above rides down with the next ordinary pass,
                    // which keeps the picture and the blink honest: what
                    // flashed is what was saved.
                    framebuffer.paint(
                        refresh::for_reason(refresh::Reason::ScreenChange),
                        |paint| {
                            paint.frame(&frame, lw);
                        },
                    );
                }
                input::Event::TouchDown { x, y } => {
                    // The inhibition window. A tap that arrives inside it is
                    // thrown away HERE, before Slint ever sees it, and the
                    // whole gesture goes with it: dispatching a release whose
                    // press was dropped would leave the scene holding a press
                    // that never happened.
                    gesture_admitted = inhibit.borrow().accepts(Instant::now());
                    if !gesture_admitted {
                        continue;
                    }
                    // WHEN THE FINGER WENT DOWN (round 21). Home's row tells a
                    // tap from a hold, and this is the only place that can
                    // measure it: the scene is handed a press and a release
                    // and has no clock between them.
                    pressed_at = Some(Instant::now());
                    held.set(false);
                    let position = to_logical(x, y);
                    down_at = Some((position.x as i32, position.y as i32));
                    down_on_bar =
                        press::on_paging_bar(position.x as i32, press::RAIL_CX_PX);
                    if TOUCH_DEBUG.with(|d| *d) {
                    ui.set_touch_debug(
                        format!(
                            "raw {},{}  axes {}..{},{}..{}  -> {:.0},{:.0}",
                            x, y, ax_min, ax_max, ay_min, ay_max, position.x, position.y
                        )
                        .into(),
                    );
                    ui.set_touch_x(position.x);
                    ui.set_touch_y(position.y);
                    }
                    window.dispatch_event(WindowEvent::PointerMoved { position });
                    window.dispatch_event(WindowEvent::PointerPressed {
                        position,
                        button: PointerEventButton::Left,
                    });
                }
                input::Event::TouchMove { x, y } => {
                    if !gesture_admitted {
                        continue;
                    }
                    window.dispatch_event(WindowEvent::PointerMoved { position: to_logical(x, y) });
                }
                input::Event::TouchUp { x, y } => {
                    if !gesture_admitted {
                        continue;
                    }
                    // STAMPED BEFORE THE RELEASE IS DISPATCHED, because Slint
                    // runs the callback inside that dispatch: a flag set
                    // afterwards would be read by the next press and not by
                    // this one. `input::LONG_PRESS_MS` is the reader's own
                    // figure, so a hold means the same length of time in a
                    // book and on Home.
                    held.set(
                        pressed_at
                            .take()
                            .is_some_and(|at| at.elapsed() >= press::LONG_PRESS),
                    );
                    let position = to_logical(x, y);

                    // A PAGE SWIPE, AND THEN IT IS NOT A TAP ON WHATEVER WAS
                    // UNDER THE FINGER (round 26).
                    //
                    // Slint fires `clicked` when a release lands inside the
                    // element the press did, and it measures no distance at
                    // all, so a finger dragged up a list would otherwise open
                    // the book it started on. The gesture is decided here,
                    // where both ends of it are known, and when it is a swipe
                    // the release is dispatched OFF THE PANEL: the scene gets
                    // its press back and nothing is clicked.
                    let from = down_at.take().filter(|_| !down_on_bar);
                    let to = (position.x as i32, position.y as i32);
                    // AND THE SAME GESTURE ACROSS THE PAGE (round 39), which
                    // is Home's carousel. Asked first because the two are
                    // exclusive by construction - `press::row_swipe` and
                    // `press::page_swipe` both refuse a finger that travelled
                    // further the other way - and because only one screen
                    // answers this one.
                    let row = from
                        .filter(|_| recents::takes_the_swipe(&ui))
                        .and_then(|f| press::row_swipe(f, to));
                    // ROUND 40d TOOK THE THIRD ANSWER AWAY. My Apps had rows
                    // of tiles that scrolled sideways on their own; it is a
                    // list in My Library's register now, so a finger going
                    // sideways over it means nothing and a finger going down
                    // it turns a page, which is the arm below.
                    let swipe = row.or_else(|| {
                        from.filter(|_| library::pages_by_swipe(&ui))
                            .and_then(|f| press::page_swipe(f, to))
                    });
                    if let Some(by) = swipe {
                        let away = OFF_PANEL;
                        window.dispatch_event(WindowEvent::PointerMoved { position: away });
                        window.dispatch_event(WindowEvent::PointerReleased {
                            position: away,
                            button: PointerEventButton::Left,
                        });
                        window.dispatch_event(WindowEvent::PointerExited);
                        if row.is_some() {
                            ui.invoke_carousel_stepped(by);
                        } else {
                            library::page_by_swipe(&ui, by);
                        }
                        continue;
                    }

                    window.dispatch_event(WindowEvent::PointerReleased {
                        position,
                        button: PointerEventButton::Left,
                    });
                    window.dispatch_event(WindowEvent::PointerExited);
                }
                _ => {}
            }
        }

        // The reader has navigated, so re-read what the device says about
        // itself and fold it into the frame that is about to be drawn anyway.
        // Doing it here rather than after the draw is what keeps this free:
        // the screen change and the fresh values land in one repaint.
        let nav = (ui.get_screen(), ui.get_open_card());
        if nav != last_nav {
            // The login page can be left by a route that knows nothing about
            // it: the navigation bar is over every screen, and it calls one
            // function that sets `screen` and nothing else. So the state goes
            // away here, where every departure is seen, rather than in each
            // route that might be the one somebody forgot. Same rule
            // close_keyboard keeps for the two sheets.
            // The search page has the same problem and the same answer: the
            // board it raised has to be put away by whatever route the reader
            // takes off the page, and the navigation bar knows nothing about
            // it. Seen here, where every departure is seen, rather than in
            // each route that might be the one somebody forgot.
            if nav.0 != "search" && last_nav.0 == "search" {
                close_search(&ui, &board, &mut kb.borrow_mut());
                inhibit.borrow_mut().clear();
            }
            // The Serial row goes back to its masked form here for the same
            // reason, and it is the same reason twice over: the navigation bar
            // sets the screen and knows nothing about the row, and the row
            // itself is torn down only if a frame is drawn between two visits
            // (DEVIATIONS 341's seventh judgement). Seen here, every departure
            // masks it, so every arrival is masked whatever route was taken.
            if sysfs::serial_page_left(&last_nav.0, &nav.0) {
                if let Some(glass) = serial.borrow_mut().as_mut() {
                    ui.set_serial(glass.left().into());
                }
            }
            if nav.0 != "wifi-login" && last_nav.0 == "wifi-login" {
                let mut r = radio.borrow_mut();
                if r.page.login.is_some() {
                    r.page.close_login();
                    close_wifi_login(&ui, &board, &mut kb.borrow_mut());
                    // close_wifi_login walks back to the list, and the reader
                    // asked for somewhere else.
                    ui.set_screen(nav.0.clone());
                    inhibit.borrow_mut().clear();
                    publish_wifi(&ui, &r);
                }
            }
            // The Wi-Fi panel, which until this round asked the radio nothing
            // at all when it came down. `status` first, always, because it is
            // what puts the connected network on the glass in this same frame;
            // then a scan, which takes WIFI_SCAN_SECONDS and fills the rest of
            // the list in a later pass. Radio::ask holds the second one until
            // the first is reaped, so this is one child at a time as it has
            // always been.
            //
            // The scan is asked for on what `status` last said, not on what
            // this status is about to say: with the radio off there is nothing
            // to sweep, and the switch's own callback asks for a status when
            // it is turned on.
            if wifi_panel_arrived(&last_nav.1, &nav.1) {
                let mut r = radio.borrow_mut();
                r.ask(wifi::Job::Status, None);
                if r.page.on() {
                    r.ask(wifi::Job::Scan, None);
                }
                publish_wifi(&ui, &r);
            }
            // Arriving at My Library re-reads the card, because the card can
            // have come and gone since the last listing was taken: it can go to
            // a computer from Settings and come back on its own when the
            // computer ejects it (docs/apps.md section 15), and libra2-usb's
            // watcher tells nobody. The page's own empty state promises the
            // listing "comes back on its own the moment it does", and this is
            // the moment that keeps that promise. One readdir on arrival, and
            // only when the reader is looking at it.
            // The Bluetooth page's scan loop, started and stopped at the two
            // edges. Arriving throws away what the last visit found - the room
            // may be a different room - and asks `status` first, because what
            // the loop does next depends on whether the radio is actually up.
            let bt_panel_arrived = last_nav.1 != "bt" && nav.1 == "bt";
            let bt_was_visible = last_nav.0 == "bluetooth" || last_nav.1 == "bt";
            let bt_visible = nav.0 == "bluetooth" || nav.1 == "bt";
            if bluetooth_arrived(&last_nav.0, &nav.0)
                || (bt_panel_arrived && nav.0 != "bluetooth")
                || (bt_was_visible && !bt_visible)
            {
                let mut b = bluetooth.borrow_mut();
                if bluetooth_arrived(&last_nav.0, &nav.0) {
                    b.page.opened();
                    b.poke();
                } else if bt_visible {
                    b.page.panel_opened();
                    b.poke();
                } else {
                    b.page.left();
                }
                bt::publish(&ui, &b.page);
            }
            if library_arrived(&last_nav.0, &nav.0) {
                let data = face::dir(card_is_mounted());
                let mut s = shelf.borrow_mut();
                s.notice.clear();
                s.menu = Menu::None;
                // ROUND 38 ITEM 4: MY LIBRARY OPENS FROM MEMORY. The index has
                // been in memory since round 23 and the walk that used to
                // happen here was asking whether the card had books it does
                // not know about, which `library::on_open` answers off a
                // stamp. A second open with nothing moved is a publish and
                // nothing else.
                s.opened(Some(&data));
                drop(s);
                publish_shelf(&ui, &mut shelf.borrow_mut());
            }
            if manage_arrived(&last_nav.0, &nav.0) {
                // FILLED FROM THE SHELF, which is the whole of round 26's
                // change to this screen: the books here are My Library's own
                // books in My Library's own sort, and there is one walk of the
                // card behind both.
                let mut lib = manage.borrow_mut();
                let was = lib.mounted;
                {
                    let s = shelf.borrow();
                    lib.fill(&s.books, s.sort);
                }
                if was != lib.mounted {
                    lib.notice.clear();
                    lib.pending_delete = None;
                }
                ui.set_manage_page(0);
                publish_manage(&ui, &lib, &apps.borrow());
            }
            // A refusal is about the tap that was just made, so it goes when
            // the reader goes. Seen here, where every departure is seen, rather
            // than in each route that might be the one somebody forgot - which
            // is the rule the search board and the Serial row already keep.
            if !ui.get_launch_notice().is_empty() {
                ui.set_launch_notice("".into());
            }
            last_nav = nav;
            publish_volatile(&ui);
            // And the clock with them: a navigation is a repaint that is
            // already being paid for, and the Date and time page has to open
            // on the time it is now rather than the time the last pass left.
            publish_time(&ui, &timepiece.borrow(), built);
        }

        // THE LIBRARY SCAN, one unit of work a pass and never more (round 23).
        //
        // Reading a book's metadata is a few kilobytes off the card and some
        // string handling; making a cover is a child process that is started
        // and not waited for. Both happen here, between frames, for the reason
        // every other helper in this loop is reaped here: this launcher is a
        // single-threaded program that owns its own poll loop, and a
        // background thread writing an index another thread is rendering from
        // would be the one kind of bug this tree has never had.
        //
        // A scan that changed something redraws My Library, which is what
        // turns a row showing a file name into a row showing a title without
        // the reader doing anything. It redraws ONLY when that screen is on
        // the glass: a repaint behind a reading page would be a waveform
        // nobody asked for.
        {
            let mut s = shelf.borrow_mut();
            if scan_power_check.elapsed() >= std::time::Duration::from_secs(5) {
                scan_on_power = sysfs::find_battery(Path::new("/sys/class/power_supply"))
                    .is_some_and(|(_,b)| matches!(b.status.as_deref(),Some("Charging" | "Full")));
                scan_power_check = Instant::now();
            }
            s.scanner.allow_words(scan_on_power && scan_activity.elapsed() >= std::time::Duration::from_secs(10)
                && pressed_at.is_none() && matches!(ui.get_screen().as_str(),"home" | "library"));
            let was_done = s.scanner.done();
            if !was_done {
                let visible = if ui.get_screen() == "library" && !covers_full_screen.get() {
                    s.shown.iter().filter_map(|row| match row {
                        Shown::Book(book) => Some(book.path.clone()),
                        Shown::Name(_) => None,
                    }).collect::<Vec<_>>()
                } else { Vec::new() };
                s.scanner.step_visible(&visible);
            }
            let plates_changed = s.scanner.take_plates_changed();
            let changed = s.scanner.take_changed();
            let home_changed = (plates_changed || changed || (!was_done && s.scanner.done()))
                && home_books.borrow().iter().any(|b| b.new);
            if plates_changed {
                s.plates.borrow_mut().clear();
            }
            if changed {
                let data = face::dir(card_is_mounted());
                s.rebuild(Some(&data));
            }
            drop(s);
            if changed && ui.get_screen() == "library" {
                publish_shelf(&ui, &mut shelf.borrow_mut());
            }
            // Refresh only a sparse Home, after releasing the library borrow.
            // Existing model rows keep their identities, preserving damage bounds.
            if home_changed && ui.get_screen() == "home" {
                refresh_books();
                publish_cards();
            }
        }

        // THE SEARCH LOOKING INSIDE THE BOOKS (round 55), on the same terms
        // and for the same reason.
        //
        // A slice of books a pass: the sweep runs where the loop is, gives it
        // back between slices, and the notice under the field says how far it
        // has got. `libra2-reader/src/app.rs`'s own in-book search is this
        // arrangement one screen out, and both exist because this is a single
        // threaded program - a finger has to stay answerable while a hundred
        // small files are read off a class 4 card.
        {
            let mut f = finder.borrow_mut();
            if f.looking.is_some() {
                f.sweep();
                if ui.get_screen() == "search" {
                    search::publish(&ui, &f);
                }
            }
        }

        // HOME'S OWN PLATES, on the same terms (round 9c-5 item 4). One unit
        // of work a pass and never more: a child started here and reaped by a
        // later pass, at nice 19, so a cover being made is never the reason a
        // page turn waits.
        //
        // A plate that landed republishes the row and the carousel, and that
        // is all it does: the screen has not changed, so the pass that follows
        // asks the driver for AUTO over the rectangle Slint reported. One
        // partial update per plate, and the panel does not flash while a
        // reader is looking at it.
        {
            let mut t = thumbs.borrow_mut();
            if !t.done() {
                t.step();
            }
            let landed = t.take_arrived();
            drop(t);
            if landed {
                refresh_books();
            }
        }

        if let Some(art) = &mut home_art {
            if ui.get_screen() == "home" && pressed_at.is_none() {
                let sources: Vec<_> = home_books.borrow().iter().map(|b|b.path.clone()).collect();
                let keys: Vec<_> = sources.iter().map(|p|artwork::path(&cache_dir().join("home-art"),p)).collect();
                if keys != home_art_sources {
                    art.want(&sources);
                    home_art_sources = keys;
                }
                if art.step() { refresh_books(); }
            } else { art.pause(); }
        }

        // The Wi-Fi helper, reaped the same way and for the same reason. See
        // Radio::reap: with nothing running it is one Option check.
        //
        // A join that WORKED takes the login page down here rather than in the
        // callback, because the callback ran seconds ago and the answer only
        // exists now. The state machine is what decides it: the sheet is gone
        // from the page the moment the join succeeded, so the screen follows.
        {
            let mut r = radio.borrow_mut();
            let changed = r.reap();
            let busy = r.child.is_some() || r.next.is_some();
            if r.link_watch.poll(Path::new("/sys/class/net/wlan0"), ["ifindex", "operstate", "/run/wpa_supplicant.wlan0.pid"], Instant::now(), busy) {
                r.ask(wifi::Job::Status, None);
            }
            if changed {
                if r.page.login.is_none() && ui.get_screen() == "wifi-login" {
                    close_wifi_login(&ui, &board, &mut kb.borrow_mut());
                    inhibit.borrow_mut().clear();
                }
                publish_wifi(&ui, &r);
            }
        }

        // The Bluetooth helper, reaped the same way and for the same reason.
        // See Bluetooth::reap: with nothing running it is one Option check and
        // no syscall at all.
        let bt_repaint = {
            let mut b = bluetooth.borrow_mut();
            // Two calls and not one short-circuited pair: `reap` starts
            // whatever the answer led to, and `poke` covers the moments where
            // nothing was out at all - the page opening, and a switch coming on
            // under the reader's finger. With the page shut both are one Option
            // check and no syscall.
            let mut moved = b.reap();
            moved |= b.poke();
            // An external start creates hci0 before BlueZ is ready. Wait for
            // S47's completion marker to clear before consuming that edge.
            let busy = b.child.is_some() || b.next.is_some()
                || Path::new("/run/libra2-bt-starting").exists();
            if b.link_watch.poll(Path::new("/"), ["sys/class/bluetooth/hci0/uevent", "run/libra2-bt-state"], Instant::now(), busy) {
                b.ask(bt::Job::Status);
            }
            if moved {
                bt::publish(&ui, &b.page);
            }
            moved && ui.get_open_card() == "bt"
        };

        // The updater. Not just reaped: DRAINED, every pass, because the
        // helper narrates what it is doing while it does it and a download
        // takes minutes. With nothing running this is two Option checks.
        {
            let mut u = updater.borrow_mut();
            let was = u.page.state.phase;
            if u.poll() {
                publish_update(&ui, &u, &timepiece.borrow(), built);
                // AND A RECORD THAT HAS JUST BECOME "INSTALLED" IS THE SIGNAL
                // TO LOOK AGAIN (round 9c-5 item 4). An install that works
                // stops the launcher and reboots, so this edge is the status
                // read on the first pass of the launcher that comes up after
                // one, and p1 was written whole between the two.
                let now = u.page.state.phase;
                drop(u);
                if was != update::Phase::Installed && now == update::Phase::Installed {
                    say!(
                        "libra2-launcher2: home: the update record says this device has just \
                         been installed, so the covers on Home are made again"
                    );
                    thumbs.borrow_mut().restart();
                }
            }
        }

        // The Add apps page's own child, drained the same way and for the same
        // reason: an app image over Wi-Fi is minutes, and the helper says how
        // far it has got as it goes. With nothing running this is two Option
        // checks.
        //
        // AND THE GRID IS RESCANNED WHEN ONE FINISHES, because that is the
        // brief's own sentence: the tile appears with no reboot. An install
        // mounts the image before it returns and a remove takes the mount down,
        // so the two roots the scan reads are already right by the time this
        // runs; what was missing was anybody looking at them again.
        {
            let mut a = adder.borrow_mut();
            let was = a.page.busy();
            if a.poll() {
                publish_addapps(&ui, &a);
                if was && !a.page.busy() {
                    drop(a);
                    refresh_apps();
                }
            }
        }

        // The state file, while something is coming down. The helper writes
        // `percent` about every two seconds and there is no signal: a SIGUSR1
        // per percentage point would cost eighty whole-frame repaints, which
        // is exactly what docs/apps.md section 13 says not to do. So the page
        // reads the file on the passes it matters and on no others.
        {
            let mut u = updater.borrow_mut();
            if u.page.running == Some(update::Job::Download) {
                if let Some(state) = update::read_state(&update::state_path()) {
                    if state != u.page.state {
                        u.page.adopt(state);
                        publish_update(&ui, &u, &timepiece.borrow(), built);
                    }
                }
            }
        }

        // Connect to computer. It ASKS AGAIN while its page is on the glass
        // and never while it is not, because docs/apps.md section 15 says to:
        // the reader can eject on the computer or pull the cable at any moment,
        // and libra2-usb's watcher takes the card back without telling anybody.
        // With the page shut this is one string comparison.
        {
            // THE LAUNCHER'S OWN PARKED READER GOES FIRST (round 68d item 4).
            //
            // `libra2-usb share` unmounts the card, so everything holding it
            // has to let go: round 68b moved this process's own two
            // descriptors, and this is the other half of the same sentence.
            // The reader the launcher pre-opens after a book is a child forked
            // while fd 1 and fd 2 were still on launcher.log, so it holds the
            // card twice over - the book it laid out, and a log it never asked
            // for - and the helper can only report it as an app for the reader
            // to close. There is nothing on the glass to close.
            //
            // It is the same take-down `Resident::stop` has always done: a
            // SIGTERM, which is the signal this reader saves its place on, and
            // then a bounded wait. Nothing is lost, because a parked reader
            // has drawn nothing and read nothing.
            //
            // AND IT IS OPENED AGAIN AFTERWARDS. `pre_opened` is the memory of
            // which book a reader was last started on, and it is what stops
            // the look below starting one a second for a reader that will not
            // stay up. Spending it here is what lets the pre-open happen again
            // once the card is back - and not before: `pre_open` stats the
            // book first, and with the card away there is no such file.
            if sharer.borrow_mut().owes_a_standdown() {
                shelf.borrow_mut().scanner.cancel_words();
                if let Some(art)=&mut home_art { art.pause(); }
                // Close the boot walker before the USB helper checks open card handles.
                boot_walk = None;
                if let Some(r) = resident.borrow_mut().take() {
                    r.stop(
                        "the card is being handed to a computer, and a reader this launcher \
                         parked is holding it open",
                    );
                }
                pre_opened = None;
                // And the reap's own budget for that book goes with it: a
                // reader this launcher stood down deliberately is not a reader
                // that would not stay up.
                reaped_book = None;
                let mut sh = sharer.borrow_mut();
                sh.share_now();
                usb::publish(&ui, &sh.page);
            }
            let mut sh = sharer.borrow_mut();
            if ui.get_screen() == "usb" && sh.due() {
                sh.ask(usb::Job::Status);
            }
            let was_shared = sh.page.shared();
            if sh.reap() {
                usb::publish(&ui, &sh.page);
                if sh.page.shared() != was_shared {
                    // The card has just left or just come back. My Library is a
                    // listing OF THAT CARD, so it is read again here rather
                    // than left showing whichever of the two it was drawn from:
                    // an empty shelf with no explanation is the one thing a
                    // file manager must never show.
                    let data = face::dir(card_is_mounted());
                    let mut s = shelf.borrow_mut();
                    s.notice.clear();
                    s.menu = Menu::None;
                    s.plates.borrow_mut().clear();
                    s.rescan(Some(&data));
                    // AND MANAGE BOOKS, which is that same shelf drawn flat,
                    // so it is refilled from it rather than walked again.
                    let mut lib = manage.borrow_mut();
                    lib.notice.clear();
                    lib.pending_delete = None;
                    lib.fill(&s.books, s.sort);
                    publish_manage(&ui, &lib, &apps.borrow());
                    drop(lib);
                    drop(s);
                    publish_shelf(&ui, &mut shelf.borrow_mut());
                }
            }
        }

        // Connect over Wi-Fi. Two jobs on this pass and they are separate:
        // the page ASKS AGAIN while it is on the glass, for the reason the
        // block above asks - a sleep, a USB share and a dropped radio all
        // stop this server behind the launcher's back - and the CARD is
        // WATCHED while the server is up whether or not anybody is looking at
        // the page, because the reader dropping a book into a browser is
        // standing at a computer and My Library has to have it when they pick
        // the device up.
        //
        // The card and not the served directory: the wrapper serves
        // /mnt/onboard/books and My Library lists the whole partition, so the
        // watch is over what the library shows. See share::stamp.
        {
            let mut sh = wifi_sharer.borrow_mut();
            if ui.get_screen() == "share" && sh.due() {
                sh.ask(share::Job::Status);
            }
            // AND THE OTHER TWO THINGS ON THAT PAGE (round 30). The calibre
            // link is polled for the share's reason and one of its own: the
            // daemon changes state without anybody pressing anything - it
            // finds calibre, it loses calibre, calibre ejects it - so the
            // sentence under the switch is only ever as fresh as the last
            // poll.
            let mut cal = calibre_link.borrow_mut();
            if ui.get_screen() == "share" && cal.due() {
                cal.ask(calibre::Job::Status);
            }
            let mut sy = syncer.borrow_mut();
            let sync_moved = sy.reap();
            if sh.reap() | cal.reap() | sync_moved {
                publish_share_page(&ui, &sh.page, &cal.page, &sy);
                if sync_moved {
                    publish_sync(&ui, &sy);
                }
            }
            drop(cal);
            drop(sy);
            let moved = !boot_pending.get() && sh.moved(Path::new(sysfs::BOOKS_MOUNT));
            // The borrow goes before the rescan: the walk below reads the card
            // and publishes three screens, and holding this one open across it
            // would be holding it across everything.
            drop(sh);
            if moved {
                say!(
                    "libra2-launcher2: share: the books directory has changed while it was \
                     being served, so the library is being read again"
                );
                let data = face::dir(card_is_mounted());
                let mut s = shelf.borrow_mut();
                // The plates go because a book that left frees its plate
                // number for the next one to take, and a cached picture under
                // a reused number is the wrong cover on the right book.
                //
                // WHAT DOES NOT GO is the notice and the open menu. The card
                // has not gone anywhere, the reader may be holding the device
                // with a menu open on it, and closing that under them because
                // somebody at a computer finished a copy would be the launcher
                // taking something away that nothing had asked it to.
                s.plates.borrow_mut().clear();
                s.rescan(Some(&data));
                let mut lib = manage.borrow_mut();
                lib.fill(&s.books, s.sort);
                publish_manage(&ui, &lib, &apps.borrow());
                drop(lib);
                drop(s);
                publish_shelf(&ui, &mut shelf.borrow_mut());
                // AND HOME, which carries the count off the card under My
                // Books and the row of recent books above it. A book that has
                // just arrived is not a recent book, but the count is the
                // card's own number and a stale one is the first thing a
                // reader would notice.
                refresh_books();
            }
        }

        if cloud.borrow().due() {
            let mut c = cloud.borrow_mut();
            let before = c.notice.clone();
            let changed = c.poll(cloud::online(), card_is_mounted() && !sharer.borrow().card_spoken_for() && !sleep_cycle.showing() && !sleep_coming.holding());
            if c.notice != before && (ui.get_launch_notice().is_empty() || ui.get_launch_notice().as_str() == before.as_str()) {
                ui.set_launch_notice(c.notice.clone().into());
            }
            c.publish(&ui);
            drop(c);
            if changed {
                let data = face::dir(card_is_mounted());
                let mut s = shelf.borrow_mut();
                s.plates.borrow_mut().clear();
                s.rescan(Some(&data));
                let mut lib = manage.borrow_mut();
                lib.fill(&s.books, s.sort);
                publish_manage(&ui, &lib, &apps.borrow());
                drop(lib); drop(s);
                publish_shelf(&ui, &mut shelf.borrow_mut());
                refresh_books();
            }
        }

        let export_result = annotation_export.borrow_mut().as_mut().and_then(|job| job.poll());
        if let Some(message) = export_result {
            annotation_export.borrow_mut().take();
            ui.set_library_export_busy(false);
            ui.set_library_export_notice(message.into());
        }

        // Get books. Two children can be out - a feed and a book - and both
        // are drained here whether or not the page is on the glass: a download
        // is meant to keep going while the reader browses on, and to finish
        // while they are reading something else.
        {
            let mut b = books.borrow_mut();
            let changed = b.poll();
            let took = b.took();
            // The borrow goes before the walk, which reads the card and
            // publishes three screens.
            drop(b);
            if changed {
                opds::publish(&ui, &books.borrow().page);
            }
            if took {
                // A BOOK HAS LANDED, so the card is walked and the index gets
                // it. This is round 28's own rescan, called for a book that
                // arrived down a different pipe: same walk, same three screens,
                // and My Library has the book by the time the reader looks.
                say!(
                    "libra2-launcher2: opds: a book has landed, so the library is being read \
                     again"
                );
                let data = face::dir(card_is_mounted());
                let mut s = shelf.borrow_mut();
                s.rescan(Some(&data));
                let mut lib = manage.borrow_mut();
                lib.fill(&s.books, s.sort);
                publish_manage(&ui, &lib, &apps.borrow());
                drop(lib);
                drop(s);
                publish_shelf(&ui, &mut shelf.borrow_mut());
                // And Home, which carries the count off the card under My
                // Books. A book that has just arrived is not a recent book,
                // but the count is the card's own number.
                refresh_books();
            }
        }

        // The two idle timers. The file is read again on the pass the page
        // OPENS and on no other: power.conf is the reader's and a computer can
        // have changed it since the launcher last looked, and re-reading it
        // every pass would be a file read a second for two rows nobody is
        // looking at. With the page shut this is one string comparison.
        {
            let mut t = timers.borrow_mut();
            let on_page = ui.get_screen() == "power";
            let opened = on_page && !t.on_page;
            t.on_page = on_page;
            if opened {
                t.reread();
                power::publish_timers(&ui, &t.page);
            }
            if t.reap() {
                power::publish_timers(&ui, &t.page);
            }
        }

        // The way back to Kobo, drained the same way and for the same reason:
        // four raw writes and their read-backs take time, and the helper says
        // what it is doing as it goes. With nothing running this is one Option
        // check.
        {
            let mut r = returner.borrow_mut();
            if r.poll() {
                kobo::publish(&ui, &r.page);
            }
        }

        // The clock's two programs, reaped the same way. With nothing running
        // this is one Option check and no syscall at all.
        {
            let mut c = timepiece.borrow_mut();
            if c.reap() {
                publish_time(&ui, &c, built);
            }
        }

        // THE CLOCK MOVES ON ITS OWN, once a minute and never oftener.
        //
        // There is no timer: the loop already wakes every 250 ms waiting on
        // touch, so the minute is noticed within a quarter second of turning
        // and costs one integer division per pass. What it costs on the PANEL
        // is the point of Theme.clock-x and its neighbours - the clock's
        // rectangle is a two-tone zone, so the update the driver resolves for
        // it is DU rather than a 402 ms GC16 with a full inversion of the
        // corner. Slint's own dirty region keeps the damage to the digits:
        // republishing a property that has not moved marks nothing dirty
        // (i-slint-core properties.rs), so fifty-nine of every sixty passes
        // through here paint nothing at all.
        let minute = now_seconds().div_euclid(60);
        if minute != last_minute {
            last_minute = minute;
            publish_time(&ui, &timepiece.borrow(), built);
            // And the reading light's warmth, on the same minute (round 53).
            apply_natural(&ui, &home.borrow(), &natural_step);
        }

        // THE PIN LOCK'S OWN PASS (round 53, item 3): the wait's countdown
        // while the sheet is up, and the way on after a right answer. The
        // replay is here rather than in the callback because the parked
        // reader and the launch queue are this loop's.
        if ui.get_screen() == "lock" {
            let now = now_seconds();
            let mut s = lock_sheet.borrow_mut();
            let left = s.attempts.waiting(now);
            if left != s.waiting_shown {
                s.waiting_shown = left;
                publish_lock(&ui, &s, now);
            }
        }
        if let Some(after) = lock_sheet.borrow_mut().take_opened() {
            ui.set_screen(after.screen.clone().into());
            if after.resident {
                let want = resident
                    .borrow()
                    .as_ref()
                    .map(|r| (r.dir.clone(), r.book.clone()));
                match want.and_then(|(dir, book)| {
                    app_at(&apps.borrow(), &dir).map(|i| (i, book))
                }) {
                    Some((i, book)) => {
                        let kind = book.as_deref().map(parked_kind);
                        *pending.borrow_mut() = Some(Launch {
                            app: i,
                            file: book,
                            to: String::new(),
                            from: "lock".to_string(),
                            kind,
                            wake: false,
                        });
                        say!(
                            "libra2-launcher2: lock: opened, and the sleep was a book's, so the \
                             reader is asked for its page"
                        );
                    }
                    None => say!(
                        "libra2-launcher2: lock: opened; nothing is parked any more, so {} it is",
                        after.screen
                    ),
                }
            } else {
                say!("libra2-launcher2: lock: opened, back to {}", after.screen);
            }
        }

        // The weather's children, reaped where the result can be acted on.
        //
        // try_wait NEVER BLOCKS, which is the whole reason this is here rather
        // than at the call site: a geocoder waiting out curl's timeout on a
        // half-associated radio would otherwise stop the launcher drawing for
        // as long as it took. With nothing running this block is two Option
        // checks and no syscall at all.
        {
            let mut w = wx.borrow_mut();
            let mut changed = false;

            // The search. Its result is a pick list, so the page has to be
            // told either way - hits, no hits, or no answer at all.
            let finished = match w.search.as_mut().map(|c| c.try_wait()) {
                Some(Ok(Some(_))) => true,
                Some(Err(e)) => {
                    say!("libra2-launcher2: weather: cannot reap the search: {e}");
                    true
                }
                _ => false,
            };
            if finished {
                w.search = None;
                let when = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                match w.store.geocoding(when) {
                    Some((hits, _)) if !hits.is_empty() => {
                        w.hits = hits;
                        w.notice.clear();
                    }
                    // The list came back and it was empty, which is an answer.
                    Some(_) => {
                        w.hits.clear();
                        w.notice = "No places found with that name.".into();
                    }
                    // Nothing came back at all. The one thing that reliably
                    // causes this is having no network, and saying so is more
                    // use than reporting a curl exit code.
                    None => {
                        w.hits.clear();
                        w.notice =
                            "Could not reach the place list. Check the network.".into();
                    }
                }
                changed = true;
            }

            // The forecast fetch. Nothing is read here: the fetcher signals
            // when it has written something, and the handler at the foot of
            // this loop is what re-reads. This only stops it becoming a
            // zombie, and republishes so the settings page can stop saying a
            // fetch is in flight.
            match w.fetch.as_mut().map(|c| c.try_wait()) {
                Some(Ok(Some(status))) => {
                    if !status.success() {
                        say!("libra2-launcher2: weather: the fetch exited {status}");
                    }
                    w.fetch = None;
                    changed = true;
                }
                Some(Err(e)) => {
                    say!("libra2-launcher2: weather: cannot reap the fetch: {e}");
                    w.fetch = None;
                    changed = true;
                }
                _ => {}
            }

            if changed {
                publish_weather(&ui, &w, &home.borrow(), built, &stats_now.borrow());
            }
        }

        // The finger's current value, applied ONCE per frame and before the
        // frame that shows it. The knob and the light then travel together
        // rather than the panel catching up after the glass has.
        if let Some((brightness, warmth)) = dragging_light.take() {
            drive_frontlight(brightness, warmth, true);
        }
        if libra_b_light::selected() && libra_b_light::stopped() && ui.get_frontlight_on() {
            ui.set_frontlight_on(false);
            ui.set_warmth_available(false);
        }

        // A tab with one page has no rail. On the device, inserting it when
        // returning to All could leave its strip blank until a page turn.
        // Settle the new scene and publish one complete frame on entry or a
        // tab/page-count change, using the existing quick-panel draw path.
        // Ordinary page turns and idle passes retain incremental rendering.
        let apps_layout = (ui.get_screen() == "apps").then(||
            (ui.get_apps_tab(), ui.get_apps_pages()));
        let apps_repaint = apps_layout.is_some() && apps_layout != last_apps_layout;
        last_apps_layout = apps_layout;

        // Which rectangles of this page are two-tone, worked out once per
        // pass and used by every blit in it. See two_tone_zones.
        let zones = twotone::for_page(&ui, dither, lw, lh);

        // NOTHING PAINTS WHILE THE SLEEPING FACE IS UP, AND THIS IS ROUND 14J.
        //
        // The fault, photographed on the bench on 5 September: a short press
        // put the splash with `Sleeping` on the glass for a moment and then a
        // text card replaced it, and it was THIS LOOP that drew the second
        // one. show_sleep_card blits a composed greymap and does not render
        // the scene, but routing to the sleeping page had set properties, so
        // the pass after it found the window dirty, rendered whatever the name
        // routed and blitted it - between the face and pm's write to
        // /sys/power/state. With a book on the device that is the reader's own
        // cover put up and then covered, or not, by timing.
        //
        // So while the face is up this pass paints nowhere: not the scene, not
        // a keystroke, not the terminal's grid. pm is counting down to a
        // suspend and the glass already carries what the device is to wear on
        // a shelf. The resume's own repaint, further down this loop, is what
        // puts the reader's page back - and it is a GC16 flash, because the
        // tracker recorded the face as a screen and the page is a change from
        // it.
        //
        // The tracker is not asked either, and that is not tidiness: asking it
        // records the screen, which would take the face out of it and turn the
        // resume's flash into a partial over a picture.
        //
        // AND IT STAYS TRUE FOR ONE MORE PASS WHEN THE SLEEP CAME FROM A BOOK
        // (round 14k item 2). The face really is still on the glass on that
        // pass: the resume deliberately did not repaint over it, because the
        // reader is about to draw its page over it in one GC16 full and this
        // launcher's own screen between the two is the frame that round exists
        // to remove. So the same rule applies for the same reason, and the
        // hand-over at the launch site below clears it.
        //
        // AND IT IS TRUE FROM THE PARK RATHER THAN FROM THE FACE WHEN THE
        // SLEEP CAME FROM A BOOK (round 14l item 1). The reader parks, this
        // launcher starts `pm suspend`, and the face is a beat behind it: a
        // pass in that gap would find the window dirty from everything the
        // return path published and blit this launcher's own screen with a
        // flash, which is exactly the frame round 14j deleted a text card to
        // remove. `power::Coming` is that beat, and it ends at the face or at
        // a pm that never asked for one.
        let card_up =
            sleep_cycle.showing() || waking_into_the_book.get() || sleep_coming.holding();

        // The flag travels through the key flow below and is read by the
        // terminal block after it, so one pass answers the question once.
        let over_terminal = Cell::new(if card_up {
            false
        } else {
            // WHAT THIS PASS OWES THE PANEL, decided before the render rather
            // than after it, because the answer is about the screen the paint
            // will put up. An arrival on a page is a GC16 flash over the whole
            // panel and everything else inside a page is a partial:
            // libra2-ui/src/refresh.rs has the rules and the reason the launcher now
            // says any of this out loud.
            let dark = ui.global::<Appearance>().get_dark();
            let reason = screens.paint(&ui.get_screen(), refresh::Trigger::Damage);
            let page_refresh = refresh::for_reason(if dark != painted_dark {
                refresh::Reason::ScreenChange
            } else { reason });
            painted_dark = dark;
            if page_refresh.flashes() {
                // One line per page change, and it is the line the bench reads
                // to tell whether the flash the owner asked for actually
                // fired. It costs nothing on an idle pass: the test is two
                // integers.
                say!(
                    "libra2-launcher2: {}: the page changed, so the whole panel is cleaned",
                    ui.get_screen()
                );
            }
            let (hit, marker) = draw_and_blit(
                &window,
                &framebuffer,
                &mut frame,
                lw,
                lh,
                &zones,
                page_refresh,
                bt_repaint || apps_repaint,
            );
            if boot_pending.get() && !boot_frame_waited {
                if let Some(marker) = marker {
                    // paint queues the driver work. Let the cached Home reach
                    // the glass before doing any recursive card discovery.
                    match framebuffer.wait_for_update(marker) {
                        Ok(()) => say!("libra2-launcher2: boot: first frame complete by {} ms", startup.elapsed().as_millis()),
                        Err(e) => say!("libra2-launcher2: boot: first frame wait failed: {e}; continuing after the driver timeout"),
                    }
                    boot_frame_waited = true;
                }
            }
            hit
        });
        // AND WHAT IS IN THE BUFFER NOW, for the wake's blit to check against
        // (round 14o part B). The render above is `draw_if_needed`, so a pass
        // with nothing dirty renders nothing - and then the buffer still holds
        // the last render, which was of this same screen, because setting the
        // screen is a property write and a property write dirties the window.
        if !card_up {
            frame_screen = ui.get_screen().to_string();
            // And whatever was kept in the panel's layout was made from the
            // pixels this render has just replaced.
            screen_native = None;
        }

        // --- a key on the board ------------------------------------------
        //
        // ONE UPDATE PER KEYSTROKE, and the flow runs HERE rather than in the
        // callback for the same reason a launch does: it renders and blits,
        // and a Slint callback runs inside the event dispatch, which is the
        // middle of a frame.
        //
        // Everything the key does is inside the effect closure, between the
        // cap being armed and the single render, so the cap, the unhighlight
        // of whatever key was down before it, and the consequence - a new
        // character in the field, a whole board relabelled by shift, a
        // finished rename - all travel to the panel in one damaged region.
        // See press.rs.
        //
        // Every queued press gets its own flow, in the order it was made. A
        // press that ran without its own cap would be a letter the reader
        // never saw themselves type.
        // The measurement build's scripted burst, injected where a tap would
        // land. Absent from every shipped binary: see libra2-launcher/src/keyscript.rs.
        #[cfg(feature = "keyscript")]
        if let Some(s) = script.as_mut() {
            s.feed(Instant::now(), &mut pending_keys.borrow_mut());
        }

        // AND NOT WHILE THE SLEEPING FACE IS UP. A press queued in the instant
        // the device was sent to sleep would otherwise be answered with three
        // paints of the board over the face. It is DROPPED rather than held
        // back: the reader is asleep, and a key typed into a device on a shelf
        // is not a key they meant.
        let queued: Vec<usize> = if card_up {
            pending_keys.borrow_mut().clear();
            Vec::new()
        } else {
            pending_keys.borrow_mut().drain(..).collect()
        };
        let typed = !queued.is_empty();
        for i in queued {
            let mut paint = KeyPaint {
                board: &board,
                window: &window,
                panel: &framebuffer,
                frame: &mut frame,
                lw,
                lh,
                zones: &zones,
                refresh: refresh::for_reason(refresh::Reason::InPage),
                over_terminal: &over_terminal,
            };
            press::feedback(&mut paint, i, || {
                let emit = {
                    let mut k = kb.borrow_mut();
                    let emit = k.press(i);
                    if emit.relabelled {
                        publish_keyboard(&ui, &board, &k);
                    }
                    emit
                };

                // THE KEYSTROKE GOES TO THE WINDOW, not to a screen.
                //
                // Whatever TextInput has focus receives it, which is why the
                // rename sheet needed no bespoke plumbing and why the terminal
                // page, a search box or a Wi-Fi password field need none
                // either.
                //
                // The commit key comes through here too: it dispatches
                // Key::Return, the input raises `accepted`, and the sheet
                // turns that into rename-committed. So the rename happens
                // inside this closure, at step 5, and travels to the panel
                // with the unhighlight at step 6 like any other keystroke.
                //
                // keyboard::dispatch owns what the events are, including the
                // Key::Control press and release that a latched Ctrl wraps
                // round the keystroke, so this loop and libra2-hittest/src/main.rs
                // deliver the identical sequence.
                keyboard::dispatch(&window, &emit);
            });
        }
        if typed {
            last_key.set(Some(Instant::now()));
        }

        // The cap comes back up when typing STOPS, and never between two
        // characters. That is the whole of what replaced the 120 ms fence:
        // build 183 painted the unhighlight in an update of its own after
        // every single keystroke, and this pays for it once per burst.
        //
        // It runs here, before the terminal block, so a settle that reached
        // the grid is caught by the same `over_terminal` flag a keystroke is.
        if !card_up
            && board.pressed() != board::CLEAR
            && last_key.get().map_or(true, |t| t.elapsed() >= press::IDLE)
        {
            let mut paint = KeyPaint {
                board: &board,
                window: &window,
                panel: &framebuffer,
                frame: &mut frame,
                lw,
                lh,
                zones: &zones,
                refresh: refresh::for_reason(refresh::Reason::InPage),
                over_terminal: &over_terminal,
            };
            press::settle(&mut paint);
            last_key.set(None);
        }

        // --- the terminal --------------------------------------------------
        //
        // Everything the page does in one place, after the frame that carries
        // the chrome and after the key flow that may have sent a keystroke
        // down the line. The order inside it is the order the facts arrive in:
        // is the page open, is there a shell, what has the shell said, what
        // changed, and what does that cost on the panel.
        {
            let on_page = ui.get_screen() == "terminal";
            let mut t = terminal.borrow_mut();

            // Opening and closing. Driven by the SCREEN rather than by the
            // callbacks that change it, so every route off this page - the
            // back chevron, a link out of a quick-settings card, an app
            // launched from somewhere else - takes the shell down exactly
            // once and none of them has to remember to.
            if on_page && t.session.is_none() && !ui.get_terminal_exited() {
                t.start(&ui);
                // WITH THE STRIP. This is the one page that gets it: the
                // board is otherwise stock's, and the strip's five extra keys
                // are the ones a shell needs and a text field has no use for.
                *kb.borrow_mut() = keyboard::Keyboard::with_strip(TERM_COMMIT);
                ui.set_commit_label(TERM_COMMIT.into());
                publish_keyboard(&ui, &board, &kb.borrow());
                // The page has just been drawn as paper; start the grid from
                // paper too rather than from whatever the last screen left in
                // the surface.
                termdraw::clear(&mut frame, lw, ui.global::<Appearance>().get_dark());
            } else if !on_page && (t.session.is_some() || ui.get_terminal_exited()) {
                t.stop(&ui);
                // The board goes back to the rename word UNLESS the screen the
                // reader has walked to owns the board itself: see owns_board.
                if !owns_board(&ui.get_screen()) {
                    *kb.borrow_mut() = keyboard::Keyboard::new(RENAME_COMMIT);
                    ui.set_commit_label(RENAME_COMMIT.into());
                    publish_keyboard(&ui, &board, &kb.borrow());
                }
            }

            if on_page && restart_terminal.take() {
                t.start(&ui);
                termdraw::clear(&mut frame, lw, ui.global::<Appearance>().get_dark());
            }

            if on_page {
                if let Some(session) = t.session.as_mut() {
                    // Whatever the shell has said since the last pass, plus
                    // the answers the emulator owes it. A read of zero bytes
                    // or a reaped child is how the shell reports that it has
                    // gone; both are checked every pass because only one of
                    // them fires when a shell exits while sitting idle.
                    session.drain();
                    session.poll_child();
                    if session.exited {
                        say!("libra2-launcher2: terminal: the shell exited");
                        t.stop(&ui);
                        // stop() clears the flag because it is also the
                        // page-close path; here the page stays up and says so.
                        ui.set_terminal_exited(true);
                    }
                }
            }

            // A quick-settings card hangs from the top bar and covers the top
            // of the grid, and the delete confirmation covers all of it. While
            // one is up the grid must NOT be rastered: it is written into the
            // surface after Slint has drawn, so a frame of output would land
            // on top of the card rather than behind it. The card closing
            // repaints that area, `over_terminal` sees it, and the whole grid
            // comes back in one rectangle.
            let covered = !ui.get_open_card().is_empty() || !ui.get_confirm_name().is_empty();
            if covered {
                t.full = true;
            }

            // AND NOT WHILE THE SLEEPING FACE IS UP. The grid is written into
            // the surface after Slint has drawn and blitted on its own update,
            // so a shell that printed a line while the device was going to
            // sleep would put it on the glass over the face. The page is left
            // owing every cell, which the flag below already arranges.
            if card_up {
                t.full = true;
            }
            if on_page && !covered && !card_up && t.session.is_some() {
                let grid = t.session.as_ref().expect("just checked").snapshot();
                let dark = ui.global::<Appearance>().get_dark();
                let rects = if t.full || over_terminal.get() {
                    vec![term::Rect { row0: 0, col0: 0, row1: grid.rows, col1: grid.cols }]
                } else {
                    term::damage(&t.shown, &grid)
                };
                // ONE UPDATE FOR THE PASS, OVER THE UNION, and not one per
                // rectangle. term::damage returns one rectangle per changed
                // ROW SPAN, so a shell that scrolls hands over as many
                // rectangles as the grid has rows (17, term::ROWS) and an
                // ioctl each would be seventeen working-buffer builds and
                // seventeen waveform drives for one screenful of text. The
                // paint scope unions them and asks once, which is what the
                // driver's 50 ms deferred-io window used to do for this loop
                // by accident.
                //
                // In-page whatever the pass is, and that is deliberate. On the
                // pass the terminal page opens, the paint above has already
                // taken the page's GC16 flash over the whole panel; the grid
                // is written into the surface AFTER that render, so it needs
                // an update of its own, and a second full one would be a
                // second flash for one arrival.
                framebuffer.paint(refresh::for_reason(refresh::Reason::InPage), |paint| {
                    for r in rects {
                        termdraw::draw(&mut frame, lw, &grid, r, dark);
                        let (x, y, w, h) = termdraw::pixels(r);
                        // The survey's rule, carried over: a damage rectangle
                        // with a side of a pixel or less is not worth an
                        // update. One cell is 18 by 36, so this never fires
                        // today - which is the point of it being a check
                        // rather than a comment.
                        if termdraw::worth_blitting(w, h) {
                            // The cell rectangles are inside the grid by
                            // construction, so this one asks the zones whole
                            // rather than cutting. termdraw already writes two
                            // levels; the quantiser is what says so to the
                            // driver, and it is a no-op on pixels that are
                            // already pure. With a live zone over the grid
                            // every piece of this pass comes back quantised
                            // and the union goes down as DU; with the
                            // quantiser switched off they all come back Off
                            // and it is AUTO, which is what this page got
                            // before the launcher chose anything.
                            let q = zones.quantise((x, y, w, h));
                            paint.rect_quantised(&frame, lw, x, y, w, h, q);
                        }
                    }
                });
                t.shown = grid;
                t.full = false;
            }
        }

        // After the frame that shows what the tap did, never before it.
        if let Some(action) = sys_action.borrow_mut().take() {
            match action {
                SysAction::Sleep => note_sleep(),
                SysAction::PowerOff => power_off(),
                SysAction::Restart => restart(),
            }
        }

        // Set when this pass leaves the next one something to do at once - a
        // page that opened, or a book to hand the panel back to - so the loop
        // does not sit in poll for a quarter of a second first.
        //
        // ROUND 14K ITEM 2 ADDED THE SECOND CASE. The resume branch below sets
        // `pending` and paints nothing; the hand-over happens at the launch
        // site above it, which is one pass away, and a quarter of a second of
        // poll between the button and the SIGUSR2 is a quarter of a second the
        // reader spends looking at the sleeping face.
        let mut press_on = false;

        // ONE PASS AND NO MORE. `waking_into_the_book` was raised by the
        // resume so that THIS pass could reach the hand-over below without
        // painting first - the top of the pass has already read it - and a
        // flag that outlived the pass it was raised for would be a launcher
        // that never paints again. Cleared here whether or not there is a
        // launch to clear it for.
        let _ = waking_into_the_book.replace(false);

        // THE BORROW ENDS HERE AND NOT AT THE FOOT OF THE BLOCK. A RefMut taken in
        // an if-let scrutinee lives for the whole block, and the block below
        // assigns to `pending` again when an app asks for a file to be opened
        // (build 485: "RefCell already borrowed" on a tap on a .txt in Files).
        let taken = pending.borrow_mut().take();
        if let Some(Launch {
            app: i,
            file: open_file,
            to: open_to,
            from: tapped_from,
            kind: open_as,
            wake: waking,
        }) = taken
        {
            shelf.borrow_mut().scanner.allow_words(false);
            if let Some(art) = &mut home_art { art.pause(); }
            let app = apps.borrow().get(i).cloned();
            if let Some(app) = app.clone().filter(|a| a.builtin) {
                // A built-in app is a PAGE, so none of the launch machinery
                // below applies: no fork, no panel handover, no backlog to
                // discard, because nothing else ever owns the screen. What it
                // shares with a launch is the route in - a tile on My Apps or
                // a cell on Home - and that is the whole reason it is in the
                // app list rather than bolted onto the navigation bar.
                terminal.borrow_mut().origin = ui.get_screen().to_string();
                ui.set_open_card("".into());
                ui.set_confirm_name("".into());
                // The press is answered by the page arriving, so the inverted
                // plate has done its work and must not be waiting behind the
                // terminal for the reader to come back to (round 24).
                ui.set_apps_pressed_row(-1);
                ui.set_screen("terminal".into());
                press_on = true;
                say!("libra2-launcher2: opened {} (built in)", app.name);
            } else if let Some(app) = app.clone().filter(|_| card_is_away(&sharer.borrow().page)) {
                // THE CARD IS ON A COMPUTER, so this app has nowhere to live.
                //
                // Round 13 left this open and named it (DEVIATIONS 365): the
                // card is unmounted for the whole of a share, so /mnt/onboard is
                // an ordinary empty directory on p1, and a reader app started
                // now comes up with an empty library and writes its settings to
                // the partition the next flash destroys. app.conf has no key
                // that says where an app keeps anything, so there is no app this
                // launcher can know is safe and every launch is refused.
                //
                // ONE SENTENCE AND NOTHING ELSE HAPPENS. No panel is handed
                // over, no state directory is created, and the reader stays
                // exactly where they were with a line under the grid telling
                // them which control gives the card back. The built-in Terminal
                // is above this branch and is not refused: it forks nothing and
                // is handed none of the contract's variables.
                let line = usb::refusal(&app.name);
                say!("libra2-launcher2: {} was not started: {line}", app.name);
                ui.set_launch_notice(line.into());
                // AND THE PLATE COMES BACK UP. Nothing was handed over, so the
                // reader is looking at the grid they tapped, and a tile left
                // inverted under a sentence saying the app did not start would
                // read as an app that is still starting (round 24).
                ui.set_apps_pressed_row(-1);
            } else if let Some(app) = app {
                // The panel goes with the app and comes back afterwards. This
                // is the whole shippable half of the "nothing repaints after
                // an app exits" fix: see launch() and panel.rs.
                if let Some(f) = open_file.as_deref() {
                    say!(
                        "libra2-launcher2: library: opening {} in {}",
                        f.display(),
                        app.name
                    );
                }
                // THE CARD FIRST, AND ON THE GLASS BEFORE THE PANEL GOES.
                //
                // Without it the reader taps a tile and the screen they
                // tapped from sits there for the five seconds the app takes
                // to draw its first frame, or the twenty a cold start takes
                // (DEVIATIONS 350). The panel holds whatever was last drawn
                // with no power, so the fix costs one frame.
                //
                // EXCEPT ON A RESUME, and that exception is the round.
                //
                // The card exists because an app takes seconds to draw its
                // first frame; a resident app that is parked takes two opens
                // and a paint. `handover::SETTLE` is half a second of waiting
                // for the card to reach the glass before the panel is handed
                // over, which on a resume would be the whole of the wait and
                // all of it spent putting a sentence on the screen that is
                // replaced before it can be read. So a resume goes straight to
                // the hand-over, and what the glass holds in the meantime is
                // the screen the reader tapped from, for a few tens of
                // milliseconds.
                let resuming = resident
                    .borrow()
                    .as_ref()
                    .is_some_and(|r| r.dir == app.dir);
                // WHERE THIS ENDS, DECIDED AT THE TAP AND NOT AT THE CARD.
                // `handover::back_to` carries the log line that cost and what
                // the two names it will not return to are.
                let came_from = handover::back_to(&tapped_from);
                if came_from != tapped_from {
                    say!(
                        "libra2-launcher2: the tap came from {tapped_from:?}, which is not \
                         a screen to come back to, so {} exits to {came_from}",
                        app.name
                    );
                }
                if resuming {
                    say!(
                        "libra2-launcher2: {} is parked, so this open costs a signal and no card",
                        app.name
                    );
                    // ROUND 14K ITEM 2's OTHER HALF, said on the line before
                    // the signal goes out so that the bench can subtract pm's
                    // `awake_at` from it. Everything between this stamp and
                    // the reader's own `back on page N` is the hand-over and
                    // the page, and there is no wait of ours in it.
                    if waking {
                        say!(
                            "libra2-launcher2: wake: the panel goes straight back to {} with \
                             no frame of ours in between, and its page is the wake's frame: {}",
                            app.name,
                            refresh::wake_frame_words()
                        );
                    }
                } else {
                    show_handover(
                        &ui,
                        &window,
                        &framebuffer,
                        &mut frame,
                        lw,
                        &app.name,
                        &mut screens,
                    );
                }

                // ROUND 97: WHAT OF THE LAUNCHER'S OWN MIGHT BE RUNNING while
                // the app is in front. Children only, and named, so the one
                // line that says why the device is not sleeping behind a book
                // says which. The same children the foot of this loop counts.
                let own_hold = idle::in_front_hold(&[
                    ("the Wi-Fi helper", radio.borrow().child.is_some()),
                    ("the Bluetooth helper", bluetooth.borrow().child.is_some()),
                    ("the clock helper", timepiece.borrow().child.is_some()),
                    ("the updater", updater.borrow().child.is_some()),
                    ("the add-apps helper", adder.borrow().child.is_some()),
                    ("the return-to-Kobo helper", returner.borrow().child.is_some()),
                    ("the USB share", sharer.borrow().child.is_some()),
                    ("the Wi-Fi share", wifi_sharer.borrow().child.is_some()),
                    ("the calibre link", calibre_link.borrow().child.is_some()),
                    ("a sync", syncer.borrow().child.is_some()),
                    ("the idle timers helper", timers.borrow().child.is_some()),
                    ("an annotation export", annotation_export.borrow().is_some()),
                    ("a catalogue helper", books.borrow().child.is_some()),
                    ("a book download", books.borrow().dl.is_some()),
                    ("a weather search", wx.borrow().search.is_some()),
                    ("a weather fetch", wx.borrow().fetch.is_some()),
                ]);
                let released;
                let exit_code;
                let asked;
                (framebuffer, released, exit_code, asked) = launch(
                    &app,
                    open_file.as_deref(),
                    &open_to,
                    framebuffer,
                    auto_rotate.get(),
                    &came_from,
                    open_as,
                    &resident,
                    &run_dir,
                    waking,
                    &mut idle_work,
                    own_hold,
                );
                // A PARK FOR A SLEEP IS NOT A RETURN TO A SCREEN.
                //
                // The app gave the panel back so that the launcher could draw
                // the sleeping face, which is the one thing it can compose and
                // the app cannot (libra2-ui/src/face.rs, round 17c B3). So the ordinary
                // return repaint below is skipped for this one word: painting
                // Home and then the face would put a screen nobody asked for
                // between the book and the sleep, and on this panel every
                // frame is a visible flash.
                //
                // `pm suspend` is what asks. It writes the sleep-card request
                // this loop already answers and then writes /sys/power/state,
                // and it ignores the inhibitor hook because running it by hand
                // is as explicit as a press gets (docs/power/sleep.md). The
                // reader has released the hook by now in any case.
                //
                // AND NOTHING ELSE PAINTS EITHER, WHICH IS ROUND 14L ITEM 1.
                // The skip above is this pass's; the reader's own park signal
                // is still in flight and the branch at the foot of this same
                // pass used to answer it with the ordinary whole-panel
                // repaint, because pm had not written the request file yet.
                // `power::Coming` holds every frame from here until the face,
                // and the child is kept so that a pm which never asks for one
                // cannot hold them for ever.
                // ANOTHER PROGRAM OWNED THE PANEL AND THE BUFFER IS STALE.
                // Whatever `frame` holds was rendered before the launch, and
                // the app has drawn over the glass since; the wake's blit must
                // not take it for the screen the resume is going back to.
                frame_screen.clear();
                screen_native = None;
                let sleeping = released == Some(panel::Release::Sleep);
                // ONE SLEEP AT A TIME, AND THIS IS THE LAUNCHER'S HALF OF IT
                // (round 14q item 3).
                //
                // `pm` takes /run/libra2-pm.lock with O_EXCL before it draws
                // anything and drops it on every path out, and libra2-powerd
                // drops a power-key press while somebody holds it. This is the
                // third reader and the last one that could start a second `pm`:
                // a press from inside a book parks the reader, and the park
                // RELEASES the inhibitor hook, so between the face going on the
                // glass and the write to /sys/power/state the key belongs to
                // the daemon again. A second press in that window used to start
                // a `pm` here while the first was still running - two suspends,
                // two resumes, two restores and two of every line in the log.
                //
                // A LIVE HOLDER MEANS THIS LAUNCHER DOES NOTHING AT ALL: no
                // `pm`, and no face either. The `pm` that is already running
                // will ask for one through the request file this loop has
                // always answered (`power::requested`), which is the long way
                // round and the way every build before round 14o took. Drawing
                // ahead of a sleep this process did not start would put a face
                // on the glass with nothing behind it if that `pm` failed.
                //
                // A STALE LOCK STOPS NOTHING. It is `pm`'s to take over, and a
                // device that would not sleep again until somebody deleted a
                // file by hand would be a worse fault than the race.
                let holder = if sleeping {
                    power::pm_lock(&run_dir, std::path::Path::new(power::PROC))
                } else {
                    power::PmLock::Free
                };
                if let power::PmLock::Held { pid, line } = &holder {
                    say!(
                        "libra2-launcher2: {} parked for a sleep and pid {pid} already \
                         holds {}/{} ({line}), so no second {} is started and no face is \
                         drawn here: that sleep will ask for one.",
                        app.name,
                        run_dir.display(),
                        power::PM_LOCK,
                        power::PM
                    );
                    resume_resident.set(true);
                }
                let sleeping = sleeping && !matches!(holder, power::PmLock::Held { .. });
                if sleeping {
                    resume_resident.set(true);
                    match std::process::Command::new(power::PM)
                        .arg("suspend")
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .spawn()
                    {
                        Ok(child) => {
                            pm_runs.push(child);
                            sleep_coming.started();
                            say!(
                                "libra2-launcher2: {} parked for a sleep and {}/{} is {}, so {} \
                                 suspend was started and the face goes down now rather than \
                                 when it asks",
                                app.name,
                                run_dir.display(),
                                power::PM_LOCK,
                                match &holder {
                                    power::PmLock::Stale { pid, .. } => format!(
                                        "stale, left behind by pid {pid} which is not running"
                                    ),
                                    _ => "free".to_string(),
                                },
                                power::PM
                            );
                            // ROUND 14O PART B: THE FACE DOES NOT WAIT FOR THE
                            // REQUEST.
                            //
                            // This launcher started `pm` itself, so it knows
                            // the sleep is coming a beat before `pm` can say
                            // so, and the panel is back in this process's
                            // hands on the line above. Everything the face
                            // needs is here: the reader has written its page,
                            // its face.conf and its cover, and the surface has
                            // been waiting since the last idle look.
                            //
                            // THE SPAWN IS FIRST AND THE PICTURE SECOND, which
                            // is the whole ordering. `pm`'s own first act is to
                            // ask for the face (part A, section 2.2), and a
                            // launcher that drew before it forked would be
                            // half a second of `pm` not yet running.
                            //
                            // NO ACKNOWLEDGEMENT IS WRITTEN HERE. `pm` removes
                            // the ack at the start of every cycle and writes
                            // the request after it, so a file created now
                            // would be deleted by the cycle it was meant to
                            // answer. `Cycle::drew_ahead` carries the rest.
                            prepare_sleep_images(true);
                            sleep_cycle.asked(&came_from);
                            if draw_sleep_face(
                                &ui,
                                &framebuffer,
                                lw,
                                power::Reason::Deep,
                                &mut screens,
                                covers_full_screen.get(),
                                &mut ready_face,
                            ) {
                                sleep_cycle.drew_ahead();
                            } else {
                                say!(
                                    "libra2-launcher2: sleep: nothing could be drawn at the \
                                     park, so the request will be answered the long way and \
                                     {} may draw its splash",
                                    power::PM
                                );
                            }
                            // The grid is not in that picture, so the face has
                            // just covered it. The next pass owes it every
                            // cell.
                            terminal.borrow_mut().full = true;
                        }
                        Err(e) => {
                            say!(
                                "libra2-launcher2: {} parked for a sleep and {} would not \
                                 start: {e}. The device stays awake on the screen the reader \
                                 came from.",
                                app.name,
                                power::PM
                            );
                            resume_resident.set(false);
                        }
                    }
                }

                // The card was the launcher's last frame and it is not its
                // first one back: the reader left from a screen and that is
                // the screen they return to. Set before anything below
                // publishes or repaints, so the full blit at the end of this
                // block draws the page rather than the card.
                //
                // AND IT IS THE SCREEN THE TAP WAS ON, which is round 22: this
                // used to be whatever the screen happened to be when the card
                // went up, a pass or more later. The notice below is the half
                // a reader sees - a band under the grid on the screen they are
                // looking at, rather than under a grid they navigated away
                // from.
                say!("libra2-launcher2: back from {}, to {came_from}", app.name);
                // AND THE SCREEN, UNLESS A SLEEPING FACE IS ALREADY OVER IT
                // (round 14o part B).
                //
                // The face went down a few lines above, and `power::publish`
                // routed the window at `power::SCREEN` when it did: a page
                // with no touch target on it, so that a finger on a sleeping
                // glass cannot launch an app or open a card. Routing back to
                // the screen the reader came from would undo exactly that, on
                // a device that is about to be put in a bag. The screen is
                // remembered by the cycle and put back by the resume.
                if !sleep_cycle.showing() {
                    ui.set_screen(came_from.clone().into());
                }

                // AND EXIT 2 IS A NOTICE AND NOT AN ERROR (reader round 11).
                //
                // What a reader saw before this: they tap the Reader tile with
                // no book named, the wrapper says "tap a book in My Library"
                // into a log nobody is reading, the hand-over card goes up and
                // My Apps comes back. Nothing on the glass says anything, so
                // the tile looks broken. The band under the grid is where this
                // launcher already says why a tile did nothing - the card
                // being on a computer is the other reason - and it goes there
                // for the same reason and in the same words.
                //
                // It is set AFTER the screen and BEFORE the repaint below, and
                // it goes when the reader navigates, exactly as the refusal
                // does: a notice is about the tap that was just made.
                if exit_code == Some(apps::NOTHING_TO_OPEN) {
                    say!(
                        "libra2-launcher2: {} had nothing to open, so the band says so rather than the log",
                        app.name
                    );
                    ui.set_launch_notice(apps::NOTHING_TO_OPEN_NOTICE.into());
                }

                // AND AN APP THAT ASKED FOR A FILE TO BE OPENED (round 26,
                // docs/apps.md section 4c).
                //
                // The Files app is the first thing that uses it: a file
                // manager that opened books itself would be a second reader,
                // so it writes down the file the reader tapped and exits, and
                // this routes it exactly as My Library routes a tapped file -
                // through `opens=`, to the first app in scan order that claims
                // the extension. A file that has gone, or one nothing claims,
                // is a sentence in the band and not a line in the log, because
                // the reader has just tapped something and is owed an answer.
                if let Some(path) = asked {
                    let installed = apps.borrow();
                    let ext = files::Entry {
                        name: path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or_default()
                            .to_string(),
                        is_dir: false,
                        size: 0,
                        mtime: 0,
                    }
                    .ext();
                    if !path.is_file() {
                        say!(
                            "libra2-launcher2: {} asked to open {}, which is not there any \
                             more",
                            app.name,
                            path.display()
                        );
                        ui.set_launch_notice(apps::ASK_GONE_NOTICE.into());
                    } else {
                        match installed.iter().position(|a| a.claims(&ext)) {
                            Some(which) => {
                                say!(
                                    "libra2-launcher2: {} asked to open {}, which goes to {}",
                                    app.name,
                                    path.display(),
                                    installed[which].name
                                );
                                // ROUND 49: A DOCUMENT UNLESS THE PATH IS A
                                // LIBRARY BOOK. This is the route the Files
                                // app opens things through, and a file manager
                                // lists the whole card, so the extension and
                                // the folder are the only things that can
                                // answer. The reader is told which it is and
                                // writes the shell no records for a document.
                                let kind = Some(open_kind(openkind::Origin::Ask, &path));
                                say!(
                                    "libra2-launcher2: {}",
                                    openkind::said(
                                        kind.unwrap_or(openkind::Kind::Book),
                                        &path
                                    )
                                );
                                *pending.borrow_mut() = Some(Launch {
                                    app: which,
                                    file: Some(path),
                                    to: String::new(),
                                    from: came_from.clone(),
                                    kind,
                                    wake: false,
                                });
                            }
                            None => {
                                say!(
                                    "libra2-launcher2: {} asked to open {}, and nothing \
                                     installed claims that extension",
                                    app.name,
                                    path.display()
                                );
                                ui.set_launch_notice(apps::ASK_UNCLAIMED_NOTICE.into());
                            }
                        }
                    }
                }

                // The panel is not where we left it. As of ceb2a58 the KOReader
                // in this image drives the same two backlight nodes we do,
                // 0-0036 warm and 1-0036 cool, through its own frontlight
                // controls, and it does not restore the previous level on exit.
                // publish_static says it reads things that cannot change while
                // the launcher runs, and the frontlight is no longer one of
                // them: without this line the glass sits at KOReader's level
                // while the Frontlight page and the quick-settings sheet both
                // draw the pre-launch values, and nothing writes the hardware
                // until the reader drags a slider, at which point the light
                // jumps to a number from before the app ran.
                //
                // It goes here, on the return, and NOT into publish_volatile
                // below. That runs on every navigation too, and on those the
                // launcher is the only thing that has touched the frontlight,
                // so the UI is the authority. Re-reading there would break the
                // off switch: it commands both channels to zero while the UI
                // holds the level and warmth the switch has to restore, and a
                // dark panel has no colour to read back.
                adopt_frontlight(&ui);
                natural_step.set(None);
                apply_natural(&ui, &home.borrow(), &natural_step);

                // Re-read the geometry rather than assuming it survived. An
                // app owns the panel while it runs and may set a mode of its
                // own, and a frame blitted through stale geometry is a correct
                // frame in the wrong shape - which looks like a rendering bug
                // and is not one.
                let (nw, nh) = framebuffer.logical_size();
                if (nw, nh) != (lw, lh) {
                    say!(
                        "libra2-launcher2: panel geometry changed across {}: portrait \
                         {lw}x{lh} -> {nw}x{nh} (fb {}x{} {}bpp line={}). Resizing.",
                        app.name,
                        framebuffer.xres,
                        framebuffer.yres,
                        framebuffer.bpp,
                        framebuffer.line_length
                    );
                    lw = nw;
                    lh = nh;
                    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
                    frame = vec![Rgb565Pixel(0xffff); lw * lh];
                }

                // Everything the reader touched INSIDE the app is still queued
                // on our evdev nodes: we never closed them. Replaying it would
                // relaunch whatever the last tap happened to land on, before
                // the home screen had even repainted. Throw the backlog away.
                let discarded = inputs.poll().len();
                if discarded > 0 {
                    say!("libra2-launcher2: discarded {discarded} queued events");
                }
                // The app owned the screen; take it back and rescan, which is
                // the contract's return-to-launcher loop.
                *apps.borrow_mut() = scan_apps();
                restack();
                // The app list just changed under the pager, so a page number
                // from the old list can point past the end of the new one.
                // `restack` above republished it, which clamps it; this is the
                // reader's own place in a list that may have lost the row they
                // were looking at, and the first page is the honest answer.
                ui.invoke_apps_paged(0);
                // AND THE PRESSED PLATE COMES BACK UP (round 24). The
                // inversion is the acknowledgement of a launch and the launch
                // is over; it is cleared here, at the one place every app
                // returns through, and the index it held was into a list that
                // has just been rescanned anyway.
                ui.set_apps_pressed_row(-1);
                // AND THE POWERED-OFF FACE, because the app that just gave the
                // panel back may have been our reader.
                //
                // ROUND 37: THIS IS A CHECK AND NOT A COMPOSITION. The reader
                // pre-renders the face in the background after its first frame
                // and writes down what it made it from, so what happens here
                // on the way back from a book is two small file reads that
                // agree. It still composes one when nothing else has - a
                // KOReader that changed nothing, a face that was reflashed
                // away underneath - because the halt has no launcher to ask.
                refresh_off_face(covers_full_screen.get(), "back from an app");
                // AND THE SLEEPING FACE (round 14o part B), for the same
                // reason and at the same moment: the app that just gave the
                // panel back was very likely our reader, and the page it left
                // on is what the next sleep has to draw. The look is at the
                // foot of this pass, after everything that paints.
                face_stale.set(true);
                // AND HOME'S ROW AND ITS TWO CARDS, for the same reason and at
                // the same moment: the app that just gave the panel back was
                // very likely our reader, and it writes a book's Home record
                // and its own reading total on the way out of every book. This
                // is the first moment the launcher can see either.
                //
                // And the menu goes with them. It was opened on a book in a
                // list that has just been rebuilt, so leaving it up would be a
                // box pointing at whatever is now in that slot.
                close_menu(&ui, &menu_on);
                // ROUND 37: AND WHETHER THE CARD ITSELF MOVED, taken off the
                // walk `refresh_books` either does or does not do. On the way
                // back from a book it did not, and My Library's own walk of
                // every book on the card is skipped with it.
                let walks_before = walked.borrow().walks();
                // THE HERO IS THE CURRENT READ AGAIN. The carousel's index is
                // where the reader left it when they tapped a neighbour, and
                // the row is rebuilt below by recency, so after a book the old
                // index named whichever book now sat in that slot (6 September
                // 2026: All About Love closed, Project Hail Mary centred). The
                // refresh clamps the index, so it goes to the head first.
                carousel.set(0);
                refresh_books();
                let card_moved = walked.borrow().walks() != walks_before;
                publish_cards();
                // And the card may have changed under My Library: the app that
                // just exited was very likely writing to it.
                {
                    let s = shelf.borrow();
                    let mut lib = manage.borrow_mut();
                    lib.notice.clear();
                    lib.pending_delete = None;
                    lib.fill(&s.books, s.sort);
                    publish_manage(&ui, &lib, &apps.borrow());
                }
                // AND MY LIBRARY, for the same reason and one more of its own:
                // the app that just exited was very likely the reader, and a
                // book it was in has a new percentage and may now be finished.
                {
                    let data = face::dir(card_is_mounted());
                    let mut s = shelf.borrow_mut();
                    s.notice.clear();
                    s.menu = Menu::None;
                    s.details = None;
                    s.adding = None;
                    s.pending_remove = None;
                    // AN APP HAS RUN, so any reading record on the card may
                    // have been written - and on the way back from a BOOK one
                    // certainly has. Round 38's cache of them is dropped here
                    // and nowhere else in this block.
                    s.records_may_have_moved();
                    s.rescan_or_reread(Some(&data), card_moved);
                    drop(s);
                    publish_shelf(&ui, &mut shelf.borrow_mut());
                }
                ui.set_confirm_name("".into());
                // And no sheet either. The card has just been read and written
                // by something else, so the identity the sheet captured is
                // very likely stale, and a rename sheet hanging over a listing
                // that has changed underneath it is the exact thing
                // files::rename's freshness check exists to refuse.
                *renaming.borrow_mut() = None;
                close_keyboard(&ui, &board);
                ui.set_manage_page(0);
                inhibit.borrow_mut().clear();
                // An app ran for minutes or hours, so the battery, the clock
                // and the free space on the card have all moved. This is the
                // other place volatile values are re-read, and it costs
                // nothing extra: a full repaint is happening regardless.
                publish_volatile(&ui);
                publish_time(&ui, &timepiece.borrow(), built);
                // And the weather with them. The crontab kept fetching while
                // the app had the screen, so the reading on disk is very
                // likely newer than the one this cell was drawn with, and any
                // SIGUSR1 that arrived during the launch was collapsed into
                // the one flag above.
                publish_weather(&ui, &wx.borrow(), &home.borrow(), built, &stats_now.borrow());
                window.request_redraw();
                // The app owned the panel, so the glass holds ITS pixels while
                // our damage region describes only what OUR scene changed -
                // which can be nothing at all. Do not infer the screen is
                // clean from an empty region: draw one frame and blit every
                // row of it unconditionally.
                //
                // AND THIS IS THE FIRST PAINT AFTER THE REOPEN. The panel was
                // dropped for the whole of the launch so the driver's latch
                // could release for the app (panel.rs), and this fresh one has
                // never sent an update - so this is the ioctl that takes the
                // latch back. It is a GC16 full over the whole panel, which is
                // what another program's pixels are owed.
                //
                // UNLESS THE APP PARKED FOR A SLEEP, in which case this frame
                // is one nobody asked to see: the sleep card is about to
                // replace every row of it, and on this panel that would be two
                // full flashes for one press of the power key. The scene is
                // still published above, so the resume comes back to the right
                // screen; only the paint is skipped.
                //
                // Both a resident park and an app exit need a full clean:
                // the glass holds another app's pixels. Launcher transitions
                // retain full refreshes to avoid ghosting (round 70).
                if !sleeping {
                    window.draw_if_needed(|renderer| {
                        renderer.render(&mut frame[..], lw);
                    });
                    frame_screen = ui.get_screen().to_string();
                    screen_native = None;
                    let trigger = if released.is_some() {
                        refresh::Trigger::AppPark
                    } else {
                        refresh::Trigger::AppReturn
                    };
                    let back = screens.paint(&ui.get_screen(), trigger);
                    // Repaint the complete destination in one full update.
                    framebuffer.paint(refresh::for_reason(back), |paint| {
                        paint.frame(&frame, lw);
                    });
                    // Fold later signals into this completed content update.
                    // ROUND 14M: The
                    // app's own "the panel is free" signal is in flight or
                    // already standing, and the branch at the foot of this
                    // pass would answer it with a second whole-panel flash of
                    // this same screen. The stamp opens the window in which
                    // that signal is folded into this frame instead
                    // (`refresh::folds_into_the_return`). A pm request for the
                    // face in the same window is still drawn: that branch
                    // reads its file before either fold is asked.
                    return_frame_at.set(Some(Instant::now()));
                    *return_words.borrow_mut() = format!(
                        "back from {}, to {}",
                        app.name,
                        ui.get_screen()
                    );
                }
                // An app owned the panel, so anything the terminal thought was
                // on the glass is gone. It is not open while an app runs - the
                // launch came from a tile, which means the page was closed -
                // but the flag costs nothing and a wrong `false` here would
                // be a grid that never repaints.
                terminal.borrow_mut().full = true;
            }
        }

        // THE MEMORY FLOOR, and it is measured on a PARKED app and never on
        // one that is in front.
        //
        // A resident app is a bet that keeping a program alive is worth the
        // memory it holds, and this is where the bet is called in. The order
        // matters: the launcher takes the parked app down BEFORE the kernel
        // has to choose, because the kernel's choice is by badness and the two
        // fattest processes on this device are the launcher and the reader -
        // so an out-of-memory kill here is a black screen rather than a slow
        // open. libra2-ui/src/panel.rs carries where the floor is and why.
        if resident.borrow().is_some()
            && floor_checked.elapsed() >= std::time::Duration::from_secs(1)
        {
            floor_checked = Instant::now();
            // AND FIRST, WHETHER IT IS STILL THERE AT ALL (round 68d). A
            // parked reader can end without being asked - a SIGTERM from a
            // shell, or its own answer to one - and nothing here waited for
            // it, so it stayed in /proc as a zombie and this launcher went on
            // believing it was parked. One `waitpid(WNOHANG)` a second, and
            // only while something is parked. See `Resident::is_gone`.
            //
            // A REAPED RESIDENT IS GONE, so the pre-open is owed another go at
            // that book (item 5) - once, and not once a second. See
            // `reaped_book` above for the whole of that argument.
            let gone = resident.borrow_mut().as_mut().is_some_and(Resident::is_gone);
            if gone {
                resident.borrow_mut().take();
                if pre_opened.is_some() && reaped_book != pre_opened {
                    reaped_book.clone_from(&pre_opened);
                    pre_opened = None;
                }
            } else if let Err(why) = memory_allows_a_resident() {
                if let Some(r) = resident.borrow_mut().take() {
                    r.stop(&format!(
                        "{why}, so the memory it is holding goes back to the device"
                    ));
                }
            }
        }

        // Something outside this process wrote to the glass - the suspend
        // splash, on the resume that follows it (DEVIATIONS 237). The same
        // three lines the app-exit path above runs, for the same reason and
        // with the same warning attached: our damage region describes only
        // what OUR scene changed, which is very likely nothing at all, so do
        // not infer the screen is clean from an empty region. Draw one frame
        // and blit every row of it unconditionally.
        //
        // The flag is taken rather than read, so one signal is one repaint.
        // BOTH FLAGS ARE TAKEN, and neither is allowed to short-circuit the
        // other. `a || b` would leave b set whenever a was true, and the next
        // pass would then repaint the whole panel a second time for a signal
        // that had already been answered - which is exactly the property round
        // 7e's guard exists to hold.
        // The low-battery file, on the pass a SIGUSR2 wakes. Taken rather than
        // read, so one signal is one re-read; and it is READ rather than
        // believed, because the signal is sent for the removal as well as for
        // the write and only the file says which this was.
        //
        // BEFORE the sleep card and the repaint below, deliberately: if both
        // signals landed in one pass, the warning is a property change that the
        // frame about to be drawn carries for free.
        //
        // NOT WHILE THE SLEEP CARD IS UP, and the short circuit is the whole of
        // that: the flag is left standing rather than taken, so the re-read
        // happens on the pass after the resume instead. pm is counting down to
        // a write to /sys/power/state, and a card raised now would be part of
        // the frame the panel holds, unpowered, until somebody picks the device
        // up - over a battery reading taken before it slept.
        if !sleep_cycle.showing() && take_battery_news() {
            read_low_battery(&ui, &mut low_battery, &run_dir);
        }

        // Charging can change without a percentage change or navigation.
        // Slint invalidates only changed properties; unchanged polls draw nothing.
        if !sleep_cycle.showing() && battery_checked.elapsed() >= std::time::Duration::from_secs(5) {
            battery_checked = Instant::now();
            publish_battery(&ui);
        }
        let mut panel_dirty = take_panel_dirty();
        let rotation_recheck = recheck_orientation.replace(false);

        // THE SLEEP THAT NEVER HAPPENED (round 14l, docs/power/sleep.md 17.5).
        //
        // `pm suspend` is reaped here and nowhere else. On the ordinary cycle
        // it ends seconds after the resume it already signalled, the hold was
        // let go at the face, and this is one waitpid with WNOHANG and no
        // words. The case worth having is the other one: pm ended without ever
        // asking for the face, which means nothing was drawn and nothing
        // slept, and pm's own rule for that is to send NO signal at all -
        // rightly, because a bare SIGUSR1 there is "repaint your whole panel"
        // and with a reader parked that is Home replacing a book for no
        // reason.
        //
        // But the panel is this launcher's and a parked reader is waiting for
        // it, and only this process can hand it over. So the sleep is entered
        // into the cycle as one that never happened and the resume route runs:
        // the same hand-over, the same signal, the same one way home - with
        // the frame at the end of it marked as what it is rather than as a
        // wake's. `Cycle::never_happened` carries the argument.
        if !pm_runs.is_empty() {
            let mut still: Vec<std::process::Child> = Vec::new();
            let mut ended: Vec<String> = Vec::new();
            for mut child in pm_runs.drain(..) {
                match child.try_wait() {
                    Ok(Some(status)) => ended.push(status.to_string()),
                    Ok(None) => still.push(child),
                    Err(e) => {
                        // Loud, and it counts as ended: a child this loop
                        // cannot ask about is a child it must not wait on for
                        // ever.
                        say!(
                            "libra2-launcher2: sleep: cannot ask after {} suspend: {e}. \
                             Treating it as ended, so this launcher paints again.",
                            power::PM
                        );
                        ended.push(format!("unknowable ({e})"));
                    }
                }
            }
            pm_runs = still;
            if pm_runs.is_empty() && !ended.is_empty() && sleep_coming.over() {
                say!(
                    "libra2-launcher2: sleep: {} suspend ended ({}) without ever asking for \
                     the face, so nothing slept and nothing was drawn. The panel goes back \
                     the way a resume does.",
                    power::PM,
                    ended.join(", ")
                );
                sleep_cycle.never_happened(&ui.get_screen());
                panel_dirty = true;
            }
        }

        // SIGUSR1 HAS A FIFTH SENDER, AND IT IS ASKED A QUESTION FIRST.
        //
        // pm signals on the way INTO a sleep as well as on the way out of one,
        // and the difference between the two is a file rather than a signal:
        // /run/libra2-sleep-card is there for the request and gone for the
        // resume (docs/power/sleep.md section 6 item 1). So the file is read
        // BEFORE the repaint decision, because a repaint of the reader's screen
        // is exactly the wrong answer to a request for the sleeping face.
        //
        // What this costs on every OTHER SIGUSR1 - the weather, the orientation
        // daemon, the resume itself - is one stat of a file that is not there.
        let sleep_asked = if panel_dirty {
            power::requested(&run_dir)
        } else {
            None
        };

        if let Some(reason) = sleep_asked {
            cloud.borrow_mut().pause();
            // THE HOLD ENDS HERE, on the request it was waiting for (round 14l
            // item 1). From this line on, `Cycle::showing` is what keeps the
            // loop off the glass, which is round 14j's rule and unchanged.
            if sleep_coming.over() {
                say!(
                    "libra2-launcher2: sleep: the face was asked for, and nothing has been \
                     drawn since {} parked for this sleep but the face itself",
                    resident
                        .borrow()
                        .as_ref()
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| "the app".to_string())
                );
            }
            // pm is counting down POWER_SLEEP_CARD_WAIT_MS for the ack, so
            // nothing else happens on this pass: no weather re-read, no
            // orientation follow, no repaint of the page underneath.
            show_sleep_card(
                &ui,
                &framebuffer,
                lw,
                &mut sleep_cycle,
                reason,
                &run_dir,
                &mut screens,
                covers_full_screen.get(),
                &mut ready_face,
            );
            // ROUND 14P PART A: AND THE SCREEN UNDER THE FACE GOES INTO THE
            // PANEL'S OWN LAYOUT NOW, so that the wake's frame is a copy.
            //
            // AFTER the acknowledgement, which `show_sleep_card` has just
            // written, and that order is the rule this whole round is built on:
            // `pm` writes to /sys/power/state the moment it sees that file, and
            // nothing may stand between the drive and it. What happens here
            // happens while `pm` is reading the battery and the two links
            // (round 14o part A, 2.2), on a buffer that cannot change again -
            // the face is on the glass and nothing renders until the resume.
            //
            // AND ONLY WHEN THE BUFFER IS THIS LAUNCHER'S OWN SCREEN.
            // `frame_screen` is empty after a launch, which is the sleep that
            // came from a book: that wake goes back to the reader, and the
            // reader has its own copy of this (`blit_last_frame`).
            if sleep_cycle.showing() && !frame_screen.is_empty() {
                let began = Instant::now();
                screen_native = Some(fb::Native::of(framebuffer.layout(), &frame, lw));
                say!(
                    "libra2-launcher2: sleep: {frame_screen} is kept in the panel's own layout \
                     for the wake, {} ms, after the ack and before the suspend",
                    began.elapsed().as_millis()
                );
            }
            // The grid is not in that picture, so the face has just covered
            // it. The next pass owes it every cell.
            terminal.borrow_mut().full = true;
            // And a turn that was waiting is PUT BACK rather than dropped. It
            // was taken out of the cell above before this branch was chosen, and
            // the branch below is the only thing that acts on it, so without
            // this a device turned in the same instant it was sent to sleep
            // would wake up in the orientation it was in before.
            if rotation_recheck {
                recheck_orientation.set(true);
            }
        } else if sleep_coming.holding() {
            // ROUND 14L ITEM 1: A SLEEP IS COMING AND THE FACE IS THE ONLY
            // FRAME IT GETS.
            //
            // This is the signal the bench caught: the reader's own park,
            // "the panel is not where you left it", arriving 144 ms before pm
            // had written a request file for the branch above to find. The
            // ordinary answer to it is a whole-panel GC16 of this launcher's
            // own screen, and on build 460 that is exactly what went down -
            // Home, between the book and the sleeping face, on a device that
            // was being put on a shelf.
            //
            // So this pass draws nothing at all, for the sleep branch's own
            // reasons: no weather re-read, no orientation follow, no repaint.
            // A turn that was waiting is PUT BACK rather than dropped, exactly
            // as it is above, so a device turned in the same instant it was
            // sent to sleep still wakes up the way round it now is.
            if panel_dirty || rotation_recheck {
                say!(
                    "libra2-launcher2: sleep: a SIGUSR1 while a sleep is on its way, so \
                     nothing repaints: the face is the only frame this sleep gets"
                );
                if rotation_recheck {
                    recheck_orientation.set(true);
                }
            }
        } else if panel_dirty || rotation_recheck {
            // ROUND 14K ITEM 4: IS THIS SIGNAL PART OF A WAKE THAT HAS ALREADY
            // DRAWN ITS FRAME?
            //
            // The wake wakes more than the panel. `libra2-weather` and
            // `libra2-orientd` come back with the device and both signal, and
            // build 449's log has three of those inside five seconds of one
            // press, each of them a whole panel repainted on top of the wake's
            // own. So a signal inside `refresh::WAKE_FOLD` of the wake's frame
            // is FOLDED INTO IT: its files are still re-read and its values
            // still published, and the pass that paints them is the ordinary
            // top-of-pass one, which is a partial over the cell that changed
            // rather than a second flash over the page.
            //
            // What is NOT folded is a signal that brings something the wake's
            // frame could not have carried: a resume of its own, and a turn
            // the panel really made. Both are decided below, after the files
            // have been read, because neither can be known before.
            let since_the_wake = wake_frame_at.get().map(|t| t.elapsed());
            // SIGUSR1 HAS FOUR SENDERS NOW, and this is the conservative
            // reading of the three that reach here. pm sends it on resume and
            // means "the panel is not where you left it";
            // /usr/sbin/libra2-weather sends it when it has written a new
            // forecast and means "there is something new to read";
            // /usr/sbin/libra2-orientd sends it when the device has been
            // turned. One signal cannot say which, so both files are re-read -
            // cheap, and correct for all three. Resume and orientation retain
            // their full-panel path; only a confirmed weather-only pass uses
            // the renderer's damage below.
            //
            // The fourth is pm on the way INTO a sleep, and it never reaches
            // here: it is answered by the branch above, which is why that
            // branch reads its file first.
            //
            // The fetcher signals only when its response changes. Redundant
            // notifications also remain harmless: no render damage means no
            // panel submission on the weather-only path.
            publish_weather(&ui, &wx.borrow(), &home.borrow(), built, &stats_now.borrow());

            // THE DEVICE MAY HAVE JUST WOKEN UP. If the card was on the glass
            // then this signal is pm's resume, and what the reader is owed is
            // the page they left rather than the sleeping face - and the values
            // on it re-read, because a sleep can last a fortnight and the
            // charge, the free space and the address on About are all older
            // than the frame. The clock is not here: the minute block earlier
            // in this same pass has already republished it, and it reads the
            // clock rather than counting.
            //
            // AND WHETHER IT DID IS THE WHOLE OF WHAT THIS REPAINT ASKS THE
            // DRIVER FOR. A resume is a page change: the glass is carrying the
            // sleep card or the suspend splash and every pixel of it has to be
            // replaced, so it takes the GC16 flash. A turn is the same, for
            // the same reason. A forecast is NOT: nothing on the page has been
            // replaced, one cell has new words in it, and flashing the
            // reader's home screen because the weather moved is exactly the
            // thing this must not do. See libra2-ui/src/refresh.rs.
            let mut trigger = refresh::Trigger::Weather;
            // The wake's frame belongs to the BOOK rather than to this
            // launcher, and this pass therefore draws nothing at all. Set only
            // in the one arm below that really has a parked reader to hand the
            // panel to.
            let mut into_the_book = false;
            // AND WHETHER A FACE OF OURS IS WHAT THIS PASS IS REPLACING, which
            // is what makes the frame a wake's rather than an ordinary screen
            // change (round 14l, docs/power/sleep.md 17.5). It is read twice
            // below, by the white pass and by the line the bench subtracts pm's
            // `awake_at` from, and neither is owed to a sleep that never
            // happened.
            let mut over_a_face = false;
            if let Some(back) = sleep_cycle.resumed() {
                over_a_face = back.face_was_up;
                // ROUND 53, ITEM 3: THE PIN, on every wake and only on a wake.
                // The page the reader left, and the parked reader's frame if
                // the sleep was a book's, wait behind the sheet; the loop
                // puts them back when the digits are right.
                if back.face_was_up
                    && home.borrow().lock.armed()
                    && !lock_cleared_by_file(&home, &store)
                {
                    lock_sheet.borrow_mut().begin(
                        LockPurpose::Unlock,
                        LockAfter { screen: back.screen.clone(), resident: resume_resident.get() },
                    );
                    resume_resident.set(false);
                    ui.set_screen("lock".into());
                    publish_lock(&ui, &lock_sheet.borrow(), now_seconds());
                    say!("libra2-launcher2: lock: the PIN is asked for on this wake");
                } else {
                    ui.set_screen(back.screen.clone().into());
                }
                publish_volatile(&ui);
                trigger = refresh::Trigger::Resume;
                // WHETHER ANYTHING SLEPT, AND IT IS A FACT ABOUT THE GLASS
                // (round 14l, docs/power/sleep.md 17.5). With the face up this
                // is a wake and the frame that follows is the wake's frame.
                // With no face this route was taken because `pm` ended without
                // ever asking for one: nothing slept, nothing of ours was
                // drawn, and the panel still has to go back to the parked app
                // - but the page it draws is its own page over its own page,
                // and calling that a wake would be a lie in two logs.
                if !back.face_was_up {
                    say!(
                        "libra2-launcher2: sleep: nothing slept and no face was drawn, so \
                         this is the resume route without a wake in it: the panel goes back \
                         to {}",
                        resident
                            .borrow()
                            .as_ref()
                            .map(|r| r.name.clone())
                            .unwrap_or_else(|| back.screen.clone())
                    );
                }
                // AND THE PAGE, when the sleep was one a book asked for.
                //
                // "on resume the reader repaints its page, a SIGUSR2 without a
                // new book" - the brief's own sentence. It goes through
                // `pending` rather than straight to `launch` so the resume is
                // the same route a tap is: one launch site, one hand-over,
                // one card.
                if resume_resident.take() {
                    let want = resident
                        .borrow()
                        .as_ref()
                        .map(|r| (r.dir.clone(), r.book.clone()));
                    match want.and_then(|(dir, book)| {
                        app_at(&apps.borrow(), &dir).map(|i| (i, book))
                    }) {
                        Some((i, book)) => {
                            // ROUND 14K ITEM 2: THE LAUNCHER DOES NOT PAINT.
                            //
                            // A sleep that came from a book wakes into the
                            // book, and the frame the reader is owed is their
                            // page. Repainting this launcher's own screen
                            // first would put a whole GC16 flash of a screen
                            // nobody asked to see between the button and the
                            // page - which is what build 449 did, and it cost
                            // 400 ms of the wake plus the quarter second of
                            // poll that followed it.
                            //
                            // So `into_the_book` holds every paint on this
                            // pass, `waking_into_the_book` holds the top of
                            // the NEXT one (the face is still on the glass and
                            // must stay there), and `press_on` takes the wait
                            // between them to nothing. The launch site is one
                            // pass away and its resume arm sends the SIGUSR2
                            // before it waits for anything, so nothing between
                            // the signal from pm and the signal to the reader
                            // blocks or sleeps.
                            into_the_book = true;
                            waking_into_the_book.set(true);
                            press_on = true;
                            say!(
                                "libra2-launcher2: sleep: awake again, and the sleep was a \
                                 book's, so nothing here repaints: {} draws {}",
                                resident
                                    .borrow()
                                    .as_ref()
                                    .map(|r| r.name.clone())
                                    .unwrap_or_else(|| "the reader".to_string()),
                                if back.face_was_up {
                                    format!(
                                        "the wake's frame, {}",
                                        refresh::wake_frame_words()
                                    )
                                } else {
                                    "its own page again, over a sleep that never happened"
                                        .to_string()
                                }
                            );
                            // What is parked is already open, so the kind is
                            // the one it was handed and the path is what says
                            // so (round 49).
                            let kind = book.as_deref().map(parked_kind);
                            *pending.borrow_mut() = Some(Launch {
                                app: i,
                                file: book,
                                to: String::new(),
                                // The screen the sleep began on, which this
                                // pass has just put back. The book is about to
                                // cover it and this is where it uncovers to.
                                from: ui.get_screen().to_string(),
                                kind,
                                // THE WORD IS ABOUT THE GLASS. `wake=deep`
                                // tells the reader its page is the first frame
                                // after a sleep, which decides one line of its
                                // log and, on a build that asks for one, a
                                // white pass in front of the page. A sleep
                                // that never happened drew nothing over that
                                // page, so it is neither.
                                wake: back.face_was_up,
                            });
                        }
                        None => say!(
                            "libra2-launcher2: the sleep was a book's but nothing is parked \
                             any more, so this resume is an ordinary one"
                        ),
                    }
                }
                if !into_the_book {
                    say!(
                        "libra2-launcher2: sleep: awake again, back to {}",
                        back.screen
                    );
                }
            } else if rotation_recheck {
                trigger = refresh::Trigger::Orientation;
            }

            // The orientation, and it goes BEFORE the redraw request rather
            // than after: turning the panel resizes the Slint window and
            // reallocates the frame, and a redraw asked for against the old
            // size would be rendered into a buffer that no longer exists.
            //
            // Guarded by the switch. With Auto rotate off the file is not
            // even read: the daemon is not running, so anything still there
            // is a reading from before the reader turned it off, and acting
            // on it would be the screen moving after they asked it not to.
            let mut turned = false;
            if auto_rotate.get() {
                if let Some(o) = published_orientation() {
                    turned = follow_orientation(
                        &ui,
                        &mut framebuffer,
                        &window,
                        &mut frame,
                        &mut lw,
                        &mut lh,
                        o,
                    );
                }
            }

            // ITEM 4'S FOLD, ASKED HERE BECAUSE THIS IS THE FIRST POINT AT
            // WHICH EVERYTHING IT DEPENDS ON IS KNOWN: what this signal turned
            // out to be, and whether the panel really moved under it.
            // `refresh::folds_into_the_wake` is the rule and carries the two
            // things it deliberately will not fold.
            let folded = refresh::folds_into_the_wake(since_the_wake, trigger, turned);
            // ROUND 14M'S FOLD, the same question measured from the launch
            // site's frame: the signal an app sends as it hands the panel back
            // arrives after that frame has gone down, and the frame already
            // carried everything the signal could bring.
            let since_the_return = return_frame_at.get().map(|t| t.elapsed());
            let folded_return = refresh::folds_into_the_return(since_the_return, trigger, turned);
            if into_the_book {
                // Nothing. The face stays on the glass until the reader
                // replaces it, which is the whole of item 2.
            } else if folded_return {
                say!(
                    "libra2-launcher2: {}: one frame. The app's own signal {} ms after it was \
                     folded into it and nothing repaints",
                    return_words.borrow(),
                    since_the_return.map_or(0, |d| d.as_millis())
                );
            } else if folded {
                say!(
                    "libra2-launcher2: SIGUSR1 {} ms after the wake's frame, so it is folded \
                     into it: the files were re-read and nothing repaints",
                    since_the_wake.map_or(0, |d| d.as_millis())
                );
            } else if trigger == refresh::Trigger::Resume
                && over_a_face
                && !turned
                && frame_screen == ui.get_screen().as_str()
            {
                // ROUND 14O PART B: THE WAKE'S FRAME IS A BLIT AND NOT A
                // RENDER.
                //
                // The scene has not changed since the sleep. The buffer holds
                // a render of this very screen - `frame_screen` is written
                // down at every render in this file and cleared by every launch
                // - so a second software render of 1264 by 1680 would produce
                // the same pixels it already holds, and on the bench that was
                // 230 ms of a wake that a reader is standing over. What the
                // glass needs is those pixels driven with the wake's GC16, and
                // that is one blit.
                //
                // WHAT IT DOES NOT CARRY IS THE VOLATILE CELLS. The charge,
                // the free space and the clock were re-read a few lines above
                // and are properties on a window that is still dirty; nothing
                // here renders, so that damage survives to the top of the next
                // pass, which draws it as the ordinary partial over the cells
                // that moved. Two updates, and the second is a cell rather
                // than a panel.
                //
                // AND IT IS REFUSED THE MOMENT ANYTHING COULD HAVE MOVED. A
                // turn resizes the surface, and a screen the buffer does not
                // hold is a buffer that would blit the wrong page: both fall
                // through to the render below.
                //
                // AND THE BLIT ITSELF IS A COPY (round 14p part A) when the
                // screen was put into the panel's layout at the sleep, which
                // is every wake that came from this launcher's own screen.
                // What is left when it was not - a sleep this build could not
                // convert for, or a buffer replaced since - is the rotated
                // blit this arm always did, and the log says which.
                let began = Instant::now();
                let native = screen_native.take().filter(|n| n.fits(&framebuffer));
                let woken = screens.paint(&ui.get_screen(), trigger);
                if refresh::WAKE_CLEARS_FIRST {
                    let clear = refresh::for_reason(refresh::Reason::WakeClear);
                    if let Some(marker) = framebuffer.paint(clear, |paint| paint.white()) {
                        if let Err(e) = framebuffer.wait_for_update(marker) {
                            say!(
                                "libra2-launcher2: wake: the white pass could not be waited \
                                 for ({e}), so the page behind it may land on a panel that \
                                 is still clearing"
                            );
                        }
                    }
                }
                let mut copied = false;
                framebuffer.paint(refresh::for_reason(woken), |paint| {
                    copied = match &native {
                        Some(n) => paint.frame_native(n),
                        None => false,
                    };
                    if !copied {
                        paint.frame(&frame, lw);
                    }
                });
                say!(
                    "libra2-launcher2: sleep: the wake's frame is this launcher's own screen, \
                     blitted rather than rendered in {} ms ({}), {}",
                    began.elapsed().as_millis(),
                    if copied {
                        "one copy of the panel's own bytes"
                    } else {
                        "rotated at the wake, with no surface kept in the panel's layout"
                    },
                    refresh::wake_frame_words()
                );
                // The grid is not in that buffer, so the blit has just painted
                // paper over it. The next pass owes it every cell.
                terminal.borrow_mut().full = true;
            } else if trigger == refresh::Trigger::Weather && !turned {
                // Weather never covered the glass with another screen. Use
                // Slint's damage, including no damage for an unchanged signal;
                // wakes, rotations and screen transitions still clean fully.
                window.request_redraw();
                let reason = screens.paint(&ui.get_screen(), trigger);
                let zones = twotone::for_page(&ui, dither, lw, lh);
                if draw_and_blit(&window, &framebuffer, &mut frame, lw, lh,
                    &zones, refresh::for_reason(reason), false).0 {
                    terminal.borrow_mut().full = true;
                }
                frame_screen = ui.get_screen().to_string();
                screen_native = None;
            } else {
                say!("libra2-launcher2: SIGUSR1: repainting the whole panel");
                window.request_redraw();
                window.draw_if_needed(|renderer| {
                    renderer.render(&mut frame[..], lw);
                });
                frame_screen = ui.get_screen().to_string();
                screen_native = None;
                let woken = screens.paint(&ui.get_screen(), trigger);
                // ROUND 14K ITEM 3: THE WAKE'S OWN FRAME MAY OPEN WITH A WHITE
                // PASS, and on this build it does not.
                //
                // `refresh::WAKE_CLEARS_FIRST` is the one word, and its own
                // comment is the argument for the default: on this driver a
                // GC16 FULL drives every pixel of its rect whatever was there
                // before, so the flash that puts the page up is already the
                // scrub. When it is switched on, the white goes down first as
                // its own named update and is WAITED FOR - two updates that
                // are not waited between are one update as far as the glass is
                // concerned, and the second would simply overwrite the first
                // in the mapping.
                if woken == refresh::Reason::Resume && over_a_face && refresh::WAKE_CLEARS_FIRST {
                    let clear = refresh::for_reason(refresh::Reason::WakeClear);
                    if let Some(marker) = framebuffer.paint(clear, |paint| paint.white()) {
                        if let Err(e) = framebuffer.wait_for_update(marker) {
                            say!(
                                "libra2-launcher2: wake: the white pass could not be waited \
                                 for ({e}), so the page behind it may land on a panel that \
                                 is still clearing"
                            );
                        }
                    }
                }
                framebuffer.paint(refresh::for_reason(woken), |paint| {
                    paint.frame(&frame, lw);
                });
                if woken == refresh::Reason::Resume {
                    if over_a_face {
                        say!(
                            "libra2-launcher2: sleep: the wake's frame is this launcher's own \
                             screen, {}",
                            refresh::wake_frame_words()
                        );
                    } else {
                        say!(
                            "libra2-launcher2: sleep: nothing slept, and this frame is the \
                             screen the sleep came from going back up once"
                        );
                    }
                }
                // The grid is not in that render, so the whole-panel repaint
                // has just painted paper over it. The next pass owes it every
                // cell.
                terminal.borrow_mut().full = true;
            }

            // WHEN THE WAKE'S FRAME HAPPENED, which is what item 4's window is
            // measured from and what the bench subtracts pm's `awake_at` from.
            //
            // Both routes stamp it, and the trigger is what says a wake
            // happened at all: the launcher's own repaint just above, and the
            // reader's page, which begins within a millisecond of this line
            // because the hand-over is the next thing this loop does. A
            // forecast or a turn does not stamp it - neither is a wake, and
            // either one opening a fold window would swallow the repaint the
            // one after it is owed.
            //
            // AND ONLY WHEN A FACE OF OURS WAS REPLACED (round 14l). The fold
            // window exists because the daemons wake with the device and
            // signal within a second or two of the frame; a sleep that never
            // happened woke nobody, so a window opened there would swallow the
            // next ordinary signal for two seconds and repaint nothing for it.
            if trigger == refresh::Trigger::Resume && over_a_face {
                wake_frame_at.set(Some(Instant::now()));
            }
        }

        // Round 73: one bounded card slice after waiting for the first frame.
        // Keep cached models until reconciliation is complete; no partially walked
        // library may delete a collection or invalidate a saved plate.
        if boot_pending.get() && sharer.borrow().card_spoken_for() { boot_walk = None; }
        if boot_pending.get() && boot::ready(boot_frame_waited, card_up, press_on,
            sharer.borrow().card_spoken_for()) {
            if !card_is_mounted() {
                boot_walk = None;
                boot_pending.set(false);
                home_on_card.borrow_mut().clear();
                refresh_books();
                shelf.borrow_mut().rescan(None);
            } else {
                let walk = boot_walk.get_or_insert_with(|| {
                    say!("libra2-launcher2: boot: starting bounded card reconciliation by {} ms", startup.elapsed().as_millis());
                    boot::Walk::new(Path::new(sysfs::BOOKS_MOUNT), prefs::MACHINERY)
                });
                if walk.step(64) {
                    let mut result = boot_walk.take().unwrap();
                    result.retain_unseen_on_error(&home_on_card.borrow());
                    let count = result.books.len();
                    *home_on_card.borrow_mut() = result.books.clone();
                    walked.borrow_mut().walked(Some(result.stamp), count);
                    {
                        let mut s = shelf.borrow_mut();
                        s.mounted = true;
                        s.walked = Some(result.stamp);
                        if !result.failed && s.collections.prune(&result.books) > 0 { s.save_collections(); }
                        s.scanner.refresh(result.books);
                        s.rebuild(Some(&face::dir(true)));
                    }
                    // Use the just-reconciled list for this publish, then enable
                    // the existing change-triggered rescans for future events.
                    refresh_books();
                    publish_cards();
                    boot_pending.set(false);
                    if ui.get_screen() == "library" { publish_shelf(&ui, &mut shelf.borrow_mut()); }
                    say!("libra2-launcher2: boot: reconciled {count} books by {} ms; read errors={}", startup.elapsed().as_millis(), result.failed);
                }
            }
        }

        // THE SHELL'S OUTPUT WAKES THIS LOOP EXACTLY AS A FINGER DOES.
        //
        // No reader thread and no channel: the launcher is
        // unsafe-single-threaded Slint, so the PTY master joins the pollfd
        // array input.rs already builds and the block above drains it. With
        // the page closed the slice is empty and this is the wait it has
        // always been.
        // --- ROUND 38 ITEM 2: THE CURRENT READ IS OPEN BEFORE IT IS TAPPED ---
        //
        // AFTER A FRAME HAS BEEN ON THE GLASS, which `screens` is the record
        // of: at boot this is the pass after Home's first frame, and there is
        // no other moment it could be. A reader started before that frame
        // would be seconds of parsing on a single core in front of the one
        // thing this launcher owes a person who has just pressed the power
        // button.
        //
        // AND AT THE FOOT OF THE PASS, after everything that draws. `pre_open`
        // hands over no panel and draws nothing; what it does is fork, and a
        // fork halfway through a pass would be a page of a gesture spent
        // copying page tables.
        //
        // NOT WHILE A WAKE IS STILL OWED ITS FRAME. `waking_into_the_book` is
        // the two passes in which the glass is holding the sleeping face and
        // the parked reader's page is what replaces it; there is nothing to
        // pre-open in that window - a reader is already parked - and looking
        // is one comparison less to do while the device is coming back.
        // --- ROUND 14O PART B: THE FACE IS MADE BEFORE THE PRESS -----------
        //
        // AT THE FOOT OF THE PASS, after everything that draws, for the
        // pre-open's reason: a composition halfway through a pass is a page of
        // a gesture spent on a picture nobody has asked for yet.
        //
        // AFTER A FRAME HAS BEEN ON THE GLASS, which is the same guard and the
        // same reason: the first thing a launcher owes a device that has just
        // booted is Home, not a picture of a sleeping one.
        //
        // AND NEVER WHILE A SLEEP IS UNDER WAY. The face is on the glass and
        // `pm` is counting down to a write to /sys/power/state; recomposing
        // under it would be seconds spent on a device that is trying to stop.
        //
        // The look is two small file reads and a sysfs read, and it answers
        // nothing at all on the pass after the last one. What costs is the
        // composition behind it, and that happens only when the book, the
        // percentage, the covers switch, the gauge, the card or the geometry
        // has actually moved.
        if screens.has_painted()
            && !card_up
            && (face_stale.get() || face_looked.elapsed() >= FACE_LOOK)
        {
            face_looked = Instant::now();
            let why = if face_stale.replace(false) {
                "something it is made of moved"
            } else {
                "the idle look"
            };
            refresh_ready_face(
                &mut ready_face,
                &framebuffer,
                lw,
                lh,
                covers_full_screen.get(),
                why,
            );
        }

        // NO PRE-OPEN WHILE THE CARD IS SPOKEN FOR (round 68d, from the bench):
        // a reader started between the stand-down and the share, or while the
        // card is away, is the next holder the helper names. Said once each
        // way, because this is looked at once a second.
        let card_spoken_for = sharer.borrow().card_spoken_for();
        if sleep_art_checked.elapsed() >= std::time::Duration::from_secs(1) {
            sleep_art_checked = Instant::now();
            let image_work_allowed = card_is_mounted() && !card_spoken_for
                && !sleep_cycle.showing() && !sleep_coming.holding()
                && !shelf.borrow().scanner.busy()
                && face::Options::read(Path::new(face::HOME_CONF)).my_images
                && matches!(face_power(), face::Power::Charging(_) | face::Power::Charged | face::Power::Battery(20..=100));
            if sleep_art.tick(Path::new(libra2_ui::sleepimages::DIR), image_work_allowed) {
                face_stale.set(true);
            }
        }
        if card_spoken_for != pre_open_held_for_card {
            if card_spoken_for {
                say!("libra2-launcher2: nothing is opened before it is tapped while the card is being handed to a computer, until it is back");
            } else {
                say!("libra2-launcher2: the card is back, so a book may be opened before it is tapped again");
            }
            pre_open_held_for_card = card_spoken_for;
        }
        if screens.has_painted()
            && !boot_pending.get()
            && !waking_into_the_book.get()
            && !card_spoken_for
            && pre_open_looked.elapsed() >= PRE_OPEN_LOOK
        {
            pre_open_looked = Instant::now();
            let want = home_books.borrow().first().map(|b| b.path.clone());
            let has_reader = reader_app(&apps.borrow())
                .is_some_and(|i| apps.borrow()[i].resident);
            let answer = panel::pre_open(
                has_reader,
                resident.borrow().is_some(),
                pre_opened.as_deref(),
                want.as_deref(),
                // Asked only when the answer could still be yes: this is a
                // file the kernel composes on every read, and the two
                // questions in front of it cost nothing.
                if has_reader && resident.borrow().is_none() && pre_opened != want {
                    available_kb()
                } else {
                    None
                },
            );
            // SAID WHEN THE ANSWER CHANGES and not on every look, because this
            // is asked once a second for the life of the device. A launcher
            // that is not pre-opening says so once, with the reason, and says
            // it again when the reason is a different one.
            if pre_open_said.as_ref() != Some(&answer) {
                match (&answer, &want) {
                    (panel::PreOpen::Start, _) => {}
                    (other, Some(book)) => say!(
                        "libra2-launcher2: {} is not being opened before it is tapped: {}",
                        book.display(),
                        other.why()
                    ),
                    (other, None) => say!(
                        "libra2-launcher2: no book is being opened before it is tapped: {}",
                        other.why()
                    ),
                }
                pre_open_said = Some(answer.clone());
            }
            if answer == panel::PreOpen::Start
                && pre_open(&apps.borrow(), &home_books.borrow(), &resident, auto_rotate.get())
            {
                pre_opened = want;
            }
        }

        let mut extra: Vec<std::os::unix::io::RawFd> =
            terminal.borrow().session.as_ref().map(|s| s.fd()).into_iter().collect();
        if let Some(wake) = &signal_wake { extra.push(wake.fd()); }
        // A cap that is down owes the reader an unhighlight, so the wait is
        // cut to whatever is left of press::IDLE rather than the idle
        // quarter second. Without that a key lifted just after a poll began
        // would sit reversed for up to half a second, which is the sluggish
        // board this round is about. Never zero: a zero timeout is a spin.
        // A parked reader is not an active job. Helpers, scans and a held
        // touch retain the short cadence; quiet screens can stay asleep.
        let discovering = boot_pending.get() && boot::ready(boot_frame_waited, card_up,
            press_on, sharer.borrow().card_spoken_for());
        let work = discovering || signal_wake.is_none()
            || pressed_at.is_some()
            || sleep_coming.holding()
            || radio.borrow().child.is_some()
            || bluetooth.borrow().child.is_some()
            || timepiece.borrow().child.is_some()
            || updater.borrow().child.is_some()
            || adder.borrow().child.is_some()
            || returner.borrow().child.is_some()
            || sharer.borrow().child.is_some()
            || wifi_sharer.borrow().child.is_some()
            || calibre_link.borrow().child.is_some()
            || syncer.borrow().child.is_some()
            || timers.borrow().child.is_some()
            || annotation_export.borrow().is_some()
            || books.borrow().child.is_some()
            || books.borrow().dl.is_some()
            || wx.borrow().search.is_some()
            || wx.borrow().fetch.is_some()
            || !shelf.borrow().scanner.done()
            || !thumbs.borrow().done()
            || (ui.get_screen() == "home" && home_art.as_ref().is_some_and(|a|a.working()));
        let idle_wait = idle::wait_ms(
            work,
            slint::platform::WindowAdapter::window(window.as_ref()).has_active_animations(),
            slint::platform::duration_until_next_timer_update(),
        );
        let waiting = if board.pressed() == board::CLEAR {
            idle_wait
        } else {
            let gone = last_key.get().map_or(press::IDLE, |t| t.elapsed());
            (press::IDLE.saturating_sub(gone).as_millis().max(10) as i32).min(idle_wait)
        };
        #[cfg(feature = "keyscript")]
        let waiting = match script.as_ref().and_then(|s| s.wait_ms(Instant::now())) {
            Some(ms) => waiting.min(ms),
            None => waiting,
        };
        // ROUND 55: A SWEEP IN FLIGHT IS WORK THE READER IS WAITING FOR.
        // Sitting in poll() for a quarter of a second between slices would
        // turn a search of a hundred books into several seconds of nothing
        // happening, so the pass comes straight back, exactly as it does with
        // a key still down. It is not a spin: every pass reads its slice of
        // books and the sweep ends.
        let looking = finder.borrow().looking.is_some();
        let quiet = !work && !press_on && !looking && !discovering
            && terminal.borrow().session.is_none()
            && !slint::platform::WindowAdapter::window(window.as_ref()).has_active_animations()
            && slint::platform::duration_until_next_timer_update().is_none();
        idle_work.wait(quiet, || {
            inputs.wait(&extra, if press_on || looking || discovering { 0 } else { waiting });
        }).map_err(|error| format!("lost idle work ownership: {error}"))?;
    }
}

// ------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejected_catalogue_pages_stop_automatic_fetches_and_keep_loaded_rows() {
        for (tag, body) in [("html", Some("<html>Login required</html>")), ("missing", None)] {
            let card = Card::new(&format!("catalogue-{tag}"));
            let mut books = Catalogues::new(None, card.0.clone());
            books.helper = "/bin/true".into();
            books.feed_file = card.0.join("feed.xml");
            let first = "<feed><title>Books</title><link rel=\"next\" href=\"/page2\"/><entry><title>Alice’s Adventures</title></entry></feed>";
            books.page.enter("https://example.test/page1", opds::parse(first, "https://example.test/page1").unwrap());
            let next = books.page.wants_more().unwrap().to_owned();
            if let Some(body) = body { std::fs::write(&books.feed_file, body).unwrap(); }
            books.page.running = Some(opds::Job::More(next.clone(), opds::Join::After));
            let mut done = Command::new("/bin/true").spawn().unwrap();
            done.wait().unwrap();
            books.child = Some(done);

            assert!(books.poll_feed());
            assert!(books.child.is_none(), "a rejected response must not immediately refetch");
            assert!(books.page.running.is_none());
            assert_eq!(books.page.feed.entries.len(), 1);
            assert_eq!(books.page.feed.entries[0].title, "Alice’s Adventures");
            assert!(!books.page.notice.is_empty());
            assert_eq!(books.page.wants_more(), Some(next.as_str()), "manual retry remains available");
            assert!(!books.poll_feed(), "idle polling must not retry the failed request");

            std::fs::write(&books.feed_file, "<feed><entry><title>Second book</title></entry></feed>").unwrap();
            assert!(books.arrived(opds::Job::More(next, opds::Join::After)));
            assert_eq!(books.page.feed.entries.len(), 2);
            assert!(books.page.notice.is_empty());
        }
    }

    // --- the two idle timers, on a real filesystem ---------------------------
    //
    // libra2-launcher/src/power.rs proves the parser and the writer against strings. What is
    // proved here is the WIRING: that a pick reaches the card, that the file it
    // leaves behind is the reader's file with one line changed, and that a card
    // which has gone to a computer is refused rather than written over the top
    // of a partition the next flash destroys.

    /// A directory to be the card in, and a mount table of the test's own so
    /// the card can be taken out under a launcher that is already running.
    struct Card(PathBuf);

    impl Card {
        fn new(tag: &str) -> Card {
            let p = std::env::temp_dir()
                .join(format!("libra2-launcher2-timers-{}-{tag}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(p.join(prefs::MACHINERY)).expect("card");
            Card(p)
        }
        fn conf(&self) -> PathBuf {
            self.0.join(prefs::MACHINERY).join(power::CONF)
        }
        /// A mount table saying the card is, or is not, where it belongs.
        fn table(&self, mounted: bool) -> PathBuf {
            let path = self.0.join("proc-mounts");
            let text = if mounted {
                format!("/dev/mmcblk0p3 {} vfat rw,noatime 0 0\n", self.0.display())
            } else {
                String::new()
            };
            std::fs::write(&path, text).expect("mount table");
            path
        }
    }

    impl Drop for Card {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A stand-in for libra2-powerd. `true` is a daemon that took the reload;
    /// `false` is this image, where S45libra2-power is a stub and the reload
    /// has nobody to ask.
    const RELOAD_WORKS: &str = "/bin/true";
    const RELOAD_REFUSES: &str = "/bin/false";

    fn timers_at(card: &Card, mounted: bool, powerd: &str) -> IdleTimers {
        let table = card.table(mounted);
        let mut t = IdleTimers::new(&card.0, &table);
        t.powerd = powerd.to_string();
        t
    }

    #[test]
    fn a_pick_rewrites_one_line_of_the_readers_file_and_leaves_the_rest() {
        let card = Card::new("pick");
        let before = include_str!("../fixtures/power.conf");
        std::fs::write(card.conf(), before).expect("power.conf");

        let mut t = timers_at(&card, true, RELOAD_WORKS);
        assert_eq!(t.page.sleep, power::Timer::After(10), "the row opens on the default");
        assert_eq!(t.page.power_off, power::Timer::After(120));

        t.pick(power::Row::PowerOff, "30 minutes");
        let after = std::fs::read_to_string(card.conf()).expect("power.conf");
        assert_eq!(after, power::rewrite(before, "power_off_minutes", power::Timer::After(30)));
        assert_eq!(t.page.power_off, power::Timer::After(30));
        // And the reader's own note is still in there, which is the whole
        // reason this file is rewritten a line at a time.
        assert!(after.contains("I work over the cable"));

        // The reload that worked says nothing, which is what an ordinary
        // change looks like. reap() answers false either way here - nothing
        // changed - so what is waited for is the child going, not its verdict.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while t.child.is_some() && std::time::Instant::now() < deadline {
            t.reap();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(t.child.is_none(), "the reload never finished");
        assert_eq!(t.page.notice, "");

        // Setting the OTHER row now adds a line, because the fixture only
        // carries idle_minutes as a comment.
        t.pick(power::Row::Sleep, "Never");
        let after = std::fs::read_to_string(card.conf()).expect("power.conf");
        assert!(after.ends_with("idle_minutes = never\n"), "{after:?}");
        assert!(after.contains("#idle_minutes = 10"));
        assert_eq!(power::Timers::parse(&after).power_off, power::Timer::After(30));
    }

    #[test]
    fn a_refused_reload_is_the_daemons_sentence_and_not_a_failed_setting() {
        let card = Card::new("refused");
        std::fs::write(card.conf(), "idle_minutes = 5\n").expect("power.conf");
        let mut t = timers_at(&card, true, RELOAD_REFUSES);

        t.pick(power::Row::Sleep, "30 minutes");
        // The file has the new value in it BEFORE the daemon is asked, which is
        // why a refusal is not a failed setting: docs/apps.md section 7c.
        assert_eq!(
            std::fs::read_to_string(card.conf()).expect("power.conf"),
            "idle_minutes = 30\n"
        );
        // reap() is a try_wait: it says "not yet" until the child has actually
        // gone, which is what keeps the launcher's loop from blocking on a
        // fork. So this waits the way the loop does, one pass at a time.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut said = false;
        while std::time::Instant::now() < deadline {
            if t.reap() {
                said = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(said, "the refusal never came back");
        assert!(!t.page.notice.is_empty(), "a refusal with nothing said about it");
        assert_eq!(t.page.sleep, power::Timer::After(30), "the row still shows the new value");
    }

    #[test]
    fn a_card_that_has_gone_to_a_computer_is_refused_rather_than_written_past() {
        // /mnt/onboard with p3 away is an ordinary directory on p1, and a file
        // written there would look saved and would be destroyed by the next
        // flash. prefs::Store refuses the same write for the same reason.
        let card = Card::new("away");
        std::fs::write(card.conf(), "idle_minutes = 5\n").expect("power.conf");
        let mut t = timers_at(&card, true, RELOAD_WORKS);

        // The card leaves under a launcher that is already running.
        t.mounts = card.table(false);
        t.pick(power::Row::Sleep, "30 minutes");
        assert_eq!(
            std::fs::read_to_string(card.conf()).expect("power.conf"),
            "idle_minutes = 5\n",
            "the file was written with the card away"
        );
        assert_eq!(t.page.notice, NO_CARD);
        assert_eq!(t.page.sleep, power::Timer::After(5), "the row does not pretend");
    }

    #[test]
    fn a_word_the_chooser_never_offered_writes_nothing() {
        // The page and libra2-launcher/src/power.rs disagreeing about the list is a fault in
        // the pair, not a state a reader can reach, and it must not reach the
        // file as a guess.
        let card = Card::new("word");
        std::fs::write(card.conf(), "idle_minutes = 5\n").expect("power.conf");
        let mut t = timers_at(&card, true, RELOAD_WORKS);
        t.pick(power::Row::Sleep, "soon");
        assert_eq!(
            std::fs::read_to_string(card.conf()).expect("power.conf"),
            "idle_minutes = 5\n"
        );
        assert_eq!(t.page.sleep, power::Timer::After(5));
    }

    #[test]
    fn the_page_re_reads_the_file_because_a_computer_can_have_changed_it() {
        // The reader opens the page, takes the card to a computer, edits
        // power.conf there, brings it back and opens the page again. A launcher
        // showing what it read at boot would be showing them the setting they
        // had just changed away from.
        let card = Card::new("reread");
        std::fs::write(card.conf(), "idle_minutes = 5\n").expect("power.conf");
        let mut t = timers_at(&card, true, RELOAD_WORKS);
        assert_eq!(t.page.sleep, power::Timer::After(5));

        std::fs::write(card.conf(), "idle_minutes = never\n").expect("power.conf");
        t.reread();
        assert_eq!(t.page.sleep, power::Timer::Never);
        assert_eq!(t.page.power_off, power::Timer::After(60), "and the other row is the default");
    }

    #[test]
    fn a_negative_damage_origin_does_not_become_a_huge_usize() {
        // The regression this exists for: `origin.x as usize` on -5 gives a
        // number near usize::MAX, `x1` then clamps to the frame width, and
        // `&frame[x0..x1]` panics with start greater than end. Under
        // panic = "abort" that is a device that stops drawing.
        assert_eq!(span(-5, 10, 100), Some((0, 5)));
        // Ends exactly at the left edge, so there is nothing inside.
        assert_eq!(span(-1, 1, 100), None);
        // Wholly off the left edge: nothing to blit.
        assert_eq!(span(-20, 10, 100), None);
        // The widest thing an i32 origin and a u32 size can ask for, which
        // overflows i32 and must not overflow anything here.
        assert_eq!(span(i32::MIN, u32::MAX, 100), Some((0, 100)));
    }

    /// Words that must never reach the glass.
    ///
    /// Stock's own paragraphs are one plain sentence a reader understands:
    /// "Turning the frontlight off saves power." Ours drifted into talking to
    /// a developer instead - BT_DIS held low, suspend parked on this kernel,
    /// the power key belonging to the launcher - and the owner ruled that off
    /// the UI on 1 September. The engineering belongs in DEVIATIONS and in the
    /// comments beside the controls, both of which still carry every word of
    /// it.
    ///
    /// The multi-word entries are matched as plain substrings; the single
    /// words are matched on word boundaries, so "rebuilt" does not trip on
    /// "build" and "driven" does not trip on "driver".
    const FORBIDDEN: &[&str] = &[
        "kernel", "driver", "device tree", "DTS", "BT_DIS", "image", "build",
        "stack", "launcher", "sysfs", "ioctl", "panel latch", "parked",
        "wired", "this unit",
    ];

    /// Phrases that carry a forbidden word and are nonetheless right.
    ///
    /// One entry, and it is the version label: "0.7.0 (build 152)". "build" is
    /// banned as a bare word about the image, because "the build" is a thing
    /// only the people who make it say. "(build 152)" is different - it is a
    /// numbered label a reader quotes back when something is wrong, in the one
    /// place on the device where naming which one they have is the whole
    /// point.
    ///
    /// Nothing under ui/ trips it TODAY: the label is composed in Rust by
    /// format_build_label and arrives through the `version` property, so no
    /// .slint literal spells it. The entry is here so that writing it out in a
    /// literal - a placeholder in a preview, a heading - is not refused by a
    /// rule that was never about this.
    const ALLOWED: &[&str] = &["(build "];

    /// The two screens that own the board, and every one of them really is a
    /// keyboard surface.
    ///
    /// The set is small and the cost of it being wrong is quiet - a commit key
    /// with the wrong word on it - so it is written down as a test rather than
    /// left as two comparisons in the loop. Both of these draw a TextField with
    /// `autofocus: true`, which is what raises the board at all.
    #[test]
    fn the_screens_that_own_the_board_are_the_ones_with_a_field_on_them() {
        assert!(owns_board("search"));
        assert!(owns_board("wifi-login"));
        for other in ["home", "terminal", "settings", "library", "time", "update", "share"] {
            assert!(!owns_board(other), "{other}");
        }
        // And both of them are screens ui/app.slint really routes, spelled the
        // same way there.
        let app = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/app.slint"),
        )
        .expect("ui/app.slint");
        for screen in ["search", "wifi-login"] {
            assert!(
                app.contains(&format!("root.screen == \"{screen}\"")),
                "{screen} is not a screen this UI routes"
            );
        }
    }

    /// The sloped face round 9e shipped, and the rows that must be set in it.
    ///
    /// It is a source test rather than a rendering one on purpose. What can go
    /// wrong here is not that the glyphs are wrong - they are Noto's - but
    /// that the FILE stops being shipped, that the family name in the theme
    /// stops matching the family name in the file, or that a row quietly goes
    /// back to the upright face. All three are visible in the sources, and all
    /// three were how the first attempt failed.
    #[test]
    fn the_sloped_face_is_shipped_and_the_rows_that_need_it_ask_for_it() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let face = root.join("fonts/NotoSerifItalic-Regular.ttf");
        let bytes = std::fs::read(&face).unwrap_or_else(|e| panic!("{}: {e}", face.display()));
        assert!(bytes.len() > 100_000, "{} is {} bytes", face.display(), bytes.len());
        // The family name the theme asks for has to be the one in the file's
        // own name table, because the software renderer bakes its glyphs in by
        // family at compile time and a miss is silent: the text comes out
        // upright on the glass and right on a workstation.
        let name = b"N\0o\0t\0o\0 \0S\0e\0r\0i\0f\0 \0I\0t\0a\0l\0i\0c";
        assert!(
            bytes.windows(name.len()).any(|w| w == name),
            "the shipped face does not call itself Noto Serif Italic"
        );

        let theme = std::fs::read_to_string(root.join("ui/theme.slint")).expect("theme");
        assert!(theme.contains("import \"../fonts/NotoSerifItalic-Regular.ttf\";"));
        assert!(theme.contains("face-serif-italic: \"Noto Serif Italic\""));

        // And the rows that carry a value, a link word or a menu label ask for
        // it. ListRow's value is the one every settings page goes through.
        let chrome = std::fs::read_to_string(root.join("ui/chrome.slint")).expect("chrome");
        for want in [
            "text: root.value;\n        font-family: Theme.face-serif-italic;",
            "font-family: root.menu ? Theme.face-serif-italic : Theme.face-serif;",
        ] {
            assert!(chrome.contains(want), "chrome.slint has no {want:?}");
        }
        // Every one of the four rows round 9e added, and the chooser's list.
        for component in ["LinkRow", "PillRow", "DropRow", "DropList", "DropChip", "Pager"] {
            assert!(
                chrome.contains(&format!("export component {component} inherits")),
                "chrome.slint has no {component}"
            );
        }
    }

    /// One `out property <length> NAME: NNpx;` out of ui/theme.slint.
    ///
    /// The theme is deliberately NOT exported to Rust - see the head of
    /// ui/theme.slint for what exporting it did to the embedded font sizes -
    /// so a test about its numbers has to read the source, the way the harness
    /// in libra2-preview/src/main.rs types its own copies of them. Reading is better
    /// than typing: a number that moves in the theme moves here too, and only
    /// the RELATIONS below are asserted.
    /// The lines of a .slint block with its comments taken out.
    ///
    /// Needed because the checks below are about what the UI DRAWS, and every
    /// one of these blocks explains itself at length: the first version of
    /// this test tripped on the word "inversion" inside a paragraph about
    /// touch targets, and on a comment that named the grey it had just
    /// removed.
    fn code_only(block: &str) -> String {
        block
            .lines()
            .map(|l| match l.find("//") {
                Some(i) if l[..i].matches('"').count() % 2 == 0 => &l[..i],
                _ => l,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn theme_px(theme: &str, name: &str) -> f64 {
        let key = format!("out property <length> {name}:");
        let at = theme.find(&key).unwrap_or_else(|| panic!("ui/theme.slint has no {name}"));
        let rest = &theme[at + key.len()..];
        let end = rest.find(';').expect("a theme property ends in a semicolon");
        rest[..end]
            .trim()
            .trim_end_matches("px")
            .trim()
            .parse()
            .unwrap_or_else(|e| panic!("{name} is {:?}: {e}", rest[..end].trim()))
    }

    /// THE NOTCH AND THE ICON CANNOT DRIFT APART, whatever the icon's size.
    ///
    /// Round 16c grew Theme.bar-icon from 52 to 70 because stock's glyphs are
    /// that much bigger, and the reason that was safe is the arithmetic this
    /// test pins. The right-most icon is anchored so its RIGHT edge sits on the
    /// page margin, which puts its centre half a box inside; the notch is as
    /// wide as that half box less its clearance. Substitute and the two halves
    /// cancel: the notch's right end lands on page-w - margin -
    /// card-notch-clear whatever the box is, so a card can never be pushed over
    /// the margin by a bigger glyph.
    ///
    /// It is asserted over a range of sizes rather than at 70 alone, because
    /// the claim being made is that the relation holds at ANY size. A
    /// card-notch-w typed as a literal would pass at one of them and fail at
    /// the rest, which is exactly the drift this exists to prevent.
    #[test]
    fn the_card_notch_is_derived_from_the_bar_icon_and_clears_the_margin_at_any_size() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let theme = std::fs::read_to_string(root.join("ui/theme.slint")).expect("theme");

        // DERIVED, not typed. This is the half a comment cannot enforce.
        assert!(
            theme.contains(
                "out property <length> card-notch-w: 2 * (bar-icon / 2 - card-notch-clear);"
            ),
            "card-notch-w is no longer derived from bar-icon, so the two can drift"
        );
        assert!(
            theme.contains("out property <length> bar-slot0: page-w - margin - bar-icon / 2;"),
            "bar-slot0 no longer anchors the right-most icon on the page margin"
        );

        let page_w = theme_px(&theme, "page-w");
        let margin = theme_px(&theme, "margin");
        let clear = theme_px(&theme, "card-notch-clear");
        let pitch = theme_px(&theme, "bar-pitch");
        let icon = theme_px(&theme, "bar-icon");

        // The size this build ships, and the size it shipped before, and the
        // sizes in between and beyond. The relation is the point, not the 70.
        for &box_px in &[icon, 52.0, 40.0, 64.0, 70.0, 88.0] {
            let slot0 = page_w - margin - box_px / 2.0;
            let notch_w = 2.0 * (box_px / 2.0 - clear);
            assert!(notch_w > 0.0, "a {box_px}px icon leaves no notch at all");
            let right = slot0 + notch_w / 2.0;
            assert_eq!(
                right,
                page_w - margin - clear,
                "a {box_px}px icon puts the notch's right end at {right}, not \
                 {clear}px inside the card's right edge at {}",
                page_w - margin
            );
            // And the notch stays inside its own slot, so it points at one
            // icon rather than between two.
            assert!(
                notch_w <= pitch,
                "a {box_px}px icon gives a {notch_w}px notch, wider than the {pitch}px pitch"
            );
        }

        // The shipped size, checked against the two things it has to fit
        // between: the clock's two-tone zone on the left and the page margin
        // on the right.
        let slots = 6.0;
        let left_box = (page_w - margin - icon / 2.0) - (slots - 1.0) * pitch - icon / 2.0;
        // clock-x is `margin`, which is the page's own left edge rather than a
        // number of its own, so the zone's right edge is that plus its width.
        assert!(theme.contains("out property <length> clock-x: margin;"));
        let clock_end = margin + theme_px(&theme, "clock-w");
        assert!(
            left_box >= clock_end,
            "the left-most glyph box starts at {left_box}, inside the clock's zone which \
             ends at {clock_end}"
        );

        // The nav bar takes its box from the same number, so the two bars are
        // one optical size and a change to either is a change to both.
        let chrome = std::fs::read_to_string(root.join("ui/chrome.slint")).expect("chrome");
        assert!(
            chrome.contains("if root.icon == 0: IcHome { size: Theme.bar-icon;"),
            "NavItem no longer draws its glyphs at Theme.bar-icon"
        );
        assert!(
            chrome.contains("y: Theme.nav-glyph-mid - Theme.bar-icon / 2;"),
            "NavItem's glyph box is no longer centred on Theme.nav-glyph-mid, so a bigger \
             glyph would push its own label down"
        );
    }

    /// The bold face round 16c shipped, and the bar that must be all ink.
    ///
    /// A source test for the same three reasons the sloped face's is one: the
    /// glyphs are Noto's and cannot be wrong, but the FILE can stop being
    /// shipped, the family name in the theme can stop matching the one in the
    /// file, and an item can quietly go back to a tone. The last of those is
    /// what the owner photographed.
    #[test]
    fn the_bold_face_is_shipped_and_the_navigation_bar_is_all_ink() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let face = root.join("fonts/NotoSansBold-Regular.ttf");
        let bytes = std::fs::read(&face).unwrap_or_else(|e| panic!("{}: {e}", face.display()));
        assert!(bytes.len() > 100_000, "{} is {} bytes", face.display(), bytes.len());
        // The family name the theme asks for has to be the one in the file's
        // own name table, because the software renderer bakes its glyphs in by
        // family at compile time and a miss is silent: the label comes out at
        // the regular weight on the glass and bold on a workstation.
        let name = b"N\0o\0t\0o\0 \0S\0a\0n\0s\0 \0B\0o\0l\0d";
        assert!(
            bytes.windows(name.len()).any(|w| w == name),
            "the shipped face does not call itself Noto Sans Bold"
        );

        let theme = std::fs::read_to_string(root.join("ui/theme.slint")).expect("theme");
        assert!(theme.contains("import \"../fonts/NotoSansBold-Regular.ttf\";"));
        assert!(theme.contains("face-sans-bold: \"Noto Sans Bold\""));

        // And the bar asks for it on the item you are on, and for ink on all
        // four. NavItem is read whole rather than by lines, because the fault
        // is a tone appearing anywhere inside it.
        let chrome = std::fs::read_to_string(root.join("ui/chrome.slint")).expect("chrome");
        let at = chrome.find("component NavItem inherits").expect("chrome.slint has NavItem");
        let end = chrome[at..].find("\nexport component NavBar").expect("NavBar follows NavItem");
        let item = &chrome[at..at + end];
        assert!(
            item.contains("font-family: root.active ? Theme.face-sans-bold : Theme.face-sans;"),
            "the navigation label no longer goes bold on the item you are on"
        );
        assert!(
            !code_only(item).contains("grey"),
            "NavItem names a grey again, and every item in that bar is ink"
        );
        for glyph in ["IcHome", "IcBooks", "IcMenu", "IcApps"] {
            assert!(
                item.contains(&format!("{glyph} {{ size: Theme.bar-icon; tone: Theme.ink;")),
                "{glyph} in the navigation bar is not drawn in ink at the bar's own box"
            );
        }
    }

    /// ALL FOUR GLYPHS FILL ON THE ITEM YOU ARE ON, and for one round only the
    /// house did.
    ///
    /// Round 16d, and the owner's words on build 294: "only home icon is ink
    /// when on page, rest in the bottom bar not ink when selected, only the
    /// text bold". `filled` was wired on `IcHome` alone, so My Library, My Apps
    /// and Settings each drew the same outline whether you were on them or not.
    ///
    /// A source test rather than a pixel one because the pixels are asked
    /// about too, in `libra2-preview/src/main.rs`: `nav_active_glyph_fills` measures
    /// the ink in each glyph's box on the four bar shots and fails if the
    /// active drawing is not the heavier one. This end holds the wiring, which
    /// is the half that is one word per item and can be dropped one item at a
    /// time.
    #[test]
    fn every_navigation_glyph_fills_on_the_item_you_are_on() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let chrome = std::fs::read_to_string(root.join("ui/chrome.slint")).expect("chrome");
        let at = chrome.find("component NavItem inherits").expect("chrome.slint has NavItem");
        let end = chrome[at..].find("\nexport component NavBar").expect("NavBar follows NavItem");
        let item = &chrome[at..at + end];
        for glyph in ["IcHome", "IcBooks", "IcMenu", "IcApps"] {
            assert!(
                item.contains(&format!(
                    "{glyph} {{ size: Theme.bar-icon; tone: Theme.ink; filled: root.active; }}"
                )),
                "{glyph} does not fill on the item you are on, so that page is marked by its \
                 label alone"
            );
        }

        // And every one of them has the state to be asked for. A `filled` the
        // glyph does not declare is a Slint error rather than a silent miss,
        // but a glyph that declares it and draws the same thing either way is
        // not, so what is checked is that the drawing changes: three of them
        // switch a fill on, and the menu's rules - which enclose nothing and
        // cannot fill - switch to a second drawing.
        let icons = std::fs::read_to_string(root.join("ui/icons.slint")).expect("icons");
        for glyph in ["IcHome", "IcBooks", "IcApps"] {
            let at = icons
                .find(&format!("export component {glyph} inherits Glyph {{"))
                .unwrap_or_else(|| panic!("ui/icons.slint has {glyph} as a Glyph"));
            let end = at + icons[at..].find("\n}").expect("the component ends");
            let body = &icons[at..end];
            assert!(
                body.contains("in property <bool> filled: false;")
                    && body.contains("fill: root.filled ? root.tone : transparent;"),
                "{glyph} has no filled state of its own"
            );
        }
        let at = icons
            .find("export component IcMenu inherits Rectangle {")
            .expect("IcMenu is the one that cannot fill, so it is a wrapper over two drawings");
        let end = at + icons[at..].find("\n}").expect("IcMenu ends");
        let menu = &icons[at..end];
        assert!(
            menu.contains("if !root.filled: Glyph {") && menu.contains("if root.filled: Solid {"),
            "IcMenu no longer switches between the stroked rules and the solid bars"
        );
    }

    /// THE WI-FI FAN STANDS ON A SOLID DOT, and the dot is stock's size.
    ///
    /// Round 16d, the owner on build 294: "the little circle at the bottom of
    /// the wifi icon must go as it looks awful". It was a stroked circle of
    /// radius 1.35 on the 24 grid, which draws a hollow ring a fifth of the
    /// fan's own width; stock's is a filled dot at 7.1% of it
    /// (`bars-top-IMG_2654.jpg`, and see ui/icons.slint for the measurement).
    ///
    /// What this holds is that the mark has no pen: a `Solid` scales with its
    /// glyph, and the fan is drawn at three sizes in this UI, so a dot carrying
    /// the 1.9px stroke as well would be a different mark at each of them.
    #[test]
    fn the_wifi_fan_stands_on_a_solid_dot() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let icons = std::fs::read_to_string(root.join("ui/icons.slint")).expect("icons");
        let at = icons.find("export component IcWifi inherits Rectangle {").expect("IcWifi");
        let end = at + icons[at..].find("\n}").expect("IcWifi ends");
        let wifi = &icons[at..end];
        assert!(
            wifi.contains("Solid {") && wifi.contains("A 0.58 0.58 0 1 1"),
            "the base of the Wi-Fi fan is not the solid dot stock draws"
        );
        assert!(
            !wifi.contains("A 1.35 1.35 0 1 1"),
            "the hollow ring is back at the foot of the Wi-Fi fan"
        );
        // A Solid has no stroke, which is the whole reason it exists. Checked
        // on the component rather than on the dot, because a `stroke` added
        // there would reach both marks that use it.
        let at = icons.find("component Solid inherits Path {").expect("the Solid component");
        let end = at + icons[at..].find("\n}").expect("Solid ends");
        let solid = &icons[at..end];
        assert!(solid.contains("fill: root.tone;"), "Solid does not fill");
        assert!(
            !code_only(solid).contains("stroke"),
            "Solid has been given a pen, and its whole point is that it has none"
        );
        // And the slash still belongs to a radio that is off, which is the one
        // mark this UI draws for a state and is not what changed here.
        assert!(
            wifi.contains("if root.off: RadioSlash {"),
            "the Wi-Fi glyph no longer crosses itself out when the radio is off"
        );
    }

    /// THE BUILD LABEL IS OFF THE HOME SCREEN, and on Device information only.
    ///
    /// Round 16c. The owner's word was that a gap under the grid whose only
    /// content is a string Settings already carries makes no sense, and stock
    /// prints nothing like it on its home screen. The label itself is not
    /// deleted - format_build_label above still composes it and Device
    /// information and About still show it - so the thing worth pinning is
    /// that Home does not get it back.
    #[test]
    fn home_carries_no_build_label_and_device_information_still_does() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let screens = std::fs::read_to_string(root.join("ui/screens.slint")).expect("screens");
        let at = screens
            .find("export component HomeScreen inherits")
            .expect("screens.slint has HomeScreen");
        let end = screens[at..]
            .find("\nexport component ")
            .map(|e| at + e)
            .unwrap_or(screens.len());
        let home = code_only(&screens[at..end]);
        assert!(
            !home.contains("version"),
            "HomeScreen names a version again, and that line went in round 16c"
        );

        // And nothing binds one into it, which is the half that would leave a
        // property behind on the way back in.
        let app = std::fs::read_to_string(root.join("ui/app.slint")).expect("app");
        let at = app.find("if root.screen == \"home\": HomeScreen {").expect("app routes home");
        let end = at + app[at..].find("\n    }\n").expect("the HomeScreen block ends");
        assert!(
            !code_only(&app[at..end]).contains("version"),
            "ui/app.slint binds a version into HomeScreen again"
        );

        // Device information keeps it, so the string a reader quotes back is
        // still somewhere on the device.
        assert!(
            app.contains("if root.screen == \"device\": DeviceScreen {"),
            "ui/app.slint no longer routes Device information"
        );
        let at = app.find("if root.screen == \"device\": DeviceScreen {").unwrap();
        let end = at + app[at..].find("\n    }\n").expect("the DeviceScreen block ends");
        assert!(
            code_only(&app[at..end]).contains("version: root.version;"),
            "Device information no longer shows the build label, and nothing else does"
        );
    }

    /// The walker is libra2-launcher/src/slintlit.rs now, and it is shared with build.rs.
    ///
    /// Round 9b generates the table Search looks through from these same
    /// sources, and build.rs cannot use the crate it is building, so the loop
    /// moved into a file of its own that the build script `include!`s and this
    /// module imports. One walker, two readers, and the guard below and the
    /// table can never disagree about where a literal starts.
    use crate::slintlit::literals as slint_literals;

    /// Round 13: the card can leave while this launcher runs.
    ///
    /// A listing taken while it is on a computer is a listing of the mount
    /// point's own contents on p1 - an empty shelf that looks exactly like a
    /// card with nothing on it. So the mount is asked again on every rescan
    /// rather than remembered from boot, and My Library's own words for the
    /// state it lands in say the card is not there rather than that there is
    /// nothing on it.
    #[test]
    fn a_library_re_reads_the_mount_rather_than_remembering_it() {
        // A build container has no card in it, which is the same state a shared
        // card leaves the mount point in. Said out loud so that a machine which
        // somehow does have one fails here with a reason rather than somewhere
        // stranger.
        assert!(
            !card_is_mounted(),
            "{} is mounted on this machine, so this test cannot stand in for a card \
             that has gone to a computer",
            sysfs::BOOKS_MOUNT
        );
        let mut lib = Manage::new(true);
        lib.entries.push(files::Entry {
            name: "a book.epub".to_string(),
            is_dir: false,
            size: 1,
            mtime: 0,
        });
        lib.dirs.push(std::path::PathBuf::from(sysfs::BOOKS_MOUNT));
        lib.fill(&[], library::Sort::Recent);
        assert!(!lib.mounted, "the mount is read again rather than taken from boot");
        assert!(lib.entries.is_empty(), "and nothing is listed off the mount point");
        assert!(lib.dirs.is_empty(), "and the folders that went with them are gone too");
    }

    /// Manage books manages books, only (round 26).
    ///
    /// Every indexed file, all folders flattened, in My Library's own sort and
    /// with no filter at all - a reader who came here to delete something must
    /// not be shown a list a filter has cut. Each row keeps the folder its
    /// file lives in, because the list is flat and the books are not.
    #[test]
    fn manage_books_is_the_librarys_books_flattened_with_each_ones_folder() {
        let book = |dir: &str, name: &str, mtime: i64| library::Book {
            path: std::path::PathBuf::from(format!("{dir}/{name}")),
            title: name.into(),
            author: String::new(),
            series: String::new(),
            series_index: None,
            size: 10,
            mtime,
            format: "EPUB".into(),
            state: library::State::Unread,
            read_at: 0,
            thumb: false,
        };
        let books = vec![
            book("/mnt/onboard/books", "b.epub", 200),
            book("/mnt/onboard/books/sf", "a.epub", 100),
        ];
        let mut lib = Manage::new(true);
        // The mount is what fill() asks about, and a build container has none,
        // so the flattening itself is checked through library::arrange with
        // the same two arguments fill() hands it.
        let flat = library::arrange(&books, library::Filter::All, library::Sort::Title);
        assert_eq!(flat.len(), 2, "both books, out of two different folders");
        assert_eq!(flat[0].path.file_name().unwrap(), "a.epub");
        assert!(
            flat.iter().all(|b| b.path.parent().is_some()),
            "every row can say which folder its file is in"
        );
        lib.fill(&books, library::Sort::Title);
        assert!(!lib.mounted, "with no card there is nothing to manage");
        assert!(lib.entries.is_empty());
    }

    /// The moment the promise under the empty shelf is kept.
    ///
    /// My Library says the listing comes back on its own the moment the card
    /// does, and nothing used to make that true: the mount was read once and
    /// the listing was taken when a folder was entered. An ARRIVAL is the
    /// moment, and it is a rule rather than a comparison at one call site for
    /// the reason `sysfs::serial_page_left` is.
    #[test]
    fn arriving_at_my_library_is_what_re_reads_the_card() {
        assert!(library_arrived("settings", "library"));
        assert!(library_arrived("home", "library"));
        assert!(library_arrived("usb", "library"), "the page the card left from");
        // Not a departure, and not a page turn or a sheet opening over the
        // listing: those would be a readdir per press on a class-4 card.
        assert!(!library_arrived("library", "home"));
        assert!(!library_arrived("library", "library"));
        assert!(!library_arrived("home", "settings"));
    }

    /// And the same rule for the folder browser, which is its own screen since
    /// round 23: My Library is stock's My Books now and `Manage books` is
    /// where the folders went.
    #[test]
    fn arriving_at_manage_books_is_what_re_reads_the_folder() {
        assert!(manage_arrived("library", "manage"));
        assert!(manage_arrived("home", "manage"));
        assert!(!manage_arrived("manage", "library"));
        assert!(!manage_arrived("manage", "manage"));
        // And the library's own arrival is not this one: two screens, two
        // rules, and neither fires for the other.
        assert!(!manage_arrived("home", "library"));
        assert!(!library_arrived("home", "manage"));
    }

    #[test]
    fn no_user_visible_string_talks_like_an_engineer() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "slint"))
            .collect();
        files.sort();
        // Loud rather than vacuous: a moved directory would otherwise make
        // this test pass by finding nothing to check.
        assert!(
            files.len() >= 6,
            "expected the .slint sources in {}, found {}",
            dir.display(),
            files.len()
        );

        let mut bad = Vec::new();
        for f in &files {
            let src = std::fs::read_to_string(f).unwrap();
            for (line, lit) in slint_literals(&src) {
                let mut lower = lit.to_lowercase();
                for ok in ALLOWED {
                    lower = lower.replace(&ok.to_lowercase(), " ");
                }
                for word in FORBIDDEN {
                    let w = word.to_lowercase();
                    let hit = if w.contains(' ') {
                        lower.contains(&w)
                    } else {
                        lower.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t == w)
                    };
                    if hit {
                        bad.push(format!(
                            "{}:{line}: {word:?} in {lit:?}",
                            f.file_name().unwrap().to_string_lossy()
                        ));
                    }
                }
            }
        }
        assert!(
            bad.is_empty(),
            "these strings reach the glass and talk to a developer:\n  {}",
            bad.join("\n  ")
        );
    }

    // SIGUSR1 is the resume hook DEVIATIONS 237 asked for: pm's resume sends
    // one signal and the launcher owes the glass one whole frame, because the
    // suspend splash is on it and our damage region knows nothing about that.
    //
    // Two things are proved here, and they are the two that can break it. That
    // the handler is really installed - a raise against the default
    // disposition would terminate this process, so reaching the next line at
    // all is the check - and that the flag is a ONE-SHOT: the loop's condition
    // is `take_panel_dirty()`, and if that read rather than took, every pass
    // of the loop after a resume would blit the whole panel for ever.
    #[test]
    fn one_sigusr1_produces_exactly_one_full_repaint() {
        install_panel_dirty_signal();
        assert!(!take_panel_dirty(), "the flag starts down");

        // raise() delivers to the calling thread and the handler runs before
        // it returns, so this is ordered rather than racy.
        assert_eq!(unsafe { libc::raise(libc::SIGUSR1) }, 0);

        // Ten passes of the loop's own condition. Exactly one of them repaints.
        let repaints = (0..10).filter(|_| take_panel_dirty()).count();
        assert_eq!(repaints, 1, "one signal, one repaint");

        // And a second signal arms it again: this is an event, not a latch
        // that has been spent.
        assert_eq!(unsafe { libc::raise(libc::SIGUSR1) }, 0);
        assert!(take_panel_dirty());
        assert!(!take_panel_dirty());
    }

    // SIGUSR2 is docs/apps.md section 7's low-battery hook, and this test is
    // the one that would have caught the fault it fixes.
    //
    // THE DEFAULT DISPOSITION OF SIGUSR2 IS TO TERMINATE THE PROCESS. Until
    // this round the crate installed a handler for SIGUSR1 only, so the first
    // warning libra2-powerd published killed the launcher and inittab respawned
    // it: a flat battery looked like a launcher that vanished, and no dialog was
    // ever drawn (DEVIATIONS 361). So reaching the line after the raise at all
    // is half of what is checked here; the other half is that the flag is a
    // ONE-SHOT, because the loop's condition is `take_battery_news()` and a read
    // rather than a take would re-read the file on every pass for ever.
    #[test]
    fn one_sigusr2_is_one_re_read_and_does_not_kill_this_process() {
        install_low_battery_signal();
        assert!(!take_battery_news(), "the flag starts down");

        // raise() delivers to the calling thread and the handler runs before it
        // returns. With no handler this line would be the end of the process
        // and the test binary would report a signal rather than a failure.
        assert_eq!(unsafe { libc::raise(libc::SIGUSR2) }, 0);

        let reads = (0..10).filter(|_| take_battery_news()).count();
        assert_eq!(reads, 1, "one signal, one re-read");

        // And it arms again: powerd sends one per percentage point on the way
        // down and one more when the charge climbs back.
        assert_eq!(unsafe { libc::raise(libc::SIGUSR2) }, 0);
        assert!(take_battery_news());
        assert!(!take_battery_news());
    }

    /// Round 13's owed policy: a launch is refused while the card is on a
    /// computer, and only then.
    ///
    /// The half that can be tested without a card is the half that matters
    /// most, because it is the one a stale answer would break: a device that
    /// has never shared its card refuses nothing, whatever the mount table
    /// says. A build container has no card in it, so `card_is_mounted` is false
    /// here - and a rule written on the mount alone would refuse every launch
    /// on this machine, which is exactly the failure `card_is_away` takes two
    /// facts to avoid.
    #[test]
    fn a_device_that_has_not_shared_its_card_refuses_no_launch() {
        assert!(
            !card_is_mounted(),
            "this test's whole point is a machine with no card mounted"
        );
        let mut page = usb::Page::new();
        assert!(!page.shared());
        assert!(
            !card_is_away(&page),
            "an unmounted card is not a card on a computer, and a reader with no card in \
             the slot still has to be able to open their apps"
        );
        // And with the card really over there, both facts agree and the launch
        // is refused.
        page.began(usb::Job::Share);
        page.finished(true, "The card is on the computer now.\n", "");
        assert!(page.shared());
        assert!(card_is_away(&page));
        page.stage = usb::Stage::Away;
        assert!(!page.shared());
        assert!(card_is_away(&page), "ejected is not yet mounted back on the device");
        page.stage = usb::Stage::Ready;
        assert!(!card_is_away(&page));
    }

    #[test]
    fn ordinary_spans_are_untouched() {
        assert_eq!(span(0, 100, 100), Some((0, 100)));
        assert_eq!(span(50, 10, 100), Some((50, 60)));
    }

    #[test]
    fn spans_are_clamped_to_the_frame() {
        assert_eq!(span(95, 10, 100), Some((95, 100)));
        assert_eq!(span(100, 10, 100), None);
        assert_eq!(span(200, 10, 100), None);
        assert_eq!(span(10, 0, 100), None);
    }

    #[test]
    fn orientation_is_reported_from_the_rotation_that_drives_the_blit() {
        assert_eq!(orientation_text(fb::Rotation::Cw90), "Portrait, buttons right");
        assert_eq!(orientation_text(fb::Rotation::Cw270), "Portrait, buttons left");
        assert_eq!(orientation_text(fb::Rotation::None), "Landscape");
        assert_eq!(orientation_text(fb::Rotation::Cw180), "Landscape, inverted");
    }

    #[test]
    fn the_build_label_says_which_build_booted() {
        // The label exists so the owner can tell one flash from the next by
        // looking at the screen. The build number is the commit count, so it
        // only goes up and two labels can simply be compared.
        assert_eq!(
            format_build_label("0.7.0", Some("152"), Some("2026-09-01T00:52:03Z")),
            "0.7.0 (build 152)"
        );
        // And it wins over the stamp when both are there, because it answers
        // the same question better.
        assert_eq!(
            format_build_label("0.7.0", Some("153"), Some("2026-09-01T00:52:03Z")),
            "0.7.0 (build 153)"
        );
        // Two builds a commit apart do not read the same, which is the whole
        // job.
        assert_ne!(
            format_build_label("0.7.0", Some("152"), None),
            format_build_label("0.7.0", Some("153"), None)
        );
    }

    #[test]
    fn an_absent_build_number_falls_back_to_the_stamp_and_then_to_the_version() {
        // An image built before the release file carried a build number still
        // boots, and its label still has to say which one it is. Date AND
        // time, because VERSION moves once per round while images are rebuilt
        // within a round repeatedly.
        assert_eq!(
            format_build_label("0.7.0", None, Some("2026-09-01T00:52:03Z")),
            "0.7.0 \u{b7} 09-01 00:52 UTC"
        );
        // The case that made the date necessary: same minute, different day.
        let a = format_build_label("0.7.0", None, Some("2026-08-31T00:52:03Z"));
        let b = format_build_label("0.7.0", None, Some("2026-09-01T00:52:03Z"));
        assert_ne!(a, b, "two builds a day apart must not read the same");

        // Neither field. The version identifies the build; dropping it would
        // leave nothing.
        assert_eq!(format_build_label("0.7.0", None, None), "0.7.0");
        // Too short to slice. Must not panic, and must not render a truncated
        // timestamp as though it were a real one.
        assert_eq!(format_build_label("0.7.0", None, Some("2026-09-01")), "0.7.0");
    }

    #[test]
    fn a_build_number_that_is_not_a_number_is_refused_rather_than_shown() {
        // Whatever the release file happens to hold must not reach the glass
        // wearing the word "build". The stamp takes over, and build_label()
        // says so in the log.
        for junk in ["", "unknown", "152-dirty", "v152", "15 2"] {
            assert_eq!(
                format_build_label("0.7.0", Some(junk), Some("2026-09-01T00:52:03Z")),
                "0.7.0 \u{b7} 09-01 00:52 UTC",
                "{junk:?} was treated as a build number"
            );
        }
    }

    /// The label has to be readable on the glass, not only correct in memory.
    ///
    /// Slint's software-renderer font embedding bakes ONLY the characters it
    /// can see in string literals in the .slint sources, plus a fixed set it
    /// adds itself: a-z, A-Z, 0-9, a run of ASCII punctuation and two extras
    /// (i-slint-compiler, passes/embed_glyphs.rs). Anything this function
    /// emits outside that set draws as a blank gap the width of the missing
    /// glyph, silently, with no warning at build time and none at run time.
    ///
    /// That is not hypothetical. The only literal middle dot in the project
    /// used to sit in the home screen's battery footer; the footer became the
    /// navigation bar in round 6d, and the separator in this label vanished
    /// from a string nothing had touched. ui/app.slint now declares the
    /// character deliberately, and this is what keeps the two in step.
    ///
    /// App names and blurbs come out of .desktop files and can hold anything,
    /// which no test here can cover. This covers the strings the launcher
    /// itself composes.
    /// The same rule as the build label's, applied to the thing that can
    /// produce the most characters in this launcher by a very long way.
    ///
    /// libra2-ui/src/keyboard.rs carries six output layers, of which two are nothing but
    /// accented letters and two are symbols. None of those characters appears
    /// in a literal anywhere else in this project, so without the declaration
    /// block in ui/app.slint every one of them would be typed, written to the
    /// card, and drawn as a blank gap on the key, in the field and in the file
    /// listing afterwards - silently, with no warning at build time and none
    /// at run time.
    ///
    /// This walks the REAL layout rather than a list typed into the test, so a
    /// character added to a layer tomorrow fails here rather than on the glass.
    #[test]
    fn every_character_the_keyboard_can_type_is_one_the_ui_can_draw() {
        const UI: &str = include_str!("../ui/app.slint");
        let code: String = UI
            .lines()
            .map(|l| match l.find("//") {
                Some(i) => &l[..i],
                None => l,
            })
            .collect::<Vec<_>>()
            .join("\n");

        let mut checked = 0usize;
        let declare = |s: &str, what: &str, checked: &mut usize| {
            for c in s.chars() {
                *checked += 1;
                if c.is_ascii() {
                    continue;
                }
                assert!(
                    code.contains(c),
                    "the keyboard can produce {c:?} ({what}), and no literal in \
                     ui/app.slint declares it, so the software renderer has no glyph \
                     for it and it will draw as a gap"
                );
            }
        };

        // Both boards, so the terminal key strip's four characters are held to
        // the same rule as the six layers underneath them.
        for d in keyboard::layout(true) {
            for (layer, out) in d.out.iter().enumerate() {
                declare(out, &format!("layer {layer}"), &mut checked);
            }
        }
        // And every label a key is drawn with rather than types, which is just
        // as invisible if it is not declared.
        declare(keyboard::SYM_LABEL, "the symbol key", &mut checked);
        declare(keyboard::ACCENT_LABEL, "the accent key", &mut checked);
        declare(keyboard::ESC_LABEL, "the escape key", &mut checked);
        declare(keyboard::TAB_LABEL, "the tab key", &mut checked);
        declare(keyboard::CTRL_LABEL, "the control key", &mut checked);
        declare(RENAME_COMMIT, "the commit key", &mut checked);
        declare(TERM_COMMIT, "the commit key on the terminal page", &mut checked);

        assert!(checked > 200, "the sweep looked at {checked} characters, which is too few \
                                to have walked six layers");
    }

    /// The keys a rename needs, as the exact sequence the window will be asked
    /// to dispatch.
    ///
    /// This is half of the round trip and it needs no window: the board emits,
    /// and what it emits is fixed by the layout table. The OTHER half - those
    /// events reaching a focused TextInput, and the text that comes out
    /// renaming a real file - is in libra2-hittest/src/main.rs, because it needs a
    /// real scene and a real filesystem.
    ///
    /// Split there rather than mocked here. A test that stood a fake text
    /// buffer up next to the keyboard and applied the keystrokes to it would
    /// be asserting that my idea of what a TextInput does is correct, which is
    /// the one thing it cannot check.
    #[test]
    fn the_board_emits_the_keys_a_rename_needs() {
        use slint::platform::Key;

        let index_of = |k: keyboard::Kind| {
            keyboard::layout(false).iter().position(|d| d.kind == k).expect("on the board")
        };
        let letter = |c: &str| {
            keyboard::layout(false)
                .iter()
                .position(|d| d.kind == keyboard::Kind::Char && d.out[0] == c)
                .unwrap_or_else(|| panic!("no key types {c}"))
        };

        let mut kb = keyboard::Keyboard::new(RENAME_COMMIT);
        let mut out = String::new();
        // Four backspaces take "book" off "book.epub" and stop at the dot,
        // because the caret opened at the end of the stem.
        for _ in 0..4 {
            out.push_str(&kb.press(index_of(keyboard::Kind::Backspace)).text);
        }
        // A one-shot shift, then the rest in lower case.
        kb.press(index_of(keyboard::Kind::Shift));
        for c in ["n", "o", "v", "e", "l"] {
            out.push_str(&kb.press(letter(c)).text);
        }
        out.push_str(&kb.press(index_of(keyboard::Kind::Commit)).text);

        let b = char::from(Key::Backspace);
        let ret = char::from(Key::Return);
        assert_eq!(out, format!("{b}{b}{b}{b}Novel{ret}"));
    }

    /// The sheet and the board are laid out in two different files, on
    /// purpose, and this is what stops them meeting in the middle.
    ///
    /// The board's geometry is in libra2-ui/src/keyboard.rs because it is a grid derived
    /// from a table. The sheet's is in ui/theme.slint because it is ordinary
    /// page furniture. Neither can see the other, so the numbers are read back
    /// out of the .slint here and held against the constant.
    #[test]
    fn the_rename_sheet_finishes_above_the_keyboard() {
        const THEME: &str = include_str!("../ui/theme.slint");

        fn px(src: &str, name: &str) -> i32 {
            let key = format!("{name}: ");
            let at = src
                .find(&key)
                .unwrap_or_else(|| panic!("ui/theme.slint no longer declares {name}"))
                + key.len();
            let rest = &src[at..];
            let end = rest.find("px").unwrap_or_else(|| panic!("{name} is not in px"));
            rest[..end].trim().parse().unwrap_or_else(|e| panic!("{name}: {e}"))
        }

        let y = px(THEME, "rename-y");
        let h = px(THEME, "rename-h");
        assert!(
            y + h < keyboard::TOP,
            "the rename sheet runs to {} and the keyboard band starts at {}, so the \
             board would cover the field the reader is typing into",
            y + h,
            keyboard::TOP
        );
        // And it is not so far above that the sheet has drifted off the top of
        // the page instead.
        assert!(y > 0 && y < keyboard::TOP);
    }

    /// The same guard for the Wi Fi login page, which is the third surface the
    /// board is raised over and the first that is a PAGE rather than a sheet.
    ///
    /// It has more to clear than the sheets do: two fields when a hidden
    /// network is being added by hand, and the Show password row under them.
    /// The numbers are read back out of ui/theme.slint rather than restated
    /// here, so the two definitions cannot drift into each other - which is
    /// the whole point of the rename sheet's own version of this test.
    #[test]
    fn the_wifi_login_page_finishes_above_the_keyboard() {
        const THEME: &str = include_str!("../ui/theme.slint");

        fn px(src: &str, name: &str) -> i32 {
            let key = format!("{name}: ");
            let at = src
                .find(&key)
                .unwrap_or_else(|| panic!("ui/theme.slint no longer declares {name}"))
                + key.len();
            let rest = &src[at..];
            let end = rest.find("px").unwrap_or_else(|| panic!("{name} is not in px"));
            rest[..end].trim().parse().unwrap_or_else(|e| panic!("{name}: {e}"))
        }

        let field_y = px(THEME, "wifi-field-y");
        let gap = px(THEME, "wifi-field-gap");
        let field_h = px(THEME, "field-h");
        let show_gap = px(THEME, "wifi-show-gap");
        let row_h = px(THEME, "row-h");

        // The tallest the page ever is: the name field, the password field a
        // gap below it, the Show password row, and the line of words under
        // that when a join has just been refused.
        let notice_h = 52;
        let bottom = field_y + gap + show_gap + row_h + 12 + notice_h;
        assert!(
            bottom < keyboard::TOP,
            "the login page runs to {bottom} and the keyboard band starts at {}, so the \
             board would cover what the reader is typing into",
            keyboard::TOP
        );
        // And the field itself is on the page rather than off the top of it.
        assert!(field_y > 0 && field_y + field_h < keyboard::TOP);
    }

    #[test]
    fn every_character_the_build_label_shows_is_one_the_ui_can_draw() {
        const UI: &str = include_str!("../ui/app.slint");
        // Comments stripped first: the compiler reads string literals and
        // nothing else, so a character that appears only in a comment would
        // pass this check and still draw as a gap.
        let code: String = UI
            .lines()
            .map(|l| match l.find("//") {
                Some(i) => &l[..i],
                None => l,
            })
            .collect::<Vec<_>>()
            .join("\n");
        // Both shapes, because the fallback still reaches the glass on an
        // image built before the release file carried a build number, and it
        // is the one with the middle dot in it.
        let label = format!(
            "{} {}",
            format_build_label("0.7.0", Some("152"), None),
            format_build_label("0.7.0", None, Some("2026-09-01T00:52:03Z"))
        );
        for c in label.chars() {
            if c.is_ascii() {
                continue;
            }
            assert!(
                code.contains(c),
                "the build label shows {c:?}, and no literal in ui/app.slint declares it, \
                 so the software renderer has no glyph for it and it will draw as a gap"
            );
        }
    }

    /// Round 14k item 2: the launcher's half of the contract that tells a
    /// parked reader its next page is the wake's frame.
    ///
    /// The other half is `libra2-ui/src/hold.rs`'s parser, tested there. This is
    /// the writer, and what it holds is that the word is in the file and that
    /// nothing else in the file moved to make room for it.
    #[test]
    fn the_open_file_says_deep_on_a_wake_and_says_nothing_on_a_tap() {
        let dir = std::env::temp_dir()
            .join(format!("libra2-launcher2-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("open");
        let book = Path::new("/mnt/onboard/books/x.epub");

        // An ordinary open: My Library handing a book to a parked reader.
        publish_open(&path, Some(book), "library", "", Some(openkind::Kind::Book), false);
        let text = std::fs::read_to_string(&path).expect("the open file");
        assert!(text.contains("open=/mnt/onboard/books/x.epub\n"));
        assert!(text.contains("open-from=library\n"));
        assert!(text.contains("open-to=\n"));
        assert!(text.contains("open-kind=book\n"), "{text}");
        assert!(
            text.contains("wake=\n"),
            "the key is written empty rather than left out, so a resume cannot read the \
             word the resume before it wrote: {text}"
        );

        // ROUND 49: AND A DOCUMENT SAYS SO, in the same file, for the same
        // reason the wake key is written on every launch: a resident reader
        // handed a `.txt` after a book must not read the book's word.
        let doc = Path::new("/mnt/onboard/libra2-linux/report.txt");
        publish_open(&path, Some(doc), "home", "", Some(openkind::Kind::Document), false);
        let text = std::fs::read_to_string(&path).expect("the open file");
        assert!(text.contains("open-kind=document\n"), "{text}");
        // And a launch with nothing to open writes the key EMPTY rather than
        // leaving the last launch's word in the file.
        publish_open(&path, None, "home", "", None, false);
        let text = std::fs::read_to_string(&path).expect("the open file");
        assert!(text.contains("open-kind=\n"), "{text}");

        // The wake, which is the one route that sets it.
        publish_open(&path, Some(book), "home", "", Some(openkind::Kind::Book), true);
        let text = std::fs::read_to_string(&path).expect("the open file");
        assert!(text.contains("wake=deep\n"), "{text}");
        assert!(text.contains("open-from=home\n"), "the way back is untouched: {text}");
        // And the word is the one the reader's parser knows. The two ends are
        // in different modules by necessity - the launcher does not compile
        // libra2-ui/src/hold.rs - so this is where they are held together.
        assert!(text.contains(&format!("wake={}\n", "deep")));

        // The directory the file is in is created rather than assumed, which
        // is what a first launch after a reflash meets.
        assert!(dir.is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- round 68d: the parked reader stands down before the card goes -------
    //
    // From the bench on 7 September 2026, on the SECOND share of the session.
    // Connect was refused with "Close Reader first, then try again (reader is
    // still using /mnt/onboard)", about the reader the launcher itself keeps
    // parked after a book (round 64b's pre-open). It was holding the book it
    // had laid out and, because it was forked while fd 1 and fd 2 were still
    // on launcher.log, the launcher's own log with it. There was nothing on
    // the glass to close, and the helper cannot stand down somebody else's
    // child: only the launcher can take its own resident down.
    //
    // WHAT THIS HOLDS THE CODE TO IS THE ORDER. `libra2-usb share` walks /proc
    // for holders as the first thing it does, so a reader that is merely on
    // its way out is a reader that refuses the share. The stub helper below
    // therefore writes down what /proc looked like FROM INSIDE ITS OWN RUN,
    // which is the only place the question can honestly be asked.

    /// Write an executable stub, from a child process rather than this one.
    ///
    /// `usb::tests::Stub`'s rule, for `usb::tests::Stub`'s reason: a descriptor
    /// this process holds open for writing is copied into every fork any other
    /// test makes, and an exec of the script inside that window is refused with
    /// ETXTBSY.
    fn stub_at(dir: &Path, name: &str, script: &str) -> PathBuf {
        std::fs::create_dir_all(dir).expect("stub dir");
        let path = dir.join(name);
        let status = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(r#"printf '%s' "$1" > "$2" && chmod 755 "$2""#)
            .arg("sh")
            .arg(script)
            .arg(&path)
            .stdin(std::process::Stdio::null())
            .status()
            .expect("write the stub");
        assert!(status.success(), "the stub was not written to {}", path.display());
        path
    }

    #[test]
    fn a_share_takes_the_launchers_own_parked_reader_down_before_the_helper_runs() {
        let dir = std::env::temp_dir()
            .join(format!("libra2-launcher2-standdown-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        let book = dir.join("book.epub");
        std::fs::write(&book, b"a book, as far as an open file is concerned\n").expect("book");

        // The parked reader: a child of this process holding a file open, which
        // is exactly what the helper's /proc walk finds. `exec` twice, so the
        // process that holds the descriptor is the one the SIGTERM reaches -
        // the real reader saves its place on that signal and then exits, and
        // what matters here is that it exits.
        let child = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(r#"exec 3<"$1"; exec sleep 60"#)
            .arg("sh")
            .arg(&book)
            .stdin(std::process::Stdio::null())
            .spawn()
            .expect("the parked reader");
        let pid = child.id();
        let in_proc = PathBuf::from(format!("/proc/{pid}"));
        assert!(in_proc.is_dir(), "no {} to watch go away", in_proc.display());

        let resident: RefCell<Option<Resident>> = RefCell::new(Some(Resident {
            child,
            dir: dir.clone(),
            name: "Reader".to_string(),
            book: Some(book.clone()),
        }));

        // The helper, which answers the one question this test is about from
        // inside its own run.
        let record = dir.join("what-the-helper-saw");
        let helper = stub_at(
            &dir,
            "libra2-usb",
            &format!(
                "#!/bin/sh\nif [ -d /proc/{pid} ]; then printf 'held\\n' >'{rec}'; else \
                 printf 'gone\\n' >'{rec}'; fi\nexit 0\n",
                rec = record.display()
            ),
        );

        let mut sh = Sharer::new();
        sh.helper = helper.to_str().expect("utf-8 scratch path").to_string();
        // This process's stdout is the harness reporting the result, so the
        // spool is given nothing to move. Round 68b's own half is tested in
        // usb.rs against descriptors of its own, for that reason.
        sh.spool = usb::Spool::on(dir.join("mnt/onboard"), dir.join("run/spool.log"), Vec::new());
        sh.page.began(usb::Job::Status);
        sh.page.finished(true, include_str!("../fixtures/usb-status-idle.txt"), "");
        assert!(sh.page.can_share(), "the card is here, so Connect is on the glass");
        assert!(!sh.card_spoken_for(), "a card on the device is nobody's yet");

        // THE PRESS. It answers the finger and starts nothing: the reader is
        // still parked, because taking it down is not this callback's to do.
        sh.pressed_connect();
        assert_eq!(sh.page.offer(), "Connecting");
        assert!(!sh.page.can_share(), "and a second tap in the gap is not a second share");
        // AND THE CARD IS SPOKEN FOR FROM THIS INSTANT (bench, 7 September):
        // the pre-open reads this and starts nothing until the card is back,
        // or the reader it started would be the holder the helper names.
        assert!(sh.card_spoken_for(), "a press on Connect speaks for the card");
        assert!(resident.borrow().is_some(), "the press alone took nothing down");
        assert!(in_proc.is_dir());

        // THE LOOP'S NEXT PASS, which is the block in `main` this stands in for.
        assert!(sh.owes_a_standdown());
        assert!(!sh.owes_a_standdown(), "one press is one stand-down");
        if let Some(r) = resident.borrow_mut().take() {
            r.stop("the card is being handed to a computer");
        }
        assert!(resident.borrow().is_none(), "the launcher still believes a reader is parked");
        assert!(
            !in_proc.exists(),
            "{} is still in /proc, so the helper would refuse the share and name it",
            in_proc.display()
        );
        sh.share_now();

        for _ in 0..400 {
            if sh.reap() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(sh.page.shared(), "the share did not go through: {:?}", sh.page.notice);
        assert_eq!(
            std::fs::read_to_string(&record).expect("the helper never ran").trim(),
            "gone",
            "the helper found the parked reader still holding the card"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_parked_reader_that_ended_by_itself_is_reaped_rather_than_left_in_proc() {
        // THE OTHER HALF OF THE BENCH NOTE. A reader parked before its first
        // frame was sent a SIGTERM from a shell; it logged "asked to stop while
        // parked before the first frame" and `pidof libra2-reader` went on
        // listing its pid. It had exited - that line is the last thing before
        // `run` returns and `main` calls `std::process::exit` - and what was
        // left was a ZOMBIE, because nothing in the launcher's loop ever waited
        // for a resident that ended on its own.
        let child = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg("exit 3")
            .stdin(std::process::Stdio::null())
            .spawn()
            .expect("a reader that goes on its own");
        let pid = child.id();
        let in_proc = PathBuf::from(format!("/proc/{pid}"));
        let book = PathBuf::from("/mnt/onboard/books/a.epub");
        let resident: RefCell<Option<Resident>> = RefCell::new(Some(Resident {
            child,
            dir: PathBuf::from("/nonexistent"),
            name: "Reader".to_string(),
            book: Some(book.clone()),
        }));
        // The pre-open's own memory, as the loop holds it: this book has had a
        // reader started on it.
        let mut pre_opened = Some(book.clone());
        let mut reaped_book: Option<PathBuf> = None;

        // The idle pass, once a second, exactly as `main` runs it.
        let pass = |resident: &RefCell<Option<Resident>>,
                    pre_opened: &mut Option<PathBuf>,
                    reaped_book: &mut Option<PathBuf>| {
            let gone = resident.borrow_mut().as_mut().is_some_and(Resident::is_gone);
            if gone {
                resident.borrow_mut().take();
                if pre_opened.is_some() && reaped_book != pre_opened {
                    reaped_book.clone_from(pre_opened);
                    *pre_opened = None;
                }
            }
            gone
        };

        for _ in 0..400 {
            if pass(&resident, &mut pre_opened, &mut reaped_book) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        // Gone from the launcher's view, so there is nothing left to signal:
        // the next open forks a reader instead of sending SIGUSR2 to a corpse
        // and waiting for a panel that never comes.
        assert!(resident.borrow().is_none(), "the launcher still believes a reader is parked");
        assert!(!in_proc.exists(), "{} is still in /proc after the reap", in_proc.display());
        // And the pre-open is owed another go at that book, which is the rest
        // of round 68d item 5.
        assert_eq!(pre_opened, None, "the pre-open would still say a reader has been tried");
        assert_eq!(reaped_book, Some(book.clone()));
        assert_eq!(
            panel::pre_open(true, false, pre_opened.as_deref(), Some(&book), Some(u64::MAX)),
            panel::PreOpen::Start
        );

        // ONCE PER BOOK AND NEVER A START A SECOND. The second start dies too,
        // and this time the mark stands: `AlreadyTried` is what stops a reader
        // that will not stay up being forked once a second for ever.
        pre_opened = Some(book.clone());
        let again = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg("exit 3")
            .stdin(std::process::Stdio::null())
            .spawn()
            .expect("the second reader");
        *resident.borrow_mut() = Some(Resident {
            child: again,
            dir: PathBuf::from("/nonexistent"),
            name: "Reader".to_string(),
            book: Some(book.clone()),
        });
        for _ in 0..400 {
            if pass(&resident, &mut pre_opened, &mut reaped_book) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(resident.borrow().is_none());
        assert_eq!(pre_opened, Some(book.clone()), "a second reap bought a third start");
        assert_eq!(
            panel::pre_open(true, false, pre_opened.as_deref(), Some(&book), Some(u64::MAX)),
            panel::PreOpen::AlreadyTried
        );
    }
}

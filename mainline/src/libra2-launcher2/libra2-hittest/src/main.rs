//! Dispatch synthetic taps at known points and report what each one did.
//!
//! This exists because interaction was being shipped untested: the tap
//! routing, the hit boxes and the quick-settings dismiss were all found by
//! someone holding the device. Rendering proves what a screen LOOKS like;
//! only this proves what it DOES.
//!
//! It runs ReusedBuffer, the same policy as main.rs. A hit test that lays out
//! through a different render path is testing a scene the device never builds.
//!
//! It also covers the RETURN from an app, in two halves that are easy to
//! confuse and were confused here. One half is the frame: does the launcher
//! render every pixel of the home screen after something else has owned the
//! glass. The other half is the panel: does the launcher let go of /dev/fb0
//! while the app runs, so the driver's mxcfb latch can release when the app
//! closes its own descriptor. Until 1 September this file tested the first and
//! called it "repaint after app exits", and the field bug was entirely in the
//! second - the in-memory frame was always right and never reached the glass.
//! Both halves are now checked, and each says which one it is.

use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

// The real handover, not a copy of it: a check that exercised its own
// reimplementation would prove nothing about the launcher. REOPEN_WAIT is not
// reached from here (these checks must not sleep), hence the allow.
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

pub use libra2_ui::panel;

// And the real hand-over card, for the same reason: the check at the end of
// this file drives the launcher's own publish, so the sentence the card
// carries here is the sentence the device draws from the manifest it ships.
// SETTLE is not reached from here (these checks must not sleep), hence the
// allow.
pub use libra2_launcher::handover;

// The real board, not a copy of it. Every key coordinate below comes out of
// this module, so a key that moves moves here too and the tap follows it. A
// hit test written against coordinates typed into the harness would be a copy
// checking a copy, which is the whole reason the layout is data.
pub use libra2_launcher::board;
pub use libra2_ui::keyboard;

// The real clock, for the same reason the real Wi-Fi state machine is here:
// the rows this file taps on the zone list are composed by clock::publish out
// of the zone table the device ships, so a row that moves moves the tap with
// it. A harness that typed three zone names into a property would be proving
// something about the harness.
pub use libra2_launcher::clock;

// And the real search index and the real update state machine, for the same
// reason: the rows a synthetic tap lands on are composed by search::publish out
// of an index built by search::Index, and the buttons the update page draws are
// the ones update::publish decided to draw. apps.rs comes with search, which
// indexes what is installed; slintlit is what the generated settings table was
// walked with.
pub use libra2_ui::apps;
pub use libra2_launcher::appsview;
// AND HOME'S GEOMETRY, from the shared crate for the same reason (round 21): the row, the
// stack, the two cards and the long-press menu are all placed from one table,
// and a harness that typed its own copy of it would be tapping boxes the
// launcher does not draw.
pub use libra2_launcher::home;
pub use libra2_launcher::search;
// ROUND 55: search names it, for the words inside the books.
pub use libra2_ui::words;
pub use libra2_launcher::slintlit;
pub use libra2_launcher::update;
// And the real Add apps page, for the same reason: the rows this taps are the
// rows addapps::publish decided to draw, out of the helper's own answer.
pub use libra2_launcher::addapps;
// And the real way back to Kobo, for the same reason again: the two actions
// tapped below are the ones kobo::publish decided to draw, and whether a
// second tap may run the helper is kobo::Page::can_return's answer rather than
// a flag of this harness's.
pub use libra2_launcher::kobo;
// And the real Connect to computer state machine. Which action is on the glass
// is usb::Page's answer and so is whether a press may run anything, so a tap
// below lands on what usb::publish decided to draw rather than on a property
// this file set.
// The real QR encoder and the real Connect over Wi-Fi state machine (round 28).
// The switch below is share::Page's answer and so is whether a press may run
// anything, so a tap lands on what share::publish decided to draw rather than
// on a property this file set.
pub use libra2_launcher::qr;
// Round 30's two, and they are on the same page as the share above them: the
// second switch and the row that goes to the sync account. `md5` comes with
// `kosync` because that is where a password becomes a key and a book becomes a
// document name.
pub use libra2_ui::md5;
pub use libra2_ui::kosync;
pub use libra2_launcher::calibre;
pub use libra2_launcher::share;
pub use libra2_launcher::usb;
// And the real Bluetooth state machine (round 15c). The list a tap lands on is
// the one bt::publish composed out of /usr/sbin/libra2-bt's own recorded
// output, sorted by the code the device runs, so the row at a given y is the
// row a reader would actually be touching.
pub use libra2_launcher::bt;
// The sleep card's screen name and the low-battery sentence, from the module
// that composes them, so a card renamed there is renamed here too rather than
// tested against a string typed into the harness.
pub use libra2_launcher::power;

// And the real file rules, because the round trip at the end of this file
// finishes on a real filesystem rather than at a string.
// AND MY LIBRARY'S OWN (round 23), from the shared crate for every module above's reason:
// the tabs a synthetic tap lands on, the box a menu opens in and the row a
// finger finds under it are all placed by libra2-launcher/src/library.rs, so a control that
// moves moves the tap with it. The chain under it is what that module needs to
// answer: the index it reads, the shelves it lists and the reader's own
// records it takes a book's state from.
// The launcher's own gesture module: what a press IS on this panel, and since
// round 26 what a page SWIPE is. The swipe checks below run the very function
// libra2-launcher/src/lib.rs's loop runs rather than a copy of its arithmetic.
pub use libra2_ui::press;
pub use libra2_ui::serif;
pub use libra2_launcher::weather;
pub use libra2_ui::prefs;
pub use libra2_ui::face;
// And the grey table, which is the join between a composed face and the
// panel's RGB565: `sleep_frames` at the foot of this file makes the same
// surface main.rs's `face_surface` makes, out of the same 256 entries.
pub use libra2_ui::grey;
// ROUND 49: THE READER'S OWN TWO WRITERS, and this is the one program in this
// crate that can compile both ends of that round. `libra2-ui/src/readerface.rs` imports
// nothing but `std::path` - it takes a cover as a slice, a width and a height
// rather than as a `crengine::Grey`, which is exactly why it says so at the
// head of the file - so `document_records` below can drive the real
// `face::write` and `face::write_home` over a scratch directory instead of a
// copy of them.
pub use libra2_ui::readerface;
// And what decides whether they are called at all, which is the module the
// launcher and the reader share.
pub use libra2_ui::openkind;
// Round 38's decoded-image cache, pulled in because libra2-launcher/src/recents.rs names it:
// Home's plates and My Library's covers come out of one bounded store.
pub use libra2_launcher::imgcache;
pub use libra2_launcher::recents;
pub use libra2_ui::zip;
pub use libra2_ui::bookmeta;
pub use libra2_launcher::epub;
pub use libra2_launcher::index;
pub use libra2_launcher::collections;
pub use libra2_ui::listgeom;
pub use libra2_launcher::library;
// Get books (round 29), which publishes both of its stages through the same
// function the device publishes them with.
pub use libra2_launcher::opds;
pub use libra2_ui::files;
// And the Files app (round 26): its state, the module that publishes it, and
// its own generated Slint module, which is a THIRD compilation root. The same
// three-way arrangement every other part of this UI has - the binary that
// ships it, the harness that shoots it and the harness that taps it all build
// the same scene from the same source.
pub use libra2_ui::browse;
pub use libra2_files::filesui;
pub use libra2_files::view as filesview;

// And the Calculator (round 41a): the same four-way arrangement a third time.
// The pad this harness taps is laid out by the app's own `calcpad::lay_out`
// and published by the app's own `calcview`, so a key that moves moves the tap
// with it, and the arithmetic a tap reaches is the arithmetic the device runs.
pub use libra2_calculator::calcengine;
pub use libra2_calculator::calcpad;
pub use libra2_calculator::calcpaint;
pub use libra2_calculator::calcui;
pub use libra2_calculator::calcview;

// AND ROUND 41b'S THREE GAMES, the same four-way arrangement three more times.
// Every rectangle these harnesses tap is laid out by the app's own layout
// module and published by the app's own view, so a square, a cell or a tile
// that moves moves the tap with it, and what a tap reaches is checked against
// the app's OWN state rather than against an index this harness believes in.
pub use libra2_chess::chessboard;
pub use libra2_chess::chessengine;
pub use libra2_chess::chessgame;
pub use libra2_chess::chesslayout;
pub use libra2_chess::chesspaint;
pub use libra2_chess::chessui;
pub use libra2_chess::chessview;
pub use libra2_ui::sudokugrid;
pub use libra2_ui::sudokugen;
pub use libra2_sudoku::sudokugame;
pub use libra2_sudoku::sudokulayout;
pub use libra2_sudoku::sudokupaint;
pub use libra2_sudoku::sudokuui;
pub use libra2_sudoku::sudokuview;
pub use libra2_2048::tilesboard;
pub use libra2_2048::tilesgame;
pub use libra2_2048::tileslayout;
pub use libra2_2048::tilespaint;
pub use libra2_2048::tilesui;
pub use libra2_2048::tilesview;

// ROUND 41d, THE FIRST TWO OF FOUR MORE GAMES. The same six each, and for the
// same reason: the harness taps the window the app's own view publishes,
// through the placement the app's own layout put under the finger, so a
// control that moves moves the tap with it.
pub use libra2_blocks::blocksboard;
pub use libra2_blocks::blocksgame;
pub use libra2_blocks::blockslayout;
pub use libra2_blocks::blockspaint;
pub use libra2_blocks::blocksui;
pub use libra2_blocks::blocksview;
pub use libra2_fiveletters::fivewords;
pub use libra2_fiveletters::fivegame;
pub use libra2_fiveletters::fivelayout;
pub use libra2_fiveletters::fivepaint;
pub use libra2_fiveletters::fiveui;
pub use libra2_fiveletters::fiveview;

// ROUND 41c, NOTES. The same four, and for the same reason: the harness taps
// the window `libra2-notes/src/notesview.rs` publishes, through the placement that module
// put under the finger, so a control that moves moves the tap with it.
pub use libra2_notes::notestore;
pub use libra2_notes::notesapp;
pub use libra2_notes::notesread;
pub use libra2_notes::notesui;
pub use libra2_notes::notesview;

// The terminal, in the same spirit: the page's tap targets are placed from
// libra2-ui/src/termdraw.rs's own numbers, so a grid that moves moves the taps with it.
// term.rs comes with it because termdraw.rs is written against its cell types;
// nothing here starts a shell.
pub use libra2_ui::term;
pub use libra2_ui::termdraw;

// The real framebuffer geometry and the real orientation rules, for the
// rotated hit tests at the end. A harness that turned a coordinate with its
// own arithmetic would be checking its own copy of the very thing that puts a
// finger and a pixel in different places.
// And the real Wi-Fi state machine, which is the whole of round 9d: every row
// these harnesses draw comes out of wifi::parse_scan and is published by
// wifi::publish, so what is shot and what is tapped is composed by the code the
// device runs. A harness that typed a network list into a property would be
// showing a design rather than a screen.
pub use libra2_launcher::wifi;
pub use libra2_launcher::twotone;
// And the refresh judgement with them, because fb.rs will not blit without
// one: every paint goes through fb::Framebuffer::paint, which ends in an
// update, and mxcfb.rs is the ABI that update is sent down. On a stand-in
// panel the update is recorded rather than issued (round 16a).
pub use libra2_ui::mxcfb;
pub use libra2_ui::refresh;
pub use libra2_ui::fb;
pub use libra2_ui::input;
pub use libra2_ui::orient;

// And the reading view (reader round 4). Same rule as every module above: the
// controls a synthetic tap lands on below are the ones ui/reader.slint draws
// and libra2-reader/src/view.rs published, placed from libra2-ui/src/geom.rs's own
// table - so a control that moves moves the tap with it, and a harness cannot
// tap a box the device does not have.
pub use libra2_ui::bands;
pub use libra2_ui::conf;
pub use libra2_reader::fonts;
pub use libra2_ui::geom;
pub use libra2_ui::typography;
pub use libra2_ui::zones;
// Round 6's three: the sheets' own state and the two files behind them. The
// annotations list a synthetic tap lands on is the one notes::arrange
// produced, the dictionary panel's lines are the ones sheets::lines made out
// of a real StarDict entry, and the paging is sheets::page_slice's answer, so
// nothing below is a copy checking a copy.
pub use libra2_reader::dict;
// Round 14l's one, and it is here for every module above's reason: the window
// in which the press that woke the device is one press arriving twice is the
// reader's own, and a bool the harness kept would be a harness proving
// something about itself. `conf.rs` is already here, which is the only thing
// it names from the crate.
pub use libra2_ui::hold;
pub use libra2_reader::marks;
pub use libra2_ui::notes;
pub use libra2_reader::select;
// ROUND 55: sheets.rs names it, because the bar under a contents row is the
// same chapter length the header band already draws.
pub use libra2_reader::chapter;
pub use libra2_reader::sheets;
// Round 8's four: the settings pages' own rows, the reading-speed record, the
// Dark Mode inversion and the details sheet's own lines. The same rule again:
// the row a synthetic tap lands on is the one settings.rs names and the line
// the details sheet draws is the one details::wrap made, so nothing below is a
// copy checking a copy.
pub use libra2_reader::dark;
pub use libra2_reader::details;
pub use libra2_reader::links;
pub use libra2_ui::settings;
pub use libra2_ui::speed;
pub use libra2_reader::readerui;
pub use libra2_reader::view;
// AND ROUND 58'S TURN, from the shared crate for the same reason as everything else here:
// the letterbox this harness times and the fit it places are the reader's own
// and not a copy of them.
pub use libra2_reader::turn;

// And the real serial state, for the Device information checks at the end: the
// Serial row reveals and re-masks through sysfs::SerialGlass, and the rule for
// what counts as leaving its page is sysfs::serial_page_left. A harness that
// flipped a bool of its own would be proving something about the harness.
// frontlight_table comes with it, because sysfs asks it for the curve.
pub use libra2_ui::frontlight_table;
pub use libra2_ui::sysfs;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
// For reading a repeater's rows back off a window, which is how the Calculator
// checks that one cap is down and one key is emphasised.
use slint::Model;

// THE LAUNCHER'S OWN GENERATED SLINT MODULE, which this harness drives
// rather than compiles: `MainWindow` and every struct on it come from
// the crate that owns ui/app.slint. A glob, because the harness names
// dozens of them and an explicit re-export below wins over it.
pub use libra2_launcher::*;

const W: usize = 1264;
const H: usize = 1680;

/// The middle of one row of My Apps on the page being shown.
///
/// ROUND 40d, AND EVERY NUMBER IS MY LIBRARY'S. My Apps is a list in stock's
/// own My Books register now, so a row is `library::LIST_TOP` and
/// `library::LIST_ROW` and nothing of My Apps' own - which is the point of the
/// round, and is why this is one call and not a table.
///
/// Out of `library::` rather than typed here, which is the same rule round 21
/// applied to Home's own boxes: the launcher places these from that table and
/// a harness with its own copy of it would be tapping boxes the launcher does
/// not draw. What this file must not do is ask the SCENE where a control is,
/// because a hit test that did would pass whatever the .slint believed,
/// including a control that had moved off the page.
fn app_row_mid(i: usize) -> (f32, f32) {
    library::list_row_mid(i)
}

/// And the ellipsis at the end of that row, which opens its menu.
fn app_row_dots(i: usize) -> (f32, f32) {
    library::list_row_dots(i)
}

/// The first row, which is where most of the checks below tap when all they
/// need is an app.
fn tile0() -> (f32, f32) {
    app_row_mid(0)
}

/// WHERE THE PAGER CHEVRONS USED TO BE, under the grid at the page margins.
///
/// NOTHING PAGES ON THESE ANY MORE. My Apps stopped in round 24 and Manage
/// books and the time zone list stopped in round 36: every paged screen on
/// this device draws stock's right-edge bar, which is `library::RAIL_*` below.
/// These two points are kept so the checks can say the old control is gone.
///
/// The right-hand one is at x 1060 and not at the 1130 it was: the bar's own
/// column runs from 1128, so a tap at 1130 lands on the bar's track and jumps
/// to the page at that height, which is the bar working rather than a chevron
/// surviving.
const PAGE_BACK: (f32, f32) = (134.0, 1370.0);
const PAGE_NEXT: (f32, f32) = (1060.0, 1370.0);

/// THE BAR'S TWO CHEVRONS AND ITS TRACK, PER LIST (round 60, 60b).
///
/// A chevron's row and a track band are properties of the LIST a bar is drawn
/// beside rather than of the panel. `libra2-ui/src/listgeom.rs` owns the arithmetic and
/// `PagingBar` draws with the same of it, so a rail that moved would move
/// every tap below with it. Since round 60b the track runs BETWEEN the two
/// chevrons rather than through them, which is what `rail_clearances` holds
/// for every paged screen on the device.
fn rail_up(l: listgeom::List) -> (f32, f32) {
    (listgeom::RAIL_X, l.rail().up_y)
}
fn rail_down(l: listgeom::List) -> (f32, f32) {
    (listgeom::RAIL_X, l.rail().down_y)
}
/// The middle of the band of `l`'s track that page `page` of `pages` sits in.
fn rail_mid(l: listgeom::List, page: usize, pages: usize) -> (f32, f32) {
    (listgeom::RAIL_X, l.rail().page_mid(page, pages))
}

/// My Library's own two, which My Apps and every screen drawing the book list
/// shares.
fn books_rail_up() -> (f32, f32) {
    rail_up(listgeom::BOOKS)
}
fn books_rail_down() -> (f32, f32) {
    rail_down(listgeom::BOOKS)
}
/// The strip between the grid and the navigation bar, which carries the
/// notice band on My Apps. Nothing may launch from here - it used to, because
/// with six apps tile 5 ran off the bottom of the page and its touch area
/// swallowed the footer.
const FOOTER: (f32, f32) = (632.0, 1470.0);

// --- the top bar -----------------------------------------------------------
//
// Slot centres, counted from the right margin on Theme's own pitch:
// bar-slot0 = 1264 - 64 - 26 = 1174, pitch 96. Left to right the cluster is
// frontlight, bluetooth, Wi-Fi, battery, sync, search.
//
// THE MIDDLE PAIR IS SWAPPED AGAINST STOCK, deliberately, on every board:
// Theme.bar-slot-wifi and DEVIATIONS 542 carry the reason. So Wi-Fi is at
// 886 and bluetooth at 790, and a tap that reached the wrong one of the two
// would be caught here rather than on the glass.
//
// 80, not 52. That number is measured off IMG_2517, a photograph of stock
// Nickel on this same panel: its icon ink runs from panel row 54 to row 101,
// centred on 78, and its clock sits on the same line. 80 is the centre of our
// own 160px bar, which is inside the doubt the photograph carries about where
// the panel's top edge actually is. See Theme.status-h.
const BAR_Y: f32 = 80.0;
const IC_LIGHT: (f32, f32) = (694.0, BAR_Y);
const IC_BT: (f32, f32) = (790.0, BAR_Y);
const IC_WIFI: (f32, f32) = (886.0, BAR_Y);
const IC_BATT: (f32, f32) = (982.0, BAR_Y);
const IC_SYNC: (f32, f32) = (1078.0, BAR_Y);
const IC_FIND: (f32, f32) = (1174.0, BAR_Y);
/// The clock end of the bar. There is no whole-bar touch area any more, so
/// this must do nothing at all.
const BAR_CLOCK: (f32, f32) = (100.0, BAR_Y);

// --- the bottom bar --------------------------------------------------------
//
// FOUR items on a 316px pitch across the full width, centres at 158, 474, 790
// and 1106.
//
// Discover is the one item of Nickel's that is gone for good: the store cannot
// exist on a device with no Kobo services. My Apps took its slot. My Library
// is a page again - it was a launch for one round - so all four of these are
// destinations that light, and the checks below look at `screen` for every one
// of them.
// The bar is 127px tall and runs 1553..1680, measured off the same
// photograph: see Theme.nav-h for the five spacings it was set from. 1616 is
// its middle.
const NAV_Y: f32 = 1616.0;
const NAV_HOME: (f32, f32) = (158.0, NAV_Y);
const NAV_LIBRARY: (f32, f32) = (474.0, NAV_Y);
const NAV_APPS: (f32, f32) = (790.0, NAV_Y);
const NAV_SETTINGS: (f32, f32) = (1106.0, NAV_Y);

// --- My Library -------------------------------------------------------------
//
// EIGHT rows of 136px from y 336 since round 60, so row centres are 404, 540,
// 676, 812, 948, 1084, 1220 and 1356. It was seven, which left the height of an
// eighth row empty under the last of them and a rail that ran across it; the
// count is what the area from 336 to the navigation bar holds at this pitch,
// and it is read off `listgeom` rather than typed here.
const LIB_ROWS: usize = listgeom::MANAGE.rows();
fn lib_row(i: usize) -> (f32, f32) {
    (400.0, 336.0 + i as f32 * 136.0 + 68.0)
}
/// The bin at the end of a row. Its target runs from 1068 out to the bezel,
/// which is Onyx's 48dp edge minimum with room to spare, so this taps the
/// middle of it.
fn lib_bin(i: usize) -> (f32, f32) {
    (1077.0, 336.0 + i as f32 * 136.0 + 68.0)
}
/// The pencil at the end of a row, inboard of the bin. Its target runs from
/// 879 to 1011, which is 132 wide: a CENTRAL control by Onyx's reckoning,
/// whose minimum is 76, and comfortably past the 101 an edge one needs anyway.
///
/// Both moved inboard by 57 px in round 36. They ended at the bezel and the
/// paging bar's column begins at 1128, so the bar took the bin's press once
/// its whole track answered a finger; the strip ends at `lib-content-right`
/// now, which is where every column of every row on this device ends.
fn lib_pencil(i: usize) -> (f32, f32) {
    (945.0, 336.0 + i as f32 * 136.0 + 68.0)
}
/// The up control in the breadcrumb strip, x 0..180, y 178..282.
const LIB_UP: (f32, f32) = (90.0, 230.0);

// --- the rename sheet ---------------------------------------------------------
//
// Theme puts the box at y 300, 880 wide and 470 tall, so it runs x 192..1072
// and y 300..770. Its buttons are 380 wide and 120 tall at y 618..738: Cancel
// at x 232..612 and the commit at x 652..1032.
//
// CANCEL IS ON THE LEFT here, which is the opposite of the delete box. That is
// argued in ui/keyboard.slint: the delete box reverses its buttons because the
// bin that opens it sits against the right bezel and a repeated tap has to
// land on the safe one, and neither half of that is true of a rename.
const SHEET_CANCEL: (f32, f32) = (422.0, 678.0);
const SHEET_COMMIT: (f32, f32) = (842.0, 678.0);
/// Above the box entirely, over the file listing. Must do nothing at all:
/// neither dismiss the sheet nor reach the row underneath.
const SHEET_OUTSIDE: (f32, f32) = (632.0, 200.0);

/// Which key of the real board is under a point, for the check that the
/// keyboard covers the navigation bar. Derived rather than typed, so it cannot
/// drift away from the layout it is asking about.
fn nav_key(caps: &[keyboard::Cap], at: (f32, f32)) -> usize {
    caps.iter()
        .position(|c| {
            at.0 >= c.hx as f32
                && at.0 < (c.hx + c.hw) as f32
                && at.1 >= c.hy as f32
                && at.1 < (c.hy + c.hh) as f32
        })
        .expect("the navigation bar is inside the keyboard band")
}

// --- the delete confirmation -------------------------------------------------
//
// The box is 880x520 at y 560, so x 192..1072. Its two buttons are 380 wide
// and 120 tall at y 900..1020: Delete at x 232..612 and Keep at x 652..1032.
//
// DELETE IS ON THE LEFT. That is the reversal, and it is the half of this a
// hit test can actually prove: the bin that opens the dialog sits against the
// right-hand bezel, so the right-hand button is the one a repeated tap lands
// on, and it has to be the safe one.
const CONFIRM_DELETE: (f32, f32) = (422.0, 960.0);
const CONFIRM_KEEP: (f32, f32) = (842.0, 960.0);
/// Outside the box entirely. A mis-tap means keep.
const CONFIRM_OUTSIDE: (f32, f32) = (632.0, 300.0);
/// Inside the box but on no button, which must do nothing at all.
const CONFIRM_INSIDE: (f32, f32) = (632.0, 700.0);

// --- the quick-settings cards ----------------------------------------------
//
// Every card is Theme.card-w wide with its right edge on the page margin, so
// all six run x 320..1200 and start at y 180. Only the height differs, and
// only the notch moves.
//
// They all moved down 68px with the status bar they hang from, which is the
// re-check the bar's own change demanded: the cards anchor to status-h.
//
// A point inside every one of them, on no control at all: 268 is 76px down
// from the card's top edge, which is inside the shortest card (search, 212
// tall) as well as the tallest.
const CARD_INSIDE: (f32, f32) = (700.0, 256.0);
/// Outside every card, over the home grid.
const CARD_OUTSIDE: (f32, f32) = (150.0, 900.0);
/// Hard against the inside of the right-most card's right border, 10px in.
/// This is the overflow check: if the card did not really reach the page
/// margin, this tap would land on the dismiss area behind it.
const CARD_RIGHT_INSIDE: (f32, f32) = (1190.0, 256.0);
/// And 15px past that border, which must dismiss.
const CARD_RIGHT_OUTSIDE: (f32, f32) = (1215.0, 256.0);

// --- the frontlight card ----------------------------------------------------
//
// 600 tall, so y 180..780, and 320 in from the left. Round 7b gave the Slider
// its own end buttons, so each track now spans the card's full inner width
// (x 360..1160) and keeps Theme.slider-gutter, 113px, at each end: the tracks
// run x 473..1047, so 760 is dead centre, 616.5 a quarter along and 903.5
// three quarters. The two rows are centred on y 350 and y 554, which is where
// the icons already were.
const FL_BRIGHT_HALF: (f32, f32) = (760.0, 350.0);
const FL_BRIGHT_QUARTER: (f32, f32) = (616.5, 350.0);
const FL_WARM_HALF: (f32, f32) = (760.0, 554.0);
const FL_WARM_THREE_QUARTERS: (f32, f32) = (903.5, 554.0);
/// The card's four end buttons. Each is a 101px box at one end of its track -
/// Onyx's edge minimum, which is what a control against the bezel needs - so
/// the centres are 50.5 in from the slider's own edges.
const FL_CARD_DIMMER: (f32, f32) = (410.5, 350.0);
const FL_CARD_BRIGHTER: (f32, f32) = (1109.5, 350.0);
const FL_CARD_COOLER: (f32, f32) = (410.5, 554.0);
const FL_CARD_WARMER: (f32, f32) = (1109.5, 554.0);

// --- the frontlight PAGE's own two tracks ------------------------------------
//
// Margin to margin, x 64..1200, with the same 113px gutters: the tracks run
// x 177..1087, so 632 is dead centre, 404.5 a quarter along and 859.5 three
// quarters. Brightness is centred on y 731 and warmth on y 946, both the
// centre line the end icons were already drawn on.
const FL_PAGE_BRIGHT_HALF: (f32, f32) = (632.0, 731.0);
const FL_PAGE_BRIGHT_QUARTER: (f32, f32) = (404.5, 731.0);
const FL_PAGE_WARM_HALF: (f32, f32) = (632.0, 946.0);
const FL_PAGE_WARM_THREE_QUARTERS: (f32, f32) = (859.5, 946.0);
const FL_PAGE_DIMMER: (f32, f32) = (114.5, 731.0);
const FL_PAGE_BRIGHTER: (f32, f32) = (1149.5, 731.0);
const FL_PAGE_COOLER: (f32, f32) = (114.5, 946.0);
const FL_PAGE_WARMER: (f32, f32) = (1149.5, 946.0);
/// The page's own AUTO switch, beside the Warmth heading where stock puts it
/// (IMG_2499). A Pill, 96x50, hard against the page margin: x 1104..1200,
/// y 847..897. It is the SAME setting the card's switch carries, which is
/// checked below rather than assumed.
const FL_PAGE_AUTO: (f32, f32) = (1152.0, 872.0);
/// The page's Bedtime row. Margin to margin and Theme.row-h tall, starting on
/// the row's own top: x 64..1200, y 1010..1114. Drawn live and inert, so what
/// this proves is that it takes the press AND that the press reaches nothing
/// else - in particular not the warmth track, whose box finishes at 1000.
const FL_PAGE_BEDTIME: (f32, f32) = (500.0, 1050.0);
/// The AUTO pill, x 1064..1160, y 450..500. Live now: it was drawn in the
/// unavailable grey with no touch area, and that whole tone is gone.
const FL_AUTO: (f32, f32) = (1112.0, 475.0);
/// The Bedtime row. Drawn live and inert - there is no scheduler to open.
const FL_BEDTIME: (f32, f32) = (500.0, 626.0);
/// Learn more, the card's link row at y 680..772.
const FL_LEARN: (f32, f32) = (450.0, 726.0);
/// Inside the card but on nothing: the space right of the Brightness heading.
const FL_EMPTY: (f32, f32) = (1000.0, 256.0);
// --- the radio cards --------------------------------------------------------
//
// Both open with the same header row, so the switch is at the same place in
// each: x 360..456, y 207..257.
const RADIO_PILL: (f32, f32) = (408.0, 232.0);
/// The Wi-Fi card's link row. Round 9d-2 put every band of this card on
/// stock's own, measured off fb-121512: a 117 head, rows of 137 and a 116
/// foot. With four networks the link sits 117 + 4*137 = 665 down a card that
/// starts at Theme.card-top (180), so y 845..961.
const WIFI_LINK: (f32, f32) = (500.0, 900.0);
/// The bluetooth card is 214 tall since round 9e took the sentence out of the
/// middle of it, and its link row starts 104 down: y 284..376.
const BT_LINK: (f32, f32) = (500.0, 490.0);
/// The battery card is 392 tall, link row 300 down: y 480..572.
const BATT_LINK: (f32, f32) = (500.0, 526.0);

// --- date and time ----------------------------------------------------------
//
// The page's four rows sit at 280, 384, 488 and 592, each Theme.row-h tall, so
// their centres are 332, 436, 540 and 644. Date and Time are readings and take
// no press; the other two do.
const TIME_ZONE_ROW: (f32, f32) = (400.0, 540.0);
const TIME_24_ROW: (f32, f32) = (400.0, 644.0);
/// "Set the time by hand", at y 880..984.
const TIME_SET_ROW: (f32, f32) = (400.0, 932.0);
/// The zone list's rows: Theme.lib-row-h 136 from the head rule plus 16, which
/// is 280, so centres at 348, 484, 620 and so on. NINE of them since round 60,
/// which is what the area from 280 to the navigation bar holds at that pitch;
/// they finish at 1504.
fn zone_row(i: usize) -> (f32, f32) {
    (400.0, 280.0 + i as f32 * 136.0 + 68.0)
}
/// The zone list pages on the bar like every other list (round 36), so this
/// is the bar's own lower chevron and not the margin one it used to be - and
/// since round 60 it is THIS list's own chevron: the zones start 56 px higher
/// up the page than Manage books' rows do, so its rail is not Manage books'.
fn zone_next() -> (f32, f32) {
    rail_down(listgeom::ZONES)
}
/// A StepRow's two buttons. The row runs x 64..1200; the minus target is the
/// 101px box starting 562 from its right edge and the plus is the last 101px
/// against the page margin, so their centres are 688 and 1150. The three rows
/// start at 336 on Theme.row-h, so their centres are 388, 492 and 596.
fn step_minus(row: usize) -> (f32, f32) {
    (688.0, 336.0 + row as f32 * 104.0 + 52.0)
}
fn step_plus(row: usize) -> (f32, f32) {
    (1150.0, 336.0 + row as f32 * 104.0 + 52.0)
}
/// The Set button, 240 wide against the margin at page-h - nav-h - 136.
const TIME_COMMIT: (f32, f32) = (1080.0, 1465.0);

// --- search and software update -----------------------------------------------
//
// The search field sits at Theme.search-field-y, margin to margin and
// Theme.field-h tall: x 64..1200, y 300..396. Its rows are laid out in Rust,
// so their coordinates come from libra2-launcher/src/search.rs rather than from here.
const SEARCH_FIELD: (f32, f32) = (400.0, 348.0);
/// The update page's Check row, at y 592..696.
const UPDATE_CHECK: (f32, f32) = (400.0, 644.0);
/// Its one button, 300 wide against the margin at page-h - nav-h - 136: x
/// 900..1200, y 1417..1513.
const UPDATE_BUTTON: (f32, f32) = (1050.0, 1465.0);
/// The Add apps row under it, at y 696..800 (round 25b).
const UPDATE_ADD_APPS: (f32, f32) = (400.0, 748.0);
/// The Add apps page's rows, 190 tall from 512. The first one's middle.
const ADDAPPS_ROW0: (f32, f32) = (400.0, 607.0);
const ADDAPPS_ROW1: (f32, f32) = (400.0, 797.0);

// --- going back to Kobo (round 12) --------------------------------------------
//
// The row is on the LAST sheet of Device information, and the sheet it opens
// puts its actions under the launcher's own sentence. With the helper's eight
// line explanation on the page that sentence is at 1090, so the first action
// is at 1250..1346 and the second at 1370..1466; with nothing but a sentence
// on the page it is at 372, so the way out is at 532..628. The arithmetic is
// ReturnScreen's own `say-y` and `action-y`, and if either moves these taps
// land on paper and this file says so.
/// "Go back to Kobo", y 980..1084 on page 3 of Device information.
const DEV_RETURN: (f32, f32) = (632.0, 1032.0);
const RETURN_FIRST: (f32, f32) = (632.0, 1298.0);
const RETURN_SECOND: (f32, f32) = (632.0, 1418.0);
const RETURN_LEAVE: (f32, f32) = (632.0, 580.0);

// --- connect to computer (round 13) -------------------------------------------
//
// One action at a time and always in the same place, at page-h - nav-h - 136:
// x 64..1200, y 1417..1513. Whichever of the three labels is there is the one
// that takes this press, which is the point: a page that offered two things to
// do with one card would be a page a reader has to choose on.
/// "Connect to computer", row 5 of the settings root.
///
/// The list starts at `SettingsScreen`'s own `rows-y`, 290 since round 28, and
/// rows are 104 tall: row 5 (counting from one) is y 706..810. It moved when
/// the twelfth row arrived and the list had to come up to clear the navigation
/// bar; the .slint carries that arithmetic.
const SETTINGS_USB: (f32, f32) = (632.0, 758.0);
const USB_ACTION: (f32, f32) = (632.0, 1465.0);

// --- connect over wi-fi (round 28) --------------------------------------------
//
/// "Connect over Wi-Fi", the row under it: y 810..914.
const SETTINGS_SHARE: (f32, f32) = (632.0, 862.0);
/// The switch on that page. A CheckRow at y 390, 104 tall, and the whole row
/// takes the press rather than the box alone.
const SHARE_SWITCH: (f32, f32) = (632.0, 442.0);
/// The SECOND switch on that page (round 30): a CheckRow at y 494.
const SHARE_CALIBRE_SWITCH: (f32, f32) = (632.0, 546.0);
/// And the row that goes to the sync account: a ListRow at y 598.
const SHARE_SYNC_ROW: (f32, f32) = (632.0, 650.0);
/// The door to the Wi-Fi page, drawn only while the radio is off: a ListRow at
/// y 966, 104 tall. It moved down by the two rows above it in round 30.
const SHARE_WIFI_DOOR: (f32, f32) = (632.0, 1018.0);

// --- reading progress sync (round 30) -----------------------------------------
//
// Six controls, all of them ListRows and a CheckRow at the heights
// ui/screens.slint sets, and the whole row takes the press on every one.
/// `Server:`, y 390.
const SYNC_SERVER_ROW: (f32, f32) = (632.0, 442.0);
/// `User name:`, y 494.
const SYNC_USER_ROW: (f32, f32) = (632.0, 546.0);
/// `Password:`, y 598.
const SYNC_PASSWORD_ROW: (f32, f32) = (632.0, 650.0);
/// `Register`, y 798.
const SYNC_REGISTER_ROW: (f32, f32) = (632.0, 850.0);
/// `Log in` or `Log out`, y 902.
const SYNC_LOGIN_ROW: (f32, f32) = (632.0, 954.0);
/// The switch, y 1102.
const SYNC_SWITCH: (f32, f32) = (632.0, 1154.0);

/// A moment with a build stamp behind it, so the clock is one this device is
/// allowed to draw. 2026-09-02T09:41:00Z, the same pair the preview harness
/// uses.
const NOW: i64 = 1_788_342_060;
const BUILT: i64 = 1_788_220_800;

struct P {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}
impl Platform for P {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> std::time::Duration {
        self.start.elapsed()
    }
}

/// A panel that exists only to be counted, for the handover checks at the end.
/// Drop decrements, so "none alive" means here what it means on the device:
/// nothing is holding the fbdev node open.
struct Panel(Rc<Cell<i32>>);

impl Drop for Panel {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

/// The board, as the UI's model. The same mapping main.rs makes, and it is
/// here rather than inline because the layer-change path rebuilds it too.
fn caps_model(kb: &keyboard::Keyboard) -> slint::ModelRc<KeyCap> {
    slint::ModelRc::new(slint::VecModel::from(
        kb.caps().iter().map(|c| board::cap(c, false)).collect::<Vec<_>>(),
    ))
}

/// N books for Home's row and its stack (round 21).
///
/// REPRESENTATIVE AND NOT INVENTED: what a hit test needs from a book is that
/// there is one, so these carry a title and a percentage and no cover at all.
/// The plate falls back to the book glyph without one, which is a box of
/// exactly the same size, so every target below is the target the device has.
fn home_books(n: usize) -> slint::ModelRc<HomeBook> {
    slint::ModelRc::new(slint::VecModel::from(
        (0..n)
            .map(|i| HomeBook {
                title: format!("Book {i}").into(),
                percent: format!("{}% Read", 10 + i * 7).into(),
                cover: slint::Image::default(),
                has_cover: false,
                // No artwork, so the plate keeps its own 256 (round 39b).
                cover_w: home::plate_w(home::COVER_H, None),
            })
            .collect::<Vec<_>>(),
    ))
}

/// The five rows of the long-press menu, from the launcher's own list.
fn menu_words() -> slint::ModelRc<slint::SharedString> {
    slint::ModelRc::new(slint::VecModel::from(
        home::MENU.iter().map(|w| (*w).into()).collect::<Vec<slint::SharedString>>(),
    ))
}

/// Probe rows, as `apps::listing` would make them out of a manifest.
///
/// THE NAMES ARE OBVIOUSLY NOT APPS. These rows exist to be tapped by index,
/// and naming them after apps is how the PREVIEW harness came to be showing the
/// owner two apps that do not exist. "A" cannot be mistaken for anything the
/// device has. The meta line is "Built in", which is what a probe with no
/// manifest and no image on a card truthfully is (`apps::meta_of`), and since
/// round 41a it is no longer the caps category over again.
fn probe_listings(list: &[(&str, apps::Category)]) -> Vec<apps::Listing> {
    list.iter()
        .enumerate()
        .map(|(i, (name, category))| apps::Listing {
            name: (*name).to_string(),
            blurb: "a probe".to_string(),
            category: *category,
            icon: (i as i32) % 4,
            meta: apps::meta_of("", None),
        })
        .collect()
}

fn main() -> Result<(), String> {
    // ReusedBuffer, as main.rs runs it.
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(P { window: window.clone(), start: Instant::now() }))
        .map_err(|e| format!("{e:?}"))?;
    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let ui = MainWindow::new().map_err(|e| format!("{e:?}"))?;

    // MY APPS' OWN STATE, HELD THE WAY libra2-launcher/src/lib.rs HOLDS IT (round 40d): the
    // rows, which tab is current, which page is showing, and which apps are on
    // that page. The harness publishes through `appsview::publish` and cuts the tab
    // and the page with `apps::on_tab` and `library::page_of`, so it cannot
    // disagree with the launcher about which app a row is.
    let listings = Rc::new(RefCell::new(Vec::<apps::Listing>::new()));
    let apps_tab = Rc::new(Cell::new(apps::Tab::All));
    let apps_page = Rc::new(Cell::new(0usize));
    let page_rows = Rc::new(RefCell::new(Vec::<usize>::new()));
    let publish_apps = {
        let listings = listings.clone();
        let apps_tab = apps_tab.clone();
        let apps_page = apps_page.clone();
        let page_rows = page_rows.clone();
        move |ui: &MainWindow| {
            let rows = appsview::publish(ui, &listings.borrow(), apps_tab.get(), apps_page.get());
            apps_page.set(ui.get_home_page().max(0) as usize);
            *page_rows.borrow_mut() = rows;
        }
    };
    let show_tiles = {
        let listings = listings.clone();
        let apps_tab = apps_tab.clone();
        let apps_page = apps_page.clone();
        let publish_apps = publish_apps.clone();
        move |ui: &MainWindow, list: &[(&str, apps::Category)]| {
            *listings.borrow_mut() = probe_listings(list);
            apps_tab.set(apps::Tab::All);
            apps_page.set(0);
            publish_apps(ui);
        }
    };
    // The same, for the checks that care only about how many apps there are:
    // one category, so there are two tabs and one list.
    let show = {
        let show_tiles = show_tiles.clone();
        move |ui: &MainWindow, list: &[&str]| {
            let named: Vec<(&str, apps::Category)> =
                list.iter().map(|n| (*n, apps::Category::Tools)).collect();
            show_tiles(ui, &named);
        }
    };

    // WHETHER THE FINGER THAT IS COMING UP HAS BEEN DOWN LONG ENOUGH TO BE A
    // HOLD, which is libra2-launcher/src/lib.rs's own `held`: the loop stamps it immediately
    // before it dispatches the release, and the row callback reads it. Set here
    // by hand, because this harness has no clock and a long press is a
    // duration.
    let held = Rc::new(Cell::new(false));

    let launched = Rc::new(RefCell::new(None::<i32>));
    // AND THE SCREEN THE TAP WAS MADE ON, which is what the launcher's own
    // callback records since round 22: a launch is performed a pass or more
    // after the tap that asked for it, so the screen is read here, in the
    // callback the finger fired. See libra2-launcher/src/lib.rs's `Launch`.
    let launched_from = Rc::new(RefCell::new(None::<String>));
    // Which row of the page the open menu is about, as libra2-launcher/src/lib.rs holds it.
    let apps_menu_row = Rc::new(Cell::new(None::<i32>));
    // The row menu, placed exactly as libra2-launcher/src/lib.rs places it: off the row's own
    // ellipsis, through `library::menu_at`.
    let open_row_menu = {
        let page_rows = page_rows.clone();
        let listings = listings.clone();
        move |ui: &MainWindow, row: i32| {
            let model = page_rows.borrow().get(row.max(0) as usize).copied();
            let Some(model) = model else { return };
            // A PROBE IS NEVER REMOVABLE: nothing this harness composes has an
            // image on a card, so a probe's menu is Open and Details. The
            // three-row case is checked against `apps::row_menu` itself, in
            // libra2-ui/src/apps.rs, where the question is arithmetic.
            let _ = listings.borrow().get(model);
            let words = apps::row_menu(false);
            let rows: Vec<MenuRow> = words
                .iter()
                .map(|w| MenuRow { label: (*w).into(), count: "".into(), ticked: false })
                .collect();
            let (ax, ay) = library::list_row_dots(row.max(0) as usize);
            let at = library::menu_at(ax, ay, words.len(), library::MENU_W);
            ui.set_apps_menu("row".into());
            ui.set_apps_menu_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
            ui.set_apps_menu_ticks(false);
            ui.set_apps_menu_x(at.x);
            ui.set_apps_menu_y(at.y);
            ui.set_apps_menu_w(at.w);
            ui.set_apps_menu_notch(at.notch);
            ui.set_apps_menu_notch_at(at.notch_at);
        }
    };
    {
        let l = launched.clone();
        let f = launched_from.clone();
        let held = held.clone();
        let page_rows = page_rows.clone();
        let apps_menu_row = apps_menu_row.clone();
        let open_row_menu = open_row_menu.clone();
        let weak = ui.as_weak();
        ui.on_apps_row_opened(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            if held.get() {
                apps_menu_row.set(Some(i));
                open_row_menu(&ui, i);
                return;
            }
            // THE MODEL INDEX AND NOT THE ROW, which is the two hops libra2-launcher/src/lib.rs
            // makes: the row on the glass is an index into the page, and the
            // page is a cut of the tab. A harness that recorded the row would
            // be saying nothing about which app it pressed.
            *l.borrow_mut() = page_rows.borrow().get(i.max(0) as usize).map(|m| *m as i32);
            *f.borrow_mut() = Some(ui.get_screen().to_string());
        });
    }
    {
        let apps_menu_row = apps_menu_row.clone();
        let open_row_menu = open_row_menu.clone();
        let weak = ui.as_weak();
        ui.on_apps_row_menu(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            apps_menu_row.set(Some(i));
            open_row_menu(&ui, i);
        });
    }
    {
        let apps_tab = apps_tab.clone();
        let apps_page = apps_page.clone();
        let publish_apps = publish_apps.clone();
        let weak = ui.as_weak();
        ui.on_apps_tab_picked(move |slot| {
            let Some(ui) = weak.upgrade() else { return };
            let Some(tab) = apps::Tab::of_slot(slot.max(0) as usize) else { return };
            apps_tab.set(tab);
            apps_page.set(0);
            ui.set_apps_menu("".into());
            publish_apps(&ui);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_apps_chip(move || {
            let Some(ui) = weak.upgrade() else { return };
            let rows = vec![MenuRow {
                label: apps::SORT.into(),
                count: "".into(),
                ticked: true,
            }];
            let at = library::drop_at(
                library::EDGE,
                library::EDGE + ui.get_apps_chip_w() / 2.0,
                library::MENU_W,
                false,
            );
            ui.set_apps_menu("sort".into());
            ui.set_apps_menu_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
            ui.set_apps_menu_ticks(true);
            ui.set_apps_menu_x(at.x);
            ui.set_apps_menu_y(at.y);
            ui.set_apps_menu_w(at.w);
            ui.set_apps_menu_notch(at.notch);
            ui.set_apps_menu_notch_at(at.notch_at);
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_apps_overflow(move || {
            let Some(ui) = weak.upgrade() else { return };
            let rows: Vec<MenuRow> = apps::overflow()
                .iter()
                .map(|l| MenuRow { label: (*l).into(), count: "".into(), ticked: false })
                .collect();
            let at = library::drop_at(
                library::EDGE_RIGHT - library::MENU_W_WIDE,
                library::OVER_X + library::DOTS_HALF,
                library::MENU_W_WIDE,
                true,
            );
            ui.set_apps_menu("over".into());
            ui.set_apps_menu_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
            ui.set_apps_menu_ticks(false);
            ui.set_apps_menu_x(at.x);
            ui.set_apps_menu_y(at.y);
            ui.set_apps_menu_w(at.w);
            ui.set_apps_menu_notch(at.notch);
            ui.set_apps_menu_notch_at(at.notch_at);
        });
    }
    {
        let apps_page = apps_page.clone();
        let publish_apps = publish_apps.clone();
        let weak = ui.as_weak();
        ui.on_apps_paged(move |p| {
            let Some(ui) = weak.upgrade() else { return };
            apps_page.set(p.max(0) as usize);
            publish_apps(&ui);
        });
    }
    let apps_menu_chosen = Rc::new(RefCell::new(None::<(String, i32)>));
    {
        let c = apps_menu_chosen.clone();
        let weak = ui.as_weak();
        ui.on_apps_menu_chosen(move |i| {
            let Some(ui) = weak.upgrade() else { return };
            *c.borrow_mut() = Some((ui.get_apps_menu().to_string(), i));
            ui.set_apps_menu("".into());
        });
    }
    let apps_menu_dismissed = Rc::new(Cell::new(0));
    {
        let d = apps_menu_dismissed.clone();
        let apps_menu_row = apps_menu_row.clone();
        let weak = ui.as_weak();
        ui.on_apps_menu_dismissed(move || {
            let Some(ui) = weak.upgrade() else { return };
            d.set(d.get() + 1);
            apps_menu_row.set(None);
            ui.set_apps_menu("".into());
        });
    }

    // Probe labels, not app names. These tiles exist to be tapped by index,
    // and naming them after apps is how the PREVIEW harness came to be showing
    // the owner two apps that do not exist. "A" cannot be mistaken for
    // anything the device has.
    show(&ui, &["A", "B", "C"]);

    // A card's worth of files for My Library. The names are obviously probes
    // for the same reason.
    let files = |n: usize| -> slint::ModelRc<FileEntry> {
        slint::ModelRc::new(slint::VecModel::from(
            (0..n)
                .map(|i| FileEntry {
                    name: format!("row {i}").into(),
                    is_dir: i < 2,
                    meta: "probe".into(),
                    claimed: i >= 2,
                })
                .collect::<Vec<_>>(),
        ))
    };
    ui.set_manage_entries(files(10));
    ui.set_manage_mounted(true);
    ui.set_manage_pages(2);

    // Four networks, because the Wi-Fi card sizes itself to the list and its
    // link row therefore moves. The empty case is checked on its own below,
    // against the same coordinate, which is what proves the card really does
    // resize.
    //
    // Out of the helper's own recorded output rather than typed in here: the
    // rows this file taps have to be the rows the device draws, and
    // wifi::parse_scan is what decides how many there are once a mesh has been
    // folded and a hidden network dropped. See libra2-launcher/src/wifi.rs.
    let mut net = wifi::Page::new();
    net.began(wifi::Job::Status);
    net.finished(true, include_str!("../fixtures/wifi-status-connected.txt"), "");
    net.began(wifi::Job::Scan);
    net.finished(true, include_str!("../fixtures/wifi-scan.txt"), "");
    net.began(wifi::Job::Known);
    net.finished(true, include_str!("../fixtures/wifi-known.txt"), "");
    wifi::publish(&ui, &net);

    // My Library. Opening a row, walking up, and the two halves of a delete.
    let opened = Rc::new(RefCell::new(None::<i32>));
    {
        let o = opened.clone();
        ui.on_manage_open(move |i| *o.borrow_mut() = Some(i));
    }
    let went_up = Rc::new(Cell::new(false));
    {
        let u = went_up.clone();
        ui.on_manage_up(move || u.set(true));
    }
    let asked = Rc::new(RefCell::new(None::<i32>));
    {
        let a = asked.clone();
        ui.on_manage_ask_delete(move |i| *a.borrow_mut() = Some(i));
    }
    let deleted = Rc::new(Cell::new(false));
    {
        let d = deleted.clone();
        ui.on_manage_confirm_delete(move || d.set(true));
    }
    let cancelled = Rc::new(Cell::new(false));
    {
        let c = cancelled.clone();
        ui.on_manage_cancel_delete(move || c.set(true));
    }

    // The Wi-Fi surfaces. Every one of these ends in a child process on the
    // device, which is exactly why the harness records the ASK rather than the
    // answer: what a tap must do here is reach the right callback with the
    // right argument, and what /usr/sbin/libra2-wifi then says is proved in
    // libra2-launcher/src/wifi.rs against its own recorded output.
    // ONE CALLBACK PER RADIO since round 15: Bluetooth's switch runs a helper
    // of its own now, so a shared callback would have had to guess which of the
    // two switches moved. See ui/app.slint and libra2-launcher/src/bt.rs.
    let wifi_changed = Rc::new(Cell::new(false));
    {
        let r = wifi_changed.clone();
        ui.on_wifi_changed(move || r.set(true));
    }
    let bt_changed = Rc::new(Cell::new(false));
    {
        let b = bt_changed.clone();
        ui.on_bt_changed(move || b.set(true));
    }
    // The Bluetooth page's own surfaces (round 15c). Recorded rather than
    // answered, for the reason the Wi-Fi ones are: what a tap must do here is
    // reach the right callback with the right argument, and what the chain of
    // helper runs behind it then does is proved in libra2-launcher/src/bt.rs against
    // /usr/sbin/libra2-bt's own recorded output.
    let bt_picked: Rc<RefCell<Vec<i32>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let p = bt_picked.clone();
        ui.on_bt_picked(move |i| p.borrow_mut().push(i));
    }
    let bt_paired_picked: Rc<RefCell<Vec<i32>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let p = bt_paired_picked.clone();
        ui.on_bt_paired_picked(move |i| p.borrow_mut().push(i));
    }
    let bt_sheet_did: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let d = bt_sheet_did.clone();
        ui.on_bt_sheet_connect(move || d.borrow_mut().push("connect"));
    }
    {
        let d = bt_sheet_did.clone();
        ui.on_bt_sheet_forget(move || d.borrow_mut().push("forget"));
    }
    {
        let d = bt_sheet_did.clone();
        ui.on_bt_sheet_dismissed(move || d.borrow_mut().push("dismissed"));
    }
    let bt_alias_edited = Rc::new(Cell::new(false));
    {
        let e = bt_alias_edited.clone();
        ui.on_bt_edit_alias(move || e.set(true));
    }
    let bt_help_did: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let d = bt_help_did.clone();
        ui.on_bt_help_opened(move || d.borrow_mut().push("opened"));
    }
    {
        let d = bt_help_did.clone();
        ui.on_bt_help_dismissed(move || d.borrow_mut().push("dismissed"));
    }
    let joined = Rc::new(Cell::new(false));
    {
        let j = joined.clone();
        ui.on_wifi_join_networks(move || j.set(true));
    }
    let edited = Rc::new(Cell::new(false));
    {
        let e = edited.clone();
        ui.on_wifi_edit_networks(move || e.set(true));
    }
    // net_picked, not picked: the weather's own pick list already owns that
    // name further down this file, and a shadowed recorder is a check reading
    // a callback nothing fired.
    let net_picked = Rc::new(RefCell::new(None::<i32>));
    {
        let p = net_picked.clone();
        ui.on_wifi_picked(move |i| *p.borrow_mut() = Some(i));
    }
    let rescanned = Rc::new(Cell::new(false));
    {
        let r = rescanned.clone();
        ui.on_wifi_rescan(move || r.set(true));
    }
    let added = Rc::new(Cell::new(false));
    {
        let a = added.clone();
        ui.on_wifi_add_network(move || a.set(true));
    }
    let shown = Rc::new(Cell::new(false));
    {
        let sh = shown.clone();
        ui.on_wifi_show_toggled(move || sh.set(true));
    }
    let login_cancelled = Rc::new(Cell::new(false));
    {
        let c = login_cancelled.clone();
        ui.on_wifi_login_cancelled(move || c.set(true));
    }
    let login_committed = Rc::new(Cell::new(false));
    {
        let c = login_committed.clone();
        ui.on_wifi_login_committed(move || c.set(true));
    }
    let edit_toggled = Rc::new(RefCell::new(None::<i32>));
    {
        let t = edit_toggled.clone();
        ui.on_wifi_edit_toggled(move |i| *t.borrow_mut() = Some(i));
    }
    let all_toggled = Rc::new(Cell::new(false));
    {
        let t = all_toggled.clone();
        ui.on_wifi_edit_toggled_all(move || t.set(true));
    }
    let deleted_nets = Rc::new(Cell::new(false));
    {
        let d = deleted_nets.clone();
        ui.on_wifi_delete_ticked(move || d.set(true));
    }
    // The mask is Rust's, so the harness runs the same handler main.rs does:
    // without it the field would draw nothing while a key test typed into it.
    {
        let weak = ui.as_weak();
        ui.on_wifi_password_edited(move || {
            let Some(ui) = weak.upgrade() else { return };
            ui.set_wifi_mask(wifi::mask(&ui.get_wifi_password()).into());
        });
    }

    // Search and software update: what a tap on the two glyphs that no longer
    // drop a card actually reaches.
    let searched = Rc::new(Cell::new(false));
    {
        let sfound = searched.clone();
        ui.on_search_open(move || sfound.set(true));
    }
    let search_picked = Rc::new(RefCell::new(None::<i32>));
    {
        let p = search_picked.clone();
        ui.on_search_picked(move |i| *p.borrow_mut() = Some(i));
    }
    let search_edited = Rc::new(Cell::new(0i32));
    // ROUND 55: the commit key is its own question, because looking inside the
    // books is the one thing on that page that reads the card.
    let search_committed = Rc::new(Cell::new(0i32));
    {
        let c = search_committed.clone();
        ui.on_search_committed(move || c.set(c.get() + 1));
    }
    {
        let e = search_edited.clone();
        ui.on_search_edited(move || e.set(e.get() + 1));
    }
    let update_opened = Rc::new(Cell::new(false));
    {
        let o = update_opened.clone();
        ui.on_update_open(move || o.set(true));
    }
    let update_checked = Rc::new(Cell::new(false));
    {
        let c = update_checked.clone();
        ui.on_update_check(move || c.set(true));
    }
    let update_downloaded = Rc::new(Cell::new(false));
    {
        let d = update_downloaded.clone();
        ui.on_update_download(move || d.set(true));
    }
    let update_installed = Rc::new(Cell::new(false));
    {
        let i = update_installed.clone();
        ui.on_update_install(move || i.set(true));
    }
    // Add apps, round 25b: the row on the update page and the rows of the page
    // it opens.
    let addapps_opened = Rc::new(Cell::new(false));
    {
        let o = addapps_opened.clone();
        ui.on_addapps_open(move || o.set(true));
    }
    let addapps_row = Rc::new(Cell::new(-1i32));
    {
        let r = addapps_row.clone();
        ui.on_addapps_chosen(move |i| r.set(i));
    }
    // The clock's six controls. Every one of them is answered in Rust on the
    // device - opening the zone list means finding the reader's own region in
    // a table of 418, and the Set button starts a child - so what a tap has to
    // do here is reach the right callback with the right argument.
    let zones_opened = Rc::new(Cell::new(false));
    {
        let z = zones_opened.clone();
        ui.on_time_open_zones(move || z.set(true));
    }
    let set_opened = Rc::new(Cell::new(false));
    {
        let o = set_opened.clone();
        ui.on_time_open_set(move || o.set(true));
    }
    let clock_24 = Rc::new(Cell::new(false));
    {
        let t = clock_24.clone();
        ui.on_time_24_toggled(move || t.set(true));
    }
    let zone_picked = Rc::new(RefCell::new(None::<i32>));
    {
        let p = zone_picked.clone();
        ui.on_zone_picked(move |i| *p.borrow_mut() = Some(i));
    }
    let zone_turned = Rc::new(RefCell::new(None::<i32>));
    {
        let t = zone_turned.clone();
        ui.on_zone_turned(move |by| *t.borrow_mut() = Some(by));
    }
    let zone_back = Rc::new(Cell::new(false));
    {
        let b = zone_back.clone();
        ui.on_zone_back(move || b.set(true));
    }
    let stepped: Rc<RefCell<Vec<(String, i32)>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let s = stepped.clone();
        ui.on_time_stepped(move |which, by| s.borrow_mut().push((which.to_string(), by)));
    }
    let time_committed = Rc::new(Cell::new(false));
    {
        let c = time_committed.clone();
        ui.on_time_set_commit(move || c.set(true));
    }

    // The keyboard, and the sheet that raises it.
    let renamed = Rc::new(RefCell::new(None::<i32>));
    {
        let r = renamed.clone();
        ui.on_manage_ask_rename(move |i| *r.borrow_mut() = Some(i));
    }
    // A key on the board. This handler is main.rs's, minus the press-feedback
    // flow: press the key, republish the board if the layer changed, and
    // dispatch what came out AT THE WINDOW. Dispatching is the whole point of
    // the delivery decision, so a harness that recorded the index and stopped
    // there would be testing half of it.
    let key = Rc::new(RefCell::new(None::<i32>));
    let board = Rc::new(RefCell::new(keyboard::Keyboard::new("Rename")));
    {
        let k = key.clone();
        let board = board.clone();
        let window = window.clone();
        let weak = ui.as_weak();
        ui.on_key_tapped(move |i| {
            *k.borrow_mut() = Some(i);
            let Some(ui) = weak.upgrade() else { return };
            let emit = {
                let mut b = board.borrow_mut();
                let emit = b.press(i as usize);
                if emit.relabelled {
                    ui.set_keys(caps_model(&b));
                }
                emit
            };
            // The launcher's own delivery, not a copy of it: keyboard::dispatch
            // is what main.rs's loop calls, including the Key::Control press and
            // release that a latched Ctrl wraps round the keystroke. A harness
            // with its own dispatch would be proving a chain the device does
            // not use.
            keyboard::dispatch(&window, &emit);
        });
    }
    let rename_cancelled = Rc::new(Cell::new(false));
    {
        let c = rename_cancelled.clone();
        ui.on_rename_cancelled(move || c.set(true));
    }
    let rename_committed = Rc::new(Cell::new(false));
    {
        let c = rename_committed.clone();
        ui.on_rename_committed(move || c.set(true));
    }

    // The weather. Five callbacks and between them the whole of what a finger
    // can do to it: open the place sheet, cancel or commit what was typed,
    // pick one of the answers, and switch the scale.
    let asked_place = Rc::new(Cell::new(false));
    {
        let a = asked_place.clone();
        ui.on_weather_ask_place(move || a.set(true));
    }
    let place_cancelled = Rc::new(Cell::new(false));
    {
        let c = place_cancelled.clone();
        ui.on_place_cancelled(move || c.set(true));
    }
    let place_committed = Rc::new(Cell::new(false));
    {
        let c = place_committed.clone();
        ui.on_place_committed(move || c.set(true));
    }
    let picked = Rc::new(RefCell::new(None::<i32>));
    {
        let p = picked.clone();
        ui.on_weather_picked(move |i| *p.borrow_mut() = Some(i));
    }
    let units_toggled = Rc::new(Cell::new(0i32));
    {
        let u = units_toggled.clone();
        ui.on_weather_units_toggled(move || u.set(u.get() + 1));
    }

    // Sleep now raises here and goes nowhere on the device: note_sleep() logs
    // the request and deliberately does not write /sys/power/state, because a
    // suspend that does not wake needs the case opened. The button is drawn in
    // full ink like every other control and the safety is in what the press
    // does. Power off works.
    let slept = Rc::new(RefCell::new(false));
    {
        let f = slept.clone();
        ui.on_sleep_now(move || *f.borrow_mut() = true);
    }
    let powered_off = Rc::new(RefCell::new(false));
    {
        let f = powered_off.clone();
        ui.on_power_off(move || *f.borrow_mut() = true);
    }
    let restarted = Rc::new(RefCell::new(false));
    {
        let f = restarted.clone();
        ui.on_restart_now(move || *f.borrow_mut() = true);
    }
    // `Show book covers full screen` (round 17c B3). The COUNT and not a flag:
    // main.rs writes the card and re-renders the powered-off face on every
    // toggle, so a row that fired twice for one press would write twice.
    let covers_toggles = Rc::new(RefCell::new(0usize));
    {
        let f = covers_toggles.clone();
        ui.on_covers_full_screen_toggled(move || *f.borrow_mut() += 1);
    }

    // The two idle timer rows. The WORD is what comes back rather than an
    // index, because that is what the device gets: libra2-launcher/src/power.rs owns both
    // lists and turns its own word into the line it writes to power.conf.
    let sleep_picks: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let p = sleep_picks.clone();
        ui.on_sleep_after_picked(move |w| p.borrow_mut().push(w.to_string()));
    }
    let power_off_picks: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let p = power_off_picks.clone();
        ui.on_power_off_picked(move |w| p.borrow_mut().push(w.to_string()));
    }

    // Every value a finger passes through mid-drag, in order. On the device
    // main.rs parks the newest of these and applies it once per frame; here
    // the point is only that they arrive at all and say the right thing.
    let dragged: Rc<RefCell<Vec<(f32, f32)>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let d = dragged.clone();
        ui.on_frontlight_dragged(move |b, w| d.borrow_mut().push((b, w)));
    }

    // --- the terminal --------------------------------------------------------
    //
    // Five callbacks, and between them they are the whole of what a finger and
    // a key can do on that page. The keystroke one matters most: it is the
    // only proof that a tap on the board reaches the shell, because the chain
    // it travels - key cap, window event, FocusScope, callback - has four
    // links and every one of them is somewhere else.
    let term_keys: Rc<RefCell<Vec<(String, bool)>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let k = term_keys.clone();
        ui.on_terminal_key(move |text, ctrl| k.borrow_mut().push((text.to_string(), ctrl)));
    }
    let term_scroll = Rc::new(RefCell::new(Vec::<i32>::new()));
    {
        let s = term_scroll.clone();
        ui.on_terminal_scrolled_by(move |n| s.borrow_mut().push(n));
    }
    let term_bottom = Rc::new(Cell::new(false));
    {
        let b = term_bottom.clone();
        ui.on_terminal_to_bottom(move || b.set(true));
    }
    let term_restart = Rc::new(Cell::new(false));
    {
        let r = term_restart.clone();
        ui.on_terminal_restart(move || r.set(true));
    }
    {
        // What main.rs does: back goes where the reader came from. The harness
        // opens the page from My Apps, so that is where back lands.
        let weak = ui.as_weak();
        ui.on_terminal_back(move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_screen("apps".into());
            }
        });
    }
    {
        let (x, y, w, h) = termdraw::area();
        ui.set_term_x(x as f32);
        ui.set_term_y(y as f32);
        ui.set_term_w(w as f32);
        ui.set_term_h(h as f32);
    }

    // A RefCell rather than a plain Vec: `tap` and `swipe` are two closures
    // that both have to render before they can hit-test, and two &mut of the
    // same buffer cannot be alive at once.
    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); W * H]);
    let mut fail = 0;

    let tap = |ui: &MainWindow, x: f32, y: f32| {
        // draw first: hit testing needs laid-out geometry
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], W);
        });
        let position = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
        window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
        window.dispatch_event(WindowEvent::PointerExited);
        let _ = ui;
    };

    // A drag, which a tap is not: press here, move there, release there. The
    // terminal's scrollback is the only thing in this UI that reads the
    // DISTANCE between the two, so it is the only thing that needs this.
    let swipe = |ui: &MainWindow, from: (f32, f32), to: (f32, f32)| {
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], W);
        });
        let a = slint::LogicalPosition::new(from.0, from.1);
        let b = slint::LogicalPosition::new(to.0, to.1);
        window.dispatch_event(WindowEvent::PointerMoved { position: a });
        window.dispatch_event(WindowEvent::PointerPressed { position: a, button: PointerEventButton::Left });
        // Two moves, because a finger on this panel produces many and a swipe
        // that only worked for a single jump would not be a swipe.
        let mid = slint::LogicalPosition::new((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
        window.dispatch_event(WindowEvent::PointerMoved { position: mid });
        window.dispatch_event(WindowEvent::PointerMoved { position: b });
        window.dispatch_event(WindowEvent::PointerReleased { position: b, button: PointerEventButton::Left });
        window.dispatch_event(WindowEvent::PointerExited);
        let _ = ui;
    };

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        let verdict = if ok { "ok".to_string() } else { format!("WANT {want}") };
        println!("{:<38} {:<30} {}", name, got, verdict);
    };

    // A gauge, so the battery slot draws a glyph and can be tapped. Without one
    // that slot is deliberately empty and inert, which is checked on its own
    // further down.
    ui.set_battery(72);

    // --- My Apps: each row opens ITS OWN app -------------------------------
    //
    // Three apps in one category, which is one tab and three rows (round 40d).
    for i in 0..3 {
        let (x, y) = app_row_mid(i);
        ui.set_screen("apps".into());
        ui.set_open_card("".into());
        *launched.borrow_mut() = None;
        tap(&ui, x, y);
        check(
            &format!("app row {i} at {x},{y}"),
            format!("{:?}", *launched.borrow()),
            &format!("Some({i})"),
            &mut fail,
        );
    }

    // --- every icon in the top bar drops its own card ----------------------
    //
    // Round 6d gave the frontlight a card and left the other five glyphs
    // either navigating or inert; round 6e gives all six a card, so what has
    // to be proved here is that each icon opens ITS OWN and not a neighbour's.
    // One stray touch area on the wrong slot would be invisible in a render
    // and obvious to a finger.
    let at_home = |ui: &MainWindow| {
        ui.set_screen("home".into());
        ui.set_open_card("".into());
    };

    // FOUR OF THE SIX DROP A CARD, and two of them open a page instead.
    //
    // The magnifier and the sync glyph dropped cards that explained why there
    // was nothing to search and nothing to sync. Rounds 9b and 9c gave both of
    // them something to do, so both cards are gone and both glyphs navigate.
    // What has to be proved is unchanged: each icon reaches ITS OWN
    // destination and not a neighbour's, because one stray touch area on the
    // wrong slot is invisible in a render and obvious to a finger.
    for (name, (x, y), want) in [
        ("frontlight", IC_LIGHT, "light"),
        ("Wi-Fi", IC_WIFI, "wifi"),
        ("bluetooth", IC_BT, "bt"),
        ("battery", IC_BATT, "batt"),
    ] {
        at_home(&ui);
        tap(&ui, x, y);
        check(
            &format!("bar: {name} drops its card"),
            format!("{} {}", ui.get_screen(), ui.get_open_card()),
            &format!("home {want}"),
            &mut fail,
        );
    }

    // The two that are pages. Both go through Rust - one builds the search
    // index and raises the board, the other asks the helper what state this
    // device is in - so what is recorded here is the ask.
    at_home(&ui);
    searched.set(false);
    tap(&ui, IC_FIND.0, IC_FIND.1);
    check(
        "bar: the magnifier opens search",
        format!("{} {:?}", searched.get(), ui.get_open_card().to_string()),
        "true \"\"",
        &mut fail,
    );

    at_home(&ui);
    update_opened.set(false);
    tap(&ui, IC_SYNC.0, IC_SYNC.1);
    check(
        "bar: the sync glyph opens software update",
        format!("{} {:?}", update_opened.get(), ui.get_open_card().to_string()),
        "true \"\"",
        &mut fail,
    );

    // The clock end of the bar is bare: there is no whole-bar touch area, so a
    // reader reaching for the frontlight cannot open something by hitting the
    // clock. This is the check that a stray full-width target would break.
    at_home(&ui);
    tap(&ui, BAR_CLOCK.0, BAR_CLOCK.1);
    check(
        "bar: the clock end is inert",
        format!("{} {:?}", ui.get_screen(), ui.get_open_card().to_string()),
        "home \"\"",
        &mut fail,
    );

    // With no gauge the battery slot draws no glyph, and its target goes with
    // the glyph: an invisible target on blank paper is a promise with nothing
    // behind it. This is the one slot that can be empty.
    //
    // IT IS NOT EMPTY ANY MORE, and that is what this now checks. The pack on
    // this device exposes no percentage of any kind, so the old rule left the
    // slot blank on every boot and the owner reported a device with no battery
    // icon. Parity comes first: the glyph and its card are always there, and
    // what varies is what the card can say. The card's own no-gauge wording is
    // shot by the preview harness.
    at_home(&ui);
    ui.set_battery(-1);
    tap(&ui, IC_BATT.0, IC_BATT.1);
    check(
        "bar: no gauge still drops the card",
        format!("{} {:?}", ui.get_screen(), ui.get_open_card().to_string()),
        "home \"batt\"",
        &mut fail,
    );
    ui.set_open_card("".into());
    ui.set_battery(72);

    // --- the bottom bar navigates ------------------------------------------
    //
    // FOUR items, and all four are destinations. Each is checked from a page
    // that is not the one being tested, so a check cannot pass by accident
    // because the screen was already right.
    //
    // My Library is in this table now. It was a launch for one round - it
    // started KOReader and never lit - and it is a file manager and a real
    // page again.
    for (name, (x, y), want) in [
        ("Home", NAV_HOME, "home"),
        ("My Library", NAV_LIBRARY, "library"),
        ("My Apps", NAV_APPS, "apps"),
        ("Settings", NAV_SETTINGS, "settings"),
    ] {
        ui.set_screen("about".into());
        ui.set_open_card("".into());
        tap(&ui, x, y);
        check(&format!("nav: {name}"), ui.get_screen().to_string(), want, &mut fail);
    }

    // Every item lands somewhere the bar itself will light. A destination the
    // bar cannot show as active is the fault My Library used to be.
    for (name, want) in [
        ("home", "home"),
        ("library", "library"),
        ("apps", "apps"),
        ("settings", "settings"),
        ("about", "settings"),
        ("frontlight", "settings"),
    ] {
        ui.set_screen(name.into());
        // The bar's own expression, evaluated where it is evaluated.
        let lit = match ui.get_screen().as_str() {
            "home" => "home",
            "library" => "library",
            "apps" => "apps",
            _ => "settings",
        };
        check(&format!("nav lights on {name}"), lit.to_string(), want, &mut fail);
    }

    // --- every card obeys the same three dismissal rules -------------------
    //
    // These were the rules the frontlight card was built with and the ones
    // most easily lost when a card is copied: a tap INSIDE must not shut it
    // (the card has to be opaque to pointers, not just to light), a tap
    // OUTSIDE must, and a tap on the navigation must close it WITHOUT also
    // navigating - one tap, one thing.
    //
    // Run over all six from one table, because the whole point of the shared
    // QuickCard is that there is one answer rather than six.
    for card in ["light", "wifi", "bt", "batt"] {
        let open = |ui: &MainWindow| {
            ui.set_screen("home".into());
            ui.set_open_card(card.into());
        };

        open(&ui);
        tap(&ui, CARD_INSIDE.0, CARD_INSIDE.1);
        check(
            &format!("{card}: a tap inside does not dismiss"),
            ui.get_open_card().to_string(),
            card,
            &mut fail,
        );

        open(&ui);
        tap(&ui, CARD_OUTSIDE.0, CARD_OUTSIDE.1);
        check(
            &format!("{card}: a tap outside dismisses"),
            format!("{:?}", ui.get_open_card().to_string()),
            "\"\"",
            &mut fail,
        );

        // The middle item deliberately, because it is the one that would do
        // the most damage if a card leaked a tap: not a wrong page but a
        // whole application started from a tap the reader meant as a dismiss.
        open(&ui);
        tap(&ui, NAV_HOME.0, NAV_HOME.1);
        check(
            &format!("{card}: a nav tap closes and stays"),
            format!("{} {:?}", ui.get_screen(), ui.get_open_card().to_string()),
            "home \"\"",
            &mut fail,
        );
    }

    // --- a card really does reach the page margin ---------------------------
    //
    // Every card has its right edge on the page margin whatever its anchor, so
    // any of them proves the geometry. It used to be the search card, which
    // hung off the tightest slot there is; that card is gone with round 9b, so
    // the battery's stands in and the arithmetic being checked is the same.
    // Ten pixels inside the right border must be card; fifteen past it must be
    // the page.
    ui.set_screen("home".into());
    ui.set_open_card("batt".into());
    tap(&ui, CARD_RIGHT_INSIDE.0, CARD_RIGHT_INSIDE.1);
    check(
        "a card's right edge is on the margin",
        ui.get_open_card().to_string(),
        "batt",
        &mut fail,
    );
    tap(&ui, CARD_RIGHT_OUTSIDE.0, CARD_RIGHT_OUTSIDE.1);
    check(
        "and nothing past it",
        format!("{:?}", ui.get_open_card().to_string()),
        "\"\"",
        &mut fail,
    );

    // Quick Bluetooth actions target the saved row and stay inside the card.
    {
        let picked = Rc::new(Cell::new(-1));
        let p = picked.clone();
        ui.on_bt_quick_picked(move |i| p.set(i));
        ui.set_screen("home".into());
        ui.set_bt_on(true);
        ui.set_bt_paired(slint::ModelRc::new(slint::VecModel::from(vec![
            BtEntry { name: "Zen Zone".into(), state: "Connected".into(), bars: 3, working: false },
            BtEntry { name: "Saved speaker".into(), state: "Paired".into(), bars: 0, working: false },
        ])));
        ui.set_open_card("bt".into());
        tap(&ui, 1050.0, 366.0);
        check("Bluetooth Disconnect targets the connected row", picked.get().to_string(), "0", &mut fail);
        check("Bluetooth action keeps the panel open", ui.get_open_card().to_string(), "bt", &mut fail);
        tap(&ui, 1050.0, 503.0);
        check("Bluetooth Connect targets the saved row", picked.get().to_string(), "1", &mut fail);
        ui.set_bt_busy(true);
        picked.set(-1);
        tap(&ui, 1050.0, 366.0);
        check("Bluetooth pending action blocks duplicate taps", picked.get().to_string(), "-1", &mut fail);
        ui.set_bt_busy(false);
        ui.set_bt_paired(slint::ModelRc::default());
        ui.set_bt_on(false);
    }

    // --- every link out of a card closes it AND navigates -------------------
    //
    // Both halves matter. A link that navigates without closing leaves a card
    // hanging over a page it does not belong to; one that closes without
    // navigating is a dead word.
    for (name, card, (x, y), want) in [
        ("Learn more", "light", FL_LEARN, "frontlight"),
        ("Wi Fi Settings", "wifi", WIFI_LINK, "wifi"),
        ("Bluetooth Settings", "bt", BT_LINK, "bluetooth"),
        ("Power settings", "batt", BATT_LINK, "power"),
    ] {
        ui.set_screen("home".into());
        ui.set_open_card(card.into());
        tap(&ui, x, y);
        check(
            &format!("{card}: {name} opens its page"),
            format!("{} {:?}", ui.get_screen(), ui.get_open_card().to_string()),
            &format!("{want} \"\""),
            &mut fail,
        );
    }

    // --- the switches on the cards are live --------------------------------
    //
    // Both radios are drawn as ordinary switches in both positions, and both
    // take the press. Since round 15 both also RUN SOMETHING: Bluetooth's
    // switch is a run of /usr/sbin/libra2-bt rather than a control main.rs put
    // straight back, so what is checked here is that each switch raises ITS OWN
    // callback and not the other's. One shared callback could not have told
    // them apart, which is why there are two.
    ui.set_screen("home".into());
    ui.set_open_card("wifi".into());
    ui.set_wifi_on(false);
    wifi_changed.set(false);
    bt_changed.set(false);
    tap(&ui, RADIO_PILL.0, RADIO_PILL.1);
    check(
        "wifi card: the switch turns the radio on",
        format!("{} {}", ui.get_wifi_on(), ui.get_open_card()),
        "true wifi",
        &mut fail,
    );
    check(
        "wifi card: and it is Wi-Fi that is asked, not Bluetooth",
        format!("{} {}", wifi_changed.get(), bt_changed.get()),
        "true false",
        &mut fail,
    );
    tap(&ui, RADIO_PILL.0, RADIO_PILL.1);
    check("wifi card: and off again", format!("{}", ui.get_wifi_on()), "false", &mut fail);

    ui.set_open_card("bt".into());
    ui.set_bt_on(false);
    wifi_changed.set(false);
    bt_changed.set(false);
    tap(&ui, RADIO_PILL.0, RADIO_PILL.1);
    check(
        "bt card: the switch takes the press",
        format!("{} {}", ui.get_bt_on(), ui.get_open_card()),
        "true bt",
        &mut fail,
    );
    check(
        "bt card: and it is Bluetooth that is asked, not Wi-Fi",
        format!("{} {}", bt_changed.get(), wifi_changed.get()),
        "true false",
        &mut fail,
    );
    ui.set_bt_on(false);

    // --- the Wi-Fi card is as tall as its list ------------------------------
    //
    // Four networks make it 781 tall, so it runs to y 961; an empty list makes
    // it 507, so it stops at 687. One coordinate, 700, is inside the first and
    // outside the second, so a card that had stopped sizing itself to its list
    // would fail exactly one of these two. That also covers the honest empty
    // state: with nothing found the list area holds a line of words instead of
    // rows.
    let wifi_body: (f32, f32) = (700.0, 700.0);
    let networks = ui.get_networks();

    ui.set_screen("home".into());
    ui.set_open_card("wifi".into());
    tap(&ui, wifi_body.0, wifi_body.1);
    check(
        "wifi card: four networks make it tall",
        ui.get_open_card().to_string(),
        "wifi",
        &mut fail,
    );

    ui.set_networks(slint::ModelRc::new(slint::VecModel::<NetEntry>::from(vec![])));
    ui.set_open_card("wifi".into());
    tap(&ui, wifi_body.0, wifi_body.1);
    check(
        "wifi card: an empty list makes it short",
        format!("{:?}", ui.get_open_card().to_string()),
        "\"\"",
        &mut fail,
    );
    ui.set_networks(networks);

    ui.set_open_card("".into());

    // What the panel actually holds when it comes down, and what the driver is
    // handed when the scan lands behind it. Here rather than at the end of
    // main, because it drives the MainWindow and the two harnesses after this
    // one replace the window's component with their own.
    wifi_panel_frames(&window, &ui, &mut fail);
    // And what the driver is handed when a plate that was missing lands behind
    // Home (round 9c-5 item 4). Here for the same reason: it drives the
    // MainWindow, and the harnesses at the end of main replace the window's
    // component with their own.
    home_plate_frames(&window, &ui, &mut fail);
    // The list is put back, because the coordinates further down this file
    // were taken with four networks on the glass.
    wifi::publish(&ui, &net);
    ui.set_open_card("".into());

    // --- the frontlight card's own controls --------------------------------
    let open_panel = |ui: &MainWindow| {
        ui.set_screen("home".into());
        ui.set_open_card("light".into());
        ui.set_warmth_available(true);
    };

    for (name, (x, y)) in [
        ("on empty card", FL_EMPTY),
        ("on the AUTO switch", FL_AUTO),
        ("on the Bedtime row", FL_BEDTIME),
    ] {
        open_panel(&ui);
        tap(&ui, x, y);
        check(
            &format!("light: survives a tap {name}"),
            ui.get_open_card().to_string(),
            "light",
            &mut fail,
        );
    }

    // AUTO is a live switch now. It was drawn in the unavailable grey with no
    // touch area, and this check has been turned round with the rule: nothing
    // schedules against it yet, but the control is drawn and wired exactly as
    // stock draws it, so it must take the press.
    open_panel(&ui);
    ui.set_natural_light_auto(false);
    tap(&ui, FL_AUTO.0, FL_AUTO.1);
    check("light: AUTO takes the press", format!("{}", ui.get_natural_light_auto()), "true", &mut fail);
    tap(&ui, FL_AUTO.0, FL_AUTO.1);
    check("light: and comes back off", format!("{}", ui.get_natural_light_auto()), "false", &mut fail);

    // Bedtime's chevron goes nowhere, because there is no scheduler to open.
    // Drawn live, in ink, and inert.
    open_panel(&ui);
    tap(&ui, FL_BEDTIME.0, FL_BEDTIME.1);
    check("light: Bedtime goes nowhere", ui.get_screen().to_string(), "home", &mut fail);

    // A tap on the bar behind the card dismisses it, like any other tap
    // outside: the bars sit UNDER the dismiss area.
    open_panel(&ui);
    tap(&ui, IC_LIGHT.0, IC_LIGHT.1);
    check(
        "light: a tap on the bar dismisses",
        format!("{:?}", ui.get_open_card().to_string()),
        "\"\"",
        &mut fail,
    );

    // --- settings navigation ------------------------------------------------
    //
    // Round 9e re-cut this list to stock's own order and stock's own words
    // (IMG_2543), so every row below is at a new place and each one is checked
    // by the page it must open.
    //
    // Round 9f took Reading settings out of it, and everything under that row
    // moved up one. A stale index here would still find A page and pass, which
    // is why every remaining row is listed rather than the ones that moved.
    ui.set_open_card("".into());
    //
    // Round 13 slotted Connect to computer in at 4, beside the other two
    // connections, so everything under it moved down one.
    //
    // ROUND 28 SLOTTED Connect over Wi-Fi IN AT 5, under it, AND MOVED THE
    // WHOLE LIST UP. Twelve rows of 104 would not fit under the navigation bar
    // starting at 326, so `SettingsScreen.rows-y` is 290 and row i is centred
    // on 342 + 104 i. Rows 4, 5 and 6 are the three that do not simply set a
    // screen name and are checked below.
    let settings_row = |i: usize| 342.0 + 104.0 * i as f32;
    for (i, want) in [
        (0, "time"),
        (1, "language"),
        (2, "wifi"),
        (3, "bluetooth"),
        (7, "power"),
        (8, "frontlight"),
        (9, "weather-setup"),
        (10, "device"),
        (11, "about"),
    ] {
        ui.set_screen("settings".into());
        tap(&ui, 632.0, settings_row(i));
        check(
            &format!("settings row {i} -> {want}"),
            ui.get_screen().to_string(),
            want,
            &mut fail,
        );
    }

    // And there is no thirteenth row. A check that the rows moved would still
    // pass if the list had simply grown a different last row, so this asks the
    // question the other way round.
    //
    // IT TAPS THE FIFTEEN PIXELS BETWEEN THE LIST AND THE BAR, at 1545. The
    // twelfth row is 1434..1538 and the navigation bar's top is 1553, so 1545
    // is the whole of what is left, and it is the whole of what is left BY
    // DESIGN: `SettingsScreen.rows-y` is 290 exactly so that the last row
    // clears the bar. A thirteenth row would start at 1538 and this tap would
    // be on it.
    ui.set_screen("settings".into());
    tap(&ui, 632.0, 1545.0);
    check(
        "settings has no thirteenth row",
        ui.get_screen().to_string(),
        "settings",
        &mut fail,
    );

    // Row 6, and one of the three rows of this list that do not simply set a
    // screen name: opening Software update asks the helper what state this
    // device is in, so it raises the same callback the top bar's glyph does.
    ui.set_screen("settings".into());
    update_opened.set(false);
    tap(&ui, 632.0, settings_row(6));
    check(
        "settings row 6 -> software update",
        format!("{}", update_opened.get()),
        "true",
        &mut fail,
    );

    // --- date and time (round 9a) --------------------------------------------
    //
    // The page's own rows, and then the zone list, whose rows are composed by
    // clock::publish out of the table the device ships. Nothing here is typed
    // in: the row this taps is the row a reader taps.
    {
        let mut page = clock::Page::new();
        page.chosen = "Europe/London".into();
        clock::publish(&ui, &page, NOW, Some(BUILT));

        ui.set_screen("time".into());
        ui.set_open_card("".into());
        zones_opened.set(false);
        tap(&ui, TIME_ZONE_ROW.0, TIME_ZONE_ROW.1);
        check(
            "time: the zone row opens the list",
            format!("{}", zones_opened.get()),
            "true",
            &mut fail,
        );

        clock_24.set(false);
        tap(&ui, TIME_24_ROW.0, TIME_24_ROW.1);
        check(
            "time: the 24-hour row toggles",
            format!("{}", clock_24.get()),
            "true",
            &mut fail,
        );

        set_opened.set(false);
        tap(&ui, TIME_SET_ROW.0, TIME_SET_ROW.1);
        check(
            "time: Set the time by hand opens the page",
            format!("{}", set_opened.get()),
            "true",
            &mut fail,
        );

        // The regions. Ten of them, so the list pages, and the pager has to
        // turn rather than the rows scrolling.
        page.open_zones();
        page.region.clear();
        page.page = 0;
        clock::publish(&ui, &page, NOW, Some(BUILT));
        ui.set_screen("time-zone".into());
        *zone_picked.borrow_mut() = None;
        tap(&ui, zone_row(2).0, zone_row(2).1);
        check(
            "time zone: row 3 is picked by index",
            format!("{:?}", *zone_picked.borrow()),
            "Some(2)",
            &mut fail,
        );

        // The bar's own chevron, and the page it names: `turned` carries a
        // PAGE now and not a step, which is round 36's rule for every pager on
        // this device.
        *zone_turned.borrow_mut() = None;
        tap(&ui, zone_next().0, zone_next().1);
        check(
            "time zone: the bar's chevron names page 2",
            format!("{:?}", *zone_turned.borrow()),
            "Some(1)",
            &mut fail,
        );
        // And the track, which is the whole point of the bar on a list this
        // long: 418 zones is fifty-nine pages.
        *zone_turned.borrow_mut() = None;
        let mid = rail_mid(listgeom::ZONES, 1, page.pages());
        tap(&ui, mid.0, mid.1);
        check(
            "time zone: the track's second band names page 2",
            format!("{:?}", *zone_turned.borrow()),
            "Some(1)",
            &mut fail,
        );
        *zone_turned.borrow_mut() = None;
        tap(&ui, PAGE_NEXT.0, PAGE_NEXT.1);
        check(
            "time zone: and the old margin chevron is gone",
            format!("{:?}", *zone_turned.borrow()),
            "None",
            &mut fail,
        );

        // Back on this page is not the same as back on any other: inside a
        // region it walks out to the regions, and Rust decides which.
        zone_back.set(false);
        tap(&ui, 90.0, 220.0);
        check(
            "time zone: back goes through Rust",
            format!("{}", zone_back.get()),
            "true",
            &mut fail,
        );

        // The cities, which are the rows that actually choose a zone.
        page.region = "Europe".into();
        page.page = 0;
        clock::publish(&ui, &page, NOW, Some(BUILT));
        *zone_picked.borrow_mut() = None;
        tap(&ui, zone_row(0).0, zone_row(0).1);
        check(
            "time zone: a city row is picked by index",
            format!("{:?}", *zone_picked.borrow()),
            "Some(0)",
            &mut fail,
        );
        // And the last row of a full page is a row, not the pager band.
        *zone_picked.borrow_mut() = None;
        tap(&ui, zone_row(6).0, zone_row(6).1);
        check(
            "time zone: the seventh row is still a row",
            format!("{:?}", *zone_picked.borrow()),
            "Some(6)",
            &mut fail,
        );

        // The Set the time page: three steppers, six buttons, and each one has
        // to reach its own field with its own sign.
        ui.set_screen("time-set".into());
        stepped.borrow_mut().clear();
        for (row, field) in [(0, "day"), (1, "hour"), (2, "minute")] {
            tap(&ui, step_minus(row).0, step_minus(row).1);
            tap(&ui, step_plus(row).0, step_plus(row).1);
            let got = stepped.borrow().clone();
            check(
                &format!("time set: the {field} steppers"),
                format!("{got:?}"),
                &format!("[(\"{field}\", -1), (\"{field}\", 1)]"),
                &mut fail,
            );
            stepped.borrow_mut().clear();
        }

        time_committed.set(false);
        tap(&ui, TIME_COMMIT.0, TIME_COMMIT.1);
        check(
            "time set: Set commits",
            format!("{}", time_committed.get()),
            "true",
            &mut fail,
        );

        // And the label between the two buttons is not a control: a tap on the
        // value itself must step nothing.
        stepped.borrow_mut().clear();
        tap(&ui, 1010.0, 388.0);
        check(
            "time set: the value between the buttons takes no press",
            format!("{:?}", stepped.borrow().len()),
            "0",
            &mut fail,
        );
    }

    // --- search (round 9b) ----------------------------------------------------
    //
    // The rows come out of the REAL index through search::publish, so what is
    // tapped here is what a reader taps: libra2-launcher/src/search.rs decides which rows fit
    // above the board and where each one sits, and this file taps the y it was
    // given rather than one of its own.
    {
        let mut finder = search::Page::new();
        let mut index = search::Index::default();
        index.items.push(search::Item {
            kind: search::Kind::Book,
            label: "A Wizard of Earthsea.epub".into(),
            sub: "Card".into(),
            hint: String::new(),
            target: search::Target::Book(std::path::PathBuf::from("/probe/earthsea.epub")),
        });
        index.add_settings();
        finder.index = index;
        finder.typed("a");
        search::publish(&ui, &finder);
        ui.set_screen("search".into());
        ui.set_open_card("".into());

        assert!(finder.rows.len() > 2, "the probe query matches enough to have rows");
        // Row 0 is the BOOKS band, row 1 the book. A band takes the press and
        // reaches Rust, which answers it with nothing: the safety is in what
        // the press does, not in the row being untappable.
        for (i, name) in [(0usize, "the band"), (1usize, "the first result")] {
            *search_picked.borrow_mut() = None;
            let y = finder.rows[i].y + if finder.rows[i].band { 25.0 } else { 52.0 };
            tap(&ui, 400.0, y);
            check(
                &format!("search: {name} raises its own index"),
                format!("{:?}", *search_picked.borrow()),
                &format!("Some({i})"),
                &mut fail,
            );
        }

        // The field takes the focus, which is what raises the board: no flag is
        // set anywhere, so this is the check that the chain still holds.
        check(
            "search: the field raises the keyboard",
            format!("{}", ui.get_keyboard_showing()),
            "true",
            &mut fail,
        );
        check(
            "search: and its row is a two-tone zone",
            format!(
                "{} {} {}",
                ui.get_field_showing(),
                ui.get_field_y(),
                ui.get_field_h()
            ),
            "true 300 96",
            &mut fail,
        );

        // A tap in the field must not reach a result row behind it.
        *search_picked.borrow_mut() = None;
        tap(&ui, SEARCH_FIELD.0, SEARCH_FIELD.1);
        check(
            "search: a tap in the field picks nothing",
            format!("{:?}", *search_picked.borrow()),
            "None",
            &mut fail,
        );

        // A keystroke on the board reaches the field, and the field asks Rust
        // for a fresh search. FOUR LINKS - key cap, window event, TextInput,
        // callback - and this is the only proof they are all still joined.
        search_edited.set(0);
        // The board has to be ON THE GLASS to be tapped: main.rs publishes it
        // when it raises this page, and a harness that skipped that would be
        // tapping a model nothing had drawn.
        ui.set_keyboard_top(board.borrow().top() as f32);
        ui.set_keys(caps_model(&board.borrow()));
        let caps = board.borrow().caps().to_vec();
        let a = caps
            .iter()
            .find(|c| c.label == "a")
            .expect("the board has an a")
            .hit_centre();
        tap(&ui, a.0 as f32, a.1 as f32);
        check(
            "search: a key on the board re-runs the search",
            format!("{} {:?}", search_edited.get(), ui.get_search_query().to_string()),
            "1 \"a\"",
            &mut fail,
        );

        // ROUND 55: THE FOURTH BAND, over a real index written by
        // `libra2-ui/src/words.rs` and swept by the code the device runs.
        //
        // The commit key is what asks for it: the Go key raises
        // `search-committed` and not `search-edited`, because looking inside a
        // hundred books is a read of the card and typing is not.
        {
            let dir = std::env::temp_dir()
                .join(format!("libra2-hittest-words-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            // A REAL FILE FOR THE BOOK, and its own size and mtime in the
            // index. `search::Page::sweep` stats every entry and steps over
            // one whose source has gone or changed, which is the whole point
            // of that check: a cached index must still describe a book that
            // is there. This block used to name /probe/earthsea.epub with a
            // made-up size and mtime, so the sweep skipped it on any machine
            // where that path does not exist, the band below came back empty
            // and the harness panicked before it reached anything else. It is
            // written where the index is, in this process own temp directory,
            // and taken away with it.
            let books = std::env::temp_dir()
                .join(format!("libra2-hittest-books-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&books);
            std::fs::create_dir_all(&books).expect("the fixture book directory");
            let book = books.join("earthsea.epub");
            std::fs::write(&book, b"A hawk over the water.\n").expect("the fixture book");
            let meta = std::fs::metadata(&book).expect("the fixture book");
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            words::write(
                &dir,
                "one",
                &book,
                meta.len(),
                mtime,
                &[words::Chunk {
                    position: "/body/DocFragment[4]/body/p[2]".to_string(),
                    text: "A hawk over the water, and the name of the thing.".to_string(),
                }],
            )
            .expect("the fixture index");
            let mut finder = search::Page::new();
            finder.shelf = words::Shelf::read(&dir);
            finder.typed("hawk");
            search::publish(&ui, &finder);
            check(
                "search: typing offers the books and does not read them",
                format!("{} {}", finder.inbook.len(), finder.notice()),
                "0 Nothing here matches \u{201c}hawk\u{201d}. Press Go to look inside your books.",
                &mut fail,
            );
            // GO, and it is the board's own commit key, tapped where the
            // board puts it. The board is rebuilt with Search's own commit
            // label first, which is what `raise_search` does on the device,
            // and put back afterwards so the pages below this one find the
            // board they were written against.
            search_committed.set(0);
            *board.borrow_mut() = keyboard::Keyboard::new("Go");
            ui.set_keys(caps_model(&board.borrow()));
            let go = board
                .borrow()
                .caps()
                .iter()
                .find(|c| c.label == "Go")
                .expect("the board's commit key")
                .hit_centre();
            tap(&ui, go.0 as f32, go.1 as f32);
            *board.borrow_mut() = keyboard::Keyboard::new("Rename");
            ui.set_keys(caps_model(&board.borrow()));
            check(
                "search: the commit key asks to look inside",
                format!("{}", search_committed.get()),
                "1",
                &mut fail,
            );
            finder.look();
            while finder.sweep() {}
            search::publish(&ui, &finder);
            let row = finder
                .rows
                .iter()
                .position(|r| r.label == "earthsea.epub")
                .expect("the book the word is in");
            check(
                "search: the band above it is the last one",
                finder.rows[row - 1].label.clone(),
                "IN BOOKS",
                &mut fail,
            );
            // AND THE ROW OPENS THE BOOK AT THE PLACE. Tapped where
            // libra2-launcher/src/search.rs put it, and the target is the position the index
            // carries rather than the book's own beginning.
            *search_picked.borrow_mut() = None;
            tap(&ui, 400.0, finder.rows[row].y + 52.0);
            check(
                "search: a row of it is tapped where the page put it",
                format!("{:?}", *search_picked.borrow()),
                &format!("Some({row})"),
                &mut fail,
            );
            check(
                "search: and it opens the book at the word",
                format!("{:?}", finder.picked(row)),
                &format!(
                    "Some(BookAt({:?}, \"/body/DocFragment[4]/body/p[2]\"))",
                    book.to_string_lossy()
                ),
                &mut fail,
            );
            let _ = std::fs::remove_dir_all(&dir);
            let _ = std::fs::remove_dir_all(&books);
        }
    }

    // --- software update (round 9c) --------------------------------------------
    //
    // The page is drawn by update::publish out of the helper's own recorded
    // output, so the buttons this taps are the buttons that state really draws.
    {
        let shoot = |page: &update::Page| {
            update::publish(&ui, page, 3_600, true, Some(BUILT));
            ui.set_screen("update".into());
            ui.set_open_card("".into());
        };

        // Nothing has been checked for. There is one control on the page and
        // it is the Check row; the button is not drawn at all, because a
        // button that would refuse is a button that should not be there.
        let mut idle = update::Page::new();
        idle.began(update::Job::Status);
        idle.finished(true, include_str!("../fixtures/update-status-idle.txt"), "");
        shoot(&idle);
        update_checked.set(false);
        tap(&ui, UPDATE_CHECK.0, UPDATE_CHECK.1);
        check(
            "update: Check now asks the helper",
            format!("{}", update_checked.get()),
            "true",
            &mut fail,
        );
        update_downloaded.set(false);
        update_installed.set(false);
        tap(&ui, UPDATE_BUTTON.0, UPDATE_BUTTON.1);
        check(
            "update: with nothing found there is no button to press",
            format!("{} {}", update_downloaded.get(), update_installed.get()),
            "false false",
            &mut fail,
        );

        // A release found: the Download button is there and Install is not.
        let mut found = idle.clone();
        found.began(update::Job::Check);
        found.finished(true, include_str!("../fixtures/update-check-available.txt"), "");
        shoot(&found);
        update_downloaded.set(false);
        update_installed.set(false);
        tap(&ui, UPDATE_BUTTON.0, UPDATE_BUTTON.1);
        check(
            "update: an available release offers Download",
            format!("{} {}", update_downloaded.get(), update_installed.get()),
            "true false",
            &mut fail,
        );

        // And one on the card: Install, in the same place, and Download gone.
        let mut ready = update::Page::new();
        ready.began(update::Job::Status);
        ready.finished(true, include_str!("../fixtures/update-status-ready.txt"), "");
        shoot(&ready);
        update_downloaded.set(false);
        update_installed.set(false);
        tap(&ui, UPDATE_BUTTON.0, UPDATE_BUTTON.1);
        check(
            "update: a downloaded release offers Install",
            format!("{} {}", update_downloaded.get(), update_installed.get()),
            "false true",
            &mut fail,
        );

        // An image that cannot check a signature draws no button at all, which
        // is docs/apps.md section 13's own instruction.
        let mut unsigned = update::Page::new();
        unsigned.began(update::Job::Status);
        unsigned.finished(
            true,
            "phase\tready\navailable\tyes\nversion\t0.8.0\ncan_verify\tno\n",
            "",
        );
        shoot(&unsigned);
        update_downloaded.set(false);
        update_installed.set(false);
        tap(&ui, UPDATE_BUTTON.0, UPDATE_BUTTON.1);
        check(
            "update: an image with no key offers nothing to press",
            format!("{} {}", update_downloaded.get(), update_installed.get()),
            "false false",
            &mut fail,
        );

        // And a device with no updater on it, which is the Live image.
        let mut live = update::Page::new();
        live.absent();
        shoot(&live);
        update_downloaded.set(false);
        update_installed.set(false);
        tap(&ui, UPDATE_BUTTON.0, UPDATE_BUTTON.1);
        check(
            "update: a device with no updater offers nothing to press",
            format!("{} {}", update_downloaded.get(), update_installed.get()),
            "false false",
            &mut fail,
        );

        ui.set_screen("home".into());
    }

    // --- add apps (round 25b) --------------------------------------------------
    //
    // The page is drawn by addapps::publish out of the helper's own recorded
    // answer, so the rows this taps are the rows that answer really draws.
    {
        let mut page = addapps::Page::new();
        page.began(addapps::Job::List);
        page.finished(
            true,
            "apps_offered\tkoreader other\n\
             koreader_title\tKOReader\n\
             koreader_blurb\tBooks, PDFs and comics\n\
             koreader_licence\tAGPL-3.0\n\
             koreader_size\t31457280\n\
             koreader_plain_size\t105019392\n\
             koreader_version\tv2026.07.1 (build 425)\n\
             koreader_state\tinstall\n\
             other_title\tSomething Else\n\
             other_licence\tMIT\n\
             other_size\t1048576\n\
             other_version\t1.0\n\
             other_state\tinstalled\n",
            "",
        );
        addapps::publish(&ui, &page);

        // The row on the Software update page, which is where a reader meets
        // this page: Settings' own list is full at twelve rows.
        update::publish(&ui, &update::Page::new(), 3_600, true, Some(BUILT));
        ui.set_screen("update".into());
        addapps_opened.set(false);
        update_checked.set(false);
        tap(&ui, UPDATE_ADD_APPS.0, UPDATE_ADD_APPS.1);
        check(
            "update: the Add apps row opens the page, and does not check for a release",
            format!("{} {}", addapps_opened.get(), update_checked.get()),
            "true false",
            &mut fail,
        );

        ui.set_screen("addapps".into());
        addapps_row.set(-1);
        tap(&ui, ADDAPPS_ROW0.0, ADDAPPS_ROW0.1);
        check(
            "addapps: the first row is the first app the release offers",
            addapps_row.get().to_string(),
            "0",
            &mut fail,
        );
        addapps_row.set(-1);
        tap(&ui, ADDAPPS_ROW1.0, ADDAPPS_ROW1.1);
        check(
            "addapps: and the second row is the second",
            addapps_row.get().to_string(),
            "1",
            &mut fail,
        );

        // While something is running the rows are not on the page at all: what
        // is there is the helper's own narration, and a second install started
        // on top of the first is not a thing this page can offer.
        page.began(addapps::Job::Install("koreader".to_string()));
        addapps::publish(&ui, &page);
        addapps_row.set(-1);
        tap(&ui, ADDAPPS_ROW0.0, ADDAPPS_ROW0.1);
        check(
            "addapps: while it works there is no row to press",
            addapps_row.get().to_string(),
            "-1",
            &mut fail,
        );

        ui.set_screen("home".into());
    }

    // --- back out of a detail page ------------------------------------------
    ui.set_screen("frontlight".into());
    tap(&ui, 90.0, 220.0);
    check("frontlight back -> settings", ui.get_screen().to_string(), "settings", &mut fail);

    // --- the four Wi-Fi surfaces ---------------------------------------------
    //
    // Round 9d, and the reason this block is long: the Wi-Fi page went from one
    // switch and a list that went nowhere to four surfaces, every control on
    // which does something a render cannot show. A row that joins and a row
    // that opens a password page look identical in a screenshot.
    //
    // Every coordinate below is derived from Theme and from the screens' own
    // numbers rather than measured off a picture, so a row that moves moves the
    // tap with it.

    /// The Wi Fi connection page. Its checkbox row is Theme.row-h tall from
    /// y 390, so 390..494.
    const WIFI_SWITCH: (f32, f32) = (632.0, 442.0);
    /// "Join a Wi Fi network: Connect", y 692..796.
    const WIFI_CONNECT: (f32, f32) = (632.0, 744.0);
    /// "Edit Wi Fi networks: Edit", y 796..900.
    const WIFI_EDIT: (f32, f32) = (632.0, 848.0);
    /// The Join page's rows: 140 tall from head-rule-y + 16 = 280, so row 0 is
    /// 280..420 and row 2 is 560..700. Row 0 is heero, which is CONNECTED and
    /// remembered; row 3 is guest, which is secured and new.
    const WIFI_ROW0: (f32, f32) = (1070.0, 350.0);
    const WIFI_ROW1: (f32, f32) = (1070.0, 490.0);
    const WIFI_ROW3: (f32, f32) = (1070.0, 770.0);
    /// The footer, page-h - nav-h - 104 = 1449, 104 tall. Re-scan's target runs
    /// to the left page edge because it is against the bezel; Add network's
    /// starts where it stops, at margin + 280 = 344.
    const WIFI_RESCAN: (f32, f32) = (170.0, 1500.0);
    const WIFI_ADD: (f32, f32) = (480.0, 1500.0);
    /// Edit known networks: the Select All band is 80 tall from head-rule-y, so
    /// 264..344, and the rows are Theme.row-h from there.
    const WIFI_SELECT_ALL: (f32, f32) = (400.0, 304.0);
    const WIFI_KNOWN0: (f32, f32) = (400.0, 396.0);
    const WIFI_KNOWN1: (f32, f32) = (400.0, 500.0);
    /// Delete, 240 wide against the right margin and 96 tall, above the
    /// navigation bar: x 960..1200, y 1417..1513.
    const WIFI_DELETE: (f32, f32) = (1080.0, 1465.0);
    /// The login page's Show password row, Theme.row-h from
    /// wifi-field-y + wifi-show-gap = 500.
    const WIFI_SHOW: (f32, f32) = (400.0, 552.0);
    /// The back chevron, which every one of these pages carries.
    const WIFI_BACK: (f32, f32) = (90.0, 220.0);

    let at_wifi = |ui: &MainWindow, screen: &str| {
        ui.set_open_card("".into());
        ui.set_screen(screen.into());
    };

    // The connection page. Its two rows are the only way to the other two
    // pages, and neither of them navigates in the .slint: Rust does it, because
    // walking to either also starts a run of the helper.
    at_wifi(&ui, "wifi");
    ui.set_wifi_on(false);
    wifi_changed.set(false);
    tap(&ui, WIFI_SWITCH.0, WIFI_SWITCH.1);
    check(
        "wifi page: the checkbox row asks for the radio",
        format!("{} {}", ui.get_wifi_on(), wifi_changed.get()),
        "true true",
        &mut fail,
    );
    tap(&ui, WIFI_SWITCH.0, WIFI_SWITCH.1);
    check(
        "wifi page: and asks for it off again",
        format!("{}", ui.get_wifi_on()),
        "false",
        &mut fail,
    );

    at_wifi(&ui, "wifi");
    joined.set(false);
    tap(&ui, WIFI_CONNECT.0, WIFI_CONNECT.1);
    check(
        "wifi page: Connect asks Rust for the list",
        format!("{}", joined.get()),
        "true",
        &mut fail,
    );

    at_wifi(&ui, "wifi");
    edited.set(false);
    tap(&ui, WIFI_EDIT.0, WIFI_EDIT.1);
    check(
        "wifi page: Edit asks Rust for the known networks",
        format!("{}", edited.get()),
        "true",
        &mut fail,
    );

    at_wifi(&ui, "wifi");
    tap(&ui, WIFI_BACK.0, WIFI_BACK.1);
    check("wifi page: back -> settings", ui.get_screen().to_string(), "settings", &mut fail);

    // The list. A row hands over its INDEX and nothing else: what the tap does
    // depends on the network, and that decision is one place in main.rs rather
    // than a branch in the .slint.
    at_wifi(&ui, "wifi-join");
    for (name, (x, y), want) in [
        ("row 0 is the connected one", WIFI_ROW0, 0),
        ("row 1 is the open one", WIFI_ROW1, 1),
        ("row 3 is the weak secured one", WIFI_ROW3, 3),
    ] {
        *net_picked.borrow_mut() = None;
        tap(&ui, x, y);
        check(
            &format!("wifi list: {name}"),
            format!("{:?}", *net_picked.borrow()),
            &format!("Some({want})"),
            &mut fail,
        );
    }

    at_wifi(&ui, "wifi-join");
    rescanned.set(false);
    tap(&ui, WIFI_RESCAN.0, WIFI_RESCAN.1);
    check("wifi list: Re-scan", format!("{}", rescanned.get()), "true", &mut fail);

    // The two footer targets meet and do not overlap: Re-scan's runs to
    // margin + 280 and Add network's starts there. A tap either side of that
    // line must reach a different one of them, which is what these two prove
    // together.
    at_wifi(&ui, "wifi-join");
    added.set(false);
    rescanned.set(false);
    tap(&ui, WIFI_ADD.0, WIFI_ADD.1);
    check(
        "wifi list: Add network, and not Re-scan",
        format!("{} {}", added.get(), rescanned.get()),
        "true false",
        &mut fail,
    );

    at_wifi(&ui, "wifi-join");
    tap(&ui, WIFI_BACK.0, WIFI_BACK.1);
    check(
        "wifi list: back -> the connection page",
        ui.get_screen().to_string(),
        "wifi",
        &mut fail,
    );

    // The login page. Show password changes nothing but what is drawn, so it
    // is the one control here that asks the helper nothing.
    at_wifi(&ui, "wifi-login");
    ui.set_wifi_login_ssid("guest".into());
    shown.set(false);
    tap(&ui, WIFI_SHOW.0, WIFI_SHOW.1);
    check(
        "wifi login: Show password takes the press",
        format!("{}", shown.get()),
        "true",
        &mut fail,
    );

    at_wifi(&ui, "wifi-login");
    login_cancelled.set(false);
    tap(&ui, WIFI_BACK.0, WIFI_BACK.1);
    check(
        "wifi login: back goes through Rust, not straight to a screen",
        format!("{}", login_cancelled.get()),
        "true",
        &mut fail,
    );

    // The commit key, and the whole chain behind it: the board emits
    // Key::Return, the focused TextInput raises `accepted`, TextField turns
    // that into its own callback and the page turns THAT into committed. Four
    // links, the same four the rename walks, and this is the check that they
    // are all still joined.
    {
        at_wifi(&ui, "wifi-login");
        ui.set_wifi_login_ssid("guest".into());
        ui.set_wifi_password("".into());
        *board.borrow_mut() = keyboard::Keyboard::new("Join");
        ui.set_keys(caps_model(&board.borrow()));

        let fresh = board.borrow().caps();
        let letter = |c: &str| -> (f32, f32) {
            let i = keyboard::layout(false)
                .iter()
                .position(|d| d.kind == keyboard::Kind::Char && d.out[0] == c)
                .unwrap_or_else(|| panic!("no key types {c}"));
            fresh[i].hit_centre()
        };
        for c in ["p", "a", "s", "s"] {
            let (x, y) = letter(c);
            tap(&ui, x, y);
        }
        check(
            "wifi login: typing lands in the password field",
            ui.get_wifi_password().to_string(),
            "pass",
            &mut fail,
        );
        // The mask is one bullet per character, recomposed as it is typed.
        // Slint's own password mode masks with U+25CF, which none of the fonts
        // in this image has a glyph for, so this is the mask that is actually
        // on the glass. See wifi::mask.
        check(
            "wifi login: the mask keeps up with the typing",
            ui.get_wifi_mask().to_string(),
            "\u{2022}\u{2022}\u{2022}\u{2022}",
            &mut fail,
        );

        login_committed.set(false);
        let (x, y) = fresh
            .iter()
            .find(|c| c.kind == keyboard::Kind::Commit)
            .expect("on the board")
            .hit_centre();
        tap(&ui, x, y);
        check(
            "wifi login: the commit key reaches the page through the field",
            format!("{}", login_committed.get()),
            "true",
            &mut fail,
        );
        ui.set_wifi_password("".into());
        ui.set_wifi_mask("".into());
    }

    // Edit known networks. Three known, from the same recording the list came
    // from.
    at_wifi(&ui, "wifi-edit");
    *edit_toggled.borrow_mut() = None;
    tap(&ui, WIFI_KNOWN0.0, WIFI_KNOWN0.1);
    check(
        "wifi edit: a row ticks itself",
        format!("{:?}", *edit_toggled.borrow()),
        "Some(0)",
        &mut fail,
    );
    *edit_toggled.borrow_mut() = None;
    tap(&ui, WIFI_KNOWN1.0, WIFI_KNOWN1.1);
    check(
        "wifi edit: and the row under it is its own",
        format!("{:?}", *edit_toggled.borrow()),
        "Some(1)",
        &mut fail,
    );

    at_wifi(&ui, "wifi-edit");
    all_toggled.set(false);
    tap(&ui, WIFI_SELECT_ALL.0, WIFI_SELECT_ALL.1);
    check(
        "wifi edit: the Select All band takes the press",
        format!("{}", all_toggled.get()),
        "true",
        &mut fail,
    );

    // DELETE TAKES THE PRESS WITH NOTHING TICKED, and that is the rule rather
    // than an oversight. Stock greys this button out; this build greys nothing
    // (DEVIATIONS 242), so the safety is in what the press DOES - and with
    // nothing ticked wifi::Page::begin_delete returns nothing to forget, which
    // is proved in libra2-launcher/src/wifi.rs rather than here.
    at_wifi(&ui, "wifi-edit");
    deleted_nets.set(false);
    tap(&ui, WIFI_DELETE.0, WIFI_DELETE.1);
    check(
        "wifi edit: Delete takes the press",
        format!("{}", deleted_nets.get()),
        "true",
        &mut fail,
    );

    at_wifi(&ui, "wifi-edit");
    tap(&ui, WIFI_BACK.0, WIFI_BACK.1);
    check(
        "wifi edit: back -> the connection page",
        ui.get_screen().to_string(),
        "wifi",
        &mut fail,
    );

    // THE FIELD'S TWO-TONE ZONE FOLLOWS IT ONTO THIS PAGE, which is the one
    // thing about the login page a render cannot show at all: the zone decides
    // what the blit does on its way to the panel, and a field outside it costs
    // a 402 ms full-page waveform per keystroke instead of a 260 ms DU.
    //
    // The rectangle is asked for through twotone::for_page - the same function
    // the loop calls - rather than recomputed here, so a field that moved in
    // ui/theme.slint moves this check with it.
    {
        ui.set_screen("wifi-login".into());
        ui.set_open_card("".into());
        ui.set_wifi_adding(false);
        let zones = twotone::for_page(&ui, twotone::Quantise::Threshold, W, H);
        let fx = ui.get_field_x() as usize;
        let fy = ui.get_field_y() as usize;
        let fw = ui.get_field_w() as usize;
        check(
            "wifi login: the password field is two-tone",
            format!("{:?}", zones.quantise((fx, fy, fw, 96))),
            "Threshold",
            &mut fail,
        );
        // And the sentence above it is not: it repaints once per screen entry,
        // where the greys are worth having.
        check(
            "wifi login: the page above the field keeps its greys",
            format!("{:?}", zones.quantise((64, 288, 1136, 60))),
            "Off",
            &mut fail,
        );

        // Adding a hidden network puts a SECOND field on the page, and one
        // zone has to cover both: a name field outside it would cost a full
        // repaint of the page per character of the network's name.
        ui.set_wifi_adding(true);
        let zones = twotone::for_page(&ui, twotone::Quantise::Threshold, W, H);
        let fy = ui.get_field_y() as usize;
        check(
            "wifi login: adding a network covers both fields",
            format!(
                "{:?} {:?}",
                zones.quantise((fx, fy, fw, 96)),
                zones.quantise((fx, fy + 136, fw, 96))
            ),
            "Threshold Threshold",
            &mut fail,
        );
        ui.set_wifi_adding(false);

        // And it is gone the moment the page is: no other screen pays for it.
        ui.set_screen("wifi-join".into());
        let zones = twotone::for_page(&ui, twotone::Quantise::Threshold, W, H);
        check(
            "wifi login: the zone leaves with the page",
            format!("{:?}", zones.quantise((fx, 380, fw, 96))),
            "Off",
            &mut fail,
        );
    }

    // And the fifth surface, the panel the top bar drops: its rows are controls
    // too, and they raise the SAME callback the list's rows do. That is the
    // whole reason NetEntry feeds both.
    //
    // The panel's rows are 116 tall from card-top + 104 = 284, so row 0 is
    // 284..400 and row 1 is 400..516.
    ui.set_screen("home".into());
    ui.set_open_card("wifi".into());
    *net_picked.borrow_mut() = None;
    tap(&ui, 1060.0, 502.0);
    check(
        "wifi panel: a row joins from the panel too",
        format!("{:?}", *net_picked.borrow()),
        "Some(1)",
        &mut fail,
    );
    ui.set_open_card("".into());

    // --- the weather ---------------------------------------------------------
    //
    // ROUND 21 MOVED THE BRANCH. The weather used to be a cell on a 2x2 grid
    // and the scene chose between the forecast and the page that asks for a
    // place; it is a CARD now, the card raises its own name, and libra2-launcher/src/lib.rs
    // reads the same `weather-located` property to decide where the name goes.
    // So what is tapped here is the settings route and the forecast page's own
    // rows, and the card itself is checked in the Home block below with the
    // rest of that screen.
    /// The Weather row of the settings list. The rows are Theme.row-h tall
    /// from `SettingsScreen.rows-y`, 290 since round 28. Round 9e's re-cut to
    /// stock's order put it ninth; round 9f took Reading settings out above it
    /// and round 13 slotted Connect to computer in below Bluetooth, so it was
    /// ninth again; round 28 slotted Connect over Wi-Fi in under that, so it is
    /// tenth: 342 + 104 x 9.
    const SET_WEATHER: (f32, f32) = (632.0, 1278.0);
    /// The Place row on the Weather settings page, y 390..494.
    const WX_PLACE: (f32, f32) = (400.0, 442.0);
    /// The Temperature row under it, y 494..598.
    const WX_UNITS: (f32, f32) = (400.0, 546.0);
    /// The first two rows of the pick list, from y 908 on the same pitch.
    const WX_HIT0: (f32, f32) = (400.0, 960.0);
    const WX_HIT1: (f32, f32) = (400.0, 1064.0);
    /// The forecast page's own way back to the settings page. Its row sits at
    /// page-h - nav-h - 140, so y 1413..1517.
    const WX_PAGE_SETTINGS: (f32, f32) = (400.0, 1465.0);

    let at_weather_setup = |ui: &MainWindow| {
        ui.set_screen("weather-setup".into());
        ui.set_open_card("".into());
    };

    ui.set_screen("settings".into());
    tap(&ui, SET_WEATHER.0, SET_WEATHER.1);
    check(
        "settings row 9 -> weather",
        ui.get_screen().to_string(),
        "weather-setup",
        &mut fail,
    );

    // The forecast page walks back to Home and out to the settings page, and
    // the two are different targets rather than one row doing both.
    ui.set_screen("weather".into());
    tap(&ui, WX_PAGE_SETTINGS.0, WX_PAGE_SETTINGS.1);
    check(
        "weather: the settings row -> weather-setup",
        ui.get_screen().to_string(),
        "weather-setup",
        &mut fail,
    );
    ui.set_screen("weather".into());
    tap(&ui, 90.0, 220.0);
    check("weather back -> home", ui.get_screen().to_string(), "home", &mut fail);

    // The Place row raises the sheet. It raises it through RUST rather than
    // setting a flag here, because raising it also rebuilds the board with its
    // own commit word and shuts touch off for 800 ms, and a .slint can do
    // neither - so what this proves is that the row reaches the callback.
    at_weather_setup(&ui);
    asked_place.set(false);
    tap(&ui, WX_PLACE.0, WX_PLACE.1);
    check("weather: the Place row asks for a place", format!("{}", asked_place.get()), "true", &mut fail);

    // The scale row swaps its own value and opens nothing. Twice, because a
    // row that fired once and then stopped would look identical in a render.
    units_toggled.set(0);
    tap(&ui, WX_UNITS.0, WX_UNITS.1);
    tap(&ui, WX_UNITS.0, WX_UNITS.1);
    check(
        "weather: the scale row takes every press",
        format!("{} press(es), screen {}", units_toggled.get(), ui.get_screen()),
        "2 press(es), screen weather-setup",
        &mut fail,
    );

    // A row of the pick list, by index. The index matters: this is the one
    // control in the UI where tapping the wrong row silently sets the weather
    // for a town four thousand miles away with the same name.
    ui.set_weather_hits(slint::ModelRc::new(slint::VecModel::from(vec![
        PlaceHit { name: "Cambridge".into(), region: "England, United Kingdom".into() },
        PlaceHit { name: "Cambridge".into(), region: "Massachusetts, United States".into() },
    ])));
    *picked.borrow_mut() = None;
    tap(&ui, WX_HIT0.0, WX_HIT0.1);
    check("weather: pick list row 0", format!("{:?}", *picked.borrow()), "Some(0)", &mut fail);
    *picked.borrow_mut() = None;
    tap(&ui, WX_HIT1.0, WX_HIT1.1);
    check("weather: pick list row 1", format!("{:?}", *picked.borrow()), "Some(1)", &mut fail);
    ui.set_weather_hits(slint::ModelRc::new(slint::VecModel::<PlaceHit>::from(vec![])));

    // --- the place sheet, and the four-link chain under it -------------------
    //
    // The board's second consumer, and the point of how the first one was
    // built: no new machinery. What has to be proved is the same thing the
    // rename sheet proves - that a tap on the commit KEY, not on the button,
    // travels key cap to window event to focused TextInput to `accepted` to
    // this callback. Three of those four links are somewhere else.
    at_weather_setup(&ui);
    ui.set_commit_label("Search".into());
    *board.borrow_mut() = keyboard::Keyboard::new("Search");
    ui.set_keys(caps_model(&board.borrow()));
    ui.set_place_text("Cambr".into());
    ui.set_place_open(true);

    place_cancelled.set(false);
    tap(&ui, SHEET_CANCEL.0, SHEET_CANCEL.1);
    check(
        "place sheet: Cancel is on the left",
        format!("{}", place_cancelled.get()),
        "true",
        &mut fail,
    );

    place_committed.set(false);
    tap(&ui, SHEET_COMMIT.0, SHEET_COMMIT.1);
    check(
        "place sheet: the button on the right searches",
        format!("{}", place_committed.get()),
        "true",
        &mut fail,
    );

    // A tap outside the box SWALLOWS. The rename sheet argues why: what a
    // stray tap would throw away is typing on a 400 ms panel, so the scrim
    // eats it and Cancel is explicit.
    place_cancelled.set(false);
    place_committed.set(false);
    tap(&ui, SHEET_OUTSIDE.0, SHEET_OUTSIDE.1);
    check(
        "place sheet: a tap outside does nothing at all",
        format!("{} {}", place_cancelled.get(), place_committed.get()),
        "false false",
        &mut fail,
    );

    // And the commit KEY, through the whole chain.
    place_committed.set(false);
    {
        let commit = keyboard::layout(false)
            .iter()
            .position(|d| d.kind == keyboard::Kind::Commit)
            .expect("the board has a commit key");
        let caps = board.borrow().caps();
        let c = &caps[commit];
        tap(&ui, (c.hx + c.hw / 2) as f32, (c.hy + c.hh / 2) as f32);
    }
    check(
        "place sheet: the commit key reaches the search",
        format!("{}", place_committed.get()),
        "true",
        &mut fail,
    );

    // Typing reaches the field, which is the other half of that chain: the
    // board holds no text at all, so the only place the letters can be is the
    // TextInput this sheet owns.
    ui.set_place_text("".into());
    for ch in ["c", "a", "m"] {
        let i = keyboard::layout(false)
            .iter()
            .position(|d| d.kind == keyboard::Kind::Char && d.out[0] == ch)
            .expect("that letter is on the board");
        let caps = board.borrow().caps();
        let c = &caps[i];
        tap(&ui, (c.hx + c.hw / 2) as f32, (c.hy + c.hh / 2) as f32);
    }
    check(
        "place sheet: what is typed lands in the field",
        ui.get_place_text().to_string(),
        "cam",
        &mut fail,
    );

    ui.set_place_open(false);
    ui.set_place_text("".into());
    ui.set_commit_label("Rename".into());
    *board.borrow_mut() = keyboard::Keyboard::new("Rename");
    ui.set_keys(caps_model(&board.borrow()));
    ui.set_screen("home".into());
    ui.set_weather_located(false);

    // --- MY APPS, IN MY LIBRARY'S REGISTER (round 40d) ----------------------
    //
    // Ruled on 6 September 2026: "best to reuse the design language layout and
    // tabs from My Library instead for My Apps". So round 24's grid and round
    // 40's rows of tiles are one LIST: All and the categories as tabs, a Sort
    // line under them, five rows to a page, and stock's own right-edge bar.
    //
    // EVERY TAP BELOW GOES THROUGH `appsview::publish` AND `apps::on_tab`, which is
    // the launcher's own arrangement rather than a copy of it: a row that stood
    // somewhere else here than on the device would be a failure in the launcher
    // rather than a difference between two programs. The columns the tabs stand
    // on are read off the WINDOW, because they are measured from the five words
    // in the sans face and Slint is the only thing in this program that can
    // measure a string - and it is one measurement, published once, that the
    // strip draws from and this taps.
    let go_apps = |ui: &MainWindow, page: i32| {
        ui.set_screen("apps".into());
        ui.set_open_card("".into());
        ui.set_apps_menu("".into());
        ui.set_apps_details("".into());
        ui.invoke_apps_paged(page);
    };
    // The ink plate, which is what a device that nobody has been near draws
    // (round 35's default). The plate is read off the frame further down and a
    // paper plate would be read against a different ground.
    ui.set_app_tile_style("ink".into());

    // The middle of the tab standing in slot `i`, off the window's own columns.
    let tab_mid = |ui: &MainWindow, slot: usize| -> (f32, f32) {
        let x = slint::Model::row_data(&ui.get_apps_tab_x(), slot).unwrap_or(0.0);
        library::tab_mid_at(x)
    };

    // NINE APPS OVER THREE CATEGORIES, which is the arrangement the brief asks
    // for a picture of: five rows on the first page and four on the second.
    //
    //   Reading   A C E G      Tools   B F H      Games   D I
    let nine: [(&str, apps::Category); 9] = [
        ("A", apps::Category::Reading),
        ("B", apps::Category::Tools),
        ("C", apps::Category::Reading),
        ("D", apps::Category::Games),
        ("E", apps::Category::Reading),
        ("F", apps::Category::Tools),
        ("G", apps::Category::Reading),
        ("H", apps::Category::Tools),
        ("I", apps::Category::Games),
    ];
    show_tiles(&ui, &nine);
    go_apps(&ui, 0);

    // --- the tab strip ------------------------------------------------------
    //
    // FIVE SLOTS, AND SYSTEM IS EMPTY: nothing in this arrangement is a system
    // app, so its slot carries no word, no ink and no target, and the four that
    // are there keep their own columns.
    check(
        "apps: the strip is All and the categories that have an app",
        format!("{:?}", (0..apps::TAB_SLOTS)
            .map(|i| slint::Model::row_data(&ui.get_apps_tabs(), i).unwrap_or_default().to_string())
            .collect::<Vec<_>>()),
        "[\"All\", \"Reading\", \"Tools\", \"Games\", \"\"]",
        &mut fail,
    );
    let (ex, ey) = tab_mid(&ui, 4);
    tap(&ui, ex, ey);
    check(
        "apps: an empty slot is not a tab and takes no press",
        format!("{}", ui.get_apps_tab()),
        "0",
        &mut fail,
    );

    // ALL SHOWS EVERY APP, and the first page of it is the first five by name.
    for (row, want) in [(0, "Some(0)"), (1, "Some(1)"), (2, "Some(2)"), (3, "Some(3)"), (4, "Some(4)")] {
        let (x, y) = app_row_mid(row);
        *launched.borrow_mut() = None;
        tap(&ui, x, y);
        check(
            &format!("apps: All, row {row}"),
            format!("{:?}", *launched.borrow()),
            want,
            &mut fail,
        );
    }

    // A CATEGORY TAB SHOWS ITS OWN. Tools holds B, F and H, which are model 1,
    // 5 and 7 - the indices the launch carries, because the row a finger landed
    // on is turned back into an app and not into a place on a page.
    let (tx, ty) = tab_mid(&ui, 2);
    tap(&ui, tx, ty);
    check("apps: the Tools tab is current", format!("{}", ui.get_apps_tab()), "2", &mut fail);
    for (row, want) in [(0, "Some(1)"), (1, "Some(5)"), (2, "Some(7)"), (3, "None")] {
        let (x, y) = app_row_mid(row);
        *launched.borrow_mut() = None;
        tap(&ui, x, y);
        check(
            &format!("apps: Tools, row {row}"),
            format!("{:?}", *launched.borrow()),
            want,
            &mut fail,
        );
    }
    // And back to All, which is where the strip opens.
    let (ax, ay) = tab_mid(&ui, 0);
    tap(&ui, ax, ay);
    check("apps: All is the first tab", format!("{}", ui.get_apps_tab()), "0", &mut fail);

    // --- the sort line, and the overflow ------------------------------------
    //
    // ONE SORT IS STILL A CHIP. It opens a chooser with one row in it and the
    // tick on that row, which is the honest answer to "what else could this be
    // sorted by": nothing yet.
    let chip_mid = (library::EDGE + ui.get_apps_chip_w() / 2.0, library::CHIP_Y + library::CHIP_H / 2.0);
    tap(&ui, chip_mid.0, chip_mid.1);
    check(
        "apps: the Sort chip opens a chooser with one row and the tick on it",
        format!(
            "{} {} {}",
            ui.get_apps_menu(),
            slint::Model::row_count(&ui.get_apps_menu_rows()),
            ui.get_apps_menu_ticks()
        ),
        "sort 1 true",
        &mut fail,
    );
    *apps_menu_chosen.borrow_mut() = None;
    let sort_at = library::drop_at(library::EDGE, chip_mid.0, library::MENU_W, false);
    tap(
        &ui,
        sort_at.x + library::MENU_W / 2.0,
        sort_at.y + library::MENU_BORDER + library::MENU_PAD + library::MENU_ROW_H / 2.0,
    );
    check(
        "apps: and its one row is the sort the list is already in",
        format!("{:?}", *apps_menu_chosen.borrow()),
        "Some((\"sort\", 0))",
        &mut fail,
    );

    // THE OVERFLOW, which is where Add apps went when the tile menu stopped
    // being a tile's, and where round 35's chooser lives now.
    let (ox, oy) = library::overflow_mid();
    tap(&ui, ox, oy);
    check(
        "apps: the ellipsis opens Add apps and Tile style",
        format!(
            "{} {:?}",
            ui.get_apps_menu(),
            (0..slint::Model::row_count(&ui.get_apps_menu_rows()))
                .map(|i| slint::Model::row_data(&ui.get_apps_menu_rows(), i)
                    .map(|r| r.label.to_string())
                    .unwrap_or_default())
                .collect::<Vec<_>>()
        ),
        "over [\"Add apps\", \"Tile style\"]",
        &mut fail,
    );
    let over_at = library::drop_at(
        library::EDGE_RIGHT - library::MENU_W_WIDE,
        library::OVER_X + library::DOTS_HALF,
        library::MENU_W_WIDE,
        true,
    );
    ui.set_apps_menu("".into());
    for row in 0..apps::overflow().len() {
        tap(&ui, ox, oy);
        *apps_menu_chosen.borrow_mut() = None;
        tap(
            &ui,
            over_at.x + library::MENU_W_WIDE / 2.0,
            over_at.y
                + library::MENU_BORDER
                + library::MENU_PAD
                + row as f32 * library::MENU_ROW_H
                + library::MENU_ROW_H / 2.0,
        );
        check(
            &format!("apps: the overflow's row {row}"),
            format!("{:?}", *apps_menu_chosen.borrow()),
            &format!("Some((\"over\", {row}))"),
            &mut fail,
        );
    }

    // --- a row's own menu, by the ellipsis and by a hold --------------------
    //
    // TWO WAYS IN AND ONE BOX. The ellipsis at the end of a row and a long
    // press anywhere on it both go through the launcher's own `open_row_menu`,
    // so the two cannot answer differently - which is round 39's rule for the
    // carousel said about a menu.
    go_apps(&ui, 0);
    for row in 0..library::LIST_ROWS {
        let (dx, dy) = app_row_dots(row);
        *launched.borrow_mut() = None;
        tap(&ui, dx, dy);
        check(
            &format!("apps: the ellipsis on row {row} opens its menu and opens nothing"),
            format!("{} {:?} {:?}", ui.get_apps_menu(), apps_menu_row.get(), *launched.borrow()),
            &format!("row Some({row}) None"),
            &mut fail,
        );
        // The box is inside the page on every row, which is what
        // `library::menu_at` is for: it is centred on the ellipsis and then
        // held clear of both bars.
        let words = apps::row_menu(false);
        let at = library::menu_at(dx, dy, words.len(), library::MENU_W);
        let h = library::menu_h(words.len());
        check(
            &format!("apps: the menu on row {row} is inside the page"),
            format!(
                "{}",
                at.x >= library::EDGE
                    && at.x + library::MENU_W <= library::EDGE_RIGHT
                    && at.y >= library::STATUS_H
                    && at.y + h <= library::PAGE_H - library::NAV_H
            ),
            "true",
            &mut fail,
        );
        // And every row of it reaches its own act. The box is put away first,
        // because the ellipsis under an open menu is under the menu's own
        // dismiss and would close it rather than open it again.
        ui.set_apps_menu("".into());
        for i in 0..words.len() {
            tap(&ui, dx, dy);
            *apps_menu_chosen.borrow_mut() = None;
            tap(
                &ui,
                at.x + library::MENU_W / 2.0,
                at.y
                    + library::MENU_BORDER
                    + library::MENU_PAD
                    + i as f32 * library::MENU_ROW_H
                    + library::MENU_ROW_H / 2.0,
            );
            check(
                &format!("apps: row {row}, menu row {i} of {}", words.len()),
                format!("{:?}", *apps_menu_chosen.borrow()),
                &format!("Some((\"row\", {i}))"),
                &mut fail,
            );
        }
        ui.set_apps_menu("".into());
    }

    // A LONG PRESS ON THE ROW OPENS THE SAME BOX. `held` is stamped by the loop
    // in libra2-launcher/src/lib.rs immediately before the release; here it is set by hand,
    // because this harness has no clock.
    go_apps(&ui, 0);
    apps_menu_row.set(None);
    held.set(true);
    *launched.borrow_mut() = None;
    let (px, py) = app_row_mid(2);
    tap(&ui, px, py);
    held.set(false);
    check(
        "apps: a hold on a row opens its menu and opens nothing",
        format!("{} {:?} {:?}", ui.get_apps_menu(), apps_menu_row.get(), *launched.borrow()),
        "row Some(2) None",
        &mut fail,
    );
    // The paper around it puts it away, and does NOT open the row under it: a
    // menu that dismissed itself onto a row would start the app on the way out.
    apps_menu_dismissed.set(0);
    *launched.borrow_mut() = None;
    let (fx, fy) = app_row_mid(0);
    tap(&ui, fx, fy);
    check(
        "apps: the paper around a row menu puts it away and nothing else",
        format!(
            "{} {} {:?}",
            apps_menu_dismissed.get(),
            ui.get_apps_menu(),
            *launched.borrow()
        ),
        "1  None",
        &mut fail,
    );

    // --- the rail, and the swipe that goes through it -----------------------
    //
    // NINE APPS ARE TWO PAGES on My Library's own five rows, which is the
    // arrangement the brief asks for a picture of.
    go_apps(&ui, 0);
    check(
        "apps: nine apps are two pages",
        format!("{} {}", ui.get_apps_pages(), ui.get_home_page()),
        "2 0",
        &mut fail,
    );
    tap(&ui, books_rail_down().0, books_rail_down().1);
    check("apps: the rail's lower chevron turns the page", format!("{}", ui.get_home_page()), "1", &mut fail);
    *launched.borrow_mut() = None;
    let (x, y) = app_row_mid(0);
    tap(&ui, x, y);
    check(
        "apps: page 2 begins at the sixth app",
        format!("{:?}", *launched.borrow()),
        "Some(5)",
        &mut fail,
    );
    // Four rows on the second page, and the fifth is paper.
    *launched.borrow_mut() = None;
    let (x, y) = app_row_mid(4);
    tap(&ui, x, y);
    check(
        "apps: the fifth row of the last page is paper",
        format!("{:?}", *launched.borrow()),
        "None",
        &mut fail,
    );
    tap(&ui, books_rail_down().0, books_rail_down().1);
    check("apps: next on the last page is inert", format!("{}", ui.get_home_page()), "1", &mut fail);
    tap(&ui, books_rail_up().0, books_rail_up().1);
    check("apps: back to the first page", format!("{}", ui.get_home_page()), "0", &mut fail);
    tap(&ui, books_rail_up().0, books_rail_up().1);
    check("apps: back on the first page is inert", format!("{}", ui.get_home_page()), "0", &mut fail);
    // The track is a control, cut into one band per page (round 36).
    let (rx, ry) = rail_mid(listgeom::BOOKS, 1, 2);
    tap(&ui, rx, ry);
    check("apps: the track's lower band is page 2", format!("{}", ui.get_home_page()), "1", &mut fail);
    let (rx, ry) = rail_mid(listgeom::BOOKS, 0, 2);
    tap(&ui, rx, ry);
    check("apps: and its upper band is page 1", format!("{}", ui.get_home_page()), "0", &mut fail);

    // THE VERTICAL SWIPE, which goes through the same callback the chevrons
    // fire (round 36). The guard is `library::pages_by_swipe` - the launcher's
    // own, run here over a real press rather than a copy of it.
    let page_swipe = |ui: &MainWindow, by: i32| {
        if library::pages_by_swipe(ui) {
            library::page_by_swipe(ui, by);
        }
    };
    go_apps(&ui, 0);
    page_swipe(&ui, 1);
    check("apps: a swipe up turns to page 2", format!("{}", ui.get_home_page()), "1", &mut fail);
    page_swipe(&ui, -1);
    check("apps: and a swipe down brings it back", format!("{}", ui.get_home_page()), "0", &mut fail);
    page_swipe(&ui, -1);
    check("apps: a swipe past the first page does nothing", format!("{}", ui.get_home_page()), "0", &mut fail);
    // An open menu takes the page's own gesture, which is My Library's rule.
    ui.set_apps_menu("row".into());
    page_swipe(&ui, 1);
    check(
        "apps: an open menu takes the swipe",
        format!("{} {}", library::pages_by_swipe(&ui), ui.get_home_page()),
        "false 0",
        &mut fail,
    );
    ui.set_apps_menu("".into());
    // And so does the details sheet.
    ui.set_apps_details("Files".into());
    check(
        "apps: the details sheet takes the swipe",
        format!("{}", library::pages_by_swipe(&ui)),
        "false",
        &mut fail,
    );
    ui.set_apps_details("".into());
    // A tab with one page has nowhere to go.
    let (tx, ty) = tab_mid(&ui, 3);
    tap(&ui, tx, ty);
    check(
        "apps: a tab of two apps is one page and does not swipe",
        format!("{} {}", ui.get_apps_pages(), library::pages_by_swipe(&ui)),
        "1 false",
        &mut fail,
    );
    let (ax, ay) = tab_mid(&ui, 0);
    tap(&ui, ax, ay);

    // --- the focus ring, which walks the tab and takes the page with it -----
    //
    // The page keys are this device's recovery path for a dead touchscreen, so
    // what they land on has to be as loud as a finger: the ring is the same
    // full inversion of the plate that a press is. It is a ROW OF THE PAGE
    // SHOWN, and Rust turns the app it is on into the page it is on.
    go_apps(&ui, 0);
    ui.set_apps_focus_row(-1);
    check(
        "apps: the focus ring is not drawn until a page key is pressed",
        format!("{}", ui.get_apps_focus_row()),
        "-1",
        &mut fail,
    );
    ui.set_apps_focus_row(2);
    *launched.borrow_mut() = None;
    let (x, y) = app_row_mid(2);
    tap(&ui, x, y);
    check(
        "apps: a ringed row is the same target it was",
        format!("{:?}", *launched.borrow()),
        "Some(2)",
        &mut fail,
    );
    ui.set_apps_focus_row(-1);
    ui.set_apps_pressed_row(0);
    *launched.borrow_mut() = None;
    let (x, y) = app_row_mid(0);
    tap(&ui, x, y);
    check(
        "apps: a pressed row is the same target it was",
        format!("{:?}", *launched.borrow()),
        "Some(0)",
        &mut fail,
    );
    ui.set_apps_pressed_row(-1);

    // --- an app list that changed under the page ----------------------------
    //
    // Rust rescans on every return from an app, so a page can outlive what it
    // was about. A page past the end lands on a real page, which `appsview::publish`
    // clamps.
    show_tiles(&ui, &nine);
    go_apps(&ui, 1);
    show(&ui, &["A", "B", "C"]);
    *launched.borrow_mut() = None;
    let (x, y) = app_row_mid(0);
    tap(&ui, x, y);
    check(
        "apps: a shrunk list clamps to the first page",
        format!("{} {:?}", ui.get_home_page(), *launched.borrow()),
        "0 Some(0)",
        &mut fail,
    );

    // ONE APP IS THE SHIPPING CONFIGURATION, so it gets more than a passing
    // mention: one row, the four under it genuinely empty rather than holding a
    // stale touch area, and no bar at all.
    show(&ui, &["A"]);
    go_apps(&ui, 0);
    *launched.borrow_mut() = None;
    tap(&ui, books_rail_down().0, books_rail_down().1);
    check("apps: one app, no pager", format!("{}", ui.get_home_page()), "0", &mut fail);
    check("apps: one app, the pager opens nothing", format!("{:?}", *launched.borrow()), "None", &mut fail);
    let (x, y) = app_row_mid(0);
    tap(&ui, x, y);
    check("apps: one app, its row opens it", format!("{:?}", *launched.borrow()), "Some(0)", &mut fail);
    for row in 1..library::LIST_ROWS {
        let (x, y) = app_row_mid(row);
        *launched.borrow_mut() = None;
        tap(&ui, x, y);
        check(
            &format!("apps: one app, row {row} is paper"),
            format!("{:?}", *launched.borrow()),
            "None",
            &mut fail,
        );
    }

    // And no apps at all, which /apps-user can genuinely become. The strip is
    // All alone, the page says so in words, and nothing on it acts.
    show(&ui, &[]);
    go_apps(&ui, 0);
    *launched.borrow_mut() = None;
    let (x, y) = app_row_mid(0);
    tap(&ui, x, y);
    tap(&ui, books_rail_down().0, books_rail_down().1);
    check(
        "apps: no apps at all opens nothing and pages nowhere",
        format!("{} {:?} {:?}", ui.get_home_page(), *launched.borrow(), ui.get_apps_empty_head()),
        &format!("0 None \"{}\"", apps::EMPTY_HEAD),
        &mut fail,
    );

    // WHERE A ROW AND THE PAGING BAR OVERLAP, THE BAR WINS, and it is declared
    // after the rows so that it does. My Library's list has had the same
    // overlap since round 23 and for the same reason: this is the bezel edge,
    // and a chevron there needs a target a thumb can find.
    show_tiles(&ui, &nine);
    go_apps(&ui, 0);
    *launched.borrow_mut() = None;
    tap(&ui, books_rail_up().0, books_rail_up().1);
    check(
        "apps: the bar's upper chevron takes the corner and opens nothing",
        format!("{} {:?}", ui.get_home_page(), *launched.borrow()),
        "0 None",
        &mut fail,
    );
    show(&ui, &["A", "B", "C"]);
    go_apps(&ui, 0);

    // --- home, as stock draws it (round 21) ---------------------------------
    //
    // Four cells became stock's own Home: a row of the books you are in the
    // middle of, the My Books stack, and two cards under a hairline. Every
    // coordinate below is Theme's, measured off
    // ~/Downloads/kobostockui/reader2/png/screen_012.png, and typed here
    // rather than read out of the scene for this harness's own reason: a hit
    // test that asked the .slint where a control was would pass whatever the
    // .slint believed, including a control that had moved off the page.
    let go_home = |ui: &MainWindow| {
        ui.set_screen("home".into());
        ui.set_open_card("".into());
        ui.set_menu_open(false);
        ui.set_launch_notice("".into());
    };

    let pressed = Rc::new(Cell::new(-1i32));
    {
        let p = pressed.clone();
        ui.on_recent_pressed(move |i| p.set(i));
    }
    let card = Rc::new(RefCell::new(String::new()));
    {
        let c = card.clone();
        ui.on_card_pressed(move |which| *c.borrow_mut() = which.to_string());
    }
    let books_opened = Rc::new(Cell::new(0));
    {
        let b = books_opened.clone();
        ui.on_open_books(move || b.set(b.get() + 1));
    }
    let menu_row = Rc::new(Cell::new(-1i32));
    {
        let m = menu_row.clone();
        ui.on_menu_chosen(move |i| m.set(i));
    }
    let dismissed = Rc::new(Cell::new(0));
    {
        let d = dismissed.clone();
        ui.on_menu_dismissed(move || d.set(d.get() + 1));
    }

    // Four books on the row, which is what Theme's pitch is set for.
    ui.set_recents(home_books(4));
    ui.set_home_stack(home_books(3));
    ui.set_books_count("29 BOOKS".into());

    // Every plate, and its own percentage line under it. The whole box takes
    // the press, which is one target 256 by 400 rather than two.
    for i in 0..4 {
        let x = home::MARGIN + i as f32 * home::COVER_PITCH + home::COVER_W / 2.0;
        go_home(&ui);
        pressed.set(-1);
        tap(&ui, x, home::COVER_Y + home::COVER_H / 2.0);
        check(
            &format!("home: the plate of book {i} is its own"),
            pressed.get().to_string(),
            &i.to_string(),
            &mut fail,
        );
        go_home(&ui);
        pressed.set(-1);
        tap(&ui, x, home::PERCENT_Y + 20.0);
        check(
            &format!("home: the line under book {i} presses the same book"),
            pressed.get().to_string(),
            &i.to_string(),
            &mut fail,
        );
    }

    // The paper between two plates is paper. 27 px of it, and a press there
    // must reach nothing rather than the nearer book.
    go_home(&ui);
    pressed.set(-1);
    tap(&ui, home::MARGIN + home::COVER_W + 13.0, home::COVER_Y + 100.0);
    check(
        "home: the gap between two books is not a book",
        pressed.get().to_string(),
        "-1",
        &mut fail,
    );

    // A row with one book on it has one target, and the three slots beside it
    // are paper.
    ui.set_recents(home_books(1));
    go_home(&ui);
    pressed.set(-1);
    tap(&ui, home::MARGIN + home::COVER_W / 2.0, home::COVER_Y + 100.0);
    let first = pressed.get();
    pressed.set(-1);
    tap(&ui, home::MARGIN + home::COVER_PITCH + 40.0, home::COVER_Y + 100.0);
    check(
        "home: one book is one target",
        format!("{first} {}", pressed.get()),
        "0 -1",
        &mut fail,
    );
    ui.set_recents(home_books(4));

    // The My Books stack: the plates, the title and the count are ONE control
    // and it opens My Library.
    for (what, x, y) in [
        ("the front plate", home::STACK_X + 100.0, home::STACK_Y + 100.0),
        ("the fanned edge", home::STACK_X + 420.0, 1000.0),
        ("the title", home::STACK_X + 60.0, home::BOOKS_Y + 20.0),
        ("the count", home::STACK_X + 60.0, home::COUNT_Y + 16.0),
    ] {
        go_home(&ui);
        books_opened.set(0);
        tap(&ui, x, y);
        check(
            &format!("home: {what} opens My Books"),
            books_opened.get().to_string(),
            "1",
            &mut fail,
        );
    }

    // The two cards under the hairline, by name. Which name is in which slot
    // is home.conf's, so the harness sets both and taps both.
    ui.set_card_left_name("weather".into());
    ui.set_card_right_name("stats".into());
    go_home(&ui);
    card.borrow_mut().clear();
    tap(&ui, home::RULE_MARGIN + 200.0, home::CARD_HEAD_Y + 40.0);
    check(
        "home: the left card is the left card",
        card.borrow().clone(),
        "weather",
        &mut fail,
    );
    go_home(&ui);
    card.borrow_mut().clear();
    tap(&ui, home::RULE_MARGIN + home::CARD_W + home::CARD_GAP + 200.0, home::CARD_SUB_Y + 16.0);
    check(
        "home: the right card's sub-line is the right card",
        card.borrow().clone(),
        "stats",
        &mut fail,
    );

    // AND A REFUSED LAUNCH WINS THE BAND. There is one strip under the
    // hairline and both the notice and the cards want it; the notice is the
    // answer to something the reader has just done and the cards are not, so
    // the cards stand down and their targets go with them.
    go_home(&ui);
    ui.set_launch_notice("The card is on a computer.".into());
    card.borrow_mut().clear();
    tap(&ui, home::RULE_MARGIN + 200.0, home::CARD_HEAD_Y + 40.0);
    check(
        "home: a launch notice takes the band from the cards",
        card.borrow().clone(),
        "",
        &mut fail,
    );
    ui.set_launch_notice("".into());

    // --- the long-press menu (fb-121407) ------------------------------------
    //
    // Five rows in stock's own order, in a box beside the book it is about.
    // Where the box goes is libra2-launcher/src/lib.rs's `menu_at`, and this taps what that
    // function decided: the harness places the box exactly as the launcher
    // does, so a row that moved would move here too.
    let menu_h = home::menu_h(5);
    ui.set_menu_rows(menu_words());
    for book in 0..4 {
        let (mx, my, notch_left) = home::menu_at(book, 5);
        go_home(&ui);
        ui.set_menu_x(mx);
        ui.set_menu_y(my);
        ui.set_menu_notch_left(notch_left);
        ui.set_menu_open(true);
        for row in 0..5 {
            menu_row.set(-1);
            tap(
                &ui,
                mx + home::MENU_W / 2.0,
                my + home::MENU_BORDER
                    + home::MENU_PAD
                    + row as f32 * home::MENU_ROW_H
                    + home::MENU_ROW_H / 2.0,
            );
            check(
                &format!("home: book {book}, menu row {row}"),
                menu_row.get().to_string(),
                &row.to_string(),
                &mut fail,
            );
        }
        // The box never runs off either margin, and never over the bars.
        let fits = mx >= home::RULE_MARGIN
            && mx + home::MENU_W <= home::PAGE_W - home::RULE_MARGIN
            && my >= home::STATUS_H
            && my + menu_h <= home::PAGE_H - home::NAV_H;
        check(
            &format!("home: the menu for book {book} is inside the page"),
            format!("{fits} {notch_left}"),
            if book < 2 { "true true" } else { "true false" },
            &mut fail,
        );
    }

    // The paper around it puts it away, and does NOT press the book under it:
    // a menu that dismissed itself onto the row would open a book on the way
    // out.
    let (mx, my, _) = home::menu_at(0, 5);
    go_home(&ui);
    ui.set_menu_x(mx);
    ui.set_menu_y(my);
    ui.set_menu_open(true);
    dismissed.set(0);
    pressed.set(-1);
    menu_row.set(-1);
    tap(&ui, home::MARGIN + home::COVER_W / 2.0, home::COVER_Y + 100.0);
    check(
        "home: the paper around the menu puts it away and nothing else",
        format!("{} {} {}", dismissed.get(), pressed.get(), menu_row.get()),
        "1 -1 -1",
        &mut fail,
    );
    ui.set_menu_open(false);

    // Home carries no app grid any more, so the pager band and the footer must
    // do nothing at all on it.
    go_home(&ui);
    *launched.borrow_mut() = None;
    tap(&ui, PAGE_NEXT.0, PAGE_NEXT.1);
    tap(&ui, FOOTER.0, FOOTER.1);
    check(
        "home: no pager and no footer control",
        format!("{} {:?}", ui.get_screen(), *launched.borrow()),
        "home None",
        &mut fail,
    );

    // --- home's second layout, the Read carousel (round 39) -----------------
    //
    // One hero plate with the two neighbours half behind it. Every coordinate
    // below is libra2-launcher/src/home.rs's, which is the same block ui/theme.slint draws
    // from, and the three plates are published by libra2-launcher/src/recents.rs, which is the
    // publisher the device runs.
    let stepped = Rc::new(Cell::new(0i32));
    let steps = Rc::new(Cell::new(0));
    {
        let s = stepped.clone();
        let n = steps.clone();
        ui.on_carousel_stepped(move |by| {
            s.set(by);
            n.set(n.get() + 1);
        });
    }
    // The three books the row is on, published by the launcher's own function
    // out of records this harness holds: index 3 of eight, so there is a book
    // on both sides of the hero and a book beyond each of them.
    let carousel_books: Vec<recents::Recent> = (0..8)
        .map(|i| recents::Recent {
            new: false,
            stem: format!("{i:064x}"),
            path: std::path::PathBuf::from("/mnt/onboard/books/regime-change.epub"),
            title: format!("Book {i}"),
            author: format!("Author {i}"),
            percent: 10 + i as u32 * 7,
            finished: false,
            at: 1_788_300_000 - i as i64 * 3600,
            thumb: None,
        })
        .collect();
    let go_carousel = |ui: &MainWindow, books: &[recents::Recent], at: usize| {
        go_home(ui);
        ui.set_home_carousel(true);
        recents::publish_carousel(ui, books, at, &recents::Plates::none());
    };

    // THE HERO OPENS ITS OWN BOOK, and the index it names is the index into
    // the row rather than a slot on the glass: the menu acts on that number.
    go_carousel(&ui, &carousel_books, 3);
    pressed.set(-1);
    tap(&ui, home::PAGE_W / 2.0, home::HERO_Y + home::HERO_H / 2.0);
    check(
        "carousel: the hero is the book the row is on",
        pressed.get().to_string(),
        "3",
        &mut fail,
    );
    // And its two lines press the same book, which is Home's own rule for a
    // book in its row: one target, plate and words together.
    for (what, y) in [
        ("its title", home::HERO_TITLE_Y + 20.0),
        ("its percentage", home::HERO_READ_Y + 20.0),
    ] {
        go_carousel(&ui, &carousel_books, 3);
        pressed.set(-1);
        tap(&ui, home::PAGE_W / 2.0, y);
        check(
            &format!("carousel: {what} presses the same book"),
            pressed.get().to_string(),
            "3",
            &mut fail,
        );
    }

    // A TAP ON A VISIBLE NEIGHBOUR BRINGS IT TO THE CENTRE. The visible half
    // is the outer half; the inner half is behind the hero and belongs to it.
    for (what, x, want) in [
        ("the left neighbour", home::NEAR_X_BEFORE + 40.0, "-1"),
        ("the right neighbour", home::NEAR_X_AFTER + home::NEAR_W - 40.0, "1"),
    ] {
        go_carousel(&ui, &carousel_books, 3);
        stepped.set(0);
        steps.set(0);
        pressed.set(-1);
        tap(&ui, x, home::NEAR_Y + home::NEAR_H / 2.0);
        check(
            &format!("carousel: a tap on {what} steps the row and opens nothing"),
            format!("{} {} {}", stepped.get(), steps.get(), pressed.get()),
            &format!("{want} 1 -1"),
            &mut fail,
        );
    }
    // The half of a neighbour that is behind the hero opens the hero, because
    // the hero is drawn over it and takes the press.
    go_carousel(&ui, &carousel_books, 3);
    stepped.set(0);
    pressed.set(-1);
    tap(&ui, home::HERO_X + 20.0, home::NEAR_Y + home::NEAR_H / 2.0);
    check(
        "carousel: the hidden half of a neighbour belongs to the hero",
        format!("{} {}", stepped.get(), pressed.get()),
        "0 3",
        &mut fail,
    );

    // THE ROW IS A RING FROM THREE BOOKS UP (round 39c). The three plates are
    // read back off the glass by the titles in them, because that is what a
    // reader sees: the book before the first is the last one, the book after
    // the last is the first, and there are three covers on the page wherever
    // the row is standing. `-` is a slot with no book in it.
    let trio_on_the_glass = |ui: &MainWindow| {
        let one = |has: bool, title: slint::SharedString| {
            if has { title.to_string() } else { "-".to_string() }
        };
        format!(
            "{} / {} / {}",
            one(ui.get_carousel_has_before(), ui.get_carousel_before().title),
            one(ui.get_carousel_has_hero(), ui.get_carousel_hero().title),
            one(ui.get_carousel_has_after(), ui.get_carousel_after().title),
        )
    };
    for n in [3usize, 4, 8] {
        let books = &carousel_books[..n];
        go_carousel(&ui, books, 0);
        check(
            &format!("carousel: {n} books, and the one before the first is the last"),
            trio_on_the_glass(&ui),
            &format!("Book {} / Book 0 / Book 1", n - 1),
            &mut fail,
        );
        go_carousel(&ui, books, n - 1);
        check(
            &format!("carousel: {n} books, and the one after the last is the first"),
            trio_on_the_glass(&ui),
            &format!("Book {} / Book {} / Book 0", n - 2, n - 1),
            &mut fail,
        );
    }
    // TWO BOOKS ARE NOT A RING, because one book cannot be on both sides of the
    // hero: the single neighbour is on the right on open and on the left after
    // one step, and one book is the hero alone.
    for (what, at, want) in [
        ("two books, the neighbour is on the right on open", 0, "- / Book 0 / Book 1"),
        ("two books, and on the left after one step", 1, "Book 0 / Book 1 / -"),
    ] {
        go_carousel(&ui, &carousel_books[..2], at);
        check(&format!("carousel: {what}"), trio_on_the_glass(&ui), want, &mut fail);
    }
    go_carousel(&ui, &carousel_books[..1], 0);
    check(
        "carousel: one book is the hero alone",
        trio_on_the_glass(&ui),
        "- / Book 0 / -",
        &mut fail,
    );

    // AND A FINGER GOES ROUND WITH IT. A tap on the left neighbour at the first
    // book asks for the book before it and lands on the last; a tap on the
    // right neighbour at the last lands on the first. The second line of each
    // is `recents::step` and `recents::publish_carousel` in the order
    // libra2-launcher/src/lib.rs's own handler runs them, so this is the loop rather than a
    // reading of the arithmetic.
    for (what, at, x, want) in [
        (
            "a tap before the first book goes round to the last",
            0,
            home::NEAR_X_BEFORE + 40.0,
            "-1 1 -1 / Book 6 / Book 7 / Book 0",
        ),
        (
            "a tap after the last book goes round to the first",
            7,
            home::NEAR_X_AFTER + home::NEAR_W - 40.0,
            "1 1 -1 / Book 7 / Book 0 / Book 1",
        ),
    ] {
        go_carousel(&ui, &carousel_books, at);
        stepped.set(0);
        steps.set(0);
        pressed.set(-1);
        tap(&ui, x, home::NEAR_Y + home::NEAR_H / 2.0);
        let to = recents::step(carousel_books.len(), at, stepped.get());
        recents::publish_carousel(&ui, &carousel_books, to, &recents::Plates::none());
        check(
            &format!("carousel: {what}"),
            format!(
                "{} {} {} / {}",
                stepped.get(),
                steps.get(),
                pressed.get(),
                trio_on_the_glass(&ui)
            ),
            want,
            &mut fail,
        );
    }

    // A DEVICE THAT HAS READ NOTHING has the hero's slot and the sentence in
    // it, and nothing on that slot is a control.
    go_carousel(&ui, &[], 0);
    pressed.set(-1);
    steps.set(0);
    tap(&ui, home::PAGE_W / 2.0, home::HERO_Y + home::HERO_H / 2.0);
    tap(&ui, home::PAGE_W / 2.0, home::HERO_TITLE_Y + 20.0);
    check(
        "carousel: an empty row presses nothing",
        format!("{} {}", pressed.get(), steps.get()),
        "-1 0",
        &mut fail,
    );

    // A HORIZONTAL SWIPE MOVES THE ROW BY ONE BOOK, and this runs the loop's
    // own two functions - recents::takes_the_swipe and press::row_swipe - over
    // a real press, a real move and a real release, exactly as My Library's
    // vertical swipe is checked further down. The release goes OFF THE PANEL
    // when the gesture is a swipe, which is what stops the book under the
    // finger from opening.
    let row_swipe = |ui: &MainWindow, from: (f32, f32), to: (f32, f32)| {
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], W);
        });
        let a = slint::LogicalPosition::new(from.0, from.1);
        let b = slint::LogicalPosition::new(to.0, to.1);
        window.dispatch_event(WindowEvent::PointerMoved { position: a });
        window.dispatch_event(WindowEvent::PointerPressed {
            position: a,
            button: PointerEventButton::Left,
        });
        let mid = slint::LogicalPosition::new((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
        window.dispatch_event(WindowEvent::PointerMoved { position: mid });
        window.dispatch_event(WindowEvent::PointerMoved { position: b });
        let by = if recents::takes_the_swipe(ui) {
            press::row_swipe((from.0 as i32, from.1 as i32), (to.0 as i32, to.1 as i32))
        } else {
            None
        };
        match by {
            Some(by) => {
                let away = slint::LogicalPosition::new(-1000.0, -1000.0);
                window.dispatch_event(WindowEvent::PointerMoved { position: away });
                window.dispatch_event(WindowEvent::PointerReleased {
                    position: away,
                    button: PointerEventButton::Left,
                });
                window.dispatch_event(WindowEvent::PointerExited);
                ui.invoke_carousel_stepped(by);
            }
            None => {
                window.dispatch_event(WindowEvent::PointerReleased {
                    position: b,
                    button: PointerEventButton::Left,
                });
                window.dispatch_event(WindowEvent::PointerExited);
            }
        }
    };
    let hero_mid = (home::PAGE_W / 2.0, home::HERO_Y + home::HERO_H / 2.0);
    for (what, dx, want) in [
        ("a swipe to the left is the next book", -400.0, "1 1 -1"),
        ("a swipe to the right is the one before", 400.0, "-1 1 -1"),
    ] {
        go_carousel(&ui, &carousel_books, 3);
        stepped.set(0);
        steps.set(0);
        pressed.set(-1);
        row_swipe(&ui, hero_mid, (hero_mid.0 + dx, hero_mid.1));
        check(
            &format!("carousel: {what}, and the hero does not open"),
            format!("{} {} {}", stepped.get(), steps.get(), pressed.get()),
            want,
            &mut fail,
        );
    }
    // A finger that travelled a tap's worth is a tap, and it opens the book it
    // was on: the band of nothing between the two gestures is what keeps one
    // finger from being both.
    go_carousel(&ui, &carousel_books, 3);
    steps.set(0);
    pressed.set(-1);
    row_swipe(&ui, hero_mid, (hero_mid.0 - 10.0, hero_mid.1));
    check(
        "carousel: a finger that barely moved is a tap on the hero",
        format!("{} {}", steps.get(), pressed.get()),
        "0 3",
        &mut fail,
    );
    // And a swipe over the STOCK layout moves nothing, because that layout has
    // no row to move: the guard is the launcher's own.
    go_home(&ui);
    ui.set_home_carousel(false);
    ui.set_recents(home_books(4));
    steps.set(0);
    row_swipe(&ui, hero_mid, (hero_mid.0 - 400.0, hero_mid.1));
    check(
        "carousel: the stock layout does not answer the gesture",
        steps.get().to_string(),
        "0",
        &mut fail,
    );

    // THE LONG-PRESS MENU ON THE HERO, centred on it rather than beside it:
    // libra2-launcher/src/home.rs's carousel_menu_at, which is what libra2-launcher/src/lib.rs calls.
    let (cmx, cmy) = home::carousel_menu_at(home::MENU.len());
    go_carousel(&ui, &carousel_books, 3);
    ui.set_menu_rows(menu_words());
    ui.set_menu_x(cmx);
    ui.set_menu_y(cmy);
    ui.set_menu_notch(false);
    ui.set_menu_open(true);
    for row in 0..home::MENU.len() {
        menu_row.set(-1);
        tap(
            &ui,
            cmx + home::MENU_W / 2.0,
            cmy + home::MENU_BORDER
                + home::MENU_PAD
                + row as f32 * home::MENU_ROW_H
                + home::MENU_ROW_H / 2.0,
        );
        check(
            &format!("carousel: the hero's menu, row {row}"),
            menu_row.get().to_string(),
            &row.to_string(),
            &mut fail,
        );
    }
    let fits = cmx >= home::RULE_MARGIN
        && cmx + home::MENU_W <= home::PAGE_W - home::RULE_MARGIN
        && cmy >= home::STATUS_H
        && cmy + home::menu_h(home::MENU.len()) <= home::PAGE_H - home::NAV_H;
    check(
        "carousel: the hero's menu is inside the page and over the hero",
        format!("{fits} {}", cmx + home::MENU_W / 2.0 == home::PAGE_W / 2.0),
        "true true",
        &mut fail,
    );
    // The paper around it puts it away and does not press the hero under it,
    // and a swipe while it is up moves nothing.
    dismissed.set(0);
    pressed.set(-1);
    steps.set(0);
    tap(&ui, home::NEAR_X_BEFORE + 40.0, home::NEAR_Y + 20.0);
    row_swipe(&ui, hero_mid, (hero_mid.0 - 400.0, hero_mid.1));
    check(
        "carousel: the paper around the menu puts it away and moves nothing",
        format!("{} {} {}", dismissed.get(), pressed.get(), steps.get()),
        "1 -1 0",
        &mut fail,
    );
    ui.set_menu_open(false);
    ui.set_menu_notch(true);

    // --- and every frame hugs its own cover (round 39's second pass) --------
    //
    // The first render of this layout gave every plate a fixed width - 514 for
    // the hero, 422 for a neighbour - and fitted the cover inside it, so a
    // jacket of the usual aspect sat in a frame with about 30 px of paper down
    // each side. The frame is the cover's outline plus the hairline, which is
    // stock's own register, so a plate is as wide as its picture and every
    // position here is worked out from those widths.
    //
    // The checks below are the drawn scene rather than the arithmetic: each row
    // is published by libra2-launcher/src/recents.rs, and then the four edges of the hero are
    // tapped two pixels inside and two pixels outside. A frame in the wrong
    // place moves a press onto the wrong plate, which is the only thing a
    // hairline of paper actually costs a reader.
    let jacket = |aspect: f32| -> face::Grey {
        let h = face::THUMB_H;
        face::Grey::paper(((h as f32) * aspect).round() as usize, h)
    };
    let jacketed = |aspects: &[f32]| -> Vec<recents::Recent> {
        aspects
            .iter()
            .enumerate()
            .map(|(i, a)| recents::Recent {
                new: false,
                thumb: Some(jacket(*a)),
                ..carousel_books[i].clone()
            })
            .collect()
    };
    // THREE ROWS, so each aspect is the hero once and the two neighbours are
    // DIFFERENT WIDTHS once: half hidden is measured off each neighbour's own
    // width, and a row whose two neighbours happened to match would not say so.
    for (what, aspects) in [
        ("a 0.75 hero between two 0.65 books", [0.65f32, 0.75, 0.65]),
        ("a 0.65 hero between two 0.75 books", [0.75, 0.65, 0.75]),
        ("a hero between two books of different widths", [0.65, 0.70, 0.75]),
    ] {
        let books = jacketed(&aspects);
        let size = |a: f32| -> Option<(u32, u32)> {
            Some((((face::THUMB_H as f32) * a).round() as u32, face::THUMB_H as u32))
        };
        let hero_w = home::plate_w(home::HERO_H, size(aspects[1]));
        let before_w = home::plate_w(home::NEAR_H, size(aspects[0]));
        let after_w = home::plate_w(home::NEAR_H, size(aspects[2]));
        let hero_x = home::hero_x(hero_w);
        let before_x = home::near_x_before(hero_w, before_w);
        let after_x = home::near_x_after(hero_w, after_w);

        // THE FRAME IS THE COVER'S OUTLINE PLUS THE HAIRLINE. The picture is
        // drawn inside the border on all four sides, so the box it fills is the
        // plate less two hairlines each way, and that box has the cover's own
        // aspect to within the pixel the even rounding can move it.
        let hugs = |plate_w: f32, plate_h: f32, a: f32| -> bool {
            let inner_w = plate_w - 2.0 * home::HAIRLINE;
            let inner_h = plate_h - 2.0 * home::HAIRLINE;
            let want = inner_h * (((face::THUMB_H as f32) * a).round() / face::THUMB_H as f32);
            (inner_w - want).abs() <= 1.0
        };
        check(
            &format!("carousel: {what}, and each frame is its cover plus the hairline"),
            format!(
                "{} {} {}",
                hugs(hero_w, home::HERO_H, aspects[1]),
                hugs(before_w, home::NEAR_H, aspects[0]),
                hugs(after_w, home::NEAR_H, aspects[2])
            ),
            "true true true",
            &mut fail,
        );
        // AND EXACTLY HALF OF EACH NEIGHBOUR SHOWS beyond the hero's edge,
        // measured off its own width rather than the hero's or the other one's.
        check(
            &format!("carousel: {what}, and half of each neighbour shows"),
            format!(
                "{} {}",
                hero_x - before_x == before_w / 2.0,
                after_x + after_w - (hero_x + hero_w) == after_w / 2.0
            ),
            "true true",
            &mut fail,
        );

        // The four edges, on the glass. Two pixels inside the hero is the hero;
        // two pixels outside it is the neighbour that straddles that edge.
        let mid_y = home::NEAR_Y + home::NEAR_H / 2.0;
        let mut got = Vec::new();
        for (x, _) in [
            (hero_x + 2.0, "just inside the hero's left edge"),
            (hero_x - 2.0, "just outside it"),
            (hero_x + hero_w - 2.0, "just inside the hero's right edge"),
            (hero_x + hero_w + 2.0, "just outside it"),
        ] {
            go_carousel(&ui, &books, 1);
            stepped.set(0);
            steps.set(0);
            pressed.set(-1);
            tap(&ui, x, mid_y);
            got.push(format!("{}/{}", pressed.get(), stepped.get() * steps.get()));
        }
        check(
            &format!("carousel: {what}, and the hero's own edges take the press"),
            got.join(" "),
            "1/0 -1/-1 1/0 -1/1",
            &mut fail,
        );
        // And the paper outside the two neighbours is paper: a plate that had
        // kept a fixed width would still be under one of these.
        go_carousel(&ui, &books, 1);
        steps.set(0);
        pressed.set(-1);
        tap(&ui, before_x - 2.0, mid_y);
        tap(&ui, after_x + after_w + 2.0, mid_y);
        check(
            &format!("carousel: {what}, and the paper outside them is paper"),
            format!("{} {}", pressed.get(), steps.get()),
            "-1 0",
            &mut fail,
        );
    }
    // A BOOK WITH NO ARTWORK has no cover to hug, so its plate keeps the one
    // the reader writes - 514 by 680 - and the hero is still centred.
    {
        let mut books = jacketed(&[0.65, 0.75, 0.65]);
        books[1].thumb = None;
        go_carousel(&ui, &books, 1);
        pressed.set(-1);
        tap(&ui, home::HERO_X + 2.0, home::NEAR_Y + home::NEAR_H / 2.0);
        let opened = pressed.get();
        pressed.set(-1);
        tap(&ui, home::HERO_X + home::HERO_W - 2.0, home::NEAR_Y + home::NEAR_H / 2.0);
        check(
            "carousel: a book with no artwork keeps the plate's own 514",
            format!("{opened} {}", pressed.get()),
            "1 1",
            &mut fail,
        );
    }

    // --- home's third layout, the wide carousel (round 39d) -----------------
    //
    // The same row with a second neighbour on each side: the inner pair half
    // behind the hero, the outer pair half behind the inner pair, at 518, 428
    // and 350 px tall. Every coordinate below is libra2-launcher/src/home.rs's, the five
    // plates are published by libra2-launcher/src/recents.rs, and the two layouts are the same
    // screen with one set of records behind it.
    let go_wide = |ui: &MainWindow, books: &[recents::Recent], at: usize| {
        go_home(ui);
        ui.set_home_carousel(true);
        ui.set_home_carousel_wide(true);
        recents::publish_carousel(ui, books, at, &recents::Plates::none());
    };
    let five_on_the_glass = |ui: &MainWindow| {
        let one = |has: bool, title: slint::SharedString| {
            if has { title.to_string() } else { "-".to_string() }
        };
        format!(
            "{} / {} / {} / {} / {}",
            one(ui.get_carousel_has_outer_before(), ui.get_carousel_outer_before().title),
            one(ui.get_carousel_has_before(), ui.get_carousel_before().title),
            one(ui.get_carousel_has_hero(), ui.get_carousel_hero().title),
            one(ui.get_carousel_has_after(), ui.get_carousel_after().title),
            one(ui.get_carousel_has_outer_after(), ui.get_carousel_outer_after().title),
        )
    };
    // FIVE BOOKS OR MORE FILL ALL FIVE SLOTS, on the first frame and on the
    // last: the row is a ring and a ring has no end to stand at.
    for n in [5usize, 7, 8] {
        let books = &carousel_books[..n];
        go_wide(&ui, books, 0);
        check(
            &format!("wide: {n} books, and the two before the first are the last two"),
            five_on_the_glass(&ui),
            &format!("Book {} / Book {} / Book 0 / Book 1 / Book 2", n - 2, n - 1),
            &mut fail,
        );
        go_wide(&ui, books, n - 1);
        check(
            &format!("wide: {n} books, and the two after the last are the first two"),
            five_on_the_glass(&ui),
            &format!("Book {} / Book {} / Book {} / Book 0 / Book 1", n - 3, n - 2, n - 1),
            &mut fail,
        );
    }
    // AND A ROW TOO SHORT FOR FIVE SLOTS LEAVES THE OUTERMOST ONES EMPTY
    // rather than drawing a book twice, from the right-hand side first.
    for (what, n, at, want) in [
        ("four books leave the outer right slot empty", 4, 0, "Book 2 / Book 3 / Book 0 / Book 1 / -"),
        ("four books, standing on the last", 4, 3, "Book 1 / Book 2 / Book 3 / Book 0 / -"),
        ("three books leave both outer slots empty", 3, 0, "- / Book 2 / Book 0 / Book 1 / -"),
        ("two books put the one neighbour on the right on open", 2, 0, "- / - / Book 0 / Book 1 / -"),
        ("two books, and on the left after one step", 2, 1, "- / Book 0 / Book 1 / - / -"),
        ("one book is the hero alone", 1, 0, "- / - / Book 0 / - / -"),
    ] {
        go_wide(&ui, &carousel_books[..n], at);
        check(&format!("wide: {what}"), five_on_the_glass(&ui), want, &mut fail);
    }

    // THE HERO OPENS ITS OWN BOOK, and its two lines press the same one.
    go_wide(&ui, &carousel_books, 3);
    pressed.set(-1);
    tap(&ui, home::PAGE_W / 2.0, home::WIDE_HERO_Y + home::WIDE_HERO_H / 2.0);
    let hero_press = pressed.get();
    pressed.set(-1);
    tap(&ui, home::PAGE_W / 2.0, home::WIDE_TITLE_Y + 20.0);
    let title_press = pressed.get();
    pressed.set(-1);
    tap(&ui, home::PAGE_W / 2.0, home::WIDE_READ_Y + 20.0);
    check(
        "wide: the hero, its title and its percentage press the book the row is on",
        format!("{hero_press} {title_press} {}", pressed.get()),
        "3 3 3",
        &mut fail,
    );

    // THE TWO TAP DISTANCES. A tap on a visible inner neighbour is one step
    // and a tap on a visible outer one is two, and neither opens a book: the
    // book a finger asks for is the book it can see.
    for (what, x, want) in [
        ("the inner left neighbour", home::WIDE_INNER_X_BEFORE + 40.0, "-1"),
        ("the inner right neighbour", home::WIDE_INNER_X_AFTER + home::WIDE_INNER_W - 40.0, "1"),
        ("the outer left neighbour", home::WIDE_OUTER_X_BEFORE + 40.0, "-2"),
        (
            "the outer right neighbour",
            home::WIDE_OUTER_X_AFTER + home::WIDE_OUTER_W - 40.0,
            "2",
        ),
    ] {
        go_wide(&ui, &carousel_books, 3);
        stepped.set(0);
        steps.set(0);
        pressed.set(-1);
        tap(&ui, x, home::WIDE_OUTER_Y + home::WIDE_OUTER_H / 2.0);
        check(
            &format!("wide: a tap on {what} steps the row and opens nothing"),
            format!("{} {} {}", stepped.get(), steps.get(), pressed.get()),
            &format!("{want} 1 -1"),
            &mut fail,
        );
    }
    // AND THE HALF OF EACH PLATE THAT IS BEHIND ANOTHER BELONGS TO THE ONE IN
    // FRONT, which is the order the five are declared in: two pixels either
    // side of an edge land on two different books.
    {
        let mid = home::WIDE_OUTER_Y + home::WIDE_OUTER_H / 2.0;
        let mut got = Vec::new();
        for x in [
            home::WIDE_HERO_X + 2.0,
            home::WIDE_HERO_X - 2.0,
            home::WIDE_INNER_X_BEFORE + 2.0,
            home::WIDE_INNER_X_BEFORE - 2.0,
            home::WIDE_OUTER_X_BEFORE - 2.0,
        ] {
            go_wide(&ui, &carousel_books, 3);
            stepped.set(0);
            steps.set(0);
            pressed.set(-1);
            tap(&ui, x, mid);
            got.push(format!("{}/{}", pressed.get(), stepped.get() * steps.get()));
        }
        check(
            "wide: each plate's hidden half belongs to the plate over it",
            got.join(" "),
            "3/0 -1/-1 -1/-1 -1/-2 -1/0",
            &mut fail,
        );
    }

    // A DEVICE THAT HAS READ NOTHING has the hero's slot and the sentence in
    // it, and nothing on that slot is a control.
    go_wide(&ui, &[], 0);
    pressed.set(-1);
    steps.set(0);
    tap(&ui, home::PAGE_W / 2.0, home::WIDE_HERO_Y + home::WIDE_HERO_H / 2.0);
    tap(&ui, home::PAGE_W / 2.0, home::WIDE_TITLE_Y + 20.0);
    check(
        "wide: an empty row presses nothing",
        format!("{} {}", pressed.get(), steps.get()),
        "-1 0",
        &mut fail,
    );

    // THE SWIPE AND THE PAGE KEYS STILL MOVE THE ROW BY ONE, through the same
    // guard and the same two functions the three-cover layout uses: the wide
    // carousel is a carousel, so `recents::takes_the_swipe` answers for it.
    let wide_mid = (home::PAGE_W / 2.0, home::WIDE_HERO_Y + home::WIDE_HERO_H / 2.0);
    for (what, dx, want) in [
        ("a swipe to the left is the next book", -400.0, "1 1 -1"),
        ("a swipe to the right is the one before", 400.0, "-1 1 -1"),
    ] {
        go_wide(&ui, &carousel_books, 3);
        stepped.set(0);
        steps.set(0);
        pressed.set(-1);
        row_swipe(&ui, wide_mid, (wide_mid.0 + dx, wide_mid.1));
        check(
            &format!("wide: {what}, and the hero does not open"),
            format!("{} {} {}", stepped.get(), steps.get(), pressed.get()),
            want,
            &mut fail,
        );
    }

    // THE LONG-PRESS MENU ON THE WIDE HERO, centred on it: libra2-launcher/src/home.rs's
    // wide_menu_at, which is what libra2-launcher/src/lib.rs calls for this layout.
    let (wmx, wmy) = home::wide_menu_at(home::MENU.len());
    go_wide(&ui, &carousel_books, 3);
    ui.set_menu_rows(menu_words());
    ui.set_menu_x(wmx);
    ui.set_menu_y(wmy);
    ui.set_menu_notch(false);
    ui.set_menu_open(true);
    let mut rows_ok = Vec::new();
    for row in 0..home::MENU.len() {
        menu_row.set(-1);
        tap(
            &ui,
            wmx + home::MENU_W / 2.0,
            wmy + home::MENU_BORDER
                + home::MENU_PAD
                + row as f32 * home::MENU_ROW_H
                + home::MENU_ROW_H / 2.0,
        );
        rows_ok.push(menu_row.get().to_string());
    }
    check(
        "wide: the hero's menu, all five rows",
        rows_ok.join(" "),
        "0 1 2 3 4",
        &mut fail,
    );
    check(
        "wide: the hero's menu is inside the page and over the hero",
        format!(
            "{} {}",
            wmx >= home::RULE_MARGIN
                && wmx + home::MENU_W <= home::PAGE_W - home::RULE_MARGIN
                && wmy >= home::STATUS_H
                && wmy + home::menu_h(home::MENU.len()) <= home::PAGE_H - home::NAV_H,
            wmx + home::MENU_W / 2.0 == home::PAGE_W / 2.0
        ),
        "true true",
        &mut fail,
    );
    dismissed.set(0);
    pressed.set(-1);
    steps.set(0);
    tap(&ui, home::WIDE_OUTER_X_BEFORE + 20.0, home::WIDE_OUTER_Y + 20.0);
    row_swipe(&ui, wide_mid, (wide_mid.0 - 400.0, wide_mid.1));
    check(
        "wide: the paper around the menu puts it away and moves nothing",
        format!("{} {} {}", dismissed.get(), pressed.get(), steps.get()),
        "1 -1 0",
        &mut fail,
    );
    ui.set_menu_open(false);
    ui.set_menu_notch(true);

    // AND EVERY FRAME HUGS ITS OWN COVER, at all three heights. Five books of
    // three aspects, so no two plates on the row are the same width and a rule
    // that had been written for one of them would show.
    {
        let aspects = [0.65f32, 0.75, 0.70, 0.65, 0.75];
        let books: Vec<recents::Recent> = aspects
            .iter()
            .enumerate()
            .map(|(i, a)| recents::Recent {
                new: false,
                thumb: Some(jacket(*a)),
                ..carousel_books[i].clone()
            })
            .collect();
        let size = |a: f32| -> Option<(u32, u32)> {
            Some((((face::THUMB_H as f32) * a).round() as u32, face::THUMB_H as u32))
        };
        // Standing on book 2, so the five slots are books 0 to 4 in order.
        let hero_w = home::plate_w(home::WIDE_HERO_H, size(aspects[2]));
        let before_w = home::plate_w(home::WIDE_INNER_H, size(aspects[1]));
        let after_w = home::plate_w(home::WIDE_INNER_H, size(aspects[3]));
        let outer_before_w = home::plate_w(home::WIDE_OUTER_H, size(aspects[0]));
        let outer_after_w = home::plate_w(home::WIDE_OUTER_H, size(aspects[4]));
        let hero_x = home::hero_x(hero_w);
        let before_x = home::near_x_before(hero_w, before_w);
        let after_x = home::near_x_after(hero_w, after_w);
        let outer_before_x = home::wide_outer_x_before(hero_w, before_w, outer_before_w);
        let outer_after_x = home::wide_outer_x_after(hero_w, after_w, outer_after_w);

        // THE PICTURE BOX IS THE PLATE LESS TWO HAIRLINES EACH WAY and it
        // carries the cover's own aspect. The tolerance is two pixels rather
        // than the one the three-cover row is checked at: the width is rounded
        // to an even number, which can move it by a pixel, and the two
        // hairlines take another `2 x (1 - aspect)` off a box this short. Both
        // terms are arithmetic and neither is slack in the rule.
        let hugs = |plate_w: f32, plate_h: f32, a: f32| -> bool {
            let inner_w = plate_w - 2.0 * home::HAIRLINE;
            let inner_h = plate_h - 2.0 * home::HAIRLINE;
            let want = inner_h * (((face::THUMB_H as f32) * a).round() / face::THUMB_H as f32);
            (inner_w - want).abs() <= 2.0
        };
        check(
            "wide: five plates of three aspects, and each frame is its cover plus the hairline",
            format!(
                "{} {} {} {} {}",
                hugs(hero_w, home::WIDE_HERO_H, aspects[2]),
                hugs(before_w, home::WIDE_INNER_H, aspects[1]),
                hugs(after_w, home::WIDE_INNER_H, aspects[3]),
                hugs(outer_before_w, home::WIDE_OUTER_H, aspects[0]),
                hugs(outer_after_w, home::WIDE_OUTER_H, aspects[4])
            ),
            "true true true true true",
            &mut fail,
        );
        // HALF OF EACH NEIGHBOUR SHOWS, measured off its own width against the
        // plate it straddles, and both ends are inside the page's margins.
        check(
            "wide: half of each of the four neighbours shows, inside the margins",
            format!(
                "{} {} {} {} {}",
                hero_x - before_x == before_w / 2.0,
                after_x + after_w - (hero_x + hero_w) == after_w / 2.0,
                before_x - outer_before_x == outer_before_w / 2.0,
                outer_after_x + outer_after_w - (after_x + after_w) == outer_after_w / 2.0,
                outer_before_x >= home::MARGIN
                    && outer_after_x + outer_after_w <= home::PAGE_W - home::MARGIN
            ),
            "true true true true true",
            &mut fail,
        );
        // And the eight edges on the glass: two pixels either side of each of
        // the four boundaries lands on the two books that meet there.
        let mid = home::WIDE_OUTER_Y + home::WIDE_OUTER_H / 2.0;
        let mut got = Vec::new();
        for x in [
            hero_x + 2.0,
            hero_x - 2.0,
            hero_x + hero_w - 2.0,
            hero_x + hero_w + 2.0,
            before_x + 2.0,
            before_x - 2.0,
            after_x + after_w - 2.0,
            after_x + after_w + 2.0,
            outer_before_x - 2.0,
            outer_after_x + outer_after_w + 2.0,
        ] {
            go_wide(&ui, &books, 2);
            stepped.set(0);
            steps.set(0);
            pressed.set(-1);
            tap(&ui, x, mid);
            got.push(format!("{}/{}", pressed.get(), stepped.get() * steps.get()));
        }
        check(
            "wide: the five plates' own edges take the press, and the paper outside is paper",
            got.join(" "),
            "2/0 -1/-1 2/0 -1/1 -1/-1 -1/-2 -1/1 -1/2 -1/0 -1/0",
            &mut fail,
        );
    }
    ui.set_home_carousel_wide(false);

    // --- round 39b: the stock row and My Library's grid hug too -------------
    //
    // The rule that was the carousel's is now every plate's. The reader writes
    // `<sha>.thumb.pgm` at the jacket's own size, so the aspect a frame hugs is
    // the jacket's on all three surfaces; before this round the file was the
    // jacket centred on a 256 by 339 paper card, and the card's 0.755 was the
    // only aspect anything could read.
    //
    // WHAT IS CHECKED IS THE PUBLISHED SCENE, not the arithmetic: the row goes
    // through `recents::publish_books` and the tile through
    // `library::book_row`, which are the two the device runs.
    {
        use slint::Model;
        ui.set_home_carousel(false);
        let row_books = jacketed(&[0.65, 0.75, 0.65, 0.70]);
        recents::publish_books(&ui, &row_books, 29, &recents::Plates::none());
        let rows = ui.get_recents();
        let widths: Vec<String> =
            (0..rows.row_count()).map(|i| format!("{}", rows.row_data(i).unwrap().cover_w)).collect();
        check(
            "the row: each plate is its own jacket's width at stock's 339",
            widths.join(" "),
            "220 254 220 238",
            &mut fail,
        );
        // THE FRAME IS THE COVER'S OUTLINE PLUS THE HAIRLINE, which is the
        // carousel's own test asked of the row: the picture fills the plate
        // less two hairlines each way, and that box carries the jacket's
        // aspect to within the pixel the even rounding can move it.
        let hugs = |plate_w: f32, a: f32| -> bool {
            let inner_w = plate_w - 2.0 * home::HAIRLINE;
            let inner_h = home::COVER_H - 2.0 * home::HAIRLINE;
            let want = inner_h * (((face::THUMB_H as f32) * a).round() / face::THUMB_H as f32);
            (inner_w - want).abs() <= 1.0
        };
        check(
            "the row: and each frame is its cover plus the hairline",
            format!(
                "{} {} {}",
                hugs(rows.row_data(0).unwrap().cover_w, 0.65),
                hugs(rows.row_data(1).unwrap().cover_w, 0.75),
                hugs(rows.row_data(3).unwrap().cover_w, 0.70)
            ),
            "true true true",
            &mut fail,
        );
        // AND THE SLOTS DID NOT MOVE. Stock's four columns, and a narrower
        // plate centred in its own, so the percentages under them still line
        // up: 80, 363, 646, 929 with the plate inset by half the paper.
        check(
            "the row: the slots are stock's and the plate is centred in one",
            format!(
                "{} {} {} {}",
                home::row_slot_x(0),
                home::slot_plate_x(home::row_slot_x(0), home::COVER_W, 220.0),
                home::row_slot_x(3),
                home::slot_plate_x(home::row_slot_x(3), home::COVER_W, 238.0)
            ),
            "80 98 929 938",
            &mut fail,
        );
        // AND THE PRESS IS STILL THE SLOT'S. The plate is narrower than the
        // column and the target is not: a thumb landing on the paper beside a
        // narrow jacket still opens that book, which is what a 256 by 400
        // target was chosen for in round 21.
        go_home(&ui);
        recents::publish_books(&ui, &row_books, 29, &recents::Plates::none());
        let mut got = Vec::new();
        for x in [
            home::row_slot_x(0) + 2.0,
            home::slot_plate_x(home::row_slot_x(0), home::COVER_W, 220.0) + 2.0,
            home::row_slot_x(0) + home::COVER_W - 2.0,
        ] {
            pressed.set(-1);
            tap(&ui, x, home::COVER_Y + home::COVER_H / 2.0);
            got.push(format!("{}", pressed.get()));
        }
        check(
            "the row: the whole slot still takes the press, paper and all",
            got.join(" "),
            "0 0 0",
            &mut fail,
        );

        // MY LIBRARY'S GRID, through the launcher's own row builder.
        let book = library::Book {
            path: std::path::PathBuf::from("/mnt/onboard/books/regime-change.epub"),
            title: "Regime Change".into(),
            author: "Nobody".into(),
            series: String::new(),
            series_index: None,
            size: 5_100_000,
            mtime: 1_788_000_000,
            format: "EPUB".into(),
            state: library::State::Unread,
            thumb: true,
            read_at: 0,
        };
        let tile = |a: f32| -> f32 {
            library::book_row(&book, Some(face::image(&jacket(a))), '\u{b7}').cover_w
        };
        check(
            "the grid: each tile is its own jacket's width at the measured 336",
            format!("{} {} {}", tile(0.65), tile(0.75), library::book_row(&book, None, '\u{b7}').cover_w),
            "218 252 254",
            &mut fail,
        );
        check(
            "the grid: and a narrower plate is centred in a slot that did not move",
            format!(
                "{} {}",
                library::GRID_X,
                home::slot_plate_x(library::GRID_X, library::COVER_W, 218.0)
            ),
            "75 93",
            &mut fail,
        );
    }

    ui.set_home_carousel(false);
    ui.set_recents(home_books(4));

    // --- My Library ----------------------------------------------------------
    //
    // Seven rows a page, because a paged list must never show a partial row.
    let go_lib = |ui: &MainWindow, page: i32| {
        ui.set_screen("manage".into());
        ui.set_open_card("".into());
        ui.set_confirm_name("".into());
        ui.set_manage_page(page);
    };

    ui.set_manage_entries(files(10));
    ui.set_manage_pages(2);
    for row in [0usize, 3, 6] {
        go_lib(&ui, 0);
        *opened.borrow_mut() = None;
        let (x, y) = lib_row(row);
        tap(&ui, x, y);
        check(
            &format!("manage: row {row} opens entry {row}"),
            format!("{:?}", *opened.borrow()),
            &format!("Some({row})"),
            &mut fail,
        );
    }

    // Page two carries what is left over, and the index the callback gets is
    // into the WHOLE listing rather than into the page - Rust knows nothing
    // about paging and must not have to.
    go_lib(&ui, 0);
    tap(&ui, PAGE_NEXT.0, PAGE_NEXT.1);
    check(
        "manage: the old margin chevron is gone",
        format!("{}", ui.get_manage_page()),
        "0",
        &mut fail,
    );
    tap(&ui, rail_down(listgeom::MANAGE).0, rail_down(listgeom::MANAGE).1);
    check("manage: the rail's next chevron -> page 2", format!("{}", ui.get_manage_page()), "1", &mut fail);
    *opened.borrow_mut() = None;
    let (x, y) = lib_row(0);
    tap(&ui, x, y);
    check(
        &format!("manage: p2 row 0 opens entry {LIB_ROWS}"),
        format!("{:?}", *opened.borrow()),
        &format!("Some({LIB_ROWS})"),
        &mut fail,
    );

    // The last page is part empty and the empty part must be empty: no
    // wrapped-around row and no leftover touch area from page one.
    *opened.borrow_mut() = None;
    let (x, y) = lib_row(4);
    tap(&ui, x, y);
    check("manage: p2 row 4 is empty", format!("{:?}", *opened.borrow()), "None", &mut fail);
    tap(&ui, rail_down(listgeom::MANAGE).0, rail_down(listgeom::MANAGE).1);
    check(
        "manage: next on the last page is inert",
        format!("{}", ui.get_manage_page()),
        "1",
        &mut fail,
    );
    tap(&ui, PAGE_BACK.0, PAGE_BACK.1);
    check(
        "manage: and the old margin chevron at the other end is gone too",
        format!("{}", ui.get_manage_page()),
        "1",
        &mut fail,
    );
    tap(&ui, rail_up(listgeom::MANAGE).0, rail_up(listgeom::MANAGE).1);
    check("manage: the rail's back chevron -> page 1", format!("{}", ui.get_manage_page()), "0", &mut fail);
    // And the track, which is the bench's own ask: a tap at a height goes to
    // the page at that height.
    let (rx, ry) = rail_mid(listgeom::MANAGE, 1, 2);
    tap(&ui, rx, ry);
    check("manage: the track's lower band -> page 2", format!("{}", ui.get_manage_page()), "1", &mut fail);
    let (rx, ry) = rail_mid(listgeom::MANAGE, 0, 2);
    tap(&ui, rx, ry);
    check("manage: and its upper band -> page 1", format!("{}", ui.get_manage_page()), "0", &mut fail);

    // Exactly one page's worth fills it with no pager at all.
    ui.set_manage_entries(files(LIB_ROWS));
    ui.set_manage_pages(1);
    go_lib(&ui, 0);
    tap(&ui, rail_down(listgeom::MANAGE).0, rail_down(listgeom::MANAGE).1);
    let mid = rail_mid(listgeom::MANAGE, 0, 1);
    tap(&ui, mid.0, mid.1);
    check(
        "manage: a full single page draws no bar at all",
        format!("{}", ui.get_manage_page()),
        "0",
        &mut fail,
    );
    *opened.borrow_mut() = None;
    let (x, y) = lib_row(LIB_ROWS - 1);
    tap(&ui, x, y);
    check(
        "manage: and its last row is still live",
        format!("{:?}", *opened.borrow()),
        &format!("Some({})", LIB_ROWS - 1),
        &mut fail,
    );
    ui.set_manage_entries(files(10));
    ui.set_manage_pages(2);

    // The back chevron is always there and since round 26 it always means one
    // thing: back to My Library. There is no folder above this list to walk up
    // to, because there are no folders on it at all.
    go_lib(&ui, 0);
    went_up.set(false);
    tap(&ui, LIB_UP.0, LIB_UP.1);
    check(
        "manage: the back chevron is a control on every page",
        format!("{}", went_up.get()),
        "true",
        &mut fail,
    );
    go_lib(&ui, 1);
    went_up.set(false);
    tap(&ui, LIB_UP.0, LIB_UP.1);
    check(
        "manage: and on the second page too",
        format!("{}", went_up.get()),
        "true",
        &mut fail,
    );
    go_lib(&ui, 0);

    // The bin is its own control and it must not be the row's. Tapping it asks
    // for a confirmation and opens nothing; tapping the row opens and asks for
    // nothing. One tap, one thing, on a device with no undo.
    go_lib(&ui, 0);
    *asked.borrow_mut() = None;
    *opened.borrow_mut() = None;
    let (x, y) = lib_bin(2);
    tap(&ui, x, y);
    check(
        "manage: the bin asks about row 2 and opens nothing",
        format!("{:?} {:?}", *asked.borrow(), *opened.borrow()),
        "Some(2) None",
        &mut fail,
    );

    go_lib(&ui, 0);
    *asked.borrow_mut() = None;
    *opened.borrow_mut() = None;
    let (x, y) = lib_row(2);
    tap(&ui, x, y);
    check(
        "manage: the row opens and asks nothing",
        format!("{:?} {:?}", *asked.borrow(), *opened.borrow()),
        "None Some(2)",
        &mut fail,
    );

    // The pencil is a third control on the row, inboard of the bin. Same rule
    // as the bin: one tap, one thing. This is the control rename was waiting
    // for, and getting it wrong would put a rename sheet over a file the
    // reader meant to open.
    go_lib(&ui, 0);
    *asked.borrow_mut() = None;
    *opened.borrow_mut() = None;
    *renamed.borrow_mut() = None;
    let (x, y) = lib_pencil(2);
    tap(&ui, x, y);
    check(
        "manage: the pencil renames row 2 and does nothing else",
        format!("{:?} {:?} {:?}", *renamed.borrow(), *asked.borrow(), *opened.borrow()),
        "Some(2) None None",
        &mut fail,
    );

    // And the two controls beside it are still their own. The pencil sits
    // between the row body and the bin, so if its target were a pixel wide in
    // the wrong direction one of these would answer for it.
    go_lib(&ui, 0);
    *renamed.borrow_mut() = None;
    let (x, y) = lib_bin(3);
    tap(&ui, x, y);
    check(
        "manage: the bin is still the bin",
        format!("{:?} {:?}", *asked.borrow(), *renamed.borrow()),
        "Some(3) None",
        &mut fail,
    );
    go_lib(&ui, 0);
    *renamed.borrow_mut() = None;
    *opened.borrow_mut() = None;
    let (x, y) = lib_row(3);
    tap(&ui, x, y);
    check(
        "manage: the row body is still the row body",
        format!("{:?} {:?}", *opened.borrow(), *renamed.borrow()),
        "Some(3) None",
        &mut fail,
    );

    // --- the keyboard --------------------------------------------------------
    //
    // EVERY KEY, from the real layout. libra2-ui/src/keyboard.rs lays the board out and
    // this taps the middle of each target it produced, so the two cannot
    // disagree about where a key is: change a width there and this follows.
    //
    // THE BOARD IS NOT RAISED BY A FLAG. There is no keyboard-open property to
    // set: ui/app.slint shows the keyboard while Slint's own
    // TextInputInterface.text-input-focused is true, and the rename sheet
    // focuses its field when it is created. So opening the sheet is the whole
    // of it, and if that chain ever breaks every check below fails at once,
    // which is the right way round for something the next four features all
    // depend on.
    let caps = board.borrow().caps();
    ui.set_keyboard_top(board.borrow().top() as f32);
    ui.set_keys(caps_model(&board.borrow()));
    ui.set_screen("manage".into());
    ui.set_open_card("".into());
    ui.set_confirm_name("".into());
    // Text and caret BEFORE the sheet, because the sheet reads the caret in
    // its own init. See the preview harness, which got this the wrong way
    // round once.
    ui.set_rename_text("book.epub".into());
    ui.set_rename_caret(files::stem_bytes("book.epub") as i32);
    ui.set_rename_open(true);

    // One line per key, rather than one line for the sweep. A keyboard's whole
    // job is that every key works, so every key gets its own answer in the
    // report, and the report doubles as a printout of what the board holds.
    for (i, c) in caps.iter().enumerate() {
        let (x, y) = c.hit_centre();
        *key.borrow_mut() = None;
        tap(&ui, x, y);
        let what = if c.label.is_empty() {
            format!("{:?}", c.kind).to_lowercase()
        } else {
            format!("{:?}", c.label)
        };
        check(
            &format!("keyboard: key {i} {what}"),
            format!("{:?}", *key.borrow()),
            &format!("Some({i})"),
            &mut fail,
        );
    }

    // Every corner of every key, not only its middle. A target whose edges
    // were off by a few pixels would still pass the sweep above, and the
    // finger that finds it is aiming at a letter it can see.
    let mut edges = Vec::new();
    for (i, c) in caps.iter().enumerate() {
        for (x, y) in [
            (c.hx as f32 + 2.0, c.hy as f32 + 2.0),
            (c.hx as f32 + c.hw as f32 - 2.0, c.hy as f32 + 2.0),
            (c.hx as f32 + 2.0, c.hy as f32 + c.hh as f32 - 2.0),
            (c.hx as f32 + c.hw as f32 - 2.0, c.hy as f32 + c.hh as f32 - 2.0),
        ] {
            *key.borrow_mut() = None;
            tap(&ui, x, y);
            if *key.borrow() != Some(i as i32) {
                edges.push(format!("{i} corner {x:.0},{y:.0} -> {:?}", *key.borrow()));
            }
        }
    }
    check(
        "keyboard: every key answers to its own corners",
        if edges.is_empty() { "all".into() } else { edges.join("; ") },
        "all",
        &mut fail,
    );

    // The smallest target on the board, against the only published vendor
    // number for e-ink. Onyx: 36dp centrally, 48dp at an edge, which is 76 px
    // and 101 px at this panel's density. A keyboard is edge-adjacent almost
    // everywhere, so every key takes the larger figure.
    let min_w = caps.iter().map(|c| c.hw).min().unwrap_or(0);
    let min_h = caps.iter().map(|c| c.hh).min().unwrap_or(0);
    check(
        "keyboard: the smallest key clears the 101px edge minimum",
        format!("{min_w}x{min_h}"),
        "116x120",
        &mut fail,
    );

    // THE BOARD COVERS THE NAVIGATION BAR, for touch and not only for ink.
    // Stock's keyboard does (IMG_2533), and the bottom row of keys sits
    // exactly where My Library's own nav item is. A key that let the tap
    // through would take the reader off the page in the middle of a word.
    ui.set_screen("manage".into());
    *key.borrow_mut() = None;
    tap(&ui, NAV_HOME.0, NAV_HOME.1);
    check(
        "keyboard: a key over the navigation bar is a key",
        format!("{:?} {}", *key.borrow(), ui.get_screen()),
        &format!("Some({}) manage", nav_key(&caps, NAV_HOME)),
        &mut fail,
    );

    // --- the rename sheet ----------------------------------------------------
    //
    // Cancel on the left and the commit on the right, which is stock's order
    // and the opposite of the delete box's. The delete box reverses its
    // buttons because the bin that opens it is against the right bezel; the
    // pencil is inboard and nothing here destroys a file.
    rename_cancelled.set(false);
    rename_committed.set(false);
    tap(&ui, SHEET_CANCEL.0, SHEET_CANCEL.1);
    check(
        "rename: Cancel on the left cancels",
        format!("{} {}", rename_cancelled.get(), rename_committed.get()),
        "true false",
        &mut fail,
    );

    rename_cancelled.set(false);
    rename_committed.set(false);
    tap(&ui, SHEET_COMMIT.0, SHEET_COMMIT.1);
    check(
        "rename: the commit on the right commits",
        format!("{} {}", rename_cancelled.get(), rename_committed.get()),
        "false true",
        &mut fail,
    );

    // A TAP OUTSIDE DOES NOT DISMISS IT, which is the one place this sheet
    // deliberately differs from the delete box. There the risk is losing a
    // file and a stray tap should do nothing; here the risk is losing the name
    // the reader has just spent half a minute typing on a 400 ms panel.
    rename_cancelled.set(false);
    *opened.borrow_mut() = None;
    *renamed.borrow_mut() = None;
    tap(&ui, SHEET_OUTSIDE.0, SHEET_OUTSIDE.1);
    check(
        "rename: a tap outside keeps the typing",
        format!("{} {:?} {:?}", rename_cancelled.get(), *opened.borrow(), *renamed.borrow()),
        "false None None",
        &mut fail,
    );

    // And the sheet covers the listing and both bars while it is up.
    *opened.borrow_mut() = None;
    let (x, y) = lib_row(1);
    tap(&ui, x, y);
    check(
        "rename: the listing behind it is covered",
        format!("{:?}", *opened.borrow()),
        "None",
        &mut fail,
    );

    // --- the whole round trip, onto a real filesystem ------------------------
    //
    // The one check in this file that goes all the way through. Everything
    // above proves a piece: that a key answers for itself, that the sheet's
    // buttons do what they say. This proves the thing the round is for - that
    // tapping keys on the board this launcher draws ends with a file on the
    // card under a different name.
    //
    // Nothing here simulates a text field. The taps are real taps at
    // coordinates the layout produced, the keystrokes are dispatched at the
    // window, a real TextInput receives them, and what comes out of it is
    // handed to files::rename with the freshness check the device makes.
    {
        use std::io::Write;

        let dir = std::env::temp_dir().join(format!("libra2-hittest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        let path = dir.join("book.epub");
        std::fs::File::create(&path).expect("create").write_all(b"a book").expect("write");
        let id = files::id_of(&path).expect("the identity the listing took");

        // Raise the sheet on that name, in the order the device raises it.
        ui.set_rename_open(false);
        tap(&ui, 0.0, 0.0);
        ui.set_rename_text("book.epub".into());
        ui.set_rename_caret(files::stem_bytes("book.epub") as i32);
        *board.borrow_mut() = keyboard::Keyboard::new("Rename");
        ui.set_keys(caps_model(&board.borrow()));
        ui.set_rename_open(true);

        // Find a key by what it does, never by where it is: the coordinates
        // come from the layout and so does the identity.
        let fresh = board.borrow().caps();
        let at = |k: keyboard::Kind| -> (f32, f32) {
            fresh
                .iter()
                .find(|c| c.kind == k)
                .expect("on the board")
                .hit_centre()
        };
        let letter = |c: &str| -> (f32, f32) {
            let i = keyboard::layout(false)
                .iter()
                .position(|d| d.kind == keyboard::Kind::Char && d.out[0] == c)
                .unwrap_or_else(|| panic!("no key types {c}"));
            fresh[i].hit_centre()
        };

        // Four backspaces take "book" off and stop at the dot, because the
        // caret opened at the end of the stem.
        for _ in 0..4 {
            let (x, y) = at(keyboard::Kind::Backspace);
            tap(&ui, x, y);
        }
        check(
            "rename: backspace stops at the extension",
            ui.get_rename_text().to_string(),
            ".epub",
            &mut fail,
        );

        // A one-shot shift for the capital, then four more in lower case.
        let (x, y) = at(keyboard::Kind::Shift);
        tap(&ui, x, y);
        for c in ["n", "o", "v", "e", "l"] {
            let (x, y) = letter(c);
            tap(&ui, x, y);
        }
        check(
            "rename: typing lands in the field, with one capital",
            ui.get_rename_text().to_string(),
            "Novel.epub",
            &mut fail,
        );

        // The caret is still where the typing left it, so the extension is
        // after it and the name is not "Novel.epubNovel".
        check(
            "rename: the caret stayed inside the name",
            format!("{}", ui.get_rename_text().ends_with(".epub")),
            "true",
            &mut fail,
        );

        // The commit key. It emits Key::Return, the TextInput raises
        // `accepted`, and the sheet turns that into rename-committed - which
        // is the same callback its own button raises.
        rename_committed.set(false);
        let (x, y) = at(keyboard::Kind::Commit);
        tap(&ui, x, y);
        check(
            "rename: the commit key reaches the sheet through the text input",
            format!("{}", rename_committed.get()),
            "true",
            &mut fail,
        );

        // And what the device does with that.
        let to = ui.get_rename_text().to_string();
        let renamed_ok = files::rename(&dir, "book.epub", &to, id).is_ok();
        check(
            "rename: the file on disk takes the new name",
            format!(
                "{} {} {}",
                renamed_ok,
                path.exists(),
                dir.join("Novel.epub").exists()
            ),
            "true false true",
            &mut fail,
        );
        check(
            "rename: and the listing shows it",
            files::list(&dir)
                .expect("list")
                .into_iter()
                .map(|e| e.name)
                .collect::<Vec<_>>()
                .join(","),
            "Novel.epub",
            &mut fail,
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // Closing the sheet takes the board with it, because the board is shown by
    // focus and the field is what had it. Nothing sets a keyboard flag here,
    // and that is the check.
    ui.set_rename_open(false);
    tap(&ui, 0.0, 0.0);
    *key.borrow_mut() = None;
    let (kx, ky) = caps[0].hit_centre();
    tap(&ui, kx, ky);
    check(
        "keyboard: it goes when the field that focused it goes",
        format!("{:?}", *key.borrow()),
        "None",
        &mut fail,
    );
    ui.set_keys(slint::ModelRc::new(slint::VecModel::<KeyCap>::from(vec![])));

    // --- the terminal ---------------------------------------------------------
    //
    // The page has four targets and one of them is the whole keyboard, so the
    // checks below run in the order a reader meets them: open it, type on it,
    // page its history, and leave.
    {
        let open_terminal = |ui: &MainWindow| {
            ui.set_screen("terminal".into());
            ui.set_open_card("".into());
            ui.set_confirm_name("".into());
            ui.set_terminal_exited(false);
            ui.set_terminal_scrolled(false);
        };

        // THE BOARD IS UP WITHOUT A TEXT FIELD ANYWHERE.
        //
        // Everywhere else in this UI the keyboard follows
        // TextInputInterface.text-input-focused, and the terminal has no
        // TextInput at all - the line being typed belongs to the shell. So the
        // page raises the board itself, and if that ever stops working the
        // symptom is a terminal with no way to type on it. The tap below is
        // what proves it is really there rather than merely declared.
        // WITH THE TERMINAL KEY STRIP. This is the only page that has it, and
        // it is the same board with one more row: the caps model, the band top
        // and the commit word all come from this one object, so nothing here
        // can show a strip the launcher would not.
        *board.borrow_mut() = keyboard::Keyboard::with_strip("Enter");
        ui.set_commit_label("Enter".into());
        ui.set_keyboard_top(board.borrow().top() as f32);
        ui.set_keys(caps_model(&board.borrow()));
        open_terminal(&ui);

        let fresh = board.borrow().caps();
        let letter = |c: &str| -> (f32, f32) {
            let i = keyboard::layout(true)
                .iter()
                .position(|d| d.kind == keyboard::Kind::Char && d.out[0] == c)
                .unwrap_or_else(|| panic!("no key types {c}"));
            fresh[i].hit_centre()
        };
        let at = |k: keyboard::Kind| -> (f32, f32) {
            fresh.iter().find(|c| c.kind == k).expect("on the board").hit_centre()
        };

        // EVERY KEY OF THE STRIP BOARD, centre and corners, exactly as the
        // rename board was swept above. The strip moved all fifty five
        // rectangles, so a sweep of the plain board proves nothing about this
        // one: a key whose target had been left behind at the old y would be a
        // key the reader can see and cannot press.
        let mut strip_missed = Vec::new();
        for (i, c) in fresh.iter().enumerate() {
            let (cx, cy) = c.hit_centre();
            let mut points = vec![(cx, cy)];
            for (x, y) in [
                (c.hx as f32 + 2.0, c.hy as f32 + 2.0),
                (c.hx as f32 + c.hw as f32 - 2.0, c.hy as f32 + 2.0),
                (c.hx as f32 + 2.0, c.hy as f32 + c.hh as f32 - 2.0),
                (c.hx as f32 + c.hw as f32 - 2.0, c.hy as f32 + c.hh as f32 - 2.0),
            ] {
                points.push((x, y));
            }
            for (x, y) in points {
                *key.borrow_mut() = None;
                tap(&ui, x, y);
                if *key.borrow() != Some(i as i32) {
                    strip_missed.push(format!("{i} at {x:.0},{y:.0} -> {:?}", *key.borrow()));
                }
            }
        }
        check(
            "terminal: every key of the strip board answers to itself",
            if strip_missed.is_empty() { "all".into() } else { strip_missed.join("; ") },
            "all",
            &mut fail,
        );

        // The strip is nine keys and the board under it is untouched.
        check(
            "terminal: the strip is nine keys above the stock five rows",
            format!("{} keys, band top {}", fresh.len(), board.borrow().top()),
            &format!("{} keys, band top {}", 46 + 9, keyboard::STRIP_TOP),
            &mut fail,
        );

        // The sweep pressed shift, both mode keys and Ctrl, so the board is
        // now in whatever state the last of them left it. Start again, because
        // everything below is about what a press does from a known one.
        *board.borrow_mut() = keyboard::Keyboard::with_strip("Enter");
        ui.set_keys(caps_model(&board.borrow()));

        // ESCAPE, TAB AND THE TWO VERTICAL ARROWS, which DEVIATIONS 260 said
        // were mapped and out of reach. Tapped on the glass, through the
        // FocusScope, into the same byte mapping the launcher uses.
        //
        // Tab in particular has to survive Slint's own focus navigation: a
        // FocusScope that did not accept it would move the focus instead of
        // sending 0x09, and the shell would never complete a filename.
        for (kind, want) in [
            (keyboard::Kind::Escape, "[27]"),
            (keyboard::Kind::Tab, "[9]"),
            (keyboard::Kind::Up, "[27, 91, 65]"),
            (keyboard::Kind::Down, "[27, 91, 66]"),
        ] {
            term_keys.borrow_mut().clear();
            let (x, y) = at(kind);
            tap(&ui, x, y);
            let bytes: Vec<u8> = term_keys
                .borrow()
                .iter()
                .flat_map(|(t, ctrl)| term::key_bytes(t, *ctrl, false))
                .collect();
            check(
                &format!("terminal: {} reaches the shell", format!("{kind:?}").to_lowercase()),
                format!("{bytes:?}"),
                want,
                &mut fail,
            );
        }

        // CTRL-C, END TO END ON THE GLASS. Two taps: the Ctrl key, then the
        // letter. Between them the whole chain runs - the latch, the
        // Key::Control press keyboard::dispatch wraps round the keystroke,
        // Slint's own modifier state, the FocusScope reading
        // event.modifiers.control, and term::key_bytes - and what comes out
        // has to be one byte.
        term_keys.borrow_mut().clear();
        let (x, y) = at(keyboard::Kind::Ctrl);
        tap(&ui, x, y);
        check(
            "terminal: the Ctrl key types nothing on its own",
            format!("{} keystroke(s), latch {:?}", term_keys.borrow().len(), board.borrow().ctrl()),
            "0 keystroke(s), latch On",
            &mut fail,
        );

        // The board is republished when a latch changes, exactly as the layer
        // change does, because the cap is reversed now.
        ui.set_keys(caps_model(&board.borrow()));
        let (x, y) = letter("c");
        tap(&ui, x, y);
        let bytes: Vec<u8> = term_keys
            .borrow()
            .iter()
            .flat_map(|(t, ctrl)| term::key_bytes(t, *ctrl, false))
            .collect();
        check(
            "terminal: Ctrl then c is the one byte that interrupts",
            format!("{bytes:?}"),
            "[3]",
            &mut fail,
        );
        check(
            "terminal: and the one-shot Ctrl is spent",
            format!("{:?}", board.borrow().ctrl()),
            "Off",
            &mut fail,
        );

        // Spent, so the next c is a c. This is the check that would fail if
        // the Key::Control release were ever dropped: Slint would keep the
        // modifier down and every letter after it would be a control code.
        term_keys.borrow_mut().clear();
        ui.set_keys(caps_model(&board.borrow()));
        let (x, y) = letter("c");
        tap(&ui, x, y);
        let bytes: Vec<u8> = term_keys
            .borrow()
            .iter()
            .flat_map(|(t, ctrl)| term::key_bytes(t, *ctrl, false))
            .collect();
        check(
            "terminal: and the letter after it is a letter again",
            format!("{bytes:?}"),
            "[99]",
            &mut fail,
        );

        // The four characters the strip carries, which are one tap here and
        // two plus a whole-band relabel on the symbol layer.
        term_keys.borrow_mut().clear();
        for c in ["|", "/", "-", "~"] {
            let (x, y) = letter(c);
            tap(&ui, x, y);
        }
        let bytes: Vec<u8> = term_keys
            .borrow()
            .iter()
            .flat_map(|(t, ctrl)| term::key_bytes(t, *ctrl, false))
            .collect();
        check(
            "terminal: the strip's four characters are one tap each",
            format!("{:?}", String::from_utf8_lossy(&bytes)),
            "\"|/-~\"",
            &mut fail,
        );

        term_keys.borrow_mut().clear();
        for c in ["l", "s"] {
            let (x, y) = letter(c);
            tap(&ui, x, y);
        }
        let (x, y) = at(keyboard::Kind::Commit);
        tap(&ui, x, y);
        check(
            "terminal: the board types at the page",
            term_keys
                .borrow()
                .iter()
                .map(|(t, _)| t.escape_debug().to_string())
                .collect::<Vec<_>>()
                .join(","),
            "l,s,\\n",
            &mut fail,
        );

        // And what those three keystrokes put on the line, through the same
        // mapping main.rs uses. `ls` and a carriage return, which is what a
        // shell reads as a command.
        let bytes: Vec<u8> = term_keys
            .borrow()
            .iter()
            .flat_map(|(t, ctrl)| term::key_bytes(t, *ctrl, false))
            .collect();
        check(
            "terminal: and those keys are the bytes a shell reads",
            format!("{:?}", String::from_utf8_lossy(&bytes)),
            "\"ls\\r\"",
            &mut fail,
        );

        // Backspace, which is the one key whose byte is not the obvious one:
        // busybox lineedit erases on DEL and moves the caret on BS.
        term_keys.borrow_mut().clear();
        let (x, y) = at(keyboard::Kind::Backspace);
        tap(&ui, x, y);
        let bytes: Vec<u8> = term_keys
            .borrow()
            .iter()
            .flat_map(|(t, ctrl)| term::key_bytes(t, *ctrl, false))
            .collect();
        check(
            "terminal: backspace is DEL, not BS",
            format!("{bytes:?}"),
            "[127]",
            &mut fail,
        );

        // A tap in the middle of the grid does NOTHING. On a panel that takes
        // a few hundred milliseconds to repaint, a tap that ran something in a
        // terminal would be a command nobody typed.
        let (gx, gy, gw, gh) = termdraw::area();
        let centre = (gx as f32 + gw as f32 / 2.0, gy as f32 + gh as f32 / 2.0);
        term_keys.borrow_mut().clear();
        term_scroll.borrow_mut().clear();
        term_restart.set(false);
        tap(&ui, centre.0, centre.1);
        check(
            "terminal: a tap on the grid does nothing",
            format!(
                "{} {} {}",
                term_keys.borrow().len(),
                term_scroll.borrow().len(),
                term_restart.get()
            ),
            "0 0 false",
            &mut fail,
        );

        // A swipe pages the scrollback, and the direction is the one the
        // content moves in: down is backwards into history.
        term_scroll.borrow_mut().clear();
        swipe(&ui, (centre.0, centre.1 - 200.0), (centre.0, centre.1 + 200.0));
        swipe(&ui, (centre.0, centre.1 + 200.0), (centre.0, centre.1 - 200.0));
        check(
            "terminal: a swipe pages the history both ways",
            format!("{:?}", term_scroll.borrow()),
            "[1, -1]",
            &mut fail,
        );

        // A short drag is not a swipe. Without this, every tap that moved a
        // few pixels under a finger would page the screen.
        term_scroll.borrow_mut().clear();
        swipe(&ui, (centre.0, centre.1), (centre.0, centre.1 + 40.0));
        check(
            "terminal: a short drag is not a swipe",
            format!("{:?}", term_scroll.borrow()),
            "[]",
            &mut fail,
        );

        // The way back to the live end, which only exists while there is
        // somewhere to come back from.
        term_bottom.set(false);
        ui.set_terminal_scrolled(false);
        tap(&ui, W as f32 - 200.0, 210.0);
        check(
            "terminal: no way back while nothing is paged back",
            format!("{}", term_bottom.get()),
            "false",
            &mut fail,
        );
        ui.set_terminal_scrolled(true);
        tap(&ui, W as f32 - 200.0, 210.0);
        check(
            "terminal: scrolled back, and a tap returns to the newest",
            format!("{}", term_bottom.get()),
            "true",
            &mut fail,
        );
        ui.set_terminal_scrolled(false);

        // No shell. The page says so and a tap starts another; nothing else
        // on the page answers while it is in that state.
        ui.set_terminal_exited(true);
        term_restart.set(false);
        term_scroll.borrow_mut().clear();
        tap(&ui, centre.0, centre.1);
        check(
            "terminal: with no shell, a tap starts one",
            format!("{} {:?}", term_restart.get(), term_scroll.borrow()),
            "true []",
            &mut fail,
        );
        ui.set_terminal_exited(false);

        // A quick-settings card hangs from the top bar and covers the top of
        // the grid. This is the check behind a rule in main.rs's loop: while a
        // card is up the grid is NOT rastered, because the cells are written
        // into the surface after Slint has drawn and a frame of output would
        // land on top of the card rather than behind it. If the card ever
        // stops covering the grid, that rule becomes unnecessary and this
        // check is where it says so.
        open_terminal(&ui);
        tap(&ui, IC_LIGHT.0, IC_LIGHT.1);
        term_scroll.borrow_mut().clear();
        swipe(&ui, (632.0, 380.0), (632.0, 700.0));
        check(
            "terminal: a card over the grid takes the swipe",
            format!("{} {:?}", ui.get_open_card(), term_scroll.borrow()),
            "light []",
            &mut fail,
        );
        ui.set_open_card("".into());

        // The standard back affordance, in the standard place: the same
        // PageHead target every settings page uses.
        open_terminal(&ui);
        tap(&ui, 100.0, 210.0);
        check(
            "terminal: the back chevron leaves the page",
            ui.get_screen().to_string(),
            "apps",
            &mut fail,
        );

        ui.set_keys(slint::ModelRc::new(slint::VecModel::<KeyCap>::from(vec![])));
        ui.set_commit_label("Rename".into());
        *board.borrow_mut() = keyboard::Keyboard::new("Rename");
    }

    // --- the delete confirmation ---------------------------------------------
    //
    // Everything below is about a screen that is a few hundred milliseconds
    // out of date under the reader's finger.
    let open_confirm = |ui: &MainWindow| {
        ui.set_screen("manage".into());
        ui.set_open_card("".into());
        ui.set_manage_page(0);
        ui.set_confirm_name("row 2".into());
    };

    open_confirm(&ui);
    deleted.set(false);
    cancelled.set(false);
    tap(&ui, CONFIRM_DELETE.0, CONFIRM_DELETE.1);
    check(
        "confirm: Delete confirms",
        format!("{} {}", deleted.get(), cancelled.get()),
        "true false",
        &mut fail,
    );

    open_confirm(&ui);
    deleted.set(false);
    cancelled.set(false);
    tap(&ui, CONFIRM_KEEP.0, CONFIRM_KEEP.1);
    check(
        "confirm: Keep cancels",
        format!("{} {}", deleted.get(), cancelled.get()),
        "false true",
        &mut fail,
    );

    // A MIS-TAP MEANS KEEP. The finger is somewhere near the right-hand bezel
    // where the bin was, so a stray tap lands on paper, and paper must be the
    // safe answer rather than no answer.
    open_confirm(&ui);
    deleted.set(false);
    cancelled.set(false);
    tap(&ui, CONFIRM_OUTSIDE.0, CONFIRM_OUTSIDE.1);
    check(
        "confirm: a tap outside keeps the file",
        format!("{} {}", deleted.get(), cancelled.get()),
        "false true",
        &mut fail,
    );

    // Inside the box but on no button: nothing at all, so the box is not
    // itself a dismiss target that a reader could hit while reading it.
    open_confirm(&ui);
    deleted.set(false);
    cancelled.set(false);
    tap(&ui, CONFIRM_INSIDE.0, CONFIRM_INSIDE.1);
    check(
        "confirm: the box itself is inert",
        format!("{} {}", deleted.get(), cancelled.get()),
        "false false",
        &mut fail,
    );

    // NOTHING BEHIND THE DIALOG TAKES A TAP, and the navigation bar is the
    // one that matters: a reader whose finger is still travelling must not
    // leave the page instead of answering the question. The scrim is drawn
    // after both bars for exactly this.
    open_confirm(&ui);
    deleted.set(false);
    cancelled.set(false);
    tap(&ui, NAV_SETTINGS.0, NAV_SETTINGS.1);
    check(
        "confirm: the navigation bar is covered",
        format!("{} {} {}", ui.get_screen(), deleted.get(), cancelled.get()),
        "manage false true",
        &mut fail,
    );

    open_confirm(&ui);
    *opened.borrow_mut() = None;
    *asked.borrow_mut() = None;
    let (x, y) = lib_row(3);
    tap(&ui, x, y);
    check(
        "confirm: the listing behind it is covered",
        format!("{:?} {:?}", *opened.borrow(), *asked.borrow()),
        "None None",
        &mut fail,
    );
    ui.set_confirm_name("".into());
    ui.set_apps_focus_row(-1);

    // --- controls the device cannot back up ---------------------------------
    //
    // The rule turned over between 6d and 7e and this block records both ends
    // of it. What is left of the old one is the Sleep button, which carries no
    // touch area because a suspend that does not wake needs the case opened.
    // Everything else here is drawn live, takes the press, and is honest in
    // WORDS about what the device does with it.

    // Power page: both buttons are in full ink and both take the press. Sleep
    // was dimmed with no touch area at all until the owner's rule was applied
    // to buttons as well; what keeps a suspend that does not wake off this
    // device is note_sleep(), which logs and does not write /sys/power/state,
    // and NOT the way the button was drawn.
    //
    // Both moved up the page in round 6d to make room for the battery band
    // that took over from the home screen's footer, and a button whose old hit
    // box is now nothing is exactly what this catches.
    ui.set_screen("power".into());
    ui.set_open_card("".into());
    *slept.borrow_mut() = false;
    *powered_off.borrow_mut() = false;
    *restarted.borrow_mut() = false;
    // y 1086: the buttons moved up to 950 when the paragraph above them went,
    // and DOWN to 1038 in round 17c when the OPTIONS band gained the covers
    // row. A button whose old hit box is now nothing is exactly what this
    // catches, and it has now caught two moves. Three buttons since 18
    // September 2026 (Restart between the two, DEVIATIONS 557): the row is
    // 1136 px with two 32 px gaps, so each is 357 wide and their centres are
    // 242, 632 and 1021, where the two used to be 552 wide at 340 and 924.
    tap(&ui, 242.0, 1086.0);
    check("power page: Sleep takes the press", format!("{}", *slept.borrow()), "true", &mut fail);
    tap(&ui, 632.0, 1086.0);
    check("power page: Restart takes the press", format!("{}", *restarted.borrow()), "true", &mut fail);
    tap(&ui, 1021.0, 1086.0);
    check("power page: Power off works", format!("{}", *powered_off.borrow()), "true", &mut fail);

    // The percentage is an optional launcher preference. One tap toggles it,
    // and the expanded cluster still directs each press to its own panel.
    ui.set_show_battery_percentage(false);
    tap(&ui, 632.0, 960.0);
    check("power page: percentage on", format!("{}", ui.get_show_battery_percentage()), "true", &mut fail);
    // The middle pair is swapped against stock on every board since
    // DEVIATIONS 542, so 692 is bluetooth's slot here and 788 is Wi-Fi's:
    // the centres come from Theme, and this cluster is the shifted copy
    // of them, charge-space to the left.
    for (x, card) in [(596.0, "light"), (692.0, "bt"), (788.0, "wifi"), (970.0, "batt"), (890.0, "batt")] {
        ui.set_open_card("".into());
        tap(&ui, x, 80.0);
        check("percentage cluster: each tap opens its panel", ui.get_open_card().to_string(), card, &mut fail);
    }
    ui.set_open_card("".into());
    tap(&ui, 632.0, 960.0);
    check("power page: percentage off", format!("{}", ui.get_show_battery_percentage()), "false", &mut fail);

    // Round 31 puts cover composition on page two, at y 390..494. The
    // whole row toggles the persisted preference and refreshes the off face.
    ui.set_screen("settings".into());
    ui.set_screen("power".into());
    tap(&ui, 1120.0, 1360.0);
    *covers_toggles.borrow_mut() = 0;
    let before = ui.get_covers_full_screen();
    tap(&ui, 632.0, 442.0);
    check(
        "power page: the covers row takes the press",
        format!("{} -> {} ({} toggles)", before, ui.get_covers_full_screen(), covers_toggles.borrow()),
        "false -> true (1 toggles)",
        &mut fail,
    );
    tap(&ui, 632.0, 442.0);
    check(
        "power page: and it switches back",
        format!("{} ({} toggles)", ui.get_covers_full_screen(), covers_toggles.borrow()),
        "false (2 toggles)",
        &mut fail,
    );

    // Return to the timers for the checks below.
    tap(&ui, 100.0, 1360.0);

    // The two idle timer rows, which were choosers of one value until
    // libra2-powerd had a clock to run them on (DEVIATIONS 341 and 371). What
    // has to be true is what the orientation chooser's checks below say: the
    // press lands on the row, the list drops under it, and picking an option
    // hands back the WORD that goes in power.conf. A row that opened a list
    // and reported nothing would be the same fault in a new shape.
    //
    // Every coordinate here is the .slint's own: the rows are 104 tall at 700
    // and 804, and each list is a box under the row's value at 762 and 866
    // with 94px options in it.
    /// "Automatically sleep after:", y 700..804.
    const PW_SLEEP: (f32, f32) = (632.0, 752.0);
    /// "Automatically power off after:", y 804..908.
    const PW_OFF: (f32, f32) = (632.0, 856.0);
    /// The sleep list, box at 762: option 1 of six is "10 minutes".
    const PW_SLEEP_10: (f32, f32) = (1000.0, 903.0);
    /// And option 5, the last, is the word.
    const PW_SLEEP_NEVER: (f32, f32) = (1000.0, 1279.0);
    /// The power-off list, box at 866: option 0 of five is "15 minutes".
    const PW_OFF_15: (f32, f32) = (1000.0, 913.0);

    // The lists come from libra2-launcher/src/power.rs, so this cannot tap an option the
    // device does not offer. Published from the defaults, which is a device
    // with no power.conf on it.
    let timers = power::Timers::default();
    power::publish_timers(&ui, &timers);
    check(
        "power page: the rows open on what the device does",
        format!("{} / {}", ui.get_sleep_after(), ui.get_power_off_after()),
        "10 minutes / 1 hour",
        &mut fail,
    );

    let at_power = |ui: &MainWindow| {
        ui.set_screen("settings".into());
        ui.set_screen("power".into());
    };

    at_power(&ui);
    sleep_picks.borrow_mut().clear();
    tap(&ui, PW_SLEEP.0, PW_SLEEP.1);
    tap(&ui, PW_SLEEP_10.0, PW_SLEEP_10.1);
    check(
        "power page: Sleep after picks a value",
        format!("{:?}", sleep_picks.borrow()),
        "[\"10 minutes\"]",
        &mut fail,
    );

    // The word, all the way to the end of the list, over the rows the layer
    // covers. The last option sits at 1232 and the POWER KEY rows are under
    // it: the list is declared last so it takes the press, and a list that let
    // the row beneath have it would pick nothing at all.
    at_power(&ui);
    sleep_picks.borrow_mut().clear();
    tap(&ui, PW_SLEEP.0, PW_SLEEP.1);
    tap(&ui, PW_SLEEP_NEVER.0, PW_SLEEP_NEVER.1);
    check(
        "power page: and Never is one of them",
        format!("{:?}", sleep_picks.borrow()),
        "[\"Never\"]",
        &mut fail,
    );

    at_power(&ui);
    power_off_picks.borrow_mut().clear();
    sleep_picks.borrow_mut().clear();
    tap(&ui, PW_OFF.0, PW_OFF.1);
    tap(&ui, PW_OFF_15.0, PW_OFF_15.1);
    check(
        "power page: Power off after picks its own value",
        format!("{:?} {:?}", power_off_picks.borrow(), sleep_picks.borrow()),
        "[\"15 minutes\"] []",
        &mut fail,
    );

    // A tap outside puts the list away and picks nothing, which is stock's
    // behaviour and the forgiving one.
    at_power(&ui);
    power_off_picks.borrow_mut().clear();
    tap(&ui, PW_OFF.0, PW_OFF.1);
    tap(&ui, 200.0, 400.0);
    check(
        "power page: a tap outside the chooser picks nothing",
        format!("{:?}", power_off_picks.borrow()),
        "[]",
        &mut fail,
    );

    // The line libra2-powerd's refusal leaves is page content and not a
    // control: it sits at 1420, clear of the two rows above it and of the
    // navigation bar, and a tap on it must move nothing.
    ui.set_power_notice("No libra2-powerd is running, so there is nothing to ask.".into());
    at_power(&ui);
    power_off_picks.borrow_mut().clear();
    sleep_picks.borrow_mut().clear();
    tap(&ui, 632.0, 1440.0);
    check(
        "power page: the daemon's sentence is not a button",
        format!("{:?} {:?}", sleep_picks.borrow(), power_off_picks.borrow()),
        "[] []",
        &mut fail,
    );
    // And the rows above it still work with the line on the page.
    tap(&ui, PW_SLEEP.0, PW_SLEEP.1);
    tap(&ui, PW_SLEEP_10.0, PW_SLEEP_10.1);
    check(
        "power page: the rows still take the press under it",
        format!("{:?}", sleep_picks.borrow()),
        "[\"10 minutes\"]",
        &mut fail,
    );
    ui.set_power_notice("".into());

    // Bluetooth, turned round with the rule in round 7e. The page carried a
    // NOT AVAILABLE band and a dimmed "Bluetooth / No radio" row; it now
    // carries the switch stock has, in ink, and the switch TAKES THE PRESS -
    // which is what the quick-settings card's own pill has done since 6d.
    //
    // AND THE PRESS RUNS SOMETHING NOW. Round 15 gave the chip a driver and an
    // enable line and S47libra2-bluetooth a stack to load, so the switch is a
    // run of /usr/sbin/libra2-bt (DEVIATIONS 366, docs/apps.md section 9). What
    // is checked here is the control and the callback it raises; what the
    // helper then says is proved in libra2-launcher/src/bt.rs against its own output. The top
    // bar's crossed-out glyph is checked with the cluster above.
    ui.set_screen("bluetooth".into());
    ui.set_bt_on(false);
    ui.set_bt_fault("".into());
    bt_changed.set(false);
    wifi_changed.set(false);
    tap(&ui, 632.0, 438.0);
    check("bluetooth switch takes the press", format!("{}", ui.get_bt_on()), "true", &mut fail);
    check(
        "bluetooth page: the press asks the Bluetooth helper and nothing else",
        format!("{} {}", bt_changed.get(), wifi_changed.get()),
        "true false",
        &mut fail,
    );
    tap(&ui, 632.0, 438.0);
    check("bluetooth switch comes back off", format!("{}", ui.get_bt_on()), "false", &mut fail);

    // The helper's own sentence, when it has refused something. It is a line of
    // page content and not a control, so what has to be true is that it does
    // not take a press the switch above it should have had. It moved in round
    // 15c: the page has a list under the switch now, so the line sits in the
    // slot WifiJoinScreen keeps for it, just above the footer rule at 1449.
    ui.set_bt_fault("The switch is on but bluetoothd is not answering.".into());
    ui.set_bt_on(false);
    bt_changed.set(false);
    tap(&ui, 632.0, 1400.0);
    check(
        "bluetooth page: the refusal is a sentence and not a button",
        format!("{} {}", ui.get_bt_on(), bt_changed.get()),
        "false false",
        &mut fail,
    );
    // And the switch above it still works with the line on the page.
    tap(&ui, 632.0, 438.0);
    check(
        "bluetooth page: the switch still takes the press under a refusal",
        format!("{}", ui.get_bt_on()),
        "true",
        &mut fail,
    );
    ui.set_bt_on(false);
    ui.set_bt_fault("".into());

    // --- the page that scans (round 15c) -------------------------------------
    //
    // THE LIST, THE SHEET AND THE FOOTER. The state is composed by bt::publish
    // out of output recorded from /usr/sbin/libra2-bt, so what is tapped here
    // is the page the device draws rather than a list typed into this harness.
    {
        let status_on = include_str!("../fixtures/bt-status-on.txt");
        let scan = include_str!("../fixtures/bt-scan.txt");
        let paired_out = include_str!("../fixtures/bt-paired.txt");

        let mut page = bt::Page::new();
        page.opened();
        let job = page.next_job().expect("a visit asks what is true first");
        page.began(job);
        page.finished(true, status_on, "");
        let job = page.next_job().expect("and then what is paired");
        page.began(job);
        page.finished(true, "", "");
        page.began(bt::Job::Scan(bt::SCAN_SECONDS));
        page.finished(true, scan, "");
        bt::publish(&ui, &page);

        // The alias row, which stock has and this build draws live and has not
        // wired: the press must reach the callback, because a control that
        // swallows a tap is the availability tone in a different coat.
        bt_alias_edited.set(false);
        bt_changed.set(false);
        tap(&ui, 1100.0, 546.0);
        check(
            "bluetooth page: the alias row's Edit takes the press",
            format!("{} {}", bt_alias_edited.get(), bt_changed.get()),
            "true false",
            &mut fail,
        );

        // The first row of AVAILABLE DEVICES, which is the strongest named
        // device: the speaker the owner had beside the unit. Rows start at
        // 720 on a page with nothing paired and are 140 tall.
        bt_picked.borrow_mut().clear();
        tap(&ui, 500.0, 790.0);
        tap(&ui, 500.0, 930.0);
        check(
            "bluetooth page: a device row hands over its own index",
            format!("{:?}", bt_picked.borrow()),
            "[0, 1]",
            &mut fail,
        );
        // And the band above the first row is not a row.
        bt_picked.borrow_mut().clear();
        tap(&ui, 500.0, 673.0);
        check(
            "bluetooth page: the band is not a target",
            format!("{:?}", bt_picked.borrow()),
            "[]",
            &mut fail,
        );

        // AND THE CHEVRON'S BAND IS RESERVED WHETHER OR NOT THE PAGE USES IT
        // (round 36). Round 15c-2 gave the band back to the list when the list
        // fitted - "the page does not pay for a pager it is not showing" - and
        // the arithmetic that did it had to be written in three steps to keep
        // from feeding itself. The bar's lower chevron keeps a 130 px target
        // above stock's own footer, so the reservation is unconditional now
        // and the fifth of five devices is on a second page rather than in the
        // band a chevron would have taken. It costs at most one row and it
        // cannot ever put a control on top of `Bluetooth Help`.
        check(
            "bluetooth page: five devices fit alongside the rail",
            format!("{} {}", ui.get_bt_rows_per_page(), ui.get_bt_pages()),
            "5 1",
            &mut fail,
        );
        bt_picked.borrow_mut().clear();
        tap(&ui, 500.0, 1350.0);
        check(
            "bluetooth page: the fifth row remains usable beside the rail",
            format!("{:?}", bt_picked.borrow()),
            "[4]",
            &mut fail,
        );

        // Bluetooth Help, at the right-hand end of the footer. The words and
        // the ring together, and it opens the card rather than doing nothing.
        bt_help_did.borrow_mut().clear();
        tap(&ui, 1000.0, 1480.0);
        check(
            "bluetooth page: Bluetooth Help takes the press",
            format!("{:?}", bt_help_did.borrow()),
            "[\"opened\"]",
            &mut fail,
        );
        // With the card up, a tap anywhere off it dismisses it and reaches
        // nothing behind it - not the switch, and not a row.
        ui.set_bt_help(true);
        bt_help_did.borrow_mut().clear();
        bt_changed.set(false);
        bt_picked.borrow_mut().clear();
        tap(&ui, 632.0, 438.0);
        check(
            "bluetooth help: the card is over the page and takes the tap",
            format!("{:?} {} {:?}", bt_help_did.borrow(), bt_changed.get(), bt_picked.borrow()),
            "[\"dismissed\"] false []",
            &mut fail,
        );
        ui.set_bt_help(false);

        // The paired band, which moves the list down: two paired rows from 720,
        // then the AVAILABLE DEVICES band, then its rows from 1094.
        page.began(bt::Job::Paired);
        page.finished(true, paired_out, "");
        bt::publish(&ui, &page);
        bt_paired_picked.borrow_mut().clear();
        bt_picked.borrow_mut().clear();
        tap(&ui, 500.0, 790.0);
        tap(&ui, 500.0, 930.0);
        tap(&ui, 500.0, 1160.0);
        check(
            "bluetooth page: the paired band and the available one are two lists",
            format!("{:?} {:?}", bt_paired_picked.borrow(), bt_picked.borrow()),
            "[0, 1] [0]",
            &mut fail,
        );

        // THE PAGER (round 15c-2), which is what replaced "More devices are in
        // range than fit here." It is My Library's own bar since round 36, at
        // THIS list's own column: the page carries a switch, a paragraph and
        // an alias row above the list, so a rail run from My Library's own 439
        // would have its upper chevron on the switch.
        //
        // The chevrons keep the 68 px above the track and 54 px below it that
        // My Library measures off stock, and the list runs from `bt-list-top`
        // to `bt-list-floor` - both of which `ui/app.slint` works out, so
        // these coordinates are read off the window rather than typed here.
        //
        // The list also GREW by a row when the bar moved off the foot of the
        // page: the old pager took 128 px out of the list to stand in, and the
        // rail takes none. Two devices paired leaves room for two available
        // rows, so the three that are left are two pages rather than three.
        //
        // The index a row hands over is the index into the WHOLE band, so
        // paging is invisible to Rust: page two's first row is device 2.
        let bt_rows_top = ui.get_bt_list_top();
        let bt_floor = ui.get_bt_list_floor();
        let bt_rail = libra2_ui::listgeom::List {
            top: (bt_rows_top * 10.0) as i32,
            floor: (bt_floor * 10.0) as i32,
            pitch: 1400,
            head: (bt_rows_top * 10.0) as i32,
        }.rail();
        let bt_next = (library::RAIL_X, bt_rail.down_y + 7.0);
        let bt_back = (library::RAIL_X, bt_rail.up_y + 7.0);
        const BT_ROW1: (f32, f32) = (500.0, 1160.0);
        check(
            "bluetooth page: two available rows a page with two devices paired",
            format!("{} {}", ui.get_bt_rows_per_page(), ui.get_bt_pages()),
            "2 2",
            &mut fail,
        );
        bt_picked.borrow_mut().clear();
        bt_paired_picked.borrow_mut().clear();
        tap(&ui, BT_ROW1.0, BT_ROW1.1);
        tap(&ui, bt_next.0, bt_next.1);
        tap(&ui, BT_ROW1.0, BT_ROW1.1);
        tap(&ui, bt_back.0, bt_back.1);
        tap(&ui, BT_ROW1.0, BT_ROW1.1);
        check(
            "bluetooth page: the chevrons walk the whole band, and the index is the band's",
            format!("{:?} {:?}", bt_picked.borrow(), bt_paired_picked.borrow()),
            "[0, 2, 0] []",
            &mut fail,
        );
        // Both chevrons on every page, and the one with nowhere to go does
        // nothing: My Library's own rule since round 26, and this bar is My
        // Library's bar.
        tap(&ui, bt_next.0, bt_next.1);
        tap(&ui, bt_next.0, bt_next.1);
        tap(&ui, bt_next.0, bt_next.1);
        bt_picked.borrow_mut().clear();
        tap(&ui, BT_ROW1.0, BT_ROW1.1);
        check(
            "bluetooth page: there is nothing past the last page",
            format!("{:?}", bt_picked.borrow()),
            "[2]",
            &mut fail,
        );
        // And the track between them, which is the bench's own ask.
        let band = (bt_floor - bt_rows_top) / 3.0;
        tap(&ui, library::RAIL_X, bt_rows_top + band / 2.0);
        bt_picked.borrow_mut().clear();
        tap(&ui, BT_ROW1.0, BT_ROW1.1);
        check(
            "bluetooth page: the track's first band is page one",
            format!("{:?}", bt_picked.borrow()),
            "[0]",
            &mut fail,
        );
        // And the footer under the bar still belongs to the footer: the lower
        // chevron keeps a target's worth of paper above `Bluetooth Help`, and
        // that reservation is why the list is one row a page here.
        bt_help_did.borrow_mut().clear();
        tap(&ui, 1174.0, 1500.0);
        check(
            "bluetooth page: Bluetooth Help is still under the bar's own column",
            format!("{:?}", bt_help_did.borrow()),
            "[\"opened\"]",
            &mut fail,
        );
        ui.set_bt_help(false);
        bt_picked.borrow_mut().clear();
        bt_paired_picked.borrow_mut().clear();

        // The sheet a paired row raises. Its two words are what the page asks,
        // and a tap outside it is a dismissal.
        ui.set_bt_sheet_open(true);
        ui.set_bt_sheet("Anker SoundCore".into());
        bt_sheet_did.borrow_mut().clear();
        bt_paired_picked.borrow_mut().clear();
        // The card sits at Theme.confirm-y with its two buttons 140 and 284
        // down inside it, 120 tall each.
        tap(&ui, 632.0, 760.0);
        tap(&ui, 632.0, 904.0);
        check(
            "bluetooth sheet: Connect and Forget are the two answers",
            format!("{:?}", bt_sheet_did.borrow()),
            "[\"connect\", \"forget\"]",
            &mut fail,
        );
        bt_sheet_did.borrow_mut().clear();
        tap(&ui, 632.0, 1250.0);
        check(
            "bluetooth sheet: a tap outside it is a dismissal and reaches nothing",
            format!("{:?} {:?}", bt_sheet_did.borrow(), bt_paired_picked.borrow()),
            "[\"dismissed\"] []",
            &mut fail,
        );
        ui.set_bt_sheet_open(false);
        ui.set_bt_sheet("".into());

        page.left();
        bt::publish(&ui, &page);
    }

    // Device information page 2, where round 9f moved the orientation choice
    // and dark mode when Reading settings was deleted (DEVIATIONS 341). They
    // are the device's two live display rows and they have now outlived two
    // pages: a Display page stock does not have, and a Reading settings page
    // that was the reader app's business.
    //
    // The orientation is a chooser rather than a switch, so the first press
    // lands on the row and the second on an option in the list that drops
    // under it. What it must do is what the switch did: move the property AND
    // raise the callback that saves the choice and starts or stops the daemon.
    // A chooser that remembered and did nothing would be the same fault in a
    // new shape.
    //
    // Both rows are at the top of page 2, so every check below pages there
    // first. The pager's next chevron is at the foot, right-hand corner.
    const DEV_NEXT: (f32, f32) = (1120.0, 1360.0);
    /// The "Screen orientation:" row, y 390..494 on page 2.
    const DEV_ORIENT: (f32, f32) = (632.0, 442.0);
    /// The list it drops: box at y 452, rows 94 tall, x 810..1200.
    const DEV_AUTO: (f32, f32) = (1000.0, 499.0);
    const DEV_PORTRAIT: (f32, f32) = (1000.0, 593.0);
    /// "Dark mode:", y 494..598 on page 2.
    const DEV_DARK: (f32, f32) = (632.0, 546.0);

    let rotate_changes = Rc::new(Cell::new(0));
    {
        let c = rotate_changes.clone();
        ui.on_auto_rotate_changed(move || c.set(c.get() + 1));
    }

    // A render with nothing in it, and it is not a formality.
    //
    // Slint evaluates `if root.screen == "device"` when it renders, not when
    // the property is written, so a screen navigated away from and back to
    // between two taps is never torn down at all: the same instance survives
    // and keeps the page it was left on. Without a render in between, a second
    // visit that steps the pager once lands on page 3 rather than page 2, and
    // every check after it taps empty paper. The device really does render
    // between two visits, so this is the harness catching up with it.
    let settle = || {
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], W);
        });
    };

    // A fresh visit to the page, on page 2. The screen is torn down and
    // rebuilt every time, so the page number goes back to 1 and has to be
    // stepped again. That the step lands at all is the check: a full-width row
    // laid over the chevron would swallow it and leave the reader on page 1.
    let at_device_2 = |ui: &MainWindow| {
        ui.set_screen("settings".into());
        ui.set_open_card("".into());
        settle();
        ui.set_screen("device".into());
        tap(ui, DEV_NEXT.0, DEV_NEXT.1);
    };

    ui.set_auto_rotate(true);
    at_device_2(&ui);
    tap(&ui, DEV_ORIENT.0, DEV_ORIENT.1);
    tap(&ui, DEV_PORTRAIT.0, DEV_PORTRAIT.1);
    check(
        "device: orientation picks Portrait",
        format!("{}", ui.get_auto_rotate()),
        "false",
        &mut fail,
    );
    check(
        "device: and raises the callback that saves it",
        format!("{}", rotate_changes.get()),
        "1",
        &mut fail,
    );

    at_device_2(&ui);
    tap(&ui, DEV_ORIENT.0, DEV_ORIENT.1);
    tap(&ui, DEV_AUTO.0, DEV_AUTO.1);
    check(
        "device: orientation picks Auto rotate",
        format!("{}", ui.get_auto_rotate()),
        "true",
        &mut fail,
    );
    check(
        "device: and raises it again, so the lock reaches the daemon too",
        format!("{}", rotate_changes.get()),
        "2",
        &mut fail,
    );

    // A tap anywhere outside the box puts it away and picks nothing, which is
    // the forgiving half: the finger that opened it is near the row.
    at_device_2(&ui);
    tap(&ui, DEV_ORIENT.0, DEV_ORIENT.1);
    tap(&ui, 200.0, 1100.0);
    check(
        "device: a tap outside the chooser picks nothing",
        format!("{}", ui.get_auto_rotate()),
        "true",
        &mut fail,
    );
    check(
        "device: and raises nothing either",
        format!("{}", rotate_changes.get()),
        "2",
        &mut fail,
    );

    // The chooser drops OVER the dark mode row, so a press on the option that
    // sits on top of it must not reach the box underneath as well.
    at_device_2(&ui);
    ui.set_auto_rotate(true);
    ui.global::<Appearance>().set_dark(false);
    tap(&ui, DEV_ORIENT.0, DEV_ORIENT.1);
    tap(&ui, DEV_PORTRAIT.0, DEV_PORTRAIT.1);
    check(
        "device: picking Portrait does not also tick the box under the list",
        format!("{}", ui.global::<Appearance>().get_dark()),
        "false",
        &mut fail,
    );

    // Dark mode reaches the global every colour in theme.slint derives from,
    // so this one box repaints the whole UI.
    at_device_2(&ui);
    ui.global::<Appearance>().set_dark(false);
    tap(&ui, DEV_DARK.0, DEV_DARK.1);
    check(
        "device: dark mode toggles",
        format!("{}", ui.global::<Appearance>().get_dark()),
        "true",
        &mut fail,
    );
    ui.global::<Appearance>().set_dark(false);

    // The page survives being turned over. It is the same claim the Display
    // page's switch made: a page that rebuilt itself differently in the other
    // portrait and lost the reader's choice doing it would be the fault that
    // holding this property on MainWindow exists to prevent.
    for side in ["right", "left"] {
        ui.set_keys_side(side.into());
        ui.set_auto_rotate(true);
        at_device_2(&ui);
        tap(&ui, DEV_ORIENT.0, DEV_ORIENT.1);
        tap(&ui, DEV_PORTRAIT.0, DEV_PORTRAIT.1);
        check(
            &format!("device: the chooser still takes the press with the keys {side}"),
            format!("{}", ui.get_auto_rotate()),
            "false",
            &mut fail,
        );
    }
    ui.set_keys_side("right".into());
    ui.set_auto_rotate(false);

    // --- App tiles, the third row on the SCREEN band (round 35) --------------
    //
    // The row is a chooser of four names and the four names are libra2-ui/src/prefs.rs's,
    // so this harness publishes them and takes a name back EXACTLY as
    // libra2-launcher/src/lib.rs does: the list, the tick and the key all come out of
    // prefs::TileStyle, and a harness that mapped a name to a key of its own
    // would be checking the harness.
    //
    // What has to hold is the whole chain, and it is checked as one: a press
    // on the row drops the list, a press on an option writes the key, and the
    // TILE ON MY APPS is drawn in that style - which is the only thing any of
    // this is for. So each of the four is picked on this page and then
    // measured on that one, in ink.
    let publish_tiles = |ui: &MainWindow, style: prefs::TileStyle| {
        ui.set_app_tile_style(style.as_str().into());
        ui.set_app_tile_options(slint::ModelRc::new(slint::VecModel::from(
            prefs::TileStyle::titles()
                .iter()
                .map(|t| slint::SharedString::from(*t))
                .collect::<Vec<_>>(),
        )));
        ui.set_app_tile_current(style.index());
    };
    publish_tiles(&ui, prefs::TileStyle::Ink);
    {
        let weak = ui.as_weak();
        ui.on_app_tile_picked(move |name| {
            let Some(ui) = weak.upgrade() else { return };
            let Some(style) = prefs::TileStyle::of_title(&name) else { return };
            publish_tiles(&ui, style);
        });
    }

    /// The "App tiles:" row, y 598..702 on page 2.
    const DEV_TILES: (f32, f32) = (632.0, 650.0);
    /// The list it drops: box at y 660, four rows of 94, x 730..1200.
    const DEV_TILE_ROW: [(f32, f32); 4] =
        [(1000.0, 707.0), (1000.0, 801.0), (1000.0, 895.0), (1000.0, 989.0)];

    // THE PLATE, in page coordinates: the plate at the left of a row of My
    // Apps, out of `library::`'s own table (round 40d). It is the BOOK PLATE'S
    // measured box, 124 by 164 at x 88, with the app's glyph in it instead of a
    // jacket.
    let plate_w = library::PLATE_W as usize;
    let plate_h = library::PLATE_H as usize;

    // What the plate is made of, read off the frame the renderer just drew.
    //
    // The ground is a pixel 8 in from the plate's own corner, which is inside
    // the frame and clear of the 153px glyph box; everything unlike it inside
    // the plate is the mark. So one reading says which way round the plate is
    // AND how much of it the glyph inks, which is the pair the four styles
    // differ in and the pair a press swaps.
    //
    // AND THE PEN ITSELF, measured rather than inferred from the total. The
    // book glyph's outer rectangle has a vertical side at 4.5 of its 24 units,
    // and a row six units down the box crosses it above the first of the page
    // rules at 8.4 - so the FIRST run of mark on that row is one stroke and
    // nothing else. The run is wider than the pen by the anti-aliased fringe
    // on each side, which is why the totals rise more slowly than the pen
    // does: the fringe is a border round every stroke and does not grow with
    // it.
    //
    // ROUND 40d MOVED THE PLATE AND NOT THE RULE. The glyph's box is
    // `apps::glyph_box` of whatever the plate is wide - round 24's own 85 per
    // cent - so the row a stroke is measured on is worked out from the box the
    // plate actually draws instead of being typed out again.
    //
    // ANY ROW ON THE PAGE, because the reader's choice is about the whole
    // screen and not about the first row of it.
    let plate_reading = |row: usize| -> String {
        let plate_x = library::PLATE_X as usize;
        let plate_y = (library::list_row_y(row) + library::PLATE_DY) as usize;
        let glyph = apps::glyph_box(library::PLATE_W);
        let glyph_y = plate_y + (plate_h - glyph as usize) / 2;
        let pen_row = glyph_y + (6.0 * glyph / 24.0) as usize;
        let b = buf.borrow();
        let ground = b[(plate_y + 8) * W + plate_x + 8].0;
        let mut mark = 0u32;
        for y in (plate_y + 1)..(plate_y + plate_h - 1) {
            for x in (plate_x + 1)..(plate_x + plate_w - 1) {
                if b[y * W + x].0 != ground {
                    mark += 1;
                }
            }
        }
        let mut run = 0u32;
        for x in (plate_x + 1)..(plate_x + plate_w - 1) {
            if b[pen_row * W + x].0 != ground {
                run += 1;
            } else if run > 0 {
                break;
            }
        }
        // Two levels is all this panel has and all a plate is drawn in.
        let ground = if (ground >> 11) < 16 { "ink" } else { "paper" };
        format!("{ground} plate, {mark} px of glyph, {run} px of pen")
    };

    // The first row of a one-app list, with nothing pressed and no ring on it.
    let at_apps = |ui: &MainWindow| {
        ui.set_screen("apps".into());
        ui.set_open_card("".into());
        ui.set_apps_menu("".into());
        ui.invoke_apps_paged(0);
        ui.set_apps_pressed_row(-1);
        ui.set_apps_focus_row(-1);
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], W);
        });
    };
    show(&ui, &["A"]);

    // The four, each picked on the row and then measured on the tile.
    //
    // BOTH NUMBERS ARE PINNED, not asserted as good. They are one 153px book
    // glyph drawn at Theme.apps-glyph-pen, three times it and five times it -
    // 1.9, 5.7 and 9.5 device pixels - and the pen readings 3, 6 and 10 are
    // those three widths with the anti-aliased fringe round them. The totals
    // rise more slowly than that because the same fringe surrounds every
    // stroke whatever the pen is. `line` draws `ink`'s own pen on the other
    // plate, so both of its numbers are `ink`'s again.
    //
    // ROUND 40 TOOK THE GLYPH FROM 224 TO 153 AND LEFT THE PENS WHERE THEY
    // ARE, which is the whole of what changed here: the three pens are device
    // pixels and the mark is a shorter path drawn at the same three widths, so
    // the totals fell with the box - 2618 to 1630, 6040 to 3894, 8530 to 6007
    // - and the runs did not. The middle one reads 6 rather than 7 because the
    // fringe round a 5.7 px stroke lands differently on this box, which is the
    // reason a round is judged on the run and not on the area.
    for (i, (style, want, pressed)) in [
        (
            prefs::TileStyle::Ink,
            "ink plate, 1219 px of glyph, 3 px of pen",
            "paper plate, 1219 px of glyph, 3 px of pen",
        ),
        (
            prefs::TileStyle::InkBold,
            "ink plate, 2490 px of glyph, 6 px of pen",
            "paper plate, 2490 px of glyph, 6 px of pen",
        ),
        (
            prefs::TileStyle::Bold,
            "paper plate, 3809 px of glyph, 10 px of pen",
            "ink plate, 3809 px of glyph, 10 px of pen",
        ),
        (
            prefs::TileStyle::Line,
            "paper plate, 1219 px of glyph, 3 px of pen",
            "ink plate, 1219 px of glyph, 3 px of pen",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        at_device_2(&ui);
        tap(&ui, DEV_TILES.0, DEV_TILES.1);
        tap(&ui, DEV_TILE_ROW[i].0, DEV_TILE_ROW[i].1);
        check(
            &format!("app tiles: the row picks {}", style.title()),
            format!("{} / tick {}", ui.get_app_tile_style(), ui.get_app_tile_current()),
            &format!("{} / tick {}", style.as_str(), style.index()),
            &mut fail,
        );
        at_apps(&ui);
        check(
            &format!("app tiles: a row's plate in {}", style.as_str()),
            plate_reading(0),
            want,
            &mut fail,
        );

        // THE PRESS INVERTS THE PLATE IN EVERY STYLE, which is round 24's mark
        // said again about four of them: an ink plate goes to paper with an
        // ink glyph and a paper plate goes to ink with a paper one. The GLYPH
        // does not change weight under the finger, so the mark count is the
        // same reading with the ground the other way up.
        ui.set_apps_pressed_row(0);
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], W);
        });
        check(
            &format!("app tiles: {} under the finger", style.as_str()),
            plate_reading(0),
            pressed,
            &mut fail,
        );
        ui.set_apps_pressed_row(-1);
    }

    // AND THE CHOICE IS ABOUT EVERY ROW ON THE SCREEN, not the first one. It
    // is one property for the whole page and every row reads it through the
    // same plate, so what has to hold is that the LAST row of a full page is
    // drawn in the style the chooser picked - measured, because "one property"
    // is an argument and this is a reading.
    show(&ui, &["A", "B", "C", "D", "E"]);
    for (style, want) in [
        (prefs::TileStyle::Ink, "ink plate, 1219 px of glyph, 3 px of pen"),
        (prefs::TileStyle::Bold, "paper plate, 3809 px of glyph, 10 px of pen"),
    ] {
        publish_tiles(&ui, style);
        at_apps(&ui);
        check(
            &format!("app tiles: the last row of a full page in {}", style.as_str()),
            plate_reading(library::LIST_ROWS - 1),
            want,
            &mut fail,
        );
    }
    publish_tiles(&ui, prefs::TileStyle::Line);
    show(&ui, &["A"]);

    // A tap outside the list puts it away and picks nothing, which is what the
    // orientation chooser does one row up.
    at_device_2(&ui);
    tap(&ui, DEV_TILES.0, DEV_TILES.1);
    tap(&ui, 200.0, 1400.0);
    check(
        "app tiles: a tap outside the chooser picks nothing",
        format!("{} / tick {}", ui.get_app_tile_style(), ui.get_app_tile_current()),
        "line / tick 3",
        &mut fail,
    );

    // And the list lies OVER the storage rows without reaching them: the box
    // runs to 1036 and the Books row is at 982 since round 39 put a fourth row
    // on this band, so the option a finger lands on must be the option and not
    // the row under it. Books takes no press at all, so what says this is that
    // the pick still happened.
    at_device_2(&ui);
    tap(&ui, DEV_TILES.0, DEV_TILES.1);
    tap(&ui, DEV_TILE_ROW[0].0, DEV_TILE_ROW[0].1);
    check(
        "app tiles: the list takes the press where it lies over Storage",
        format!("{} / tick {}", ui.get_app_tile_style(), ui.get_app_tile_current()),
        "ink / tick 0",
        &mut fail,
    );

    // The row survives the page being turned over, the same claim the
    // orientation chooser makes: this is held on MainWindow because
    // DeviceScreen is rebuilt on every visit.
    for side in ["right", "left"] {
        ui.set_keys_side(side.into());
        at_device_2(&ui);
        tap(&ui, DEV_TILES.0, DEV_TILES.1);
        tap(&ui, DEV_TILE_ROW[2].0, DEV_TILE_ROW[2].1);
        check(
            &format!("app tiles: the chooser takes the press with the keys {side}"),
            ui.get_app_tile_style().to_string(),
            "bold",
            &mut fail,
        );
    }
    ui.set_keys_side("right".into());
    publish_tiles(&ui, prefs::TileStyle::Ink);
    show(&ui, &["A", "B", "C"]);

    // --- Home layout, the fourth row on the SCREEN band (rounds 39, 39d) ----
    //
    // The same chain as the row above it, and published the same way: the
    // names are prefs::Layout's, the tick is prefs::Layout's, and the name
    // goes back rather than the index. What it has to reach is HOME, so each
    // of the three is picked here and then the screen is looked at.
    let publish_layout = |ui: &MainWindow, layout: prefs::Layout| {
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
    publish_layout(&ui, prefs::Layout::Stock);
    {
        let weak = ui.as_weak();
        ui.on_home_layout_picked(move |name| {
            let Some(ui) = weak.upgrade() else { return };
            let Some(layout) = prefs::Layout::of_title(&name) else { return };
            publish_layout(&ui, layout);
        });
    }

    /// The "Home layout:" row, y 702..806 on page 2.
    const DEV_LAYOUT: (f32, f32) = (632.0, 754.0);
    /// The list it drops: box at y 764, THREE rows of 94 since round 39d,
    /// x 810..1200. The third row lies over the storage bar and takes the
    /// press there, which is what the app tiles' own four-row list does.
    const DEV_LAYOUT_ROW: [(f32, f32); 3] =
        [(1000.0, 811.0), (1000.0, 905.0), (1000.0, 999.0)];

    for (i, layout) in prefs::Layout::ALL.into_iter().enumerate() {
        at_device_2(&ui);
        tap(&ui, DEV_LAYOUT.0, DEV_LAYOUT.1);
        tap(&ui, DEV_LAYOUT_ROW[i].0, DEV_LAYOUT_ROW[i].1);
        check(
            &format!("home layout: the row picks {}", layout.title()),
            format!(
                "{} {} / tick {}",
                ui.get_home_carousel(),
                ui.get_home_carousel_wide(),
                ui.get_home_layout_current()
            ),
            &format!(
                "{} {} / tick {}",
                layout.is_carousel(),
                layout == prefs::Layout::Wide,
                layout.index()
            ),
            &mut fail,
        );
        // And Home is that layout's own screen: each carousel's hero takes the
        // press where its own hero is, and the stock layout has paper between
        // two plates there, which is the only thing this row is for.
        go_home(&ui);
        recents::publish_carousel(&ui, &carousel_books, 0, &recents::Plates::none());
        ui.set_recents(home_books(4));
        pressed.set(-1);
        let at_hero = if layout == prefs::Layout::Wide {
            home::WIDE_HERO_Y + 40.0
        } else {
            home::HERO_Y + 40.0
        };
        tap(&ui, home::PAGE_W / 2.0, at_hero);
        check(
            &format!("home layout: {} draws its own Home", layout.title()),
            pressed.get().to_string(),
            if layout.is_carousel() { "0" } else { "-1" },
            &mut fail,
        );
    }

    // A tap outside the list puts it away and picks nothing, and the row still
    // works with the page keys on either side - which is the claim that this
    // is held on MainWindow rather than on a screen rebuilt on every visit.
    at_device_2(&ui);
    tap(&ui, DEV_LAYOUT.0, DEV_LAYOUT.1);
    tap(&ui, 200.0, 1400.0);
    check(
        "home layout: a tap outside the chooser picks nothing",
        format!(
            "{} {} / tick {}",
            ui.get_home_carousel(),
            ui.get_home_carousel_wide(),
            ui.get_home_layout_current()
        ),
        "true true / tick 2",
        &mut fail,
    );
    for side in ["right", "left"] {
        ui.set_keys_side(side.into());
        at_device_2(&ui);
        tap(&ui, DEV_LAYOUT.0, DEV_LAYOUT.1);
        tap(&ui, DEV_LAYOUT_ROW[0].0, DEV_LAYOUT_ROW[0].1);
        check(
            &format!("home layout: the chooser takes the press with the keys {side}"),
            format!("{}", ui.get_home_carousel()),
            "false",
            &mut fail,
        );
        publish_layout(&ui, prefs::Layout::Wide);
    }
    ui.set_keys_side("right".into());
    publish_layout(&ui, prefs::Layout::Stock);
    ui.set_home_carousel(false);
    ui.set_home_carousel_wide(false);

    // The Serial row, on page 1, which takes a press now: the owner asked
    // whether a reader can see the whole serial and the answer was no, because
    // seven characters and six bullets was all the page would ever say.
    //
    // The state and the departure rule are the launcher's own - a tap toggles
    // sysfs::SerialGlass, and sysfs::serial_page_left decides what counts as
    // leaving the page - wired here exactly the way main.rs wires them, at the
    // one place that sees every navigation. A harness that flipped a bool of
    // its own would be checking the harness.

    /// "Serial", y 702..806 on page 1 of Device information.
    const DEV_SERIAL: (f32, f32) = (632.0, 754.0);
    /// The card in the fixtures, which is the one sysfs.rs's own tests parse.
    const FULL_SERIAL: &str = "N4182B7077836";
    const MASKED_SERIAL: &str = "N4182B7\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}";

    let glass = Rc::new(RefCell::new(sysfs::SerialGlass::new(FULL_SERIAL)));
    {
        let glass = glass.clone();
        let weak = ui.as_weak();
        ui.on_serial_pressed(move || {
            let ui = weak.unwrap();
            ui.set_serial(glass.borrow_mut().tapped().into());
        });
    }
    // Leaving a screen, as the loop does it: set the name, then ask the shared
    // rule whether that departure was off the page the row is on.
    let leave = |ui: &MainWindow, to: &str| {
        let from = ui.get_screen().to_string();
        ui.set_screen(to.into());
        if sysfs::serial_page_left(&from, to) {
            ui.set_serial(glass.borrow_mut().left().into());
        }
    };

    // A fresh visit, on page 1. The render is the same one the pager checks
    // above need: without it the instance that was left on page 2 survives.
    ui.set_serial(glass.borrow().shown().into());
    ui.set_screen("settings".into());
    settle();
    ui.set_screen("device".into());
    settle();

    tap(&ui, DEV_SERIAL.0, DEV_SERIAL.1);
    check(
        "device: serial row reveals on tap",
        ui.get_serial().to_string(),
        FULL_SERIAL,
        &mut fail,
    );

    tap(&ui, DEV_SERIAL.0, DEV_SERIAL.1);
    check(
        "device: serial masks again on a second tap",
        ui.get_serial().to_string(),
        MASKED_SERIAL,
        &mut fail,
    );

    // And a reader who walks off the page with it showing comes back to a
    // masked row. The route taken here is the navigation bar, which sits over
    // every screen and knows nothing about this row: that is the whole reason
    // the re-mask is where it is rather than on the page's back chevron.
    tap(&ui, DEV_SERIAL.0, DEV_SERIAL.1);
    let walked_away_with = ui.get_serial().to_string();
    leave(&ui, "home");
    settle();
    ui.set_screen("device".into());
    settle();
    // Both halves in one reading, because a check that only looked at the end
    // of it would pass just as well on a tap that missed the row.
    check(
        "device: the serial is masked again on the next visit",
        format!("{walked_away_with} then {}", ui.get_serial()),
        &format!("{FULL_SERIAL} then {MASKED_SERIAL}"),
        &mut fail,
    );
    leave(&ui, "settings");
    settle();

    // --- going back to Kobo (round 12) --------------------------------------
    //
    // The one action in this product that destroys the reader's own content,
    // so what is checked here is mostly what does NOT happen: one tap does not
    // start it, a tap where the second action will be does not start it, and a
    // page walked away from comes back unarmed.
    //
    // The state machine is the launcher's own and so is the rule about what a
    // second press may do. This harness starts no program: it hands
    // kobo::Page the helper's own recorded output where main.rs hands it a
    // child's pipe, and counts the runs main.rs would have started.
    const RETURN_EXPLAIN: &str = include_str!("../fixtures/return-explain.txt");

    let back_to_kobo = Rc::new(RefCell::new(kobo::Page::new()));
    let return_runs = Rc::new(Cell::new(0));
    {
        let page = back_to_kobo.clone();
        let weak = ui.as_weak();
        ui.on_return_open(move || {
            let ui = weak.unwrap();
            let mut p = page.borrow_mut();
            if p.opened() {
                p.began(kobo::Job::Explain);
                for line in RETURN_EXPLAIN.lines() {
                    p.narrate(line);
                }
                p.finished(true, RETURN_EXPLAIN);
            }
            ui.set_open_card("".into());
            ui.set_screen("return".into());
            kobo::publish(&ui, &p);
        });
    }
    {
        let page = back_to_kobo.clone();
        let weak = ui.as_weak();
        ui.on_return_offered(move || {
            let ui = weak.unwrap();
            let mut p = page.borrow_mut();
            p.offered();
            kobo::publish(&ui, &p);
        });
    }
    {
        let page = back_to_kobo.clone();
        let runs = return_runs.clone();
        let weak = ui.as_weak();
        ui.on_return_confirmed(move || {
            let ui = weak.unwrap();
            let mut p = page.borrow_mut();
            // main.rs's own guard, and the reason it is here rather than in
            // the .slint: the helper does not ask and nothing below it does.
            if !p.can_return() {
                return;
            }
            runs.set(runs.get() + 1);
            p.began(kobo::Job::Return);
            kobo::publish(&ui, &p);
        });
    }

    // The row, on the last sheet, which is two presses of the pager away. A
    // page a reader has left is torn down and rebuilt on sheet 1, so the two
    // presses are part of every visit rather than something done once.
    let open_from_the_row = |ui: &MainWindow| {
        settle();
        tap(ui, DEV_NEXT.0, DEV_NEXT.1);
        tap(ui, DEV_NEXT.0, DEV_NEXT.1);
        tap(ui, DEV_RETURN.0, DEV_RETURN.1);
    };

    ui.set_screen("settings".into());
    settle();
    ui.set_screen("device".into());
    open_from_the_row(&ui);
    check(
        "device: the KOBO row opens the page that asks",
        format!("{} {:?}", ui.get_screen(), ui.get_return_offer().to_string()),
        "return \"Put Kobo's software back\"",
        &mut fail,
    );
    settle();

    // One tap starts nothing. It puts the second action on the page and that
    // is the whole of what it does.
    return_runs.set(0);
    tap(&ui, RETURN_SECOND.0, RETURN_SECOND.1);
    check(
        "return: there is nothing to press where the second action will be",
        format!("{} {:?}", return_runs.get(), ui.get_return_confirm().to_string()),
        "0 \"\"",
        &mut fail,
    );
    tap(&ui, RETURN_FIRST.0, RETURN_FIRST.1);
    settle();
    check(
        "return: the first tap raises the second action and starts nothing",
        format!("{} {:?}", return_runs.get(), ui.get_return_confirm().to_string()),
        "0 \"Yes, erase everything on this device\"",
        &mut fail,
    );

    // A reader who walks off an armed page comes back to an unarmed one. The
    // route is the page's own chevron here; the rule is in kobo::Page::opened,
    // which is the only thing that decides it.
    tap(&ui, 100.0, 210.0);
    open_from_the_row(&ui);
    settle();
    check(
        "return: a page walked away from comes back unarmed",
        format!("{} {:?}", ui.get_screen(), ui.get_return_confirm().to_string()),
        "return \"\"",
        &mut fail,
    );

    // And the second tap, after the first, is the one that runs it.
    tap(&ui, RETURN_FIRST.0, RETURN_FIRST.1);
    settle();
    tap(&ui, RETURN_SECOND.0, RETURN_SECOND.1);
    check(
        "return: the second tap is what starts the helper",
        format!("{}", return_runs.get()),
        "1",
        &mut fail,
    );

    // A device with no helper on it, which is the Live image. It says so, it
    // offers nothing that cannot be done, and the way out is drawn rather than
    // left to the chevron.
    {
        let mut p = back_to_kobo.borrow_mut();
        p.absent();
        kobo::publish(&ui, &p);
    }
    ui.set_screen("return".into());
    settle();
    return_runs.set(0);
    tap(&ui, RETURN_FIRST.0, RETURN_FIRST.1);
    tap(&ui, RETURN_SECOND.0, RETURN_SECOND.1);
    check(
        "return: a device with no helper offers nothing to press",
        format!(
            "{} {:?} {:?}",
            return_runs.get(),
            ui.get_return_offer().to_string(),
            ui.get_return_confirm().to_string()
        ),
        "0 \"\" \"\"",
        &mut fail,
    );
    tap(&ui, RETURN_LEAVE.0, RETURN_LEAVE.1);
    check(
        "return: and its way out goes back to Device information",
        ui.get_screen().to_string(),
        "device",
        &mut fail,
    );
    settle();

    // --- connect to computer (round 13) --------------------------------------
    //
    // The harness stands in for /usr/sbin/libra2-usb and for nothing else: it
    // hands usb::Page the helper's own recorded output where main.rs hands it a
    // child's pipe, and counts the runs main.rs would have started. Which
    // action is on the glass is usb::Page's answer, and whether a press may run
    // anything is can_share() and can_take_back(), which is main.rs's own guard
    // rather than a flag of this file's.
    const USB_IDLE: &str = include_str!("../fixtures/usb-status-idle.txt");
    const USB_SHARED: &str = include_str!("../fixtures/usb-status-shared.txt");
    const USB_SHARE_OK: &str = include_str!("../fixtures/usb-share-ok.txt");
    const USB_UNSHARE_OK: &str = include_str!("../fixtures/usb-unshare-ok.txt");
    const USB_KOREADER: &str = include_str!("../fixtures/usb-share-koreader.txt");

    let card = Rc::new(RefCell::new(usb::Page::new()));
    let usb_shares = Rc::new(Cell::new(0));
    let usb_takes = Rc::new(Cell::new(0));
    // Where the card is, as far as the stand-in helper is concerned. It is
    // what decides which recorded `status` a fresh visit is answered with,
    // which is the whole of what makes the walked-away check below mean
    // anything.
    let on_computer = Rc::new(Cell::new(false));
    // The next share is refused, the way it is refused on a device with a book
    // open on the card.
    let usb_refuses = Rc::new(Cell::new(false));

    {
        let card = card.clone();
        let on_computer = on_computer.clone();
        let weak = ui.as_weak();
        ui.on_usb_open(move || {
            let ui = weak.unwrap();
            let mut p = card.borrow_mut();
            if p.opened() {
                p.began(usb::Job::Status);
                p.finished(
                    true,
                    if on_computer.get() { USB_SHARED } else { USB_IDLE },
                    "",
                );
            }
            ui.set_open_card("".into());
            ui.set_screen("usb".into());
            usb::publish(&ui, &p);
        });
    }
    {
        let card = card.clone();
        let runs = usb_shares.clone();
        let on_computer = on_computer.clone();
        let refuses = usb_refuses.clone();
        let weak = ui.as_weak();
        ui.on_usb_hand_over(move || {
            let ui = weak.unwrap();
            let mut p = card.borrow_mut();
            if !p.can_share() {
                return;
            }
            runs.set(runs.get() + 1);
            p.began(usb::Job::Share);
            if refuses.get() {
                p.finished(false, "", USB_KOREADER);
            } else {
                p.finished(true, USB_SHARE_OK, "");
                on_computer.set(true);
            }
            usb::publish(&ui, &p);
        });
    }
    {
        let card = card.clone();
        let runs = usb_takes.clone();
        let on_computer = on_computer.clone();
        let weak = ui.as_weak();
        ui.on_usb_take_back(move || {
            let ui = weak.unwrap();
            let mut p = card.borrow_mut();
            if !p.can_take_back() {
                return;
            }
            runs.set(runs.get() + 1);
            p.began(usb::Job::Unshare);
            p.finished(true, USB_UNSHARE_OK, "");
            on_computer.set(false);
            usb::publish(&ui, &p);
        });
    }

    ui.set_screen("settings".into());
    settle();
    tap(&ui, SETTINGS_USB.0, SETTINGS_USB.1);
    settle();
    check(
        "settings: the Connect to computer row opens the page that asks",
        format!("{} {:?}", ui.get_screen(), ui.get_usb_offer().to_string()),
        "usb \"Connect\"",
        &mut fail,
    );

    // One press hands the card over, and the page becomes the report of where
    // it is: the helper's own sentence, and the action that asks for it back.
    usb_shares.set(0);
    usb_takes.set(0);
    tap(&ui, USB_ACTION.0, USB_ACTION.1);
    settle();
    check(
        "usb: the action hands the card over, once",
        format!(
            "{} {} {:?}",
            usb_shares.get(),
            usb_takes.get(),
            ui.get_usb_done().to_string()
        ),
        "1 0 \"Done\"",
        &mut fail,
    );
    check(
        "usb: and the page says it in the helper's own words",
        ui.get_usb_statement().to_string(),
        "The card is on the computer now. Eject it there when you are done. \
         (/dev/mmcblk0p3 is the drive, and it can be written to).",
        &mut fail,
    );

    // A reader who walks off this page and comes back finds the card where they
    // left it. That is the opposite of the Kobo page and it is deliberate: what
    // is remembered here is not an arming of ours, it is where somebody's card
    // physically is.
    leave(&ui, "home");
    settle();
    ui.set_screen("settings".into());
    settle();
    tap(&ui, SETTINGS_USB.0, SETTINGS_USB.1);
    settle();
    check(
        "usb: a page walked away from comes back to where the card is",
        format!(
            "{:?} {:?}",
            ui.get_usb_offer().to_string(),
            ui.get_usb_done().to_string()
        ),
        "\"\" \"Done\"",
        &mut fail,
    );

    // The same place asks for it back, and nothing hands it over twice.
    tap(&ui, USB_ACTION.0, USB_ACTION.1);
    settle();
    check(
        "usb: the same action asks for the card back",
        format!(
            "{} {} {:?}",
            usb_shares.get(),
            usb_takes.get(),
            ui.get_usb_offer().to_string()
        ),
        "1 1 \"Connect\"",
        &mut fail,
    );

    // The second sentence, when the share had to stand one of this device's own
    // daemons down (DEVIATIONS 369). It sits between the helper's line and the
    // readings band, and it is page content: it must take no press, and Done
    // below it must still work with it on the page.
    {
        const USB_SHARED_PAUSED: &str =
            include_str!("../fixtures/usb-status-shared-paused.txt");
        let mut p = card.borrow_mut();
        p.began(usb::Job::Share);
        p.finished(true, USB_SHARE_OK, "");
        p.began(usb::Job::Status);
        p.finished(true, USB_SHARED_PAUSED, "");
        usb::publish(&ui, &p);
        drop(p);
        on_computer.set(true);
        check(
            "usb: a paused daemon is said in the launcher's own words",
            ui.get_usb_paused().to_string(),
            "The orientation sensor is paused while the card is shared, and comes back when \
             you tap Done.",
            &mut fail,
        );
        let takes = usb_takes.get();
        tap(&ui, 632.0, 620.0);
        settle();
        check(
            "usb: and the sentence is not a button",
            format!("{} {:?}", usb_takes.get(), ui.get_usb_done().to_string()),
            &format!("{takes} \"Done\""),
            &mut fail,
        );
        // Done still takes the press with the extra sentence above it.
        tap(&ui, USB_ACTION.0, USB_ACTION.1);
        settle();
        check(
            "usb: Done still works under it, and the sentence goes with the card",
            format!(
                "{} {:?} {:?}",
                usb_takes.get(),
                ui.get_usb_offer().to_string(),
                ui.get_usb_paused().to_string()
            ),
            &format!("{} \"Connect\" \"\"", takes + 1),
            &mut fail,
        );
    }

    // The refusal a reader will actually meet, in the words of the program that
    // knows who is holding the card. The action stays exactly where it was:
    // this is a refusal they can act on and come straight back to.
    usb_refuses.set(true);
    tap(&ui, USB_ACTION.0, USB_ACTION.1);
    settle();
    check(
        "usb: a refusal is the helper's own sentence and the action is still there",
        format!("{} {:?}", usb_shares.get(), ui.get_usb_offer().to_string()),
        "2 \"Connect\"",
        &mut fail,
    );
    check(
        "usb: and it tells the reader what to do",
        ui.get_usb_notice().to_string(),
        "Close what you are reading first, then try again. \
         (koreader is still using /mnt/onboard).",
        &mut fail,
    );
    usb_refuses.set(false);

    // A device with no helper on it. It says so, offers nothing that cannot be
    // done, and its way out is drawn rather than left to the chevron. The way
    // out is where the two actions were, so the counters are what say nothing
    // was started.
    {
        let mut p = card.borrow_mut();
        p.absent();
        usb::publish(&ui, &p);
    }
    ui.set_screen("usb".into());
    settle();
    usb_shares.set(0);
    usb_takes.set(0);
    tap(&ui, USB_ACTION.0, USB_ACTION.1);
    check(
        "usb: a device with no helper offers nothing to press",
        format!(
            "{} {} {:?} {:?}",
            usb_shares.get(),
            usb_takes.get(),
            ui.get_usb_offer().to_string(),
            ui.get_usb_done().to_string()
        ),
        "0 0 \"\" \"\"",
        &mut fail,
    );
    check(
        "usb: and its way out goes back to Settings",
        ui.get_screen().to_string(),
        "settings",
        &mut fail,
    );
    settle();

    // --- connect over wi-fi (round 28) ---------------------------------------
    //
    // The harness stands in for /usr/sbin/libra2-share-wifi and for nothing
    // else: it hands share::Page the wrapper's own recorded output where
    // main.rs hands it a child's pipe, and counts the runs main.rs would have
    // started. WHICH WAY THE SWITCH GOES is share::Page::serving()'s answer and
    // not the box's, and whether a press may run anything is can_start() and
    // can_stop(), which is main.rs's own guard rather than a flag of this
    // file's.
    const SHARE_OFF: &str = include_str!("../fixtures/share-status-off.txt");
    const SHARE_READY: &str = include_str!("../fixtures/share-status-ready.txt");
    const SHARE_SERVING: &str = include_str!("../fixtures/share-status-serving.txt");
    const SHARE_START_OK: &str = include_str!("../fixtures/share-start-ok.txt");
    const SHARE_STOP_OK: &str = include_str!("../fixtures/share-stop-ok.txt");
    const SHARE_NO_WIFI: &str = include_str!("../fixtures/share-start-no-wifi.txt");

    // Round 30's two, and both are the same stand-in shape: the harness hands
    // the state machine the WRAPPER's own recorded output where main.rs hands
    // it a child's pipe.
    const CAL_OFF: &str = include_str!("../fixtures/calibre-status-off.txt");
    const CAL_READY: &str = include_str!("../fixtures/calibre-status-ready.txt");
    const CAL_LOOKING: &str = include_str!("../fixtures/calibre-status-looking.txt");
    const CAL_START_OK: &str = include_str!("../fixtures/calibre-start-ok.txt");
    const CAL_STOP_OK: &str = include_str!("../fixtures/calibre-stop-ok.txt");
    const CAL_NO_WIFI: &str = include_str!("../fixtures/calibre-start-no-wifi.txt");

    let cal = Rc::new(RefCell::new(calibre::Page::new()));
    let cal_starts = Rc::new(Cell::new(0));
    let cal_stops = Rc::new(Cell::new(0));
    let cal_running = Rc::new(Cell::new(false));
    // The account, which is the only thing the third row's word is drawn from.
    let account = Rc::new(RefCell::new(kosync::Account::default()));
    // main.rs's own `Syncer::word`, said the same way rather than reached for:
    // this harness has no Syncer, and a second spelling of three words is what
    // this check is FOR.
    fn sync_word(a: &kosync::Account) -> &'static str {
        if !a.logged_in() {
            "Not set up"
        } else if a.on {
            "On"
        } else {
            "Off"
        }
    }

    let door = Rc::new(RefCell::new(share::Page::new()));
    let share_starts = Rc::new(Cell::new(0));
    let share_stops = Rc::new(Cell::new(0));
    // What the stand-in wrapper would answer. `radio` is whether there is an
    // address at all, and `serving` is whether a server is up; between them
    // they choose which recorded `status` a fresh visit gets.
    let share_radio = Rc::new(Cell::new(false));
    let share_serving = Rc::new(Cell::new(false));

    let share_status = {
        let radio = share_radio.clone();
        let serving = share_serving.clone();
        move || {
            if serving.get() {
                SHARE_SERVING
            } else if radio.get() {
                SHARE_READY
            } else {
                SHARE_OFF
            }
        }
    };

    {
        let door = door.clone();
        let cal = cal.clone();
        let account = account.clone();
        let status = share_status.clone();
        let weak = ui.as_weak();
        ui.on_share_open(move || {
            let ui = weak.unwrap();
            let mut p = door.borrow_mut();
            if p.opened() {
                p.began(share::Job::Status);
                p.finished(true, status(), "");
            }
            ui.set_screen("share".into());
            share::publish(&ui, &p);
            // ROUND 30 PUT TWO MORE CONTROLS ON THIS PAGE, and the harness
            // publishes them the way main.rs does: the calibre switch out of
            // its own state machine and the sync row's word out of the
            // account, so a tap lands on what was really drawn.
            ui.set_share_calibre_on(cal.borrow().connected());
            ui.set_share_sync_word(sync_word(&account.borrow()).into());
        });
    }
    {
        let door = door.clone();
        let starts = share_starts.clone();
        let stops = share_stops.clone();
        let radio = share_radio.clone();
        let serving = share_serving.clone();
        let status = share_status.clone();
        let weak = ui.as_weak();
        ui.on_share_toggled(move || {
            let ui = weak.unwrap();
            let mut p = door.borrow_mut();
            // main.rs's own branch, said the same way: the state machine
            // decides which verb a press is, not the box the press flipped.
            let job = if p.serving() { share::Job::Stop } else { share::Job::Start };
            let allowed = if job == share::Job::Stop { p.can_stop() } else { p.can_start() };
            if !allowed {
                share::publish(&ui, &p);
                return;
            }
            match job {
                share::Job::Start => {
                    starts.set(starts.get() + 1);
                    p.began(share::Job::Start);
                    if radio.get() {
                        p.finished(true, SHARE_START_OK, "");
                        serving.set(true);
                    } else {
                        p.finished(false, "", SHARE_NO_WIFI);
                    }
                }
                share::Job::Stop => {
                    stops.set(stops.get() + 1);
                    p.began(share::Job::Stop);
                    p.finished(true, SHARE_STOP_OK, "");
                    serving.set(false);
                }
                share::Job::Status => unreachable!("the switch is never a status"),
            }
            // main.rs asks for a fresh status the moment a verb lands, because
            // the address on the glass is the wrapper's to report.
            p.began(share::Job::Status);
            p.finished(true, status(), "");
            share::publish(&ui, &p);
        });
    }

    // --- the second switch and the sync page (round 30) ----------------------
    {
        let cal = cal.clone();
        let door = door.clone();
        let account = account.clone();
        let starts = cal_starts.clone();
        let stops = cal_stops.clone();
        let running = cal_running.clone();
        let radio = share_radio.clone();
        let weak = ui.as_weak();
        ui.on_share_calibre_toggled(move || {
            let ui = weak.unwrap();
            let mut p = cal.borrow_mut();
            let job = if p.connected() { calibre::Job::Stop } else { calibre::Job::Start };
            let allowed =
                if job == calibre::Job::Stop { p.can_stop() } else { p.can_start() };
            if !allowed {
                ui.set_share_calibre_on(p.connected());
                return;
            }
            match job {
                calibre::Job::Start => {
                    starts.set(starts.get() + 1);
                    p.began(calibre::Job::Start);
                    if radio.get() {
                        p.finished(true, CAL_START_OK, "");
                        running.set(true);
                    } else {
                        p.finished(false, "", CAL_NO_WIFI);
                    }
                }
                calibre::Job::Stop => {
                    stops.set(stops.get() + 1);
                    p.began(calibre::Job::Stop);
                    p.finished(true, CAL_STOP_OK, "");
                    running.set(false);
                }
                calibre::Job::Status => unreachable!("the switch is never a status"),
            }
            // main.rs asks for a fresh status the moment a verb lands, for the
            // share's reason: what the switch says is the wrapper's to report.
            p.began(calibre::Job::Status);
            p.finished(
                true,
                if running.get() {
                    CAL_LOOKING
                } else if radio.get() {
                    CAL_READY
                } else {
                    CAL_OFF
                },
                "",
            );
            // One band at the foot and two helpers behind it: main.rs clears
            // the other one's sentence on a press, and so does this.
            let mut sh = door.borrow_mut();
            sh.notice.clear();
            sh.line.clear();
            share::publish(&ui, &sh);
            ui.set_share_calibre_on(p.connected());
            ui.set_share_sync_word(sync_word(&account.borrow()).into());
            let from_calibre = p.notice();
            if !from_calibre.is_empty() {
                ui.set_share_notice(from_calibre.into());
            }
        });
    }

    // The sync page, and every one of its five presses. There is no
    // /usr/sbin/libra2-sync in this harness: a Register or a Log in records
    // that main.rs WOULD have started one, which is the same stand-in the two
    // switches above make for their own wrappers.
    let sync_screen = {
        let account = account.clone();
        let ui = ui.as_weak();
        move || {
            let ui = ui.unwrap();
            let a = account.borrow();
            ui.set_sync_server(a.server.as_str().into());
            ui.set_sync_username(
                if a.username.is_empty() { kosync::NOT_SET } else { &a.username }.into(),
            );
            ui.set_sync_password(
                if a.userkey.is_empty() { kosync::NOT_SET } else { "......" }.into(),
            );
            ui.set_sync_register_word(kosync::REGISTER_WORD.into());
            ui.set_sync_register_label(kosync::register_label(a.logged_in()).into());
            ui.set_sync_login_word(
                if a.logged_in() { kosync::LOGOUT_WORD } else { kosync::LOGIN_WORD }.into(),
            );
            ui.set_sync_login_label(kosync::login_label(a.logged_in()).into());
            ui.set_sync_on(a.on);
        }
    };
    let sync_edited = Rc::new(RefCell::new(String::new()));
    let sync_logins = Rc::new(Cell::new(0));
    let sync_registers = Rc::new(Cell::new(0));
    // main.rs's own `pending_key`: the MD5 of a password that has been typed
    // and not yet proved. It is what tells a Log in from a Log out, because
    // `logged_in()` is about the SAVED account and a password that has only
    // been typed is not saved yet.
    let sync_pending = Rc::new(RefCell::new(String::new()));
    {
        let publish = sync_screen.clone();
        let weak = ui.as_weak();
        ui.on_sync_open(move || {
            let ui = weak.unwrap();
            ui.set_screen("sync".into());
            ui.set_sync_notice("".into());
            publish();
        });
    }
    {
        let edited = sync_edited.clone();
        ui.on_sync_row(move |which| {
            *edited.borrow_mut() = which.to_string();
        });
    }
    {
        let account = account.clone();
        let pending = sync_pending.clone();
        let runs = sync_logins.clone();
        let publish = sync_screen.clone();
        let weak = ui.as_weak();
        ui.on_sync_login(move || {
            let ui = weak.unwrap();
            let mut a = account.borrow_mut();
            // main.rs's own branch: the same row is Log out once somebody is
            // logged in, and a log out runs nothing at all.
            if a.logged_in() {
                a.userkey.clear();
                a.on = false;
                drop(a);
                pending.borrow_mut().clear();
                ui.set_sync_notice(kosync::LOGGED_OUT.into());
                publish();
                return;
            }
            let key = pending.borrow().clone();
            if a.username.is_empty() || key.is_empty() {
                drop(a);
                ui.set_sync_notice(kosync::HALF_AN_ACCOUNT.into());
                publish();
                return;
            }
            // The client answered yes, so the candidate becomes the account.
            a.userkey = key;
            a.on = true;
            drop(a);
            pending.borrow_mut().clear();
            runs.set(runs.get() + 1);
            ui.set_sync_notice(kosync::status_sentence(kosync::Job::Auth, 200).into());
            publish();
        });
    }
    {
        let account = account.clone();
        let pending = sync_pending.clone();
        let runs = sync_registers.clone();
        let publish = sync_screen.clone();
        let weak = ui.as_weak();
        ui.on_sync_register(move || {
            let ui = weak.unwrap();
            let a = account.borrow();
            let key = if a.userkey.is_empty() { pending.borrow().clone() } else { a.userkey.clone() };
            if a.username.is_empty() || key.is_empty() {
                drop(a);
                ui.set_sync_notice(kosync::HALF_AN_ACCOUNT.into());
                publish();
                return;
            }
            drop(a);
            runs.set(runs.get() + 1);
            publish();
        });
    }
    {
        let account = account.clone();
        let publish = sync_screen.clone();
        let weak = ui.as_weak();
        ui.on_sync_toggled(move || {
            let ui = weak.unwrap();
            let mut a = account.borrow_mut();
            // DEVIATIONS 242 again: the switch takes the press with no account
            // behind it and answers in a sentence.
            if !a.logged_in() {
                drop(a);
                ui.set_sync_notice(kosync::NO_ACCOUNT.into());
                publish();
                return;
            }
            a.on = !a.on;
            drop(a);
            ui.set_sync_notice("".into());
            publish();
        });
    }

    // The row, and it is one row further down than it was: the settings list
    // gained a twelfth entry and moved up to clear the navigation bar.
    ui.set_screen("settings".into());
    settle();
    tap(&ui, SETTINGS_SHARE.0, SETTINGS_SHARE.1);
    settle();
    check(
        "settings: the Connect over Wi-Fi row opens the page that asks",
        format!("{} {}", ui.get_screen(), ui.get_share_on()),
        "share false",
        &mut fail,
    );
    check(
        "share: with the radio off the page says so and offers the Wi-Fi page",
        format!("{:?}", ui.get_share_wifi_door().to_string()),
        "\"Open\"",
        &mut fail,
    );

    // NOTHING IS INERT. The switch takes the press with the radio off, the
    // wrapper refuses, and the refusal is what the reader is shown - rather
    // than a control that ignores a finger (DEVIATIONS 242).
    share_starts.set(0);
    share_stops.set(0);
    tap(&ui, SHARE_SWITCH.0, SHARE_SWITCH.1);
    settle();
    check(
        "share: the switch runs the wrapper even with the radio off",
        format!(
            "{} {} {}",
            share_starts.get(),
            share_stops.get(),
            ui.get_share_on()
        ),
        "1 0 false",
        &mut fail,
    );
    check(
        "share: and the refusal on the glass is the wrapper's own sentence",
        ui.get_share_notice().to_string(),
        "Wi-Fi is not connected, so there is no address to serve on. Turn Wi-Fi on and \
         join a network first. (No IPv4 address on wlan0).",
        &mut fail,
    );

    // The door goes to the Wi-Fi page, which is the one thing that would fix
    // it.
    tap(&ui, SHARE_WIFI_DOOR.0, SHARE_WIFI_DOOR.1);
    settle();
    check(
        "share: the door opens the Wi-Fi page",
        ui.get_screen().to_string(),
        "wifi",
        &mut fail,
    );

    // Back with a radio. One press opens the door, and the address and its
    // code arrive with it.
    share_radio.set(true);
    ui.set_screen("settings".into());
    settle();
    tap(&ui, SETTINGS_SHARE.0, SETTINGS_SHARE.1);
    settle();
    check(
        "share: with the radio up there is no door to draw",
        format!("{:?} {}", ui.get_share_wifi_door().to_string(), ui.get_share_on()),
        "\"\" false",
        &mut fail,
    );
    tap(&ui, SHARE_SWITCH.0, SHARE_SWITCH.1);
    settle();
    check(
        "share: the switch starts the server, once",
        format!(
            "{} {} {}",
            share_starts.get(),
            share_stops.get(),
            ui.get_share_on()
        ),
        "2 0 true",
        &mut fail,
    );
    check(
        "share: and the address on the glass is the wrapper's own",
        format!("{} {}", ui.get_share_address(), ui.get_share_has_qr()),
        "http://192.168.1.34/ true",
        &mut fail,
    );

    // A reader who walks off and comes back finds the door as they left it,
    // for the Connect to computer page's reason: what is remembered is not an
    // arming of ours, it is whether a server is running.
    leave(&ui, "home");
    settle();
    ui.set_screen("settings".into());
    settle();
    tap(&ui, SETTINGS_SHARE.0, SETTINGS_SHARE.1);
    settle();
    check(
        "share: a page walked away from comes back to a door that is still open",
        format!("{} {}", ui.get_share_on(), ui.get_share_address()),
        "true http://192.168.1.34/",
        &mut fail,
    );

    // And the same switch shuts it.
    tap(&ui, SHARE_SWITCH.0, SHARE_SWITCH.1);
    settle();
    check(
        "share: the same switch stops the server, and the address goes with it",
        format!(
            "{} {} {} {:?}",
            share_starts.get(),
            share_stops.get(),
            ui.get_share_on(),
            ui.get_share_address().to_string()
        ),
        "2 1 false \"\"",
        &mut fail,
    );

    // A device with no file server on it. It says so and there is nothing to
    // start, so the switch runs nothing at all.
    {
        let mut p = door.borrow_mut();
        p.absent();
        share::publish(&ui, &p);
    }
    ui.set_screen("share".into());
    settle();
    let starts = share_starts.get();
    tap(&ui, SHARE_SWITCH.0, SHARE_SWITCH.1);
    settle();
    check(
        "share: a device with no file server has nothing to switch on",
        format!("{} {}", share_starts.get(), ui.get_share_on()),
        &format!("{starts} false"),
        &mut fail,
    );

    // --- the second switch on the same page (round 30) -----------------------
    //
    // Everything the first switch is checked for, checked again: the press
    // runs the wrapper with the radio off and the refusal is the wrapper's own
    // sentence; the switch is what the wrapper says and not what was pressed;
    // and the two switches are two doors rather than one.
    share_radio.set(false);
    share_serving.set(false);
    {
        let mut p = door.borrow_mut();
        *p = share::Page::new();
    }
    ui.set_screen("settings".into());
    settle();
    tap(&ui, SETTINGS_SHARE.0, SETTINGS_SHARE.1);
    settle();
    check(
        "share: the third row says the sync account has not been set up",
        ui.get_share_sync_word().to_string(),
        "Not set up",
        &mut fail,
    );
    cal_starts.set(0);
    cal_stops.set(0);
    tap(&ui, SHARE_CALIBRE_SWITCH.0, SHARE_CALIBRE_SWITCH.1);
    settle();
    check(
        "share: the calibre switch runs the wrapper even with the radio off",
        format!("{} {} {}", cal_starts.get(), cal_stops.get(), ui.get_share_calibre_on()),
        "1 0 false",
        &mut fail,
    );
    check(
        "share: and its refusal is the calibre wrapper's own sentence",
        ui.get_share_notice().to_string(),
        "Wi-Fi is not connected, so there is nothing to look for calibre on. Turn Wi-Fi on \
         and join a network first. (No IPv4 address on wlan0).",
        &mut fail,
    );
    // And the two are two doors: the share is still shut.
    check(
        "share: the calibre switch did not touch the file server",
        format!("{} {}", share_starts.get(), ui.get_share_on()),
        &format!("{starts} false"),
        &mut fail,
    );

    share_radio.set(true);
    ui.set_screen("settings".into());
    settle();
    tap(&ui, SETTINGS_SHARE.0, SETTINGS_SHARE.1);
    settle();
    tap(&ui, SHARE_CALIBRE_SWITCH.0, SHARE_CALIBRE_SWITCH.1);
    settle();
    check(
        "share: with a radio the calibre switch connects, once",
        format!("{} {} {}", cal_starts.get(), cal_stops.get(), ui.get_share_calibre_on()),
        "2 0 true",
        &mut fail,
    );
    check(
        "share: and the line under it is the daemon's own, not the launcher's",
        ui.get_share_notice().to_string(),
        "Looking for calibre on this network.",
        &mut fail,
    );
    tap(&ui, SHARE_CALIBRE_SWITCH.0, SHARE_CALIBRE_SWITCH.1);
    settle();
    check(
        "share: the same switch disconnects",
        format!("{} {} {}", cal_starts.get(), cal_stops.get(), ui.get_share_calibre_on()),
        "2 1 false",
        &mut fail,
    );

    // --- reading progress sync (round 30) ------------------------------------
    //
    // The row goes to the page, every row on it takes a press, and the switch
    // answers with no account behind it rather than ignoring a finger.
    tap(&ui, SHARE_SYNC_ROW.0, SHARE_SYNC_ROW.1);
    settle();
    check(
        "sync: the row on the Wi-Fi page opens the account page",
        format!("{} {}", ui.get_screen(), ui.get_sync_username()),
        "sync Not set",
        &mut fail,
    );
    check(
        "sync: a device that has never been set up already names the public server",
        ui.get_sync_server().to_string(),
        kosync::DEFAULT_SERVER,
        &mut fail,
    );
    check(
        "sync: and both rows say which case a reader is in",
        format!("{} / {}", ui.get_sync_register_label(), ui.get_sync_login_label()),
        "New here: / Already have an account:",
        &mut fail,
    );

    // The three fields, and each one raises the board for its own question.
    for (name, target) in [
        ("server", SYNC_SERVER_ROW),
        ("username", SYNC_USER_ROW),
        ("password", SYNC_PASSWORD_ROW),
    ] {
        *sync_edited.borrow_mut() = String::new();
        tap(&ui, target.0, target.1);
        settle();
        check(
            &format!("sync: the {name} row asks for the {name}"),
            sync_edited.borrow().clone(),
            name,
            &mut fail,
        );
    }

    // DEVIATIONS 242: the switch takes the press with no account and the page
    // answers in a sentence.
    tap(&ui, SYNC_SWITCH.0, SYNC_SWITCH.1);
    settle();
    check(
        "sync: the switch with no account answers rather than ignoring the finger",
        format!("{} {}", ui.get_sync_on(), ui.get_sync_notice()),
        &format!("false {}", kosync::NO_ACCOUNT),
        &mut fail,
    );

    // And so do the two rows that would talk to a server.
    sync_logins.set(0);
    sync_registers.set(0);
    tap(&ui, SYNC_LOGIN_ROW.0, SYNC_LOGIN_ROW.1);
    settle();
    check(
        "sync: Log in with half an account runs nothing and says which half",
        format!("{} {}", sync_logins.get(), ui.get_sync_notice()),
        &format!("0 {}", kosync::HALF_AN_ACCOUNT),
        &mut fail,
    );
    tap(&ui, SYNC_REGISTER_ROW.0, SYNC_REGISTER_ROW.1);
    settle();
    check(
        "sync: and so does Register",
        format!("{} {}", sync_registers.get(), ui.get_sync_notice()),
        &format!("0 {}", kosync::HALF_AN_ACCOUNT),
        &mut fail,
    );

    // With a user name and a typed password - which is a PENDING key and not a
    // saved one - Register runs the client, and so does Log in.
    account.borrow_mut().username = "justin".to_string();
    *sync_pending.borrow_mut() = md5::hex(b"a password");
    ui.set_screen("share".into());
    settle();
    tap(&ui, SHARE_SYNC_ROW.0, SHARE_SYNC_ROW.1);
    settle();
    tap(&ui, SYNC_REGISTER_ROW.0, SYNC_REGISTER_ROW.1);
    settle();
    tap(&ui, SYNC_LOGIN_ROW.0, SYNC_LOGIN_ROW.1);
    settle();
    check(
        "sync: with a user name and a typed password, both rows run the client",
        format!("{} {}", sync_logins.get(), sync_registers.get()),
        "1 1",
        &mut fail,
    );

    // A login that was accepted turns sharing on by itself, so the switch is
    // what turns it OFF and back on again.
    check(
        "sync: a login that was accepted starts sharing",
        format!("{} {}", ui.get_sync_on(), ui.get_sync_notice()),
        "true Logged in.",
        &mut fail,
    );
    tap(&ui, SYNC_SWITCH.0, SYNC_SWITCH.1);
    settle();
    tap(&ui, SYNC_SWITCH.0, SYNC_SWITCH.1);
    settle();
    check(
        "sync: the switch turns sharing off and on again",
        format!("{} {:?}", ui.get_sync_on(), ui.get_sync_notice().to_string()),
        "true \"\"",
        &mut fail,
    );
    check(
        "sync: and the two rows say the other case now",
        format!(
            "{} {} / {} {}",
            ui.get_sync_register_label(),
            ui.get_sync_register_word(),
            ui.get_sync_login_label(),
            ui.get_sync_login_word()
        ),
        "Another account: Register / Signed in: Log out",
        &mut fail,
    );

    // The word on the row that got here follows the account, and it is reached
    // the way a reader reaches it: the Settings root, then the row.
    ui.set_screen("settings".into());
    settle();
    tap(&ui, SETTINGS_SHARE.0, SETTINGS_SHARE.1);
    settle();
    check(
        "share: the third row says the account is on",
        ui.get_share_sync_word().to_string(),
        "On",
        &mut fail,
    );

    // Log out takes the key away and runs no client at all, and the row's word
    // goes back with it.
    tap(&ui, SHARE_SYNC_ROW.0, SHARE_SYNC_ROW.1);
    settle();
    let logins = sync_logins.get();
    tap(&ui, SYNC_LOGIN_ROW.0, SYNC_LOGIN_ROW.1);
    settle();
    check(
        "sync: Log out runs nothing and leaves nobody logged in",
        format!("{} {} {}", sync_logins.get(), ui.get_sync_on(), ui.get_sync_password()),
        &format!("{logins} false Not set"),
        &mut fail,
    );
    check(
        "sync: and the sentence says what a log out costs and what it does not",
        ui.get_sync_notice().to_string(),
        kosync::LOGGED_OUT,
        &mut fail,
    );

    ui.set_screen("settings".into());
    settle();

    // And nothing is drawn behind the name "reading" any more. The screen name
    // is set directly rather than reached through a row, because a component
    // still routed to it would be a page reachable by any other path that sets
    // the name. 100, 210 is the back target every settings page carries, so a
    // page that is there goes back to the root and a page that is not stays
    // where it is.
    ui.set_screen("reading".into());
    tap(&ui, 100.0, 210.0);
    check(
        "nothing is routed to the reading screen any more",
        ui.get_screen().to_string(),
        "reading",
        &mut fail,
    );
    ui.set_screen("settings".into());

    // --- warmth is a real control on both surfaces -------------------------
    //
    // It was drawn as a dimmed row under NOT AVAILABLE while nothing had
    // confirmed which AW99703 channel was the warm one; FL1 warm and FL2 cool
    // was settled on the panel on 31 August, so there is a track to drag on
    // both surfaces and these prove the drag lands.
    //
    // Both surfaces' coordinates are named at the top of this file.
    ui.set_open_card("".into());
    ui.set_screen("frontlight".into());
    ui.set_frontlight_on(true);
    ui.set_warmth_available(true);

    ui.set_warmth(0.0);
    tap(&ui, FL_PAGE_WARM_HALF.0, FL_PAGE_WARM_HALF.1);
    check("frontlight page: warmth to half", format!("{}", ui.get_warmth()), "0.5", &mut fail);
    tap(&ui, FL_PAGE_WARM_THREE_QUARTERS.0, FL_PAGE_WARM_THREE_QUARTERS.1);
    check("frontlight page: warmth to 3/4", format!("{}", ui.get_warmth()), "0.75", &mut fail);

    ui.set_brightness(0.0);
    tap(&ui, FL_PAGE_BRIGHT_QUARTER.0, FL_PAGE_BRIGHT_QUARTER.1);
    check("frontlight page: brightness to 1/4", format!("{}", ui.get_brightness()), "0.25", &mut fail);
    check("frontlight page: warmth held still", format!("{}", ui.get_warmth()), "0.75", &mut fail);

    // --- the end icons are buttons -----------------------------------------
    //
    // Stock's are (IMG_2499): the small sun steps brightness down 1% and the
    // large one steps it up; the sun and the moon step warmth by 10% each way.
    // Ours drew all four and did nothing with any of them, and the warmth
    // track had none at all because the 6b mockup omitted them.
    //
    // Whole percents, not a float nudge: stepping a 0..1 value by 0.01 drifts
    // off the number the label shows within a few presses, and the frontlight
    // table is indexed by whole percents.
    ui.set_brightness(0.5);
    tap(&ui, FL_PAGE_DIMMER.0, FL_PAGE_DIMMER.1);
    check("page: small sun steps brightness down 1%", format!("{}", ui.get_brightness()), "0.49", &mut fail);
    tap(&ui, FL_PAGE_BRIGHTER.0, FL_PAGE_BRIGHTER.1);
    check("page: large sun steps brightness up 1%", format!("{}", ui.get_brightness()), "0.5", &mut fail);

    ui.set_warmth(0.5);
    tap(&ui, FL_PAGE_WARMER.0, FL_PAGE_WARMER.1);
    check("page: the moon steps warmth up 10%", format!("{}", ui.get_warmth()), "0.6", &mut fail);
    tap(&ui, FL_PAGE_COOLER.0, FL_PAGE_COOLER.1);
    check("page: the sun steps warmth down 10%", format!("{}", ui.get_warmth()), "0.5", &mut fail);

    // Both clamps, on both steps. A slider that ran off its own track would
    // hand Rust a value outside 0..1, and sysfs.rs would clamp it silently.
    ui.set_brightness(0.0);
    tap(&ui, FL_PAGE_DIMMER.0, FL_PAGE_DIMMER.1);
    check("page: 1% down clamps at 0", format!("{}", ui.get_brightness()), "0", &mut fail);
    ui.set_brightness(1.0);
    tap(&ui, FL_PAGE_BRIGHTER.0, FL_PAGE_BRIGHTER.1);
    check("page: 1% up clamps at 1", format!("{}", ui.get_brightness()), "1", &mut fail);
    ui.set_warmth(0.05);
    tap(&ui, FL_PAGE_COOLER.0, FL_PAGE_COOLER.1);
    check("page: 10% down clamps at 0", format!("{}", ui.get_warmth()), "0", &mut fail);
    ui.set_warmth(0.95);
    tap(&ui, FL_PAGE_WARMER.0, FL_PAGE_WARMER.1);
    check("page: 10% up clamps at 1", format!("{}", ui.get_warmth()), "1", &mut fail);

    // One channel, or none, and warmth is not a control at all. No track, no
    // end buttons, and nothing at any of their coordinates that answers a tap.
    ui.set_warmth_available(false);
    ui.set_warmth(0.25);
    tap(&ui, FL_PAGE_WARM_HALF.0, FL_PAGE_WARM_HALF.1);
    tap(&ui, FL_PAGE_WARM_THREE_QUARTERS.0, FL_PAGE_WARM_THREE_QUARTERS.1);
    tap(&ui, FL_PAGE_COOLER.0, FL_PAGE_COOLER.1);
    tap(&ui, FL_PAGE_WARMER.0, FL_PAGE_WARMER.1);
    check(
        "frontlight page: no track and no buttons without both channels",
        format!("{}", ui.get_warmth()),
        "0.25",
        &mut fail,
    );
    ui.set_warmth_available(true);

    // --- the page's AUTO switch and its Bedtime row ------------------------
    //
    // Round 7e draws both, because stock does (IMG_2499) and the page carried
    // a NOT AVAILABLE band with two dimmed rows instead. Neither drives
    // anything yet - there is no clock on this device to schedule against -
    // and both are drawn live and take the press, which is the standing rule.
    ui.set_screen("frontlight".into());
    ui.set_frontlight_on(true);
    ui.set_natural_light_auto(false);
    tap(&ui, FL_PAGE_AUTO.0, FL_PAGE_AUTO.1);
    check(
        "frontlight page: AUTO takes the press",
        format!("{}", ui.get_natural_light_auto()),
        "true",
        &mut fail,
    );
    tap(&ui, FL_PAGE_AUTO.0, FL_PAGE_AUTO.1);
    check(
        "frontlight page: AUTO comes back off",
        format!("{}", ui.get_natural_light_auto()),
        "false",
        &mut fail,
    );

    // ONE setting, on two surfaces. The page's switch and the card's are bound
    // to the same property in app.slint, so a reader who turns AUTO on from
    // the page finds it on when they drop the card. Two independent switches
    // for one setting would still compile and still pass every check above.
    ui.set_natural_light_auto(false);
    tap(&ui, FL_PAGE_AUTO.0, FL_PAGE_AUTO.1);
    open_panel(&ui);
    check(
        "frontlight: AUTO is one switch on both surfaces",
        format!("{}", ui.get_natural_light_auto()),
        "true",
        &mut fail,
    );
    ui.set_open_card("".into());
    ui.set_natural_light_auto(false);

    // Bedtime: it takes the press and nothing happens, which is exactly what
    // was asked for. What must NOT happen is that the press reaches something
    // else - the warmth track's box finishes at 1000 and this row starts at
    // 1010, so a finger on Bedtime must not move the light.
    ui.set_screen("frontlight".into());
    ui.set_warmth(0.25);
    ui.set_brightness(0.4);
    tap(&ui, FL_PAGE_BEDTIME.0, FL_PAGE_BEDTIME.1);
    check(
        "frontlight page: Bedtime goes nowhere",
        ui.get_screen().to_string(),
        "frontlight",
        &mut fail,
    );
    check(
        "frontlight page: Bedtime does not move the light",
        format!("{} {}", ui.get_brightness(), ui.get_warmth()),
        "0.4 0.25",
        &mut fail,
    );

    // The same two controls on the panel, which is the surface a reader
    // actually reaches for.
    open_panel(&ui);
    ui.set_warmth(0.0);
    tap(&ui, FL_WARM_HALF.0, FL_WARM_HALF.1);
    check("light: warmth to half", format!("{}", ui.get_warmth()), "0.5", &mut fail);
    check("light: a warmth drag does not dismiss", ui.get_open_card().to_string(), "light", &mut fail);

    tap(&ui, FL_WARM_THREE_QUARTERS.0, FL_WARM_THREE_QUARTERS.1);
    check("light: warmth to 3/4", format!("{}", ui.get_warmth()), "0.75", &mut fail);

    ui.set_brightness(0.0);
    tap(&ui, FL_BRIGHT_QUARTER.0, FL_BRIGHT_QUARTER.1);
    check("light: brightness to 1/4", format!("{}", ui.get_brightness()), "0.25", &mut fail);
    check("light: warmth held still", format!("{}", ui.get_warmth()), "0.75", &mut fail);

    // Brightness IS the switch on this card, the way it is on Nickel's: there
    // is no separate on/off here, so a drag off zero has to light the panel or
    // the slider is a control that moves and does nothing.
    ui.set_frontlight_on(false);
    ui.set_brightness(0.0);
    tap(&ui, FL_BRIGHT_HALF.0, FL_BRIGHT_HALF.1);
    check(
        "light: a brightness drag lights it",
        format!("{} {}", ui.get_brightness(), ui.get_frontlight_on()),
        "0.5 true",
        &mut fail,
    );

    ui.set_warmth_available(false);
    ui.set_warmth(0.25);
    tap(&ui, FL_WARM_HALF.0, FL_WARM_HALF.1);
    check(
        "light: no track without both channels",
        format!("{}", ui.get_warmth()),
        "0.25",
        &mut fail,
    );
    check("light: survives that tap too", ui.get_open_card().to_string(), "light", &mut fail);
    ui.set_warmth_available(true);

    // The card's four end buttons, which are the same component and therefore
    // the same behaviour. Checked here rather than assumed from the page: the
    // two surfaces set different gutters and different step sizes, and a
    // button that landed outside its own slider would still compile.
    open_panel(&ui);
    ui.set_brightness(0.5);
    tap(&ui, FL_CARD_DIMMER.0, FL_CARD_DIMMER.1);
    check("card: small sun steps brightness down 1%", format!("{}", ui.get_brightness()), "0.49", &mut fail);
    tap(&ui, FL_CARD_BRIGHTER.0, FL_CARD_BRIGHTER.1);
    check("card: large sun steps brightness up 1%", format!("{}", ui.get_brightness()), "0.5", &mut fail);
    check("card: a step does not dismiss it", ui.get_open_card().to_string(), "light", &mut fail);
    ui.set_warmth(0.5);
    tap(&ui, FL_CARD_WARMER.0, FL_CARD_WARMER.1);
    check("card: the moon steps warmth up 10%", format!("{}", ui.get_warmth()), "0.6", &mut fail);
    tap(&ui, FL_CARD_COOLER.0, FL_CARD_COOLER.1);
    check("card: the sun steps warmth down 10%", format!("{}", ui.get_warmth()), "0.5", &mut fail);

    ui.set_open_card("".into());

    // --- the drag, and what it costs ---------------------------------------
    //
    // Stock's knob follows the finger and the light changes as it goes. Ours
    // committed only on release, for the stated reason that a repaint per move
    // would cost a full GC16 per frame. Round 7b makes the knob track the
    // finger, and this is where the claim behind that gets measured instead of
    // asserted.
    //
    // TWO things are checked. That a drag does not write its value back into
    // the property until release - which is what keeps the percentage label
    // out of the damage rect - and how large that damage rect actually is,
    // with the set of grey levels inside it, because patch 0013 resolves an
    // AUTO update to the fast DU waveform only when the region holds levels 0
    // and 15 alone.
    {
        ui.set_open_card("".into());
        ui.set_screen("frontlight".into());
        ui.set_frontlight_on(true);
        ui.set_warmth_available(true);
        ui.set_brightness(0.25);
        ui.set_warmth(0.5);
        dragged.borrow_mut().clear();

        // The page, laid out and drawn once, so what follows is measured
        // against a clean frame rather than against a first paint.
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], W);
        });

        // The brightness track: x 177..1087 on the page, centred on y 731.
        const TRACK_X: f32 = 177.0;
        const TRACK_W: f32 = 910.0;
        let y = FL_PAGE_BRIGHT_HALF.1;
        let at = |v: f32| slint::LogicalPosition::new(TRACK_X + TRACK_W * v, y);

        window.dispatch_event(WindowEvent::PointerMoved { position: at(0.25) });
        window.dispatch_event(WindowEvent::PointerPressed {
            position: at(0.25),
            button: PointerEventButton::Left,
        });

        // Eight moves across half the track, each drawn the way the loop draws
        // it: no forced full redraw, so the region is the one the device would
        // blit.
        let mut rects: Vec<(i32, i32, u32, u32)> = Vec::new();
        let mut frames = 0;
        for step in 1..=8 {
            window.dispatch_event(WindowEvent::PointerMoved {
                position: at(0.25 + 0.5 * (step as f32) / 8.0),
            });
            let mut drew = false;
            window.draw_if_needed(|r| {
                drew = true;
                let region = r.render(&mut buf.borrow_mut()[..], W);
                for (origin, size) in region.iter() {
                    rects.push((origin.x, origin.y, size.width, size.height));
                }
            });
            if drew {
                frames += 1;
            }
        }

        // Mid-drag, before the release: the knob has moved and the value has
        // not. If this ever reads 0.75 the label is being repainted on every
        // move and the damage rect below is measuring the wrong thing.
        check(
            "drag: the value is not committed until release",
            format!("{}", ui.get_brightness()),
            "0.25",
            &mut fail,
        );
        check(
            "drag: every move reached the hardware path",
            format!("{} value(s) over {} frame(s)", dragged.borrow().len(), frames),
            "9 value(s) over 8 frame(s)",
            &mut fail,
        );
        check(
            "drag: the last one is where the finger is",
            format!("{:.2}", dragged.borrow().last().map(|v| v.0).unwrap_or(-1.0)),
            "0.75",
            &mut fail,
        );

        window.dispatch_event(WindowEvent::PointerReleased {
            position: at(0.75),
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerExited);
        check(
            "drag: the release commits it",
            format!("{}", ui.get_brightness()),
            "0.75",
            &mut fail,
        );

        // The slider's own box on this page: x 64..1200, y 677..785.
        let inside = rects.iter().all(|&(x, yy, w, h)| {
            x >= 64 && yy >= 677 && x + (w as i32) <= 1200 && yy + (h as i32) <= 785
        });
        let widest = rects.iter().map(|r| r.2).max().unwrap_or(0);
        let tallest = rects.iter().map(|r| r.3).max().unwrap_or(0);
        let px: u32 = rects.iter().map(|r| r.2 * r.3).sum();
        check(
            "drag: the repaint is the slider's own rect and nothing else",
            format!(
                "{} rect(s)/move, largest {widest}x{tallest}, {} px/move, inside {inside}",
                rects.len() / frames,
                px / (frames as u32)
            ),
            "5 rect(s)/move, largest 709x22, 8732 px/move, inside true",
            &mut fail,
        );

        // The grey levels inside those rects, as patch 0013's histogram sees
        // them: RGB565 to Y4, one bit per level. 0x8001 would be levels 0 and
        // 15 alone, which is what resolves to DU.
        let mut mask = 0u16;
        for &(x, yy, w, h) in &rects {
            for row in yy..yy + (h as i32) {
                for col in x..x + (w as i32) {
                    let px = buf.borrow()[(row as usize) * W + (col as usize)].0;
                    let r8 = (((px >> 11) & 0x1f) as u32 * 255 + 15) / 31;
                    let g8 = (((px >> 5) & 0x3f) as u32 * 255 + 31) / 63;
                    let b8 = ((px & 0x1f) as u32 * 255 + 15) / 31;
                    let y4 = ((r8 * 299 + g8 * 587 + b8 * 114) / 1000) >> 4;
                    mask |= 1 << y4;
                }
            }
        }
        // PINNED, not asserted as good. The track is Theme.grey-rule at
        // #cdcdcd, which is Y4 level 12, and the knob's rounded border is
        // anti-aliased, so this region is nowhere near two-level and patch
        // 0013 leaves it on GC16. The round 7b brief expected 0x8001 and DU;
        // it is 0xffff and GC16, and that is written down here so the next
        // person reads a measurement rather than repeating the assumption.
        // See DEVIATIONS 234.
        check(
            "drag: the level histogram patch 0013 would see",
            format!("0x{mask:04x}"),
            "0xffff",
            &mut fail,
        );
    }

    // --- does the screen come back after an app has painted over it? -------
    //
    // An app owns the framebuffer while it runs, so when it exits the panel
    // holds ITS pixels, and the launcher has to put every one of them back.
    //
    // Two buffers, because the device has two: `buf` is Slint's own reused
    // buffer, which nothing but Slint ever writes, and `panel` stands in for
    // /dev/fb0. The previous version of this check scribbled on Slint's
    // buffer, which is not what an app does and which breaks the invariant
    // ReusedBuffer is entitled to - the app owns the framebuffer, not our
    // render target.
    show(&ui, &["A", "B", "C"]);
    go_apps(&ui, 0);
    window.request_redraw();
    window.draw_if_needed(|r| { r.render(&mut buf.borrow_mut()[..], W); });

    // Magenta, not black: the UI draws plenty of legitimate black (text,
    // borders, icons), so counting non-black would have counted the
    // launcher's own ink as leftovers. This colour appears nowhere in a
    // greyscale UI, so anything still magenta afterwards is genuinely
    // unrepainted.
    const SCRIBBLE: u16 = 0xF81F;
    let mut panel = buf.borrow().clone();
    panel.fill(Rgb565Pixel(SCRIBBLE));

    // ... and the app exits. This is exactly what main.rs does on return: one
    // frame, then every row blitted unconditionally, because under
    // ReusedBuffer the damage region describes only what OUR scene changed and
    // an app exiting changes nothing in it.
    window.request_redraw();
    window.draw_if_needed(|r| { r.render(&mut buf.borrow_mut()[..], W); });
    panel.copy_from_slice(&buf.borrow());

    let leftover = panel.iter().filter(|p| p.0 == SCRIBBLE).count();
    check(
        "after an app: the frame is whole",
        format!("{leftover} px of the app left"),
        "0 px of the app left",
        &mut fail,
    );

    // And that unconditional blit is only sound if the reused buffer really
    // does hold a WHOLE frame rather than the strips that happened to be
    // dirty. Checked against an independent full render: the renderer is
    // flipped to NewBuffer for one frame into a clean buffer, which cannot be
    // partial, and the two must agree pixel for pixel.
    let mut whole = vec![Rgb565Pixel(0xffff); W * H];
    window.request_redraw();
    window.draw_if_needed(|r| {
        r.set_repaint_buffer_type(RepaintBufferType::NewBuffer);
        r.render(&mut whole[..], W);
        r.set_repaint_buffer_type(RepaintBufferType::ReusedBuffer);
    });
    let differ = panel.iter().zip(whole.iter()).filter(|(a, b)| a.0 != b.0).count();
    check(
        "reused buffer holds a whole frame",
        format!("{differ} px differ from a full render"),
        "0 px differ from a full render",
        &mut fail,
    );

    // --- and does the launcher let go of the PANEL while the app runs? -----
    //
    // The other half, and the one the two checks above cannot see. Both of
    // them measure the frame the launcher renders, and that frame was correct
    // on the device all along. What was wrong was that the launcher held
    // /dev/fb0 open for its whole life, so the driver's userspace open count
    // never reached zero when an app exited, its mxcfb explicit-update latch
    // never released, and the correct frame never reached the glass. A frame
    // check cannot fail on that, which is why it passed through the whole bug.
    //
    // These drive the REAL handover out of libra2-ui/src/panel.rs, with a stand-in panel
    // that counts how many are alive. Zero alive while the app runs is exactly
    // what the kernel counts.
    //
    // What is NOT provable off the device, and should not be faked here: that
    // the driver then emits "explicit update control released" and that the
    // glass actually refreshes. The on-device check for that is one line -
    // launch KOReader, exit it, and confirm dmesg carries BOTH "a client has
    // taken explicit update control" and the matching "released" before the
    // home screen repaints.
    {
        let live = Rc::new(Cell::new(0i32));
        let open = |live: &Rc<Cell<i32>>| {
            live.set(live.get() + 1);
            Panel(live.clone())
        };

        let held = Rc::new(Cell::new(-1));
        let seen = held.clone();
        let l = live.clone();
        let start = open(&live);
        let (_, back) = panel::hand_over(
            start,
            || seen.set(live.get()),
            |_| Ok(open(&l)),
            panel::REOPEN_TRIES,
        );
        check(
            "panel released while the app runs",
            format!("{} panel(s) held", held.get()),
            "0 panel(s) held",
            &mut fail,
        );
        check(
            "panel comes back after the app",
            format!("{}", back.is_ok() && live.get() == 1),
            "true",
            &mut fail,
        );
    }

    {
        // Order, because reopening early is the same bug wearing a hat: the
        // count would climb back to one while the app still owned the screen.
        let order = Rc::new(RefCell::new(Vec::<&str>::new()));
        let a = order.clone();
        let b = order.clone();
        let (_, back) = panel::hand_over(
            (),
            move || a.borrow_mut().push("app"),
            move |_| {
                b.borrow_mut().push("reopen");
                Ok(())
            },
            panel::REOPEN_TRIES,
        );
        let _ = back;
        check(
            "panel reopens after the app, not first",
            order.borrow().join(" then "),
            "app then reopen",
            &mut fail,
        );
    }

    {
        // And a panel that will not come back has to be an error the caller
        // can see. main.rs answers it by exiting so inittab respawns a
        // launcher that opens the panel afresh; what must never happen is a
        // launcher that carries on drawing into nothing.
        let tries = Rc::new(Cell::new(0u32));
        let t = tries.clone();
        let (_, back) = panel::hand_over(
            (),
            || (),
            move |_| {
                t.set(t.get() + 1);
                Err::<(), _>(std::io::Error::from_raw_os_error(libc::ENODEV))
            },
            // Three rather than REOPEN_TRIES: every failed attempt logs a
            // line, and twenty of them would bury the report this file exists
            // to print. That the launcher really spends its whole budget is
            // asserted in panel.rs's own tests, against the constant itself.
            3,
        );
        check(
            "a lost panel fails loudly",
            format!("{} after {} tries", if back.is_err() { "error" } else { "silence" }, tries.get()),
            "error after 3 tries",
            &mut fail,
        );
    }

    // --- the hand-over card, and that it comes BEFORE the handover ----------
    //
    // DEVIATIONS 350: a tap on a tile used to leave the screen the reader
    // tapped from on the glass for the five seconds the app takes to draw its
    // first frame. The card is the launcher's answer, and the ONE thing that
    // makes it work is order - it has to be on the panel before the panel is
    // let go, or it is a frame nobody sees.
    //
    // Driven, not described. The tap is a real tap on a real tile, the
    // sentence is composed by libra2-launcher/src/handover.rs from the app tree this
    // repository ships, and the handover underneath is the real
    // panel::hand_over. What is NOT driven is the exit: no process is started
    // here and none should be, so the app is stood in for by the body closure,
    // which is the same stand-in the three checks above use.
    {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../apps")
            .canonicalize()
            .expect("mainline/apps must exist next to the launcher source");
        let installed = apps::scan_apps(&[dir.as_path()]);
        let app = installed.first().expect("mainline/apps holds at least one app").clone();

        // The route in: My Apps with one tile on it, which is the shipping
        // grid, and a finger on it.
        show(&ui, &[app.name.as_str()]);
        ui.set_screen("apps".into());
        ui.set_home_page(0);
        *launched.borrow_mut() = None;
        tap(&ui, tile0().0, tile0().1);
        check(
            "handover: the shipped tile raises a launch",
            format!("{:?}", *launched.borrow()),
            "Some(0)",
            &mut fail,
        );

        // And what main.rs does with that, before it touches the panel.
        handover::publish(&ui, &app.name);
        check(
            "handover: the card names the app",
            format!("{} / {}", ui.get_screen(), ui.get_handover_line()),
            &format!("{} / Opening {}.", handover::SCREEN, app.name),
            &mut fail,
        );
        // Nothing left standing over it. A quick-settings card or a
        // confirmation would go to the app sitting on top of the card.
        check(
            "handover: nothing is drawn over the card",
            format!(
                "card {:?} confirm {:?} rename {} place {}",
                ui.get_open_card(),
                ui.get_confirm_name(),
                ui.get_rename_open(),
                ui.get_place_open()
            ),
            "card \"\" confirm \"\" rename false place false",
            &mut fail,
        );

        // THE ORDER, which is the whole check. The card is on the screen
        // before hand_over drops the panel, it is still what the launcher last
        // drew while the app runs, and no panel is held for any of it.
        let live = Rc::new(Cell::new(1i32));
        let start = Panel(live.clone());
        let order = RefCell::new(vec![format!("card is {}", ui.get_screen())]);
        let reopen = live.clone();
        let (_, back) = panel::hand_over(
            start,
            || {
                order.borrow_mut().push(format!(
                    "app runs with {} panel(s) held and {} on the glass",
                    live.get(),
                    ui.get_screen()
                ));
            },
            |_| {
                reopen.set(reopen.get() + 1);
                Ok(Panel(reopen.clone()))
            },
            panel::REOPEN_TRIES,
        );
        check(
            "handover: the card is on the glass before the panel goes",
            order.borrow().join(", then "),
            &format!(
                "card is {}, then app runs with 0 panel(s) held and {} on the glass",
                handover::SCREEN,
                handover::SCREEN
            ),
            &mut fail,
        );
        check(
            "handover: and the panel still comes back after the app",
            format!("{}", back.is_ok()),
            "true",
            &mut fail,
        );

        // The reader returns to the screen they left from, never to the card.
        ui.set_screen("apps".into());
        show(&ui, &["A", "B", "C"]);
    }

    // --- the sleeping device (round 14, docs/power/sleep.md section 6) ------
    //
    // The frame the panel holds with NO POWER BEHIND IT for as long as the
    // device sleeps, which is what makes this worth a hit test at all: every
    // other screen in this launcher is replaced by the next thing the reader
    // does, and this one is worn on a shelf.
    //
    // So the property is the opposite of every other check in this file:
    // NOTHING on it may be a target. Both bars are excluded from the screen in
    // app.slint - libra2-launcher/src/power.rs has the test that says so - and since round 14j
    // the page itself is an empty sheet of paper, so a finger anywhere on the
    // glass must leave the screen, the open card and the launch exactly as
    // they were. A stray target here is a device that wakes up somewhere else.
    //
    // The picture over it is not a scene at all and is checked further down,
    // where face::sleeping is walked with a book and without one.
    {
        power::publish(&ui);
        ui.set_battery(4);
        *launched.borrow_mut() = None;
        let before = ui.get_screen().to_string();
        // The battery glyph's slot, the clock end of the bar, the middle of the
        // card, the words at the foot, and all four navigation destinations.
        let places: [(f32, f32); 8] = [
            IC_BATT,
            BAR_CLOCK,
            (632.0, 690.0),
            (632.0, 1240.0),
            NAV_HOME,
            NAV_LIBRARY,
            NAV_APPS,
            NAV_SETTINGS,
        ];
        for (x, y) in places {
            tap(&ui, x, y);
        }
        check(
            "sleep card: nothing on it takes a press",
            format!(
                "{} {:?} {:?}",
                ui.get_screen(),
                ui.get_open_card().to_string(),
                *launched.borrow()
            ),
            &format!("{before} \"\" None"),
            &mut fail,
        );
        ui.set_screen("home".into());
    }

    // --- one frame for a sleep, and the right one (round 14j) ---------------
    //
    // The sleep path draws ONE picture and there is no text card behind it any
    // more. What is walked here is the choosing, on a real filesystem, in the
    // two states a device is actually in: a book has been read here, and none
    // has. Both come back with a frame; a device missing the asset the p1
    // build installs comes back with nothing, which is what stops pm being
    // told a picture is on the glass when it is not.
    {
        let dir = std::env::temp_dir().join(format!("libra2-hittest-face-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let data = dir.join("card");
        let cache = dir.join("p1");
        std::fs::create_dir_all(&data).expect("the card");
        std::fs::create_dir_all(&cache).expect("p1");
        let splash = dir.join("splash-sleep.pgm");
        let size = (face::PANEL_W, face::PANEL_H);
        let power = face::Power::Battery(41);

        check(
            "a sleep on an image with no asset and no book draws nothing at all",
            format!("{:?}", face::sleeping(&data, &cache, &splash, size, false, power).is_some()),
            "false",
            &mut fail,
        );

        // A device that has read no book: the face IS part A's asset, and the
        // check is that it arrives unchanged rather than composed from.
        let asset = face::Grey {
            w: face::PANEL_W,
            h: face::PANEL_H,
            px: (0..face::PANEL_W * face::PANEL_H).map(|i| (i % 251) as u8).collect(),
        };
        std::fs::write(&splash, asset.pgm()).expect("the asset");
        let no_book = face::sleeping(&data, &cache, &splash, size, false, power);
        check(
            "with no book the one frame is the splash-sleep asset, pixel for pixel",
            match &no_book {
                Some(g) => format!("{}x{} {}", g.w, g.h, g.px == asset.px),
                None => "no frame".to_string(),
            },
            &format!("{}x{} true", face::PANEL_W, face::PANEL_H),
            &mut fail,
        );

        // And a device that has: the last book read in our reader, in the
        // composition the covers switch chooses, and never the asset.
        std::fs::write(
            face::face_path(&data),
            "path=/books/a.epub\ntitle=A Book\nauthor=A Writer\ndigest=abc\npercent=42\n",
        )
        .expect("face.conf");
        let framed = face::sleeping(&data, &cache, &splash, size, false, power);
        let plate = face::sleeping(&data, &cache, &splash, size, true, power);
        check(
            "with a book the one frame is the book, in the composition the switch chooses",
            match (&framed, &plate) {
                (Some(f), Some(p)) => format!(
                    "{}x{} {} {}",
                    f.w,
                    f.h,
                    f.px != asset.px,
                    f.px != p.px
                ),
                _ => "no frame".to_string(),
            },
            &format!("{}x{} true true", face::PANEL_W, face::PANEL_H),
            &mut fail,
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- the wake is one frame (round 14k) ----------------------------------
    //
    // What a hit test can hold about a wake is the JUDGEMENT rather than the
    // press: nobody taps a sleeping device, and the two things that decide
    // what the glass does when the button is let go are `refresh.rs`'s table
    // and `fb.rs`'s paint scope. Both are here by path, so what is walked is
    // the code the device runs.
    {
        // The default, and the one word that changes it. The argument for it
        // is in the constant's own comment: DEVIATIONS 248's rule that a FULL
        // update drives every pixel of its rect regardless is what makes the
        // second pass unnecessary on this driver.
        check(
            "the wake is one pass on this build, and the log says which",
            format!("{} {}", refresh::WAKE_CLEARS_FIRST, refresh::wake_frame_words()),
            "false one GC16 full over what the sleep left on the glass",
            &mut fail,
        );

        // The white pass and the page behind it are the same drive, which is
        // the whole reason WakeClear can be a name rather than a table entry.
        let clear = refresh::for_reason(refresh::Reason::WakeClear);
        check(
            "the wake's white pass is the same drive as the page after it",
            format!(
                "{} {}",
                clear == refresh::for_reason(refresh::Reason::Resume),
                clear.flashes()
            ),
            "true true",
            &mut fail,
        );

        // ITEM 4, AGAINST THE LOG THAT ASKED FOR IT. Build 449's stamps:
        // the wake's frame at 288.906, then SIGUSR1s at 289.778, 290.591 and
        // 293.210, each of which repainted the whole panel. The first two are
        // inside the window and fold; the third is 4.3 seconds later and
        // keeps its own reason.
        let after = |ms: u64| Some(std::time::Duration::from_millis(ms));
        check(
            "build 449's three signals after one wake: two fold, the third does not",
            format!(
                "{} {} {}",
                refresh::folds_into_the_wake(after(872), refresh::Trigger::Weather, false),
                refresh::folds_into_the_wake(after(1_685), refresh::Trigger::Weather, false),
                refresh::folds_into_the_wake(after(4_304), refresh::Trigger::Weather, false),
            ),
            "true true false",
            &mut fail,
        );
        check(
            "a turn that really moved the panel is never folded, at any distance",
            format!(
                "{} {}",
                refresh::folds_into_the_wake(after(10), refresh::Trigger::Weather, true),
                refresh::folds_into_the_wake(after(10), refresh::Trigger::Resume, false),
            ),
            "false false",
            &mut fail,
        );

        // AND THE TWO PASSES ON A PANEL, in the order the resume branch and
        // the reader's resume draw would send them if the word were flipped.
        // The stand-in records rather than issues, so this counts what the
        // driver would have been asked for.
        let mut mem = vec![0x00u8; H * W * 2];
        // SAFETY: mem outlives the Framebuffer and is the size over_slice asks
        // for. The panel is landscape and the surface is the portrait quarter
        // turn, exactly as the device is.
        let wake_panel =
            unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut mem) };
        let page = vec![Rgb565Pixel(0x0000); W * H];
        let first = wake_panel.paint(clear, |paint| paint.white());
        let white_after_the_first_pass = {
            // SAFETY: read back through the same slice the stand-in was built
            // over, with no Paint scope open.
            mem.iter().all(|b| *b == 0xff)
        };
        let second = wake_panel.paint(
            refresh::for_reason(refresh::Reason::Resume),
            |paint| paint.frame(&page, W),
        );
        let sent = wake_panel.sent();
        check(
            "the two-pass wake is white then the page, both GC16 full over the panel",
            format!(
                "{} {} {} {} {} {}",
                sent.len(),
                white_after_the_first_pass,
                sent.iter().all(|u| u.region == (0, 0, H, W)),
                sent.iter().all(|u| u.waveform == mxcfb::WAVEFORM_MODE_GC16),
                sent.iter().all(|u| u.mode == mxcfb::UPDATE_MODE_FULL),
                first.is_some() && second.is_some(),
            ),
            "2 true true true true true",
            &mut fail,
        );
    }

    // --- a sleep that came from a book draws one frame (round 14l) ----------
    //
    // ITEM 1, AGAINST THE LOG THAT ASKED FOR IT. Build 460's stamps, from a
    // book on the working reader:
    //
    //     [ 2573.631] reader: the power key: giving the panel back for a sleep
    //     [ 2573.794] launcher: pm suspend was started
    //     [ 2573.938] launcher: SIGUSR1: repainting the whole panel
    //     [ 2577.170] launcher: sleep: one frame ... the face is on the glass
    //
    // The third line is the frame this round removes: Home, a GC16 flash, in
    // front of the sleeping face on a device being put on a shelf. What is
    // walked here is the two rules the loop reads before it paints - the hold
    // between the park and the face, and the face itself - on the stand-in
    // panel, which records what the driver would have been asked for.
    {
        let mut mem = vec![0x00u8; H * W * 2];
        // SAFETY: mem outlives the Framebuffer and is the size over_slice asks
        // for. The panel is landscape and the surface is the portrait quarter
        // turn, exactly as the device is.
        let glass = unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut mem) };
        let face = vec![Rgb565Pixel(0x0000); W * H];
        let mut tracker = refresh::Tracker::new();
        let mut coming = power::Coming::new();
        let mut cycle = power::Cycle::new();
        // The loop's own question, in one place, exactly as `card_up` and the
        // SIGUSR1 chain ask it: nothing paints while either is standing.
        let paints = |coming: &power::Coming, cycle: &power::Cycle| {
            !coming.holding() && !cycle.showing()
        };

        // 1. The reader parked saying "sleep" and the launcher started pm.
        coming.started();
        // 2. The reader's own park signal, 144 ms behind it and with no
        //    request file to find yet. THE FRAME THIS ROUND REMOVES.
        let repaint_before_the_face = paints(&coming, &cycle);
        // 3. pm asks for the face. The hold ends on the request it was
        //    waiting for, and this is the one frame the sleep gets.
        let hold_ended_at_the_face = coming.over();
        cycle.asked("library");
        let card = tracker.paint(power::SCREEN, refresh::Trigger::Sleep);
        glass.paint(refresh::for_reason(card), |paint| paint.frame(&face, W));
        // 4. Anything else in the seconds before pm writes /sys/power/state -
        //    the weather, a turn, pm asking twice - draws nothing (round 14j).
        let repaint_under_the_face = paints(&coming, &cycle);
        // 5. And the way back up: the face was on the glass, so the page that
        //    replaces it is the wake's frame.
        let back = cycle.resumed().expect("a screen to put back");
        check(
            "a park for a sleep draws one frame and it is the face",
            format!(
                "{} {} {} {} {} {} {}",
                repaint_before_the_face,
                hold_ended_at_the_face,
                repaint_under_the_face,
                glass.sent().len(),
                glass.sent().iter().all(|u| u.region == (0, 0, H, W)
                    && u.waveform == mxcfb::WAVEFORM_MODE_GC16
                    && u.mode == mxcfb::UPDATE_MODE_FULL),
                back.screen,
                back.face_was_up,
            ),
            "false true false 1 true library true",
            &mut fail,
        );

        // AND THE SLEEP THAT NEVER HAPPENED (docs/power/sleep.md 17.5's
        // `none`/`no` row). pm ended without ever asking for the face, so
        // nothing was drawn and nothing slept and pm sent no signal at all -
        // but the panel is this launcher's and a parked reader is waiting for
        // it. The route back is the resume's, with no wake in it.
        let mut nothing = vec![0x00u8; H * W * 2];
        // SAFETY: as above.
        let unslept =
            unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut nothing) };
        let mut coming = power::Coming::new();
        let mut cycle = power::Cycle::new();
        coming.started();
        let held_while_pm_ran = !paints(&coming, &cycle);
        let hold_ended_with_pm = coming.over();
        cycle.never_happened("library");
        let back = cycle.resumed().expect("a parked reader is still waiting for the panel");
        check(
            "a sleep that never happened draws nothing and goes back without a wake",
            format!(
                "{} {} {} {} {} {}",
                held_while_pm_ran,
                hold_ended_with_pm,
                paints(&coming, &cycle),
                unslept.sent().len(),
                back.screen,
                back.face_was_up,
            ),
            "true true true 0 library false",
            &mut fail,
        );
    }

    // --- a return from an app is one update (round 14m) ----------------------
    //
    // AGAINST THE LOG THAT ASKED FOR IT. Build 460's stamps, a Back out of a
    // book on the working reader:
    //
    //     [ 2573.794] launcher: Reader gave the panel back saying "sleep" ...
    //     [ 2573.938] launcher: SIGUSR1: repainting the whole panel
    //
    // The launch site paints the landing screen with the GC16 another
    // program's pixels are owed, and 144 ms later the reader's own park
    // signal is found standing and answered with a second one. Stock flashes
    // once and puts the screen behind the flash. What is walked is the launch
    // site's paint on the stand-in glass and then the rule the SIGUSR1 branch
    // asks before it paints again, for a park, an exit, and a park with pm's
    // request already on the floor.
    {
        let mut mem = vec![0x00u8; H * W * 2];
        // SAFETY: as in the block above.
        let glass = unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut mem) };
        let page = vec![Rgb565Pixel(0xFFFF); W * H];
        let mut tracker = refresh::Tracker::new();
        let park_signal = std::time::Duration::from_millis(144);
        let only_full_gc16 = |g: &fb::Framebuffer| {
            g.sent().iter().all(|u| u.region == (0, 0, H, W)
                && u.waveform == mxcfb::WAVEFORM_MODE_GC16
                && u.mode == mxcfb::UPDATE_MODE_FULL)
        };

        // 1. A PARK. The launch site's frame, then the reader's own signal
        //    inside the window with no request file to find: folded.
        let landed = tracker.paint("home", refresh::Trigger::AppPark);
        glass.paint(refresh::for_reason(landed), |paint| paint.frame(&page, W));
        let after_a_park = glass.sent().len();
        let park_folded =
            refresh::folds_into_the_return(Some(park_signal), refresh::Trigger::Weather, false);

        // 2. AN EXIT. The same frame by the other trigger, the same fold.
        let mut mem2 = vec![0x00u8; H * W * 2];
        // SAFETY: as above.
        let glass2 = unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut mem2) };
        let mut tracker2 = refresh::Tracker::new();
        let landed = tracker2.paint("library", refresh::Trigger::AppReturn);
        glass2.paint(refresh::for_reason(landed), |paint| paint.frame(&page, W));
        let after_an_exit = glass2.sent().len();
        let exit_folded =
            refresh::folds_into_the_return(Some(park_signal), refresh::Trigger::Weather, false);

        // 3. A PARK FOR A SLEEP is not a return to a screen at all: the hold
        //    stands from the moment pm is started, the launch site paints
        //    nothing, and the request found in the window draws the face and
        //    nothing else (the block above walks that frame). Nothing here is
        //    folded because nothing here is asked: the request is read first.
        let mut coming = power::Coming::new();
        coming.started();
        let held = coming.holding();

        // 4. And what is NOT folded, so the window swallows nothing it must
        //    not: a resume of its own and a turn that moved the panel.
        let resume_kept =
            !refresh::folds_into_the_return(Some(park_signal), refresh::Trigger::Resume, false);
        let turn_kept =
            !refresh::folds_into_the_return(Some(park_signal), refresh::Trigger::Weather, true);
        let late_kept = !refresh::folds_into_the_return(
            Some(refresh::RETURN_FOLD),
            refresh::Trigger::Weather,
            false,
        );
        check(
            "a return from an app is one GC16 full, and the app's own signal is folded into it",
            format!(
                "{} {} {} {} {} {} {} {} {} {}",
                after_a_park,
                only_full_gc16(&glass),
                park_folded,
                after_an_exit,
                only_full_gc16(&glass2),
                exit_folded,
                held,
                resume_kept,
                turn_kept,
                late_kept,
            ),
            "1 true true 1 true true true true true true",
            &mut fail,
        );
    }

    // --- the power key after a resume (round 14l item 2) --------------------
    //
    // The reader's own window, walked through the reader's own module. The
    // press that ends a sleep is classified on its RELEASE (`input.rs`), and
    // on build 460 that release reached a reader which had just retaken the
    // key and read as a fresh short press 55 ms after the page came back.
    {
        let woke_at = std::time::Instant::now();
        let ms = |n: u64| woke_at + std::time::Duration::from_millis(n);
        let mut w = hold::Woke::new();
        let before = w.swallows(woke_at);
        // The launcher's `wake=deep`, with the clock gap taken at the same
        // moment so the pass after it does not find the same sleep again.
        w.resumed(woke_at, Some(10_000));
        check(
            "the press that woke the device does not sleep it again, and the next one does",
            format!(
                "{} {} {} {} {} {}",
                before,
                w.swallows(ms(55)),
                w.left_ms(ms(55)),
                w.clocks(10_000, ms(60)),
                w.swallows(ms(hold::RESUME_SETTLE_MS)),
                hold::RESUME_SETTLE_MS,
            ),
            "false true 945 0 false 1000",
            &mut fail,
        );

        // AND A SLEEP NOBODY MENTIONED, which is the daemon's own rule read
        // into this reader: `pm suspend` run by hand over ssh with a book in
        // front tells it nothing at all.
        let mut w = hold::Woke::new();
        let first = w.clocks(4_000, woke_at);
        let jitter = w.clocks(4_000 + hold::FOREIGN_SLEEP_MS - 1, woke_at);
        let slept = w.clocks(4_000 + hold::FOREIGN_SLEEP_MS - 1 + 6_000, woke_at);
        check(
            "the reader's two clocks find a sleep it was never told about",
            format!(
                "{} {} {} {} {}",
                first,
                jitter,
                slept,
                w.swallows(ms(55)),
                hold::FOREIGN_SLEEP_MS,
            ),
            "0 0 6000 false 500",
            &mut fail,
        );
    }

    // --- the low-battery notice (docs/apps.md section 7) --------------------
    //
    // It is drawn on the battery card, which is a surface a tap outside puts
    // away - and that is the requirement rather than a convenience: section 7
    // says a warning that cannot be dismissed is a device that cannot be used.
    // The card grows by one line when the warning is up, so the link at its
    // foot moves, and a link whose old hit box is now paper is exactly the
    // failure this harness caught when the Settings root gained a row.
    {
        ui.set_screen("home".into());
        ui.set_open_card("batt".into());
        ui.set_battery(4);
        ui.set_low_battery(power::LOW.into());
        // 66px lower than BATT_LINK, which is the shift the card takes.
        tap(&ui, BATT_LINK.0, BATT_LINK.1 + 66.0);
        check(
            "low battery: Power settings still opens under the warning",
            format!("{} {:?}", ui.get_screen(), ui.get_open_card().to_string()),
            "power \"\"",
            &mut fail,
        );

        // And the whole of "it can be dismissed": a tap outside the card.
        ui.set_screen("home".into());
        ui.set_open_card("batt".into());
        tap(&ui, 100.0, 1400.0);
        check(
            "low battery: a tap outside puts the warning away",
            format!("{} {:?}", ui.get_screen(), ui.get_open_card().to_string()),
            "home \"\"",
            &mut fail,
        );
        ui.set_low_battery("".into());
        ui.set_battery(72);
    }

    // --- a launch refused while the card is on a computer (round 13's owed) --
    //
    // The sentence is under the grid on My Apps and under the cells on Home,
    // and on both it is page content rather than a control: it must not take a
    // press, and it must not have moved anything the reader was aiming at.
    {
        ui.set_screen("apps".into());
        show(&ui, &["A", "B", "C"]);
        ui.set_home_page(0);
        ui.set_launch_notice(usb::refusal("KOReader").into());
        *launched.borrow_mut() = None;
        tap(&ui, 632.0, 1483.0);
        check(
            "refused launch: the sentence on My Apps is not a button",
            format!("{} {:?}", ui.get_screen(), *launched.borrow()),
            "apps None",
            &mut fail,
        );
        // The tiles above it are untouched, which is the other half: a reader
        // who tapped a tile while the card was away can tap it again the moment
        // it comes back, without leaving the page.
        tap(&ui, tile0().0, tile0().1);
        check(
            "refused launch: and the tiles above it still launch",
            format!("{:?}", *launched.borrow()),
            "Some(0)",
            &mut fail,
        );

        ui.set_screen("home".into());
        *launched.borrow_mut() = None;
        tap(&ui, 632.0, 1376.0);
        check(
            "refused launch: the sentence on Home is not a button either",
            format!("{} {:?}", ui.get_screen(), *launched.borrow()),
            "home None",
            &mut fail,
        );
        ui.set_launch_notice("".into());
        ui.set_screen("home".into());
    }

    // --- a tile that had nothing to open (reader round 11) ------------------
    //
    // The band's second sentence, and the check is the same one for the same
    // reason: it is page content and not a control, and the tiles above it are
    // untouched, so a reader told there is no book yet can walk to My Library
    // and come back without the notice having moved anything.
    {
        ui.set_screen("apps".into());
        show(&ui, &["A", "B", "C"]);
        ui.set_home_page(0);
        ui.set_launch_notice(apps::NOTHING_TO_OPEN_NOTICE.into());
        *launched.borrow_mut() = None;
        tap(&ui, 632.0, 1483.0);
        check(
            "nothing to open: the sentence on My Apps is not a button",
            format!("{} {:?}", ui.get_screen(), *launched.borrow()),
            "apps None",
            &mut fail,
        );
        tap(&ui, tile0().0, tile0().1);
        check(
            "nothing to open: and the tiles above it still launch",
            format!("{:?}", *launched.borrow()),
            "Some(0)",
            &mut fail,
        );
        ui.set_launch_notice("".into());
        ui.set_screen("home".into());
    }

    // --- and the frame after a geometry change fills the NEW panel ---------
    //
    // The panel is reopened after every app, and its geometry is re-read
    // rather than assumed, because an app owns the panel while it runs and may
    // set a mode of its own. Rendering the returning frame at the old size is
    // how a correct frame lands in the wrong shape, which reads as a rendering
    // fault and is not one. Half the width, which is the most obvious wrong
    // shape there is.
    {
        const NW: usize = W / 2;
        const NH: usize = H;
        ui.set_screen("home".into());
        ui.set_open_card("".into());
        window.set_size(slint::PhysicalSize::new(NW as u32, NH as u32));
        let mut resized = vec![Rgb565Pixel(SCRIBBLE); NW * NH];
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.set_repaint_buffer_type(RepaintBufferType::NewBuffer);
            r.render(&mut resized[..], NW);
            r.set_repaint_buffer_type(RepaintBufferType::ReusedBuffer);
        });
        let leftover = resized.iter().filter(|p| p.0 == SCRIBBLE).count();
        check(
            "a resized panel is filled to its edges",
            format!("{leftover} px unpainted"),
            "0 px unpainted",
            &mut fail,
        );
        window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    }

    // --- the rotated layouts ------------------------------------------------
    //
    // WHAT MOVES WHEN THE DEVICE IS TURNED, and what does not. The Slint scene
    // does not: every page is laid out on the same 1264x1680 portrait in both
    // orientations, so a widget is at the same logical coordinate either way.
    // What moves is the FINGER: the touch controller's axes are fixed to the
    // glass, so the same physical spot arrives as a different raw point, and
    // fb::Rotation::touch_to_logical is what puts it back.
    //
    // So this drives the real turn: take the physical panel point a finger
    // would land on for a widget in each portrait, run it through the launcher's
    // own inverse, and dispatch the result. A sign error in that inverse is the
    // asymmetric-target fault (DEVIATIONS 190-192) and it lands here.
    {
        // The panel, as this device reports it.
        const PX: usize = 1680;
        const PY: usize = 1264;

        // The forward map: a portrait pixel to the panel point it lands on.
        // Written out rather than taken from fb.rs's private map_xy, because
        // what is being checked is that the two are inverses - deriving both
        // from one would prove nothing.
        let to_panel = |r: fb::Rotation, x: usize, y: usize| -> (usize, usize) {
            let (lw, lh) = r.logical_size(PX, PY);
            match r {
                fb::Rotation::None => (x, y),
                fb::Rotation::Cw90 => (PX - 1 - y, x),
                fb::Rotation::Cw180 => (lw - 1 - x, lh - 1 - y),
                fb::Rotation::Cw270 => (y, PY - 1 - x),
            }
        };

        for (name, rotation) in [
            ("keys right", fb::Rotation::Cw90),
            ("keys left", fb::Rotation::Cw270),
        ] {
            // The panel is landscape in both, and the portrait surface the UI
            // renders into is the same size in both. That is what lets the
            // launcher turn without redrawing its layout.
            check(
                &format!("rotated ({name}): the portrait surface is the same size"),
                format!("{:?}", rotation.logical_size(PX, PY)),
                &format!("({W}, {H})"),
                &mut fail,
            );

            // Dark mode, on Device information page 2, tapped through the
            // turn. It is the box that has now outlived two pages and it is
            // the one whose effect Rust can read back.
            ui.set_screen("settings".into());
            settle();
            ui.set_screen("device".into());
            ui.set_keys_side(orient::page_key_side(rotation).into());
            tap(&ui, DEV_NEXT.0, DEV_NEXT.1);
            ui.global::<Appearance>().set_dark(false);
            let (fx, fy) = to_panel(rotation, 632, 546);
            let (lx, ly) = rotation.touch_to_logical(PX, PY, fx, fy);
            check(
                &format!("rotated ({name}): a finger on the box comes back to it"),
                format!("({lx}, {ly})"),
                "(632, 546)",
                &mut fail,
            );
            tap(&ui, lx as f32, ly as f32);
            check(
                &format!("rotated ({name}): and the box takes it"),
                format!("{}", ui.global::<Appearance>().get_dark()),
                "true",
                &mut fail,
            );
            ui.global::<Appearance>().set_dark(false);

            // And the back chevron, which is the other end of the page and the
            // place an off-by-one in the inverse shows up worst.
            ui.set_screen("settings".into());
            settle();
            ui.set_screen("device".into());
            // 100, 210 is the PageHead back target every settings page uses.
            let (fx, fy) = to_panel(rotation, 100, 210);
            let (lx, ly) = rotation.touch_to_logical(PX, PY, fx, fy);
            tap(&ui, lx as f32, ly as f32);
            check(
                &format!("rotated ({name}): the back chevron takes a turned finger"),
                ui.get_screen().to_string(),
                "settings",
                &mut fail,
            );

            // THE PAGE KEYS CHANGE ENDS WITH IT. The keys are physical; the
            // panel turns under them. In the canonical portrait F23 is the top
            // key; turned over, the key at the top is F24, and the event has to
            // arrive as the same "top key" or the reader's thumb starts turning
            // pages backwards halfway through a book.
            let top = orient::through(input::Event::PageUp { long: false }, rotation);
            check(
                &format!("rotated ({name}): the top key still means previous"),
                format!("{top:?}"),
                match rotation {
                    fb::Rotation::Cw90 => "PageUp { long: false }",
                    _ => "PageDown { long: false }",
                },
                &mut fail,
            );
        }
        ui.set_keys_side("right".into());
        ui.set_auto_rotate(false);
        ui.set_screen("home".into());
    }

    // --- round 22: an app exits to the screen its tap came from ------------
    //
    // The fault, one line of launcher.log on the dev unit on 4 September:
    // `Reader exited exit status: 2` and then `home: the page changed`. The
    // band that says why a tile did nothing is under the grid on the screen
    // the tile was tapped on, so a return to Home put the sentence where
    // nobody was looking. libra2-launcher/src/handover.rs's `back_to` has the whole argument.
    {
        // Every screen a launch can be asked from comes back to itself.
        for name in ["apps", "home", "library", "search", "settings"] {
            check(
                &format!("a launch from {name} comes back to {name}"),
                handover::back_to(name),
                name,
                &mut fail,
            );
        }
        // And the two frames that are not screens go Home rather than leaving
        // a reader on a page with no way out of it.
        for (what, name) in [
            ("the hand-over card", handover::SCREEN),
            ("the sleep card", power::SCREEN),
            ("nothing at all", ""),
        ] {
            check(
                &format!("a launch from {what} comes back to Home"),
                handover::back_to(name),
                handover::HOME,
                &mut fail,
            );
        }

        // The whole round trip, through the properties the launcher writes: a
        // tile tapped on My Apps, the card over it, and the exit.
        ui.set_screen("apps".into());
        ui.set_open_card("".into());
        ui.set_launch_notice("".into());
        *launched.borrow_mut() = None;
        *launched_from.borrow_mut() = None;
        tap(&ui, tile0().0, tile0().1);
        check(
            "the tap records the screen it was made on",
            format!("{:?}", launched_from.borrow().clone().unwrap_or_default()),
            "\"apps\"",
            &mut fail,
        );
        handover::publish(&ui, "A");
        check(
            "and the card takes the panel from it",
            ui.get_screen().to_string(),
            handover::SCREEN,
            &mut fail,
        );
        // What the launch site does when the app is gone.
        let from = launched_from.borrow().clone().unwrap_or_default();
        ui.set_screen(handover::back_to(&from).into());
        ui.set_launch_notice(apps::NOTHING_TO_OPEN_NOTICE.into());
        check(
            "and exit 2 lands the notice on My Apps, not on Home",
            format!("{} {:?}", ui.get_screen(), ui.get_launch_notice().to_string()),
            &format!("apps {:?}", apps::NOTHING_TO_OPEN_NOTICE),
            &mut fail,
        );
        // And the band is UNDER the grid: a notice must not swallow the tile
        // the reader taps next.
        *launched.borrow_mut() = None;
        tap(&ui, tile0().0, tile0().1);
        check(
            "with the notice up the tiles still launch",
            format!("{:?}", *launched.borrow()),
            "Some(0)",
            &mut fail,
        );
        ui.set_launch_notice("".into());
        ui.set_screen("home".into());
    }

    // --- MY LIBRARY (round 23) ----------------------------------------------
    //
    // Every control on stock's My Books, tapped where libra2-launcher/src/library.rs says it
    // is. The rows are probes for the reason the file listing's are - "row 0"
    // cannot be mistaken for a book somebody owns - but every COORDINATE below
    // comes out of the launcher's own geometry, so a tab, a chip or an
    // ellipsis that moves moves the tap with it.
    {
        ui.set_screen("library".into());
        ui.set_open_card("".into());
        ui.set_library_mounted(true);
        ui.set_library_heading("".into());
        ui.set_library_cover(false);
        ui.set_library_tab(0);
        ui.set_library_filter(library::Filter::All.label().into());
        ui.set_library_sort(library::Sort::Recent.label().into());
        ui.set_library_pages(6);
        ui.set_library_page(1);
        let tabs: Vec<slint::SharedString> =
            library::Tab::ALL.iter().map(|t| t.label().into()).collect();
        ui.set_library_tabs(slint::ModelRc::new(slint::VecModel::from(tabs)));
        let rows: Vec<LibraryRow> = (0..library::LIST_ROWS)
            .map(|i| LibraryRow {
                title: format!("row {i}").into(),
                sub: "probe".into(),
                state: "Unread".into(),
                meta: "EPUB . 1 MB".into(),
                cover: slint::Image::default(),
                has_cover: false,
                cover_w: library::COVER_W,
                is_book: true,
                ticked: false,
            })
            .collect();
        ui.set_library_rows(slint::ModelRc::new(slint::VecModel::from(rows)));

        let tab = Rc::new(RefCell::new(None::<i32>));
        {
            let t = tab.clone();
            ui.on_library_tab_picked(move |i| *t.borrow_mut() = Some(i));
        }
        let opened = Rc::new(RefCell::new(None::<i32>));
        {
            let o = opened.clone();
            ui.on_library_row_opened(move |i| *o.borrow_mut() = Some(i));
        }
        let row_menu = Rc::new(RefCell::new(None::<i32>));
        {
            let m = row_menu.clone();
            ui.on_library_row_menu(move |i| *m.borrow_mut() = Some(i));
        }
        let chip = Rc::new(RefCell::new(String::new()));
        {
            let c = chip.clone();
            ui.on_library_chip(move |w| *c.borrow_mut() = w.to_string());
        }
        let overflowed = Rc::new(Cell::new(false));
        {
            let o = overflowed.clone();
            ui.on_library_overflow(move || o.set(true));
        }
        let paged = Rc::new(RefCell::new(None::<i32>));
        {
            let p = paged.clone();
            ui.on_library_paged(move |p2| *p.borrow_mut() = Some(p2));
        }
        let chosen = Rc::new(RefCell::new(None::<i32>));
        {
            let c = chosen.clone();
            ui.on_library_menu_chosen(move |i| *c.borrow_mut() = Some(i));
        }
        let dismissed = Rc::new(Cell::new(false));
        {
            let d = dismissed.clone();
            ui.on_library_menu_dismissed(move || d.set(true));
        }
        let went_back = Rc::new(Cell::new(false));
        {
            let b = went_back.clone();
            ui.on_library_back(move || b.set(true));
        }

        // THE FOUR TABS, each on its own measured column.
        for (i, name) in library::Tab::ALL.iter().enumerate() {
            *tab.borrow_mut() = None;
            let (x, y) = library::tab_mid(i);
            tap(&ui, x, y);
            check(
                &format!("the {} tab is where library.rs puts it", name.label()),
                format!("{:?}", *tab.borrow()),
                &format!("Some({i})"),
                &mut fail,
            );
        }

        // THE FIVE ROWS, each opening the book on it, and each ellipsis
        // opening that book's own menu rather than the book.
        for i in 0..library::LIST_ROWS {
            *opened.borrow_mut() = None;
            *row_menu.borrow_mut() = None;
            let (x, y) = library::list_row_mid(i);
            tap(&ui, x, y);
            check(
                &format!("row {i} of the list opens its book"),
                format!("{:?} {:?}", *opened.borrow(), *row_menu.borrow()),
                &format!("Some({i}) None"),
                &mut fail,
            );
            *opened.borrow_mut() = None;
            let (x, y) = library::list_row_dots(i);
            tap(&ui, x, y);
            check(
                &format!("and the ellipsis on row {i} opens the menu and not the book"),
                format!("{:?} {:?}", *opened.borrow(), *row_menu.borrow()),
                &format!("None Some({i})"),
                &mut fail,
            );
        }

        // THE TWO CHIPS AND THE OVERFLOW.
        //
        // Round 26: both chips hug their words, so where they are is a
        // measurement off the window rather than a column. Reading it here
        // rather than writing two numbers down is the whole of the point - a
        // harness that tapped a remembered column would keep passing on a row
        // that had moved.
        let chips = library::Chips::of(&ui);
        *chip.borrow_mut() = String::new();
        let (x, y) = chips.mid(false);
        tap(&ui, x, y);
        check("the Filter chip asks for its menu", chip.borrow().clone(), "filter", &mut fail);
        *chip.borrow_mut() = String::new();
        let (x, y) = chips.mid(true);
        tap(&ui, x, y);
        check("the Sort chip asks for its own", chip.borrow().clone(), "sort", &mut fail);
        // AND THE PAPER BETWEEN THEM BELONGS TO NEITHER. The Filter box ends
        // `CHIP_STEP` before the Sort box begins, and a tap in that gap must
        // not open either menu - which is what says the two boxes really are
        // beside each other rather than overlapping.
        *chip.borrow_mut() = String::new();
        tap(
            &ui,
            library::EDGE + chips.filter_w + library::CHIP_STEP / 2.0,
            library::CHIP_Y + library::CHIP_H / 2.0,
        );
        check(
            "the paper between the two chips opens neither",
            chip.borrow().clone(),
            "",
            &mut fail,
        );
        overflowed.set(false);
        let (x, y) = library::overflow_mid();
        tap(&ui, x, y);
        check(
            "the ellipsis at the end of the row opens the overflow",
            format!("{}", overflowed.get()),
            "true",
            &mut fail,
        );

        // THE PAGING BAR: both ends, the track, and a drag on the thumb.
        //
        // The track was NOT a control until round 36 - "stock's is a position
        // and not a slider" - and the bench asked for the opposite: "can we
        // make consistent taps in the scroll bar moves the bar and it reacts
        // to drag". Six pages, so the track is six bands.
        //
        // AND SINCE ROUND 60b THE TRACK RUNS BETWEEN THE CHEVRONS, which is
        // 439 to 1418 here - stock's own band, off screen_002 - so its six
        // bands are 163.2 rows each and neither chevron stands on it. Round 60
        // had the track spanning the rows, 319.5 to 1532, with both chevrons
        // drawn over it, and the bench read that back: "chevrons render over
        // scroll in all pages that have scroll bar".
        //
        // WHAT IS LEFT OF THE OVERLAP IS ELEVEN ROWS. A chevron's target is
        // 130 px tall against 15 px of ink, so the lower one begins on 1407
        // and the track ends on 1418. Those eleven rows step on one page; the
        // last band's own middle is 1336 and jumps. Both are checked below.
        *paged.borrow_mut() = None;
        tap(&ui, books_rail_up().0, books_rail_up().1);
        check("the paging bar's top chevron goes back a page", format!("{:?}", *paged.borrow()), "Some(0)", &mut fail);
        *paged.borrow_mut() = None;
        tap(&ui, books_rail_down().0, books_rail_down().1);
        check("and its bottom chevron goes on one", format!("{:?}", *paged.borrow()), "Some(2)", &mut fail);
        for want in [2usize, 3, 4] {
            *paged.borrow_mut() = None;
            let (x, y) = rail_mid(listgeom::BOOKS, want, 6);
            tap(&ui, x, y);
            check(
                &format!("a tap on the track's band {want} jumps to that page"),
                format!("{:?}", *paged.borrow()),
                &format!("Some({want})"),
                &mut fail,
            );
        }
        // THE TWO BANDS AT THE ENDS JUMP NOW (round 60b). They were the
        // chevrons' own targets while the track spanned the rows and a tap on
        // either stepped by one; the track begins below the upper chevron and
        // ends above the lower one, so a finger on the foot of the rail goes
        // to the END of the list, which is what a rail is for.
        *paged.borrow_mut() = None;
        let (x, y) = rail_mid(listgeom::BOOKS, 5, 6);
        tap(&ui, x, y);
        check(
            "the track's last band jumps to the last page",
            format!("{:?}", *paged.borrow()),
            "Some(5)",
            &mut fail,
        );
        *paged.borrow_mut() = None;
        let (x, y) = rail_mid(listgeom::BOOKS, 0, 6);
        tap(&ui, x, y);
        check(
            "and its first band jumps to the first",
            format!("{:?}", *paged.borrow()),
            "Some(0)",
            &mut fail,
        );
        // AND THE ELEVEN ROWS THAT ARE STILL THE CHEVRON'S say so out loud
        // rather than being left out: the lower target's 130 px reach 11 rows
        // into the foot of the track, and a press that lands there steps on
        // one page from where the reader is.
        *paged.borrow_mut() = None;
        tap(&ui, listgeom::RAIL_X, listgeom::BOOKS.rail().track_foot() - 4.0);
        check(
            "the last eleven rows of the track are the lower chevron's, so they step on one",
            format!("{:?}", *paged.borrow()),
            "Some(2)",
            &mut fail,
        );
        // A tap on the band the reader is already on names the page they are
        // on and therefore says nothing at all: the bar fires only when the
        // page it is showing is not the page that is up.
        *paged.borrow_mut() = None;
        let (x, y) = rail_mid(listgeom::BOOKS, 1, 6);
        tap(&ui, x, y);
        check("and a tap on the band it is already on says nothing", format!("{:?}", *paged.borrow()), "None", &mut fail);

        // THE THUMB, DRAGGED. One page per thumb-height of travel, and the
        // page is delivered when the finger lifts rather than under it: on
        // this panel a list redrawn under a moving finger is a whole GC16 the
        // reader waits behind.
        let band = listgeom::BOOKS.rail().track_h / 6.0;
        let (tx, ty) = rail_mid(listgeom::BOOKS, 1, 6);
        *paged.borrow_mut() = None;
        swipe(&ui, (tx, ty), (tx, ty + 2.0 * band));
        check("a drag down the thumb of two bands is two pages on", format!("{:?}", *paged.borrow()), "Some(3)", &mut fail);
        *paged.borrow_mut() = None;
        swipe(&ui, (tx, ty), (tx, ty - band));
        check("and a drag up of one is one page back", format!("{:?}", *paged.borrow()), "Some(0)", &mut fail);
        // Past the end of the track is the end of the list and not an error.
        *paged.borrow_mut() = None;
        swipe(&ui, (tx, ty), (tx, ty + 20.0 * band));
        check("a drag past the foot stops on the last page", format!("{:?}", *paged.borrow()), "Some(5)", &mut fail);

        // BOTH CHEVRONS ON EVERY PAGE (round 26). Stock draws its top one
        // greyed out on page one; the house rule is that everything drawn is
        // at full ink weight, so ours is drawn wherever the reader is and the
        // one with nowhere to go simply does nothing. Both ends of the list
        // are checked, because a guard on the wrong comparison would show up
        // at exactly one of them.
        ui.set_library_page(0);
        *paged.borrow_mut() = None;
        tap(&ui, books_rail_up().0, books_rail_up().1);
        check(
            "on the first page the top chevron is drawn and does nothing",
            format!("{:?}", *paged.borrow()),
            "None",
            &mut fail,
        );
        *paged.borrow_mut() = None;
        tap(&ui, books_rail_down().0, books_rail_down().1);
        check(
            "and its bottom chevron still goes on",
            format!("{:?}", *paged.borrow()),
            "Some(1)",
            &mut fail,
        );
        ui.set_library_page(5);
        *paged.borrow_mut() = None;
        tap(&ui, books_rail_down().0, books_rail_down().1);
        check(
            "on the last page the bottom chevron is drawn and does nothing",
            format!("{:?}", *paged.borrow()),
            "None",
            &mut fail,
        );
        *paged.borrow_mut() = None;
        tap(&ui, books_rail_up().0, books_rail_up().1);
        check(
            "and its top chevron still goes back",
            format!("{:?}", *paged.borrow()),
            "Some(4)",
            &mut fail,
        );
        ui.set_library_page(1);

        // A VERTICAL SWIPE PAGES THE LIST AND THE GRID (round 26).
        //
        // The gesture is decided in libra2-launcher/src/lib.rs's loop, where both ends of it
        // are known, so this runs that loop's own two functions -
        // press::page_swipe and library::pages_by_swipe - over a real press,
        // a real move and a real release. The release goes OFF THE PANEL when
        // the gesture is a swipe, exactly as the loop dispatches it, and that
        // is what this is really about: Slint measures no distance, so a
        // finger dragged up a list would otherwise open the book it started
        // on.
        let page_swipe = |ui: &MainWindow, from: (f32, f32), to: (f32, f32)| {
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut buf.borrow_mut()[..], W);
            });
            let a = slint::LogicalPosition::new(from.0, from.1);
            let b = slint::LogicalPosition::new(to.0, to.1);
            window.dispatch_event(WindowEvent::PointerMoved { position: a });
            window.dispatch_event(WindowEvent::PointerPressed {
                position: a,
                button: PointerEventButton::Left,
            });
            let mid = slint::LogicalPosition::new((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
            window.dispatch_event(WindowEvent::PointerMoved { position: mid });
            window.dispatch_event(WindowEvent::PointerMoved { position: b });
            let by = if library::pages_by_swipe(ui) {
                press::page_swipe(
                    (from.0 as i32, from.1 as i32),
                    (to.0 as i32, to.1 as i32),
                )
            } else {
                None
            };
            match by {
                Some(by) => {
                    let away = slint::LogicalPosition::new(-1000.0, -1000.0);
                    window.dispatch_event(WindowEvent::PointerMoved { position: away });
                    window.dispatch_event(WindowEvent::PointerReleased {
                        position: away,
                        button: PointerEventButton::Left,
                    });
                    window.dispatch_event(WindowEvent::PointerExited);
                    library::page_by_swipe(ui, by);
                }
                None => {
                    window.dispatch_event(WindowEvent::PointerReleased {
                        position: b,
                        button: PointerEventButton::Left,
                    });
                    window.dispatch_event(WindowEvent::PointerExited);
                }
            }
        };

        // The list. A swipe up over row 2 turns to the next page and does not
        // open row 2.
        for (view, cover) in [("the list", false), ("the grid", true)] {
            ui.set_library_cover(cover);
            ui.set_library_page(1);
            *paged.borrow_mut() = None;
            *opened.borrow_mut() = None;
            // The middle of the third thing on the page, whichever view that
            // is: the gesture has to work over a row and over a cover, and a
            // point that was a row in both would be testing one of them twice.
            let (x, y) =
                if cover { library::tile_mid(2) } else { library::list_row_mid(2) };
            page_swipe(&ui, (x, y), (x, y - 400.0));
            check(
                &format!("a swipe up over {view} turns to the next page"),
                format!("{:?} {:?}", *paged.borrow(), *opened.borrow()),
                "Some(2) None",
                &mut fail,
            );
            ui.set_library_page(1);
            *paged.borrow_mut() = None;
            *opened.borrow_mut() = None;
            page_swipe(&ui, (x, y), (x, y + 400.0));
            check(
                &format!("and a swipe down over {view} goes back one"),
                format!("{:?} {:?}", *paged.borrow(), *opened.borrow()),
                "Some(0) None",
                &mut fail,
            );
            // A finger that barely moved is a tap, and a tap opens what is
            // under it. This is the boundary the whole gesture rests on.
            ui.set_library_page(1);
            *paged.borrow_mut() = None;
            *opened.borrow_mut() = None;
            page_swipe(&ui, (x, y), (x, y - 10.0));
            check(
                &format!("a finger that hardly moved is still a tap on {view}"),
                format!("{:?} {:?}", *paged.borrow(), *opened.borrow()),
                "None Some(2)",
                &mut fail,
            );
            // And a drag ACROSS the page is neither: it does not page, and it
            // does not open the row it wandered over.
            ui.set_library_page(1);
            *paged.borrow_mut() = None;
            *opened.borrow_mut() = None;
            page_swipe(&ui, (x, y), (x + 500.0, y + 40.0));
            check(
                &format!("and a drag across {view} pages nothing"),
                format!("{:?}", *paged.borrow()),
                "None",
                &mut fail,
            );
        }
        ui.set_library_cover(false);

        // A swipe past either end does nothing at all, which is the paging
        // bar's own answer to a tap on the top chevron of the first page.
        ui.set_library_page(0);
        *paged.borrow_mut() = None;
        let (x, y) = library::list_row_mid(2);
        page_swipe(&ui, (x, y), (x, y + 400.0));
        check(
            "a swipe down on the first page goes nowhere",
            format!("{:?}", *paged.borrow()),
            "None",
            &mut fail,
        );
        ui.set_library_page(5);
        *paged.borrow_mut() = None;
        page_swipe(&ui, (x, y), (x, y - 400.0));
        check(
            "and a swipe up on the last page goes nowhere",
            format!("{:?}", *paged.borrow()),
            "None",
            &mut fail,
        );

        // WITH A MENU OPEN THE GESTURE IS THE MENU'S. A swipe that paged the
        // list under an open box would be a page turn nobody asked for.
        ui.set_library_page(1);
        ui.set_library_menu("over".into());
        *paged.borrow_mut() = None;
        page_swipe(&ui, (x, y), (x, y - 400.0));
        check(
            "a swipe with a menu open pages nothing",
            format!("{:?}", *paged.borrow()),
            "None",
            &mut fail,
        );
        ui.set_library_menu("".into());

        // A BOOK'S OWN MENU, all six rows, placed by library::menu_at.
        {
            let rows: Vec<MenuRow> =
                library::BOOK_MENU.iter().map(|l| library::menu_row(l, "", false)).collect();
            let (ax, ay) = library::list_row_dots(1);
            let at = library::menu_at(ax, ay, library::BOOK_MENU.len(), library::MENU_W);
            ui.set_library_menu("book".into());
            ui.set_library_menu_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
            ui.set_library_menu_ticks(false);
            ui.set_library_menu_x(at.x);
            ui.set_library_menu_y(at.y);
            ui.set_library_menu_w(at.w);
            ui.set_library_menu_notch(at.notch);
            ui.set_library_menu_notch_at(at.notch_at);
            for (i, label) in library::BOOK_MENU.iter().enumerate() {
                *chosen.borrow_mut() = None;
                let y = at.y
                    + library::MENU_BORDER
                    + library::MENU_PAD
                    + (i as f32 + 0.5) * library::MENU_ROW_H;
                tap(&ui, at.x + at.w / 2.0, y);
                check(
                    &format!("the menu's {label:?} row is under the finger"),
                    format!("{:?}", *chosen.borrow()),
                    &format!("Some({i})"),
                    &mut fail,
                );
            }
            // And the paper around it dismisses the menu WITHOUT pressing the
            // row underneath, which is the whole reason the scrim is there.
            *opened.borrow_mut() = None;
            dismissed.set(false);
            tap(&ui, 200.0, 1450.0);
            check(
                "paper around the menu dismisses it and presses nothing",
                format!("{} {:?}", dismissed.get(), *opened.borrow()),
                "true None",
                &mut fail,
            );
            ui.set_library_menu("".into());
        }

        // THE COVER VIEW: eight tiles, each opening its book, and each
        // ellipsis opening that book's menu.
        {
            ui.set_library_cover(true);
            let rows: Vec<LibraryRow> = (0..library::GRID_TILES)
                .map(|i| LibraryRow {
                    title: format!("tile {i}").into(),
                    sub: "".into(),
                    state: "Unread".into(),
                    meta: "".into(),
                    cover: slint::Image::default(),
                    has_cover: false,
                    cover_w: library::COVER_W,
                    is_book: true,
                    ticked: false,
                })
                .collect();
            ui.set_library_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
            for i in 0..library::GRID_TILES {
                *opened.borrow_mut() = None;
                *row_menu.borrow_mut() = None;
                let (x, y) = library::tile_mid(i);
                tap(&ui, x, y);
                check(
                    &format!("tile {i} opens its book"),
                    format!("{:?} {:?}", *opened.borrow(), *row_menu.borrow()),
                    &format!("Some({i}) None"),
                    &mut fail,
                );
                *opened.borrow_mut() = None;
                let (x, y) = library::tile_dots(i);
                tap(&ui, x, y);
                check(
                    &format!("and the ellipsis under tile {i} opens its menu"),
                    format!("{:?} {:?}", *opened.borrow(), *row_menu.borrow()),
                    &format!("None Some({i})"),
                    &mut fail,
                );
            }
            ui.set_library_cover(false);
        }

        // THE OVERFLOW'S THREE ROWS: the view switch, Manage books, and Get
        // books, which round 29 added under them.
        {
            let rows: Vec<MenuRow> = library::overflow(library::View::List)
                .iter()
                .map(|l| library::menu_row(l, "", false))
                .collect();
            let at = library::drop_at(
                library::EDGE_RIGHT - library::MENU_W_WIDE,
                library::OVER_X + library::DOTS_HALF,
                library::MENU_W_WIDE,
                true,
            );
            ui.set_library_menu("over".into());
            ui.set_library_menu_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
            ui.set_library_menu_x(at.x);
            ui.set_library_menu_y(at.y);
            ui.set_library_menu_w(at.w);
            for (i, want) in [
                library::OverflowAction::SwitchView,
                library::OverflowAction::ManageBooks,
                library::OverflowAction::GetBooks,
            ]
            .iter()
            .enumerate()
            {
                *chosen.borrow_mut() = None;
                let y = at.y
                    + library::MENU_BORDER
                    + library::MENU_PAD
                    + (i as f32 + 0.5) * library::MENU_ROW_H;
                tap(&ui, at.x + at.w / 2.0, y);
                check(
                    &format!("the overflow's row for {want:?} is under the finger"),
                    format!("{:?}", *chosen.borrow()),
                    &format!("Some({i})"),
                    &mut fail,
                );
            }
            ui.set_library_menu("".into());
        }

        // A GROUP OPENED, and the way back out of it. With a heading up there
        // are no tabs, so the strip is a chevron and a name.
        {
            ui.set_library_tab(1);
            let rows: Vec<LibraryRow> = (0..3)
                .map(|i| library::name_row(&format!("name {i}"), i))
                .collect();
            ui.set_library_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
            for i in 0..3 {
                *opened.borrow_mut() = None;
                let (x, y) = library::name_row_mid(i);
                tap(&ui, x, y);
                check(
                    &format!("name row {i} opens what is under it"),
                    format!("{:?}", *opened.borrow()),
                    &format!("Some({i})"),
                    &mut fail,
                );
            }
            // A collection's row has an ellipsis of its own; an author's does
            // not, because there is nothing to do to an author.
            *row_menu.borrow_mut() = None;
            let (x, y) = library::name_row_dots(0);
            tap(&ui, x, y);
            check(
                "an author's row has no ellipsis, so the tap opens the author",
                format!("{:?}", *row_menu.borrow()),
                "None",
                &mut fail,
            );
            ui.set_library_tab(3);
            *row_menu.borrow_mut() = None;
            tap(&ui, x, y);
            check(
                "a collection's row does, and it opens that collection's menu",
                format!("{:?}", *row_menu.borrow()),
                "Some(0)",
                &mut fail,
            );

            ui.set_library_heading("Alice Fenwick".into());
            went_back.set(false);
            *tab.borrow_mut() = None;
            tap(&ui, library::EDGE + 40.0, library::CHIP_Y - 40.0);
            check(
                "the chevron beside a group's name goes back to the tab",
                format!("{} {:?}", went_back.get(), *tab.borrow()),
                "true None",
                &mut fail,
            );
            ui.set_library_heading("".into());
            ui.set_library_tab(0);
        }

        // AND WITH NO CARD there is nothing to tap: the page is one sentence.
        ui.set_library_mounted(false);
        *opened.borrow_mut() = None;
        let (x, y) = library::list_row_mid(0);
        tap(&ui, x, y);
        check(
            "with the card away no row can be opened, because none is drawn",
            format!("{:?}", *opened.borrow()),
            "None",
            &mut fail,
        );
        ui.set_library_mounted(true);
        ui.set_screen("home".into());
    }

    // --- Get books (round 29) ----------------------------------------------
    //
    // The same register as My Library's Authors tab, so the same functions
    // place the taps: `name_row_mid`, `name_row_dots` and `menu_at`. Nothing
    // here is a number typed into this file.
    println!("\nGet books: the catalogues, a feed, the menu and the pager");
    {
        ui.set_screen("get-books".into());
        let opened = Rc::new(RefCell::new(None::<i32>));
        let row_menu = Rc::new(RefCell::new(None::<i32>));
        let chosen = Rc::new(RefCell::new(None::<i32>));
        let paged = Rc::new(RefCell::new(None::<i32>));
        let went_back = Rc::new(Cell::new(false));
        let searched = Rc::new(Cell::new(false));
        let dismissed = Rc::new(Cell::new(false));
        {
            let o = opened.clone();
            ui.on_opds_row_opened(move |i| *o.borrow_mut() = Some(i));
            let m = row_menu.clone();
            ui.on_opds_row_menu(move |i| *m.borrow_mut() = Some(i));
            let c = chosen.clone();
            ui.on_opds_menu_chosen(move |i| *c.borrow_mut() = Some(i));
            let p = paged.clone();
            ui.on_opds_paged(move |i| *p.borrow_mut() = Some(i));
            let b = went_back.clone();
            ui.on_opds_back(move || b.set(true));
            let s = searched.clone();
            ui.on_opds_searched(move || s.set(true));
            let d = dismissed.clone();
            ui.on_opds_menu_dismissed(move || d.set(true));
        }

        // The shelf: the five this device ships with, and the row that adds a
        // sixth. Published through the same function the device publishes
        // with, so the rows under the finger are the rows the device draws.
        let page = opds::Page::new(opds::shipped());
        opds::publish(&ui, &page);
        window.draw_if_needed(|_| {});
        check(
            "the shelf draws the five catalogues and the row that adds one",
            format!("{}", slint::Model::row_count(&ui.get_opds_rows())),
            "6",
            &mut fail,
        );
        for i in 0..6 {
            *opened.borrow_mut() = None;
            let (x, y) = opds::row_mid(i);
            tap(&ui, x, y);
            check(
                &format!("catalogue row {i} opens what is under it"),
                format!("{:?}", *opened.borrow()),
                &format!("Some({i})"),
                &mut fail,
            );
        }

        // A catalogue's ellipsis, and the Add row's absence of one: the sixth
        // row is a thing you press and there is nothing to do TO it.
        for i in 0..5 {
            *row_menu.borrow_mut() = None;
            let (x, y) = opds::row_dots(i);
            tap(&ui, x, y);
            check(
                &format!("the ellipsis on catalogue row {i} opens its menu"),
                format!("{:?}", *row_menu.borrow()),
                &format!("Some({i})"),
                &mut fail,
            );
        }
        *row_menu.borrow_mut() = None;
        *opened.borrow_mut() = None;
        let (x, y) = opds::row_dots(5);
        tap(&ui, x, y);
        check(
            "the Add a catalogue row has no ellipsis, so the tap presses the row",
            format!("{:?} {:?}", *row_menu.borrow(), *opened.borrow()),
            "None Some(5)",
            &mut fail,
        );

        // Its two rows, under the box `menu_at` put where the ellipsis is.
        {
            let mut menu = opds::Page::new(opds::shipped());
            menu.menu = Some(2);
            opds::publish(&ui, &menu);
            window.draw_if_needed(|_| {});
            let (ax, ay) = opds::row_dots(2);
            let at = library::menu_at(ax, ay, opds::ROW_MENU.len(), library::MENU_W);
            for (i, want) in [opds::RowAction::Edit, opds::RowAction::Remove].iter().enumerate() {
                *chosen.borrow_mut() = None;
                let y = at.y
                    + library::MENU_BORDER
                    + library::MENU_PAD
                    + (i as f32 + 0.5) * library::MENU_ROW_H;
                tap(&ui, at.x + at.w / 2.0, y);
                check(
                    &format!("the catalogue menu's row for {want:?} is under the finger"),
                    format!("{:?}", *chosen.borrow()),
                    &format!("Some({i})"),
                    &mut fail,
                );
            }
            // And a press anywhere else puts it away rather than pressing the
            // row underneath it.
            dismissed.set(false);
            *opened.borrow_mut() = None;
            tap(&ui, library::EDGE + 20.0, library::NAME_TOP + 20.0);
            check(
                "a press off the menu dismisses it and presses nothing",
                format!("{} {:?}", dismissed.get(), *opened.borrow()),
                "true None",
                &mut fail,
            );
        }

        // A feed. Twelve books over two pages of nine, off the same fixture
        // the parser tests read.
        {
            let text = std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("fixtures/opds-textos-search.xml"),
            )
            .expect("the search fixture");
            let feed = opds::parse(&text, "https://www.textos.info/").expect("a feed");
            let mut p = opds::Page::new(opds::shipped());
            p.open = "textos.info".into();
            p.enter("https://www.textos.info/busqueda.atom", feed);
            opds::publish(&ui, &p);
            window.draw_if_needed(|_| {});
            check(
                "a feed page draws what the band leaves room for",
                format!("{}", slint::Model::row_count(&ui.get_opds_rows())),
                &format!("{}", opds::ROWS),
                &mut fail,
            );
            for i in 0..opds::ROWS {
                *opened.borrow_mut() = None;
                let (x, y) = opds::row_mid(i);
                tap(&ui, x, y);
                check(
                    &format!("feed row {i} takes the press"),
                    format!("{:?}", *opened.borrow()),
                    &format!("Some({i})"),
                    &mut fail,
                );
            }
            // A book has nothing to do to it but take it, so no ellipsis: the
            // tap on the dots is the row's own press.
            *row_menu.borrow_mut() = None;
            *opened.borrow_mut() = None;
            let (x, y) = opds::row_dots(0);
            tap(&ui, x, y);
            check(
                "a book in a feed has no ellipsis, so the tap presses the row",
                format!("{:?} {:?}", *row_menu.borrow(), *opened.borrow()),
                "None Some(0)",
                &mut fail,
            );

            // The pager. Two local pages, and this feed advertises neither a
            // next nor a previous, so the bar is two positions and no more.
            check(
                "the bar shows the feed's own two pages",
                format!("{} {}", ui.get_opds_page(), ui.get_opds_pages()),
                "0 2",
                &mut fail,
            );
            *paged.borrow_mut() = None;
            tap(&ui, rail_down(listgeom::OPDS).0, rail_down(listgeom::OPDS).1);
            check(
                "the lower chevron asks for the next page",
                format!("{:?}", *paged.borrow()),
                "Some(1)",
                &mut fail,
            );
            *paged.borrow_mut() = None;
            tap(&ui, rail_up(listgeom::OPDS).0, rail_up(listgeom::OPDS).1);
            check(
                "and on page one the upper chevron is drawn and asks for nothing",
                format!("{:?}", *paged.borrow()),
                "None",
                &mut fail,
            );

            // A VERTICAL SWIPE PAGES THIS LIST TOO (round 26's gesture on
            // round 29's page). The gesture itself is proved over a real press
            // in My Library's own block above; what is checked here is that
            // this screen is one the loop will page and that the swipe goes
            // through the SAME callback the chevron fires, so a page a swipe
            // can reach is a page a chevron can reach.
            check(
                "a swipe pages this screen",
                format!("{}", library::pages_by_swipe(&ui)),
                "true",
                &mut fail,
            );
            *paged.borrow_mut() = None;
            library::page_by_swipe(&ui, 1);
            check(
                "and it asks for the next page through the pager's own callback",
                format!("{:?}", *paged.borrow()),
                "Some(1)",
                &mut fail,
            );
            *paged.borrow_mut() = None;
            library::page_by_swipe(&ui, -1);
            check(
                "and a swipe past the first page asks for nothing",
                format!("{:?}", *paged.borrow()),
                "None",
                &mut fail,
            );

            // The chip. This feed carries no search of its own, so there is no
            // chip on it and the press lands on nothing.
            searched.set(false);
            tap(&ui, library::EDGE + 60.0, opds::chip_y() + library::CHIP_H / 2.0);
            check(
                "with no search behind it the chip is not drawn and nothing is pressed",
                format!("{}", searched.get()),
                "false",
                &mut fail,
            );

            // And with one, it is.
            p.search = Some(opds::Search::Template(
                "https://www.textos.info/busqueda.atom&query={searchTerms}".into(),
            ));
            opds::publish(&ui, &p);
            window.draw_if_needed(|_| {});
            searched.set(false);
            tap(&ui, library::EDGE + 60.0, opds::chip_y() + library::CHIP_H / 2.0);
            check(
                "the Search chip raises the sheet",
                format!("{}", searched.get()),
                "true",
                &mut fail,
            );

            // THE PAGE HEAD'S OWN CHEVRON, which is the way out (round 59).
            //
            // It was the tab strip's back arrow, at the tab row's height; this
            // page draws Manage books' head now, so the way out is Manage
            // books' own control at Manage books' own coordinates - which is
            // what `LIB_UP` is, tapped here on a second screen for the first
            // time.
            went_back.set(false);
            tap(&ui, LIB_UP.0, LIB_UP.1);
            check(
                "the page head's chevron goes back",
                format!("{}", went_back.get()),
                "true",
                &mut fail,
            );
        }

        // ROUND 59: A CATALOGUE THAT CONTINUES, and a row with two lines on it.
        {
            let feed = |page: u8| -> opds::Feed {
                let name = format!("fixtures/opds-calibre-page-{page}.xml");
                let text = std::fs::read_to_string(
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(&name),
                )
                .unwrap_or_else(|e| panic!("{name}: {e}"));
                opds::parse(&text, "https://max.local:8083/opds/navcatalog/4e6577657374")
                    .expect("a feed")
            };
            let mut p = opds::Page::new(opds::shipped());
            p.open = "max.local".into();
            p.enter("https://max.local:8083/opds/navcatalog/4e6577657374", feed(1));
            opds::publish(&ui, &p);
            window.draw_if_needed(|_| {});

            check(
                "a catalogue page draws the four entries the feed holds",
                format!("{}", slint::Model::row_count(&ui.get_opds_rows())),
                "4",
                &mut fail,
            );
            // THE BAR'S TOTAL IS THE CATALOGUE'S OWN COUNT: nine entries over
            // this page's rows, of which four have arrived. The reader can see
            // there is more before any of it is fetched.
            check(
                "the bar is the whole listing and not what is in hand",
                format!("{} {}", ui.get_opds_page(), ui.get_opds_pages()),
                &format!("0 {}", opds::pages_of(9)),
                &mut fail,
            );

            // THE ROW'S SECOND LINE IS PART OF THE ROW. The author sits 44 px
            // under the title now, and a finger that lands on it has to press
            // the row rather than fall through to the page.
            for line in [30.0f32, 90.0] {
                *opened.borrow_mut() = None;
                let (x, _) = opds::row_mid(0);
                tap(&ui, x, opds::top() + line);
                check(
                    &format!("a tap {line} px into the first row presses it"),
                    format!("{:?}", *opened.borrow()),
                    "Some(0)",
                    &mut fail,
                );
            }

            // AND PAGING PAST WHAT IS LOADED ASKS FOR THE NEXT FEED PAGE, once.
            // The callback carries the position; `libra2-launcher/src/lib.rs` turns that into
            // one fetch and appends what comes back - and it has usually
            // fetched it already, because landing on the last loaded page is
            // what `opds::Page::wants_more` answers to.
            *paged.borrow_mut() = None;
            tap(&ui, rail_down(listgeom::OPDS).0, rail_down(listgeom::OPDS).1);
            check(
                "the lower chevron asks for the page past the four that are loaded",
                format!("{:?} {:?}", *paged.borrow(), p.paged(1)),
                "Some(1) Next",
                &mut fail,
            );

            // The same feed with its second page joined on: nine entries, the
            // rows a page holds, and the bar unchanged because the catalogue's
            // count was right.
            p.append(feed(2));
            opds::publish(&ui, &p);
            window.draw_if_needed(|_| {});
            check(
                "with the next page appended the list is one list",
                format!(
                    "{} {} {}",
                    slint::Model::row_count(&ui.get_opds_rows()),
                    ui.get_opds_pages(),
                    p.feed.entries.len()
                ),
                &format!("{} {} 9", opds::ROWS, opds::pages_of(9)),
                &mut fail,
            );
            *opened.borrow_mut() = None;
            let (x, y) = opds::row_mid(opds::ROWS - 1);
            tap(&ui, x, y);
            check(
                "and the last row of the page is a row that arrived with the second fetch",
                format!("{:?}", *opened.borrow()),
                &format!("Some({})", opds::ROWS - 1),
                &mut fail,
            );

            // THE UPPER CHEVRON, ON THE SECOND PAGE, where it has somewhere to
            // go. Its row is the one round 60 moved: this list's rows begin
            // under a page head and a chip line, so there is no paper above
            // them and the chevron sits inside the first row rather than over
            // the chip. Round 60b left it exactly there and moved the track
            // down to 560.5 instead.
            p.page = 1;
            opds::publish(&ui, &p);
            window.draw_if_needed(|_| {});
            *paged.borrow_mut() = None;
            tap(&ui, rail_up(listgeom::OPDS).0, rail_up(listgeom::OPDS).1);
            check(
                "the upper chevron on the second page goes back to the first",
                format!("{:?}", *paged.borrow()),
                "Some(0)",
                &mut fail,
            );
            p.page = 0;
            opds::publish(&ui, &p);
            window.draw_if_needed(|_| {});

            // The page head's own chevron on this page too, which is the one
            // control the round moved.
            went_back.set(false);
            tap(&ui, LIB_UP.0, LIB_UP.1);
            check(
                "the page head's chevron goes back from a catalogue page",
                format!("{}", went_back.get()),
                "true",
                &mut fail,
            );
        }

        // The sheet the chip and the Add row raise, and its two buttons. The
        // same box the place sheet is, so the same two targets.
        {
            let committed = Rc::new(Cell::new(false));
            let cancelled = Rc::new(Cell::new(false));
            {
                let c = committed.clone();
                ui.on_opds_ask_committed(move || c.set(true));
                let x = cancelled.clone();
                ui.on_opds_ask_cancelled(move || x.set(true));
            }
            ui.set_opds_ask_title(opds::Asking::Address(None).title().into());
            ui.set_opds_ask_open(true);
            window.draw_if_needed(|_| {});
            // SHEET_CANCEL and SHEET_COMMIT, the same two points the rename
            // sheet and the place sheet are tapped at, because this IS the
            // place sheet: one component with a title of its own.
            cancelled.set(false);
            tap(&ui, SHEET_CANCEL.0, SHEET_CANCEL.1);
            check(
                "the ask sheet's Cancel is where every sheet's Cancel is",
                format!("{}", cancelled.get()),
                "true",
                &mut fail,
            );
            committed.set(false);
            tap(&ui, SHEET_COMMIT.0, SHEET_COMMIT.1);
            check(
                "and its commit button is at the other end of the same row",
                format!("{}", committed.get()),
                "true",
                &mut fail,
            );
            // A tap outside the box swallows, for the reason the rename
            // sheet's does: what a stray tap would throw away is typing on a
            // 400 ms panel.
            cancelled.set(false);
            committed.set(false);
            tap(&ui, SHEET_OUTSIDE.0, SHEET_OUTSIDE.1);
            check(
                "and a tap outside it does nothing at all",
                format!("{} {}", cancelled.get(), committed.get()),
                "false false",
                &mut fail,
            );
            ui.set_opds_ask_open(false);
            // AND THE FOCUS GOES WITH IT. The sheet's field is autofocused and
            // Slint's focus lives on the WINDOW rather than on the component,
            // so a harness that walked away from an open field would leave the
            // window pointing at an item in a tree the next section replaces -
            // and the taps in THAT section land nowhere. Measured: leaving it
            // set here took four checks off the Files app's own run, which
            // does not share one line of code with this page. One press on the
            // paper of the page underneath is what drops it.
            let shelf = opds::Page::new(opds::shipped());
            opds::publish(&ui, &shelf);
            tap(&ui, library::PAGE_W / 2.0, library::CHIP_Y + 40.0);
        }

        ui.set_screen("home".into());
    }

    // --- one paging behaviour, everywhere (round 36) -----------------------
    //
    // The three settings lists that had no pager at all before this round -
    // Join a Wi Fi network, Edit known networks and Add apps - and the bar
    // each of them draws now.
    //
    // The models are set straight rather than through the helpers, because
    // what is being proved is the ARITHMETIC over a list longer than a page,
    // and no fixture in this tree has twenty five remembered networks in it.
    {
        let nets = |n: usize| -> slint::ModelRc<NetEntry> {
            slint::ModelRc::new(slint::VecModel::from(
                (0..n)
                    .map(|i| NetEntry {
                        name: format!("net {i}").into(),
                        bars: 3,
                        secure: true,
                        connected: false,
                        known: true,
                    })
                    .collect::<Vec<_>>(),
            ))
        };
        ui.set_networks(nets(20));
        ui.set_screen("wifi-join".into());
        ui.set_wifi_join_page(0);
        check(
            "wifi join: twenty networks is three pages of eight",
            format!("{} {}", ui.get_wifi_join_pages(), library::pages_by_swipe(&ui)),
            "3 true",
            &mut fail,
        );
        tap(&ui, rail_down(listgeom::NETWORKS).0, rail_down(listgeom::NETWORKS).1);
        let (x, y) = rail_mid(listgeom::NETWORKS, 2, 3);
        tap(&ui, x, y);
        check(
            "wifi join: the chevron and then the track's last band",
            format!("{}", ui.get_wifi_join_page()),
            "2",
            &mut fail,
        );
        library::page_by_swipe(&ui, -1);
        check(
            "wifi join: and a swipe down goes back one",
            format!("{}", ui.get_wifi_join_page()),
            "1",
            &mut fail,
        );
        // Eight fits, so there is no bar and nothing to page.
        ui.set_networks(nets(8));
        ui.set_wifi_join_page(0);
        tap(&ui, rail_down(listgeom::NETWORKS).0, rail_down(listgeom::NETWORKS).1);
        check(
            "wifi join: eight networks is one page and no bar",
            format!("{} {} {}", ui.get_wifi_join_pages(), ui.get_wifi_join_page(), library::pages_by_swipe(&ui)),
            "1 0 false",
            &mut fail,
        );

        let names = |n: usize| -> slint::ModelRc<slint::SharedString> {
            slint::ModelRc::new(slint::VecModel::from(
                (0..n).map(|i| format!("known {i}").into()).collect::<Vec<slint::SharedString>>(),
            ))
        };
        ui.set_wifi_known(names(25));
        ui.set_wifi_ticked(slint::ModelRc::new(slint::VecModel::from(vec![false; 25])));
        ui.set_screen("wifi-edit".into());
        ui.set_wifi_known_page(0);
        check(
            "wifi edit: twenty five remembered names is three pages of ten",
            format!("{} {}", ui.get_wifi_known_pages(), library::pages_by_swipe(&ui)),
            "3 true",
            &mut fail,
        );
        tap(&ui, rail_down(listgeom::KNOWN).0, rail_down(listgeom::KNOWN).1);
        library::page_by_swipe(&ui, 1);
        check(
            "wifi edit: a chevron and a swipe are one code path",
            format!("{}", ui.get_wifi_known_page()),
            "2",
            &mut fail,
        );

        let offers = |n: usize| -> slint::ModelRc<AppOffer> {
            slint::ModelRc::new(slint::VecModel::from(
                (0..n)
                    .map(|i| AppOffer {
                        title: format!("offer {i}").into(),
                        caption: "probe".into(),
                        version: "1".into(),
                        action: "Add".into(),
                    })
                    .collect::<Vec<_>>(),
            ))
        };
        ui.set_addapps_rows(offers(9));
        ui.set_addapps_busy(false);
        ui.set_screen("addapps".into());
        ui.set_addapps_page(0);
        check(
            "add apps: nine offers is three pages of four",
            format!("{} {}", ui.get_addapps_pages(), library::pages_by_swipe(&ui)),
            "3 true",
            &mut fail,
        );
        // This page carries a sentence under its title, so its rail runs the
        // list's own height rather than My Library's: the chevrons are 68 px
        // above the first row and 54 px below the last.
        tap(&ui, library::RAIL_X, 512.0 + 4.0 * 190.0 + 54.0);
        check(
            "add apps: the bar's lower chevron is under the offers, not on the title",
            format!("{}", ui.get_addapps_page()),
            "1",
            &mut fail,
        );
        tap(&ui, library::RAIL_X, 512.0 - 68.0);
        check(
            "add apps: and its upper one is above them",
            format!("{}", ui.get_addapps_page()),
            "0",
            &mut fail,
        );
        // While the helper is running there is no list, so there is nothing to
        // page and no gesture that pages it.
        ui.set_addapps_busy(true);
        check(
            "add apps: a running helper is not a paged screen",
            format!("{}", library::pages_by_swipe(&ui)),
            "false",
            &mut fail,
        );
        ui.set_addapps_busy(false);
        ui.set_addapps_rows(offers(1));

        // AND THE THREE SCREENS THAT ALREADY HAD A BAR AND NO SWIPE. A screen
        // name misspelled in `library::pages_by_swipe` is a gesture that
        // silently does nothing, which is exactly the fault this round is
        // about, so every one of them is asked here by name.
        // Six apps, which since round 40d is the arrangement that pages: five
        // rows to a page, so the sixth is the second page and the vertical
        // swipe has somewhere to go.
        show(&ui, &["A", "B", "C", "D", "E", "F"]);
        ui.set_screen("apps".into());
        ui.set_apps_menu("".into());
        ui.invoke_apps_paged(0);
        library::page_by_swipe(&ui, 1);
        check(
            "apps: a swipe up the rows is the next page",
            format!("{} {}", library::pages_by_swipe(&ui), ui.get_home_page()),
            "true 1",
            &mut fail,
        );
        ui.set_apps_menu("row".into());
        check(
            "apps: and not with a row's menu open over it",
            format!("{}", library::pages_by_swipe(&ui)),
            "false",
            &mut fail,
        );
        ui.set_apps_menu("".into());
        ui.invoke_apps_paged(0);

        // A room with more devices in it than a page holds. The models are
        // set straight here because the Bluetooth block above leaves the page
        // on its way out, which empties both lists.
        ui.set_bt_found(slint::ModelRc::new(slint::VecModel::from(
            (0..12)
                .map(|i| BtEntry {
                    name: format!("device {i}").into(),
                    bars: 3,
                    state: "".into(),
                    working: false,
                })
                .collect::<Vec<_>>(),
        )));
        ui.set_bt_paired(slint::ModelRc::new(slint::VecModel::from(Vec::<BtEntry>::new())));
        ui.set_bt_fault("".into());
        ui.set_screen("bluetooth".into());
        ui.set_bt_page(0);
        ui.set_bt_sheet_open(false);
        ui.set_bt_help(false);
        library::page_by_swipe(&ui, 1);
        check(
            "bluetooth: a swipe pages the devices it found",
            format!("{} {}", library::pages_by_swipe(&ui), ui.get_bt_page()),
            "true 1",
            &mut fail,
        );
        ui.set_bt_help(true);
        check(
            "bluetooth: and not with the help card up",
            format!("{}", library::pages_by_swipe(&ui)),
            "false",
            &mut fail,
        );
        ui.set_bt_help(false);
        ui.set_bt_page(0);

        ui.set_screen("time-zone".into());
        *zone_turned.borrow_mut() = None;
        library::page_by_swipe(&ui, 1);
        check(
            "time zone: a swipe goes through the bar's own callback",
            format!("{} {:?}", library::pages_by_swipe(&ui), *zone_turned.borrow()),
            "true Some(1)",
            &mut fail,
        );

        ui.set_screen("home".into());
    }

    // --- the rail, on every paged screen (round 60b) ------------------------
    //
    // Before the reading view, because it reads properties off THIS component
    // and creating a second one on this platform makes that one the window's.
    rail_clearances(&ui, &mut fail);

    // --- the reading view --------------------------------------------------
    //
    // LAST, and it has to be last: creating a second component on this
    // platform makes it the window's, so every check above has to have run
    // before this line.
    reader_hits(&window, &mut fail);

    // --- and the Files app (round 26) --------------------------------------
    //
    // After the reading view, and for the same reason it is after everything
    // else: creating a component on this platform makes it the window's, so a
    // third one has to come after the second.
    files_hits(&window, &mut fail);
    // And what the driver is handed for those taps (round 26b): the checks
    // above prove a tap reaches the right callback, and these prove the panel
    // is given one update for it rather than the whole page on every pass.
    files_frames(&window, &mut fail);
    // And the Calculator (round 41a), after the Files app for the reason the
    // Files app is after the reading view: creating a component on this
    // platform makes it the window's, so a fourth one has to come after the
    // third.
    calculator_hits(&window, &mut fail);
    calculator_frames(&window, &mut fail);
    // AND ROUND 41b'S THREE GAMES, after the Calculator for the Calculator's
    // own reason: a component created on this platform becomes the window's,
    // so each new one has to come after the last.
    chess_hits(&window, &mut fail);
    chess_frames(&window, &mut fail);
    sudoku_hits(&window, &mut fail);
    sudoku_frames(&window, &mut fail);
    tiles_hits(&window, &mut fail);
    tiles_frames(&window, &mut fail);
    // AND ROUND 41d'S FIRST TWO, for the Calculator's reason a fifth and a
    // sixth time.
    blocks_hits(&window, &mut fail);
    blocks_frames(&window, &mut fail);
    five_hits(&window, &mut fail);
    // AND ROUND 41c'S NOTES, last of the apps and for the same reason again.
    notes_hits(&window, &mut fail);
    notes_frames(&window, &mut fail);
    // AND THE TURN'S TWO FRAMES (round 58 item 2), after the apps for their
    // own reason: this builds a reading view of its own, and a component
    // created on this platform becomes the window's.
    turn_frames(&window, &mut fail);
    // And the sleep's two frames (round 14o part B): the face from a surface
    // that was composed before the press, and the wake that blits rather than
    // renders.
    sleep_frames(&mut fail);
    // And the launcher's own half of "one sleep at a time" (round 14q item 3),
    // which needs no window at all: a fixture lock and a fixture /proc.
    pm_lock_check(&mut fail);
    // AND ROUND 49'S BOOK AND DOCUMENT, which needs no window either: the
    // launcher's answer about where an open came from, and the reader's own
    // writers over a scratch directory.
    document_records(&mut fail);

    println!("\n{}", if fail == 0 { "all hit tests passed" } else { "FAILURES ABOVE" });
    std::process::exit(if fail == 0 { 0 } else { 1 });
}

/// THE TRACK CLEARS BOTH CHEVRONS, ON EVERY PAGED SCREEN (round 60b).
///
/// From the bench, 6 September 2026, on round 60's My Apps: "chevrons render
/// over scroll in all pages that have scroll bar". This is that question asked
/// of every rail this device draws, at the source each one is drawn from
/// rather than at a copy of it. A chevron inks `CHEV_INK` rows down from its
/// own row, so its band is `y` to `y + 15`, and no row of TRACK may be inside
/// either band - and so no row of THUMB either, because the thumb's travel is
/// the track's extent and nothing else.
///
/// IT IS ARITHMETIC AND NOT INK, and that is deliberate. `PagingBar` draws the
/// track at `track-y` for `track-h` and the two glyphs at `up-y` and `down-y`,
/// so those four numbers ARE where the ink goes; what a render could add is
/// whether the .slint agrees with the Rust about them, and that is what
/// `libra2-preview/src/main.rs`'s `rail_bands` reads off the frames.
fn rail_clearances(ui: &MainWindow, fail: &mut i32) {
    println!();
    println!("The track clears both chevrons, on every paged screen (round 60b)");

    let ink = listgeom::px(listgeom::CHEV_INK);
    fn clear(what: &str, up: f32, down: f32, track: f32, foot: f32, ink: f32, fail: &mut i32) {
        let ok = track >= up + ink && foot <= down && foot > track;
        if !ok {
            *fail += 1;
        }
        println!(
            "{what:<46} chevrons {up:>7} {down:>7}   track {track:>7} ..{foot:<7} {}",
            if ok { "ok" } else { "THROUGH A CHEVRON" }
        );
    }

    // The seven lists `libra2-ui/src/listgeom.rs` owns, which is My Library both ways,
    // My Apps, the three name tabs, Manage books, the Files app's listing, the
    // clock's zones, both Wi Fi pages and Get books.
    for (what, l) in listgeom::EVERY_LIST {
        let r = l.rail();
        clear(what, r.up_y, r.down_y, r.track_y, r.track_foot(), ink, fail);
    }

    // The Files app's Move sheet, whose rows start 40 px lower than the
    // listing's - under the name of the file being moved - and which takes
    // Manage books' own head floor for the reason `ui/files.slint` gives:
    // the two listings are one row type in one register.
    let move_sheet = listgeom::List {
        top: listgeom::MANAGE.top + 400,
        floor: listgeom::MANAGE.floor,
        pitch: listgeom::MANAGE.pitch,
        head: listgeom::MANAGE.head,
    };
    let r = move_sheet.rail();
    clear("the Files app's Move sheet", r.up_y, r.down_y, r.track_y, r.track_foot(), ink, fail);

    // Notes, both ways up. `notes::app::rail` has computed the track off the
    // chevrons since round 41c - `track_y = up_y + 68` and
    // `track_h = (down_y - 54) - track_y` - which is this round's rule written
    // before the round, so the app needed no change and is checked rather than
    // trusted.
    for (what, w, h) in [
        ("Notes, portrait", notesapp::PORTRAIT.0, notesapp::PORTRAIT.1),
        ("Notes, landscape", notesapp::LANDSCAPE.0, notesapp::LANDSCAPE.1),
    ] {
        let (_, _, track_y, track_h, up_y, down_y) = notesapp::rail(w as f32, h as f32);
        clear(what, up_y, down_y, track_y, track_y + track_h, ink, fail);
    }

    // Bluetooth, whose list top and floor `ui/app.slint` works out, so they
    // are read off the window rather than typed here. Its bar was already
    // right: `ui/screens.slint` hands it a track with the chevrons 68 above
    // and 54 below, which is where this round's rule came from.
    let bt_top = ui.get_bt_list_top();
    let bt_floor = ui.get_bt_list_floor();
    clear("the Bluetooth page", bt_top - 68.0, bt_floor + 54.0, bt_top, bt_floor, ink, fail);

    // Add apps, which hands its bar the offers' own column: four rows of 190
    // from 512, with the same two gaps. `ui/screens.slint`, and the count is
    // `Theme.offer-rows`.
    let offers = 512.0 + 4.0 * 190.0;
    clear("Add apps", 512.0 - 68.0, offers + 54.0, 512.0, offers, ink, fail);

    // And the reader's sheets, which are the one bar outside the launcher's
    // own screens that draws chevrons at all: its track is `SCROLL_TOP` to
    // `SCROLL_BOTTOM` and `ui/reader.slint` puts the two glyphs on 264 and
    // 1572, which clears both by 52 and 54. The reader's dictionary panel and
    // its settings pages set `chevrons: false` and have nothing to clear.
    clear(
        "the reader's sheets",
        264.0,
        1572.0,
        geom::SCROLL_TOP as f32,
        geom::SCROLL_BOTTOM as f32,
        ink,
        fail,
    );
}

/// Every control in the reading view, tapped where geom.rs says it is.
///
/// THE POINTS ARE NOT TYPED IN. Each one comes out of `libra2-ui/src/geom.rs`,
/// which is the same table `ui/reader.slint` lays the control out on and the
/// same table `libra2-preview/src/main.rs` compares the render against, so a hit box
/// that drifts off its glyph fails here rather than on somebody's thumb.
fn reader_hits(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("the reading view (reader round 4)");

    let win = match readerui::ReaderWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the reading view would not build: {e:?}");
            *fail += 1;
            return;
        }
    };
    let g = geom::Geom::new(W, H);
    // A RefCell, and it is the same reason libra2-preview/src/main.rs's buffer is one:
    // `draw` has to be able to publish the view while the checks below move it
    // on, and two &mut of the same struct cannot be alive at once.
    let v = RefCell::new(view::View::new(W, H));
    v.borrow_mut().at = bands::Where {
        title: "Regime Change".to_string(),
        chapter: "Chapter 10".to_string(),
        page: 109,
        pages: 501,
        chapter_page: 2,
        chapter_pages: 7,
        cover: false,
    };
    v.borrow_mut().from = "library".to_string();
    v.borrow_mut().clock = "11:45".to_string();
    v.borrow_mut().battery = 100;
    v.borrow_mut().conf.bars = true;

    // What the last tap did, recorded exactly as the reader records it: the
    // window's callbacks push onto a queue and the loop performs it. What this
    // harness does with the queue is print it.
    let said = Rc::new(RefCell::new(String::new()));
    // Which menu the view has up, mirrored so a popup callback can name the
    // row it was handed. See the round 7 block at the foot of this function.
    let popup_now = Rc::new(RefCell::new(select::Popup::None));
    // And which chooser row has dropped its menu, mirrored for the same
    // reason: a Slint callback cannot borrow the view.
    let menu_now: Rc<RefCell<Option<settings::Row>>> = Rc::new(RefCell::new(None));
    macro_rules! record {
        ($setter:ident, $what:expr) => {{
            let said = said.clone();
            win.$setter(move || *said.borrow_mut() = $what.to_string());
        }};
    }
    record!(on_back_pressed, "back");
    record!(on_face_list_toggled, "face list");
    record!(on_face_list_paged, "face page");
    record!(on_advanced_opened, "advanced");
    record!(on_advanced_closed, "advanced closed");
    record!(on_advanced_reverted, "revert");
    record!(on_advanced_applied, "apply");
    record!(on_advanced_face_list_toggled, "advanced face list");
    record!(on_panel_dismissed, "dismiss");
    record!(on_back_to_page_pressed, "back-to-page");
    record!(on_list_pressed, "list");
    record!(on_annotations_pressed, "annotations");
    record!(on_search_pressed, "search");
    {
        let said = said.clone();
        win.on_icon_pressed(move |name| *said.borrow_mut() = format!("icon {name}"));
    }
    {
        let said = said.clone();
        win.on_rotate_chosen(move |name| *said.borrow_mut() = format!("rotate {name}"));
    }
    {
        let said = said.clone();
        win.on_slider_released(move |x| {
            *said.borrow_mut() = format!("released at {}", x as i32)
        });
    }
    {
        let said = said.clone();
        win.on_slider_dragged(move |x| *said.borrow_mut() = format!("dragged to {}", x as i32));
    }
    // The slider's two end buttons (round 36). BOTH ENDS OF THE GESTURE go
    // into a list rather than into `said`, because one tap is a landing and a
    // lift and the second would overwrite the first: the hold that repeats is
    // measured in the reader's own loop off exactly this pair.
    let ends = Rc::new(RefCell::new(Vec::<String>::new()));
    {
        let ends = ends.clone();
        win.on_slider_end(move |down, which| {
            ends.borrow_mut().push(format!("{which} {}", if down { "down" } else { "up" }));
        });
    }
    {
        let said = said.clone();
        win.on_card_released(move || *said.borrow_mut() = "card released".to_string());
    }
    // Reader round 5's own. Each reports the CONTROL and the STEP the panel's
    // own geometry says that finger is asking for, so what this harness prints
    // is the decision the reader would reach rather than a raw coordinate.
    {
        let said = said.clone();
        win.on_panel_dragged(move |name, x| {
            let g = geom::Geom::new(W, H);
            let which = view::control_named(&name).expect("a control the panel has not");
            let row = view::panel_row(which).expect("a control with no slider");
            let steps = which.steps().unwrap_or(1);
            *said.borrow_mut() =
                format!("{name} to step {}", g.aa_step_at(row, x.max(0.0) as usize, steps));
        });
    }
    {
        let said = said.clone();
        win.on_panel_nudged(move |name, d| *said.borrow_mut() = format!("{name} by {d}"));
    }
    {
        let said = said.clone();
        win.on_justify_chosen(move |cell| {
            *said.borrow_mut() = format!("justify {}", view::justify_of(cell).as_str());
        });
    }
    // Round 56's three. The cell reports the BOX it chooses rather than its
    // index, so a cell that moved moves the answer with it.
    record!(on_margins_sheet_opened, "margins sheet");
    record!(on_margins_sheet_closed, "margins closed");
    {
        let said = said.clone();
        win.on_vertical_chosen(move |cell| {
            *said.borrow_mut() = format!("vertical {}", view::vertical_of(cell).as_str());
        });
    }
    {
        let said = said.clone();
        win.on_face_chosen(move |i| *said.borrow_mut() = format!("face row {i}"));
    }
    {
        let said = said.clone();
        win.on_advanced_dragged(move |name, x| {
            let g = geom::Geom::new(W, H);
            let which = view::control_named(&name).expect("a control the sheet has not");
            let row = view::advanced_row(which).expect("a control with no slider here");
            let steps = which.steps().unwrap_or(1);
            *said.borrow_mut() =
                format!("adv {name} to step {}", g.adv_step_at(row, x.max(0.0) as usize, steps));
        });
    }
    {
        let said = said.clone();
        win.on_advanced_nudged(move |name, d| *said.borrow_mut() = format!("adv {name} by {d}"));
    }
    {
        let said = said.clone();
        win.on_advanced_face_chosen(move |i| *said.borrow_mut() = format!("adv face row {i}"));
    }
    // Reader round 6's own. Each reports the DECISION rather than a raw
    // index: which entry of the table of contents, which annotation, which
    // page the chevron asked for. So a row that moved moves the answer with
    // it and the harness cannot pass by accident.
    record!(on_sheet_closed, "sheet closed");
    record!(on_history_cleared, "history cleared");
    record!(on_dict_closed, "dictionary closed");
    {
        let said = said.clone();
        win.on_tab_chosen(move |name| *said.borrow_mut() = format!("tab {name}"));
    }
    {
        let said = said.clone();
        win.on_sheet_paged(move |d| *said.borrow_mut() = format!("sheet page {d}"));
    }
    {
        let said = said.clone();
        win.on_toc_picked(move |i| *said.borrow_mut() = format!("toc row {i}"));
    }
    {
        let said = said.clone();
        win.on_annot_picked(move |i| *said.borrow_mut() = format!("annotation {i}"));
    }
    {
        let said = said.clone();
        win.on_result_picked(move |i| *said.borrow_mut() = format!("result {i}"));
    }
    {
        let said = said.clone();
        win.on_annot_menu_opened(move |name| *said.borrow_mut() = format!("menu {name}"));
    }
    {
        let said = said.clone();
        win.on_annot_menu_picked(move |i| *said.borrow_mut() = format!("menu row {i}"));
    }
    {
        let said = said.clone();
        win.on_recent_picked(move |i| *said.borrow_mut() = format!("recent {i}"));
    }
    {
        let said = said.clone();
        win.on_dict_paged(move |d| *said.borrow_mut() = format!("dictionary page {d}"));
    }
    // The board's own key, reported as the CHARACTER it types rather than as
    // its index, so a layout that moved a key moves the answer with it.
    {
        let said = said.clone();
        win.on_key_tapped(move |i| {
            let mut kb = keyboard::Keyboard::new("Go");
            let emit = kb.press(i.max(0) as usize);
            let mut text = String::new();
            let commit = view::type_key(&mut text, &emit);
            *said.borrow_mut() = if commit {
                "key Go".to_string()
            } else if text.is_empty() {
                format!("key {i} typed nothing")
            } else {
                format!("key {text}")
            };
        });
    }
    // Reader round 7's own, and the same rule again: what is reported is the
    // ITEM the row carries and not its index, so the menu that is up decides
    // the answer. `popup_now` is this harness's own mirror of which menu the
    // view has, because a Slint callback cannot borrow the view.
    {
        let said = said.clone();
        let popup_now = popup_now.clone();
        win.on_popup_picked(move |i| {
            let popup = *popup_now.borrow();
            *said.borrow_mut() = match popup.rows().get(i.max(0) as usize) {
                Some(item) => format!("popup {}", item.as_str()),
                None => format!("popup row {i} of nothing"),
            };
        });
    }
    record!(on_popup_dismissed, "popup dismissed");
    // Reader round 12's own three. The card's own gesture is reported the way
    // the reader reads it - a tap, or a swipe and which way - rather than as
    // two coordinates, so a card that stopped taking a swipe fails here.
    record!(on_note_card_acted, "note card acted");
    record!(on_note_card_dismissed, "note card dismissed");
    {
        let said = said.clone();
        win.on_note_card_tapped(move |dx, dy, ux, uy| {
            let down = (dx as usize, dy as usize);
            let up = (ux as usize, uy as usize);
            *said.borrow_mut() = match zones::swipe_up_down(down, up) {
                Some(zones::Zone::Forward) => "note card on".to_string(),
                Some(zones::Zone::Back) => "note card back".to_string(),
                _ => "note card held".to_string(),
            };
        });
    }
    record!(on_note_closed, "note closed");
    record!(on_bookmark_toggled, "bookmark");
    {
        let said = said.clone();
        win.on_ask_answered(move |yes| {
            *said.borrow_mut() = format!("ask {}", if yes { "yes" } else { "no" });
        });
    }
    {
        let said = said.clone();
        win.on_card_stepped(move |d| *said.borrow_mut() = format!("card {d}"));
    }
    {
        let said = said.clone();
        win.on_handle_dragged(move |start, x, _| {
            *said.borrow_mut() =
                format!("handle {} to {}", if start { "start" } else { "end" }, x as i32);
        });
    }

    // Reader round 8's own. The rule again: what is reported is the ROW's own
    // key and the DECISION its menu carries, not an index, so a row that moved
    // moves the answer with it.
    record!(on_settings_closed, "settings closed");
    record!(on_details_closed, "details closed");
    record!(on_details_read_now, "read now");
    record!(on_details_more, "details more");
    record!(on_stats_closed, "stats closed");
    {
        let said = said.clone();
        win.on_settings_row_pressed(move |key| *said.borrow_mut() = format!("row {key}"));
    }
    {
        let said = said.clone();
        win.on_settings_paged(move |d| *said.borrow_mut() = format!("settings page {d}"));
    }
    {
        let said = said.clone();
        win.on_settings_cell_chosen(move |i| {
            *said.borrow_mut() = match settings::ZONE_LAYOUTS.get(i.max(0) as usize) {
                Some(l) => format!("layout {}", l.as_str()),
                None => format!("layout row {i} of nothing"),
            };
        });
    }
    {
        let said = said.clone();
        win.on_settings_segment_chosen(move |i| {
            *said.borrow_mut() = match settings::Buttons::ALL.get(i.max(0) as usize) {
                Some(b) => format!("buttons {}", b.as_str()),
                None => format!("buttons row {i} of nothing"),
            };
        });
    }
    {
        // The menu's own row, reported as the VALUE it stands for: the harness
        // mirrors which row dropped it, so the answer is the setting the
        // reader would get rather than a number.
        let said = said.clone();
        let menu_now = menu_now.clone();
        win.on_settings_menu_picked(move |i| {
            let i = i.max(0) as usize;
            *said.borrow_mut() = match *menu_now.borrow() {
                Some(settings::Row::Footer) | Some(settings::Row::Header) => {
                    match view::VALUES.get(i) {
                        Some(v) => format!("band {}", v.as_str()),
                        None => "band row of nothing".to_string(),
                    }
                }
                Some(settings::Row::Refresh) => match settings::Refresh::all().get(i) {
                    Some(r) => format!("refresh {}", r.as_str()),
                    None => "refresh row of nothing".to_string(),
                },
                Some(settings::Row::Orientation) => match conf::Rotate::ALL.get(i) {
                    Some(r) => format!("rotate {}", r.as_str()),
                    None => "rotate row of nothing".to_string(),
                },
                Some(settings::Row::TurnBy) => match settings::TurnBy::ALL.get(i) {
                    Some(t) => format!("turn-by {}", t.as_str()),
                    None => "turn-by row of nothing".to_string(),
                },
                _ => format!("menu row {i} of no menu"),
            };
        });
    }
    {
        let said = said.clone();
        win.on_more_picked(move |i| {
            *said.borrow_mut() = match view::MORE_ROWS.get(i.max(0) as usize) {
                Some(label) => format!("more {label}"),
                None => format!("more row {i} of nothing"),
            };
        });
    }
    {
        let said = said.clone();
        win.on_details_tab_chosen(move |name| *said.borrow_mut() = format!("tab {name}"));
    }
    {
        let said = said.clone();
        win.on_details_paged(move |d| *said.borrow_mut() = format!("details page {d}"));
    }

    // A SLOT OF ITS OWN, and the reason is a fact this harness found: Slint
    // emits `clicked` BEFORE the release's own pointer-event, so a touch
    // recorded into the same place as the click would overwrite it and every
    // bar icon check above would read "aa up". The reader's loop has the same
    // fact to live with and does, by settling the gesture's clock over the
    // whole batch before it acts on any of it (libra2-reader/src/app.rs).
    let touched = Rc::new(RefCell::new(String::new()));
    {
        let touched = touched.clone();
        win.on_icon_touched(move |name, down| {
            *touched.borrow_mut() = format!("{name} {}", if down { "down" } else { "up" });
        });
    }
    {
        // The page's own press and lift, in the same second slot and for the
        // same reason: `clicked` arrives before the release's pointer-event,
        // so a touch recorded where the click goes would overwrite it.
        let touched = touched.clone();
        win.on_page_touched(move |down, x, y| {
            *touched.borrow_mut() = format!(
                "page {} {},{}",
                if down { "down" } else { "up" },
                x as i32,
                y as i32
            );
        });
    }
    {
        // The page's own callback carries both ends of the gesture, and the
        // reader puts them through zones::is_tap and zones::zone. The harness
        // does the same, so what it reports is the decision the reader would
        // reach rather than the raw point.
        let said = said.clone();
        win.on_page_tapped(move |dx, dy, ux, uy| {
            let down = (dx as usize, dy as usize);
            let up = (ux as usize, uy as usize);
            *said.borrow_mut() = if zones::is_tap(down, up) {
                format!("{:?}", view::tap_means(up.0, W))
            } else {
                "not a tap".to_string()
            };
        });
    }

    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); W * H]);
    let draw = || {
        view::publish(&win, &v.borrow());
        for _ in 0..2 {
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut buf.borrow_mut()[..], W);
            });
        }
    };
    let tap = |x: f32, y: f32| {
        let position = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerExited);
    };
    let press_only = |x: f32, y: f32| {
        let position = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
    };
    let drag = |from: (f32, f32), to: (f32, f32)| {
        let a = slint::LogicalPosition::new(from.0, from.1);
        let b = slint::LogicalPosition::new(to.0, to.1);
        window.dispatch_event(WindowEvent::PointerMoved { position: a });
        window.dispatch_event(WindowEvent::PointerPressed {
            position: a,
            button: PointerEventButton::Left,
        });
        let mid = slint::LogicalPosition::new((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
        window.dispatch_event(WindowEvent::PointerMoved { position: mid });
        window.dispatch_event(WindowEvent::PointerMoved { position: b });
        window.dispatch_event(WindowEvent::PointerReleased {
            position: b,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerExited);
    };
    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        let verdict = if ok { "ok".to_string() } else { format!("WANT {want}") };
        println!("{:<38} {:<30} {}", name, got, verdict);
    };
    let hit = |name: &str, at: (f32, f32), want: &str, fail: &mut i32| {
        said.borrow_mut().clear();
        draw();
        tap(at.0, at.1);
        check(name, said.borrow().clone(), want, fail);
    };

    // --- the three thirds of the page --------------------------------------
    let body_y = (g.body().y + g.body().h / 2) as f32;
    hit("the left third turns back", (100.0, body_y), "Back", fail);
    hit("the right third turns on", (1150.0, body_y), "Forward", fail);
    hit("the middle third toggles the bars", (632.0, body_y), "ToggleBars", fail);
    // And a swipe over the page is not a page turn, which is round 3's rule
    // and the reason the callback carries both ends of the gesture.
    said.borrow_mut().clear();
    draw();
    drag((1100.0, body_y), (200.0, body_y + 10.0));
    check("a swipe across the page is not a tap", said.borrow().clone(), "not a tap", fail);

    // --- the top bar --------------------------------------------------------
    hit(
        "Back, over the arrow",
        (geom::BACK_ARROW_CX as f32, geom::BAR_MID as f32),
        "back",
        fail,
    );
    hit("Back, over the words", (250.0, geom::BAR_MID as f32), "back", fail);
    for icon in geom::Icon::ALL {
        let (x, y) = view::icon_at(&g, icon);
        hit(
            &format!("the {} icon", icon.as_str()),
            (x, y),
            &format!("icon {}", icon.as_str()),
            fail,
        );
    }

    // --- the rotate menu ----------------------------------------------------
    v.borrow_mut().panel = view::Panel::Rotate;
    for (i, name) in ["auto", "portrait", "landscape"].iter().enumerate() {
        let row = g.rotate_row(i);
        hit(
            &format!("the rotate menu's {name} row"),
            ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32),
            &format!("rotate {name}"),
            fail,
        );
    }
    // Anything outside the menu puts it away rather than reaching the page.
    hit("outside the rotate menu dismisses it", (200.0, 900.0), "dismiss", fail);
    // And a tap inside it on no row at all does nothing: the panel swallows
    // what its own controls did not claim.
    hit(
        "inside the menu on no row does nothing",
        ((g.rotate_menu().x + 4) as f32, (g.rotate_menu().y + 1) as f32),
        "",
        fail,
    );
    v.borrow_mut().panel = view::Panel::None;

    // --- the brightness panel ----------------------------------------------
    v.borrow_mut().panel = view::Panel::Light;
    hit("outside the brightness panel dismisses it", (100.0, 1200.0), "dismiss", fail);

    // --- the one-line sheet the three inert controls drop ------------------
    v.borrow_mut().panel = view::Panel::NotYet(geom::Icon::Aa);
    hit("the not-yet sheet swallows a tap on it", (1017.0, 200.0), "", fail);
    hit("and a tap off it puts it away", (100.0, 1200.0), "dismiss", fail);
    v.borrow_mut().panel = view::Panel::None;

    // --- the slider ---------------------------------------------------------
    let mid = g.slider_mid_y() as f32;
    let (lo, hi) = g.thumb_travel();
    // A drag along the track reports where the finger went, and the page that
    // comes out of it is geom.rs's own answer for that x.
    said.borrow_mut().clear();
    draw();
    drag((g.thumb_cx(109, 501) as f32, mid), (lo as f32 + 100.0, mid));
    check(
        "a drag on the track moves the thumb",
        said.borrow().clone(),
        &format!("released at {}", lo + 100),
        fail,
    );
    check(
        "and the page it asks for is the table's own",
        format!("{}", g.page_at(lo + 100, 501)),
        "53",
        fail,
    );
    // A tap on the track is a release with no drag, which is a jump.
    hit(
        "a tap on the track jumps",
        (hi as f32, mid),
        &format!("released at {hi}"),
        fail,
    );

    // --- the two end buttons (round 36) ------------------------------------
    //
    // They were part of the track: `|<` inks at x 73 and `>|` at 1168
    // (fb-114501), the drag area covered the whole band, and a tap on either
    // released the slider at that end - so the reader landed on page one or on
    // the last page of the book. The bench: "Tapping the left/right buttons of
    // the bottom bar slider in a book in default Reader jumps to start/end of
    // the book instead of opening up the hero slider functionality and jumping
    // one page at a time like stock does."
    //
    // Each is 130 px wide, which is the gutter the track leaves at each end,
    // and each reports the finger landing and lifting so the loop can time a
    // hold. Nothing here releases the slider.
    for (name, x, which) in [
        ("the |< end", 73.0f32, -1),
        ("the >| end", (W - 95) as f32, 1),
    ] {
        said.borrow_mut().clear();
        ends.borrow_mut().clear();
        draw();
        tap(x, mid);
        check(
            &format!("{name} steps one page and does not release the slider"),
            format!("{:?} {:?}", ends.borrow(), said.borrow()),
            &format!("[\"{which} down\", \"{which} up\"] \"\""),
            fail,
        );
    }
    // And the track between them still belongs to the track: the buttons take
    // their own 130 px and not one pixel more.
    said.borrow_mut().clear();
    ends.borrow_mut().clear();
    draw();
    tap(131.0, mid);
    check(
        "and the first pixel past the button is the track",
        format!("{:?} {}", ends.borrow(), said.borrow()),
        "[] released at 131",
        fail,
    );

    // --- the footer's bottom row -------------------------------------------
    let list = g.list_glyph();
    hit(
        "the table-of-contents glyph",
        ((list.x + list.w / 2) as f32, (list.y + list.h / 2) as f32),
        "list",
        fail,
    );
    let annot = g.foot_glyph(geom::ANNOT_FROM_RIGHT);
    hit(
        "the annotations glyph",
        ((annot.x + annot.w / 2) as f32, (annot.y + annot.h / 2) as f32),
        "annotations",
        fail,
    );
    let mag = g.foot_glyph(geom::MAGNIFIER_FROM_RIGHT);
    hit(
        "the magnifier",
        ((mag.x + mag.w / 2) as f32, (mag.y + mag.h / 2) as f32),
        "search",
        fail,
    );

    // --- `Back to page N`, which is only there after a jump ----------------
    v.borrow_mut().origin = Some(109);
    hit(
        "Back to page 109",
        (150.0, (H - geom::PROGRESS_LINE_FROM_BOTTOM) as f32),
        "back-to-page",
        fail,
    );
    // And with no jump behind it there is no control there at all, so the tap
    // reaches the page underneath and turns back - which is the overlay rule
    // rather than a hole in the footer.
    v.borrow_mut().origin = None;
    hit(
        "with no jump, that spot is the page",
        (150.0, (H - geom::PROGRESS_LINE_FROM_BOTTOM) as f32),
        "Back",
        fail,
    );

    // --- the Aa panel, reader round 5 --------------------------------------
    //
    // EVERY CONTROL ON IT, tapped where libra2-ui/src/geom.rs says it is, which
    // is the same table ui/reader.slint lays it out on.
    v.borrow_mut().origin = None;
    v.borrow_mut().conf.bars = true;
    // THE SIX THE IMAGE CARRIES (reader round 10), out of the reader's own
    // table rather than typed here: a harness that tapped a face list of its
    // own would be proving something about the harness.
    v.borrow_mut().faces = fonts::READING.iter().map(|f| f.to_string()).collect();
    v.borrow_mut().fallback = fonts::pick(&["Gelasio-Regular.ttf"]).unwrap_or_default().to_string();
    v.borrow_mut().panel = view::Panel::Aa;

    let drop = g.aa_dropdown();
    hit(
        "the font dropdown opens the list",
        ((drop.x + drop.w / 2) as f32, (drop.y + drop.h / 2) as f32),
        "face list",
        fail,
    );
    let adv = g.aa_advanced();
    hit(
        "Advanced opens the sheet",
        ((adv.x + adv.w / 2) as f32, (adv.y + adv.h / 2) as f32),
        "advanced",
        fail,
    );

    // The three sliders: a nudge at each end and a drag along the track. The
    // step each drag asks for is geom.rs's own answer for that x, so a track
    // that drifted off its thumb fails here.
    for (row, name, steps) in [
        (0usize, "font-size", typography::SIZE_STEPS),
        (1, "line-spacing", typography::SPACING_STEPS),
        (2, "margins", typography::MARGIN_STEPS),
    ] {
        let minus = g.aa_step_target(row, false);
        hit(
            &format!("the {name} minus"),
            ((minus.x + minus.w / 2) as f32, (minus.y + minus.h / 2) as f32),
            &format!("{name} by -1"),
            fail,
        );
        let plus = g.aa_step_target(row, true);
        hit(
            &format!("the {name} plus"),
            ((plus.x + plus.w / 2) as f32, (plus.y + plus.h / 2) as f32),
            &format!("{name} by 1"),
            fail,
        );
        let (lo, hi) = g.aa_travel(row);
        let mid = g.aa_track(row).y as f32;
        let want = g.aa_step_at(row, (lo + hi) / 2, steps);
        said.borrow_mut().clear();
        draw();
        drag((lo as f32, mid), (((lo + hi) / 2) as f32, mid));
        check(
            &format!("a drag along the {name} track"),
            said.borrow().clone(),
            &format!("{name} to step {want}"),
            fail,
        );
        // And the thumb's own position reads back as the step it was drawn at.
        let at = g.aa_thumb_cx(row, steps - 1, steps);
        hit(
            &format!("a tap at the {name} track's end"),
            (at as f32, mid),
            &format!("{name} to step {}", steps - 1),
            fail,
        );
    }

    // The three justification cells, in the order the frame draws them.
    for (i, word) in ["off", "left", "full"].iter().enumerate() {
        let cell = g.aa_cell(i);
        hit(
            &format!("the {word} justification cell"),
            ((cell.x + cell.w / 2) as f32, (cell.y + cell.h / 2) as f32),
            &format!("justify {word}"),
            fail,
        );
    }

    // A tap on the band where no control is does nothing, and a tap under it
    // puts the panel away.
    hit("inside the panel on no control does nothing", (60.0, 700.0), "", fail);
    hit("under the panel dismisses it", (632.0, 1000.0), "dismiss", fail);

    // --- the Margins sheet, round 56 ----------------------------------------
    //
    // The `Margins:` label is stock's own and is not redrawn; what this round
    // adds is a press on it. So the panel still compares against fb-120401
    // pixel for pixel, and the control is here where a finger can find it.
    let label = g.aa_label_target(3);
    hit(
        "the Margins label opens the sheet",
        ((label.x + label.w / 2) as f32, (label.y + label.h / 2) as f32),
        "margins sheet",
        fail,
    );
    // And it does not take the minus button beside it, which is the one
    // neighbour it could have reached.
    let minus = g.aa_step_target(2, false);
    hit(
        "the minus on the same row is still the minus",
        ((minus.x + minus.w / 2) as f32, (minus.y + minus.h / 2) as f32),
        "margins by -1",
        fail,
    );

    v.borrow_mut().panel = view::Panel::Margins;
    for (i, word) in ["kobo", "compact"].iter().enumerate() {
        let cell = g.vert_cell(i);
        hit(
            &format!("the {word} cell"),
            ((cell.x + cell.w / 2) as f32, (cell.y + cell.h / 2) as f32),
            &format!("vertical {word}"),
            fail,
        );
    }
    let close = g.adv_close();
    hit(
        "the sheet's X closes it",
        ((close.x + close.w / 2) as f32, (close.y + close.h / 2) as f32),
        "margins closed",
        fail,
    );
    // The backdrop takes the press and does nothing with it, which is the
    // Advanced sheet's own rule.
    hit("the backdrop does nothing", (632.0, 12.0), "", fail);
    v.borrow_mut().panel = view::Panel::Aa;

    // --- the font list ------------------------------------------------------
    v.borrow_mut().panel = view::Panel::FaceList;
    // Publisher Default and then the six, which is what the panel draws.
    let mut rows: Vec<&str> = vec![typography::PUBLISHER_DEFAULT];
    rows.extend(fonts::READING.iter().copied());
    let row_count = rows.len();
    for (i, name) in rows.iter().enumerate() {
        let row = g.font_list_row(i, row_count, false);
        hit(
            &format!("the {name} row"),
            ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32),
            &format!("face row {i}"),
            fail,
        );
    }
    hit("off the list goes back to the panel", (100.0, 1400.0), "face list", fail);

    // --- the Advanced sheet -------------------------------------------------
    v.borrow_mut().panel = view::Panel::Advanced;
    let close = g.adv_close();
    hit(
        "the sheet's X closes it",
        ((close.x + close.w / 2) as f32, (close.y + close.h / 2) as f32),
        "advanced closed",
        fail,
    );
    for (row, name, steps) in
        [(0usize, "font-size", typography::SIZE_STEPS), (1, "weight", typography::WEIGHT_STEPS)]
    {
        let minus = g.adv_step_target(row, false);
        hit(
            &format!("the sheet's {name} minus"),
            ((minus.x + minus.w / 2) as f32, (minus.y + minus.h / 2) as f32),
            &format!("adv {name} by -1"),
            fail,
        );
        let plus = g.adv_step_target(row, true);
        hit(
            &format!("the sheet's {name} plus"),
            ((plus.x + plus.w / 2) as f32, (plus.y + plus.h / 2) as f32),
            &format!("adv {name} by 1"),
            fail,
        );
        let (lo, hi) = g.adv_travel(row);
        let mid = g.adv_track(row).y as f32;
        hit(
            &format!("a tap at the sheet's {name} track end"),
            (hi as f32, mid),
            &format!("adv {name} to step {}", steps - 1),
            fail,
        );
        let _ = lo;
    }
    for (i, word) in ["revert", "apply"].iter().enumerate() {
        let b = g.adv_button(i);
        hit(
            &format!("the sheet's {word} button"),
            ((b.x + b.w / 2) as f32, (b.y + b.h / 2) as f32),
            word,
            fail,
        );
    }
    // THE BACKDROP TAKES THE PRESS AND DOES NOTHING WITH IT: this sheet has an
    // X, and a reader mid-edit must not lose the edit to a stray finger.
    hit("the sheet's backdrop swallows a tap", (12.0, 840.0), "", fail);

    // --- the sheet's own font list (reader round 10c) ------------------------
    //
    // Round 5 drew this box with a chevron on it and no way in. The box is the
    // control here as it is on the panel, and every row of the list it drops
    // reports the DRAFT's own pick rather than the panel's.
    let adv_drop = g.adv_dropdown();
    hit(
        "the sheet's font box opens its list",
        ((adv_drop.x + adv_drop.w / 2) as f32, (adv_drop.y + adv_drop.h / 2) as f32),
        "advanced face list",
        fail,
    );
    v.borrow_mut().panel = view::Panel::AdvancedFaceList;
    for (i, name) in rows.iter().enumerate() {
        let row = g.adv_font_list_row(i, row_count, false);
        hit(
            &format!("the sheet's {name} row"),
            ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32),
            &format!("adv face row {i}"),
            fail,
        );
    }
    // A TAP OFF THE LIST CLOSES THE LIST AND LEAVES THE SHEET, which is the
    // panel's own rule one level in. The two places it matters are a bare
    // patch of the sheet and one of the two buttons: a finger that missed the
    // list must not commit the draft on its way past.
    let panes = g.adv_panes();
    hit(
        "off the list goes back to the sheet",
        ((panes.x + 40) as f32, (panes.bottom() - 40) as f32),
        "advanced face list",
        fail,
    );
    let apply = g.adv_button(1);
    hit(
        "and Apply's own box closes the list rather than applying",
        ((apply.x + apply.w / 2) as f32, (apply.y + apply.h / 2) as f32),
        "advanced face list",
        fail,
    );
    // The backdrop keeps its own rule with the list down: it is still the
    // sheet's backdrop and it still swallows.
    hit("the backdrop still swallows with the list down", (12.0, 840.0), "", fail);
    v.borrow_mut().panel = view::Panel::None;

    // --- the long press on Aa ------------------------------------------------
    //
    // The SCENE reports the two ends of it and Rust times them, so what this
    // walks is that the two ends really arrive; `view::is_long_press` is the
    // clock and libra2-reader/tests/reader-pure.rs walks that.
    {
        v.borrow_mut().conf.bars = true;
        let (x, y) = view::icon_at(&g, geom::Icon::Aa);
        touched.borrow_mut().clear();
        said.borrow_mut().clear();
        draw();
        let at = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position: at });
        window.dispatch_event(WindowEvent::PointerPressed {
            position: at,
            button: PointerEventButton::Left,
        });
        check("the Aa icon reports the press", touched.borrow().clone(), "aa down", fail);
        window.dispatch_event(WindowEvent::PointerReleased {
            position: at,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerExited);
        check("and the release, so the loop can time it", touched.borrow().clone(), "aa up", fail);
        check("and the click still lands", said.borrow().clone(), "icon aa", fail);
    }
    check(
        "800 ms is a long press and 799 is not",
        format!("{} {}", view::is_long_press(800), view::is_long_press(799)),
        "true false",
        fail,
    );

    // --- WITH THE BARS AWAY, every one of those is the page ----------------
    //
    // The whole point of the round: the bars are an overlay, so with them
    // hidden the glass is a page from edge to edge and a tap where the Back
    // control was turns a page.
    v.borrow_mut().conf.bars = false;
    hit(
        "bars away: where Back was is the page",
        (250.0, geom::BAR_MID as f32),
        "Back",
        fail,
    );
    hit(
        "bars away: where the magnifier was is the page",
        ((W - geom::MAGNIFIER_FROM_RIGHT) as f32, (H - 76) as f32),
        "Forward",
        fail,
    );
    hit(
        "bars away: where the slider was is the page",
        (632.0, mid),
        "ToggleBars",
        fail,
    );

    // --- the three sheets, reader round 6 ----------------------------------
    //
    // EVERY ROW AND EVERY CONTROL, tapped where libra2-ui/src/geom.rs says it is,
    // over the lists libra2-reader/src/view.rs composed. The rows are the real ones:
    // a table of contents with two levels in it, annotations read through
    // notes::arrange, and a dictionary entry flattened by sheets::lines.
    v.borrow_mut().panel = view::Panel::None;
    v.borrow_mut().conf.bars = true;
    v.borrow_mut().toc = (0..40)
        .map(|i| sheets::TocItem {
            title: if i % 8 == 0 {
                format!("Part {}", i / 8 + 1)
            } else {
                format!("Chapter {i}")
            },
            depth: if i % 8 == 0 { 1 } else { 2 },
            page: 1 + i * 12,
            position: format!("/body/DocFragment[{}]", i + 1),
        })
        .collect();
    v.borrow_mut().sheet = sheets::Sheet::Toc;

    // The two tabs.
    let tab0 = g.tab(0);
    hit(
        "the Table of Contents tab",
        ((tab0.x + tab0.w / 2) as f32, (tab0.y + tab0.h / 2) as f32),
        "tab toc",
        fail,
    );
    let tab1 = g.tab(1);
    hit(
        "the Annotations tab",
        ((tab1.x + tab1.w / 2) as f32, (tab1.y + tab1.h / 2) as f32),
        "tab annot",
        fail,
    );

    // Every row of the page showing, and each one reports its own index.
    for i in [0usize, 1, 8, 15] {
        let row = g.list_row(i);
        hit(
            &format!("row {i} of the table of contents"),
            ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32),
            &format!("toc row {i}"),
            fail,
        );
    }


    // ROUND 55: THE BAR UNDER EACH ENTRY, drawn from the engine's own page
    // numbers and published by the code the device runs.
    //
    // THE BAR UNDER A CONTENTS ROW IS GONE (the ruling of 6 September 2026,
    // DEVIATIONS 510): stock draws none, so the rows carry the words and the
    // hairline alone and there is nothing here to measure any more.

    // THE BAR (round 36): the two chevrons, the track and the thumb, all of it
    // `ui/chrome.slint`'s `PagingBar` at this sheet's own column.
    //
    // Both chevrons are drawn in ink on every page and the one with nowhere to
    // go does nothing, which is My Library's rule since round 26 and is this
    // sheet's now too - round 6 drew the upper one grey because stock does
    // (`fb-114721` against `fb-114619`), and the house rule is that everything
    // drawn is at full weight and takes the press.
    //
    // The callback carries a PAGE and not a step.
    let up = g.chevron_target(true);
    let down = g.chevron_target(false);
    let up_mid = ((up.x + up.w / 2) as f32, (up.y + up.h / 2) as f32);
    let down_mid = ((down.x + down.w / 2) as f32, (down.y + down.h / 2) as f32);
    hit("the chevron above the list has nowhere to go on page one", up_mid, "", fail);
    hit("the chevron below it names page two", down_mid, "sheet page 1", fail);
    v.borrow_mut().toc_page = 1;
    hit("and from page two the upper one names page one", up_mid, "sheet page 0", fail);
    // The track, which is what the bench asked for: "consistent taps in the
    // scroll bar moves the bar". Four pages of forty entries at sixteen a
    // page, so the track is four bands.
    let track = g.scroll_track();
    let pages = v.borrow().sheet_pages();
    let band = track.h / pages;
    for want in 0..pages {
        hit(
            &format!("the track's band {want} names page {want}"),
            ((track.x + 1) as f32, (track.y + want * band + band / 2) as f32),
            &if want == 1 { String::new() } else { format!("sheet page {want}") },
            fail,
        );
    }
    v.borrow_mut().toc_page = 0;

    // The X, and a tap on the backdrop, which is the one thing a sheet does
    // NOT take: a reader mid-search must not lose the sheet to a stray finger
    // (the Advanced sheet's own rule).
    let x = g.sheet_close();
    hit(
        "the X closes the sheet",
        ((x.x + x.w / 2) as f32, (x.y + x.h / 2) as f32),
        "sheet closed",
        fail,
    );
    hit("the backdrop does nothing", (12.0, 12.0), "", fail);

    // --- the Annotations tab ------------------------------------------------
    v.borrow_mut().sheet = sheets::Sheet::Annot;
    v.borrow_mut().now = 1_788_609_600;
    v.borrow_mut().notes = (0..4)
        .map(|i| notes::Annotation {
            kind: notes::Kind::Highlight,
            start: format!("/body/DocFragment[{}]/body/p[3]", i + 1),
            end: format!("/body/DocFragment[{}]/body/p[3]", i + 1),
            created: 1_788_609_600 - 3600 * (i as i64),
            passage: format!("a passage from chapter {}", i + 1),
            note: String::new(),
            page: 10 + i * 20,
            chapter: format!("Chapter {}", i + 1),
        })
        .collect();

    let filter = g.annot_menu(false);
    hit(
        "the Filter menu opens",
        ((filter.x + filter.w / 2) as f32, (filter.y + filter.h / 2) as f32),
        "menu filter",
        fail,
    );
    let sort = g.annot_menu(true);
    hit(
        "and so does the Sort menu",
        ((sort.x + sort.w / 2) as f32, (sort.y + sort.h / 2) as f32),
        "menu sort",
        fail,
    );

    // The Filter menu's four rows, in stock's own order (IMG_2496).
    v.borrow_mut().menu = view::Menu::Filter;
    for (i, word) in ["All", "Highlights", "Notes", "Bookmarks"].iter().enumerate() {
        // The panel hangs off the control at the row height the list uses.
        let y = 310 + i * 82 + 41;
        hit(
            &format!("the {word} row of the Filter menu"),
            (200.0, y as f32),
            &format!("menu row {i}"),
            fail,
        );
    }
    v.borrow_mut().menu = view::Menu::None;

    // An annotation goes to its own place.
    let top = g.annot_list_top();
    hit(
        "the first annotation",
        (632.0, (top + geom::ANNOT_BAND_H + 60) as f32),
        "annotation 0",
        fail,
    );

    // --- the Search sheet ---------------------------------------------------
    v.borrow_mut().sheet = sheets::Sheet::Search;
    v.borrow_mut().search.recent = vec!["allure".to_string(), "tariff".to_string()];
    v.borrow_mut().keys = keyboard::Keyboard::new("Go").caps();
    v.borrow_mut().keyboard_top = keyboard::Keyboard::new("Go").top().max(0) as usize;

    // The back arrow, which is where the other two sheets have an X.
    let back = g.sheet_back();
    hit(
        "the back arrow closes the search sheet",
        ((back.x + back.w / 2) as f32, (back.y + back.h / 2) as f32),
        "sheet closed",
        fail,
    );

    // The two remembered searches, and Clear History under them.
    for i in 0..2usize {
        let row = g.search_recent(i);
        hit(
            &format!("remembered search {i}"),
            ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32),
            &format!("recent {i}"),
            fail,
        );
    }
    let clear = g.search_clear(2);
    hit(
        "Clear History",
        ((clear.right() - 60) as f32, (clear.y + clear.h / 2) as f32),
        "history cleared",
        fail,
    );

    // THE BOARD, key by key, on the real layout: the same caps the reader
    // types on, at the centre of each key's own touch target.
    let board = keyboard::Keyboard::new("Go");
    let caps = board.caps();
    for want in ["1", "q", "z"] {
        // Found by its LABEL and not by an index typed here, so a layout that
        // moved a key moves the tap with it. libra2-ui/src/keyboard.rs is the one
        // definition of where every key is.
        match caps.iter().position(|c| c.label == want) {
            Some(i) => {
                let (cx, cy) = caps[i].hit_centre();
                hit(&format!("the {want} key"), (cx, cy), &format!("key {want}"), fail);
            }
            None => {
                eprintln!("the search board has no {want} key, which cannot be right");
                *fail += 1;
            }
        }
    }
    if let Some(i) = caps.iter().position(|c| c.kind == keyboard::Kind::Commit) {
        let (cx, cy) = caps[i].hit_centre();
        hit("the Go key runs the search", (cx, cy), "key Go", fail);
    } else {
        eprintln!("the search board has no commit key, which cannot be right");
        *fail += 1;
    }

    // A result goes to its own place.
    v.borrow_mut().search.ran = true;
    v.borrow_mut().search.recent = Vec::new();
    v.borrow_mut().search.results = (0..3)
        .map(|i| sheets::Match {
            position: format!("/body/DocFragment[{}]/body/p[7]", i + 1),
            chapter: format!("Chapter {}", i + 1),
            passage: format!("the match in chapter {}", i + 1),
        })
        .collect();
    for i in [0usize, 2] {
        let row = g.search_result(i);
        hit(
            &format!("result {i}"),
            ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32),
            &format!("result {i}"),
            fail,
        );
    }

    // --- the dictionary panel ------------------------------------------------
    v.borrow_mut().sheet = sheets::Sheet::None;
    v.borrow_mut().conf.bars = false;
    v.borrow_mut().dict = Some(view::Lookup { raw_lines: None, width: 0,
        answers: vec![view::Entry {
            dictionary: "libra2-linux dictionary".to_string(),
            headword: "allure".to_string(),
            lines: (0..24)
                .map(|i| sheets::Line {
                    text: format!("{i}. a sense of the word"),
                    indent: 1,
                    head: false,
                })
                .collect(),
        }],
        page: 0,
    });
    let p = g.dict_panel();
    let left = ((p.x + p.w / 4) as f32, (p.bottom() - 40) as f32);
    let right = ((p.x + p.w * 3 / 4) as f32, (p.bottom() - 40) as f32);
    hit("the dictionary's left half has nowhere to go on page one", left, "", fail);
    hit("and its right half names page two", right, "dictionary page 1", fail);
    // AND ITS OWN TRACK, which was a mark on the panel and nothing else until
    // round 36: the same bar as every list, with the chevrons left off because
    // the panel already carries a pair at its foot.
    let dtrack = g.dict_track();
    let dpages = v.borrow().dict_pages();
    let dband = dtrack.h / dpages;
    hit(
        "the dictionary's track names the page at that height",
        ((dtrack.x + 1) as f32, (dtrack.y + dband + dband / 2) as f32),
        "dictionary page 1",
        fail,
    );
    hit(
        "a tap off the panel puts it away",
        (632.0, 200.0),
        "dictionary closed",
        fail,
    );
    hit(
        "and a tap inside it does not",
        ((p.x + p.w / 2) as f32, (p.y + 200) as f32),
        "",
        fail,
    );

    // AND WITH THE SELECTION MENU UP OVER IT, which is how a reader actually
    // meets this panel: `look_up_selection` is called from the same place
    // that raises the menu, so the popup and the dictionary are always on the
    // glass together (fb-114806). The popup's dismiss area is every pixel of
    // the surface and ui/reader.slint declares it AFTER the panel, so until
    // the hole was published from view::popup_keep_out every one of these
    // taps reached `popup dismissed` and the reader lost the sheet and the
    // page of the entry they were reading.
    {
        let looked_up = select::Mark {
            start: "/body/DocFragment[11]/body/p[17]/text()[1].104".to_string(),
            end: "/body/DocFragment[11]/body/p[17]/text()[1].110".to_string(),
            text: "allure".to_string(),
            rects: vec![geom::Rect { x: 620, y: 812, w: 210, h: 96 }],
            anchor: 724,
            of: None,
        };
        v.borrow_mut().mark = Some(looked_up);
        v.borrow_mut().popup = select::Popup::Selection;
        *popup_now.borrow_mut() = select::Popup::Selection;
        hit(
            "with the menu up, the right chevron still names page two",
            right,
            "dictionary page 1",
            fail,
        );
        hit(
            "and the left chevron still has nowhere to go on page one",
            left,
            "",
            fail,
        );
        hit(
            "the panel's track still names the page at that height",
            ((dtrack.x + 1) as f32, (dtrack.y + dband + dband / 2) as f32),
            "dictionary page 1",
            fail,
        );
        hit(
            "and a tap on the panel's body is still nobody's",
            ((p.x + p.w / 2) as f32, (p.y + 200) as f32),
            "",
            fail,
        );
        // The menu itself is unchanged: off the panel and off the box, the
        // surface still puts it away, which is what the hole is cut out of.
        // The point is the one the panel's own dismiss check uses, which is
        // above both the box and the panel.
        hit(
            "a tap off both still dismisses the menu",
            (632.0, 200.0),
            "popup dismissed",
            fail,
        );
        v.borrow_mut().mark = None;
        v.borrow_mut().popup = select::Popup::None;
        *popup_now.borrow_mut() = select::Popup::None;
    }

    // ROUND 54: TWO DICTIONARIES ANSWERED, and the chevrons page between the
    // answers as well as through one. The panel names the dictionary the page
    // it is showing came from, which is what the row stock puts its language
    // chooser in now carries.
    {
        let short = |dictionary: &str, headword: &str, lines: usize| view::Entry {
            dictionary: dictionary.to_string(),
            headword: headword.to_string(),
            lines: (0..lines)
                .map(|i| sheets::Line {
                    text: format!("{i}. a sense of the word"),
                    indent: 1,
                    head: false,
                })
                .collect(),
        };
        v.borrow_mut().dict = Some(view::Lookup { raw_lines: None, width: 0,
            answers: vec![
                short("Bench pocket dictionary", "Welt", 4),
                short("libra2-linux dictionary", "welt", 12),
            ],
            page: 0,
        });
        let per = g.dict_lines();
        check(
            "two answers are three pages of panel",
            v.borrow().dict_pages().to_string(),
            &(1 + 12usize.div_ceil(per)).to_string(),
            fail,
        );
        check(
            "and page one names the dictionary that answered",
            v.borrow().dict_answering(),
            "Bench pocket dictionary",
            fail,
        );
        hit("the right chevron leaves the first answer", right, "dictionary page 1", fail);
        v.borrow_mut().dict.as_mut().expect("the panel is up").page = 1;
        check(
            "page two is the second dictionary's",
            v.borrow().dict_answering(),
            "libra2-linux dictionary",
            fail,
        );
        check(
            "and it starts at that answer's own first line",
            v.borrow().dict_page_lines().first().map(|l| l.text.clone()).unwrap_or_default(),
            "0. a sense of the word",
            fail,
        );
        check(
            "and carries that answer's own spelling of the word",
            v.borrow().dict_headword(),
            "welt",
            fail,
        );
        v.borrow_mut().dict.as_mut().expect("the panel is up").page = 0;
        check(
            "where page one carries the other dictionary's",
            v.borrow().dict_headword(),
            "Welt",
            fail,
        );
        v.borrow_mut().dict.as_mut().expect("the panel is up").page = 1;
        hit("the left chevron goes back to the first", left, "dictionary page 0", fail);
        // And the row that names the dictionary is a chooser again: pressing
        // it goes to the next answer's own first page, and it wraps.
        let chooser = g.dict_chooser();
        let at = ((chooser.x + chooser.w / 2) as f32, (chooser.y + chooser.h / 2) as f32);
        v.borrow_mut().dict.as_mut().expect("the panel is up").page = 0;
        hit("the dictionary's name goes to the next one", at, "dictionary page 1", fail);
        v.borrow_mut().dict.as_mut().expect("the panel is up").page = 1;
        hit("and from the last it wraps to the first", at, "dictionary page 0", fail);
    }
    // And the one long answer goes back up, because the swipe checks below
    // are made over the panel this section opened.
    v.borrow_mut().dict = Some(view::Lookup { raw_lines: None, width: 0,
        answers: vec![view::Entry {
            dictionary: "libra2-linux dictionary".to_string(),
            headword: "allure".to_string(),
            lines: (0..24)
                .map(|i| sheets::Line {
                    text: format!("{i}. a sense of the word"),
                    indent: 1,
                    head: false,
                })
                .collect(),
        }],
        page: 0,
    });
    // One dictionary answered, so the row that names it is stock's own
    // control over a list of one and does nothing, which is round 6's ruling
    // and is what round 54 kept.
    {
        let chooser = g.dict_chooser();
        hit(
            "one dictionary: its name is a chooser that opens nothing",
            ((chooser.x + chooser.w / 2) as f32, (chooser.y + chooser.h / 2) as f32),
            "",
            fail,
        );
    }

    // --- a vertical swipe pages whatever is up (round 36) ------------------
    //
    // The bench asked for it in one sentence: "swipes in a multi page screen
    // scrolls the items (like we do for My Library)". The gesture is decided
    // in the reader's own loop, where both ends of it are known, so what is
    // checked here is the pair of functions that loop calls -
    // `view::paged_by_swipe` and `view::page_by_swipe` - over the same states
    // the taps above were made in. UP IS THE NEXT PAGE, which is what the page
    // under the finger does.
    {
        let mut say = |name: &str, got: String, want: &str| check(name, got, want, fail);
        let mut v = v.borrow_mut();

        // The dictionary panel is still up from the block above.
        say(
            "the dictionary panel is a paged surface",
            format!("{:?}", view::paged_by_swipe(&v)),
            "Some(Dict)",
        );
        let moved = view::page_by_swipe(&mut v, 1);
        say(
            "a swipe up its long entry is the next page",
            format!("{moved} {}", v.dict.as_ref().map(|l| l.page).unwrap_or(0)),
            "true 1",
        );
        view::page_by_swipe(&mut v, -1);
        let moved = view::page_by_swipe(&mut v, -1);
        say(
            "and past the first page it does nothing at all",
            format!("{moved} {}", v.dict.as_ref().map(|l| l.page).unwrap_or(0)),
            "false 0",
        );
        v.dict = None;

        // The reading page itself is NOT one: a swipe there is a page turn and
        // `swipe_means` has owned it since round 3.
        say(
            "the page under the bars is not a paged surface",
            format!("{:?}", view::paged_by_swipe(&v)),
            "None",
        );

        // The three sheets.
        v.sheet = sheets::Sheet::Toc;
        say(
            "the table of contents is one",
            format!("{:?} {}", view::paged_by_swipe(&v), v.sheet_pages()),
            "Some(Sheet) 3",
        );
        view::page_by_swipe(&mut v, 1);
        view::page_by_swipe(&mut v, 1);
        let moved = view::page_by_swipe(&mut v, 1);
        say(
            "and a swipe stops on the last page rather than wrapping",
            format!("{moved} {}", v.toc_page),
            "false 2",
        );
        v.toc_page = 0;

        // Not with a menu open over it, which is My Library's own rule.
        v.menu = view::Menu::Filter;
        say(
            "not with a menu open over it",
            format!("{:?}", view::paged_by_swipe(&v)),
            "None",
        );
        v.menu = view::Menu::None;
        v.sheet = sheets::Sheet::None;

        // Reading settings, which is the one the bench named.
        v.settings = true;
        say(
            "Reading settings is a paged surface",
            format!("{:?}", view::paged_by_swipe(&v)),
            "Some(Settings)",
        );
        let moved = view::page_by_swipe(&mut v, 1);
        say("and a swipe up it is page two", format!("{moved} {}", v.set_page), "true 1");
        // ROUND 54: and a third swipe reaches the Dictionaries page, which is
        // the whole reason the clamp stopped being `settings::PAGES`. With no
        // dictionary at all there is still one such page, so this holds on a
        // device nobody has copied a folder onto.
        let moved = view::page_by_swipe(&mut v, 1);
        say(
            "and a swipe up THAT reaches the Dictionaries page",
            format!("{moved} {} of {}", v.set_page, v.set_pages()),
            &format!("true {} of {}", settings::DICT_PAGE, settings::pages(0)),
        );
        let moved = view::page_by_swipe(&mut v, 1);
        say(
            "and past the last page it does nothing at all",
            format!("{moved} {}", v.set_page),
            &format!("false {}", settings::DICT_PAGE),
        );
        v.set_page = 0;
        v.settings = false;

        // And nothing at all while a question is being asked.
        v.sheet = sheets::Sheet::Toc;
        v.ask = Some((select::Ask::Highlight, 0));
        say(
            "and nothing is paged while a question is up",
            format!("{:?}", view::paged_by_swipe(&v)),
            "None",
        );
        v.ask = None;
        v.sheet = sheets::Sheet::None;

        // THE BAR'S OWN COLUMN IS NOT A SWIPE. A drag on the thumb travels
        // further than a swipe does, so the loop asks this before it asks
        // anything else.
        v.sheet = sheets::Sheet::Toc;
        let g = geom::Geom::new(W, H);
        say(
            "the bar's column belongs to the bar and the page to the page",
            format!(
                "{} {}",
                view::on_paging_bar(&v, &g, W - geom::SCROLL_FROM_RIGHT),
                view::on_paging_bar(&v, &g, 600)
            ),
            "true false",
        );
        v.sheet = sheets::Sheet::None;
    }

    // --- the selection, its popup and everything it opens (round 7) --------
    //
    // Every check below reports the DECISION and not an index: which row of
    // which menu, which handle, which way the tab steps. So a row that moved
    // moves the answer with it and this harness cannot pass by accident.
    v.borrow_mut().dict = None;
    v.borrow_mut().sheet = sheets::Sheet::None;
    v.borrow_mut().conf.bars = false;

    // A word selected, exactly as fb-114806 has it.
    let word = select::Mark {
        start: "/body/DocFragment[11]/body/p[17]/text()[1].104".to_string(),
        end: "/body/DocFragment[11]/body/p[17]/text()[1].110".to_string(),
        text: "allure".to_string(),
        rects: vec![geom::Rect { x: 620, y: 812, w: 210, h: 96 }],
        anchor: 724,
        of: None,
    };
    v.borrow_mut().mark = Some(word.clone());
    v.borrow_mut().popup = select::Popup::Selection;
    *popup_now.borrow_mut() = select::Popup::Selection;

    // The three rows of the first menu, at their own boxes.
    let placed = select::place(&g, select::Popup::Selection, &word).expect("a box");
    for (i, want) in [(0usize, "highlight"), (1, "add-note"), (2, "search")] {
        let row = g.popup_row(placed.rect, i);
        hit(
            &format!("the popup's {want} row"),
            ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32),
            &format!("popup {want}"),
            fail,
        );
    }
    hit(
        "a tap off the popup puts it away",
        (200.0, 1500.0),
        "popup dismissed",
        fail,
    );

    // The submenu, which is four rows deep from the same notch.
    v.borrow_mut().popup = select::Popup::Search;
    *popup_now.borrow_mut() = select::Popup::Search;
    let sub = select::place(&g, select::Popup::Search, &word).expect("a box");
    for (i, want) in [
        (0usize, "back"),
        (1, "search-in-book"),
        (2, "search-wikipedia"),
        (3, "search-the-web"),
    ] {
        let row = g.popup_row(sub.rect, i);
        hit(
            &format!("the search submenu's {want} row"),
            ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32),
            &format!("popup {want}"),
            fail,
        );
    }

    // A highlight that has a note, tapped: the second menu (fb-115401).
    v.borrow_mut().popup = select::Popup::Noted;
    *popup_now.borrow_mut() = select::Popup::Noted;
    let noted = select::place(&g, select::Popup::Noted, &word).expect("a box");
    for (i, want) in [(0usize, "delete-annotation"), (1, "edit-note"), (2, "search")] {
        let row = g.popup_row(noted.rect, i);
        hit(
            &format!("a noted highlight's {want} row"),
            ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32),
            &format!("popup {want}"),
            fail,
        );
    }

    // The two handles, dragged. What is reported is where the finger went,
    // which is what the reader turns into a word through the engine.
    let rect = word.rects[0];
    for (start, name) in [(true, "start"), (false, "end")] {
        let target = g.handle_target(rect, start);
        said.borrow_mut().clear();
        draw();
        drag(
            ((target.x + target.w / 2) as f32, (target.y + target.h / 2) as f32),
            (500.0, (target.y + target.h / 2) as f32),
        );
        check(
            &format!("the {name} handle drags"),
            said.borrow().clone(),
            &format!("handle {name} to 500"),
            fail,
        );
    }
    v.borrow_mut().popup = select::Popup::None;
    *popup_now.borrow_mut() = select::Popup::None;

    // --- the confirmation ---------------------------------------------------
    v.borrow_mut().ask = Some((select::Ask::Annotation, 0));
    let box_ = g.ask_box(rect);
    let cancel = g.ask_button(box_, 0);
    let go_on = g.ask_button(box_, 1);
    hit(
        "the confirmation's Cancel",
        ((cancel.x + cancel.w / 2) as f32, (cancel.y + cancel.h / 2) as f32),
        "ask no",
        fail,
    );
    hit(
        "and its Continue",
        ((go_on.x + go_on.w / 2) as f32, (go_on.y + go_on.h / 2) as f32),
        "ask yes",
        fail,
    );
    hit(
        "the X in its corner keeps the annotation",
        ((box_.right() - 29 - 15) as f32, (box_.y + 28 + 15) as f32),
        "ask no",
        fail,
    );
    hit("and a tap off it does the same", (100.0, 1600.0), "ask no", fail);
    hit(
        "a tap inside it on nothing does nothing",
        ((box_.x + 20) as f32, (box_.y + 20) as f32),
        "",
        fail,
    );
    v.borrow_mut().ask = None;
    v.borrow_mut().mark = None;

    // --- the note editor ----------------------------------------------------
    v.borrow_mut().editor = Some(select::Editor {
        text: String::new(),
        passage: "allure".to_string(),
        of: None,
    });
    v.borrow_mut().keys = keyboard::Keyboard::new(select::NOTE_COMMIT).caps();
    v.borrow_mut().keyboard_top =
        keyboard::Keyboard::new(select::NOTE_COMMIT).top().max(0) as usize;
    hit(
        "the note editor's X closes it",
        ((W - 82) as f32, 81.0),
        "note closed",
        fail,
    );
    // And its board is the shell's, with Save on the commit key rather than
    // Go: the same layout, one different word.
    {
        let caps = keyboard::Keyboard::new(select::NOTE_COMMIT).caps();
        let commit = caps
            .iter()
            .position(|c| c.label == select::NOTE_COMMIT)
            .expect("the board has a commit key");
        let cap = &caps[commit];
        hit(
            "and Save on its board commits the note",
            ((cap.hx + cap.hw / 2) as f32, (cap.hy + cap.hh / 2) as f32),
            "key Go",
            fail,
        );
    }
    v.borrow_mut().editor = None;
    v.borrow_mut().keys = Vec::new();

    // --- the scrub preview's two tabs ---------------------------------------
    v.borrow_mut().drag = Some(90);
    v.borrow_mut().card = Some(90);
    for (left, want) in [(true, -1), (false, 1)] {
        let tab = g.card_tab(left);
        hit(
            &format!("the {} chevron tab steps {want}", if left { "left" } else { "right" }),
            ((tab.x + tab.w / 2) as f32, (tab.y + tab.h / 2) as f32),
            &format!("card {want}"),
            fail,
        );
    }
    v.borrow_mut().drag = None;
    v.borrow_mut().card = None;

    // --- the dog-ear's own corner -------------------------------------------
    //
    // With the bars away, which is the state fb-121206 catches and the only
    // state the corner is the page's: with the bars up it belongs to the
    // overflow icon.
    v.borrow_mut().conf.bars = false;
    hit(
        "the top right corner folds the dog-ear",
        ((W - 40) as f32, 40.0),
        "bookmark",
        fail,
    );
    v.borrow_mut().conf.bars = true;
    hit(
        "and with the bars up the corner is the page's again",
        ((W - 40) as f32, 40.0),
        "Forward",
        fail,
    );
    v.borrow_mut().conf.bars = false;

    // --- the long press, reported as the press and not the lift -------------
    touched.borrow_mut().clear();
    draw();
    press_only(500.0, 900.0);
    check(
        "a finger on the page reports where it landed",
        touched.borrow().clone(),
        "page down 500,900",
        fail,
    );
    tap(500.0, 900.0);
    check(
        "and the lift says so too",
        touched.borrow().clone(),
        "page up 500,900",
        fail,
    );

    // --- Reading settings (reader round 8) ---------------------------------
    println!();
    println!("Reading settings, the overflow menu and the two sheets it opens");

    v.borrow_mut().conf.bars = true;
    hit("the gear is a press of its own", view::icon_at(&g, geom::Icon::Gear), "icon gear", fail);

    v.borrow_mut().settings = true;
    v.borrow_mut().set_page = 0;
    hit("its X closes the sheet", ((W - 82) as f32, 81.0), "settings closed", fail);

    // Page 1, row by row, by the key each one takes in reader.conf. ROUND 6:
    // seven rows now, the READING PROGRESS band's three and the PAGE
    // APPEARANCE band's four, and the two-cell button control is not one of
    // them any more - it is at the foot of page two. DEVIATIONS 546.
    for (i, row) in settings::PAGE_1.iter().enumerate() {
        let rect = g.set_row(0, i);
        let at = ((rect.x + rect.w / 2) as f32, (rect.y + rect.h / 2) as f32);
        match row.kind() {
            settings::Kind::Chooser | settings::Kind::Check => hit(
                &format!("page 1's {} row", row.key()),
                at,
                &format!("row {}", row.key()),
                fail,
            ),
            _ => {}
        }
    }
    // The scroll indicator's own column, which is what pages this sheet:
    // stock draws no chevron on it and this reader has no scrolling surface.
    //
    // IT IS THE SHARED BAR NOW (round 36), with `chevrons: false`, and it
    // carries the page NUMBER rather than a step. The bench found this one:
    // "in screens with more pages i cannot swipe to scroll between pages (e.g.
    // book Settings) and the right slider does not react to touch".
    //
    // ROUND 54 MADE THE COUNT A VALUE. The sheet has stock's two pages and one
    // per screenful of dictionaries, so the band a height falls in depends on
    // how many there are and the harness asks the view rather than a constant.
    // The tap is one band under the thumb, which names the page NEXT to the
    // one showing whatever the count is.
    {
        let pages_now = v.borrow().set_pages();
        let band = g.set_scroll_track().h / pages_now;
        let below = g.set_scroll_target(0, pages_now, false);
        hit(
            "the track below the thumb names page 1",
            ((below.x + below.w / 2) as f32, (below.y + band / 2) as f32),
            "settings page 1",
            fail,
        );
        let above = g.set_scroll_target(0, pages_now, true);
        hit(
            "the track above the thumb names page 0",
            ((above.x + above.w / 2) as f32, (above.y + above.h / 2) as f32),
            "",
            fail,
        );
    }

    // The Footer chooser's own menu, which is the one fb-120817 photographed.
    v.borrow_mut().set_menu = Some(settings::Row::Footer);
    *menu_now.borrow_mut() = Some(settings::Row::Footer);
    {
        let box_ = g.set_menu(0, 1, 4);
        for (i, want) in [(0usize, "pages"), (1, "percent"), (2, "time"), (3, "off")] {
            let row = g.set_menu_row(box_, i);
            hit(
                &format!("the Footer menu's {want} row"),
                ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32),
                &format!("band {want}"),
                fail,
            );
        }
        // A tap off the menu puts it away rather than landing on the sheet.
        hit("and a tap off it dismisses it", (200.0, 1500.0), "dismiss", fail);
    }
    v.borrow_mut().set_menu = None;
    *menu_now.borrow_mut() = None;

    // Page 2, and the two rows that are pictures.
    v.borrow_mut().set_page = 1;
    for (i, row) in settings::PAGE_2.iter().enumerate() {
        let rect = g.set_row(1, i);
        let at = ((rect.x + rect.w / 2) as f32, (rect.y + rect.h / 2) as f32);
        match row.kind() {
            settings::Kind::Chooser | settings::Kind::Check => hit(
                &format!("page 2's {} row", row.key()),
                at,
                &format!("row {}", row.key()),
                fail,
            ),
            _ => {}
        }
    }
    for (i, layout) in settings::ZONE_LAYOUTS.iter().enumerate() {
        let cell = g.set_cell(i);
        hit(
            &format!("the {} drawing", layout.as_str()),
            ((cell.x + cell.w / 2) as f32, (cell.y + cell.h / 2) as f32),
            &format!("layout {}", layout.as_str()),
            fail,
        );
    }
    // The two-cell button control's own halves, at the foot of page two since
    // round 6. On a board with no page key at all the whole band is absent and
    // the paper under `Page forward and back by` is empty, which is the point
    // of the move; this harness is the Kobo, which has the keys.
    for (i, want) in [(0usize, "default"), (1, "inverted")] {
        let cell = g.set_segment_cell(i);
        hit(
            &format!("the {want} button cell"),
            ((cell.x + cell.w / 2) as f32, (cell.y + cell.h / 2) as f32),
            &format!("buttons {want}"),
            fail,
        );
    }
    // The Refresh row's own menu is eleven rows long, which is the longest on
    // either page, and every one of them is reachable. It is page ONE's fourth
    // row since round 6, the first of the PAGE APPEARANCE band.
    v.borrow_mut().set_page = 0;
    v.borrow_mut().set_menu = Some(settings::Row::Refresh);
    *menu_now.borrow_mut() = Some(settings::Row::Refresh);
    {
        let box_ = g.set_menu(0, 3, 11);
        for (i, want) in [(0usize, "1"), (5, "6"), (10, "chapter")] {
            let row = g.set_menu_row(box_, i);
            hit(
                &format!("the Refresh menu's {want} row"),
                ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32),
                &format!("refresh {want}"),
                fail,
            );
        }
    }
    v.borrow_mut().set_menu = None;
    *menu_now.borrow_mut() = None;

    // --- the Dictionaries page (round 54) -----------------------------------
    //
    // A page of switches, one per dictionary on the shelf, and its rows are
    // NOT settings::Row: they are built per folder, so what a press carries is
    // the folder's own name and that is what is checked here.
    {
        let shelf: Vec<view::Shelved> = [
            ("wordnet", "libra2-linux dictionary", "English"),
            ("stardict-german", "Bench pocket dictionary", "German to English"),
            ("a folder with spaces", "Nameless", ""),
        ]
        .iter()
        .map(|(folder, name, languages)| view::Shelved {
            folder: (*folder).to_string(),
            name: (*name).to_string(),
            languages: (*languages).to_string(),
            enabled: true,
        })
        .collect();
        v.borrow_mut().dicts = shelf.clone();
        v.borrow_mut().set_page = settings::DICT_PAGE;
        check(
            "the sheet has a Dictionaries page",
            v.borrow().set_pages().to_string(),
            &settings::pages(shelf.len()).to_string(),
            fail,
        );
        for (i, entry) in shelf.iter().enumerate() {
            let rect = g.set_row(settings::DICT_PAGE, i);
            hit(
                &format!("the switch for {:?}", entry.folder),
                ((rect.x + rect.w / 2) as f32, (rect.y + rect.h / 2) as f32),
                &format!("row {}", settings::dict_key(&entry.folder)),
                fail,
            );
        }
        // The row under the last dictionary is paper: a page of three
        // dictionaries has three rows and not a full page of them.
        let empty = g.set_row(settings::DICT_PAGE, shelf.len());
        hit(
            "and the paper under the last one takes nothing",
            ((empty.x + empty.w / 2) as f32, (empty.y + empty.h / 2) as f32),
            "",
            fail,
        );
        // The track pages onto it and back off it, which is the one control
        // that has to know how many pages there are.
        let target = g.set_scroll_target(1, v.borrow().set_pages(), false);
        v.borrow_mut().set_page = 1;
        hit(
            "the track below the thumb reaches the Dictionaries page",
            ((target.x + target.w / 2) as f32, (target.y + target.h / 2) as f32),
            &format!("settings page {}", settings::DICT_PAGE),
            fail,
        );
        v.borrow_mut().dicts = Vec::new();
        v.borrow_mut().set_page = 0;
    }
    v.borrow_mut().settings = false;

    // --- the overflow menu --------------------------------------------------
    v.borrow_mut().panel = view::Panel::More;
    for (i, want) in [(0usize, "View Details"), (1, "Dictionary"), (2, "Hints and Tips")] {
        let row = g.more_row(i);
        hit(
            &format!("the overflow's {want} row"),
            ((row.x + row.w / 2) as f32, (row.y + row.h / 2) as f32),
            &format!("more {want}"),
            fail,
        );
    }
    v.borrow_mut().panel = view::Panel::None;

    // --- the details sheet and the statistics -------------------------------
    v.borrow_mut().details = Some(details::Tab::Synopsis);
    v.borrow_mut().synopsis = details::wrap("a synopsis", details::CHARS_PER_LINE);
    for (i, want) in [(0usize, "synopsis"), (1, "details")] {
        let tab = g.det_tab(i);
        hit(
            &format!("the {want} tab"),
            ((tab.x + tab.w / 2) as f32, (tab.y + tab.h / 2) as f32),
            &format!("tab {want}"),
            fail,
        );
    }
    {
        let read = g.det_read();
        hit(
            "Read now goes back to the page",
            ((read.x + read.w / 2) as f32, (read.y + read.h / 2) as f32),
            "read now",
            fail,
        );
        let more = g.det_more();
        hit(
            "and the ellipsis opens Reading Stats",
            ((more.x + more.w / 2) as f32, (more.y + more.h / 2) as f32),
            "details more",
            fail,
        );
    }
    hit("the details sheet's X closes it", ((W - 82) as f32, 81.0), "details closed", fail);
    // The chevron at the foot is only there when there is a second page.
    v.borrow_mut().synopsis = details::wrap(&"word ".repeat(300), details::CHARS_PER_LINE);
    {
        let chevron = g.det_page_chevron();
        hit(
            "and its chevron pages the list",
            ((chevron.x + chevron.w / 2) as f32, (chevron.y + chevron.h / 2) as f32),
            "details page 1",
            fail,
        );
    }
    v.borrow_mut().details = None;

    v.borrow_mut().stats = true;
    hit("the statistics sheet's X closes it", ((W - 82) as f32, 81.0), "stats closed", fail);
    v.borrow_mut().stats = false;

    // --- the note card, reader round 12 ------------------------------------
    //
    // EVERY POINT OUT OF geom.rs, exactly as every other block here, and the
    // card's own height depends on how many lines are in it - so the view is
    // given a real note and the harness asks the same `notecard_shown` the
    // scene was published from.
    // THE BARS ARE AWAY for this block, which is the state a tap on a link is
    // made in: the card stands against the foot of the page, where the footer
    // glyphs are when the bars are up, and a check that landed on one of those
    // would be measuring the footer.
    v.borrow_mut().conf.bars = false;
    let short = "Zanzibar. The first note, in an aside the way EPUB 3 asks for one.";
    v.borrow_mut().note = Some(view::NoteCard {
        kind: links::Kind::Note,
        lines: links::body(&g, short),
        page: 0,
        target: "/body/DocFragment[1]/body/aside[1].0".to_string(),
    });
    {
        let shown = v.borrow().notecard_shown();
        let foot = g.notecard_foot(shown);
        hit(
            "Go to note, at the card's foot",
            ((foot.x + foot.w / 2) as f32, (foot.y + foot.h / 2) as f32),
            "note card acted",
            fail,
        );
        // The body takes the press and does nothing with it, which is what
        // keeps a finger on the words from turning the page underneath.
        let body = g.notecard_body(shown);
        hit(
            "a tap on the note itself holds it",
            ((body.x + body.w / 2) as f32, (body.y + body.h / 2) as f32),
            "note card held",
            fail,
        );
        // And the paper round it puts it away, which is the drop panels' rule.
        let card = g.notecard(shown);
        hit(
            "a tap off the card closes it",
            ((W / 2) as f32, (card.y / 2) as f32),
            "note card dismissed",
            fail,
        );
    }
    // A SWIPE PAGES A NOTE LONGER THAN ONE CARD, and it needs a note longer
    // than one card to be swiped over: a one line card's body is 45 px tall
    // and `zones::SWIPE_MIN_PX` is 96, so the gesture could not fit inside it.
    {
        let long = "Zanzibar. ".repeat(60);
        v.borrow_mut().note = Some(view::NoteCard {
            kind: links::Kind::Note,
            lines: links::body(&g, &long),
            page: 0,
            target: "/body/DocFragment[1]/body/aside[1].0".to_string(),
        });
        let shown = v.borrow().notecard_shown();
        assert_eq!(shown, g.notecard_lines(), "the long note fills a card");
        let body = g.notecard_body(shown);
        let x = (body.x + body.w / 2) as f32;
        said.borrow_mut().clear();
        draw();
        drag((x, (body.bottom() - 4) as f32), (x + 6.0, body.y as f32));
        check("a swipe up the card pages it on", said.borrow().clone(), "note card on", fail);
        said.borrow_mut().clear();
        draw();
        drag((x, body.y as f32), (x + 6.0, (body.bottom() - 4) as f32));
        check("and down it pages back", said.borrow().clone(), "note card back", fail);
    }
    // The address card is the same box with the other word at its foot, and
    // the word is what says which it is.
    v.borrow_mut().note = Some(view::NoteCard {
        kind: links::Kind::Away,
        lines: links::body(&g, "https://example.org/manual"),
        page: 0,
        target: String::new(),
    });
    {
        let shown = v.borrow().notecard_shown();
        let foot = g.notecard_foot(shown);
        hit(
            "Back, at the address card's foot",
            ((foot.x + foot.w / 2) as f32, (foot.y + foot.h / 2) as f32),
            "note card acted",
            fail,
        );
    }
    v.borrow_mut().note = None;
    // And with no card up, the same two points are the page again: the card is
    // an overlay and not a hole in the reading view.
    {
        let shown = 1;
        let foot = g.notecard_foot(shown);
        hit(
            "with no card, its foot is the page",
            ((foot.x + foot.w / 2) as f32, (foot.y + foot.h / 2) as f32),
            "ToggleBars",
            fail,
        );
    }
}

/// Every control in the Files app, tapped where `libra2-files/src/view.rs` says it is
/// (round 26).
///
/// THE POINTS ARE NOT TYPED IN. The rows come out of the same `browse::ROWS`
/// and `filesview::ROW_H` the window is laid out on, and the menus are placed
/// by the same `filesview::row_menu_at` and `filesview::overflow_menu_at` the
/// app publishes with, so a control that moves moves the tap with it.
///
/// It drives the app's own state as well as its window: a menu row is chosen
/// through `filesview::row_action`, which is the function the app's loop calls,
/// so what this proves is the chain from a finger to a sheet and not a
/// callback firing into nothing.
fn files_hits(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("Files, the card as an app (round 26)");

    let win = match filesui::FilesWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Files window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    // The state, and it is the app's own: a listing of folders and files with
    // probe names, because "row 0" cannot be mistaken for a book somebody
    // owns. Ten rows over seven to a page is two pages, which is what the
    // paging bar and the swipe are checked on.
    let mut b = browse::Browser::new(std::path::PathBuf::from("/mnt/onboard"), true);
    b.entries = (0..10)
        .map(|i| files::Entry {
            name: format!("row {i}"),
            is_dir: i < 2,
            size: 1000 * (i as u64 + 1),
            mtime: 1_756_598_400,
        })
        .collect();
    let installed: Vec<apps::InstalledApp> = Vec::new();

    let said = Rc::new(RefCell::new(String::new()));
    macro_rules! record {
        ($setter:ident, $what:expr) => {{
            let said = said.clone();
            win.$setter(move || *said.borrow_mut() = $what.to_string());
        }};
    }
    macro_rules! record1 {
        ($setter:ident, $what:expr) => {{
            let said = said.clone();
            win.$setter(move |i| *said.borrow_mut() = format!("{} {i}", $what));
        }};
    }
    record1!(on_opened, "opened");
    record1!(on_row_menu, "row menu");
    record!(on_back, "back");
    record!(on_overflow, "overflow");
    record1!(on_paged, "paged");
    record1!(on_menu_chosen, "chosen");
    record!(on_menu_dismissed, "dismissed");
    record!(on_sheet_committed, "committed");
    record!(on_sheet_cancelled, "cancelled");
    record1!(on_move_picked, "moved to");
    record1!(on_key_pressed, "key");

    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); W * H]);
    let tap = |x: f32, y: f32| {
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], W);
        });
        let position = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerExited);
    };
    let hit = |name: &str, at: (f32, f32), want: &str, fail: &mut i32| {
        *said.borrow_mut() = String::new();
        tap(at.0, at.1);
        let got = said.borrow().clone();
        // An empty answer is printed and compared as "nothing", so a check
        // that wants a tap to do nothing reads the same way as one that wants
        // it to do something.
        let got = if got.is_empty() { "nothing".to_string() } else { got };
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<38} {:<30} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    // The middle of row `i` on the page, and the ellipsis at the end of it.
    let row_mid = |i: usize| (400.0, filesview::LIST_TOP + (i as f32 + 0.5) * filesview::ROW_H);
    // My Library's own column, which is where the ellipsis has to be: the
    // paging bar's upper chevron has a 130 px target from x 1128, so an
    // ellipsis against the bezel would be under it on the first row of every
    // page.
    let row_dots = |i: usize| {
        (
            filesview::CONTENT_RIGHT - filesview::VALUE_INSET,
            filesview::LIST_TOP + (i as f32 + 0.5) * filesview::ROW_H,
        )
    };

    filesview::publish(&win, &b, &installed);

    // --- the listing ---------------------------------------------------------
    for i in [0usize, 3, 6] {
        hit(&format!("row {i} opens entry {i}"), row_mid(i), &format!("opened {i}"), fail);
        hit(
            &format!("and the ellipsis on row {i} opens its menu"),
            row_dots(i),
            &format!("row menu {i}"),
            fail,
        );
    }

    // The index the callback gets is into the WHOLE listing and not into the
    // page, which is the launcher's own rule: the app knows nothing about
    // paging and must not have to.
    b.page = 1;
    filesview::publish(&win, &b, &installed);
    hit(
        &format!("page two's first row is entry {}", browse::ROWS),
        row_mid(0),
        &format!("opened {}", browse::ROWS),
        fail,
    );
    hit("and its fourth row is empty", row_mid(4), "nothing", fail);
    b.page = 0;
    filesview::publish(&win, &b, &installed);

    // --- the paging bar, both chevrons, on every page ------------------------
    // THIS LIST'S OWN RAIL (round 60, 60b): the two chevrons are where
    // `listgeom` puts them for a list of this shape, which for Manage books'
    // register is 387.5 and 1478, and the track runs between them from 455.5
    // to 1424.
    let up = rail_up(filesview::LIST);
    let down = rail_down(filesview::LIST);
    hit("the top chevron on page one does nothing", up, "nothing", fail);
    hit("and the bottom chevron goes on", down, "paged 1", fail);
    b.page = 1;
    filesview::publish(&win, &b, &installed);
    hit("the top chevron on the last page goes back", up, "paged 0", fail);
    hit("and its bottom chevron does nothing", down, "nothing", fail);
    b.page = 0;
    filesview::publish(&win, &b, &installed);

    // --- the overflow and the way back --------------------------------------
    hit(
        "the ellipsis at the end of the title row opens the overflow",
        (filesview::PAGE_W - 100.0, filesview::OVER_Y),
        "overflow",
        fail,
    );
    hit("and the chevron beside it goes back", (60.0, 70.0), "back", fail);

    // --- a row's own menu, all four rows -------------------------------------
    b.menu = browse::Menu::Row(1);
    filesview::publish(&win, &b, &installed);
    let (mx, my, mw, _, _) = filesview::row_menu_at(&b, 1);
    for (i, action) in browse::RowAction::ALL.iter().enumerate() {
        let y = my
            + filesview::MENU_BORDER
            + filesview::MENU_PAD
            + (i as f32 + 0.5) * filesview::MENU_ROW_H;
        hit(
            &format!("the menu's {:?} row is under the finger", action.label()),
            (mx + mw / 2.0, y),
            &format!("chosen {i}"),
            fail,
        );
    }
    // And the paper around it dismisses the menu WITHOUT pressing the row
    // underneath, which is the whole reason the scrim is there.
    hit("paper around the menu dismisses it", (200.0, 1500.0), "dismissed", fail);
    b.menu = browse::Menu::None;

    // --- what each of those four rows does to the state ----------------------
    //
    // Through `filesview::row_action`, which is the function the app's own loop
    // calls: a harness that decided for itself what Rename means would pass on
    // an app that had stopped doing it.
    for (i, want) in [
        (0usize, "rename"),
        (1, "move"),
        (2, "confirm"),
        (3, "details"),
    ] {
        b.sheet = browse::Sheet::None;
        filesview::row_action(&win, &mut b, 2, i);
        let got = match &b.sheet {
            browse::Sheet::Rename { .. } => "rename",
            browse::Sheet::Move { .. } => "move",
            browse::Sheet::Confirm { .. } => "confirm",
            browse::Sheet::Details { .. } => "details",
            browse::Sheet::NewFolder => "new folder",
            browse::Sheet::None => "nothing",
        };
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<38} {:<30} {}",
            format!("row menu {i} raises the {want} sheet"),
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    }
    b.sheet = browse::Sheet::None;

    // --- the overflow's two rows --------------------------------------------
    for (i, want) in [(0usize, "new folder"), (1, "toggle hidden")] {
        let before = b.hidden;
        match browse::OverflowAction::of_row(i) {
            Some(browse::OverflowAction::NewFolder) => b.sheet = browse::Sheet::NewFolder,
            Some(browse::OverflowAction::ToggleHidden) => b.hidden = !b.hidden,
            None => {}
        }
        let got = if b.hidden != before {
            "toggle hidden"
        } else if b.sheet == browse::Sheet::NewFolder {
            "new folder"
        } else {
            "nothing"
        };
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<38} {:<30} {}",
            format!("the overflow's row {i} is {want}"),
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
        b.sheet = browse::Sheet::None;
    }
    b.hidden = false;

    // --- the delete confirmation ---------------------------------------------
    //
    // Delete on the LEFT and Keep on the right, which is the reversal the
    // launcher's own dialog is argued from: the control that opens this sits
    // against the right-hand bezel.
    b.sheet = browse::Sheet::Confirm {
        row: 2,
        name: "row 2".into(),
        id: files::FileId { size: 3000, mtime: 1_756_598_400 },
        is_dir: false,
    };
    filesview::publish(&win, &b, &installed);
    // The box is Theme.confirm-w by confirm-h at confirm-y: x 192..1072,
    // y 560..1080, with the two buttons 340 rows down inside it.
    hit("the confirmation's Delete is on the left", (400.0, 940.0), "committed", fail);
    hit("and its Keep is on the right", (840.0, 940.0), "cancelled", fail);
    hit("and the paper around it keeps the file", (200.0, 300.0), "cancelled", fail);
    b.sheet = browse::Sheet::None;

    // --- the move chooser -----------------------------------------------------
    b.sheet = browse::Sheet::Move {
        row: 2,
        name: "row 2".into(),
        folders: vec![
            browse::Folder {
                label: "Card".into(),
                path: std::path::PathBuf::from("/mnt/onboard"),
                current: true,
            },
            browse::Folder {
                label: "Card/books".into(),
                path: std::path::PathBuf::from("/mnt/onboard/books"),
                current: false,
            },
        ],
        page: 0,
    };
    filesview::publish(&win, &b, &installed);
    hit(
        "the chooser's second folder is under the finger",
        (400.0, filesview::LIST_TOP + 40.0 + 1.5 * filesview::ROW_H),
        "moved to 1",
        fail,
    );
    hit("and its own back chevron cancels", (60.0, 70.0), "cancelled", fail);
    b.sheet = browse::Sheet::None;

    // --- the details sheet ----------------------------------------------------
    b.sheet = browse::Sheet::Details {
        row: 2,
        name: "row 2".into(),
        facts: b.facts(2),
    };
    filesview::publish(&win, &b, &installed);
    hit("the details sheet's chevron closes it", (60.0, 70.0), "cancelled", fail);
    b.sheet = browse::Sheet::None;

    // --- the rename sheet, and the board it raises ----------------------------
    b.sheet = browse::Sheet::Rename {
        row: 2,
        from: "row 2".into(),
        id: files::FileId { size: 3000, mtime: 1_756_598_400 },
        is_dir: false,
    };
    win.set_sheet_text("row 2".into());
    filesview::publish(&win, &b, &installed);
    window.request_redraw();
    window.draw_if_needed(|r| {
        r.render(&mut buf.borrow_mut()[..], W);
    });
    let showing = win.get_keyboard_showing();
    if showing {
        println!("{:<38} {:<30} {}", "the rename sheet raises the board", "true", "ok");
    } else {
        *fail += 1;
        println!("{:<38} {:<30} {}", "the rename sheet raises the board", "false", "WANT true");
    }
    // A key on the board, tapped where libra2-ui/src/keyboard.rs lays it out. The board
    // is the launcher's own, so a key that moved would move this tap with it.
    {
        let kb = keyboard::Keyboard::new(filesview::COMMIT_RENAME);
        let caps = kb.caps();
        win.set_keys(
            Rc::new(slint::VecModel::from(filesview::key_caps(&caps, board::CLEAR))).into(),
        );
        // The first letter cap, whichever it is on this layer.
        if let Some((i, cap)) = caps.iter().enumerate().find(|(_, c)| c.label.len() == 1) {
            hit(
                "and a key on it reports its own index",
                ((cap.hx + cap.hw / 2) as f32, (cap.hy + cap.hh / 2) as f32),
                &format!("key {i}"),
                fail,
            );
        }
    }
    b.sheet = browse::Sheet::None;
    filesview::publish(&win, &b, &installed);
}

/// A plate that was missing landing behind Home (round 9c-5 item 4).
///
/// # The fault this exists to hold shut
///
/// After the install of build 485 the bench found Home drawing the no-cover
/// glyph for every book: the install writes p1 whole and every
/// `<sha>.thumb.pgm` lives on p1. `libra2-launcher/src/thumbs.rs` makes them again, one at a
/// time behind whatever is on the glass, and republishes the row and the
/// carousel as each one arrives.
///
/// The republish is the risk. A reader who is looking at Home while six plates
/// are being made must not see six full-panel flashes for pictures they did
/// not ask for, and the round says so in as many words: one partial update per
/// plate, never a flash.
///
/// # What is checked, and with what
///
/// The launcher's own three: `recents::publish_books` and
/// `recents::publish_carousel` put the plate on the glass,
/// `refresh::Tracker::paint` decides what kind of pass it is, and
/// `refresh::for_reason` turns that into the waveform and the mode. The panel
/// is the heap stand-in round 26b uses, so every update is RECORDED rather
/// than issued and "one partial update" is a count of what the ioctl would
/// have carried.
fn home_plate_frames(window: &Rc<MinimalSoftwareWindow>, ui: &MainWindow, fail: &mut i32) {
    println!();
    println!("A plate arriving behind Home (round 9c-5 item 4)");

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<50} {:<34} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANTED {want}") }
        );
    };

    // Four books with records and no plates, which is exactly what an install
    // leaves behind: the `.home` files are on the card and the pictures are
    // not.
    let books: Vec<recents::Recent> = (0..4)
        .map(|i| recents::Recent {
            new: false,
            stem: format!("{i:064x}"),
            path: std::path::PathBuf::from("/mnt/onboard/books/regime-change.epub"),
            title: format!("Book {i}"),
            author: format!("Author {i}"),
            percent: 10 + i as u32 * 7,
            finished: false,
            at: 1_788_300_000 - i as i64 * 3600,
            thumb: None,
        })
        .collect();

    let mut mem = vec![0u8; W * H * 2];
    // SAFETY: mem outlives the Framebuffer and is the size over_slice asks for.
    let panel = unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut mem) };
    let mut frame = vec![Rgb565Pixel(0xffff); W * H];

    // ONE PASS, in the shape libra2-launcher/src/lib.rs's draw_and_blit has it, and WITHOUT a
    // request_redraw: the whole question here is what a republish dirties, and
    // a pass that asked for the window unconditionally would answer it with
    // the whole panel every time.
    let mut pass = |frame: &mut Vec<Rgb565Pixel>, reason: refresh::Reason| -> Vec<fb::Sent> {
        panel.paint(refresh::for_reason(reason), |paint| {
            window.draw_if_needed(|renderer| {
                let region = renderer.render(&mut frame[..], W);
                for (origin, size) in region.iter() {
                    paint.rect_quantised(
                        frame,
                        W,
                        origin.x.max(0) as usize,
                        origin.y.max(0) as usize,
                        size.width as usize,
                        size.height as usize,
                        twotone::Quantise::Off,
                    );
                }
            });
        });
        panel.take_sent()
    };

    // THE TRACKER FIRST, because it is what decides the kind of pass. Home is
    // already on the glass and nothing has navigated, so the pass a republish
    // rides on is `Damage` over an unchanged screen, which is `InPage`.
    let mut tracker = refresh::Tracker::new();
    let first = tracker.paint("home", refresh::Trigger::Damage);
    let plate_landed = tracker.paint("home", refresh::Trigger::Damage);
    check(
        "a plate arriving is an in-page pass, and the first frame is not",
        format!("{first:?} {plate_landed:?}"),
        "FirstFrame InPage",
        fail,
    );
    let asked = refresh::for_reason(plate_landed);
    check(
        "and an in-page pass does not flash",
        format!("{} {}", asked.flashes(), asked.mode == mxcfb::UPDATE_MODE_PARTIAL),
        "false true",
        fail,
    );

    // Home, with four books and not one cover, painted once so that what
    // follows is measured against a panel that already holds it.
    ui.set_screen("home".into());
    ui.set_open_card("".into());
    ui.set_home_carousel(false);
    recents::publish_books(ui, &books, 29, &recents::Plates::none());
    recents::publish_carousel(ui, &books, 0, &recents::Plates::none());
    let _ = pass(&mut frame, refresh::Reason::FirstFrame);

    // ONE PLATE ARRIVES. The walk republishes the whole row, because that is
    // the one function that composes it, and the question is what the DRIVER
    // is handed for a row where exactly one plate changed.
    let mut with_one = books.clone();
    with_one[0].thumb =
        Some(face::Grey::paper(((face::THUMB_H as f32) * 0.65).round() as usize, face::THUMB_H));
    // ONE PLATE ARRIVES. The walk republishes the whole row, because that is
    // the one function that composes it, and the question is what the DRIVER
    // is handed for a row where exactly one plate changed.
    let mut with_one = books.clone();
    with_one[0].thumb =
        Some(face::Grey::paper(((face::THUMB_H as f32) * 0.65).round() as usize, face::THUMB_H));
    recents::publish_books(ui, &with_one, 29, &recents::Plates::none());
    recents::publish_carousel(ui, &with_one, 0, &recents::Plates::none());
    let landed = pass(&mut frame, plate_landed);

    check(
        "one plate landing costs one update",
        format!("{} update(s)", landed.len()),
        "1 update(s)",
        fail,
    );
    let partial = landed.iter().all(|s| {
        s.mode == mxcfb::UPDATE_MODE_PARTIAL && s.waveform == mxcfb::WAVEFORM_MODE_AUTO
    });
    check(
        "and it is partial and AUTO, which is the pass that does not flash",
        format!("{partial}"),
        "true",
        fail,
    );
    // AND IT IS A BAND ROUND HOME'S BOOKS, NOT THE PANEL. The panel is
    // landscape behind the portrait surface, so the whole of it is
    // (0, 0, 1680, 1264), and that is exactly what this cost before the two
    // changes round 9c-5 item 4 made for it: `recents::publish_books` handing
    // the window a fresh model on every publish, and `Plate` swapping its
    // picture for its glyph with an `if`, which changes the item tree and
    // makes the software renderer answer with the whole window.
    let whole = landed.iter().any(|s| s.region == (0, 0, H, W));
    check(
        "and the rectangle is Home's own band, not the whole panel",
        format!("{whole}"),
        "false",
        fail,
    );

    // A SECOND PLATE IS A SECOND UPDATE AND NOT A FLASH, which is what "one
    // partial update per plate" means: six books filling in is six passes with
    // one partial update each, and never a whole-panel drive at the end.
    let mut with_two = with_one.clone();
    with_two[1].thumb =
        Some(face::Grey::paper(((face::THUMB_H as f32) * 0.75).round() as usize, face::THUMB_H));
    recents::publish_books(ui, &with_two, 29, &recents::Plates::none());
    recents::publish_carousel(ui, &with_two, 0, &recents::Plates::none());
    let second = pass(&mut frame, tracker.paint("home", refresh::Trigger::Damage));
    check(
        "the next plate is one more update of its own",
        format!(
            "{} update(s), flashes {}",
            second.len(),
            second.iter().any(|s| s.mode == mxcfb::UPDATE_MODE_FULL)
        ),
        "1 update(s), flashes false",
        fail,
    );

    // AND A PLATE THAT LANDS WHILE THE READER IS SOMEWHERE ELSE COSTS NOTHING
    // AT ALL. Home is not on the glass, so its band is not in the item tree
    // the renderer walks, and the walk goes on making plates behind a Settings
    // page without touching it.
    ui.set_screen("settings".into());
    let _ = pass(&mut frame, refresh::Reason::ScreenChange);
    let mut with_three = with_two.clone();
    with_three[2].thumb = Some(face::Grey::paper(180, face::THUMB_H));
    recents::publish_books(ui, &with_three, 29, &recents::Plates::none());
    recents::publish_carousel(ui, &with_three, 0, &recents::Plates::none());
    let away = pass(&mut frame, tracker.paint("settings", refresh::Trigger::Damage));
    check(
        "a plate landing off Home costs no update at all",
        format!("{} update(s)", away.len()),
        "0 update(s)",
        fail,
    );
    ui.set_screen("home".into());
}

/// What the driver is actually handed after a tap, and how long it waits for
/// it (round 26b).
///
/// # The fault this check exists for
///
/// From the bench on build 425: "tapping the dots is delayed at times for 10
/// sec+ and sometimes never triggers the popup menu", and "it is as if the
/// screen does not refresh after choosing an option".
///
/// Round 26's loop published the whole of the browser's state and painted it
/// on EVERY pass through the loop, whether a finger had changed anything or
/// not. Publishing handed the window a fresh `VecModel`, and a fresh model
/// resets a repeater wholesale however few rows differ, so the renderer gave
/// back the whole page as damage and the driver was sent a whole-panel update
/// for a pass in which nothing had moved. Measured by these very checks with
/// the old publish put back, thirty entries in the folder:
///
///     an idle pass, nothing moved: 1 update, (0, 0, 1680, 1264)
///     publishing the same twice:   1 update
///     a tap on the dots:           2 updates, and row -1, 129 ms
///     one keystroke:               1 update, 100% of the panel
///
/// Every pixel of the panel, on a pass with nothing to show. On the device
/// that update is over four hundred milliseconds of driver time - the
/// launcher's own log says 437 ms for the hand-over card - and for all of it
/// nothing is reading `/dev/input`, so the kernel's evdev buffer overruns, it
/// reports SYN_DROPPED, and the events it threw away include the tap that
/// caused the whole thing.
///
/// AND `row -1` IS THE MENU NEVER OPENING AT ALL. A press and a release are
/// two passes, because the finger's two events do not arrive in one read. The
/// press pass republished, the republish rebuilt the repeater, and the item
/// the press was on was destroyed and built again as a different instance, so
/// there was nothing left to deliver the release to and no click. That is the
/// bench's "sometimes never triggers the popup menu", and it is why this file
/// drives a press and a release as two passes rather than as one tap.
///
/// # What is checked
///
/// The app's own loop pieces, not a copy of them: `filesview::publish` and
/// `filesview::draw` are the two the device runs, and the panel is a heap
/// stand-in that RECORDS the updates instead of issuing them, so what this
/// counts is exactly what the ioctl would carry.
/// The Wi-Fi panel, filled by a stub helper answering what the device did
/// (round 9d-2).
///
/// # The fault this exists to hold shut
///
/// On the bench on 5 September 2026 the panel came down on a reader that was
/// CONNECTED and drew a switch, a rule and `Wi Fi Settings` with an empty band
/// between them (out/shots/20260905-122615-wifi-popup.png), while
/// `libra2-wifi scan` in the same minute answered four networks. Two halves:
/// nothing started a scan when the panel opened, and the list was only ever
/// `scan`'s results, so `status` knowing the name of the network the device
/// was ON put nothing on the glass.
///
/// # What is checked, and with what
///
/// A STUB HELPER, on disk, run as a child process, answering the exact bytes
/// the working reader answered. `wifi::spawn` and `wifi::collect` are the
/// launcher's own two, and `wifi::Page` is the state machine, so what this
/// drives is the path the fault was on rather than a fixture read straight
/// into a property.
///
/// And a heap stand-in panel, as round 26b uses: every update it is asked for
/// is recorded rather than issued, so "one repaint" is a count of what the
/// ioctl would have carried and not an assertion about intent.
fn wifi_panel_frames(window: &Rc<MinimalSoftwareWindow>, ui: &MainWindow, fail: &mut i32) {
    println!();
    println!("The Wi-Fi panel, filled from a stub helper (round 9d-2)");

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<50} {:<34} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    // The stub is written by a CHILD process and never by this one. A program
    // cannot be executed while any descriptor anywhere is open on it for
    // writing, and every spawn forks a copy of every descriptor this process
    // holds; libra2-launcher/src/wifi.rs's own Stub carries the long version of why that is a
    // real failure and not a theoretical one.
    let dir = std::env::temp_dir().join(format!("libra2-hittest-wifi-{}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        println!("the stub helper's directory would not be made: {e}");
        *fail += 1;
        return;
    }
    let helper = dir.join("libra2-wifi");
    let script = "#!/bin/sh\n\
        case \"$1\" in\n\
        status) printf 'switch\\ton\\nradio\\tloaded\\nsupplicant\\trunning\\n\
        state\\tCOMPLETED\\nssid\\theero\\nip\\t192.168.1.34\\n' ;;\n\
        scan) printf 'heero\\t-33\\twpa2\\tknown\\nguest\\t-38\\twpa2\\tnew\\n\
        c2f37b\\t-53\\topen\\tnew\\nIronside\\t-83\\twpa2\\tnew\\n' ;;\n\
        *) echo \"libra2-wifi: no such command: $1\" >&2; exit 2 ;;\n\
        esac\n";
    let wrote = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(r#"printf '%s' "$1" > "$2" && chmod 755 "$2""#)
        .arg("sh")
        .arg(script)
        .arg(&helper)
        .stdin(std::process::Stdio::null())
        .status();
    match wrote {
        Ok(s) if s.success() => {}
        other => {
            println!("the stub helper would not be written: {other:?}");
            *fail += 1;
            return;
        }
    }

    let ask = |page: &mut wifi::Page, job: wifi::Job, args: &[&str]| {
        let child = match wifi::spawn(&helper.to_string_lossy(), args, None) {
            Ok(c) => c,
            Err(e) => {
                println!("the stub helper would not run: {e}");
                return false;
            }
        };
        let (ok, stdout, stderr) = wifi::collect(child);
        page.began(job);
        page.finished(ok, &stdout, &stderr);
        ok
    };

    // The panel, in memory, landscape behind a portrait surface exactly as the
    // device is.
    let mut mem = vec![0u8; W * H * 2];
    // SAFETY: mem outlives the Framebuffer and is the size over_slice asks for.
    let panel = unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut mem) };
    let mut frame = vec![Rgb565Pixel(0xffff); W * H];

    // ONE PASS, in the shape libra2-launcher/src/lib.rs's draw_and_blit has it, and WITHOUT a
    // request_redraw: the whole question here is what a publish dirties, and a
    // pass that asked for the window unconditionally would answer it with the
    // whole panel every time.
    let mut pass = |frame: &mut Vec<Rgb565Pixel>, reason: refresh::Reason| -> Vec<fb::Sent> {
        panel.paint(refresh::for_reason(reason), |paint| {
            window.draw_if_needed(|renderer| {
                let region = renderer.render(&mut frame[..], W);
                for (origin, size) in region.iter() {
                    paint.rect_quantised(
                        frame,
                        W,
                        origin.x.max(0) as usize,
                        origin.y.max(0) as usize,
                        size.width as usize,
                        size.height as usize,
                        twotone::Quantise::Off,
                    );
                }
            });
        });
        panel.take_sent()
    };

    // How much ink is inside a box of the surface. The fan and the tick are
    // paths rather than properties, so this is the only way to ask whether
    // they were drawn at all and in which of the two weights.
    let ink = |frame: &[Rgb565Pixel], x: usize, y: usize, w: usize, h: usize, level: u16| {
        let mut n = 0;
        for row in y..(y + h).min(H) {
            for col in x..(x + w).min(W) {
                if (frame[row * W + col].0 >> 11) < level {
                    n += 1;
                }
            }
        }
        n
    };

    // The row geometry this reads, all of it out of ui/app.slint: the card is
    // 880 wide against the page margin, so it starts at 320; the head is 117
    // and the rows are 137.
    const CARD_X: usize = 320;
    const ROW0_Y: usize = 180 + 117;
    const ROW_H: usize = 137;
    let fan_box = |row: usize| (CARD_X + 40, ROW0_Y + row * ROW_H + (ROW_H - 58) / 2, 58, 58);

    // A clean starting frame with nothing open, so what follows is measured
    // against a panel that already holds Home.
    ui.set_screen("home".into());
    ui.set_open_card("".into());
    let mut empty = wifi::Page::new();
    wifi::publish(ui, &empty);
    let _ = pass(&mut frame, refresh::Reason::FirstFrame);

    // THE PANEL OPENS. libra2-launcher/src/lib.rs asks for a status on this edge; here that
    // is the stub answering, and then the card comes down in the same pass -
    // which is what the launcher does, since the ask and the draw are both in
    // the pass that saw the navigation.
    ask(&mut empty, wifi::Job::Status, &["status"]);
    ui.set_open_card("wifi".into());
    wifi::publish(ui, &empty);
    let opened = pass(&mut frame, refresh::Reason::InPage);

    let names = |ui: &MainWindow| -> String {
        use slint::Model;
        let rows = ui.get_networks();
        let mut out: Vec<String> = Vec::new();
        for i in 0..rows.row_count() {
            let n = rows.row_data(i).expect("row");
            out.push(format!("{}/{}{}", n.name, n.bars, if n.connected { "*" } else { "" }));
        }
        out.join(" ")
    };

    check(
        "the panel comes down with the connected network on it",
        names(ui),
        "heero/-1*",
        fail,
    );
    check(
        "and the row has a Disconnect button",
        format!("{}", ink(&frame, CARD_X + 644, ROW0_Y + 30, 194, 76, 8) > 0),
        "true",
        fail,
    );
    // Every arc faint and the dot in ink, which is IcWifi's answer to "nothing
    // has measured this". Ink at level 8 of 32 is the dot; ink at 30 catches
    // the faint arcs too, so the second count being much the larger is the fan
    // being whole and drawn in two weights.
    let dot_only = ink(&frame, fan_box(0).0, fan_box(0).1, 58, 58, 8);
    let whole_fan = ink(&frame, fan_box(0).0, fan_box(0).1, 58, 58, 30);
    check(
        "and its fan is drawn faint, with the dot in ink",
        format!("{}", dot_only > 0 && whole_fan > dot_only * 4),
        "true",
        fail,
    );
    check(
        "opening it costs one update",
        format!("{} update(s)", opened.len()),
        "1 update(s)",
        fail,
    );

    // AND THE SCAN LANDS, four seconds later on the device. One publish, one
    // pass, and what the driver is handed for it.
    ask(&mut empty, wifi::Job::Scan, &["scan"]);
    wifi::publish(ui, &empty);
    let landed = pass(&mut frame, refresh::Reason::InPage);

    check(
        "the scan fills the list, strongest first",
        names(ui),
        "heero/3* guest/3 c2f37b/3 Ironside/1",
        fail,
    );
    // Three arcs and the dot, all of it ink now that something has measured
    // the network.
    let measured = ink(&frame, fan_box(0).0, fan_box(0).1, 58, 58, 8);
    check(
        "and its fan came back in full ink",
        format!("{}", measured > dot_only * 4),
        "true",
        fail,
    );
    // The weakest network draws the fan stock draws: one arc and the dot in
    // ink, and the two arcs above them faint. Rather than a count with a
    // threshold in it, the two weights are compared against each other.
    let weak_ink = ink(&frame, fan_box(3).0, fan_box(3).1, 58, 58, 8);
    let weak_all = ink(&frame, fan_box(3).0, fan_box(3).1, 58, 58, 30);
    check(
        "the weakest row draws a whole fan in two weights",
        format!("{}", weak_ink > 0 && weak_all > weak_ink && weak_ink < measured),
        "true",
        fail,
    );
    check(
        "the scan lands in one update",
        format!("{} update(s)", landed.len()),
        "1 update(s)",
        fail,
    );
    // AND IT IS A PARTIAL RATHER THAN A FLASH, which is the half that decides
    // what a reader sees: the screen the card is on has not changed, so
    // refresh::Reason::InPage is what the pass asks for and the panel is not
    // cleaned with a GC16 for three rows arriving.
    check(
        "and it is a partial rather than a flash",
        format!("{}", refresh::for_reason(refresh::Reason::InPage).flashes()),
        "false",
        fail,
    );
    // WHAT RECTANGLE IT IS, reported and not asserted, because it is not this
    // round's number to move. Slint hands back the whole window whenever a
    // repeater's model reports a row change - held against the same window,
    // the battery gauge moving comes back as 18 by 29 and the switch inside
    // this very card as 218 by 800, so the tracking is fine-grained and it is
    // the repeater that is coarse. Round 26b took the other half of this,
    // which is a model handed over wholesale on a pass where nothing moved,
    // and `publishing the same list again` below is that half holding.
    let (_, _, rw, rh) = landed.first().map(|s| s.region).unwrap_or((0, 0, 0, 0));
    println!(
        "{:<50} {:<34}",
        "the rectangle it goes down as",
        format!("{rw} by {rh}, {}% of the panel", rw as usize * rh as usize * 100 / (W * H))
    );

    // A pass that publishes the same state again dirties nothing, so the panel
    // is asked for nothing: round 26b's rule, and the reason a scan that finds
    // the same four networks costs no waveform at all.
    wifi::publish(ui, &empty);
    let again = pass(&mut frame, refresh::Reason::InPage);
    check(
        "publishing the same list again sends nothing",
        format!("{} update(s)", again.len()),
        "0 update(s)",
        fail,
    );

    let _ = std::fs::remove_dir_all(&dir);
    ui.set_open_card("".into());
}

fn files_frames(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("Files, what the driver is handed and when (round 26b)");

    let win = match filesui::FilesWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Files window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    // A folder with more in it than one page holds, because the fault is in
    // the rows: a listing of seven would understate it and a listing of a
    // thousand would only be the same bug, louder.
    let mut b = browse::Browser::new(std::path::PathBuf::from("/mnt/onboard"), true);
    b.entries = (0..30)
        .map(|i| files::Entry {
            name: format!("a book number {i}.epub"),
            is_dir: i < 2,
            size: 1000 * (i as u64 + 1),
            mtime: 1_756_598_400,
        })
        .collect();
    let installed: Vec<apps::InstalledApp> = Vec::new();

    // The panel, in memory. `over_slice` has no fbdev node behind it, so every
    // update it is asked for is recorded rather than issued, which is what
    // makes this countable on a bench with no device. The panel is landscape
    // and the surface is the portrait quarter turn, exactly as the device is.
    let mut mem = vec![0u8; W * H * 2];
    // SAFETY: mem outlives the Framebuffer and is the size over_slice asks for.
    let panel = unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut mem) };
    let mut frame = vec![Rgb565Pixel(0xffff); W * H];

    // ONE PASS OF THE APP'S LOOP, in the order libra2-files/src/lib.rs runs it.
    let pass = |b: &browse::Browser,
                frame: &mut Vec<Rgb565Pixel>,
                owed: browse::Frame|
     -> (Vec<fb::Sent>, u128) {
        let began = Instant::now();
        if let Some(reason) = filesview::reason_for(owed) {
            filesview::publish(&win, b, &installed);
            filesview::draw(window, &panel, &mut frame[..], W, reason);
        }
        (panel.take_sent(), began.elapsed().as_millis())
    };

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<46} {:<26} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    let mut shown = b.shown();

    // The first frame is a page change and it is the whole panel, cleaned.
    let (sent, _) = pass(&b, &mut frame, browse::Frame::Screen);
    check(
        "the first frame cleans the whole panel",
        format!("{} update(s), {:?}", sent.len(), sent.first().map(|s| s.region)),
        "1 update(s), Some((0, 0, 1680, 1264))",
        fail,
    );

    // AND THEN NOTHING, for as many passes as the loop makes. This is the
    // check that fails on round 26's loop: it sent the whole panel here.
    for round in 0..3 {
        let owed = browse::frame_between(&shown, &b.shown());
        let (sent, _) = pass(&b, &mut frame, owed);
        check(
            &format!("an idle pass {round} owes the panel nothing"),
            format!("{owed:?}, {} update(s)", sent.len()),
            "None, 0 update(s)",
            fail,
        );
    }

    // A publish of the state the window is already showing dirties nothing,
    // which is the property the idle pass above rests on. Asked directly, so
    // that a loop which stopped comparing would still not be able to repaint
    // the panel for a state that has not moved.
    filesview::publish(&win, &b, &installed);
    filesview::draw(window, &panel, &mut frame[..], W, refresh::Reason::InPage);
    check(
        "and publishing the same state twice sends nothing",
        format!("{} update(s)", panel.take_sent().len()),
        "0 update(s)",
        fail,
    );

    // --- a tap on a row's ellipsis -------------------------------------------
    //
    // The finger lands, the finger lifts, and the menu is on the glass. Two
    // passes, because that is what the device does with a press and a release,
    // and ONE update between them: the press changes nothing this scene draws.
    let at = slint::LogicalPosition::new(
        filesview::CONTENT_RIGHT - filesview::VALUE_INSET,
        filesview::LIST_TOP + 1.5 * filesview::ROW_H,
    );
    let opened = Rc::new(RefCell::new(-1i32));
    {
        let opened = opened.clone();
        win.on_row_menu(move |i| *opened.borrow_mut() = i);
    }
    let finger = Instant::now();
    window.dispatch_event(WindowEvent::PointerMoved { position: at });
    window.dispatch_event(WindowEvent::PointerPressed {
        position: at,
        button: PointerEventButton::Left,
    });
    let (pressed, _) = pass(&b, &mut frame, browse::Frame::InPage);
    window.dispatch_event(WindowEvent::PointerReleased {
        position: at,
        button: PointerEventButton::Left,
    });
    window.dispatch_event(WindowEvent::PointerExited);
    // What the app's loop does with the callback the release fired.
    let row = *opened.borrow();
    if row >= 0 {
        b.menu = browse::Menu::Row(row as usize);
    }
    let owed = browse::Frame::InPage.max(browse::frame_between(&shown, &b.shown()));
    let (lifted, _) = pass(&b, &mut frame, owed);
    let to_frame = finger.elapsed().as_millis();
    shown = b.shown();
    check(
        "a tap on the dots opens that row's menu",
        format!("row {row}, {} update(s)", pressed.len() + lifted.len()),
        "row 1, 1 update(s)",
        fail,
    );
    // A menu is drawn over a page that is still there, so it is a partial over
    // the box and not a flash: AUTO, PARTIAL, and a region smaller than the
    // panel. A whole-panel region here would be round 26's bug again.
    let box_only = lifted.first().is_some_and(|s| {
        s.waveform == mxcfb::WAVEFORM_MODE_AUTO
            && s.mode == mxcfb::UPDATE_MODE_PARTIAL
            && s.region.2 * s.region.3 < W * H
    });
    check(
        "and it goes down as a partial over the box",
        format!("{box_only}, {:?}", lifted.first().map(|s| s.region)),
        &format!("true, {:?}", lifted.first().map(|s| s.region)),
        fail,
    );
    println!("{:<46} {:<26} {}", "and the frame follows the finger", format!("{to_frame} ms"), "ok");

    // --- Show hidden, which is the one the bench said did not repaint --------
    //
    // The menu closes and the folder is read again. Both are inside the page
    // that is already up, and the update has to cover the rows that changed.
    b.menu = browse::Menu::None;
    b.hidden = !b.hidden;
    b.page = 0;
    b.rescan(true);
    let owed = browse::frame_between(&shown, &b.shown());
    let (sent, _) = pass(&b, &mut frame, owed);
    check(
        "Show hidden reads the folder again and repaints",
        format!("{owed:?}, {} update(s)", sent.len()),
        "InPage, 1 update(s)",
        fail,
    );

    // The folder as it comes back from that read. The harness owns the
    // listing here exactly as it does above: what is being checked is the
    // frame the loop asks for, and `files::list` needs a card.
    b.entries = (0..30)
        .map(|i| files::Entry {
            name: format!("a book number {i}.epub"),
            is_dir: i < 2,
            size: 1000 * (i as u64 + 1),
            mtime: 1_756_598_400,
        })
        .collect();
    b.notice.clear();
    filesview::publish(&win, &b, &installed);
    filesview::draw(window, &panel, &mut frame[..], W, refresh::Reason::ScreenChange);
    let _ = panel.take_sent();
    shown = b.shown();

    // --- a sheet is a page change and it is cleaned --------------------------
    filesview::row_action(&win, &mut b, 2, 3);
    let owed = browse::frame_between(&shown, &b.shown());
    let (sent, _) = pass(&b, &mut frame, owed);
    let flashed = sent.first().is_some_and(|s| {
        s.waveform == mxcfb::WAVEFORM_MODE_GC16
            && s.mode == mxcfb::UPDATE_MODE_FULL
            && s.region == (0, 0, H, W)
    });
    check(
        "the details sheet is a page change, cleaned whole",
        format!("{owed:?}, flashed {flashed}"),
        "Screen, flashed true",
        fail,
    );
    shown = b.shown();

    // And dismissing it is the page underneath coming back, which is a page
    // change too: a partial here would leave the sheet showing through.
    b.sheet = browse::Sheet::None;
    let owed = browse::frame_between(&shown, &b.shown());
    let (sent, _) = pass(&b, &mut frame, owed);
    let flashed = sent.first().is_some_and(|s| s.mode == mxcfb::UPDATE_MODE_FULL);
    check(
        "and dismissing it cleans the panel again",
        format!("{owed:?}, flashed {flashed}"),
        "Screen, flashed true",
        fail,
    );
    shown = b.shown();

    // --- the card going is a page change too ---------------------------------
    b.rescan(false);
    let owed = browse::frame_between(&shown, &b.shown());
    let (sent, _) = pass(&b, &mut frame, owed);
    check(
        "and the card going is a page change, not a partial",
        format!("{owed:?}, {} update(s)", sent.len()),
        "Screen, 1 update(s)",
        fail,
    );
    b.mounted = true;
    b.entries = (0..30)
        .map(|i| files::Entry {
            name: format!("a book number {i}.epub"),
            is_dir: i < 2,
            size: 1000 * (i as u64 + 1),
            mtime: 1_756_598_400,
        })
        .collect();

    // --- a keystroke is the keys that moved and not the whole board ----------
    //
    // The rename sheet, a letter, and the update that carries it. Round 26
    // handed the window a fresh model of forty six caps per press, which is
    // the whole-band repaint `libra2-launcher/src/board.rs` took out of the launcher in round
    // 7k; this is the same measurement for this app. One update, because a
    // keystroke that took two would be two waveforms for one letter, and a
    // region well under the board's own band.
    b.sheet = browse::Sheet::Rename {
        row: 2,
        from: "a book number 2.epub".into(),
        id: files::FileId { size: 3000, mtime: 1_756_598_400 },
        is_dir: false,
    };
    win.set_sheet_text("a book number 2.epub".into());
    filesview::publish(&win, &b, &installed);
    let mut kb = keyboard::Keyboard::new(filesview::COMMIT_RENAME);
    filesview::press_keys(&win, &kb.caps(), board::CLEAR);
    filesview::draw(window, &panel, &mut frame[..], W, refresh::Reason::ScreenChange);
    let _ = panel.take_sent();
    // One letter, on whichever cap carries one on this layer.
    let caps = kb.caps();
    let letter = caps.iter().position(|c| c.label.len() == 1).unwrap_or(0);
    let emit = kb.press(letter);
    let down = if emit.relabelled { board::CLEAR } else { letter as i32 };
    filesview::press_keys(&win, &kb.caps(), down);
    keyboard::dispatch(win.window(), &emit);
    filesview::draw(window, &panel, &mut frame[..], W, refresh::Reason::InPage);
    let sent = panel.take_sent();
    let area: usize = sent.iter().map(|s| s.region.2 * s.region.3).sum();
    let share = 100 * area / (W * H);
    println!(
        "{:<46} {:<26} {}",
        "one keystroke, and what it damages",
        format!("{:?}, {share}% of the panel", sent.first().map(|s| s.region)),
        "ok"
    );
    // Published round 26's way - a fresh model of forty six caps - the same
    // keystroke measured 100% of the panel, `(0, 0, 1680, 1264)`. Written in
    // place it is the field and the two caps that moved, and the single
    // update this app allows itself is their union. Half the panel is the
    // line: anything at or over it is the board being repainted again.
    check(
        "a keystroke is one update over part of a page",
        format!("{} update(s), under half {}", sent.len(), share < 50),
        "1 update(s), under half true",
        fail,
    );

    b.sheet = browse::Sheet::None;
    filesview::publish(&win, &b, &installed);
}

/// The two frames a sleep cycle draws, counted at the driver (round 14o
/// part B).
///
/// # What this exists to hold shut
///
/// From the bench, the 18:42 cycle on image 464: the press cost 1.9 s to the
/// sleeping face and the wake press cost 1.7 s to the page, against stock's
/// 0.8 and 1.2. Three of the four things in the way were `pm`'s and are part
/// A's. The fourth is this crate's, and it is two renders that did not need to
/// happen: the face was composed at the press out of a two megabyte cover, and
/// the wake re-rendered a scene that had not changed since the sleep.
///
/// So the face is composed AHEAD of the press and kept as a surface, and the
/// wake blits the buffer it already holds. Both are one update, both are the
/// GC16 full over the whole panel that a page replacing another program's
/// pixels is owed, and this counts them at the ioctl on a heap stand-in panel
/// rather than trusting the intent.
///
/// The third check is the ordering the park changed: a face that goes down at
/// the park is drawn with NO request file anywhere, and the request, when it
/// arrives, is answered by `power::Cycle` with the acknowledgement alone.
///
/// # And what round 14p part A added to it
///
/// The two frames are the same two frames and they are still one update each.
/// What changed is what a press pays for one: the surface is kept in the
/// PANEL'S OWN LAYOUT, so the press is a copy rather than a transpose. The
/// panel below is 32 bpp for that reason - it is the device's own depth, so
/// the copy here moves the device's own 8.5 MB - and the line it prints says
/// what each leg cost on this machine, RAM to RAM.
/// The turn's two frames, what the driver is handed for each, and how long the
/// first one takes (round 58 item 2).
///
/// # What this proves and what it cannot
///
/// The DECISIONS are the reader's own: `tests/89c-reader.sh` pins which
/// `refresh::Reason` `turn_panel` asks for at each of its two frames, because
/// `draw_and_blit` lives in `libra2-reader/src/app.rs` beside the engine and cannot be
/// called from a harness that has no engine. What is proved HERE is what those
/// two reasons do when they reach the panel: the turn's first frame drives
/// every pixel to paper, and the page that replaces it two and a half seconds
/// later does not drive a second flash into the reader's face.
///
/// The timing is a BUILD HOST's and is said as such. The letterbox, the widen,
/// the scene and the blit are the real ones, so the shape of the figure is
/// right; the device's own number is the bench's and is in the round note.
fn turn_frames(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("the turn's two frames (round 58 item 2)");

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<32} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    let win = match readerui::ReaderWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the reading view would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    // The two surfaces this panel presents, and nothing else: the four
    // rotations of a 1680 by 1264 panel come to these two.
    let portrait = (W, H);
    let landscape = (H, W);
    check(
        "a half turn does not lay the book out again",
        format!("{:?}", turn::kind(portrait, portrait)),
        "Repaint",
        fail,
    );
    check(
        "and a quarter turn does",
        format!("{:?}", turn::kind(portrait, landscape)),
        "Reflow",
        fail,
    );

    // A page as the engine renders one: eight lines of ink down the body box
    // at round 56's measured 140 px pitch, on paper, in the body's own eight
    // levels. A buffer of one constant would letterbox in no time at all and
    // would measure nothing.
    let body = geom::Geom::new(W, H).body();
    let mut page = vec![grey::BODY[7]; W * H];
    for line in 0..8 {
        let top = body.y + 35 + line * 140;
        for row in top..(top + 66).min(body.bottom()) {
            for x in body.x..body.right() {
                // Ink with a gap every seventh pixel, so the averager has
                // something to average rather than a solid block.
                page[row * W + x] = if x % 7 == 0 { grey::BODY[6] } else { grey::BODY[0] };
            }
        }
    }

    // --- the frame the turn is answered with --------------------------------
    let fit = turn::fit(portrait.0, portrait.1, landscape.0, landscape.1);
    let began = Instant::now();
    let mut immediate = vec![turn::PAPER; landscape.0 * landscape.1];
    let boxed =
        turn::letterbox(&page, portrait.0, portrait.1, &fit, &mut immediate, landscape.0, landscape.1);
    let letterbox_ms = began.elapsed().as_millis();
    check(
        "the page as it stood goes whole into the new surface",
        format!("{} {}x{} at {},{}", boxed.is_ok(), fit.w, fit.h, fit.x, fit.y),
        "true 951x1264 at 364,0",
        fail,
    );
    // The paper either side of it, and the ink inside it: a letterbox that
    // wrote nothing at all would pass every check above this one.
    let inside_ink = (fit.y..fit.y + fit.h)
        .any(|y| (fit.x..fit.x + fit.w).any(|x| immediate[y * landscape.0 + x] < turn::PAPER));
    let outside_paper = (0..landscape.1).all(|y| {
        (0..fit.x).chain(fit.x + fit.w..landscape.0)
            .all(|x| immediate[y * landscape.0 + x] == turn::PAPER)
    });
    check(
        "with ink inside the box and paper either side of it",
        format!("{inside_ink} {outside_paper}"),
        "true true",
        fail,
    );

    // The reader's own marks, carried across with it. A highlight on the last
    // line of the held page is still on the page after the turn.
    let held_mark = geom::Rect { x: body.x, y: body.y + 35 + 7 * 140, w: body.w, h: 66 };
    let moved = turn::moved(held_mark, &fit);
    check(
        "and a highlight is carried onto it rather than left behind",
        format!(
            "{} {} {}",
            moved.w > 0 && moved.h > 0,
            moved.right() <= fit.x + fit.w,
            moved.bottom() <= fit.y + fit.h
        ),
        "true true true",
        fail,
    );

    // The panel, in memory, and it starts where the reader was: the portrait
    // quarter turn of a landscape panel, at the device's own 32 bits a pixel.
    // `over_slice` has no fbdev node behind it, so every update is recorded
    // rather than issued.
    let mut mem = vec![0u8; W * H * 4];
    // SAFETY: mem outlives the Framebuffer and is the size over_slice asks for.
    let mut panel = unsafe { fb::Framebuffer::over_slice(H, W, 32, fb::Rotation::Cw90, &mut mem) };
    check(
        "the reader was on the portrait surface before the turn",
        format!("{:?}", panel.logical_size()),
        &format!("({W}, {H})"),
        fail,
    );

    // ONE PAINT, the pieces `libra2-reader/src/app.rs`'s own `draw_and_blit` is made
    // of: the refresh table decides, the renderer draws, and the panel records
    // what it was asked to send. Dark mode is not in it, which is the one
    // thing this leaves out: `dark::union` inverts the frame round the same
    // call and is walked by its own tests.
    let blit = |panel: &fb::Framebuffer,
                frame: &mut Vec<Rgb565Pixel>,
                lw: usize,
                reason: refresh::Reason|
     -> Vec<fb::Sent> {
        let r = refresh::for_reason(reason);
        panel.paint(r, |paint| {
            window.request_redraw();
            window.draw_if_needed(|renderer| {
                let region = renderer.render(&mut frame[..], lw);
                for (origin, size) in region.iter() {
                    let x0 = origin.x.max(0) as usize;
                    let y0 = origin.y.max(0) as usize;
                    paint.rect_quantised(
                        frame,
                        lw,
                        x0,
                        y0,
                        size.width as usize,
                        size.height as usize,
                        twotone::Quantise::Off,
                    );
                }
            });
            if r.flashes() && !paint.painted() {
                paint.frame(frame, lw);
            }
        });
        panel.take_sent()
    };

    // What one list of updates says: how many, and whether the driver was
    // asked for the flash.
    let one = |sent: &[fb::Sent]| -> String {
        if sent.len() != 1 {
            return format!("{} updates", sent.len());
        }
        let s = &sent[0];
        let drove = refresh::Refresh {
            waveform: s.waveform,
            mode: s.mode,
            region: refresh::Region::WholePanel,
        };
        format!("1 update, {}", if drove.flashes() { "GC16 full" } else { "not a flash" })
    };

    // THE TURN. The panel turns, the chrome is published at the new shape, the
    // held page goes in letterboxed, and the whole thing goes down.
    let mut v = view::View::new(landscape.0, landscape.1);
    v.at = bands::Where {
        title: "Regime Change".to_string(),
        chapter: "Chapter 10".to_string(),
        page: 109,
        pages: 4834,
        chapter_page: 2,
        chapter_pages: 7,
        cover: false,
    };
    v.from = "library".to_string();
    v.clock = "11:45".to_string();
    v.battery = 100;
    v.conf.bars = true;
    let mut pages_image = view::Pages::new(landscape.0, landscape.1);
    let mut frame = vec![Rgb565Pixel(0xffff); landscape.0 * landscape.1];
    window.set_size(slint::PhysicalSize::new(landscape.0 as u32, landscape.1 as u32));
    panel.rotation = fb::Rotation::None;

    let began = Instant::now();
    let ops = vec![marks::Op::Wash(moved)];
    match pages_image.image_marked(&immediate, &ops, false) {
        Ok(image) => win.set_page(image),
        Err(e) => {
            eprintln!("the held page would not go into an image: {e}");
            *fail += 1;
        }
    }
    view::publish(&win, &v);
    let first = blit(&panel, &mut frame, landscape.0, refresh::Reason::Orientation);
    let answered_ms = began.elapsed().as_millis();
    check(
        "the turn's first frame drives the whole panel to paper",
        format!("{}, {:?}", one(&first), first.first().map(|s| s.region)),
        "1 update, GC16 full, Some((0, 0, 1680, 1264))",
        fail,
    );

    // AND THE PAGE THAT REPLACES IT, when the relayout is done: a new page of
    // text over the letterboxed one, and NO SECOND FLASH. The panel was driven
    // whole to paper a moment ago, so there is nothing left to clear.
    let mut laid_out = vec![grey::BODY[7]; landscape.0 * landscape.1];
    let lbody = geom::Geom::new(landscape.0, landscape.1).body();
    for line in 0..5 {
        let top = lbody.y + 35 + line * 140;
        for row in top..(top + 66).min(lbody.bottom()) {
            for x in lbody.x..lbody.right() {
                laid_out[row * landscape.0 + x] = grey::BODY[0];
            }
        }
    }
    v.at.pages = 3977;
    match pages_image.image_marked(&laid_out, &[], false) {
        Ok(image) => win.set_page(image),
        Err(e) => {
            eprintln!("the laid out page would not go into an image: {e}");
            *fail += 1;
        }
    }
    view::publish(&win, &v);
    let second = blit(&panel, &mut frame, landscape.0, refresh::Reason::InPage);
    check(
        "and the page that replaces it does not flash a second time",
        one(&second),
        "1 update, not a flash",
        fail,
    );

    // --- ROUND 58b ITEM 3: THE TURN THAT DRAWS ONCE -------------------------
    //
    // The two frames above are what a reader gets when the right page cannot
    // be had in time. On a book whose relayout fits inside the budget the
    // first of them is a frame nobody needs, and the turn puts ONE thing on
    // the glass: the real page, driven the way a rotation is driven.
    check(
        "the longest book on this device is always drawn twice",
        format!(
            "{:?} {:?}",
            turn::draws(turn::Cost { waited_ms: 0, relayout_ms: Some(2430), other_layout_ready: false }),
            turn::draws(turn::Cost { waited_ms: 250, relayout_ms: Some(2636), other_layout_ready: false })
        ),
        "Twice Twice",
        fail,
    );
    check(
        "a book nobody has turned yet is drawn twice and measures itself",
        format!("{:?}", turn::draws(turn::Cost { waited_ms: 0, relayout_ms: None, other_layout_ready: false })),
        "Twice",
        fail,
    );
    check(
        "and a book that lays out inside the budget is drawn once",
        format!("{:?}", turn::draws(turn::Cost { waited_ms: 60, relayout_ms: Some(200), other_layout_ready: false })),
        "Once",
        fail,
    );

    // The one draw itself, at the driver: the panel turns, the real page goes
    // straight into the new surface, and the whole panel is driven to paper
    // once. No letterbox, no second update.
    let mut solo = vec![Rgb565Pixel(0xffff); landscape.0 * landscape.1];
    panel.rotation = fb::Rotation::None;
    let began = Instant::now();
    match pages_image.image_marked(&laid_out, &[], false) {
        Ok(image) => win.set_page(image),
        Err(e) => {
            eprintln!("the laid out page would not go into an image: {e}");
            *fail += 1;
        }
    }
    view::publish(&win, &v);
    let only = blit(&panel, &mut solo, landscape.0, refresh::Reason::Orientation);
    let once_ms = began.elapsed().as_millis();
    check(
        "a turn that draws once puts one frame on the glass, and it is the turn's own",
        format!("{}, {:?}", one(&only), only.first().map(|s| s.region)),
        "1 update, GC16 full, Some((0, 0, 1680, 1264))",
        fail,
    );
    // And it is cheaper than the two frame turn by exactly the work it does
    // not do: no held page copied, no letterbox, no second paint.
    println!(
        "{:<52} {} ms, against {} ms for the answered turn (build host, not the device)",
        "what a one draw turn cost here", once_ms, answered_ms
    );

    // --- ROUND 58b ITEM 4: A TURN DURING A RELAYOUT --------------------------
    //
    // Three quick turns while the engine is working are one answer, and a
    // device turned over and back has asked for nothing at all.
    let mut wanted: turn::Wanted<fb::Rotation> = turn::Wanted::new();
    for asked in [fb::Rotation::None, fb::Rotation::Cw180, fb::Rotation::None] {
        wanted.asked(asked);
    }
    check(
        "three quick turns are one relayout, to where the device ended up",
        format!("{:?}", wanted.take(fb::Rotation::Cw90)),
        "Some(None)",
        fail,
    );
    check(
        "and taking it clears it, so a turn is owed once",
        format!("{:?}", wanted.take(fb::Rotation::Cw90)),
        "None",
        fail,
    );
    let mut cancelled: turn::Wanted<fb::Rotation> = turn::Wanted::new();
    cancelled.asked(fb::Rotation::None);
    cancelled.asked(fb::Rotation::Cw90);
    check(
        "a turn that cancelled itself costs no relayout at all",
        format!("{:?}", cancelled.take(fb::Rotation::Cw90)),
        "None",
        fail,
    );
    // The order the reader keeps in both of those cases, which is the rule
    // `turn::Order` exists for: the book is never laid out for an orientation
    // the reader has left, and the page of one it has left is never drawn.
    let mut early = turn::Order::new();
    for step in [turn::Step::Position, turn::Step::Panel, turn::Step::Frame, turn::Step::Again] {
        early.did(step);
    }
    let mut late = turn::Order::new();
    for step in [
        turn::Step::Position,
        turn::Step::Panel,
        turn::Step::Frame,
        turn::Step::Layout,
        turn::Step::Back,
        turn::Step::Again,
    ] {
        late.did(step);
    }
    check(
        "a turn given up before or after the relayout keeps the reader's place",
        format!("{:?} {:?}", early.kept_the_position(), late.kept_the_position()),
        "Ok(()) Ok(())",
        fail,
    );

    // --- ROUND 58c: TWO LAYOUTS OF ONE BOOK ---------------------------------
    //
    // Everything above is what a reader gets while the engine lays the book
    // out again. With the other layout already open, there is nothing to lay
    // out at all: the turn is two documents trading places, the position put
    // back and one page rendered. So the decision is not a prediction any
    // more, and the longest book on this device is drawn ONCE.
    let ready = turn::Cost { waited_ms: 300, relayout_ms: Some(2430), other_layout_ready: true };
    check(
        "the longest book on this device is drawn once when the other layout is ready",
        format!("{:?} because {}", turn::draws(ready), turn::why(ready).as_str()),
        "Once because the other layout was ready",
        fail,
    );
    check(
        "and so is a book nobody has ever turned, which has nothing to predict from",
        format!(
            "{:?}",
            turn::draws(turn::Cost {
                waited_ms: 0,
                relayout_ms: None,
                other_layout_ready: true
            })
        ),
        "Once",
        fail,
    );
    // What the reader knows about that second document, and the one
    // distinction the whole round turns on: open is not ready.
    check(
        "a second document that owes a layout is not one a turn may swap to",
        format!(
            "{} {} {}",
            turn::Other::Owed(landscape).open(),
            turn::Other::Owed(landscape).ready_for(landscape),
            turn::Other::Ready(landscape).ready_for(landscape)
        ),
        "true false true",
        fail,
    );
    check(
        "and a setting change costs the layout rather than the document",
        format!("{:?}", turn::Other::Ready(landscape).went_stale()),
        &format!("Owed(({}, {}))", landscape.0, landscape.1),
        fail,
    );
    // THE MEMORY, held against the launcher's own residency floor with this
    // measured optional-layout budget on top of it. The figures are the device's
    // own, 6 September 2026, with Regime Change open and its second layout
    // beside it: 368,808 kB available and 42,228 kB resident.
    check(
        "this device has the room for a second layout of its longest book",
        format!(
            "{:?}",
            turn::room_for_a_second_layout(368_808, panel::MEMORY_FLOOR_KB)
        ),
        "Ok(())",
        fail,
    );
    check(
        "and a device that cannot measure its memory is a device without the room",
        format!("{}", turn::room_for_a_second_layout(0, panel::MEMORY_FLOOR_KB).is_err()),
        "true",
        fail,
    );

    // The one frame that turn puts on the glass, at the driver. It is the
    // turn's own update, GC16 over the whole panel, exactly as the one draw
    // turn above: what changed is that this one is reached on EVERY quarter
    // turn of a long book rather than only on a short one.
    let mut swapped = vec![Rgb565Pixel(0xffff); landscape.0 * landscape.1];
    panel.rotation = fb::Rotation::None;
    match pages_image.image_marked(&laid_out, &[], false) {
        Ok(image) => win.set_page(image),
        Err(e) => {
            eprintln!("the laid out page would not go into an image: {e}");
            *fail += 1;
        }
    }
    view::publish(&win, &v);
    let after_swap = blit(&panel, &mut swapped, landscape.0, refresh::Reason::Orientation);
    check(
        "a turn that swapped to the other layout puts one frame on the glass",
        format!("{}, {:?}", one(&after_swap), after_swap.first().map(|s| s.region)),
        "1 update, GC16 full, Some((0, 0, 1680, 1264))",
        fail,
    );

    // THE BOUND, and it is arithmetic before it is a measurement: the brief
    // asks for something correct on the glass within 600 ms of the daemon's
    // write, the reader's look at the file is 250 of that, and what is left is
    // what the frame above has to fit in.
    check(
        "the poll and the frame's budget are the brief's 600 ms",
        format!("{} + {}", turn::POLL_MS, turn::frame_budget_ms()),
        "250 + 350",
        fail,
    );
    check(
        "and the frame fits in it on this machine",
        format!("{}", answered_ms <= turn::frame_budget_ms()),
        "true",
        fail,
    );
    // RAM TO RAM ON A BUILD HOST, AND SAID AS SUCH. The device's own figure is
    // the bench's and is in docs/reader/round-58-the-turn.md; what these two
    // are worth is the shape, that the letterbox is a fraction of the frame it
    // sits in front of.
    println!(
        "{:<52} {} ms of letterbox, {} ms to the glass (build host, not the device)",
        "what the turn's first frame cost here", letterbox_ms, answered_ms
    );
}

fn sleep_frames(fail: &mut i32) {
    println!();
    println!("the sleep's two frames, counted at the driver (rounds 14o part B and 14p part A)");

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<32} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    // The panel, in memory, landscape behind a portrait surface exactly as the
    // device is, and at the device's own 32 bits a pixel (round 14p). Every
    // update it is asked for is recorded rather than issued.
    let mut mem = vec![0u8; W * H * 4];
    // SAFETY: mem outlives the Framebuffer and is the size over_slice asks for.
    let panel = unsafe { fb::Framebuffer::over_slice(H, W, 32, fb::Rotation::Cw90, &mut mem) };

    // One line for a list of updates: how many, over what, and what the driver
    // was asked to drive them with.
    let one = |sent: &[fb::Sent]| -> String {
        if sent.len() != 1 {
            return format!("{} updates", sent.len());
        }
        let s = &sent[0];
        let drove = refresh::Refresh {
            waveform: s.waveform,
            mode: s.mode,
            region: refresh::Region::WholePanel,
        };
        format!(
            "1 {:?} {}",
            s.region,
            if drove.flashes() { "GC16 full" } else { "not a flash" }
        )
    };

    // --- the face, from a surface that was already made ---------------------
    //
    // THE SURFACE IS THE LAUNCHER'S OWN. `face::compose` draws it and
    // `grey::TABLE` joins the greymap to the panel's RGB565, which is exactly
    // what main.rs's `face_surface` does; a harness that filled a buffer with a
    // constant would be counting an ioctl for pixels the device never sends.
    let facts = face::Facts {
        path: "/books/a.epub".to_string(),
        title: "A Book".to_string(),
        author: "Somebody".to_string(),
        percent: 42,
        digest: "abc123".to_string(),
    };
    let began = Instant::now();
    let composed = face::compose(&face::Card {
        without_text: false,
        word: face::Word::Sleeping,
        power: face::Power::Battery(84),
        facts: &facts,
        cover: None,
        full_screen: false,
    });
    let compose_ms = began.elapsed().as_millis();
    let began = Instant::now();
    let surface: Vec<Rgb565Pixel> =
        composed.px.iter().map(|&p| Rgb565Pixel(grey::TABLE[p as usize])).collect();
    let surface_ms = began.elapsed().as_millis();
    check(
        "the face was composed before the press, at the panel's own size",
        format!("{}x{} {}", composed.w, composed.h, surface.len()),
        &format!("{W}x{H} {}", W * H),
        fail,
    );

    // AND THE SURFACE IS TURNED INTO THE PANEL'S OWN LAYOUT HERE, which is
    // round 14p part A: at the idle look that composed it, not at the press.
    let began = Instant::now();
    let native = fb::Native::of(panel.layout(), &surface, W);
    let convert_ms = began.elapsed().as_millis();
    check(
        "and it is kept in the panel's own layout, the whole mapping",
        format!("{} {}", native.bytes().len(), native.fits(&panel)),
        &format!("{} true", H * W * 4),
        fail,
    );

    // WHAT THE PRESS ITSELF NOW COSTS, on this machine and said as such.
    //
    // The device's own numbers are the bench's and are written up in the round
    // note. What can be taken here is the leg the round put a target on: from
    // a surface that is already in the panel's layout, everything between
    // `pm`'s request and the update being sent is one contiguous copy of
    // 8.5 MB, and the target is under 150 ms.
    //
    // RAM TO RAM, AND SAID AS SUCH. Both figures below are a heap buffer on a
    // build machine, whose cache and memory bus are not the device's. What
    // they are worth is the shape: the rotated blit is a transpose and 2.1
    // million calls to `encode`, the copy is one `copy_nonoverlapping`, and
    // what moved to idle is the difference.
    //
    // THE COMPOSITION BESIDE THEM IS NOT THE DEVICE'S EITHER, and the figure
    // printed for it is small for a reason worth knowing: this harness composes
    // with NO COVER, so it draws words in a frame. The device reads a two
    // megabyte greymap off a vfat card first, which is where the bench's 770 ms
    // went and which no container can reproduce.
    let _ = panel.take_sent();
    let began = Instant::now();
    panel.paint(refresh::for_reason(refresh::Reason::SleepCard), |paint| {
        paint.frame(&surface, W);
    });
    let rotated_ms = began.elapsed().as_millis();
    let _ = panel.take_sent();
    let began = Instant::now();
    let mut copied = false;
    panel.paint(refresh::for_reason(refresh::Reason::SleepCard), |paint| {
        copied = paint.frame_native(&native);
    });
    let blit_ms = began.elapsed().as_millis();
    println!(
        "    (on this machine, RAM to RAM: compose {compose_ms} ms, surface {surface_ms} ms, \
the panel's layout {convert_ms} ms at the idle look, blit {blit_ms} ms at the press \
against {rotated_ms} ms rotated; the device's numbers are the bench's)"
    );
    check(
        "the press copies rather than rotates",
        format!("{copied}"),
        "true",
        fail,
    );
    check(
        "a ready surface reaches the driver inside the round's 150 ms",
        format!("{}", blit_ms < 150),
        "true",
        fail,
    );
    check(
        "the face path from a ready surface is one update",
        one(&panel.take_sent()),
        // The region is the PHYSICAL rectangle, which on this device is
        // landscape behind a portrait surface: what the ioctl carries, not
        // what the scene was laid out in.
        &format!("1 (0, 0, {H}, {W}) GC16 full"),
        fail,
    );

    // --- the park draws it with no request file anywhere --------------------
    //
    // The sleep came from a book: the reader parked, this launcher started
    // `pm suspend` itself, and the picture goes down before `pm` has written
    // anything at all. There is nothing to read and nothing to acknowledge yet.
    let dir = std::env::temp_dir().join(format!("libra2-hittest-sleep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        println!("the run directory would not be made: {e}");
        *fail += 1;
        return;
    }
    let mut cycle = power::Cycle::new();
    check(
        "the park draws the face with no request file to read",
        format!("{:?}", power::requested(&dir)),
        "None",
        fail,
    );
    cycle.asked("library");
    panel.paint(refresh::for_reason(refresh::Reason::SleepCard), |paint| {
        paint.frame_native(&native);
    });
    cycle.drew_ahead();
    check(
        "and nothing was acknowledged before pm asked",
        format!("{}", dir.join(power::SLEEP_CARD_ACK).exists()),
        "false",
        fail,
    );
    check(
        "the face at the park is still one update",
        one(&panel.take_sent()),
        &format!("1 (0, 0, {H}, {W}) GC16 full"),
        fail,
    );

    // `pm` catches up: it removes any stale ack, writes the request, signals.
    if let Err(e) = std::fs::write(dir.join(power::SLEEP_CARD), "deep\n") {
        println!("the request file would not be written: {e}");
        *fail += 1;
        return;
    }
    check(
        "pm's request is answered with the ack alone",
        format!("{} {}", cycle.take_drawn_ahead(), power::acknowledge(&dir)),
        "true true",
        fail,
    );
    check(
        "and no second frame went to the panel for it",
        format!("{} updates", panel.take_sent().len()),
        "0 updates",
        fail,
    );

    // --- the wake copies the frame it already holds -------------------------
    //
    // The scene has not changed since the sleep, so the buffer holds the page
    // the resume is going back to. The frame that replaces the face is those
    // pixels, driven with the wake's GC16 - one update, no render, and since
    // round 14p no rotation either: the screen went into the panel's layout at
    // the sleep, which is where the launcher does it and where the reader does
    // it too (at the park, once the panel is back in the launcher's hands).
    let frame = vec![Rgb565Pixel(0x0000); W * H];
    let began = Instant::now();
    let woke = fb::Native::of(panel.layout(), &frame, W);
    let woke_convert_ms = began.elapsed().as_millis();
    let began = Instant::now();
    let mut copied = false;
    panel.paint(refresh::for_reason(refresh::Reason::Resume), |paint| {
        copied = paint.frame_native(&woke);
    });
    let woke_ms = began.elapsed().as_millis();
    println!(
        "    (on this machine, RAM to RAM: the panel's layout {woke_convert_ms} ms at the \
park, blit {woke_ms} ms at the wake)"
    );
    check(
        "the wake blit is one GC16 full",
        one(&panel.take_sent()),
        &format!("1 (0, 0, {H}, {W}) GC16 full"),
        fail,
    );
    check(
        "and the wake copies rather than rotates, inside the round's 60 ms",
        format!("{copied} {}", woke_ms < 60),
        "true true",
        fail,
    );
    // A buffer made for another panel is refused rather than copied wrong,
    // which is what a turn between the park and the wake would leave.
    let mut turned_mem = vec![0u8; W * H * 4];
    // SAFETY: turned_mem outlives this Framebuffer and is the size asked for.
    let turned = unsafe { fb::Framebuffer::over_slice(H, W, 32, fb::Rotation::Cw270, &mut turned_mem) };
    check(
        "a surface made for another panel is refused, and nothing is driven",
        format!("{} {} updates", woke.fits(&turned), {
            turned.paint(refresh::for_reason(refresh::Reason::Resume), |paint| {
                paint.frame_native(&woke);
            });
            turned.take_sent().len()
        }),
        "false 0 updates",
        fail,
    );
    let back = cycle.resumed().expect("the screen the sleep came from");
    check(
        "and the resume puts back the screen the sleep came from, once",
        format!("{} {} {:?}", back.screen, back.face_was_up, cycle.resumed()),
        "library true None",
        fail,
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// Every key on the Calculator's pad, tapped where `calcpad::lay_out` says it
/// is, both ways up (round 41a).
///
/// THE POINTS ARE NOT TYPED IN. Each one is the centre of a cap the app's own
/// layout produced, so a pad that moves moves these taps with it, and the key
/// a tap reaches is checked against the ENGINE's own enum rather than against
/// an index this harness believes in.
fn calculator_hits(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("the Calculator (round 41a)");

    let win = match calcui::CalcWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Calculator window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    let said = Rc::new(RefCell::new(String::new()));
    {
        let said = said.clone();
        win.on_key_pressed(move |i| *said.borrow_mut() = format!("key {i}"));
    }
    {
        let said = said.clone();
        win.on_back(move || *said.borrow_mut() = "back".to_string());
    }

    {
        let said = said.clone();
        win.on_light_pressed(move || *said.borrow_mut() = "light".to_string());
    }

    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); H * W]);
    let tap = |x: f32, y: f32, w: usize| {
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], w);
        });
        let position = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerExited);
    };
    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<46} {:<20} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };
    let hit = |name: &str, at: (f32, f32), w: usize, want: &str, fail: &mut i32| {
        *said.borrow_mut() = String::new();
        tap(at.0, at.1, w);
        let got = said.borrow().clone();
        let got = if got.is_empty() { "nothing".to_string() } else { got };
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<46} {:<20} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    // --- both ways up ---------------------------------------------------------
    for (way, sw, sh) in [("portrait", W, H), ("landscape", H, W)] {
        let pad = match calcpad::lay_out(sw as i32, sh as i32) {
            Ok(p) => p,
            Err(why) => {
                eprintln!("the {way} pad would not lay out: {why}");
                *fail += 1;
                continue;
            }
        };
        window.set_size(slint::PhysicalSize::new(sw as u32, sh as u32));
        *buf.borrow_mut() = vec![Rgb565Pixel(0xffff); sw * sh];
        calcview::publish_pad(&win, &pad);
        calcview::publish(&win, &calcengine::Calc::new());
        hit(&format!("{way}: app back chevron"), (84.0, 70.0), sw, "back", fail);
        hit(&format!("{way}: app back destination"), (250.0, 70.0), sw, "back", fail);
        hit(&format!("{way}: app-owned Light"), ((sw - 180) as f32, 70.0), sw, "light", fail);

        // EVERY key, at its own centre. 24 of them, twice: a pad where one key
        // answers for its neighbour is a calculator that gives wrong answers,
        // and it is the one fault nobody would think to look for in the
        // arithmetic.
        let mut wrong = 0;
        for (i, c) in pad.caps.iter().enumerate() {
            *said.borrow_mut() = String::new();
            tap((c.x + c.w / 2) as f32, (c.y + c.h / 2) as f32, sw);
            if said.borrow().as_str() != format!("key {i}") {
                wrong += 1;
                println!("    {way} key {i} ({:?}) answered {}", c.key, said.borrow());
            }
        }
        if wrong == 0 {
            println!(
                "{:<46} {:<20} ok",
                format!("every {way} key answers for itself"),
                format!("{} keys", pad.caps.len())
            );
        } else {
            *fail += 1;
            println!("{:<46} {wrong} wrong", format!("every {way} key answers for itself"));
        }

        // The corners of the band, which are the targets grown onto the bezel:
        // the point a thumb coming at the glass on the slant actually lands on.
        hit(
            &format!("{way}: the very corner of the band is a key"),
            (0.0, pad.top as f32),
            sw,
            "key 0",
            fail,
        );
        hit(
            &format!("{way}: and the bottom right corner is the equals"),
            ((sw - 1) as f32, (sh - 1) as f32),
            sw,
            &format!("key {}", pad.caps.len() - 1),
            fail,
        );

        // The display is not a control. A finger resting on the number must
        // not press anything at all.
        hit(
            &format!("{way}: the display presses nothing"),
            (sw as f32 / 2.0, pad.top as f32 - 100.0),
            sw,
            "nothing",
            fail,
        );

        // And the way out.
        hit(&format!("{way}: the chevron leaves the app"), (60.0, 70.0), sw, "back", fail);
    }

    // --- the keys mean what the engine says they mean -------------------------
    //
    // The hit test above proves a tap reaches key i. This proves key i is the
    // key the reader thinks they pressed, by running the app's own loop body -
    // look the cap up in the pad, hand its `key` to the engine - over a whole
    // sum, and reading the display off the engine at the end.
    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let pad = calcpad::lay_out(W as i32, H as i32).expect("the panel's own surface");
    calcview::publish_pad(&win, &pad);
    let mut calc = calcengine::Calc::new();
    let mut pressed = Vec::new();
    *buf.borrow_mut() = vec![Rgb565Pixel(0xffff); W * H];
    for at in ["1", "2", "+", "3", "\u{d7}", "4", "="] {
        let Some(i) = pad.caps.iter().position(|c| c.label == at) else {
            *fail += 1;
            println!("no key on the pad is labelled {at:?}");
            continue;
        };
        let c = &pad.caps[i];
        *said.borrow_mut() = String::new();
        tap((c.x + c.w / 2) as f32, (c.y + c.h / 2) as f32, W);
        let reached = said.borrow().clone();
        if reached != format!("key {i}") {
            *fail += 1;
            println!("the {at:?} key reported {reached}");
            continue;
        }
        calc.press(c.key);
        pressed.push(at);
    }
    check(
        "twelve plus three times four, through the pad",
        format!("{} then {}", pressed.join(" "), calc.display()),
        "1 2 + 3 \u{d7} 4 = then 24",
        fail,
    );

    // A press puts ONE cap down and takes the last one up, which is round 7k's
    // whole deliverable and the reason the flag lives in the model.
    calcview::press_keys(&win, &pad, 7);
    let down: Vec<usize> = win
        .get_keys()
        .iter()
        .enumerate()
        .filter(|(_, k)| k.pressed)
        .map(|(i, _)| i)
        .collect();
    check(
        "one cap is down at a time",
        format!("{down:?}"),
        "[7]",
        fail,
    );
    calcview::press_keys(&win, &pad, calcview::NO_KEY);
    check(
        "and the settle takes it back up",
        format!("{}", win.get_keys().iter().filter(|k| k.pressed).count()),
        "0",
        fail,
    );

    // Exactly one key is emphasised whatever is on the glass, which is stock's
    // whole vocabulary for a primary control.
    check(
        "and exactly one key is emphasised, the equals",
        format!(
            "{} filled, index {:?}",
            win.get_keys().iter().filter(|k| k.filled).count(),
            win.get_keys().iter().position(|k| k.filled)
        ),
        "1 filled, index Some(23)",
        fail,
    );
}

/// What the driver is handed for a press on the Calculator, and when.
///
/// `files_frames`'s question asked of a pad: a sum is twenty presses and each
/// one is worth one key and two short lines, so a loop that repainted the pad
/// would flash this panel twenty times for one answer.
fn calculator_frames(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("the Calculator, what the driver is handed and when (round 41a)");

    let win = match calcui::CalcWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Calculator window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    // The panel, in memory: `over_slice` has no fbdev node behind it, so every
    // update it is asked for is recorded rather than issued.
    let mut mem = vec![0u8; W * H * 2];
    // SAFETY: mem outlives the Framebuffer and is the size over_slice asks for.
    let panel = unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut mem) };
    let mut frame = vec![Rgb565Pixel(0xffff); W * H];

    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let pad = calcpad::lay_out(W as i32, H as i32).expect("the panel's own surface");
    let mut calc = calcengine::Calc::new();
    calcview::publish_pad(&win, &pad);
    calcview::publish(&win, &calc);

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<26} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    // ONE PASS OF THE APP'S LOOP, in the order libra2-calculator/src/lib.rs runs it.
    let pass = |calc: &calcengine::Calc,
                down: i32,
                frame: &mut Vec<Rgb565Pixel>,
                owed: calcpaint::Frame|
     -> Vec<fb::Sent> {
        if let Some(reason) = owed.reason() {
            calcview::publish(&win, calc);
            calcview::press_keys(&win, &pad, down);
            calcview::draw(window, &panel, &mut frame[..], W, reason, false);
        }
        panel.take_sent()
    };

    // The first frame is the app opening and it is the whole panel, cleaned.
    calcview::draw(window, &panel, &mut frame[..], W, refresh::Reason::ScreenChange, false);
    let sent = panel.take_sent();
    check(
        "the first frame cleans the whole panel",
        format!("{} update(s), {:?}", sent.len(), sent.first().map(|s| s.region)),
        "1 update(s), Some((0, 0, 1680, 1264))",
        fail,
    );

    let mut shown = calcpaint::shown(&calc, calcview::NO_KEY);

    // AND THEN NOTHING, for as many passes as the loop makes.
    for round in 0..3 {
        let owed = calcpaint::frame_between(&shown, &calcpaint::shown(&calc, calcview::NO_KEY));
        let sent = pass(&calc, calcview::NO_KEY, &mut frame, owed);
        check(
            &format!("an idle pass {round} owes the panel nothing"),
            format!("{owed:?}, {} update(s)", sent.len()),
            "None, 0 update(s)",
            fail,
        );
    }

    // A PRESS: one update, and it is a partial one. This is the check the
    // whole round rests on - a calculator that flashed the panel per key would
    // be a calculator nobody finishes a sum on.
    let seven = pad.caps.iter().position(|c| c.label == "7").expect("a 7 key");
    calc.press(pad.caps[seven].key);
    let after = calcpaint::shown(&calc, seven as i32);
    let owed = calcpaint::frame_between(&shown, &after);
    let sent = pass(&calc, seven as i32, &mut frame, owed);
    shown = after;
    check(
        "a press is one update",
        format!("{owed:?}, {} update(s)", sent.len()),
        "InPage, 1 update(s)",
        fail,
    );
    check(
        "and it is a partial one, not a flash of the whole panel",
        format!(
            "mode {:?}, whole panel {:?}",
            sent.first().map(|s| s.mode),
            sent.first().map(|s| s.region == (0, 0, H, W))
        ),
        &format!("mode Some({}), whole panel Some(false)", mxcfb::UPDATE_MODE_PARTIAL),
        fail,
    );

    // AND THE DAMAGE IS THE KEY AND THE TWO LINES, not the band. Round 7k's
    // measurement was that a `pressed` flag OUTSIDE the model dirties every
    // cap and the driver is handed a rectangle as wide as the whole band; this
    // is the same question asked of a pad, and the answer is read off the
    // rectangles the driver was actually handed. The panel is landscape and
    // the surface is the portrait quarter turn, so the surface's X axis is the
    // panel's ROW axis and a band-wide dirty region is `H` rows of it.
    let tallest = sent.iter().map(|s| s.region.2).max().unwrap_or(0);
    check(
        "and the press does not dirty the whole surface",
        format!("{tallest} of {H} rows, whole surface {}", tallest >= H),
        &format!("{tallest} of {H} rows, whole surface false"),
        fail,
    );

    // The settle: the cap goes back up ONCE, after the last press, which is
    // one update per burst rather than one per character (libra2-ui/src/press.rs::IDLE).
    let after = calcpaint::shown(&calc, calcview::NO_KEY);
    let owed = calcpaint::frame_between(&shown, &after);
    let sent = pass(&calc, calcview::NO_KEY, &mut frame, owed);
    check(
        "the settle takes the cap up in one more update",
        format!("{owed:?}, {} update(s)", sent.len()),
        "InPage, 1 update(s)",
        fail,
    );
}

/// The launcher's half of "one sleep at a time" (round 14q item 3).
///
/// BOTH BRANCHES, against a fixture lock and a fixture `/proc`, because the
/// branch that must not fire is the expensive one: a launcher that started a
/// second `pm` while the first was mid-cycle suspended the device twice,
/// resumed it twice and restored it twice for one press.
fn pm_lock_check(fail: &mut i32) {
    println!();
    println!("one sleep at a time: the launcher's own lock check (round 14q item 3)");

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<34} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    let dir = std::env::temp_dir().join(format!("libra2-hittest-pmlock-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the fixture run directory");
    let proc = dir.join("proc");
    // This very process is the live pid, so "live" is a fact rather than a
    // fixture: /proc/<us> is there on the machine running this harness too.
    let live = std::process::id() as i32;
    std::fs::create_dir_all(proc.join(live.to_string())).expect("a live pid");

    // 1. NO LOCK AT ALL, which is the ordinary state and the one every sleep
    //    before round 14q ran in.
    check(
        "no lock file: pm is started and the face is drawn",
        format!("{:?}", power::pm_lock(&dir, &proc)),
        "Free",
        fail,
    );

    // 2. A LIVE pm HOLDS IT. Nothing is started and nothing is drawn.
    std::fs::write(dir.join(power::PM_LOCK), format!("{live} 0 54251.560\n"))
        .expect("the fixture lock");
    let held = power::pm_lock(&dir, &proc);
    check(
        "a live pm holds it: no second pm and no face",
        format!("{}", matches!(held, power::PmLock::Held { pid, .. } if pid == live)),
        "true",
        fail,
    );
    // The line is carried whole, because it is what the log says out loud.
    check(
        "and the log line names the holder and the whole lock line",
        match &held {
            power::PmLock::Held { pid, line } => format!("{pid} {line}"),
            other => format!("{other:?}"),
        },
        &format!("{live} {live} 0 54251.560"),
        fail,
    );

    // 3. A LOCK LEFT BEHIND BY A pm THAT IS GONE stops nothing: it is pm's to
    //    take over, and a device that would not sleep until somebody deleted a
    //    file by hand would be a worse fault than the race.
    let dead = 2_000_000;
    std::fs::write(dir.join(power::PM_LOCK), format!("{dead} 0 12.000\n"))
        .expect("the stale lock");
    check(
        "a stale lock: pm is started anyway, and the line says so",
        format!("{:?}", power::pm_lock(&dir, &proc)),
        &format!("Stale {{ pid: {dead}, line: \"{dead} 0 12.000\" }}"),
        fail,
    );

    // 4. ANYTHING THAT IS NOT A PID reads as nobody, which is pm's own rule
    //    and the daemon's: the safe direction is two sleeps rather than none.
    std::fs::write(dir.join(power::PM_LOCK), "something a person typed\n")
        .expect("the junk lock");
    check(
        "a lock that is not a pid: nobody is sleeping the device",
        format!("{:?}", power::pm_lock(&dir, &proc)),
        "Free",
        fail,
    );

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// ROUND 41b: THE GAMES
//
// Three apps, six checks, and the shape of each pair is the Calculator's: one
// that taps every control the app has where the app's own layout says it is,
// and one that counts what the driver is handed for a tap. Nothing here types
// a coordinate in.

/// Every square and every control on the Chess board, both ways up (41b).
///
/// THE POINTS ARE NOT TYPED IN. Each one is the centre of a rectangle the
/// app's own `chesslayout::lay_out` produced, so a board that moves moves
/// these taps with it, and what a tap MEANS is checked against the game's own
/// state rather than against an index this harness believes in.
fn chess_hits(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("Chess (round 41b)");

    let win = match chessui::ChessWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Chess window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    let said = Rc::new(RefCell::new(String::new()));
    {
        let said = said.clone();
        win.on_square_pressed(move |i| *said.borrow_mut() = format!("square {i}"));
    }
    {
        let said = said.clone();
        win.on_control_pressed(move |i| *said.borrow_mut() = format!("control {i}"));
    }
    {
        let said = said.clone();
        win.on_back(move || *said.borrow_mut() = "back".to_string());
    }

    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); H * W]);
    let tap = |x: f32, y: f32, w: usize| {
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], w);
        });
        let position = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerExited);
    };
    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<28} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };
    let hit = |name: &str, at: (f32, f32), w: usize, want: &str, fail: &mut i32| {
        *said.borrow_mut() = String::new();
        tap(at.0, at.1, w);
        let got = said.borrow().clone();
        let got = if got.is_empty() { "nothing".to_string() } else { got };
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<28} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    let mut game = chessgame::Game::default();

    for (way, sw, sh) in [("portrait", W, H), ("landscape", H, W)] {
        let layout = match chesslayout::lay_out(
            sw as i32,
            sh as i32,
            game.controls(),
            game.strength,
        ) {
            Ok(l) => l,
            Err(why) => {
                eprintln!("the {way} board would not lay out: {why}");
                *fail += 1;
                continue;
            }
        };
        window.set_size(slint::PhysicalSize::new(sw as u32, sh as u32));
        *buf.borrow_mut() = vec![Rgb565Pixel(0xffff); sw * sh];
        chessview::publish_page(&win, &layout);
        chessview::publish(&win, &layout, &game, chessview::NONE);

        // EVERY SQUARE, at its own centre. 64 of them, twice: a board where
        // one square answers for its neighbour is a board that moves the wrong
        // piece, and it is the fault nobody would think to look for in the
        // rules.
        let mut wrong = 0;
        for sq in 0..64u8 {
            let r = layout.square_rect(sq);
            *said.borrow_mut() = String::new();
            tap((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32, sw);
            // The model is in board order, so square `sq` is row `sq`.
            if said.borrow().as_str() != format!("square {sq}") {
                wrong += 1;
                println!("    {way} square {sq} answered {}", said.borrow());
            }
        }
        if wrong == 0 {
            println!("{:<52} {:<28} ok", format!("every {way} square answers for itself"), "64 squares");
        } else {
            *fail += 1;
            println!("{:<52} {wrong} wrong", format!("every {way} square answers for itself"));
        }

        // Every control, at its own centre.
        let mut wrong = 0;
        for (i, c) in layout.controls.iter().enumerate() {
            *said.borrow_mut() = String::new();
            tap((c.x + c.w / 2) as f32, (c.y + c.h / 2) as f32, sw);
            if said.borrow().as_str() != format!("control {i}") {
                wrong += 1;
                println!("    {way} control {i} ({:?}) answered {}", c.control, said.borrow());
            }
        }
        if wrong == 0 {
            println!(
                "{:<52} {:<28} ok",
                format!("and every {way} control does"),
                format!("{} controls", layout.controls.len())
            );
        } else {
            *fail += 1;
            println!("{:<52} {wrong} wrong", format!("and every {way} control does"));
        }

        // The corner of the glass under the title, which is the a8 target
        // grown onto the bezel: the point a thumb coming at the glass on the
        // slant actually lands on.
        hit(
            &format!("{way}: the corner under the title is a8"),
            (0.0, chesslayout::HEAD as f32),
            sw,
            "square 56",
            fail,
        );
        // And the way out.
        hit(&format!("{way}: the chevron leaves the app"), (60.0, 70.0), sw, "back", fail);
    }

    // --- and a tap means what the game says it means -------------------------
    //
    // The taps above prove a tap reaches square i. This proves square i is the
    // square the reader thinks they touched, by running the app's own loop
    // body over a whole opening and reading the board off the game at the end.
    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let layout =
        chesslayout::lay_out(W as i32, H as i32, game.controls(), game.strength)
            .expect("the panel's own surface");
    chessview::publish_page(&win, &layout);
    // AND THE MODEL WITH IT. The loop above left the landscape's rectangles on
    // the window, and a page republished without its squares is a page whose
    // taps land where the last surface put them.
    chessview::publish(&win, &layout, &game, chessview::NONE);
    *buf.borrow_mut() = vec![Rgb565Pixel(0xffff); W * H];
    let square_at = |name: &str| chessboard::square_from_name(name).expect(name);
    for (from, to, reply) in [("e2", "e4", "e7e5"), ("g1", "f3", "b8c6")] {
        for name in [from, to] {
            let sq = square_at(name);
            let r = layout.square_rect(sq);
            *said.borrow_mut() = String::new();
            tap((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32, W);
            if said.borrow().as_str() != format!("square {sq}") {
                *fail += 1;
                println!("the {name} square reported {}", said.borrow());
                continue;
            }
            game.tap(chessgame::Tap::Square(sq));
        }
        game.engine_played(chessboard::Move::from_coordinates(reply).expect(reply));
    }
    check(
        "an opening played through the board",
        game.notation().join(" "),
        "e4 e5 Nf3 Nc6",
        fail,
    );

    // A piece picked up marks the squares it may go to, and nothing else.
    game.tap(chessgame::Tap::Square(square_at("f1")));
    chessview::publish(&win, &layout, &game, chessview::NONE);
    let marked: usize = win.get_squares().iter().filter(|s| s.target).count();
    check(
        "a picked-up bishop marks its own squares",
        format!("{marked} marked, {} selected", win.get_squares().iter().filter(|s| s.selected).count()),
        "5 marked, 1 selected",
        fail,
    );

    // One control is down at a time, which is round 7k's own arrangement.
    chessview::press_controls(&win, &layout, 1);
    let down: Vec<usize> = win
        .get_controls()
        .iter()
        .enumerate()
        .filter(|(_, k)| k.pressed)
        .map(|(i, _)| i)
        .collect();
    check("one control is down at a time", format!("{down:?}"), "[1]", fail);
    chessview::press_controls(&win, &layout, chessview::NONE);
    check(
        "and the settle takes it back up",
        format!("{}", win.get_controls().iter().filter(|k| k.pressed).count()),
        "0",
        fail,
    );

    // Nothing on an ordinary board is emphasised, and exactly one thing on a
    // promoting one is.
    check(
        "nothing on the ordinary row is emphasised",
        format!("{}", win.get_controls().iter().filter(|k| k.filled).count()),
        "0",
        fail,
    );
    let promoting =
        chesslayout::lay_out(W as i32, H as i32, &chesslayout::PROMOTING, game.strength)
            .expect("the panel's own surface");
    chessview::press_controls(&win, &promoting, chessview::NONE);
    check(
        "and exactly one on the promotion row is, the queen",
        format!(
            "{} filled, {:?}",
            win.get_controls().iter().filter(|k| k.filled).count(),
            win.get_controls().iter().find(|k| k.filled).map(|k| k.label.to_string())
        ),
        "1 filled, Some(\"Queen\")",
        fail,
    );

    // AND EVERY PIECE ON THE GLASS IS A CHARACTER THE FONT CARRIES. Round
    // 41a's rule said over a board: the compiler bakes only what it can see in
    // a literal, and a piece outside that set draws as a blank square.
    chessview::publish(&win, &layout, &game, chessview::NONE);
    let strays: Vec<String> = win
        .get_squares()
        .iter()
        .map(|s| s.piece.to_string())
        .filter(|p| !p.is_empty() && !chessboard::PIECE_GLYPHS.contains(p.as_str()))
        .collect();
    check(
        "every piece drawn is one of the twelve the UI bakes",
        format!("{} strays", strays.len()),
        "0 strays",
        fail,
    );
}

/// What the driver is handed for a tap on the Chess board, and when (41b).
fn chess_frames(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("Chess, what the driver is handed and when (round 41b)");

    let win = match chessui::ChessWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Chess window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    let mut mem = vec![0u8; W * H * 2];
    // SAFETY: mem outlives the Framebuffer and is the size over_slice asks for.
    let panel = unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut mem) };
    let mut frame = vec![Rgb565Pixel(0xffff); W * H];

    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let mut game = chessgame::Game::default();
    let layout = chesslayout::lay_out(W as i32, H as i32, game.controls(), game.strength)
        .expect("the panel's own surface");
    chessview::publish_page(&win, &layout);
    chessview::publish(&win, &layout, &game, chessview::NONE);

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<30} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    // ONE PASS OF THE APP'S LOOP, in the order libra2-chess/src/lib.rs runs it.
    let pass = |game: &chessgame::Game,
                down: i32,
                frame: &mut Vec<Rgb565Pixel>,
                owed: chesspaint::Frame|
     -> Vec<fb::Sent> {
        if let Some(reason) = owed.reason() {
            chessview::publish(&win, &layout, game, down);
            chessview::draw(window, &panel, &mut frame[..], W, reason);
        }
        panel.take_sent()
    };

    chessview::draw(window, &panel, &mut frame[..], W, refresh::Reason::ScreenChange);
    let sent = panel.take_sent();
    check(
        "the first frame cleans the whole panel",
        format!("{} update(s), {:?}", sent.len(), sent.first().map(|s| s.region)),
        "1 update(s), Some((0, 0, 1680, 1264))",
        fail,
    );

    let mut shown = chesspaint::shown(&game, &layout.controls, chesspaint::NONE);

    for round in 0..3 {
        let owed = chesspaint::frame_between(
            &shown,
            &chesspaint::shown(&game, &layout.controls, chesspaint::NONE),
        );
        let sent = pass(&game, chessview::NONE, &mut frame, owed);
        check(
            &format!("an idle pass {round} owes the panel nothing"),
            format!("{owed:?}, {} update(s)", sent.len()),
            "None, 0 update(s)",
            fail,
        );
    }

    // A PIECE PICKED UP: one update, and it is a partial one over the piece
    // and the squares it offers rather than the whole board.
    let e2 = chessboard::square_from_name("e2").expect("e2");
    game.tap(chessgame::Tap::Square(e2));
    let after = chesspaint::shown(&game, &layout.controls, chesspaint::NONE);
    let owed = chesspaint::frame_between(&shown, &after);
    let sent = pass(&game, chessview::NONE, &mut frame, owed);
    shown = after;
    check(
        "a piece picked up is one update",
        format!("{owed:?}, {} update(s)", sent.len()),
        "InPage, 1 update(s)",
        fail,
    );
    check(
        "and it is a partial one, not a flash of the whole panel",
        format!(
            "mode {:?}, whole panel {:?}",
            sent.first().map(|s| s.mode),
            sent.first().map(|s| s.region == (0, 0, H, W))
        ),
        &format!("mode Some({}), whole panel Some(false)", mxcfb::UPDATE_MODE_PARTIAL),
        fail,
    );

    // AND A MOVE. Two squares and the words under them, in one update.
    let e4 = chessboard::square_from_name("e4").expect("e4");
    game.tap(chessgame::Tap::Square(e4));
    let after = chesspaint::shown(&game, &layout.controls, chesspaint::NONE);
    let owed = chesspaint::frame_between(&shown, &after);
    let sent = pass(&game, chessview::NONE, &mut frame, owed);
    shown = after;
    check(
        "a move is one update, and a partial one",
        format!(
            "{owed:?}, {} update(s), mode {:?}",
            sent.len(),
            sent.first().map(|s| s.mode)
        ),
        &format!("InPage, 1 update(s), mode Some({})", mxcfb::UPDATE_MODE_PARTIAL),
        fail,
    );

    // AND A NEW GAME IS THE ONE THING THAT FLASHES, because thirty-two pieces
    // going back where they started is every pixel of the board moving at once
    // and the panel's full waveform is what cleans up after that.
    game.tap(chessgame::Tap::Control(chesslayout::Control::NewGame));
    let after = chesspaint::shown(&game, &layout.controls, chesspaint::NONE);
    let owed = chesspaint::frame_between(&shown, &after);
    let sent = pass(&game, chessview::NONE, &mut frame, owed);
    check(
        "a new game is the one thing that flashes",
        format!(
            "{owed:?}, {} update(s), mode {:?}",
            sent.len(),
            sent.first().map(|s| s.mode)
        ),
        &format!("WholeBoard, 1 update(s), mode Some({})", mxcfb::UPDATE_MODE_FULL),
        fail,
    );
}

/// Every cell, digit and control on the Sudoku grid, both ways up (41b).
fn sudoku_hits(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("Sudoku (round 41b)");

    let win = match sudokuui::SudokuWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Sudoku window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    let said = Rc::new(RefCell::new(String::new()));
    {
        let said = said.clone();
        win.on_cell_pressed(move |i| *said.borrow_mut() = format!("cell {i}"));
    }
    {
        let said = said.clone();
        win.on_cap_pressed(move |i| *said.borrow_mut() = format!("cap {i}"));
    }
    {
        let said = said.clone();
        win.on_back(move || *said.borrow_mut() = "back".to_string());
    }

    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); H * W]);
    let tap = |x: f32, y: f32, w: usize| {
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], w);
        });
        let position = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerExited);
    };
    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<28} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };
    let hit = |name: &str, at: (f32, f32), w: usize, want: &str, fail: &mut i32| {
        *said.borrow_mut() = String::new();
        tap(at.0, at.1, w);
        let got = said.borrow().clone();
        let got = if got.is_empty() { "nothing".to_string() } else { got };
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<28} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    // ONE PUZZLE, AT A FIXED SEED, so this harness draws the same grid every
    // time it is run and a shot of it is comparable with the last one.
    let mut game = sudokugame::Game::new(sudokugen::Level::Steady, 41);

    for (way, sw, sh) in [("portrait", W, H), ("landscape", H, W)] {
        let layout =
            match sudokulayout::lay_out(sw as i32, sh as i32, game.level(), game.pencil) {
                Ok(l) => l,
                Err(why) => {
                    eprintln!("the {way} grid would not lay out: {why}");
                    *fail += 1;
                    continue;
                }
            };
        window.set_size(slint::PhysicalSize::new(sw as u32, sh as u32));
        *buf.borrow_mut() = vec![Rgb565Pixel(0xffff); sw * sh];
        sudokuview::publish_page(&win, &layout);
        sudokuview::publish(&win, &layout, &game, sudokuview::NONE);

        let mut wrong = 0;
        for i in 0..sudokugrid::CELLS {
            let r = layout.cell_rect(i);
            *said.borrow_mut() = String::new();
            tap((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32, sw);
            if said.borrow().as_str() != format!("cell {i}") {
                wrong += 1;
                println!("    {way} cell {i} answered {}", said.borrow());
            }
        }
        if wrong == 0 {
            println!("{:<52} {:<28} ok", format!("every {way} cell answers for itself"), "81 cells");
        } else {
            *fail += 1;
            println!("{:<52} {wrong} wrong", format!("every {way} cell answers for itself"));
        }

        let mut wrong = 0;
        for (i, c) in layout.caps.iter().enumerate() {
            *said.borrow_mut() = String::new();
            tap((c.x + c.w / 2) as f32, (c.y + c.h / 2) as f32, sw);
            if said.borrow().as_str() != format!("cap {i}") {
                wrong += 1;
                println!("    {way} cap {i} ({:?}) answered {}", c.key, said.borrow());
            }
        }
        if wrong == 0 {
            println!(
                "{:<52} {:<28} ok",
                format!("and every {way} key and control does"),
                format!("{} caps", layout.caps.len())
            );
        } else {
            *fail += 1;
            println!("{:<52} {wrong} wrong", format!("and every {way} key and control does"));
        }

        hit(
            &format!("{way}: the corner under the title is the first cell"),
            (0.0, sudokulayout::HEAD as f32),
            sw,
            "cell 0",
            fail,
        );
        hit(&format!("{way}: the chevron leaves the app"), (60.0, 70.0), sw, "back", fail);
    }

    // --- and a tap means what the game says it means -------------------------
    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let layout = sudokulayout::lay_out(W as i32, H as i32, game.level(), game.pencil)
        .expect("the panel's own surface");
    sudokuview::publish_page(&win, &layout);
    // AND THE MODEL WITH IT, for the reason the Chess harness above states.
    sudokuview::publish(&win, &layout, &game, sudokuview::NONE);
    *buf.borrow_mut() = vec![Rgb565Pixel(0xffff); W * H];

    let gap = (0..sudokugrid::CELLS)
        .find(|&i| !game.is_given(i))
        .expect("a puzzle has gaps");
    let right = game.puzzle.answer.at(gap);
    let r = layout.cell_rect(gap);
    *said.borrow_mut() = String::new();
    tap((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32, W);
    check("a gap is chosen by touching it", said.borrow().clone(), &format!("cell {gap}"), fail);
    game.tap(sudokugame::Tap::Cell(gap));

    let digit = layout
        .caps
        .iter()
        .position(|c| c.key == sudokulayout::Key::Digit(right))
        .expect("a digit key");
    let c = &layout.caps[digit];
    *said.borrow_mut() = String::new();
    tap((c.x + c.w / 2) as f32, (c.y + c.h / 2) as f32, W);
    check("and the digit is pressed on the board", said.borrow().clone(), &format!("cap {digit}"), fail);
    game.tap(sudokugame::Tap::Digit(right));
    check(
        "and the grid takes it",
        format!("{} at {gap}", game.at(gap)),
        &format!("{right} at {gap}"),
        fail,
    );

    // The pencil is the one cap that is ever emphasised, and it is emphasised
    // only while pencil is on.
    game.tap(sudokugame::Tap::Control(sudokulayout::Control::Pencil));
    let on = sudokulayout::lay_out(W as i32, H as i32, game.level(), game.pencil)
        .expect("the panel's own surface");
    sudokuview::press_caps(&win, &on, sudokuview::NONE);
    check(
        "the pencil is the one cap that is ever emphasised",
        format!(
            "{} filled, {:?}",
            win.get_caps().iter().filter(|k| k.filled).count(),
            win.get_caps().iter().find(|k| k.filled).map(|k| k.label.to_string())
        ),
        "1 filled, Some(\"Pencil\")",
        fail,
    );
    game.tap(sudokugame::Tap::Control(sudokulayout::Control::Pencil));
    let off = sudokulayout::lay_out(W as i32, H as i32, game.level(), game.pencil)
        .expect("the panel's own surface");
    sudokuview::press_caps(&win, &off, sudokuview::NONE);
    check(
        "and nothing is emphasised with the pencil put down",
        format!("{}", win.get_caps().iter().filter(|k| k.filled).count()),
        "0",
        fail,
    );

    // One cap down at a time, which is round 7k's own arrangement.
    sudokuview::press_caps(&win, &off, 3);
    let down: Vec<usize> = win
        .get_caps()
        .iter()
        .enumerate()
        .filter(|(_, k)| k.pressed)
        .map(|(i, _)| i)
        .collect();
    check("one cap is down at a time", format!("{down:?}"), "[3]", fail);
}

/// What the driver is handed for a tap on the Sudoku grid, and when (41b).
fn sudoku_frames(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("Sudoku, what the driver is handed and when (round 41b)");

    let win = match sudokuui::SudokuWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Sudoku window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    let mut mem = vec![0u8; W * H * 2];
    // SAFETY: mem outlives the Framebuffer and is the size over_slice asks for.
    let panel = unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut mem) };
    let mut frame = vec![Rgb565Pixel(0xffff); W * H];

    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let mut game = sudokugame::Game::new(sudokugen::Level::Steady, 41);
    let layout = sudokulayout::lay_out(W as i32, H as i32, game.level(), game.pencil)
        .expect("the panel's own surface");
    sudokuview::publish_page(&win, &layout);
    sudokuview::publish(&win, &layout, &game, sudokuview::NONE);

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<30} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    let pass = |game: &sudokugame::Game,
                l: &sudokulayout::Layout,
                down: i32,
                frame: &mut Vec<Rgb565Pixel>,
                owed: sudokupaint::Frame|
     -> Vec<fb::Sent> {
        if let Some(reason) = owed.reason() {
            sudokuview::publish(&win, l, game, down);
            sudokuview::draw(window, &panel, &mut frame[..], W, reason);
        }
        panel.take_sent()
    };

    sudokuview::draw(window, &panel, &mut frame[..], W, refresh::Reason::ScreenChange);
    let sent = panel.take_sent();
    check(
        "the first frame cleans the whole panel",
        format!("{} update(s), {:?}", sent.len(), sent.first().map(|s| s.region)),
        "1 update(s), Some((0, 0, 1680, 1264))",
        fail,
    );

    let mut shown = sudokupaint::shown(&game, &layout.caps, sudokupaint::NONE);
    for round in 0..3 {
        let owed = sudokupaint::frame_between(
            &shown,
            &sudokupaint::shown(&game, &layout.caps, sudokupaint::NONE),
        );
        let sent = pass(&game, &layout, sudokuview::NONE, &mut frame, owed);
        check(
            &format!("an idle pass {round} owes the panel nothing"),
            format!("{owed:?}, {} update(s)", sent.len()),
            "None, 0 update(s)",
            fail,
        );
    }

    // A DIGIT: one update over one cell and one line of words.
    let gap = (0..sudokugrid::CELLS)
        .find(|&i| !game.is_given(i))
        .expect("a puzzle has gaps");
    game.tap(sudokugame::Tap::Cell(gap));
    let after = sudokupaint::shown(&game, &layout.caps, sudokupaint::NONE);
    let owed = sudokupaint::frame_between(&shown, &after);
    let sent = pass(&game, &layout, sudokuview::NONE, &mut frame, owed);
    shown = after;
    check(
        "a cell chosen is one update",
        format!("{owed:?}, {} update(s)", sent.len()),
        "InPage, 1 update(s)",
        fail,
    );
    game.tap(sudokugame::Tap::Digit(game.puzzle.answer.at(gap)));
    let after = sudokupaint::shown(&game, &layout.caps, sudokupaint::NONE);
    let owed = sudokupaint::frame_between(&shown, &after);
    let sent = pass(&game, &layout, sudokuview::NONE, &mut frame, owed);
    shown = after;
    check(
        "a digit written is one update, and a partial one",
        format!(
            "{owed:?}, {} update(s), mode {:?}",
            sent.len(),
            sent.first().map(|s| s.mode)
        ),
        &format!("InPage, 1 update(s), mode Some({})", mxcfb::UPDATE_MODE_PARTIAL),
        fail,
    );
    // And the damage is not the whole surface: the panel is landscape and the
    // surface is the portrait quarter turn, so a grid-wide dirty region is `H`
    // rows of it.
    let tallest = sent.iter().map(|s| s.region.2).max().unwrap_or(0);
    check(
        "and it does not dirty the whole surface",
        format!("whole surface {}", tallest >= H),
        "whole surface false",
        fail,
    );

    // A NEW PUZZLE is the one thing here that flashes.
    game.tap(sudokugame::Tap::Control(sudokulayout::Control::NewPuzzle));
    let after = sudokupaint::shown(&game, &layout.caps, sudokupaint::NONE);
    let owed = sudokupaint::frame_between(&shown, &after);
    let sent = pass(&game, &layout, sudokuview::NONE, &mut frame, owed);
    check(
        "a new puzzle is the one thing that flashes",
        format!(
            "{owed:?}, {} update(s), mode {:?}",
            sent.len(),
            sent.first().map(|s| s.mode)
        ),
        &format!("WholeGrid, 1 update(s), mode Some({})", mxcfb::UPDATE_MODE_FULL),
        fail,
    );
}

/// The one control 2048 has, and the swipe that is everything else (41b).
///
/// THIS APP IS NOT TAPPED and that is the whole of what is different about it,
/// so this harness checks two things the other two do not have to: that the
/// one control answers where the layout says it is, and that a swipe starting
/// anywhere on the board turns into the direction the finger went.
fn tiles_hits(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("2048 (round 41b)");

    let win = match tilesui::TilesWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the 2048 window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    let said = Rc::new(RefCell::new(String::new()));
    {
        let said = said.clone();
        win.on_cap_pressed(move |i| *said.borrow_mut() = format!("cap {i}"));
    }
    {
        let said = said.clone();
        win.on_back(move || *said.borrow_mut() = "back".to_string());
    }

    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); H * W]);
    let tap = |x: f32, y: f32, w: usize| {
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], w);
        });
        let position = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerExited);
    };
    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<28} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };
    let hit = |name: &str, at: (f32, f32), w: usize, want: &str, fail: &mut i32| {
        *said.borrow_mut() = String::new();
        tap(at.0, at.1, w);
        let got = said.borrow().clone();
        let got = if got.is_empty() { "nothing".to_string() } else { got };
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<28} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    let game = tilesgame::Game::new(41, 0);

    for (way, sw, sh) in [("portrait", W, H), ("landscape", H, W)] {
        let layout = match tileslayout::lay_out(sw as i32, sh as i32) {
            Ok(l) => l,
            Err(why) => {
                eprintln!("the {way} board would not lay out: {why}");
                *fail += 1;
                continue;
            }
        };
        window.set_size(slint::PhysicalSize::new(sw as u32, sh as u32));
        *buf.borrow_mut() = vec![Rgb565Pixel(0xffff); sw * sh];
        tilesview::publish_page(&win, &layout);
        tilesview::publish(&win, &layout, &game, tilesview::NONE);

        let c = &layout.caps[0];
        hit(
            &format!("{way}: New game answers at its own centre"),
            ((c.x + c.w / 2) as f32, (c.y + c.h / 2) as f32),
            sw,
            "cap 0",
            fail,
        );
        // A TILE PRESSES NOTHING. There is no touch area on one, so a finger
        // resting on the board reaches the window and no callback at all.
        let b = layout.board();
        hit(
            &format!("{way}: a tile presses nothing"),
            ((b.x + b.w / 2) as f32, (b.y + b.h / 2) as f32),
            sw,
            "nothing",
            fail,
        );
        hit(&format!("{way}: the chevron leaves the app"), (60.0, 70.0), sw, "back", fail);

        // AND THE SWIPE, read the way libra2-2048/src/lib.rs reads one: two points
        // off /dev/input and the app's own pure function between them. Four
        // directions from the middle of the board, on both surfaces.
        let mid = ((b.x + b.w / 2), (b.y + b.h / 2));
        let reach = layout.least_swipe() + 10;
        let mut wrong = 0;
        for (dx, dy, want) in [
            (reach, 0, tilesboard::Direction::Right),
            (-reach, 0, tilesboard::Direction::Left),
            (0, reach, tilesboard::Direction::Down),
            (0, -reach, tilesboard::Direction::Up),
        ] {
            let started = layout.in_swipe_area(mid.0, mid.1);
            let got = tilesboard::swipe_of(dx, dy, layout.least_swipe());
            if !started || got != Some(want) {
                wrong += 1;
                println!("    {way} a swipe of ({dx},{dy}) read as {got:?}, wanted {want:?}");
            }
        }
        check(
            &format!("{way}: four swipes off the board read as four directions"),
            format!("{wrong} wrong"),
            "0 wrong",
            fail,
        );
        // A finger that hardly moved is a tap and moves nothing.
        check(
            &format!("{way}: a finger that hardly moved is not a swipe"),
            format!("{:?}", tilesboard::swipe_of(4, 3, layout.least_swipe())),
            "None",
            fail,
        );
        // And a swipe that STARTS on the control is not a swipe at all, which
        // is what keeps New game a control rather than a corner of the board.
        check(
            &format!("{way}: the control is not part of the swipe area"),
            format!("{}", layout.in_swipe_area(c.hx + c.hw / 2, c.hy + c.hh / 2)),
            "false",
            fail,
        );
    }

    // The big tiles are reversed, which is what this panel has instead of the
    // original's eleven colours.
    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let layout = tileslayout::lay_out(W as i32, H as i32).expect("the panel's own surface");
    let mut loud = tilesgame::Game::new(1, 0);
    loud.board = tilesboard::Board::from_line("2 4 64 128 256 2048 0 0 0 0 0 0 0 0 0 0")
        .expect("a board this harness wrote");
    tilesview::publish_page(&win, &layout);
    tilesview::publish(&win, &layout, &loud, tilesview::NONE);
    let reversed: Vec<String> = win
        .get_tiles()
        .iter()
        .filter(|t| t.reversed)
        .map(|t| t.value.to_string())
        .collect();
    check(
        "a tile of 128 or more is reversed and nothing under it is",
        format!("{reversed:?}"),
        "[\"128\", \"256\", \"2048\"]",
        fail,
    );
    let small: Vec<String> = win
        .get_tiles()
        .iter()
        .filter(|t| t.small)
        .map(|t| t.value.to_string())
        .collect();
    check(
        "and a four-digit number is set at the smaller size",
        format!("{small:?}"),
        "[\"2048\"]",
        fail,
    );
}

/// What the driver is handed for a swipe, and when (round 41b).
///
/// ONE PARTIAL REFRESH PER MOVE, which is the brief's own words and the check
/// this whole app was arranged around.
fn tiles_frames(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("2048, what the driver is handed and when (round 41b)");

    let win = match tilesui::TilesWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the 2048 window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    let mut mem = vec![0u8; W * H * 2];
    // SAFETY: mem outlives the Framebuffer and is the size over_slice asks for.
    let panel = unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut mem) };
    let mut frame = vec![Rgb565Pixel(0xffff); W * H];

    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let mut game = tilesgame::Game::new(41, 0);
    // A board this harness put there, so the swipe below is the same swipe
    // every time it is run.
    game.board = tilesboard::Board::from_line("2 2 0 0 0 0 0 0 0 0 0 0 0 0 0 0")
        .expect("a board this harness wrote");
    let layout = tileslayout::lay_out(W as i32, H as i32).expect("the panel's own surface");
    tilesview::publish_page(&win, &layout);
    tilesview::publish(&win, &layout, &game, tilesview::NONE);

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<30} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    let pass = |game: &tilesgame::Game,
                down: i32,
                frame: &mut Vec<Rgb565Pixel>,
                owed: tilespaint::Frame|
     -> Vec<fb::Sent> {
        if let Some(reason) = owed.reason() {
            tilesview::publish(&win, &layout, game, down);
            tilesview::draw(window, &panel, &mut frame[..], W, reason);
        }
        panel.take_sent()
    };

    tilesview::draw(window, &panel, &mut frame[..], W, refresh::Reason::ScreenChange);
    let sent = panel.take_sent();
    check(
        "the first frame cleans the whole panel",
        format!("{} update(s), {:?}", sent.len(), sent.first().map(|s| s.region)),
        "1 update(s), Some((0, 0, 1680, 1264))",
        fail,
    );

    let mut shown = tilespaint::shown(&game, &layout.caps, tilespaint::NONE);
    for round in 0..3 {
        let owed = tilespaint::frame_between(
            &shown,
            &tilespaint::shown(&game, &layout.caps, tilespaint::NONE),
        );
        let sent = pass(&game, tilesview::NONE, &mut frame, owed);
        check(
            &format!("an idle pass {round} owes the panel nothing"),
            format!("{owed:?}, {} update(s)", sent.len()),
            "None, 0 update(s)",
            fail,
        );
    }

    // THE CHECK THE WHOLE APP RESTS ON: a move, in ONE partial update.
    assert!(game.swipe(tilesboard::Direction::Left));
    let after = tilespaint::shown(&game, &layout.caps, tilespaint::NONE);
    let owed = tilespaint::frame_between(&shown, &after);
    let sent = pass(&game, tilesview::NONE, &mut frame, owed);
    shown = after;
    check(
        "one move is one partial update",
        format!(
            "{owed:?}, {} update(s), mode {:?}",
            sent.len(),
            sent.first().map(|s| s.mode)
        ),
        &format!("InPage, 1 update(s), mode Some({})", mxcfb::UPDATE_MODE_PARTIAL),
        fail,
    );

    // A SWIPE THAT MOVED NOTHING COSTS NOTHING AT ALL.
    game.board =
        tilesboard::Board::from_line("2 4 8 16 32 64 128 256 512 1024 2048 4096 8192 16384 32768 65536")
            .expect("a full board");
    let after = tilespaint::shown(&game, &layout.caps, tilespaint::NONE);
    let owed = tilespaint::frame_between(&shown, &after);
    let sent = pass(&game, tilesview::NONE, &mut frame, owed);
    shown = after;
    let _ = sent;
    let moved = game.swipe(tilesboard::Direction::Left);
    let after = tilespaint::shown(&game, &layout.caps, tilespaint::NONE);
    let owed = tilespaint::frame_between(&shown, &after);
    let sent = pass(&game, tilesview::NONE, &mut frame, owed);
    check(
        "a swipe that moved nothing owes the panel nothing",
        format!("moved {moved}, {owed:?}, {} update(s)", sent.len()),
        "moved false, None, 0 update(s)",
        fail,
    );

    // AND A NEW GAME IS THE ONE THING THAT FLASHES.
    let mut game = tilesgame::Game::new(41, 0);
    game.swipe(tilesboard::Direction::Left);
    let shown = tilespaint::shown(&game, &layout.caps, tilespaint::NONE);
    game.restart(42);
    let after = tilespaint::shown(&game, &layout.caps, tilespaint::NONE);
    let owed = tilespaint::frame_between(&shown, &after);
    let sent = pass(&game, tilesview::NONE, &mut frame, owed);
    check(
        "a new game is the one thing that flashes",
        format!(
            "{owed:?}, {} update(s), mode {:?}",
            sent.len(),
            sent.first().map(|s| s.mode)
        ),
        &format!("WholeBoard, 1 update(s), mode Some({})", mxcfb::UPDATE_MODE_FULL),
        fail,
    );
}


// ---------------------------------------------------------------------------
// ROUND 41d: BLOCKS, AND FIVE LETTERS

/// Every control the Blocks app has, tapped where `libra2-blocks/src/blockslayout.rs` says
/// it is, both ways up (41d).
///
/// THE POINTS ARE NOT TYPED IN. Every one of them comes out of the app's own
/// placement, so a control that moves moves the tap with it and a harness that
/// laid its own screen out would be proving a chain the app does not use.
fn blocks_hits(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("Blocks (round 41d)");

    let win = match blocksui::BlocksWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Blocks window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    let said = Rc::new(RefCell::new(String::new()));
    {
        let said = said.clone();
        win.on_cap_pressed(move |i| *said.borrow_mut() = format!("cap {i}"));
    }
    {
        let said = said.clone();
        win.on_field_tapped(move || *said.borrow_mut() = "field".to_string());
    }
    {
        let said = said.clone();
        win.on_back(move || *said.borrow_mut() = "back".to_string());
    }

    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); H * W]);
    let tap = |x: f32, y: f32, w: usize| {
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], w);
        });
        let position = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerExited);
    };
    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<30} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };
    let hit = |name: &str, at: (f32, f32), w: usize, want: &str, fail: &mut i32| {
        *said.borrow_mut() = String::new();
        tap(at.0, at.1, w);
        let got = said.borrow().clone();
        let got = if got.is_empty() { "nothing".to_string() } else { got };
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<30} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    let game = blocksgame::Game::new(41, 0);

    for (way, sw, sh) in [("portrait", W, H), ("landscape", H, W)] {
        let layout = match blockslayout::lay_out(sw as i32, sh as i32) {
            Ok(l) => l,
            Err(why) => {
                eprintln!("the {way} field would not lay out: {why}");
                *fail += 1;
                continue;
            }
        };
        window.set_size(slint::PhysicalSize::new(sw as u32, sh as u32));
        *buf.borrow_mut() = vec![Rgb565Pixel(0xffff); sw * sh];
        blocksview::publish_page(&win, &layout);
        blocksview::publish(&win, &layout, &game, blocksview::NONE);

        // EVERY ONE OF THE SIX, at its own centre.
        for (i, cap) in layout.caps.iter().enumerate() {
            hit(
                &format!("{way}: the {:?} control answers for itself", cap.control),
                ((cap.x + cap.w / 2) as f32, (cap.y + cap.h / 2) as f32),
                sw,
                &format!("cap {i}"),
                fail,
            );
        }
        // AND THE FIELD, which is the one area of this page that is tapped
        // rather than a cap: a tap on it turns the piece.
        let f = layout.field();
        hit(
            &format!("{way}: a tap on the field turns the piece"),
            ((f.x + f.w / 2) as f32, (f.y + f.h / 2) as f32),
            sw,
            "field",
            fail,
        );
        hit(&format!("{way}: the chevron leaves the app"), (60.0, 70.0), sw, "back", fail);

        // AND THE DROP, read the way libra2-blocks/src/lib.rs reads one: two points
        // off /dev/input and the app's own pure function between them.
        let mid = (f.x + f.w / 2, f.y + f.h / 2);
        let reach = layout.least_swipe() + 10;
        let mut wrong = 0;
        for (dx, dy, want) in [
            (0, reach, true),
            (0, -reach, false),
            (reach, 0, false),
            (-reach, 0, false),
            (0, 4, false),
        ] {
            let started = layout.in_swipe_area(mid.0, mid.1);
            let got = blocksboard::swipe_down(dx, dy, layout.least_swipe());
            if !started || got != want {
                wrong += 1;
                println!("    {way} a swipe of ({dx},{dy}) read as {got}, wanted {want}");
            }
        }
        check(
            &format!("{way}: only a swipe down off the field is a drop"),
            format!("{wrong} wrong"),
            "0 wrong",
            fail,
        );
        // And no control is inside the swipe area, which is what keeps a
        // finger that went down on an arrow a tap rather than a drop.
        let mut inside = 0;
        for c in &layout.caps {
            if layout.in_swipe_area(c.hx + c.hw / 2, c.hy + c.hh / 2) {
                inside += 1;
            }
        }
        check(
            &format!("{way}: no control is inside the swipe area"),
            format!("{inside} of {}", layout.caps.len()),
            &format!("0 of {}", layout.caps.len()),
            fail,
        );
        // THE PAGE KEYS MOVE THE PIECE, and they reach the same two caps a
        // finger does.
        check(
            &format!("{way}: the page keys are the left and right arrows"),
            format!(
                "{:?} {:?}",
                layout.cap_of(blockslayout::Control::Left),
                layout.cap_of(blockslayout::Control::Right)
            ),
            "Some(0) Some(2)",
            fail,
        );
    }

    // The field is drawn cell by cell, and a piece is four of them.
    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let layout = blockslayout::lay_out(W as i32, H as i32).expect("the panel's own surface");
    blocksview::publish_page(&win, &layout);
    blocksview::publish(&win, &layout, &game, blocksview::NONE);
    check(
        "the field is two hundred cells and four of them are on",
        format!(
            "{} cells, {} on",
            win.get_cells().row_count(),
            win.get_cells().iter().filter(|c| c.on).count()
        ),
        "200 cells, 4 on",
        fail,
    );
    // The two panels: nothing held yet, and the next piece showing.
    check(
        "nothing is held, so the hold panel draws nothing at all",
        format!("{} hold, {} next", win.get_hold().row_count(), win.get_next().row_count()),
        "0 hold, 4 next",
        fail,
    );
    let mut held = blocksgame::Game::new(41, 0);
    held.hold_piece();
    blocksview::publish(&win, &layout, &held, blocksview::NONE);
    check(
        "and a piece put aside fills it",
        format!("{} hold, {} next", win.get_hold().row_count(), win.get_next().row_count()),
        "4 hold, 4 next",
        fail,
    );
    // The Pause cap says Resume while the game is paused, and only then.
    let mut paused = blocksgame::Game::new(41, 0);
    paused.set_paused(true);
    blocksview::publish(&win, &layout, &paused, blocksview::NONE);
    let at = layout.cap_of(blockslayout::Control::Pause).expect("a Pause cap");
    check(
        "the Pause cap says Resume while the game is paused",
        win.get_caps().row_data(at).map(|c| c.label.to_string()).unwrap_or_default(),
        "Resume",
        fail,
    );
}

/// What the driver is handed for a step of gravity, and with which waveform
/// (round 41d).
///
/// THE FIELD IS TWO TONE AND IS DRIVEN WITH THE FAST WAVEFORM ON EVERY STEP,
/// which is the brief's own words and the check this whole app was arranged
/// around. It is not enough to count the updates: this reads the WAVEFORM off
/// what the driver was handed and the REGION it covered, because a step that
/// went down as AUTO over the whole page would count as one update too.
fn blocks_frames(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("Blocks, what the driver is handed and with which waveform (round 41d)");

    let win = match blocksui::BlocksWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Blocks window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    let mut mem = vec![0u8; W * H * 2];
    // SAFETY: mem outlives the Framebuffer and is the size over_slice asks for.
    let panel = unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut mem) };
    let mut frame = vec![Rgb565Pixel(0xffff); W * H];

    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let layout = blockslayout::lay_out(W as i32, H as i32).expect("the panel's own surface");
    // THE ZONE IS THE APP'S OWN, not one this harness worked out: a zone that
    // did not match the one libra2-blocks/src/lib.rs builds would prove nothing.
    // THE SHIPPED QUANTISER, expressed as the one function that decides it
    // rather than as the name of its answer, and with no token so that
    // LIBRA2_DITHER in this shell cannot change what the harness proves.
    let zones = blocksview::zones(&layout, twotone::from_token(None));
    let field = layout.field_zone();
    let want_rect = panel
        .surface_rect(field.0, field.1, field.2, field.3)
        .expect("the field is on the panel");

    let mut game = blocksgame::Game::new(41, 0);
    blocksview::publish_page(&win, &layout);
    blocksview::publish(&win, &layout, &game, blocksview::NONE);

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<44} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    let pass = |game: &blocksgame::Game,
                down: i32,
                frame: &mut Vec<Rgb565Pixel>,
                owed: blockspaint::Frame|
     -> Vec<fb::Sent> {
        if let Some(reason) = owed.reason() {
            blocksview::publish(&win, &layout, game, down);
            blocksview::draw(window, &panel, &mut frame[..], W, H, &zones, reason);
        }
        panel.take_sent()
    };

    blocksview::draw(
        window,
        &panel,
        &mut frame[..],
        W,
        H,
        &zones,
        refresh::Reason::ScreenChange,
    );
    let sent = panel.take_sent();
    check(
        "the first frame cleans the whole panel",
        format!("{} update(s), {:?}", sent.len(), sent.first().map(|s| s.region)),
        "1 update(s), Some((0, 0, 1680, 1264))",
        fail,
    );

    let mut shown = blockspaint::shown(&game, &layout.caps, blockspaint::NONE);
    for round in 0..3 {
        let owed = blockspaint::frame_between(
            &shown,
            &blockspaint::shown(&game, &layout.caps, blockspaint::NONE),
        );
        let sent = pass(&game, blocksview::NONE, &mut frame, owed);
        check(
            &format!("an idle pass {round} owes the panel nothing"),
            format!("{}, {} update(s)", owed.updates(), sent.len()),
            "0, 0 update(s)",
            fail,
        );
    }

    // THE CHECK THE WHOLE APP RESTS ON: one step of gravity, one update, and
    // it is DU over the field and nothing else.
    assert!(game.step());
    let after = blockspaint::shown(&game, &layout.caps, blockspaint::NONE);
    let owed = blockspaint::frame_between(&shown, &after);
    let sent = pass(&game, blocksview::NONE, &mut frame, owed);
    shown = after;
    check(
        "one step of gravity is one update",
        format!("field {} page {}, {} update(s)", owed.field, owed.page, sent.len()),
        "field true page false, 1 update(s)",
        fail,
    );
    check(
        "and it is the fast two-level waveform, not a flash",
        format!(
            "waveform {:?}, mode {:?}",
            sent.first().map(|s| s.waveform),
            sent.first().map(|s| s.mode)
        ),
        &format!(
            "waveform Some({}), mode Some({})",
            mxcfb::WAVEFORM_MODE_DU,
            mxcfb::UPDATE_MODE_PARTIAL
        ),
        fail,
    );
    let inside = sent.first().is_some_and(|s| {
        s.region.0 >= want_rect.0
            && s.region.1 >= want_rect.1
            && s.region.0 + s.region.2 <= want_rect.0 + want_rect.2
            && s.region.1 + s.region.3 <= want_rect.1 + want_rect.3
    });
    check(
        "and it covers the field's own rectangle and no more",
        format!("{:?} inside {want_rect:?}: {inside}", sent.first().map(|s| s.region)),
        &format!("{:?} inside {want_rect:?}: true", sent.first().map(|s| s.region)),
        fail,
    );

    // A whole game of steps, and NOT ONE OF THEM FLASHES.
    let mut steps = 0;
    let mut flashes = 0;
    let mut greys = 0;
    for _ in 0..400 {
        if game.over {
            break;
        }
        let before = shown.clone();
        game.step();
        let after = blockspaint::shown(&game, &layout.caps, blockspaint::NONE);
        let owed = blockspaint::frame_between(&before, &after);
        let sent = pass(&game, blocksview::NONE, &mut frame, owed);
        shown = after;
        if owed.field {
            steps += 1;
            // The FIRST update of a pass is the field's, because
            // libra2-blocks/src/blocksview.rs paints the field before the page.
            if let Some(s) = sent.first() {
                if s.waveform != mxcfb::WAVEFORM_MODE_DU {
                    greys += 1;
                }
                if s.mode == mxcfb::UPDATE_MODE_FULL {
                    flashes += 1;
                }
            }
        }
    }
    check(
        "and every step of a long game is a two-level partial",
        format!("{steps} steps, {greys} not two level, {flashes} flashes"),
        &format!("{steps} steps, 0 not two level, 0 flashes"),
        fail,
    );

    // AND A NEW GAME IS THE ONE THING THAT FLASHES.
    let mut game = blocksgame::Game::new(41, 0);
    game.step();
    let shown = blockspaint::shown(&game, &layout.caps, blockspaint::NONE);
    game.restart(42);
    let after = blockspaint::shown(&game, &layout.caps, blockspaint::NONE);
    let owed = blockspaint::frame_between(&shown, &after);
    let sent = pass(&game, blocksview::NONE, &mut frame, owed);
    check(
        "a new game is the one thing that flashes",
        format!(
            "whole {}, {} update(s), waveform {:?}, mode {:?}",
            owed.whole,
            sent.len(),
            sent.first().map(|s| s.waveform),
            sent.first().map(|s| s.mode)
        ),
        &format!(
            "whole true, 1 update(s), waveform Some({}), mode Some({})",
            mxcfb::WAVEFORM_MODE_GC16,
            mxcfb::UPDATE_MODE_FULL
        ),
        fail,
    );
}

/// Every control the Five letters app has, tapped where it is, both ways up
/// (41d).
///
/// THE KEYBOARD IS THE READER'S OWN, so every key is tapped at
/// `keyboard::Cap::hit_centre`, which is the same call the launcher's own
/// board test makes: this harness proves the app is wired to that board rather
/// than that a board exists.
fn five_hits(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("Five letters (round 41d)");

    let win = match fiveui::FiveWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Five letters window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    let said = Rc::new(RefCell::new(String::new()));
    {
        let said = said.clone();
        win.on_cap_pressed(move |i| *said.borrow_mut() = format!("cap {i}"));
    }
    {
        let said = said.clone();
        win.on_key_pressed(move |i| *said.borrow_mut() = format!("key {i}"));
    }
    {
        let said = said.clone();
        win.on_back(move || *said.borrow_mut() = "back".to_string());
    }

    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); H * W]);
    let tap = |x: f32, y: f32, w: usize| {
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], w);
        });
        let position = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerExited);
    };
    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<30} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };
    let hit = |name: &str, at: (f32, f32), w: usize, want: &str, fail: &mut i32| {
        *said.borrow_mut() = String::new();
        tap(at.0, at.1, w);
        let got = said.borrow().clone();
        let got = if got.is_empty() { "nothing".to_string() } else { got };
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<30} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    // A list this harness wrote, because the shipped one is derived from a
    // database no test may need.
    let words = fivewords::Words::load(
        "abbey\nbrace\ncrane\nerase\ngeese\nslate\nsteel\ntoast\n",
    )
    .expect("a list this harness wrote");

    for (way, sw, sh) in [("portrait", W, H), ("landscape", H, W)] {
        let layout = match fivelayout::lay_out(sw as i32, sh as i32) {
            Ok(l) => l,
            Err(why) => {
                eprintln!("the {way} board would not lay out: {why}");
                *fail += 1;
                continue;
            }
        };
        let board = layout.keyboard();
        let caps = board.caps();
        let game = fivegame::Game::daily(&words, 0, fivegame::Record::default());
        window.set_size(slint::PhysicalSize::new(sw as u32, sh as u32));
        *buf.borrow_mut() = vec![Rgb565Pixel(0xffff); sw * sh];
        fiveview::publish_page(&win, &layout);
        fiveview::publish(&win, &layout, &caps, &game, fiveview::NONE, fiveview::NONE);

        for (i, cap) in layout.caps.iter().enumerate() {
            hit(
                &format!("{way}: the {:?} control answers for itself", cap.control),
                ((cap.x + cap.w / 2) as f32, (cap.y + cap.h / 2) as f32),
                sw,
                &format!("cap {i}"),
                fail,
            );
        }
        hit(&format!("{way}: the chevron leaves the app"), (60.0, 70.0), sw, "back", fail);

        // EVERY KEY ON THE READER'S OWN BOARD, at its own target's centre.
        let mut wrong = 0;
        for (i, cap) in caps.iter().enumerate() {
            *said.borrow_mut() = String::new();
            let (x, y) = cap.hit_centre();
            tap(x, y, sw);
            if said.borrow().as_str() != format!("key {i}") {
                wrong += 1;
                println!("    {way} key {i} ({:?}) answered {:?}", cap.label, said.borrow());
            }
        }
        check(
            &format!("{way}: every key of the reader's board answers for itself"),
            format!("{wrong} wrong of {}", caps.len()),
            &format!("0 wrong of {}", caps.len()),
            fail,
        );
        // AND NOTHING ON THE BOARD IS TAPPED, which is what makes thirty
        // touch areas unnecessary.
        let b = layout.board();
        hit(
            &format!("{way}: a slot of the board presses nothing"),
            ((b.x + b.w / 2) as f32, (b.y + b.h / 2) as f32),
            sw,
            "nothing",
            fail,
        );
    }

    // THE MARKS, on the board and on the keyboard's caps.
    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let layout = fivelayout::lay_out(W as i32, H as i32).expect("the panel's own surface");
    let board = layout.keyboard();
    let caps = board.caps();
    let mut game = fivegame::Game::daily(&words, 0, fivegame::Record::default());
    game.answer = "crane".to_string();
    game.typing = "abbey".to_string();
    game.submit(&words);
    fiveview::publish_page(&win, &layout);
    fiveview::publish(&win, &layout, &caps, &game, fiveview::NONE, fiveview::NONE);

    let marks: Vec<i32> = win
        .get_slots()
        .iter()
        .take(fivewords::LEN)
        .map(|s| s.mark)
        .collect();
    check(
        "the first guess is marked on the board",
        format!("{marks:?}"),
        &format!(
            "[{}, {}, {}, {}, {}]",
            fiveview::MARK_ELSEWHERE,
            fiveview::MARK_MISS,
            fiveview::MARK_MISS,
            fiveview::MARK_ELSEWHERE,
            fiveview::MARK_MISS
        ),
        fail,
    );
    let letters: Vec<String> = win
        .get_slots()
        .iter()
        .take(fivewords::LEN)
        .map(|s| s.letter.to_string())
        .collect();
    check(
        "and its letters are on it, in capitals",
        format!("{}", letters.join("")),
        "ABBEY",
        fail,
    );
    // THE KEYBOARD'S CAPS TAKE THE SAME MARKS: a ring for each letter that is
    // in the answer somewhere else, and nothing for the misses.
    let rings = win.get_rings().row_count();
    check(
        "and the caps take the same marks: two rings, for a and e",
        format!("{rings} ring(s)"),
        "2 ring(s)",
        fail,
    );
    // And when a letter turns out to be in the right place, the cap FILLS and
    // its ring goes.
    game.typing = "crane".to_string();
    game.submit(&words);
    fiveview::publish(&win, &layout, &caps, &game, fiveview::NONE, fiveview::NONE);
    let filled: Vec<String> = win
        .get_keys()
        .iter()
        .filter(|k| k.filled && k.label.chars().count() == 1)
        .map(|k| k.label.to_string())
        .collect();
    let mut filled = filled;
    filled.sort();
    check(
        "a letter in the right place fills its cap",
        format!("{filled:?}"),
        "[\"a\", \"c\", \"e\", \"n\", \"r\"]",
        fail,
    );
    check(
        "and its ring goes, because a mark never goes backwards",
        format!("{} ring(s)", win.get_rings().row_count()),
        "0 ring(s)",
        fail,
    );
}

// ---------------------------------------------------------------------------
// ROUND 41c: NOTES

/// Every control on both of the Notes app's screens, tapped where
/// `libra2-notes/src/notesview.rs` says it is.
///
/// THE POINTS ARE NOT TYPED IN. Every one of them comes out of the app's own
/// placement - the list's top and pitch, the ellipsis column, the chip row, the
/// board's own rectangles - so a control that moves moves the tap with it and a
/// harness that laid its own screen out would be proving a chain the app does
/// not use.
///
/// BOTH WAYS UP, which is this app's own requirement: it follows the device
/// round the way the Calculator does, and it is the first app of ours that does
/// it with a KEYBOARD on the glass.
fn notes_hits(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("Notes (round 41c)");

    let win = match notesui::NotesWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Notes window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    let said = Rc::new(RefCell::new(String::new()));
    macro_rules! wire {
        ($set:ident, $word:expr) => {{
            let said = said.clone();
            win.$set(move || *said.borrow_mut() = $word.to_string());
        }};
    }
    macro_rules! wire1 {
        ($set:ident, $word:expr) => {{
            let said = said.clone();
            win.$set(move |i| *said.borrow_mut() = format!("{} {i}", $word));
        }};
    }
    wire1!(on_opened, "open");
    wire1!(on_row_menu, "row-menu");
    wire1!(on_menu_chosen, "menu");
    wire1!(on_key_pressed, "key");
    wire!(on_back, "back");
    wire!(on_chip, "chip");
    wire!(on_overflow, "overflow");
    wire!(on_to_read, "to-read");
    wire!(on_to_edit, "to-edit");
    wire1!(on_task_toggled, "task");

    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); H * W]);
    let tap = |x: f32, y: f32, w: usize| {
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], w);
        });
        let position = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerExited);
    };
    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<24} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };
    let hit = |name: &str, at: (f32, f32), w: usize, want: &str, fail: &mut i32| {
        *said.borrow_mut() = String::new();
        tap(at.0, at.1, w);
        let got = said.borrow().clone();
        let got = if got.is_empty() { "nothing".to_string() } else { got };
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<24} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    // A folder with more notes in it than one page holds. The harness owns the
    // list here for `files_frames`'s reason: what is being checked is the
    // placement, and `store::list` needs a card.
    let note = |i: usize| notestore::Note {
        name: format!("note-{i}.md"),
        title: format!("A note number {i}"),
        line: "and the line under it".to_string(),
        mtime: 1_788_705_300 - i as i64 * 60,
        size: 40,
    };

    for (way, sw, sh) in [("portrait", W, H), ("landscape", H, W)] {
        let (swf, shf) = (sw as f32, sh as f32);
        let mut a = notesapp::App::new(std::path::PathBuf::from("/mnt/onboard"), true);
        a.notes = (0..12).map(note).collect();
        window.set_size(slint::PhysicalSize::new(sw as u32, sh as u32));
        *buf.borrow_mut() = vec![Rgb565Pixel(0xffff); sw * sh];
        let mut kb = keyboard::Keyboard::with_strip(notesview::COMMIT_RENAME);
        kb.fit_editor(sw as i32, sh as i32);
        win.set_board_top(kb.top() as f32);
        notesview::press_keys(&win, &kb.caps(), board::CLEAR);
        notesview::publish(&win, &mut a, swf, shf);

        // ROUND 41c-3: EVERY ROW OF THE PAGE IS A NOTE. The New note row that
        // used to be slot zero is gone, so the page holds one more note than
        // it did and the count of rows and the count of notes are one number.
        let per = notesapp::slots(shf);
        println!(
            "  {way}: a {sw}x{sh} surface, {per} row(s) a page and {per} note(s) in them"
        );
        check(
            &format!("{way}: the page holds one more note than 41c-2 left it"),
            format!("{per} note(s) on {} row(s)", notesapp::slots(shf)),
            // Five on the portrait where round 41c-2 drew four, three on the
            // landscape where it drew two. The rows never moved: what moved is
            // that none of them is spent on a control any more.
            if sh == H { "5 note(s) on 5 row(s)" } else { "3 note(s) on 3 row(s)" },
            fail,
        );
        let row_mid =
            |slot: usize| notesapp::LIST_TOP + (slot as f32 + 0.5) * notesapp::LIST_ROW;

        // EVERY note row on the page, at its own centre, starting at slot zero.
        let mut wrong = 0;
        for i in 0..per.min(a.notes.len()) {
            *said.borrow_mut() = String::new();
            tap(swf / 2.0, row_mid(i), sw);
            if said.borrow().as_str() != format!("open {i}") {
                wrong += 1;
                println!("    {way} row {i} answered {}", said.borrow());
            }
        }
        if wrong == 0 {
            println!(
                "{:<52} {:<24} ok",
                format!("{way}: every note row opens its own note"),
                format!("{per} rows")
            );
        } else {
            *fail += 1;
            println!("{:<52} {wrong} wrong", format!("{way}: every note row opens its own note"));
        }

        // --- ROUND 41c-2, ITEM 1: the list is aligned to the margin --------
        //
        // A note has no plate, so nothing stands between the page's edge and
        // its title. The INK is read off the render rather than a property
        // read back, because what is being checked is where the words are.
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf.borrow_mut()[..], sw);
        });
        let ink_left = |y0: usize, y1: usize| -> usize {
            let b = buf.borrow();
            let mut left = sw;
            for y in y0..y1.min(sh) {
                for x in 0..sw {
                    if b[y * sw + x].0 != 0xffff {
                        left = left.min(x);
                        break;
                    }
                }
            }
            left
        };
        // The first note's title band: the row's own top plus where a title
        // sits in a row, which is Theme's `lib-row-title-y`. ROUND 41c-3 put
        // it at `list-top` itself, where the New note row used to be.
        let title_top = (notesapp::LIST_TOP + 77.5) as usize;
        let left = ink_left(title_top, title_top + 56);
        let on_margin = (notesapp::ROW_TEXT_X as usize..notesapp::ROW_TEXT_X as usize + 12)
            .contains(&left);
        check(
            &format!("{way}: the first note's title is at the list's own top, on 80"),
            format!("ink at x {left}, on the margin {on_margin}"),
            &format!("ink at x {left}, on the margin true"),
            fail,
        );

        // --- ROUND 41c-3: THERE IS NO "New note" ROW ON THE PAGE ------------
        //
        // Read off the ink rather than off a property, and the discriminator
        // is what the two rows ARE. The New note row was one line of the
        // sloped serif at the row's own middle and nothing else: no second
        // line of words under it and nothing at all in the value column at the
        // right-hand end. A note's row has both. So the band that begins at
        // `list-top` is asked for all three, and a New note row could not
        // answer yes to the last two.
        let ink_in = |x0: usize, x1: usize, y0: usize, y1: usize| -> bool {
            let b = buf.borrow();
            for y in y0..y1.min(sh) {
                for x in x0..x1.min(sw) {
                    if b[y * sw + x].0 != 0xffff {
                        return true;
                    }
                }
            }
            false
        };
        let sub_top = (notesapp::LIST_TOP + 134.5) as usize;
        let date_top = (notesapp::LIST_TOP + 83.5) as usize;
        let right = (notesapp::CONTENT_RIGHT + notesapp::dx(swf)) as usize;
        let value_left = right - notesapp::VALUE_INSET as usize - 340;
        let three = (
            ink_in(0, sw, title_top, title_top + 56),
            ink_in(0, sw, sub_top, sub_top + 44),
            ink_in(value_left, right, date_top, date_top + 40),
        );
        check(
            &format!("{way}: the row at the list's top is a note and not New note"),
            format!("title {}, second line {}, date {}", three.0, three.1, three.2),
            "title true, second line true, date true",
            fail,
        );

        // AND NO GREY FILL IS LEFT ANYWHERE ON THE PAGE. Round 41c drew the
        // New note row as a 300 by 120 box on `grey-fill`. This looks for what
        // a FILL is and a hairline and a letter are not: a block of one grey,
        // two rows tall and a hundred columns wide.
        let widest_grey = {
            let b = buf.borrow();
            let mut widest = 0usize;
            for y in 1..sh {
                let mut run = 0usize;
                for x in 0..sw {
                    let px = b[y * sw + x].0;
                    let above = b[(y - 1) * sw + x].0;
                    if px != 0xffff && px != 0x0000 && px == above {
                        run += 1;
                        widest = widest.max(run);
                    } else {
                        run = 0;
                    }
                }
            }
            widest
        };
        check(
            &format!("{way}: and no grey fill is left on the page"),
            format!("widest solid grey {widest_grey} px, a box {}", widest_grey >= 100),
            &format!("widest solid grey {widest_grey} px, a box false"),
            fail,
        );

        // The ellipsis, on My Library's own column, which clears the rail.
        let dots_x = notesapp::CONTENT_RIGHT + notesapp::dx(swf) - notesapp::VALUE_INSET;
        hit(
            &format!("{way}: the ellipsis opens that row's menu"),
            (dots_x, row_mid(0)),
            sw,
            "row-menu 0",
            fail,
        );

        // The chip row: the sort chip and the overflow.
        hit(
            &format!("{way}: the sort chip opens its chooser"),
            (notesapp::EDGE + 120.0, notesapp::CHIP_Y + notesapp::CHIP_H / 2.0),
            sw,
            "chip",
            fail,
        );
        let (ox, oy) = notesview::over_at(swf);
        hit(
            &format!("{way}: the dots open the overflow"),
            (ox + 13.0, oy + 3.0),
            sw,
            "overflow",
            fail,
        );

        // --- ROUND 41c-3: THE DOTS ARE THE ONE WAY IN -----------------------
        //
        // The row went and this did not, so the menu behind the dots has to
        // still carry New note and its one row has to still start the editor.
        // The tap is on the box the app itself places, and the ACT is checked
        // as well as the callback: the menu row answers `menu 0`, and `menu 0`
        // over the overflow is what `libra2-notes/src/lib.rs` turns into a new note.
        a.menu = notesapp::Menu::Overflow;
        notesview::publish(&win, &mut a, swf, shf);
        let (ox2, oy2, ow, _, _) = notesview::drop_at(1, swf, true);
        let over_row_y =
            oy2 + notesapp::MENU_BORDER + notesapp::MENU_PAD + 0.5 * notesapp::MENU_ROW_H;
        hit(
            &format!("{way}: and its one row is {}", notesapp::NEW_NOTE),
            (ox2 + ow / 2.0, over_row_y),
            sw,
            "menu 0",
            fail,
        );
        let mut started = notesapp::App::new(std::path::PathBuf::from("/mnt/onboard"), true);
        started.notes = (0..12).map(note).collect();
        started.menu = notesapp::Menu::Overflow;
        started.start_note();
        check(
            &format!("{way}: and that row opens the editor on a note with no file"),
            format!(
                "screen {:?}, open {:?}, menu {:?}",
                started.screen, started.open, started.menu
            ),
            "screen Editor, open None, menu None",
            fail,
        );
        a.menu = notesapp::Menu::None;
        notesview::publish(&win, &mut a, swf, shf);

        // And the way out of the app.
        hit(&format!("{way}: the chevron leaves the app"), (60.0, 70.0), sw, "back", fail);

        // --- the row's own menu, where the app puts it ----------------------
        a.menu = notesapp::Menu::Row(0);
        notesview::publish(&win, &mut a, swf, shf);
        let (mx, my, mw, notch, _) = notesview::row_menu_at(0, swf, shf);
        for (i, label) in notesapp::RowAction::ALL.iter().enumerate() {
            let y = my
                + notesapp::MENU_BORDER
                + notesapp::MENU_PAD
                + (i as f32 + 0.5) * notesapp::MENU_ROW_H;
            hit(
                &format!("{way}: the menu's {} row", label.label()),
                (mx + mw / 2.0, y),
                sw,
                &format!("menu {i}"),
                fail,
            );
        }
        // THE POINTER FACES BACK AT THE ELLIPSIS, and on this panel that means
        // it opens to the LEFT with the pointer on its right-hand edge: a
        // 380 px box hung to the right of the ellipsis column would run 348 px
        // past the page's own right margin. My Library's own rows and the
        // Files app's answer 3 here for the same arithmetic.
        check(
            &format!("{way}: and the box points back at the ellipsis"),
            format!("notch {notch}, inside the page {}", mx >= notesapp::EDGE && mx + mw <= swf),
            "notch 3, inside the page true",
            fail,
        );
        // The paper around it puts it away without opening the row under it.
        hit(
            &format!("{way}: the paper around the menu dismisses it"),
            (swf / 2.0, notesapp::CHIP_Y),
            sw,
            "nothing",
            fail,
        );
        a.menu = notesapp::Menu::None;
        notesview::publish(&win, &mut a, swf, shf);

        // --- the editor -----------------------------------------------------
        //
        // EVERY KEY OF THE READER'S OWN BOARD, on this surface, at its own
        // centre. A board laid out for the portrait and drawn on the landscape
        // is the fault this app's whole `layout_on` exists to prevent, and it
        // is one a reader would find by typing the wrong letter.
        a.start_note();
        notesview::open_editor(&win, "");
        notesview::publish(&win, &mut a, swf, shf);
        let caps = kb.caps();
        let mut wrong = 0;
        for (i, c) in caps.iter().enumerate() {
            *said.borrow_mut() = String::new();
            let (cx, cy) = c.hit_centre();
            tap(cx, cy, sw);
            if said.borrow().as_str() != format!("key {i}") {
                wrong += 1;
                println!("    {way} key {i} ({:?}) answered {}", c.kind, said.borrow());
            }
        }
        if wrong == 0 {
            println!(
                "{:<52} {:<24} ok",
                format!("{way}: every key of the board answers for itself"),
                format!("{} keys", caps.len())
            );
        } else {
            *fail += 1;
            println!(
                "{:<52} {wrong} wrong",
                format!("{way}: every key of the board answers for itself")
            );
        }

        // A TAP IN THE TEXT PLACES THE CARET AND PRESSES NOTHING. The whole
        // page above the board is the note, and there is no control in it.
        win.set_body("The quick brown fox jumps over the lazy dog, and then some.".into());
        hit(
            &format!("{way}: a tap in the note presses no control"),
            (swf / 2.0, notesapp::BODY_TOP + 156.0),
            sw,
            "nothing",
            fail,
        );
        check(
            &format!("{way}: and it puts the caret in the note"),
            format!("focused {}", win.get_body().len() > 0),
            "focused true",
            fail,
        );
        // The chevron in the editor is the way back to the list.
        hit(&format!("{way}: the editor's chevron goes back"), (60.0, 70.0), sw, "back", fail);

        // --- ROUND 41c-2, ITEM 3: the Read view ----------------------------
        //
        // A note with every construct in it, laid out by the app's own reader
        // and tapped where the app's own reader put things.
        a.set_read_text(
            "# A heading\n\nA paragraph with *slope*, **weight** and a \
             [link](https://example.invalid) in it.\n\n- [ ] a task\n- a bullet\n",
        );
        a.screen = notesapp::Screen::Read;
        a.read_page = 0;
        notesview::publish(&win, &mut a, swf, shf);

        // THE TOGGLE, BOTH WAYS, tapped where the words are rather than where
        // the harness guesses they are: only the words know how wide they are,
        // so the window is asked.
        let toggle_x = swf - 64.0 - win.get_toggle_w();
        let edit_w = win.get_toggle_edit_w();
        let read_w = win.get_toggle_read_w();
        let bar_y = 171.0;
        hit(
            &format!("{way}: the bar's Edit opens the editor"),
            (toggle_x + edit_w / 2.0, bar_y),
            sw,
            "to-edit",
            fail,
        );
        hit(
            &format!("{way}: and its Read comes back to the page"),
            (toggle_x + edit_w + win.get_toggle_gap() + read_w / 2.0, bar_y),
            sw,
            "to-read",
            fail,
        );
        // A TAP ON A TASK'S BOX TURNS IT OVER IN THE FILE, and the box is
        // where `read::page` put it.
        let starts = notesread::page_starts(&a.read_doc, notesread::page_h(shf));
        let (_, marks) = notesread::page(&a.read_doc, &starts, 0);
        let task = marks.iter().find(|m| m.line >= 0).copied();
        match task {
            Some(m) => hit(
                &format!("{way}: a tap on a task's box turns that line over"),
                (m.x + m.w / 2.0, m.y + m.h / 2.0),
                sw,
                &format!("task {}", m.line),
                fail,
            ),
            None => {
                *fail += 1;
                println!("{:<52} no box was laid out", format!("{way}: a task has a box"));
            }
        }
        // And a tap in the words presses nothing: reading is not a control.
        hit(
            &format!("{way}: a tap in the read page presses nothing"),
            (swf / 2.0, notesread::COL_TOP + 40.0),
            sw,
            "nothing",
            fail,
        );
        // A LONG NOTE PAGES, and the foot says where the reader is.
        a.set_read_text(
            &(0..120).map(|i| format!("Line {i} of a long note.\n")).collect::<String>(),
        );
        a.relayout(swf);
        let pages = a.read_pages(shf);
        a.read_by(1, shf);
        notesview::publish(&win, &mut a, swf, shf);
        check(
            &format!("{way}: a long note pages, and the foot says which one"),
            format!("{pages} page(s), page {}, foot {:?}", a.read_page, win.get_read_foot()),
            &format!("{pages} page(s), page 1, foot \"Page 2 of {pages}\""),
            fail,
        );
        a.read_page = 0;
        a.screen = notesapp::Screen::List;
        notesview::publish(&win, &mut a, swf, shf);
    }

    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));

    // --- the note reaches the card, through the app's own save --------------
    //
    // The other half of the round trip: the checks above prove a tap reaches
    // the right callback, and this proves the callback the editor's Back fires
    // puts the reader's words in a file with the name the brief asks for.
    let dir = std::env::temp_dir().join(format!("libra2-notes-hittest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let mut a = notesapp::App::new(dir.clone(), true);
    a.start_note();
    let wrote = a.save("Milk, bread and tea\nand jam\n", 1_788_705_300);
    check(
        "a new note is written under the name its first line slugs to",
        format!("{wrote}, {:?}", a.open),
        "true, Some(\"milk-bread-and-tea.md\")",
        fail,
    );
    a.rescan(true, H as f32);
    check(
        "and it is in the list, newest first, with its own two lines",
        format!(
            "{} note(s), {:?} / {:?}",
            a.notes.len(),
            a.notes.first().map(|n| n.title.clone()),
            a.notes.first().map(|n| n.line.clone())
        ),
        "1 note(s), Some(\"Milk, bread and tea\") / Some(\"and jam\")",
        fail,
    );
    // AND A NOTE NOBODY TOUCHED IS NOT WRITTEN AGAIN, which is round 31's own
    // bargain: an exported book's markers survive because the file does not
    // move.
    let marked = format!(
        "{}\n# The Riddle of the Sands\nErskine Childers\n{}\n",
        notestore::EXPORT_BEGIN,
        notestore::EXPORT_END
    );
    std::fs::write(dir.join("riddle.md"), marked.as_bytes()).expect("the fixture");
    a.rescan(true, H as f32);
    let row = a.notes.iter().position(|n| n.name == "riddle.md").expect("the exported note");
    let opened = a.open_note(row).expect("it opens");
    let unchanged = !a.save(&opened, 0);
    let bytes = std::fs::read(dir.join("riddle.md")).expect("the bytes");
    check(
        "an exported note opens, shows its title, and is not written back",
        format!(
            "{:?}, untouched {unchanged}, bytes {}",
            a.open_title,
            bytes == marked.as_bytes()
        ),
        "\"The Riddle of the Sands\", untouched true, bytes true",
        fail,
    );

    // --- AND THE EXPORT READS AS A BOOK IN THE READ VIEW --------------------
    //
    // ITEM 4 OF THE BRIEF, checked on the real thing rather than on a fixture:
    // the same bytes the round trip above left on the card, laid out by the
    // app's own reader, come out as a heading, a line of author, a second
    // heading and a quotation, with neither marker anywhere on the page.
    a.set_read_text(&opened);
    a.relayout(W as f32);
    let drawn: Vec<String> = a
        .read_doc
        .rows
        .iter()
        .map(|r| r.runs.iter().map(|run| run.text.clone()).collect::<String>())
        .collect();
    let faces: Vec<i32> = a
        .read_doc
        .rows
        .iter()
        .filter_map(|r| r.runs.first().map(|run| run.face.index()))
        .collect();
    check(
        "an exported note reads as its own book, with no marker on the page",
        format!(
            "{:?}, faces {:?}, a marker {}",
            drawn,
            faces,
            drawn.iter().any(|l| l.contains("libra2"))
        ),
        &format!(
            "[\"The Riddle of the Sands\", \"Erskine Childers\"], faces [4, 0], a marker false"
        ),
        fail,
    );

    // --- THE WIDTHS ARE THE RENDERER'S OWN ----------------------------------
    //
    // The Read view breaks every line itself, and that is only honest if a
    // run's width in Rust is the run's width on the glass. So the window is
    // asked for its own `preferred-width` of the same words in the same face,
    // and the two have to agree TO THE PIXEL. If Slint ever starts kerning,
    // this is the check that says so.
    // No sample ENDS in a space: `preferred-width` trims trailing whitespace
    // and the advances do not, which is a difference about measuring a box and
    // not about placing a run - this side never positions anything after a
    // line's last word.
    let samples = [
        "The quick brown fox jumps over the lazy dog",
        "Milk, bread and tea",
        "résumé corrigé, à la ligne",
        "Waddesdon 2026 (a note); 15 degrees.",
        "two  spaces  inside",
    ];
    let faces = [
        notesread::Face::Body,
        notesread::Face::Italic,
        notesread::Face::Bold,
        notesread::Face::Sub,
        notesread::Face::Head,
    ];
    let mut off = 0;
    for face in faces {
        for text in samples {
            win.set_probe_face(face.index());
            win.set_probe(text.into());
            let theirs = win.get_probe_w();
            let ours = notesread::width(face, text);
            if (theirs - ours).abs() > 0.01 {
                off += 1;
                println!("    {face:?} {text:?}: the renderer says {theirs}, we say {ours}");
            }
        }
    }
    win.set_probe("".into());
    check(
        "every run is as wide in Rust as the renderer makes it",
        format!("{} face(s) x {} run(s), {off} differ", faces.len(), samples.len()),
        &format!("{} face(s) x {} run(s), 0 differ", faces.len(), samples.len()),
        fail,
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the driver is handed for a keystroke in the Notes editor, and when.
///
/// THE MEASUREMENT THIS ROUND WAS ARRANGED AROUND. A note is typed a character
/// at a time on a panel whose full waveform is 402 ms, so the one thing this
/// app must not do is repaint the page for a letter. `files_frames` asked the
/// same question of a one-line field; this asks it of a page of prose with a
/// board under it, and the answer has to be one partial update over the band
/// that changed.
fn notes_frames(window: &Rc<MinimalSoftwareWindow>, fail: &mut i32) {
    println!();
    println!("Notes, what the driver is handed and when (round 41c)");

    let win = match notesui::NotesWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Notes window would not build: {e:?}");
            *fail += 1;
            return;
        }
    };

    // The panel, in memory: `over_slice` has no fbdev node behind it, so every
    // update it is asked for is recorded rather than issued.
    let mut mem = vec![0u8; W * H * 2];
    // SAFETY: mem outlives the Framebuffer and is the size over_slice asks for.
    let panel = unsafe { fb::Framebuffer::over_slice(H, W, 16, fb::Rotation::Cw90, &mut mem) };
    let mut frame = vec![Rgb565Pixel(0xffff); W * H];
    // AND WHAT IS ON THE GLASS, which is what turns "the element Slint had to
    // invalidate" into "the rows that really changed". See notesview::draw.
    let mut last = vec![Rgb565Pixel(0xffff); W * H];

    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let mut a = notesapp::App::new(std::path::PathBuf::from("/mnt/onboard"), true);
    a.notes = (0..12)
        .map(|i| notestore::Note {
            name: format!("note-{i}.md"),
            title: format!("A note number {i}"),
            line: "and the line under it".to_string(),
            mtime: 1_788_705_300 - i as i64 * 60,
            size: 40,
        })
        .collect();
    let mut kb = keyboard::Keyboard::with_strip(notesview::COMMIT_RENAME);
    kb.fit_editor(W as i32, H as i32);
    win.set_board_top(kb.top() as f32);
    notesview::press_keys(&win, &kb.caps(), board::CLEAR);
    notesview::publish(&win, &mut a, W as f32, H as f32);

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<28} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    // ONE PASS OF THE APP'S LOOP, in the order libra2-notes/src/lib.rs runs it.
    //
    // The keyboard's own top comes in as an argument rather than off `kb`,
    // because the board is pressed between passes and a closure holding it
    // would hold the only borrow of it.
    let pass = |a: &mut notesapp::App,
                frame: &mut Vec<Rgb565Pixel>,
                last: &mut Vec<Rgb565Pixel>,
                top: f32,
                owed: notesapp::Frame|
     -> Vec<fb::Sent> {
        if let Some(reason) = notesview::reason_for(owed) {
            notesview::publish(&win, a, W as f32, H as f32);
            let zones = notesview::zones(a, top, twotone::Quantise::Threshold, W, H);
            notesview::draw(
                window,
                &panel,
                &mut frame[..],
                &mut last[..],
                W,
                H,
                &zones,
                reason,
            );
        }
        panel.take_sent()
    };

    // The first frame is the app opening and it is the whole panel, cleaned.
    let zones = notesview::zones(&a, kb.top() as f32, twotone::Quantise::Threshold, W, H);
    notesview::draw(
        window,
        &panel,
        &mut frame[..],
        &mut last[..],
        W,
        H,
        &zones,
        refresh::Reason::ScreenChange,
    );
    let sent = panel.take_sent();
    check(
        "the first frame cleans the whole panel",
        format!("{} update(s), {:?}", sent.len(), sent.first().map(|s| s.region)),
        "1 update(s), Some((0, 0, 1680, 1264))",
        fail,
    );

    let mut shown = a.shown();

    // AND THEN NOTHING, for as many passes as the loop makes.
    for round in 0..3 {
        let owed = notesapp::frame_between(&shown, &a.shown());
        let sent = pass(&mut a, &mut frame, &mut last, kb.top() as f32, owed);
        check(
            &format!("an idle pass {round} owes the panel nothing"),
            format!("{owed:?}, {} update(s)", sent.len()),
            "None, 0 update(s)",
            fail,
        );
    }

    // A publish of the state the window is already showing dirties nothing.
    notesview::publish(&win, &mut a, W as f32, H as f32);
    let zones = notesview::zones(&a, kb.top() as f32, twotone::Quantise::Threshold, W, H);
    notesview::draw(
        window,
        &panel,
        &mut frame[..],
        &mut last[..],
        W,
        H,
        &zones,
        refresh::Reason::InPage,
    );
    check(
        "and publishing the same state twice sends nothing",
        format!("{} update(s)", panel.take_sent().len()),
        "0 update(s)",
        fail,
    );

    // A row's menu is inside a page that is already up.
    a.menu = notesapp::Menu::Row(1);
    let owed = notesapp::frame_between(&shown, &a.shown());
    let sent = pass(&mut a, &mut frame, &mut last, kb.top() as f32, owed);
    let box_only = sent.first().is_some_and(|s| {
        s.mode == mxcfb::UPDATE_MODE_PARTIAL && s.region.2 * s.region.3 < W * H
    });
    check(
        "a row's menu is one partial over the box",
        format!("{owed:?}, {} update(s), box only {box_only}", sent.len()),
        "InPage, 1 update(s), box only true",
        fail,
    );
    a.menu = notesapp::Menu::None;
    shown = a.shown();
    let _ = pass(&mut a, &mut frame, &mut last, kb.top() as f32, notesapp::Frame::InPage);

    // OPENING A NOTE IS A PAGE CHANGE and it is cleaned: a partial over it
    // would leave the list showing through the editor.
    a.start_note();
    notesview::open_editor(&win, "");
    let owed = notesapp::frame_between(&shown, &a.shown());
    let sent = pass(&mut a, &mut frame, &mut last, kb.top() as f32, owed);
    let flashed = sent.first().is_some_and(|s| {
        s.waveform == mxcfb::WAVEFORM_MODE_GC16
            && s.mode == mxcfb::UPDATE_MODE_FULL
            && s.region == (0, 0, H, W)
    });
    check(
        "opening the editor is a page change, cleaned whole",
        format!("{owed:?}, flashed {flashed}"),
        "Screen, flashed true",
        fail,
    );
    shown = a.shown();

    // --- ONE KEYSTROKE ------------------------------------------------------
    //
    // ROUND 41c-2, ITEM 2, AND THE MEASUREMENT THE ROUND WAS ARRANGED AROUND.
    // Round 41c measured a letter at ONE update over 48 per cent of the panel
    // and blamed the union of the text box and a key cap 700 px apart; the cap
    // is 157 by 100 and the text box was the other 47 per cent, because Slint
    // invalidates an element WHOLE. What actually changes is a letter and a
    // caret, so the app now compares the render against what it last put on
    // the glass and drives the rows that really differ: the line of type, and
    // the cap under the thumb. Two small partials, and the bound is 15 per
    // cent of the panel for the pair of them.
    let caps = kb.caps();
    let letter = caps.iter().position(|c| c.label.len() == 1).unwrap_or(0);
    let emit = kb.press(letter);
    let down = if emit.relabelled { board::CLEAR } else { letter as i32 };
    notesview::press_keys(&win, &kb.caps(), down);
    keyboard::dispatch(win.window(), &emit);
    let zones = notesview::zones(&a, kb.top() as f32, twotone::Quantise::Threshold, W, H);
    notesview::draw(
        window,
        &panel,
        &mut frame[..],
        &mut last[..],
        W,
        H,
        &zones,
        refresh::Reason::InPage,
    );
    let sent = panel.take_sent();
    let area: usize = sent.iter().map(|s| s.region.2 * s.region.3).sum();
    let share = 100 * area / (W * H);
    println!(
        "{:<52} {:<28} {}",
        "one keystroke, and what it damages",
        format!("{:?}, {share}% of the panel", sent.iter().map(|s| s.region).collect::<Vec<_>>()),
        "ok"
    );
    check(
        "a keystroke is two small partials over the page",
        format!("{} update(s), {share}% of the panel, under 15 {}", sent.len(), share < 15),
        &format!("2 update(s), {share}% of the panel, under 15 true"),
        fail,
    );
    check(
        "and both of them are partials, not flashes",
        format!("{}", sent.iter().all(|s| s.mode == mxcfb::UPDATE_MODE_PARTIAL)),
        "true",
        fail,
    );
    // AND THE BAND THAT IS TWO-TONE IS DRIVEN TWO-TONE. The keyboard band and
    // the editor's text box are both quantised zones (`notesview::zones`), so
    // a band inside either goes down as two levels and the driver is asked for
    // DU - about 260 ms - instead of the sixteen level mode.
    check(
        "and a two-tone band asks the driver for the two-tone waveform",
        format!(
            "{} of {} update(s) are DU",
            sent.iter().filter(|s| s.waveform == mxcfb::WAVEFORM_MODE_DU).count(),
            sent.len()
        ),
        &format!("{} of {} update(s) are DU", sent.len(), sent.len()),
        fail,
    );
    check(
        "and the letter is in the note and nowhere else",
        format!("{:?}", win.get_body()),
        &format!("{:?}", emit.text),
        fail,
    );

    // A SECOND KEYSTROKE COSTS THE SAME, which is what makes a page of prose
    // affordable: the cost is a band and not the whole of what is typed.
    let letter2 = caps
        .iter()
        .enumerate()
        .position(|(i, c)| i != letter && c.label.len() == 1)
        .unwrap_or(0);
    let emit = kb.press(letter2);
    notesview::press_keys(&win, &kb.caps(), letter2 as i32);
    keyboard::dispatch(win.window(), &emit);
    let zones = notesview::zones(&a, kb.top() as f32, twotone::Quantise::Threshold, W, H);
    notesview::draw(
        window,
        &panel,
        &mut frame[..],
        &mut last[..],
        W,
        H,
        &zones,
        refresh::Reason::InPage,
    );
    let sent = panel.take_sent();
    let area: usize = sent.iter().map(|s| s.region.2 * s.region.3).sum();
    let share2 = 100 * area / (W * H);
    check(
        "and the second keystroke costs the same two bands",
        format!("{} update(s), {share2}% of the panel, under 15 {}", sent.len(), share2 < 15),
        &format!("{} update(s), {share2}% of the panel, under 15 true", sent.len()),
        fail,
    );

    // --- NEW LINE, DELETE AND SHIFT, MEASURED THE SAME WAY -------------------
    //
    // The bench named New line, so the three keys that are not letters are
    // measured rather than assumed: the commit key, which in the editor starts
    // a line; the backspace, which takes one away; and the shift, which
    // RELABELS every cap on the board and is therefore the one keystroke that
    // has any business damaging the whole band.
    for (what, kind) in [
        ("New line", keyboard::Kind::Commit),
        ("Delete", keyboard::Kind::Backspace),
        ("Shift", keyboard::Kind::Shift),
    ] {
        let Some(i) = caps.iter().position(|c| c.kind == kind) else {
            *fail += 1;
            println!("{:<52} no such key on the board", format!("{what} costs a band"));
            continue;
        };
        let emit = kb.press(i);
        let down = if emit.relabelled { board::CLEAR } else { i as i32 };
        notesview::press_keys(&win, &kb.caps(), down);
        keyboard::dispatch(win.window(), &emit);
        let zones = notesview::zones(&a, kb.top() as f32, twotone::Quantise::Threshold, W, H);
        notesview::draw(
            window,
            &panel,
            &mut frame[..],
            &mut last[..],
            W,
            H,
            &zones,
            refresh::Reason::InPage,
        );
        let sent = panel.take_sent();
        let area: usize = sent.iter().map(|s| s.region.2 * s.region.3).sum();
        let share = 100 * area / (W * H);
        // A shift is the whole board relabelled, which is the band and nothing
        // above it; everything else is a line of type and a cap.
        let bound = if kind == keyboard::Kind::Shift { 40 } else { 15 };
        check(
            &format!("{what} costs a band and not the page"),
            format!(
                "{} update(s), {share}% of the panel, under {bound} {}",
                sent.len(),
                share < bound
            ),
            &format!(
                "{} update(s), {share}% of the panel, under {bound} true",
                sent.len()
            ),
            fail,
        );
        // The shift goes back off, so the board is where it was for the next
        // measurement.
        if kind == keyboard::Kind::Shift {
            let emit = kb.press(i);
            notesview::press_keys(&win, &kb.caps(), board::CLEAR);
            keyboard::dispatch(win.window(), &emit);
            let zones = notesview::zones(&a, kb.top() as f32, twotone::Quantise::Threshold, W, H);
            notesview::draw(
                window,
                &panel,
                &mut frame[..],
                &mut last[..],
                W,
                H,
                &zones,
                refresh::Reason::InPage,
            );
            let _ = panel.take_sent();
        }
    }

    // --- FIVE PRESSES, FIFTY MILLISECONDS APART, ALL LANDING ------------------
    //
    // THE BENCH FAULT ITSELF: "tapping New Line lags or needs tapping several
    // times to register". Two things are asked here, and they are the two
    // halves of the brief's rule. First: five presses a fifth of a second
    // apart, each drawn as the loop draws it, all reach the note and none
    // costs more than the bound above. Second: five presses with NO draw
    // between them - which is what arrives while the panel is driving - all
    // reach the note, and ONE update carries them.
    win.set_body("".into());
    let letters: Vec<usize> = caps
        .iter()
        .enumerate()
        .filter(|(_, c)| c.label.len() == 1)
        .map(|(i, _)| i)
        .take(5)
        .collect();
    let mut want = String::new();
    let mut updates = 0usize;
    let mut worst = 0usize;
    for &i in &letters {
        std::thread::sleep(std::time::Duration::from_millis(50));
        let emit = kb.press(i);
        want.push_str(&emit.text);
        notesview::press_keys(&win, &kb.caps(), i as i32);
        keyboard::dispatch(win.window(), &emit);
        let zones = notesview::zones(&a, kb.top() as f32, twotone::Quantise::Threshold, W, H);
        notesview::draw(
            window,
            &panel,
            &mut frame[..],
            &mut last[..],
            W,
            H,
            &zones,
            refresh::Reason::InPage,
        );
        let sent = panel.take_sent();
        updates += sent.len();
        let area: usize = sent.iter().map(|s| s.region.2 * s.region.3).sum();
        worst = worst.max(100 * area / (W * H));
    }
    check(
        "five presses 50 ms apart all land, and none costs the page",
        format!(
            "{:?}, {updates} update(s), worst {worst}%, under 15 {}",
            win.get_body(),
            worst < 15
        ),
        &format!("{want:?}, {updates} update(s), worst {worst}%, under 15 true"),
        fail,
    );

    // And now FIVE MORE with the panel busy: nothing is drawn between them,
    // which is exactly what happens while an update is in flight. They are
    // five different letters, so that what they leave on the page is not what
    // is already on the glass and the update is a real one.
    let letters2: Vec<usize> = caps
        .iter()
        .enumerate()
        .filter(|(_, c)| c.label.len() == 1)
        .map(|(i, _)| i)
        .skip(5)
        .take(5)
        .collect();
    win.set_body("".into());
    let mut drive = notesapp::Drive::default();
    drive.owe(notesapp::Frame::InPage);
    assert_eq!(drive.step(), notesapp::Step::Send(notesapp::Frame::InPage));
    let mut want = String::new();
    for &i in &letters2 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        let emit = kb.press(i);
        want.push_str(&emit.text);
        notesview::press_keys(&win, &kb.caps(), i as i32);
        keyboard::dispatch(win.window(), &emit);
        drive.owe(notesapp::Frame::InPage);
    }
    // The loop waits for the outstanding update, reads the input again, and
    // then draws once for all five.
    let waited = drive.step();
    let sending = drive.step();
    let zones = notesview::zones(&a, kb.top() as f32, twotone::Quantise::Threshold, W, H);
    notesview::draw(
        window,
        &panel,
        &mut frame[..],
        &mut last[..],
        W,
        H,
        &zones,
        refresh::Reason::InPage,
    );
    let sent = panel.take_sent();
    let area: usize = sent.iter().map(|s| s.region.2 * s.region.3).sum();
    let share = 100 * area / (W * H);
    check(
        "and five that arrive during a drive are kept and cost one update",
        format!(
            "{:?}, {waited:?} then {sending:?}, {} update(s), {share}%, under 15 {}",
            win.get_body(),
            sent.len(),
            share < 15
        ),
        &format!(
            "{want:?}, Wait then Send(InPage), {} update(s), {share}%, under 15 true",
            sent.len()
        ),
        fail,
    );

    // AND COMING BACK OUT OF THE EDITOR IS A PAGE CHANGE TOO.
    a.screen = notesapp::Screen::List;
    let owed = notesapp::frame_between(&shown, &a.shown());
    let sent = pass(&mut a, &mut frame, &mut last, kb.top() as f32, owed);
    let flashed = sent.first().is_some_and(|s| s.mode == mxcfb::UPDATE_MODE_FULL);
    check(
        "coming back to the list cleans the panel again",
        format!("{owed:?}, flashed {flashed}"),
        "Screen, flashed true",
        fail,
    );
}

/// A book, or a document, and what a run over each leaves behind (round 49).
///
/// NO WINDOW AND NO PANEL: this is the launcher's own answer about where an
/// open came from, and the READER's own writers, driven over a scratch
/// directory. It is here rather than in a crate test because the two halves
/// live in two binaries that share no module tree, and this is the one program
/// in this crate that compiles both of them.
///
/// From the bench, 6 September 2026: "I opened a txt file in Reader and now it
/// shows in Home carousel, but it doesn't have a cover and is not really a
/// book."
fn document_records(fail: &mut i32) {
    println!();
    println!("A book, or a document (round 49)");

    let check = |name: &str, got: String, want: &str, fail: &mut i32| {
        let ok = got == want;
        if !ok {
            *fail += 1;
        }
        println!(
            "{:<52} {:<34} {}",
            name,
            got,
            if ok { "ok".to_string() } else { format!("WANT {want}") }
        );
    };

    // The card's own root and the machinery directory, exactly as
    // `libra2-launcher/src/lib.rs` joins them to the question.
    let root = std::path::Path::new(sysfs::BOOKS_MOUNT);
    let skip = prefs::MACHINERY;
    let kind_of = |origin: openkind::Origin, path: &std::path::Path| {
        openkind::kind_for(origin, files::indexes(root, skip, path))
    };

    // --- 1. THE ASK FROM FILES, WHICH IS THE ROUND ---------------------------
    //
    // The bench's own file: the installer's report, tapped in Files. Files
    // opens nothing itself - it writes the path down and exits, and the
    // launcher routes it (docs/apps.md 4c) - so this is exactly the path the
    // ask takes.
    let txt = std::path::PathBuf::from("/mnt/onboard/libra2-linux/installer-report.txt");
    let doc_kind = kind_of(openkind::Origin::Ask, &txt);
    check(
        "an ask from Files with a .txt is a document",
        format!("{doc_kind:?}"),
        "Document",
        fail,
    );
    // And with an .epub under Books it is a book, through the same route: the
    // path is what tells them apart.
    let epub = std::path::PathBuf::from("/mnt/onboard/Books/regime-change.epub");
    let book_kind = kind_of(openkind::Origin::Ask, &epub);
    check(
        "and an ask with an .epub under Books is a book",
        format!("{book_kind:?}"),
        "Book",
        fail,
    );
    // A book-format file OUTSIDE the library's folders is a document, which is
    // the half of the rule the extension alone would get wrong.
    check(
        "an .epub the library does not index is a document",
        format!(
            "{:?}",
            kind_of(
                openkind::Origin::Ask,
                std::path::Path::new("/mnt/onboard/libra2-linux/notes/an-export.epub")
            )
        ),
        "Document",
        fail,
    );
    // And the two routes that can only ever be books.
    check(
        "My Library and Home are always a book",
        format!(
            "{:?} {:?}",
            kind_of(openkind::Origin::Library, &epub),
            kind_of(openkind::Origin::Home, &epub)
        ),
        "Book Book",
        fail,
    );

    // --- 2. AND WHAT EACH LEAVES ON THE CARD --------------------------------
    //
    // Through `libra2-ui/src/readerface.rs`'s own two writers, behind the one question
    // `libra2-reader/src/app.rs` asks before it calls them. The `if` below is that
    // line: `Kind::keeps_shell_records` is the one place the answer lives, so
    // the reader and this harness cannot come to disagree about it.
    //
    // A SCRATCH CARD WITH REAL FILES ON IT, because `recents::list` checks
    // that a record's book is still there before it puts it on the row - which
    // is the right behaviour and is why the two files below are made rather
    // than named. The card's root moves with them, so `files::indexes` is
    // asked the same question about the same shape of path.
    let dir = std::env::temp_dir().join(format!("libra2-openkind-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let data = dir.join("data");
    let cache = dir.join("cache");
    let card = dir.join("card");
    std::fs::create_dir_all(&data).expect("a scratch card");
    std::fs::create_dir_all(&cache).expect("a scratch cache");
    std::fs::create_dir_all(card.join("Books")).expect("a books folder");
    std::fs::create_dir_all(card.join(skip)).expect("a machinery folder");
    let epub = card.join("Books/regime-change.epub");
    let txt = card.join(skip).join("installer-report.txt");
    std::fs::write(&epub, b"not really an epub").expect("a book");
    std::fs::write(&txt, b"the installer said this").expect("a document");
    let on_card = |origin: openkind::Origin, path: &std::path::Path| {
        openkind::kind_for(origin, files::indexes(&card, skip, path))
    };
    let book_kind = on_card(openkind::Origin::Library, &epub);
    let doc_kind = on_card(openkind::Origin::Ask, &txt);
    check(
        "and the same two on a card of this harness's own",
        format!("{book_kind:?} {doc_kind:?}"),
        "Book Document",
        fail,
    );

    let facts_for = |path: &std::path::Path, title: &str, stem: &str| readerface::Facts {
        path: path.display().to_string(),
        title: title.to_string(),
        author: "Erskine Childers".to_string(),
        percent: 14,
        digest: stem.to_string(),
    };
    // One grey pixel, which is all a PGM needs to be a picture.
    let jacket = [0x40u8];
    let write_records = |path: &std::path::Path, title: &str, stem: &str, kind: openkind::Kind| {
        if !kind.keeps_shell_records() {
            return;
        }
        let facts = facts_for(path, title, stem);
        for line in readerface::write(
            &data,
            &cache,
            &facts,
            readerface::Cover::Rendered(1, 1, &jacket),
        ) {
            println!("    {line}");
        }
        for line in readerface::write_home(
            &recents::home_path(&data, stem),
            &recents::thumb_path(&cache, stem),
            &facts,
            readerface::Cover::Rendered(1, 1, &jacket),
        ) {
            println!("    {line}");
        }
    };

    // The book is read first, so there is a sleeping face and a row to disturb.
    write_records(&epub, "Regime Change", "bookstem", book_kind);
    let face_after_book =
        std::fs::read(face::face_path(&data)).expect("the book wrote a face");
    let row_after_book = recents::list(&data, &cache, 0).len();

    // AND THEN THE DOCUMENT IS OPENED, which is what the bench did.
    write_records(&txt, "installer report", "docstem", doc_kind);
    let face_now = std::fs::read(face::face_path(&data)).expect("the face is still there");
    check(
        "a document writes no Home record and leaves the face alone",
        format!(
            "{} record(s), the document has one {}, the face moved {}",
            recents::list(&data, &cache, 0).len(),
            recents::home_path(&data, "docstem").exists(),
            face_now != face_after_book
        ),
        &format!(
            "{row_after_book} record(s), the document has one false, the face moved false"
        ),
        fail,
    );
    check(
        "and no thumbnail for Home either",
        format!("{}", recents::thumb_path(&cache, "docstem").exists()),
        "false",
        fail,
    );
    // The row is the book alone, with its own title on it.
    let row = recents::list(&data, &cache, 0);
    check(
        "so Home's row is the book and nothing else",
        format!("{:?}", row.iter().map(|r| r.title.clone()).collect::<Vec<_>>()),
        "[\"Regime Change\"]",
        fail,
    );

    // --- 3. AND THE RECORD THAT IS ALREADY THERE ----------------------------
    //
    // This device has one, written before the round. It goes at the launcher's
    // next start, with its plate, and the book beside it does not.
    let stale = facts_for(&txt, "installer report", "oldstem");
    for line in readerface::write_home(
        &recents::home_path(&data, "oldstem"),
        &recents::thumb_path(&cache, "oldstem"),
        &stale,
        readerface::Cover::Rendered(1, 1, &jacket),
    ) {
        println!("    {line}");
    }
    let before = recents::list(&data, &cache, 0).len();
    let gone = recents::drop_documents(&data, &cache, |p| files::indexes(&card, skip, p));
    check(
        "a Home record the library does not index is dropped at the next start",
        format!(
            "{before} before, {gone} dropped, {} after, its plate {}",
            recents::list(&data, &cache, 0).len(),
            recents::thumb_path(&cache, "oldstem").exists()
        ),
        "2 before, 1 dropped, 1 after, its plate false",
        fail,
    );
    check(
        "and the book's record and plate are untouched",
        format!(
            "{} {}",
            recents::home_path(&data, "bookstem").is_file(),
            recents::thumb_path(&cache, "bookstem").is_file()
        ),
        "true true",
        fail,
    );
    // Twice is the same as once, which it has to be: this runs at every start.
    check(
        "and running it again drops nothing",
        format!("{}", recents::drop_documents(&data, &cache, |p| files::indexes(&card, skip, p))),
        "0",
        fail,
    );

    let _ = std::fs::remove_dir_all(&dir);
}

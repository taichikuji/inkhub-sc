//! Render every screen to a BMP on the build host, with no device.
//!
//! The field loop is slow and needs someone holding the Kobo. This renders the
//! identical Slint scene through the identical software renderer, so a layout
//! or icon fault shows up here in seconds rather than after a flash.
//!
//! "Identical" now includes the buffer policy. This used to run NewBuffer
//! while main.rs runs ReusedBuffer, which is precisely the difference that
//! hides a whole class of fault - Slint silently dropping Path elements was
//! found on glass, not here, for exactly that kind of reason. Both binaries
//! now use ReusedBuffer, and the buffer is deliberately NOT cleared between
//! shots: every screen you see below was composited the way the device
//! composites it, so a screen that repaints incompletely shows the previous
//! screen through the hole rather than quietly looking right.
//!
//! THE RULE THIS HARNESS KEEPS BREAKING, and the reason for the change below:
//! REPRESENTATIVE CONTENT IS FINE, INVENTED CONTENT IS NOT.
//!
//! It has now broken it three times. It masked the serial with a character
//! none of the shipped fonts can draw, so the masked half rendered as a gap.
//! It wrote its output to a path inside the build container, so stale shots
//! looked current. And, worst of the three, it drew FOUR app tiles - KOReader,
//! Text Reader, Files and Terminal - of which two never existed anywhere: not
//! installed, not built, not in the image, not in git. Every home screen this
//! project has ever produced showed apps the device does not have, and those
//! renders were shown to the owner as the device.
//!
//! The app list is therefore no longer typed into this file. It comes from
//! apps::scan_apps over the repository's own mainline/apps, which is the same
//! scanner and the same parse the launcher runs against /apps on the device.
//! This harness now has no way to name an app that does not exist.
//!
//! Where content genuinely belongs to the reader rather than to the image - a
//! clock, a battery percentage, the files on somebody's card - it is supplied
//! here and said to be representative, which is what "the harness is standing
//! in for a device" means. The distinction is between what the IMAGE contains,
//! which the harness must never invent, and what a USER has, which it must.
//!
//! BMP rather than PNG on purpose: 24-bit BMP needs no encoder and no
//! dependency, and every viewer reads it.
//!
//! Usage: preview <output-dir>
//!
//! Give it a real path. The default below is /out/preview, which is inside the
//! build container and vanishes with it.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use slint::platform::software_renderer::{
    MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel,
};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::ComponentHandle;

// The launcher's own app model, from the shared crate, the way hittest.rs pulls in panel.rs:
// a harness that reimplemented the scan would be proving something about its
// own copy rather than about the launcher.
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
pub use libra2_launcher::appsview;

// And the hand-over card, for the same reason: the sentence in the "handover"
// shot is composed by the launcher's own code out of the launcher's own app
// scan, so this harness cannot show a card the device would not draw.
pub use libra2_launcher::handover;

// The board's model, and the one row a press dirties. Taken from the shared crate for
// exactly the reason apps.rs is: the keystroke-cost measurement at the end of
// this file is a measurement of the launcher's own publishing, and a harness
// that published its own way would be measuring itself.
pub use libra2_launcher::board;
// The two-tone zones and the quantiser, which fb.rs blits through.
// And the real Wi-Fi state machine, which is the whole of round 9d: every row
// these harnesses draw comes out of wifi::parse_scan and is published by
// wifi::publish, so what is shot and what is tapped is composed by the code the
// device runs. A harness that typed a network list into a property would be
// showing a design rather than a screen.
pub use libra2_launcher::wifi;
pub use libra2_launcher::twotone;
// The press flow, so the update count this harness reports is the count the
// device pays rather than a transcription of it.
pub use libra2_ui::press;

// The real board, for the same reason: a preview that laid its own keyboard
// out would be showing the owner a design the device does not have.
pub use libra2_ui::keyboard;

// And the real file rules, for one function: where the caret opens when the
// rename sheet is raised. Taken from the shared crate rather than copied, because a
// two-line copy of stem_bytes here is exactly the kind of second definition this
// harness has been caught having before.
pub use libra2_ui::files;
// The Files app (round 26): its state, the module that publishes it, and its
// own generated Slint module, which is a THIRD compilation root. The same
// three-way arrangement every other part of this UI has - the binary that
// ships it, the harness that shoots it and the harness that taps it all build
// the same scene from the same source.
pub use libra2_ui::browse;
pub use libra2_files::filesui;
pub use libra2_files::view as filesview;

// And the Calculator (round 41a), the same three-way arrangement again: the
// pad in these shots is laid out by the app's own `calcpad::lay_out` and the
// three lines are composed by the app's own engine, so nothing in a shot is
// this harness's opinion about what a calculator says.
pub use libra2_calculator::calcengine;
pub use libra2_calculator::calcpad;
pub use libra2_calculator::calcui;
pub use libra2_calculator::calcview;

// AND ROUND 41b'S THREE GAMES, the same arrangement three more times: every
// board, grid and tile in these shots is laid out by the app's own layout
// module and filled in by the app's own state, so nothing in a shot is this
// harness's opinion about what a game looks like.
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

// ROUND 41d, THE FIRST TWO OF FOUR MORE GAMES, and for round 41b's reason:
// every field and every board in these shots is composed by the app's own
// modules, so a shot is a picture of the app rather than a picture this
// harness drew.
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

// ROUND 41c, NOTES, and for the same reason again: every row in these shots is
// composed by the app's own store out of files on a scratch folder this
// harness writes, and every rectangle is placed by the app's own view. The
// NOTES ARE REPRESENTATIVE CONTENT and the header's rule allows exactly that:
// what a reader has written is theirs, and a harness standing in for a device
// has to supply it.
pub use libra2_notes::notestore;
pub use libra2_notes::notesapp;
pub use libra2_notes::notesread;
pub use libra2_notes::notesui;
pub use libra2_notes::notesview;

// And the real terminal, for the same reason again: the grid in these shots is
// rasterised by the code the device runs, from bytes fed to the emulator the
// device runs, so a cell that is wrong here is wrong there. No shell is
// started; a transcript goes in and pixels come out.
pub use libra2_ui::term;
pub use libra2_ui::termdraw;

// And the real weather, which is the strictest case of the rule this harness
// is built on. Every string in a weather shot - the temperature, the weekday,
// the "as of" line, the words for a WMO code - is composed by weather::publish
// out of the checked-in Open-Meteo response, so what the owner is shown here
// is what the device draws from what the service actually sends. A harness
// that typed "15 degrees, Overcast, Waddesdon" into a property would be
// showing a design rather than a screen.
//
// sysfs and frontlight_table come with it: weather.rs asks sysfs::clock_text
// whether this device's clock can be trusted to name a time, which is the one
// rule that must not have a second copy in it.
pub use libra2_ui::frontlight_table;
pub use libra2_ui::sysfs;
// And the real clock, which is round 9a's whole of it: the zone table, the
// daylight-saving rule, both ways of writing a time and the 1970 rule. Every
// clock in every shot below is composed by clock::publish at a stated moment,
// so a harness cannot show a time this code could not produce. sysfs asks it
// whether the clock can be trusted at all, so the two cannot disagree.
pub use libra2_launcher::clock;
// And the real search index and the real update state machine. Same rule:
// every row and every sentence in those shots is composed by the code the
// device runs, from an index or from the helper's own recorded output.
pub use libra2_launcher::search;
// ROUND 55: search names it, for the words inside the books.
pub use libra2_ui::words;
pub use libra2_launcher::slintlit;
// The real QR encoder and the real Connect over Wi-Fi state machine (round 28),
// by path for the reason every module here is: the code on the glass in these
// shots is the code the device runs. The picture in the share shots is
// qr::encode's own matrix, so a mask that changed would change the picture the
// owner is looking at rather than a copy of it.
pub use libra2_launcher::qr;
// Round 30's two, and they are on the same page as the share above them: the
// second switch and the row that goes to the sync account. `md5` comes with
// `kosync` because that is where a password becomes a key and a book becomes a
// document name.
pub use libra2_ui::md5;
pub use libra2_ui::kosync;
pub use libra2_launcher::calibre;
pub use libra2_launcher::share;
// And the real Add apps page, for the same reason: every row in those shots is
// one addapps::publish composed out of the helper's own answer.
pub use libra2_launcher::addapps;
pub use libra2_launcher::update;
// And the real way back to Kobo. Same rule again: every line in the shots
// below came off /usr/sbin/libra2-return-to-kobo itself, and the state each
// shot is in was reached by driving kobo::Page with it.
pub use libra2_launcher::kobo;
// And the real Connect to computer page. Same rule again: every sentence in the
// usb-* shots below is either the launcher's own, out of libra2-launcher/src/usb.rs, or
// /usr/sbin/libra2-usb's own as it was recorded, and each state was reached by
// driving usb::Page with it rather than by setting a property.
pub use libra2_launcher::usb;
// And the real Bluetooth state machine, so the refusal on the page below is a
// sentence /usr/sbin/libra2-bt says rather than one typed into this harness.
pub use libra2_launcher::bt;
// And the real sleep card, so what is shot is what power::publish puts on the
// glass. The low-battery sentence comes from here too.
pub use libra2_launcher::power;
pub use libra2_launcher::weather;

// And the real framebuffer and the real orientation rules, for the four
// orientation shots at the end. THIS IS THE POINT OF THEM: the panel image is
// produced by the same blit the device runs, turned by the same
// fb::Rotation, from a token the same orient::parse read - so a shot that
// looks right here is a panel that looks right there. A harness that rotated
// the bitmap itself would be showing the owner a picture this code cannot
// produce, which is the exact fault this file's header is about.
// And the refresh judgement with them, because fb.rs will not blit without
// one: every paint goes through fb::Framebuffer::paint, which ends in an
// update, and mxcfb.rs is the ABI that update is sent down. On a stand-in
// panel the update is recorded rather than issued (round 16a).
pub use libra2_ui::mxcfb;
pub use libra2_ui::refresh;
pub use libra2_ui::fb;
pub use libra2_ui::input;
pub use libra2_ui::orient;

// And the reading view, which is reader round 4's whole of it. Same rule
// again, and it is the rule this harness exists for: every band, every
// sentence and every pixel of geometry in the reader shots is composed by
// libra2-reader/src/view.rs out of libra2-ui/src/bands.rs and libra2-ui/src/geom.rs, so
// what is shot here is what the device draws. The one thing the harness
// supplies is the PAGE, because there is no engine in this binary, and it
// supplies it as a pattern that could not be mistaken for a page of a book:
// see `probe_page`.
// And the two faces of a sleeping device (round 17c B3), which are composed in
// plain Rust rather than by Slint and therefore need no window at all: the
// shots below are the very bytes main.rs blits and the very bytes it writes to
// face-off.pgm, put through the same BMP writer as everything else.
pub use libra2_ui::face;
pub use libra2_ui::serif;
// And Home itself (round 21): its geometry and the five rows of its menu, and
// the module that composes every word on its row and its two cards. Pulled in
// by path for this harness's own rule - a preview that wrote its own
// `14% Read` would be showing the owner a screen composed by code the device
// does not run.
pub use libra2_launcher::home;
pub use libra2_ui::prefs;
// AND MY LIBRARY'S OWN (round 23), from the shared crate for every module above's reason:
// the rows in every shot below are composed by libra2-launcher/src/library.rs out of an index
// libra2-launcher/src/index.rs parsed, so a filter, a sort, a count or a menu row that changes
// there changes in the shot. A harness that filled a row struct itself would
// be showing a screen nobody ships.
pub use libra2_ui::zip;
pub use libra2_ui::bookmeta;
pub use libra2_launcher::epub;
pub use libra2_launcher::index;
pub use libra2_launcher::collections;
pub use libra2_ui::listgeom;
pub use libra2_launcher::library;
// Get books (round 29). Its shots are the parser's own output from feeds saved
// off the wire, published through the same function the device publishes with.
pub use libra2_launcher::opds;
// Round 38's decoded-image cache, pulled in because libra2-launcher/src/recents.rs names it:
// Home's plates and My Library's covers come out of one bounded store.
pub use libra2_launcher::imgcache;
pub use libra2_launcher::recents;
pub use libra2_ui::bands;
pub use libra2_ui::conf;
pub use libra2_reader::fonts;
pub use libra2_ui::geom;
pub use libra2_ui::grey;
// And the bare turn's own pass, which the test at the foot of this file
// holds against the route it replaces.
pub use libra2_ui::fuse;
pub use libra2_ui::typography;
pub use libra2_ui::zones;
// Round 6's three: the sheets' own state and the two files behind them. The
// annotations list a synthetic tap lands on is the one notes::arrange
// produced, the dictionary panel's lines are the ones sheets::lines made out
// of a real StarDict entry, and the paging is sheets::page_slice's answer, so
// nothing below is a copy checking a copy.
pub use libra2_reader::dict;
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
// ROUND 58c: `view.rs` carries what the reader knows about the OTHER layout of
// the book, which is a `turn::Other`, so the module that spells it comes with
// it. Nothing in this program turns anything; it is here because the type is.
pub use libra2_reader::turn;
pub use libra2_reader::view;

// THE LAUNCHER'S OWN GENERATED SLINT MODULE, which this harness drives
// rather than compiles: `MainWindow` and every struct on it come from
// the crate that owns ui/app.slint. A glob, because the harness names
// dozens of them and an explicit re-export below wins over it.
pub use libra2_launcher::*;

const W: usize = 1264;
const H: usize = 1680;

struct HostPlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for HostPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> std::time::Duration {
        self.start.elapsed()
    }

    /// THE SAME ANSWER main.rs's platform GIVES, and it has to be, because a
    /// harness that renders through a different platform is shooting a scene
    /// the device never builds.
    ///
    /// Slint's default is a one second visible-hidden-visible caret cycle, and
    /// this device does not have one: main.rs returns Duration::ZERO so the
    /// caret is drawn once and left there, because on an EPDC a blink is a
    /// refresh twice a second for no information at all. Without the same
    /// answer here, every shot with a field in it - the rename sheet, the
    /// Wi-Fi login, Search - was taken at whatever point of the blink the
    /// process happened to reach it, which is a function of how long the
    /// binary takes to get there. Per run that is stable, which is why it
    /// looked deterministic; across builds it is not, and it caught round 9g
    /// out: two keyboard shots moved for a change to the Device information
    /// page that cannot touch them.
    ///
    /// It was also drawing something untrue. `keyboard-accents-shifted` had
    /// the caret hidden AND the library row's pencil showing through the
    /// field's own border, which is stale ink under a rectangle the hidden
    /// caret never damaged. The steady caret is what the device draws and what
    /// is shot now.
    fn cursor_flash_cycle(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

fn write_bmp(path: &std::path::Path, px: &[Rgb565Pixel]) -> std::io::Result<()> {
    write_bmp_sized(path, px, W, H)
}

/// The same writer, for a surface that is not the portrait one.
///
/// The four orientation shots are of the PANEL, which is 1680x1264 and
/// landscape whichever way the reader is holding the thing, so the size
/// cannot be the two constants any more.
fn write_bmp_sized(
    path: &std::path::Path,
    px: &[Rgb565Pixel],
    w: usize,
    h: usize,
) -> std::io::Result<()> {
    let row_raw = w * 3;
    let pad = (4 - row_raw % 4) % 4;
    let row = row_raw + pad;
    let pixel_bytes = row * h;
    let size = 54 + pixel_bytes;

    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    for _ in 0..6 {
        out.extend_from_slice(&0u32.to_le_bytes());
    }

    // BMP rows run bottom-up.
    for y in (0..h).rev() {
        for x in 0..w {
            let v = px[y * w + x].0;
            let r = (((v >> 11) & 0x1f) as u32 * 255 / 31) as u8;
            let g = (((v >> 5) & 0x3f) as u32 * 255 / 63) as u8;
            let b = ((v & 0x1f) as u32 * 255 / 31) as u8;
            out.extend_from_slice(&[b, g, r]);
        }
        out.extend(std::iter::repeat(0u8).take(pad));
    }
    std::fs::write(path, out)
}

/// The panel as the reader would see it, for one device orientation.
///
/// Renders the scene at whatever the launcher is currently showing, blits it
/// through the REAL fb::Framebuffer at the rotation the launcher would choose
/// for that orientation, and writes the panel out. The panel's own dimensions
/// are the device's: 1680x1264, landscape, whichever way up the device is.
///
/// The two landscape tokens produce the same picture as the portrait the
/// launcher was already in, and that is the behaviour rather than a limitation
/// of the harness: the launcher has no landscape layout and holds what it has.
/// The line it prints says which happened.
fn shoot_orientation(
    window: &Rc<MinimalSoftwareWindow>,
    buf: &RefCell<Vec<Rgb565Pixel>>,
    dir: &str,
    held: fb::Rotation,
    token: &str,
) -> fb::Rotation {
    const PX: usize = 1680;
    const PY: usize = 1264;

    let o = orient::parse(token).expect("the four tokens are the daemon's own");
    let rotation = o.rotation().unwrap_or(held);
    if o.rotation().is_none() {
        println!(
            "  {token}: the launcher has no landscape layout, so it holds {rotation:?}"
        );
    }

    // Two passes, as `shoot` does and for the same reason: the first settles
    // layout and the second patches what the settling moved.
    for _ in 0..2 {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            let mut b = buf.borrow_mut();
            r.render(&mut b[..], W);
        });
    }

    let mut mem = vec![0u8; PX * PY * 2];
    {
        // SAFETY: `mem` is a local that outlives the Framebuffer, which is the
        // one thing over_slice asks for.
        let panel = unsafe { fb::Framebuffer::over_slice(PX, PY, 16, rotation, &mut mem) };
        // Through the launcher's own paint scope, which is now the only way to
        // put a pixel on a panel. On this stand-in the update is recorded
        // rather than issued; what the shot is about is the blit underneath
        // it, which is unchanged.
        panel.paint(
            refresh::for_reason(refresh::Reason::ScreenChange),
            |paint| paint.frame(&buf.borrow(), W),
        );
    }

    let px: Vec<Rgb565Pixel> = mem
        .chunks_exact(2)
        .map(|c| Rgb565Pixel(u16::from_le_bytes([c[0], c[1]])))
        .collect();
    let path = std::path::Path::new(dir).join(format!("orientation-{token}.bmp"));
    match write_bmp_sized(&path, &px, PX, PY) {
        Ok(()) => println!("{}", path.display()),
        Err(e) => eprintln!("{}: {e}", path.display()),
    }
    rotation
}

/// The apps that are actually in this repository's image, in the order the
/// launcher would find them.
fn installed() -> Vec<apps::InstalledApp> {
    // ONE MORE `..` SINCE ROUND 50: the manifest directory is this
    // crate's now, and this crate sits one level under the
    // workspace root.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../apps");
    let dir = dir.canonicalize().unwrap_or(dir);
    // apps::offered, not apps::scan_apps: the grid the device draws has the
    // built-in Terminal in it as well as whatever is under mainline/apps, and
    // a harness that showed one and not the other would be understating what
    // the device has by exactly the amount it used to overstate it.
    let found = apps::offered(&[dir.as_path()]);
    // Loud, and fatal. A preview run that quietly produced an empty home
    // screen because it could not find mainline/apps would be the same class
    // of lie this harness is being fixed for. The Terminal alone is not
    // enough: it is always there, so it would mask a missing app tree.
    let from_disk = found.iter().filter(|a| !a.builtin).count();
    assert!(
        from_disk > 0,
        "no apps under {} - the preview would show a home screen this device \
         does not have",
        dir.display()
    );
    found
}

/// The rows My Apps draws, which is not the same thing as the app list.
///
/// THROUGH `apps::visible`, EXACTLY AS libra2-launcher/src/lib.rs's own publisher is. A system
/// app is registered in full and is not a row - round 21 made our reader one -
/// and this harness drew it as a tile anyway from round 21 until round 24,
/// because it mapped the whole list. That is the fault this file's own header
/// is about, found in the file that describes it: every My Apps shot in that
/// span showed a screen with an app on it that the device does not put there.
fn app_model(ui: &MainWindow, list: &[apps::InstalledApp]) -> Vec<apps::Listing> {
    let shown = apps::visible(list);
    let hidden = list.len() - shown.len();
    if hidden > 0 {
        println!(
            "  {} of them are rows; {hidden} is a system app and is registered without \
             being one",
            shown.len()
        );
    }
    // Through the launcher's own row and the launcher's own publisher, not a
    // copy of either: `apps::listing` composes the caps category and the line
    // under it, and `appsview::publish` cuts the tab and the page (rounds 24 and
    // 40d). The card directory this asks about is not there, so a probe's line
    // is its version or "Built in", which is what a device the build made says
    // and, since round 41a, is no longer the caps category over again.
    let rows: Vec<apps::Listing> = shown
        .iter()
        .filter_map(|i| list.get(*i))
        .map(|a| apps::listing(a, &apps::card_apps_dir()))
        .collect();
    for tab in apps::tabs(&rows.iter().map(|l| l.category).collect::<Vec<_>>()) {
        println!(
            "  tab {}: {}",
            tab.label(),
            apps::on_tab(&rows, tab)
                .iter()
                .filter_map(|i| rows.get(*i))
                .map(|l| l.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    appsview::publish(ui, &rows, apps::Tab::All, 0);
    rows
}

/// The same, for a made-up arrangement rather than what is installed.
///
/// The names are OBVIOUSLY not apps. That is the point: these shots exist to
/// check that a page of five rows is a page of five rows and that a long name
/// elides, and naming the probes "Files" and "Terminal" is how this harness
/// came to be showing the owner two apps that do not exist. A row labelled
/// "App 5" cannot be mistaken for the device.
fn probe_model(
    ui: &MainWindow,
    list: &[(&str, apps::Category)],
    tab: apps::Tab,
    page: usize,
) -> Vec<apps::Listing> {
    let rows: Vec<apps::Listing> = list
        .iter()
        .enumerate()
        .map(|(i, (name, category))| apps::Listing {
            name: (*name).to_string(),
            blurb: "A layout probe".to_string(),
            category: *category,
            icon: (i as i32) % 4,
            meta: apps::meta_of("", None),
        })
        .collect();
    appsview::publish(ui, &rows, tab, page);
    rows
}

/// A card's worth of files.
///
/// REPRESENTATIVE, and legitimately so: what is on a reader's card is theirs,
/// not the image's, so the harness has to supply some or there is no listing
/// to look at. The mix is deliberate - folders, formats KOReader's manifest
/// claims, one it does not, a name too long for the row, and a file with no
/// extension at all - because each of those draws differently.
fn card() -> slint::ModelRc<FileEntry> {
    // The right-hand column is the type and the size since round 9e, which is
    // what stock puts there (IMG_2527). It is composed by
    // files::Entry::right_column on the device; here it is written out, and
    // the shape it is written in is the shape that function produces - which
    // is checked over a fixture listing in libra2-ui/src/files.rs rather than here.
    // BOOKS AND ONLY BOOKS since round 26. Manage books shows the library's
    // own books, every indexed file with the folders flattened, so there is no
    // folder row, no card root and no file the library does not carry. The
    // folder tree that used to be here is the Files app now.
    let rows: Vec<(&str, bool, &str, bool)> = vec![
        ("A Wizard of Earthsea.epub", false, "EPUB \u{b7} 412 KB", true),
        ("Andromache.epub", false, "EPUB \u{b7} 180 KB", true),
        ("Fragments of the Lost Writings of Proclus.epub", false, "EPUB \u{b7} 1.1 MB", true),
        ("Regime Change.epub", false, "EPUB \u{b7} 2.3 MB", true),
        ("shakespeare-sonnets.txt", false, "TXT \u{b7} 9 KB", true),
        ("The Left Hand of Darkness.epub", false, "EPUB \u{b7} 534 KB", true),
        ("scan-of-a-map.pdf", false, "PDF \u{b7} 18.4 MB", true),
        ("moby-dick.epub", false, "EPUB \u{b7} 1.4 MB", true),
        ("the-odyssey.epub", false, "EPUB \u{b7} 902 KB", true),
        ("winter-notes.txt", false, "TXT \u{b7} 12 KB", true),
    ];
    slint::ModelRc::new(slint::VecModel::from(
        rows.into_iter()
            .map(|(name, is_dir, meta, claimed)| FileEntry {
                name: name.into(),
                is_dir,
                meta: meta.into(),
                claimed,
            })
            .collect::<Vec<_>>(),
    ))
}

/// The moment every shot in this file is taken at, and the moment the image it
/// is pretending to be was built.
///
/// One pair for the whole harness: the clock, the weather's "as of" line and
/// the update page all resolve against these, so nothing in a shot can be out
/// of step with anything else in the same shot.
const BUILT: i64 = 1_788_220_800; // 2026-09-01T00:00:00Z
const NOW: i64 = 1_788_342_060; // 2026-09-02T09:41:00Z


fn main() -> Result<(), String> {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "/out/preview".into());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(HostPlatform {
        window: window.clone(),
        start: Instant::now(),
    }))
    .map_err(|e| format!("{e:?}"))?;
    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));

    let ui = MainWindow::new().map_err(|e| format!("{e:?}"))?;

    // A focused visual check, independent of historic stock-image comparisons.
    // Fixture screens, not photographs of a connected device.
    if std::env::args().any(|arg| arg == "--section-headings") {
        ui.show().map_err(|e| e.to_string())?;
        let buf = RefCell::new(vec![Rgb565Pixel(0xffff); W * H]);
        for dark in [false, true] {
            ui.global::<Appearance>().set_dark(dark);
            for screen in ["power", "wifi", "appearance", "device"] {
                ui.set_screen(screen.into());
                shoot(&window, &buf, &ui, &dir, &format!("heading-{screen}-{dark}"));
            }
        }
        ui.global::<Appearance>().set_dark(false);
        ui.hide().map_err(|e| e.to_string())?;
        let win = readerui::ReaderWindow::new().map_err(|e| e.to_string())?;
        win.show().map_err(|e| e.to_string())?;
        use libra2_ui::platform::PageButtons;
        for (w, h, buttons) in [
            (1264usize, 1680usize, PageButtons::Side),
            (1404, 1872, PageButtons::Bottom),
            (1404, 1872, PageButtons::None),
        ] {
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            let buf = RefCell::new(vec![Rgb565Pixel(0xffff); w * h]);
            let mut state = reader_at_109(w, h);
            state.page_buttons = buttons;
            state.conf.bars = true;
            state.settings = true;
            for page in 0..3 {
                state.set_page = page;
                shoot_one(&window, &win, &buf, &state, &dir,
                    &format!("heading-reader-{w}-{buttons:?}-{page}"));
            }
            state.settings = false;
            state.panel = view::Panel::Advanced;
            shoot_one(&window, &win, &buf, &state, &dir,
                &format!("heading-advanced-{w}-{buttons:?}"));
            state.panel = view::Panel::Margins;
            shoot_one(&window, &win, &buf, &state, &dir,
                &format!("heading-margins-{w}-{buttons:?}"));
            state.panel = view::Panel::None;
            state.stats = true;
            shoot_one(&window, &win, &buf, &state, &dir,
                &format!("heading-statistics-{w}-{buttons:?}"));
            state.stats = false;
            state.sheet = sheets::Sheet::Search;
            state.search.recent = vec!["A previous search".to_string()];
            shoot_one(&window, &win, &buf, &state, &dir,
                &format!("heading-search-{w}-{buttons:?}"));
        }
        return Ok(());
    }

    // --- what is actually installed -----------------------------------------
    let installed = installed();
    println!("apps the grid offers: {}", installed.len());
    for a in &installed {
        println!(
            "  {} (icon {}, opens {:?}){}",
            a.name,
            a.icon,
            a.opens,
            if a.builtin { " - built in, not under mainline/apps" } else { "" }
        );
    }
    app_model(&ui, &installed);

    // THE APP TILE'S STYLE (round 35), published the way libra2-launcher/src/lib.rs publishes
    // it: the key the tile draws from, the four names the row offers and which
    // of them carries the tick, all out of prefs::TileStyle. A harness that
    // typed the four names in would be a harness that could show a chooser the
    // device does not have.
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
    // The shipping default, which is what every shot but this round's four is
    // taken in.
    publish_tiles(&ui, prefs::TileStyle::Ink);

    // HOME'S OWN CONTENT (round 21). The two app cells are gone with the
    // ruling of 4 September, and what is here is stock's arrangement: a row of
    // the books the system reader has open, the My Books stack, and two cards
    // under a hairline.
    //
    // The books are REPRESENTATIVE, which is what this harness is for: they
    // are a reader's, not the image's, and there is no card here to read one
    // off. They are composed through recents::publish_books, which is the
    // launcher's own publisher, so every word in them - `14% Read`,
    // `29 BOOKS`, the empty-state sentence - is written by the code the device
    // runs. The plates come from probe_cover, for the reason the face shots
    // use it: this harness has no engine, so a picture that looked like
    // artwork would be a picture nobody could tell from a bug.
    // ROUND 39B: THE ROW'S FIXTURES ARE JACKETS, at the two aspects the
    // carousel's already are. The reader writes `<sha>.thumb.pgm` at the
    // jacket's own size now, so a fixture that was a jacket centred on a paper
    // card would say the frame hugs the card - which is exactly the defect this
    // round removes. Two aspects rather than one, because the whole claim is
    // that four plates of different widths still line up in four columns.
    let home_books = |n: usize| -> Vec<recents::Recent> {
        let jackets = [probe_jacket(0.65), probe_jacket(0.75)];
        (0..n)
            .map(|i| recents::Recent {
                new: false,
                stem: format!("{i:064x}"),
                path: std::path::PathBuf::from("/mnt/onboard/books/regime-change.epub"),
                title: "Regime Change".into(),
                author: "Maggie Haberman, Jonathan Swan".into(),
                percent: (14 + i as u32 * 9).min(100),
                finished: false,
                at: NOW - i as i64 * 3600,
                thumb: Some(jackets[i % 2].clone()),
            })
            .collect()
    };
    recents::publish_books(&ui, &home_books(1), 29, &recents::Plates::none());

    // THE WI-FI STATE, out of the helper's own recorded output.
    //
    // Not a list typed into this harness. fixtures/wifi-scan.txt is what
    // `libra2-wifi scan` writes on a working unit, wifi::parse_scan reads it
    // and wifi::publish draws it, so every row below - the fan, the lock, the
    // fold of a mesh into one line, the hidden network that is not offered -
    // is composed by the code the device runs. A harness that typed four names
    // into a property would be showing a design rather than a screen.
    //
    // Representative, and a working Libra 2 really does list its neighbours
    // here. The development unit's radio is dead silicon (DEVIATIONS 228) and
    // that is one unit's hardware fault, not a property of the product, so
    // nothing in this harness or in the UI is designed around it.
    //
    // The four that survive the fold come out at four different fans - 3, 2, 1
    // and 0 - which is the whole range IcWifi can draw, so one shot proves all
    // four.
    let mut net = wifi::Page::new();
    net.began(wifi::Job::Status);
    net.finished(true, include_str!("../fixtures/wifi-status-connected.txt"), "");
    net.began(wifi::Job::Scan);
    net.finished(true, include_str!("../fixtures/wifi-scan.txt"), "");
    net.began(wifi::Job::Known);
    net.finished(true, include_str!("../fixtures/wifi-known.txt"), "");
    wifi::publish(&ui, &net);
    // Everything the shipped UI now defaults to "unknown" is supplied HERE.
    // Invented content belongs in the harness, not in the .slint: the reason
    // these defaults were emptied is that a plausible default is
    // indistinguishable from a measurement once it is on the glass.
    // THE CLOCK IS COMPOSED BY THE LAUNCHER'S OWN PUBLISHER, at a stated
    // moment, out of the zone table the device ships. Round 9a: what is in the
    // corner of every shot below is what clock::publish makes of 09:41 UTC on
    // 2 September 2026 in Europe/London, which is 10:41 with the hour of
    // British summer time in it. A harness that typed "9:41" into the property
    // - which this one did until round 9a - would be showing a clock this code
    // might not produce.
    let mut timepiece = clock::Page::new();
    timepiece.chosen = "Europe/London".into();
    clock::publish(&ui, &timepiece, NOW, Some(BUILT));
    ui.set_battery(72);
    // The pack's own status word, which the battery card shows beside the
    // percentage. "Discharging" is what a Libra 2 off the cable reports; the
    // harness supplies it for the same reason it supplies the percentage.
    ui.set_battery_status("Discharging".into());
    ui.set_runtime("about 9 days".into());
    // The label the release file now produces, and the commit beside it.
    // Representative, and in the harness where invented content belongs: the
    // shape is format_build_label's, the numbers are a stand-in for whatever
    // the image being flashed happens to carry.
    ui.set_version("0.7.0 (build 152)".into());
    // The product's name, out of the one file that holds it. The harness reads
    // it from the tree rather than from a rootfs it is not running on, and it
    // is read rather than typed for the reason main.rs reads it: a rename must
    // leave nothing stale behind (tests/36).
    {
        let name = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../br2-external/board/kobo/libra2/rootfs-overlay")
            .join("usr/share/libra2-linux/os-name");
        match std::fs::read_to_string(&name) {
            Ok(text) => ui.set_os_name(text.trim().into()),
            Err(e) => panic!("{}: {e}", name.display()),
        }
    }
    ui.set_commit("a1b9f0c".into());
    ui.set_kernel("7.1.10".into());
    ui.set_orientation("Portrait, buttons right".into());
    // The two idle timer rows, composed by libra2-launcher/src/power.rs from a power.conf a
    // reader could have. Representative content in the harness, where it
    // belongs, and read through the shipped parser rather than typed in: the
    // shot cannot show a value the device would not show, and the lists cannot
    // offer an option the file has no spelling for. The fixture leaves
    // idle_minutes commented out, so the sleep row is the built-in ten minutes
    // and the power-off row is the two hours somebody set.
    power::publish_timers(
        &ui,
        &power::Timers::parse(include_str!("../fixtures/power.conf")),
    );
    ui.set_frontlight_on(true);
    ui.set_brightness(0.40);
    // 40% and 15% are the mockup's own numbers (docs/design/6b/frontlight.png).
    // warmth-available is what the shipped UI defaults to false, supplied here
    // for the same reason the battery percentage is: representative content
    // belongs in the harness, and the harness is standing in for a device with
    // both AW99703 channels bound.
    ui.set_warmth(0.15);
    ui.set_warmth_available(true);
    // U+2022 BULLET, which is what sysfs::mask_serial actually writes, and which
    // the shipped fonts actually have a glyph for. See sysfs::MASK.
    // The BLACK CIRCLE this used to use is embedded by the compiler but is in
    // none of the three fonts we ship, so the masked half rendered as a blank
    // gap in every shot. Two conditions, not one: embedded AND drawable.
    ui.set_serial("N4182B7\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}".into());
    // The address a cabled device really does answer on (USB_NET_ADDR in
    // layout.conf). Representative content, in the harness where it belongs:
    // on the device this row reads whatever usb0 holds, up to and including
    // "no usb0".
    ui.set_ssh("root@192.168.2.2".into());
    ui.set_books_size("4.6 GB".into());
    ui.set_system_size("0.3 GB".into());
    ui.set_free_size("24.1 GB".into());
    ui.set_used_fraction(0.17);
    ui.set_storage_ready(true);
    ui.set_wifi_name("Sputnik-2.4".into());
    ui.set_wifi_on(true);

    // Manage books' listing. See card() for why this one is representative
    // rather than invented.
    ui.set_manage_entries(card());
    ui.set_manage_mounted(true);
    ui.set_manage_pages(2);

    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); W * H]);

    // Every destination in the navigation bar, and every settings page under
    // it. Four bar items now: home, library, apps, settings.
    // --- the weather, before the first shot ---------------------------------
    //
    // The SHIPPING state: no place chosen, so the cell says "Set your
    // location" and the settings page is empty. That is what a fresh device
    // shows and it is what belongs in the plain "home" and "weather-setup"
    // shots below; the states with a reading in them are further down, each
    // shot on purpose and each named after the state it is in.
    //
    // 2026-09-02T09:41:00Z, an hour and a bit after the checked-in response
    // was fetched, with the build date the day before. Representative content,
    // in the harness where it belongs: on the device both come from the clock
    // and the release file. Declared at the top of main so the clock, the
    // weather and the update page are all shot at one moment.
    let forecast = weather::parse(include_str!("../fixtures/open-meteo-forecast.json"))
        .expect("the checked-in response is a forecast");
    let waddesdon =
        weather::Place { name: "Waddesdon".into(), lat: 51.845, lon: -0.943 };
    // AND THE CARD IT LANDS IN, exactly as libra2-launcher/src/lib.rs's own wrapper does: the
    // weather is one of Home's two cards since round 21, and which slot it is
    // in is home.conf's. The reading total beside it is representative, in the
    // harness where representative content belongs, and it is put through
    // recents::publish_cards so its words are composed by the device's code.
    let publish_weather = |state: &weather::State, units, hits: &[weather::Hit], notice| {
        weather::publish(&ui, state, units, hits, notice, NOW, Some(BUILT));
        recents::publish_cards(
            &ui,
            [prefs::Card::Weather, prefs::Card::Stats],
            &recents::Stats { seconds: 15960, books: 9, finished: 3, week: Some(15_120) },
        );
    };
    publish_weather(&weather::State::NoLocation, weather::Units::Metric, &[], "");

    let screens = [
        "home", "library", "manage", "apps", "settings", "frontlight", "wifi", "wifi-join",
        "wifi-edit", "bluetooth",
        // "sleep" is not in this list any more, and round 14j is why: what a
        // sleeping device wears is a picture composed in libra2-ui/src/face.rs, and the
        // name now routes an empty sheet of paper with nothing on it. The
        // faces themselves are shot at the foot of this file.
        "weather-setup", "power", "device", "about", "language",
    ];

    // The four bar shots are measured as they are taken, because the buffer is
    // the previous frame by the time the next one is drawn. See
    // nav_active_glyph_fills for what the numbers have to say.
    let mut nav_ink: Vec<(&str, [usize; NAV_ITEMS])> = Vec::new();
    for name in screens {
        ui.set_screen(name.into());
        ui.set_open_card("".into());
        shoot(&window, &buf, &ui, &dir, name);
        if let Some(ink) = nav_glyph_ink(&buf, name) {
            nav_ink.push((name, ink));
        }
    }
    nav_active_glyph_fills(&nav_ink);

    // --- Home's row, in the states it has (round 21) ------------------------
    //
    // The plain "home" shot above is a device with one book in progress, which
    // is what screen_012 shows and what the preview's band comparison at the
    // foot of this file is measured against. These are the others: four books
    // across, a book with no artwork at all, and a device that has read
    // nothing, whose slot says so in IMG_2517's own sentence.
    {
        ui.set_screen("home".into());
        ui.set_open_card("".into());
        ui.set_launch_notice("".into());

        recents::publish_books(&ui, &home_books(4), 29, &recents::Plates::none());
        shoot(&window, &buf, &ui, &dir, "home-four-books");

        let mut none = home_books(1);
        none[0].thumb = None;
        recents::publish_books(&ui, &none, 29, &recents::Plates::none());
        shoot(&window, &buf, &ui, &dir, "home-book-no-cover");

        recents::publish_books(&ui, &[], 0, &recents::Plates::none());
        shoot(&window, &buf, &ui, &dir, "home-no-books");

        // And the long-press menu on the first book, where libra2-launcher/src/lib.rs's own
        // `home::menu_at` puts it.
        recents::publish_books(&ui, &home_books(4), 29, &recents::Plates::none());
        let rows: Vec<slint::SharedString> =
            home::MENU.iter().map(|w| (*w).into()).collect();
        ui.set_menu_rows(slint::ModelRc::new(slint::VecModel::from(rows.clone())));
        let (mx, my, notch_left) = home::menu_at(0, home::MENU.len());
        ui.set_menu_x(mx);
        ui.set_menu_y(my);
        ui.set_menu_notch_left(notch_left);
        ui.set_menu_open(true);
        shoot(&window, &buf, &ui, &dir, "home-menu");

        // And on the last book of the row, where the box would run off the
        // margin and turns over to the other side of the cover.
        let (mx, my, notch_left) = home::menu_at(3, home::MENU.len());
        ui.set_menu_x(mx);
        ui.set_menu_y(my);
        ui.set_menu_notch_left(notch_left);
        shoot(&window, &buf, &ui, &dir, "home-menu-left");
        ui.set_menu_open(false);

        // AND THE FRAME THE BAND COMPARISON IS TAKEN FROM: one book at 14 per
        // cent and 29 on the card, which is exactly the device screen_012 was
        // captured on. Every number in ui/theme.slint was measured off that
        // file, and this is where the render is held to them.
        let mut one = home_books(1);
        one[0].percent = 14;
        recents::publish_books(&ui, &one, 29, &recents::Plates::none());
        // AND A TWO-LINE HEADLINE ON THE LEFT CARD, because stock's two both
        // carry one and a card that wrapped where stock's does not would put
        // this comparison's bands one out for the rest of the screen. A place
        // and a fresh reading is what makes ours wrap, and it is a state this
        // device really has.
        publish_weather(
            &weather::State::Reading {
                place: waddesdon.clone(),
                forecast: forecast.clone(),
                age: weather::Age::Seconds(11 * 60),
            },
            weather::Units::Metric,
            &[],
            "",
        );
        // AND THE LIFETIME LINE ON THE RIGHT CARD, for the same reason the
        // left one wraps: round 22 gave this card a second sentence, `4 h 12
        // min this week`, and it is a good deal shorter than stock's headline
        // on screen_012 - which runs to the card's own edge. This comparison
        // is about where our boxes are, so it is shot with the longer of our
        // two sentences; the week is what `home-stats` below shows, and the
        // words themselves are held by the crate's own tests.
        recents::publish_cards(
            &ui,
            [prefs::Card::Weather, prefs::Card::Stats],
            &recents::Stats { seconds: 15960, books: 9, finished: 3, week: None },
        );
        shoot(&window, &buf, &ui, &dir, "home-stock");
        let home_differences = home_against_stock(&buf, W, H, 30);
        println!("  Home against screen_012: {home_differences} band(s) differ");
        // AND THE COPY MY APPS IS COMPARED AGAINST, taken here rather than
        // rendered again later: this is the frame the line above just held to
        // stock's own rows, so anything measured off it is measured off a
        // frame whose differences from stock are already on the record.


        recents::publish_books(&ui, &home_books(1), 29, &recents::Plates::none());
    }

    // --- Home's second layout, the Read carousel (round 39) -----------------
    //
    // The three states the brief names, and the menu on the hero. Every plate
    // is placed by ui/theme.slint out of libra2-launcher/src/home.rs's own block, and the
    // three books are composed by recents::publish_carousel, which is the
    // publisher the device runs: a harness that filled the three slots itself
    // would be showing an arrangement nobody ships.
    {
        ui.set_screen("home".into());
        ui.set_open_card("".into());
        ui.set_launch_notice("".into());
        ui.set_home_carousel(true);

        // THE BOOKS HERE CARRY JACKETS OF TWO DIFFERENT ASPECTS, 0.65 and 0.75,
        // because the whole of this layout's plate rule is that the frame hugs
        // the cover: three plates of one aspect would show a row that is right
        // and prove nothing about it. They alternate, so every shot below has
        // both widths on it.
        let carousel_books = |n: usize| -> Vec<recents::Recent> {
            let jackets = [probe_jacket(0.65), probe_jacket(0.75)];
            let mut out = home_books(n);
            for (i, b) in out.iter_mut().enumerate() {
                b.thumb = Some(jackets[i % 2].clone());
            }
            out
        };

        // Three books, standing on the middle one, which is the state with a
        // neighbour on each side: a 0.75 hero between two 0.65 neighbours.
        let books = carousel_books(3);
        recents::publish_carousel(&ui, &books, 1, &recents::Plates::none());
        shoot(&window, &buf, &ui, &dir, "carousel");

        // THE SAME THREE STANDING ON THE FIRST, which is the frame a reader
        // opens Home on and the shot round 39c was called for: the row is a
        // ring from three books up, so the slot before the first book carries
        // the LAST book rather than paper and there are three covers here too.
        // A 0.65 hero with the 0.75 second book after it and the 0.65 third
        // before it.
        recents::publish_carousel(&ui, &books, 0, &recents::Plates::none());
        shoot(&window, &buf, &ui, &dir, "carousel-first");

        // Two books, which is the one length that is NOT a ring: the single
        // neighbour is on the right at the first book and on the left at the
        // second, because one book cannot be drawn on both sides of the hero.
        let pair = carousel_books(2);
        recents::publish_carousel(&ui, &pair, 0, &recents::Plates::none());
        shoot(&window, &buf, &ui, &dir, "carousel-two-books");

        // A book with no artwork at all, which gets the book glyph exactly as
        // the stock row's plate does - and, having no cover to hug, the plate's
        // own 514 by 680 between two neighbours that are their jackets' width.
        let mut none = carousel_books(3);
        none[1].thumb = None;
        recents::publish_carousel(&ui, &none, 1, &recents::Plates::none());
        shoot(&window, &buf, &ui, &dir, "carousel-no-cover");

        // One book: the hero alone.
        recents::publish_carousel(&ui, &carousel_books(1), 0, &recents::Plates::none());
        shoot(&window, &buf, &ui, &dir, "carousel-one-book");

        // And none at all, whose hero slot carries IMG_2517's own sentence.
        recents::publish_carousel(&ui, &[], 0, &recents::Plates::none());
        shoot(&window, &buf, &ui, &dir, "carousel-no-books");

        // The long-press menu, where libra2-launcher/src/home.rs's carousel_menu_at puts it:
        // centred on the hero, with no notch, because there is no room beside
        // a 514 px plate for stock's own arrangement and a notch drawn over
        // the cover it points at would point at nothing.
        recents::publish_carousel(&ui, &books, 1, &recents::Plates::none());
        let rows: Vec<slint::SharedString> =
            home::MENU.iter().map(|w| (*w).into()).collect();
        ui.set_menu_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
        let (mx, my) = home::carousel_menu_at(home::MENU.len());
        ui.set_menu_x(mx);
        ui.set_menu_y(my);
        ui.set_menu_notch(false);
        ui.set_menu_open(true);
        shoot(&window, &buf, &ui, &dir, "carousel-menu");
        ui.set_menu_open(false);
        ui.set_menu_notch(true);

        // --- and the wide carousel, the third layout (round 39d) -----------
        //
        // The same row with a second neighbour on each side. THREE ASPECTS
        // RATHER THAN TWO, cycling, because this row has five plates on it and
        // two widths would leave a pair of them matching by accident: the
        // shots have to show that each of the five frames is its own cover's
        // outline at its own height.
        let wide_books = |n: usize| -> Vec<recents::Recent> {
            let jackets = [probe_jacket(0.65), probe_jacket(0.75), probe_jacket(0.70)];
            let mut out = home_books(n);
            for (i, b) in out.iter_mut().enumerate() {
                b.thumb = Some(jackets[i % 3].clone());
            }
            out
        };
        ui.set_home_carousel_wide(true);

        // EIGHT BOOKS, standing on the first, which is the frame a reader
        // opens Home on: the row is a ring, so the two slots before the first
        // book carry the last two and all five slots have a cover in them.
        let eight = wide_books(8);
        recents::publish_carousel(&ui, &eight, 0, &recents::Plates::none());
        shoot(&window, &buf, &ui, &dir, "wide-carousel");

        // FOUR BOOKS, which is the length that leaves the outer right slot
        // empty: a fifth plate there could only be a book already on the page.
        recents::publish_carousel(&ui, &wide_books(4), 0, &recents::Plates::none());
        shoot(&window, &buf, &ui, &dir, "wide-carousel-four");

        // And ONE: the hero alone, with its title and its percentage under it.
        recents::publish_carousel(&ui, &wide_books(1), 0, &recents::Plates::none());
        shoot(&window, &buf, &ui, &dir, "wide-carousel-one-book");

        ui.set_home_carousel_wide(false);
        ui.set_home_carousel(false);
        recents::publish_books(&ui, &home_books(1), 29, &recents::Plates::none());
    }

    // --- the hand-over card -------------------------------------------------
    //
    // The last frame the launcher draws before an app has the panel, and the
    // frame the glass then holds for the five seconds the app takes to draw
    // its first one (DEVIATIONS 350 and 356). It is shot with the screen name
    // libra2-launcher/src/handover.rs owns and the sentence libra2-launcher/src/handover.rs composes, from the
    // name in the manifest this repository ships - so this harness cannot show
    // a card for an app that does not exist, which is the rule its own header
    // is about.
    if let Some(a) = installed.iter().find(|a| !a.builtin) {
        handover::publish(&ui, &a.name);
        shoot(&window, &buf, &ui, &dir, "handover");
    } else {
        // Loud rather than a missing shot. An app tree with nothing but the
        // built-in Terminal in it is a real state, and it is one where nobody
        // would notice this shot had quietly stopped being taken.
        eprintln!(
            "handover: nothing is installed under mainline/apps, so there is no card to shoot"
        );
    }

    // --- the sleeping device is NOT shot here, and round 14j is why --------
    //
    // There were two shots at this point: the reviewed text card with a book
    // in it, and the same card as pm's request actually produced it. Both are
    // gone with the card. The frame a sleeping device holds is a composed
    // greymap and not a scene, so it is shot where the other faces are, at the
    // foot of this file, off the same libra2-ui/src/face.rs the device runs.
    ui.set_battery(72);
    ui.set_screen("home".into());

    // A press, because round 9e's choosers are a state a screen holds rather
    // than a property Rust publishes. That is deliberate - a chooser is open
    // for as long as a finger is deciding, which is nothing the device needs
    // to know - and it means the only honest way to shoot one open is to open
    // it the way a reader does.
    let press = |x: f32, y: f32| {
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

    // --- the two settings pages that page, and a chooser open on each -------
    //
    // Round 9e's four new rows are all here: the chooser closed, the chooser
    // open with its box inverted, the tick beside the current option, and the
    // tick box at its new weight.
    ui.set_screen("settings".into());
    ui.set_screen("power".into());
    press(632.0, 752.0);
    shoot(&window, &buf, &ui, &dir, "power-sleep-open");
    press(200.0, 1400.0);

    // The other timer, and its list is a different length with the tick in a
    // different place, so the two are shot rather than one standing in for
    // both. The fixture's two hours is the ticked one here.
    ui.set_screen("settings".into());
    ui.set_screen("power".into());
    press(632.0, 856.0);
    shoot(&window, &buf, &ui, &dir, "power-off-open");
    press(200.0, 400.0);

    // And the line libra2-powerd leaves when there is no daemon to ask, which
    // is every device on this image while S45libra2-power is a stub. It is not
    // a failed setting and the shot is here so that the sentence saying so is
    // reviewed rather than only tested. The words are the daemon's own,
    // through the same power::reason main.rs calls.
    ui.set_screen("settings".into());
    ui.set_screen("power".into());
    ui.set_power_notice(
        power::reason(
            "2026-09-02T20:14:03 powerd: no libra2-powerd is running, so there is nothing to ask\n",
        )
        .into(),
    );
    shoot(&window, &buf, &ui, &dir, "power-notice");
    ui.set_power_notice("".into());

    ui.set_screen("settings".into());
    ui.set_screen("language".into());
    press(632.0, 442.0);
    shoot(&window, &buf, &ui, &dir, "language-open");
    press(200.0, 1400.0);

    ui.set_screen("settings".into());
    ui.set_screen("device".into());
    press(1120.0, 1360.0);
    shoot(&window, &buf, &ui, &dir, "device-2");

    // And the App tiles row with its list down (round 35), which is the third
    // row on the SCREEN band and the only chooser on this page with four names
    // in it. The box is 470 wide rather than 390 because `Ink plate, bold
    // glyph` does not fit in 390, and this is the shot that says so.
    press(632.0, 650.0);
    shoot(&window, &buf, &ui, &dir, "device-2-app-tiles");
    press(200.0, 1400.0);

    // And the Home layout row with its list down (rounds 39 and 39d), the
    // fourth row on the same band. THREE names since this round, in the
    // ordinary 390 box, published out of prefs::Layout so the shot cannot
    // offer a layout home.conf has no word for. The box is three rows of 94
    // now, 764 to 1046, so it lies over the storage bar the way the app
    // tiles' four-name list already does.
    ui.set_home_layout_options(slint::ModelRc::new(slint::VecModel::from(
        prefs::Layout::titles()
            .iter()
            .map(|t| slint::SharedString::from(*t))
            .collect::<Vec<_>>(),
    )));
    ui.set_home_layout_current(prefs::Layout::Stock.index());
    press(632.0, 754.0);
    shoot(&window, &buf, &ui, &dir, "device-2-home-layout");
    press(200.0, 1400.0);

    // --- My Library's two chips ---------------------------------------------
    //
    // Both lists come from libra2-ui/src/files.rs, which owns them, so the shot cannot
    // show an option the device does not offer.
    ui.set_screen("manage".into());
    ui.set_open_card("".into());
    // The second page, which is what the two chevrons at the foot page to.
    ui.set_manage_page(1);
    shoot(&window, &buf, &ui, &dir, "manage-page-2");
    ui.set_manage_page(0);

    // Something refused to happen, in words, where the reader is looking.
    ui.set_manage_notice(
        "That file changed since the list was drawn. Nothing was deleted.".into(),
    );
    shoot(&window, &buf, &ui, &dir, "manage-notice");
    ui.set_manage_notice("".into());

    // The two empty states, which are different things and have to read
    // differently: a library with no books in it, and no card at all.
    {
        let kept = ui.get_manage_entries();
        ui.set_manage_entries(slint::ModelRc::new(slint::VecModel::<FileEntry>::from(vec![])));
        ui.set_manage_pages(1);
        shoot(&window, &buf, &ui, &dir, "manage-empty");
        ui.set_manage_mounted(false);
        shoot(&window, &buf, &ui, &dir, "manage-no-card");
        ui.set_manage_mounted(true);
        ui.set_manage_entries(kept);
        ui.set_manage_pages(2);
    }

    // The delete confirmation, over the listing. Delete is on the LEFT and
    // Keep on the right, which is the reversal argued in screens.slint: the
    // bin that opens this sits against the right-hand bezel.
    ui.set_confirm_name("The Left Hand of Darkness.epub".into());
    ui.set_confirm_is_dir(false);
    shoot(&window, &buf, &ui, &dir, "manage-confirm-delete");
    ui.set_confirm_name("".into());

    // My Library's own strip and first row, read off its own frame and kept
    // for the My Apps comparison further down (round 40d).
    let library_register: RefCell<Vec<Vec<(usize, usize, usize, usize)>>> =
        RefCell::new(Vec::new());

    // --- MY LIBRARY, AT PARITY WITH STOCK'S MY BOOKS (round 23) ------------
    //
    // Every state the screen has, and then the six band comparisons against
    // stock's own captures. Nothing here is this harness's arrangement: the
    // rows are cut and composed by libra2-launcher/src/library.rs and the menus are placed by
    // its own arithmetic.
    {
        let books = shelf_books();
        let colls = shelf_collections();
        ui.set_screen("library".into());
        ui.set_open_card("".into());

        let mut s = Shelf::new(&books);
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library");
        let list_differences = library_against_stock(&buf, W, H, "screen_002", 40);
        // AND THE RAIL, BAND BY BAND, AGAINST STOCK'S OWN (round 60b). The
        // band comparison above already walks this window, but it reads a
        // whole screen and the rail is three lines of it; this says the three
        // out loud, because they are what the round is.
        rail_against_stock(&buf, W, "screen_002");
        // AND THE SAME FRAME KEPT FOR MY APPS (round 40d). Its strip and its
        // first row are what My Apps' own are held to further down, because the
        // two screens are one register and stock has no My Apps to compare
        // either of them against.
        *library_register.borrow_mut() = register_bands(&buf, W);

        s.page = 1;
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library-page-2");
        s.page = 0;

        s.view = library::View::Cover;
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library-cover");
        let cover_differences = library_against_stock(&buf, W, H, "screen_003", 40);
        s.view = library::View::List;

        s.menu = "filter";
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library-filter");
        let filter_differences = library_against_stock(&buf, W, H, "fb-113542", 40);

        s.menu = "sort";
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library-sort");
        let sort_differences = library_against_stock(&buf, W, H, "fb-113721", 40);

        s.menu = "over";
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library-overflow");

        s.menu = "book";
        s.menu_row = 0;
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library-book-menu");

        s.view = library::View::Cover;
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library-tile-menu");
        let tile_menu_differences = library_against_stock(&buf, W, H, "fb-113749", 40);
        s.view = library::View::List;
        s.menu = "";

        // And the menu on the LAST row of a page, where the box would run off
        // the bottom of the glass and is held inside it instead.
        s.menu = "book";
        s.menu_row = library::LIST_ROWS - 1;
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library-book-menu-last");
        s.menu = "";
        s.menu_row = 0;

        s.tab = library::Tab::Authors;
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library-authors");
        let authors_differences = library_against_stock(&buf, W, H, "screen_004", 40);

        s.heading = "Alice Fenwick";
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library-one-author");
        s.heading = "";

        s.tab = library::Tab::Series;
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library-series");

        s.tab = library::Tab::Collections;
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library-collections");

        s.menu = "collection";
        s.menu_row = 0;
        publish_shelf(&ui, &s, &colls);
        shoot(&window, &buf, &ui, &dir, "library-collection-menu");
        s.menu = "";

        // A card with nothing on it, and a device with no card at all: two
        // different things, and each says its own sentence.
        s.tab = library::Tab::Books;
        let none: Vec<library::Book> = Vec::new();
        let empty = Shelf::new(&none);
        publish_shelf(&ui, &empty, &colls);
        shoot(&window, &buf, &ui, &dir, "library-empty");
        ui.set_library_mounted(false);
        shoot(&window, &buf, &ui, &dir, "library-no-card");

        // The two sheets.
        publish_shelf(&ui, &s, &colls);
        {
            let b = &books[0];
            let names = colls.holding(&b.path);
            let rows = library::details_rows(b, &names);
            ui.set_library_details(b.title.clone().into());
            ui.set_library_details_author(b.author.clone().into());
            ui.set_library_details_has_cover(true);
            // The same file the grid draws from, which since round 39b is the
            // jacket at its own size. The details sheet's own box is a measured
            // one and does not hug, so the picture is FITTED inside it and the
            // paper that used to be in the file is drawn round it here.
            ui.set_library_details_cover(face::image(&probe_jacket(0.65)));
            ui.set_library_details_synopsis(
                "A riveting account of a winter on the high moor, and of the people who \
                 stayed on it. From the author of Second Light."
                    .into(),
            );
            let labels: Vec<slint::SharedString> =
                rows.iter().map(|(k, _)| k.clone().into()).collect();
            let values: Vec<slint::SharedString> =
                rows.iter().map(|(_, v)| v.clone().into()).collect();
            ui.set_library_details_labels(slint::ModelRc::new(slint::VecModel::from(labels)));
            ui.set_library_details_values(slint::ModelRc::new(slint::VecModel::from(values)));
            ui.set_library_details_pane("synopsis".into());
            shoot(&window, &buf, &ui, &dir, "library-details");
            ui.set_library_details_pane("details".into());
            shoot(&window, &buf, &ui, &dir, "library-details-facts");
            ui.set_library_details("".into());
        }
        {
            let held = colls.get("Moorland").map(|c| c.books.clone()).unwrap_or_default();
            let all = library::arrange(&books, library::Filter::All, library::Sort::Recent);
            let cut = library::page_of(&all, 0, library::ADD_ROWS);
            let rows: Vec<LibraryRow> = cut
                .iter()
                .map(|b| {
                    let mut row = library::book_row(b, None, '\u{b7}');
                    row.ticked = held.contains(&b.path);
                    row
                })
                .collect();
            ui.set_library_add_to("Moorland".into());
            ui.set_library_add_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
            ui.set_library_add_counts(library::adding_line(0, 0).into());
            ui.set_library_add_page(0);
            ui.set_library_add_pages(library::pages(all.len(), library::ADD_ROWS) as i32);
            shoot(&window, &buf, &ui, &dir, "library-add-books");
            ui.set_library_add_to("".into());
        }

        println!(
            "  My Library against stock: list {list_differences}, cover \
             {cover_differences}, authors {authors_differences}, filter \
             {filter_differences}, sort {sort_differences}, tile menu \
             {tile_menu_differences}"
        );
        publish_shelf(&ui, &Shelf::new(&books), &colls);
    }

    // The Bluetooth card, off, which is the state the photograph shows and the
    // one the sentence used to sit in the middle of.
    ui.set_screen("home".into());
    ui.set_open_card("bt".into());
    shoot(&window, &buf, &ui, &dir, "card-bt");
    ui.set_open_card("".into());

    // THE BLUETOOTH PAGE WITH THE HELPER'S REFUSAL ON IT.
    //
    // The state a device installed without the harvested Realtek firmware
    // lands in, which is the one a reader will actually meet: the switch file
    // says on, nothing came up, and the line under the switch is
    // /usr/sbin/libra2-bt's own sentence rather than a guess of ours. Composed
    // by bt::publish out of a recorded refusal, so this shot cannot show words
    // the helper does not say.
    {
        let mut page = bt::Page::new();
        page.began(bt::Job::Switch(true));
        page.finished(
            false,
            "",
            "libra2-bt: the switch is on but bluetoothd is not answering.\n\
             Look at the Bluetooth log on the card for the reason; the usual one is the\n\
             missing Realtek firmware pair, which the installer harvests from the stock\n\
             rootfs.\n",
        );
        bt::publish(&ui, &page);
        ui.set_screen("bluetooth".into());
        shoot(&window, &buf, &ui, &dir, "bluetooth-refused");

        // AND THE LONGEST SENTENCE THIS PAGE CAN CARRY, which is the one
        // bt::Page::absent composes when there is no helper on the device at
        // all. It is 76 characters and does not fit the page's column on one
        // line, so it is the shot that proves round 16b's change to Para: it
        // wraps to a second line and the line advances by its own height.
        // Before that change it was drawn on one line and its tail went off
        // the right of the page.
        page.absent("libra2-bt");
        bt::publish(&ui, &page);
        shoot(&window, &buf, &ui, &dir, "bluetooth-no-helper");

        ui.set_bt_fault("".into());
        ui.set_bt_on(false);
        ui.set_screen("home".into());
    }

    // THE PAGE THAT SCANS (round 15c), in its three states.
    //
    // Every one of them is reached by DRIVING bt::Page with output recorded
    // from /usr/sbin/libra2-bt on the working unit, not by setting a property:
    // the merge, the sort, the fan each row draws and the band a device is in
    // are all decisions libra2-launcher/src/bt.rs makes, and a harness that made them itself
    // would be showing the owner a page this code cannot produce.
    {
        let status_on = include_str!("../fixtures/bt-status-on.txt");
        let scan = include_str!("../fixtures/bt-scan.txt");
        let scan_again = include_str!("../fixtures/bt-scan-again.txt");
        let paired = include_str!("../fixtures/bt-paired.txt");

        let mut page = bt::Page::new();
        page.opened();
        let job = page.next_job().expect("a visit asks what is true first");
        page.began(job);
        page.finished(true, status_on, "");
        let job = page.next_job().expect("and then what is paired");
        page.began(job);
        page.finished(true, "", "");

        // One: the radio is up, a cycle is running and nothing has answered
        // yet. Stock's own middle-of-the-page state, with its own words
        // (IMG_2636): the spinner, "Scanning...", and the sentence about
        // pairing mode.
        ui.set_screen("bluetooth".into());
        bt::publish(&ui, &page);
        shoot(&window, &buf, &ui, &dir, "bluetooth-scanning");

        // Two: two cycles have come back. Six devices, named ones first and
        // then the strongest, with the ones whose name has not arrived drawing
        // their address - which is what the bench room actually looked like.
        let job = page.next_job().expect("a cycle");
        page.began(job);
        page.finished(true, scan, "");
        let job = page.next_job().expect("another cycle");
        page.began(job);
        page.finished(true, scan_again, "");
        bt::publish(&ui, &page);
        shoot(&window, &buf, &ui, &dir, "bluetooth-found");

        // Three: two of them are paired and one of those is connected, so they
        // move into a band of their own above the rest.
        page.began(bt::Job::Paired);
        page.finished(true, paired, "");
        bt::publish(&ui, &page);
        shoot(&window, &buf, &ui, &dir, "bluetooth-paired");

        // Four (round 15c-2): the reader has tapped a device. The scan loop has
        // YIELDED to it - no spinner and no "Scanning..." in the footer,
        // because nothing is being scanned - and the row itself carries the
        // word and a spinner of its own. This is the shot that says what a tap
        // looks like; on the bench it looked like nothing at all, for eight
        // seconds and then for thirty more.
        page.tap_available(0).expect("a row to tap");
        bt::publish(&ui, &page);
        shoot(&window, &buf, &ui, &dir, "bluetooth-pairing");

        // Five: the pairing was refused, in one sentence with the device's own
        // name in it and bluetoothctl's reason behind the colon. The fixture is
        // the helper's stderr for the failure the bench actually met.
        let tapped = page.working().expect("a device is being paired").0.to_string();
        page.began(bt::Job::Pair(tapped));
        page.finished(
            false,
            "",
            include_str!("../fixtures/bt-pair-timeout.txt"),
        );
        bt::publish(&ui, &page);
        shoot(&window, &buf, &ui, &dir, "bluetooth-pair-failed");

        // And back to nothing, so no later shot inherits a room full of
        // devices.
        page.left();
        bt::publish(&ui, &page);
        ui.set_bt_on(false);
        ui.set_screen("home".into());
    }

    // A LAUNCH REFUSED WHILE THE CARD IS ON A COMPUTER (round 13's owed
    // policy, DEVIATIONS 365).
    //
    // Both surfaces a tile can be pressed from, because the sentence sits in a
    // different place on each: under the grid on My Apps, and between the cells
    // and the build label on Home. The words are usb::refusal's, composed from
    // the name in the manifest this repository ships, so the shot cannot show a
    // refusal about an app that does not exist.
    {
        let name = installed
            .iter()
            .find(|a| !a.builtin)
            .map(|a| a.name.clone())
            .unwrap_or_default();
        ui.set_launch_notice(usb::refusal(&name).into());
        ui.set_screen("apps".into());
        shoot(&window, &buf, &ui, &dir, "apps-card-away");
        ui.set_screen("home".into());
        shoot(&window, &buf, &ui, &dir, "home-card-away");
        ui.set_launch_notice("".into());
    }

    // --- and a tile that had nothing to open (reader round 11) --------------
    //
    // The same band and the second reason an app can be in it: the reader has
    // no file browser of its own, so a tile launch with no last book exits
    // NOTHING_TO_OPEN and the launcher says so here rather than in a log. The
    // words are apps::NOTHING_TO_OPEN_NOTICE and not a copy of them, so this
    // shot cannot drift from the sentence the device puts on the glass.
    {
        ui.set_launch_notice(apps::NOTHING_TO_OPEN_NOTICE.into());
        ui.set_screen("apps".into());
        shoot(&window, &buf, &ui, &dir, "apps-no-book");
        ui.set_screen("home".into());
        shoot(&window, &buf, &ui, &dir, "home-no-book");
        ui.set_launch_notice("".into());
    }

    // --- home's Stats card, in both of its states ---------------------------
    //
    // The card is the reader's own record and its words are recents::Stats's.
    // Two states: a device that has been read on this week, and one that has
    // read nothing at all and says so rather than printing a zero. The third
    // state - a record with no stamped sitting in it, which draws the lifetime
    // total under ALL ITEMS - is the same words this shot carried before round
    // 22 and is held by the crate's own tests rather than by a third shot.
    ui.set_screen("home".into());
    recents::publish_cards(
        &ui,
        [prefs::Card::Weather, prefs::Card::Stats],
        &recents::Stats { seconds: 15960, books: 9, finished: 3, week: Some(15_120) },
    );
    shoot(&window, &buf, &ui, &dir, "home-stats");
    recents::publish_cards(
        &ui,
        [prefs::Card::Stats, prefs::Card::Weather],
        &recents::Stats::default(),
    );
    shoot(&window, &buf, &ui, &dir, "home-stats-none");
    recents::publish_cards(
        &ui,
        [prefs::Card::Weather, prefs::Card::Stats],
        &recents::Stats { seconds: 15960, books: 9, finished: 3, week: Some(15_120) },
    );

    // --- the weather cell, in every state it has ----------------------------
    //
    // Four states, and the difference between them is entirely in the words:
    // nothing here is greyed, dimmed or crossed out, which is the rule the
    // cell's own comment in ui/screens.slint states. "home" above is the
    // fourth, with no place chosen at all.
    ui.set_screen("home".into());

    // Fresh: the reading was taken at 09:30 and it is 09:41.
    publish_weather(
        &weather::State::Reading {
            place: waddesdon.clone(),
            forecast: forecast.clone(),
            age: weather::Age::Seconds(11 * 60),
        },
        weather::Units::Metric,
        &[],
        "",
    );
    shoot(&window, &buf, &ui, &dir, "home-weather-fresh");
    // AND THE TWO ROWS ROUND 48 REARRANGED, measured off the frame that was
    // just taken rather than described: line one is the sky glyph and the
    // temperature ALONE, with no separator and no range after it, and the
    // day's high and low are on the caps row where the place used to be.
    {
        let l = card_line_one(&buf, W);
        println!(
            "  the weather card's line one: the temperature's baseline is row {}, its ink \
             runs x {}..{} in {} runs, the run starts {} px inside the card's left edge \
             (x {} of {}) and ends {} px short of its right one (x {} of {}); the caps row \
             inks x {}..{}",
            l.temperature,
            l.run_x0,
            l.run_x1,
            l.runs,
            l.run_x0 as i64 - l.card_x0 as i64,
            l.run_x0,
            l.card_x0,
            l.card_x1 as i64 - l.run_x1 as i64,
            l.run_x1,
            l.card_x1,
            l.caps_x0,
            l.caps_x1
        );
        // AND THE RUN IS LEFT-ALIGNED: it starts on the card's own left edge -
        // the sky glyph leaves a few columns of paper inside its box - and it
        // stops where its words stop, a long way short of the right-hand edge
        // the range used to be pinned to.
        assert!(
            l.run_x0 - l.card_x0 < 8,
            "the row's first ink is {} px inside the card's left edge, so the run is not \
             aligned to it",
            l.run_x0 - l.card_x0
        );
        assert!(
            l.card_x1 - l.run_x1 > 40,
            "the row's last ink is only {} px short of the card's right edge, so the run \
             is still reaching for it",
            l.card_x1 - l.run_x1
        );
        // AND THE CAPS ROW HAS THE RANGE ON IT. `H 19° L 14°` is four marks
        // and a good deal wider than the words it replaced are tall, so what
        // is held here is that the row inks at all and that it starts on the
        // card's own left edge like every other caps line on this screen.
        assert!(
            l.caps_x1 > l.caps_x0,
            "nothing is on the weather card's caps row, so the day's range is not drawn"
        );
        assert!(
            l.caps_x0 - l.card_x0 < 8,
            "the caps row's first ink is {} px inside the card's left edge",
            l.caps_x0 - l.card_x0
        );
    }

    // Cached: five hours old. That is past the cell's own two-hour threshold,
    // so the Weather page says how old it is rather than printing a clock
    // time, and past the card's three, so the card's sub-line ends EARLIER
    // rather than carrying a time it does not show at all (round 42).
    publish_weather(
        &weather::State::Reading {
            place: waddesdon.clone(),
            forecast: forecast.clone(),
            age: weather::Age::Seconds(5 * 3600),
        },
        weather::Units::Metric,
        &[],
        "",
    );
    shoot(&window, &buf, &ui, &dir, "home-weather-cached");

    // A place and nothing ever fetched for it.
    publish_weather(
        &weather::State::NoReading { place: waddesdon.clone() },
        weather::Units::Metric,
        &[],
        "",
    );
    shoot(&window, &buf, &ui, &dir, "home-weather-no-network");

    // --- and the eight glyphs, one shot each --------------------------------
    //
    // Every class in ui/icons.slint, drawn at the size the cell draws it, so
    // the eight can be compared against each other rather than described. The
    // condition and the temperature come with each one because that is what
    // decides whether the picture is doing any work: if the words are the only
    // difference between two of these, the glyph pair has failed.
    //
    // The codes are read off weather::WMO_CODES rather than typed here, so a
    // class added tomorrow gets a shot without this file being touched.
    {
        let mut seen: Vec<weather::Sky> = Vec::new();
        for &code in weather::WMO_CODES {
            let s = weather::sky(code);
            if seen.contains(&s) {
                continue;
            }
            seen.push(s);
            let mut f = forecast.clone();
            f.current.code = code;
            publish_weather(
                &weather::State::Reading {
                    place: waddesdon.clone(),
                    forecast: f,
                    age: weather::Age::Seconds(0),
                },
                weather::Units::Metric,
                &[],
                "",
            );
            shoot(
                &window,
                &buf,
                &ui,
                &dir,
                &format!(
                    "home-weather-sky-{}",
                    weather::condition(code)
                        .expect("every code in the table has words")
                        .to_lowercase()
                        .replace(' ', "-")
                ),
            );
        }
        println!("weather: {} sky classes drawn", seen.len());
    }

    // --- the weather page ----------------------------------------------------
    publish_weather(
        &weather::State::Reading {
            place: waddesdon.clone(),
            forecast: forecast.clone(),
            age: weather::Age::Seconds(11 * 60),
        },
        weather::Units::Metric,
        &[],
        "",
    );
    ui.set_screen("weather".into());
    shoot(&window, &buf, &ui, &dir, "weather");

    // The same page in the other scale, because the wind unit travels with the
    // temperature scale and this is the shot that shows it doing so.
    publish_weather(
        &weather::State::Reading {
            place: waddesdon.clone(),
            forecast: forecast.clone(),
            age: weather::Age::Seconds(11 * 60),
        },
        weather::Units::Imperial,
        &[],
        "",
    );
    shoot(&window, &buf, &ui, &dir, "weather-fahrenheit");

    // And the page with nothing behind it, which is what a device that has not
    // been near a network shows when the cell is tapped.
    publish_weather(
        &weather::State::NoReading { place: waddesdon.clone() },
        weather::Units::Metric,
        &[],
        "",
    );
    shoot(&window, &buf, &ui, &dir, "weather-no-network");

    // --- the settings page, with a pick list --------------------------------
    //
    // The hits are the checked-in geocoding response, parsed by the launcher's
    // own parser: six real places called Cambridge, in the order Open-Meteo
    // returned them.
    let hits = weather::parse_geocoding(include_str!(
        "../fixtures/open-meteo-geocoding.json"
    ))
    .expect("the checked-in response is a place list");
    publish_weather(&weather::State::NoLocation, weather::Units::Metric, &hits, "");
    ui.set_screen("weather-setup".into());
    shoot(&window, &buf, &ui, &dir, "weather-setup-results");

    // A search that matched nothing. One line, in ink, where the list would
    // have been.
    publish_weather(
        &weather::State::NoLocation,
        weather::Units::Metric,
        &[],
        "No places found with that name.",
    );
    shoot(&window, &buf, &ui, &dir, "weather-setup-nothing-found");

    // The page once a place is set, in Fahrenheit, which is the state a reader
    // comes back to when they want to change one of the two.
    publish_weather(
        &weather::State::Reading {
            place: waddesdon.clone(),
            forecast: forecast.clone(),
            age: weather::Age::Seconds(11 * 60),
        },
        weather::Units::Imperial,
        &[],
        "",
    );
    shoot(&window, &buf, &ui, &dir, "weather-setup-chosen");

    // Back to the shipping state, so nothing below inherits a location the
    // shots after this one were not about.
    publish_weather(&weather::State::NoLocation, weather::Units::Metric, &[], "");

    // --- the destructive dialog, which two screens share ---------------------
    //
    // These four shots are of the confirmation and the rename sheet, and the
    // screen behind them is Manage books because that is the screen whose rows
    // carry a bin and a pencil. They were taken over the folder browser until
    // round 26 took it out of the launcher.
    ui.set_screen("manage".into());

    // The delete confirmation, over the listing. Delete is on the LEFT and
    // Keep on the right, which is the reversal argued in screens.slint: the
    // bin that opens this sits against the right-hand bezel.
    ui.set_confirm_name("The Left Hand of Darkness.epub".into());
    shoot(&window, &buf, &ui, &dir, "library-confirm-delete");
    ui.set_confirm_name("A name long enough to need every line the box will give it.epub".into());
    shoot(&window, &buf, &ui, &dir, "library-confirm-long-name");
    ui.set_confirm_name("Fiction".into());
    ui.set_confirm_is_dir(true);
    shoot(&window, &buf, &ui, &dir, "library-confirm-folder");
    ui.set_confirm_is_dir(false);
    ui.set_confirm_name("".into());
    ui.set_screen("home".into());

    // --- the keyboard, and the rename sheet that raises it -------------------
    //
    // Every layer, both modifier states, and a press. These shots exist for
    // one reason above all the others: the board is fifty per cent taller than
    // any other single element in this UI and covers the navigation bar, and
    // nothing about whether it sits right can be read off the source.
    //
    // The board comes from keyboard::Keyboard, exactly as main.rs publishes
    // it. The harness cannot invent a key.
    // Only the BOARD comes from the keyboard now. What is in the field is the
    // TextInput's, seeded through rename-text, because the keyboard holds no
    // text: it dispatches keystrokes at the window and whatever has focus
    // receives them. See docs/osk-survey.md.
    // The board, exactly as main.rs holds it: one model, handed to the UI
    // once and updated a row at a time. The band top travels with the caps -
    // the terminal key strip makes the band one row taller, and a paper
    // rectangle left at the old top would put the strip on the page above it
    // with the navigation bar showing through - and board::publish is what
    // carries it.
    let deck = board::Board::new();
    ui.set_keys(deck.model());
    let publish = |ui: &MainWindow, kb: &keyboard::Keyboard| {
        deck.publish(ui, kb);
    };
    // Raise the sheet on a name, the way the device raises it.
    //
    // THE ORDER MATTERS and it caught this harness out once already. The sheet
    // reads the caret in its `init`, which runs the moment the element is
    // created, so the text and the caret have to be in place BEFORE
    // rename-open goes true. Set them afterwards and the field is created
    // empty, the caret lands at nought, and a long name renders scrolled to
    // its start with the caret off the right-hand edge - which is what the
    // first run of these shots showed.
    //
    // Closing it first, with a render in between, is what makes `init` run
    // again for the next name. On the device that is free: every rename
    // creates the sheet from nothing.
    let open_sheet = |ui: &MainWindow, name: &str| {
        ui.set_rename_open(false);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            let mut b = buf.borrow_mut();
            r.render(&mut b[..], W);
        });
        ui.set_rename_text(name.into());
        ui.set_rename_caret(files::stem_bytes(name) as i32);
        ui.set_rename_open(true);
    };
    let index_of = |strip: bool, kind: keyboard::Kind| -> usize {
        keyboard::layout(strip).iter().position(|d| d.kind == kind).expect("on the board")
    };
    // A letter, found by what it types rather than by counting along a row.
    let letter = |strip: bool, c: &str| -> usize {
        keyboard::layout(strip)
            .iter()
            .position(|d| d.kind == keyboard::Kind::Char && d.out[0] == c)
            .expect("that letter is on the board")
    };

    ui.set_screen("library".into());
    ui.set_open_card("".into());
    ui.set_confirm_name("".into());
    ui.set_commit_label("Rename".into());
    // The board is not raised by a flag. Raising the SHEET creates a
    // TextInput, the sheet focuses it, and ui/app.slint shows the keyboard
    // while Slint's own TextInputInterface.text-input-focused is true. If that
    // chain ever breaks, these shots come out with no keyboard in them, which
    // is exactly the failure a preview should make obvious.
    ui.set_rename_is_dir(false);

    // Representative content, and legitimately so: what is on a reader's card
    // is theirs. This is one of the names in the listing behind it.
    let name = "A Wizard of Earthsea.epub";

    // A board in a named state, built by pressing the keys that get you there
    // rather than by reaching inside it. FRESH EVERY TIME, which is also what
    // main.rs does when it raises the sheet: unwinding a latch by pressing the
    // modifier again is one press per state and it is easy to get wrong. The
    // first version of this block did get it wrong, and the accents shot came
    // out with a shift lock left over from two shots earlier.
    let board = |presses: &[keyboard::Kind]| -> keyboard::Keyboard {
        let mut kb = keyboard::Keyboard::new("Rename");
        for k in presses {
            kb.press(index_of(false, *k));
        }
        kb
    };

    // The same, with the terminal key strip up. A second closure rather than a
    // flag on the first, because the commit word differs too: the Terminal
    // page's filled key says Enter.
    let strip_board = |presses: &[keyboard::Kind]| -> keyboard::Keyboard {
        let mut kb = keyboard::Keyboard::with_strip("Enter");
        for k in presses {
            kb.press(index_of(true, *k));
        }
        kb
    };

    open_sheet(&ui, name);
    publish(&ui, &board(&[]));
    shoot(&window, &buf, &ui, &dir, "keyboard");

    // A key held down: the six-step press flow's first step, which is the only
    // one that ever reaches the glass on its own. The letter is reversed, and
    // nothing else on the board has moved.
    deck.highlight(letter(false, "g") as i32);
    shoot(&window, &buf, &ui, &dir, "keyboard-pressed");
    deck.highlight(board::CLEAR);

    // Shift on for one character, and shift locked. The two have to be
    // tellable apart at a glance: a board where you cannot see which one you
    // are in types a whole word in the wrong case before you notice.
    publish(&ui, &board(&[keyboard::Kind::Shift]));
    shoot(&window, &buf, &ui, &dir, "keyboard-shift");
    publish(&ui, &board(&[keyboard::Kind::Shift, keyboard::Kind::Shift]));
    shoot(&window, &buf, &ui, &dir, "keyboard-shift-locked");

    // The two other modes. Both are reached by a key stock draws and this one
    // wires, and both are full boards rather than a strip of extra symbols.
    // The digit row is the same in all six layers, deliberately: on a panel
    // where a wrong guess costs a repaint, a number that is always in the same
    // place is worth more than ten more symbols.
    publish(&ui, &board(&[keyboard::Kind::Sym]));
    shoot(&window, &buf, &ui, &dir, "keyboard-symbols");
    publish(&ui, &board(&[keyboard::Kind::Sym, keyboard::Kind::Shift]));
    shoot(&window, &buf, &ui, &dir, "keyboard-symbols-shifted");
    publish(&ui, &board(&[keyboard::Kind::Accent]));
    shoot(&window, &buf, &ui, &dir, "keyboard-accents");
    publish(&ui, &board(&[keyboard::Kind::Accent, keyboard::Kind::Shift]));
    shoot(&window, &buf, &ui, &dir, "keyboard-accents-shifted");
    publish(&ui, &board(&[]));

    // A name wider than the field. The line slides left by exactly the
    // overflow so the caret stays on screen, which is the one behaviour in the
    // sheet that cannot be checked by reading the source: it depends on what
    // the renderer measures the string to be.
    let long = "Fragments of the Lost Writings of Proclus the Successor.epub";
    open_sheet(&ui, long);
    shoot(&window, &buf, &ui, &dir, "rename-long-name");

    // Refused, with the typing still in it. A refusal that closed the sheet
    // would throw away half a minute of work on a 400 ms panel.
    open_sheet(&ui, "Fiction");
    ui.set_rename_notice("There is already something here with that name.".into());
    shoot(&window, &buf, &ui, &dir, "rename-refused");
    ui.set_rename_notice("".into());

    // A folder, which changes the heading and nothing else.
    ui.set_rename_is_dir(true);
    shoot(&window, &buf, &ui, &dir, "rename-folder");
    ui.set_rename_is_dir(false);

    ui.set_rename_open(false);
    ui.set_rename_text("".into());

    // --- the place sheet, the board's second consumer ------------------------
    //
    // Shot HERE rather than beside the other weather shots, and for a reason
    // worth writing down: the board is published a hundred lines above this
    // and not before them, so a place-sheet shot taken up there came out with
    // the band drawn as paper and no keys in it at all. The sheet and the
    // board have to be shot together or the shot is of neither.
    //
    // Half typed, because a sheet with an empty field says nothing about the
    // caret or about the field's own clipping.
    // THE COMMIT WORD IS BAKED INTO THE KEY CAP, not read from a property, so
    // the board has to be rebuilt with it - which is exactly what main.rs does
    // when this sheet is raised (PLACE_COMMIT). Publishing the Rename board
    // under a Search sheet is what the first run of this shot showed, and it
    // is the kind of disagreement between two surfaces that only a picture
    // catches.
    ui.set_screen("weather-setup".into());
    ui.set_commit_label("Search".into());
    publish(&ui, &keyboard::Keyboard::new("Search"));
    ui.set_place_text("Cambr".into());
    ui.set_place_open(true);
    shoot(&window, &buf, &ui, &dir, "weather-place-sheet");
    ui.set_place_open(false);
    ui.set_place_text("".into());
    ui.set_commit_label("Rename".into());
    publish(&ui, &board(&[]));

    ui.set_screen("home".into());


    // --- what a keystroke costs, measured ------------------------------------
    //
    // Round 7k's proof, and it is a measurement rather than a picture: how
    // many updates one keystroke costs, how many framebuffer ROWS those
    // updates damage, and whether what reaches the panel is two-level. See
    // the Meter above for why rows are the unit.
    keystroke_cost(&window, &ui, &buf, &deck, &dir);

    // --- the four quick-settings cards --------------------------------------
    //
    // One per icon in the top bar that still drops one, all over home. Two
    // things are being looked at in every one of these and neither can be
    // checked by reading the source: the notch has to land under ITS OWN icon,
    // and the card's right edge has to sit on the page margin.
    //
    // IT WAS SIX. The magnifier's card explained why there was nothing to
    // search and the sync glyph's explained why there was nothing to sync;
    // rounds 9b and 9c gave both of them a page, so both cards are gone and
    // both glyphs navigate. The battery's is the right-most card there is now,
    // and it is the one that shows whether the notch clips its own corner.
    ui.set_screen("home".into());
    for card in ["light", "wifi", "bt", "batt"] {
        ui.set_open_card(card.into());
        shoot(&window, &buf, &ui, &dir, &format!("card-{card}"));
    }

    // ... and over a settings page, because both bars sit over every screen
    // and a card has to compose with a page that already has a title.
    ui.set_open_card("light".into());
    ui.set_screen("settings".into());
    shoot(&window, &buf, &ui, &dir, "card-light-over-settings");
    ui.set_screen("home".into());

    // The Wi-Fi card's three states beyond the ordinary one, and each is
    // reached by telling the real state machine what the helper said rather
    // than by emptying a model. Neither empty state says anything about a
    // broken radio, because a working Libra 2 with nothing in range shows
    // exactly the same thing.
    ui.set_open_card("wifi".into());
    {
        let mut quiet = wifi::Page::new();
        quiet.began(wifi::Job::Status);
        quiet.finished(
            true,
            "switch\ton\nradio\tloaded\nsupplicant\trunning\nstate\tDISCONNECTED\n",
            "",
        );
        quiet.began(wifi::Job::Scan);
        quiet.finished(true, "", "");
        wifi::publish(&ui, &quiet);
        shoot(&window, &buf, &ui, &dir, "card-wifi-empty");

        // A scan in flight, which is what the panel shows for the first four
        // seconds after the reader drops it.
        quiet.began(wifi::Job::Scan);
        wifi::publish(&ui, &quiet);
        shoot(&window, &buf, &ui, &dir, "card-wifi-scanning");

        let mut off = wifi::Page::new();
        off.began(wifi::Job::Status);
        off.finished(true, include_str!("../fixtures/wifi-status-off.txt"), "");
        wifi::publish(&ui, &off);
        shoot(&window, &buf, &ui, &dir, "card-wifi-off");

        // Put the empty state back, and shoot it where the fault was seen.
        // A fresh page rather than `quiet`, which has had a scan started on it
        // since and would put "Scanning..." in the card.
        let mut empty = wifi::Page::new();
        empty.began(wifi::Job::Status);
        empty.finished(
            true,
            "switch\ton\nradio\tloaded\nsupplicant\trunning\nstate\tDISCONNECTED\n",
            "",
        );
        empty.began(wifi::Job::Scan);
        empty.finished(true, "", "");
        wifi::publish(&ui, &empty);

        // THE PHOTOGRAPH, frame for frame. Build 283 on the dev unit, the
        // owner's IMG_2651: the Wi Fi card down over the Bluetooth page, with
        // "No networks found. Move closer to your router and try again." set
        // on one line and cut off by the panel at the card's right edge.
        //
        // It is shot over the Bluetooth page rather than over Home because
        // that is where the fault was seen, and because it puts the two
        // sentences this round is about in one frame: the card's, which now
        // wraps inside the card, and the page's underneath it, which is a Para
        // line and now wraps too.
        // ROUND 9D-2, THE TWO FRAMES THE PANEL ACTUALLY SHOWS A READER.
        //
        // Both out of the working reader's own answers: the status is what
        // `libra2-wifi status` said on the bench on 5 September 2026 and the
        // scan is fixtures/wifi-scan-bench.txt, which is the four networks the
        // helper listed in the room stock's fb-121512 was captured in.
        //
        // The first is the frame the panel comes down in: `status` has
        // answered, the scan has not, and the network this device is ON is
        // already a row with its tick and its CONNECTED and a fan drawn faint
        // because nothing has measured it. Until this round that frame was an
        // empty band.
        let mut bench = wifi::Page::new();
        bench.began(wifi::Job::Status);
        bench.finished(true, include_str!("../fixtures/wifi-status-connected.txt"), "");
        wifi::publish(&ui, &bench);
        shoot(&window, &buf, &ui, &dir, "card-wifi-opening");

        // And the second is four seconds later, which is the frame to hold
        // against fb-121512: the same four networks, the same one connected,
        // the same weakest fan.
        bench.began(wifi::Job::Scan);
        bench.finished(true, include_str!("../fixtures/wifi-scan-bench.txt"), "");
        wifi::publish(&ui, &bench);
        shoot(&window, &buf, &ui, &dir, "card-wifi-bench");
        wifi_panel_bands(&buf);

        {
            let mut bt_page = bt::Page::new();
            bt_page.began(bt::Job::Switch(true));
            bt_page.finished(
                false,
                "",
                "libra2-bt: the switch is on but bluetoothd is not answering.\n",
            );
            bt::publish(&ui, &bt_page);
            ui.set_screen("bluetooth".into());
            shoot(&window, &buf, &ui, &dir, "card-wifi-empty-over-bluetooth");
            ui.set_bt_fault("".into());
            ui.set_bt_on(false);
            ui.set_screen("home".into());
        }
    }
    wifi::publish(&ui, &net);

    // The battery card with no gauge. The bar draws the glyph either way now,
    // so this card IS reachable on such a device, and "No gauge" must not come
    // out as a plausible percentage.
    ui.set_open_card("batt".into());
    ui.set_battery(-1);
    ui.set_battery_status("".into());
    ui.set_runtime("no battery data".into());
    shoot(&window, &buf, &ui, &dir, "card-batt-no-gauge");
    ui.set_battery(72);
    ui.set_battery_status("Discharging".into());
    ui.set_runtime("about 9 days".into());

    // THE LOW-BATTERY NOTICE (docs/apps.md section 7), which is the card
    // coming up by itself rather than because the reader tapped the glyph.
    //
    // The sentence is libra2-launcher/src/power.rs's own and the percentage under it is the
    // gauge's, which is why the line carries no number: the card already says
    // it. Shot at 4%, which is what powerd's own low_battery_warn_percent
    // territory looks like, with the pack's own status word beside it.
    ui.set_open_card("batt".into());
    ui.set_battery(4);
    ui.set_runtime("about 40 minutes".into());
    ui.set_low_battery(power::LOW.into());
    shoot(&window, &buf, &ui, &dir, "card-batt-low");
    ui.set_low_battery("".into());
    ui.set_battery(72);
    ui.set_runtime("about 9 days".into());

    // frontlight, switched off
    ui.set_open_card("".into());
    ui.set_screen("frontlight".into());
    ui.set_frontlight_on(false);
    shoot(&window, &buf, &ui, &dir, "frontlight-off");
    ui.set_frontlight_on(true);

    // ... and the frontlight with only one channel bound, where warmth is not
    // a control at all. Shot because it is a state the device can actually be
    // in - one AW99703 can probe while the other does not - and because a
    // slider that quietly vanishes is exactly the kind of layout hole this
    // harness exists to catch before the glass does.
    ui.set_warmth_available(false);
    shoot(&window, &buf, &ui, &dir, "frontlight-one-channel");
    ui.set_screen("home".into());
    ui.set_open_card("light".into());
    shoot(&window, &buf, &ui, &dir, "card-light-one-channel");
    ui.set_open_card("".into());
    ui.set_warmth_available(true);

    // --- MY APPS, IN MY LIBRARY'S REGISTER (round 40d) ----------------------
    //
    // ROUND 24 gave My Apps the tile stock draws on Home and in My Books.
    // ROUND 40 arranged those tiles by category, one row each. ROUND 40d makes
    // it a LIST, on the ruling of 6 September 2026: "best to reuse the design
    // language layout and tabs from My Library instead for My Apps". So every
    // frame below is stock's own My Books register - the tab strip, the chip
    // row, five rows of 242 and a half, the right-edge bar - with an app's
    // glyph where a jacket would be.
    //
    // The frames the brief asks for are All with the apps this repository
    // actually has, All with nine over two pages, one category tab, and the
    // dark palette.
    ui.set_screen("apps".into());
    ui.set_apps_menu("".into());
    ui.set_apps_details("".into());
    ui.set_apps_pressed_row(-1);
    ui.set_apps_focus_row(-1);
    let installed_rows = app_model(&ui, &installed);
    println!(
        "My Apps: {} row(s) over {} page(s)",
        installed_rows.len(),
        library::pages(installed_rows.len(), library::LIST_ROWS)
    );
    shoot(&window, &buf, &ui, &dir, "apps-stock");

    // A ROW UNDER THE FINGER. The plate inverts, whole, for as long as the
    // launch is in flight - which is stock's own mark for a tapped tile
    // (fb-113542's Filter chip is the same idiom, black fill and white ink)
    // and is what replaced the border this tile used to grow.
    ui.set_apps_pressed_row(0);
    shoot(&window, &buf, &ui, &dir, "apps-pressed");
    ui.set_apps_pressed_row(-1);

    // AND THE PAGE KEYS' RING, which is the same mark for the same reason: on
    // a device whose touchscreen has stopped answering, what the keys have
    // landed on has to be as loud as a finger.
    ui.set_apps_focus_row(1);
    shoot(&window, &buf, &ui, &dir, "apps-focus-ring");
    ui.set_apps_focus_row(-1);

    // --- the four treatments, one shot each (round 35) -----------------------
    //
    // Four mocks were made from a capture of build 425 and the ruling of
    // 5 September 2026 is that all four are options a reader picks between,
    // with the ink plate at the set's own line weight as the default. Only the
    // plate's fill and the glyph's pen change, which is what these four frames
    // are for: everything else on them has to be the same picture. They apply
    // row for row, on the book plate's own box.
    for style in prefs::TileStyle::ALL {
        publish_tiles(&ui, style);
        shoot(&window, &buf, &ui, &dir, &format!("apps-style-{}", style.as_str()));
    }
    publish_tiles(&ui, prefs::TileStyle::Ink);

    // ALL WITH THREE APPS, which is the brief's first frame and is the shipping
    // arrangement: two tabs, three rows, no bar.
    let three = vec![
        ("Almanac", apps::Category::Reading),
        ("Files", apps::Category::Tools),
        ("Terminal", apps::Category::System),
    ];
    probe_model(&ui, &three, apps::Tab::All, 0);
    shoot(&window, &buf, &ui, &dir, "apps-three-probe");

    // ALL WITH NINE, which is the brief's second frame: five rows on the first
    // page, four on the second, and stock's own bar down the right-hand edge.
    let nine: Vec<(&str, apps::Category)> = vec![
        ("App 1", apps::Category::Reading),
        ("App 2", apps::Category::Tools),
        ("App 3", apps::Category::Reading),
        ("App 4", apps::Category::Games),
        ("App 5", apps::Category::Reading),
        ("App 6", apps::Category::Tools),
        ("App 7", apps::Category::Reading),
        ("App 8", apps::Category::Tools),
        ("App 9", apps::Category::Games),
    ];
    probe_model(&ui, &nine, apps::Tab::All, 0);
    shoot(&window, &buf, &ui, &dir, "apps-nine-page1");
    probe_model(&ui, &nine, apps::Tab::All, 1);
    shoot(&window, &buf, &ui, &dir, "apps-nine-page2");

    // ONE CATEGORY TAB, which is the brief's third: the same nine apps with
    // Reading current, four rows and no bar, and the strip's second word bold.
    probe_model(&ui, &nine, apps::Tab::Of(apps::Category::Reading), 0);
    shoot(&window, &buf, &ui, &dir, "apps-tab-reading");

    // THE SORT LINE'S CHOOSER, and the overflow's two rows, which are the two
    // menus this screen has of its own.
    probe_model(&ui, &nine, apps::Tab::All, 0);
    {
        let at = library::drop_at(
            library::EDGE,
            library::EDGE + ui.get_apps_chip_w() / 2.0,
            library::MENU_W,
            false,
        );
        ui.set_apps_menu("sort".into());
        ui.set_apps_menu_rows(slint::ModelRc::new(slint::VecModel::from(vec![
            library::menu_row(apps::SORT, "", true),
        ])));
        ui.set_apps_menu_ticks(true);
        ui.set_apps_menu_x(at.x);
        ui.set_apps_menu_y(at.y);
        ui.set_apps_menu_w(at.w);
        ui.set_apps_menu_notch(at.notch);
        ui.set_apps_menu_notch_at(at.notch_at);
        shoot(&window, &buf, &ui, &dir, "apps-sort");

        let at = library::drop_at(
            library::EDGE_RIGHT - library::MENU_W_WIDE,
            library::OVER_X + library::DOTS_HALF,
            library::MENU_W_WIDE,
            true,
        );
        ui.set_apps_menu("over".into());
        ui.set_apps_menu_rows(slint::ModelRc::new(slint::VecModel::from(
            apps::overflow()
                .iter()
                .map(|l| library::menu_row(l, "", false))
                .collect::<Vec<_>>(),
        )));
        ui.set_apps_menu_ticks(false);
        ui.set_apps_menu_x(at.x);
        ui.set_apps_menu_y(at.y);
        ui.set_apps_menu_w(at.w);
        ui.set_apps_menu_notch(at.notch);
        ui.set_apps_menu_notch_at(at.notch_at);
        shoot(&window, &buf, &ui, &dir, "apps-overflow");

        // Round 35's chooser, which hangs off the same ellipsis: it was chosen
        // FROM that menu, so it comes back to the control that opened it.
        let at = library::drop_at(
            library::EDGE_RIGHT - library::MENU_W_COUNT,
            library::OVER_X + library::DOTS_HALF,
            library::MENU_W_COUNT,
            true,
        );
        ui.set_apps_menu("style".into());
        ui.set_apps_menu_rows(slint::ModelRc::new(slint::VecModel::from(
            prefs::TileStyle::titles()
                .iter()
                .enumerate()
                .map(|(i, t)| library::menu_row(t, "", i == 0))
                .collect::<Vec<_>>(),
        )));
        ui.set_apps_menu_ticks(true);
        ui.set_apps_menu_x(at.x);
        ui.set_apps_menu_y(at.y);
        ui.set_apps_menu_w(at.w);
        ui.set_apps_menu_notch(at.notch);
        ui.set_apps_menu_notch_at(at.notch_at);
        shoot(&window, &buf, &ui, &dir, "apps-tile-style");

        // A ROW'S OWN MENU, beside the ellipsis that opened it, on a row far
        // enough down the page that the box is held clear of the bar.
        let words = apps::row_menu(true);
        let (ax, ay) = library::list_row_dots(3);
        let at = library::menu_at(ax, ay, words.len(), library::MENU_W);
        ui.set_apps_menu("row".into());
        ui.set_apps_menu_rows(slint::ModelRc::new(slint::VecModel::from(
            words.iter().map(|w| library::menu_row(w, "", false)).collect::<Vec<_>>(),
        )));
        ui.set_apps_menu_ticks(false);
        ui.set_apps_menu_x(at.x);
        ui.set_apps_menu_y(at.y);
        ui.set_apps_menu_w(at.w);
        ui.set_apps_menu_notch(at.notch);
        ui.set_apps_menu_notch_at(at.notch_at);
        shoot(&window, &buf, &ui, &dir, "apps-row-menu");
        ui.set_apps_menu("".into());
    }

    // THE DETAILS SHEET, which is My Library's own box about an app.
    {
        let app = installed
            .iter()
            .find(|a| !a.system)
            .cloned()
            .unwrap_or_else(apps::builtin_terminal);
        let rows = apps::details_rows(&app, &apps::card_apps_dir());
        ui.set_apps_details(app.name.clone().into());
        ui.set_apps_details_blurb(app.blurb.clone().into());
        ui.set_apps_details_synopsis(
            if app.blurb.trim().is_empty() { apps::NO_BLURB } else { app.blurb.as_str() }.into(),
        );
        ui.set_apps_details_icon(app.icon);
        ui.set_apps_details_labels(slint::ModelRc::new(slint::VecModel::from(
            rows.iter().map(|(k, _)| slint::SharedString::from(k.as_str())).collect::<Vec<_>>(),
        )));
        ui.set_apps_details_values(slint::ModelRc::new(slint::VecModel::from(
            rows.iter().map(|(_, v)| slint::SharedString::from(v.as_str())).collect::<Vec<_>>(),
        )));
        ui.set_apps_details_pane("synopsis".into());
        shoot(&window, &buf, &ui, &dir, "apps-details");
        ui.set_apps_details_pane("details".into());
        shoot(&window, &buf, &ui, &dir, "apps-details-facts");
        ui.set_apps_details("".into());
    }

    // Names that do not fit, and a blurb that does not either. Every one of
    // these overflowed silently before there was an elide on it.
    probe_model(
        &ui,
        &[
            ("This Name Is Far Too Long For One Row Of My Apps", apps::Category::Reading),
            ("Antidisestablishmentarianism", apps::Category::Reading),
            ("App 3", apps::Category::Reading),
            ("App 4", apps::Category::Tools),
        ],
        apps::Tab::All,
        0,
    );
    shoot(&window, &buf, &ui, &dir, "apps-long-names-probe");

    // An empty list, which /apps-user can genuinely become: All alone on the
    // strip and the page saying so in words.
    probe_model(&ui, &[], apps::Tab::All, 0);
    shoot(&window, &buf, &ui, &dir, "apps-empty");

    // --- MY APPS AGAINST MY LIBRARY, BAND BY BAND (round 40d) ---------------
    //
    // The two screens are the same register BY CONSTRUCTION - the strip, the
    // chip row and the row itself are one component out of ui/list.slint - and
    // this is the reading that says so rather than the argument. The frames are
    // our own two, not a stock capture: stock has no My Apps and never did.
    app_model(&ui, &installed);
    println!(
        "  My Apps against My Library: {} band(s) differ",
        apps_against_library(&window, &buf, W, &library_register.borrow())
    );

    // THE DARK PALETTE, on a full page with the bar down the side of it. The
    // three installed apps in dark are `apps-dark` further down, which every
    // screen has; this is the frame that shows a paged list, its separators and
    // its rail with ink and paper the other way up.
    ui.global::<Appearance>().set_dark(true);
    probe_model(&ui, &nine, apps::Tab::All, 0);
    shoot(&window, &buf, &ui, &dir, "apps-nine-dark");
    ui.global::<Appearance>().set_dark(false);
    app_model(&ui, &installed);

    // --- no clock -----------------------------------------------------------
    //
    // A device that has never been on a network and has never been told the
    // time by hand. The clock reads 1970 plus its own uptime, which is earlier
    // than the moment this image was built, so clock::trusted refuses it and
    // the corner is EMPTY. It used to hold "--:--"; round 9a took the
    // placeholder out, because dashes on a device that is simply new are a
    // fault a reader would try to fix. Driven through the real publisher with
    // an untrusted clock rather than by emptying the property, so what these
    // two shots show is the rule rather than a harness setting.
    clock::publish(&ui, &timepiece, 3_600, Some(BUILT));
    ui.set_screen("home".into());
    shoot(&window, &buf, &ui, &dir, "home-no-clock");
    ui.set_screen("settings".into());
    shoot(&window, &buf, &ui, &dir, "settings-no-clock");
    ui.set_screen("home".into());
    clock::publish(&ui, &timepiece, NOW, Some(BUILT));

    // --- date and time (round 9a) -------------------------------------------
    //
    // Every one of these is composed by clock::publish out of the zone table
    // the device ships, at the one moment this whole harness is taken at. The
    // dates, the offsets, the tick beside the chosen zone and the pager's
    // "2 of 9" are all the launcher's own arithmetic on that table.
    {
        let shoot_time = |page: &clock::Page, now: i64, screen: &str, name: &str| {
            clock::publish(&ui, page, now, Some(BUILT));
            ui.set_screen(screen.into());
            ui.set_open_card("".into());
            shoot(&window, &buf, &ui, &dir, name);
        };

        // The page as a reader in London sees it in September: the hour of
        // British summer time is in both the clock and the offset, and neither
        // is typed in anywhere.
        shoot_time(&timepiece, NOW, "time", "time");

        // The same page in 12-hour, which is the other half of the switch.
        let mut half = timepiece.clone();
        half.twenty_four = false;
        shoot_time(&half, NOW, "time", "time-12-hour");

        // A device on UTC, which is what one ships as: no zone chosen, so the
        // top bar's clock carries the UTC label and the row says "(UTC)".
        let mut utc = clock::Page::new();
        shoot_time(&utc, NOW, "time", "time-utc");

        // And one that has never been told the time at all, where the two
        // readings say so in words rather than reporting 1970.
        shoot_time(&utc, 3_600, "time", "time-not-set");

        // The zone list, both halves: the regions, and the cities inside one.
        utc.open_zones();
        shoot_time(&utc, NOW, "time-zone", "time-zone-regions");
        let mut cities = timepiece.clone();
        cities.open_zones();
        shoot_time(&cities, NOW, "time-zone", "time-zone-cities");

        // Setting it by hand. The page opens on the build stamp when the clock
        // cannot be trusted, which is the case it exists for.
        let mut set = timepiece.clone();
        set.set = clock::Set::from(BUILT + i64::from(set.offset(BUILT)));
        shoot_time(&set, 3_600, "time-set", "time-set");

        // And what it says when a program refused. The words are the
        // program's own: see clock::reason.
        let mut refused = set.clone();
        refused.began(clock::Job::SetTime("2026-09-01 01:00:00".into()));
        refused.finished(false, "", "date: invalid date '2026-09-01 01:00:00'\n");
        shoot_time(&refused, 3_600, "time-set", "time-set-refused");

        ui.set_screen("home".into());
        clock::publish(&ui, &timepiece, NOW, Some(BUILT));
    }

    // --- search (round 9b) ---------------------------------------------------
    //
    // Every row in these shots is composed by search::publish out of an index
    // built by search::Index: the books are the harness's own representative
    // card (see card() at the top of this file), the apps are what is really
    // under mainline/apps, and the settings are the table build.rs generated
    // from the .slint sources. Not one row is typed into a property.
    //
    // The board is raised the way the device raises it, which is by putting a
    // screen with a focused TextInput on the glass: if that chain breaks these
    // shots come out with no keyboard in them.
    {
        let go_board = || {
            let mut kb = keyboard::Keyboard::new("Go");
            // Three presses of shift is the state a fresh board is left in by
            // the harness's own publish(); the letters are what matters here.
            kb.press(index_of(false, keyboard::Kind::Shift));
            kb.press(index_of(false, keyboard::Kind::Shift));
            kb.press(index_of(false, keyboard::Kind::Shift));
            kb
        };

        // The index, from the same three sources the device uses.
        let mut index = search::Index::default();
        for (name, is_dir, _meta, _claimed) in [
            ("A Wizard of Earthsea.epub", false, "", true),
            ("Andromache.epub", false, "", true),
            ("Fragments of the Lost Writings of Proclus.epub", false, "", true),
            ("Regime Change.epub", false, "", true),
            ("shakespeare-sonnets.txt", false, "", true),
            ("The Left Hand of Darkness.epub", false, "", true),
            ("Les Mis\u{e9}rables.epub", false, "", true),
        ] {
            let _ = is_dir;
            index.items.push(search::Item {
                kind: search::Kind::Book,
                label: name.to_string(),
                sub: "Card".into(),
                // A book at the top of the card is in no folder, so there is
                // nothing under it to match: see search::Item::hint.
                hint: String::new(),
                target: search::Target::Book(std::path::PathBuf::from(name)),
            });
        }
        index.add_apps(&installed);
        index.add_settings();

        let mut finder = search::Page::new();
        finder.index = index;

        let open_search = |ui: &MainWindow, page: &search::Page, typed: &str| {
            // Closed first, with a render in between, so the field is created
            // afresh and takes the focus again. On the device that is free:
            // every search creates the page from nothing.
            ui.set_screen("home".into());
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            window.draw_if_needed(|r| {
                let mut b = buf.borrow_mut();
                r.render(&mut b[..], W);
            });
            search::publish(ui, page);
            ui.set_commit_label("Go".into());
            publish(ui, &go_board());
            ui.set_search_query(typed.into());
            ui.set_screen("search".into());
        };

        // Nothing typed: the invitation, and the board already up.
        finder.typed("");
        open_search(&ui, &finder, "");
        shoot(&window, &buf, &ui, &dir, "search");

        // A query with more matches than the space above the board can hold.
        // The BOOKS band fills the page and the line under it says how many
        // more there are and what to do about it - which is the state the
        // layout in libra2-launcher/src/search.rs exists for.
        finder.typed("e");
        open_search(&ui, &finder, "e");
        shoot(&window, &buf, &ui, &dir, "search-full");

        // Two bands, which is what proves a band is drawn between the groups
        // rather than at the top of the list.
        finder.typed("d");
        open_search(&ui, &finder, "d");
        shoot(&window, &buf, &ui, &dir, "search-two-bands");

        // An app, by the name on its own tile.
        finder.typed("ko");
        open_search(&ui, &finder, "ko");
        shoot(&window, &buf, &ui, &dir, "search-apps");

        // One that finds books, including one whose accents a reader did not
        // type: "miserables" against "Les Mis\u{e9}rables".
        finder.typed("miserables");
        open_search(&ui, &finder, "miserables");
        shoot(&window, &buf, &ui, &dir, "search-accents");

        // A setting, which is the band a reader reaches for most.
        finder.typed("wi");
        open_search(&ui, &finder, "wi");
        shoot(&window, &buf, &ui, &dir, "search-settings");


        // ROUND 55: THE FOURTH BAND, and it is a real index read off a real
        // file. The two books below are written by `words::write` into a
        // directory of this harness's own and swept by `Page::sweep`, so what
        // the shot shows is the passage the index really holds and the snippet
        // the device really composes.
        {
            let words_dir = std::env::temp_dir()
                .join(format!("libra2-preview-words-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&words_dir);
            let page = |n: usize, text: &str| words::Chunk {
                position: format!("/body/DocFragment[{n}]/body/p[1]"),
                text: text.to_string(),
            };
            let two = [
                (
                    "one",
                    "Regime Change.epub",
                    vec![
                        page(1, "The first page, which is about nothing in particular."),
                        page(
                            2,
                            "The tariff of 1890 was the making of him, and the unmaking of \
                             everyone who had signed it: a schedule of duties nobody in the \
                             room had read.",
                        ),
                    ],
                ),
                (
                    "two",
                    "The Left Hand of Darkness.epub",
                    vec![page(
                        1,
                        "A tariff on ice, he said, and laughed, and the laugh went out of \
                         him with the light.",
                    )],
                ),
            ];
            for (name, book, chunks) in &two {
                words::write(
                    &words_dir,
                    name,
                    std::path::Path::new(book),
                    10,
                    100,
                    chunks,
                )
                .expect("the fixture index");
            }
            finder.shelf = words::Shelf::read(&words_dir);
            // Typed, and not looked yet: the offer under the field, which is
            // the state a reader sees for the fraction of a second before they
            // press Go.
            finder.typed("tariff");
            open_search(&ui, &finder, "tariff");
            shoot(&window, &buf, &ui, &dir, "search-in-books-offered");
            // Mid-sweep, which is the sentence the loop puts on the glass.
            finder.look();
            open_search(&ui, &finder, "tariff");
            shoot(&window, &buf, &ui, &dir, "search-in-books-looking");
            // And the answer.
            while finder.sweep() {}
            open_search(&ui, &finder, "tariff");
            shoot(&window, &buf, &ui, &dir, "search-in-books");
            println!(
                "  in books: {} of {} book(s) hold \"tariff\", quoted as {:?}",
                finder.inbook.len(),
                finder.shelf.entries.len(),
                finder.inbook.first().map(|i| i.sub.clone()).unwrap_or_default()
            );
            finder.shelf = words::Shelf::default();
            let _ = std::fs::remove_dir_all(&words_dir);
        }

        // And nothing at all, which is an answer rather than an empty page.
        finder.typed("qqqq");
        open_search(&ui, &finder, "qqqq");
        shoot(&window, &buf, &ui, &dir, "search-nothing-found");

        ui.set_screen("home".into());
        ui.set_search_query("".into());
        ui.set_commit_label("Rename".into());
        publish(&ui, &board(&[]));
    }

    // --- software update (round 9c) --------------------------------------------
    //
    // Every state below is reached by driving the REAL state machine with the
    // helper's own recorded output: fixtures/update-*.txt were captured by
    // running mainline/rootfs/usr/sbin/libra2-update against a fake release
    // directory, signature and all, the way tests/79-libra2-update.sh does.
    // What the owner is looking at is what the device draws from what the
    // helper actually says.
    {
        let says = |page: &mut update::Page, job: update::Job, ok: bool, out: &str, err: &str| {
            page.began(job);
            page.finished(ok, out, err);
        };
        let shoot_update = |page: &update::Page, name: &str| {
            update::publish(&ui, page, 3_600, true, Some(BUILT));
            ui.set_screen("update".into());
            ui.set_open_card("".into());
            shoot(&window, &buf, &ui, &dir, name);
        };

        // A device that has never looked.
        let mut idle = update::Page::new();
        says(&mut idle, update::Job::Status, true,
            include_str!("../fixtures/update-status-idle.txt"), "");
        shoot_update(&idle, "update-idle");

        // Up to date, which is the ordinary answer and not an error.
        let mut current = idle.clone();
        says(&mut current, update::Job::Check, true,
            include_str!("../fixtures/update-check-up-to-date.txt"),
            include_str!("../fixtures/update-check-up-to-date-stderr.txt"));
        shoot_update(&current, "update-up-to-date");

        // One found, with the release notes the manifest carried.
        let mut found = idle.clone();
        says(&mut found, update::Job::Check, true,
            include_str!("../fixtures/update-check-available.txt"), "");
        found.next = None;
        says(&mut found, update::Job::Notes, true,
            "Search from the top bar, a clock that knows the time, and this page.\n\
             Wi Fi now remembers networks you have joined before.\n", "");
        shoot_update(&found, "update-available");

        // Coming down: the bar, the percentage and the helper's own narration.
        let mut coming = found.clone();
        coming.began(update::Job::Download);
        for line in include_str!("../fixtures/update-download-progress.txt").lines() {
            coming.narrate(line);
        }
        coming.adopt(update::parse_state(
            "phase\tdownloading\npercent\t42\nversion\t0.8.0\nsize\t2201600\n\
             can_verify\tyes\ninstalled_version\t0.7.0\ninstalled_build\t200\n",
        ));
        shoot_update(&coming, "update-downloading");

        // On the card and ready, which is the one shot with the four-fact
        // sentence on it.
        let mut ready = update::Page::new();
        says(&mut ready, update::Job::Status, true,
            include_str!("../fixtures/update-status-ready.txt"), "");
        shoot_update(&ready, "update-ready");

        // Writing it, with the helper's own lines as they arrive.
        let mut installing = ready.clone();
        installing.began(update::Job::Install);
        for line in include_str!("../fixtures/update-install-done.txt").lines() {
            installing.narrate(line);
        }
        installing.adopt(update::parse_state(
            "phase\tinstalling\npercent\t60\nversion\t0.8.0\ncan_verify\tyes\n\
             installed_version\t0.7.0\ninstalled_build\t200\n",
        ));
        shoot_update(&installing, "update-installing");

        // A check that was refused, in the helper's own words.
        let mut refused = idle.clone();
        says(&mut refused, update::Job::Check, false, "",
            include_str!("../fixtures/update-check-bad-signature.txt"));
        shoot_update(&refused, "update-refused");

        // The state a device boots into after an install that stopped.
        let mut failed = update::Page::new();
        failed.adopt(update::parse_state(
            include_str!("../fixtures/update-state-failed.txt")));
        shoot_update(&failed, "update-failed");

        // And one that came back up on the new release.
        let mut done = update::Page::new();
        says(&mut done, update::Job::Status, true,
            include_str!("../fixtures/update-state-installed.txt"), "");
        shoot_update(&done, "update-installed");

        // A Live image, which has no updater on it at all.
        let mut live = update::Page::new();
        live.absent();
        shoot_update(&live, "update-no-updater");

        // The dot on the top bar, which is the whole of what a reader sees
        // until they open the page.
        update::publish(&ui, &found, 3_600, true, Some(BUILT));
        ui.set_screen("home".into());
        shoot(&window, &buf, &ui, &dir, "home-update-waiting");
        update::publish(&ui, &idle, 3_600, true, Some(BUILT));
    }

    // --- add apps (round 25b) ---------------------------------------------------
    //
    // The same rule as the page above: every state here is reached by driving
    // the real state machine with what `libra2-update apps` prints, so what the
    // owner is looking at is what the device draws.
    {
        const OFFERS: &str = "apps_offered\tkoreader\n\
            koreader_title\tKOReader\n\
            koreader_blurb\tBooks, PDFs and comics\n\
            koreader_licence\tAGPL-3.0\n\
            koreader_size\t31457280\n\
            koreader_plain_size\t105019392\n\
            koreader_version\tv2026.07.1 (build 425)\n\
            koreader_installed\t\n\
            koreader_state\tinstall\n";

        let shoot_apps = |page: &addapps::Page, name: &str| {
            addapps::publish(&ui, page);
            ui.set_screen("addapps".into());
            ui.set_open_card("".into());
            shoot(&window, &buf, &ui, &dir, name);
        };

        // A fresh card: the system is on the device and no app is.
        let mut fresh = addapps::Page::new();
        fresh.began(addapps::Job::List);
        fresh.finished(true, OFFERS, "");
        shoot_apps(&fresh, "addapps-install");

        // The same release on a device that has it, and has the version it
        // offers: the row still does something, and says what.
        let mut current = addapps::Page::new();
        current.began(addapps::Job::List);
        current.finished(
            true,
            &OFFERS
                .replace("koreader_state\tinstall", "koreader_state\tinstalled")
                .replace(
                    "koreader_installed\t\n",
                    "koreader_installed\tv2026.07.1 (build 425)\n",
                ),
            "",
        );
        shoot_apps(&current, "addapps-installed");

        // And one with an older image on the card, which is the row that says
        // both numbers.
        let mut stale = addapps::Page::new();
        stale.began(addapps::Job::List);
        stale.finished(
            true,
            &OFFERS
                .replace("koreader_state\tinstall", "koreader_state\tupdate")
                .replace(
                    "koreader_installed\t\n",
                    "koreader_installed\tv2026.07.1 (build 413)\n",
                ),
            "",
        );
        shoot_apps(&stale, "addapps-update");

        // Fetching one, with the helper's own narration as it lands.
        let mut getting = fresh.clone();
        getting.began(addapps::Job::Install("koreader".to_string()));
        for line in [
            "libra2-update: Checked that this release is genuine. (the signature matches primary.pub)",
            "libra2-update: Getting KOReader, 30.0 MB. (koreader.img.xz, from https://github.com/...)",
            "libra2-update: Getting it. (35 percent)",
        ] {
            getting.narrate(line);
        }
        shoot_apps(&getting, "addapps-working");

        // A refusal, in the helper's own words and nobody else's.
        let mut refused = fresh.clone();
        refused.began(addapps::Job::Install("koreader".to_string()));
        refused.finished(
            false,
            "",
            "libra2-update: Getting KOReader, 30.0 MB.\n\
             libra2-update: There is not enough room on the card. Take a few books off it \
             and try again. (KOReader needs 165000 kB free to download and unpack, and \
             there is 41000 kB)\n",
        );
        refused.next = None;
        shoot_apps(&refused, "addapps-refused");

        // A release that offers nothing, which is an ordinary release.
        let mut none = addapps::Page::new();
        none.began(addapps::Job::List);
        none.finished(true, "apps_offered\t\n", "");
        shoot_apps(&none, "addapps-none");

        // And a Live image, which has no updater on it at all.
        let mut live = addapps::Page::new();
        live.absent();
        shoot_apps(&live, "addapps-no-updater");

        // THE MENU A LONG PRESS OPENS IS MY APPS' OWN NOW (round 40d), so it
        // is shot with the rest of that screen rather than here: it is a row's
        // menu in My Library's register and no longer a box beside a plate.
        addapps::publish(&ui, &addapps::Page::new());
    }

    // --- going back to Kobo (round 12) -----------------------------------------
    //
    // Six states, and every word in five of them is the helper's own.
    // fixtures/return-*.txt were recorded by running
    // mainline/rootfs/usr/sbin/libra2-return-to-kobo against the development
    // unit's own card backup the way tests/83-return-to-kobo.sh drives it: the
    // recovery payload dumped out of p2 with debugfs, the unit's own hardware
    // record at sector 1024, and a card image the four writes really landed
    // in. What the owner is looking at here is what the device draws from what
    // the helper actually says.
    {
        let shoot_return = |page: &kobo::Page, name: &str| {
            kobo::publish(&ui, page);
            ui.set_screen("return".into());
            ui.set_open_card("".into());
            shoot(&window, &buf, &ui, &dir, name);
        };
        let feed = |page: &mut kobo::Page, job: kobo::Job, ok: bool, err: &str| {
            page.began(job);
            for line in err.lines() {
                page.narrate(line);
            }
            page.finished(ok, err);
        };

        const EXPLAIN: &str = include_str!("../fixtures/return-explain.txt");
        const ARMED: &str = include_str!("../fixtures/return-armed.txt");
        const BATTERY_LOW: &str = include_str!("../fixtures/return-battery-low.txt");

        // The page as a reader finds it: the helper's whole explanation, and
        // one action.
        let mut explained = kobo::Page::new();
        explained.opened();
        feed(&mut explained, kobo::Job::Explain, true, EXPLAIN);
        shoot_return(&explained, "return-explain");

        // After the first of the two steps, which starts nothing and only puts
        // the second action on the glass.
        let mut armed = explained.clone();
        armed.offered();
        shoot_return(&armed, "return-armed");

        // The run, with the helper's own lines as they arrive. Taken part way
        // through, which is the state a reader actually watches.
        let mut running = armed.clone();
        running.began(kobo::Job::Return);
        for line in ARMED.lines().take(9) {
            running.narrate(line);
        }
        shoot_return(&running, "return-running");

        // It finished. The device is on its way to Kobo's restore and the page
        // says what the next several minutes look like.
        let mut restarting = armed.clone();
        feed(&mut restarting, kobo::Job::Return, true, ARMED);
        shoot_return(&restarting, "return-restarting");

        // It refused, in the helper's own words, with nothing written.
        let mut refused = armed.clone();
        feed(&mut refused, kobo::Job::Return, false, BATTERY_LOW);
        shoot_return(&refused, "return-refused");

        // And a Live image, which has no recovery partition to read a helper
        // out of and so has no helper at all.
        let mut live = kobo::Page::new();
        live.absent();
        shoot_return(&live, "return-no-helper");

        // The row that opens it, on the last sheet of Device information. That
        // sheet has never had a shot of its own and DEVIATIONS 341 said one
        // was owed; the row this round adds is on it, so it is taken here.
        // Two presses on the pager, because the page a visit opens on is 1.
        ui.set_screen("settings".into());
        ui.set_screen("device".into());
        press(1120.0, 1360.0);
        press(1120.0, 1360.0);
        shoot(&window, &buf, &ui, &dir, "device-3");
        ui.set_screen("home".into());
        kobo::publish(&ui, &kobo::Page::new());
    }

    // --- connect to computer (round 13) ----------------------------------------
    //
    // Six states, and the words in them come from two places on purpose.
    // fixtures/usb-*.txt were recorded by running
    // mainline/rootfs/usr/sbin/libra2-usb the way tests/86-usb-share.sh drives
    // it, with layout.conf's own /dev/mmcblk0p3 and /mnt/onboard in place of a
    // scratch tree, so the sentences here carry the strings a reader on a
    // device would see. Everything else is the launcher's own and comes out of
    // libra2-launcher/src/usb.rs, which is where the line between the two is drawn.
    {
        let shoot_usb = |page: &usb::Page, name: &str| {
            usb::publish(&ui, page);
            ui.set_screen("usb".into());
            ui.set_open_card("".into());
            shoot(&window, &buf, &ui, &dir, name);
        };
        let answer = |page: &mut usb::Page, job: usb::Job, ok: bool, out: &str, err: &str| {
            page.began(job);
            page.finished(ok, out, err);
        };

        const IDLE: &str = include_str!("../fixtures/usb-status-idle.txt");
        const NO_CABLE_STATUS: &str =
            "gadget\tready\ncable\tdisconnected\nstorage\tidle\ncard\tmounted\nholders\t-\n";
        const SHARED: &str = include_str!("../fixtures/usb-status-shared.txt");
        const SHARED_PAUSED: &str =
            include_str!("../fixtures/usb-status-shared-paused.txt");
        const EJECTED_NOT_BACK: &str =
            include_str!("../fixtures/usb-status-ejected-not-back.txt");
        const SHARE_OK: &str = include_str!("../fixtures/usb-share-ok.txt");
        const SHARE_KOREADER: &str = include_str!("../fixtures/usb-share-koreader.txt");
        const UNSHARE_BUSY: &str = include_str!("../fixtures/usb-unshare-busy.txt");

        // The page as a reader finds it: what happens, what is true right now,
        // and one action.
        let mut ready = usb::Page::new();
        ready.opened();
        answer(&mut ready, usb::Job::Status, true, IDLE, "");
        shoot_usb(&ready, "usb-ready");

        // The same page with the cable out. Nothing is greyed and nothing is
        // withheld: the reading says what is true and the action is drawn
        // exactly as it is above (DEVIATIONS 242).
        let mut no_cable = usb::Page::new();
        answer(&mut no_cable, usb::Job::Status, true, NO_CABLE_STATUS, "");
        shoot_usb(&no_cable, "usb-no-cable");

        // A share that was refused because something is reading a book, which
        // is the refusal a reader will actually meet and the one section 15
        // says is the mechanism rather than a failure.
        let mut refused = ready.clone();
        answer(&mut refused, usb::Job::Share, false, "", SHARE_KOREADER);
        shoot_usb(&refused, "usb-refused");

        // The share going out. One action, and it says what is happening
        // rather than going grey.
        let mut connecting = ready.clone();
        connecting.began(usb::Job::Share);
        shoot_usb(&connecting, "usb-connecting");

        // The card is over there. Every word above the readings is the
        // helper's own, and the readings themselves come from the `status` the
        // launcher asks for the moment a share lands - which is the recorded
        // one, with the drive loaded and the card unmounted here.
        let mut shared = ready.clone();
        answer(&mut shared, usb::Job::Share, true, SHARE_OK, "");
        answer(&mut shared, usb::Job::Status, true, SHARED, "");
        shoot_usb(&shared, "usb-shared");

        // The same page after a share that had to stand one of this device's
        // own daemons down (DEVIATIONS 369). libra2-orientd keeps its log on
        // the card, so a share stops it and starts it again when the card comes
        // back, and the reader is told rather than left to find their screen
        // has stopped following the device. The second sentence is the
        // launcher's own: `status`'s sixth key is a list of program names,
        // which is data, and usb::paused_line turns it into the sentence.
        let mut shared_paused = ready.clone();
        answer(&mut shared_paused, usb::Job::Share, true, SHARE_OK, "");
        answer(&mut shared_paused, usb::Job::Status, true, SHARED_PAUSED, "");
        shoot_usb(&shared_paused, "usb-shared-paused");

        // Done, refused by the computer. The card is still over there, so the
        // page is too, and the sentence is the helper's underneath a line of
        // the shell's that the reader never sees, with one line of the page's
        // own after it naming the control to press next (round 68d).
        let mut held = shared.clone();
        answer(&mut held, usb::Job::Unshare, false, "", UNSHARE_BUSY);
        shoot_usb(&held, "usb-held");

        // THE THIRD PLACE THE CARD CAN BE (round 68d), and the bench sat in it
        // for minutes on 7 September 2026: the computer has ejected the drive,
        // so nothing is shared, and nothing has mounted the card again, so it
        // is not here either. The page offered Connect here until this round.
        let mut ejected = shared.clone();
        answer(&mut ejected, usb::Job::Status, true, EJECTED_NOT_BACK, "");
        shoot_usb(&ejected, "usb-not-back-yet");

        // And an image with no helper in it, which says so and offers the one
        // thing it can.
        let mut live = usb::Page::new();
        live.absent();
        shoot_usb(&live, "usb-no-helper");

        ui.set_screen("home".into());
        usb::publish(&ui, &usb::Page::new());
    }

    // --- connect over wi-fi (round 28) -----------------------------------------
    //
    // Four states, and the words in them come from two places for the reason
    // the block above gives. fixtures/share-*.txt were recorded by running
    // mainline/rootfs/usr/sbin/libra2-share-wifi the way tests/94-share-wifi.sh
    // drives it, against layout.conf's own /mnt/onboard/books, so the address
    // and the sentences here are the strings a reader on a device would see.
    // The two lines of instruction are the launcher's own, out of libra2-launcher/src/share.rs.
    //
    // THE CODE IS REAL. It is libra2-launcher/src/qr.rs encoding the same address the page
    // draws underneath it, at twelve device pixels a module, so a photograph
    // of one of these shots scans.
    //
    // ROUND 30 PUT TWO MORE CONTROLS ON THIS PAGE, so every shot below carries
    // them: a second switch for calibre's wireless device connection, driven
    // from fixtures/calibre-*.txt recorded the same way, and a row that goes
    // to the Reading progress sync page. The code moved to the right hand
    // column at the same time, because three controls and a 396 px picture do
    // not both fit above the navigation bar (ui/screens.slint says the
    // arithmetic).
    {
        // The two helpers behind one page, published together exactly as
        // main.rs publishes them, so a shot cannot show a state the device
        // could not be in.
        let shoot_page = |share_page: &share::Page,
                          cal: &calibre::Page,
                          sync_word: &str,
                          name: &str| {
            share::publish(&ui, share_page);
            ui.set_share_calibre_on(cal.connected());
            ui.set_share_sync_word(sync_word.into());
            let from_calibre = cal.notice();
            if !from_calibre.is_empty() {
                ui.set_share_notice(from_calibre.into());
            }
            ui.set_screen("share".into());
            shoot(&window, &buf, &ui, &dir, name);
        };
        let shoot_share = |page: &share::Page, name: &str| {
            shoot_page(page, &calibre::Page::new(), "Not set up", name);
        };
        let answer = |page: &mut share::Page, job: share::Job, ok: bool, out: &str, err: &str| {
            page.began(job);
            page.finished(ok, out, err);
        };
        let cal_answer =
            |page: &mut calibre::Page, job: calibre::Job, ok: bool, out: &str, err: &str| {
                page.began(job);
                page.finished(ok, out, err);
            };

        const OFF: &str = include_str!("../fixtures/share-status-off.txt");
        const READY: &str = include_str!("../fixtures/share-status-ready.txt");
        const SERVING: &str = include_str!("../fixtures/share-status-serving.txt");
        const ABSENT: &str = include_str!("../fixtures/share-status-absent.txt");
        const START_OK: &str = include_str!("../fixtures/share-start-ok.txt");
        const START_NO_WIFI: &str = include_str!("../fixtures/share-start-no-wifi.txt");

        // The radio is off, so there is no address. The page says the one
        // thing that is true and the row under it is the way to fix it. The
        // switch is drawn exactly as it is on every other state of this page
        // and takes exactly the same press (DEVIATIONS 242).
        let mut no_wifi = share::Page::new();
        no_wifi.opened();
        answer(&mut no_wifi, share::Job::Status, true, OFF, "");
        shoot_share(&no_wifi, "share-no-wifi");

        // The same page after the switch was pressed anyway, which is what
        // "nothing here is inert" comes to: the press ran the helper and the
        // helper's own refusal is on the glass.
        let mut refused = no_wifi.clone();
        answer(&mut refused, share::Job::Start, false, "", START_NO_WIFI);
        shoot_share(&refused, "share-refused");

        // The radio is up and nothing is being shared. One switch and nothing
        // else, because there is no address until there is a server.
        let mut ready = share::Page::new();
        answer(&mut ready, share::Job::Status, true, READY, "");
        shoot_share(&ready, "share-ready");

        // The door is open. The address is the helper's own composition, the
        // code under it is that address encoded, and the two lines are the
        // launcher's.
        let mut serving = ready.clone();
        answer(&mut serving, share::Job::Start, true, START_OK, "");
        answer(&mut serving, share::Job::Status, true, SERVING, "");
        shoot_share(&serving, "share-serving");

        // An image built with no file server in it, which says so and offers
        // the way books do arrive on one.
        let mut absent = share::Page::new();
        answer(&mut absent, share::Job::Status, true, ABSENT, "");
        shoot_share(&absent, "share-no-server");

        // THE SECOND SWITCH, round 30. The share is off and calibre is
        // connected, which is the state a reader is in while calibre is
        // copying books onto this device: one line at the foot, and it is the
        // daemon's own rather than the launcher's.
        const CAL_JOINED: &str = include_str!("../fixtures/calibre-status-joined.txt");
        const CAL_LOOKING: &str = include_str!("../fixtures/calibre-status-looking.txt");
        let mut looking = calibre::Page::new();
        cal_answer(&mut looking, calibre::Job::Status, true, CAL_LOOKING, "");
        shoot_page(&ready, &looking, "Off", "share-calibre-looking");

        let mut joined = calibre::Page::new();
        cal_answer(&mut joined, calibre::Job::Status, true, CAL_JOINED, "");
        shoot_page(&ready, &joined, "On", "share-calibre-connected");

        ui.set_screen("home".into());
        share::publish(&ui, &share::Page::new());
        ui.set_share_calibre_on(false);
        ui.set_share_sync_word("".into());
    }

    // --- reading progress sync, one shot per state (round 30) ----------------
    //
    // Every string on this page is composed in libra2-ui/src/kosync.rs, which is the
    // module the READER shares with this launcher, so what a shot shows is
    // what a reader meets in a book as well as on this page. Nothing here is
    // typed into the harness.
    {
        let shoot_sync = |account: &kosync::Account, last: &kosync::LastSync, notice: &str,
                          name: &str| {
            ui.set_sync_server(account.server.as_str().into());
            ui.set_sync_username(
                if account.username.is_empty() { kosync::NOT_SET } else { &account.username }
                    .into(),
            );
            ui.set_sync_password(
                if account.userkey.is_empty() {
                    kosync::NOT_SET.to_string()
                } else {
                    wifi::mask("......")
                }
                .into(),
            );
            ui.set_sync_register_word(kosync::REGISTER_WORD.into());
            ui.set_sync_register_label(kosync::register_label(account.logged_in()).into());
            ui.set_sync_login_word(
                if account.logged_in() { kosync::LOGOUT_WORD } else { kosync::LOGIN_WORD }.into(),
            );
            ui.set_sync_login_label(kosync::login_label(account.logged_in()).into());
            ui.set_sync_on(account.on);
            // A fixed clock, so that a shot is the same picture every time it
            // is taken: this is a preview and not a device.
            ui.set_sync_last(last.line(NOW + 600).into());
            ui.set_sync_notice(notice.into());
            ui.set_screen("sync".into());
            shoot(&window, &buf, &ui, &dir, name);
        };

        // A device nobody has set up. The public server is already in the
        // field, because that is the one this device would use, and every row
        // takes a press.
        shoot_sync(
            &kosync::Account::default(),
            &kosync::LastSync::default(),
            "",
            "sync-empty",
        );

        // The switch pressed with no account behind it, which is what "nothing
        // here is inert" comes to on this page.
        shoot_sync(
            &kosync::Account::default(),
            &kosync::LastSync::default(),
            kosync::NO_ACCOUNT,
            "sync-no-account",
        );

        // Logged in, sharing, and the line under the switch says when.
        let account = kosync::Account {
            server: kosync::DEFAULT_SERVER.to_string(),
            username: "justin".to_string(),
            userkey: md5::hex(b"a password nobody will ever see"),
            device_id: "0123456789abcdef0123456789abcdef".to_string(),
            on: true,
        };
        let last = kosync::LastSync { at: NOW, what: "push".to_string(), ok: true };
        shoot_sync(&account, &last, &kosync::status_sentence(kosync::Job::Auth, 200), "sync-on");

        // And a reader's own server, with the last attempt refused: the
        // server's own message is what is drawn, because "that user name is
        // taken" is a fact about somebody else's database.
        let mine = kosync::Account {
            server: "http://max.local:7200".to_string(),
            username: "justin".to_string(),
            userkey: md5::hex(b"another"),
            device_id: String::new(),
            on: false,
        };
        let failed = kosync::LastSync { at: NOW - 7200, what: "push".to_string(), ok: false };
        shoot_sync(
            &mine,
            &failed,
            &kosync::status_sentence(kosync::Job::Register, 402),
            "sync-own-server",
        );

        ui.set_screen("home".into());
    }

    // --- Get books, one shot per state (round 29) ----------------------------
    //
    // EVERY FEED HERE IS A REAL ONE. Each shot is the parser's own output from
    // a document saved off the wire into fixtures/, driven through the same
    // `opds::publish` the device calls, so what the owner is looking at is what
    // this launcher draws from what Project Gutenberg and textos.info actually
    // send. Not one row on these pages is typed in.
    {
        let feed = |name: &str, base: &str| -> opds::Feed {
            let path =
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name);
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            opds::parse(&text, base).unwrap_or_else(|e| panic!("{name} is not a feed: {e}"))
        };
        let shoot_books = |page: &opds::Page, name: &str| {
            opds::publish(&ui, page);
            ui.set_screen("get-books".into());
            shoot(&window, &buf, &ui, &dir, name);
        };

        // The shelf as a device ships: the five KOReader offers, each with the
        // host it asks, and the row that adds a sixth.
        let shelf = opds::Page::new(opds::shipped());
        shoot_books(&shelf, "get-books");

        // A catalogue's own menu, in My Library's own box, off the row's own
        // ellipsis. Two rows, because there are exactly two things to do to a
        // catalogue.
        let mut menu = shelf.clone();
        menu.menu = Some(1);
        shoot_books(&menu, "get-books-menu");

        // A navigation feed: Project Gutenberg's front page, where every row
        // leads somewhere and the right-hand column is the catalogue's own
        // sentence about it.
        let mut nav = opds::Page::new(opds::shipped());
        nav.open = "Project Gutenberg".into();
        nav.enter(
            "https://m.gutenberg.org/ebooks.opds/?format=opds",
            feed("opds-gutenberg-root.xml", "https://m.gutenberg.org/ebooks.opds/?format=opds"),
        );
        shoot_books(&nav, "get-books-feed");

        // An acquisition feed: twelve books off a real search of textos.info,
        // nine to a page, each saying what it is and how big it is. The chip
        // says what was searched for and the bar says there is a second page.
        let mut books = opds::Page::new(opds::shipped());
        books.open = "textos.info".into();
        books.enter(
            "https://www.textos.info/catalogo.atom",
            feed("opds-textos-root.xml", "https://www.textos.info/catalogo.atom"),
        );
        books.enter(
            "https://www.textos.info/busqueda.atom&query=quijote",
            feed("opds-textos-search.xml", "https://www.textos.info/"),
        );
        books.searched = "quijote".into();
        shoot_books(&books, "get-books-search");

        // The same page with a book coming down, which is what the band is
        // for: the title and how far it has got, and nothing else moves.
        let mut coming = books.clone();
        coming.download = Some(opds::Download {
            title: "Don Quijote de la Mancha".into(),
            dest: std::path::PathBuf::from(
                "/mnt/onboard/books/textos.info/Don Quijote de la Mancha - Miguel de Cervantes.epub",
            ),
            progress: opds::Progress { so_far: 1_310_720, total: Some(3_145_728) },
        });
        shoot_books(&coming, "get-books-downloading");

        // And a refusal, in the helper's own words. The page is exactly the
        // page it was: nothing is greyed and nothing is taken away, the band
        // simply says what happened (DEVIATIONS 242).
        let mut refused = nav.clone();
        refused.notice = opds::reason(
            "libra2-opds: fetching https://standardebooks.org/feeds/opds\n\
             libra2-opds: That catalogue could not be reached. Check the connection and the \
             address, and try again.\n",
        );
        shoot_books(&refused, "get-books-refused");

        // ROUND 59: A CALIBRE LISTING THAT CONTINUES, and its head.
        //
        // The bench's own catalogue, cut to nine entries over two feed pages
        // so the whole of it fits in a fixture: `calibre Library :: By Title`
        // with a rel="next" and an opensearch:totalResults, a publisher on
        // some of the entries and not on others, and three titles carrying the
        // typographic marks that used to draw as gaps.
        let calibre = |page: u8| -> opds::Feed {
            feed(
                &format!("opds-calibre-page-{page}.xml"),
                "https://max.local:8083/opds/navcatalog/4e6577657374",
            )
        };
        let mut listing = opds::Page::new(opds::shipped());
        listing.open = "max.local".into();
        listing.enter("https://max.local:8083/opds/navcatalog/4e6577657374", calibre(1));
        shoot_books(&listing, "get-books-calibre");

        // AND THE FIVE TYPOGRAPHIC MARKS, MEASURED (round 59).
        //
        // The third row's title is `\u{2018}Quotes\u{2019} and \u{201c}Marks\u{201d}\u{2026}`, which is short
        // enough that the column does not elide it. The same title with the
        // five marks taken out is rendered into the same box and the ink in it
        // counted: the difference is the glyphs themselves reaching the glass.
        // Before this round they did not - the compiler embedded no glyph for
        // any of them - and the two counts would have been the same.
        {
            let row = 2usize;
            let (_, mid) = opds::row_mid(row);
            let y0 = (mid - 50.0) as usize;
            let y1 = (mid + 20.0) as usize;
            let x0 = 97usize;
            let x1 = 700usize;
            let with = ink_in(&buf, W, x0, x1, y0, y1);
            let mut plain = listing.clone();
            plain.feed.entries[row].title =
                plain.feed.entries[row].title.chars().filter(|c| !MARKS.contains(c)).collect();
            opds::publish(&ui, &plain);
            render(&window, &buf);
            let without = ink_in(&buf, W, x0, x1, y0, y1);
            println!(
                "  the five typographic marks on a catalogue row: {with} px of ink with \
                 them and {without} without, so the glyphs are worth {} px",
                with as i64 - without as i64
            );
            assert!(
                with > without + 40,
                "the five marks add only {} px of ink to the row, so the compiler has \
                 embedded no glyph for them and they are drawing as gaps",
                with as i64 - without as i64
            );
            opds::publish(&ui, &listing);
            render(&window, &buf);
        }

        // AND THE RAIL, WHICH RUNS BETWEEN THE CHEVRONS (round 60b). Read off
        // the frame that was just taken and held against `listgeom`, so the
        // .slint and the Rust cannot come to disagree about where this list's
        // rail is - and read as BANDS, so the paper between the track and each
        // chevron is what is being proved rather than assumed.
        {
            let got = rail_bands(&buf, W);
            let r = listgeom::OPDS.rail();
            println!(
                "  Get books' rail: bands {got:?} against a track of {}..{} between \
                 chevrons on {} and {}",
                r.track_y,
                r.track_foot(),
                r.up_y,
                r.down_y,
            );
            rail_is(&got, listgeom::OPDS, "Get books");
        }

        // AND THE HEAD, AGAINST MANAGE BOOKS' OWN RENDER. Both draw
        // `ListHead`, so this is a check that the component is what reaches
        // the glass on both screens rather than a claim that it is.
        {
            let mine = (head_bands(&buf, W, 60, 140), head_bands(&buf, W, 180, 1100));
            ui.set_screen("manage".into());
            render(&window, &buf);
            let theirs = (head_bands(&buf, W, 60, 140), head_bands(&buf, W, 180, 1100));
            // Manage books' own rail, on the same render: it is the screen
            // round 60 was asked about, and the screen whose lower chevron is
            // the one on this device that stands in the paper under the rows.
            {
                let got = rail_bands(&buf, W);
                let r = listgeom::MANAGE.rail();
                println!(
                    "  Manage books' rail: bands {got:?} against a track of {}..{} \
                     between chevrons on {} and {}",
                    r.track_y,
                    r.track_foot(),
                    r.up_y,
                    r.down_y,
                );
                rail_is(&got, listgeom::MANAGE, "Manage books");
            }
            println!(
                "  the Get books head against Manage books': the chevron is rows {:?} \
                 against {:?}, the title {:?} against {:?}, the hairline {:?} against {:?}",
                mine.0.first().map(|b| (b.0, b.1)),
                theirs.0.first().map(|b| (b.0, b.1)),
                mine.1.first().map(|b| (b.0, b.1)),
                theirs.1.first().map(|b| (b.0, b.1)),
                mine.0.last().map(|b| (b.0, b.1)),
                theirs.0.last().map(|b| (b.0, b.1)),
            );
            assert_eq!(
                mine.0.first(),
                theirs.0.first(),
                "the two heads draw their chevron on different rows"
            );
            assert_eq!(
                mine.1.first().map(|b| (b.0, b.1)),
                theirs.1.first().map(|b| (b.0, b.1)),
                "the two heads set their title on different rows"
            );
            assert_eq!(
                mine.0.last(),
                theirs.0.last(),
                "the two heads put their hairline on different rows"
            );
            ui.set_screen("get-books".into());
        }

        // The same listing with the second feed page joined to it: nine
        // entries, a page of rows, and a count that says so.
        let mut joined = listing.clone();
        joined.append(calibre(2));
        shoot_books(&joined, "get-books-calibre-more");

        // And its second page, which is the rows the second fetch brought.
        let mut over = joined.clone();
        over.page = 1;
        shoot_books(&over, "get-books-calibre-page-2");

        // A SEARCH OVER THE SAME CATALOGUE, which is where the crumb is the
        // reader's own words rather than the catalogue's path.
        let mut found = listing.clone();
        found.searched = "eliot".into();
        found.search = Some(opds::Search::Template(
            "https://max.local:8083/opds/search/{searchTerms}".into(),
        ));
        shoot_books(&found, "get-books-calibre-search");

        ui.set_screen("home".into());
        opds::publish(&ui, &opds::Page::new(opds::shipped()));
    }

    // --- the Wi-Fi surfaces, one shot per state ------------------------------
    //
    // Round 9d. Every state below is reached by driving the REAL state machine
    // with the helper's own recorded output, so what the owner is looking at is
    // what the device draws from what /usr/sbin/libra2-wifi actually says. Not
    // one property here is typed in by hand.
    //
    // The board is raised for the login shots the way the device raises it,
    // which is by putting a screen with a focused TextInput on the glass: no
    // flag is set, and if that chain ever breaks these shots come out with no
    // keyboard in them.
    {
        let helper_says = |page: &mut wifi::Page, job: wifi::Job, ok: bool, out: &str, err: &str| {
            page.began(job);
            page.finished(ok, out, err);
        };
        let shoot_wifi = |ui: &MainWindow, page: &wifi::Page, screen: &str, name: &str| {
            wifi::publish(ui, page);
            ui.set_screen(screen.into());
            ui.set_open_card("".into());
            shoot(&window, &buf, &ui, &dir, name);
        };

        // The connection page with the radio off, which is the state a device
        // ships in: no switch file on the card and no config beside it.
        let mut off = wifi::Page::new();
        helper_says(&mut off, wifi::Job::Status, true,
            include_str!("../fixtures/wifi-status-off.txt"), "");
        helper_says(&mut off, wifi::Job::Known, true,
            include_str!("../fixtures/wifi-known.txt"), "");
        shoot_wifi(&ui, &off, "wifi", "wifi-off");

        // And the same page when the switch was pressed and the helper said no.
        // The sentence is the HELPER'S, not one of the launcher's invention:
        // see wifi::reason.
        let mut refused = off.clone();
        helper_says(&mut refused, wifi::Job::Switch(true), false, "",
            "libra2-wifi: the switch is on but wpa_supplicant is not answering\n");
        shoot_wifi(&ui, &refused, "wifi", "wifi-refused");

        // The list while a scan is out. Stock has no spinner and nor do we: the
        // word is the whole of it, and it sits beside Re-scan rather than above
        // the list, so the rows do not move under the reader's finger.
        let mut scanning = net.clone();
        scanning.began(wifi::Job::Scan);
        shoot_wifi(&ui, &scanning, "wifi-join", "wifi-join-scanning");

        // A quiet room. Not a failure, and it says nothing about a broken
        // radio: a working Libra 2 with nothing in range shows exactly this.
        let mut empty = wifi::Page::new();
        helper_says(&mut empty, wifi::Job::Status, true,
            "switch\ton\nradio\tloaded\nsupplicant\trunning\nstate\tDISCONNECTED\n", "");
        helper_says(&mut empty, wifi::Job::Scan, true, "", "");
        shoot_wifi(&ui, &empty, "wifi-join", "wifi-join-empty");

        // Edit known networks. Three remembered, from the same recording, in
        // its two states: nothing ticked and everything ticked.
        // Nothing ticked is the shot the screens loop above already took, so
        // this is the other one.
        let mut edit = net.clone();
        edit.tick_all(true);
        shoot_wifi(&ui, &edit, "wifi-edit", "wifi-edit-all");
        // And a device that has never joined anything, which is what a page
        // with a band, a button and no rows has to be able to say.
        let mut nothing_known = net.clone();
        helper_says(&mut nothing_known, wifi::Job::Known, true, "", "");
        shoot_wifi(&ui, &nothing_known, "wifi-edit", "wifi-edit-empty");

        // The login page, in every state it has.
        //
        // The commit key reads "Join" here, which is stock's own word
        // (IMG_2649) and the reason libra2-ui/src/keyboard.rs takes the word as a
        // parameter.
        let join_board = || {
            let mut kb = keyboard::Keyboard::new("Join");
            kb.press(index_of(false, keyboard::Kind::Shift));
            kb.press(index_of(false, keyboard::Kind::Shift));
            kb.press(index_of(false, keyboard::Kind::Shift));
            kb
        };
        let open_login = |ui: &MainWindow, page: &wifi::Page, password: &str| {
            // Closed first, with a render in between, so the page's fields are
            // created afresh and take the focus again. On the device that is
            // free: every login creates the page from nothing.
            ui.set_screen("wifi".into());
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            window.draw_if_needed(|r| {
                let mut b = buf.borrow_mut();
                r.render(&mut b[..], W);
            });
            wifi::publish(ui, page);
            ui.set_commit_label("Join".into());
            publish(ui, &join_board());
            let ssid = page.login.as_ref().map(|l| l.ssid.clone()).unwrap_or_default();
            ui.set_wifi_login_ssid(ssid.into());
            ui.set_wifi_password(password.into());
            // The mask is composed by the same function the device calls on
            // every keystroke. Slint's own password mode is not used at all:
            // it masks with U+25CF, which none of the three fonts in this image
            // has a glyph for, so the field would draw nothing. See wifi::mask.
            ui.set_wifi_mask(wifi::mask(password).into());
            ui.set_screen("wifi-login".into());
        };

        let mut login = net.clone();
        login.open_login("guest");
        open_login(&ui, &login, "");
        shoot(&window, &buf, &ui, &dir, "wifi-login");

        // Typed and masked, which is the state a reader spends the most time
        // in and the one Slint could not have drawn at all.
        open_login(&ui, &login, "swordfish");
        shoot(&window, &buf, &ui, &dir, "wifi-login-typed");

        // Show password ticked: the real field, caret and all, comes back.
        let mut shown = login.clone();
        if let Some(l) = shown.login.as_mut() {
            l.show = true;
        }
        open_login(&ui, &shown, "swordfish");
        shoot(&window, &buf, &ui, &dir, "wifi-login-shown");

        // A join in flight.
        let mut joining = login.clone();
        joining.began(wifi::Job::Join { ssid: "guest".into(), from_login: true });
        open_login(&ui, &joining, "swordfish");
        shoot(&window, &buf, &ui, &dir, "wifi-login-joining");

        // AND THE WRONG PASSWORD, which is the shot this whole page exists for.
        // The page stays up, the typing is still in it, and the words are the
        // helper's own.
        let mut refused_join = login.clone();
        refused_join.began(wifi::Job::Join { ssid: "guest".into(), from_login: true });
        refused_join.finished(false, "",
            include_str!("../fixtures/wifi-join-wrong-password.txt"));
        open_login(&ui, &refused_join, "swordfish");
        shoot(&window, &buf, &ui, &dir, "wifi-login-failed");

        // Add network: a hidden one, so the name is a field too and the
        // sentence changes to say so.
        let mut adding = net.clone();
        adding.open_add();
        open_login(&ui, &adding, "");
        ui.set_wifi_login_ssid("".into());
        shoot(&window, &buf, &ui, &dir, "wifi-login-add");

        // Back to the state the rest of this harness expects.
        ui.set_screen("home".into());
        ui.set_wifi_login_ssid("".into());
        ui.set_wifi_password("".into());
        ui.set_wifi_mask("".into());
        ui.set_commit_label("Rename".into());
        publish(&ui, &board(&[]));
        wifi::publish(&ui, &net);
    }

    // --- radios off ----------------------------------------------------------
    // A radio that is off is crossed out in ink and keeps its slot, so the
    // cluster keeps its pitch and no icon can move out from under its own
    // notch. Bluetooth is off in every one of these shots, because nothing in
    // this build can turn it on - which is the point: it is drawn at full ink
    // weight with a slash, not dimmed.
    ui.set_wifi_on(false);
    shoot(&window, &buf, &ui, &dir, "home-wifi-off");
    ui.set_open_card("light".into());
    shoot(&window, &buf, &ui, &dir, "card-light-wifi-off");
    ui.set_open_card("".into());
    ui.set_wifi_on(true);

    // Bluetooth switched on, which nothing on this device can do but which the
    // card's switch can ask for. The slash comes off the glyph when it does.
    ui.set_bt_on(true);
    ui.set_open_card("bt".into());
    shoot(&window, &buf, &ui, &dir, "card-bt-on");
    ui.set_open_card("".into());
    ui.set_bt_on(false);

    // --- the terminal ---------------------------------------------------------
    //
    // The grid in these shots is NOT drawn by Slint. libra2-ui/src/termdraw.rs writes it
    // into the same surface, after the scene, exactly as the loop in main.rs
    // does, so what is on the page here is what is on the glass there.
    //
    // The content is a PROBE and it says so: a shell session invented here
    // would be this harness's fourth go at showing the owner something the
    // device does not have. What these two transcripts contain is either
    // generic - the printable characters, a reverse video header, a rule at
    // the right-hand column - or a reader's own files, which is the same
    // licence card() has.
    {
        ui.set_screen("terminal".into());
        ui.set_open_card("".into());
        ui.set_terminal_exited(false);
        ui.set_terminal_scrolled(false);
        // WITH THE TERMINAL KEY STRIP, which is the board this page really
        // has. A shot of the plain board here would be a picture of a page
        // the device does not draw.
        publish(&ui, &strip_board(&[]));
        ui.set_commit_label("Enter".into());
        let (gx, gy, gw, gh) = termdraw::area();
        ui.set_term_x(gx as f32);
        ui.set_term_y(gy as f32);
        ui.set_term_w(gw as f32);
        ui.set_term_h(gh as f32);
        println!(
            "terminal: {} columns by {} rows, cell {}x{} at {} px, grid {}x{} at {},{}",
            term::COLS,
            term::ROWS,
            termdraw::CELL_W,
            termdraw::CELL_H,
            termdraw::GLYPH_PX,
            gw,
            gh,
            gx,
            gy
        );

        // Everything the grid can draw, in one screen, so a face or a
        // threshold change is visible rather than argued about.
        // Exactly 68 columns of reverse video, padded here rather than counted
        // by eye, so the band runs edge to edge and nothing wraps onto the row
        // below it.
        let header = format!("{:<68}", "  PID  PPID USER   COMMAND     a reverse video header");
        let mut probe = vec![format!("\x1b[7m{header}\x1b[0m\r\n")];
        probe.push("~ # \x1b[1;34mls\x1b[0m -- colour is parsed and then dropped\r\n".into());
        for row in 0..6 {
            let line: String = (0..68)
                .map(|c| {
                    let code = 0x20u32 + ((row * 68 + c) % 95) as u32;
                    char::from_u32(code).unwrap()
                })
                .collect();
            probe.push(format!("{line}\r\n"));
        }
        probe.push("\x1b[4munderline\x1b[0m, and the two accents the board can type: ".into());
        probe.push("\u{c0}\u{ff} \u{20ac}\r\n".into());
        probe.push(format!("{}\r\n", "-".repeat(68)));
        probe.push("~ # ".into());

        let mut parser: vt100::Parser<term::Answers> =
            vt100::Parser::new_with_callbacks(term::ROWS, term::COLS, term::SCROLLBACK, term::Answers::default());
        for chunk in &probe {
            parser.process(chunk.as_bytes());
        }
        shoot_terminal(&window, &buf, &dir, "terminal", &term::snapshot(parser.screen()));

        // --- what one keystroke costs -----------------------------------------
        //
        // The number the round is judged on. One character echoed at the
        // prompt, diffed against the frame before it, and the answer measured
        // rather than reasoned about: how many rectangles, how many cells, how
        // many pixels, and how long the raster takes on this host.
        //
        // The host is not the device - an i.MX6SLL at 198 to 996 MHz is a good
        // deal slower than whatever ran this - so the TIME is a lower bound and
        // the AREA is exact. The area is the half that decides what the panel
        // does, because on this device the rectangle written is the update.
        let before = term::snapshot(parser.screen());
        parser.process(b"l");
        let after = term::snapshot(parser.screen());
        let rects = term::damage(&before, &after);
        let cells: usize = rects.iter().map(|r| r.cells()).sum();
        let px: usize = rects
            .iter()
            .map(|r| {
                let (_, _, w, h) = termdraw::pixels(*r);
                w * h
            })
            .sum();
        let reps = 200;
        let start = Instant::now();
        for _ in 0..reps {
            let rs = term::damage(&before, &after);
            let mut b = buf.borrow_mut();
            for r in rs {
                termdraw::draw(&mut b[..], W, &after, r, false);
            }
        }
        let each = start.elapsed() / reps;
        println!(
            "terminal: one echoed character costs {} rect(s), {cells} cell(s), {px} px \
             ({:.2}% of the grid), rastered in {:?} on this host",
            rects.len(),
            100.0 * px as f32 / (termdraw::GRID_W * termdraw::GRID_H) as f32,
            each
        );
        println!(
            "terminal: a whole-grid repaint is {} px, {:.0} times as much",
            termdraw::GRID_W * termdraw::GRID_H,
            (termdraw::GRID_W * termdraw::GRID_H) as f32 / px as f32
        );

        // Paged back into the scrollback, which is a different page as well as
        // a different grid: the head grows a label.
        for i in 0..40 {
            parser.process(format!("history line {i}\r\n").as_bytes());
        }
        parser.screen_mut().set_scrollback(term::SCROLL_STEP);
        ui.set_terminal_scrolled(true);
        shoot_terminal(&window, &buf, &dir, "terminal-scrolled", &term::snapshot(parser.screen()));
        parser.screen_mut().set_scrollback(0);
        ui.set_terminal_scrolled(false);

        // A reader's own card, listed. Representative in the same way card()
        // is: what is on somebody's card is theirs, not the image's.
        let mut session: vt100::Parser<term::Answers> =
            vt100::Parser::new_with_callbacks(term::ROWS, term::COLS, term::SCROLLBACK, term::Answers::default());
        for line in [
            "~ # cd /mnt/onboard/books\r\n",
            "/mnt/onboard/books # ls\r\n",
            "A Wizard of Earthsea.epub    Regime Change.epub\r\n",
            "Andromache.epub              scan-of-a-map.pdf\r\n",
            "Fiction                      shakespeare-sonnets.txt\r\n",
            "/mnt/onboard/books # ",
        ] {
            session.process(line.as_bytes());
        }
        shoot_terminal(&window, &buf, &dir, "terminal-session", &term::snapshot(session.screen()));

        // No shell. The grid is covered by the page's own line, which is drawn
        // by Slint rather than rasterised, so this shot is the one that proves
        // the two do not fight over the same rectangle.
        ui.set_terminal_exited(true);
        shoot(&window, &buf, &ui, &dir, "terminal-no-shell");
        ui.set_terminal_exited(false);

        // --- the terminal key strip, in its three states -----------------------
        //
        // The row DEVIATIONS 260 asked for and 268 delivers. One shot per
        // Ctrl state, because "on for the next keystroke" and "on until I say
        // otherwise" have to be tellable apart at a glance: a reader who
        // cannot see which one they are in sends a control code they did not
        // mean to, and on this page that can stop a program.
        shoot_terminal(
            &window,
            &buf,
            &dir,
            "terminal-strip",
            &term::snapshot(session.screen()),
        );
        publish(&ui, &strip_board(&[keyboard::Kind::Ctrl]));
        shoot_terminal(
            &window,
            &buf,
            &dir,
            "terminal-strip-ctrl",
            &term::snapshot(session.screen()),
        );
        publish(&ui, &strip_board(&[keyboard::Kind::Ctrl, keyboard::Kind::Ctrl]));
        shoot_terminal(
            &window,
            &buf,
            &dir,
            "terminal-strip-ctrl-locked",
            &term::snapshot(session.screen()),
        );
        // And the strip standing still while the board under it changes, which
        // is the property that makes it worth having: shift relabels forty six
        // keys and leaves these nine alone.
        publish(&ui, &strip_board(&[keyboard::Kind::Shift]));
        shoot_terminal(
            &window,
            &buf,
            &dir,
            "terminal-strip-shift",
            &term::snapshot(session.screen()),
        );
        publish(&ui, &strip_board(&[]));

        println!(
            "terminal: the strip is {} keys on one row of {} px; the band starts at {} \
             rather than {}, and the grid is {} rows rather than the {} it held before it",
            keyboard::layout(true).len() - keyboard::layout(false).len(),
            keyboard::ROW_H,
            keyboard::STRIP_TOP,
            keyboard::TOP,
            term::ROWS,
            (keyboard::TOP as usize - termdraw::GRID_TOP) / termdraw::CELL_H,
        );

        ui.set_commit_label("Rename".into());
        ui.set_keys(slint::ModelRc::new(slint::VecModel::<KeyCap>::from(vec![])));
        ui.set_screen("home".into());
    }

    // --- Ctrl-C, on a real shell ---------------------------------------------
    //
    // The one thing in this round that cannot be proved without a process on
    // the other end. Everything else - the latch, the key codes, the bytes -
    // is a unit test; whether 0x03 actually reaches the line discipline and
    // becomes a SIGINT is a property of the PTY, the session, the controlling
    // terminal and the foreground process group, and the only way to know is
    // to start a shell, run something that will not finish, and interrupt it.
    //
    // It runs here rather than in `cargo test` because it forks a shell and
    // waits on wall-clock time. The keystrokes go through the real board and
    // the real mapping: keyboard::Keyboard presses, term::key_bytes, and the
    // session's own write.
    ctrl_c_interrupts_a_running_program()?;

    // --- dark mode ----------------------------------------------------------
    // The box on Device information page 1 drives Theme.dark, and every colour
    // in the UI is derived from it. These are the proof that it reaches further
    // than the row that toggles it.
    ui.global::<Appearance>().set_dark(true);
    shoot(&window, &buf, &ui, &dir, "home-dark");
    ui.set_screen("apps".into());
    shoot(&window, &buf, &ui, &dir, "apps-dark");
    ui.set_screen("library".into());
    shoot(&window, &buf, &ui, &dir, "library-dark");
    ui.set_confirm_name("The Left Hand of Darkness.epub".into());
    shoot(&window, &buf, &ui, &dir, "library-confirm-dark");
    ui.set_confirm_name("".into());
    ui.set_screen("home".into());
    ui.set_open_card("light".into());
    shoot(&window, &buf, &ui, &dir, "card-light-dark");
    ui.set_open_card("wifi".into());
    shoot(&window, &buf, &ui, &dir, "card-wifi-dark");
    ui.set_open_card("batt".into());
    shoot(&window, &buf, &ui, &dir, "card-batt-dark");
    ui.set_open_card("".into());
    ui.set_screen("wifi".into());
    shoot(&window, &buf, &ui, &dir, "wifi-dark");
    ui.global::<Appearance>().set_dark(false);

    // --- auto rotate, all four ways the device can be held -------------------
    //
    // These four are of the PANEL rather than of the portrait surface: 1680 by
    // 1264, landscape, which is what /dev/fb0 is on this device whichever way
    // up the reader is holding it. The image in each is the launcher's own
    // frame put through the launcher's own blit at the rotation the launcher
    // would choose, so what they show is what the glass would show.
    //
    // Two of the four turn the picture and two do not, and that is the design:
    // the launcher follows the two portraits and holds what it has through the
    // two landscapes, because every page in ui/screens.slint is laid out on a
    // fixed portrait and stock does not put its home screen in landscape
    // either. libra2-ui/src/orient.rs carries the argument.
    println!("orientation shots (the panel, 1680x1264, as the glass would hold it):");
    ui.set_screen("home".into());
    let mut held = fb::Rotation::Cw90;
    for token in [
        "portrait-right",
        "portrait-left",
        "landscape-buttons-down",
        "landscape-buttons-up",
    ] {
        // Which side the page keys are on follows the rotation, and Rust
        // publishes it here exactly as main.rs does.
        held = shoot_orientation(&window, &buf, &dir, held, token);
    }

    // The three portrait-sized shots of the orientation chooser's own page
    // went with Reading settings in round 9f (DEVIATIONS 341). What they
    // proved - that a settings page lays out identically in both portraits,
    // and that the chooser reads Portrait when the lock is on - is proved by
    // the hit test in both portraits and by the four panel shots above, and
    // this round adds no shot to replace them.

    // --- the sleeping and powered-off faces ---------------------------------
    //
    // Before the reading view, because that one creates a second component and
    // takes the window with it. These need no window at all, but they are
    // easier to find in a run that reads top to bottom.
    shoot_faces(&dir);

    // --- the reading view ---------------------------------------------------
    //
    // LAST, and it has to be last. Creating a second component on this
    // platform makes it the window's, so every shot above has to have been
    // taken before this line, and the window is resized for the landscape
    // shot and not put back.
    shoot_reader(&window, &dir);

    // --- and the Files app --------------------------------------------------
    //
    // After the reading view, and for the same reason it is after everything
    // else: creating a component on this platform makes it the window's, so a
    // third one has to come after the second. The window is resized back to
    // portrait here, because the reading view's last shot is landscape.
    shoot_files(&window, &dir);

    // And the Calculator (round 41a), after the Files app for the reason the
    // Files app is after the reading view: creating a component on this
    // platform makes it the window's, so a fourth one has to come after the
    // third. It takes the window landscape and back again, which is why
    // nothing is shot after it.
    shoot_calculator(&window, &dir);

    // AND ROUND 41b'S THREE GAMES, after the Calculator for the Calculator's
    // own reason: a component created on this platform becomes the window's,
    // so each new one has to come after the last. Each takes the window
    // landscape and back again.
    shoot_chess(&window, &dir);
    shoot_sudoku(&window, &dir);
    shoot_tiles(&window, &dir);

    // AND ROUND 41d'S FIRST TWO, for the same reason a fifth and a sixth time.
    shoot_blocks(&window, &dir);
    shoot_five(&window, &dir);

    // AND ROUND 41c'S NOTES, last, for the same reason: a component created on
    // this platform becomes the window's, so the newest one has to come after
    // the last.
    shoot_notes(&window, &dir);

    Ok(())
}

/// Every screen the Files app has (round 26).
///
/// The rows and the menus are published by `libra2-files/src/view.rs`, which is the
/// module the app itself publishes with, so nothing in a shot is this
/// harness's opinion. The listing is a PROBE and says so: this binary has no
/// card in it, and a listing that looked like somebody's books would be a
/// picture nobody could tell from a bug.
fn shoot_files(window: &Rc<MinimalSoftwareWindow>, dir: &str) {
    println!();
    println!("Files, the card as an app (round 26). The listing is a probe: this");
    println!("binary has no card in it.");

    let win = match filesui::FilesWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Files window would not build: {e:?}");
            return;
        }
    };
    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); W * H]);

    let mut b = browse::Browser::new(std::path::PathBuf::from("/mnt/onboard"), true);
    let entry = |name: &str, is_dir: bool, size: u64| files::Entry {
        name: name.to_string(),
        is_dir,
        size,
        mtime: 1_756_598_400,
    };
    b.entries = vec![
        entry("Fiction", true, 0),
        entry("Reference", true, 0),
        entry("A Wizard of Earthsea.epub", false, 412_000),
        entry("Regime Change.epub", false, 2_300_000),
        entry("scan-of-a-map.pdf", false, 18_400_000),
        entry("shakespeare-sonnets.txt", false, 9_000),
        entry("The Left Hand of Darkness.epub", false, 534_000),
        entry("field-notes.ods", false, 44_000),
        entry("READTHIS", false, 1_000),
    ];
    // What is installed, so the glyph on a row is the same `opens=` answer a
    // tap on it is routed by. It is the launcher's own scan, exactly as the
    // grid's is above.
    let installed = installed();

    let shot = |name: &str, b: &browse::Browser| {
        filesview::publish(&win, b, &installed);

        for _ in 0..2 {
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            window.draw_if_needed(|r| {
                let mut buf = buf.borrow_mut();
                r.render(&mut buf[..], W);
            });
        }
        let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
        match write_bmp(&path, &buf.borrow()) {
            Ok(()) => println!("{}", path.display()),
            Err(e) => eprintln!("{}: {e}", path.display()),
        }
    };

    shot("files", &b);

    b.page = 1;
    shot("files-page-2", &b);
    b.page = 0;

    b.menu = browse::Menu::Row(2);
    shot("files-row-menu", &b);
    b.menu = browse::Menu::Overflow;
    shot("files-overflow", &b);
    b.menu = browse::Menu::None;

    b.sheet = browse::Sheet::Confirm {
        row: 2,
        name: "A Wizard of Earthsea.epub".into(),
        id: files::FileId { size: 412_000, mtime: 1_756_598_400 },
        is_dir: false,
    };
    shot("files-confirm-delete", &b);

    b.sheet = browse::Sheet::Move {
        row: 2,
        name: "A Wizard of Earthsea.epub".into(),
        folders: vec![
            browse::Folder {
                label: "Card".into(),
                path: std::path::PathBuf::from("/mnt/onboard"),
                current: true,
            },
            browse::Folder {
                label: "Card/Fiction".into(),
                path: std::path::PathBuf::from("/mnt/onboard/Fiction"),
                current: false,
            },
            browse::Folder {
                label: "Card/Reference".into(),
                path: std::path::PathBuf::from("/mnt/onboard/Reference"),
                current: false,
            },
        ],
        page: 0,
    };
    shot("files-move", &b);

    b.sheet = browse::Sheet::Details {
        row: 2,
        name: "A Wizard of Earthsea.epub".into(),
        facts: b.facts(2),
    };
    shot("files-details", &b);

    // The rename sheet, and the board it raises. The board is the launcher's
    // own, from libra2-ui/src/keyboard.rs, so a key that moved would move in this shot
    // too; if the chain from the sheet's focus to the board's visibility ever
    // breaks, this shot comes out with no keyboard in it.
    b.sheet = browse::Sheet::Rename {
        row: 2,
        from: "A Wizard of Earthsea.epub".into(),
        id: files::FileId { size: 412_000, mtime: 1_756_598_400 },
        is_dir: false,
    };
    let kb = keyboard::Keyboard::new(filesview::COMMIT_RENAME);
    win.set_keyboard_top(kb.top() as f32);
    win.set_keys(
        std::rc::Rc::new(slint::VecModel::from(filesview::key_caps(&kb.caps(), board::CLEAR)))
            .into(),
    );
    win.set_sheet_text("A Wizard of Earthsea.epub".into());
    shot("files-rename", &b);
    b.sheet = browse::Sheet::None;

    // And the two empty states, which are different things and have to read
    // differently: a folder with nothing in it, and no card at all.
    b.entries.clear();
    shot("files-empty", &b);
    b.mounted = false;
    shot("files-no-card", &b);
}

/// The five faces a sleeping device can wear.
///
/// NO WINDOW AND NO RENDERER. libra2-ui/src/face.rs composes an 8 bit greymap and
/// main.rs widens it through the same `grey::TABLE` the reading view's page
/// goes through, so what is written here is the surface `fb::Paint::frame`
/// blits, pixel for pixel. That is also why this can run before or after the
/// reading view without caring: it touches nothing the platform owns.
fn shoot_faces(dir: &str) {
    println!();
    println!("the sleeping and powered-off faces (round 17c B3). The COVER in every shot");
    println!("below is a probe and not a book: it is a plate at the aspect of the cover in");
    println!("the photograph, with a one pixel border so the fit and the centring can be");
    println!("read off the picture.");

    let facts = face::Facts {
        path: "/mnt/onboard/books/regime-change.epub".to_string(),
        title: "Regime Change".to_string(),
        author: "Maggie Haberman and Jonathan Swan".to_string(),
        percent: 5,
        // The digest the reader writes beside them (round 37). It says which
        // book the cover in the cache is of; nothing in a shot depends on it.
        digest: "b4d5e6".to_string(),
    };
    let cover = probe_cover();

    let shots: [(&str, face::Word, face::Power, bool, bool); 6] = [
        // The default: the composition of the photograph, off a cable.
        ("face-framed-battery", face::Word::Sleeping, face::Power::Battery(80), false, true),
        // And on one, which is the only thing that changes.
        ("face-framed-charging", face::Word::Sleeping, face::Power::Charging(92), false, true),
        // The switch on: photos.md section 3's own card, on a cable, which is
        // the three-line state screen_009 was caught in.
        ("face-plate-charging", face::Word::Sleeping, face::Power::Charging(92), true, true),
        // And off it, which is the two-line state six of the ten show.
        ("face-plate-battery", face::Word::Sleeping, face::Power::Battery(80), true, true),
        // A book with no artwork: the title and the author where the cover
        // would have been.
        ("face-no-cover", face::Word::Sleeping, face::Power::Battery(80), false, false),
        // And the other word, which is the picture the halt draws.
        ("face-off", face::Word::PoweredOff, face::Power::Battery(80), false, true),
    ];

    for (name, word, power, full_screen, with_cover) in shots {
        let g = face::compose(&face::Card {
            without_text: false,
            word,
            power,
            facts: &facts,
            cover: if with_cover { Some(&cover) } else { None },
            full_screen,
        });
        let px: Vec<Rgb565Pixel> =
            g.px.iter().map(|&p| Rgb565Pixel(grey::TABLE[p as usize])).collect();
        let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
        match write_bmp_sized(&path, &px, g.w, g.h) {
            Ok(()) => println!("{}", path.display()),
            Err(e) => eprintln!("{}: {e}", path.display()),
        }
    }

    // And the seventh state, which has no composition at all: a device that
    // has read no book wears part A's splash-sleep.pgm.
    //
    // ROUND 14J SHOOTS IT RATHER THAN DESCRIBING IT, and it is shot through
    // the same face::sleeping the device calls, out of a splash-sleep.pgm
    // generated here by the same tools/gen-splash.py the p1 image runs, with
    // the same caption the p1 build passes. So the shot is the frame, and the
    // line under it is the proof that the launcher hands the asset to the
    // panel unchanged rather than composing anything out of it - which is what
    // "one drawer" means for a device that has read nothing.
    //
    // Loud and skipped rather than fatal when the generator will not run: this
    // harness is run on build machines as well as in the container, and a
    // missing python3 is not a fault in the launcher.
    no_book_face(dir);
}

/// The face a device that has read no book wears, off the generated asset.
fn no_book_face(dir: &str) {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../..")
        .canonicalize()
        .expect("the repository root is three levels above the crate");
    let work = std::env::temp_dir().join(format!("libra2-preview-face-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let empty = work.join("no-book");
    std::fs::create_dir_all(&empty).expect("a directory with no book in it");
    let splash = work.join("splash-sleep.pgm");

    let made = std::process::Command::new("python3")
        .arg(repo.join("tools/gen-splash.py"))
        .arg("--repo")
        .arg(&repo)
        .arg("--asset")
        .arg(&splash)
        .arg("--caption")
        .arg("Sleeping")
        .status();
    match made {
        Ok(s) if s.success() => {}
        Ok(s) => {
            eprintln!("face-no-book: tools/gen-splash.py exited {s}, so the shot is not taken");
            let _ = std::fs::remove_dir_all(&work);
            return;
        }
        Err(e) => {
            eprintln!("face-no-book: tools/gen-splash.py would not run ({e}), so the shot is \
                       not taken");
            let _ = std::fs::remove_dir_all(&work);
            return;
        }
    }

    let asset = std::fs::read(&splash).expect("the generated asset");
    let Some(g) = face::sleeping(
        &empty,
        &empty,
        &splash,
        (face::PANEL_W, face::PANEL_H),
        false,
        face::Power::Battery(41),
    ) else {
        eprintln!("face-no-book: face::sleeping refused the generated asset, which is a fault");
        let _ = std::fs::remove_dir_all(&work);
        return;
    };
    let identical = g.pgm() == asset;
    println!(
        "  a device that has read no book: the face is {} (part A, DEVIATIONS 405),",
        face::SPLASH_SLEEP
    );
    println!(
        "  generated here and handed to the panel {}",
        if identical {
            "unchanged - the greymap out is the file in, byte for byte"
        } else {
            "CHANGED, which it must not be: the no-book face is the asset itself"
        }
    );

    let px: Vec<Rgb565Pixel> = g.px.iter().map(|&p| Rgb565Pixel(grey::TABLE[p as usize])).collect();
    let path = std::path::Path::new(dir).join("face-no-book.bmp");
    match write_bmp_sized(&path, &px, g.w, g.h) {
        Ok(()) => println!("{}", path.display()),
        Err(e) => eprintln!("{}: {e}", path.display()),
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// A cover that could not be mistaken for a book's, at a real book's aspect.
///
/// `probe_page`'s own rule and its own reason: the harness has no engine in it,
/// so a picture that looked like artwork would be a picture nobody could tell
/// from a bug. This one is a mid grey plate with a one pixel black border, at
/// 1008 by 1524 - the size B2 writes and the aspect of the book in the
/// photograph - so the fit, the centring and the wash can all be measured off
/// the shot.
fn probe_cover() -> face::Grey {
    let (w, h) = (1008usize, 1524usize);
    let mut g = face::Grey { w, h, px: vec![128u8; w * h] };
    for x in 0..w {
        g.px[x] = 0;
        g.px[(h - 1) * w + x] = 0;
    }
    for y in 0..h {
        g.px[y * w] = 0;
        g.px[y * w + w - 1] = 0;
    }
    // Four corner blocks, so a shot that is scaled or flipped says so.
    for y in 0..40 {
        for x in 0..40 {
            g.px[y * w + x] = 0;
            g.px[(h - 1 - y) * w + (w - 1 - x)] = 255;
        }
    }
    g
}

/// The 256 by 339 plate the reader writes for Home's row, as a probe.
///
/// [`probe_cover`]'s rule and its reason, at Home's own size: the harness has
/// no engine, so this is the fitted cover on its paper plate rather than a
/// picture of a book - a mid grey block at a 2:3 jacket's aspect, centred, so
/// the centring and the hairline round it can be measured off the shot.
/// A card's worth of books for My Library (round 23).
///
/// REPRESENTATIVE, in the harness where representative content belongs, and
/// composed through `library::build` out of a real `index::Index` and the
/// reader's own record shape, so every word in a shot below - the state, the
/// format line, the count under an author - is written by the code the device
/// runs. Nine books, four authors, one series, one of them part read and one
/// finished, which is what puts every state on the glass at once.
fn shelf_books() -> Vec<library::Book> {
    const SHELF: [(&str, &str, &str, Option<u32>, u64, &str); 24] = [
        ("The Wind on the Moor", "Alice Fenwick", "Moorland", Some(1), 5_100_000, "EPUB"),
        ("Second Light", "Alice Fenwick", "Moorland", Some(2), 1_600_000, "EPUB"),
        ("All About Salt", "bell winter", "", None, 974_000, "EPUB"),
        ("A Long Walk Home", "Emilee Hackney", "", None, 736_000, "EPUB"),
        ("Nine Kinds of Weather", "Annie Rowe", "", None, 47_300_000, "EPUB"),
        ("The Quiet Hours", "Annie Rowe", "", None, 2_400_000, "MOBI"),
        ("Letters from a Harbour", "Carol Zeta", "", None, 812_000, "FB2"),
        ("Small Machines", "Carol Zeta", "", None, 3_100_000, "EPUB"),
        ("The Book With No Author At All", "", "", None, 120_000, "EPUB"),
        ("The Ninth Wave", "Robert Jackson Bennett", "", None, 1_900_000, "EPUB"),
        ("Broadbent", "Ada Broadbent", "", None, 640_000, "EPUB"),
        ("Belle and the Burden", "Belle Burden", "", None, 1_020_000, "EPUB"),
        ("Caro at the Gate", "Caro Claire Burke", "", None, 2_800_000, "EPUB"),
        ("Carissa", "Ivy Carissa", "", None, 430_000, "EPUB"),
        ("Dungeon Crawl", "Matt Dinniman", "Crawl", Some(1), 4_400_000, "EPUB"),
        ("Dungeon Crawl Again", "Matt Dinniman", "Crawl", Some(2), 4_600_000, "EPUB"),
        ("Walkaway", "Cory Doctorow", "", None, 1_500_000, "EPUB"),
        ("The Wedding People", "Alison Espach", "", None, 890_000, "EPUB"),
        ("The Correspondent", "Virginia Evans", "", None, 1_100_000, "EPUB"),
        ("Still See You Everywhere", "Lisa Gardner", "", None, 1_700_000, "EPUB"),
        ("A Winter in the Fens", "Alice Fenwick", "", None, 2_050_000, "EPUB"),
        ("Notes on a Harbour", "Carol Zeta", "", None, 690_000, "FB2"),
        ("The Long Field", "Emilee Hackney", "", None, 1_240_000, "EPUB"),
        ("Salt and Stone", "bell winter", "", None, 1_380_000, "AZW3"),
    ];
    let mut ix = index::Index::default();
    for (i, (title, author, series, n, size, format)) in SHELF.iter().enumerate() {
        ix.put(index::Record {
            path: std::path::PathBuf::from(format!("/mnt/onboard/books/probe-{i}.epub")),
            size: *size,
            mtime: 1_756_000_000 - i as i64 * 86_400,
            // Every book but the last has a plate, so a shot shows both what a
            // cover looks like and what a book with no artwork gets.
            thumb: if i + 1 == SHELF.len() {
                index::Thumb::NoArtwork
            } else {
                index::Thumb::Plate
            },
            format: (*format).to_string(),
            title: (*title).to_string(),
            author: (*author).to_string(),
            series: (*series).to_string(),
            series_index: *n,
        });
    }
    // The reader's own records: one book part read and one finished, which is
    // where `21% Read` and `Finished` come from.
    let read = vec![
        recents::Recent {
            new: false,
            stem: "0".repeat(64),
            path: "/mnt/onboard/books/probe-0.epub".into(),
            title: "The Wind on the Moor".into(),
            author: "Eleanor Marsh".into(),
            percent: 21,
            finished: false,
            at: NOW,
            thumb: None,
        },
        recents::Recent {
            new: false,
            stem: "1".repeat(64),
            path: "/mnt/onboard/books/probe-2.epub".into(),
            title: "All About Salt".into(),
            author: "Mark Kurlansky".into(),
            percent: 100,
            finished: true,
            at: NOW - 3600,
            thumb: None,
        },
    ];
    library::build(&ix, &read)
}

/// The shelves a Collections shot needs.
fn shelf_collections() -> collections::Collections {
    let mut c = collections::Collections::default();
    c.create("Moorland", NOW - 86_400).expect("a new name");
    c.create("Read on the train", NOW - 172_800).expect("a new name");
    c.set("Moorland", std::path::Path::new("/mnt/onboard/books/probe-0.epub"), true);
    c.set("Moorland", std::path::Path::new("/mnt/onboard/books/probe-1.epub"), true);
    c.set("Read on the train", std::path::Path::new("/mnt/onboard/books/probe-3.epub"), true);
    c
}

/// Everything about one state of My Library, published through the launcher's
/// own composers.
struct Shelf<'a> {
    books: &'a [library::Book],
    tab: library::Tab,
    view: library::View,
    filter: library::Filter,
    sort: library::Sort,
    page: usize,
    /// "", "filter", "sort", "over", "book" or "collection".
    menu: &'a str,
    /// Which row a book menu belongs to.
    menu_row: usize,
    heading: &'a str,
}

impl<'a> Shelf<'a> {
    fn new(books: &'a [library::Book]) -> Shelf<'a> {
        Shelf {
            books,
            tab: library::Tab::Books,
            view: library::View::List,
            filter: library::Filter::All,
            sort: library::Sort::Recent,
            page: 0,
            menu: "",
            menu_row: 0,
            heading: "",
        }
    }
}

/// Put one state of My Library on the glass.
///
/// The rows are cut by `library::page_of`, composed by `library::book_row` and
/// `library::name_row`, and a menu is placed by `library::drop_at` or
/// `library::menu_at`, so nothing in a shot is this harness's opinion.
fn publish_shelf(ui: &MainWindow, s: &Shelf, colls: &collections::Collections) {
    // ROUND 39B: TWO ASPECTS, for Home's row's reason. The grid's frame hugs
    // its jacket now, so a shot taken from one aspect would show four identical
    // plates and prove nothing about four columns of different widths.
    let jackets = [face::image(&probe_jacket(0.65)), face::image(&probe_jacket(0.75))];
    let books: Vec<library::Book> = match s.heading {
        "" => match s.tab {
            library::Tab::Books => library::arrange(s.books, s.filter, s.sort),
            _ => Vec::new(),
        },
        name => library::by_author(s.books, name),
    };
    let names: Vec<(String, usize)> = if !s.heading.is_empty() {
        Vec::new()
    } else {
        match s.tab {
            library::Tab::Books => Vec::new(),
            library::Tab::Authors => library::authors(s.books, library::NameSort::LastName)
                .into_iter()
                .map(|g| (g.name, g.count))
                .collect(),
            library::Tab::Series => {
                library::series(s.books).into_iter().map(|g| (g.name, g.count)).collect()
            }
            library::Tab::Collections => colls
                .sorted(collections::Sort::Name)
                .into_iter()
                .map(|c| (c.name.clone(), c.books.len()))
                .collect(),
        }
    };
    let per = if !s.heading.is_empty() {
        library::LIST_ROWS
    } else {
        match (s.tab, s.view) {
            (library::Tab::Books, library::View::Cover) => library::GRID_TILES,
            (library::Tab::Books, library::View::List) => library::LIST_ROWS,
            _ => library::NAME_ROWS,
        }
    };
    let total = if names.is_empty() { books.len() } else { names.len() };
    let pages = library::pages(total, per);
    let rows: Vec<LibraryRow> = if names.is_empty() {
        library::page_of(&books, s.page, per)
            .iter()
            .enumerate()
            .map(|(i, b)| {
                library::book_row(b, b.thumb.then(|| jackets[i % 2].clone()), '\u{b7}')
            })
            .collect()
    } else {
        library::page_of(&names, s.page, per)
            .iter()
            .map(|(name, n)| library::name_row(name, *n))
            .collect()
    };
    ui.set_library_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
    let tabs: Vec<slint::SharedString> =
        library::Tab::ALL.iter().map(|t| t.label().into()).collect();
    ui.set_library_tabs(slint::ModelRc::new(slint::VecModel::from(tabs)));
    ui.set_library_tab(
        library::Tab::ALL.iter().position(|t| *t == s.tab).unwrap_or(0) as i32,
    );
    ui.set_library_cover(s.view == library::View::Cover && s.heading.is_empty());
    ui.set_library_mounted(true);
    ui.set_library_heading(s.heading.into());
    let (filter, sort) = if !s.heading.is_empty() {
        (String::new(), String::new())
    } else {
        match s.tab {
            library::Tab::Books => (s.filter.label().to_string(), s.sort.label().to_string()),
            library::Tab::Authors => {
                (String::new(), library::NameSort::LastName.label().to_string())
            }
            library::Tab::Series => (String::new(), String::new()),
            library::Tab::Collections => {
                (String::new(), collections::Sort::Name.label().to_string())
            }
        }
    };
    ui.set_library_filter(filter.into());
    ui.set_library_sort(sort.into());
    ui.set_library_notice("".into());
    let empty = total == 0;
    ui.set_library_empty_head(
        if empty { library::empty_heading(s.tab) } else { "" }.into(),
    );
    ui.set_library_empty_line(
        if empty { library::empty_sentence(s.tab) } else { "" }.into(),
    );
    ui.set_library_add_button(false);
    ui.set_library_page(s.page as i32);
    ui.set_library_pages(pages as i32);
    ui.set_library_details("".into());
    ui.set_library_add_to("".into());

    // The menu, placed by the launcher's own arithmetic.
    ui.set_library_menu(s.menu.into());
    let (rows, ticks, at) = match s.menu {
        "filter" => {
            let counts = library::counts(s.books);
            let rows: Vec<MenuRow> = library::Filter::ALL
                .iter()
                .enumerate()
                .map(|(i, f)| library::menu_row(f.label(), &counts[i].to_string(), i == 0))
                .collect();
            (
                rows,
                true,
                library::drop_at(
                    library::EDGE,
                    library::Chips::of(ui).mid(false).0,
                    library::MENU_W_COUNT,
                    false,
                ),
            )
        }
        "sort" => {
            let rows: Vec<MenuRow> = library::Sort::ALL
                .iter()
                .enumerate()
                .map(|(i, v)| library::menu_row(v.label(), "", i == 0))
                .collect();
            (
                rows,
                true,
                library::drop_at(
                    library::Chips::of(ui).sort_x,
                    library::Chips::of(ui).mid(true).0,
                    library::MENU_W,
                    false,
                ),
            )
        }
        "over" => {
            let rows: Vec<MenuRow> = library::overflow(s.view)
                .iter()
                .map(|l| library::menu_row(l, "", false))
                .collect();
            (
                rows,
                false,
                library::drop_at(
                    library::EDGE_RIGHT - library::MENU_W_WIDE,
                    library::OVER_X + library::DOTS_HALF,
                    library::MENU_W_WIDE,
                    true,
                ),
            )
        }
        "book" => {
            let rows: Vec<MenuRow> =
                library::BOOK_MENU.iter().map(|l| library::menu_row(l, "", false)).collect();
            let (ax, ay) = if s.view == library::View::Cover {
                library::tile_dots(s.menu_row)
            } else {
                library::list_row_dots(s.menu_row)
            };
            (rows, false, library::menu_at(ax, ay, library::BOOK_MENU.len(), library::MENU_W))
        }
        "collection" => {
            let rows: Vec<MenuRow> = library::COLLECTION_MENU
                .iter()
                .map(|l| library::menu_row(l, "", false))
                .collect();
            let (ax, ay) = library::name_row_dots(s.menu_row);
            (rows, false, library::menu_at(ax, ay, library::COLLECTION_MENU.len(), library::MENU_W))
        }
        _ => (Vec::new(), false, library::Placement { x: 0.0, y: 0.0, w: 0.0, notch: 0, notch_at: 0.0 }),
    };
    ui.set_library_menu_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
    ui.set_library_menu_ticks(ticks);
    ui.set_library_menu_x(at.x);
    ui.set_library_menu_y(at.y);
    ui.set_library_menu_w(at.w);
    ui.set_library_menu_notch(at.notch);
    ui.set_library_menu_notch_at(at.notch_at);
}

/// A JACKET AT ITS OWN ASPECT, with no paper around it.
///
/// ROUND 39B MADE THIS THE ONLY KIND OF PICTURE HERE. It used to sit beside
/// `probe_plate`, a jacket centred on a 256 by 339 paper card, which was what
/// the reader wrote and therefore what the stock row's shots had to be taken
/// from. The reader now writes the jacket at its own size, and all three
/// surfaces that draw a plate hug it, so every fixture in this harness is a
/// jacket and the shots carry two aspects to prove that plates of different
/// widths still line up in their columns.
///
/// The marks: an inked edge, so the frame and the picture inside it can be told
/// apart, and one corner block, so a shot that is flipped or scaled says so.
fn probe_jacket(aspect: f32) -> face::Grey {
    let h = face::THUMB_H;
    let w = ((h as f32) * aspect).round() as usize;
    let mut g = face::Grey::paper(w, h);
    for y in 0..h {
        for x in 0..w {
            let edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
            g.px[y * w + x] = if edge { 0 } else { 128 };
        }
    }
    for y in 0..24 {
        for x in 0..24 {
            g.px[y * w + x] = 0;
        }
    }
    g
}

/// Start a shell, run something that will not finish, and interrupt it from
/// the board.
///
/// THE ONE CLAIM IN ROUND 7H THAT NEEDS A PROCESS. A unit test can say that
/// pressing Ctrl and then c produces the byte 0x03; only a real PTY can say
/// that 0x03 becomes a SIGINT, that the SIGINT reaches the foreground process
/// group rather than the shell alone, and that the shell survives it and
/// prints another prompt. Every one of those depends on `setsid`, `TIOCSCTTY`
/// and the line discipline's ISIG, which are set up in term::Session::open and
/// nowhere else.
///
/// The keystrokes are the board's own. A harness that wrote `b"\x03"` at the
/// master would be proving something about libc.
///
/// BOUNDED AT EVERY STEP. `sleep 100` is deliberately far longer than any
/// deadline here, so a prompt coming back inside three seconds can only mean
/// the interrupt landed; and every wait gives up and says so rather than
/// hanging a build.
fn ctrl_c_interrupts_a_running_program() -> Result<(), String> {
    use std::time::Duration;

    /// How long to wait for the shell to say something. Generous: this runs on
    /// a build host under whatever else the machine is doing.
    const PATIENCE: Duration = Duration::from_secs(3);

    /// Pump the session until `want` is true of the grid, or the time is up.
    /// Returns whether it came true.
    fn pump(s: &mut term::Session, want: impl Fn(&term::Grid) -> bool) -> bool {
        let deadline = Instant::now() + PATIENCE;
        loop {
            s.drain();
            s.poll_child();
            if want(&term::snapshot(s.screen())) {
                return true;
            }
            if Instant::now() >= deadline || s.exited {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The last row of the grid that has anything on it. A shell that has got
    /// its prompt back has written at least one more line than it had.
    fn used(g: &term::Grid) -> usize {
        (0..g.rows).filter(|r| !g.line(*r).trim().is_empty()).count()
    }

    let mut s = match term::Session::open(term::ROWS, term::COLS) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("ctrl-c: no pseudo-terminal on this host, so the proof cannot run: {e}");
            return Err(format!("ctrl-c: no pseudo-terminal: {e}"));
        }
    };

    if !pump(&mut s, |g| used(g) > 0) {
        eprintln!("ctrl-c: the shell printed nothing at all within {PATIENCE:?}");
        return Err("ctrl-c: the shell printed no prompt".into());
    }

    // Type `sleep 100` and press Enter, on the real board with the real strip.
    let mut kb = keyboard::Keyboard::with_strip("Enter");
    let index_of = |kind: keyboard::Kind| -> usize {
        keyboard::layout(true).iter().position(|d| d.kind == kind).expect("on the board")
    };
    let letter = |c: &str| -> usize {
        keyboard::layout(true)
            .iter()
            .position(|d| d.kind == keyboard::Kind::Char && d.out[0] == c)
            .expect("that key is on the board")
    };
    let send = |kb: &mut keyboard::Keyboard, s: &mut term::Session, i: usize| -> Vec<u8> {
        let emit = kb.press(i);
        let bytes = term::key_bytes(&emit.text, emit.ctrl, s.app_cursor());
        s.send(&bytes);
        bytes
    };

    for c in ["s", "l", "e", "e", "p"] {
        send(&mut kb, &mut s, letter(c));
    }
    send(&mut kb, &mut s, index_of(keyboard::Kind::Space));
    for c in ["1", "0", "0"] {
        send(&mut kb, &mut s, letter(c));
    }
    let before = {
        // The command has to be echoed before the return, or the count below
        // would be measuring the echo rather than the new prompt.
        pump(&mut s, |g| (0..g.rows).any(|r| g.line(r).contains("sleep 100")));
        used(&term::snapshot(s.screen()))
    };
    send(&mut kb, &mut s, index_of(keyboard::Kind::Commit));

    // It is running now, and it will be for a hundred seconds. Nothing more
    // arrives on the grid until something stops it.
    std::thread::sleep(Duration::from_millis(400));
    s.drain();
    let running = used(&term::snapshot(s.screen()));

    // CTRL, THEN C. Two presses, and the first one types nothing.
    let latch = send(&mut kb, &mut s, index_of(keyboard::Kind::Ctrl));
    let interrupt = send(&mut kb, &mut s, letter("c"));
    println!(
        "ctrl-c: the Ctrl key put {} byte(s) on the line and the c after it put {interrupt:?}",
        latch.len()
    );
    if interrupt != vec![0x03] {
        eprintln!("ctrl-c: the board produced {interrupt:?} where the interrupt is 0x03");
        return Err(format!("ctrl-c: the board sent {interrupt:?} rather than 0x03"));
    }

    // The prompt comes back, which it cannot do while `sleep 100` holds the
    // foreground.
    let back = pump(&mut s, |g| used(g) > running);
    let after = term::snapshot(s.screen());
    println!(
        "ctrl-c: sleep 100 started with {before} line(s) used and {running} while it ran; \
         after the interrupt there are {}",
        used(&after)
    );
    for row in 0..after.rows {
        let line = after.line(row);
        if !line.trim().is_empty() {
            println!("  ctrl-c | {line}");
        }
    }
    if !back {
        eprintln!(
            "ctrl-c: the shell did not come back within {PATIENCE:?}, so 0x03 reached the \
             line and did not become a signal"
        );
        return Err("ctrl-c: sleep 100 was not interrupted".into());
    }
    println!("ctrl-c: sleep 100 was interrupted and the shell prompted again");
    Ok(())
}

/// A terminal shot: the scene, and then the grid on top of it.
///
/// The order is the loop's order in main.rs and it is the whole point of the
/// arrangement - Slint paints the page, and the cells go into the same surface
/// afterwards, where Slint is not looking. Doing it the other way round would
/// produce a shot the device cannot produce.
fn shoot_terminal(
    window: &Rc<MinimalSoftwareWindow>,
    buf: &RefCell<Vec<Rgb565Pixel>>,
    dir: &str,
    name: &str,
    grid: &term::Grid,
) {
    for _ in 0..2 {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            let mut b = buf.borrow_mut();
            r.render(&mut b[..], W);
        });
    }
    {
        let mut b = buf.borrow_mut();
        termdraw::clear(&mut b[..], W, false);
        termdraw::draw(
            &mut b[..],
            W,
            grid,
            term::Rect { row0: 0, col0: 0, row1: grid.rows, col1: grid.cols },
            false,
        );
    }
    let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
    match write_bmp(&path, &buf.borrow()) {
        Ok(()) => println!("{}", path.display()),
        Err(e) => eprintln!("{}: {e}", path.display()),
    }
    // What the shot says, as text, so a listing can be read in a terminal as
    // well as looked at in a viewer.
    for row in 0..grid.rows {
        let line = grid.line(row);
        if !line.is_empty() {
            println!("  {name} | {line}");
        }
    }
}


// --- what one keystroke costs the panel ---------------------------------------
//
// Round 7k's first deliverable, measured rather than asserted. Everything
// below goes through the launcher's OWN code: board::Board publishes and
// highlights, press::feedback orders the flow, twotone::for_page decides the
// zones, and fb::Framebuffer does the blit into a panel-shaped slab of heap.
// The only thing the harness supplies is the arithmetic that adds up what
// those writes cost.
//
// The number that matters is ROWS, not pixels. Nothing in this launcher tells
// the driver what changed: fbdev's deferred-io watches which pages of the
// mapping were written and the DRM helper turns that page range into
// full-width rows, so the damage rectangle the EPDC is given is the union of
// every row these blits touch. On this device the panel is 1680x1264 and the
// UI is portrait, so a framebuffer row is a COLUMN of the surface, and the
// bill for a keystroke is the horizontal extent of everything it repainted.

/// The panel's own dimensions, whichever way up the device is held.
const PANEL_X: usize = 1680;
const PANEL_Y: usize = 1264;

/// What one keystroke wrote.
#[derive(Default, Clone)]
struct Bill {
    /// How many times the launcher rendered and blitted. One is the target.
    updates: usize,
    /// How many damaged rectangles those updates carried.
    rects: usize,
    pixels: usize,
    /// The framebuffer rows they touched, as deferred-io will coalesce them.
    lo: usize,
    hi: usize,
    /// Rectangles that reached the panel carrying an intermediate grey, and
    /// which patch 0013 will therefore resolve to GC16 rather than DU.
    grey_rects: usize,
}

impl Bill {
    fn rows(&self) -> usize {
        self.hi.saturating_sub(self.lo)
    }
}

/// The shell's half of a keystroke in the terminal, so the echo is measured
/// with the cap rather than beside it.
struct Echo {
    session: term::Session,
    shown: term::Grid,
}

struct Meter<'a> {
    window: &'a Rc<MinimalSoftwareWindow>,
    buf: &'a RefCell<Vec<Rgb565Pixel>>,
    panel: &'a fb::Framebuffer,
    zones: &'a twotone::Zones,
    deck: &'a board::Board,
    /// Shared rather than owned, because the effect closure that types the
    /// character and the flush that draws the echo both need it, and the
    /// closure runs inside press::feedback's borrow of the meter.
    echo: Option<Rc<RefCell<Echo>>>,
    bill: Bill,
}

impl Meter<'_> {
    fn start(&mut self) {
        self.bill = Bill { lo: usize::MAX, ..Bill::default() };
    }

    fn account(&mut self, r: (usize, usize, usize, usize)) {
        for (piece, mode) in self.zones.split(r) {
            self.piece(piece, mode);
        }
        self.bill.rects += 1;
        self.bill.pixels += r.2 * r.3;
    }

    fn piece(&mut self, r: (usize, usize, usize, usize), mode: twotone::Quantise) {
        let b = self.buf.borrow();
        let mut ink = false;
        let mut paper = false;
        let mut grey = false;
        for y in r.1..r.1 + r.3 {
            for x in r.0..r.0 + r.2 {
                match twotone::apply(mode, b[y * W + x].0, x, y) {
                    twotone::INK => ink = true,
                    twotone::PAPER => paper = true,
                    _ => grey = true,
                }
            }
        }
        let _ = (ink, paper);
        drop(b);
        // One paint per piece HERE, and only here: the meter is pricing what a
        // keystroke costs piece by piece, so it wants the pieces separately.
        // The launcher's own loop puts the whole pass in one scope, which is
        // one update over the union - see main.rs's draw_and_blit.
        self.panel.paint(
            refresh::for_reason(refresh::Reason::InPage),
            |paint| {
                paint.rect_quantised(&self.buf.borrow(), W, r.0, r.1, r.2, r.3, mode);
            },
        );
        if let Some(rows) = self.panel.rows_for_rect(r.0, r.1, r.2, r.3) {
            self.bill.lo = self.bill.lo.min(rows.start);
            self.bill.hi = self.bill.hi.max(rows.end);
        }
        if grey {
            self.bill.grey_rects += 1;
        }
    }
}

impl press::Press for Meter<'_> {
    fn highlight(&mut self, key: i32) {
        self.deck.highlight(key);
    }

    fn flush(&mut self) {
        let buf = self.buf;
        let mut rects = Vec::new();
        self.window.request_redraw();
        self.window.draw_if_needed(|r| {
            let mut b = buf.borrow_mut();
            let region = r.render(&mut b[..], W);
            for (o, size) in region.iter() {
                let x = o.x.max(0) as usize;
                let y = o.y.max(0) as usize;
                rects.push((
                    x,
                    y,
                    (size.width as usize).min(W - x),
                    (size.height as usize).min(H - y),
                ));
            }
        });

        // The grid, exactly as main.rs's loop draws it: whatever the shell has
        // said, as cell rectangles, into the same surface Slint rendered into.
        // It is here rather than in a second update because on the device it
        // lands in the same 50 ms deferred-io window - the shell's echo of a
        // character is a round trip through a pty on the same machine - and
        // the driver coalesces a window into one update. The trace on the unit
        // is what settles that; this only accounts for the writes.
        if let Some(e) = self.echo.clone() {
            let mut e = e.borrow_mut();
            let e = &mut *e;
            let deadline = Instant::now() + std::time::Duration::from_millis(500);
            loop {
                e.session.drain();
                e.session.poll_child();
                let g = term::snapshot(e.session.screen());
                let damage = term::damage(&e.shown, &g);
                if !damage.is_empty() {
                    let mut b = buf.borrow_mut();
                    for r in &damage {
                        termdraw::draw(&mut b[..], W, &g, *r, false);
                    }
                    drop(b);
                    for r in damage {
                        let px = termdraw::pixels(r);
                        if termdraw::worth_blitting(px.2, px.3) {
                            rects.push(px);
                        }
                    }
                    e.shown = g;
                    break;
                }
                if Instant::now() >= deadline || e.session.exited {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }

        for r in rects {
            self.account(r);
        }
        self.bill.updates += 1;
    }
}

/// A crop of the surface, quantised and written out, so the two dithers can
/// be looked at rather than argued about.
fn dither_shot(
    dir: &str,
    name: &str,
    buf: &RefCell<Vec<Rgb565Pixel>>,
    (x, y, w, h): (usize, usize, usize, usize),
    mode: twotone::Quantise,
) {
    let b = buf.borrow();
    let crop: Vec<Rgb565Pixel> = (y..y + h)
        .flat_map(|cy| (x..x + w).map(move |cx| (cx, cy)))
        .map(|(cx, cy)| Rgb565Pixel(twotone::apply(mode, b[cy * W + cx].0, cx, cy)))
        .collect();
    let ink = crop.iter().filter(|p| p.0 == twotone::INK).count();
    let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
    match write_bmp_sized(&path, &crop, w, h) {
        Ok(()) => println!(
            "{} ({mode:?}, {:.1}% ink over {w}x{h})",
            path.display(),
            100.0 * ink as f64 / crop.len() as f64
        ),
        Err(e) => eprintln!("{}: {e}", path.display()),
    }
}

/// NO INK OUTSIDE A CARD'S RIGHT EDGE, checked over the rendered frame.
///
/// Round 16b's proof, and it is a pixel check rather than a reading of the
/// .slint because the fault it exists to catch was invisible in the source: a
/// CardLine with no width and no wrap looks like every other line in the file,
/// and what it did was draw "No networks found. Move closer to your router and
/// try again." straight through the card's right border and off the panel.
///
/// The two columns are the first two OUTSIDE the page's content column, and
/// every card in this UI ends its right edge there (ui/app.slint's QuickCard:
/// "the right edge sits on the page margin, like every other right edge in
/// this UI"). They are held against the page's own ground four pixels further
/// out rather than against white, so the check means the same thing in dark
/// mode, where paper is black.
///
/// The rows are the card band: from the top of a card to the furthest down the
/// page a card may reach, which is WifiCard's own derivation of how tall a card
/// can be. Below that sits the navigation bar, whose hairline runs the full
/// width of the panel by design, and the keyboard and the terminal are laid
/// out on their own grids rather than on the page margin - none of the three
/// is ever on the glass with a card, and none of them is what this is about.
///
/// 1200 is Theme.page-w - Theme.margin, 1240 is inside the margin beyond it,
/// 180 is Theme.card-top, and 1489 is Theme.page-h - Theme.nav-h -
/// Theme.margin. They are typed here because Theme is deliberately not
/// exported (see the head of ui/theme.slint for what exporting it did to the
/// embedded font sizes), so this harness cannot read them.
/// THE WI-FI PANEL, BAND BY BAND, AGAINST STOCK'S OWN CAPTURE.
///
/// `~/Downloads/kobostockui/reader2/png/fb-121512.png` is Nickel drawing this
/// very panel on a Libra 2 in the room the bench's own scan was taken in: the
/// same four networks, `heero` connected and ticked, `Ironside` at the bottom
/// with its fan drawn light. Both frames are 1264 by 1680 at the same pitch,
/// so a measurement in panel pixels carries straight across.
///
/// Measured off the capture with a decoder and a run counter, all of it inside
/// the card, whose borders are at x 300 and 1229 and y 139 and 1076:
///
///     y 255   full-width rule under the switch      band above it: 116
///     y 401   under the connected row               146
///     y 538   under the second row                  137
///     y 675   under the third                       137
///     y 812   under the fourth                      137
///     y 960   full-width rule over Wi Fi Settings   148 of empty
///     y 1076  the card's bottom border              116
///
/// Ours is read the same way out of the rendered surface rather than out of
/// the .slint, because what is being checked is the glass. The two departures
/// are named in the table this prints and in DEVIATIONS: one pitch for every
/// row where stock gives the connected one nine pixels more, and a card that
/// is as tall as its list where stock leaves a fifth row's worth of paper.
fn wifi_panel_bands(buf: &RefCell<Vec<Rgb565Pixel>>) {
    // Stock's, in the same order: the head, four rows, and the foot. Each is
    // the distance from one line across the card to the next, and the first
    // and last of those lines are the card's own borders.
    const STOCK: [(&str, usize); 6] = [
        ("head", 116),
        ("row 1, connected", 146),
        ("row 2", 137),
        ("row 3", 137),
        ("row 4", 137),
        ("foot", 114),
    ];
    let b = buf.borrow();
    let level = |x: usize, y: usize| b[y * W + x].0 >> 11;

    // The card's own left and right borders, found rather than assumed: an ink
    // column that runs UNBROKEN for hundreds of rows. A count of ink pixels is
    // not enough - a book's plate on Home behind the card reaches 703 of them
    // in the same window - and a run is, because nothing else on this page is
    // a single line half the screen long.
    let longest_run = |x: usize| {
        let (mut best, mut run) = (0usize, 0usize);
        for y in 150..1500 {
            run = if level(x, y) < 8 { run + 1 } else { 0 };
            best = best.max(run);
        }
        best
    };
    let edges: Vec<usize> = (0..W).filter(|x| longest_run(*x) >= 500).collect();
    let (Some(&left), Some(&right)) = (edges.first(), edges.last()) else {
        panic!("the Wi-Fi panel's borders are not on the glass at all");
    };

    // And its top and bottom, which are the rows where BOTH borders are ink.
    let both = |y: usize| level(left, y) < 8 && level(right, y) < 8;
    let top = (150..1500).find(|y| both(*y)).expect("the card has a top border");
    let bottom = (150..1500).filter(|y| both(*y)).next_back().expect("and a bottom one");

    // Every line across it: the two band rules and the four row separators. A
    // row of text never covers nine tenths of the card.
    let inner = right - left;
    let mut lines: Vec<usize> = Vec::new();
    for y in top..=bottom {
        let across = (left + 4..right - 4).filter(|x| level(*x, y) < 30).count();
        if across * 10 >= (inner - 8) * 8 {
            lines.push(y);
        }
    }
    // A 3 px border is three of these and the last row rule sits against the
    // foot's own, so runs are folded to their first row and the list is one
    // entry per line the eye sees.
    let mut rules: Vec<usize> = Vec::new();
    for y in lines {
        if rules.last().is_none_or(|last| y > last + 2) {
            rules.push(y);
        }
    }
    assert_eq!(
        rules.len(),
        STOCK.len() + 1,
        "the Wi-Fi panel should be a top border, five lines and a bottom border, and the \
         rendered frame has {} across it: {rules:?}",
        rules.len()
    );

    println!();
    println!("the Wi-Fi panel against stock's fb-121512, band by band:");
    println!("  {:<18} {:>6} {:>6}", "band", "ours", "stock");
    for (i, (name, stock)) in STOCK.iter().enumerate() {
        let ours = rules[i + 1] - rules[i];
        println!("  {name:<18} {ours:>6} {stock:>6}");
        // The one band that is not stock's number is its connected row, which
        // stock gives nine pixels more and this card draws on one pitch with
        // everything else. DEVIATIONS carries why.
        if *name != "row 1, connected" {
            assert_eq!(ours, *stock, "the {name} band is {ours} px and stock's is {stock}");
        }
    }
    println!(
        "  {:<18} {:>6} {:>6}   (stock leaves a fifth row's worth of paper under its list)",
        "the whole card",
        rules[rules.len() - 1] - rules[0],
        935
    );
    println!(
        "  {:<18} {:>6} {:>6}   (the card's own width, right edge on the page margin)",
        "the card's width",
        inner + 1,
        930
    );
}

fn card_edge_clean(buf: &RefCell<Vec<Rgb565Pixel>>, name: &str) {
    const EDGE: usize = 1200;
    const GROUND: usize = 1240;
    const TOP: usize = 180;
    const BOTTOM: usize = 1489;

    let b = buf.borrow();
    for y in TOP..BOTTOM {
        let ground = b[y * W + GROUND].0;
        for x in [EDGE, EDGE + 1] {
            assert_eq!(
                b[y * W + x].0,
                ground,
                "{name}: something is drawn at {x},{y}, which is outside the card's \
                 right edge at {EDGE}. Text has left its box.",
            );
        }
    }
}

/// NOTHING IN THE NAVIGATION BAR IS A MID GREY, checked over the rendered
/// frame.
///
/// Round 16c's proof, and the fault it exists to catch is the one the owner
/// photographed: three of the four items were toned Theme.grey-mid, so My
/// Library, My Apps and Settings read as unavailable beside a stock bar whose
/// five items are all the same black. The rule for this UI is that nothing is
/// dimmed and the only mark is the slash on a radio that is off, and a tone is
/// exactly the kind of thing that creeps back in one item at a time.
///
/// It is a pixel check rather than a reading of the .slint because a colour
/// can arrive from anywhere - a property default, a conditional, a component
/// nobody remembered draws here - and the glass is the only place that knows.
///
/// IT IS A CHECK ON A REGION AND NOT ON A PIXEL, and that is forced rather
/// than chosen. A single anti-aliased pixel of a BLACK stroke is not
/// distinguishable from a pixel of a GREY one: the renderer blends black
/// towards white across the edge, so every level in between really is drawn,
/// and #6e6e6e's own 5-6-5 encoding is one of the levels a 43% covered black
/// pixel lands on. What separates the two is whether the mark reaches ink at
/// all. So the rule is over a whole glyph and a whole word: the darkest pixel
/// must be ink and the lightest must be paper, with no tolerance either side,
/// because a mark drawn in the palette's ink reaches it somewhere and a mark
/// drawn in a grey never does. Measured on this frame the four glyphs reach
/// pure ink 84 to 940 times each; the same boxes at the previous build's tone
/// reached 124 and 107 at their darkest and pure ink not once.
///
/// The rows are the band under the bar's own hairline, which is
/// Theme.grey-rule by design and is the one grey in the bar: it is a rule
/// between two pieces of chrome, not a tone on a control. The split at 1625
/// falls between the glyph, whose ink ends by 1620, and the label, whose caps
/// start at 1631. The numbers are typed here for the same reason
/// card_edge_clean's are - Theme is deliberately not exported, so this harness
/// cannot read it.
/// The bar's own geometry, as this harness has to type it: Theme is
/// deliberately not exported (see the head of ui/theme.slint), so these are
/// read off the frame rather than out of the theme. TOP is the band under the
/// bar's hairline, and SPLIT falls between the glyph, whose ink ends by 1620,
/// and the label, whose caps start at 1631.
const NAV_TOP: usize = 1554;
const NAV_SPLIT: usize = 1625;
const NAV_ITEMS: usize = 4;
const NAV_PITCH: usize = W / NAV_ITEMS;

/// The four bar shots and which item is lit on each, in the bar's own order:
/// Home, My Library, My Apps, Settings.
const NAV_SHOTS: [&str; NAV_ITEMS] = ["home", "library", "apps", "settings"];

/// How much ink each item's GLYPH carries on this frame, or nothing when the
/// frame is not one of the four bar shots.
fn nav_glyph_ink(buf: &RefCell<Vec<Rgb565Pixel>>, name: &str) -> Option<[usize; NAV_ITEMS]> {
    NAV_SHOTS.contains(&name).then(|| {
        let b = buf.borrow();
        let mut ink = [0usize; NAV_ITEMS];
        for (item, count) in ink.iter_mut().enumerate() {
            *count = (NAV_TOP..NAV_SPLIT)
                .flat_map(|y| {
                    (item * NAV_PITCH..(item + 1) * NAV_PITCH).map(move |x| (x, y))
                })
                .filter(|(x, y)| b[y * W + x].0 == twotone::INK)
                .count();
        }
        ink
    })
}

/// THE GLYPH OF THE ITEM YOU ARE ON IS THE HEAVIER DRAWING, on all four.
///
/// Round 16d's proof, and the fault it exists to catch is the one the owner
/// photographed on build 294: `filled` was wired on `IcHome` alone, so My
/// Library, My Apps and Settings drew exactly the same glyph whether you were
/// standing on them or not and only the label went bold.
///
/// It is measured in ink rather than read out of the .slint because that is
/// the half the source cannot show. Three of these marks fill and one - the
/// menu's three rules, which enclose nothing - swaps to a second drawing at a
/// heavier weight, and what makes both of those a MARK is that more of the
/// item's box is ink than when the item is not the one you are on. The margin
/// is not a tolerance: the four glyphs roughly double or better, and anything
/// that does not is a state that draws itself.
///
/// The inactive drawings are also held equal across the three shots that are
/// not about them, which is what catches a fill leaking onto the items you are
/// NOT on - the same fault the other way round, and one nobody would see in a
/// single shot.
fn nav_active_glyph_fills(measured: &[(&str, [usize; NAV_ITEMS])]) {
    assert_eq!(
        measured.len(),
        NAV_ITEMS,
        "the four navigation shots are {NAV_SHOTS:?} and {} of them were measured",
        measured.len()
    );
    println!();
    println!("navigation glyphs, ink pixels in each item's box (the lit item in brackets):");
    for (name, ink) in measured {
        let lit = NAV_SHOTS.iter().position(|s| s == name).expect("one of the four");
        let row: Vec<String> = ink
            .iter()
            .enumerate()
            .map(|(i, n)| if i == lit { format!("[{n}]") } else { n.to_string() })
            .collect();
        println!("  {name:<9} {}", row.join("  "));
    }
    for (item, shot) in NAV_SHOTS.iter().enumerate() {
        let ink = |name: &str| {
            measured.iter().find(|(n, _)| n == &name).expect("every shot was measured").1[item]
        };
        let active = ink(shot);
        for other in NAV_SHOTS.iter().filter(|s| *s != shot) {
            let idle = ink(other);
            assert!(
                active > idle,
                "the {shot} glyph carries {active} ink pixels on its own page and {idle} on \
                 {other}, so standing on that page changes nothing about the mark"
            );
        }
        // And the three frames it is not lit on draw one drawing between them.
        let idle: Vec<usize> = NAV_SHOTS.iter().filter(|s| *s != shot).map(|s| ink(s)).collect();
        assert!(
            idle.iter().all(|n| *n == idle[0]),
            "the {shot} glyph draws {idle:?} on the three pages it is not lit on, so something \
             other than the item you are on is changing it"
        );
    }
}

fn nav_bar_is_ink_or_paper(buf: &RefCell<Vec<Rgb565Pixel>>, name: &str) {
    const TOP: usize = NAV_TOP;
    const SPLIT: usize = NAV_SPLIT;
    const BOTTOM: usize = H;
    const ITEMS: usize = NAV_ITEMS;
    const PITCH: usize = NAV_PITCH;

    let b = buf.borrow();
    let mut walk = |x0: usize, y0: usize, y1: usize, what: &str| {
        let mut darkest = twotone::PAPER;
        let mut lightest = twotone::INK;
        for y in y0..y1 {
            for x in x0..x0 + PITCH {
                let px = b[y * W + x].0;
                darkest = darkest.min(px);
                lightest = lightest.max(px);
            }
        }
        assert_eq!(
            darkest,
            twotone::INK,
            "{name}: the darkest pixel of the {what} is {darkest:#06x} and not ink. \
             Something in the navigation bar has been given a tone."
        );
        assert_eq!(
            lightest,
            twotone::PAPER,
            "{name}: the {what} has no paper in it at all, which cannot be a bar."
        );
    };
    for item in 0..ITEMS {
        walk(item * PITCH, TOP, SPLIT, &format!("glyph in item {item}"));
        walk(item * PITCH, SPLIT, BOTTOM, &format!("label in item {item}"));
    }
}

fn shoot(
    window: &Rc<MinimalSoftwareWindow>,
    buf: &RefCell<Vec<Rgb565Pixel>>,
    ui: &MainWindow,
    dir: &str,
    name: &str,
) {
    // No clear between shots: under ReusedBuffer the renderer is entitled to
    // whatever it last drew, and wiping it would both lie about the device and
    // hide an incomplete repaint.
    //
    // Two passes, each with its own redraw request, because the first one
    // settles layout. Under ReusedBuffer the second pass patches only what the
    // settling moved, which is the whole point - the request has to be inside
    // the loop, since draw_if_needed consumes it.
    for _ in 0..2 {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            let mut b = buf.borrow_mut();
            r.render(&mut b[..], W);
        });
    }
    // Every shot with a card down is walked before it is written, so a card
    // that overflows fails the run rather than being saved and looked at
    // later.
    if !ui.get_open_card().is_empty() {
        card_edge_clean(buf, name);
    }
    // And every shot whose navigation bar is on the glass is walked for tone.
    //
    // What is left out is what is not looking at a bar. Sleep and hand-over do
    // not draw one at all (ui/app.slint). The keyboard covers it wherever it is
    // up, which is asked of the UI's own keyboard-showing rather than listed
    // here, because that property is the one thing that knows: the board is
    // raised by a focused TextInput and not by a flag. The terminal is named
    // because its key strip covers the bar the same way while no TextInput is
    // focused. Dark mode is out because ink and paper swap there and the rule
    // would have to be written twice to say one thing; the tone this catches is
    // a palette colour, so catching it in one palette catches it in both.
    //
    // My Library's two sheets are out for the keyboard's reason and not a new
    // one: a dialog inset 25 px on a backdrop covers the bar exactly as the
    // board does (docs/reader-survey/photos.md 4.2), and asking a covered bar
    // whether it is ink or paper is asking about the backdrop. My Apps' own
    // details sheet is the same box and is out for the same reason.
    if !ui.global::<Appearance>().get_dark()
        && !ui.get_keyboard_showing()
        && ui.get_library_details().is_empty()
        && ui.get_apps_details().is_empty()
        && ui.get_library_add_to().is_empty()
        && !["sleep", "handover", "terminal"].contains(&ui.get_screen().as_str())
    {
        nav_bar_is_ink_or_paper(buf, name);
    }

    let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
    match write_bmp(&path, &buf.borrow()) {
        Ok(()) => println!("{}", path.display()),
        Err(e) => eprintln!("{}: {e}", path.display()),
    }
}

/// What a keystroke costs, in the rename field and in the terminal.
///
/// The whole run goes through the launcher's own modules. What the harness
/// adds is the accounting: updates per keystroke, damaged rectangles, and the
/// framebuffer rows those rectangles cover - which on a quarter-turned panel
/// is the horizontal extent of everything the keystroke repainted, and is
/// exactly the height of the damage rectangle deferred-io will hand the
/// driver.
///
/// The reference line at the top is build 183's, off the round 7k trace on
/// the unit: `0,51 1680x1161`, mask 0xffff, two GC16 updates per keystroke.
fn keystroke_cost(
    window: &Rc<MinimalSoftwareWindow>,
    ui: &MainWindow,
    buf: &RefCell<Vec<Rgb565Pixel>>,
    deck: &board::Board,
    dir: &str,
) {
    let mut mem = vec![0u8; PANEL_X * PANEL_Y * 2];
    // The shipped rotation, and it is the whole reason rows are the unit. A
    // harness that measured this unturned would report a tenth of the truth.
    // SAFETY: `mem` is a local that outlives the Framebuffer.
    let panel =
        unsafe { fb::Framebuffer::over_slice(PANEL_X, PANEL_Y, 16, fb::Rotation::Cw90, &mut mem) };

    println!();
    println!("keystroke cost, measured through the launcher's own blit");
    println!(
        "  build 183, from the round 7k trace on the unit: 2 updates per keystroke, \
         damage 0,51 1680x1161 (1161 rows), mask 0xffff, both GC16"
    );

    let letter = |strip: bool, c: &str| -> usize {
        keyboard::layout(strip)
            .iter()
            .position(|d| d.kind == keyboard::Kind::Char && d.out[0] == c)
            .expect("that key is on the board")
    };

    // --- the rename field, where Slint itself echoes -------------------------
    ui.set_screen("library".into());
    ui.set_rename_open(false);
    ui.set_rename_text("".into());
    ui.set_rename_caret(0);
    let mut kb = keyboard::Keyboard::new("Rename");
    deck.publish(ui, &kb);
    ui.set_commit_label("Rename".into());
    ui.set_rename_text("Andromache.epub".into());
    ui.set_rename_caret(files::stem_bytes("Andromache.epub") as i32);
    ui.set_rename_open(true);
    // Settle the sheet: raising it repaints half the page, which is a screen
    // entry rather than a keystroke and is not what is being measured.
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            let mut b = buf.borrow_mut();
            r.render(&mut b[..], W);
        });
    }
    let zones = twotone::for_page(ui, twotone::shipped(), W, H);
    report(
        "rename field",
        &mut Meter {
            window,
            buf,
            panel: &panel,
            zones: &zones,
            deck,
            echo: None,
            bill: Bill::default(),
        },
        &mut kb,
        window,
        ui,
        deck,
        None,
        &"snowfall".chars().map(|c| letter(false, &c.to_string())).collect::<Vec<_>>(),
    );

    // The two dithers, on the field and on the band, at the size a reader
    // actually meets them. Written out so the choice in twotone::shipped can
    // be looked at rather than argued about.
    for (name, rect) in [
        ("dither-field", (232usize, 440usize, 800usize, 96usize)),
        ("dither-keys", (52, 1060, 1160, 240)),
    ] {
        dither_shot(dir, &format!("{name}-greys"), buf, rect, twotone::Quantise::Off);
        dither_shot(dir, &format!("{name}-threshold"), buf, rect, twotone::Quantise::Threshold);
        dither_shot(dir, &format!("{name}-ordered"), buf, rect, twotone::Quantise::Ordered);
    }

    ui.set_rename_open(false);
    ui.set_rename_text("".into());

    // --- the terminal, where the shell echoes --------------------------------
    let session = match term::Session::open(term::ROWS, term::COLS) {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "keystroke cost: no pseudo-terminal on this host, so the terminal half \
                 cannot be measured: {e}"
            );
            return;
        }
    };
    let echo = Rc::new(RefCell::new(Echo {
        session,
        shown: term::Grid::blank(term::ROWS, term::COLS),
    }));
    ui.set_screen("terminal".into());
    let mut kb = keyboard::Keyboard::with_strip("Enter");
    deck.publish(ui, &kb);
    ui.set_commit_label("Enter".into());
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            let mut b = buf.borrow_mut();
            r.render(&mut b[..], W);
        });
    }
    {
        let mut b = buf.borrow_mut();
        termdraw::clear(&mut b[..], W, false);
    }
    // Let the prompt arrive before anything is typed, or the first keystroke
    // would be billed for the shell's own first line.
    let deadline = Instant::now() + std::time::Duration::from_secs(3);
    while Instant::now() < deadline {
        let mut e = echo.borrow_mut();
        e.session.drain();
        e.session.poll_child();
        let g = term::snapshot(e.session.screen());
        if (0..g.rows).any(|r| !g.line(r).trim().is_empty()) {
            let mut b = buf.borrow_mut();
            termdraw::draw(
                &mut b[..],
                W,
                &g,
                term::Rect { row0: 0, col0: 0, row1: g.rows, col1: g.cols },
                false,
            );
            e.shown = g;
            break;
        }
        drop(e);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    let zones = twotone::for_page(ui, twotone::shipped(), W, H);
    report(
        "terminal",
        &mut Meter {
            window,
            buf,
            panel: &panel,
            zones: &zones,
            deck,
            echo: Some(echo.clone()),
            bill: Bill::default(),
        },
        &mut kb,
        window,
        ui,
        deck,
        Some(&echo),
        &"snowfall".chars().map(|c| letter(true, &c.to_string())).collect::<Vec<_>>(),
    );

    ui.set_screen("home".into());
}

/// Type a word through press::feedback and print what each keystroke cost.
#[allow(clippy::too_many_arguments)]
fn report(
    where_: &str,
    meter: &mut Meter,
    kb: &mut keyboard::Keyboard,
    window: &Rc<MinimalSoftwareWindow>,
    ui: &MainWindow,
    deck: &board::Board,
    echo: Option<&Rc<RefCell<Echo>>>,
    keys: &[usize],
) {
    println!("  {where_}:");
    println!("    | key | updates | rects | pixels | fb rows | grey rects |");
    println!("    |-----|---------|-------|--------|---------|------------|");
    let mut worst = 0usize;
    let mut greys = 0usize;
    for (n, &i) in keys.iter().enumerate() {
        meter.start();
        press::feedback(meter, i, || {
            let emit = kb.press(i);
            if emit.relabelled {
                deck.publish(ui, kb);
            }
            keyboard::dispatch(window, &emit);
            if let Some(e) = echo {
                let mut e = e.borrow_mut();
                let bytes = term::key_bytes(&emit.text, emit.ctrl, e.session.app_cursor());
                e.session.send(&bytes);
            }
        });
        let b = meter.bill.clone();
        println!(
            "    | {n} | {} | {} | {} | {} | {} |",
            b.updates,
            b.rects,
            b.pixels,
            b.rows(),
            b.grey_rects
        );
        worst = worst.max(b.rows());
        greys += b.grey_rects;
        assert_eq!(b.updates, 1, "{where_}: keystroke {n} cost {} updates", b.updates);
    }
    // The cap the reader is owed once typing stops. One update per burst,
    // never one per character.
    meter.start();
    press::settle(meter);
    let b = meter.bill.clone();
    println!(
        "    settle after the burst: {} update, {} rect(s), {} fb rows",
        b.updates,
        b.rects,
        b.rows()
    );
    println!(
        "    worst keystroke: {worst} of 1264 fb rows, against build 183's 1161; \
         rectangles reaching the panel with a grey in them: {greys}"
    );
}

// ---------------------------------------------------------------------------
// the reading view (reader round 4)

/// The page this harness stands in for the engine with.
///
/// THE RULE AT THE HEAD OF THIS FILE, applied to the one thing here that
/// cannot come from the code the device runs: there is no engine in this
/// binary, so there is no typeset page to shoot. What is drawn instead is a
/// PATTERN and not a fake page - eight bands of the eight grey levels the
/// body's own antialiasing uses (0, 36, 73, 109, 146, 182, 219, 255, which
/// `docs/reader-survey/photos.md` 4.2 measured in the book text), overlaid
/// with a one-pixel frame on the engine's page box and a diagonal. Nobody can
/// mistake it for a page of a book, and it is far better than a page for what
/// the shots are for: the bands make the composite's grey handling visible,
/// and the frame shows exactly where the body box is and that the chrome
/// never enters it.
///
/// It is also what makes `page_on_glass` a real measurement. A page of text is
/// mostly paper, so a composite that dropped every grey would still look
/// right; a field of all eight levels, in a pattern that changes every pixel
/// along the diagonal, cannot survive a wrong sample or a scaled blit.
fn probe_page(w: usize, h: usize) -> Vec<u8> {
    probe_page_in(w, h, geom::Bands::default(), geom::Vertical::Kobo)
}

/// The same pattern in a page box that is not the shipping one (round 56),
/// which is how a shot can show what turning a band off or choosing Compact
/// actually does to the page.
fn probe_page_in(w: usize, h: usize, bands: geom::Bands, vertical: geom::Vertical) -> Vec<u8> {
    const LEVELS: [u8; 8] = [0, 36, 73, 109, 146, 182, 219, 255];
    let g = geom::Geom::new(w, h);
    let body = g.body_in(bands, vertical);
    let mut page = vec![255u8; w * h];
    for y in 0..h {
        for x in 0..w {
            // Eight vertical bands, so every level is on the glass in every
            // row of the body.
            let mut level = LEVELS[(x * 8 / w).min(7)];
            // A diagonal in ink, which is what catches a sample that is off
            // by one in either axis.
            if x % 64 == y % 64 {
                level = 0;
            }
            // And the paper the chrome draws on, so the pockets are not part
            // of the pattern.
            if !body.contains(x, y) {
                level = 255;
            }
            page[y * w + x] = level;
        }
    }
    // The body box's own one-pixel frame, in ink, right on the measured edges.
    for x in body.x..body.right() {
        page[body.y * w + x] = 0;
        page[(body.bottom() - 1) * w + x] = 0;
    }
    for y in body.y..body.bottom() {
        page[y * w + body.x] = 0;
        page[y * w + body.right() - 1] = 0;
    }
    page
}

/// The table of contents `fb-114721` and `fb-114619` between them show.
///
/// The survey's own book, at the depths and in the order the two frames have
/// it: eight front-matter and part entries at depth 1, then the chapters at
/// depth 2, with `Part II: Retribution` back out at depth 1 between chapters 8
/// and 9. Twenty three chapters is what page two of the frame ends on, so the
/// list is four pages of sixteen, which is where `fb-114721` draws its thumb.
fn toc_of_regime_change() -> Vec<sheets::TocItem> {
    let mut out: Vec<sheets::TocItem> = Vec::new();
    let mut page = 1usize;
    let mut push = |title: &str, depth: u32, page: usize| {
        out.push(sheets::TocItem {
            title: title.to_string(),
            depth,
            page,
            position: format!("/body/DocFragment[{}]/body/p[1]", out.len() + 1),
        });
    };
    for title in [
        "Cover",
        "Title Page",
        "Dedication",
        "Author's Note",
        "Note on Sources",
        "Prologue",
        "Introduction",
        "Part I: Whirlwind",
    ] {
        push(title, 1, page);
        page += 2;
    }
    for n in 1..=8 {
        push(&format!("Chapter {n}"), 2, page);
        page += 12;
    }
    push("Part II: Retribution", 1, page);
    page += 2;
    for n in 9..=23 {
        push(&format!("Chapter {n}"), 2, page);
        page += 12;
    }
    for title in ["Epilogue", "Acknowledgements", "Notes", "Index"] {
        push(title, 1, page);
        page += 6;
    }
    out
}

/// When the annotations shot is taken, as seconds since the epoch.
///
/// The same day as the note below, so the row reads `TODAY`, which is what
/// `fb-115829` draws. 2026-09-03 12:00 UTC.
const ANNOT_NOW: i64 = 1_788_609_600;

/// The one annotation `fb-115829` carries, in the record round 7 will write.
fn annotations_of_regime_change() -> Vec<notes::Annotation> {
    vec![notes::Annotation {
        kind: notes::Kind::Note,
        start: "/body/DocFragment[11]/body/p[17]/text()[1].104".to_string(),
        end: "/body/DocFragment[11]/body/p[17]/text()[1].110".to_string(),
        created: ANNOT_NOW - 3_600,
        passage: "for the second time in a decade, the allure of tariffs proved harder \
                  to resist than the arithmetic"
            .to_string(),
        note: "I love this".to_string(),
        page: 109,
        chapter: "Chapter 10".to_string(),
    }]
}

/// Three results for `allure`, as the search would gather them.
fn matches_of_allure() -> Vec<sheets::Match> {
    [
        ("Chapter 10", "for the second time in a decade, the allure of tariffs proved harder to resist than the arithmetic"),
        ("Chapter 10", "the allure was not the policy but the announcement of it, and the room understood that"),
        ("Chapter 14", "whatever allure the office still had for him was gone by the following spring"),
    ]
    .iter()
    .enumerate()
    .map(|(i, (chapter, passage))| sheets::Match {
        position: format!("/body/DocFragment[{}]/body/p[3]/text()[1].20", 11 + i),
        chapter: chapter.to_string(),
        passage: sheets::snippet(passage, "allure"),
    })
    .collect()
}

/// The entry `fb-114806` has open, in the shape the StarDict reader produces.
fn allure() -> dict::Definition {
    dict::Definition {
        headword: "allure".to_string(),
        senses: vec![
            dict::Sense {
                part_of_speech: "noun".to_string(),
                gloss: "the power to entice or attract through personal charm".to_string(),
                examples: vec!["the allure of the city".to_string()],
            },
            dict::Sense {
                part_of_speech: "verb".to_string(),
                gloss: "dispose or incline or entice to".to_string(),
                examples: vec!["she was allured by the prospect".to_string()],
            },
        ],
    }
}

/// The reader's state at page 109 of 501, which is `fb-114501`'s own page.
fn reader_at_109(w: usize, h: usize) -> view::View {
    let mut v = view::View::new(w, h);
    // Representative content, and it is the reader's rather than the image's:
    // the book on the survey's unit, at the page the measurements were taken
    // on. Every string it produces is composed by libra2-ui/src/bands.rs.
    v.at = bands::Where {
        title: "Regime Change".to_string(),
        chapter: "Chapter 10".to_string(),
        page: 109,
        pages: 501,
        chapter_page: 2,
        chapter_pages: 7,
        cover: false,
    };
    v.from = "library".to_string();
    // The clock and the gauge are the reader's own, so the harness supplies
    // them, and they are the ones the frame was taken at: 11:45 and a full
    // battery on the charger.
    v.clock = "11:45".to_string();
    v.battery = 100;
    v
}

/// A synopsis with markup in it, which is what a `dc:description` carries.
///
/// The words are `fb-113900`'s own, off the sheet that frame catches, wrapped
/// in the `<p>` and `<i>` a publisher writes them in - because what this
/// exercises is `details::strip_markup` as much as the sheet.
const SYNOPSIS: &str = "<p><i>\"Riveting and richly textured... What the authors add is the \
     vivid detail that makes these events feel actual.\"</i></p><p>A riveting, intimate, and \
     revelatory account of the most radical and consequential presidency of our time.</p>";

/// The facts IMG_2515 lists, as this reader can know them.
fn probe_facts() -> details::Facts {
    details::Facts {
        language: "English".to_string(),
        file_name: "01. REGIME CHANGE by Maggie Haberman and Jonathan Swan.epub".to_string(),
        path: "/mnt/onboard/EPUB/The New York Times Best Sellers - August 23, 2026/Non-Fiction"
            .to_string(),
        bytes: 5_100_000,
        format: "EPUB".to_string(),
    }
}

/// Render the reading view once and write it out.
fn shoot_one(
    window: &Rc<MinimalSoftwareWindow>,
    win: &readerui::ReaderWindow,
    buf: &RefCell<Vec<Rgb565Pixel>>,
    v: &view::View,
    dir: &str,
    name: &str,
) {
    view::publish(win, v);
    for _ in 0..2 {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            let mut b = buf.borrow_mut();
            r.render(&mut b[..], v.w);
        });
    }
    let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
    match write_bmp_sized(&path, &buf.borrow(), v.w, v.h) {
        Ok(()) => println!("{}", path.display()),
        Err(e) => eprintln!("{}: {e}", path.display()),
    }
}

/// Render the reading view with the reader's own marks painted into the page,
/// and write it out (reader round 7).
///
/// `shoot_one` with one difference, and it is the difference round 7 is about:
/// a wash, a reversed block and a folded corner are pixels OF the page, so the
/// image the window is given is the probe page with `view::page_ops`'s answer
/// painted into it by `libra2-reader/src/marks.rs` - the same call, in the same
/// order, that `libra2-reader/src/app.rs` makes on the device.
#[allow(clippy::too_many_arguments)]
fn shoot_marked(
    window: &Rc<MinimalSoftwareWindow>,
    win: &readerui::ReaderWindow,
    buf: &RefCell<Vec<Rgb565Pixel>>,
    pages: &mut view::Pages,
    page: &[u8],
    v: &view::View,
    dir: &str,
    name: &str,
) {
    let ops = view::page_ops(v);
    match pages.image_marked(page, &ops, v.bookmarked) {
        Ok(image) => win.set_page(image),
        Err(e) => eprintln!("the marked probe page would not go into an image: {e}"),
    }
    shoot_one(window, win, buf, v, dir, name);
}

/// THE COMPOSITE'S OWN PROOF: the page comes out of the window as the bytes
/// the engine drew.
///
/// The claim reader round 4 rests on is that putting the page through a Slint
/// scene costs it nothing. This measures it rather than asserting it: every
/// pixel of the engine's page box is compared against
/// `grey::TABLE[the level the engine drew]`, which is the exact word round 3's
/// blit would have written into the framebuffer for that byte. A scaled blit,
/// a bilinear sample, a half-pixel offset, a dither or a stray chrome element
/// over the body all show up here as a count.
fn page_on_glass(
    buf: &RefCell<Vec<Rgb565Pixel>>,
    page: &[u8],
    w: usize,
    h: usize,
    what: &str,
    bars: bool,
) {
    let g = geom::Geom::new(w, h);
    let body = g.body();
    // ROUND 56: WITH THE BARS UP THE CHROME STANDS OVER THE LAST ROWS OF THE
    // BOX, and it covers them in paper first. The box's foot is 1465 and the
    // footer's own hairline is at 1344, so what this can still assert with the
    // bars up is every row of the page ABOVE the pocket's lid; the rows under
    // it are the chrome's for as long as the bars are there, and come back
    // when they go away. With the bars away nothing is painted and the whole
    // box is compared, which is the state a reader reads in.
    let foot = if bars { body.bottom().min(g.foot_pocket().y) } else { body.bottom() };
    let b = buf.borrow();
    let mut wrong = 0usize;
    let mut first: Option<(usize, usize, u16, u16)> = None;
    for y in body.y..foot {
        for x in body.x..body.right() {
            let want = grey::TABLE[page[y * w + x] as usize];
            let got = b[y * w + x].0;
            if got != want {
                wrong += 1;
                if first.is_none() {
                    first = Some((x, y, want, got));
                }
            }
        }
    }
    let total = body.w * foot.saturating_sub(body.y);
    println!(
        "  {what}: {} of {total} pixels of the page box are the engine's own byte",
        total - wrong
    );
    if let Some((x, y, want, got)) = first {
        println!(
            "    FIRST DIFFERENCE at {x},{y}: wanted {want:#06x}, got {got:#06x}"
        );
    }
    assert_eq!(
        wrong, 0,
        "{what}: {wrong} of {total} pixels of the page came through the window changed"
    );
}

/// The bands in one column window of whatever frame is in the buffer.
///
/// A BAND IS A RUN OF ROWS THAT CARRY INK inside the window, with the first and
/// last inked column on it. It is the reading both comparisons below are made
/// of, and it is one function because a second copy of this loop would be a
/// second opinion about what a band is.
fn window_bands(
    buf: &RefCell<Vec<Rgb565Pixel>>,
    w: usize,
    wx0: usize,
    wx1: usize,
    from: usize,
    to: usize,
) -> Vec<(usize, usize, usize, usize)> {
    const INK: u32 = 220;
    let b = buf.borrow();
    let ink = |x: usize, y: usize| -> bool {
        let px = b[y * w + x].0;
        // The renderer's own 5/6/5: take the green channel, which carries six
        // bits, and compare on the same 0 to 255 scale the fixture used.
        (((px >> 5) & 0x3f) as u32 * 255 / 63) < INK
    };
    let hi_x = wx1.min(w - 1);
    let mut out = Vec::new();
    let mut y = from;
    while y <= to {
        let row: Vec<usize> = (wx0..=hi_x).filter(|x| ink(*x, y)).collect();
        if row.is_empty() {
            y += 1;
            continue;
        }
        let y0 = y;
        let mut lo = row[0];
        let mut hi = row[row.len() - 1];
        while y <= to {
            let row: Vec<usize> = (wx0..=hi_x).filter(|x| ink(*x, y)).collect();
            if row.is_empty() {
                break;
            }
            lo = lo.min(row[0]);
            hi = hi.max(row[row.len() - 1]);
            y += 1;
        }
        out.push((y0, y - 1, lo, hi));
    }
    out
}

/// The four windows the strip and the first row of a list are read in.
///
/// The first three are `fixtures/library-bands.tab`'s own, which is where they
/// were measured; the rows are cut at the second row's separator, because what
/// this comparison is about is the STRIP and the FIRST ROW.
const REGISTER_WINDOWS: [(&str, usize, usize, usize, usize); 4] = [
    ("the strip, its rule and the chip row", 0, 1263, 140, 300),
    ("the first row's plate", 60, 229, 300, 565),
    ("the first row's two left-hand lines", 230, 899, 300, 565),
    ("its right-hand column and ellipsis", 900, 1175, 300, 565),
];

/// Read the strip and the first row off whatever frame is in the buffer.
fn register_bands(
    buf: &RefCell<Vec<Rgb565Pixel>>,
    w: usize,
) -> Vec<Vec<(usize, usize, usize, usize)>> {
    REGISTER_WINDOWS
        .iter()
        .map(|(_, wx0, wx1, from, to)| window_bands(buf, w, *wx0, *wx1, *from, *to))
        .collect()
}

/// Hold My Apps' strip and first row to My Library's own, band by band
/// (round 40d).
///
/// THE TWO SCREENS ARE THE SAME REGISTER BY CONSTRUCTION - the strip, the chip
/// row and the row itself are one component in ui/list.slint, drawn from one
/// set of measured numbers - and this is the reading that says so rather than
/// the argument. What is compared is our own two frames and not a stock
/// capture, because stock has no My Apps and never did.
///
/// WHAT IS OURS TO MATCH IS THE ROWS, which are geometry. The EXTENTS are the
/// words' and the pictures', and the two screens carry different ones by
/// design: My Library's plate holds a jacket and My Apps' holds a line glyph,
/// My Library's rows say a title and an author and My Apps' say a name and a
/// blurb. So every band is printed with its extents whether it matches or not,
/// and only a band whose ROWS differ - or one screen having a band the other
/// has not - is counted as a difference.
fn apps_against_library(
    window: &Rc<MinimalSoftwareWindow>,
    buf: &RefCell<Vec<Rgb565Pixel>>,
    w: usize,
    theirs: &[Vec<(usize, usize, usize, usize)>],
) -> usize {
    // Two passes, as `shoot` does and for the same reason: the first settles
    // layout and the second patches what the settling moved.
    for _ in 0..2 {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            let mut b = buf.borrow_mut();
            r.render(&mut b[..], w);
        });
    }
    let ours = register_bands(buf, w);
    println!("our My Apps against our own My Library, band by band:");
    println!("  rows are ours to match; extents are the words' and the plates' own");
    let mut differences = 0;
    // A band one row tall is a RULE or a SEPARATOR and is pure geometry; a
    // taller one is a run of words or a plate. The two are counted apart,
    // because a rule that moved would be the two screens disagreeing and a
    // word band that moved is only the two screens carrying different words.
    let mut rules_differ = 0;
    for (i, (name, wx0, wx1, _, _)) in REGISTER_WINDOWS.iter().enumerate() {
        println!("  {name}, window x {wx0}..{wx1}");
        let mine = ours.get(i).cloned().unwrap_or_default();
        let yours = theirs.get(i).cloned().unwrap_or_default();
        for (n, (y0, y1, x0, x1)) in yours.iter().enumerate() {
            match mine.get(n) {
                Some((oy0, oy1, ox0, ox1)) => {
                    let rows_ok = oy0 == y0 && oy1 == y1;
                    if !rows_ok {
                        differences += 1;
                        if y1 == y0 {
                            rules_differ += 1;
                        }
                    }
                    println!(
                        "    library {y0}..{y1} x {x0}..{x1}   apps {oy0}..{oy1} x \
                         {ox0}..{ox1}   rows {}",
                        if rows_ok { "ok" } else { "DIFFER" }
                    );
                }
                None => {
                    differences += 1;
                    println!(
                        "    library {y0}..{y1} x {x0}..{x1}   apps: NO BAND AT ALL"
                    );
                }
            }
        }
        for (y0, y1, x0, x1) in mine.iter().skip(yours.len()) {
            differences += 1;
            println!("    apps {y0}..{y1} x {x0}..{x1}   library: NO BAND AT ALL");
        }
    }
    println!("  {differences} band(s) differ between My Apps and My Library");
    println!(
        "  of which {rules_differ} are rules or separators; the rest are runs of \
         words, and the two screens carry different words by design"
    );
    differences
}

/// Compare our My Library against stock's own, band by band (round 23).
///
/// `fixtures/library-bands.tab` is the measurement and its header says how it
/// was taken and what each column window is for. What is compared is not
/// pixels against pixels - our serif is Noto Serif and stock's is a narrower
/// Georgia, so no two strings can be the same width - but the BANDS: which
/// rows carry ink inside a given column window, and how far that ink reaches
/// across the window. The rows are ours to match exactly, because they are
/// geometry; the extents are the face's, so they carry a tolerance and every
/// difference is printed whether it passes or not.
///
/// THE BANDS ARE WINDOWED, which is the one difference from
/// `home_against_stock`. Home is a sparse screen and every band on it spans
/// the whole panel; My Books is a list, and a row's plate, its title and its
/// state all sit on the same rows, so a whole-panel band would merge five rows
/// into one run of eleven hundred pixels that says nothing at all. Each band
/// therefore belongs to a column window and the window is on the line beside
/// it, which is `chrome_against_stock`'s pockets read from the fixture rather
/// than written into this file.
fn library_against_stock(
    buf: &RefCell<Vec<Rgb565Pixel>>,
    w: usize,
    h: usize,
    frame: &str,
    tolerance: i64,
) -> usize {
    const TAB: &str = include_str!("../fixtures/library-bands.tab");
    const INK: u32 = 220;
    /// window x0, window x1, band y0, band y1, ink x0, ink x1.
    type Band = (usize, usize, usize, usize, usize, usize);
    let want: Vec<Band> = TAB
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            if f.next()? != "band" || f.next()? != frame {
                return None;
            }
            let n: Vec<usize> = f.filter_map(|v| v.parse().ok()).collect();
            (n.len() == 6).then(|| (n[0], n[1], n[2], n[3], n[4], n[5]))
        })
        .collect();
    assert!(!want.is_empty(), "no bands for {frame} in fixtures/library-bands.tab");

    let b = buf.borrow();
    let ink = |x: usize, y: usize| -> bool {
        let px = b[y * w + x].0;
        // The renderer's own 5/6/5: take the green channel, which carries six
        // bits, and compare on the same 0 to 255 scale the fixture used.
        (((px >> 5) & 0x3f) as u32 * 255 / 63) < INK
    };
    // The windows the fixture uses for this frame, in the order they appear.
    let mut windows: Vec<(usize, usize)> = Vec::new();
    for (wx0, wx1, _, _, _, _) in &want {
        if !windows.contains(&(*wx0, *wx1)) {
            windows.push((*wx0, *wx1));
        }
    }

    println!("  our My Library against {frame}, tolerance {tolerance} px on the extents:");
    let mut differences = 0;
    for (wx0, wx1) in windows {
        let theirs: Vec<(usize, usize, usize, usize)> = want
            .iter()
            .filter(|(a, z, _, _, _, _)| *a == wx0 && *z == wx1)
            .map(|(_, _, y0, y1, x0, x1)| (*y0, *y1, *x0, *x1))
            .collect();
        // The rows this window was measured over, with sixty rows of margin
        // either side so a band of ours that has moved is still SEEN and
        // reported rather than silently missing.
        // Twenty rows of margin either side, so a band of ours that has moved
        // is still SEEN and reported rather than silently missing, and no more
        // than twenty: the first window on this screen begins 30 rows under
        // the status bar, and a wider margin would pull the clock into it.
        let from = theirs.first().map(|r| r.0).unwrap_or(0).saturating_sub(20);
        let to = (theirs.last().map(|r| r.1).unwrap_or(0) + 20).min(h - 1);
        let hi_x = wx1.min(w - 1);
        let mut mine: Vec<(usize, usize, usize, usize)> = Vec::new();
        let mut y = from;
        while y <= to {
            let row: Vec<usize> = (wx0..=hi_x).filter(|x| ink(*x, y)).collect();
            if row.is_empty() {
                y += 1;
                continue;
            }
            let y0 = y;
            let mut lo = row[0];
            let mut hi = row[row.len() - 1];
            while y <= to {
                let row: Vec<usize> = (wx0..=hi_x).filter(|x| ink(*x, y)).collect();
                if row.is_empty() {
                    break;
                }
                lo = lo.min(row[0]);
                hi = hi.max(row[row.len() - 1]);
                y += 1;
            }
            mine.push((y0, y - 1, lo, hi));
        }
        println!("    window x {wx0}..{wx1}");
        for (i, (y0, y1, x0, x1)) in theirs.iter().enumerate() {
            match mine.get(i) {
                Some((oy0, oy1, ox0, ox1)) => {
                    // THE TITLE COLUMN'S LAST ROW IS THE WORDS' TOO: a band
                    // there ends on the deepest descender in whatever is
                    // written on that row, and stock's `Regime Change` has a
                    // `g` where ours has none. Its FIRST row is the box's and
                    // is compared exactly.
                    // The Authors tab's window carries its names in the same
                    // window as its separators, so the relaxation is on the
                    // bands that are words rather than on the whole window: a
                    // separator is one row tall and a name is not.
                    let theirs_words = wx0 == 230 || (wx1 == 1175 && *y1 > *y0 + 2);
                    let rows_ok = oy0 == y0 && (theirs_words || oy1 == y1);
                    let dx0 = *ox0 as i64 - *x0 as i64;
                    let dx1 = *ox1 as i64 - *x1 as i64;
                    // THE TITLE COLUMN'S EXTENTS ARE NOT OURS TO MATCH either,
                    // and for the same reason: what reaches across that window
                    // is the length of a book's title and an author's name,
                    // and the books on this bench are not the books on the
                    // unit the capture was taken from.
                    let ext_ok =
                        theirs_words || (dx0.abs() <= tolerance && dx1.abs() <= tolerance);
                    if !rows_ok || !ext_ok {
                        differences += 1;
                    }
                    println!(
                        "      rows {y0}..{y1} x {x0}..{x1}   ours {oy0}..{oy1} x \
                         {ox0}..{ox1}   rows {}   extents {dx0:+} {dx1:+} {}",
                        if rows_ok { "ok" } else { "DIFFER" },
                        if theirs_words {
                            "not ours to match"
                        } else if ext_ok {
                            "ok"
                        } else {
                            "DIFFER"
                        }
                    );
                }
                None => {
                    differences += 1;
                    println!("      rows {y0}..{y1} x {x0}..{x1}   ours: NO BAND AT ALL");
                }
            }
        }
        for (y0, y1, ox0, ox1) in mine.iter().skip(theirs.len()) {
            differences += 1;
            println!("      ours {y0}..{y1} x {ox0}..{ox1}   stock: NO BAND AT ALL");
        }
    }
    println!("  {differences} band(s) differ from {frame}");
    differences
}

/// Compare our Home against stock's own, band by band (round 21).
///
/// `fixtures/home-bands.tab` is the measurement and its header says how it was
/// taken. What is compared is not pixels against pixels - our serif is Noto
/// Serif and stock's is a narrower Georgia, so no two strings can be the same
/// width - but the BANDS: which rows carry ink, and how far that ink reaches
/// across the panel. The rows are ours to match exactly, because they are
/// geometry; the extents are the face's, so they carry a tolerance and every
/// difference is printed whether it passes or not.
///
/// It reads the WHOLE PANEL rather than the pockets `chrome_against_stock`
/// reads, because on this screen every band is ours to place. The ink
/// threshold is the fixture's 220 and not the reader's 128, for the reason the
/// fixture's header gives: a thumbnail is a picture inside a hairline, and the
/// hairline is the thing a geometry comparison is about.

/// The ink bands of a list page's HEAD, inside one column window (round 59).
///
/// Get books used to set `calibre Library :: By Title` in the sans at the
/// status bar's size on the tab row's rows; the ruling of 6 September 2026 is
/// that it draws the head Manage books draws. "Same head" is a claim about
/// rows, so this reads the rows off both renders and holds them equal rather
/// than trusting that both call the same component.
///
/// The window matters: the chevron and the title are on the same rows, so a
/// whole-width read would merge them into one band that says nothing about
/// either. 150 to 340 is from under the status bar to under the hairline.
/// The five typographic marks round 59 gave coverage to: the two quote pairs
/// and the ellipsis.
const MARKS: [char; 5] = ['\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2026}'];

fn head_bands(
    buf: &RefCell<Vec<Rgb565Pixel>>,
    w: usize,
    x0: usize,
    x1: usize,
) -> Vec<(usize, usize, usize, usize)> {
    const Y0: usize = 150;
    const Y1: usize = 340;
    const INK: u32 = 220;
    let b = buf.borrow();
    let ink = |x: usize, y: usize| -> bool {
        let px = b[y * w + x].0;
        (((px >> 5) & 0x3f) as u32 * 255 / 63) < INK
    };
    let mut out: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut y = Y0;
    while y <= Y1 {
        let row: Vec<usize> = (x0..=x1).filter(|x| ink(*x, y)).collect();
        if row.is_empty() {
            y += 1;
            continue;
        }
        let top = y;
        let mut lo = row[0];
        let mut hi = row[row.len() - 1];
        while y <= Y1 {
            let row: Vec<usize> = (x0..=x1).filter(|x| ink(*x, y)).collect();
            if row.is_empty() {
                break;
            }
            lo = lo.min(row[0]);
            hi = hi.max(row[row.len() - 1]);
            y += 1;
        }
        out.push((top, y - 1, lo, hi));
    }
    out
}

/// How many pixels of ink are inside one box of the frame (round 59).
///
/// A GLYPH THE COMPILER DID NOT EMBED DRAWS AS NOTHING AND STILL ADVANCES, so
/// a width comparison cannot tell a missing mark from a present one: the line
/// is exactly as wide either way. What differs is the INK, so this counts it.
fn ink_in(
    buf: &RefCell<Vec<Rgb565Pixel>>,
    w: usize,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
) -> usize {
    const INK: u32 = 220;
    let b = buf.borrow();
    let mut n = 0;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let px = b[y * w + x].0;
            if (((px >> 5) & 0x3f) as u32 * 255 / 63) < INK {
                n += 1;
            }
        }
    }
    n
}

/// The runs of ink in the paging bar's own column (round 60b).
///
/// THE RAIL IS THREE BANDS AND NOT ONE since the ruling of 6 September 2026:
/// the up chevron, clear paper, the track with the thumb on it, clear paper,
/// the down chevron. Stock's own `screen_002` reads 371..384, 439..1417 and
/// 1472..1486 in this window, and round 60's build read ONE band, 320..1531,
/// with both chevrons standing on the track. That is what the bench saw.
///
/// Reading the RUNS rather than the outer span is what makes the gap provable:
/// a span says where the rail starts and stops and says nothing at all about
/// what is between.
///
/// The window is the bar's own column and the rows between the status bar and
/// the navigation bar's rule, so neither of those is read as rail.
fn rail_bands(buf: &RefCell<Vec<Rgb565Pixel>>, w: usize) -> Vec<(usize, usize)> {
    const X0: usize = 1176;
    const X1: usize = 1263;
    const Y0: usize = 150;
    const Y1: usize = 1545;
    const INK: u32 = 220;
    let b = buf.borrow();
    let ink = |x: usize, y: usize| -> bool {
        let px = b[y * w + x].0;
        (((px >> 5) & 0x3f) as u32 * 255 / 63) < INK
    };
    // EVERY ROW IS RAIL, PAPER, OR A RULE, and the third is why this is not
    // simply a walk of inked rows.
    //
    // A RULE is something running in from the page across the bar's column: a
    // page head's hairline, a tab rule, a list's row separator. Two marks give
    // it away. It reaches the bezel and inks every one of this window's 88
    // columns, where the bar's track and chevrons ink about thirty at most; or
    // it stops short of the bezel but still reaches the window's LEFT EDGE,
    // which is My Library's tab rule, a band of 21 px on row 210 in stock's
    // own screen_002. Nothing the rail draws touches 1176: its widest element
    // is the chevron at x 1181..1206.
    //
    // A rule row SAYS NOTHING ABOUT THE RAIL, because the rule is drawn over
    // the track and the two cannot be told apart on that row. So it neither
    // starts a band nor ends one: Manage books puts a separator across the bar
    // every 136 rows, and a walk that broke on them would read its one track
    // as eight. A band is a run of rail-or-rule rows with at least one rail
    // row in it, and PAPER is what ends one.
    let wide = (X1 - X0 + 1) * 2 / 3;
    let count = |y: usize| -> usize { (X0..=X1).filter(|x| ink(*x, y)).count() };
    let rule = |y: usize| -> bool { count(y) > 0 && (ink(X0, y) || count(y) >= wide) };
    let rail = |y: usize| -> bool { count(y) > 0 && !rule(y) };
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut y = Y0;
    while y <= Y1 {
        if count(y) == 0 {
            y += 1;
            continue;
        }
        let top = y;
        let mut any = false;
        while y <= Y1 && count(y) > 0 {
            any |= rail(y);
            y += 1;
        }
        if any {
            out.push((top, y - 1));
        }
    }
    assert!(!out.is_empty(), "no paging bar on the glass at all");
    out
}

/// The three bands, against what `listgeom` says this list's rail is.
///
/// THE TRACK'S OWN BAND IS COMPARED EXACTLY, top and foot, because that is the
/// half of the ruling this file is here to prove: the .slint places the track
/// off the chevrons and the Rust does the same arithmetic, and a bar that took
/// its geometry from somewhere else would draw a track of the right length in
/// the wrong place with every tap in `hittest` still landing, because both
/// would be reading the same wrong number.
///
/// THE CHEVRONS CARRY A ROW OF SLACK and nothing more. `CHEV_INK` is stock's
/// fifteen rows, measured off screen_002; ours inks sixteen, for the reason
/// ui/theme.slint gives about the same glyph's width - our chevron is drawn on
/// the 24 grid and inks 22 columns where stock's inks 19.
fn rail_is(bands: &[(usize, usize)], l: listgeom::List, what: &str) {
    let r = l.rail();
    assert_eq!(
        bands.len(),
        3,
        "{what}: the rail is {} band(s) and not three, {bands:?} - the track is drawn \
         through a chevron",
        bands.len()
    );
    let ink = listgeom::px(listgeom::CHEV_INK).round() as i64;
    let near = |got: usize, want: f32, slack: i64, edge: &str| {
        let d = got as i64 - want.round() as i64;
        assert!(
            d.abs() <= slack,
            "{what}: the rail's {edge} is on row {got} and {want} was wanted"
        );
    };
    near(bands[0].0, r.up_y, 1, "up chevron");
    near(bands[0].1, r.up_y + ink as f32, 2, "up chevron's foot");
    assert_eq!(
        bands[1].0,
        r.track_y.round() as usize,
        "{what}: the track begins on row {} and {} was wanted",
        bands[1].0,
        r.track_y
    );
    assert_eq!(
        bands[1].1 + 1,
        r.track_foot().round() as usize,
        "{what}: the track's last row is {} and {} was wanted",
        bands[1].1,
        r.track_foot() - 1.0
    );
    near(bands[2].0, r.down_y, 1, "down chevron");
    near(bands[2].1, r.down_y + ink as f32, 2, "down chevron's foot");
}

/// Our rail against stock's own, band by band (round 60b).
///
/// `fixtures/library-bands.tab` has carried stock's three bands in the paging
/// bar's column since round 23 - 371..384, 439..1417 and 1472..1486 - and
/// round 60's build read one band, 320..1531, because its track spanned the
/// rows and both chevrons stood on it. This is the ruling of 6 September 2026
/// asked of the frame: three bands, and the TRACK's held against stock's to
/// the pixel at both ends.
///
/// The two chevron bands are printed and not asserted here. Their rows are
/// held against `listgeom` in `rail_is`, and against STOCK they carry the two
/// rows ui/theme.slint already accounts for: our chevron is drawn on the 24
/// grid and inks sixteen rows where stock's inks fourteen.
fn rail_against_stock(buf: &RefCell<Vec<Rgb565Pixel>>, w: usize, frame: &str) {
    const TAB: &str = include_str!("../fixtures/library-bands.tab");
    let theirs: Vec<(usize, usize)> = TAB
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            if f.next()? != "band" || f.next()? != frame {
                return None;
            }
            let n: Vec<usize> = f.filter_map(|v| v.parse().ok()).collect();
            (n.len() == 6 && n[0] == 1176 && n[1] == 1263).then(|| (n[2], n[3]))
        })
        .collect();
    assert_eq!(theirs.len(), 3, "{frame} has no three rail bands in the fixture");
    let ours = rail_bands(buf, w);
    println!("  our rail against {frame}'s, in the bar's own column x 1176..1263:");
    for (i, what) in ["the up chevron", "the track", "the down chevron"].iter().enumerate() {
        match ours.get(i) {
            Some((y0, y1)) => println!(
                "    {what:<18} stock {}..{}   ours {y0}..{y1}",
                theirs[i].0, theirs[i].1
            ),
            None => println!("    {what:<18} stock {}..{}   ours: NO BAND AT ALL", theirs[i].0, theirs[i].1),
        }
    }
    assert_eq!(
        ours.len(),
        3,
        "the rail is {} band(s) against stock's three, {ours:?}",
        ours.len()
    );
    assert_eq!(
        ours[1], theirs[1],
        "our track inks rows {:?} and stock's inks {:?}",
        ours[1], theirs[1]
    );
    // AND THE PAPER EITHER SIDE, which is the whole of the round: there is
    // clear paper between the track and each chevron, and stock's is 54 rows
    // at both ends. Ours is two rows narrower at the top for the reason above,
    // and the numbers are asserted rather than bounded so that a rail creeping
    // back towards a chevron fails here on the row it moves.
    let above = ours[1].0 - ours[0].1 - 1;
    let below = ours[2].0 - ours[1].1 - 1;
    println!(
        "    {above} rows of paper above the track and {below} below, against stock's 54 and 54"
    );
    assert_eq!((above, below), (52, 54), "the paper either side of the track");
}

/// Render what is on the window into the buffer without writing a shot.
///
/// The same two passes `shoot` makes, for the same reason: the first settles
/// layout and the second patches what the settling moved. Used where a frame
/// is wanted for a MEASUREMENT rather than for the eye.
fn render(window: &Rc<MinimalSoftwareWindow>, buf: &RefCell<Vec<Rgb565Pixel>>) {
    for _ in 0..2 {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            let mut b = buf.borrow_mut();
            r.render(&mut b[..], W);
        });
    }
}

/// Where the weather card's first line puts its ink, run of ink by run of ink.
///
/// ROUND 42B asked for `H 21° L 11°` as the LAST item on the temperature's own
/// row, "on the temperature's baseline, right-aligned to the card's right
/// edge". Slint has no baseline alignment, so ui/theme.slint's
/// `home-card-range-drop` is arithmetic on Noto's own metrics - and arithmetic
/// about a render is worth exactly what a measurement of the render says it
/// is. This is the measurement.
///
/// ROUND 42C MOVED THE RANGE INTO THE ROW'S OWN REGISTER - the body serif in
/// ink at `size-body`, where it was the sans at `home-caps` in grey - and that
/// is a change of both terms of the arithmetic, so this reading is what said
/// what the new drop is. It read 1403 against 1404 on the first render and the
/// constant took the same whole pixel it had at the old size.
///
/// ROUND 42D TOOK THE RIGHT-HAND ALIGNMENT OFF and put a middle dot between
/// the two, so the row is one run from the card's left edge: "put a separator
/// before H/L and align left with the rest of the items on the top row". So
/// this returns a fourth and a fifth number - where the run starts and where
/// the dot's own ink sits - and finds its two columns a different way, because
/// the paper between the number and the range is now a space either side of a
/// dot rather than the width of half the card.
///
/// WHAT MAKES IT A MEASUREMENT AND NOT A DESCRIPTION: every character on that
/// row - `1`, `5`, the degree ring, `H`, `L` - sits ON the baseline with
/// nothing under it, so the LAST ROW OF INK in each column is that column's
/// baseline, and the two are equal exactly when the two baselines are.
///
/// HOW THE DOT IS FOUND, and it is found rather than assumed: the row's ink is
/// read glyph by glyph, and the dot is the SMALLEST MARK on the line - the
/// smallest in both directions, not the narrowest. A middle dot in the serif
/// at 40 px inks a box about six by six; the next smallest mark beside it is
/// the degree ring at the same size, which inks about twelve by twelve, and
/// every letter and figure on the row is bigger again. The runs left of the
/// dot are the temperature and the runs right of it are the range, so neither
/// column is a coordinate this file typed out.
///
/// The band starts past the sky glyph's own box for the two baselines, because
/// the glyph is centred on the line and hangs below it by five rows; where the
/// RUN starts is read from the card's own left edge instead, which is the
/// half of the ruling the glyph answers.
fn card_line_one(buf: &RefCell<Vec<Rgb565Pixel>>, w: usize) -> LineOne {
    // The left card: ui/theme.slint's margin 78, glyph 60, gap 12, card 543
    // wide. `X_CARD` is where the card begins and `X0` is where the words do.
    const X_CARD: usize = 78;
    const X0: usize = 78 + 60 + 12;
    const X1: usize = 78 + 543;
    // And line one's rows with room either side, from under the hairline on
    // 1334 to above the ink of line two, whose box begins on 1405.
    const Y0: usize = 1340;
    const Y1: usize = 1412;
    // The caps row's own band: `home-card-sub-y` 1468 and its 34 px box, with
    // a row of air either side of the ink round 42d measured at 1476..1495.
    const CAPS_Y0: usize = 1468;
    const CAPS_Y1: usize = 1502;
    // The fixture's own ink threshold, which is what the band comparison above
    // reads the same frame with.
    const INK: u32 = 220;

    let b = buf.borrow();
    let ink = |x: usize, y: usize| -> bool {
        let px = b[y * w + x].0;
        (((px >> 5) & 0x3f) as u32 * 255 / 63) < INK
    };
    // Where the run begins, which includes the sky glyph: the ruling asks for
    // the whole row to start at the card's left edge.
    let run_x0 = (X_CARD..=X1)
        .find(|x| (Y0..=Y1).any(|y| ink(*x, y)))
        .expect("no ink at all on the weather card's first line");

    let cols: Vec<usize> =
        (X0..=X1).filter(|x| (Y0..=Y1).any(|y| ink(*x, y))).collect();
    assert!(!cols.is_empty(), "no ink at all beside the weather card's sky glyph");
    // TWO, which puts EVERY GLYPH ON THE ROW IN A RUN OF ITS OWN rather than
    // cutting the row at its spaces. It was how round 42d found the middle dot
    // between the temperature and the range; round 48 moved the range off this
    // row, and the count of runs is kept because it is what says the row is
    // the figure alone: `15°` is two marks and `H 19° L 14°` would be six
    // more.
    const GAP: usize = 2;
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for c in cols {
        match runs.last_mut() {
            Some(last) if c - last.1 <= GAP => last.1 = c,
            _ => runs.push((c, c)),
        }
    }
    let bottom = |x0: usize, x1: usize| -> usize {
        (Y0..=Y1)
            .filter(|y| (x0..=x1).any(|x| ink(x, *y)))
            .next_back()
            .expect("a run of columns has a row of ink in it")
    };
    let last = runs[runs.len() - 1];
    // The caps row, read the same way and reported as one span: what is on it
    // since round 48 is the day's range, composed in libra2-ui/src/weather.rs.
    let caps: Vec<usize> =
        (X_CARD..=X1).filter(|x| (CAPS_Y0..=CAPS_Y1).any(|y| ink(*x, y))).collect();
    LineOne {
        temperature: bottom(runs[0].0, last.1),
        runs: runs.len(),
        run_x0,
        run_x1: last.1,
        card_x0: X_CARD,
        card_x1: X1,
        caps_x0: caps.first().copied().unwrap_or(0),
        caps_x1: caps.last().copied().unwrap_or(0),
    }
}

/// What `card_line_one` read off the frame.
///
/// A struct rather than a tuple of eight, for the reason `recents::Slot` is
/// one: eight positional numbers at a call site is how a baseline gets printed
/// as a column.
struct LineOne {
    /// The last row of ink under the temperature, which is its baseline.
    temperature: usize,
    /// How many runs of ink the row's words are in, the sky glyph aside.
    runs: usize,
    /// The first and last column of ink on the row, the sky glyph included.
    run_x0: usize,
    run_x1: usize,
    /// The card's own two edges, to say the run against.
    card_x0: usize,
    card_x1: usize,
    /// The first and last column of ink on the caps row under it.
    caps_x0: usize,
    caps_x1: usize,
}

fn home_against_stock(
    buf: &RefCell<Vec<Rgb565Pixel>>,
    w: usize,
    h: usize,
    tolerance: i64,
) -> usize {
    const TAB: &str = include_str!("../fixtures/home-bands.tab");
    const INK: u32 = 220;
    let want: Vec<(usize, usize, usize, usize)> = TAB
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            if f.next()? != "band" || f.next()? != "screen_012" {
                return None;
            }
            let n: Vec<usize> = f.filter_map(|v| v.parse().ok()).collect();
            if n.len() == 4 {
                Some((n[0], n[1], n[2], n[3]))
            } else {
                None
            }
        })
        .collect();
    assert!(!want.is_empty(), "no bands in fixtures/home-bands.tab");

    let b = buf.borrow();
    let ink = |x: usize, y: usize| -> bool {
        let px = b[y * w + x].0;
        // The renderer's own 5/6/5: take the green channel, which carries six
        // bits, and compare on the same 0 to 255 scale the fixture used.
        (((px >> 5) & 0x3f) as u32 * 255 / 63) < INK
    };
    let mut ours: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut y = 0;
    while y < h {
        let row = (0..w).filter(|x| ink(*x, y)).collect::<Vec<_>>();
        if row.is_empty() {
            y += 1;
            continue;
        }
        let y0 = y;
        let mut lo = row[0];
        let mut hi = row[row.len() - 1];
        while y < h {
            let row = (0..w).filter(|x| ink(*x, y)).collect::<Vec<_>>();
            if row.is_empty() {
                break;
            }
            lo = lo.min(row[0]);
            hi = hi.max(row[row.len() - 1]);
            y += 1;
        }
        ours.push((y0, y - 1, lo, hi));
    }

    // THE THREE BANDS WHOSE EXTENTS ARE NOT OURS TO MATCH, named here rather
    // than quietly excused: the status bar's cluster is drawn in a face that
    // is not stock's, and the navigation bar carries four items against
    // stock's five by the recorded decision in round-9e 3.5. Their ROWS are
    // still compared, and a difference in those is a real difference.
    let extents_theirs = |y0: usize| y0 < 200 || y0 > 1560;

    println!("  our Home against screen_012, tolerance {tolerance} px on the extents:");
    let mut differences = 0;
    for (i, (y0, y1, x0, x1)) in want.iter().enumerate() {
        match ours.get(i) {
            Some((oy0, oy1, ox0, ox1)) => {
                let rows_ok = oy0 == y0 && oy1 == y1;
                let dx0 = *ox0 as i64 - *x0 as i64;
                let dx1 = *ox1 as i64 - *x1 as i64;
                let theirs = extents_theirs(*y0);
                let ext_ok =
                    theirs || (dx0.abs() <= tolerance && dx1.abs() <= tolerance);
                if !rows_ok || !ext_ok {
                    differences += 1;
                }
                println!(
                    "    rows {y0}..{y1} x {x0}..{x1}   ours {oy0}..{oy1} x {ox0}..{ox1}   \
                     rows {}   extents {dx0:+} {dx1:+} {}",
                    if rows_ok { "ok" } else { "DIFFER" },
                    if theirs {
                        "not ours to match"
                    } else if ext_ok {
                        "ok"
                    } else {
                        "DIFFER"
                    }
                );
            }
            None => {
                differences += 1;
                println!("    rows {y0}..{y1} x {x0}..{x1}   ours: NO BAND AT ALL");
            }
        }
    }
    for (y0, y1, x0, x1) in ours.iter().skip(want.len()) {
        differences += 1;
        println!("    ours {y0}..{y1} x {x0}..{x1}   stock: NO BAND AT ALL");
    }
    println!("  {differences} band(s) differ from screen_012");
    differences
}

/// Compare the render's chrome pockets against stock's own, band by band.
///
/// `fixtures/reader-chrome.tab` is the measurement (its header says how it was
/// taken). What is compared is not pixels against pixels - our sans is Noto
/// Sans and stock's is a narrower humanist, so no two strings can be the same
/// width - but the BANDS: which rows carry chrome ink, and how far that ink
/// reaches across the panel. The rows are ours to match exactly, because they
/// are geometry; the extents are the face's, so they carry a tolerance and
/// every difference is printed whether it passes or not.
fn chrome_against_stock(
    buf: &RefCell<Vec<Rgb565Pixel>>,
    w: usize,
    h: usize,
    frame: &str,
    tolerance: i64,
    pocket_lid: bool,
) -> usize {
    const TAB: &str = include_str!("../fixtures/reader-chrome.tab");
    let want: Vec<(usize, usize, usize, usize)> = TAB
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            if f.next()? != "band" || f.next()? != frame {
                return None;
            }
            let n: Vec<usize> = f.filter_map(|v| v.parse().ok()).collect();
            if n.len() == 4 {
                Some((n[0], n[1], n[2], n[3]))
            } else {
                None
            }
        })
        .collect();
    assert!(!want.is_empty(), "no bands for {frame} in fixtures/reader-chrome.tab");

    // Our own bands, in the same pockets and by the same rule: a pixel darker
    // than the middle of the range is ink.
    let b = buf.borrow();
    let ink = |x: usize, y: usize| -> bool {
        let px = b[y * w + x].0;
        // The renderer's own 5/6/5: take the green channel, which carries six
        // bits, and compare on the same 0 to 255 scale the fixture used.
        (((px >> 5) & 0x3f) as u32 * 255 / 63) < 128
    };
    let mut ours: Vec<(usize, usize, usize, usize)> = Vec::new();
    // THE CHROME'S OWN POCKETS AND NOT THE BOX'S (round 56). With the bars up
    // the pocket runs from the text hairline at 1344 down, because the chrome
    // paints that whole strip in paper before it draws; with the bars away
    // there is no pocket and the page runs to its own foot at 1465, so the
    // window has to start there or the probe page's pattern reads as a band.
    let g = geom::Geom::new(w, h);
    let foot = if pocket_lid { g.foot_pocket().y } else { g.body().bottom() };
    for (a, z) in [(0usize, g.body().y), (foot, h)] {
        let mut y = a;
        while y < z {
            let row = (0..w).filter(|x| ink(*x, y)).collect::<Vec<_>>();
            if row.is_empty() {
                y += 1;
                continue;
            }
            let y0 = y;
            let mut lo = row[0];
            let mut hi = row[row.len() - 1];
            while y < z {
                let row = (0..w).filter(|x| ink(*x, y)).collect::<Vec<_>>();
                if row.is_empty() {
                    break;
                }
                lo = lo.min(row[0]);
                hi = hi.max(row[row.len() - 1]);
                y += 1;
            }
            ours.push((y0, y - 1, lo, hi));
        }
    }

    println!("  our chrome bands against {frame}, tolerance {tolerance} px on the extents:");
    let mut differences = 0;
    for (i, (y0, y1, x0, x1)) in want.iter().enumerate() {
        match ours.get(i) {
            Some((oy0, oy1, ox0, ox1)) => {
                let rows_ok = oy0 == y0 && oy1 == y1;
                let dx0 = *ox0 as i64 - *x0 as i64;
                let dx1 = *ox1 as i64 - *x1 as i64;
                let ext_ok = dx0.abs() <= tolerance && dx1.abs() <= tolerance;
                if !rows_ok || !ext_ok {
                    differences += 1;
                }
                println!(
                    "    rows {y0}..{y1} x {x0}..{x1}   ours {oy0}..{oy1} x {ox0}..{ox1}   \
                     rows {}   extents {dx0:+} {dx1:+} {}",
                    if rows_ok { "ok" } else { "DIFFER" },
                    if ext_ok { "ok" } else { "DIFFER" }
                );
            }
            None => {
                differences += 1;
                println!("    rows {y0}..{y1} x {x0}..{x1}   ours: NO BAND AT ALL");
            }
        }
    }
    for (y0, y1, x0, x1) in ours.iter().skip(want.len()) {
        differences += 1;
        println!("    ours {y0}..{y1} x {x0}..{x1}   stock: NO BAND AT ALL");
    }
    println!("  {differences} band(s) differ from {frame}");
    differences
}

/// The Aa panel and the Advanced sheet against their own frames, band by band.
///
/// `chrome_against_stock` reads the chrome POCKETS - rows 0 to 255 and from
/// the text block's hairline down - which is where every band round 4 drew
/// lives. Neither of round 5's surfaces is in a pocket: the panel is a
/// full-width band from y 159 to its own hairline at 720 and the sheet is a
/// dialog inset 25 px on all four sides. So this is the same measurement over
/// a different window, reading the `panel` lines of the same fixture.
fn panel_against_stock(
    buf: &RefCell<Vec<Rgb565Pixel>>,
    w: usize,
    h: usize,
    frame: &str,
    window: (usize, usize, usize, usize),
    tolerance: i64,
    row_tolerance: i64,
) -> usize {
    const TAB: &str = include_str!("../fixtures/reader-chrome.tab");
    let want: Vec<(usize, usize, usize, usize)> = TAB
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            if f.next()? != "panel" || f.next()? != frame {
                return None;
            }
            let n: Vec<usize> = f.filter_map(|v| v.parse().ok()).collect();
            if n.len() == 4 {
                Some((n[0], n[1], n[2], n[3]))
            } else {
                None
            }
        })
        .collect();
    assert!(!want.is_empty(), "no panel bands for {frame} in fixtures/reader-chrome.tab");

    let b = buf.borrow();
    let ink = |x: usize, y: usize| -> bool {
        let px = b[y * w + x].0;
        (((px >> 5) & 0x3f) as u32 * 255 / 63) < 128
    };
    let (y0, y1, x0, x1) = window;
    let mut ours: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut y = y0;
    while y <= y1.min(h - 1) {
        let row: Vec<usize> = (x0..=x1.min(w - 1)).filter(|x| ink(*x, y)).collect();
        if row.is_empty() {
            y += 1;
            continue;
        }
        let top = y;
        let mut lo = row[0];
        let mut hi = row[row.len() - 1];
        while y <= y1.min(h - 1) {
            let row: Vec<usize> = (x0..=x1.min(w - 1)).filter(|x| ink(*x, y)).collect();
            if row.is_empty() {
                break;
            }
            lo = lo.min(row[0]);
            hi = hi.max(row[row.len() - 1]);
            y += 1;
        }
        ours.push((top, y - 1, lo, hi));
    }

    println!(
        "  our own bands against {frame}, tolerance {row_tolerance} px on the rows and \
         {tolerance} px on the extents:"
    );
    let mut differences = 0;
    for (i, (a0, a1, ax0, ax1)) in want.iter().enumerate() {
        match ours.get(i) {
            Some((o0, o1, ox0, ox1)) => {
                let rows_ok = (*o0 as i64 - *a0 as i64).abs() <= row_tolerance
                    && (*o1 as i64 - *a1 as i64).abs() <= row_tolerance;
                let dx0 = *ox0 as i64 - *ax0 as i64;
                let dx1 = *ox1 as i64 - *ax1 as i64;
                let ext_ok = dx0.abs() <= tolerance && dx1.abs() <= tolerance;
                if !rows_ok || !ext_ok {
                    differences += 1;
                }
                println!(
                    "    rows {a0}..{a1} x {ax0}..{ax1}   ours {o0}..{o1} x {ox0}..{ox1}   \
                     rows {}   extents {dx0:+} {dx1:+} {}",
                    if rows_ok { "ok" } else { "DIFFER" },
                    if ext_ok { "ok" } else { "DIFFER" }
                );
            }
            None => {
                differences += 1;
                println!("    rows {a0}..{a1} x {ax0}..{ax1}   ours: NO BAND AT ALL");
            }
        }
    }
    for (o0, o1, ox0, ox1) in ours.iter().skip(want.len()) {
        differences += 1;
        println!("    ours {o0}..{o1} x {ox0}..{ox1}   stock: NO BAND AT ALL");
    }
    println!("  {differences} band(s) differ from {frame}");
    differences
}

/// Where one band's ink starts and stops across the panel, printed.
///
/// Round 57, item 10: the two bands are the only page type with no book in it,
/// and the one thing a shot cannot say by itself is whether a name that is too
/// long for the band was cut, wrapped or drawn over the fraction. This walks
/// the band's own cap rows and prints the ink's extent, so a long name and a
/// short one can be compared as numbers.
fn band_ink(buf: &RefCell<Vec<Rgb565Pixel>>, w: usize, what: &str, top: usize, rows: usize) {
    let b = buf.borrow();
    let mut left = usize::MAX;
    let mut right = 0usize;
    for y in top..top + rows {
        for x in 0..w {
            if grey::from_rgb565(b[y * w + x].0) <= 127 {
                if x < left {
                    left = x;
                }
                if x > right {
                    right = x;
                }
            }
        }
    }
    if left == usize::MAX {
        println!("    {what}: no ink in rows {top}..{}", top + rows - 1);
    } else {
        println!(
            "    {what}: rows {top}..{} x {left}..{right} ({} px of a {w} px panel)",
            top + rows - 1,
            right - left + 1
        );
    }
}

/// The six states of the reading view, and the two measurements over them.
fn shoot_reader(window: &Rc<MinimalSoftwareWindow>, dir: &str) {
    println!();
    println!("the reading view (reader round 4). The PAGE in every shot below is a");
    println!("pattern and not a book: this binary has no engine in it. See probe_page.");

    let win = match readerui::ReaderWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the reading view would not build: {e:?}");
            return;
        }
    };

    // Portrait first.
    let (w, h) = (W, H);
    window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); w * h]);
    let page = probe_page(w, h);
    let mut pages = view::Pages::new(w, h);
    match pages.image(&page) {
        Ok(image) => win.set_page(image),
        Err(e) => eprintln!("the probe page would not go into an image: {e}"),
    }

    let mut v = reader_at_109(w, h);

    // 1. the bars away, which is what a book opens to.
    v.conf.bars = false;
    shoot_one(window, &win, &buf, &v, dir, "reader-bars-hidden");
    page_on_glass(&buf, &page, w, h, "the page with the bars away", false);
    println!("  the two bands and the book's bar, against fb-114418:");
    let hidden_differences = chrome_against_stock(&buf, w, h, "fb-114418", 30, false);

    // 2. the bars up, which is the round's own frame.
    v.conf.bars = true;
    shoot_one(window, &win, &buf, &v, dir, "reader-bars-shown");
    page_on_glass(&buf, &page, w, h, "the page with the bars up", true);
    let resting_differences = chrome_against_stock(&buf, w, h, "fb-114501", 30, true);
    println!("  and against screen_006, whose ellipsis is caught pressed:");
    let pressed_differences = chrome_against_stock(&buf, w, h, "screen_006", 30, true);

    // 3. the cover page: a header with the cover's own fraction, a footer with
    //    no fraction at all, and a track with no fill (fb-120134).
    let mut cover = reader_at_109(w, h);
    cover.at.chapter = "Cover".to_string();
    cover.at.page = 1;
    cover.at.pages = 2;
    cover.at.chapter_page = 1;
    cover.at.chapter_pages = 2;
    cover.at.cover = true;
    cover.conf.bars = false;
    shoot_one(window, &win, &buf, &cover, dir, "reader-cover");

    // 4. the rotate menu, on the choice fb-120911 has open.
    v.panel = view::Panel::Rotate;
    shoot_one(window, &win, &buf, &v, dir, "reader-rotate");

    // 5. the brightness panel, which is the shell's controls at stock's own
    //    measured box (fb-120519). This device has one reading light, so the
    //    warmth track is the sentence rather than a control.
    v.panel = view::Panel::Light;
    v.brightness = 0.0;
    v.warmth_available = false;
    shoot_one(window, &win, &buf, &v, dir, "reader-light");

    // 6. the one-line sheet the three inert controls drop. Drawn rather than
    //    greyed out, which is this project's whole answer to a control with no
    //    backend behind it yet.
    v.panel = view::Panel::NotYet(geom::Icon::Aa);
    shoot_one(window, &win, &buf, &v, dir, "reader-not-yet");

    // 7. and a scrub in progress: the thumb under the finger, the progress
    //    line following it, `Back to page 109` and the dot at the origin.
    v.panel = view::Panel::None;
    v.drag = Some(83);
    v.origin = Some(109);
    shoot_one(window, &win, &buf, &v, dir, "reader-scrub");

    // 9 to 12. Reader round 5: the Aa panel, its font list, and the Advanced
    //    sheet before and after a change. The two panes here are crops of the
    //    PROBE page rather than of a book, for this harness's own reason: it
    //    has no engine in it. What they demonstrate is the composition, and
    //    the reader's own `retypeset` is what fills them on the device.
    let mut aa = reader_at_109(w, h);
    aa.conf.bars = true;
    // THE SIX THE IMAGE CARRIES, out of the reader's own table rather than
    // typed here: reader round 10 put six reading faces on the image, one
    // directory per family, and the Aa panel lists them in stock's own order.
    // A harness that typed a face list would be showing the owner a list the
    // device does not have, which is this file's oldest rule.
    aa.faces = fonts::READING.iter().map(|f| f.to_string()).collect();
    aa.fallback = fonts::pick(&["Gelasio-Regular.ttf"]).unwrap_or_default().to_string();
    aa.panel = view::Panel::Aa;
    shoot_one(window, &win, &buf, &aa, dir, "reader-aa");
    println!("  the Aa panel, against fb-120401 and therefore against screen_007:");
    // THE ROWS EXACTLY, and it is not a courtesy: every band on this panel is
    // geometry rather than type - a box, three thumbs, three cells and a
    // hairline - so there is nothing here for a different face to move.
    let aa_differences =
        panel_against_stock(&buf, w, h, "fb-120401", (159, 720, 0, w - 1), 30, 0);

    // The panel with every control moved, which is the state the override
    // policy is about: a book that has been given its own typography.
    let mut moved = aa.clone();
    moved.book_type.set_step(typography::Control::Size, 15);
    moved.book_type.set_step(typography::Control::Spacing, 14);
    moved.book_type.set_step(typography::Control::Margins, 6);
    moved.book_type.justify = Some(typography::Justify::Full);
    moved.book_type.face = Some(typography::Face::Named("Noto Sans".to_string()));
    shoot_one(window, &win, &buf, &moved, dir, "reader-aa-touched");

    // The font list, hanging off the dropdown with the current face ticked.
    let mut list = aa.clone();
    list.panel = view::Panel::FaceList;
    shoot_one(window, &win, &buf, &list, dir, "reader-font-list");

    // ROUND 56: the Margins sheet, and the two boxes it chooses between.
    //
    // The sheet first, with the rows it names composed by view.rs out of the
    // same table the engine is handed. Then the page itself in each of the
    // other three boxes, so a bench can see what the choice and the two bands
    // actually do rather than read that they do something.
    let mut vert = aa.clone();
    vert.panel = view::Panel::Margins;
    shoot_one(window, &win, &buf, &vert, dir, "reader-margins-sheet");
    let mut compact = vert.clone();
    compact.book_type.vertical = Some(geom::Vertical::Compact);
    shoot_one(window, &win, &buf, &compact, dir, "reader-margins-compact");
    {
        let g = geom::Geom::new(w, h);
        for (name, state, vertical) in [
            ("reader-box-compact", geom::Bands::default(), geom::Vertical::Compact),
            (
                "reader-box-no-footer",
                geom::Bands { header: true, footer: false },
                geom::Vertical::Kobo,
            ),
            (
                "reader-box-no-bands",
                geom::Bands { header: false, footer: false },
                geom::Vertical::Compact,
            ),
        ] {
            let box_page = probe_page_in(w, h, state, vertical);
            let mut box_pages = view::Pages::new(w, h);
            match box_pages.image(&box_page) {
                Ok(image) => win.set_page(image),
                Err(e) => eprintln!("the probe page would not go into an image: {e}"),
            }
            let mut box_view = reader_at_109(w, h);
            box_view.conf.bars = false;
            box_view.conf.header =
                if state.header { bands::Value::Pages } else { bands::Value::Off };
            box_view.conf.footer =
                if state.footer { bands::Value::Pages } else { bands::Value::Off };
            box_view.book_type.vertical = Some(vertical);
            shoot_one(window, &win, &buf, &box_view, dir, name);
            println!(
                "    {name}: rows {} to {}",
                g.box_head(state, vertical),
                g.box_foot(state, vertical)
            );
        }
        // And the page image goes back to the shipping box, because every shot
        // after this one is of that page.
        match pages.image(&page) {
            Ok(image) => win.set_page(image),
            Err(e) => eprintln!("the probe page would not go into an image: {e}"),
        }
    }

    // ROUND 57, item 10 of the page types: the two bands, both ways.
    //
    // THE ADOBE PAGE NUMBERS SETTING, which until this round nothing in the
    // harness drew. `view::publish` composes both bands out of
    // `View::adobe_where`, so a page list and a ticked box are all it takes,
    // and what changes is the FRACTION and nothing else: the same page becomes
    // the entry of the printed edition it falls inside, out of a list whose
    // labels can be `iii` as easily as `12`.
    {
        let mut adobe = reader_at_109(w, h);
        adobe.conf.bars = false;
        adobe.conf.adobe_pages = true;
        // The printed edition's own boundaries, at the shape a real NCX
        // pageList has: a label and the page it begins on. Four entries, and
        // page 109 falls inside the third.
        adobe.page_list = vec![
            ("i".to_string(), 1),
            ("ii".to_string(), 2),
            ("1".to_string(), 40),
            ("2".to_string(), 300),
        ];
        let counted = adobe.adobe_where();
        println!(
            "  Adobe page numbers on: the footer reads {:?} rather than {:?}",
            bands::footer(adobe.conf.footer, &counted, &adobe.speed()),
            bands::footer(adobe.conf.footer, &adobe.shown_where(), &adobe.speed()),
        );
        shoot_one(window, &win, &buf, &adobe, dir, "reader-band-adobe");
        // And with the box ticked on a book that has no list, which is the
        // case the settings row refuses rather than the case it answers: the
        // bands are exactly what they were.
        let mut none = adobe.clone();
        none.page_list = Vec::new();
        assert_eq!(
            bands::footer(none.conf.footer, &none.adobe_where(), &none.speed()),
            bands::footer(none.conf.footer, &none.shown_where(), &none.speed()),
            "a book with no page list must not move when the box is ticked"
        );
    }

    // THE CHAPTER NAME, LONGER THAN THE BAND. Stock's own captures all carry a
    // short one (`CHAPTER 10`, `COVER`), so what stock does with a long one is
    // a capture this round asks for; what OURS does is drawn here so the two
    // can be put side by side. The band's text carries `overflow: elide` in
    // `ui/reader.slint`, so the name is cut and given the ellipsis rather than
    // wrapped onto a second row or pushed under the fraction.
    {
        let mut long = reader_at_109(w, h);
        long.conf.bars = false;
        long.at.chapter =
            "Chapter Ten: The Tearoom, the Television Sets and the Crabmeat Skewers".to_string();
        long.at.title =
            "Regime Change: The Second Trump Administration and the Remaking of Washington"
                .to_string();
        println!(
            "  a long chapter name and a long title, before the band elides them:\n    {:?}\n    {:?}",
            bands::header(long.conf.header, &long.at, &long.speed()),
            bands::footer(long.conf.footer, &long.at, &long.speed()),
        );
        shoot_one(window, &win, &buf, &long, dir, "reader-band-long-chapter");
        band_ink(&buf, w, "the header", geom::HEADER_CAP_TOP, geom::HEADER_CAP_H);
        band_ink(
            &buf,
            w,
            "the footer",
            h - geom::FOOTER_CAP_FROM_BOTTOM,
            geom::HEADER_CAP_H,
        );

        // And one that CANNOT fit, so the elision itself is on record. No book
        // on the card has a chapter name anywhere near this: the band is 1264
        // px at 29 px of sans, which is about ninety characters, and the one
        // above already fills 1249 of them.
        let mut cut = long.clone();
        cut.at.chapter = "Chapter Ten: The Tearoom, the Television Sets, the Crabmeat Skewers \
                          and Everything Else That Was Said in the Room That Afternoon"
            .to_string();
        shoot_one(window, &win, &buf, &cut, dir, "reader-band-elided");
        band_ink(&buf, w, "the elided header", geom::HEADER_CAP_TOP, geom::HEADER_CAP_H);
    }

    // The Advanced sheet, before and after a change, with the panes filled
    // from the probe page.
    let mut adv = aa.clone();
    adv.panel = view::Panel::Advanced;
    let panes = view::Panes::new(geom::Geom::new(w, h).adv_pane(0).w, geom::Geom::new(w, h).adv_pane(0).h);
    win.set_before_pane(panes.crop(&page, w, h));
    win.set_after_pane(panes.crop(&page, w, h));
    shoot_one(window, &win, &buf, &adv, dir, "reader-advanced");
    println!("  the Advanced sheet, against fb-120449:");
    // THREE PIXELS ON THE ROWS HERE, and that is the difference between the
    // two surfaces. Five of this sheet's ten bands are a line of type in a
    // face that is not stock's - the title, the heading, the caps, the
    // sentence and the two buttons - so their first and last inked rows are
    // the face's own ascender and descender rather than a rule we placed. The
    // five that ARE geometry come out exact anyway.
    let adv_differences =
        panel_against_stock(&buf, w, h, "fb-120449", (26, 1653, 26, 1237), 30, 3);

    adv.draft.set_step(typography::Control::Size, 16);
    adv.draft.set_step(typography::Control::Weight, 7);
    shoot_one(window, &win, &buf, &adv, dir, "reader-advanced-changed");

    // Reader round 10c: the sheet with its OWN font list down, over the
    // sliders and the two buttons and clipped to the sheet. The row it ticks
    // is the DRAFT's face, which is what Apply commits, so the tick is on the
    // face this draft has chosen rather than on the book's own.
    let mut adv_list = adv.clone();
    adv_list.draft.face = Some(typography::Face::Named("Zilla Slab".to_string()));
    adv_list.panel = view::Panel::AdvancedFaceList;
    shoot_one(window, &win, &buf, &adv_list, dir, "reader-advanced-face-list");

    // 13 to 20. Reader round 6: the three sheets and the dictionary panel.
    //
    // Every row in them is composed by the code the device runs: the table of
    // contents is `view::toc_rows` over a real `sheets::TocItem` list, the
    // annotations are `notes::arrange` over records the fixture file's own
    // format holds, the results are `sheets::snippet`'s output, and the
    // dictionary's lines are `sheets::lines` over a real `dict::Definition`.
    // A harness that typed rows into a property would be shooting a design.
    let mut sheet = reader_at_109(w, h);
    sheet.conf.bars = true;
    sheet.toc = toc_of_regime_change();
    sheet.sheet = sheets::Sheet::Toc;
    shoot_one(window, &win, &buf, &sheet, dir, "reader-toc");
    println!("  the table of contents, against fb-114721:");
    // FOUR PIXELS ON THE ROWS. Four of this sheet's six bands are a line of
    // type in a face that is not stock's - the title, the two tabs, the first
    // entry and the whole list - so their first and last inked rows are the
    // face's own ascender and descender rather than a rule we placed. The two
    // that are geometry, the tab underline with its rule and the down
    // chevron, come out exact.
    let toc_differences =
        panel_against_stock(&buf, w, h, "fb-114721", (26, 1653, 26, 1237), 30, 4);

    // Page two of the same list, which is where `fb-114619` has the current
    // chapter and both chevrons in ink.
    let mut two = sheet.clone();
    two.toc_page = 1;
    shoot_one(window, &win, &buf, &two, dir, "reader-toc-page-two");

    // Runtime metadata, deliberately in Rust rather than a .slint literal:
    // the reader root must declare its own typography coverage. Page two
    // includes the current entry, so this records regular and bold serif.
    let mut typography = two.clone();
    typography.at.title = "Editor’s — ‘Note’ “Title”…".to_string();
    typography.at.chapter = typography.at.title.clone();
    for entry in &mut typography.toc {
        entry.title = "Editor’s — ‘Note’ “Title”…".to_string();
    }
    shoot_one(window, &win, &buf, &typography, dir, "reader-toc-typography");

    // A book with no table of contents at all, which is the one line the
    // sheet says instead.
    let mut none = sheet.clone();
    none.toc = Vec::new();
    shoot_one(window, &win, &buf, &none, dir, "reader-toc-empty");

    // The Annotations tab, empty, which is what every book starts as.
    let mut annot = sheet.clone();
    annot.sheet = sheets::Sheet::Annot;
    shoot_one(window, &win, &buf, &annot, dir, "reader-annotations-empty");

    // And with content: the note `fb-115829` carries, in the chapter it is
    // in, read out of the fixture file round 7 will write.
    annot.notes = annotations_of_regime_change();
    annot.now = ANNOT_NOW;
    shoot_one(window, &win, &buf, &annot, dir, "reader-annotations");
    println!("  the Annotations tab, against fb-115829:");
    let annot_differences =
        panel_against_stock(&buf, w, h, "fb-115829", (26, 1653, 26, 1237), 30, 4);

    // The Filter menu down over it (IMG_2496).
    let mut menu = annot.clone();
    menu.menu = view::Menu::Filter;
    shoot_one(window, &win, &buf, &menu, dir, "reader-annotations-filter");

    // The Search sheet, re-opened with one remembered search and the board up,
    // which is `fb-115552`.
    let mut search = sheet.clone();
    search.sheet = sheets::Sheet::Search;
    search.search.recent = vec!["allure".to_string()];
    search.keys = keyboard::Keyboard::new("Go").caps();
    search.keyboard_top = keyboard::Keyboard::new("Go").top().max(0) as usize;
    shoot_one(window, &win, &buf, &search, dir, "reader-search");
    println!("  the Search sheet, against fb-115552:");
    let search_differences =
        panel_against_stock(&buf, w, h, "fb-115552", (26, 1038, 26, 1237), 30, 4);

    // The same sheet mid-search, which is `fb-115140`'s own sentence.
    let mut running = search.clone();
    running.search.text = "allure".to_string();
    running.search.running = true;
    shoot_one(window, &win, &buf, &running, dir, "reader-search-running");

    // And the results, which are DESIGNED and not measured: stock's own were
    // never captured. See docs/reader/round-6-sheets.md.
    let mut results = search.clone();
    results.search.text = "allure".to_string();
    results.search.ran = true;
    results.search.results = matches_of_allure();
    shoot_one(window, &win, &buf, &results, dir, "reader-search-results");

    // The dictionary panel, under the word it was opened for.
    let mut look = reader_at_109(w, h);
    look.conf.bars = false;
    look.dict = Some(view::Lookup { raw_lines: None, width: 0,
        answers: vec![view::Entry {
            dictionary: "libra2-linux dictionary".to_string(),
            headword: "allure".to_string(),
            lines: sheets::lines(&allure()),
        }],
        page: 0,
    });
    shoot_one(window, &win, &buf, &look, dir, "reader-dictionary");
    println!("  the dictionary panel, against fb-114806, over its own interior:");
    let dict_differences =
        panel_against_stock(&buf, w, h, "fb-114806", (1003, 1647, 32, 1231), 30, 4);

    // ROUND 54: the same panel with a SECOND dictionary's answer behind it,
    // showing the page the chevrons reach. The row stock puts its language
    // chooser in names the dictionary this page came from, which is the one
    // visible difference and the whole of what the round changed here.
    let mut second = reader_at_109(w, h);
    second.conf.bars = false;
    second.dict = Some(view::Lookup { raw_lines: None, width: 0,
        answers: vec![
            view::Entry {
                dictionary: "Bench pocket dictionary".to_string(),
                headword: "allure".to_string(),
                lines: sheets::lines(&allure()),
            },
            view::Entry {
                dictionary: "libra2-linux dictionary".to_string(),
                headword: "allure".to_string(),
                lines: sheets::lines(&allure()),
            },
        ],
        page: sheets::pages(sheets::lines(&allure()).len(), geom::Geom::new(w, h).dict_lines()),
    });
    shoot_one(window, &win, &buf, &second, dir, "reader-dictionary-second");

    // 13 to 20. Reader round 7: the selection, the two menus over it, the
    //    submenu, the wash a highlight leaves, the confirmation, the note
    //    editor, the bookmark's fold and the scrub preview's card.
    //
    // THE MARKS ARE PIXELS OF THE PAGE, so every shot below goes through
    // `Pages::image_marked` with the ops `view::page_ops` built out of the
    // view. What that means for this harness is that the wash and the
    // reversed block in these shots are painted by the code the device runs,
    // over the probe pattern rather than over a book.
    //
    // WHERE THE RECTANGLES COME FROM. On the device the engine gives them
    // (`cre_select`); there is no engine in this binary, so the three below
    // are the ones measured off `fb-114806` and `fb-115458` themselves. That
    // is content belonging to the reader rather than to the image, which is
    // the distinction at the head of this file: what a reader selected is
    // theirs, and the harness stands in for it.
    let word_rect = geom::Rect { x: 620, y: 812, w: 210, h: 96 };
    let three_lines = vec![
        geom::Rect { x: 619, y: 812, w: 550, h: 96 },
        geom::Rect { x: 96, y: 952, w: 1073, h: 96 },
        geom::Rect { x: 96, y: 1092, w: 694, h: 96 },
    ];
    let word_mark = select::Mark {
        start: "/body/DocFragment[11]/body/p[17]/text()[1].104".to_string(),
        end: "/body/DocFragment[11]/body/p[17]/text()[1].110".to_string(),
        text: "allure".to_string(),
        rects: vec![word_rect],
        anchor: 724,
        of: None,
    };

    // 13. a word pressed: the reversed block, the two handles, the popup with
    //     its notch, and the dictionary panel under it, which is the whole of
    //     `fb-114806` in one frame.
    let mut sel = reader_at_109(w, h);
    sel.conf.bars = false;
    sel.mark = Some(word_mark.clone());
    sel.popup = select::Popup::Selection;
    sel.dict = Some(view::Lookup { raw_lines: None, width: 0,
        answers: vec![view::Entry {
            dictionary: "libra2-linux dictionary".to_string(),
            headword: "allure".to_string(),
            lines: sheets::lines(&allure()),
        }],
        page: 0,
    });
    shoot_marked(window, &win, &buf, &mut pages, &page, &sel, dir, "reader-selection");
    println!("  the selection's popup, against fb-114806, over the box's own interior:");
    let popup_differences =
        panel_against_stock(&buf, w, h, "fb-114806-popup", (448, 721, 604, 844), 30, 4);

    // 14. the Search submenu over the same word (fb-115015).
    let mut sub = sel.clone();
    sub.popup = select::Popup::Search;
    shoot_marked(window, &win, &buf, &mut pages, &page, &sub, dir, "reader-search-menu");

    // 15. and the sentence the two web rows put up, which is ours: this
    //     device has no browser, so the row says so rather than being greyed.
    let mut said = sel.clone();
    said.popup = select::Popup::NoBrowser(select::Web::TheWeb);
    shoot_marked(window, &win, &buf, &mut pages, &page, &said, dir, "reader-no-browser");

    // 16. a highlight made over three lines, with no menu on it: the wash and
    //     nothing else, which is `fb-115458` with its popup taken away.
    let made = notes::Annotation {
        kind: notes::Kind::Highlight,
        start: word_mark.start.clone(),
        end: "/body/DocFragment[11]/body/p[17]/text()[1].180".to_string(),
        created: 1_788_000_000,
        passage: "allure of tariffs as a trade barrier, a source of revenue and, above"
            .to_string(),
        note: String::new(),
        page: 109,
        chapter: "Chapter 10".to_string(),
    };
    let mut high = reader_at_109(w, h);
    high.conf.bars = false;
    high.notes = vec![made.clone()];
    high.page_marks = vec![(0, three_lines.clone())];
    shoot_marked(window, &win, &buf, &mut pages, &page, &high, dir, "reader-highlight");

    // 17. the same highlight with a note on it, tapped: the wash stays, the
    //     handles come back and the second menu is up (fb-115401, fb-115458).
    let mut noted = high.clone();
    noted.notes[0].note = "I love this".to_string();
    noted.mark = Some(select::Mark {
        start: made.start.clone(),
        end: made.end.clone(),
        text: made.passage.clone(),
        rects: three_lines.clone(),
        anchor: 704,
        of: Some(0),
    });
    noted.popup = select::Popup::Noted;
    shoot_marked(window, &win, &buf, &mut pages, &page, &noted, dir, "reader-highlight-menu");

    // 18. and the confirmation over it (fb-115924).
    let mut ask = noted.clone();
    ask.popup = select::Popup::None;
    ask.ask = Some((select::Ask::Annotation, 0));
    if let Some(mark) = &mut ask.mark {
        mark.anchor = 412;
    }
    shoot_marked(window, &win, &buf, &mut pages, &page, &ask, dir, "reader-delete");
    // A WIDER TOLERANCE HERE, and it is the face rather than the geometry: this
    // is the only box in the round whose text is a SENTENCE rather than a
    // label, and Noto Sans wraps it at a different word from stock's narrower
    // humanist and leads it four pixels looser. The rows of the heading, the X
    // and the buttons are still held to four.
    println!("  the confirmation, against fb-115924, over the box's own interior:");
    let ask_differences =
        panel_against_stock(&buf, w, h, "fb-115924", (629, 1051, 193, 1070), 90, 12);

    // 19. the note editor with the board up (fb-115301).
    let mut note = reader_at_109(w, h);
    note.conf.bars = false;
    let mut board = keyboard::Keyboard::new(select::NOTE_COMMIT);
    note.keys = board.caps();
    note.keyboard_top = board.top().max(0) as usize;
    note.editor = Some(select::Editor {
        text: String::new(),
        passage: "allure".to_string(),
        of: None,
    });
    shoot_marked(window, &win, &buf, &mut pages, &page, &note, dir, "reader-note");
    // 60 px on the extents rather than 30, for the heading: `Add note` at the
    // head size is 216 px of Noto Serif against stock's 176 of a narrower one,
    // and every band that is a line of type in this round carries the same
    // difference. The rows are geometry and are still held to four.
    println!("  the note editor, against fb-115301, over the dialog's interior:");
    let note_differences =
        panel_against_stock(&buf, w, h, "fb-115301", (26, 1038, 26, 1237), 60, 4);

    // 20. a bookmarked page, which is the fold in the corner and nothing else
    //     (fb-121206, re-decoded at the landscape stride).
    let mut marked = reader_at_109(w, h);
    marked.conf.bars = false;
    marked.notes = vec![notes::Annotation {
        kind: notes::Kind::Bookmark,
        start: "/body/DocFragment[11]/body/p[1]".to_string(),
        end: "/body/DocFragment[11]/body/p[1]".to_string(),
        created: 1_788_000_000,
        passage: String::new(),
        note: String::new(),
        page: 109,
        chapter: "Chapter 10".to_string(),
    }];
    marked.bookmarked = true;
    shoot_marked(window, &win, &buf, &mut pages, &page, &marked, dir, "reader-bookmark");

    // 21. the scrub preview: the card of the destination page with a chevron
    //     tab each side (fb-120048). The card's own image is the probe page
    //     scaled by the code the device scales with.
    let mut scrub = reader_at_109(w, h);
    scrub.conf.bars = true;
    scrub.drag = Some(90);
    scrub.origin = Some(83);
    scrub.card = Some(90);
    let card = view::Card::new(&geom::Geom::new(w, h));
    win.set_card_page(card.scale(&page, w, h));
    // Through `shoot_marked` like the rest of the round, and it matters here
    // for one reason: the shot before this one folded the corner of the page,
    // and a shot that did not set the image again would carry that fold.
    shoot_marked(window, &win, &buf, &mut pages, &page, &scrub, dir, "reader-scrub-card");
    println!("  the left chevron tab, against fb-120048, clear of the body's own margin:");
    let card_differences =
        panel_against_stock(&buf, w, h, "fb-120048", (400, 1100, 0, 95), 30, 4);

    // 21b. THE SAME CARD, OPENED FROM AN END BUTTON (round 36).
    //
    // Stock opens the scrub card from the `|<` and `>|` glyphs at the ends of
    // the slider and steps ONE page a tap (fb-114501 for the glyphs at rest,
    // fb-120020 and fb-120048 for the card). Ours jumped to page one or to the
    // end of the book, because the two glyphs were part of the track and a tap
    // on either released the slider there.
    //
    // This is the state one press of `>|` leaves: the card open on page 110
    // with the reader still on 109, no dot on the track and no `Back to page
    // N` yet, because nothing has been committed. The tabs beside it step it
    // again, and touching the card or the page under it is what takes the
    // reader there.
    let mut ended = reader_at_109(w, h);
    ended.conf.bars = true;
    ended.drag = Some(110);
    ended.card = Some(110);
    win.set_card_page(card.scale(&page, w, h));
    shoot_marked(window, &win, &buf, &mut pages, &page, &ended, dir, "reader-scrub-from-end");
    println!("  the same card, opened from the slider's `>|` end, against fb-120048:");
    let _ = panel_against_stock(&buf, w, h, "fb-120048", (400, 1100, 0, 95), 30, 4);

    // --- reader round 8 ------------------------------------------------------

    // 22. Reading settings, page 1 of 2, against fb-120604.
    let mut set = reader_at_109(w, h);
    set.conf.bars = true;
    set.settings = true;
    set.set_page = 0;
    shoot_marked(window, &win, &buf, &mut pages, &page, &set, dir, "reader-settings-1");
    // A WIDER TOLERANCE ON THE ROWS HERE, 12 rather than 4, and it is the face
    // rather than the geometry: two of this page's bands are a RUNNING
    // SENTENCE rather than a label, and this round set both of them at 31 px
    // where the frame measures 34, for round 5's own reason - Noto Serif needs
    // a tenth more width for the same words and at 34 each of them runs to
    // three lines. The rules, the bands, the drawing and the two-cell control
    // are geometry and come out exact anyway.
    println!("  Reading settings page 1, against fb-120604, over the dialog's interior:");
    let set1_differences =
        panel_against_stock(&buf, w, h, "fb-120604", (26, 1653, 26, 1180), 30, 12);

    // 23. page 2 of 2, against fb-120625: the four tap-zone drawings and the
    //     two boxes stock ships unticked.
    let mut set2 = set.clone();
    set2.set_page = 1;
    shoot_marked(window, &win, &buf, &mut pages, &page, &set2, dir, "reader-settings-2");
    println!("  Reading settings page 2, against fb-120625, over the dialog's interior:");
    let set2_differences =
        panel_against_stock(&buf, w, h, "fb-120625", (26, 1653, 26, 1180), 30, 12);

    // 24. the Footer chooser's own menu, against fb-120817, which is the one
    //     menu in the survey that was photographed open.
    let mut menu = set.clone();
    menu.set_menu = Some(settings::Row::Footer);
    shoot_marked(window, &win, &buf, &mut pages, &page, &menu, dir, "reader-settings-menu");
    println!("  the Footer menu, against fb-120817, over the box's own interior:");
    let menu_differences =
        panel_against_stock(&buf, w, h, "fb-120817", (438, 814, 719, 1223), 30, 4);

    // 24b. ROUND 54: the Dictionaries page, twice - a shelf with three
    //      dictionaries on it and a device with none.
    //
    // NOTHING IN THE SURVEY DRAWS THIS PAGE, so there is no `panel_against_
    // stock` under it. What the shot is for is the two things a reviewer can
    // see and a test cannot: that a row's name, its language pair and its
    // switch sit on one line without colliding, and that the sentence on an
    // empty page wraps inside the column.
    let mut dicts = set.clone();
    dicts.set_page = settings::DICT_PAGE;
    dicts.dicts = [
        ("wordnet", "libra2-linux dictionary", "English", true),
        ("stardict-german-english", "Bench pocket dictionary", "German to English", true),
        ("concise", "A dictionary that names no languages", "", false),
    ]
    .iter()
    .map(|(folder, name, languages, enabled)| view::Shelved {
        folder: (*folder).to_string(),
        name: (*name).to_string(),
        languages: (*languages).to_string(),
        enabled: *enabled,
    })
    .collect();
    shoot_marked(window, &win, &buf, &mut pages, &page, &dicts, dir, "reader-dictionaries");

    let mut nodicts = dicts.clone();
    nodicts.dicts = Vec::new();
    shoot_marked(window, &win, &buf, &mut pages, &page, &nodicts, dir, "reader-dictionaries-none");

    // 25. page 2 with Dark Mode ticked and the fourth arrangement chosen,
    //     which is what the two picture rows look like when they are moved.
    let mut set2d = set2.clone();
    set2d.conf.dark = true;
    set2d.conf.adobe_pages = true;
    set2d.conf.layout = zones::Layout::Stacked;
    set2d.page_list = vec![("i".to_string(), 1), ("ii".to_string(), 3)];
    shoot_marked(window, &win, &buf, &mut pages, &page, &set2d, dir, "reader-settings-dark");

    // 26. THE PAGE IN DARK MODE, which is what the setting is for.
    //
    // The inversion is not in the scene: it happens to the composited frame
    // between the render and the blit (libra2-reader/src/dark.rs), so this shot is
    // taken the way the device takes it - render, then complement the frame -
    // rather than by drawing a second palette.
    let mut night = reader_at_109(w, h);
    night.conf.bars = true;
    night.conf.dark = true;
    shoot_marked(window, &win, &buf, &mut pages, &page, &night, dir, "reader-dark-bars");
    {
        let mut b = buf.borrow_mut();
        for px in b.iter_mut() {
            *px = Rgb565Pixel(dark::invert_word(px.0));
        }
    }
    if let Err(e) = write_bmp(&std::path::Path::new(dir).join("reader-dark-bars.bmp"), &buf.borrow())
    {
        eprintln!("could not write reader-dark-bars.bmp: {e}");
    }
    println!("  the page and the chrome inverted: every pixel of the frame complemented");

    // 27. the overflow menu, which is the rotate menu's own box at the
    //     ellipsis (IMG_2513).
    let mut more = reader_at_109(w, h);
    more.conf.bars = true;
    more.panel = view::Panel::More;
    shoot_marked(window, &win, &buf, &mut pages, &page, &more, dir, "reader-more");

    // 28. the details sheet, Synopsis, against fb-113900's own tab row.
    let mut det = reader_at_109(w, h);
    det.author = "Maggie Haberman".to_string();
    det.details = Some(details::Tab::Synopsis);
    det.synopsis = details::synopsis(SYNOPSIS);
    det.facts = probe_facts();
    // The cover plate, through the same widener the device uses: the probe
    // cover is the one the sleep face's own shots are taken with, so a shot
    // that scaled or flipped it says so in its four corner blocks.
    det.has_cover = true;
    {
        let cover = probe_cover();
        match view::Thumb::image(&cover.px, cover.w, cover.h) {
            Ok(image) => win.set_detail_cover(image),
            Err(e) => eprintln!("the probe cover would not go into an image: {e}"),
        }
    }
    shoot_marked(window, &win, &buf, &mut pages, &page, &det, dir, "reader-details");
    println!("  the details sheet's tab row, against fb-113900:");
    let det_differences =
        panel_against_stock(&buf, w, h, "fb-113900", (780, 880, 26, 1237), 30, 4);

    // 29. and its Details tab, which is IMG_2515's own list.
    let mut det2 = det.clone();
    det2.details = Some(details::Tab::Details);
    shoot_marked(window, &win, &buf, &mut pages, &page, &det2, dir, "reader-details-list");

    // 30. Reading Stats, which is designed at this view's own idioms rather
    //     than measured: IMG_2540 is a photograph of Nickel's More screen.
    let mut stats = det.clone();
    stats.details = None;
    stats.stats = true;
    stats.book_speed = speed::Speed { pages: 343, seconds: 15_840, sessions: 26, finished: false };
    stats.device_speed = speed::Speed { pages: 1200, seconds: 53_280, sessions: 90, finished: false };
    stats.conf.roll = speed::Roll { books: 14, finished: 0 };
    shoot_marked(window, &win, &buf, &mut pages, &page, &stats, dir, "reader-stats");

    // 30b. AND THE SAME SHEET FOR A BOOK WITH NO ARTWORK (round 36).
    //
    // The bench: "Reading stats does not render the cover, just a blank
    // placeholder". Two faults in one sentence, and this shot is the second
    // of them: `detail-cover` was never handed an image by anything but this
    // harness, so the device drew an empty box - and a book that really has no
    // artwork drew the same empty box, which is a page that looks broken
    // rather than a book with no jacket. It gets the paper plate and the book
    // glyph My Library draws for one.
    let mut bare = stats.clone();
    bare.has_cover = false;
    shoot_marked(window, &win, &buf, &mut pages, &page, &bare, dir, "reader-stats-no-cover");

    // 31 to 33. Reader round 12: the note card, over the foot of the page.
    //
    // NO STOCK FRAME TO COMPARE AGAINST. The survey never caught a footnote
    // popup, so these are shot for a person to look at and for the geometry
    // to be exercised, and the round's own page says every number in them is
    // composed rather than measured.
    //
    // THE WORDS ARE THE FIXTURE'S. `Zanzibar. The first note...` is the note
    // in `mainline/src/crengine-shim/test/make-book.py`'s links book, which is
    // what the engine would have handed the card on the device, and the
    // address is that book's own external link. Representative content out of
    // the same place the tests get it, which is this harness's oldest rule.
    let mut note = reader_at_109(w, h);
    note.conf.bars = false;
    let short = "Zanzibar. The first note, in an aside the way EPUB 3 asks for one.";
    note.note = Some(view::NoteCard {
        kind: links::Kind::Note,
        lines: links::body(&note.geom(), short),
        page: 0,
        target: "/body/DocFragment[1]/body/aside[1].0".to_string(),
    });
    shoot_marked(window, &win, &buf, &mut pages, &page, &note, dir, "reader-footnote");

    // 32. one longer than a card, which is where the scrollbar appears and the
    //     card stops growing at a third of the page. Twelve of the note, which
    //     is a page and a half of the card and a note a reader would swipe.
    let mut long = note.clone();
    let mut words = String::new();
    for _ in 0..12 {
        words.push_str(short);
        words.push(' ');
    }
    let long_lines = links::body(&long.geom(), &words);
    if let Some(card) = &mut long.note {
        card.lines = long_lines;
    }
    shoot_marked(window, &win, &buf, &mut pages, &page, &long, dir, "reader-footnote-long");

    // 33. and the card a link out of the book opens: the address, and `Back`,
    //     because this device has no browser and a control that cannot work is
    //     the one thing this project does not draw.
    let mut away = note.clone();
    away.note = Some(view::NoteCard {
        kind: links::Kind::Away,
        lines: links::body(&away.geom(), "https://example.org/manual"),
        page: 0,
        target: String::new(),
    });
    shoot_marked(window, &win, &buf, &mut pages, &page, &away, dir, "reader-link-away");

    // And back to the page, so the landscape shot below is not a dialog.
    match pages.image(&page) {
        Ok(image) => win.set_page(image),
        Err(e) => eprintln!("the probe page would not go into an image: {e}"),
    }

    // 8. landscape, which is the same geometry turned (screen_008).
    let (lw, lh) = (H, W);
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
    let land_buf = RefCell::new(vec![Rgb565Pixel(0xffff); lw * lh]);
    let land_page = probe_page(lw, lh);
    let mut land_pages = view::Pages::new(lw, lh);
    match land_pages.image(&land_page) {
        Ok(image) => win.set_page(image),
        Err(e) => eprintln!("the landscape probe page would not go into an image: {e}"),
    }
    let mut land = reader_at_109(lw, lh);
    land.conf.bars = true;
    land.conf.rotate = conf::Rotate::Landscape;
    shoot_one(window, &win, &land_buf, &land, dir, "reader-landscape");
    page_on_glass(&land_buf, &land_page, lw, lh, "the page in landscape", true);
    let land_differences = chrome_against_stock(&land_buf, lw, lh, "screen_008", 30, true);

    println!(
        "  bands differing: {hidden_differences} hidden, {resting_differences} resting, \
         {pressed_differences} against the pressed frame, {land_differences} landscape, \
         {aa_differences} the Aa panel, {adv_differences} the Advanced sheet, \
         {toc_differences} the table of contents, {annot_differences} the annotations, \
         {search_differences} the search sheet, {dict_differences} the dictionary panel, \
         {popup_differences} the selection popup, {ask_differences} the confirmation, \
         {note_differences} the note editor, {card_differences} the scrub preview's tab, \
         {set1_differences} Reading settings page 1, {set2_differences} page 2, \
         {menu_differences} its chooser menu, {det_differences} the details sheet's tabs"
    );
    // THE CONTENTS SHEET IS STOCK'S AGAIN. Round 55 drew a chapter bar under
    // each entry and measured it at four differing bands against fb-114721;
    // the ruling of 6 September 2026 took it off, so the one band left is
    // round 36's ungreyed chevron.
    if toc_differences != 1 {
        eprintln!(
            "  the contents sheet differs from fb-114721 in {toc_differences} band(s), where 1 \
             is the ungreyed chevron round 36 put there"
        );
    }
    // THE TWO THAT ARE EXPECTED, and each is a decision with its reason
    // written beside it rather than drift nobody noticed.
    //
    // 1. THE FOOT ROW, from reader round 6. `fb-114806` closes its body with a
    //    rule and puts a Wikipedia lookup, a web search and a full screen view
    //    under it. This device has none of the three, so the row is not drawn
    //    and its band has nothing to compare against. libra2-ui/src/geom.rs says
    //    so beside the rule.
    //
    // 2. THE CHOOSER ROW, from round 54, and it is the one band this round
    //    moved. Stock's chevron is at x 239 because the value beside it is the
    //    single short word `English`; ours is a DICTIONARY'S OWN NAME out of a
    //    .ifo somebody else wrote, and at 239 the glyph was drawn over the
    //    middle of it. So the chevron went to the right of the row and the name
    //    takes the room between. The band's ROWS are unchanged and its left
    //    edge is within 3 px of stock's; what moved is the right extent, by
    //    878 px, and that IS the control moving. DEVIATIONS 497 carries it.
    if dict_differences != 2 {
        eprintln!(
            "  the dictionary panel differs in {dict_differences} band(s), where exactly two - \
             stock's foot row of three web controls, and round 54's chevron at the right of the \
             chooser row - are what this reader draws differently."
        );
    }
}

/// The Calculator, both ways up (round 41a).
///
/// THE SUM IN EVERY SHOT IS WORKED OUT BY THE ENGINE. Nothing here types a
/// display string: each shot presses the keys through `calcengine::Calc` and
/// draws whatever it says, so a shot showing the wrong answer is an engine
/// that gives the wrong answer rather than a harness that typed one.
///
/// The pad is `calcpad::lay_out`'s, at the surface the shot is taken on, so a
/// key that moves moves in the picture too.
fn shoot_calculator(window: &Rc<MinimalSoftwareWindow>, dir: &str) {
    println!();
    println!("the Calculator (round 41a), both ways up. Every number in these shots is");
    println!("worked out by the app's own engine from the keys named beside it.");

    let win = match calcui::CalcWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Calculator window would not build: {e:?}");
            return;
        }
    };

    // What a script character presses. The marks on the keys, so a shot reads
    // as the thing a thumb did.
    fn key_of(ch: char) -> calcengine::Key {
        use calcengine::{Key, Op};
        match ch {
            '0'..='9' => Key::Digit(ch as u8 - b'0'),
            '.' => Key::Point,
            '+' => Key::Op(Op::Add),
            '-' => Key::Op(Op::Sub),
            '*' => Key::Op(Op::Mul),
            '/' => Key::Op(Op::Div),
            '=' => Key::Equals,
            '%' => Key::Percent,
            'C' => Key::Clear,
            'M' => Key::MemStore,
            _ => panic!("no key spells {ch:?}"),
        }
    }

    let mut shots = 0;
    for (way, w, h) in [("", W, H), ("-landscape", H, W)] {
        let pad = match calcpad::lay_out(w as i32, h as i32) {
            Ok(p) => p,
            Err(why) => {
                eprintln!("the {w}x{h} pad would not lay out: {why}");
                continue;
            }
        };
        window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
        let buf = RefCell::new(vec![Rgb565Pixel(0xffff); w * h]);
        calcview::publish_pad(&win, &pad);

        let shot = |name: &str, script: &str, down: i32| {
            let mut calc = calcengine::Calc::new();
            for ch in script.chars() {
                calc.press(key_of(ch));
            }
            calcview::publish(&win, &calc);
            calcview::press_keys(&win, &pad, down);
            for _ in 0..2 {
                slint::platform::update_timers_and_animations();
                window.request_redraw();
                window.draw_if_needed(|r| {
                    let mut buf = buf.borrow_mut();
                    r.render(&mut buf[..], w);
                });
            }
            let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
            match write_bmp_sized(&path, &buf.borrow(), w, h) {
                Ok(()) => println!("{}  ({script}, showing {})", path.display(), calc.display()),
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
        };

        // The state a reader opens it in.
        shot(&format!("calculator{way}"), "", calcview::NO_KEY);
        shots += 1;

        // A sum in flight, with the running expression above the number and a
        // cap down under the finger. The key is looked up by its own mark, so
        // a pad that reordered its rows still shows the key it says it shows.
        let times = pad.caps.iter().position(|c| c.label == "\u{d7}").unwrap_or(0) as i32;
        shot(&format!("calculator{way}-working"), "12+3*", times);
        shots += 1;

        // An answer, with nothing waiting.
        shot(&format!("calculator{way}-answer"), "12+3*4=", calcview::NO_KEY);
        shots += 1;

        // Memory set, which is the one line that is not always drawn.
        shot(&format!("calculator{way}-memory"), "12+3*4=M", calcview::NO_KEY);
        shots += 1;

        // And the fault, which is a sentence in the display's own box at the
        // size a sentence fits it.
        shot(&format!("calculator{way}-divide-by-zero"), "1/0=", calcview::NO_KEY);
        shots += 1;
    }

    // Back to the portrait the rest of this harness works in, in case anything
    // is ever shot after this.
    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    println!("  {shots} shots, five each way up");
}

// ---------------------------------------------------------------------------
// ROUND 41b: THE GAMES
//
// Three apps, both ways up, and every board in every shot is the app's own
// state drawn through the app's own view. Nothing here types a board in.

/// Chess, both ways up (round 41b).
///
/// EVERY POSITION IN THESE SHOTS IS REACHED BY LEGAL MOVES. Nothing here sets
/// a board: each shot plays its moves through `chessgame::Game`, which plays
/// them through `chessboard::Position`, so a shot showing an impossible board
/// is a rules module that allows an impossible board rather than a harness
/// that drew one.
///
/// IT ALSO MEASURES THE PIECES, and that is round 41a's rule rather than
/// decoration: the Calculator's round found a character that every font in
/// this image has a glyph for, that the compiler embedded, and that put no ink
/// on the glass at all. Embedded is not the same as drawable and the only
/// evidence that counts is ink on a render, so the last thing this function
/// does is count the ink in the twelve squares a starting board puts a piece
/// in and say so on the terminal.
fn shoot_chess(window: &Rc<MinimalSoftwareWindow>, dir: &str) {
    println!();
    println!("Chess (round 41b), both ways up. Every board in these shots is reached by");
    println!("legal moves through the app's own rules.");

    let win = match chessui::ChessWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Chess window would not build: {e:?}");
            return;
        }
    };

    let square = |name: &str| chessboard::square_from_name(name).expect(name);

    let mut shots = 0;
    for (way, w, h) in [("", W, H), ("-landscape", H, W)] {
        let buf = RefCell::new(vec![Rgb565Pixel(0xffff); w * h]);

        // `script` is a list of (from, to) for the reader and the engine's
        // reply after each, so a shot is a game rather than a picture.
        let shot = |name: &str,
                    script: &[(&str, &str, &str)],
                    pick: Option<&str>,
                    promoting: bool| {
            let mut game = chessgame::Game::default();
            for (from, to, reply) in script {
                game.tap(chessgame::Tap::Square(square(from)));
                game.tap(chessgame::Tap::Square(square(to)));
                if !reply.is_empty() {
                    game.engine_played(
                        chessboard::Move::from_coordinates(reply).expect(reply),
                    );
                }
            }
            if let Some(at) = pick {
                game.tap(chessgame::Tap::Square(square(at)));
            }
            let controls: &[chesslayout::Control] =
                if promoting { &chesslayout::PROMOTING } else { game.controls() };
            let layout = match chesslayout::lay_out(w as i32, h as i32, controls, game.strength)
            {
                Ok(l) => l,
                Err(why) => {
                    eprintln!("the {w}x{h} board would not lay out: {why}");
                    return;
                }
            };
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            chessview::publish_page(&win, &layout);
            chessview::publish(&win, &layout, &game, chessview::NONE);
            for _ in 0..2 {
                slint::platform::update_timers_and_animations();
                window.request_redraw();
                window.draw_if_needed(|r| {
                    let mut buf = buf.borrow_mut();
                    r.render(&mut buf[..], w);
                });
            }
            let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
            match write_bmp_sized(&path, &buf.borrow(), w, h) {
                Ok(()) => println!(
                    "{}  ({} plies, {})",
                    path.display(),
                    game.plies(),
                    game.message()
                ),
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
        };

        // The board a reader opens it on.
        shot(&format!("chess{way}"), &[], None, false);
        shots += 1;

        // A piece picked up, with the squares it may go to marked in ink.
        shot(&format!("chess{way}-picked-up"), &[], Some("g1"), false);
        shots += 1;

        // A game in flight: four plies, the last move marked, and a move list
        // under the title.
        shot(
            &format!("chess{way}-playing"),
            &[("e2", "e4", "e7e5"), ("g1", "f3", "b8c6")],
            None,
            false,
        );
        shots += 1;

        // CHECK, SAID IN WORDS, which is the brief's own requirement. A bishop
        // takes on f7 and the king can take it back, so this is a check and
        // not a mate.
        shot(
            &format!("chess{way}-check"),
            &[("e2", "e4", "e7e5"), ("f1", "c4", "b8c6"), ("c4", "f7", "")],
            None,
            false,
        );
        shots += 1;

        // AND MATE. Scholar's mate, played out: the sentence under the board
        // says who won, in words, rather than marking the king.
        shot(
            &format!("chess{way}-mate"),
            &[
                ("e2", "e4", "e7e5"),
                ("f1", "c4", "b8c6"),
                ("d1", "h5", "g8f6"),
                ("h5", "f7", ""),
            ],
            None,
            false,
        );
        shots += 1;

        // And the one moment this app asks a question: the four pieces a pawn
        // on the eighth rank may become.
        shot(&format!("chess{way}-promoting"), &[], None, true);
        shots += 1;
    }

    // --- and the pieces are MEASURED rather than assumed ---------------------
    //
    // Round 41a's rule, applied to a font this tree had never used before.
    // The starting board puts a piece on the sixteen squares of the first two
    // ranks and the sixteen of the last two; every one of those squares must
    // carry ink, and the thirty-two in between must not.
    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let game = chessgame::Game::default();
    let layout =
        chesslayout::lay_out(W as i32, H as i32, game.controls(), game.strength)
            .expect("the panel's own surface");
    chessview::publish_page(&win, &layout);
    chessview::publish(&win, &layout, &game, chessview::NONE);
    let buf = RefCell::new(vec![Rgb565Pixel(0xffff); W * H]);
    for _ in 0..2 {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            let mut buf = buf.borrow_mut();
            r.render(&mut buf[..], W);
        });
    }
    // How much ink is inside a square, ignoring the frame and the screen: the
    // middle 60 per cent of the cell, which no grid line and no stipple dot
    // reaches far enough into to matter beside a piece.
    let ink_in = |sq: u8| -> usize {
        let r = layout.square_rect(sq);
        let inset = r.w * 20 / 100;
        let b = buf.borrow();
        let mut ink = 0;
        for y in (r.y + inset)..(r.y + r.h - inset) {
            for x in (r.x + inset)..(r.x + r.w - inset) {
                let v = b[y as usize * W + x as usize].0;
                // Green is the widest channel in RGB565 and is what everything
                // else in this harness reads ink off.
                if ((v >> 5) & 0x3f) < 20 {
                    ink += 1;
                }
            }
        }
        ink
    };
    let mut blank = Vec::new();
    let mut inked = 0;
    for sq in 0..64u8 {
        let has_piece = game.position().at(sq).is_some();
        let ink = ink_in(sq);
        if has_piece {
            if ink == 0 {
                blank.push(chessboard::square_name(sq));
            } else {
                inked += 1;
            }
        }
    }
    println!(
        "  the pieces, measured on the render: {inked} of 32 squares with a piece on them \
         carry ink"
    );
    if !blank.is_empty() {
        println!(
            "    NO INK AT ALL on {blank:?}: the compiler embedded the character and the \
             renderer did not draw it (round 41a's rule)"
        );
    }
    // The chequer, measured the same way: a dark square with nothing on it
    // carries the screen and a light one carries nothing.
    let empty_dark: usize = (0..64u8)
        .filter(|&sq| game.position().at(sq).is_none() && chesslayout::is_dark(sq))
        .map(ink_in)
        .filter(|&ink| ink > 0)
        .count();
    let empty_light: usize = (0..64u8)
        .filter(|&sq| game.position().at(sq).is_none() && !chesslayout::is_dark(sq))
        .map(ink_in)
        .filter(|&ink| ink > 0)
        .count();
    println!(
        "  the chequer, measured on the render: {empty_dark} of 16 empty dark squares carry \
         the screen and {empty_light} of 16 empty light ones carry ink"
    );

    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    println!("  {shots} shots, six each way up");
}

/// Sudoku, both ways up (round 41b).
///
/// EVERY PUZZLE IN THESE SHOTS IS THE GENERATOR'S. Nothing here types a grid
/// in: each shot is `sudokugen::make` at a named level and a fixed seed, so a
/// shot of a puzzle with two answers would be a generator that makes puzzles
/// with two answers.
fn shoot_sudoku(window: &Rc<MinimalSoftwareWindow>, dir: &str) {
    println!();
    println!("Sudoku (round 41b), both ways up. Every puzzle in these shots is the app's");
    println!("own generator at a named level and a fixed seed.");

    let win = match sudokuui::SudokuWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Sudoku window would not build: {e:?}");
            return;
        }
    };

    let mut shots = 0;
    for (way, w, h) in [("", W, H), ("-landscape", H, W)] {
        let buf = RefCell::new(vec![Rgb565Pixel(0xffff); w * h]);

        let shot = |name: &str, prepare: &dyn Fn(&mut sudokugame::Game)| {
            let mut game = sudokugame::Game::new(sudokugen::Level::Steady, 41);
            prepare(&mut game);
            let layout =
                match sudokulayout::lay_out(w as i32, h as i32, game.level(), game.pencil) {
                    Ok(l) => l,
                    Err(why) => {
                        eprintln!("the {w}x{h} grid would not lay out: {why}");
                        return;
                    }
                };
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            sudokuview::publish_page(&win, &layout);
            sudokuview::publish(&win, &layout, &game, sudokuview::NONE);
            for _ in 0..2 {
                slint::platform::update_timers_and_animations();
                window.request_redraw();
                window.draw_if_needed(|r| {
                    let mut buf = buf.borrow_mut();
                    r.render(&mut buf[..], w);
                });
            }
            let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
            match write_bmp_sized(&path, &buf.borrow(), w, h) {
                Ok(()) => println!(
                    "{}  ({} clues, {})",
                    path.display(),
                    game.puzzle.clues(),
                    game.message()
                ),
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
        };

        // The puzzle a reader opens it on.
        shot(&format!("sudoku{way}"), &|_g| {});
        shots += 1;

        // A cell chosen, and a few answers in, so the clues and the reader's
        // own digits are on the glass side by side: the printer's type and the
        // pencil next to it.
        shot(&format!("sudoku{way}-working"), &|g| {
            let gaps: Vec<usize> = (0..sudokugrid::CELLS).filter(|&i| !g.is_given(i)).collect();
            for &i in gaps.iter().take(7) {
                g.tap(sudokugame::Tap::Cell(i));
                g.tap(sudokugame::Tap::Digit(g.puzzle.answer.at(i)));
            }
            if let Some(&i) = gaps.get(9) {
                g.tap(sudokugame::Tap::Cell(i));
            }
        });
        shots += 1;

        // Pencil marks, with the pencil cap emphasised.
        shot(&format!("sudoku{way}-pencil"), &|g| {
            let gaps: Vec<usize> = (0..sudokugrid::CELLS).filter(|&i| !g.is_given(i)).collect();
            g.tap(sudokugame::Tap::Control(sudokulayout::Control::Pencil));
            for (k, &i) in gaps.iter().take(6).enumerate() {
                g.tap(sudokugame::Tap::Cell(i));
                for d in 1..=(k as u8 % 4 + 2) {
                    g.tap(sudokugame::Tap::Digit(d));
                }
            }
            if let Some(&i) = gaps.first() {
                g.tap(sudokugame::Tap::Cell(i));
            }
        });
        shots += 1;

        // A Check that found something wrong, which is the one mark this
        // screen makes that is not a digit.
        shot(&format!("sudoku{way}-checked"), &|g| {
            let gaps: Vec<usize> = (0..sudokugrid::CELLS).filter(|&i| !g.is_given(i)).collect();
            for &i in gaps.iter().take(5) {
                let right = g.puzzle.answer.at(i);
                g.tap(sudokugame::Tap::Cell(i));
                g.tap(sudokugame::Tap::Digit(if i % 2 == 0 {
                    right
                } else if right == 9 {
                    1
                } else {
                    right + 1
                }));
            }
            g.tap(sudokugame::Tap::Control(sudokulayout::Control::Check));
        });
        shots += 1;

        // And the hardest level, which is the sparsest grid this app draws.
        shot(&format!("sudoku{way}-fiendish"), &|g| {
            *g = sudokugame::Game::new(sudokugen::Level::Fiendish, 41);
        });
        shots += 1;
    }

    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    println!("  {shots} shots, five each way up");
}

/// 2048, both ways up (round 41b).
///
/// EVERY BOARD IN THESE SHOTS IS REACHED BY SWIPES, except the two that are
/// deliberately set: a board with the big tiles on it and a board with no
/// moves left are states a random game reaches after thousands of moves and
/// which a shot has to be able to show.
fn shoot_tiles(window: &Rc<MinimalSoftwareWindow>, dir: &str) {
    println!();
    println!("2048 (round 41b), both ways up. The playing boards in these shots are");
    println!("reached by swipes through the app's own merge rule.");

    let win = match tilesui::TilesWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the 2048 window would not build: {e:?}");
            return;
        }
    };

    let mut shots = 0;
    for (way, w, h) in [("", W, H), ("-landscape", H, W)] {
        let buf = RefCell::new(vec![Rgb565Pixel(0xffff); w * h]);

        let shot = |name: &str, prepare: &dyn Fn(&mut tilesgame::Game)| {
            let mut game = tilesgame::Game::new(41, 0);
            prepare(&mut game);
            let layout = match tileslayout::lay_out(w as i32, h as i32) {
                Ok(l) => l,
                Err(why) => {
                    eprintln!("the {w}x{h} board would not lay out: {why}");
                    return;
                }
            };
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            tilesview::publish_page(&win, &layout);
            tilesview::publish(&win, &layout, &game, tilesview::NONE);
            for _ in 0..2 {
                slint::platform::update_timers_and_animations();
                window.request_redraw();
                window.draw_if_needed(|r| {
                    let mut buf = buf.borrow_mut();
                    r.render(&mut buf[..], w);
                });
            }
            let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
            match write_bmp_sized(&path, &buf.borrow(), w, h) {
                Ok(()) => println!(
                    "{}  (score {}, best {}, {})",
                    path.display(),
                    game.score,
                    game.best,
                    game.message()
                ),
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
        };

        // The board a reader opens it on: two tiles and nothing else.
        shot(&format!("tiles{way}"), &|_g| {});
        shots += 1;

        // Forty swipes in, which is a board a person would have.
        shot(&format!("tiles{way}-playing"), &|g| {
            for step in 0..40 {
                g.swipe(tilesboard::Direction::ALL[step % 4]);
            }
        });
        shots += 1;

        // The big tiles, reversed, which is what this panel has instead of the
        // original's eleven colours. Set rather than played to, because a
        // 2048 is a few thousand swipes away.
        shot(&format!("tiles{way}-big"), &|g| {
            g.board = tilesboard::Board::from_line(
                "2 4 8 16 32 64 128 256 512 1024 2048 0 2 4 8 0",
            )
            .expect("a board this harness wrote");
            g.score = 20_148;
            g.best = 31_072;
            g.moves = 987;
        });
        shots += 1;

        // And a board with nothing left to do, which is the sentence a reader
        // sees at the end of every game.
        shot(&format!("tiles{way}-over"), &|g| {
            g.board = tilesboard::Board::from_line("2 4 2 4 4 2 4 2 2 4 2 4 4 2 4 2")
                .expect("a board this harness wrote");
            g.score = 1_684;
            g.best = 31_072;
            g.moves = 213;
        });
        shots += 1;
    }

    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    println!("  {shots} shots, four each way up");
}


// ---------------------------------------------------------------------------
// ROUND 41d: BLOCKS, AND FIVE LETTERS

/// Blocks, both ways up (round 41d).
///
/// EVERY FIELD IN THESE SHOTS IS REACHED BY PLAYING, except the one that is
/// deliberately set: a stack most of the way up the field is a state a random
/// game takes a few hundred pieces to reach and which a shot has to be able to
/// show. Nothing here draws a cell: `libra2-blocks/src/blocksview.rs` composes the field
/// out of `libra2-blocks/src/blocksgame.rs`'s own state, exactly as the device does.
fn shoot_blocks(window: &Rc<MinimalSoftwareWindow>, dir: &str) {
    /// The columns the shots drop into, in an order that spreads the stack
    /// over the whole field rather than piling it up at one end.
    const COLUMNS: [i32; 10] = [0, 6, 3, 8, 1, 5, 9, 2, 7, 4];

    /// Walk the falling piece to a column, through the app's own move.
    fn walk_to(g: &mut blocksgame::Game, column: i32) {
        for _ in 0..blocksboard::COLS {
            if g.falling.col == column {
                break;
            }
            let step = if g.falling.col > column { -1 } else { 1 };
            if !g.shift(step) {
                break;
            }
        }
    }

    println!();
    println!("Blocks (round 41d), both ways up. The fields in these shots are played to");
    println!("through the app's own rules.");

    let win = match blocksui::BlocksWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Blocks window would not build: {e:?}");
            return;
        }
    };

    let mut shots = 0;
    for (way, w, h) in [("", W, H), ("-landscape", H, W)] {
        let buf = RefCell::new(vec![Rgb565Pixel(0xffff); w * h]);

        let shot = |name: &str, prepare: &dyn Fn(&mut blocksgame::Game)| {
            let mut game = blocksgame::Game::new(41, 0);
            prepare(&mut game);
            let layout = match blockslayout::lay_out(w as i32, h as i32) {
                Ok(l) => l,
                Err(why) => {
                    eprintln!("the {w}x{h} field would not lay out: {why}");
                    return;
                }
            };
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            blocksview::publish_page(&win, &layout);
            blocksview::publish(&win, &layout, &game, blocksview::NONE);
            for _ in 0..2 {
                slint::platform::update_timers_and_animations();
                window.request_redraw();
                window.draw_if_needed(|r| {
                    let mut buf = buf.borrow_mut();
                    r.render(&mut buf[..], w);
                });
            }
            let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
            match write_bmp_sized(&path, &buf.borrow(), w, h) {
                Ok(()) => println!(
                    "{}  (score {}, lines {}, level {}, {})",
                    path.display(),
                    game.score,
                    game.lines,
                    game.level(),
                    game.message()
                ),
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
        };

        // The field a reader opens it on: one piece coming down and nothing
        // under it.
        shot(&format!("blocks{way}"), &|_g| {});
        shots += 1;

        // Fourteen pieces in, which is a field a person would have. Every one
        // of them is walked across and dropped through the app's own collision
        // test.
        //
        // THE COLUMNS ARE WALKED OVER ALL TEN and not over the few either side
        // of the spawn: the first version of this shot offset the piece by at
        // most three columns, built the whole stack in one half of the field
        // and had the game over by the sixteenth piece, which is a picture of
        // the wrong thing.
        shot(&format!("blocks{way}-playing"), &|g| {
            for step in 0..14 {
                for _ in 0..(step % 4) {
                    g.rotate();
                }
                walk_to(g, COLUMNS[step % COLUMNS.len()]);
                g.hard_drop();
            }
            g.hold_piece();
        });
        shots += 1;

        // A stack most of the way up, which is what the game looks like when
        // it is about to be lost. Set rather than played to, because a random
        // game takes a few hundred pieces to get here.
        shot(&format!("blocks{way}-deep"), &|g| {
            let mut field = blocksboard::Field::empty();
            for row in 6..blocksboard::ROWS as i32 {
                for col in 0..blocksboard::COLS as i32 {
                    // A stack with holes in it, which is what a real one has.
                    let hole = (row * 7 + col * 3) % 11 == 0;
                    field.set(row, col, !hole);
                }
            }
            g.field = field;
            g.score = 18_640;
            g.lines = 74;
            g.best = 42_100;
            g.locks = 231;
        });
        shots += 1;

        // And a game paused, which is what a reader who put the device down
        // comes back to: the Pause cap says Resume and the sentence says why.
        shot(&format!("blocks{way}-paused"), &|g| {
            for step in 0..6 {
                for _ in 0..(step % 4) {
                    g.rotate();
                }
                walk_to(g, COLUMNS[step % COLUMNS.len()]);
                g.hard_drop();
            }
            g.set_paused(true);
        });
        shots += 1;
    }

    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    println!("  {shots} shots, four each way up");
}

/// Five letters, both ways up (round 41d).
///
/// EVERY MARK IN THESE SHOTS IS THE APP'S OWN. The guesses are submitted
/// through `libra2-fiveletters/src/fivegame.rs::submit` against a word list this harness
/// wrote, so every filled cell, every outlined cell and every mark on the
/// keyboard's caps was decided by the code the device runs.
///
/// THE LIST IS THE HARNESS'S OWN AND NOT THE SHIPPED ONE, because the shipped
/// one is derived from a sixteen megabyte database at image build time and a
/// preview must run from a clean tree with no network. Eight words is enough
/// to play a round with.
fn shoot_five(window: &Rc<MinimalSoftwareWindow>, dir: &str) {
    // For row_count on the rings model, which is how this shot says how many
    // marks the keyboard is carrying. Local, because this file names the trait
    // where it uses it rather than at the top.
    use slint::Model;

    println!();
    println!("Five letters (round 41d), both ways up. Every mark in these shots was");
    println!("decided by the app's own marking.");

    let win = match fiveui::FiveWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Five letters window would not build: {e:?}");
            return;
        }
    };

    let words = match fivewords::Words::load(
        "abbey\nbrace\ncrane\nerase\ngeese\nslate\nsteel\ntoast\n",
    ) {
        Ok(words) => words,
        Err(why) => {
            eprintln!("the harness's own word list would not load: {why}");
            return;
        }
    };

    let mut shots = 0;
    for (way, w, h) in [("", W, H), ("-landscape", H, W)] {
        let buf = RefCell::new(vec![Rgb565Pixel(0xffff); w * h]);

        let shot = |name: &str, prepare: &dyn Fn(&fivewords::Words, &mut fivegame::Game)| {
            let record = fivegame::Record {
                streak: 4,
                best: 11,
                played: 27,
                won: 24,
                settled: 20_701,
                legend_seen: true,
            };
            let mut game = fivegame::Game::daily(&words, 20_702, record);
            game.answer = "crane".to_string();
            prepare(&words, &mut game);
            let layout = match fivelayout::lay_out(w as i32, h as i32) {
                Ok(l) => l,
                Err(why) => {
                    eprintln!("the {w}x{h} board would not lay out: {why}");
                    return;
                }
            };
            let board = layout.keyboard();
            let caps = board.caps();
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            fiveview::publish_page(&win, &layout);
            fiveview::publish(&win, &layout, &caps, &game, fiveview::NONE, fiveview::NONE);
            for _ in 0..2 {
                slint::platform::update_timers_and_animations();
                window.request_redraw();
                window.draw_if_needed(|r| {
                    let mut buf = buf.borrow_mut();
                    r.render(&mut buf[..], w);
                });
            }
            let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
            match write_bmp_sized(&path, &buf.borrow(), w, h) {
                Ok(()) => println!(
                    "{}  ({} guess(es), {} ring(s) on the board, {})",
                    path.display(),
                    game.guesses.len(),
                    win.get_rings().row_count(),
                    game.message()
                ),
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
        };

        // THE LEGEND, which is what a reader sees the first time they open it.
        shot(&format!("five{way}-legend"), &|_w, g| {
            g.record.legend_seen = false;
        });
        shots += 1;

        // Two guesses in, with a letter part typed: the three marks are all on
        // the glass at once and so is the row being written.
        //
        // THE SECOND GUESS IS `geese` AND NOT `slate` FOR A REASON. `slate`
        // puts the answer's `a` in the right place, which takes the `a` cap
        // from outlined to filled and leaves the keyboard with no outline on
        // it at all; `geese` leaves the `a` where it was, so the shot carries
        // a filled cap, an outlined one and a plain one.
        shot(&format!("five{way}"), &|w, g| {
            g.typing = "abbey".to_string();
            g.submit(w);
            g.typing = "geese".to_string();
            g.submit(w);
            g.typing = "cra".to_string();
        });
        shots += 1;

        // Won, which is the sentence with the streak in it.
        shot(&format!("five{way}-won"), &|w, g| {
            for guess in ["abbey", "geese", "crane"] {
                g.typing = guess.to_string();
                g.submit(w);
            }
        });
        shots += 1;

        // And lost, which is the one time this app says the word out loud.
        shot(&format!("five{way}-lost"), &|w, g| {
            for guess in ["abbey", "slate", "toast", "geese", "steel", "erase"] {
                g.typing = guess.to_string();
                g.submit(w);
            }
        });
        shots += 1;
    }

    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    println!("  {shots} shots, four each way up");
}

// ---------------------------------------------------------------------------
// ROUND 41c: NOTES

/// Both of the Notes app's screens, both ways up (round 41c).
///
/// EVERY ROW IN THESE SHOTS COMES OFF A FOLDER. The harness writes three
/// Markdown files into a scratch directory, points the app's own store at it,
/// and lets `store::list` read them back - so the title, the line under it and
/// the date are composed by the code the device runs and not by this file. One
/// of the three is an ANNOTATION EXPORT with round 31's own comment markers in
/// it, which is the shape the two features share a folder in: it must read as
/// a note, with the book's title as its title, and the markers nowhere on the
/// glass.
///
/// The notes themselves are representative content, which the header's rule
/// allows and asks for: what the IMAGE contains this harness must never invent,
/// and what a READER has it must.
/// A note with every construct the Read view knows in it, for the shot that
/// shows them all at once.
const CONSTRUCTS: &str = "\
# The reading view\n\
\n\
## What it draws\n\
\n\
A paragraph with *slope*, **weight** and a [link](https://example.invalid) in \
it, wrapped by the app itself because Slint has no rich text.\n\
\n\
### Lists\n\
\n\
- a bullet\n\
- another one, long enough to wrap so that the words under it land under the \
words and not under the bullet\n\
1. a numeral\n\
\n\
### Tasks\n\
\n\
- [x] milk, bread and tea\n\
- [ ] and the thing I keep forgetting\n\
\n\
> A quotation, in the slope, indented from the column.\n\
\n\
```\n\
a fenced line of code, in the body face\n\
```\n\
\n\
---\n";

/// Outline a rectangle of the surface in ink, one pixel wide.
///
/// For the keystroke shot only, and it draws ON the render rather than beside
/// it: what the panel was driven over is a fact about this picture, so it
/// belongs in the picture.
fn outline(buf: &mut [Rgb565Pixel], w: usize, h: usize, rect: (usize, usize, usize, usize)) {
    let (x, y, rw, rh) = rect;
    let x1 = (x + rw).min(w);
    let y1 = (y + rh).min(h);
    if x >= w || y >= h || x1 <= x || y1 <= y {
        return;
    }
    for col in x..x1 {
        buf[y * w + col] = Rgb565Pixel(0);
        buf[(y1 - 1) * w + col] = Rgb565Pixel(0);
    }
    for row in y..y1 {
        buf[row * w + x] = Rgb565Pixel(0);
        buf[row * w + x1 - 1] = Rgb565Pixel(0);
    }
}

fn shoot_notes(window: &Rc<MinimalSoftwareWindow>, dir: &str) {
    println!();
    println!("Notes (round 41c), both ways up. Every row is read off a folder by the");
    println!("app's own store, and one of the three notes is an annotation export.");

    let win = match notesui::NotesWindow::new() {
        Ok(win) => win,
        Err(e) => {
            eprintln!("the Notes window would not build: {e:?}");
            return;
        }
    };

    // The folder, and three notes in it. The mtimes are set apart so the
    // list's own order - modified, newest first - is visible in the shot.
    let folder =
        std::env::temp_dir().join(format!("libra2-notes-preview-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    if let Err(e) = std::fs::create_dir_all(&folder) {
        eprintln!("the scratch notes folder would not be made: {e}");
        return;
    }
    let write = |name: &str, body: &str| {
        if let Err(e) = std::fs::write(folder.join(name), body.as_bytes()) {
            eprintln!("{name}: {e}");
        }
    };
    write(
        "milk-bread-and-tea.md",
        "Milk, bread and tea\nand jam, and the thing I keep forgetting.\n",
    );
    write(
        "the-second-half-of-the-argument.md",
        "The second half of the argument\nStart with what the panel costs, not with what the \
         page looks like.\n",
    );
    write(
        "the-riddle-of-the-sands.md",
        &format!(
            "{}\n# The Riddle of the Sands\nErskine Childers\n\n## Chapter 3, page 41\n\n\
             > It was the dead season, and I was in town.\n\n{}\n",
            notestore::EXPORT_BEGIN,
            notestore::EXPORT_END
        ),
    );

    let mut a = notesapp::App::new(folder.clone(), true);

    let mut shots = 0;
    for (way, w, h) in [("", W, H), ("-landscape", H, W)] {
        let (wf, hf) = (w as f32, h as f32);
        window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
        let buf = RefCell::new(vec![Rgb565Pixel(0xffff); w * h]);
        let shot = |name: &str, a: &mut notesapp::App, note: &str| {
            // THE BOARD IS BUILT PER SHOT, because the word on its commit key
            // is the one thing the board knows about which screen it is on:
            // `Rename` over the sheet and `New line` over a page of prose. A
            // harness that built it once would show a key promising the wrong
            // thing in half the shots.
            let kb = keyboard::Keyboard::on_surface(
                notesview::commit_word(&a.sheet),
                w as i32,
                h as i32,
            );
            win.set_keyboard_top(kb.top() as f32);
            notesview::press_keys(&win, &kb.caps(), board::CLEAR);
            notesview::publish(&win, a, wf, hf);
            for _ in 0..2 {
                slint::platform::update_timers_and_animations();
                window.request_redraw();
                window.draw_if_needed(|r| {
                    let mut buf = buf.borrow_mut();
                    r.render(&mut buf[..], w);
                });
            }
            let path = std::path::Path::new(dir).join(format!("{name}.bmp"));
            match write_bmp_sized(&path, &buf.borrow(), w, h) {
                Ok(()) => println!("{}  ({note})", path.display()),
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
        };

        // The list, and every row of it is a note.
        a.rescan(true, hf);
        a.screen = notesapp::Screen::List;
        a.menu = notesapp::Menu::None;
        a.notice.clear();
        let note = format!("{} note(s), one of them an export", a.notes.len());
        // THE LIST, ALIGNED (round 41c-2): a note has no plate, so its words
        // start on the page margin. AND WITH NO New note ROW ON IT (round
        // 41c-3): the notes begin at the list's own top and the overflow's one
        // menu item is the way to a new one.
        shot(&format!("notes{way}"), &mut a, &note);
        shots += 1;

        // THE OVERFLOW, WHICH IS THE ONE WAY IN (round 41c-3). The shot the
        // bench ruled on had New note twice on one screen; this is what is
        // left, and there is one of it.
        a.menu = notesapp::Menu::Overflow;
        shot(&format!("notes{way}-overflow"), &mut a, "the one way to a new note");
        shots += 1;
        a.menu = notesapp::Menu::None;

        // A row's own menu, beside the ellipsis that opened it.
        a.menu = notesapp::Menu::Row(0);
        shot(&format!("notes{way}-row-menu"), &mut a, "Rename, Delete, Share");
        shots += 1;
        a.menu = notesapp::Menu::None;

        // The sentence a Share says, on the line this UI says everything on.
        a.row_action(0, 2);
        shot(&format!("notes{way}-share"), &mut a, "the Share sentence");
        shots += 1;
        a.notice.clear();

        // The editor, with a note in it and the board under it.
        let row = a
            .notes
            .iter()
            .position(|n| n.name == "the-second-half-of-the-argument.md")
            .unwrap_or(0);
        match a.open_note(row) {
            Some(text) => notesview::open_editor(&win, &text),
            None => eprintln!("the note would not open"),
        }
        a.screen = notesapp::Screen::Editor;
        shot(&format!("notes{way}-editor"), &mut a, "a note, and the reader's own board");
        shots += 1;

        // AND THE SAME NOTE READ (round 41c-2), which is what a row opens.
        a.screen = notesapp::Screen::Read;
        shot(&format!("notes{way}-read"), &mut a, "the same note, rendered");
        shots += 1;

        // EVERY CONSTRUCT THE READ VIEW KNOWS, on one page: the three heading
        // levels, emphasis of both weights, a link, code, a quotation, both
        // kinds of list, a task ticked and a task not, and a thematic break.
        a.set_read_text(CONSTRUCTS);
        a.open_title = "Every construct".to_string();
        a.read_page = 0;
        shot(
            &format!("notes{way}-read-constructs"),
            &mut a,
            "headings, emphasis, lists, tasks, a link and code",
        );
        shots += 1;

        // And the export, opened: first as the Markdown it is, in the editor,
        // and then read, which is item 4 of the brief - an exported book has
        // to READ like the book it came out of.
        let row = a
            .notes
            .iter()
            .position(|n| n.name == "the-riddle-of-the-sands.md")
            .unwrap_or(0);
        match a.open_note(row) {
            Some(text) => notesview::open_editor(&win, &text),
            None => eprintln!("the export would not open"),
        }
        a.screen = notesapp::Screen::Editor;
        shot(&format!("notes{way}-export"), &mut a, "an annotation export, not rendered");
        shots += 1;
        a.screen = notesapp::Screen::Read;
        shot(&format!("notes{way}-export-read"), &mut a, "and the same export, read");
        shots += 1;

        // The delete confirmation, over the list.
        a.screen = notesapp::Screen::List;
        notesview::open_editor(&win, "");
        a.row_action(0, 1);
        shot(
            &format!("notes{way}-delete"),
            &mut a,
            "the one destructive dialog on this device",
        );
        shots += 1;
        a.sheet = notesapp::Sheet::None;

        // And the rename sheet, which on the landscape is the one box that had
        // to move: the board starts 416 px higher there, and a sheet left at
        // Theme's own y would be half under the keys.
        a.row_action(0, 0);
        win.set_sheet_text("milk-bread-and-tea.md".into());
        shot(&format!("notes{way}-rename"), &mut a, "the sheet, over the board");
        shots += 1;
        a.sheet = notesapp::Sheet::None;

        // An empty folder, which is a different thing from a card that is not
        // there and says so in its own words.
        let mut empty = notesapp::App::new(folder.join("nothing-here"), true);
        empty.notes.clear();
        shot(&format!("notes{way}-empty"), &mut empty, "nothing written yet");
        shots += 1;

        // And no card at all.
        let mut gone = notesapp::App::new(folder.clone(), false);
        gone.notes.clear();
        shot(&format!("notes{way}-no-card"), &mut gone, "the card is not there");
        shots += 1;

        // --- AND WHAT A KEYSTROKE REALLY DAMAGES ---------------------------
        //
        // The editor after one letter, with the rectangles the PANEL was
        // driven over outlined on it. It is the round's own measurement, drawn
        // rather than described: two small bands, the line of type the letter
        // landed on and the cap under the thumb, against round 41c's one
        // rectangle over 48 per cent of the page.
        //
        // The stand-in panel is unrotated so that a rectangle it was handed is
        // a rectangle of this shot; the device's own is turned a quarter and
        // the two are the same rectangle in two frames.
        {
            let mut mem = vec![0u8; w * h * 2];
            // SAFETY: mem outlives the Framebuffer and is the size over_slice
            // asks for.
            let panel =
                unsafe { fb::Framebuffer::over_slice(w, h, 16, fb::Rotation::None, &mut mem) };
            let mut shown = vec![Rgb565Pixel(0xffff); w * h];
            let mut held = vec![Rgb565Pixel(0xffff); w * h];
            let mut kb = keyboard::Keyboard::on_surface(
                notesview::COMMIT_NEWLINE,
                w as i32,
                h as i32,
            );
            a.screen = notesapp::Screen::Editor;
            a.open_title = "The second half of the argument".to_string();
            notesview::open_editor(
                &win,
                "The second half of the argument\nStart with what the panel costs.",
            );
            win.set_keyboard_top(kb.top() as f32);
            notesview::press_keys(&win, &kb.caps(), board::CLEAR);
            notesview::publish(&win, &mut a, wf, hf);
            let clean = notesview::zones(&a, kb.top() as f32, twotone::Quantise::Threshold, w, h);
            notesview::draw(
                window,
                &panel,
                &mut shown,
                &mut held,
                w,
                h,
                &clean,
                refresh::Reason::ScreenChange,
            );
            let _ = panel.take_sent();
            let letter = kb.caps().iter().position(|c| c.label == "e").unwrap_or(0);
            let emit = kb.press(letter);
            notesview::press_keys(&win, &kb.caps(), letter as i32);
            keyboard::dispatch(win.window(), &emit);
            let zones = notesview::zones(&a, kb.top() as f32, twotone::Quantise::Threshold, w, h);
            notesview::draw(
                window,
                &panel,
                &mut shown,
                &mut held,
                w,
                h,
                &zones,
                refresh::Reason::InPage,
            );
            let sent = panel.take_sent();
            let area: usize = sent.iter().map(|s| s.region.2 * s.region.3).sum();
            for s in &sent {
                outline(&mut shown, w, h, s.region);
            }
            let path = std::path::Path::new(dir).join(format!("notes{way}-keystroke.bmp"));
            match write_bmp_sized(&path, &shown, w, h) {
                Ok(()) => println!(
                    "{}  ({} update(s) over {}% of the panel, outlined)",
                    path.display(),
                    sent.len(),
                    100 * area / (w * h)
                ),
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
            shots += 1;
            a.screen = notesapp::Screen::List;
        }
    }

    // Back to the portrait the rest of this harness works in.
    window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    let _ = std::fs::remove_dir_all(&folder);
    println!("  {shots} shots, thirteen each way up");
}


// ---------------------------------------------------------------------------
// THE BARE TURN'S OWN PROOF (the fused turn)

/// One bare page turn, rendered both ways, frame against frame.
///
/// # What this is for
///
/// `page_on_glass` above proves the claim reader round 4 rests on: a page put
/// through the Slint scene comes out of the composite as `grey::TABLE[the byte
/// the engine drew]`, over the body box. The fused turn rests on a bigger
/// claim, and this is where it is settled: that a turn which writes the page
/// into the frame ITSELF, and lets the renderer draw only the band items it
/// damaged, leaves the SAME FRAME as a turn which publishes a new image and
/// composites the whole surface - not over the body box, but over every pixel
/// of the panel, chrome and margin and all.
///
/// # The moments, which are where the hazard is
///
/// The fused pass writes into the buffer the software renderer owns under
/// `ReusedBuffer`, and does not touch the window's `page` property, so the
/// image the renderer is still holding falls a page behind. That is safe only
/// where the two pages agree, which is the margin outside the box the engine
/// was handed, and only for as long as nothing else composites that image. So
/// the sequence below is not one turn but six moments:
///
/// 1. the page the book is open at, published and composited the old way;
/// 2. a bare turn, fused, with the image one page behind;
/// 3. a SECOND bare turn straight after it, with the image two pages behind,
///    which is the case that catches a route that only works once;
/// 4. a THIRD bare turn straight after that, with the image three pages
///    behind. Until 18 September the reader could not reach this moment: the
///    gate cleared itself on every fused turn and the tablet alternated, 21
///    fused of 49 turns on the bench. `view::Pages` keeps what is IN the image
///    apart from WHICH page it is now, so a run of bare turns fuses, and a run
///    is what this moment proves;
/// 5. a page with a PHOTOGRAPH on it, which is not bare and goes the old way,
///    dither and all - the case that catches a stale image reaching the glass,
///    because a route that forgot to publish here would leave the renderer
///    holding a page of type under the next turn's bands;
/// 6. a bare turn after that one, which is the case that catches a route that
///    only works from a frame it drew itself.
///
/// Every one of the six is compared against the frame the OLD route produces
/// for the same page and the same scene, rendered from scratch, over the whole
/// surface. The four fused turns are also required to report damage that lies
/// entirely outside the page's own rows - which is the running head, the
/// footer and the progress rule and nothing else - and the fused pass is
/// required to leave the page buffer exactly as `grey::quantise_body_outside`
/// would have left it, because everything downstream of a turn reads it.
///
/// # Two fixtures
///
/// The shipping bands with the body's own eight levels, which is what a page
/// of type is; and the footer off with 256 levels, which moves the box the
/// engine was handed, leaves the progress rule as the only thing drawn below
/// the page, and gives `BODY_TABLE` something to do - on the eight levels it
/// is the identity, and a fused pass that had dropped it would still pass.
#[cfg(test)]
mod fused {
    use super::*;

    /// A page for the box these settings put on this surface.
    ///
    /// `probe_page_in`'s own pattern, moved by `n` so that no two turns in the
    /// sequence draw the same page, and paper everywhere outside the box the
    /// ENGINE was handed, which is what `fuse::margins_are_paper` is about and
    /// what every page of type is.
    fn fixture_page(
        w: usize,
        h: usize,
        bands: geom::Bands,
        vertical: geom::Vertical,
        n: usize,
        continuous: bool,
    ) -> Vec<u8> {
        const LEVELS: [u8; 8] = [0, 36, 73, 109, 146, 182, 219, 255];
        let g = geom::Geom::new(w, h);
        let (top, bottom) = fuse::rows(&g, bands, vertical);
        let mut page = vec![255u8; w * h];
        for y in top..bottom {
            for x in 0..w {
                let mut level = if continuous {
                    ((x * 255 / w.max(1) + y + n * 13) % 256) as u8
                } else {
                    LEVELS[((x * 8 / w.max(1)) + n) % 8]
                };
                // The diagonal that catches a sample off by one in either
                // axis, moved a pixel a page so no two turns are the same.
                if (x + n) % 64 == y % 64 {
                    level = 0;
                }
                page[y * w + x] = level;
            }
        }
        // The box's own one-pixel frame, in ink, right on the rows the fused
        // pass is allowed: a pass that stopped a row short shows up here.
        for x in 0..w {
            page[top * w + x] = 0;
            page[(bottom - 1) * w + x] = 0;
        }
        page
    }

    /// Where a photograph is on the page that carries one: the engine's image
    /// box, which is where round 43 draws a plate and inside the rows the
    /// engine owns whatever the bands are.
    fn picture_of(w: usize, h: usize) -> (usize, usize, usize, usize) {
        let box_ = geom::Geom::new(w, h).image_box();
        (box_.x, box_.y, box_.w, box_.h)
    }

    /// The page as `libra2-reader/src/page.rs` leaves it, which is the old
    /// route's own first pass: the panel's sixteen dithered inside a
    /// photograph, the body's eight everywhere else.
    fn levels_of(page: &[u8], w: usize, pictures: &[(usize, usize, usize, usize)]) -> Vec<u8> {
        let mut out = page.to_vec();
        for at in pictures {
            grey::dither_photo(&mut out, w, *at);
        }
        grey::quantise_body_outside(&mut out, w, pictures);
        out
    }

    /// One render of the scene into the buffer, with the rectangles it
    /// reported damaged.
    ///
    /// `libra2-reader/src/app.rs`'s own four lines for reading a region back,
    /// so what this test calls damage is what the reader calls damage.
    fn render_once(
        window: &Rc<MinimalSoftwareWindow>,
        buf: &RefCell<Vec<Rgb565Pixel>>,
        w: usize,
        h: usize,
    ) -> Vec<(usize, usize, usize, usize)> {
        let mut rects = Vec::new();
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|r| {
            let mut b = buf.borrow_mut();
            let region = r.render(&mut b[..], w);
            rects = region
                .iter()
                .filter_map(|(origin, size)| {
                    let x0 = origin.x.max(0) as usize;
                    let y0 = origin.y.max(0) as usize;
                    if x0 >= w || y0 >= h {
                        return None;
                    }
                    Some((
                        x0,
                        y0,
                        (size.width as usize).min(w - x0),
                        (size.height as usize).min(h - y0),
                    ))
                })
                .collect();
        });
        rects
    }

    /// Two frames, compared: how many pixels differ and where the first one
    /// is.
    ///
    /// Counted rather than `assert_eq!`ed on the whole vector, for the reason
    /// `page_on_glass` counts: a surface is 2.1 million words and a failure
    /// that printed both of them would bury the one number that says what went
    /// wrong.
    fn difference(
        got: &[Rgb565Pixel],
        want: &[Rgb565Pixel],
        w: usize,
    ) -> (usize, Option<(usize, usize, u16, u16)>) {
        let wrong = got.iter().zip(want.iter()).filter(|(a, b)| a != b).count();
        let first = got
            .iter()
            .zip(want.iter())
            .position(|(a, b)| a != b)
            .map(|at| (at % w, at / w, want[at].0, got[at].0));
        (wrong, first)
    }

    /// Say a difference and fail on it, in the harness's own voice.
    fn must_match(got: &[Rgb565Pixel], want: &[Rgb565Pixel], w: usize, what: &str) {
        let (wrong, first) = difference(got, want, w);
        if let Some((x, y, wanted, mine)) = first {
            println!(
                "    FIRST DIFFERENCE at {x},{y}: the old route drew {wanted:#06x} and this \
                 one {mine:#06x}"
            );
        }
        assert_eq!(wrong, 0, "{what}: {wrong} of {} pixels of the surface differ", got.len());
    }

    /// The old route: the levels, the image, the bands, and a composite of the
    /// whole scene.
    fn the_old_way(
        window: &Rc<MinimalSoftwareWindow>,
        win: &readerui::ReaderWindow,
        buf: &RefCell<Vec<Rgb565Pixel>>,
        pages: &mut view::Pages,
        m: &Moment,
    ) {
        let levelled = levels_of(&m.page, m.v.w, &m.pictures);
        match pages.image(&levelled) {
            Ok(image) => win.set_page(image),
            Err(e) => panic!("the fixture page would not go into an image: {e}"),
        }
        view::publish(win, &m.v);
        // Twice, which is what `shoot_one` does: the second finds nothing to
        // do and is what makes the frame the settled one.
        render_once(window, buf, m.v.w, m.v.h);
        render_once(window, buf, m.v.w, m.v.h);
    }

    /// One moment of the sequence.
    struct Moment {
        what: &'static str,
        page: Vec<u8>,
        pictures: Vec<(usize, usize, usize, usize)>,
        v: view::View,
        fused: bool,
    }

    /// The six, for one set of bands and one kind of page.
    fn moments(w: usize, h: usize, footer: bands::Value, continuous: bool) -> Vec<Moment> {
        let at = |page: usize| {
            let mut v = reader_at_109(w, h);
            v.conf.bars = false;
            v.conf.footer = footer;
            v.at.page = page;
            v.at.chapter_page = 2 + (page - 109);
            v
        };
        let bands = geom::Bands { header: true, footer: footer.draws() };
        let page = |n: usize| fixture_page(w, h, bands, geom::Vertical::Kobo, n, continuous);
        vec![
            Moment {
                what: "the page the book is open at",
                page: page(0),
                pictures: Vec::new(),
                v: at(109),
                fused: false,
            },
            Moment {
                what: "a bare turn",
                page: page(1),
                pictures: Vec::new(),
                v: at(110),
                fused: true,
            },
            Moment {
                what: "a second bare turn straight after it",
                page: page(2),
                pictures: Vec::new(),
                v: at(111),
                fused: true,
            },
            // A THIRD, BECAUSE THE TABLET TAKES THEM IN A ROW NOW. Until 18
            // September the gate cleared itself on every fused turn, so the
            // reader alternated and two in a row was the most the sequence
            // ever had to prove. `view::Pages` keeps "the image is paper
            // outside the page's rows" apart from "the image is the page the
            // reader is on", so a run of bare turns fuses; the image the
            // window holds is three pages old at this moment and the bands are
            // composited over it, which is exactly the thing that has to come
            // out equal.
            Moment {
                what: "a third bare turn, with the image three pages behind",
                page: page(3),
                pictures: Vec::new(),
                v: at(112),
                fused: true,
            },
            Moment {
                what: "a page with a photograph on it, which is not bare",
                page: page(4),
                pictures: vec![picture_of(w, h)],
                v: at(113),
                fused: false,
            },
            Moment {
                what: "a bare turn after one that was not",
                page: page(5),
                pictures: Vec::new(),
                v: at(114),
                fused: true,
            },
        ]
    }

    /// One fixture, walked twice: the old route for every moment, and then the
    /// sequence with the bare ones fused.
    fn one_fixture(
        window: &Rc<MinimalSoftwareWindow>,
        win: &readerui::ReaderWindow,
        what: &str,
        steps: &[Moment],
    ) {
        let (w, h) = (steps[0].v.w, steps[0].v.h);
        // A BUFFER AND A WINDOW SIZE PER FIXTURE, because the two boards do
        // not share a surface: the Kobo's portrait is 1264x1680 and this one's
        // is 1404x1872, and the rows the page owns are different numbers on
        // each. The first render after a resize damages everything, which is
        // what makes the first moment a settled frame whatever came before it.
        window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
        let buf = RefCell::new(vec![Rgb565Pixel(0xffff); w * h]);
        let buf = &buf;
        let mut pages = view::Pages::new(w, h);

        // EVERY MOMENT THE OLD WAY FIRST, from a scene that is fully
        // republished each time, so each of these frames is a pure function of
        // the page and the scene and carries nothing of the one before it.
        let mut want: Vec<Vec<Rgb565Pixel>> = Vec::new();
        for m in steps {
            the_old_way(window, win, buf, &mut pages, m);
            want.push(buf.borrow().clone());
        }
        for i in 1..want.len() {
            assert!(
                want[i] != want[i - 1],
                "{what}: moment {i} draws the same frame as the one before it, so this \
                 fixture would prove nothing"
            );
        }

        // AND NOW THE SEQUENCE, from the first moment, with the bare ones
        // fused. The window keeps whatever image the last publish gave it,
        // exactly as the reader's does.
        the_old_way(window, win, buf, &mut pages, &steps[0]);
        must_match(&buf.borrow(), &want[0], w, &format!("{what}: the way back to the first moment"));

        for (i, m) in steps.iter().enumerate().skip(1) {
            if !m.fused {
                // NOT BARE, so the image is published again: this is the
                // reader's own `ensure_page` and the one thing that keeps a
                // stale image off the glass.
                the_old_way(window, win, buf, &mut pages, m);
                must_match(
                    &buf.borrow(),
                    &want[i],
                    w,
                    &format!("{what}: {}: the old route after a fused turn", m.what),
                );
                println!("  {what}: {}: the old route, republished", m.what);
                continue;
            }

            let (top, bottom) = m.v.page_rows();
            assert!(
                fuse::margins_are_paper(&m.page, w, top, bottom),
                "{what}: {}: the fixture page is not paper outside rows {top}..{bottom}",
                m.what
            );
            // THE BANDS AND NOT THE IMAGE. `page` is not touched, so the
            // renderer has no reason to damage the Image that covers the whole
            // surface.
            view::publish(win, &m.v);
            let rects = render_once(window, buf, w, h);
            assert!(!rects.is_empty(), "{what}: {}: nothing was damaged at all", m.what);
            for (x, y, rw, rh) in &rects {
                assert!(
                    *y >= bottom || y + rh <= top,
                    "{what}: {}: the renderer damaged {rw}x{rh} at {x},{y}, which reaches \
                     the page's own rows {top}..{bottom}",
                    m.what
                );
            }

            // THE ONE PASS.
            let mut page = m.page.clone();
            {
                let mut b = buf.borrow_mut();
                fuse::fuse(&mut page, &mut b[..], w, top, bottom);
            }
            assert!(
                page == levels_of(&m.page, w, &[]),
                "{what}: {}: the fused pass did not leave the page on the body's own eight \
                 levels",
                m.what
            );
            must_match(&buf.borrow(), &want[i], w, &format!("{what}: {}", m.what));
            println!(
                "  {what}: {}: {} pixels of the surface are the old route's own word, and \
                 the {} damaged rectangle(s) are all outside rows {top}..{bottom}",
                m.what,
                w * h,
                rects.len()
            );
        }
    }

    #[test]
    fn bare_turn_is_the_same_frame() {
        let (w, h) = (W, H);
        let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
        slint::platform::set_platform(Box::new(HostPlatform {
            window: window.clone(),
            start: Instant::now(),
        }))
        .expect("the platform would not be set");
        window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
        let win = readerui::ReaderWindow::new().expect("the reading view would not build");

        println!();
        println!("one bare turn, rendered both ways, over the whole surface:");
        one_fixture(
            &window,
            &win,
            "1264x1680, both bands, the body's eight levels",
            &moments(w, h, bands::Value::Pages, false),
        );
        one_fixture(
            &window,
            &win,
            "1264x1680, the footer off, 256 levels",
            &moments(w, h, bands::Value::Off, true),
        );
        // AND THIS BOARD'S OWN SURFACE. The reader draws at the panel's own
        // pixels on both boards - nothing in the reading view is scaled by
        // `inkhub_platform::ui_scale` - so the rows the page owns here are
        // 221..1657 rather than 221..1465, the footer band is 126 rows lower,
        // and the fused pass has more clearance rather than less. Proved
        // rather than argued, which is what this whole test is for.
        one_fixture(
            &window,
            &win,
            "1404x1872, both bands, the body's eight levels",
            &moments(1404, 1872, bands::Value::Pages, false),
        );
        one_fixture(
            &window,
            &win,
            "1404x1872, the footer off, 256 levels",
            &moments(1404, 1872, bands::Value::Off, true),
        );
        // Back to the portrait the rest of this harness works in.
        window.set_size(slint::PhysicalSize::new(W as u32, H as u32));
    }
}

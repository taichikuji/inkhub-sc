//! The reader's pure functions, run by the crate's ordinary `cargo test`.
//!
//! # Why this file exists at all
//!
//! `libra2-reader/src/app.rs` is `test = false` in Cargo.toml, for the reason
//! `hittest` and `preview` are: it pulls `libra2-ui/src/fb.rs`, `libra2-ui/src/input.rs` and their
//! neighbours in by path, so cargo would otherwise run those modules' own unit
//! test suites a second time inside it and report them twice. One set of
//! results, in one place.
//!
//! But the reader's own arithmetic still has to be tested, and it is the half
//! of this round that a bench can be sure about: which third of the page a
//! finger landed in, when the panel flashes, which family name to ask the
//! engine for, what a grey byte becomes, what a book's position file is
//! called, and - since round 4 - where every piece of the chrome sits, what
//! the bands say, what `reader.conf` holds and what goes in the sleep face's
//! two files. So the modules that carry it import NOTHING from the crate -
//! not `crate::fb`, not Slint, not the engine - and this file pulls exactly
//! those in and nothing else.
//!
//! Round 4 added four and one of them has one import: `conf.rs` uses
//! `bands::Value`, because the two band settings are that type and a second
//! spelling of them would be a second thing to keep right. That is still
//! inside the pure set, which is the property this file is about, and
//! `tests/89c-reader.sh` asks for exactly that rather than for no imports at
//! all.
//!
//! The consequence is the one worth having: these tests run under a plain
//! `cargo test` with no `reader` feature, on any machine, with no engine
//! prefix and no book, and they run once.
//!
//! `mainline/build-reader.sh` runs this file on its own
//! (`cargo test --test reader-pure`) before it cross builds anything, and
//! `tests/89c-reader.sh` asserts that the arrangement is still the
//! arrangement.

// Pulled by path, one module each, exactly as the reader's own binary pulls
// them. #[allow(dead_code)] because this target uses what it tests and not
// every function the binary calls.

// ROUND 37: THE STAMP ON THE FRONT OF EVERY LINE THIS PROGRAM WRITES.
//
// FIRST, and it has to be: `#[macro_use]` puts `say!` in front of every module
// declared after it and of nothing declared before it. `libra2-ui/src/log.rs` says what
// the stamp is and why it is CLOCK_MONOTONIC.
// The shared crate's macros, `say!` above all: `#[macro_use]` on the
// extern crate is what puts it in front of every module of this one,
// exactly as `#[macro_use] mod log;` did when there was one crate.
#![allow(unused_imports)]

#[macro_use]
extern crate libra2_ui;
use libra2_ui::log;

use libra2_ui::bands;

use libra2_reader::cadence;

use libra2_reader::chapter;

use libra2_ui::conf;

use libra2_ui::readerface as face;

use libra2_ui::geom;

use libra2_reader::links;

use libra2_reader::fonts;

use libra2_ui::grey;

// png.rs is NOT here any more. Round 20 moved it to libra2-ui/src/png.rs, where the
// launcher declares it as an ordinary module, and it grew the screenshot's own
// rules - the card's mount, the directory, the name - which name `crate::clock`
// and `crate::sysfs`. That puts it outside the property this file is about,
// and its tests did not go anywhere: the same `cargo test` runs them once, in
// the crate's own suite, which is where every module the launcher declares is
// tested. See the head of libra2-ui/src/png.rs.

use libra2_ui::sha256;

// Round 5's two, and one of them brought a third in with it. `typography.rs`
// imports nothing at all, exactly as `geom.rs` and `zones.rs` do; `store.rs`
// imports `sha256` for the digest and `typography` and `conf` for the sidecar,
// all three of which are already here. So the pure set is still the pure set,
// and the round trip of a book's own settings file is checked by the same
// plain `cargo test` the geometry is.
use libra2_ui::typography;

use libra2_ui::store;

// Round 6's two, and both are pure in the same sense: `dict.rs` reads three
// files off a directory and nothing else, and `notes.rs` imports nothing at
// all. `store.rs` now names `notes::EXT` for the third sidecar, which is why
// notes has to be here for store to compile, and both are declared before it
// for readability rather than for any ordering rule.
// ROUND 54 PUTS ONE MORE MODULE IN FRONT OF `dict.rs`, and the pure set
// holds. A card dictionary's body is a `.dict.dz`, which is gzip with a chunk
// table, so `dict.rs` now calls `libra2-ui/src/zip.rs`'s deflate decoder rather than
// carrying a second one. `zip.rs` imports `std::fs`, `std::io` and
// `std::path` and nothing else at all - no Slint, no engine, no crate module -
// which is the property this file is about.
use libra2_ui::zip;

// ROUND 55 PUT `words` IN, on the same terms and for the same reason. The
// words of every book on the card are one file per book, this reader writes
// them because the engine is the only thing that can turn a book into text,
// and the launcher's Search page reads them. It imports `std::collections`,
// `std::fs`, `std::io` and `std::path` and nothing out of this crate, so the
// format's whole round trip - write a book, ask it for a word, get the
// passage back - runs here with no engine anywhere near it.
use libra2_ui::words;

use libra2_reader::dict;

use libra2_ui::notes;

// Round 7's two, and both are pure in the same sense again: `marks.rs` takes
// `geom::Rect` and the two wash levels and nothing else, and `select.rs` takes
// `geom` and `notes`, all three of which are already here. So the wash, the
// reversed block, the fold in the corner, the popup's own placement and every
// word it puts on the glass are walked by the crate's ordinary `cargo test`.
use libra2_reader::marks;

use libra2_reader::select;

use libra2_reader::sheets;

// Round 8's five, and every one of them is pure in the same sense.
// `speed.rs`, `dark.rs` and `details.rs` import nothing at all; `settings.rs`
// imports `zones` for the four onscreen-control arrangements, because the row
// IS the layout; and `cadence.rs` now imports `settings` and `dark` for the
// Refresh row and the one Dark Mode constant. `conf.rs` and `bands.rs` grew
// imports of `settings`, `speed` and `zones` for the same reason: a second
// spelling of a setting would be a second thing to keep right.
use libra2_reader::dark;

use libra2_reader::details;

use libra2_ui::settings;

use libra2_ui::speed;

use libra2_ui::zones;

// Round 57's one, and it imports nothing at all: the eleven kinds of page,
// what each construct declares, what the reader must ink for it and which
// stock capture it was judged against or is still wanted. The ink itself is
// measured by `tests/89c-reader.sh`, which renders the fixture book with the
// armv7 binary; this is where the reasons live.
use libra2_reader::pagetypes;

// Round 58's one, and the pure set holds: `turn.rs` imports `geom` for the
// rectangle a mark is and `grey` for the body's own eight levels, and both are
// already here. What it carries is the arithmetic of the turn - which turns
// reflow and which do not, where the page as it stands goes inside a surface
// of another shape, where its marks go with it, and the order a turn has to
// happen in for the reader's place to survive it. No panel, no engine and no
// Slint, which is why the whole of it is walked by an ordinary `cargo test`.
use libra2_reader::turn;

// Round 9's one, and it is pure in the same sense as the rest: `hold.rs`
// reads and writes small files under a directory it is handed, and its one
// call out of that - signalling the launcher - is a `getppid` and a `kill`
// with no state of its own. `conf.rs` is already here, which is the only
// thing it names from the crate.
use libra2_ui::hold;

// ROUND 49's one, and it is the purest thing in this file: `openkind.rs`
// imports `std::path::Path` and nothing else, which is what lets one module
// be compiled into the launcher, into the reader and into both harnesses. It
// is here because the reader's half of the contract - what a document does not
// leave behind - is decided in it, and `hold::Request::kind` above is the word
// it parses.
use libra2_ui::openkind;

// Round 30's four, and the pure set holds. `md5.rs` imports nothing at all;
// `kosync.rs` imports `md5` and serde_json, which is a crate dependency
// already here for the weather and carries no platform with it;
// `kosidecar.rs` imports nothing at all; and `sync.rs` imports `kosync`,
// `md5`, `kosidecar` and `store`, all four of which are above. No engine, no
// panel, no framebuffer and no socket - which is the whole property of this
// file, and it is why every rule about when to push, what to write into
// KOReader's own sidecar and whether the server is really ahead is walked by
// an ordinary `cargo test`.
//
// md5 and kosync are the launcher's own modules rather than the reader's, and
// they are here for `grey.rs`'s and `speed.rs`'s reason from the other side:
// one file has to decide what a document key is and what a push means,
// whichever binary is asking. The launcher owns the account because it is the
// one with a keyboard on it; the reader owns the pushing and the pulling.
//
// Their own tests therefore run in both suites, exactly as `grey.rs`'s and
// `speed.rs`'s already do - `libra2-launcher/src/lib.rs` declares those two by path as well.
// That is a duplicate RUN and not a duplicate SUITE: there is one copy of each
// test, in the file it is about.
use libra2_ui::md5;

use libra2_ui::kosync;

use libra2_reader::kosidecar;

use libra2_reader::sync;

/// One assertion of this file's own, about the arrangement rather than about
/// any of the modules: the reader's tap zones and its flash cadence have to
/// agree about what a page turn is.
///
/// It is here rather than in either module because it is the only claim that
/// spans two of them, and because a test file that pulled in five modules and
/// asserted nothing itself would be a file nobody reads.
#[test]
fn a_tap_in_a_live_zone_is_a_turn_and_a_turn_is_what_the_cadence_counts() {
    // The panel, portrait.
    let width = 1264;
    // Twelve taps alternating between the two live thirds: the probe's own
    // twelve turns, made of fingers instead of keys.
    let mut turns = 0;
    let mut flashes = 0;
    for i in 0..12 {
        let x = if i % 2 == 0 { width - 100 } else { 100 };
        let zone = zones::zone(x, width);
        assert_ne!(zone, zones::Zone::Nothing, "tap {i} at x={x} landed in the dead third");
        turns += 1;
        if cadence::flashes_at(turns, settings::Refresh::default(), false, false) {
            flashes += 1;
        }
    }
    assert_eq!(turns, 12);
    assert_eq!(
        flashes,
        2,
        "twelve turns should flash twice at every {}",
        settings::Refresh::default().label()
    );

    // And a tap in the middle third is not a turn, so it cannot move the
    // cadence on: the sixth FLASH must still be the sixth TURN.
    assert_eq!(zones::zone(width / 2, width), zones::Zone::Nothing);
}

/// The round 4 claim that spans three of them: the shipping settings, the
/// words they produce, and the pixels those words are drawn beside.
///
/// Here rather than in any one module for the reason above: `fb-114418` is one
/// frame, and reproducing it needs `conf.rs`'s defaults, `bands.rs`'s
/// sentences and `geom.rs`'s rows to agree with each other.
#[test]
fn the_shipping_settings_reproduce_the_bars_hidden_frame() {
    let c = conf::Conf::default();
    let w = bands::Where {
        title: "Regime Change".to_string(),
        chapter: "Chapter 10".to_string(),
        page: 109,
        pages: 501,
        chapter_page: 2,
        chapter_pages: 7,
        cover: false,
    };
    // The two bands, word for word, on a device that has read nothing.
    let none = speed::Speed::default();
    assert_eq!(bands::header(c.header, &w, &none), "CHAPTER 10 · 2 OF 7");
    assert_eq!(bands::footer(c.footer, &w, &none), "REGIME CHANGE · 109 OF 501");
    // The bar is on, and its fill is the frame's 266 px of 1264.
    assert!(c.progress);
    let g = geom::Geom::new(1264, 1680);
    assert_eq!(g.progress_fill(w.percent()).w, 266);
    assert_eq!(g.progress_track().y, 1663);
    // The bars start away, so this is the frame a book opens to.
    assert!(!c.bars);
    // And the middle third is what brings them back, which is the one thing
    // round 3 left the zone doing nothing for.
    assert_eq!(zones::zone(1264 / 2, 1264), zones::Zone::Nothing);
}

/// The round 8 claim that spans five of them: every row of the Reading
/// settings pages is a value in `reader.conf`, drawn at a row `geom.rs`
/// measured, and the two rows that are not values are the two arrangements
/// `zones.rs` and `settings.rs` share.
///
/// Here rather than in any one module because reproducing it needs
/// `settings.rs`'s row list, `conf.rs`'s file, `geom.rs`'s table, `zones.rs`'s
/// layouts and `cadence.rs`'s modulus to agree with each other.
#[test]
fn every_settings_row_is_a_value_in_the_file_at_a_row_the_frames_measure() {
    let g = geom::Geom::new(1264, 1680);
    let c = conf::Conf::default();

    // Every row of both pages has a place, and no two rows of a page overlap.
    for page in 0..settings::PAGES {
        // The keyed board, which is the one geom.rs's table was measured
        // on and the one that has every row.
        let rows = settings::Row::page_with_keys(page, true);
        let mut last_bottom = g.set_band(page, 0).bottom();
        for (i, row) in rows.iter().enumerate() {
            let rect = g.set_row(page, i);
            assert!(
                rect.y >= last_bottom,
                "page {page} row {i} ({row:?}) starts at {} inside the piece above it, which                  ends at {last_bottom}",
                rect.y
            );
            last_bottom = rect.bottom();
            // And its own control is inside it.
            match row.kind() {
                settings::Kind::Chooser => {
                    let chevron = g.set_chevron(page, i);
                    assert!(chevron.right() <= rect.right());
                    assert!(chevron.y >= rect.y && chevron.bottom() <= rect.bottom());
                }
                settings::Kind::Check => {
                    let check = g.set_check(page, i);
                    assert!(check.right() <= rect.right());
                    assert!(check.y >= rect.y && check.bottom() <= rect.bottom());
                }
                settings::Kind::Segment | settings::Kind::Cells => {
                    assert_eq!(rect, g.set_row(page, i), "a picture row is its own control");
                }
                // Round 54's switch, and it is never on one of stock's own
                // two pages: those rows are named by the enum and this one is
                // built per dictionary on the shelf.
                settings::Kind::Switch => {
                    panic!("page {page} row {i} ({row:?}) is a switch, and only a dictionary is")
                }
            }
        }
    }

    // The shipping file writes every row's own key, and reading it back gives
    // the shipping values.
    let text = c.render();
    for row in settings::Row::ALL {
        assert!(
            text.lines().any(|l| l.starts_with(&format!("{}=", row.key()))),
            "{:?} has no line in the file",
            row
        );
    }
    assert_eq!(conf::Conf::parse(&text), c);

    // The onscreen-controls row IS zones::Layout, and the drawing that is
    // selected is the arrangement in force.
    assert_eq!(settings::ZONE_LAYOUTS[c.layout.cell()], c.layout);
    // Under it the middle third still brings the bars up, which is the one
    // thing every layout has to keep.
    for layout in settings::ZONE_LAYOUTS {
        assert!(
            (0..1680).step_by(23).any(|y| zones::zone_at(layout, 632, y, 1264, 1680)
                == zones::Zone::Nothing),
            "{layout:?} has no way to bring the bars up"
        );
    }

    // And the Refresh row is the cadence: what the file says is what the panel
    // does.
    assert_eq!(c.refresh, settings::Refresh::Pages(5));
    let flashed: Vec<u32> =
        (1..=12).filter(|t| cadence::flashes_at(*t, c.refresh, c.dark, false)).collect();
    assert_eq!(flashed, vec![5, 10]);
    // Dark Mode takes the smaller of that and two, which is Plato's own answer
    // to the same problem.
    let dark: Vec<u32> =
        (1..=12).filter(|t| cadence::flashes_at(*t, c.refresh, true, false)).collect();
    assert_eq!(dark, vec![2, 4, 6, 8, 10, 12]);
}

/// The round 8 claim that spans the other three: a reading record makes the
/// fourth value of both bands real, the details sheet's two tabs are lines the
/// wrap made, and Dark Mode is a complement the page's own eight levels
/// survive.
#[test]
fn a_reading_record_makes_time_remaining_real_and_dark_mode_is_exact() {
    let w = bands::Where {
        title: "Regime Change".to_string(),
        chapter: "Chapter 10".to_string(),
        page: 109,
        pages: 501,
        chapter_page: 2,
        chapter_pages: 7,
        cover: false,
    };

    // Round 4 left this band empty and said why; with a record it is a
    // sentence, and with no record it is empty again.
    assert_eq!(bands::footer(bands::Value::TimeRemaining, &w, &speed::Speed::default()), "");
    let mut record = speed::Speed::default();
    // Twenty pages at a minute each, which is a real pace and enough to
    // divide by.
    for _ in 0..20 {
        record.turned(60);
    }
    assert!(record.usable());
    assert_eq!(
        bands::footer(bands::Value::TimeRemaining, &w, &record),
        "REGIME CHANGE · 6 HRS 32 MINS LEFT"
    );
    // A gap longer than the cap counts as the cap, so a book left open
    // overnight does not make the estimate five times too long.
    let mut left_open = speed::Speed::default();
    left_open.turned(60);
    left_open.turned(9 * 3600);
    assert_eq!(left_open.seconds, 60 + speed::GAP_CAP_SECONDS);

    // The details sheet's two tabs are lines, and every one of them fits the
    // column the wrap was measured for.
    let facts = details::Facts {
        language: "English".to_string(),
        file_name: "01. REGIME CHANGE by Maggie Haberman and Jonathan Swan.epub".to_string(),
        path: "/mnt/onboard/EPUB/The New York Times Best Sellers - August 23, 2026/Non-Fiction"
            .to_string(),
        bytes: 5_100_000,
        format: "EPUB".to_string(),
    };
    let lines = facts.lines();
    assert!(lines.iter().all(|l| l.text.chars().count() <= details::CHARS_PER_LINE));
    // And they fit the sheet: the body starts at 895 on a 45 px pitch and the
    // page row is at 1570.
    let last = geom::DET_BODY_CAP_TOP + (details::LINES_PER_PAGE - 1) * geom::DET_LINE_H;
    assert!(last < geom::DET_PAGE_CAP_TOP, "{last}");

    // Dark Mode is a complement, and the eight levels the body is drawn in are
    // symmetrical about it, so an inverted page is a page of the same eight.
    for level in [0u8, 36, 73, 109, 146, 182, 219, 255] {
        let word = grey::TABLE[level as usize];
        assert_eq!(dark::invert_word(dark::invert_word(word)), word);
    }
}

/// The round 5 claim that spans four of them: the override policy, the file it
/// is written in, the steps it holds and the pixels the panel draws them at.
///
/// Here rather than in any one module because reproducing it needs
/// `typography.rs`'s precedence, `conf.rs`'s device record, `store.rs`'s
/// sidecar and `geom.rs`'s slider all to agree with each other.
#[test]
fn a_book_keeps_its_own_settings_and_a_second_book_starts_from_the_device() {
    use typography::{Control, Typography};

    // A device nobody has told anything overrides nothing about any book.
    let shipped = conf::Conf::default();
    assert!(!shipped.typography.touched_any());
    let untouched = Typography::default();
    let base = untouched.resolve(&shipped.typography, "Noto Serif");
    assert_eq!(base.justify, None, "no text-align of ours: the publisher's");
    assert_eq!(base.weight, None, "the engine's own 400 and gamma 1.00");
    assert_eq!(base.margin_extra, 0, "round 4's measured page box, untouched");

    // The reader moves Font Size in one book. It goes to that book AND to the
    // device, which is what makes the next book start from it.
    let mut device = shipped.typography.clone();
    let mut book = Typography::default();
    let g = geom::Geom::new(1264, 1680);
    // The step comes off the slider rather than being typed in: a finger at
    // three quarters of the Font Size track.
    let (lo, hi) = g.aa_travel(0);
    let x = lo + (hi - lo) * 3 / 4;
    let step = g.aa_step_at(0, x, typography::SIZE_STEPS);
    book.set_step(Control::Size, step);
    device.set_step(Control::Size, step);
    assert_eq!(step, 17);
    assert_eq!(book.resolve(&device, "Noto Serif").font_px, typography::size_px(17));
    // And the thumb goes back where the finger was, within the step's own
    // width.
    assert!(g.aa_thumb_cx(0, step, typography::SIZE_STEPS).abs_diff(x) <= 14);

    // A second book, with a record of its own that says nothing, takes the
    // device's size and the base for everything else.
    let second = Typography::default();
    let a = second.resolve(&device, "Noto Serif");
    assert_eq!(a.font_px, typography::size_px(17));
    assert_eq!(a.spacing_percent, typography::spacing_percent(typography::SPACING_BASE_STEP));

    // A third book that was given its own size keeps it whatever the device
    // becomes, which is the half of the policy a reader notices.
    let mut third = Typography::default();
    third.set_step(Control::Size, 4);
    assert_eq!(third.resolve(&device, "Noto Serif").font_px, typography::size_px(4));
    device.set_step(Control::Size, 22);
    assert_eq!(third.resolve(&device, "Noto Serif").font_px, typography::size_px(4));
    assert_eq!(second.resolve(&device, "Noto Serif").font_px, typography::size_px(22));
}

/// THE ROUND 56 CLAIM THAT SPANS FOUR OF THEM: what the two bands are set to
/// and which vertical box a book is in decide the rows the engine paginates
/// against, and the sheet says those rows out loud.
///
/// Here rather than in any one module because reproducing it needs `conf.rs`'s
/// file, `bands.rs`'s own answer for what draws, `typography.rs`'s precedence
/// and `geom.rs`'s table to agree with each other, and `sheets.rs`'s sentence
/// to say what they agreed.
///
/// The four combinations, with the rows named:
///
/// | footer | choice | head | first ink | foot | lines of 140 |
/// | --- | --- | --- | --- | --- | --- |
/// | on | Kobo | 221 | 256 | 1465 | 8 |
/// | on | Compact | 117 | 152 | 1562 | 10 |
/// | off | Kobo | 221 | 256 | 1632 | 10 |
/// | off | Compact | 117 | 152 | 1632 | 10 |
#[test]
fn the_bands_and_the_choice_decide_the_page_box_and_the_sheet_says_the_rows() {
    use typography::{Control, Typography};
    const PITCH: usize = 140;

    let g = geom::Geom::new(1264, 1680);
    // The shipping file: both bands on, and nobody has chosen a box.
    let shipped = conf::Conf::default();
    assert!(shipped.header.draws() && shipped.footer.draws());
    assert_eq!(shipped.bands(), geom::Bands { header: true, footer: true });
    assert!(shipped.typography.untouched(Control::Vertical));

    // The four, each built the way a reader would build it: a word in
    // reader.conf for the band, and a cell of the Margins sheet for the box.
    let table: [(&str, &str, geom::Vertical, usize, usize, usize, usize); 4] = [
        ("pages", "kobo", geom::Vertical::Kobo, 221, 256, 1465, 8),
        ("pages", "compact", geom::Vertical::Compact, 117, 152, 1562, 10),
        ("off", "kobo", geom::Vertical::Kobo, 221, 256, 1632, 10),
        ("off", "compact", geom::Vertical::Compact, 117, 152, 1632, 10),
    ];
    for (footer, word, want_box, head, ink, foot, lines) in table {
        let what = format!("footer={footer}, vertical={word}");
        let c = conf::Conf::parse(&format!("footer={footer}\nvertical={word}\n"));
        // The band came out of the file as the setting the box asks about.
        assert_eq!(c.footer.draws(), footer != "off", "{what}");
        assert_eq!(c.bands().header, true, "{what}: the header is untouched");
        // And the box came out of the file as the device's own record, which
        // a book with nothing of its own falls through to.
        let book = Typography::default();
        let applied = book.resolve(&c.typography, "Gelasio");
        assert_eq!(applied.vertical, want_box, "{what}");
        assert_eq!(book.shown_vertical(&c.typography), want_box, "{what}");

        // The rows.
        let bands = c.bands();
        assert_eq!(g.box_head(bands, applied.vertical), head, "{what}: the head");
        assert_eq!(g.body_in(bands, applied.vertical).y, ink, "{what}: the first ink row");
        assert_eq!(g.box_foot(bands, applied.vertical), foot, "{what}: the foot");
        assert_eq!(g.lines_in(bands, applied.vertical, PITCH), lines, "{what}: the lines");

        // And the sheet says them, which is what makes the choice checkable
        // by the reader who made it rather than only by this test.
        assert_eq!(
            sheets::vertical_rows(&g, bands, applied.vertical),
            format!(
                "The page runs rows {head} to {foot}, with the header on and the footer {}.",
                if footer == "off" { "off" } else { "on" }
            ),
            "{what}"
        );

        // The file round trips: a book that was set this way opens this way.
        let mut mine = Typography::default();
        mine.vertical = Some(want_box);
        assert_eq!(mine.render(), format!("vertical={word}\n"), "{what}");
        assert_eq!(conf::Conf::parse(&c.render()), c, "{what}");
    }

    // THE SHIPPING SETTINGS ARE STOCK'S OWN BOX, which is the one row that
    // must not move: round 10's page is the same eight lines at the same
    // baselines, and the chrome is where it was.
    let stock = g.body_in(shipped.bands(), geom::Vertical::Kobo);
    assert_eq!((stock.x, stock.y, stock.right(), stock.bottom()), (96, 256, 1172, 1465));
    assert_eq!(g.text_rule_y(), 1344, "the hairline is the chrome's, and it has not moved");
    assert_eq!(g.footer_cap_top(), 1610, "and so is the footer band");
    assert_eq!(g.progress_track().y, 1663);

    // A word this build does not know leaves the box at stock's rather than
    // quietly becoming something, which is this file's rule for every value a
    // reader can type by hand.
    let odd = conf::Conf::parse("vertical=tall\n");
    assert!(odd.typography.untouched(Control::Vertical));
    assert_eq!(
        Typography::default().resolve(&odd.typography, "Gelasio").vertical,
        geom::Vertical::Kobo
    );

    // And the two rows that move the box are the two rows the settings sheet
    // says lay the book out again.
    for row in settings::Row::ALL {
        let moves = matches!(row, settings::Row::Header | settings::Row::Footer);
        assert_eq!(row.relayouts(), moves, "{row:?}");
    }
}

/// The round 7 claim that spans four of them: a highlight made on the glass is
/// a record in the file, and the file read back puts the same wash in the same
/// place.
///
/// Here rather than in any one module because reproducing it needs
/// `select.rs`'s selection, `notes.rs`'s round trip, `geom.rs`'s rectangles and
/// `marks.rs`'s own pixels to agree with each other.
#[test]
fn a_highlight_made_is_a_record_written_and_a_wash_read_back() {
    let (w, h) = (1264usize, 1680usize);
    // What the engine said about `allure` on page 109 (fb-114806).
    let start = "/body/DocFragment[11]/body/p[17]/text()[1].104";
    let end = "/body/DocFragment[11]/body/p[17]/text()[1].110";
    let rect = geom::Rect { x: 620, y: 812, w: 210, h: 96 };
    let mark = select::Mark {
        start: start.to_string(),
        end: end.to_string(),
        text: "allure".to_string(),
        rects: vec![rect],
        anchor: 724,
        of: None,
    };
    // The popup stands over it where the frame draws it.
    let g = geom::Geom::new(w, h);
    let placed = select::place(&g, select::Popup::Selection, &mark).expect("a box");
    assert_eq!((placed.rect.x, placed.rect.y, placed.rect.w), (601, 445, 247));

    // Highlight: one record, written and read back with nothing lost.
    let made = notes::Annotation {
        kind: notes::Kind::Highlight,
        start: mark.start.clone(),
        end: mark.end.clone(),
        created: 1_788_000_000,
        passage: mark.text.clone(),
        note: String::new(),
        page: 109,
        chapter: "Chapter 10".to_string(),
    };
    let text = notes::render(std::slice::from_ref(&made));
    let back = notes::parse(&text, "a test");
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].start, made.start);
    assert_eq!(back[0].end, made.end);
    assert_eq!(back[0].passage, "allure");
    // page and chapter are the engine's and are NOT in the file.
    assert_eq!(back[0].page, 0);
    assert!(back[0].chapter.is_empty());

    // And the wash the record draws, over a page of paper, is the one the
    // frame measures: the block starts where the engine's rectangle does and
    // one pixel in three of it is the light level.
    let mut page = vec![255u8; w * h];
    marks::paint(&mut page, w, h, &[marks::Op::Wash(rect)], false);
    assert_eq!(page[812 * w + 619], 255, "the column before it is paper");
    assert_eq!(page[812 * w + 620], geom::WASH_LIGHT);
    assert_eq!(page[812 * w + 621], geom::WASH_DARK);
    assert_eq!(page[907 * w + 828], geom::WASH_DARK, "the last row of the block");
    assert_eq!(page[907 * w + 829], geom::WASH_LIGHT, "and its own light column");
    assert_eq!(page[908 * w + 700], 255, "and the row under it is paper");
    // A selection over the same words is the reverse of them instead.
    let mut page = vec![255u8; w * h];
    marks::paint(&mut page, w, h, &[marks::Op::Reverse(rect)], false);
    assert_eq!(page[850 * w + 700], 0, "paper reversed is ink");
}

/// ROUND 57, AND IT IS THE ROUND'S OWN CENTRAL NUMBER.
///
/// A CSS pixel is a device pixel on this panel, and the table of page types,
/// the page box's own column and the engine's own double-border arithmetic all
/// have to agree about what that means before a single page is rendered.
///
/// Here rather than in `geom.rs` or `pagetypes.rs` because it is the claim
/// ACROSS them: the scale is `geom.rs`'s, the constructs and the section
/// break's percentages are `pagetypes.rs`'s, and the column the percentages
/// are of is the page box's, which is `geom.rs` again.
#[test]
fn a_css_pixel_is_a_ninety_sixth_of_an_inch_and_the_page_types_are_measured_in_dots() {
    // The reference, and the ratio the engine is handed on each board. Ruling
    // of 18 September 2026: a book renders by the specification, not for
    // parity with Nickel, so a CSS pixel is 1/96 in on every panel.
    assert_eq!(geom::CSS_DPI, 96);
    assert_eq!(geom::PANEL_DPI, 300);
    for len in [0u32, 1, 2, 3, 7, 8, 15, 240, 1076] {
        assert_eq!(geom::css_px_at(len, 96), len, "at 96 dpi a CSS px is one dot");
    }
    // The Kobo's 300 dpi panel and the reMarkables' 226, rounded the way the
    // engine rounds (nearest dot).
    assert_eq!(geom::css_px_at(1, 300), 3);
    assert_eq!(geom::css_px_at(1, 226), 2);
    assert_eq!(geom::css_px_at(2, 300), 6);
    assert_eq!(geom::css_px_at(7, 300), 22);
    assert_eq!(geom::css_px(7), 22, "css_px is the Kobo's panel");
    // The Elsevier chapter box that started this: `#CN { width: 230px }`,
    // an inch wide when a CSS pixel was a dot, the width its author saw on a
    // 96 dpi screen now.
    assert_eq!(geom::css_px_at(230, 226), 541);
    assert_eq!(geom::css_px_at(230, 300), 719);

    // The two stock captures round 57 measured against are history now:
    // Nickel inked a `2px` border as two rows and a `double 7px` as eight,
    // which is a CSS pixel per dot, and that is what Nickel did rather than
    // what the specification says. Here the same declarations are six rows
    // and twenty two, and the engine's own split of twenty two is eight, six
    // and eight.
    let (top, gap, bottom) = geom::double_border_bands(geom::css_px(7));
    assert_eq!((top, gap, bottom), (8, 6, 8));
    assert_eq!(top + gap + bottom, 22);
    assert_eq!(geom::double_border_bands(21), (7, 7, 7));

    // The section break of Regime Change, in this page box's own column.
    let g = geom::Geom::new(1264, 1680);
    let column = g.body().w as u32;
    assert_eq!(column, 1076, "96 of left margin and 92 of right");
    assert_eq!(pagetypes::rule_width(column, 45, 45), 108);

    // And the table itself: eleven kinds of page, ten of them with a chapter
    // of the fixture book, and every construct saying what it declares.
    assert_eq!(pagetypes::PAGE_TYPES.len(), 11);
    let with_chapter: Vec<u32> = pagetypes::PAGE_TYPES
        .iter()
        .flat_map(|p| p.chapters)
        .copied()
        .collect();
    assert_eq!(with_chapter.len(), pagetypes::FIXTURE_CHAPTERS as usize);
    // The two captures that exist are the two the round was judged against,
    // and both are frames this repository has measured before.
    let judged: Vec<&str> = pagetypes::PAGE_TYPES
        .iter()
        .filter_map(|p| match p.stock {
            pagetypes::Stock::Capture(f) => Some(f),
            pagetypes::Stock::Wanted(_) => None,
        })
        .collect();
    assert_eq!(judged, vec!["fb-120330", "fb-114418"]);
}

/// Round 58b items 3 and 4, and the claim across `turn.rs` and this panel's own
/// two surfaces: how many frames a turn is worth is decided by the BOOK, and a
/// device turned three times while the engine is working is laid out once.
///
/// Here rather than in `turn.rs` for the test above's reason: the four
/// rotations and the two surfaces they present are the panel's fact, and the
/// numbers below are this device's own, off its log with two real books.
#[test]
fn a_turn_presents_only_the_settled_page_and_quick_turns_are_coalesced() {
    const PX: usize = 1680;
    const PY: usize = 1264;
    let portrait = (PY, PX);
    let landscape = (PX, PY);

    // A slow layout must not reintroduce the scaled interim page.
    for waited in [0u128, 250] {
        let long =
            turn::Cost { waited_ms: waited, relayout_ms: Some(2430), other_layout_ready: false };
        assert_eq!(turn::draws(long), turn::Draws::Once);
    }
    // A short book laid out in a fifth of a second, seen promptly, is the case
    // the round exists for: one frame, the real page, inside the budget.
    let short = turn::Cost { waited_ms: 60, relayout_ms: Some(200), other_layout_ready: false };
    assert_eq!(turn::draws(short), turn::Draws::Once);
    // And the order that turn keeps is the same order, with the frame it never
    // drew simply absent.
    let mut o = turn::Order::new();
    for s in [turn::Step::Position, turn::Step::Panel, turn::Step::Layout, turn::Step::Back,
              turn::Step::Page]
    {
        o.did(s);
    }
    assert_eq!(o.kept_the_position(), Ok(()));
    assert!(!o.answered());

    // THREE QUICK TURNS. The device goes portrait, landscape, portrait,
    // landscape while the book is being laid out for the first of them: the
    // reader lays out for the last one and for nothing in between.
    let mut wanted: turn::Wanted<(usize, usize)> = turn::Wanted::new();
    for asked in [landscape, portrait, landscape] {
        wanted.asked(asked);
    }
    assert_eq!(wanted.take(portrait), Some(landscape));
    // The turn that gave itself up is in order at both of the moments it can
    // happen: before the engine was called, and after it with the page not
    // drawn.
    for steps in [
        vec![turn::Step::Position, turn::Step::Panel, turn::Step::Frame, turn::Step::Again],
        vec![
            turn::Step::Position,
            turn::Step::Panel,
            turn::Step::Frame,
            turn::Step::Layout,
            turn::Step::Back,
            turn::Step::Again,
        ],
    ] {
        let mut o = turn::Order::new();
        for s in steps {
            o.did(s);
        }
        assert_eq!(o.kept_the_position(), Ok(()));
    }
    // And a device turned over and back while the engine worked has asked for
    // nothing: it is already where it wants to be, and a relayout for that
    // would be seconds paid for a turn that cancelled itself.
    let mut cancelled: turn::Wanted<(usize, usize)> = turn::Wanted::new();
    cancelled.asked(landscape);
    cancelled.asked(portrait);
    assert_eq!(cancelled.take(portrait), None);
}

/// Round 58 item 2, and the claim across `turn.rs` and `geom.rs`: the reader's
/// place survives every one of the four turns this device can make.
///
/// Here rather than in `turn.rs` because the two surfaces are the PANEL'S and
/// not the turn's: `geom.rs` is what lays a page out on 1264 by 1680 and on
/// 1680 by 1264, and the whole of round 58 item 2 rests on the fact that the
/// four rotations present only those two. `libra2-ui/src/orient.rs` cannot be pulled in
/// here - it names `crate::fb` - so the two shapes are spelled from the panel's
/// own resolution, which is where that file gets them too.
#[test]
fn the_readers_place_survives_all_four_turns() {
    // The panel as this device reports it (DEVIATIONS 5942), and the two
    // surfaces its four quarter turns present.
    const PX: usize = 1680;
    const PY: usize = 1264;
    let portrait = (PY, PX);
    let landscape = (PX, PY);
    assert_eq!(portrait, (1264, 1680));
    assert_eq!(landscape, (1680, 1264));

    for was in [portrait, landscape] {
        for now in [portrait, landscape] {
            let kind = turn::kind(was, now);
            // The half turn: the same shape, so no reflow, and a reader's
            // place cannot move because nothing about the book moved.
            if was == now {
                assert_eq!(kind, turn::Kind::Repaint);
                let mut o = turn::Order::new();
                o.did(turn::Step::Panel);
                o.did(turn::Step::Frame);
                assert_eq!(o.kept_the_position(), Ok(()), "{was:?} to {now:?}");
                continue;
            }

            // The quarter turn: a reflow, and the position is an xpointer
            // taken before the surface changes shape and put back after the
            // engine has laid the book out again.
            assert_eq!(kind, turn::Kind::Reflow);
            let mut o = turn::Order::new();
            for s in [
                turn::Step::Position,
                turn::Step::Panel,
                turn::Step::Frame,
                turn::Step::Layout,
                turn::Step::Back,
                turn::Step::Page,
            ] {
                o.did(s);
            }
            assert_eq!(o.kept_the_position(), Ok(()), "{was:?} to {now:?}");

            // And the page as it stood goes into the new surface whole, on
            // paper, with the words the same shape they were.
            let f = turn::fit(was.0, was.1, now.0, now.1);
            assert!(!f.whole(), "a quarter turn cannot fit the page at its own size");
            assert!(f.x + f.w <= now.0 && f.y + f.h <= now.1);
            assert!(
                (f.w * was.1).abs_diff(f.h * was.0) <= was.0.max(was.1),
                "the page kept its proportions to the pixel the floor costs"
            );

            // A highlight on the last line of the old page is still on the
            // page after the turn, and still inside the new surface. The line
            // is `geom.rs`'s own: the body box of the surface it was rendered
            // on, at the shipping typography's 140 px pitch.
            let body = geom::Geom::new(was.0, was.1).body();
            let last = geom::Rect { x: body.x, y: body.bottom() - 140, w: body.w, h: 66 };
            let moved = turn::moved(last, &f);
            assert!(moved.w > 0 && moved.h > 0, "a highlight cannot scale away to nothing");
            assert!(
                moved.right() <= f.x + f.w && moved.bottom() <= f.y + f.h,
                "{moved:?} is outside the page it was made on"
            );
            assert!(moved.right() <= now.0 && moved.bottom() <= now.1);
        }
    }
}

/// Round 58c, and the claim across `turn.rs`, `panel.rs`'s residency floor and
/// this panel's own two surfaces: a book with both of its layouts open turns in
/// one draw whichever way it is turned, and a device without the memory keeps
/// one layout and says so.
///
/// Here rather than in `turn.rs` because the floor is `panel.rs`'s number and
/// the two surfaces are the panel's fact, and because the figures are the
/// device's own: 368,808 kB available with Regime Change and its second layout
/// open, and 42,228 kB resident (`docs/reader/round-58c-two-layouts.md`).
#[test]
fn two_layouts_of_one_book_turn_in_one_draw_both_ways_and_a_full_device_keeps_one() {
    const PX: usize = 1680;
    const PY: usize = 1264;
    let portrait = (PY, PX);
    let landscape = (PX, PY);
    // Use the actual launcher reserve so this scenario cannot drift from it.
    const FLOOR_KB: u64 = libra2_ui::panel::MEMORY_FLOOR_KB;

    // THE DEVICE HAS THE ROOM, measured rather than assumed.
    assert_eq!(turn::room_for_a_second_layout(368_808, FLOOR_KB), Ok(()));

    // ONE DRAW, BOTH WAYS, FOR EVER. The reader starts with the front laid out
    // for portrait and the second document for landscape; every turn swaps
    // them, and the one left behind is still laid out for the surface it was
    // showing, so the turn back is a swap too.
    let mut other = turn::Other::Ready(landscape);
    let mut at = portrait;
    for _ in 0..6 {
        let to = if at == portrait { landscape } else { portrait };
        assert!(other.ready_for(to), "the other layout is not ready for {to:?}");
        let cost = turn::Cost {
            waited_ms: 300,
            // Regime Change's own 2.4 seconds, which is what this device would
            // have paid on every one of these turns before round 58c.
            relayout_ms: Some(2430),
            other_layout_ready: other.ready_for(to),
        };
        assert_eq!(turn::draws(cost), turn::Draws::Once);
        assert_eq!(turn::why(cost), turn::Because::TheOtherLayout);
        // The order that turn keeps is the one draw turn's own: no answering
        // frame, and the position taken before the panel and put back after
        // the layout.
        let mut o = turn::Order::new();
        for step in [
            turn::Step::Position,
            turn::Step::Panel,
            turn::Step::Layout,
            turn::Step::Back,
            turn::Step::Page,
        ] {
            o.did(step);
        }
        assert_eq!(o.kept_the_position(), Ok(()));
        assert!(!o.answered());
        // The document left behind is laid out for the surface just left.
        other = turn::Other::Ready(at);
        at = to;
    }
    assert_eq!(at, portrait);

    // A SETTING CHANGE COSTS THE LAYOUT AND NOT THE DOCUMENT, and until the
    // idle slot has paid it the next turn is the relayout this reader always
    // gave: no page is ever shown in the font the reader has just left.
    // Six turns ends with the front in portrait and the other document laid
    // out for landscape, which is the surface the last turn left.
    assert_eq!(other, turn::Other::Ready(landscape));
    let stale = other.went_stale();
    assert_eq!(stale, turn::Other::Owed(landscape));
    let cost = turn::Cost {
        waited_ms: 300,
        relayout_ms: Some(2430),
        other_layout_ready: stale.ready_for(landscape),
    };
    assert_eq!(turn::draws(cost), turn::Draws::Once);
    assert_eq!(turn::why(cost), turn::Because::ItDoesNot);

    // A DEVICE WITHOUT THE ROOM KEEPS ONE LAYOUT. The worst moment the floor
    // is derived for is a second app being started, and a reader holding two
    // layouts at that moment is the memory the launch wants.
    let tight = FLOOR_KB + turn::SECOND_LAYOUT_KB - 1;
    let why = turn::room_for_a_second_layout(tight, FLOOR_KB).unwrap_err();
    assert!(why.contains("under"), "{why}");
    // Even without a second layout, only the final page is presented.
    let refused = turn::Other::Refused;
    assert!(!refused.ready_for(portrait));
    assert!(!refused.open());
    assert_eq!(refused.work(), None);
    let cost = turn::Cost {
        waited_ms: 300,
        relayout_ms: Some(2430),
        other_layout_ready: refused.ready_for(landscape),
    };
    assert_eq!(turn::draws(cost), turn::Draws::Once);
}

/// Large books must remain ready to reopen, even after the parked settle.
#[test]
fn large_books_keep_reopen_ready_without_speculative_layout() {
    let portrait = (1264, 1680);
    let landscape = (1680, 1264);
    for bytes in [5_191_838, 32_900_000, 433_308_004] {
        for moment in [turn::Moment::TheIdleSlot, turn::Moment::TheParkedWait] {
            assert!(matches!(turn::ask(turn::Other::NotYet, moment, landscape, bytes), turn::Ask::Refuse(_)));
            let stale = turn::Other::Ready(portrait).went_stale();
            assert!(matches!(turn::ask(stale, moment, landscape, bytes), turn::Ask::Drop(_)));
            assert_eq!(turn::ask(turn::Other::Dropped, moment, landscape, bytes), turn::Ask::Nothing);
        }
        // Requested rotation still produces one final page, never a preview
        // at the old dimensions followed by the correctly laid-out page.
        assert_eq!(turn::draws(turn::Cost {
            waited_ms: 300, relayout_ms: Some(3500), other_layout_ready: false,
        }), turn::Draws::Once);
    }
}

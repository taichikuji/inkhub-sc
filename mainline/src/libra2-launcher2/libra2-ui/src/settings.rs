//! Reading settings: what the two pages hold, row by row.
//!
//! Reader round 8. The gear in the top bar dropped a one-line sheet from round
//! 4 to round 7 saying the reading settings were not ready; this is the page
//! it was waiting for, and it is stock's own, measured off `fb-120604` (page 1
//! of 2) and `fb-120625` (page 2 of 2) with the chooser menu off `fb-120817`.
//!
//! # What is in here and what is next door
//!
//! This file is the MEANING: which rows there are, what each one is called,
//! what kind of control it is, which key it takes in `reader.conf` and what
//! words its menu offers. `libra2-ui/src/geom.rs` is the geometry, measured off
//! the same two frames, and `libra2-ui/src/conf.rs` is the file the values live
//! in. Splitting them that way is round 4's own arrangement and its reason: a
//! number cannot be right in one place and wrong in the other if there is only
//! one place for it.
//!
//! # Why this file imports one neighbour
//!
//! `libra2-ui/src/zones.rs`'s reason, with the exception `conf.rs` already makes:
//! the onscreen-controls row IS `zones::Layout`, because a second spelling of
//! the four arrangements would be a second thing to keep right. `zones.rs` is
//! already in the pure set, so `libra2-reader/tests/reader-pure.rs` walks everything below
//! under the crate's ordinary `cargo test`.

use crate::zones::Layout;

/// How often the panel is cleaned, which is stock's `Refresh the screen
/// every:` row and `libra2-reader/src/cadence.rs`'s own number made settable.
///
/// `1 page` to `10 pages`, then `Chapter` (IMG_2510). The survey unit is on
/// **5 pages** in `fb-120625`, where the photographs of 2026-08-29 had it on
/// 1 page; round 4 shipped a constant 6, between stock's range and Plato's 8.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refresh {
    /// Flash after this many partial turns. 1 to 10.
    Pages(u32),
    /// Flash when the chapter changes and not on a count at all.
    Chapter,
}

/// The most pages stock's own menu offers between two flashes.
pub const REFRESH_MAX_PAGES: u32 = 10;

impl Default for Refresh {
    /// The survey unit's own setting, which is what `fb-120625` reads.
    fn default() -> Refresh {
        Refresh::Pages(5)
    }
}

impl Refresh {
    /// The eleven rows of stock's menu, in stock's order.
    pub fn all() -> Vec<Refresh> {
        let mut out: Vec<Refresh> = (1..=REFRESH_MAX_PAGES).map(Refresh::Pages).collect();
        out.push(Refresh::Chapter);
        out
    }

    /// The word the row and the menu draw: `1 page`, `5 pages`, `Chapter`.
    pub fn label(self) -> String {
        match self {
            Refresh::Pages(1) => "1 page".to_string(),
            Refresh::Pages(n) => format!("{n} pages"),
            Refresh::Chapter => "Chapter".to_string(),
        }
    }

    /// The word the file takes: a bare number, or `chapter`.
    pub fn as_str(self) -> String {
        match self {
            Refresh::Pages(n) => n.to_string(),
            Refresh::Chapter => "chapter".to_string(),
        }
    }

    /// A value out of `reader.conf`. Out of range is REPORTED and defaulted,
    /// which is `prefs.rs`'s rule for a file a reader can edit by hand.
    pub fn parse(v: &str, default: Refresh) -> Refresh {
        let v = v.trim();
        if v == "chapter" {
            return Refresh::Chapter;
        }
        match v.parse::<u32>() {
            Ok(n) if (1..=REFRESH_MAX_PAGES).contains(&n) => Refresh::Pages(n),
            _ => {
                say!(
                    "libra2-reader: reader.conf: refresh={v:?} is not 1 to {REFRESH_MAX_PAGES} \
                     or chapter - using {}",
                    default.as_str()
                );
                default
            }
        }
    }
}

/// Which side button turns which way.
///
/// `fb-120604`'s BUTTON CONTROLS band: a drawing of the device with `PREVIOUS`
/// against the upper button and `NEXT` against the lower one, and a two-cell
/// control reading `Default` (selected) and `Inverted`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Buttons {
    /// The upper key is the page before, which is what the drawing labels.
    #[default]
    Default,
    Inverted,
}

impl Buttons {
    pub const ALL: [Buttons; 2] = [Buttons::Default, Buttons::Inverted];

    pub fn label(self) -> &'static str {
        match self {
            Buttons::Default => "Default",
            Buttons::Inverted => "Inverted",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Buttons::Default => "default",
            Buttons::Inverted => "inverted",
        }
    }

    pub fn parse(v: &str) -> Option<Buttons> {
        Buttons::ALL.iter().copied().find(|b| b.as_str() == v.trim())
    }

    /// Does this setting swap the two page keys?
    pub fn swapped(self) -> bool {
        self == Buttons::Inverted
    }
}

/// `Page forward and back by:` (IMG_2512).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TurnBy {
    #[default]
    TapOrSwipe,
    SwipeOnly,
}

impl TurnBy {
    pub const ALL: [TurnBy; 2] = [TurnBy::TapOrSwipe, TurnBy::SwipeOnly];

    pub fn label(self) -> &'static str {
        match self {
            TurnBy::TapOrSwipe => "Tapping or swiping",
            TurnBy::SwipeOnly => "Swiping only",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TurnBy::TapOrSwipe => "tap-or-swipe",
            TurnBy::SwipeOnly => "swipe-only",
        }
    }

    pub fn parse(v: &str) -> Option<TurnBy> {
        TurnBy::ALL.iter().copied().find(|t| t.as_str() == v.trim())
    }

    /// May a tap in a page-turn zone turn a page?
    pub fn taps_turn(self) -> bool {
        self == TurnBy::TapOrSwipe
    }
}

/// What kind of control a row carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// An italic value with a chevron, which drops the menu `fb-120817`
    /// draws.
    Chooser,
    /// A 38 px box and the word `On` beside it. THE WORD DOES NOT CHANGE:
    /// `fb-120625` draws two unticked boxes and both of them still say `On`,
    /// so the box carries the state and the word is a label.
    Check,
    /// The two-cell `Default` / `Inverted` control at the foot of page 1.
    Segment,
    /// The four tap-zone drawings.
    Cells,
    /// A checkbox with the row's own VALUE beside it rather than the word
    /// `On` (round 54).
    ///
    /// One row per dictionary on the Dictionaries page, and the value is the
    /// language pair out of that dictionary's `.ifo`. It is a separate kind
    /// rather than a flag on [`Kind::Check`] because the two draw different
    /// things in the same place, and a boolean on a row would be a second way
    /// to say which.
    Switch,
}

/// One row of the Reading settings pages.
///
/// The order is the order the two frames draw them in, and [`PAGE_1`] and
/// [`PAGE_2`] are the two lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Header,
    Footer,
    Progress,
    Buttons,
    Refresh,
    Orientation,
    Adobe,
    Dark,
    Zones,
    Pinch,
    Brightness,
    TurnBy,
}

/// Page 1: the READING PROGRESS band, then the PAGE APPEARANCE band.
///
/// ROUND 6, 17 SEPTEMBER 2026, AND IT IS THE OPERATOR'S DECISION. Stock draws
/// four bands over two pages and puts BUTTON CONTROLS at the foot of page
/// one; a board with no page key at all therefore had a hole in the middle of
/// its first page. The two bands that are about the PAGE are page one now and
/// the two that are about CONTROLS are page two, with the band that can be
/// absent at the foot of the last page of rows. DEVIATIONS 546 carries the
/// operator's reason; `geom.rs` carries the arithmetic and the proof that
/// every band kept its own measured insides.
///
/// Rows keep their stock order inside their bands: `fb-120604`'s three and
/// then `fb-120625`'s first four.
///
/// The note under `Show book progress bar` is not a row: it takes no press
/// and has no value, and the scene draws it at the row `geom.rs` measures for
/// it.
pub const PAGE_1: [Row; 7] = [
    Row::Header,
    Row::Footer,
    Row::Progress,
    Row::Refresh,
    Row::Orientation,
    Row::Adobe,
    Row::Dark,
];

/// Page 2: the ONSCREEN CONTROLS band, then the BUTTON CONTROLS band.
///
/// `Zones` is the four drawings, which are one row because they are one
/// choice, and `Buttons` is the drawing of the device with its two words and
/// its `Default` / `Inverted` control. Neither has a label; both take a press
/// over their own ink.
pub const PAGE_2: [Row; 5] = [
    Row::Zones,
    Row::Pinch,
    Row::Brightness,
    Row::TurnBy,
    Row::Buttons,
];

/// Page 2 on a board with no page keys at all.
///
/// THE WHOLE BAND GOES, not the drawing alone: the header `BUTTON CONTROLS`,
/// the drawing of the device, the two words called out beside it and the
/// `Default` / `Inverted` control are one thing about one piece of hardware,
/// and the reMarkable 2 has one key on the whole device and it is the power
/// button. A page that kept the band and greyed it would be the greyed
/// styling this UI does not use; a page that kept the header over nothing
/// would be a heading for an empty room.
///
/// AND THE SPACE IT LEAVES IS AT THE FOOT OF THE LAST PAGE OF ROWS, which is
/// the whole point of round 6: page two ends after `Page forward and back by`
/// and the paper under it is empty, where before the hole was in the middle
/// of page one. The page count is unchanged and nothing is renumbered.
pub const PAGE_2_NO_KEYS: [Row; 4] = [
    Row::Zones,
    Row::Pinch,
    Row::Brightness,
    Row::TurnBy,
];

/// How many pages of ROWS the sheet has, before the dictionaries.
///
/// It was the whole count until round 54 gave the sheet a page per screenful
/// of dictionaries. [`pages`] is the whole count now.
pub const PAGES: usize = 2;

/// The first page of dictionaries, 0 based, which is the page after the two
/// stock has.
pub const DICT_PAGE: usize = PAGES;

/// How many dictionary rows one page holds.
///
/// The rows are the sheet's own 101 px rows from its own first row top, and
/// they stop where the page's paper does. It is `geom::SET_P3_ROWS`, named
/// here as well so this file's own arithmetic reads without the geometry, and
/// `the_dictionary_pages_hold_what_the_geometry_says` holds the two together.
pub const DICT_ROWS: usize = crate::geom::SET_P3_ROWS;

/// How many pages the sheet has with `dicts` dictionaries on the shelf.
///
/// Stock's two, then one page per screenful of dictionaries, and never fewer
/// than one dictionary page: a device with no dictionary at all still has a
/// page that says so, because a reader who copied a folder onto the card and
/// spelt it wrong needs somewhere to find out.
pub fn pages(dicts: usize) -> usize {
    PAGES + dicts.div_ceil(DICT_ROWS).max(1)
}

/// Which dictionaries one page of the sheet shows, as a half open range.
///
/// Empty for pages 1 and 2, which carry no dictionary at all.
pub fn dict_slice(dicts: usize, page: usize) -> (usize, usize) {
    let Some(nth) = page.checked_sub(DICT_PAGE) else {
        return (0, 0);
    };
    let start = (nth * DICT_ROWS).min(dicts);
    (start, (start + DICT_ROWS).min(dicts))
}

impl Row {
    pub const ALL: [Row; 12] = [
        Row::Header,
        Row::Footer,
        Row::Progress,
        Row::Buttons,
        Row::Refresh,
        Row::Orientation,
        Row::Adobe,
        Row::Dark,
        Row::Zones,
        Row::Pinch,
        Row::Brightness,
        Row::TurnBy,
    ];

    /// The rows of one page, 0 based, told whether this board has page keys.
    ///
    /// THERE IS NO ONE-ARGUMENT FORM, and that is the point. Page two's last
    /// row - the BUTTON CONTROLS band, its header and its `Default` /
    /// `Inverted` control - is about a piece of hardware, so a board with no
    /// page keys does not have it and `publish_settings` drops the band with
    /// it. A `page(n)` beside this one answered for the Kobo whatever board
    /// was asking, which is the fault round 4 fixed; the obvious name has to
    /// be the one that asks.
    ///
    /// PAGE ONE IS THE SAME ON EVERY BOARD since round 6: its two bands are
    /// about the page, not about the case. What the board decides is whether
    /// page two carries its last band. See [`PAGE_2_NO_KEYS`].
    ///
    /// NOTHING on a dictionary page: those rows are one per dictionary on the
    /// shelf, so they are built by `libra2-reader/src/view.rs` out of the shelf
    /// rather than named by this enum.
    pub fn page_with_keys(page: usize, keys: bool) -> &'static [Row] {
        match (page, keys) {
            (0, _) => &PAGE_1,
            (1, true) => &PAGE_2,
            (1, false) => &PAGE_2_NO_KEYS,
            _ => &[],
        }
    }

    /// The label stock draws on the left of the row, word for word off the two
    /// frames.
    pub fn label(self) -> &'static str {
        match self {
            Row::Header => "Header:",
            Row::Footer => "Footer:",
            Row::Progress => "Show book progress bar:",
            Row::Buttons => "",
            Row::Refresh => "Refresh the screen every:",
            Row::Orientation => "Reading orientation:",
            Row::Adobe => "Publisher page numbers:",
            Row::Dark => "Dark Mode:",
            Row::Zones => "",
            Row::Pinch => "Pinch to adjust font size:",
            Row::Brightness => "Swipe left edge to adjust brightness:",
            Row::TurnBy => "Page forward and back by:",
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            Row::Header | Row::Footer | Row::Refresh | Row::Orientation | Row::TurnBy => {
                Kind::Chooser
            }
            Row::Progress | Row::Adobe | Row::Dark | Row::Pinch | Row::Brightness => Kind::Check,
            Row::Buttons => Kind::Segment,
            Row::Zones => Kind::Cells,
        }
    }

    /// The key this row takes in `reader.conf`, which is also the name the
    /// scene's callbacks carry, so there is one spelling of each row in the
    /// whole round rather than one in the file and one in the .slint.
    pub fn key(self) -> &'static str {
        match self {
            Row::Header => "header",
            Row::Footer => "footer",
            Row::Progress => "progress",
            Row::Buttons => "buttons",
            Row::Refresh => "refresh",
            Row::Orientation => "rotate",
            Row::Adobe => "adobe-pages",
            Row::Dark => "dark",
            Row::Zones => "layout",
            Row::Pinch => "pinch",
            Row::Brightness => "edge-brightness",
            Row::TurnBy => "turn-by",
        }
    }

    pub fn named(name: &str) -> Option<Row> {
        Row::ALL.iter().copied().find(|r| r.key() == name)
    }

    /// Whether this row's own control needs the book laid out again.
    ///
    /// TWO OF THEM DO, from round 56 on, and neither did before: a band that
    /// is turned OFF gives its space to the page, so `Header` and `Footer`
    /// move the top and the foot of the box the engine paginates against
    /// (`libra2-ui/src/geom.rs`'s `Geom::body_in`). Everything else on these two
    /// pages is still about the chrome, the panel or a gesture.
    ///
    /// It is the row and not the value: `pages` to `percent` changes no box,
    /// and the caller compares the two settings either side of the pick rather
    /// than laying a 4,000 page book out again for a word.
    pub fn relayouts(self) -> bool {
        matches!(self, Row::Header | Row::Footer)
    }
}

/// The two band choosers' four values, with the row's own subject in them.
///
/// The FOOTER menu is measured, word for word, off `fb-120817`: `Pages left in
/// book`, `Percent of book read`, `Time remaining in book`, `Off`. The HEADER
/// menu is not in the survey - `docs/reader-survey/photos.md` records
/// IMG_2507 as the frame that has it and it is not in the pixel-exact set -
/// but the row itself reads `Pages left in chapter` on both frames, so the
/// four are the same four with the chapter as their subject. That is composed
/// here rather than presented as a measurement, exactly as round 4 composed
/// `Percent` for the bands themselves.
pub fn band_labels(chapter: bool) -> [String; 4] {
    let subject = if chapter { "chapter" } else { "book" };
    [
        format!("Pages left in {subject}"),
        format!("Percent of {subject} read"),
        format!("Time remaining in {subject}"),
        "Off".to_string(),
    ]
}

/// The four arrangements the drawings on page 2 stand for.
///
/// It is `zones::Layout::ALL` and not a second list: the row IS the layout,
/// and a second spelling of the four would be a second thing to keep right.
pub const ZONE_LAYOUTS: [Layout; 4] = Layout::ALL;

/// The three words the Reading orientation menu offers (IMG_2511).
///
/// They are the rotate menu's own three, and `conf.rs` holds them to
/// `Rotate::ALL` so a rename in either cannot leave the reading view and the
/// settings page offering different words for the same choice.
pub const ORIENTATION_LABELS: [&str; 3] = ["Auto rotate", "Portrait", "Landscape"];

/// Explain the fallback when a book has no usable chapter boundaries.
pub const PROGRESS_NOTE: &str =
    "If chapter progress is unavailable, the indicator shows your position in the whole book.";

/// Explain what the tap-zone diagrams control.
pub const ZONES_NOTE: &str =
    "Pick a tap layout for turning pages and opening the reading controls.";

/// The two words called out beside the drawing of the device.
pub const BUTTON_UPPER: &str = "PREVIOUS";
pub const BUTTON_LOWER: &str = "NEXT";

/// Bold Title Case section headings, drawn on paper without a grey block.
pub const BAND_PROGRESS: &str = "Reading Progress";
pub const BAND_BUTTONS: &str = "Button Controls";
pub const BAND_APPEARANCE: &str = "Page Appearance";
pub const BAND_ONSCREEN: &str = "Onscreen Controls";
/// The band over the dictionaries (round 54). OURS: stock's own Language and
/// dictionaries page is not in the survey, so there is nothing to copy.
pub const BAND_DICTIONARIES: &str = "Dictionaries";

/// The key prefix a dictionary row's press carries.
///
/// `dictionary:` and then the folder's own name, because the folder is what
/// `reader.conf` switches off by and a second naming of it would be a second
/// thing to keep right. The rest of the keys on this sheet are
/// [`Row::key`]'s, and none of them can begin with this.
pub const DICT_KEY: &str = "dictionary:";

/// The key for one folder, and the folder out of one key.
pub fn dict_key(folder: &str) -> String {
    format!("{DICT_KEY}{folder}")
}

pub fn dict_folder(key: &str) -> Option<&str> {
    key.strip_prefix(DICT_KEY)
}

/// The note on a dictionary page with nothing on it, which is what a device
/// with no dictionary at all shows.
///
/// It names the folder rather than apologising, because the reader who needs
/// this line is the reader who has just copied one onto the card and spelt it
/// wrong. OURS.
pub const NO_DICTIONARIES: &str =
    "No dictionaries yet. Put each one in its own folder under dict on the card, with its .ifo, \
     .idx and .dict or .dict.dz together, and it will be here the next time a book is opened.";

/// The sheet's own heading and the word beside the page number.
pub const TITLE: &str = "Settings";
pub const HEADING: &str = "Reading settings";

/// `Page 1 of 2`, italic, at the right of the heading row.
///
/// `of` is the whole count, which is `pages(dicts)` from round 54 on: a
/// device with two dictionary pages says `Page 1 of 4`.
pub fn page_of(page: usize, pages: usize) -> String {
    format!("Page {} of {}", page + 1, pages.max(1))
}

/// The word beside a checkbox, which does not change with the box.
pub const CHECK_WORD: &str = "On";

/// What a row that has no page list says instead of a value.
///
/// Publisher references require a valid page list. Without one the row is
/// informational only, with no checkbox and no press handler.
pub const NO_PAGE_LIST: &str = "Not supplied";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_pages_are_the_four_bands_row_for_row() {
        // ROUND 6, AND THE ROWS ARE STILL THE FRAMES'. What moved is which
        // page each BAND is on; inside a band the rows are in stock's own
        // order, word for word off `fb-120604` and `fb-120625`.
        //
        // Page one: READING PROGRESS, then PAGE APPEARANCE.
        assert_eq!(PAGE_1.len(), 7);
        let one: Vec<&str> = PAGE_1.iter().map(|r| r.label()).collect();
        assert_eq!(one[0], "Header:");
        assert_eq!(one[1], "Footer:");
        assert_eq!(one[2], "Show book progress bar:");
        assert_eq!(one[3], "Refresh the screen every:");
        assert_eq!(one[4], "Reading orientation:");
        assert_eq!(one[5], "Publisher page numbers:");
        assert_eq!(one[6], "Dark Mode:");

        // Page two: ONSCREEN CONTROLS, then BUTTON CONTROLS.
        assert_eq!(PAGE_2.len(), 5);
        let two: Vec<&str> = PAGE_2.iter().map(|r| r.label()).collect();
        assert_eq!(two[0], "", "the four drawings carry no label of their own");
        assert_eq!(two[1], "Pinch to adjust font size:");
        assert_eq!(two[2], "Swipe left edge to adjust brightness:");
        assert_eq!(two[3], "Page forward and back by:");
        assert_eq!(two[4], "", "and neither does the drawing of the device");
        assert_eq!(PAGE_2[4], Row::Buttons);
        assert_eq!(PAGE_2[4].kind(), Kind::Segment);

        // Every row is on exactly one page and every one of the twelve is on
        // one of the two.
        for row in Row::ALL {
            let on_1 = PAGE_1.contains(&row);
            let on_2 = PAGE_2.contains(&row);
            assert!(on_1 ^ on_2, "{row:?} is on {} pages", on_1 as u8 + on_2 as u8);
        }
        assert_eq!(Row::page_with_keys(0, true), &PAGE_1);
        assert_eq!(Row::page_with_keys(1, true), &PAGE_2);
        assert_eq!(PAGES, 2, "nothing is renumbered");
        assert_eq!(DICT_PAGE, 2);
        assert_eq!(page_of(0, 2), "Page 1 of 2");
        assert_eq!(page_of(1, 2), "Page 2 of 2");
    }

    #[test]
    fn a_board_with_no_page_keys_loses_the_band_and_nothing_else() {
        // THE LAST ROW OF PAGE TWO AND NO OTHER, which is the round 6 point:
        // the space the band leaves is at the foot of the last page of rows
        // rather than in the middle of the first page. Page one is the same
        // seven rows on every board, page two keeps its first four, and the
        // page numbering is the same numbering.
        assert_eq!(Row::page_with_keys(0, true), &PAGE_1);
        assert_eq!(Row::page_with_keys(0, false), &PAGE_1,
            "page one is the same on every board now");
        assert_eq!(Row::page_with_keys(1, true), &PAGE_2);
        assert_eq!(Row::page_with_keys(1, false), &PAGE_2_NO_KEYS);
        assert_eq!(&PAGE_2[..4], &PAGE_2_NO_KEYS[..]);
        assert_eq!(PAGE_2[4], Row::Buttons);
        assert!(!PAGE_2_NO_KEYS.contains(&Row::Buttons));
        // Every other page is still nobody's: the dictionaries are built from
        // the shelf, not from this enum, on every board.
        assert!(Row::page_with_keys(DICT_PAGE, false).is_empty());
        assert!(Row::page_with_keys(DICT_PAGE, true).is_empty());
        // And the row is the only one of the twelve that a board can lack.
        for row in Row::ALL {
            if row == Row::Buttons { continue; }
            assert!(
                PAGE_1.contains(&row) || PAGE_2_NO_KEYS.contains(&row),
                "{row:?} went missing with the band"
            );
        }
    }

    #[test]
    fn every_row_has_a_key_and_no_two_share_one() {
        let mut keys: Vec<&str> = Row::ALL.iter().map(|r| r.key()).collect();
        keys.sort_unstable();
        let before = keys.len();
        keys.dedup();
        assert_eq!(keys.len(), before, "two rows share a key");
        for row in Row::ALL {
            assert_eq!(Row::named(row.key()), Some(row));
        }
        assert_eq!(Row::named("nothing-of-the-kind"), None);
        // The orientation row takes the key the rotate menu already writes, so
        // the two controls are one setting rather than two.
        assert_eq!(Row::Orientation.key(), "rotate");
    }

    #[test]
    fn the_footer_menu_is_fb_120817_word_for_word() {
        let book = band_labels(false);
        assert_eq!(book[0], "Pages left in book");
        assert_eq!(book[1], "Percent of book read");
        assert_eq!(book[2], "Time remaining in book");
        assert_eq!(book[3], "Off");
        // And the header's is the same four about the chapter, which is
        // composed and not measured.
        let chapter = band_labels(true);
        assert_eq!(chapter[0], "Pages left in chapter");
        assert_eq!(chapter[2], "Time remaining in chapter");
        assert_eq!(chapter[3], "Off");
    }

    #[test]
    fn the_refresh_menu_is_one_to_ten_pages_and_then_chapter() {
        let all = Refresh::all();
        assert_eq!(all.len(), 11);
        assert_eq!(all[0].label(), "1 page", "singular on the first row only");
        assert_eq!(all[1].label(), "2 pages");
        assert_eq!(all[9].label(), "10 pages");
        assert_eq!(all[10], Refresh::Chapter);
        assert_eq!(all[10].label(), "Chapter");
        // The survey unit's own setting is what a fresh file gets.
        assert_eq!(Refresh::default(), Refresh::Pages(5));
        // Round trip through the file, and a hand edit that is out of range is
        // reported and defaulted rather than becoming a number.
        for r in Refresh::all() {
            assert_eq!(Refresh::parse(&r.as_str(), Refresh::Pages(1)), r);
        }
        assert_eq!(Refresh::parse("0", Refresh::Pages(5)), Refresh::Pages(5));
        assert_eq!(Refresh::parse("11", Refresh::Pages(5)), Refresh::Pages(5));
        assert_eq!(Refresh::parse("never", Refresh::Chapter), Refresh::Chapter);
    }

    #[test]
    fn the_two_two_cell_settings_round_trip_and_say_what_they_do() {
        assert_eq!(Buttons::default(), Buttons::Default);
        assert!(!Buttons::Default.swapped());
        assert!(Buttons::Inverted.swapped());
        for b in Buttons::ALL {
            assert_eq!(Buttons::parse(b.as_str()), Some(b));
        }
        assert_eq!(Buttons::parse("upside-down"), None);
        assert_eq!(Buttons::Default.label(), "Default");
        assert_eq!(Buttons::Inverted.label(), "Inverted");

        assert_eq!(TurnBy::default(), TurnBy::TapOrSwipe);
        assert!(TurnBy::TapOrSwipe.taps_turn());
        assert!(!TurnBy::SwipeOnly.taps_turn(), "and this is the whole of the row");
        for t in TurnBy::ALL {
            assert_eq!(TurnBy::parse(t.as_str()), Some(t));
        }
        assert_eq!(TurnBy::TapOrSwipe.label(), "Tapping or swiping");
        assert_eq!(TurnBy::SwipeOnly.label(), "Swiping only");
    }

    #[test]
    fn the_four_drawings_row_is_the_layout_zones_already_has() {
        assert_eq!(Row::Zones.kind(), Kind::Cells);
        assert_eq!(Row::Zones.key(), "layout");
        assert_eq!(ZONE_LAYOUTS.len(), 4, "four drawings, four arrangements");
        assert_eq!(ZONE_LAYOUTS[0], Layout::Thirds);
    }

    #[test]
    fn only_the_two_bands_lay_the_book_out_again() {
        // Round 56: a band that is off gives its space to the page, so the two
        // choosers move the page box and everything else on these two pages is
        // still a chrome repaint.
        for row in Row::ALL {
            let wants = matches!(row, Row::Header | Row::Footer);
            assert_eq!(row.relayouts(), wants, "{row:?}");
        }
    }

    #[test]
    fn the_help_explains_the_progress_fallback_and_tap_layout() {
        assert!(PROGRESS_NOTE.contains("chapter progress is unavailable"));
        assert!(PROGRESS_NOTE.ends_with("whole book."));
        assert!(ZONES_NOTE.contains("tap layout"));
        assert!(ZONES_NOTE.ends_with("reading controls."));
        // And neither carries an em-dash, which is this repository's rule for
        // every shipping string.
        for s in [PROGRESS_NOTE, ZONES_NOTE, NO_PAGE_LIST, NO_DICTIONARIES] {
            assert!(!s.contains('\u{2014}'), "{s}");
        }
    }

    // -----------------------------------------------------------------------
    // ROUND 54: the Dictionaries pages

    /// The sheet grows a page per screenful of dictionaries, and never fewer
    /// than one: a device with none still has the page that says where to put
    /// them.
    #[test]
    fn the_sheet_grows_a_page_for_every_screenful_of_dictionaries() {
        assert_eq!(pages(0), 3, "stock's two and the page that says there are none");
        assert_eq!(pages(1), 3);
        assert_eq!(pages(DICT_ROWS), 3, "a full page is still one page");
        assert_eq!(pages(DICT_ROWS + 1), 4);
        assert_eq!(pages(2 * DICT_ROWS + 1), 5);

        // And the label counts the whole sheet.
        assert_eq!(page_of(0, pages(0)), "Page 1 of 3");
        assert_eq!(page_of(2, pages(0)), "Page 3 of 3");
        assert_eq!(page_of(3, pages(DICT_ROWS + 1)), "Page 4 of 4");
    }

    /// Which dictionaries a page shows, with none on stock's own two.
    #[test]
    fn every_dictionary_is_on_exactly_one_page() {
        assert_eq!(dict_slice(5, 0), (0, 0), "page 1 carries no dictionary");
        assert_eq!(dict_slice(5, 1), (0, 0), "and nor does page 2");
        assert_eq!(dict_slice(5, DICT_PAGE), (0, 5));
        assert_eq!(dict_slice(0, DICT_PAGE), (0, 0), "an empty shelf is an empty page");

        // A shelf longer than a page is cut at the page and nothing is lost or
        // shown twice.
        let many = 2 * DICT_ROWS + 3;
        let mut seen: Vec<usize> = Vec::new();
        for page in DICT_PAGE..pages(many) {
            let (start, end) = dict_slice(many, page);
            assert!(end - start <= DICT_ROWS, "page {page} shows {} rows", end - start);
            seen.extend(start..end);
        }
        assert_eq!(seen, (0..many).collect::<Vec<_>>());
    }

    /// The key a row's press carries names one folder and comes back as it.
    #[test]
    fn a_dictionary_rows_key_names_its_folder_and_no_other_row_takes_one() {
        assert_eq!(dict_key("wordnet"), "dictionary:wordnet");
        assert_eq!(dict_folder(&dict_key("a folder with spaces")), Some("a folder with spaces"));
        assert_eq!(dict_folder("header"), None);
        // No named row's key can be read as a dictionary's, which is what
        // keeps `libra2-reader/src/app.rs`'s one test on the key sound.
        for row in Row::ALL {
            assert_eq!(dict_folder(row.key()), None, "{row:?}");
            assert!(Row::named(&dict_key("x")).is_none());
        }
    }

    /// The two spellings of how many rows a page holds are one number.
    #[test]
    fn the_dictionary_pages_hold_what_the_geometry_says() {
        assert_eq!(DICT_ROWS, crate::geom::SET_P3_ROWS);
        assert_eq!(DICT_PAGE, crate::geom::SET_DICT_PAGE);
        assert!(DICT_ROWS >= 8, "a page that held fewer would be a page nobody wanted");
    }
}

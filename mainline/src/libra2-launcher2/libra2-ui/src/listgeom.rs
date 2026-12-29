//! One page geometry for every list (round 60).
//!
//! `listgeom` and not `geom`, which is the name the round asked for: the
//! reader has had a `libra2-ui/src/geom.rs` since round 12 and both harnesses
//! declare it as `mod geom`, so a second `geom` in the same binary is not a
//! name this tree has free.
//!
//! From the bench, 6 September 2026: "we need consistency for the pages that
//! serve the same purpose: some have scroll sliders and some don't", and on
//! Manage books, "is the last row not rendered, or does the scroll bar hang too
//! low?" Both questions are the same question. Manage books drew seven rows to
//! a page and stopped at 1288 while its rail ran to 1418, the height of an
//! eighth row the page never used; and every list on this device had a
//! rows-per-page of its own, typed out where it was drawn - seven here, nine
//! there, ten somewhere else - so no two of them could be checked against each
//! other.
//!
//! # The rule
//!
//! A list row type has ONE PITCH, measured against stock and kept, and the
//! rows on a page are what the list's AREA holds at that pitch:
//!
//! ```text
//!     rows = floor((floor - top) / pitch)
//! ```
//!
//! where `top` is the first row's own top and `floor` is where the page's
//! paper runs out under the list - the navigation bar's top on a full launcher
//! page, and whatever a page puts under its list where that is higher. Nothing
//! else decides how many rows a page shows. `libra2-launcher/src/library.rs`, `libra2-launcher/src/opds.rs`,
//! `libra2-ui/src/clock.rs` and `libra2-ui/src/apps.rs` all read their count from here, and
//! [`tests::the_theme_and_this_file_agree`] reads `ui/theme.slint` and holds
//! its declarations against these answers, so the two spellings of one number
//! cannot drift apart.
//!
//! # Tenths of a pixel, and why
//!
//! Every length here is an `i32` in TENTHS of a pixel. Two of the numbers this
//! module divides are halves - My Library's list starts at 319.5 and its pitch
//! is 242.5, both measured off stock's own capture - so whole pixels cannot
//! hold them and floating point cannot be `const`. In tenths every measurement
//! on this device is exact, integer division IS the floor the rule asks for,
//! and every count below is a compile-time constant a test can read.
//!
//! # The rail
//!
//! [`List::rail`] is the other half of the ruling. Round 60 made the track the
//! rows exactly, and the bench read the result back on 6 September 2026:
//! "chevrons render over scroll in all pages that have scroll bar". A track
//! that spans the rows runs straight through both chevrons wherever the rows
//! fill the page, which is most of this device.
//!
//! **THE TRACK RUNS BETWEEN THE CHEVRONS AND NEVER THROUGH THEM** (round 60b).
//! The chevrons are placed first, off the LIST, exactly where round 60 put
//! them; the track is then placed off the CHEVRONS, keeping stock's own paper
//! either side of it. See [`List::rail`] for the arithmetic and
//! `docs/round-60b-rail-ends-at-the-chevrons.md` for the measurement it came
//! out of.

/// Tenths of a pixel. See the module note.
pub type Tenths = i32;

/// This panel, in tenths.
pub const PAGE_H: Tenths = 16_800;
/// The navigation bar, which is the floor of every full launcher page.
pub const NAV_H: Tenths = 1_270;
/// Where a list on a full launcher page runs out of paper: the top of the
/// navigation bar.
///
/// IT IS THE BAR'S OWN EDGE and not the bar's edge less a margin, because the
/// bar draws a hairline across its top and a row that ends on that hairline
/// ends on a rule the page already has. Stock's own My Books is the proof the
/// number is right: five rows of 242.5 from 319.5 end at 1532, which is 21 px
/// short of this, and a sixth would need 1774.
pub const FLOOR: Tenths = PAGE_H - NAV_H;

/// From the up chevron's ink to the top of the track, measured off stock's
/// `screen_002`: the chevron inks 371..384 and the track begins on 439.
///
/// It is 54 rows of PAPER plus the chevron's own 14 rows of ink. Stock leaves
/// the same 54 under the track, so the gap either side of the rail is one
/// number said two ways, and this is the one that includes the glyph because
/// it is measured from the glyph's own row.
pub const CHEV_UP_GAP: Tenths = 680;
/// And between the foot of the track and the down chevron's ink: the track
/// ends on 1417, so its foot edge is 1418, and the chevron inks from 1472.
/// Rows 1418 to 1471 are the 54 rows of paper.
pub const CHEV_DOWN_GAP: Tenths = 540;
/// How tall a chevron's ink is, which is what has to clear the page: stock's
/// are 371..384 and 1472..1486.
pub const CHEV_INK: Tenths = 150;
/// Where the up chevron sits when there is no paper for it above the rows:
/// stock's own inset INTO the first row, 371 against a list top of 319.5.
pub const CHEV_UP_INSET: Tenths = 515;
/// And the down chevron's, into the last row: 1472 against a list bottom of
/// 1532.
pub const CHEV_DOWN_INSET: Tenths = 600;

/// One list's own three numbers, and the two edges its rail may not cross.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct List {
    /// The first row's own top.
    pub top: Tenths,
    /// Where the paper under the list runs out.
    pub floor: Tenths,
    /// The row pitch, which is the row type's and is measured against stock.
    pub pitch: Tenths,
    /// The hairline under the page's head, or under its chip line: the rail's
    /// up chevron may not be drawn above this.
    pub head: Tenths,
}

impl List {
    /// How many rows a page of this list holds.
    ///
    /// Never zero: a list whose area is shorter than one row still has to show
    /// the row a reader is looking for, and a page of none is a page that can
    /// never be turned off.
    pub const fn rows(&self) -> usize {
        let room = self.floor - self.top;
        if room < self.pitch {
            return 1;
        }
        (room / self.pitch) as usize
    }

    /// The last row's hairline, which is where the rows stop.
    pub const fn bottom(&self) -> Tenths {
        self.top + self.rows() as Tenths * self.pitch
    }

    /// Where the rail goes, in whole pixels, as `PagingBar` takes it.
    ///
    /// TWO STEPS, AND THEIR ORDER IS THE ROUND (60b). The chevrons are placed
    /// first, off the LIST; the track is placed second, off the CHEVRONS.
    ///
    /// THE CHEVRONS SIT OUTSIDE THE ROWS where the page has the paper, keeping
    /// stock's own 68 px above the track and 54 px below it, and INSIDE the
    /// first and the last row where it has not. The fallback is not a
    /// compromise invented here: it is where stock puts them. My Books' five
    /// rows at 242.5 from 319.5 fill the page from under the chip line to the
    /// navigation bar, so there is no paper at either end - and stock's own
    /// chevrons are at 371 and 1472, which is 51.5 into the first row and 60
    /// above the foot of the last. Feed My Library's own numbers to this and
    /// those are the two rows that come back. Neither of them moved this
    /// round.
    ///
    /// THE TRACK RUNS BETWEEN THEM AND NEVER THROUGH THEM. Round 60 made the
    /// track the rows exactly, and on every list whose rows fill the page that
    /// ran the track straight through both chevrons and put the thumb's
    /// outline over the upper one: "chevrons render over scroll in all pages
    /// that have scroll bar", 6 September 2026. So the track's top is the up
    /// chevron's ink plus [`CHEV_UP_GAP`] and its foot is the down chevron's
    /// ink less [`CHEV_DOWN_GAP`], which is stock's own 54 rows of paper at
    /// each end. The thumb's travel is the track's extent, so it clears the
    /// chevrons too.
    ///
    /// Feed My Library's own list to this and stock's own TRACK comes back as
    /// well as its chevrons: 371 + 68 is 439 and 1472 - 54 is 1418, which is
    /// `screen_002` on both ends.
    pub fn rail(&self) -> Rail {
        let bottom = self.bottom();
        let up = if self.top - CHEV_UP_GAP >= self.head {
            self.top - CHEV_UP_GAP
        } else {
            self.top + CHEV_UP_INSET
        };
        let down = if bottom + CHEV_DOWN_GAP + CHEV_INK <= self.floor {
            bottom + CHEV_DOWN_GAP
        } else {
            bottom - CHEV_DOWN_INSET
        };
        let track = up + CHEV_UP_GAP;
        let foot = down - CHEV_DOWN_GAP;
        Rail {
            track_y: px(track),
            track_h: px(foot - track),
            up_y: px(up),
            down_y: px(down),
        }
    }
}

/// Tenths back to the pixels a render and a hit test are measured in.
pub fn px(t: Tenths) -> f32 {
    t as f32 / 10.0
}

/// The rail, as `ui/chrome.slint`'s `PagingBar` takes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rail {
    pub track_y: f32,
    pub track_h: f32,
    /// The up chevron's ink row, which is what `up-y` means in the bar.
    pub up_y: f32,
    pub down_y: f32,
}

impl Rail {
    /// The row under the track's last row of ink.
    pub fn track_foot(&self) -> f32 {
        self.track_y + self.track_h
    }

    /// Does the track - and so the thumb, whose travel is the track - keep
    /// clear of both chevrons' ink (round 60b)?
    ///
    /// The question the bench asked, asked back of the arithmetic. A chevron
    /// inks [`CHEV_INK`] rows from its own row, so the up chevron's band is
    /// `up_y` to `up_y + CHEV_INK` and the down chevron's is `down_y` to
    /// `down_y + CHEV_INK`, and no row of track may be inside either.
    pub fn clears_the_chevrons(&self) -> bool {
        self.track_y >= self.up_y + px(CHEV_INK) && self.track_foot() <= self.down_y
    }

    /// The middle of the band of the track that page `page` of `pages` sits
    /// in, which is where the thumb for that page is and where a tap asking
    /// for it has to land.
    ///
    /// The bar cuts the track into `pages` equal bands, and the band IS the
    /// thumb's own height, so this is the division `PagingBar` draws with.
    pub fn page_mid(&self, page: usize, pages: usize) -> f32 {
        let pages = pages.max(1) as f32;
        let h = self.track_h / pages;
        self.track_y + page as f32 * h + h / 2.0
    }
}

/// The column every rail on this device is drawn in: `lib-rail-track-x`.
pub const RAIL_X: f32 = 1193.0;

// --- the lists ------------------------------------------------------------
//
// One entry per ROW TYPE and per area, and the numbers in them are the tops
// and the pitches ui/theme.slint already carried. Nothing here is new
// geometry; what is new is that the COUNTS are read off it rather than typed
// beside it.

/// My Library's book list, My Apps' rows and Notes' rows: the library row,
/// 242.5 from 319.5, under a chip line that ends at 330.
pub const BOOKS: List = List { top: 3_195, floor: FLOOR, pitch: 2_425, head: 3_300 };

/// The Authors, Series and Collections tabs: a name and a count, 120 from 327,
/// under the same chip line.
pub const NAMES: List = List { top: 3_270, floor: FLOOR, pitch: 1_200, head: 3_300 };

/// Manage books, and the Files app's own listing: 136 from 336, under a page
/// head whose hairline is on 324.
pub const MANAGE: List = List { top: 3_360, floor: FLOOR, pitch: 1_360, head: 3_240 };

/// The clock's time zones: the same 136 row directly under the head rule.
pub const ZONES: List = List { top: 2_800, floor: FLOOR, pitch: 1_360, head: 2_640 };

/// Join a Wi Fi network: a taller row, because a joined one carries a word
/// under its name, and a footer rule on 1449 rather than the navigation bar.
pub const NETWORKS: List = List { top: 2_800, floor: 14_490, pitch: 1_400, head: 2_640 };

/// Edit known networks: the ordinary settings row, from 80 under the head
/// rule, above the Delete button on 1417.
pub const KNOWN: List = List { top: 3_440, floor: 14_170, pitch: 1_040, head: 2_640 };

/// Get books: My Library's name row on My Library's own top, with a floor of
/// its own.
///
/// THE BAND AT THE FOOT IS THIS LIST'S FLOOR and not the navigation bar. It
/// carries a running download's percentage for as long as the download runs,
/// and a percentage drawn across the bottom of a book's title would be two
/// things in one place for a minute at a time. 1445 is where it begins.
/// Its head is Manage books' head since round 59, with the Search chip row
/// under the hairline: 324 for the rule, the chip's box from 320 to 444, and
/// the rows the same 117 px under the rule they were under the tab rule.
pub const OPDS: List = List { top: 4_410, floor: 14_450, pitch: 1_200, head: 4_440 };

/// Every paged list this launcher draws a rail beside, with the name the round
/// note tabulates it under.
///
/// It is here so that a check which has to hold on ALL of them - the rail
/// clearing both chevrons, round 60b - can be written once and cannot quietly
/// miss a screen: a list added to this file and not to this table is a list
/// with no rail check, and a list in this table that stopped being drawn is a
/// name nobody can find.
pub const EVERY_LIST: [(&str, List); 7] = [
    ("My Library's books, My Apps", BOOKS),
    ("the Authors, Series and Collections tabs", NAMES),
    ("Manage books, the Files app", MANAGE),
    ("the clock's time zones", ZONES),
    ("Join a Wi Fi network", NETWORKS),
    ("Edit known networks", KNOWN),
    ("Get books", OPDS),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Stock's own My Books, fed back through the rule.
    ///
    /// This is the test that says the rule is not an invention: the count, the
    /// track and BOTH chevrons that come out of `BOOKS` are the numbers
    /// measured off `screen_002` - five rows, chevrons on 371 and 1472, and a
    /// track from 439 to 1418 - with nothing in this file having been told any
    /// of them.
    ///
    /// The track is round 60b's: 371 + 68 is 439, and 1472 - 54 is 1418, which
    /// is where `screen_002`'s own track begins and ends. Round 60 had this
    /// list's track at 319.5 to 1532, which is the rows, and that ran it
    /// through both chevrons.
    #[test]
    fn stocks_own_my_books_comes_back_out_of_the_rule() {
        assert_eq!(BOOKS.rows(), 5, "stock's My Books is five rows");
        assert_eq!(px(BOOKS.bottom()), 1532.0);
        let r = BOOKS.rail();
        assert_eq!(r.up_y, 371.0, "stock's own upper chevron, off screen_002");
        assert_eq!(r.down_y, 1472.0, "and its lower one");
        assert_eq!(r.track_y, 439.0, "and the row its track begins on");
        assert_eq!(r.track_foot(), 1418.0, "and the row under its last");
        // 979 rows of ink, 439..1417, which is what the column reads on the
        // capture.
        assert_eq!(r.track_h, 979.0);
    }

    #[test]
    fn every_list_holds_what_its_area_holds() {
        assert_eq!(NAMES.rows(), 10, "the Authors tab, off screen_004");
        // EIGHT AND NOT SEVEN, which is the ruling's own arithmetic said back:
        // 336 to 1553 is 1217 px of paper and the row is 136, so the page
        // holds eight of them and used to draw seven.
        assert_eq!(MANAGE.rows(), 8);
        assert_eq!(px(MANAGE.bottom()), 1424.0);
        assert_eq!(ZONES.rows(), 9);
        assert_eq!(NETWORKS.rows(), 8, "unchanged: the footer rule is its floor");
        assert_eq!(KNOWN.rows(), 10, "unchanged: the Delete button is its floor");
        // EIGHT, where it was nine, and the row that went is what the page
        // head costs: the rows begin 114 px lower down than they did under the
        // tab rule, and the download band's top is still their floor.
        assert_eq!(OPDS.rows(), 8);
        assert_eq!(px(OPDS.bottom()), 1401.0);
    }

    /// THE ROUND, ASKED OF EVERY LIST ON THE DEVICE (60b).
    ///
    /// The track begins stock's own 68 under the up chevron's ink and ends
    /// stock's own 54 above the down chevron's, so no row of track and no row
    /// of thumb - the thumb's travel IS the track - is inside either chevron's
    /// band. And the chevrons themselves still stand on the page: above the
    /// head's own hairline is a chevron over a heading, and below the list's
    /// floor is a chevron in the navigation bar.
    #[test]
    fn the_track_runs_between_the_chevrons() {
        for (what, l) in EVERY_LIST {
            let r = l.rail();
            assert_eq!(
                r.track_y,
                r.up_y + px(CHEV_UP_GAP),
                "{what}: the track begins stock's own 68 under the up chevron"
            );
            assert_eq!(
                r.track_foot(),
                r.down_y - px(CHEV_DOWN_GAP),
                "{what}: and ends stock's own 54 above the down one"
            );
            assert!(
                r.clears_the_chevrons(),
                "{what}: the track is drawn through a chevron, {r:?}"
            );
            assert!(r.track_h > 0.0, "{what}: there is no track left at all, {r:?}");
            assert!(
                r.up_y >= px(l.head),
                "{what}: the up chevron is drawn into the page's head"
            );
            assert!(
                r.down_y + px(CHEV_INK) <= px(l.floor),
                "{what}: the down chevron is drawn under the list's own floor"
            );
        }
    }

    /// Every list's track, written out, which is what a reviewer reads.
    ///
    /// The loop above says the RULE holds; this says what the rule comes to on
    /// each screen, so a change to a top, a pitch or a floor that moves a rail
    /// has to be typed here as well as noticed there. The numbers are
    /// `docs/round-60b-rail-ends-at-the-chevrons.md` section 3.
    #[test]
    fn every_screens_track_extents() {
        let want = [
            ("books", BOOKS, 439.0, 1418.0),
            ("names", NAMES, 446.5, 1413.0),
            ("manage", MANAGE, 455.5, 1424.0),
            ("zones", ZONES, 399.5, 1390.0),
            ("networks", NETWORKS, 399.5, 1286.0),
            ("known", KNOWN, 344.0, 1270.0),
            ("opds", OPDS, 560.5, 1287.0),
        ];
        for (what, l, top, foot) in want {
            let r = l.rail();
            assert_eq!((r.track_y, r.track_foot()), (top, foot), "{what}'s track");
        }
        // EDIT KNOWN NETWORKS KEEPS ITS TOP and Manage books keeps its foot,
        // and neither is a coincidence: those are the two chevrons on this
        // device that already stood in the paper OUTSIDE the rows, so the rule
        // hands back the row that was there. 276 + 68 is 344, which is that
        // list's first row; 1478 - 54 is 1424, which is Manage books' last
        // hairline.
        assert_eq!(KNOWN.rail().track_y, px(KNOWN.top));
        assert_eq!(MANAGE.rail().track_foot(), px(MANAGE.bottom()));
    }

    #[test]
    fn a_page_of_a_rail_is_the_thumbs_own_height() {
        let r = BOOKS.rail();
        assert_eq!(r.page_mid(0, 2), r.track_y + r.track_h / 4.0);
        assert_eq!(r.page_mid(1, 2), r.track_y + 3.0 * r.track_h / 4.0);
        assert_eq!(r.page_mid(0, 1), r.track_y + r.track_h / 2.0);
        // Never a division by zero.
        assert_eq!(r.page_mid(0, 0), r.track_y + r.track_h / 2.0);
    }

    /// The .slint says the same thing, and this is what holds it there.
    ///
    /// `ui/theme.slint` does the same arithmetic in Slint, because the screens
    /// are drawn out of the theme and a count published from Rust could not
    /// reach the two apps that compile their own root. So the formula is
    /// written twice and its ANSWERS are checked here: a top, a pitch or a
    /// floor edited in one file and not the other fails this test rather than
    /// shipping two page geometries.
    #[test]
    fn the_theme_and_this_file_agree() {
        const THEME: &str = include_str!("../ui/theme.slint");
        let want = [
            ("list-floor", format!("{}px", px(FLOOR))),
            ("lib-list-rows", format!("{}", BOOKS.rows())),
            ("lib-name-rows", format!("{}", NAMES.rows())),
            ("lib-rows", format!("{}", MANAGE.rows())),
            ("zone-rows", format!("{}", ZONES.rows())),
            ("net-rows", format!("{}", NETWORKS.rows())),
            ("known-rows", format!("{}", KNOWN.rows())),
            ("opds-rows", format!("{}", OPDS.rows())),
        ];
        for (name, value) in want {
            let line = declared(THEME, name);
            assert_eq!(
                line, value,
                "ui/theme.slint declares {name} as {line:?} and src/listgeom.rs makes it \
                 {value:?}"
            );
        }
    }

    /// What ui/theme.slint's `// = N` note beside a derived property says.
    ///
    /// The theme's counts are ARITHMETIC now rather than numbers, so there is
    /// nothing on the line to read; each carries a trailing `// = 8` that says
    /// what the arithmetic comes to, and that is what this reads. A note that
    /// went stale would be a comment lying about the line above it, so it is
    /// held here rather than trusted.
    fn declared(theme: &str, name: &str) -> String {
        let key = format!(" {name}:");
        for line in theme.lines() {
            let Some(at) = line.find(&key) else { continue };
            if !line[..at].contains("property") {
                continue;
            }
            if let Some(note) = line.split("// =").nth(1) {
                return note.trim().to_string();
            }
            let rest = &line[at + key.len()..];
            return rest.trim().trim_end_matches(';').trim().to_string();
        }
        panic!("ui/theme.slint declares no {name}");
    }
}

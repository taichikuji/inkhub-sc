//! The Stats app's two pages, composed out of the reader's own records.
//!
//! Round 63. Ruled on 7 September 2026: "we need a separate stats app feeding
//! the widget, not each book's individual reading stats page." So the figures
//! that were a sheet inside a book are an app of their own, the Home card
//! opens it, and the reader's in-book sheet is untouched.
//!
//! # Nothing here is a second reading of the records
//!
//! Every number below comes out of `libra2_ui::stats` and `libra2_ui::recents`,
//! which is the same arithmetic the launcher's Reading stats card is composed
//! from, and `libra2_ui::speed`, which is the reader's own. This module reads
//! no file that those three do not already read, decides no percentage of its
//! own, and invents nothing where a record cannot answer. Round 4's rule holds
//! here as it holds there: a number a reader can read off the glass has to be
//! a measurement somebody took.
//!
//! # READ ONLY, and it is a property of the whole app
//!
//! Not one function in this crate writes to the card. The reader owns these
//! files; the app draws them. A Stats app that wrote a record would be a
//! second author of the thing it exists to report.
//!
//! # Pure, so the pages are held by tests and not by a photograph
//!
//! Nothing here names the window. [`Model::of`] is a function from records to
//! strings and fractions, [`flow`] is arithmetic on the page's own paper, and
//! `cargo test -p libra2-stats` walks both.

use std::path::Path;

use libra2_ui::clock;
use libra2_ui::recents::{self, Recent};
use libra2_ui::speed::{self, Speed};
use libra2_ui::stats;

/// How many days the week band draws: seven, today at the right, which is the
/// card's own week (`stats::BARS`).
pub const DAYS: usize = stats::BARS;

// --- the page's own paper, in tenths of a pixel -------------------------------
//
// `listgeom`'s unit and its reason: two of the numbers this file divides are
// halves - My Library's list top is 319.5 and its row pitch 242.5, both
// measured off stock's own capture - so whole pixels cannot hold them and
// floating point cannot be `const`. In tenths every measurement is exact,
// integer division IS the floor the flow rule asks for, and every count below
// is a compile-time constant a test can read.
//
// The numbers themselves are declared in `ui/theme.slint` as well, because the
// scene has to place what this file counts, and
// [`tests::the_theme_and_this_file_agree`] reads that file and holds the two
// spellings equal.

/// Tenths of a pixel, as `listgeom` counts them.
pub type Tenths = i32;

/// The BOOKS band's first row on page one, which is under everything else that
/// page carries: the three figures, ALL ITEMS, THIS WEEK.
///
/// IT IS THE WEEK COLUMN'S OWN FOOT AND THE BAND'S HEIGHT (round 63b): 962 for
/// the column's top, three compact blocks of 84, then the 50 the shared `Band`
/// measures. THE HARD CONSTRAINT ON IT is that page one still holds a book row
/// when the pager is up, which puts its ceiling at `FLOOR - PAGER_CLEARANCE -
/// ROW`, 12,775; that is asserted rather than remembered, in
/// [`tests::the_pagers_row_is_reserved_before_the_rows_are_counted`].
pub const PAGE_ONE_TOP: Tenths = 12_760;
/// And on every page after it, where the band is the only thing on the page:
/// My Library's own list top.
pub const PAGE_TWO_TOP: Tenths = 3_195;
/// The rich book row's pitch, which is My Library's list row exactly. A row
/// with a cover, a title, an author, a rule and a caps line is the row that
/// pitch was measured for; what round 63 added under the author fits the paper
/// stock's own row already leaves there.
pub const ROW: Tenths = 2_425;
/// Where the paper runs out under the list. THE APP HAS NO NAVIGATION BAR -
/// it is an app and the way out is the head's chevron - so this is the page's
/// own bottom margin rather than `listgeom::FLOOR`.
pub const FLOOR: Tenths = 16_160;
/// The paper the pager keeps above itself, and THE WHOLE OF ROUND 63'S FLOW
/// RULE IS IN IT.
///
/// Ruled on 7 September 2026: "THE PAGER'S ROW IS RESERVED: a book row that
/// would touch the pager's clearance does not fit and falls to the next page,
/// never under or over the dots." So a page that has a pager has this much
/// less paper for rows, and the reservation is made BEFORE the rows are
/// counted rather than after.
/// 83, not the touch band's own 96: the reservation is measured from the
/// FLOOR, which already sits above the dots, so 96 double-padded and the
/// later pages lost a fifth row that missed the ceiling by 12 px (the bench,
/// 7 September 2026: "Books on screen could render another row could it
/// not?"). At 83 a later page's fifth row ends at 1532, which is 48 px of
/// paper above the dots' touch band at 1580, and page one still holds its
/// one rich row.
pub const PAGER_CLEARANCE: Tenths = 830;

/// How many rows fit between `top` and the floor, with the pager reserved or
/// not.
///
/// Never negative and never a panic: a top below the floor is a page with no
/// room on it, which is nought rows and not a wrap-around.
const fn rows_between(top: Tenths, pager: bool) -> usize {
    let floor = if pager { FLOOR - PAGER_CLEARANCE } else { FLOOR };
    if floor <= top {
        return 0;
    }
    ((floor - top) / ROW) as usize
}

/// How the book rows are cut into pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    /// Rows on page one, under THIS WEEK.
    pub first: usize,
    /// Rows on book-only pages after the history page.
    pub later: usize,
    /// Total pages, including the overview and history.
    pub pages: usize,
}

/// Keep an overview and a history page even for an empty library. Each takes
/// the book rows that fit above the pager; subsequent pages carry only books.
pub fn flow(rows: usize) -> Flow {
    // The second page always carries the three-month history and two rows.
    let first=rows_between(PAGE_ONE_TOP,true);
    let later=rows_between(PAGE_TWO_TOP,true);
    Flow { first, later, pages: 2 + rows.saturating_sub(first+2).div_ceil(later) }
}

/// Which rows page `page` draws, as a range into the list.
pub fn page_of(rows: usize, f: Flow, page: usize) -> std::ops::Range<usize> {
    if page == 0 {
        return 0..f.first.min(rows);
    }
    let (from, count) = if page == 1 { (f.first,2) }
        else { (f.first+2+(page-2)*f.later,f.later) };
    from.min(rows)..from.saturating_add(count).min(rows)
}

// --- one book's row -----------------------------------------------------------

/// One row of the Books band, mockup B2 made rich.
///
/// The cover plate on the left; the title in the serif with the author under
/// it in the body font; a thin progress rule under them, track grey with ink
/// to the position; a caps line under the rule; and on the right the book's
/// hours in the serif over what is left of it in caps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BookRow {
    /// The digest that names this book's three files, which is how the view
    /// asks the plate cache for its cover.
    pub stem: String,
    pub title: String,
    /// Empty for a book whose record carries no author, and the row draws
    /// nothing rather than a placeholder.
    pub author: String,
    /// How far along the rule the ink runs: 0 to 1.
    pub bar: f32,
    /// `5% READ · 46 PAGES AN HOUR`, or the percentage alone where this device
    /// has not turned enough pages in the book to divide by.
    pub caps: String,
    /// The book's own hours, in the sheet's own register: `3.1 h`.
    pub hours: String,
    /// `9 H 40 M LEFT`, the pages where the time cannot be told, or nothing
    /// where neither can. Round 47's reconstruction and its fallbacks.
    pub left: String,
    pub sittings: String,
}

/// `46 PAGES AN HOUR`, the caps half beside the percentage.
///
/// AN HOUR AND NOT A MINUTE, which is the mockup's own unit and the honest one
/// for this figure: the reader's sheet says pages a minute because it is
/// dividing a sitting, and a book row saying `0.8` would be a number nobody
/// reads at a glance. It is `pages_per_minute_tenths` times six, which is the
/// same measurement in a bigger unit and not a second division.
fn pages_an_hour(s: &Speed) -> Option<u64> {
    let tenths = s.pages_per_minute_tenths();
    if tenths == 0 {
        return None;
    }
    Some(tenths * 6)
}

/// `9 H 40 M LEFT`, in the caps register the row's right-hand column keeps.
///
/// Round 47's own reconstruction, said in caps: the minutes come from
/// `stats::time_left`, which divides the pages this device has turned in the
/// book, scaled by what is left of it, by the pace the reader's own
/// `Speed::over` chooses.
fn left_caps(minutes: u64) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    match (h, m) {
        (0, m) => format!("{m} M LEFT"),
        (h, 0) => format!("{h} H LEFT"),
        (h, m) => format!("{h} H {m} M LEFT"),
    }
}

/// And the pages, which is what the column says when the pace cannot be told.
fn pages_caps(pages: u64) -> String {
    if pages == 1 {
        return "1 PAGE LEFT".to_string();
    }
    format!("{pages} PAGES LEFT")
}

impl BookRow {
    /// One row, out of a book's Home record and its own reading record.
    ///
    /// `device` is the lifetime pace, which is what a book with too thin a
    /// record of its own is estimated at (`Speed::over`, the reader's rule).
    pub fn of(book: &Recent, own: &Speed, device: &Speed) -> BookRow {
        let percent = book.percent.min(100);
        let caps = match pages_an_hour(own.over(device)) {
            Some(rate) => {
                format!("{percent}% READ{}{rate} PAGES AN HOUR", libra2_ui::weather::CARD_DOT)
            }
            None => format!("{percent}% READ"),
        };
        // WHAT IS LEFT, WITH ROUND 47'S TWO FALLBACKS IN ROUND 47'S ORDER: the
        // time where the pace can be divided by, the pages where it cannot,
        // and nothing at all where the book leaves no remainder to scale - a
        // book at nought or at a hundred, or one this device has turned no
        // page in.
        let left = match stats::time_left(own, device, percent) {
            Some(minutes) => left_caps(minutes),
            None => match stats::pages_left(own, percent) {
                Some(pages) => pages_caps(pages),
                None => String::new(),
            },
        };
        BookRow {
            stem: book.stem.clone(),
            title: book.title.clone(),
            author: book.author.clone(),
            bar: percent as f32 / 100.0,
            caps,
            hours: format!("{} h", speed::tenths(own.hours_tenths())),
            left,
            sittings: format!("{} {}",own.sessions,if own.sessions==1 {"sitting"} else {"sittings"}),
        }
    }
}

// --- the whole model ----------------------------------------------------------

/// One weekday of the week band.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Day {
    /// The day's share of the best day in the seven. Nought is a day nobody
    /// read on, which the scene draws as a hairline rather than as nothing.
    pub bar: f32,
    /// `M`, `T`, `W`: the first letter of the weekday, out of
    /// `clock::WEEKDAYS`.
    pub initial: String,
    /// Today, which is the last of the seven and the one drawn in ink.
    pub today: bool,
}

/// Everything both pages draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    /// The three device-wide figure blocks the reader's sheet has: total
    /// hours, average sitting, pages a minute. Each is a figure and its label.
    pub hours: String,
    pub session: String,
    pub rate: String,
    /// The finished donut and its two figures.
    pub donut: u32,
    pub finished: String,
    pub total_hours: String,
    /// The week, oldest day first and today last.
    pub week: Vec<Day>,
    pub today_hours: String,
    pub streak: String,
    pub week_hours: String,
    /// One row a book, newest sitting first.
    pub books: Vec<BookRow>,
    pub history: History,
}

/// Three Monday-first month grids, oldest first; -1 hides padding/future days.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History { pub days: Vec<i32>, pub months: Vec<String>, pub month: String, pub longest: String, pub range: String }
impl History {
    pub fn of(sessions: &[speed::Session], now: i64, offset: i64) -> Self {
        let today = speed::local_day(now, offset);
        let civil = clock::civil(now.saturating_add(offset));
        let current = civil.year * 12 + civil.month - 1;
        let mut dates = Vec::with_capacity(126);
        let mut months = Vec::with_capacity(3);
        for index in current - 2..=current {
            let (year, month) = (index.div_euclid(12), index.rem_euclid(12) + 1);
            let first = clock::days_from_civil(year, month, 1);
            let next = clock::days_from_civil((index + 1).div_euclid(12), (index + 1).rem_euclid(12) + 1, 1);
            let monday = speed::week_began(first);
            months.push(if year == civil.year { clock::MONTHS[(month - 1) as usize].into() }
                else { format!("{} {year}", clock::MONTHS[(month - 1) as usize]) });
            dates.extend((0..42).map(|i| { let day = monday + i;
                if day >= first && day < next && day <= today { Some(day) } else { None }
            }));
        }
        let month_first = clock::days_from_civil(civil.year, civil.month, 1);
        let mut days: Vec<i32> = dates.iter().map(|day| if day.is_some() {0} else {-1}).collect();
        let mut month = 0u64;
        let mut stamped = false;
        for session in sessions {
            let Some(start) = session.started.and_then(|s| i64::try_from(s).ok()) else { continue };
            stamped = true;
            // Match the week chart's corrected-clock rule for future records.
            let day = start.saturating_add(offset).div_euclid(86400).min(today);
            if day >= month_first { month = month.saturating_add(session.seconds); }
            if session.seconds > 0 {
                if let Some(index) = dates.iter().position(|date| *date == Some(day)) { days[index] = 1; }
            }
        }
        let longest = sessions.iter().map(|s| s.seconds).max().unwrap_or(0);
        Self { days, months,
            month: if stamped { format!("{} h", speed::tenths(hours_tenths_of(month))) } else { "—".into() },
            longest: if longest > 0 { stats::span(stats::minutes(longest)) } else { "—".into() },
            range: format!("Through {} {} {}", civil.day, clock::MONTHS[(civil.month - 1) as usize], civil.year) }
    }
}

/// The label under each figure block, spelled once so the two pages and the
/// tests name one string.
pub const LABEL_HOURS: &str = "Hours of reading";
pub const LABEL_SESSION: &str = "Avg. minutes per session";
pub const LABEL_RATE: &str = "Avg. pages per minute";
pub const LABEL_DONUT: &str = "of your books are finished";
pub const LABEL_FINISHED: &str = "Books finished";
pub const LABEL_TOTAL: &str = "Total hours";
pub const LABEL_TODAY: &str = "Total hours today";
pub const LABEL_STREAK: &str = "Day streak";
pub const LABEL_WEEK: &str = "Hours this week";

/// The three bands, in the register the reader's own sheet sets them in.
pub const BAND_ALL: &str = "All Items";
pub const BAND_WEEK: &str = "This Week";
pub const BAND_BOOKS: &str = "Books";

/// The page's own title, which is the app's name.
pub const TITLE: &str = "Reading stats";

/// What the Books band says on a device with no reading record at all.
pub const NO_BOOKS: &str = "Books you have read appear here.";

impl Model {
    /// Read the records and compose both pages.
    ///
    /// `dir` is the reader's durable directory on the card and `cache` the
    /// launcher's plate cache on p1; `now_utc` and `offset` are the instant
    /// and the reader's own zone, passed in for `recents::stats`'s reason -
    /// one program decides what time it is, and a page that asked the clock
    /// itself would be a second opinion about which day it is.
    pub fn read(dir: &Path, cache: &Path, now_utc: i64, offset: i64) -> Model {
        // EVERY BOOK, not the four Home's row draws: this page is the whole
        // record. `covers` is nought because the plates are read through the
        // view's own cache, one per row actually drawn.
        let books = recents::list(dir, cache, 0);
        let facts = stats::Facts::read(dir, &books, now_utc, offset);
        let own: Vec<Speed> = books.iter().map(|b| stats::read_record(dir, &b.stem)).collect();
        Model::of(&facts, &books, &own, now_utc, offset)
    }

    /// The same, out of records already in hand. This is what the tests walk.
    pub fn of(
        facts: &stats::Facts,
        books: &[Recent],
        own: &[Speed],
        now_utc: i64,
        offset: i64,
    ) -> Model {
        let device = &facts.device;
        // A DEVICE WITH NO STAMPED SITTING CANNOT BE ASKED ABOUT A WEEK, which
        // is round 22's rule and `stats::week_days`'s own answer. It draws
        // seven tracks and noughts, which is round 22's plain state: the bars
        // are a measurement of nothing rather than a refusal to say.
        let days = stats::week_days(&facts.sessions, now_utc, offset).unwrap_or([0; DAYS]);
        let bars = stats::bars(&days);
        // TODAY'S WEEKDAY IS THE LAST INITIAL and the six before it run back
        // from it, so a Sunday reads S under the last bar and M under the
        // first. `clock::civil` counts weekdays from Sunday.
        let today = clock::civil(now_utc + offset).weekday;
        let week = (0..DAYS)
            .map(|i| {
                let wd = (today - (DAYS as i64 - 1 - i as i64)).rem_euclid(7) as usize;
                Day {
                    bar: bars[i],
                    initial: clock::WEEKDAYS[wd].chars().next().unwrap_or('?').to_string(),
                    today: i == DAYS - 1,
                }
            })
            .collect();
        let week_seconds = speed::this_week(&facts.sessions, now_utc, offset).unwrap_or(0);
        Model {
            history: History::of(&facts.sessions,now_utc,offset),
            hours: speed::tenths(device.hours_tenths()),
            session: device.minutes_per_session().to_string(),
            rate: speed::tenths(device.pages_per_minute_tenths()),
            donut: donut(facts.total.books, facts.total.finished),
            finished: facts.total.finished.to_string(),
            total_hours: speed::tenths(device.hours_tenths()),
            week,
            today_hours: speed::tenths(hours_tenths_of(days[DAYS - 1])),
            streak: stats::streak(&facts.sessions, now_utc, offset).to_string(),
            week_hours: speed::tenths(hours_tenths_of(week_seconds)),
            // NEWEST SITTING FIRST, which `recents::list` has already sorted
            // the records into: the modification time of a `.home` is when the
            // book was last open. The rows are information in round one and a
            // tap on one opens nothing.
            books: books
                .iter()
                .enumerate()
                .map(|(i, b)| BookRow::of(b, own.get(i).unwrap_or(&Speed::default()), device))
                .collect(),
        }
    }
}

/// Hours in tenths, out of seconds, which is `Speed::hours_tenths` for a total
/// that is not a `Speed`.
fn hours_tenths_of(seconds: u64) -> u64 {
    (seconds.saturating_mul(10).saturating_add(1800)) / 3600
}

/// The donut's percentage: how many of the books this device has read were
/// finished.
///
/// `speed::Roll::finished_percent`'s arithmetic, taken over the two counters
/// `reader.conf` carries rather than over a `Roll`, because the launcher and
/// this app read those keys out of the file and the reader keeps the struct.
fn donut(books: u64, finished: u64) -> u32 {
    if books == 0 {
        return 0;
    }
    ((finished.min(books) * 100) / books) as u32
}

// --- what a pass owes the panel -----------------------------------------------

/// What a pass of the loop owes the panel.
///
/// `libra2-calculator/src/calcpaint.rs`'s two answers with a third, and its
/// measurement: publishing hands a repeater a fresh model and resets it
/// wholesale, so a pass that moved nothing publishes nothing and paints
/// nothing.
///
/// THE THIRD IS THE PAGE TURN, and it earns the flash the other two must not
/// have: a turn replaces every pixel of the page at once, and
/// `refresh::Reason::ScreenChange` is what this device calls that - "the glass
/// is not showing what it should be showing any more", whichever route brought
/// it about. The frontlight sheet and the minute on the clock are both
/// [`Frame::InPage`], which is a damage rectangle and no flash.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Frame {
    None,
    InPage,
    Page,
}

impl Frame {
    /// The panel's own word for it, or nothing at all.
    ///
    /// [`Frame::None`] has no answer on purpose: a pass that owes nothing does
    /// not reach the panel, and a `Reason` for it would be a refresh nobody
    /// asked for.
    pub fn reason(self) -> Option<libra2_ui::refresh::Reason> {
        match self {
            Frame::None => None,
            Frame::InPage => Some(libra2_ui::refresh::Reason::InPage),
            Frame::Page => Some(libra2_ui::refresh::Reason::ScreenChange),
        }
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    /// A pass that moved nothing owes the panel nothing, and a page turn is
    /// the only thing on this page that earns a flash.
    #[test]
    fn only_a_page_turn_asks_the_panel_for_a_flash() {
        assert_eq!(Frame::None.reason(), None);
        let inpage = Frame::InPage.reason().expect("a damage rectangle");
        assert!(!libra2_ui::refresh::for_reason(inpage).flashes());
        let page = Frame::Page.reason().expect("a whole page");
        assert!(libra2_ui::refresh::for_reason(page).flashes());
        // AND THE ORDER IS WHAT `owed.max` DEPENDS ON: a pass that both moved
        // the light and turned the page owes the turn.
        assert!(Frame::None < Frame::InPage && Frame::InPage < Frame::Page);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libra2_ui::speed::Session;

    /// Friday 4 September 2026, midday UTC, which is `stats.rs`'s own moment.
    const NOW: i64 = 1_788_523_200;

    fn at(day_offset: i64, seconds: u64, pages: u64) -> Session {
        Session {
            started: Some((NOW + day_offset * speed::DAY_SECONDS) as u64),
            pages,
            seconds,
        }
    }

    fn book(stem: &str, title: &str, author: &str, percent: u32, at: i64) -> Recent {
        Recent {
            new: false,
            stem: stem.to_string(),
            path: std::path::PathBuf::from(format!("/books/{stem}.epub")),
            title: title.to_string(),
            author: author.to_string(),
            percent,
            finished: percent >= 100,
            at,
            thumb: None,
        }
    }

    fn facts(sessions: Vec<Session>, books: Vec<Recent>) -> stats::Facts {
        stats::Facts {
            device: Speed { pages: 446, seconds: 4692, sessions: 39, finished: false },
            sessions,
            books,
            book: Speed::default(),
            focus: 0,
            total: libra2_ui::recents::Stats {
                seconds: 4692,
                books: 9,
                finished: 3,
                week: None,
            },
        }
    }

    // --- the flow rule --------------------------------------------------------

    /// ROUND 63'S FLOW RULE, and the reserved pager row is the whole of it.
    #[test]
    fn the_pagers_row_is_reserved_before_the_rows_are_counted() {
        // The paper, written out. Page one's band starts under THIS WEEK, so
        // it holds one rich row of the paper this page has left; a page that
        // grows a pager loses the clearance from the same paper.
        assert_eq!(rows_between(PAGE_ONE_TOP, false), 1);
        assert_eq!(rows_between(PAGE_ONE_TOP, true), 1);
        assert_eq!(rows_between(PAGE_TWO_TOP, true), 5);

        // ROUND 63B'S HARD CONSTRAINT, and it is what bounds how far down the
        // page THIS WEEK may push the BOOKS band: page one holds a book row
        // WITH THE PAGER UP, so the band's own top has a ceiling, and the
        // ceiling is the floor less the pager's clearance less one row.
        assert_eq!(FLOOR - PAGER_CLEARANCE - ROW, 12_905);
        assert!(
            PAGE_ONE_TOP <= FLOOR - PAGER_CLEARANCE - ROW,
            "the BOOKS band at {PAGE_ONE_TOP} leaves page one no row under a pager"
        );
        assert!(rows_between(PAGE_ONE_TOP, true) >= 1);

        // Overview and history remain available even without book rows.
        assert_eq!(flow(0), Flow { first: 1, later: 5, pages: 2 });
        assert_eq!(flow(1), Flow { first: 1, later: 5, pages: 2 });

        // Two book rows fit below history; the rest spill onto book-only pages.
        assert_eq!(flow(2), Flow { first: 1, later: 5, pages: 2 });
        assert_eq!(flow(6), Flow { first: 1, later: 5, pages: 3 });
        // And the arithmetic has no cap in it: a reader with forty books gets
        // the pages they need rather than two.
        assert_eq!(flow(7), Flow { first: 1, later: 5, pages: 3 });
        assert_eq!(flow(41), Flow { first: 1, later: 5, pages: 10 });
    }

    /// NO ROW EVER TOUCHES THE DOTS, which is the ruling asked back of the
    /// arithmetic: the last row of every page ends above the pager's own
    /// clearance whenever there is a pager to clear.
    #[test]
    fn no_row_on_any_page_reaches_the_pagers_clearance() {
        for rows in [0usize, 1, 2, 3, 5, 6, 17, 40] {
            let f = flow(rows);
            let ceiling = if f.pages > 1 { FLOOR - PAGER_CLEARANCE } else { FLOOR };
            for page in 0..f.pages {
                let on = page_of(rows, f, page).len();
                let top = if page == 0 { PAGE_ONE_TOP - 400 } else if page == 1 { 9700 } else { PAGE_TWO_TOP - 400 };
                let foot = top + on as Tenths * ROW;
                assert!(
                    foot <= ceiling,
                    "{rows} books, page {page}: {on} rows end at {foot}, past {ceiling}"
                );
            }
        }
    }

    /// Every book is on exactly one page, in the order the records are in.
    #[test]
    fn the_pages_between_them_are_the_whole_list_once() {
        for rows in [0usize, 1, 2, 5, 6, 9, 40] {
            let f = flow(rows);
            let mut seen = Vec::new();
            for page in 0..f.pages {
                seen.extend(page_of(rows, f, page));
            }
            assert_eq!(seen, (0..rows).collect::<Vec<_>>(), "{rows} books");
        }
    }

    /// The numbers this file divides and the numbers the scene places are one
    /// set, and this reads `ui/theme.slint` to hold them equal.
    ///
    /// `listgeom::tests::the_theme_and_this_file_agree`'s own shape and its
    /// reason: two spellings of one measurement is how a page comes to draw a
    /// row where this file counted none.
    #[test]
    fn the_theme_and_this_file_agree() {
        const THEME: &str = include_str!("../ui/theme.slint");
        for (name, tenths) in [
            ("stats-list-top", PAGE_ONE_TOP),
            ("stats-page-two-top", PAGE_TWO_TOP),
            ("stats-row", ROW),
            ("stats-floor", FLOOR),
            ("stats-pager-clear", PAGER_CLEARANCE),
        ] {
            let want = format!(
                "out property <length> {name}: {}px;",
                if tenths % 10 == 0 {
                    (tenths / 10).to_string()
                } else {
                    format!("{}.{}", tenths / 10, tenths % 10)
                }
            );
            assert!(
                THEME.contains(&want),
                "ui/theme.slint must declare {want:?}, which is what this file counts"
            );
        }
    }

    /// Read one `out property <length> NAME: Npx;` out of `ui/theme.slint`.
    ///
    /// Whole pixels and halves both, because two of this page's numbers are
    /// halves and a parser that could not hold them would be reading a
    /// different file from the one the scene places.
    fn theme_px(theme: &str, name: &str) -> f64 {
        let head = format!("out property <length> {name}: ");
        let line = theme
            .lines()
            .map(str::trim_start)
            .find(|l| l.starts_with(&head))
            .unwrap_or_else(|| panic!("ui/theme.slint declares no {name}"));
        let rest = line.strip_prefix(&head).unwrap();
        let value = rest
            .split_once("px;")
            .unwrap_or_else(|| panic!("{name} is not a plain px length: {line:?}"))
            .0;
        value
            .parse()
            .unwrap_or_else(|_| panic!("{name} is not a number: {line:?}"))
    }

    /// ROUND 63B: THE BOOKS BAND IS THE WEEK COLUMN'S OWN FOOT, so nothing of
    /// THIS WEEK is overlapped by the band or by a row.
    ///
    /// DEVIATIONS 523 saw the other arrangement on the glass: three headline
    /// figure blocks on the top row's pitch made a column 360 tall that ran to
    /// 1328, while the band sat at 1200 and the first row at 1250. The band cut
    /// "Day streak" in half and the empty-state line crossed "Hours this week".
    /// The column is compact now, and this holds the two edges together the way
    /// [`the_theme_and_this_file_agree`] holds the flow rule's five.
    #[test]
    fn the_books_band_begins_where_the_week_column_ends() {
        const THEME: &str = include_str!("../ui/theme.slint");
        let cell_y = theme_px(THEME, "stats-week-cell-y");
        let pitch = theme_px(THEME, "stats-week-cell-h");
        let books = theme_px(THEME, "stats-books-y");
        let band = theme_px(THEME, "band-h");

        // A BLOCK'S INK IS EXACTLY ITS PITCH: the figure's box, the label under
        // it, and nothing reaching the block below. The old block's label ran
        // 18 px past its own pitch, which is how three of them overflowed.
        assert_eq!(
            theme_px(THEME, "stats-week-label-y") + theme_px(THEME, "stats-week-label-h"),
            pitch,
            "the compact block's label must end on its own pitch"
        );
        assert!(
            theme_px(THEME, "stats-week-fig-h") <= theme_px(THEME, "stats-week-label-y"),
            "the figure's box must end where the label starts"
        );

        // Three blocks, and the band sits the SECTION GAP below their foot:
        // the same 30 px of paper THIS WEEK keeps above itself (donut foot 870
        // to band 900), by the ruling of 7 September 2026: "the space above
        // Books must be equal to the one above This Week".
        let air = theme_px(THEME, "stats-week-y")
            - (theme_px(THEME, "stats-donut-y") + theme_px(THEME, "stats-donut"));
        assert_eq!(air, 30.0, "the gap above THIS WEEK, which BOOKS mirrors");
        assert_eq!(cell_y + 3.0 * pitch + air, books, "the BOOKS band keeps the section gap");
        // The bars beside the column end above the band too, initials and all.
        assert!(
            theme_px(THEME, "stats-bars-label-y") + theme_px(THEME, "stats-bars-label-h") <= books,
            "the weekday initials must clear the BOOKS band"
        );
        // And the first row starts at the band's own foot, on both kinds of
        // page - which is the number the flow rule then divides.
        assert_eq!(books + band, theme_px(THEME, "stats-list-top"));
        assert_eq!(
            theme_px(THEME, "stats-books-two-y") + band,
            theme_px(THEME, "stats-page-two-top")
        );
        assert_eq!((theme_px(THEME, "stats-list-top") * 10.0) as Tenths, PAGE_ONE_TOP);
    }

    // --- the figures ----------------------------------------------------------

    /// The three device figures are the reader's own sheet's, out of the same
    /// record, formatted by `speed.rs` and not by this file.
    #[test]
    fn the_three_figures_are_the_readers_own_sheet_out_of_reader_conf() {
        let f = facts(vec![at(0, 1560, 12)], vec![]);
        let m = Model::of(&f, &[], &[], NOW, 0);
        // 4692 seconds is 1.3 hours; 39 sittings of 4692 seconds is 2 minutes
        // each; 446 pages in 4692 seconds is 5.7 a minute.
        assert_eq!(m.hours, "1.3");
        assert_eq!(m.session, "2");
        assert_eq!(m.rate, "5.7");
        assert_eq!(m.total_hours, "1.3", "the donut's own total is the same record");
        // Three finished of nine read.
        assert_eq!(m.donut, 33);
        assert_eq!(m.finished, "3");
    }

    /// A device that has read nothing draws noughts rather than nothing, which
    /// is round 22's plain state said for a page.
    #[test]
    fn a_device_that_has_read_nothing_draws_tracks_and_noughts() {
        let mut f = facts(vec![], vec![]);
        f.device = Speed::default();
        f.total = libra2_ui::recents::Stats::default();
        let m = Model::of(&f, &[], &[], NOW, 0);
        assert_eq!((m.hours.as_str(), m.session.as_str(), m.rate.as_str()), ("0.0", "0", "0.0"));
        assert_eq!(m.donut, 0, "no books read is not a division by nought");
        assert_eq!(m.week.len(), DAYS);
        assert!(m.week.iter().all(|d| d.bar == 0.0), "seven tracks, which is the true week");
        assert_eq!(m.today_hours, "0.0");
        assert_eq!(m.streak, "0");
        assert_eq!(m.week_hours, "0.0");
        assert!(m.books.is_empty());
    }

    // --- the week -------------------------------------------------------------

    /// The week's fractions are the card's own, and the initials end on today.
    #[test]
    fn the_week_is_seven_fractions_of_the_best_day_ending_on_today() {
        // NOW is Friday 4 September 2026.
        assert_eq!(clock::WEEKDAYS[clock::civil(NOW).weekday as usize], "Friday");
        let s = vec![at(0, 1560, 12), at(-1, 600, 5), at(-6, 300, 2)];
        let m = Model::of(&facts(s, vec![]), &[], &[], NOW, 0);
        let initials: Vec<&str> = m.week.iter().map(|d| d.initial.as_str()).collect();
        // Saturday back to Friday, which is the seven days ending today.
        assert_eq!(initials, ["S", "S", "M", "T", "W", "T", "F"]);
        assert!(m.week[DAYS - 1].today, "today is the last of the seven");
        assert!(m.week[..DAYS - 1].iter().all(|d| !d.today), "and the only one");
        // Today is the best day, so it is the full bar.
        assert_eq!(m.week[DAYS - 1].bar, 1.0);
        assert!((m.week[5].bar - 600.0 / 1560.0).abs() < 0.0001);
        assert_eq!(m.week[1].bar, 0.0, "a day with no reading is a track");
        // 1560 seconds today is 0.4 hours; the week is 1560 + 600 = 2160, and
        // the sitting six days back is the other side of Monday.
        assert_eq!(m.today_hours, "0.4");
        assert_eq!(m.week_hours, "0.6");
        assert_eq!(m.streak, "2");
    }

    /// A record with no stamped sitting cannot be asked about a day, and the
    /// band draws the seven tracks rather than refusing.
    #[test]
    fn a_record_with_no_stamp_draws_seven_tracks() {
        let s = vec![Session { started: None, pages: 4, seconds: 300 }];
        let m = Model::of(&facts(s, vec![]), &[], &[], NOW, 0);
        assert_eq!(m.week.len(), DAYS);
        assert!(m.week.iter().all(|d| d.bar == 0.0));
        assert_eq!(m.week_hours, "0.0");
    }

    // --- the book rows --------------------------------------------------------

    /// The rich row: the percentage, the pace, the hours and what is left.
    #[test]
    fn a_book_row_is_the_percentage_the_pace_the_hours_and_what_is_left() {
        let books = vec![book("aa", "Educated", "Tara Westover", 31, NOW)];
        let own = vec![Speed { pages: 120, seconds: 1200, sessions: 6, finished: false }];
        let f = facts(vec![at(0, 1560, 12)], books.clone());
        let m = Model::of(&f, &books, &own, NOW, 0);
        let r = &m.books[0];
        assert_eq!(r.title, "Educated");
        assert_eq!(r.author, "Tara Westover");
        assert!((r.bar - 0.31).abs() < 0.0001);
        // 120 pages in 1200 seconds is 6 pages a minute, which is 360 an hour.
        assert_eq!(r.caps, "31% READ \u{b7} 360 PAGES AN HOUR");
        // 1200 seconds is 0.3 hours.
        assert_eq!(r.hours, "0.3 h");
        // 120 turns at 31% leaves 267, at ten seconds a page: 45 minutes.
        assert_eq!(r.left, "45 M LEFT");
        assert_eq!(r.stem, "aa");
    }

    /// The two fallbacks, in round 47's own order.
    #[test]
    fn a_row_says_the_pages_where_it_cannot_say_the_time_and_nothing_where_it_cannot_say_either() {
        let device = Speed::default();
        // No pace anywhere - this book's record has no seconds in it and the
        // device has no record at all - but the remainder is arithmetic on
        // turns, so the pages are still a measurement.
        let b = book("aa", "Educated", "Tara Westover", 40, NOW);
        let own = Speed { pages: 120, seconds: 0, sessions: 1, finished: false };
        let r = BookRow::of(&b, &own, &device);
        assert_eq!(r.left, "180 PAGES LEFT");
        assert_eq!(r.caps, "40% READ", "no pace, so no rate beside the percentage");
        assert_eq!(r.hours, "0.0 h");

        // A book with no turn in it leaves no remainder to scale, and the
        // column says nothing rather than a nought.
        let r = BookRow::of(&b, &Speed::default(), &device);
        assert_eq!(r.left, "");

        // Nor does a book read right through, or one not started.
        for percent in [0u32, 100] {
            let b = book("aa", "Educated", "Tara Westover", percent, NOW);
            let own = Speed { pages: 400, seconds: 4000, sessions: 20, finished: false };
            assert_eq!(BookRow::of(&b, &own, &device).left, "", "{percent}%");
        }

        // One page is a page.
        assert_eq!(pages_caps(1), "1 PAGE LEFT");
        assert_eq!(pages_caps(2), "2 PAGES LEFT");
        // And the three shapes of the time.
        assert_eq!(left_caps(40), "40 M LEFT");
        assert_eq!(left_caps(120), "2 H LEFT");
        assert_eq!(left_caps(580), "9 H 40 M LEFT");
    }

    /// The rows are the records' own order, which is newest sitting first.
    #[test]
    fn the_rows_are_newest_sitting_first() {
        let books = vec![
            book("aa", "Regime Change", "Maggie Haberman", 5, NOW),
            book("bb", "Educated", "Tara Westover", 31, NOW - 3600),
            book("cc", "Salt", "Mark Kurlansky", 2, NOW - 7200),
        ];
        let own = vec![
            Speed { pages: 40, seconds: 1200, sessions: 3, finished: false },
            Speed { pages: 120, seconds: 1200, sessions: 6, finished: false },
            Speed { pages: 10, seconds: 900, sessions: 2, finished: false },
        ];
        let f = facts(vec![at(0, 1560, 12)], books.clone());
        let m = Model::of(&f, &books, &own, NOW, 0);
        let titles: Vec<&str> = m.books.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(titles, ["Regime Change", "Educated", "Salt"]);
        // AND THE ORDER IS THE RECORDS', not this file's: `recents::list`
        // sorts by the modification time of the `.home` and breaks a tie on
        // the stem, and this page draws what it is handed.
        assert_eq!(m.books.len(), books.len());
    }

    /// A book whose record carries no author draws no line rather than a
    /// placeholder.
    #[test]
    fn a_book_with_no_author_says_nothing_where_the_author_goes() {
        let b = book("aa", "Untitled Draft", "", 12, NOW);
        let r = BookRow::of(&b, &Speed::default(), &Speed::default());
        assert_eq!(r.author, "");
        assert_eq!(r.title, "Untitled Draft");
    }

    /// The words on the page are this file's, and every one of them is here
    /// rather than in a .slint literal.
    #[test]
    fn every_label_on_the_page_is_composed_here() {
        const SCENE: &str = include_str!("../ui/stats.slint");
        for label in [
            LABEL_HOURS,
            LABEL_SESSION,
            LABEL_RATE,
            LABEL_DONUT,
            LABEL_FINISHED,
            LABEL_TOTAL,
            LABEL_TODAY,
            LABEL_STREAK,
            LABEL_WEEK,
            BAND_ALL,
            BAND_WEEK,
            BAND_BOOKS,
            TITLE,
            NO_BOOKS,
        ] {
            assert!(!label.is_empty());
            assert!(
                !SCENE.contains(&format!("\"{label}\"")),
                "ui/stats.slint spells {label:?} itself; it is composed in Rust"
            );
        }
        // A ROW OPENS NOTHING IN ROUND ONE, which is the brief's own words for
        // it: the Books band is information. So the scene declares no callback
        // for a row.
        assert!(!SCENE.contains("callback row-opened"), "a book row opens nothing this round");
    }
}

#[cfg(test)] mod history_tests {
    use super::*;
    #[test] fn history_honours_local_month_and_unknown_dates() {
        let now=clock::from_civil(2026,9,9,12,0,0);
        let session=|started,seconds| speed::Session {started,pages:1,seconds};
        let data=[session(Some(clock::from_civil(2026,8,31,23,0,0) as u64),3600),
            session(Some(clock::from_civil(2026,10,1,0,0,0) as u64),1800),
            session(None,7200),session(Some(clock::from_civil(2026,6,1,0,0,0) as u64),900)];
        let h=History::of(&data,now,7200);
        assert_eq!(h.month,"1.5 h"); assert_eq!(h.longest,stats::span(120));
        assert_eq!(h.days.len(),126); assert_eq!(h.days.iter().filter(|&&d|d==1).count(),2);
        assert_eq!(h.months, ["July", "August", "September"]);
        assert!(h.days[94..].iter().all(|&d| d == -1), "future days are hidden");
        assert_eq!(History::of(&[],now,0).month,"—");
        assert_eq!(History::of(&[session(None,60)],now,0).longest,stats::span(1));
    }
    #[test] fn calendar_handles_year_rollover_and_six_row_months() {
        let now = clock::from_civil(2026, 1, 31, 12, 0, 0);
        let h = History::of(&[], now, 0);
        assert_eq!(h.months, ["November 2025", "December 2025", "January"]);
        assert_eq!(h.days[..42].iter().filter(|&&d| d == 0).count(), 30);
        assert_eq!(h.days[42..84].iter().filter(|&&d| d == 0).count(), 31);
        assert_eq!(h.days[84..].iter().filter(|&&d| d == 0).count(), 31);
        let august = History::of(&[], clock::from_civil(2026, 8, 31, 12, 0, 0), 0);
        assert_eq!(august.days[84 + 35], 0, "Monday 31 August occupies the sixth row");
        assert_eq!(august.days[84 + 36], -1, "September padding is hidden");
    }
    #[test] fn calendar_keeps_leap_day_and_local_midnight_in_the_right_cell() {
        let now = clock::from_civil(2024, 3, 1, 0, 30, 0);
        let session = speed::Session { started: Some(now as u64), seconds: 60, pages: 1 };
        let h = History::of(&[session], now, -3600);
        assert_eq!(h.months, ["December 2023", "January", "February"]);
        assert_eq!(h.days[84..].iter().filter(|&&d| d >= 0).count(), 29);
        assert_eq!(h.days[84 + 31], 1, "29 February is Thursday in row five");
        assert!(h.days[84 + 32..].iter().all(|&d| d == -1));
        assert_eq!(h.range, "Through 29 February 2024");
    }
    #[test] fn per_book_sittings_uses_its_own_record() {
        let b=BookRow::of(&Recent {
            new: false,stem:String::new(),path:Default::default(),title:String::new(),author:String::new(),percent:0,finished:false,at:0,thumb:None}, &Speed {sessions:1,..Default::default()}, &Speed {sessions:99,..Default::default()});
        assert_eq!(b.sittings,"1 sitting");
    }
}

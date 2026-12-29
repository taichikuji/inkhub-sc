//! The Reading stats card, in the three forms a reader chooses between.
//!
//! Round 47. The card at the foot of Home has said one sentence since round
//! 22 - `4 h 12 min this week`, or the lifetime total on a device whose record
//! cannot answer a week. The ruling of 6 September 2026 is that it says a good
//! deal more, in the weather card's own shape from rounds 42 and 42d: a glyph,
//! a large figure at the headline size, a line of words in the body serif, and
//! the caps sub-line. Which figures fill it is a Settings choice, kept as
//! `stats-card=` in home.conf and owned by [`crate::prefs::StatsCard`].
//!
//! Round 62 redraws the book form as a ring and makes it the DEFAULT of the
//! three (mockup S2): the ring on the left with the percentage in it, the
//! book's title and what is left of it beside it, and that book's own pages,
//! time and sittings on the caps line (round 79: the day's totals belong to
//! the week form, and a card that changed scope halfway down confused the
//! bench). The chooser still holds all three, and the week and the year are
//! the cards round 47 built.
//!
//! AND THE RING IS THE FOCUSED BOOK'S, ruled on 7 September 2026: "when user
//! flips through the Read Books on Home, the widget shows the stats for the
//! focused book". So the book this form is about is [`Facts::focus`], which is
//! the carousel's own index, and a flip re-reads that one book's record
//! ([`Facts::focus_on`]) and composes the card again.
//!
//! # Everything here is arithmetic on records, and none of it is invented
//!
//! The rule this module is built on is round 4's: a number a reader can read
//! off the glass has to be a measurement somebody took. Where the records
//! cannot answer, the words are left out rather than filled in, and where they
//! cannot answer at all the card falls back to the plain form it has always
//! drawn. Three places do that, and each says so where it happens:
//!
//! * a device with no stamped sitting cannot be asked about a day or a week,
//!   so the week form draws the plain lifetime line (round 22's own rule);
//! * a book whose length is in no record cannot be given a time left, so the
//!   book form says the pages left instead where it has them and falls back to
//!   the week form's words with the book glyph where it has neither;
//! * a week the record cannot answer is left off a caps line rather than
//!   printed as a zero.
//!
//! # Where the facts come from
//!
//! `reader.conf` carries the device's lifetime record: `read-pages`,
//! `read-seconds`, `read-sessions`, `books-read`, `books-finished`.
//! `sessions.read` carries one line a sitting, with the moment it began, its
//! pages and its seconds (`crate::speed`). `<sha>.read` is a book's own record,
//! and `<sha>.home` is what Home's row is built from - its modification time is
//! when that book was last open, its `percent` how far through it is.
//! [`crate::recents::list`] has already read every one of those on the pass
//! that draws the row, so this module is handed them rather than walking the
//! directory a second time.
//!
//! # Pure, so the words are held by tests and not by a photograph
//!
//! Nothing here opens the panel and nothing here formats in a .slint literal.
//! [`card`] is a function from records to five strings and seven heights, and
//! the tests at the foot of this file walk every form and every edge the brief
//! names: no reading, one day, a streak broken yesterday, a book with no
//! cover, zero finished, and the year boundary.

use std::path::Path;

use crate::prefs::StatsCard;
use crate::recents::Recent;
use crate::speed::{self, Session, Speed};

/// How many days the week glyph draws: seven, today at the right.
pub const BARS: usize = 7;

/// The glyph codes this card publishes, which live in the same space as the
/// weather's sky codes because one property carries both: `card-left-glyph`
/// is the mark on whichever card is in that slot, and zero is the plain form.
///
/// The weather owns 4 and 10 to 17 (`crate::weather::cell`). These start at 20
/// so the two sets cannot collide, and `the_glyph_codes_are_the_ones_the_scene_draws`
/// at the foot of this file reads ui/screens.slint and holds every one of them
/// to the number the scene tests for.
pub const GLYPH_WEEK: i32 = 20;
/// The current book's own plate. Published by the caller and not by [`card`],
/// because whether there is a picture is a question about the cache and not
/// about the reading record. See [`crate::recents::publish_stats_card`].
pub const GLYPH_PLATE: i32 = 21;
pub const GLYPH_BOOK: i32 = 22;
pub const GLYPH_STACK: i32 = 23;
/// THE BOOK'S RING (round 62, mockup S2), which is a mark two lines tall and
/// therefore a form of the card rather than a glyph beside a figure: the scene
/// draws the ring, the percentage inside it and the two lines beside it when
/// the card publishes this code. See [`book`].
pub const GLYPH_RING: i32 = 24;

/// The caps word under the percentage at the ring's middle.
pub const RING_LABEL: &str = "READ";

/// The line under the title of a focused book nobody has read a page of.
///
/// Ruled with the carousel on 7 September 2026: flipping to a cover the reader
/// has opened and not started draws the ring at zero with the book's title and
/// this, where the time left goes. It is a sentence in the card's own serif
/// and not a caps label, because it stands in the slot a sentence stands in.
pub const NOT_STARTED: &str = "Not started";

/// The line under the title of a book with a record too thin for a pace.
///
/// ROUND 79. Five pages in seven seconds, nought per cent of 2089 pages, and
/// the card said [`NOT_STARTED`] about a book that had been opened and put
/// down (bench, 7 September 2026). Nought per cent with a record behind it
/// says this instead; nought with no record is the other sentence.
pub const JUST_OPENED: &str = "Just opened";

/// The card, composed. Five strings and seven heights, and the names are the
/// slots on `HomeCard` rather than the weather's words for them: the figure is
/// where the temperature goes, the line is where the condition goes, the caps
/// line is the sub-line every card has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    /// One of the four above, or 0 for the plain form.
    pub glyph: i32,
    /// The large figure at the headline size: `26 min`, `2 h 10 min`, `12`.
    pub figure: String,
    /// The line of words under it, in the body serif.
    pub line: String,
    /// The caps sub-line.
    pub caps: String,
    /// The plain form's running line, and empty whenever `glyph` is not 0.
    pub headline: String,
    /// THE RING FORM'S OWN THREE (round 62), empty and nought in the other
    /// two forms. `ring` is how far round the ink goes, from the top
    /// clockwise; `mark` is the caps word at the ring's middle, under the
    /// percentage, which is [`RING_LABEL`]; `under` is the line beneath the
    /// book's title - what is left of it in time, or in pages where the time
    /// cannot be told.
    pub ring: f32,
    pub mark: String,
    pub under: String,
    /// The week glyph's seven bars, oldest first, each a fraction of the best
    /// day in the seven. Zero is a day with no reading, which the scene draws
    /// as a hairline.
    pub bars: [f32; BARS],
}

impl Card {
    /// The card this device drew before round 47, and the fallback every form
    /// reaches for when the record cannot answer: one running line over the
    /// caps sub-line, no glyph, no figure.
    pub fn plain(stats: &crate::recents::Stats) -> Card {
        Card {
            glyph: 0,
            figure: String::new(),
            line: String::new(),
            caps: crate::recents::STATS_SUB.to_string(),
            headline: stats.line(),
            ring: 0.0,
            mark: String::new(),
            under: String::new(),
            bars: [0.0; BARS],
        }
    }
}

/// Everything the three forms are composed from, read once.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// The device's lifetime record out of `reader.conf`, as the pace the
    /// reader's own bands divide by.
    pub device: Speed,
    /// Every stamped sitting, oldest first.
    pub sessions: Vec<Session>,
    /// Every book with a Home record, newest first, which is exactly the list
    /// Home's row is drawn from.
    pub books: Vec<Recent>,
    /// The FOCUSED book's own `<sha>.read` record, or an empty one.
    pub book: Speed,
    /// WHICH BOOK THE CARD IS ABOUT (round 62), by index into [`Facts::books`].
    ///
    /// It is the carousel's own index, ruled on 7 September 2026: "when user
    /// flips through the Read Books on Home, the widget shows the stats for
    /// the focused book". Nought is the newest book, which is where the
    /// carousel stands on a Home nobody has flipped and the only book the
    /// stock layout has, so this is the card round 47 drew until a finger
    /// moves the row.
    pub focus: usize,
    /// The lifetime totals, for the plain form's sentence.
    pub total: crate::recents::Stats,
}

impl Facts {
    /// Read the records. `dir` is the reader's durable directory on the card,
    /// `books` the list [`crate::recents::list`] has already built.
    ///
    /// `reader.conf` and `sessions.read` are each opened once here, which is
    /// why this does not call `crate::recents::stats`: that function reads the
    /// same two files for the one sentence the plain form needs, and this one
    /// needs all of it.
    pub fn read(dir: &Path, books: &[Recent], now_utc: i64, offset: i64) -> Facts {
        let sessions = match std::fs::read_to_string(dir.join(speed::SESSIONS_FILE)) {
            Ok(text) => speed::parse_sessions(&text),
            Err(_) => Vec::new(),
        };
        let week = speed::this_week(&sessions, now_utc, offset);
        let text = std::fs::read_to_string(dir.join(crate::recents::READER_CONF))
            .unwrap_or_default();
        let n = |key: &str| {
            crate::recents::value_of(&text, key)
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0)
        };
        let device = Speed {
            pages: n("read-pages"),
            seconds: n("read-seconds"),
            sessions: n("read-sessions"),
            finished: false,
        };
        let total = crate::recents::Stats {
            seconds: device.seconds,
            books: n("books-read"),
            finished: n("books-finished"),
            week,
        };
        let book = match books.first() {
            Some(b) => read_record(dir, &b.stem),
            None => Speed::default(),
        };
        Facts { device, sessions, books: books.to_vec(), book, focus: 0, total }
    }

    /// Move the focus to the book the carousel is on, reading that book's own
    /// record (round 62).
    ///
    /// ONE FILE, AND THAT IS THE POINT. A flip through the Read Books changes
    /// the card, and the only fact on it that is a book's own is `<sha>.read`:
    /// the device's lifetime record, the sittings and the list of books are
    /// the same three things they were before the finger moved. So the flip
    /// re-reads one small file rather than the whole of [`Facts::read`], and
    /// the card is composed again from what is already in hand.
    ///
    /// An index past the end leaves the record empty, and [`book`] draws the
    /// week's words for it: `crate::recents::step` holds the carousel inside
    /// the row, so this is a case that means the row was rebuilt under the
    /// index rather than one to invent a book for.
    pub fn focus_on(&mut self, dir: &Path, which: usize) {
        self.focus = which;
        self.book = match self.books.get(which) {
            Some(b) => read_record(dir, &b.stem),
            None => Speed::default(),
        };
    }
}

/// One book's own reading record, or an empty one.
///
/// The same four keys `crate::reader::store::load_speed_in` writes, read here
/// because the launcher is a different program from the reader and reaches the
/// file rather than that function. An absent file IS an empty record: it is
/// what every book nobody has read on this device has.
pub fn read_record(dir: &Path, stem: &str) -> Speed {
    let Ok(text) = std::fs::read_to_string(crate::recents::read_path(dir, stem)) else {
        return Speed::default();
    };
    let n = |key: &str| {
        crate::recents::value_of(&text, key).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0)
    };
    Speed {
        pages: n("pages"),
        seconds: n("seconds"),
        sessions: n("sessions"),
        finished: crate::recents::value_of(&text, "finished").as_deref() == Some("yes"),
    }
}

// ------------------------------------------------------------ the arithmetic

/// Seconds read on each of the last seven local days, oldest first and today
/// last, or `None` when no sitting carries a stamp.
///
/// The `None` is [`speed::this_week`]'s own and for its reason: a record with
/// no stamped line cannot be asked about a day, and seven zeroes would be a
/// week nobody measured.
pub fn week_days(sessions: &[Session], now_utc: i64, offset: i64) -> Option<[u64; BARS]> {
    let today = speed::local_day(now_utc, offset);
    let first = today - (BARS as i64 - 1);
    let mut days = [0u64; BARS];
    let mut stamped = false;
    for s in sessions {
        let Some(started) = s.started else { continue };
        stamped = true;
        let day = speed::local_day(started as i64, offset);
        // A stamp from the future is counted on the last day, which is
        // `since_day`'s own rule: a device whose clock was wrong and has since
        // been set has sittings ahead of now, and dropping them would lose
        // reading somebody really did.
        if day > today {
            days[BARS - 1] = days[BARS - 1].saturating_add(s.seconds);
        } else if day >= first {
            days[(day - first) as usize] = days[(day - first) as usize].saturating_add(s.seconds);
        }
    }
    if stamped {
        Some(days)
    } else {
        None
    }
}

/// The seven bars, each the day's share of the best day in the seven.
///
/// A day with no reading is 0.0, which the scene draws as a hairline rather
/// than as nothing: a gap in a row of seven is not readable as a day.
pub fn bars(days: &[u64; BARS]) -> [f32; BARS] {
    let best = days.iter().copied().max().unwrap_or(0);
    let mut out = [0.0f32; BARS];
    if best == 0 {
        return out;
    }
    for (i, d) in days.iter().enumerate() {
        out[i] = *d as f32 / best as f32;
    }
    out
}

/// How many days in a row have been read on, ending today or yesterday.
///
/// Yesterday counts because a streak is broken by a day nobody read, and the
/// day a reader is standing in is not over: at nine in the morning a run of
/// five days would otherwise read as none.
///
/// Every stamped sitting is looked at, not only this week's, so a run that
/// began last month is the run this returns.
pub fn streak(sessions: &[Session], now_utc: i64, offset: i64) -> u64 {
    let mut read_on: Vec<i64> = sessions
        .iter()
        .filter(|s| s.seconds > 0)
        .filter_map(|s| s.started)
        .map(|t| speed::local_day(t as i64, offset))
        .collect();
    read_on.sort_unstable();
    read_on.dedup();
    let today = speed::local_day(now_utc, offset);
    let mut day = if read_on.binary_search(&today).is_ok() {
        today
    } else if read_on.binary_search(&(today - 1)).is_ok() {
        today - 1
    } else {
        return 0;
    };
    let mut run = 0u64;
    while read_on.binary_search(&day).is_ok() {
        run += 1;
        day -= 1;
    }
    run
}

/// Pages turned today, or `None` when the record cannot say.
pub fn pages_today(sessions: &[Session], now_utc: i64, offset: i64) -> Option<u64> {
    let today = speed::local_day(now_utc, offset);
    let mut pages = 0u64;
    let mut stamped = false;
    for s in sessions {
        let Some(started) = s.started else { continue };
        stamped = true;
        if speed::local_day(started as i64, offset) >= today {
            pages = pages.saturating_add(s.pages);
        }
    }
    if stamped {
        Some(pages)
    } else {
        None
    }
}

/// Which local year an instant falls in.
///
/// `crate::clock`'s calendar, given the reader's own offset, for the reason
/// every other date on this device is: a book finished at eleven at night in
/// Auckland was not finished the year before.
pub fn year_of(utc: i64, offset: i64) -> i64 {
    crate::clock::civil(utc + offset).year
}

/// The books this device has a record for, counted three ways for this year.
///
/// Returns `(finished, in progress, opened)`. A book in progress is one opened
/// this year and not finished, which is the brief's own definition; a book
/// opened is either of those.
///
/// WHAT THE RECORD ACTUALLY HOLDS is when a book was LAST OPEN, which is the
/// modification time of its `<sha>.home`. No record anywhere on this device
/// says when a book was finished, so a book finished last year and opened
/// again in January is counted in January's year. See docs/round-47.
pub fn this_year(books: &[Recent], now_utc: i64, offset: i64) -> (u64, u64, u64) {
    let year = year_of(now_utc, offset);
    let mut finished = 0u64;
    let mut going = 0u64;
    for b in books.iter().filter(|b| !b.new && year_of(b.at, offset) == year) {
        if b.finished {
            finished += 1;
        } else {
            going += 1;
        }
    }
    (finished, going, finished + going)
}

/// How long is left in this book, in minutes, at this reader's own pace.
///
/// `None` when it cannot be told, and there are two ways it cannot: a record
/// too thin to divide by ([`Speed::usable`], which is round 4's refusal), and
/// a book whose percentage is 0 or 100 - neither of which leaves a remainder
/// to estimate.
///
/// THE PAGES LEFT ARE RECONSTRUCTED and this is the round's first deviation.
/// The reader's own band divides `pages_left` by its pace, and `pages_left`
/// comes from the paginated view - a thing that exists only while a book is
/// open. Nothing the launcher can read holds a book's length, so the pages
/// left here are the pages this device has turned in the book scaled by what
/// is left of it: 120 turns at 40% is 180 to go. The pace and the choice
/// between the book's record and the device's are the reader's own
/// (`Speed::over`, `Speed::minutes_for`), so the arithmetic is one function
/// and not two.
pub fn time_left(book: &Speed, device: &Speed, percent: u32) -> Option<u64> {
    book.over(device).minutes_for(pages_left(book, percent)?)
}

/// How many pages of this book are left, reconstructed, or `None`.
///
/// The reconstruction described above, on its own, because round 62's card
/// says the pages where it cannot say the time: the pace can be unusable
/// ([`Speed::usable`], round 4's refusal) on a device that has still turned
/// enough pages in this book to know how many are to come.
///
/// `None` where there is no remainder to scale - nothing read, or read right
/// through - and where this device has turned no page in the book at all. Zero
/// is `None` too: a book with no page left is a book the record cannot say
/// anything about the end of, and `0 pages left` is a claim rather than a
/// measurement.
pub fn pages_left(book: &Speed, percent: u32) -> Option<u64> {
    if percent == 0 || percent >= 100 || book.pages == 0 {
        return None;
    }
    let left = book.pages.saturating_mul(100 - percent as u64) / percent as u64;
    (left > 0).then_some(left)
}

// ------------------------------------------------------------- the words

/// A span of reading: `26 min`, `2 h 10 min`, `3 h`, `0 min`.
///
/// The same two units `crate::recents::Stats::week_line` prints, so the card
/// and the sentence it replaces measure in one register. Zero is `0 min` and
/// not a word, because the brief asks the figure for a number on a day nobody
/// has read.
pub fn span(minutes: u64) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    match (h, m) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Seconds to the nearest minute, for every line that states a duration.
///
/// ROUND 79: integer division floored, so 527 seconds read `8 MIN` on the
/// bench and 59 seconds read `0 MIN`. Half a minute rounds up, so 30 seconds
/// is a minute and 29 is not.
pub fn minutes(seconds: u64) -> u64 {
    (seconds + 30) / 60
}

/// `43 MIN THIS WEEK`, the caps line's own half.
fn week_caps(seconds: u64) -> String {
    format!("{} THIS WEEK", span(minutes(seconds)).to_uppercase())
}

/// `28 H IN ALL`: the lifetime total, in whole hours once there is an hour of
/// it and in minutes before that, so a new device says something true rather
/// than `0 H`.
fn all_caps(seconds: u64) -> String {
    let minutes = minutes(seconds);
    if minutes >= 60 {
        format!("{} H IN ALL", minutes / 60)
    } else {
        format!("{minutes} MIN IN ALL")
    }
}

/// `12 PAGES TODAY`, and one page is a page.
fn pages_caps(n: u64) -> String {
    if n == 1 {
        return "1 PAGE TODAY".to_string();
    }
    format!("{n} PAGES TODAY")
}

/// `278 PAGES`, the count with no day on it: the ring form's caps line is
/// about the book, not about today.
fn pages_half(n: u64) -> String {
    if n == 1 {
        return "1 PAGE".to_string();
    }
    format!("{n} PAGES")
}

/// `137 PAGES \u{b7} 2 H 10 MIN \u{b7} 6 SITTINGS`: the book's own record, which
/// is the ring form's caps line (round 79).
///
/// ONE SCOPE ON ONE CARD. The title, the percentage and the line under them
/// follow the focused book; the caps line used to be the device's whole day,
/// and nothing on the card said the scope had changed halfway down ("8 MIN
/// TODAY, is that for all books?", bench, 7 September 2026). The day and the
/// week belong to the This week form and to the Stats app. Under a minute is
/// said in words rather than rounded to `1 MIN`, because a book opened and put
/// down is what that record is. A book with no record has no caps line, which
/// is this module's rule for what it cannot measure.
fn book_caps(b: &Speed) -> String {
    if b.pages == 0 {
        return String::new();
    }
    let time = if b.seconds < 60 {
        "UNDER A MINUTE".to_string()
    } else {
        span(minutes(b.seconds)).to_uppercase()
    };
    let sittings = if b.sessions == 1 {
        "1 SITTING".to_string()
    } else {
        format!("{} SITTINGS", b.sessions)
    };
    joined(&joined(&pages_half(b.pages), &time), &sittings)
}

/// `9 h 40 min left in the book`, or the pages where the pace cannot be told.
///
/// ONE SENTENCE WITH TWO MEASUREMENTS IN IT, and which one it carries is a
/// question about the record rather than a choice: a device that can divide by
/// a pace says the time, and one that cannot still knows how many pages are to
/// come. The words end the same way either way, because what the reader is
/// being told is what is left OF THIS BOOK.
fn left_line(minutes: Option<u64>, pages: u64) -> String {
    match minutes {
        Some(m) => format!("{} left in the book", span(m)),
        None => {
            let p = if pages == 1 { "1 page".to_string() } else { format!("{pages} pages") };
            format!("{p} left in the book")
        }
    }
}

/// `4 DAYS IN A ROW`, the streak as a caps half.
///
/// ONE DAY IS NOT A RUN, which is round 47's rule and the reason this returns
/// nothing for 0 and 1: a reader who opened a book this morning has not got a
/// streak yet.
fn streak_caps(days: u64) -> String {
    if days < 2 {
        return String::new();
    }
    format!("{days} DAYS IN A ROW")
}

/// Two halves of a caps line joined by the middle dot every caps line on this
/// device is joined by, or whichever half there is.
///
/// [`crate::weather::CARD_DOT`] is that dot, spelled once for the whole UI.
fn joined(left: &str, right: &str) -> String {
    match (left.is_empty(), right.is_empty()) {
        (false, false) => format!("{left}{}{right}", crate::weather::CARD_DOT),
        (false, true) => left.to_string(),
        (true, false) => right.to_string(),
        (true, true) => String::new(),
    }
}

// ------------------------------------------------------------- the three forms

/// The card, in whichever form the reader chose.
pub fn card(which: StatsCard, f: &Facts, now_utc: i64, offset: i64) -> Card {
    match which {
        StatsCard::Week => week(f, now_utc, offset),
        StatsCard::Book => book(f, now_utc, offset),
        StatsCard::Year => year(f, now_utc, offset),
    }
}

/// **This week**: seven bars, today's minutes, the week's own sentence, and
/// the pages today beside the last book read - or beside the streak, on a
/// device with no book to name (round 48).
fn week(f: &Facts, now_utc: i64, offset: i64) -> Card {
    // A DEVICE WITH NO STAMPED SITTING CANNOT BE ASKED, which is round 22's
    // rule kept: it draws the lifetime sentence it has always drawn rather
    // than seven empty bars over a nought.
    let Some(days) = week_days(&f.sessions, now_utc, offset) else {
        return Card::plain(&f.total);
    };
    let this_week = speed::this_week(&f.sessions, now_utc, offset).unwrap_or(0);
    let run = streak(&f.sessions, now_utc, offset);
    // THE SENTENCE IS THE WEEK AND NOTHING ELSE, and the streak is not in it.
    // Ruled on 6 September 2026 off the bench shot 20260906-221929-home-47:
    // `1 h 23 min this week, 2 days in a row` ran off the card and the glass
    // read `1 h 23 min this week, 2 da...`. The line is set in the body serif
    // at `size-body` in a card 543 px wide, which is about 27 characters, and
    // the clause is 18 more on the longest sentence the week can produce. So
    // the words that always fit are the ones the card carries.
    let line = if this_week == 0 {
        "Nothing read this week".to_string()
    } else {
        format!("{} this week", span(minutes(this_week)))
    };
    let pages = pages_today(&f.sessions, now_utc, offset).unwrap_or(0);
    let title = f.books.first().map(|b| b.title.to_uppercase()).unwrap_or_default();
    // AND THE STREAK GOES ON THE CAPS LINE WHERE THERE IS ROOM FOR IT, which
    // is where there is no book to name. The ruling's own two options are the
    // caps line "or not at all", and which one it is has to be decided by the
    // width rather than by preference: that line holds TWO halves at
    // `home-caps` - the bench's own `277 PAGES TODAY · REGIME CHANGE` measures
    // 454 px of the card's 543 - and a third would elide the title, which
    // round 47 put last precisely because it is the half that may give way.
    // A device with no book at all has the room, and says the run.
    let second = if title.is_empty() { streak_caps(run) } else { title };
    Card {
        glyph: GLYPH_WEEK,
        figure: span(minutes(days[BARS - 1])),
        line,
        caps: joined(&pages_caps(pages), &second),
        headline: String::new(),
        ring: 0.0,
        mark: String::new(),
        under: String::new(),
        bars: bars(&days),
    }
}

/// **This book**: the ring, the book, and what is left of it.
///
/// ROUND 62 DRAWS THIS FORM AS A RING (mockup S2) and the ruling makes it the
/// card's default. The percentage is at the ring's middle with [`RING_LABEL`]
/// under it, the ink runs from the top clockwise for that same fraction, and
/// beside it stand the book's title and one line saying what is left. The caps
/// line is the book's own record: its pages, its time, its sittings (round
/// 79; it was today's minutes and pages, which is the week form's scope).
///
/// ROUND 47'S FALLBACKS STAND, and there are two of them because there are two
/// different things the record can fail to say. Where the PACE cannot be
/// divided by, the line under the title is the pages left rather than the time
/// - the ring, the percentage and the title are all still measurements, so
/// there is nothing to fall back from. Where the book itself cannot be told
/// about at all - no book, nothing read in it, read right through - the card
/// falls back to the week's words with the book glyph, which is round 47's own
/// rule and the brief's for a device with no current book.
///
/// AND THE BOOK IS THE ONE THE CAROUSEL IS ON (round 62's later ruling), which
/// is [`Facts::focus`]: on a Home nobody has flipped that is the newest book,
/// and after a flip it is the cover in the middle. A book at nought per cent
/// is the one state that ring has nothing to divide and something to say all
/// the same: the ring at zero with the title beside it is exactly that fact.
///
/// THREE LINES AND NOT TWO (round 79). A book with no record at all says
/// [`NOT_STARTED`]. A book with a record and still at nought per cent says
/// [`JUST_OPENED`]: it was opened and put down, which is not "never started",
/// and there is no remainder to scale. A book read into says what is left of
/// it, and a record under the pace floor is not a fourth case: `Speed::over`
/// already answers it with the device's pace, and with the pages left when
/// there is no pace anywhere. Both are measurements.
fn book(f: &Facts, now_utc: i64, offset: i64) -> Card {
    let fallback = || {
        let mut c = week(f, now_utc, offset);
        if c.glyph != 0 {
            c.glyph = GLYPH_BOOK;
            c.bars = [0.0; BARS];
        }
        c
    };
    let Some(b) = f.books.get(f.focus) else { return fallback() };
    if b.percent == 0 {
        let under = if f.book.pages > 0 { JUST_OPENED } else { NOT_STARTED };
        return ring(f, b, under.to_string());
    }
    let Some(left) = pages_left(&f.book, b.percent) else { return fallback() };
    // The pace is the reader's own choice between this book's record and the
    // device's, which is `Speed::over`, and `minutes_for` is its refusal.
    let minutes = f.book.over(&f.device).minutes_for(left);
    ring(f, b, left_line(minutes, left))
}

/// The ring form itself, given the book it is about and the line under its
/// title.
///
/// THREE CALLERS AND ONE DRAWING (round 62, round 79): the book the reader is
/// reading, whose line is what is left of it; the book they have opened and
/// put down, whose line is [`JUST_OPENED`]; and the book they have not read
/// into, whose line is [`NOT_STARTED`]. Everything else on the card is the
/// same fact either way - the percentage at the ring's middle and round it,
/// the title beside it, the book's own record on the caps line - so it is
/// composed once.
fn ring(f: &Facts, b: &Recent, under: String) -> Card {
    Card {
        glyph: GLYPH_RING,
        figure: format!("{}%", b.percent.min(100)),
        line: b.title.clone(),
        caps: book_caps(&f.book),
        headline: String::new(),
        // The ring is the percentage the reader can read at its middle, and
        // not a second measurement of the same thing: one number, drawn twice.
        ring: b.percent.min(100) as f32 / 100.0,
        mark: RING_LABEL.to_string(),
        under,
        bars: [0.0; BARS],
    }
}

/// **This year**: the books finished, the books still going, and the whole
/// record behind them.
fn year(f: &Facts, now_utc: i64, offset: i64) -> Card {
    let (finished, going, _) = this_year(&f.books, now_utc, offset);
    let week_half = match speed::this_week(&f.sessions, now_utc, offset) {
        Some(s) => week_caps(s),
        None => String::new(),
    };
    Card {
        glyph: GLYPH_STACK,
        figure: finished.to_string(),
        line: format!(
            "{finished} finished, {going} in progress",
        ),
        caps: joined(&week_half, &all_caps(f.total.seconds)),
        headline: String::new(),
        ring: 0.0,
        mark: String::new(),
        under: String::new(),
        bars: [0.0; BARS],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Friday 4 September 2026, midday UTC. The week began on Monday the
    /// 31st of August, which is four days back, so a sitting three days back
    /// is still this week's.
    const NOW: i64 = 1_788_523_200;

    fn at(day_offset: i64, seconds: u64, pages: u64) -> Session {
        Session {
            started: Some((NOW + day_offset * speed::DAY_SECONDS) as u64),
            pages,
            seconds,
        }
    }

    fn book_at(stem: &str, title: &str, percent: u32, finished: bool, at: i64) -> Recent {
        Recent {
            new: false,
            stem: stem.to_string(),
            path: std::path::PathBuf::from(format!("/books/{stem}.epub")),
            title: title.to_string(),
            author: format!("{title} author"),
            percent,
            finished,
            at,
            thumb: None,
        }
    }

    fn facts(sessions: Vec<Session>, books: Vec<Recent>) -> Facts {
        Facts {
            device: Speed { pages: 446, seconds: 4692, sessions: 39, finished: false },
            sessions,
            books,
            book: Speed::default(),
            focus: 0,
            total: crate::recents::Stats {
                seconds: 4692,
                books: 9,
                finished: 0,
                week: None,
            },
        }
    }

    #[test]
    fn a_span_is_two_units_and_never_more() {
        assert_eq!(span(0), "0 min");
        assert_eq!(span(26), "26 min");
        assert_eq!(span(60), "1 h");
        assert_eq!(span(130), "2 h 10 min");
        assert_eq!(span(1680), "28 h");
    }

    #[test]
    fn the_week_is_seven_days_with_today_at_the_right() {
        let s = vec![at(0, 1560, 12), at(-1, 600, 5), at(-6, 300, 2)];
        let days = week_days(&s, NOW, 0).expect("the record is stamped");
        assert_eq!(days, [300, 0, 0, 0, 0, 600, 1560]);
        let b = bars(&days);
        assert_eq!(b[6], 1.0, "today is the best day, so it is the tallest bar");
        assert!((b[5] - 600.0 / 1560.0).abs() < 0.0001);
        assert_eq!(b[1], 0.0, "a day with no reading is a hairline and not a bar");
    }

    #[test]
    fn a_record_with_no_stamp_cannot_be_asked_about_a_day() {
        let s = vec![Session { started: None, pages: 4, seconds: 300 }];
        assert_eq!(week_days(&s, NOW, 0), None);
        assert_eq!(pages_today(&s, NOW, 0), None);
        // And the card falls back to the sentence round 22 wrote.
        let f = facts(s, vec![]);
        let c = card(StatsCard::Week, &f, NOW, 0);
        assert_eq!(c.glyph, 0, "no stamp, no glyph: this is the plain form");
        assert_eq!(c.headline, "1 hour 18 minutes read");
        assert_eq!(c.caps, crate::recents::STATS_SUB);
    }

    #[test]
    fn the_week_card_says_today_the_week_and_the_book() {
        let s = vec![at(0, 1560, 12), at(-1, 600, 5), at(-2, 900, 9), at(-3, 60, 1)];
        let f = facts(s, vec![book_at("aa", "Educated", 31, false, NOW)]);
        let c = card(StatsCard::Week, &f, NOW, 0);
        assert_eq!(c.glyph, GLYPH_WEEK);
        assert_eq!(c.figure, "26 min");
        // Monday the 1st is three days back, so the week holds all four
        // sittings: 3120 seconds is 52 minutes.
        //
        // AND THE SENTENCE IS THE WEEK ALONE (round 48). It carried the run of
        // days until the bench read `1 h 23 min this week, 2 da...` off the
        // glass; the run is four here and it is on neither line, because the
        // caps line's second half is the book.
        assert_eq!(c.line, "52 min this week");
        assert_eq!(streak(&f.sessions, NOW, 0), 4);
        assert_eq!(c.caps, "12 PAGES TODAY \u{b7} EDUCATED");
    }

    /// ROUND 48'S FIRST FIX-UP: the week's sentence has to FIT the card, and
    /// the streak is what came off it.
    ///
    /// Two things are held here and neither of them is a character count. The
    /// sentence is the week and nothing else, in every state the week form has
    /// - a full week, a nothing week, a long one - so what is drawn is bounded
    /// by the words this file can compose rather than by an elision in the
    /// scene. And the caps line NEVER carries three halves: it is two facts
    /// joined by one middle dot, which is the line round 47 measured and the
    /// width the bench read 454 px of 543 off.
    #[test]
    fn the_weeks_sentence_is_the_week_and_the_streak_is_not_in_it() {
        let long = vec![
            at(0, 4 * 3600, 300),
            at(-1, 5 * 3600, 300),
            at(-2, 5 * 3600, 300),
            at(-3, 5 * 3600, 300),
        ];
        for books in [vec![], vec![book_at("aa", "Regime Change", 5, false, NOW)]] {
            let f = facts(long.clone(), books.clone());
            let c = card(StatsCard::Week, &f, NOW, 0);
            assert!(!c.line.contains("in a row"), "the streak is off the sentence: {}", c.line);
            assert!(c.line.ends_with("this week"), "{}", c.line);
            assert_eq!(
                c.caps.matches(crate::weather::CARD_DOT).count(),
                1,
                "the caps line is two halves and one dot: {}",
                c.caps
            );
        }
        // With no book to name, the run takes the caps line's second half.
        let f = facts(long.clone(), vec![]);
        assert_eq!(card(StatsCard::Week, &f, NOW, 0).caps, "300 PAGES TODAY \u{b7} 4 DAYS IN A ROW");
        // With one, the book keeps it and the run is not said at all, which is
        // the ruling's own "or not at all".
        let f = facts(long, vec![book_at("aa", "Regime Change", 5, false, NOW)]);
        assert_eq!(
            card(StatsCard::Week, &f, NOW, 0).caps,
            "300 PAGES TODAY \u{b7} REGIME CHANGE"
        );
        // AND ONE DAY IS STILL NOT A RUN, wherever the words end up.
        assert_eq!(streak_caps(1), "");
        assert_eq!(streak_caps(0), "");
        assert_eq!(streak_caps(2), "2 DAYS IN A ROW");
    }

    /// ROUND 48'S SECOND FIX-UP: the seven bars keep the sky marks' own side
    /// bearing, so the two cards' glyphs leave the same paper before the
    /// figure beside them.
    ///
    /// Read out of ui/icons.slint rather than asserted about a render, for the
    /// reason every other test in this file that reads a .slint is: the bars
    /// are laid out in the scene and this is where the two files can be held
    /// to one number. 1.4 is where `IcSkyClear`'s rays begin on the 24 unit
    /// grid, and it is the widest mark in the sky set.
    #[test]
    fn the_week_bars_keep_the_sky_marks_side_bearing() {
        const ICONS: &str = include_str!("../ui/icons.slint");
        let bars = ICONS
            .split_once("export component IcWeekBars")
            .expect("ui/icons.slint draws the week's bars")
            .1;
        let bars = bars.split_once("\nexport component").map(|(a, _)| a).unwrap_or(bars);
        assert!(
            bars.contains("property <length> bearing: root.size * 1.4 / 24;"),
            "the bars must be inset by the bearing a path in that file keeps"
        );
        assert!(
            bars.contains("x: root.bearing + i * root.inner / 7;"),
            "the seven columns must divide the inset box and not the whole one"
        );
        assert!(
            ICONS.contains(r#"commands: "M 12 6.8 A 5.2 5.2 0 1 1 11.99 6.8 Z M 12 1.4 L 12 4.0"#),
            "IcSkyClear's rays are what the 1.4 above is measured from"
        );
    }

    #[test]
    fn one_day_is_not_a_run_and_a_run_broken_yesterday_ends_yesterday() {
        // Today alone.
        let one = vec![at(0, 600, 5)];
        assert_eq!(streak(&one, NOW, 0), 1);
        let f = facts(one, vec![]);
        assert_eq!(card(StatsCard::Week, &f, NOW, 0).line, "10 min this week");

        // Yesterday and the day before, and nothing today: the run ends
        // yesterday and is still a run.
        let held = vec![at(-1, 600, 5), at(-2, 600, 5)];
        assert_eq!(streak(&held, NOW, 0), 2);

        // Nothing yesterday, something the day before: the run is broken.
        let broken = vec![at(-2, 600, 5), at(-3, 600, 5)];
        assert_eq!(streak(&broken, NOW, 0), 0);
        let f = facts(broken, vec![]);
        let c = card(StatsCard::Week, &f, NOW, 0);
        assert_eq!(c.figure, "0 min", "nothing today is a nought and not a word");
        assert!(!c.line.contains("in a row"), "{}", c.line);
    }

    #[test]
    fn a_device_that_has_read_nothing_this_week_says_so() {
        let s = vec![at(-30, 600, 5)];
        let f = facts(s, vec![]);
        let c = card(StatsCard::Week, &f, NOW, 0);
        assert_eq!(c.figure, "0 min");
        assert_eq!(c.line, "Nothing read this week");
        assert_eq!(c.caps, "0 PAGES TODAY");
        assert_eq!(c.bars, [0.0; BARS], "seven hairlines, which is the true week");
    }

    /// ROUND 62 TOOK `books_caps` WITH THE CARD THAT SAID IT. `3 BOOKS THIS
    /// YEAR` was the second half of the old book form's caps line, and the
    /// ring form's caps line is today's minutes and today's pages; the year
    /// form never carried the phrase, because the figure and the sentence on
    /// that card already are the books. So the singular this test holds is the
    /// page's, which the week form and the ring form both draw.
    #[test]
    fn one_page_is_singular_on_both_of_the_lines_that_count_pages() {
        assert_eq!(pages_caps(1), "1 PAGE TODAY");
        assert_eq!(pages_caps(0), "0 PAGES TODAY");
        assert_eq!(pages_half(1), "1 PAGE");
        assert_eq!(pages_half(0), "0 PAGES");
        assert_eq!(pages_half(278), "278 PAGES");
    }

    #[test]
    fn the_time_left_is_the_readers_own_pace_and_refuses_what_it_cannot_tell() {
        let device = Speed { pages: 446, seconds: 4692, sessions: 39, finished: false };
        // A book with its own record: 120 turns at 40% leaves 180, at this
        // book's own 10 seconds a page, which is 30 minutes.
        let book = Speed { pages: 120, seconds: 1200, sessions: 6, finished: false };
        assert_eq!(time_left(&book, &device, 40), Some(30));
        // A book with no record of its own falls through to the device's
        // pace, which is `Speed::over` and the reader's own rule.
        let thin = Speed { pages: 1, seconds: 12, sessions: 1, finished: false };
        assert_eq!(time_left(&thin, &device, 50), Some(0));
        // And what cannot be told is not guessed at.
        assert_eq!(time_left(&book, &device, 0), None, "nothing read is no remainder");
        assert_eq!(time_left(&book, &device, 100), None, "a finished book has none left");
        assert_eq!(time_left(&Speed::default(), &Speed::default(), 40), None);
    }

    /// ROUND 62: the book form is the ring, and the ring is the percentage.
    #[test]
    fn the_book_card_is_a_ring_the_title_and_what_is_left() {
        let s = vec![at(0, 1560, 12), at(-1, 600, 5)];
        let mut f = facts(s, vec![book_at("aa", "Educated", 31, false, NOW)]);
        f.book = Speed { pages: 120, seconds: 1200, sessions: 6, finished: false };
        let c = card(StatsCard::Book, &f, NOW, 0);
        assert_eq!(c.glyph, GLYPH_RING);
        // THE FIGURE AND THE RING ARE ONE NUMBER, drawn twice: the percentage
        // at the ring's middle, and the same fraction of the way round it.
        assert_eq!(c.figure, "31%");
        assert!((c.ring - 0.31).abs() < 0.0001, "{}", c.ring);
        assert_eq!(c.mark, "READ");
        // The title alone, and the scene elides it to the room beside the ring.
        assert_eq!(c.line, "Educated");
        // 120 turns at 31% leaves 267, at this book's own 10 seconds a page:
        // 45 minutes, which is round 47's own reconstruction.
        assert_eq!(c.under, "45 min left in the book");
        // AND THE CAPS LINE IS THIS BOOK'S OWN RECORD (round 79): 120 pages,
        // 1200 seconds, six sittings. Not the day's 26 minutes and 12 pages.
        assert_eq!(c.caps, "120 PAGES \u{b7} 20 MIN \u{b7} 6 SITTINGS");
        assert_eq!(c.bars, [0.0; BARS], "no bars on this form");
        assert_eq!(c.headline, "");
    }

    /// The ring is the fraction of the book, held at both ends of it.
    #[test]
    fn the_rings_fraction_is_the_percentage_and_nothing_else() {
        let want = |percent: u32, ring: f32, figure: &str| {
            let mut f = facts(
                vec![at(0, 1560, 12)],
                vec![book_at("aa", "Educated", percent, false, NOW)],
            );
            f.book = Speed { pages: 400, seconds: 4000, sessions: 20, finished: false };
            let c = card(StatsCard::Book, &f, NOW, 0);
            assert_eq!(c.glyph, GLYPH_RING, "{percent}% is a book that can be drawn");
            assert!((c.ring - ring).abs() < 0.0001, "{percent}% gave {}", c.ring);
            assert_eq!(c.figure, figure);
        };
        want(1, 0.01, "1%");
        want(25, 0.25, "25%");
        want(50, 0.5, "50%");
        want(99, 0.99, "99%");

        // A BOOK NOBODY HAS STARTED IS STILL A RING, at nought, with the words
        // that say so where what is left of it would go. It is the one state
        // the carousel's ruling names, and it is drawn rather than fallen back
        // from: a cover the reader has opened and not read into. No record,
        // so no caps line either.
        let mut f = facts(
            vec![at(0, 1560, 12)],
            vec![book_at("aa", "Educated", 0, false, NOW)],
        );
        f.book = Speed::default();
        let c = card(StatsCard::Book, &f, NOW, 0);
        assert_eq!(c.glyph, GLYPH_RING);
        assert_eq!(c.ring, 0.0);
        assert_eq!(c.figure, "0%");
        assert_eq!(c.under, NOT_STARTED);
        assert_eq!(c.line, "Educated");
        assert_eq!(c.caps, "");

        // ROUND 79: A BOOK OPENED AND PUT DOWN IS NOT "NOT STARTED". Five
        // pages in seven seconds, 5 of 2089 pages, which rounds to 0%: the
        // line says so, and the caps line carries what is known without a
        // pace.
        let mut f = facts(
            vec![at(0, 7, 5)],
            vec![book_at("aa", "Wuthering Heights", 0, false, NOW)],
        );
        f.book = Speed { pages: 5, seconds: 7, sessions: 1, finished: false };
        let c = card(StatsCard::Book, &f, NOW, 0);
        assert_eq!(c.under, JUST_OPENED);
        assert_eq!(c.caps, "5 PAGES \u{b7} UNDER A MINUTE \u{b7} 1 SITTING");
        assert_eq!(c.figure, "0%");
        // Read further and still at nought per cent is the same sentence:
        // the ring has nothing to divide and the book has been read in.
        f.book = Speed { pages: 12, seconds: 300, sessions: 2, finished: false };
        let c = card(StatsCard::Book, &f, NOW, 0);
        assert_eq!(c.under, JUST_OPENED);
        assert_eq!(c.caps, "12 PAGES \u{b7} 5 MIN \u{b7} 2 SITTINGS");
        // At one per cent with the same thin record, the device's pace is the
        // measurement `Speed::over` reaches for, so the line is an estimate
        // and the caps line is still the book's own.
        let mut f = facts(vec![at(0, 7, 5)], vec![book_at("aa", "Wuthering Heights", 1, false, NOW)]);
        f.book = Speed { pages: 5, seconds: 7, sessions: 1, finished: false };
        let c = card(StatsCard::Book, &f, NOW, 0);
        assert!(c.under.ends_with("left in the book"), "{}", c.under);
        assert_eq!(c.caps, "5 PAGES \u{b7} UNDER A MINUTE \u{b7} 1 SITTING");

        // AND A BOOK READ RIGHT THROUGH IS NOT DRAWN AS A RING AT ALL, because
        // it leaves no remainder to say anything about.
        let mut f = facts(
            vec![at(0, 1560, 12)],
            vec![book_at("aa", "Educated", 100, false, NOW)],
        );
        f.book = Speed { pages: 400, seconds: 4000, sessions: 20, finished: false };
        let c = card(StatsCard::Book, &f, NOW, 0);
        assert_eq!(c.glyph, GLYPH_BOOK, "100% falls back");
        assert_eq!(c.ring, 0.0, "and draws no ring");
    }

    /// The pages left, which is what the line says where the pace cannot be
    /// divided by. Round 47's fallback, one step short of the week's words.
    #[test]
    fn a_book_with_no_pace_still_says_the_pages_left() {
        // A device with no record at all is a device whose pace
        // `Speed::usable` refuses, and this book's own record has no seconds
        // in it, so there is no pace anywhere - but the remainder is still
        // arithmetic on turns.
        let s = vec![at(0, 1560, 12)];
        let mut f = facts(s, vec![book_at("aa", "Educated", 40, false, NOW)]);
        f.device = Speed::default();
        f.book = Speed { pages: 120, seconds: 0, sessions: 1, finished: false };
        let c = card(StatsCard::Book, &f, NOW, 0);
        assert_eq!(c.glyph, GLYPH_RING, "the ring is still a measurement");
        assert_eq!(c.figure, "40%");
        // 120 turns at 40% leaves 180.
        assert_eq!(c.under, "180 pages left in the book");
        assert_eq!(left_line(None, 1), "1 page left in the book", "one page is a page");
        assert_eq!(left_line(Some(0), 12), "0 min left in the book");
    }

    /// ROUND 79: the ring form's caps line is the book's, whatever the day did.
    #[test]
    fn the_ring_forms_caps_line_is_the_books_own_and_never_the_days() {
        // No stamped sitting at all, and a sitting three days back with
        // nothing today: neither changes what the card says about the book.
        for sessions in [
            vec![Session { started: None, pages: 4, seconds: 300 }],
            vec![at(-3, 600, 5)],
            vec![at(0, 1560, 12), at(0, 60, 1)],
        ] {
            let mut f = facts(sessions, vec![book_at("aa", "Educated", 31, false, NOW)]);
            f.book = Speed { pages: 120, seconds: 1200, sessions: 6, finished: false };
            let c = card(StatsCard::Book, &f, NOW, 0);
            assert_eq!(c.glyph, GLYPH_RING, "the book can still be told about");
            assert_eq!(c.caps, "120 PAGES \u{b7} 20 MIN \u{b7} 6 SITTINGS");
            assert_eq!(c.under, "45 min left in the book");
        }
        assert_eq!(pages_half(1), "1 PAGE", "one page is a page here too");
        // The shapes: hours and minutes, and a book of one sitting.
        let long = Speed { pages: 137, seconds: 7800, sessions: 6, finished: false };
        assert_eq!(book_caps(&long), "137 PAGES \u{b7} 2 H 10 MIN \u{b7} 6 SITTINGS");
        let one = Speed { pages: 1, seconds: 59, sessions: 1, finished: false };
        assert_eq!(book_caps(&one), "1 PAGE \u{b7} UNDER A MINUTE \u{b7} 1 SITTING");
        assert_eq!(book_caps(&Speed::default()), "", "no record, no caps line");
    }

    /// ROUND 79: durations round to the nearest minute rather than flooring.
    #[test]
    fn a_duration_rounds_to_the_nearest_minute() {
        assert_eq!(minutes(527), 9, "8.8 minutes read 8 MIN on the bench");
        assert_eq!(minutes(59), 1);
        assert_eq!(minutes(30), 1);
        assert_eq!(minutes(29), 0);
        assert_eq!(minutes(0), 0);
        assert_eq!(week_caps(3689), "1 H 1 MIN THIS WEEK", "3689 s is 61.5 min");
        assert_eq!(all_caps(3569), "59 MIN IN ALL", "and the whole hour is not invented");
        assert_eq!(all_caps(3599), "1 H IN ALL", "but 59.98 minutes is an hour");
        // The week form's figure and line go through the same rounding.
        let f = facts(vec![at(0, 527, 12)], vec![]);
        let c = card(StatsCard::Week, &f, NOW, 0);
        assert_eq!(c.figure, "9 min");
        assert_eq!(c.line, "9 min this week");
    }

    /// THE CARD IS THE FOCUSED BOOK'S, ruled with the carousel on 7 September
    /// 2026: a flip through the Read Books moves the ring to the cover in the
    /// middle, and [`Facts::focus_on`] is the whole of what a flip costs.
    #[test]
    fn the_ring_follows_the_carousel_to_the_focused_book() {
        let dir = std::env::temp_dir().join(format!("libra2-focus-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        // Two books, each with a record of its own on the disk.
        std::fs::write(dir.join("aa.read"), "pages=120\nseconds=1200\nsessions=6\n").unwrap();
        std::fs::write(dir.join("bb.read"), "pages=300\nseconds=1500\nsessions=9\n").unwrap();
        let books = vec![
            book_at("aa", "Educated", 31, false, NOW),
            book_at("bb", "Piranesi", 50, false, NOW),
        ];
        let mut f = facts(vec![at(0, 1560, 12)], books);

        // Nought is where the carousel stands on a Home nobody has flipped,
        // and it is the newest book.
        f.focus_on(&dir, 0);
        let c = card(StatsCard::Book, &f, NOW, 0);
        assert_eq!(c.line, "Educated");
        assert!((c.ring - 0.31).abs() < 0.0001);
        assert_eq!(c.under, "45 min left in the book");

        // One flip: the ring, the title and the line under it are the other
        // book's, out of the other book's own record. 300 turns at 50% leaves
        // 300, at that book's own 5 seconds a page, which is 25 minutes.
        f.focus_on(&dir, 1);
        let c = card(StatsCard::Book, &f, NOW, 0);
        assert_eq!(c.line, "Piranesi");
        assert!((c.ring - 0.5).abs() < 0.0001);
        assert_eq!(c.figure, "50%");
        assert_eq!(c.under, "25 min left in the book");
        // AND THE CAPS LINE MOVES WITH THE BOOK (round 79), and never with
        // another book's sitting: a sitting stamped today changes the week
        // form and leaves this line exactly where it was.
        assert_eq!(c.caps, "300 PAGES \u{b7} 25 MIN \u{b7} 9 SITTINGS");
        f.sessions.push(at(0, 420, 9));
        assert_eq!(card(StatsCard::Book, &f, NOW, 0).caps, "300 PAGES \u{b7} 25 MIN \u{b7} 9 SITTINGS");
        f.focus_on(&dir, 0);
        assert_eq!(card(StatsCard::Book, &f, NOW, 0).caps, "120 PAGES \u{b7} 20 MIN \u{b7} 6 SITTINGS");
        f.focus_on(&dir, 1);

        // AND THE OTHER TWO FORMS DO NOT MOVE, which is the reconciliation of
        // 7 September 2026: they are the device's figures across every book,
        // so a flip is not about them.
        let week_before = card(StatsCard::Week, &f, NOW, 0);
        let year_before = card(StatsCard::Year, &f, NOW, 0);
        f.focus_on(&dir, 0);
        assert_eq!(card(StatsCard::Week, &f, NOW, 0), week_before);
        assert_eq!(card(StatsCard::Year, &f, NOW, 0), year_before);

        // An index past the end is a row rebuilt under the carousel, not a
        // book to invent: the record is emptied and the week's words are drawn.
        f.focus_on(&dir, 9);
        assert_eq!(f.book, Speed::default());
        assert_eq!(card(StatsCard::Book, &f, NOW, 0).glyph, GLYPH_BOOK);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_book_that_cannot_be_estimated_falls_back_to_the_weeks_words() {
        let s = vec![at(0, 1560, 12)];
        // No record of its own and a device pace that can be divided by, but
        // no pages turned in THIS book, so there is no remainder to scale.
        let f = facts(s, vec![book_at("aa", "Educated", 31, false, NOW)]);
        let c = card(StatsCard::Book, &f, NOW, 0);
        assert_eq!(c.glyph, GLYPH_BOOK);
        assert_eq!(c.figure, "26 min", "the week's own figure");
        assert_eq!(c.bars, [0.0; BARS], "and no bars, because this is not that glyph");
        assert_eq!(c.ring, 0.0, "and no ring either");

        // And with no book at all, the same fallback.
        let f = facts(vec![at(0, 1560, 12)], vec![]);
        let c = card(StatsCard::Book, &f, NOW, 0);
        assert_eq!(c.glyph, GLYPH_BOOK);
        assert_eq!(c.caps, "12 PAGES TODAY");

        // A device with no stamped sitting AND no book falls all the way to
        // the plain form, glyph and all.
        let f = facts(vec![], vec![]);
        assert_eq!(card(StatsCard::Book, &f, NOW, 0).glyph, 0);
    }

    #[test]
    fn the_year_card_counts_the_books_and_holds_the_boundary() {
        let year_start = crate::clock::from_civil(2026, 1, 1, 0, 0, 0);
        let last_year = year_start - 60;
        let books = vec![
            book_at("aa", "Educated", 100, true, NOW),
            book_at("bb", "Piranesi", 100, true, year_start),
            book_at("cc", "Ulysses", 12, false, NOW),
            // Last year, one second the other side of midnight, and it is not
            // this year's.
            book_at("dd", "Middlemarch", 100, true, last_year),
        ];
        let f = facts(vec![at(0, 1560, 12)], books);
        let c = card(StatsCard::Year, &f, NOW, 0);
        assert_eq!(c.glyph, GLYPH_STACK);
        assert_eq!(c.figure, "2");
        assert_eq!(c.line, "2 finished, 1 in progress");
        assert_eq!(c.caps, "26 MIN THIS WEEK \u{b7} 1 H IN ALL");
        // AND THE OFFSET MOVES THE BOUNDARY. An hour east of Greenwich, the
        // book a minute before midnight in London was finished on New Year's
        // Day, so it counts.
        let (finished, _, _) = this_year(&f.books, NOW, 3600);
        assert_eq!(finished, 3);
    }

    #[test]
    fn unopened_home_suggestions_are_not_books_in_progress() {
        let mut book = book_at("new", "Unopened", 0, false, NOW);
        book.new = true;
        assert_eq!(this_year(&[book], NOW, 0), (0, 0, 0));
    }

    #[test]
    fn a_year_with_nothing_finished_still_says_the_words() {
        let f = facts(
            vec![at(0, 1560, 12)],
            vec![book_at("cc", "Ulysses", 12, false, NOW)],
        );
        let c = card(StatsCard::Year, &f, NOW, 0);
        assert_eq!(c.figure, "0");
        assert_eq!(c.line, "0 finished, 1 in progress");
    }

    #[test]
    fn a_week_the_record_cannot_answer_is_left_off_the_caps_lines() {
        // Sittings with no stamp at all: `this_week` is None, so the caps
        // lines carry their other half alone rather than printing a nought.
        let s = vec![Session { started: None, pages: 4, seconds: 300 }];
        let f = facts(s, vec![book_at("cc", "Ulysses", 12, false, NOW)]);
        assert_eq!(card(StatsCard::Year, &f, NOW, 0).caps, "1 H IN ALL");
    }

    #[test]
    fn the_plain_form_is_the_card_this_device_already_drew() {
        let c = Card::plain(&crate::recents::Stats::default());
        assert_eq!(c.glyph, 0);
        assert_eq!(c.headline, "Nothing read yet");
        assert_eq!(c.figure, "");
        assert_eq!(c.caps, crate::recents::STATS_SUB);
    }

    /// The five glyph codes are numbers in two files, and this holds them
    /// together: `ui/screens.slint` tests the published integer against a
    /// literal, and a code changed here without being changed there would draw
    /// nothing at all with nothing to say so.
    ///
    /// The same shape as `weather::the_middle_dot_line_one_draws_is_the_caps_lines`.
    #[test]
    fn the_glyph_codes_are_the_ones_the_scene_draws() {
        const SCENE: &str = include_str!("../ui/screens.slint");
        for (code, what) in [
            (GLYPH_WEEK, "the week's bars"),
            (GLYPH_PLATE, "the book's plate"),
            (GLYPH_BOOK, "the book glyph"),
            (GLYPH_STACK, "the stack of books"),
            (GLYPH_RING, "the book's progress as a ring"),
        ] {
            let want = format!("root.glyph == {code}:");
            assert!(
                SCENE.contains(&want),
                "ui/screens.slint must draw {what} on {want:?}"
            );
        }
    }

    /// THE RING IS DRAWN IN TWO ARCS, and this reads ui/icons.slint to say so.
    ///
    /// A ring drawn as one arc from the top back to the top is an arc from a
    /// point to itself, which is nothing at all: a book read right through
    /// would draw an empty ring. So the ink is two arcs of at most half the
    /// ring each - right at every fraction, and neither of them ever needing a
    /// large-arc flag to say which way round it went.
    ///
    /// The track is the sliders' own grey, which is this round's one grey, and
    /// at nought there is no path at all: an arc of no length under a pen is a
    /// dot of ink where nothing has been measured.
    #[test]
    fn the_ring_is_two_arcs_over_the_sliders_own_grey() {
        const ICONS: &str = include_str!("../ui/icons.slint");
        let ring = ICONS.split("export component IcRing").nth(1).expect("IcRing is drawn");
        let ring = ring.split("export component").next().expect("the component ends");
        assert_eq!(ring.matches("ArcTo {").count(), 2, "two arcs, and the doc says why");
        assert_eq!(ring.matches("sweep: true;").count(), 2, "both go clockwise");
        assert!(!ring.contains("large-arc"), "half a ring at a time needs no flag");
        assert!(
            ring.contains("in property <color> track: Theme.grey-rule;"),
            "the unread part of the ring is the sliders' own track level"
        );
        assert!(ring.contains("border-color: root.track;"), "the track is that colour");
        assert!(ring.contains("stroke: root.tone;"), "and the read part is ink");
        assert!(ring.contains("if root.whole > 0.0: Path {"), "nothing is inked at nought");

        // AND THE HOME CARD DOES NOT DRAW IT (the ruling of 7 September 2026,
        // DEVIATIONS 529): the carousel's own percent line already says how
        // far the focused book is, so the card's book form is three lines and
        // no ring. The ring stays drawn for the Stats app's Overview, which
        // is what the assertions above hold.
        const SCENE: &str = include_str!("../ui/screens.slint");
        assert!(!SCENE.contains("IcRing {"), "the Home card draws no ring since item 529");
    }

    #[test]
    fn a_read_record_off_the_disk_is_the_readers_own_four_keys() {
        let dir = std::env::temp_dir().join(format!("libra2-stats-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stem = "aa";
        std::fs::write(
            dir.join("aa.read"),
            "# a comment\npages=343\nseconds=15840\nsessions=26\nfinished=yes\n",
        )
        .unwrap();
        let s = read_record(&dir, stem);
        assert_eq!(s, Speed { pages: 343, seconds: 15_840, sessions: 26, finished: true });
        // An absent file is an empty record and not a failure.
        assert_eq!(read_record(&dir, "nothing-here"), Speed::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

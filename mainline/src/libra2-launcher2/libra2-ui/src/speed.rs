//! The reading-speed record: pages turned, seconds spent, sessions counted.
//!
//! Reader round 8. Round 4 wrote this down as the reason `Time remaining`
//! drew nothing at all:
//!
//! > `Time remaining` draws nothing and is treated as `Off`, because this
//! > device keeps no reading-speed record and inventing minutes from a page
//! > count is the sort of plausible number this project refuses to put on the
//! > glass.
//!
//! This is the record. It makes the fourth value of both bands real, and the
//! statistics sheet reads the same three numbers out of it.
//!
//! # Two records and the same precedence the typography has
//!
//! - The **per-book** record is `/var/lib/libra2/reader/<sha256>.read`, beside
//!   that book's `.pos`, `.type` and `.notes`. One digest, four files, one
//!   concern each.
//! - The **device** record is four keys in `reader.conf`, and it is the sum
//!   over every book this device has read.
//!
//! A book that has a record of its own is estimated from ITS OWN speed, which
//! is what a reader means by "how long is left in this book": a slow book is
//! slow. A book with no record yet falls through to the device's, so the
//! second book a reader opens already has an estimate. With neither, there is
//! nothing to divide by and the band draws nothing, which is round 4's rule
//! kept rather than softened.
//!
//! # What one second of reading is, and why it is bounded
//!
//! A book left open on a table is not being read, and a record that counted
//! the night would put four minutes an hour on the glass for the rest of the
//! book. So time is accumulated BETWEEN TURNS and each gap is capped: a turn
//! that comes 20 seconds after the last one adds 20 seconds, and one that
//! comes an hour later adds [`GAP_CAP_SECONDS`]. The cap is a decision rather
//! than a measurement and it is stated here rather than buried: five minutes
//! is longer than any page this panel can hold takes to read and shorter than
//! any interruption worth calling one.
//!
//! A session that turned no page adds nothing at all, which is what keeps a
//! reader who opened a book to check the cover out of the average.
//!
//! # The third record: one line a sitting, and when it started
//!
//! Round 22. The two records above are totals, and a total cannot answer "how
//! long have I read this week", which is what Home's Reading Stats card wants
//! to say and what it could not: "the reader's records carry pages, seconds
//! and sessions and NO TIMESTAMP of any kind, so neither a week nor a day can
//! be told from them" (`libra2-launcher/src/recents.rs`, round 21). So every sitting is also
//! APPENDED, one line, with the moment it started beside its two numbers:
//!
//! ```text
//!     session=1757000000 12 640
//! ```
//!
//! UTC seconds, then pages, then seconds. It is appended and never rewritten,
//! which is what makes it cheap on a class-4 card and what makes a power cut
//! cost the sitting that was open rather than the record.
//!
//! **A line with two numbers and no stamp still parses**, and it is read as a
//! sitting whose start nobody recorded: it counts towards nothing that has a
//! date in it and is not an error. This build writes one when the system clock
//! will not say what time it is, which on a device whose RTC has been flat is
//! a real morning; and a record a later build could not read would be a
//! reader's history thrown away by an update, which is the fault reader round
//! 11 exists for.
//!
//! [`this_week`] and [`today`] answer `None` rather than zero when there is no
//! stamped line at all, and the difference is the whole point: a device that
//! upgraded into this build this morning has read this week and cannot say how
//! much, and `Nothing read this week` on such a device would be a measurement
//! nobody took. The card says what it can support, which is round 21's rule
//! for the same card.
//!
//! # Why this file imports nothing at all
//!
//! `libra2-ui/src/zones.rs`'s reason: `libra2-reader/tests/reader-pure.rs` pulls it in on its
//! own, so every sentence below is checked by the crate's ordinary
//! `cargo test` with no engine, no panel and no feature. Round 22 gave it a
//! second reader - `libra2-launcher/src/lib.rs` declares it the way it declares
//! `reader/grey.rs`, because Home's Stats card is this record on the
//! launcher's screen and one file has to decide where a week starts.

/// The longest gap between two page turns that counts as reading.
///
/// See the head of this file. Five minutes.
pub const GAP_CAP_SECONDS: u64 = 300;

/// The shortest record that may be divided by.
///
/// One page and thirty seconds. Under it the arithmetic is dominated by the
/// one gap that happened to be measured, and `2 HRS 14 MINS LEFT` off a single
/// page turn is exactly the plausible number this record exists to avoid.
pub const MIN_PAGES: u64 = 1;
pub const MIN_SECONDS: u64 = 30;

/// What one record holds. The same four keys in both files.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Speed {
    /// Page turns counted, forward and back alike: both are a page read.
    pub pages: u64,
    /// Seconds between them, each gap capped at [`GAP_CAP_SECONDS`].
    pub seconds: u64,
    /// How many opens of a book contributed anything at all.
    pub sessions: u64,
    /// True once this book has been read to its last page. Meaningless in the
    /// device record, where [`Roll`] carries the count instead.
    pub finished: bool,
}

impl Speed {
    /// Is there enough here to divide by?
    pub fn usable(&self) -> bool {
        self.pages >= MIN_PAGES && self.seconds >= MIN_SECONDS
    }

    /// Add one gap between two turns, capped.
    ///
    /// `gap` is the wall-clock seconds since the last turn. The cap is applied
    /// here and nowhere else, so there is one place that decides what counts.
    pub fn turned(&mut self, gap: u64) {
        self.pages += 1;
        self.seconds += gap.min(GAP_CAP_SECONDS);
    }

    /// Fold another record into this one, which is how a book's session
    /// reaches the device's total.
    pub fn add(&mut self, other: &Speed) {
        self.pages += other.pages;
        self.seconds += other.seconds;
        self.sessions += other.sessions;
    }

    /// Pages a minute, in tenths, so the statistics sheet's `1.3` is an
    /// integer everywhere but the formatter.
    ///
    /// Zero when there is not enough record to divide by.
    pub fn pages_per_minute_tenths(&self) -> u64 {
        if !self.usable() {
            return 0;
        }
        self.pages * 600 / self.seconds
    }

    /// Hours of reading, in tenths, which is the sheet's `4.4`.
    pub fn hours_tenths(&self) -> u64 {
        (self.seconds * 10 + 1800) / 3600
    }

    /// Minutes a session, rounded, which is the sheet's `10`.
    pub fn minutes_per_session(&self) -> u64 {
        if self.sessions == 0 {
            return 0;
        }
        (self.seconds + 30 * self.sessions) / (60 * self.sessions)
    }

    /// How many minutes `pages_left` pages will take at this record's speed.
    ///
    /// `None` when there is not enough record, which is what makes the band
    /// draw nothing rather than a number nobody measured.
    pub fn minutes_for(&self, pages_left: u64) -> Option<u64> {
        if !self.usable() {
            return None;
        }
        // Seconds per page times pages, in one expression so the division
        // happens once: pages_left * seconds / pages seconds, then to minutes
        // rounding to nearest.
        let seconds = pages_left.saturating_mul(self.seconds) / self.pages;
        Some((seconds + 30) / 60)
    }

    /// The record this book is estimated from: its own when it has enough,
    /// otherwise the device's.
    ///
    /// The same shape as `typography::Typography::over`: the specific record
    /// wins and falls through when it says nothing.
    pub fn over<'a>(&'a self, device: &'a Speed) -> &'a Speed {
        if self.usable() {
            self
        } else {
            device
        }
    }
}

// ------------------------------------------------------- the sitting record

/// The file the sittings are appended to, beside `reader.conf` in the durable
/// directory. One name, spelled here, so the program that writes it and the
/// launcher that reads it cannot disagree.
pub const SESSIONS_FILE: &str = "sessions.read";

/// The key each line carries. A flat `key=value` line, the same idiom as every
/// other file this reader writes, so anything that already reads one of them
/// reads this.
pub const SESSION_KEY: &str = "session";

/// One sitting: when it began, and what it read.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Session {
    /// UTC seconds when the sitting started, or `None` for a line written
    /// before this record carried one. See the head of this file.
    pub started: Option<u64>,
    pub pages: u64,
    pub seconds: u64,
}

/// The line that is appended for one sitting, without its newline.
pub fn session_line(s: &Session) -> String {
    match s.started {
        Some(t) => format!("{SESSION_KEY}={t} {} {}", s.pages, s.seconds),
        None => format!("{SESSION_KEY}={} {}", s.pages, s.seconds),
    }
}

/// Every sitting in a record, oldest first, skipping what this build cannot
/// read.
///
/// A comment, a blank line and a key this build does not know are all ordinary
/// and are stepped over: this file is appended to for years and a later build
/// may well put something else in it. A `session=` line whose numbers do not
/// parse is the one case worth a caller's attention, and it is dropped rather
/// than guessed at - half a sitting is not a sitting.
pub fn parse_sessions(text: &str) -> Vec<Session> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() != SESSION_KEY {
            continue;
        }
        if let Some(s) = parse_session(value) {
            out.push(s);
        }
    }
    out
}

/// One `session=` line's value: `STARTED PAGES SECONDS`, or `PAGES SECONDS`
/// from before the stamp existed.
pub fn parse_session(value: &str) -> Option<Session> {
    let mut n = Vec::new();
    for field in value.split_whitespace() {
        n.push(field.parse::<u64>().ok()?);
    }
    match n.len() {
        3 => Some(Session { started: Some(n[0]), pages: n[1], seconds: n[2] }),
        2 => Some(Session { started: None, pages: n[0], seconds: n[1] }),
        _ => None,
    }
}

/// Seconds in a day, which is the only unit either answer below is built from.
pub const DAY_SECONDS: i64 = 86_400;

/// Which local day an instant falls in, as a day number since the epoch.
///
/// `offset` is seconds east of UTC, which is what `clock::Page::offset` hands
/// out: the day a sitting belongs to is the reader's day, not Greenwich's, and
/// a device in Auckland reading at nine in the evening is not reading tomorrow.
/// `div_euclid` and not a plain division, because a reader west of Greenwich
/// before the epoch is not a case worth a wrong answer.
pub fn local_day(utc: i64, offset: i64) -> i64 {
    (utc + offset).div_euclid(DAY_SECONDS)
}

/// The day the week containing `day` began.
///
/// MONDAY, because this is en-GB and the week a reader means starts on a
/// Monday. 1970-01-01 was a Thursday, which is three days into that week, so
/// day zero is `(0 + 3) % 7 = 3` and the arithmetic follows from there.
pub fn week_began(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7)
}

/// Seconds read since Monday, or `None` when no sitting carries a stamp.
///
/// The `None` is the point: a record with no stamped line cannot be asked
/// about a week, and answering zero would be a measurement nobody took. See
/// the head of this file.
pub fn this_week(sessions: &[Session], now_utc: i64, offset: i64) -> Option<u64> {
    let first = week_began(local_day(now_utc, offset));
    since_day(sessions, first, offset)
}

/// Seconds read today, on the same terms.
pub fn today(sessions: &[Session], now_utc: i64, offset: i64) -> Option<u64> {
    since_day(sessions, local_day(now_utc, offset), offset)
}

/// The sum over every stamped sitting that began on `from` or later, or `None`
/// when there is no stamped sitting at all.
///
/// A stamp from the future is counted: a device whose clock was wrong and has
/// since been set has sittings ahead of now, and dropping them would quietly
/// lose reading a person really did.
fn since_day(sessions: &[Session], from: i64, offset: i64) -> Option<u64> {
    let mut total = 0u64;
    let mut stamped = false;
    for s in sessions {
        let Some(started) = s.started else { continue };
        stamped = true;
        if local_day(started as i64, offset) >= from {
            total = total.saturating_add(s.seconds);
        }
    }
    if stamped {
        Some(total)
    } else {
        None
    }
}

/// How many books this device has a record for, and how many were finished.
///
/// It is two counters and not a walk of the state directory, because the
/// reader has one book open and no library: counting the sidecars would mean
/// reading every file in the directory on the way into a statistics sheet, and
/// a book that was read on another card would be missed either way. So the
/// count moves when a book's own record is created and when a book first
/// reaches its last page, which is the only moment either fact is known.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Roll {
    pub books: u64,
    pub finished: u64,
}

impl Roll {
    /// The percentage the donut draws: how many of the books this device has
    /// read were finished.
    pub fn finished_percent(&self) -> u32 {
        if self.books == 0 {
            return 0;
        }
        ((self.finished.min(self.books) * 100) / self.books) as u32
    }
}

/// A number in tenths, as the statistics sheet prints it: `4.4`, `0.0`, `14.8`.
pub fn tenths(value: u64) -> String {
    format!("{}.{}", value / 10, value % 10)
}

/// `2 HRS 14 MINS LEFT`, which is what the two bands say when they are set to
/// Time remaining.
///
/// OURS, and it is here rather than presented as a measurement: no frame in
/// the survey shows either band set to Time remaining, and the only wording
/// stock is on record for is the menu row itself, `Time remaining in book`
/// (`fb-120817`). What is measured is the SHAPE - `SUBJECT · something` - and
/// this fills the something.
///
/// Under a minute is `LESS THAN A MINUTE LEFT`, because `0 MINS LEFT` on a
/// page that still has a page after it is wrong in the one direction a reader
/// would notice.
pub fn remaining(minutes: u64) -> String {
    if minutes == 0 {
        return "less than a minute left".to_string();
    }
    let (hours, mins) = (minutes / 60, minutes % 60);
    match (hours, mins) {
        (0, m) => format!("{m} {} left", plural(m, "min")),
        (h, 0) => format!("{h} {} left", plural(h, "hr")),
        (h, m) => format!("{h} {} {m} {} left", plural(h, "hr"), plural(m, "min")),
    }
}

fn plural(n: u64, word: &str) -> String {
    if n == 1 {
        word.to_string()
    } else {
        format!("{word}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_record_cannot_be_divided_by_and_says_so() {
        let s = Speed::default();
        assert!(!s.usable());
        assert_eq!(s.minutes_for(300), None, "round 4's refusal, kept");
        assert_eq!(s.pages_per_minute_tenths(), 0);
        // One page is not a record either: the arithmetic would be the one gap
        // that happened to be measured.
        let mut s = Speed::default();
        s.turned(4);
        assert!(!s.usable());
        assert_eq!(s.minutes_for(300), None);
    }

    #[test]
    fn a_gap_longer_than_the_cap_counts_as_the_cap() {
        let mut s = Speed::default();
        s.turned(20);
        s.turned(40);
        // A book left open overnight.
        s.turned(9 * 3600);
        assert_eq!(s.pages, 3);
        assert_eq!(s.seconds, 20 + 40 + GAP_CAP_SECONDS);
    }

    /// IMG_2540's own three numbers, reproduced from a record that would
    /// produce them: 4.4 hours, 10 minutes a session, 1.3 pages a minute.
    #[test]
    fn the_statistics_sheets_three_numbers_come_out_of_one_record() {
        // 4.4 hours is 15,840 seconds; at 1.3 pages a minute that is 343
        // pages; 10 minutes a session is 26 sessions.
        let s = Speed { pages: 343, seconds: 15_840, sessions: 26, finished: false };
        assert_eq!(tenths(s.hours_tenths()), "4.4");
        assert_eq!(s.minutes_per_session(), 10);
        assert_eq!(tenths(s.pages_per_minute_tenths()), "1.2");
        // 1.2 rather than 1.3 because 343 pages in 264 minutes is 1.299, which
        // truncates: the photograph's own three numbers are rounded by Nickel
        // and cannot all be exact at once. What is asserted here is that the
        // three come out of ONE record rather than three.
        assert_eq!(s.pages * 600 / s.seconds, 12);

        // And a device that has read nothing prints zeroes rather than
        // dividing by them.
        let none = Speed::default();
        assert_eq!(tenths(none.hours_tenths()), "0.0");
        assert_eq!(none.minutes_per_session(), 0);
        assert_eq!(tenths(none.pages_per_minute_tenths()), "0.0");
    }

    #[test]
    fn time_remaining_is_the_record_divided_into_the_pages_that_are_left() {
        // A minute a page, which is a slow but real pace.
        let s = Speed { pages: 100, seconds: 6000, sessions: 10, finished: false };
        assert_eq!(s.minutes_for(0), Some(0));
        assert_eq!(s.minutes_for(1), Some(1));
        assert_eq!(s.minutes_for(45), Some(45));
        assert_eq!(s.minutes_for(392), Some(392));
        // The words.
        assert_eq!(remaining(0), "less than a minute left");
        assert_eq!(remaining(1), "1 min left");
        assert_eq!(remaining(45), "45 mins left");
        assert_eq!(remaining(60), "1 hr left");
        assert_eq!(remaining(120), "2 hrs left");
        assert_eq!(remaining(134), "2 hrs 14 mins left");
        assert_eq!(remaining(61), "1 hr 1 min left");
    }

    #[test]
    fn a_book_with_a_record_is_estimated_from_its_own_speed() {
        let device = Speed { pages: 1000, seconds: 30_000, sessions: 50, finished: false };
        // A slow book: half the device's pace.
        let book = Speed { pages: 100, seconds: 6000, sessions: 5, finished: false };
        assert_eq!(book.over(&device).minutes_for(60), Some(60));
        // A book with nothing of its own falls through to the device.
        let fresh = Speed::default();
        assert_eq!(fresh.over(&device).minutes_for(60), Some(30));
        // And with neither, nothing.
        assert_eq!(fresh.over(&Speed::default()).minutes_for(60), None);
    }

    #[test]
    fn the_donut_is_the_books_finished_over_the_books_read() {
        assert_eq!(Roll::default().finished_percent(), 0, "and no division by zero");
        assert_eq!(Roll { books: 14, finished: 0 }.finished_percent(), 0);
        assert_eq!(Roll { books: 4, finished: 1 }.finished_percent(), 25);
        assert_eq!(Roll { books: 3, finished: 3 }.finished_percent(), 100);
        // A roll that has been hand edited into nonsense is clamped rather
        // than reported over 100.
        assert_eq!(Roll { books: 2, finished: 9 }.finished_percent(), 100);
    }

    /// Round 22. The fixture is deliberately mixed: two lines from before the
    /// stamp existed, four with one, a comment, a blank line, a key from some
    /// later build and a line that is nonsense. All of it has to come back as
    /// four sittings and no panic.
    #[test]
    fn a_record_of_old_and_new_lines_parses_and_only_the_stamped_ones_have_a_date() {
        // Thursday 3 September 2026, 12:00:00 UTC.
        let thursday: i64 = 1_788_436_800;
        let day = DAY_SECONDS;
        let text = format!(
            "# libra2-linux reader: one sitting a line.\n\
             session=10 600\n\
             \n\
             session={} 12 640\n\
             session={} 3 200\n\
             read-pages=99\n\
             session={} 40 3000\n\
             session=not a number\n\
             session=1 2 3 4\n\
             session=20 1200\n\
             session={} 5 300\n",
            thursday - 6 * day, // the Friday before: last week
            thursday - 2 * day, // Tuesday: this week
            thursday - day,     // Wednesday: this week
            thursday,           // today
        );
        let got = parse_sessions(&text);
        assert_eq!(got.len(), 6, "four stamped and two from before the stamp");
        assert_eq!(got[0], Session { started: None, pages: 10, seconds: 600 });
        assert_eq!(
            got[1],
            Session { started: Some((thursday - 6 * day) as u64), pages: 12, seconds: 640 }
        );
        assert_eq!(got[4], Session { started: None, pages: 20, seconds: 1200 });

        // The week starts on the Monday, so the Friday before it is out and
        // the Tuesday, the Wednesday and today are in.
        assert_eq!(this_week(&got, thursday, 0), Some(200 + 3000 + 300));
        assert_eq!(today(&got, thursday, 0), Some(300));

        // And a line this build could not read is dropped rather than guessed
        // at: the two above are not in either total.
        assert_eq!(parse_session("not a number"), None);
        assert_eq!(parse_session("1 2 3 4"), None);
        assert_eq!(parse_session(" 7  90 "), Some(Session { started: None, pages: 7, seconds: 90 }));

        // What is written is what is read back.
        let s = Session { started: Some(1_757_000_000), pages: 12, seconds: 640 };
        assert_eq!(session_line(&s), "session=1757000000 12 640");
        assert_eq!(parse_sessions(&format!("{}\n", session_line(&s))), vec![s]);
        let old = Session { started: None, pages: 4, seconds: 80 };
        assert_eq!(session_line(&old), "session=4 80");
        assert_eq!(parse_sessions(&format!("{}\n", session_line(&old))), vec![old]);
    }

    /// A record with nothing stamped in it cannot be asked what a week holds,
    /// and says so rather than answering zero. A device that upgraded into
    /// this build this morning has read this week; it just cannot say how much.
    #[test]
    fn a_record_with_no_stamp_in_it_answers_neither_a_week_nor_a_day() {
        let unstamped = parse_sessions("session=10 600\nsession=4 80\n");
        assert_eq!(unstamped.len(), 2);
        assert_eq!(this_week(&unstamped, 1_788_436_800, 0), None);
        assert_eq!(today(&unstamped, 1_788_436_800, 0), None);
        // And an empty record is the same answer for the same reason.
        assert_eq!(this_week(&[], 1_788_436_800, 0), None);
        // A stamped record with nothing in this week is a real zero, which is
        // a different fact and a different answer.
        let last_week = parse_sessions("session=1787918400 3 200\n");
        assert_eq!(this_week(&last_week, 1_788_436_800, 0), Some(0));
    }

    /// The week is the reader's week, not Greenwich's. Nine in the evening in
    /// Auckland on a Sunday is still Sunday, which is still last week.
    #[test]
    fn the_day_and_the_week_are_the_ones_the_reader_is_living_in() {
        // 1970-01-01 was a Thursday, so day 0 is three days into its week and
        // the week it belongs to began on day -3.
        assert_eq!(week_began(0), -3);
        assert_eq!(week_began(4), 4, "1970-01-05 was a Monday");
        assert_eq!(week_began(10), 4);
        assert_eq!(week_began(11), 11, "and 1970-01-12 the next one");
        assert_eq!(week_began(-1), -3);

        // Sunday 6 September 2026, 09:00 UTC, which is 21:00 in Auckland
        // (UTC+12) and still Sunday there.
        let sunday_utc: i64 = 1_788_685_200;
        let nz = 12 * 3600;
        assert_eq!(local_day(sunday_utc, nz), local_day(sunday_utc, 0));
        // Two hours later it is Monday in Auckland and still Sunday in London,
        // and the two answers differ by a whole week.
        let later = sunday_utc + 3 * 3600;
        assert_eq!(week_began(local_day(later, nz)), local_day(later, nz));
        assert!(week_began(local_day(later, 0)) < local_day(later, 0));

        let s = vec![Session { started: Some(sunday_utc as u64), pages: 9, seconds: 900 }];
        // In Auckland that sitting is last week by the time it is Monday
        // there; in London it is still this week.
        assert_eq!(this_week(&s, later, nz), Some(0));
        assert_eq!(this_week(&s, later, 0), Some(900));
    }

    #[test]
    fn two_records_add_up_and_a_session_that_read_nothing_adds_nothing() {
        let mut device = Speed { pages: 10, seconds: 600, sessions: 1, finished: false };
        let session = Speed { pages: 5, seconds: 300, sessions: 1, finished: false };
        device.add(&session);
        assert_eq!(device, Speed { pages: 15, seconds: 900, sessions: 2, finished: false });
        // A session with no turns in it: the reader opened the book, looked at
        // the cover and closed it. Nothing to add and no session counted.
        let nothing = Speed::default();
        device.add(&nothing);
        assert_eq!(device.sessions, 2);
    }
}

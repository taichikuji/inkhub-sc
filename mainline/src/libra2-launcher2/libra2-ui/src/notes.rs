//! The annotations in one book: the file they live in, and everything the
//! Annotations tab needs to draw a list of them.
//!
//! Reader round 6 ships the FORMAT and the reader of it. Round 7 makes
//! annotations, from the selection popup, and writes them back through
//! [`render`]. So every decision here is made once, by the side that only
//! reads, which is the side that finds out what a bad file costs.
//!
//! # The record
//!
//! One annotation per line, six fields, a single tab between each:
//!
//! ```text
//! kind <TAB> start <TAB> end <TAB> created <TAB> passage <TAB> note
//! ```
//!
//! - `kind` is `highlight`, `note` or `bookmark`, and it is what the reader
//!   MADE. See [`Filter`] for what that settles.
//! - `start` and `end` are the engine's own xpointers, opaque to this file:
//!   `/body/DocFragment[2]/body/p[17]/text()[1].104`. They are the same
//!   strings `libra2-ui/src/store.rs` keeps a page position in, for the same
//!   reason: a path into the document tree survives a reflow and a page
//!   number does not (`docs/reader/round-2-binding.md` section 4). A bookmark
//!   is one place rather than a span, so round 7 writes its position twice.
//! - `created` is seconds since the Unix epoch, as a decimal integer, and
//!   deliberately not a formatted date. This device has one clock and one
//!   formatter, in `libra2-ui/src/clock.rs`, and the offset that formatter uses is a
//!   setting a reader can change. A file carrying `3 September 2026` could
//!   not be re-rendered when they change it, or when they carry the device
//!   somewhere else; a number can, every time it is drawn. [`when`] is the
//!   drawing.
//! - `passage` is the text under the highlight. Empty for a bookmark, which
//!   marks a place and quotes nothing.
//! - `note` is the reader's own words. Empty for a plain highlight and for a
//!   bookmark.
//!
//! Lines that are empty, or whose first non-blank character is `#`, are
//! skipped. The file carries a comment header saying what it is, exactly as
//! `reader.conf` and the `.type` sidecar do, because somebody will open it.
//!
//! # Escaping, and only in the last two fields
//!
//! `passage` and `note` are the two fields that hold a reader's text, so they
//! are the two that are escaped, with backslashes: `\\` is a backslash, `\t`
//! is a tab and `\n` is a newline. Nothing else is escaped and nothing else
//! needs to be: the four other fields are a known word, two xpointers and a
//! number, none of which can carry a tab.
//!
//! An escape this file does not know, and a backslash at the very end of a
//! field, are both MALFORMED rather than taken literally. Round 7 never
//! writes either, so a file that has one is a file something else wrote or
//! something truncated, and guessing at it would be guessing at a reader's
//! own words.
//!
//! # Where the file goes, and the one thing this module does not decide
//!
//! `/var/lib/libra2/reader/<sha256 of the book's path>.notes`, beside that
//! book's `.pos` and `.type`: one digest, three files, one concern each, all
//! removed together when the book goes. [`EXT`] is the extension; the digest
//! and the state directory are `libra2-ui/src/store.rs`'s, and the path helper
//! belongs there rather than here.
//!
//! **THE OPEN QUESTION, for Fable rather than for this file.** That directory
//! is on p1, which the app contract makes CACHE class: "its loss on a p1
//! rebuild is by design" (`docs/apps.md` section 4). `store.rs` accepted that
//! for a page position and then said in as many words that "anything a reader
//! would be upset to lose belongs on p3", naming bookmarks and highlights.
//! Round 6's brief puts this file beside the position anyway, and that is
//! what is built here, because a builder does not move a reader's data on its
//! own judgement. But highlights a reader has made in their own hand are the
//! first thing this project has persisted that a flash would really cost
//! them, and somebody should decide whether that is right before round 7
//! starts filling the file.
//!
//! # What is in the struct and NOT in the file
//!
//! [`Annotation::page`] and [`Annotation::chapter`] are **not written and not
//! read**. They are filled in by the reader AFTER parsing, by asking the
//! engine where each `start` resolves to. They exist because the two things
//! stock's list does with an annotation, group it under a chapter band and
//! sort it by where it is, cannot be done with an xpointer: it is a path, not
//! an ordinal, and nobody can order two of them by looking. So the file keeps
//! what survives a reflow and the engine supplies what the list needs, every
//! time the list opens. A record straight out of [`parse`] therefore has
//! `page` 0 and an empty `chapter`, and [`arrange`] and [`bands`] over an
//! un-enriched list will say so plainly rather than inventing an order.
//!
//! # Why this file imports nothing
//!
//! `libra2-ui/src/zones.rs`'s reason, and `typography.rs`'s: `libra2-reader/tests/reader-pure.rs`
//! pulls the pure set in together, so the whole of this format is walked by
//! the crate's ordinary `cargo test` with no `reader` feature, no engine and
//! no panel. That includes the calendar arithmetic below, which is copied
//! from `libra2-ui/src/clock.rs` rather than called, and says so where it sits.

/// The extension on a book's annotations file, beside its `.pos` and `.type`.
///
/// The name is here, with the format, so that the one module that knows what
/// is in the file is the module that names it. `store.rs` joins it to the
/// digest.
pub const EXT: &str = "notes";

/// What the reader made.
///
/// Three kinds and no fourth: these are the three things stock's own Filter
/// menu offers (`docs/reader-survey/photos.md`, IMG_2496).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Highlight,
    Note,
    Bookmark,
}

impl Kind {
    /// The word in the file.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Highlight => "highlight",
            Kind::Note => "note",
            Kind::Bookmark => "bookmark",
        }
    }

    /// The word back again, or `None` for anything else.
    ///
    /// `None` rather than a report and a default, which is what
    /// `conf::Rotate::parse` does with an unknown word, and the difference is
    /// on purpose: a settings key that cannot be read has a sensible default
    /// and a record whose kind cannot be read has none. The caller reports it,
    /// because the caller is the one that knows the file and the line number.
    pub fn parse(s: &str) -> Option<Kind> {
        match s {
            "highlight" => Some(Kind::Highlight),
            "note" => Some(Kind::Note),
            "bookmark" => Some(Kind::Bookmark),
            _ => None,
        }
    }
}

/// One annotation, as the list draws it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Annotation {
    pub kind: Kind,
    /// The engine's own xpointer for where this starts.
    pub start: String,
    /// And where it ends. Equal to `start` for a bookmark.
    pub end: String,
    /// Seconds since the Unix epoch. See the head of this file for why this is
    /// a number.
    pub created: i64,

    /// The text that was highlighted. Empty for a bookmark.
    pub passage: String,
    /// The reader's own words. Empty for a plain highlight and for a bookmark.
    pub note: String,

    /// **NOT IN THE FILE.** Filled in by the reader after parsing, from the
    /// engine, so that the list can be sorted by where a note is. See the head
    /// of this file. Straight out of [`parse`] this is 0.
    pub page: usize,
    /// **NOT IN THE FILE.** Filled in the same way and for the same reason, so
    /// that the list can be grouped into stock's chapter bands. Straight out of
    /// [`parse`] this is empty.
    pub chapter: String,
}

// ---------------------------------------------------------------------------
// Escaping

/// A reader's text on its way into a field.
///
/// Public because round 7 writes the file and must escape exactly the way this
/// module unescapes. One function, one rule, one place to be wrong.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out
}

/// And back out of it, or what is wrong with it.
///
/// The error is a phrase rather than a type, because it has exactly one
/// caller and that caller puts it in the middle of a sentence that already
/// names the file and the line.
pub fn unescape(s: &str) -> Result<String, String> {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some(other) => return Err(format!("an escape this build does not know, \\{other}")),
            None => return Err("a backslash at the end of a field".to_string()),
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// The file

/// The comment header, which is the first thing anyone who opens the file
/// sees. Same idiom as `reader.conf` and the `.type` sidecar.
const HEADER: &str = "\
# libra2-linux reader: the annotations in this book.
# One per line, six fields, one tab between each:
#   kind<TAB>start<TAB>end<TAB>created<TAB>passage<TAB>note
# kind is highlight, note or bookmark. start and end are the engine's own
# positions. created is seconds since the Unix epoch, so that the date can be
# drawn in whatever time zone the device is set to.
# In the last two fields a backslash is written \\\\, a tab \\t, a newline \\n.
";

/// Every annotation in the file, in the order the file has them.
///
/// A line that will not parse is REPORTED on stderr, with `where_` and its own
/// line number, and skipped. The rest of the file still loads, and that is the
/// whole point of parsing line by line: one bad line must not cost a reader
/// every note they made in a book.
///
/// The line number counts every line in the file, comments and blanks
/// included, so that it is the number the reader's own editor shows against
/// the line.
pub fn parse(text: &str, where_: &str) -> Vec<Annotation> {
    let mut out = Vec::new();
    // `lines()` also drops a carriage return before the newline, so a file
    // that has been through another machine still reads. Nothing else about
    // the line is trimmed: a trailing tab is the empty `note` field, and a
    // space at the end of a note is the reader's.
    for (i, line) in text.lines().enumerate() {
        let number = i + 1;
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        match parse_line(line) {
            Ok(a) => out.push(a),
            Err(why) => say!("libra2-reader: {where_} line {number}: {why} - skipped"),
        }
    }
    out
}

/// Export must not replace an older complete file with a partially parsed list.
pub fn parse_strict(text: &str) -> Result<Vec<Annotation>, String> {
    text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .map(|(i, line)| parse_line(line).map_err(|e| format!("Annotation line {}: {e}", i + 1))).collect()
}

/// One line, or what is wrong with it. The five reasons a record is dropped
/// are all here, and there is no sixth.
fn parse_line(line: &str) -> Result<Annotation, String> {
    let fields: Vec<&str> = line.split('\t').collect();
    if fields.len() != 6 {
        return Err(format!(
            "{} fields, not 6 (kind, start, end, created, passage, note)",
            fields.len()
        ));
    }
    let kind = Kind::parse(fields[0]).ok_or_else(|| {
        format!(
            "kind {:?} is not one of highlight, note, bookmark",
            fields[0]
        )
    })?;
    if fields[1].is_empty() {
        return Err("the start position is empty".to_string());
    }
    if fields[2].is_empty() {
        return Err("the end position is empty".to_string());
    }
    let created: i64 = fields[3]
        .parse()
        .map_err(|_| format!("created {:?} is not a whole number of seconds", fields[3]))?;
    let passage = unescape(fields[4]).map_err(|why| format!("the passage has {why}"))?;
    let note = unescape(fields[5]).map_err(|why| format!("the note has {why}"))?;

    // A bookmark's start and end being equal is what round 7 WRITES, and it is
    // not checked here. A file that disagrees still names two places the
    // engine can resolve, and dropping the record over a difference nobody can
    // see on the glass would cost a reader a bookmark to gain nothing.
    Ok(Annotation {
        kind,
        start: fields[1].to_string(),
        end: fields[2].to_string(),
        created,
        passage,
        note,
        page: 0,
        chapter: String::new(),
    })
}

/// The whole file: the comment header, then one line per annotation.
///
/// Round trips through [`parse`] exactly, in the six fields the file has.
/// `page` and `chapter` do not come back, because they were never written:
/// see the head of this file.
pub fn render(list: &[Annotation]) -> String {
    let mut out = String::from(HEADER);
    for a in list {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            a.kind.as_str(),
            a.start,
            a.end,
            a.created,
            escape(&a.passage),
            escape(&a.note),
        ));
    }
    out
}

// ---------------------------------------------------------------------------
// The two menus on the control row

/// Stock's Filter menu, word for word (`docs/reader-survey/photos.md`,
/// IMG_2496). `fb-115829` shows the control row reading `Filter: All`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    All,
    Highlights,
    Notes,
    Bookmarks,
}

impl Filter {
    /// In the order the menu lists them, which is the order the chooser draws.
    pub const ALL: [Filter; 4] = [Filter::All, Filter::Highlights, Filter::Notes, Filter::Bookmarks];

    /// The word in a settings file: lower case, like every other key's value.
    pub fn as_str(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Highlights => "highlights",
            Filter::Notes => "notes",
            Filter::Bookmarks => "bookmarks",
        }
    }

    /// `None` for anything else, for [`Kind::parse`]'s reason: the caller knows
    /// where the word came from and this does not.
    pub fn parse(s: &str) -> Option<Filter> {
        Filter::ALL.into_iter().find(|f| f.as_str() == s)
    }

    /// The word on the glass, which is stock's own.
    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Highlights => "Highlights",
            Filter::Notes => "Notes",
            Filter::Bookmarks => "Bookmarks",
        }
    }

    /// Whether this annotation belongs in the filtered list.
    ///
    /// **A highlight that carries note text is still a HIGHLIGHT.** The kind is
    /// what the reader made, and the note text is a property of the record, not
    /// a second identity for it. Stock backs this up from both ends: adding a
    /// note in `fb-115401` turns the record into one with a note glyph on it,
    /// so the kind itself changes when the reader adds words, and round 7
    /// writes `note` at that moment. A `highlight` record that still carries
    /// note text is therefore a file disagreeing with itself, and the honest
    /// answer is the one the file gives: it says highlight, so it is one.
    /// Deciding the other way would put one record under two filters and make
    /// the counts on the control row not add up.
    pub fn keeps(self, a: &Annotation) -> bool {
        match self {
            Filter::All => true,
            Filter::Highlights => a.kind == Kind::Highlight,
            Filter::Notes => a.kind == Kind::Note,
            Filter::Bookmarks => a.kind == Kind::Bookmark,
        }
    }
}

/// Stock's Sort menu, word for word (IMG_2494). `fb-115829` shows `Sort:
/// Location` on its grey pill, which is how stock marks the control that was
/// last used, so Location is also what stock had chosen in the one frame there
/// is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    Recent,
    Location,
}

impl Sort {
    pub const ALL: [Sort; 2] = [Sort::Recent, Sort::Location];

    pub fn as_str(self) -> &'static str {
        match self {
            Sort::Recent => "recent",
            Sort::Location => "location",
        }
    }

    pub fn parse(s: &str) -> Option<Sort> {
        Sort::ALL.into_iter().find(|v| v.as_str() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            Sort::Recent => "Recent",
            Sort::Location => "Location",
        }
    }
}

/// The list the Annotations tab draws: filtered, then sorted.
///
/// **Both sorts break their ties on file order**, and they get that for
/// nothing because `sort_by` is stable and the list arrives in the order the
/// file had it. It matters more than it looks: two highlights made in the same
/// second, or two on the same page, are ordinary, and a list that shuffled
/// them between two openings of the same book would look broken to a reader
/// who had not touched anything. File order is also round 7's writing order,
/// so the tie-break is "whichever was written down first", which is the
/// nearest thing to an answer the file actually holds.
///
/// `Recent` is newest first, which is what the word means on a list of things
/// somebody made. `Location` is by [`Annotation::page`] ascending, which needs
/// the reader to have filled the page in from the engine first: a list nobody
/// has enriched has every page at 0, so Location leaves it in file order
/// rather than pretending to know.
pub fn arrange(list: &[Annotation], filter: Filter, sort: Sort) -> Vec<Annotation> {
    let mut out: Vec<Annotation> = list.iter().filter(|a| filter.keeps(a)).cloned().collect();
    match sort {
        Sort::Recent => out.sort_by(|a, b| b.created.cmp(&a.created)),
        Sort::Location => out.sort_by(|a, b| a.page.cmp(&b.page)),
    }
    out
}

/// The list cut into stock's chapter bands: the band's name, and the indices
/// into `list` that sit under it.
///
/// **Consecutive runs, not a grouping.** A band in this idiom is a run header
/// drawn above the rows that follow it, the way `CHAPTER 10` sits above the
/// note in `fb-115829`, and the same idiom is on the home screen's own lists.
/// A global grouping would be a different thing entirely, and it would be
/// wrong for `Sort::Recent`, where a reader who went back to chapter 3 after
/// chapter 10 has a list that visits chapter 3 twice and should say so both
/// times.
///
/// The name comes back as the chapter has it; the caller uppercases it for the
/// band, because `fb-115829` draws `CHAPTER 10` and the chapter itself is
/// `Chapter 10`. Uppercasing is the drawing's business, not the data's, and
/// this way a caller that wants the name for anything else still has it.
///
/// A list whose chapters have not been filled in yet comes back as one band
/// with an empty name. That is the truth about it, and a caller that draws a
/// blank band header will notice it has not asked the engine yet.
pub fn bands(list: &[Annotation]) -> Vec<(String, Vec<usize>)> {
    let mut out: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, a) in list.iter().enumerate() {
        match out.last_mut() {
            Some((name, rows)) if *name == a.chapter => rows.push(i),
            _ => out.push((a.chapter.clone(), vec![i])),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// The date column

/// The month names, en-GB, the same list `libra2-ui/src/clock.rs` carries. Copied rather
/// than imported for the reason at the head of this file: this module imports
/// nothing, so that the pure test target can pull it in on its own.
const MONTHS: [&str; 12] = [
    "JANUARY",
    "FEBRUARY",
    "MARCH",
    "APRIL",
    "MAY",
    "JUNE",
    "JULY",
    "AUGUST",
    "SEPTEMBER",
    "OCTOBER",
    "NOVEMBER",
    "DECEMBER",
];

/// Howard Hinnant's `civil_from_days`, which is the algorithm behind
/// std::chrono's civil calendar and the one `libra2-ui/src/clock.rs` already uses.
///
/// Here as well, rather than called, because this module imports nothing. Days
/// are counted from 1970-01-01; the shift by 719468 moves the epoch to
/// 0000-03-01, so that the leap day lands at the end of the era and the whole
/// thing is integer arithmetic with no special cases in it.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Which local calendar day an instant falls in.
///
/// `div_euclid` rather than a plain division, so that an instant before the
/// epoch, or one that the offset pushes before it, still lands on the day it
/// belongs to instead of rounding towards zero into the next one.
fn local_day(secs: i64, offset_seconds: i32) -> i64 {
    (secs + i64::from(offset_seconds)).div_euclid(86_400)
}

/// The word in the row's date column.
///
/// `offset_seconds` is the device's own offset from UTC, seconds east, which
/// is exactly what `clock::offset_at` gives the status strip. It is passed in
/// rather than looked up because this module imports nothing, and because a
/// date is only ever drawn beside a clock that has already worked its offset
/// out.
///
/// **`TODAY` is MEASURED**: `fb-115829` shows a note made that afternoon with
/// `TODAY` in its date column, in caps like the band above it.
///
/// **`YESTERDAY` and the dated form are OURS.** No frame in the survey set
/// shows an annotation older than the day it was photographed, so stock's own
/// word for a day-old note and its own format for a week-old one are both
/// unknown. `YESTERDAY` is the obvious partner to a measured `TODAY`, and the
/// dated form is `libra2-ui/src/clock.rs`'s own `short_date_text` in caps: `3 SEPTEMBER
/// 2026`, en-GB order, upper case because the row it sits in is upper case in
/// the frame. Both are guesses and a later photograph may retire them.
pub fn when(created: i64, now: i64, offset_seconds: i32) -> String {
    let day = local_day(created, offset_seconds);
    let today = local_day(now, offset_seconds);
    if day == today {
        return "TODAY".to_string();
    }
    if day == today - 1 {
        return "YESTERDAY".to_string();
    }
    let (year, month, dom) = civil_from_days(day);
    let name = MONTHS[(month as usize - 1) % 12];
    format!("{dom} {name} {year}")
}

// ---------------------------------------------------------------------------
// The empty state

/// What the tab says when the book has no annotations in it.
///
/// **GUESSED WORDING.** Round 6's brief asks for this line in our own
/// register.
///
/// Stock's own empty state is three centred lines (IMG_2492): that you do not
/// have any annotations in this book, and that when you add highlights, notes
/// and bookmarks they will appear here. Ours is one line and it is shorter on
/// purpose. The tab a reader is looking at is called Annotations, the control
/// row above the empty space already reads `Filter: All`, and a paragraph
/// explaining that annotations appear where annotations appear is a paragraph
/// nobody reads twice. There is no second line, and that is the whole of the
/// decision.
pub const EMPTY_STATE: &str = "No annotations yet";

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-09-03 00:00:00 UTC, which is the day `fb-115829` was taken, and
    /// the day the tests below count from.
    const SEP_3: i64 = 1_788_393_600;
    const HOUR: i64 = 3_600;
    const DAY: i64 = 86_400;

    fn made(kind: Kind, start: &str, created: i64, page: usize, chapter: &str) -> Annotation {
        Annotation {
            kind,
            start: start.to_string(),
            end: format!("{start}9"),
            created,
            passage: "a passage".to_string(),
            note: String::new(),
            page,
            chapter: chapter.to_string(),
        }
    }

    /// The file holds six fields and no more, so a record that has been
    /// through it comes back with the two enriched fields empty. Every test
    /// about the round trip compares against this.
    fn as_the_file_has_it(list: &[Annotation]) -> Vec<Annotation> {
        list.iter()
            .map(|a| Annotation { page: 0, chapter: String::new(), ..a.clone() })
            .collect()
    }

    fn sample() -> Vec<Annotation> {
        vec![
            Annotation {
                kind: Kind::Highlight,
                start: "/body/DocFragment[11]/body/p[4]/text()[1].0".to_string(),
                end: "/body/DocFragment[11]/body/p[4]/text()[1].37".to_string(),
                created: SEP_3 + 9 * HOUR,
                passage: "the allure of tariffs".to_string(),
                note: String::new(),
                page: 109,
                chapter: "Chapter 10".to_string(),
            },
            Annotation {
                kind: Kind::Note,
                start: "/body/DocFragment[11]/body/p[9]/text()[1].12".to_string(),
                end: "/body/DocFragment[11]/body/p[9]/text()[1].41".to_string(),
                created: SEP_3 + 14 * HOUR,
                passage: "a settlement of a kind".to_string(),
                note: "I love this".to_string(),
                page: 112,
                chapter: "Chapter 10".to_string(),
            },
            Annotation {
                kind: Kind::Bookmark,
                start: "/body/DocFragment[7]/body/p[1]/text()[1].0".to_string(),
                end: "/body/DocFragment[7]/body/p[1]/text()[1].0".to_string(),
                created: SEP_3 - 8 * HOUR,
                passage: String::new(),
                note: String::new(),
                page: 73,
                chapter: "Chapter 6".to_string(),
            },
        ]
    }

    #[test]
    fn the_file_survives_a_round_trip() {
        let want = sample();
        let text = render(&want);
        assert_eq!(parse(&text, "test"), as_the_file_has_it(&want));
        // And the header really is commented, because somebody will open it.
        assert!(text.starts_with("# libra2-linux reader: the annotations in this book."));
        assert!(text.contains("kind<TAB>start<TAB>end<TAB>created<TAB>passage<TAB>note"));
        // Six fields, five tabs, one line per record and nothing else.
        let records: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(records.len(), 3);
        for line in records {
            assert_eq!(line.matches('\t').count(), 5, "{line:?}");
        }
    }

    #[test]
    fn every_escape_survives_a_round_trip_including_a_tab_and_a_newline() {
        let want = vec![Annotation {
            kind: Kind::Note,
            start: "/body/DocFragment[12]/body/table[1]/tr[2]/td[1]/text()[1].0".to_string(),
            end: "/body/DocFragment[12]/body/table[1]/tr[2]/td[2]/text()[1].9".to_string(),
            created: SEP_3,
            passage: "1980\t21.4\n1990\t18.9".to_string(),
            note: "a backslash \\ and a \\t that is not a tab".to_string(),
            page: 0,
            chapter: String::new(),
        }];
        let text = render(&want);
        // The record really is one line: the newline in the passage is not one.
        assert_eq!(text.lines().filter(|l| !l.starts_with('#')).count(), 1);
        assert_eq!(parse(&text, "test"), want);
        // And the escaping is exactly the three sequences and nothing else.
        assert_eq!(escape("a\tb\nc\\d"), "a\\tb\\nc\\\\d");
        assert_eq!(unescape("a\\tb\\nc\\\\d").unwrap(), "a\tb\nc\\d");
        assert_eq!(unescape("plain 100% text").unwrap(), "plain 100% text");
    }

    #[test]
    fn a_backslash_at_the_end_of_a_field_and_an_unknown_escape_are_both_malformed() {
        // Neither is guessed at: a reader's own words are not the place to
        // improvise.
        assert!(unescape("half an escape \\").is_err());
        assert!(unescape("\\q").is_err());
        assert!(unescape("\\\\").is_ok(), "an escaped backslash is not a trailing one");
    }

    #[test]
    fn one_bad_line_costs_that_line_and_no_other() {
        let good = render(&sample());
        let mut text = String::new();
        for (i, line) in good.lines().enumerate() {
            text.push_str(line);
            text.push('\n');
            // A line of rubbish after the first record.
            if i == 6 {
                text.push_str("highlight\tonly three\tfields\n");
            }
        }
        let got = parse(&text, "test");
        assert_eq!(got.len(), 3, "the three good records all loaded");
        assert_eq!(got, as_the_file_has_it(&sample()));
    }

    #[test]
    fn each_of_the_five_reasons_drops_its_own_line_and_leaves_the_rest() {
        let ok = "highlight\t/a.0\t/a.9\t1788393600\tsomething\t";
        let bad = [
            // Too few fields, and too many.
            "highlight\t/a.0\t/a.9\t1788393600\tsomething",
            "highlight\t/a.0\t/a.9\t1788393600\tsomething\t\textra",
            // A kind nobody wrote.
            "quote\t/a.0\t/a.9\t1788393600\tsomething\t",
            // A date instead of a number of seconds.
            "highlight\t/a.0\t/a.9\t3 September 2026\tsomething\t",
            // No start, and no end.
            "highlight\t\t/a.9\t1788393600\tsomething\t",
            "highlight\t/a.0\t\t1788393600\tsomething\t",
            // A field that ends mid-escape.
            "highlight\t/a.0\t/a.9\t1788393600\tsomething\\\t",
        ];
        for line in bad {
            let text = format!("{ok}\n{line}\n{ok}\n");
            let got = parse(&text, "test");
            assert_eq!(got.len(), 2, "the good lines either side of {line:?}");
            assert_eq!(got[0].start, "/a.0");
        }
        // And the good line on its own is genuinely good, so the counts above
        // are measuring the bad one.
        assert_eq!(parse(ok, "test").len(), 1);
    }

    #[test]
    fn an_empty_file_and_a_comment_only_file_are_no_annotations() {
        assert!(parse("", "test").is_empty());
        assert!(parse(HEADER, "test").is_empty());
        assert!(parse("\n\n   \n# nothing but a comment\n\n", "test").is_empty());
        // Rendering nothing gives a file that says what it is and holds no
        // records, which is what a reader who deletes their last highlight
        // gets.
        assert_eq!(render(&[]), HEADER);
    }

    #[test]
    fn a_bookmark_is_one_position_written_twice_and_quotes_nothing() {
        let mark = sample().into_iter().nth(2).unwrap();
        assert_eq!(mark.start, mark.end);
        assert!(mark.passage.is_empty() && mark.note.is_empty());
        let back = parse(&render(&[mark.clone()]), "test");
        assert_eq!(back, as_the_file_has_it(&[mark]));
        // Two empty text fields means the line ends in two tabs, and that is
        // still six fields.
        assert_eq!(parse("bookmark\t/a.0\t/a.0\t1788393600\t\t", "test").len(), 1);
    }

    #[test]
    fn each_filter_shows_the_records_of_its_own_kind() {
        let list = sample();
        let count = |f: Filter| arrange(&list, f, Sort::Location).len();
        assert_eq!(count(Filter::All), 3);
        assert_eq!(count(Filter::Highlights), 1);
        assert_eq!(count(Filter::Notes), 1);
        assert_eq!(count(Filter::Bookmarks), 1);
        assert_eq!(
            arrange(&list, Filter::Bookmarks, Sort::Location)[0].kind,
            Kind::Bookmark
        );
    }

    #[test]
    fn a_highlight_that_carries_a_note_is_still_a_highlight() {
        // The record disagrees with itself: round 7 writes `note` the moment a
        // reader adds words. The kind is what is believed.
        let mut odd = made(Kind::Highlight, "/a.0", SEP_3, 4, "Chapter 1");
        odd.note = "words on a highlight".to_string();
        let list = vec![odd];
        assert_eq!(arrange(&list, Filter::Highlights, Sort::Recent).len(), 1);
        assert!(arrange(&list, Filter::Notes, Sort::Recent).is_empty());
        // And the note text is kept, so nothing a reader typed is thrown away
        // by the decision.
        assert_eq!(
            parse(&render(&list), "test")[0].note,
            "words on a highlight"
        );
    }

    #[test]
    fn recent_is_newest_first_and_two_made_in_the_same_second_keep_file_order() {
        let list = vec![
            made(Kind::Highlight, "/first.0", SEP_3, 10, "Chapter 1"),
            made(Kind::Highlight, "/second.0", SEP_3 + DAY, 20, "Chapter 2"),
            // Written down after the first and made in the same second as it.
            made(Kind::Note, "/third.0", SEP_3, 30, "Chapter 3"),
        ];
        let got = arrange(&list, Filter::All, Sort::Recent);
        let order: Vec<&str> = got.iter().map(|a| a.start.as_str()).collect();
        assert_eq!(order, ["/second.0", "/first.0", "/third.0"]);
        // Stable, so arranging the same list twice gives the same list.
        assert_eq!(arrange(&got, Filter::All, Sort::Recent), got);
    }

    #[test]
    fn location_is_by_page_and_two_on_one_page_keep_file_order() {
        let list = vec![
            made(Kind::Highlight, "/late.0", SEP_3 + DAY, 112, "Chapter 10"),
            made(Kind::Note, "/early.0", SEP_3, 73, "Chapter 6"),
            // The same page as the first, and written down after it.
            made(Kind::Bookmark, "/also-late.0", SEP_3 + 2 * DAY, 112, "Chapter 10"),
        ];
        let got = arrange(&list, Filter::All, Sort::Location);
        let order: Vec<&str> = got.iter().map(|a| a.start.as_str()).collect();
        assert_eq!(order, ["/early.0", "/late.0", "/also-late.0"]);
        // A list nobody has enriched has every page at 0, so Location leaves
        // it exactly as the file had it rather than inventing an order.
        let raw = parse(&render(&list), "test");
        assert_eq!(arrange(&raw, Filter::All, Sort::Location), raw);
    }

    #[test]
    fn the_bands_are_runs_so_a_chapter_can_come_round_again() {
        let list = vec![
            made(Kind::Note, "/a.0", SEP_3, 112, "Chapter 10"),
            made(Kind::Highlight, "/b.0", SEP_3, 115, "Chapter 10"),
            made(Kind::Bookmark, "/c.0", SEP_3, 30, "Chapter 3"),
            // Back to chapter 10, which a Recent sort does all the time.
            made(Kind::Highlight, "/d.0", SEP_3, 118, "Chapter 10"),
        ];
        let got = bands(&list);
        assert_eq!(got.len(), 3, "three runs, not two chapters");
        assert_eq!(got[0], ("Chapter 10".to_string(), vec![0, 1]));
        assert_eq!(got[1], ("Chapter 3".to_string(), vec![2]));
        assert_eq!(got[2], ("Chapter 10".to_string(), vec![3]));
        // The caller uppercases: `fb-115829` draws CHAPTER 10.
        assert_eq!(got[0].0.to_uppercase(), "CHAPTER 10");
        // An empty list has no bands, and an un-enriched one is a single band
        // with nothing to call itself.
        assert!(bands(&[]).is_empty());
        let raw = parse(&render(&list), "test");
        assert_eq!(bands(&raw), vec![(String::new(), vec![0, 1, 2, 3])]);
    }

    #[test]
    fn the_date_column_says_today_then_yesterday_then_the_date() {
        let now = SEP_3 + 14 * HOUR; // 2026-09-03, early afternoon.
        assert_eq!(when(now - HOUR, now, 0), "TODAY");
        assert_eq!(when(SEP_3, now, 0), "TODAY", "midnight is still today");
        assert_eq!(when(SEP_3 - HOUR, now, 0), "YESTERDAY");
        assert_eq!(when(SEP_3 - DAY, now, 0), "YESTERDAY");
        // One second before yesterday began is the day before that, and it is
        // dated rather than given a third word of its own.
        assert_eq!(when(SEP_3 - DAY - 1, now, 0), "1 SEPTEMBER 2026");
        assert_eq!(when(SEP_3 - 5 * DAY, now, 0), "29 AUGUST 2026");
        // A year back, so the year in the string is doing something.
        assert_eq!(when(SEP_3 - 365 * DAY, now, 0), "3 SEPTEMBER 2025");
        // And a note made after `now`, which a clock set backwards can
        // produce, is today rather than a panic.
        assert_eq!(when(now + HOUR, now, 0), "TODAY");
    }

    #[test]
    fn the_offset_decides_which_local_day_a_note_falls_in() {
        // East of UTC. 23:00 UTC is already tomorrow morning in Helsinki, and
        // a note made an hour earlier is on that same local day.
        let east = 3 * HOUR as i32;
        let now = SEP_3 + 23 * HOUR;
        assert_eq!(when(now - HOUR, now, east), "TODAY");
        // In UTC those two instants are 22:00 and 23:00 on the 3rd, and the
        // local day they share is the 4th, so the offset really moved them.
        assert_eq!(when(SEP_3 + 20 * HOUR, now, east), "YESTERDAY");
        assert_eq!(when(SEP_3 + 20 * HOUR, now, 0), "TODAY", "and in UTC it is not");

        // West of UTC. 01:00 UTC is still the previous evening in New York.
        let west = -(5 * HOUR as i32);
        let now = SEP_3 + HOUR;
        assert_eq!(when(SEP_3 - HOUR, now, west), "TODAY");
        assert_eq!(when(SEP_3 - HOUR, now, 0), "YESTERDAY", "and in UTC it is not");
        // A note from the local morning before: 18:00 UTC on the 1st is the
        // early afternoon of the 1st in New York, one local day back.
        assert_eq!(when(SEP_3 - 30 * HOUR, now, west), "YESTERDAY");
        // The dated form is worked out in local time too: 04:00 UTC on the
        // 29th is the evening of the 28th in New York.
        assert_eq!(when(SEP_3 - 5 * DAY + 4 * HOUR, now, west), "28 AUGUST 2026");
    }

    #[test]
    fn the_words_the_two_menus_draw_are_stocks_own() {
        // IMG_2496 and IMG_2494, in the order the menus list them.
        let filters: Vec<&str> = Filter::ALL.iter().map(|f| f.label()).collect();
        assert_eq!(filters, ["All", "Highlights", "Notes", "Bookmarks"]);
        let sorts: Vec<&str> = Sort::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(sorts, ["Recent", "Location"]);
        // Every word round trips through a settings file, and a word from
        // somewhere else is None rather than a quiet default.
        for f in Filter::ALL {
            assert_eq!(Filter::parse(f.as_str()), Some(f));
        }
        for s in Sort::ALL {
            assert_eq!(Sort::parse(s.as_str()), Some(s));
        }
        assert_eq!(Filter::parse("All"), None, "the file's word is lower case");
        assert_eq!(Sort::parse("newest"), None);
        assert_eq!(Kind::parse("quote"), None);
        // And the empty state is one line of our own.
        assert_eq!(EMPTY_STATE, "No annotations yet");
        assert!(!EMPTY_STATE.contains('\n'));
    }

    #[test]
    fn the_fixture_on_disk_holds_the_five_records_it_shows() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/reader-annotations.notes");
        let text = std::fs::read_to_string(path).expect("the fixture is beside the crate");
        let got = parse(&text, path);

        // Six lines that look like records, one of which will not parse.
        let lines = text
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
            .count();
        assert_eq!(lines, 6);
        assert_eq!(got.len(), 5, "the line with no start position is dropped");

        assert_eq!(got[0].kind, Kind::Highlight);
        assert_eq!(got[0].passage, "the allure of tariffs");
        assert_eq!(got[0].note, "");

        // `fb-115829`'s own row: a note, on a passage, reading `I love this`,
        // made on the afternoon of the day the frame was taken.
        assert_eq!(got[1].kind, Kind::Note);
        assert_eq!(got[1].note, "I love this");
        assert_eq!(got[1].created, SEP_3 + 14 * HOUR);
        assert_eq!(when(got[1].created, SEP_3 + 15 * HOUR, 0), "TODAY");

        // The record after the malformed line, which loaded anyway.
        assert_eq!(got[2].kind, Kind::Bookmark);
        assert_eq!(got[2].start, got[2].end);
        assert_eq!(got[2].passage, "");

        // The escaped record: a real tab and a real newline came back.
        assert_eq!(got[3].passage, "1980\t21.4\n1990\t18.9");
        assert_eq!(got[3].note, "a backslash \\ in a note");

        // And an older one, so the date column has something to date.
        assert_eq!(when(got[4].created, SEP_3 + 15 * HOUR, 0), "29 AUGUST 2026");

        // Nothing on disk has a page or a chapter, because neither is in the
        // file.
        assert!(got.iter().all(|a| a.page == 0 && a.chapter.is_empty()));

        // And what came off the disk goes back down exactly as it came up.
        assert_eq!(parse(&render(&got), path), got);
    }
}

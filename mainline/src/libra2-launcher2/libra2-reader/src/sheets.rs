//! What the three sheets hold, and every rule they share.
//!
//! Reader round 6. The table of contents, the Annotations tab and in-book
//! Search are three different lists in one shell: the same 25 px inset dialog,
//! the same paging, the same scrollbar. So the paging arithmetic, the rule
//! that says which entry a reader is inside, the search history and the
//! flattening of a dictionary entry into lines all live here, where the
//! crate's ordinary `cargo test` can walk them.
//!
//! # Why this file imports nothing but its two neighbours
//!
//! `libra2-ui/src/zones.rs`'s reason. It uses `geom` for the two capacities and
//! `dict` for the type a dictionary entry comes back as, both of which are
//! already in the pure set, so `libra2-reader/tests/reader-pure.rs` runs everything below
//! with no engine, no panel and no feature.

use crate::chapter;
use crate::dict::{Definition, Hit};
use crate::geom::{Bands, Geom, Vertical, SEARCH_HISTORY};

/// The sentence the Margins sheet puts under its two cells: the rows the page
/// box is on right now (round 56).
///
/// THE ROWS AND NOT AN ADJECTIVE. The choice is a measurement, the two bands
/// move it as well, and a reader who turns the footer off should be able to
/// see what that did without opening a log. Composed here rather than in the
/// scene, like every other string this reader draws, so `libra2-reader/tests/reader-pure.rs`
/// holds it to the same table the engine is handed.
pub fn vertical_rows(g: &Geom, bands: Bands, vertical: Vertical) -> String {
    format!(
        "The page runs rows {} to {}, with the header {} and the footer {}.",
        g.box_head(bands, vertical),
        g.box_foot(bands, vertical),
        if bands.header { "on" } else { "off" },
        if bands.footer { "on" } else { "off" },
    )
}

/// Which sheet is up, if any.
///
/// One value rather than three flags, for the panels' own reason: the sheets
/// are mutually exclusive and three flags would be three chances to leave two
/// of them true.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sheet {
    #[default]
    None,
    /// The two tabs of one dialog (`fb-114721`, `fb-115829`).
    Toc,
    Annot,
    /// The Search sheet, which is its own dialog with a back arrow where the
    /// other two have an X (IMG_2497).
    Search,
}

impl Sheet {
    /// The name the window's `sheet` property takes, which is also the name
    /// the hit test reports.
    pub fn as_str(self) -> &'static str {
        match self {
            Sheet::None => "",
            Sheet::Toc => "toc",
            Sheet::Annot => "annot",
            Sheet::Search => "search",
        }
    }

    pub fn parse(name: &str) -> Option<Sheet> {
        match name {
            "toc" => Some(Sheet::Toc),
            "annot" => Some(Sheet::Annot),
            "search" => Some(Sheet::Search),
            _ => None,
        }
    }
}

/// Where a book opens, when the launcher asked for somewhere other than the
/// page (round 21).
///
/// `docs/apps.md` section 4: `LIBRA2_OPEN_TO`, and `open-to=` in the residency
/// open file, carry one of these words. It exists because Home's long-press
/// menu has rows that are ABOUT a book rather than in it - View Details,
/// Annotations, the reading stats behind the Stats card - and the reader owns
/// all three. The launcher names the destination; this reader decides what
/// landing there means, which is the same split every other line of that
/// contract keeps.
///
/// [`Landing::Page`] is the default and the ordinary case: open the book where
/// the reader left it and draw nothing over it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Landing {
    #[default]
    Page,
    Details,
    Annotations,
    Stats,
}

impl Landing {
    pub const ALL: [Landing; 4] =
        [Landing::Page, Landing::Details, Landing::Annotations, Landing::Stats];

    pub fn as_str(self) -> &'static str {
        match self {
            Landing::Page => "",
            Landing::Details => "details",
            Landing::Annotations => "annotations",
            Landing::Stats => "stats",
        }
    }

    /// Parse the word. An EMPTY value is the ordinary open and says nothing;
    /// anything else that is not one of the three is REPORTED and read as the
    /// page, which is `prefs.rs`'s own rule for a word that arrived from
    /// outside this program: the book still opens, and the log says why it did
    /// not land where it was told to.
    ///
    /// ROUND 55: A WORD THAT BEGINS WITH A SLASH IS A PLACE IN THE BOOK and
    /// not a destination this file knows about, so it is the ordinary open and
    /// says nothing here. [`position`] is the other half of the same
    /// value; see its own note for why the contract needed no new key.
    pub fn parse(word: &str) -> Landing {
        let word = word.trim();
        if word.is_empty() || position(word).is_some() {
            return Landing::Page;
        }
        match Landing::ALL.iter().copied().find(|l| l.as_str() == word) {
            Some(l) => l,
            None => {
                say!(
                    "libra2-reader: open-to={word:?} is not one of details, annotations, \
                     stats - opening the book at the page instead"
                );
                Landing::Page
            }
        }
    }
}

/// The place in the book `open-to` names, when it names one (round 55).
///
/// # Why this is the same value and not a new key
///
/// The contract's words for `LIBRA2_OPEN_TO` are "one word, no spaces", and
/// "the contract fixes no vocabulary beyond the shape, because a second app
/// that opened files would have its own places to land" (`docs/apps.md`
/// section 4b). An xpointer is one word with no spaces - `/body/DocFragment[3]/body/p[7]/text()[0].42` -
/// so a place in a book is a destination of exactly the shape the contract
/// already carries, and it arrives in BOTH spellings for nothing, which is
/// what a resident reader resuming needs.
///
/// # What tells the two apart
///
/// A LEADING SLASH, and nothing else. Every position this engine hands out is
/// an absolute path into the document tree and begins with one; none of the
/// three words does, and no word a later round adds may. That is a rule about
/// this reader's own vocabulary rather than about the contract, so it is
/// written here where the vocabulary is.
///
/// A value with whitespace in it is NOT a position: the contract's own shape
/// says one word, and something that arrived with a space in it was mangled on
/// its way here. It is reported and the book opens at the page, which is what
/// every other value this file does not understand does.
pub fn position(word: &str) -> Option<&str> {
    let word = word.trim();
    if !word.starts_with('/') {
        return None;
    }
    if word.chars().any(char::is_whitespace) {
        say!(
            "libra2-reader: open-to={word:?} looks like a place in the book and has a space in \
             it, so it is not one - opening the book at the page instead"
        );
        return None;
    }
    Some(word)
}

/// One entry of the table of contents, as the sheet needs it.
///
/// The engine gives a depth, a title, a page and an xpointer
/// (`Document::toc`). All four are kept: the depth is the indent, the page is
/// what decides which entry the reader is inside, and the xpointer is what a
/// tap goes to, because a page number moves when the type does and a path into
/// the document tree does not.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TocItem {
    pub title: String,
    pub depth: u32,
    pub page: usize,
    pub position: String,
}

/// How far in one entry's own words are drawn, in levels.
///
/// Depth 1 is flush with the row divider and every level after it is one
/// compact 40 px step in (round 31). CAPPED AT TWO
/// STEPS, because a book with a five level table would otherwise push its
/// deepest entries into the scrollbar, and stock's own set carries nothing
/// deeper than two.
pub fn indent_of(depth: u32) -> u32 {
    depth.saturating_sub(1).min(2)
}

/// Which entry the reader is inside: the LAST one whose start page is at or
/// before this page.
///
/// Last, and not the outermost or the deepest, which is `libra2-reader/src/chapter.rs`'s
/// own rule and stock's: `fb-114619` bolds `Chapter 10` and not the
/// `Part II: Retribution` above it, and both start at or before page 109.
///
/// `None` for a book with no table of contents, and for a page before the
/// first entry.
pub fn current_entry(items: &[TocItem], page: usize) -> Option<usize> {
    items.iter().rposition(|e| e.page <= page && e.page > 0)
}

/// How many pages a list of `total` rows takes at `per` rows a page.
///
/// An empty list is one page, which is the page that carries the empty state.
pub fn pages(total: usize, per: usize) -> usize {
    let per = per.max(1);
    total.div_ceil(per).max(1)
}

/// The half open range of rows one page shows, clamped to the list.
pub fn page_slice(total: usize, per: usize, page: usize) -> (usize, usize) {
    let per = per.max(1);
    let start = (page * per).min(total);
    (start, (start + per).min(total))
}

/// The page a row falls on.
pub fn page_of(index: usize, per: usize) -> usize {
    index / per.max(1)
}

/// A page number moved by one, clamped rather than wrapped.
///
/// Clamped because the two chevrons are drawn grey at the ends (stock's own,
/// `fb-114721` against `fb-114619`), so a reader can see there is nothing
/// there and a press that wrapped would be a surprise.
pub fn step_page(page: usize, pages: usize, delta: i32) -> usize {
    let last = pages.saturating_sub(1);
    if delta < 0 {
        page.saturating_sub(delta.unsigned_abs() as usize)
    } else {
        (page + delta as usize).min(last)
    }
}

// ---------------------------------------------------------------------------
// the one question that is not about a mark on the page (round 30)

/// "Another device is further on in this book. Continue from there?"
///
/// It is drawn by the SAME dialog as the delete confirmation - the heading in
/// the head serif, two lines of sans under it, an X in the corner and two
/// level 217 buttons - with the stem left off, because there is nothing on the
/// page for a stem to point at. `geom::Geometry::plain_ask_box` places it and
/// every other number is `ask_box`'s own.
///
/// THE WORDS ARRIVE FINISHED. `libra2-ui/src/kosync.rs` composes them, because it is the
/// module that knows what the server said and what this device is called, and
/// because this file imports nothing outside the pure set (see the head).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SyncAsk {
    /// The position on the other device, which is what a Yes goes to.
    pub position: String,
    /// The label, and it is a label rather than the question.
    pub heading: String,
    /// The question, with the page and the other device's name in it.
    pub body: String,
}

/// The two buttons, and they are here rather than in `libra2-ui/src/kosync.rs` for the
/// reason `select::ASK_CANCEL` is beside `select::Ask`: a sheet's own words
/// live with the sheet.
///
/// `Not now` rather than `Cancel`, because nothing is being cancelled. The
/// book is where it is, and the offer comes back the next time the other
/// device moves.
pub const SYNC_ASK_NO: &str = "Not now";
pub const SYNC_ASK_YES: &str = "Yes";

/// The name the window's `ask` property takes for this one, which is also what
/// the hit test reports. It is not one of [`Ask`]'s three words
/// (`libra2-reader/src/select.rs`), so a harness asking which dialog is up gets an
/// answer it cannot confuse with a deletion.
pub const SYNC_ASK: &str = "sync";

// ---------------------------------------------------------------------------
// in-book search

/// One match, as the results list draws it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Match {
    /// Where it is, which is what a tap goes to.
    pub position: String,
    /// The chapter it is in, for the band above the row.
    pub chapter: String,
    /// The words round it.
    pub passage: String,
}

/// How much of the paragraph a result row quotes.
///
/// Long enough to recognise the sentence and short enough for one line of the
/// reading face in the sheet's own column. GUESSED: stock's own results were
/// never captured.
pub const SNIPPET: usize = 76;

/// The words round a match, taken out of the paragraph it is in.
///
/// ONE RULE, IN ONE PLACE, since round 55: `words::snippet` is what the
/// launcher's own IN BOOKS row quotes with, and a result row here and a result
/// row there should cut a passage the same way. What is this sheet's own is
/// the WIDTH, because the two rows are set in different faces in columns of
/// different sizes.
pub fn snippet(paragraph: &str, needle: &str) -> String {
    crate::words::snippet(paragraph, needle, SNIPPET)
}

/// Put a search at the head of the remembered ones.
///
/// Most recent first, no repeats, and the oldest falls off the end at
/// [`SEARCH_HISTORY`]. An empty search is not remembered, because it is not a
/// search.
///
/// The comparison that decides a repeat is case insensitive: a reader who
/// searched `Allure` and then `allure` has searched for one thing, and stock's
/// own field is case insensitive too.
pub fn remember(history: &mut Vec<String>, word: &str) {
    let word = word.trim();
    if word.is_empty() {
        return;
    }
    history.retain(|w| !w.eq_ignore_ascii_case(word));
    history.insert(0, word.to_string());
    history.truncate(SEARCH_HISTORY);
}

// ---------------------------------------------------------------------------
// the dictionary panel

/// One line of the dictionary panel's body.
///
/// The panel is a list of lines rather than a block of text because
/// `fb-114806` lays it out that way: everything sits on a 47 px pitch, at one
/// of three left edges, and the panel pages by lines.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    pub text: String,
    /// 0 the headword's own line and a part of speech, 1 a numbered sense, 2
    /// an example. `fb-114806` puts them at x 105, 124 and 176.
    pub indent: u32,
    /// True for the headword itself, which is the one line the panel sets in
    /// the reading face rather than in the italic.
    pub head: bool,
}

/// A whole entry, flattened into the lines the panel draws.
///
/// The headword first, then each sense: its part of speech on its own line
/// where it has one, the numbered gloss, and each example under it. That is
/// the order `fb-114806` has for `allure`, which carries a headword line, a
/// numbered sense and two examples, then a second part of speech and its own
/// sense and example.
pub fn lines(def: &Definition) -> Vec<Line> {
    let mut out = Vec::new();
    out.push(Line { text: def.headword.clone(), indent: 0, head: true });
    let mut last_pos = String::new();
    for (i, sense) in def.senses.iter().enumerate() {
        if !sense.part_of_speech.is_empty() && sense.part_of_speech != last_pos {
            out.push(Line { text: sense.part_of_speech.clone(), indent: 0, head: false });
            last_pos = sense.part_of_speech.clone();
        }
        out.push(Line { text: format!("{}. {}", i + 1, sense.gloss), indent: 1, head: false });
        for example in &sense.examples {
            out.push(Line { text: format!("\u{201c}{example}\u{201d}"), indent: 2, head: false });
        }
    }
    out
}

/// What the panel says it looked up, when that is not what it was asked.
///
/// A reader who long pressed `flies` is reading the entry for `fly` and should
/// be told so; a reader who long pressed `allure` should not be told anything.
/// Stock's own wording for this is not in the survey, so this is ours.
pub fn matched_note(hit: &Hit) -> String {
    if hit.matched.eq_ignore_ascii_case(&hit.asked) {
        String::new()
    } else {
        format!("{} \u{2192} {}", hit.asked, hit.matched)
    }
}

/// How many pages a panel showing several answers has (round 54).
///
/// The sum of each answer's own pages, and NOT the pages of all the lines run
/// together: an answer starts on a page of its own, because the panel names
/// the dictionary the page came from and a page with the tail of one entry and
/// the head of another could only name one of them.
///
/// An empty list is one page, which is `pages`'s own rule for the page that
/// carries an empty state.
pub fn answer_pages(lines_each: &[usize], per: usize) -> usize {
    if lines_each.is_empty() {
        return 1;
    }
    lines_each.iter().map(|n| pages(*n, per)).sum()
}

/// Which answer a page of the panel belongs to, and which of that answer's own
/// pages it is.
///
/// `None` for a page past the end, which a clamped chevron cannot reach and a
/// caller should still not have to guess about.
pub fn locate(lines_each: &[usize], per: usize, page: usize) -> Option<(usize, usize)> {
    let mut left = page;
    for (i, lines) in lines_each.iter().enumerate() {
        let has = pages(*lines, per);
        if left < has {
            return Some((i, left));
        }
        left -= has;
    }
    None
}

/// A whole lookup, flattened into the lines the panel draws.
///
/// [`lines`] plus the one thing a Definition does not know: what the reader
/// actually asked for. A stem that hit gets a line of its own under the
/// headword, so the panel never shows the entry for `fly` to somebody who
/// pressed `flies` without saying which is which.
pub fn hit_lines(hit: &Hit) -> Vec<Line> {
    let mut out = lines(&hit.definition);
    let note = matched_note(hit);
    if !note.is_empty() {
        out.insert(1, Line { text: note, indent: 0, head: false });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict::Sense;

    fn item(title: &str, depth: u32, page: usize) -> TocItem {
        TocItem {
            title: title.to_string(),
            depth,
            page,
            position: format!("/body/DocFragment[{page}]"),
        }
    }

    /// `fb-114721` and `fb-114619`, as a table: two levels, a part that goes
    /// back out to the first, and the entry the reader is inside.
    #[test]
    fn the_indent_and_the_current_entry_are_the_two_toc_frames() {
        let toc = vec![
            item("Cover", 1, 1),
            item("Title Page", 1, 2),
            item("Part I: Whirlwind", 1, 12),
            item("Chapter 1", 2, 13),
            item("Chapter 2", 2, 40),
            item("Part II: Retribution", 1, 95),
            item("Chapter 9", 2, 96),
            item("Chapter 10", 2, 105),
            item("Chapter 11", 2, 130),
        ];
        // Depth 1 is flush and depth 2 is one step in. The UI owns the spacing on
        // the measured panel.
        assert_eq!(indent_of(1), 0);
        assert_eq!(indent_of(2), 1);
        assert_eq!(indent_of(3), 2);
        assert_eq!(indent_of(9), 2, "a deep book stops at two steps");
        assert_eq!(indent_of(0), 0, "a book that reports depth 0 is still flush");

        // Page 109 is inside Chapter 10, which is the entry `fb-114619` bolds,
        // and NOT the part above it.
        let at = current_entry(&toc, 109).unwrap();
        assert_eq!(toc[at].title, "Chapter 10");
        assert_eq!(toc[at].depth, 2);
        // The first page of a chapter is inside it.
        assert_eq!(toc[current_entry(&toc, 105).unwrap()].title, "Chapter 10");
        assert_eq!(toc[current_entry(&toc, 104).unwrap()].title, "Chapter 9");
        // A page in a part but before its first chapter is in the part.
        assert_eq!(toc[current_entry(&toc, 12).unwrap()].title, "Part I: Whirlwind");
        // A book with no table has no current entry, and neither has a page
        // before the first one.
        assert_eq!(current_entry(&[], 1), None);
        assert_eq!(current_entry(&toc[2..], 1), None);
    }

    /// ROUND 55: the bar under each entry, against a table whose chapter
    /// lengths are known.
    ///

    /// Sixteen rows a page, which is what `fb-114721` shows, and the paging
    /// that follows from it.
    #[test]
    fn a_list_pages_sixteen_at_a_time_and_stops_at_both_ends() {
        assert_eq!(pages(0, 16), 1, "an empty list is the page the empty state is on");
        assert_eq!(pages(1, 16), 1);
        assert_eq!(pages(16, 16), 1);
        assert_eq!(pages(17, 16), 2);
        assert_eq!(pages(64, 16), 4, "which is where fb-114721 draws its thumb");

        assert_eq!(page_slice(64, 16, 0), (0, 16));
        assert_eq!(page_slice(64, 16, 3), (48, 64));
        assert_eq!(page_slice(50, 16, 3), (48, 50), "the last page is short");
        assert_eq!(page_slice(50, 16, 9), (50, 50), "past the end is empty, not a panic");
        assert_eq!(page_of(0, 16), 0);
        assert_eq!(page_of(16, 16), 1);
        assert_eq!(page_of(63, 16), 3);

        // Clamped at both ends rather than wrapped, which is what the two grey
        // chevrons promise.
        assert_eq!(step_page(0, 4, -1), 0);
        assert_eq!(step_page(0, 4, 1), 1);
        assert_eq!(step_page(3, 4, 1), 3);
        assert_eq!(step_page(3, 4, -1), 2);
        assert_eq!(step_page(0, 1, 1), 0, "a one page list goes nowhere");
        // A per of zero cannot divide by zero.
        assert_eq!(pages(10, 0), 10);
        assert_eq!(page_slice(10, 0, 1), (1, 2));
    }

    /// The search history: most recent first, no repeats, ten of them.
    #[test]
    fn the_history_keeps_the_last_ten_and_no_repeats() {
        let mut h: Vec<String> = Vec::new();
        remember(&mut h, "allure");
        remember(&mut h, "tariff");
        assert_eq!(h, vec!["tariff", "allure"], "most recent first");
        // The same word again moves it to the front rather than doubling it,
        // whatever its case.
        remember(&mut h, "ALLURE");
        assert_eq!(h, vec!["ALLURE", "tariff"]);
        // An empty search is not a search.
        remember(&mut h, "   ");
        assert_eq!(h.len(), 2);
        // And the oldest falls off at ten.
        for i in 0..12 {
            remember(&mut h, &format!("word{i}"));
        }
        assert_eq!(h.len(), SEARCH_HISTORY);
        assert_eq!(h[0], "word11");
        assert!(!h.iter().any(|w| w == "tariff"));
    }

    /// A result quotes the words round the match, with the match in the
    /// middle of them.
    #[test]
    fn a_result_quotes_the_words_round_the_match() {
        let short = "Mr. Bennet replied that he had not.";
        assert_eq!(snippet(short, "Bennet"), short, "a short paragraph is quoted whole");

        // A long one is cut, with an ellipsis at each end, and the match is in
        // what is left.
        let long = format!("{} allure {}", "a".repeat(200), "b".repeat(200));
        let cut = snippet(&long, "allure");
        assert!(cut.chars().count() <= SNIPPET + 2, "{}", cut.chars().count());
        assert!(cut.contains("allure"), "{cut}");
        assert!(cut.starts_with('…') && cut.ends_with('…'));

        // A match at the very start is not pushed off the front.
        let start = format!("allure {}", "c".repeat(300));
        let cut = snippet(&start, "allure");
        assert!(cut.starts_with("allure"), "{cut}");
        // Runs of whitespace become one space, so a paragraph with a newline
        // in it is one line.
        assert_eq!(snippet("one\n  two\tthree", "two"), "one two three");
        // A needle that is not there still gives the head of the paragraph.
        let miss = snippet(&"d".repeat(300), "nothing");
        assert!(miss.ends_with('…') && !miss.starts_with('…'));
    }

    /// A dictionary entry becomes the lines the panel draws.
    #[test]
    fn an_entry_becomes_the_lines_the_panel_draws() {
        let def = Definition {
            headword: "allure".to_string(),
            senses: vec![
                Sense {
                    part_of_speech: "noun".to_string(),
                    gloss: "the power to entice or attract".to_string(),
                    examples: vec!["the allure of tariffs".to_string()],
                },
                Sense {
                    part_of_speech: "noun".to_string(),
                    gloss: "a quality that attracts".to_string(),
                    examples: vec![],
                },
                Sense {
                    part_of_speech: "verb".to_string(),
                    gloss: "dispose or incline or entice to".to_string(),
                    examples: vec![],
                },
            ],
        };
        let drawn = lines(&def);
        let shape: Vec<(&str, u32, bool)> =
            drawn.iter().map(|l| (l.text.as_str(), l.indent, l.head)).collect();
        assert_eq!(shape[0], ("allure", 0, true));
        assert_eq!(shape[1], ("noun", 0, false));
        assert_eq!(shape[2], ("1. the power to entice or attract", 1, false));
        assert_eq!(shape[3], ("\u{201c}the allure of tariffs\u{201d}", 2, false));
        assert_eq!(shape[4], ("2. a quality that attracts", 1, false));
        // The part of speech is written once per run of senses that share it.
        assert_eq!(shape[5], ("verb", 0, false));
        assert_eq!(shape[6], ("3. dispose or incline or entice to", 1, false));
        assert_eq!(drawn.len(), 7);

        // An entry with no part of speech at all is still every sense.
        let bare = Definition {
            headword: "murmur".to_string(),
            senses: vec![Sense {
                part_of_speech: String::new(),
                gloss: "a low continuous sound".to_string(),
                examples: vec![],
            }],
        };
        assert_eq!(lines(&bare).len(), 2);
    }

    /// The panel says what it looked up when that is not what it was asked.
    #[test]
    fn an_inflected_lookup_says_which_word_it_found() {
        use crate::dict::Form;
        let def = Definition { headword: "fly".to_string(), senses: Vec::new() };
        let stemmed = Hit {
            asked: "flies".to_string(),
            matched: "fly".to_string(),
            form: Form::Stemmed,
            definition: def.clone(),
        };
        assert_eq!(matched_note(&stemmed), "flies \u{2192} fly");
        let exact = Hit {
            asked: "Fly".to_string(),
            matched: "fly".to_string(),
            form: Form::AsGiven,
            definition: def,
        };
        assert_eq!(matched_note(&exact), "", "a difference of case is not a difference");

        // And the panel's own lines carry it, right under the headword, so a
        // reader never reads the entry for `fly` without being told.
        let drawn = hit_lines(&stemmed);
        assert_eq!(drawn[0].text, "fly");
        assert!(drawn[0].head);
        assert_eq!(drawn[1].text, "flies \u{2192} fly");
        assert!(!drawn[1].head);
        // A lookup that hit what it asked for gets no such line.
        assert_eq!(hit_lines(&exact).len(), 1);
    }

    /// The four sheets round trip through the name the window takes.
    #[test]
    fn every_sheet_has_a_name_and_the_name_comes_back() {
        for s in [Sheet::Toc, Sheet::Annot, Sheet::Search] {
            assert_eq!(Sheet::parse(s.as_str()), Some(s));
        }
        assert_eq!(Sheet::None.as_str(), "");
        assert_eq!(Sheet::parse(""), None);
        assert_eq!(Sheet::parse("dictionary"), None);
        assert_eq!(Sheet::default(), Sheet::None);
    }

    /// Round 21: the word the launcher sends, and what an unknown one costs.
    #[test]
    fn an_open_to_word_lands_the_book_somewhere_and_a_strange_one_does_not() {
        assert_eq!(Landing::parse("details"), Landing::Details);
        assert_eq!(Landing::parse(" annotations "), Landing::Annotations);
        assert_eq!(Landing::parse("stats"), Landing::Stats);
        // NOTHING IS THE ORDINARY OPEN, which is every launch this reader has
        // ever had, and it says nothing about it.
        assert_eq!(Landing::parse(""), Landing::Page);
        assert_eq!(Landing::parse("   "), Landing::Page);
        assert_eq!(Landing::default(), Landing::Page);
        // A word from somewhere else is REPORTED and read as the page: the
        // book still opens, and the log says why it did not land where it was
        // told to.
        assert_eq!(Landing::parse("toc"), Landing::Page);
        assert_eq!(Landing::parse("Details"), Landing::Page);
        // Every one of them round trips through its own word.
        for l in Landing::ALL {
            assert_eq!(Landing::parse(l.as_str()), l);
        }
    }

    /// ROUND 55: the same value carries a PLACE IN THE BOOK, and a leading
    /// slash is the whole of what tells it from a destination.
    #[test]
    fn a_place_in_the_book_travels_as_the_word_the_contract_already_has() {
        let at = "/body/DocFragment[3]/body/p[7]/text()[0].42";
        assert_eq!(position(at), Some(at));
        assert_eq!(position(&format!("  {at}  ")), Some(at), "trimmed like every other value");
        // And it is the ORDINARY OPEN as far as the three sheets go, said
        // without a complaint: it is not a word this file did not recognise,
        // it is a word about somewhere else.
        assert_eq!(Landing::parse(at), Landing::Page);
        // None of the three destinations is a position, and neither is a word
        // from somewhere else.
        for l in Landing::ALL {
            assert_eq!(position(l.as_str()), None, "{l:?}");
        }
        assert_eq!(position(""), None);
        assert_eq!(position("toc"), None);
        // A value with a space in it was mangled on its way here, so it is not
        // a position and the book opens at the page.
        assert_eq!(position("/body/p[1] and more"), None);
        assert_eq!(Landing::parse("/body/p[1] and more"), Landing::Page);
    }

    /// ROUND 54: the panel pages BETWEEN answers as well as through one.
    ///
    /// An answer starts on a page of its own, because the panel names the
    /// dictionary the page came from and a page carrying the tail of one entry
    /// and the head of another could name only one of them.
    #[test]
    fn the_panel_pages_between_answers_and_every_page_belongs_to_one() {
        // Nine lines a page, which is `Geom::dict_lines` on this panel.
        let per = 9;
        // Three answers: one short, one that fills a page exactly, one long.
        let each = [4usize, 9, 20];
        assert_eq!(answer_pages(&each, per), 1 + 1 + 3);

        // Every page of the panel belongs to exactly one answer, in order.
        let want = [(0, 0), (1, 0), (2, 0), (2, 1), (2, 2)];
        for (page, expect) in want.iter().enumerate() {
            assert_eq!(locate(&each, per, page), Some(*expect), "page {page}");
        }
        // And a page past the end is nothing rather than a panic.
        assert_eq!(locate(&each, per, 5), None);

        // One answer is the arithmetic it always was.
        assert_eq!(answer_pages(&[20], per), pages(20, per));
        assert_eq!(locate(&[20], per, 1), Some((0, 1)));

        // An answer with nothing in it still takes a page, which is `pages`'s
        // own rule for the page that carries an empty state, and no answer at
        // all is one page too.
        assert_eq!(answer_pages(&[0, 3], per), 2);
        assert_eq!(answer_pages(&[], per), 1);
        assert_eq!(locate(&[], per, 0), None);
    }
}

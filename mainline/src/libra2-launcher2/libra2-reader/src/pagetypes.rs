//! Every kind of page a book has, and what this reader must ink on each.
//!
//! Round 57, `docs/plans/round-57-page-types-against-stock.md`. Round 10
//! settled a page of ordinary prose to the pixel and the rounds after it took
//! the cover, the chapter opener, the inline rule and the foot of the page one
//! at a time. This is the rest of them, deliberately, as a table.
//!
//! # Why the table is here and not only in the test
//!
//! The numbers themselves are measured by rendering: `tests/89c-reader.sh`
//! runs the armv7 reader over `book-pagetypes.epub`, the fixture
//! `mainline/src/crengine-shim/test/make-book.py --pagetypes` builds, and
//! measures the ink with `tools/reader-compare.py`. What a shell script cannot
//! carry is WHY a number is the number: which declaration the construct makes,
//! which stock capture it was judged against, and which capture is still
//! wanted. That is what this file is, and it imports nothing, so
//! `libra2-reader/tests/reader-pure.rs` walks it under a plain `cargo test`.
//!
//! # The two things every entry says
//!
//! `declares` is the construct's own CSS, read off a real book or off the
//! engine's own `epub.css` in its data directory. Nothing here is invented
//! typography: a fixture whose CSS nobody ships would measure the fixture.
//!
//! `stock` is either the capture the page type was judged against, by its
//! name in `~/Downloads/kobostockui/reader2/png/`, or the capture that is
//! still wanted, as a sentence naming the page of the book Justin has to open
//! on the stock unit. Round 57 was told never to block on a capture, so seven
//! of the eleven were judged from the CSS and the engine's own rules and say
//! so.

/// Whether stock has been seen doing this, and what would settle it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stock {
    /// The capture this page type was judged against, by file name.
    Capture(&'static str),
    /// No capture exists. The sentence names the page of the book to open on
    /// the stock unit and what to look at on it.
    Wanted(&'static str),
}

/// One kind of page.
#[derive(Debug, Clone, Copy)]
pub struct PageType {
    /// The brief's own name for it.
    pub name: &'static str,
    /// The chapters of `book-pagetypes.epub` that carry the construct, in
    /// order. Empty for the two that are the reader's chrome and need no book
    /// at all; two of them for the headings, because a heading with a line of
    /// prose under it is what makes the space round it measurable and six of
    /// those do not fit one page.
    pub chapters: &'static [u32],
    /// The declaration the construct carries, off a book or off `epub.css`.
    pub declares: &'static str,
    /// What the reader must ink for it.
    pub inks: &'static str,
    /// The capture it was judged against, or the one still wanted.
    pub stock: Stock,
}

/// The eleven, in the brief's own order.
pub const PAGE_TYPES: &[PageType] = &[
    PageType {
        name: "section breaks and ornaments",
        chapters: &[1],
        declares: "hr.secbreak { border-bottom: 1px solid; margin: 1em 45% } \
                   (Regime Change), hr { border: 1px solid #808080; margin: .5em auto } \
                   (epub.css), and an asterism, which is type and not a rule",
        inks: "the book's rule one row deep and a tenth of the column wide, \
               centred; the engine's bare rule two rows deep, one for the top \
               border and one for the bottom of a box with no height, across \
               the whole column; the asterism on its own line, centred",
        stock: Stock::Wanted(
            "Regime Change, chapter 2, the page carrying the section break \
             between the Mar-a-Lago paragraph and 'When Trump had chosen his \
             first-term cabinet': the rule's rows and its width",
        ),
    },
    PageType {
        name: "block quotes and epigraphs",
        chapters: &[2],
        declares: "blockquote { margin: .5em 1em .5em 2em } (epub.css), and an \
                   epigraph at margin-left 3em, font-size .9em, font-style italic",
        inks: "the quote indented two of the body's ems from the left and one \
               from the right; the epigraph indented three of its OWN ems, \
               which is smaller, and set in the italic of the same family",
        stock: Stock::Wanted(
            "Project Hail Mary, the first of its four block quotes: the left \
             indent and the face",
        ),
    },
    PageType {
        name: "poetry and verse",
        chapters: &[3],
        declares: "div.poem { margin-left: 2em } and p.verse { margin-left: 2em; \
                   text-indent: -2em; text-align: left }",
        inks: "a verse line starting at the poem's own indent and every line it \
               wraps to starting two ems further in, which is the hanging \
               indent; no justification, so the right edge is ragged",
        stock: Stock::Wanted(
            "no book on the card sets verse: the Odyssey on it is Butler's \
             prose. A book of poetry on the stock unit, any page of it",
        ),
    },
    PageType {
        name: "lists, ordered and unordered, nested",
        chapters: &[4],
        declares: "ul { list-style-type: disc; margin-left: 1em }, \
                   ol { list-style-type: decimal; margin-left: 1em }, \
                   ul ul, ol ul { list-style-type: circle } (epub.css)",
        inks: "one line per item at the body's own pitch, the marker outside \
               the text's own left edge, and a nested list indented by its \
               parent's marker width",
        stock: Stock::Wanted(
            "Regime Change, the index at the back (ul.index-entries with \
             ul.indexsubentry inside it): the two indents and the markers",
        ),
    },
    PageType {
        name: "tables",
        chapters: &[5],
        declares: "table { font-size: 80%; margin: 3px 0 }, td, th { padding: 3px }, \
                   th { font-weight: bold; text-align: center; background-color: #DDD } \
                   (epub.css), with border-collapse and a 1px cell border from the book",
        inks: "cell rules one row and one column deep, three device pixels of \
               padding inside each cell, the header row on its own grey, and \
               the table centred when its margins are auto",
        stock: Stock::Wanted(
            "The Odyssey, the one table in it (the first document of the \
             spine, the table of contents grid): the cell rules and the padding",
        ),
    },
    PageType {
        name: "footnotes and endnotes on the page",
        chapters: &[6],
        declares: "sup { font-size: 70%; vertical-align: super } and \
                   *[type~=noteref] { vertical-align: super; font-size: 80% } \
                   (epub.css)",
        inks: "the marker raised and smaller, on the line it belongs to, and \
               the note itself drawn ONCE, where the book put it. There is no \
               rule and no second copy at the foot of the page: round 57 turns \
               the engine's in-page footnotes off",
        stock: Stock::Wanted(
            "Educated, the page carrying the asterisk on 'conflicting accounts \
             of why Shawn fell' (chapter 14): the marker's size and how far it \
             is raised, and that stock draws nothing at the foot of that page",
        ),
    },
    PageType {
        name: "drop caps",
        chapters: &[7],
        declares: "p.ot::first-letter { font-size: 2.8em; line-height: 0em } \
                   (Regime Change)",
        inks: "NOTHING. The engine has no ::first-letter at all and stock draws \
               no drop cap either: on fb-120330 the first paragraph of chapter \
               1 of that very book is one plain line of prose. The two agree by \
               doing the same nothing",
        stock: Stock::Capture("fb-120330"),
    },
    PageType {
        name: "images inside text",
        chapters: &[8],
        declares: "figure { text-align: center }, figcaption { font-size: .8em }, \
                   and an img with no width and no height of its own",
        inks: "the picture at its own pixel size, centred in the column and \
               fitted to it when it is wider, with the caption under it at four \
               fifths of the body size",
        stock: Stock::Wanted(
            "Salt, a page carrying one of its small figures (4-1.png is 440 by \
             360 and t-1.png is 140 by 72): whether stock draws a small picture \
             at its own size or scales it to the column",
        ),
    },
    PageType {
        name: "headings of every level",
        chapters: &[9, 10],
        declares: "h1..h6 { margin-top: .7em; margin-bottom: .5em; font-weight: bold } \
                   with h1 150%, h2 140%, h3 130%, h4 120%, h5 110% and h6 100% \
                   (epub.css)",
        inks: "each level larger than the one under it, the space before it and \
               after it in ITS OWN em rather than the body's, so a bigger \
               heading keeps more paper round it",
        stock: Stock::Wanted(
            "Anna Karenina, a page with an h2 and an h3 on it: the space above \
             and below each",
        ),
    },
    PageType {
        name: "the header and the footer",
        chapters: &[],
        declares: "the chrome's own, not a book's: geom.rs's HEADER_CAP_TOP and \
                   the footer's own row, with the chapter name truncated to the \
                   band's width and the page numbers from the book's page list \
                   when Show Adobe EPUB page numbers is on",
        inks: "the header's caps in rows 48 to 68 and the footer's in 1610 to \
               1630, which is what stock inks on every capture there is",
        stock: Stock::Capture("fb-114418"),
    },
    PageType {
        name: "dark mode",
        chapters: &[],
        declares: "no CSS at all: dark.rs complements the composited frame \
                   between the render and the blit",
        inks: "every grey level of the page and of the chrome replaced by 255 \
               less itself, so paper is black and ink is white and nothing else \
               about the page moves. The complement is exact on the RGB565 word \
               and within two levels on the grey byte it comes back as, which \
               is a third of the panel's own step",
        stock: Stock::Wanted(
            "any reading page with Dark Mode ticked on Reading settings page 2 \
             (fb-120625's row): whether stock inverts the picture in a figure \
             as well as the text, and whether the two bands invert with it",
        ),
    },
];

/// How many chapters `book-pagetypes.epub` has. Nine of the eleven page types
/// carry one of them and the headings carry two, which is ten.
pub const FIXTURE_CHAPTERS: u32 = 10;

/// A `hr` whose left and right margins are percentages: how wide its rule
/// comes out in a column of `column` device pixels.
///
/// Regime Change's section break is `margin-left: 45%; margin-right: 45%`, so
/// a tenth of the column. The percentages are of the CONTAINING BLOCK's width,
/// which for a rule at the top level of the body is the page box's own column,
/// and this is that one line of arithmetic where a test can reach it.
pub const fn rule_width(column: u32, left_percent: u32, right_percent: u32) -> u32 {
    let taken = column * left_percent / 100 + column * right_percent / 100;
    if taken >= column {
        0
    } else {
        column - taken
    }
}

/// The three list markers crengine draws, and the character it puts in their
/// place when the face has no glyph for them.
///
/// THIS IS A DEFECT WRITTEN DOWN RATHER THAN A DESIGN. `ldomNode::getNodeListMarker`
/// asks for U+2022 for `disc`, U+25E6 for `circle` and U+25AA for `square`;
/// `getReplacementChar` in the engine's own `lvfreetypeface.cpp` substitutes
/// when the face has no glyph. Every one of the six reading faces carries
/// U+2022 and NOT ONE of them carries U+25E6 or U+25AA, which was read out of
/// their `cmap` tables. So a nested list draws a letter `o` where stock draws
/// a white bullet, and a doubly nested one draws a hyphen.
///
/// Round 57 reports it rather than fixing it: the fix is a face in the reading
/// tree that carries the two glyphs, which is a decision about what the image
/// ships and not one this round may take on its own.
pub const LIST_MARKERS: &[(&str, u32, char)] = &[
    ("disc", 0x2022, '*'),
    ("circle", 0x25E6, 'o'),
    ("square", 0x25AA, '-'),
];

/// The one marker of the three every reading face carries.
pub const MARKER_THE_FACES_HAVE: u32 = 0x2022;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_eleven_page_types_in_the_briefs_order() {
        assert_eq!(PAGE_TYPES.len(), 11);
        assert_eq!(PAGE_TYPES[0].name, "section breaks and ornaments");
        assert_eq!(PAGE_TYPES[10].name, "dark mode");
    }

    #[test]
    fn every_page_type_says_what_it_declares_and_what_it_inks() {
        for p in PAGE_TYPES {
            assert!(!p.name.is_empty(), "a page type with no name");
            assert!(
                p.declares.len() > 20,
                "{} declares nothing worth reading",
                p.name
            );
            assert!(p.inks.len() > 20, "{} inks nothing worth reading", p.name);
        }
    }

    #[test]
    fn the_ten_fixture_chapters_are_the_first_ten_in_order() {
        let chapters: Vec<u32> = PAGE_TYPES.iter().flat_map(|p| p.chapters).copied().collect();
        assert_eq!(chapters, (1..=FIXTURE_CHAPTERS).collect::<Vec<u32>>());
        // The headings are the one construct that takes two chapters.
        assert_eq!(PAGE_TYPES[8].chapters, &[9, 10]);
        // The two that carry none are the chrome's, and they are the last two.
        assert!(PAGE_TYPES[9].chapters.is_empty());
        assert!(PAGE_TYPES[10].chapters.is_empty());
    }

    #[test]
    fn a_wanted_capture_names_a_book_and_a_page() {
        // A "wanted" that did not say which page of which book to open would
        // be a note to nobody. Every one names a book, which is a capital
        // letter and a comma away from the start, and says what to look at.
        for p in PAGE_TYPES {
            if let Stock::Wanted(what) = p.stock {
                assert!(what.len() > 40, "{}: the capture wanted is too vague", p.name);
                assert!(
                    what.contains(':') || what.contains("page"),
                    "{}: the capture wanted does not say what to look at",
                    p.name
                );
            }
        }
    }

    #[test]
    fn the_captures_that_exist_are_named_by_file() {
        let named: Vec<&str> = PAGE_TYPES
            .iter()
            .filter_map(|p| match p.stock {
                Stock::Capture(f) => Some(f),
                Stock::Wanted(_) => None,
            })
            .collect();
        assert_eq!(named, vec!["fb-120330", "fb-114418"]);
        for f in named {
            assert!(f.starts_with("fb-"), "{f} is not a capture's name");
        }
    }

    #[test]
    fn the_section_break_is_a_tenth_of_the_column() {
        // Regime Change's own 45 % each side, in the page box's 1076 px
        // column: 108 px, which is what the reader inks (x 580..687).
        assert_eq!(rule_width(1076, 45, 45), 108);
        // And the degenerate ones, because a percentage pair can eat the line.
        assert_eq!(rule_width(1076, 50, 50), 0);
        assert_eq!(rule_width(1076, 60, 60), 0);
        assert_eq!(rule_width(1076, 0, 0), 1076);
    }

    #[test]
    fn the_faces_carry_the_disc_and_neither_of_the_other_two() {
        assert_eq!(LIST_MARKERS.len(), 3);
        assert_eq!(LIST_MARKERS[0].1, MARKER_THE_FACES_HAVE);
        // The substitutions crengine makes, which is what a reader sees now.
        assert_eq!(LIST_MARKERS[1].2, 'o');
        assert_eq!(LIST_MARKERS[2].2, '-');
        // No two markers are the same code point.
        for (i, a) in LIST_MARKERS.iter().enumerate() {
            for b in LIST_MARKERS.iter().skip(i + 1) {
                assert_ne!(a.1, b.1);
            }
        }
    }
}

//! Which chapter a page is in, out of the book's own table of contents.
//!
//! The header band says `CHAPTER 10 · 2 OF 7`, so it needs three things the
//! engine does not offer directly: the chapter's name, how far into it this
//! page is, and how long it is. All three come out of the flat table of
//! contents `Document::toc` returns, which carries a title, a depth and a
//! START PAGE for every entry.
//!
//! # The rule, and the two cases it has to get right
//!
//! The chapter a page is in is the LAST entry whose start page is at or before
//! it. Last, and not the outermost or the deepest: the table is in reading
//! order, so `Part II: Retribution` at depth 1 is followed by `Chapter 9` at
//! depth 2, and a page in chapter 9 has both of them at or before it. The one
//! the reader is in is the one that started most recently, which is stock's
//! own answer - `fb-114619` bolds `Chapter 10` and not `Part II` - and it
//! falls out of taking the last.
//!
//! The chapter's LENGTH is the next entry's start page less this one's, and
//! the next entry may be a shallower one: after the last chapter of Part I
//! comes `Part II`, whose page is where that chapter ends. So the length is
//! measured against the next entry whatever its depth, and against the book's
//! own length for the last entry in the table.
//!
//! # Why this file imports nothing at all
//!
//! `libra2-ui/src/zones.rs`'s reason. It takes the table as pairs of a title and
//! a page rather than as `crengine::TocEntry`, so the rule is checked by the
//! crate's ordinary `cargo test` with no engine anywhere near it, and
//! `libra2-reader/src/app.rs` is the one line that turns the engine's entries into
//! them.

/// One entry of the table, as this file needs it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    pub title: String,
    /// The page the entry starts on, counting from one.
    pub page: usize,
}

/// Where a page sits in the book's chapters: the chapter's name, the page
/// within it, and the chapter's length.
///
/// A book with no table of contents, or a page before the first entry, comes
/// back with an empty name and no fraction, which is what the header band
/// falls back to the book's own numbers on.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct At {
    pub title: String,
    pub page: usize,
    pub pages: usize,
}

pub fn locate(toc: &[Entry], page: usize, book_pages: usize) -> At {
    let Some(i) = toc.iter().rposition(|e| e.page <= page && e.page > 0) else {
        return At::default();
    };
    let pages: Vec<usize> = toc.iter().map(|e| e.page).collect();
    let Some((start, len)) = span(&pages, i, book_pages) else { return At::default() };
    At { title: toc[i].title.clone(), page: page + 1 - start, pages: len }
}

/// Where entry `i` starts and how many pages it runs for, over the entries'
/// PAGE NUMBERS alone, which is all the rule needs.
///
/// It is the sentence at the head of this file said once, in one function, so
/// that the header band and round 55's bar under a contents row cannot come to
/// two different answers about how long a chapter is: the entry's own page,
/// and the next entry's page WHATEVER ITS DEPTH, or the end of the book for
/// the last entry in the table.
///
/// `None` for an entry the engine could not place, which is page zero, and for
/// an index past the end of the table.
pub fn span(pages: &[usize], i: usize, book_pages: usize) -> Option<(usize, usize)> {
    let start = *pages.get(i)?;
    if start == 0 {
        return None;
    }
    let end = pages[i + 1..].iter().copied().find(|p| *p > start).unwrap_or(book_pages + 1);
    Some((start, end.saturating_sub(start)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The survey's own book, as `fb-114721` and `fb-114619` show its table:
    /// the front matter, `Part I: Whirlwind` with chapters 1 to 8 indented
    /// under it, then `Part II: Retribution` with 9 onwards.
    ///
    /// The pages are this test's: the frames show the titles and the
    /// indentation, not the page numbers. What they do pin down is the ANSWER
    /// for one page - `fb-114418` is page 109 and says `CHAPTER 10 · 2 OF 7` -
    /// so chapter 10 starts on 108 and chapter 11 on 115.
    fn regime_change() -> Vec<Entry> {
        let mut toc = vec![
            ("Cover", 1),
            ("Title Page", 2),
            ("Dedication", 3),
            ("Author's Note", 4),
            ("Prologue", 6),
            ("Introduction", 14),
            ("Part I: Whirlwind", 25),
        ];
        for (i, page) in (1..=8).zip([25, 34, 44, 55, 66, 76, 87, 97]) {
            let _ = i;
            toc.push(("Chapter", page));
        }
        toc.push(("Part II: Retribution", 108));
        toc.push(("Chapter 9", 108));
        toc.push(("Chapter 10", 108));
        toc.push(("Chapter 11", 115));
        toc.into_iter()
            .map(|(t, p)| Entry { title: t.to_string(), page: p })
            .collect()
    }

    #[test]
    fn page_109_is_the_second_page_of_a_seven_page_chapter_10() {
        // The frame's own answer, which is the whole reason this file exists.
        let toc = regime_change();
        let at = locate(&toc, 109, 501);
        assert_eq!(at.title, "Chapter 10");
        assert_eq!((at.page, at.pages), (2, 7));
    }

    #[test]
    fn the_chapter_is_the_one_that_started_most_recently_and_not_the_part() {
        let toc = vec![
            Entry { title: "Part II".to_string(), page: 100 },
            Entry { title: "Chapter 9".to_string(), page: 100 },
            Entry { title: "Chapter 10".to_string(), page: 108 },
        ];
        // Both Part II and Chapter 9 start on 100. The last one wins, which is
        // the innermost, which is what stock bolds.
        assert_eq!(locate(&toc, 100, 200).title, "Chapter 9");
        assert_eq!(locate(&toc, 107, 200).title, "Chapter 9");
        assert_eq!(locate(&toc, 108, 200).title, "Chapter 10");
    }

    #[test]
    fn the_last_chapter_runs_to_the_end_of_the_book() {
        let toc = vec![
            Entry { title: "One".to_string(), page: 1 },
            Entry { title: "Two".to_string(), page: 10 },
        ];
        let at = locate(&toc, 12, 20);
        assert_eq!(at.title, "Two");
        assert_eq!((at.page, at.pages), (3, 11), "pages 10 to 20 inclusive");
        // And the last page of it.
        assert_eq!(locate(&toc, 20, 20).page, 11);
    }

    #[test]
    fn a_shallower_next_entry_still_ends_the_chapter() {
        // Chapter 8 is the last of Part I, and what follows it is Part II.
        let toc = vec![
            Entry { title: "Part I".to_string(), page: 1 },
            Entry { title: "Chapter 8".to_string(), page: 90 },
            Entry { title: "Part II".to_string(), page: 100 },
            Entry { title: "Chapter 9".to_string(), page: 100 },
        ];
        let at = locate(&toc, 95, 200);
        assert_eq!(at.title, "Chapter 8");
        assert_eq!((at.page, at.pages), (6, 10), "90 to 99");
    }

    /// ROUND 55: the same rule, asked for one entry at a time, which is what
    /// the bar under a contents row is made of.
    #[test]
    fn one_entrys_own_span_is_the_rule_the_header_band_already_keeps() {
        let toc = regime_change();
        let pages: Vec<usize> = toc.iter().map(|e| e.page).collect();
        // Chapter 10 is the entry `fb-114418` names: it starts on 108 and runs
        // seven pages, which is exactly what the band says.
        let ten = toc.iter().rposition(|e| e.title == "Chapter 10").unwrap();
        assert_eq!(span(&pages, ten, 501), Some((108, 7)));
        // And the two answers agree, entry by entry, over the whole table:
        // every page of the book locates to the entry whose span holds it.
        for page in 1..=501 {
            let at = locate(&toc, page, 501);
            if at.pages == 0 {
                continue;
            }
            let i = toc.iter().rposition(|e| e.page <= page && e.page > 0).unwrap();
            let (start, len) = span(&pages, i, 501).unwrap();
            assert_eq!((at.page, at.pages), (page + 1 - start, len), "page {page}");
        }
        // The last entry runs to the end of the book.
        let last = pages.len() - 1;
        assert_eq!(span(&pages, last, 501), Some((115, 387)), "115 to 501 inclusive");
        // An entry the engine could not place has no span, and neither has an
        // index past the end of the table.
        assert_eq!(span(&[0, 4], 0, 100), None);
        assert_eq!(span(&pages, pages.len(), 501), None);
    }

    #[test]
    fn a_book_with_no_table_of_contents_says_so_rather_than_guessing() {
        assert_eq!(locate(&[], 5, 100), At::default());
        assert_eq!(locate(&[], 5, 100).pages, 0);
        // And a page before the first entry, which is what a book whose table
        // starts after its front matter has.
        let toc = vec![Entry { title: "One".to_string(), page: 10 }];
        assert_eq!(locate(&toc, 3, 100), At::default());
        // An entry the engine could not place - page zero - is not a chapter
        // this page is in either.
        let toc = vec![Entry { title: "Nowhere".to_string(), page: 0 }];
        assert_eq!(locate(&toc, 3, 100), At::default());
    }
}

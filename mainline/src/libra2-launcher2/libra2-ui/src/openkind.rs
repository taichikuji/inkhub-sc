//! A book, or a document: what the launcher is asking an app to open, and what
//! that costs the shell (round 49).
//!
//! # The ruling
//!
//! From the bench, 6 September 2026: "I opened a txt file in Reader and now it
//! shows in Home carousel, but it doesn't have a cover and is not really a
//! book. Can we show books only in the carousel?"
//!
//! The reader wrote a Home record for whatever it was handed, so the
//! installer's own report - a `.txt` tapped in Files - became this device's
//! current read, with no jacket and no place in My Library. Every other
//! platform keeps the two apart: Kindle has Documents, Apple Books has a PDF
//! shelf, stock Kobo has a library index that a file has to be in. So do we.
//!
//! - **A book** is a file the library indexes: one of
//!   [`crate::files::BOOK_EXTS`], found where the card walk looks. A book gets
//!   a Home record, a thumbnail, the carousel, the row, My Library and
//!   statistics.
//! - **A document** is any other file the reader is asked to open - text,
//!   HTML, a Markdown file outside the notes folder, and any book-format file
//!   outside the library's own folders. The reader opens it and keeps its
//!   position and its own sidecars on the card exactly as it does today, and
//!   it writes NO Home record, no thumbnail for Home and no face for the
//!   sleeping screen. Reading time in a document still counts in the device
//!   total, because a reader who read for twenty minutes read for twenty
//!   minutes.
//!
//! # Why this file imports nothing from the crate
//!
//! `libra2-ui/src/readerface.rs`'s reason, and it is load bearing here: this module is
//! compiled into the LAUNCHER and into the READER, and those two share no
//! module tree. The path half of the question - would the library's own walk
//! index this file - is [`crate::files::indexes`], which lives beside
//! `walk_books` and its predicate because there must be one predicate; this
//! side takes the answer as a `bool`. The reader never asks it at all: it
//! trusts the word the launcher sent, which is the whole of the contract.

use std::path::Path;

/// The variable the launcher sets beside `LIBRA2_OPEN` (`docs/apps.md`
/// section 4).
pub const KIND_VAR: &str = "LIBRA2_OPEN_KIND";

/// And the key it writes into `LIBRA2_OPEN_FILE` for a resident app's resume,
/// for the reason section 4a gives about every other key in that file: a
/// process cannot rewrite another process's environment.
pub const KIND_KEY: &str = "open-kind";

/// The two words, and there are only two.
pub const BOOK_WORD: &str = "book";
pub const DOCUMENT_WORD: &str = "document";

/// Which of the two this open is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Book,
    Document,
}

impl Kind {
    /// The word that crosses the boundary.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Book => BOOK_WORD,
            Kind::Document => DOCUMENT_WORD,
        }
    }

    /// What an app should make of the word it was handed.
    ///
    /// ABSENT IS A BOOK, and that is the safe direction rather than the tidy
    /// one. A reader started by hand - `tools/page-turn-probe.sh`, a shell -
    /// gets no such variable, and every launch this system made before this
    /// round was of a book; a default of `document` would quietly stop the
    /// probe writing the records the rest of the bench reads. A word this
    /// build does not know is [`unknown`], which the caller says out loud
    /// before treating it the same way, which is `hold::Request`'s own rule
    /// about `wake=`: a launcher from a later build saying something new gets
    /// the safe half of what it asked for rather than a reader that refuses.
    pub fn parse(word: &str) -> Kind {
        match word.trim() {
            DOCUMENT_WORD => Kind::Document,
            _ => Kind::Book,
        }
    }

    /// What the PATH alone says.
    ///
    /// It is what an ask resolves to, and it is also what a RESUME of an app
    /// that is already running has to reproduce: the file it has open has not
    /// changed, so the answer cannot have either, and a resume that worked the
    /// kind out from the screen the launcher happens to be on would be a
    /// second opinion about a file that is already open.
    pub fn of_path(indexed: bool) -> Kind {
        if indexed {
            Kind::Book
        } else {
            Kind::Document
        }
    }

    /// Does a run over this leave the shell anything?
    ///
    /// THE ONE PLACE THE ANSWER IS DECIDED. `libra2-reader/src/app.rs` asks it before
    /// it writes `face.conf`, `cover.pgm`, `<sha>.home` or `<sha>.thumb.pgm`,
    /// and `libra2-hittest/src/main.rs` asks it before it drives the same two writers
    /// over a scratch directory, so the two cannot come to disagree about what
    /// a document leaves behind.
    ///
    /// It is only the SHELL's records. The position, the typography, the
    /// annotations and the reading record are the app's own and a document
    /// keeps every one of them.
    pub fn keeps_shell_records(self) -> bool {
        matches!(self, Kind::Book)
    }
}

/// Is this a word this build has never heard of?
///
/// Empty is not unknown: it is an app started with no such variable, which is
/// every launch before round 49 and every start by hand.
pub fn unknown(word: &str) -> bool {
    let word = word.trim();
    !word.is_empty() && word != BOOK_WORD && word != DOCUMENT_WORD
}

/// Where an open came from, which is half of what decides the kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// My Library, its Manage books page and its search: lists of the books
    /// this device indexed, and nothing else can be in one.
    Library,
    /// Home's row, its carousel and its cards, which draw the reader's own
    /// Home records, which are only ever written for books.
    Home,
    /// An app asked the launcher to open a file (`docs/apps.md` section 4c).
    /// The Files app is what asks today, and a file manager lists the whole
    /// card.
    Ask,
}

/// A book or a document, from where the open came from and whether the library
/// indexes the path.
///
/// **The library and Home are always a book.** Not because the path was not
/// looked at, but because on those two routes it cannot be anything else: My
/// Library lists what the walk found and Home draws records written for what
/// the walk found. `the_two_halves_agree_on_the_librarys_own_routes` holds
/// that, so a screen that ever started offering something else would fail the
/// crate rather than quietly write a record.
///
/// **An ask is a document unless the path is a library book.** A file manager
/// lists the whole card, so the extension and the folder are the only things
/// that can answer, and a `.epub` a reader keeps in `libra2-linux/` is not in
/// their library however much it looks like a book.
pub fn kind_for(origin: Origin, indexed: bool) -> Kind {
    match origin {
        Origin::Library | Origin::Home => Kind::Book,
        Origin::Ask => Kind::of_path(indexed),
    }
}

/// What the log says about an open, which is the reader's own half of the
/// contract: it trusts the word and says which one it got.
pub fn said(kind: Kind, path: &Path) -> String {
    match kind {
        Kind::Book => format!("{} is a book, so this run keeps the shell's own records", path.display()),
        Kind::Document => format!(
            "{} is a document and not a book, so this run writes no Home record, no \
             thumbnail and no sleeping face",
            path.display()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_words_are_the_only_two() {
        assert_eq!(Kind::Book.word(), "book");
        assert_eq!(Kind::Document.word(), "document");
        assert_eq!(Kind::parse("book"), Kind::Book);
        assert_eq!(Kind::parse("document"), Kind::Document);
        assert_eq!(Kind::parse(" document "), Kind::Document, "the value is trimmed");
    }

    #[test]
    fn an_absent_word_is_a_book_and_an_unknown_one_is_said_out_loud() {
        // The probe and every launcher before this round set nothing at all,
        // and every one of those opens was a book.
        assert_eq!(Kind::parse(""), Kind::Book);
        assert!(!unknown(""), "absent is not unknown");
        assert!(!unknown("book"));
        assert!(!unknown("document"));
        // And a word from a later build gets the safe half with a line in the
        // log rather than a refusal.
        assert!(unknown("magazine"));
        assert_eq!(Kind::parse("magazine"), Kind::Book);
    }

    #[test]
    fn the_kind_comes_from_the_origin_and_the_path() {
        // The library and Home: a book, whatever the path says.
        assert_eq!(kind_for(Origin::Library, true), Kind::Book);
        assert_eq!(kind_for(Origin::Home, true), Kind::Book);
        // An ask: the path decides.
        assert_eq!(kind_for(Origin::Ask, true), Kind::Book);
        assert_eq!(kind_for(Origin::Ask, false), Kind::Document);
    }

    #[test]
    fn a_path_on_its_own_is_what_an_ask_and_a_resume_both_read() {
        assert_eq!(Kind::of_path(true), Kind::Book);
        assert_eq!(Kind::of_path(false), Kind::Document);
        // And it is the same answer `kind_for` gives an ask, which is what
        // stops a resume of an open file changing its mind about it.
        assert_eq!(Kind::of_path(true), kind_for(Origin::Ask, true));
        assert_eq!(Kind::of_path(false), kind_for(Origin::Ask, false));
    }

    #[test]
    fn only_a_book_leaves_the_shell_anything() {
        assert!(Kind::Book.keeps_shell_records());
        assert!(!Kind::Document.keeps_shell_records());
    }

    #[test]
    fn the_two_halves_agree_on_the_librarys_own_routes() {
        // Every path My Library and Home can offer is one the walk found, so
        // the origin and the path answer the same thing there and the rule
        // above is a shortcut rather than an override. This is the claim that
        // would fail if a screen ever started offering something else.
        for origin in [Origin::Library, Origin::Home] {
            assert_eq!(kind_for(origin, true), kind_for(Origin::Ask, true));
        }
    }

    #[test]
    fn the_line_says_which_one_it_got() {
        let p = std::path::PathBuf::from("/mnt/onboard/libra2-linux/report.txt");
        assert!(said(Kind::Document, &p).contains("is a document and not a book"));
        assert!(said(Kind::Document, &p).contains("no Home record"));
        assert!(said(Kind::Book, &p).contains("is a book"));
    }
}

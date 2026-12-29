//! What a tap on a link means, and what a footnote is.
//!
//! Reader round 12. The engine finds the link under a point and reports the
//! facts about it (`cre_link_at`, and `crengine::Link`); what is here is the
//! decision those facts add up to, and the lines the card draws.
//!
//! # Why the rules are here and not in the shim
//!
//! Because they are rules about WORDS, and a word is a thing a test can walk.
//! `epub:type="noteref"`, `class="footnotes"` and `<aside>` are markup
//! conventions rather than engine features, they disagree with each other
//! across a decade of publishers, and every one of them is a judgement this
//! project should be able to change without rebuilding an engine. So the shim
//! reports the attributes and interprets none of them, and everything below
//! runs in `libra2-reader/tests/reader-pure.rs` with no engine and no panel.
//!
//! # Why this file imports only its two neighbours
//!
//! `libra2-ui/src/zones.rs`'s reason. It takes `details` for the wrap the card's
//! body uses - one wrap in this reader, not two - and `geom` for the card's
//! own column, both of which are already in the pure set.

use crate::details::{self, Line};
use crate::geom::Geom;

/// One element between a link's target and the book's own body, as the engine
/// described it.
///
/// The first of an [`Anchor`]'s chain is the target itself and the rest are
/// its ancestors, outwards, stopping below the enclosing `<body>`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Node {
    /// The engine's own xpointer: what renders the note and where a jump goes.
    pub position: String,
    /// The element's name, as the document spells it: `aside`, `div`, `p`.
    pub tag: String,
    /// Its `type` attribute in any namespace, which is where `epub:type`
    /// arrives. Empty when it has none.
    pub role: String,
    /// Its `class` attribute, whole.
    pub class: String,
}

/// A link the engine found under a finger.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Anchor {
    /// The `<a>`'s own href. In an EPUB the loader has already rewritten every
    /// in-book link to `#<fragment>_ <id>`, so a leading `#` is what says the
    /// link stays in this book.
    pub href: String,
    /// The `<a>`'s own `type` attribute: `noteref`, usually, or nothing.
    pub role: String,
    /// True when the `<a>` is inside a `<sup>` or has one inside it.
    pub superscript: bool,
    /// The target and its ancestors, target first, or empty when the href
    /// names nothing in this document.
    pub chain: Vec<Node>,
}

/// What a tap on a link does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A footnote reference. The note's own words go in the card and the page
    /// does not move until the reader asks it to.
    Note,
    /// An ordinary link to a place in this book. The page moves and leaves
    /// `Back to page N` behind.
    Jump,
    /// A link out of the book. The card shows the address and there is
    /// nothing to do but close it: this device has no browser.
    Away,
}

impl Kind {
    /// The name the log line and the hit test use.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Note => "note",
            Kind::Jump => "jump",
            Kind::Away => "away",
        }
    }
}

/// The `epub:type` words that say a block is a note.
///
/// The four EPUB 3 structural semantics for one, plus the `doc-` spellings the
/// same four take in ARIA, which publishers write in a `role` and sometimes in
/// an `epub:type` as well. `noteref` is deliberately NOT here: it marks the
/// reference and not the note, and a target that carried it would be a
/// reference to a reference.
pub const NOTE_ROLES: [&str; 8] = [
    "footnote",
    "endnote",
    "rearnote",
    "note",
    "doc-footnote",
    "doc-endnote",
    "doc-rearnote",
    "doc-note",
];

/// The `class` words that say the same thing in a book written before
/// `epub:type` existed.
///
/// OURS, and the list is crengine-ng's own: its `epub.css` gives
/// `-cr-hint: footnote-inpage` to `.footnote, .note, .note1, .note2, .note3,
/// .ntb, .ntb-txt, .ntb-txt-j`, which is the same question asked for a
/// different purpose, so the same answer is used. The plurals are added here
/// because a container of notes is usually `class="footnotes"` and its
/// children carry nothing at all: that is the fixture's own third case.
pub const NOTE_CLASSES: [&str; 11] = [
    "footnote",
    "footnotes",
    "endnote",
    "endnotes",
    "note",
    "notes",
    "note1",
    "note2",
    "note3",
    "ntb",
    "ntb-txt",
];

/// The element names that say it without any attribute at all.
///
/// One: `<aside>`, which is what EPUB 3 asks a footnote to be. `<div>` and
/// `<p>` say nothing, and a list is not a note however many notes are in it.
pub const NOTE_TAGS: [&str; 1] = ["aside"];

/// The words of a space separated attribute value.
///
/// `epub:type` and `class` are both token lists, so `class="fn footnote small"`
/// is a footnote and `class="footnoted-passage"` is not. Splitting on
/// whitespace and comparing whole words is the difference between those two,
/// and a substring test would call them both notes.
pub fn words(value: &str) -> impl Iterator<Item = &str> {
    value.split_whitespace()
}

/// True when this value's words include one of `list`, ignoring case.
///
/// Case, because `epub:type` values are case sensitive in the spec and are
/// written both ways in the wild, and a reader who lost a note to a capital
/// letter would have found a bug.
fn any_word(value: &str, list: &[&str]) -> bool {
    words(value).any(|w| list.iter().any(|want| w.eq_ignore_ascii_case(want)))
}

impl Anchor {
    /// Does this link name a place inside this book?
    ///
    /// The `#` and nothing else. An EPUB's own links are all rewritten to that
    /// shape by the time the engine has the document, so an href that is not
    /// one either names another file or names a scheme, and neither is a place
    /// this reader can turn to.
    pub fn in_this_book(&self) -> bool {
        self.href.starts_with('#') && self.href.len() > 1
    }

    /// The element the href names, when it resolved.
    pub fn target(&self) -> Option<&Node> {
        self.chain.first()
    }

    /// The element whose words go in the card.
    ///
    /// THE TARGET ITSELF, always, and that is a decision worth stating: the
    /// chain above it says WHAT KIND of thing this is and never what to show.
    /// A note in `<div class="footnotes">` beside forty others has the div in
    /// its chain, and a card that took the outermost marked block would show
    /// all forty of them.
    pub fn note_block(&self) -> Option<&Node> {
        self.target()
    }

    /// Is the target inside something a publisher marked as a note?
    ///
    /// The whole chain, target first: a note whose own paragraph carries
    /// nothing is still a note when the block holding it says so, which is how
    /// books written before `epub:type` mark them.
    pub fn target_is_a_note(&self) -> bool {
        self.chain.iter().any(|n| {
            any_word(&n.role, &NOTE_ROLES)
                || any_word(&n.class, &NOTE_CLASSES)
                || NOTE_TAGS.iter().any(|t| n.tag.eq_ignore_ascii_case(t))
        })
    }

    /// Does the `<a>` itself say it is a note reference?
    pub fn says_noteref(&self) -> bool {
        any_word(&self.role, &["noteref", "doc-noteref"])
    }

    /// What a tap on this link does.
    ///
    /// The three footnote rules, and they are the brief's own:
    ///
    /// 1. the reference carries `epub:type="noteref"`;
    /// 2. or its target sits in a footnote or endnote block;
    /// 3. or it is a superscript link to a place in the same document.
    ///
    /// ALL THREE WANT A PLACE IN THIS BOOK. A superscript link to
    /// `https://example.org` is a link out of the book that happens to be
    /// small, and a card of its own words would be a card of nothing: there is
    /// no note behind it to show. So the kind is decided in one order - out of
    /// the book first, then a note, then an ordinary jump - and rule 3 cannot
    /// reach across it.
    pub fn kind(&self) -> Kind {
        if !self.in_this_book() {
            return Kind::Away;
        }
        // A link inside the book whose id nothing carries has no note to show
        // and nowhere to go. It is still a jump: following it is what fails,
        // loudly, and the reader says so on the log.
        if self.says_noteref() || self.target_is_a_note() || self.superscript {
            if self.note_block().is_some() {
                return Kind::Note;
            }
        }
        Kind::Jump
    }
}

/// How many characters of the reading face fit across the card's own column.
///
/// The details sheet's own guess, scaled to this column. `details::CHARS_PER_LINE`
/// is 58 for a column of 1119 px at the same size and face
/// (`docs/reader/round-8-settings.md`), and the card's column is the panel
/// width less the two 74 px insets the dictionary panel's body keeps. So it is
/// that number multiplied by this column and divided by that one, and it is a
/// guess for the same reason: Rust has no font metrics and the wrap is counted
/// in characters over a proportional face.
pub fn chars_per_line(g: &Geom) -> usize {
    let column = g.notecard_column().w.max(1);
    (details::CHARS_PER_LINE * column / details::COLUMN_PX).max(8)
}

/// The note, or the address, as the lines the card draws.
pub fn body(g: &Geom, text: &str) -> Vec<Line> {
    let text = text.trim();
    if text.is_empty() {
        return Vec::new();
    }
    details::wrap(text, chars_per_line(g))
}

/// The word at the foot of the card.
///
/// `Go to note` is stock's own idiom for the row and OURS as a string: no
/// frame in the survey carries a footnote popup at all
/// (`docs/reader/round-12-links.md` says so in as many words). `Back` is the
/// launcher's own word, and it is what an address the device cannot open
/// leaves a reader to do.
pub fn foot_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Away => "Back",
        _ => "Go to note",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note_of(role: &str, class: &str, tag: &str) -> Node {
        Node {
            position: "/body/DocFragment[2]/body/aside[1].0".to_string(),
            tag: tag.to_string(),
            role: role.to_string(),
            class: class.to_string(),
        }
    }

    /// The fixture's own four notes and two links, as the shim reports them.
    /// Every record below is the one in `out/crengine/test/report.txt`, so a
    /// change in the engine's answers fails here as well as there.
    fn fixture(mark: &str) -> Anchor {
        match mark {
            // `<a href="chapter-3.xhtml#target">`, rewritten by the loader.
            "target" => Anchor {
                href: "#_doc_fragment_2_ target".to_string(),
                role: String::new(),
                superscript: false,
                chain: vec![note_of("", "", "h2")],
            },
            "away" => Anchor {
                href: "https://example.org/manual".to_string(),
                role: String::new(),
                superscript: false,
                chain: Vec::new(),
            },
            "fn1" => Anchor {
                href: "#_doc_fragment_0_ fn1".to_string(),
                role: "noteref".to_string(),
                superscript: true,
                chain: vec![note_of("footnote", "", "aside")],
            },
            "fn2" => Anchor {
                href: "#_doc_fragment_0_ fn2".to_string(),
                role: String::new(),
                superscript: true,
                chain: vec![note_of("", "", "p")],
            },
            "fn3" => Anchor {
                href: "#_doc_fragment_0_ fn3".to_string(),
                role: String::new(),
                superscript: false,
                chain: vec![note_of("", "", "p"), note_of("", "footnotes", "div")],
            },
            "fn4" => Anchor {
                href: "#_doc_fragment_0_ fn4".to_string(),
                role: "noteref".to_string(),
                superscript: false,
                chain: vec![note_of("", "", "p")],
            },
            other => panic!("no fixture called {other}"),
        }
    }

    #[test]
    fn the_fixture_book_classifies_the_way_it_was_built_to() {
        assert_eq!(fixture("target").kind(), Kind::Jump);
        assert_eq!(fixture("away").kind(), Kind::Away);
        // Every one of the four notes, and each is a note for a different
        // reason: see make-book.py, which writes them.
        assert_eq!(fixture("fn1").kind(), Kind::Note, "the attribute, the sup and the aside");
        assert_eq!(fixture("fn2").kind(), Kind::Note, "the superscript alone");
        assert_eq!(fixture("fn3").kind(), Kind::Note, "the block above the target alone");
        assert_eq!(fixture("fn4").kind(), Kind::Note, "the attribute alone");
    }

    #[test]
    fn each_of_the_three_rules_carries_a_note_on_its_own() {
        // 1. The attribute, over a target with nothing on it at all.
        let mut a = fixture("fn4");
        assert!(a.says_noteref());
        assert!(!a.target_is_a_note());
        assert!(!a.superscript);
        assert_eq!(a.kind(), Kind::Note);
        // Take the attribute away and the same link is an ordinary jump.
        a.role.clear();
        assert_eq!(a.kind(), Kind::Jump);

        // 2. The block above the target, over a link with no marks on it.
        let mut b = fixture("fn3");
        assert!(!b.says_noteref());
        assert!(b.target_is_a_note());
        assert_eq!(b.kind(), Kind::Note);
        b.chain[1].class = "chapter".to_string();
        assert_eq!(b.kind(), Kind::Jump, "a div that is not a note block is not one");

        // 3. The superscript, over the same nothing.
        let mut c = fixture("fn2");
        assert!(c.superscript);
        assert!(!c.says_noteref());
        assert!(!c.target_is_a_note());
        assert_eq!(c.kind(), Kind::Note);
        c.superscript = false;
        assert_eq!(c.kind(), Kind::Jump);
    }

    #[test]
    fn a_link_out_of_the_book_is_never_a_note_however_it_is_dressed() {
        let mut away = fixture("away");
        // Every mark a footnote can carry, on a link that leaves the book.
        away.role = "noteref".to_string();
        away.superscript = true;
        assert_eq!(away.kind(), Kind::Away);
        assert!(!away.in_this_book());
        // And the other schemes a book can carry.
        for href in ["mailto:someone@example.org", "tel:+441234567890", "ftp://example.org/x"] {
            let mut a = fixture("away");
            a.href = href.to_string();
            assert_eq!(a.kind(), Kind::Away, "{href}");
        }
    }

    #[test]
    fn a_link_whose_id_this_book_has_not_is_a_jump_and_not_a_note() {
        // The shim resolves the chain, so an empty one means the id is not in
        // the document. There is no note to show, so the card must not open
        // over nothing: it is a jump, and the jump is what fails loudly.
        let mut a = fixture("fn1");
        a.chain.clear();
        assert_eq!(a.kind(), Kind::Jump);
        assert_eq!(a.note_block(), None);
    }

    #[test]
    fn a_note_shows_its_target_and_never_the_block_above_it() {
        let a = fixture("fn3");
        let block = a.note_block().expect("fn3 has a target");
        assert_eq!(block.tag, "p", "the paragraph, not the div holding forty of them");
        assert_eq!(block.position, a.chain[0].position);
    }

    #[test]
    fn the_words_of_an_attribute_are_words_and_not_substrings() {
        assert!(any_word("fn footnote small", &NOTE_CLASSES));
        assert!(!any_word("footnoted-passage", &NOTE_CLASSES));
        assert!(!any_word("unnoteworthy", &NOTE_CLASSES));
        // Case, both ways round.
        assert!(any_word("Footnote", &NOTE_CLASSES));
        assert!(any_word("EndNote", &NOTE_ROLES));
        // An empty value is not a word.
        assert!(!any_word("", &NOTE_CLASSES));
        assert!(!any_word("   ", &NOTE_ROLES));
        // And the ARIA spellings, which a publisher writes in the same places.
        assert!(any_word("doc-endnote", &NOTE_ROLES));
    }

    #[test]
    fn noteref_marks_a_reference_and_never_a_note() {
        // A target that carried `noteref` would be a reference to a reference,
        // so the target list must not have it.
        assert!(!NOTE_ROLES.contains(&"noteref"));
        let a = Anchor {
            href: "#x".to_string(),
            role: String::new(),
            superscript: false,
            chain: vec![note_of("noteref", "", "a")],
        };
        assert!(!a.target_is_a_note());
        assert_eq!(a.kind(), Kind::Jump);
    }

    #[test]
    fn every_kind_has_a_word_and_a_foot_row() {
        assert_eq!(Kind::Note.as_str(), "note");
        assert_eq!(Kind::Jump.as_str(), "jump");
        assert_eq!(Kind::Away.as_str(), "away");
        assert_eq!(foot_label(Kind::Note), "Go to note");
        assert_eq!(foot_label(Kind::Away), "Back");
    }

    #[test]
    fn the_card_wraps_a_note_into_lines_that_fit_its_own_column() {
        let g = Geom::new(1264, 1680);
        let per = chars_per_line(&g);
        assert!(per >= 8);
        // Narrower than the details sheet's, because the card is narrower.
        assert!(per < details::CHARS_PER_LINE, "{per}");
        let text = "Zanzibar. The first note, in an aside the way EPUB 3 asks for one, \
                    and long enough that it has to be broken over more than one line of \
                    the card that shows it.";
        let lines = body(&g, text);
        assert!(lines.len() > 1);
        for line in &lines {
            assert!(line.text.chars().count() <= per, "{:?}", line.text);
        }
        // Nothing is lost in the wrap: the words come back in order.
        let back: Vec<&str> = lines.iter().flat_map(|l| l.text.split(' ')).collect();
        let want: Vec<&str> = text.split_whitespace().collect();
        assert_eq!(back, want);
    }

    #[test]
    fn a_note_with_no_words_in_it_draws_no_lines() {
        let g = Geom::new(1264, 1680);
        assert!(body(&g, "").is_empty());
        assert!(body(&g, "   \n  ").is_empty());
    }
}

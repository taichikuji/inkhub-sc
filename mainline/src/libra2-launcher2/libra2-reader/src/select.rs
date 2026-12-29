//! The selection, the popup over it, and what each row of that popup is for.
//!
//! Reader round 7. The engine finds the word and the rectangles
//! (`cre_word_at`, `cre_select`); `libra2-reader/src/marks.rs` paints them;
//! `libra2-ui/src/geom.rs` places the boxes. What is here is the state in
//! between - what is selected, which menu is up, what it says, and which
//! annotation a finger landed on - and the words on the glass.
//!
//! # Why the words are here and not in the scene
//!
//! `libra2-ui/src/bands.rs`'s reason, and round 6 kept it for the sheets: a
//! `.slint` that carried the labels would be a second place that decides what
//! this reader says, and it could not be read by a test. Every string below is
//! either measured off a frame and says which, or is ours and says so.
//!
//! # Why this file imports nothing but the table
//!
//! `libra2-reader/tests/reader-pure.rs` pulls it in, so the placement rule and every word
//! are walked by the crate's ordinary `cargo test` with no engine and no
//! panel. It takes `geom` for the boxes and `notes` for the record a popup is
//! about, both of which are already in that set.

use crate::geom::{self, Geom, Rect};
use crate::notes::{Annotation, Kind};

/// What is selected, as the engine described it.
///
/// The two positions are the engine's own xpointers and the rectangles are
/// where they land on the page SHOWING, so the rectangles go stale on a turn
/// and the positions do not. Nothing here recomputes them: the reader asks the
/// engine again after every render, which is the only moment they can change.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Mark {
    pub start: String,
    pub end: String,
    /// The words under it, which is what a highlight quotes and what the
    /// dictionary is asked about.
    pub text: String,
    /// One rectangle per line, in page pixels, first line first.
    pub rects: Vec<Rect>,
    /// Where the finger that made or opened this was, which is what the notch
    /// points at.
    pub anchor: usize,
    /// The annotation this is, when it is one that has been made: an index
    /// into the reader's own list. `None` while a selection is still only a
    /// selection.
    pub of: Option<usize>,
}

impl Mark {
    /// The first rectangle, which is what the popup stands above and what the
    /// start handle hangs off.
    pub fn first(&self) -> Option<Rect> {
        self.rects.first().copied()
    }

    /// The last, which is where the end handle is and where a popup that
    /// cannot fit above the selection goes.
    pub fn last(&self) -> Option<Rect> {
        self.rects.last().copied()
    }

    /// True when any of it is on the page showing.
    pub fn on_page(&self) -> bool {
        !self.rects.is_empty()
    }
}

/// One row of a popup.
///
/// An enum and not a string, because every one of them is a thing the reader
/// can ask for and the loop matches on it. The labels are measured off the
/// frames that carry them, word for word and case for case.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    /// `fb-114806`: a fresh selection.
    Highlight,
    AddNote,
    /// `fb-114940`: a highlight tapped.
    RemoveHighlight,
    /// `fb-115401`: one that has a note.
    DeleteAnnotation,
    EditNote,
    /// The row that opens the submenu, on all three.
    Search,
    /// `fb-115015`: the submenu itself.
    Back,
    SearchInBook,
    SearchWikipedia,
    SearchTheWeb,
}

impl Item {
    /// The label, as stock draws it.
    pub fn label(self) -> &'static str {
        match self {
            Item::Highlight => "Highlight",
            Item::AddNote => "Add Note",
            Item::RemoveHighlight => "Remove Highlight",
            Item::DeleteAnnotation => "Delete Annotation",
            Item::EditNote => "Edit Note",
            Item::Search => "Search",
            Item::Back => "Back",
            Item::SearchInBook => "Search in book",
            Item::SearchWikipedia => "Search Wikipedia",
            Item::SearchTheWeb => "Search the web",
        }
    }

    /// The `>` at the right of the row that opens the submenu.
    pub fn chevron(self) -> bool {
        self == Item::Search
    }

    /// The `<-` before `Back`, which is the only row with a glyph in front of
    /// it (`fb-115015`).
    pub fn arrow(self) -> bool {
        self == Item::Back
    }

    /// The name the scene reports and the hit test walks.
    pub fn as_str(self) -> &'static str {
        match self {
            Item::Highlight => "highlight",
            Item::AddNote => "add-note",
            Item::RemoveHighlight => "remove-highlight",
            Item::DeleteAnnotation => "delete-annotation",
            Item::EditNote => "edit-note",
            Item::Search => "search",
            Item::Back => "back",
            Item::SearchInBook => "search-in-book",
            Item::SearchWikipedia => "search-wikipedia",
            Item::SearchTheWeb => "search-the-web",
        }
    }
}

/// Which menu is up over the selection.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Popup {
    #[default]
    None,
    /// A word the reader has just pressed: `fb-114806`.
    Selection,
    /// A highlight they tapped: `fb-114940`.
    Made,
    /// One that has a note on it: `fb-115401`.
    Noted,
    /// The Search submenu, from any of the three: `fb-115015`.
    Search,
    /// The one row this device cannot do, said rather than greyed out. OURS,
    /// in the register the inert bar controls already use.
    NoBrowser(Web),
}

/// Which of stock's two web rows was asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Web {
    Wikipedia,
    TheWeb,
}

/// The shared notice for the browser planned for a future release.
/// Wikipedia already has its own working lookup; its legacy notice is not
/// used by the current action handler.
pub fn no_browser(which: Web) -> &'static str {
    match which {
        Web::Wikipedia => "This device has no browser, so Wikipedia cannot open here.",
        Web::TheWeb => "Web browser: work in progress. Coming in a future release.",
    }
}

impl Popup {
    pub fn as_str(self) -> &'static str {
        match self {
            Popup::None => "",
            Popup::Selection => "selection",
            Popup::Made => "made",
            Popup::Noted => "noted",
            Popup::Search => "search",
            Popup::NoBrowser(_) => "nobrowser",
        }
    }

    /// The rows, in the order stock draws them.
    pub fn rows(self) -> &'static [Item] {
        match self {
            Popup::None | Popup::NoBrowser(_) => &[],
            Popup::Selection => &[Item::Highlight, Item::AddNote, Item::Search],
            Popup::Made => &[Item::RemoveHighlight, Item::AddNote, Item::Search],
            Popup::Noted => &[Item::DeleteAnnotation, Item::EditNote, Item::Search],
            Popup::Search => &[
                Item::Back,
                Item::SearchInBook,
                Item::SearchWikipedia,
                Item::SearchTheWeb,
            ],
        }
    }

    /// The box's own width, out of `geom::POPUP_W`, which is a measurement per
    /// menu rather than a calculation off the labels.
    pub fn width(self) -> usize {
        match self {
            Popup::None => 0,
            Popup::Selection => geom::POPUP_W[0],
            Popup::Made => geom::POPUP_W[1],
            Popup::Noted => geom::POPUP_W[2],
            Popup::Search | Popup::NoBrowser(_) => geom::POPUP_W[3],
        }
    }

    /// Reserve enough height for the wrapped notice at the menu's text size.
    pub fn rows_tall(self) -> usize {
        match self {
            Popup::None => 0,
            Popup::NoBrowser(Web::TheWeb) => 3,
            Popup::NoBrowser(Web::Wikipedia) => 2,
            other => other.rows().len(),
        }
    }

    /// The menu a tap on an annotation opens: which one depends on whether it
    /// carries a note, and that is the whole reason the two exist.
    pub fn for_annotation(a: &Annotation) -> Popup {
        if a.note.is_empty() {
            Popup::Made
        } else {
            Popup::Noted
        }
    }
}

/// Where a popup goes over a selection, and where its notch points.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Placed {
    pub rect: Rect,
    pub notch_x: usize,
    /// True when the box stands above what it is about, which is what every
    /// frame in the set shows and what a selection low on the page cannot
    /// have.
    pub above: bool,
}

/// Place a popup over a mark.
///
/// **The notch points at the finger**, which is the rule the frames give up:
/// `fb-114806`'s notch is at x 724 and the word it is about runs 620 to 829,
/// so a press in the middle of the word; `fb-115458`'s is at 704 over a
/// selection whose three lines have centres at 893, 632 and 442, which is no
/// rectangle's centre and is a plausible finger. The box is centred on the
/// same point and then pushed inside the ten pixel screen inset every floating
/// thing in this view keeps, and the notch is held back from the box's own
/// corners so that a popup against the edge of the screen still points at
/// something under itself.
pub fn place(g: &Geom, popup: Popup, mark: &Mark) -> Option<Placed> {
    let first = mark.first()?;
    let last = mark.last()?;
    let rows = popup.rows_tall();
    if rows == 0 {
        return None;
    }
    let above = g.popup_above(rows, first);
    let against = if above { first } else { last };
    let rect = g.popup_box(rows, popup.width(), mark.anchor, against);
    Some(Placed { rect, notch_x: g.popup_notch_x(rect, mark.anchor), above })
}

/// Which annotation a tap on the page landed on, if any.
///
/// The rectangles are the ones the engine gave for the page showing, so this
/// is a hit test against ink the reader can actually see. The LAST match wins,
/// which matters where two highlights overlap: the later record is the one
/// made later, and a reader tapping a place they have just marked means the
/// mark they just made.
pub fn hit(marks: &[(usize, Vec<Rect>)], x: usize, y: usize) -> Option<usize> {
    let mut found = None;
    for (index, rects) in marks {
        if rects.iter().any(|r| r.contains(x, y)) {
            found = Some(*index);
        }
    }
    found
}

/// The confirmation, and the two sentences it can carry.
///
/// `fb-115924` is the frame, and it is the one with a note on it: the heading
/// is `Delete annotation` in sentence case, and the body is two lines of sans.
/// The wording for a highlight with no note is not in the set, so ours says
/// the same thing about the thing that is actually there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    /// A highlight with nothing written on it.
    Highlight,
    /// One that carries a note, which is `fb-115924` itself.
    Annotation,
    /// A bookmark, from the Annotations tab. OURS: no frame shows one being
    /// removed.
    Bookmark,
}

impl Ask {
    /// The heading, measured off `fb-115924` for the middle one.
    pub fn heading(self) -> &'static str {
        match self {
            Ask::Highlight => "Delete highlight",
            Ask::Annotation => "Delete annotation",
            Ask::Bookmark => "Delete bookmark",
        }
    }

    /// The body. Stock's own for the annotation; ours for the other two, in
    /// the same shape and the same register.
    pub fn body(self) -> &'static str {
        match self {
            Ask::Highlight => "This will remove the highlight from this book. Are you sure?",
            Ask::Annotation => {
                "This highlight has a note attached to it. Are you sure you want to delete it?"
            }
            Ask::Bookmark => "This will remove the bookmark from this page. Are you sure?",
        }
    }

    /// Which one an annotation gets.
    pub fn for_annotation(a: &Annotation) -> Ask {
        match a.kind {
            Kind::Bookmark => Ask::Bookmark,
            _ if !a.note.is_empty() => Ask::Annotation,
            _ => Ask::Highlight,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Ask::Highlight => "highlight",
            Ask::Annotation => "annotation",
            Ask::Bookmark => "bookmark",
        }
    }
}

/// The two buttons, word for word off `fb-115924`.
pub const ASK_CANCEL: &str = "Cancel";
pub const ASK_CONTINUE: &str = "Continue";

/// The note editor's own state.
///
/// `passage` is what is quoted under the heading and `text` is what is being
/// typed. `of` is the annotation being edited, and it is what tells `Add note`
/// from `Edit Note`: a note added to a fresh selection has none yet.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Editor {
    pub text: String,
    pub passage: String,
    pub of: Option<usize>,
}

impl Editor {
    /// `Add note` is stock's own (`fb-115301`). `Edit note` is ours, in the
    /// same case, because no frame in the set opens the editor on a note that
    /// is already there.
    pub fn heading(&self) -> &'static str {
        if self.of.is_some() {
            "Edit note"
        } else {
            "Add note"
        }
    }
}

/// The word the commit key carries in the note editor.
///
/// `Save`, measured off `fb-115301`, where the search sheet's own key says
/// `Go`. Two sheets, two words, both stock's.
pub const NOTE_COMMIT: &str = "Save";

#[cfg(test)]
mod tests {
    use super::*;

    const PORTRAIT: Geom = Geom { w: 1264, h: 1680 };

    fn word_selection() -> Mark {
        // `allure` on page 109, exactly as fb-114806 has it, with the finger
        // in the middle of the word.
        Mark {
            start: "/body/DocFragment[11]/body/p[17]/text()[1].104".to_string(),
            end: "/body/DocFragment[11]/body/p[17]/text()[1].110".to_string(),
            text: "allure".to_string(),
            rects: vec![Rect { x: 620, y: 812, w: 210, h: 96 }],
            anchor: 724,
            of: None,
        }
    }

    #[test]
    fn the_popup_stands_where_fb_114806_draws_it() {
        let placed = place(&PORTRAIT, Popup::Selection, &word_selection()).expect("a box");
        assert!(placed.above, "there is room above the fifth line of a page");
        // The frame: the box at x 601 to 847 and rows 445 to 724, its notch
        // pointing down at 724.
        assert_eq!(placed.rect.w, 247, "the measured width of the three row menu");
        assert_eq!(placed.rect.x, 601, "centred on the finger");
        assert_eq!(placed.rect.right(), 848, "which is stock's 847 inclusive");
        assert_eq!(placed.rect.h, 280, "three rows of 89 plus the borders");
        assert_eq!(placed.rect.bottom() - 1, 724, "the box's own last row");
        assert_eq!(placed.rect.y, 445, "and its first");
        assert_eq!(placed.notch_x, 724, "the notch points at the finger");
        // The two dividers, which are the rows' own last rows.
        assert_eq!(PORTRAIT.popup_rule(placed.rect, 0).y, 540);
        assert_eq!(PORTRAIT.popup_rule(placed.rect, 1).y, 629);
        // And the label's cap top, 34 px into its row.
        let row = PORTRAIT.popup_row(placed.rect, 0);
        assert_eq!(row.y + geom::POPUP_CAP_FROM_ROW, 486, "`Highlight`'s cap top");
    }

    #[test]
    fn the_search_submenu_grows_upwards_from_the_same_notch() {
        // fb-115015 is the same selection with the submenu open: the notch and
        // the bottom of the box do not move and the box grows up.
        let three = place(&PORTRAIT, Popup::Selection, &word_selection()).expect("a box");
        let four = place(&PORTRAIT, Popup::Search, &word_selection()).expect("a box");
        assert_eq!(four.rect.bottom(), three.rect.bottom(), "the foot is anchored");
        assert_eq!(four.notch_x, three.notch_x);
        assert_eq!(four.rect.h, 369, "four rows, as the frame measures it");
        assert_eq!(four.rect.y, 356, "which is where fb-115015 has its top");
        // The WIDTH is ours and not stock's 351: `Search Wikipedia` in this
        // sloped serif is 29 px wider than in stock's, and a box built to
        // stock's number clips it (libra2-ui/src/geom.rs, POPUP_W).
        assert_eq!(four.rect.w, geom::POPUP_W[3]);
        assert_eq!(four.rect.x, 724 - geom::POPUP_W[3] / 2, "centred on the finger");
        // Its three dividers.
        for (i, want) in [(0usize, 451usize), (1, 540), (2, 629)] {
            assert_eq!(PORTRAIT.popup_rule(four.rect, i).y, want);
        }
    }

    #[test]
    fn a_selection_at_the_top_of_the_page_puts_its_popup_underneath() {
        let mut mark = word_selection();
        // The first line of the body box, which has 256 px above it and needs
        // 368 for a three row popup and its notch.
        mark.rects = vec![Rect { x: 96, y: 256, w: 400, h: 96 }];
        mark.anchor = 300;
        let placed = place(&PORTRAIT, Popup::Selection, &mark).expect("a box");
        assert!(!placed.above, "there is no room above the first line");
        assert_eq!(placed.rect.y, 352 + geom::POPUP_GAP, "under the line it is about");
    }

    #[test]
    fn a_popup_against_the_edge_of_the_screen_still_points_at_the_word() {
        let mut mark = word_selection();
        mark.rects = vec![Rect { x: 1160, y: 812, w: 100, h: 96 }];
        mark.anchor = 1250;
        let placed = place(&PORTRAIT, Popup::Noted, &mark).expect("a box");
        assert_eq!(
            placed.rect.right(),
            1264 - geom::PANEL_SCREEN_INSET,
            "pushed inside the ten pixel inset"
        );
        assert!(placed.notch_x < mark.anchor, "and the notch came back with it");
        assert!(
            placed.notch_x >= placed.rect.x + geom::POPUP_NOTCH_INSET
                && placed.notch_x <= placed.rect.right() - geom::POPUP_NOTCH_INSET,
            "the notch is inside the box it hangs off"
        );
    }

    #[test]
    fn the_two_handles_hang_off_the_ends_of_the_selection() {
        let mark = word_selection();
        let rect = mark.first().unwrap();
        let start = PORTRAIT.handle_ring(rect, true);
        let end = PORTRAIT.handle_ring(rect, false);
        // fb-114806: rows 748 to 787 above, and 931 to 970 below.
        assert_eq!((start.y, start.bottom() - 1), (748, 787));
        // Stock's lower stalk is 23 px where its upper one is 24, and one
        // number cannot be both: ours is 24 both ways and the ring lands a
        // pixel below where the frame draws it.
        assert_eq!((end.y, end.bottom() - 1), (932, 971));
        assert_eq!(start.x + geom::HANDLE_RING / 2, 620, "on the word's first column");
        assert_eq!(end.x + geom::HANDLE_RING / 2, 829, "and on its last");
        // The stalks close the gap between ring and text exactly.
        let up = PORTRAIT.handle_stalk(rect, true);
        assert_eq!((up.y, up.bottom()), (start.bottom(), rect.y));
        let down = PORTRAIT.handle_stalk(rect, false);
        assert_eq!((down.y, down.bottom()), (rect.bottom(), end.y));
        // And the two targets never overlap, even on one short word.
        let a = PORTRAIT.handle_target(rect, true);
        let b = PORTRAIT.handle_target(rect, false);
        assert!(a.bottom() <= b.y, "the two handles are separate targets");
    }

    #[test]
    fn the_confirmation_is_centred_and_its_stem_reaches_the_row() {
        // fb-115924: the box at x 190 to 1073 and rows 626 to 1054, with its
        // stem down to 1088 and its point at 1097, over a highlight whose
        // third line starts at row 1092.
        let rect = Rect { x: 96, y: 1092, w: 694, h: 96 };
        let box_ = PORTRAIT.ask_box(rect);
        assert_eq!((box_.x, box_.right() - 1), (190, 1073), "centred on the panel");
        assert_eq!((box_.y, box_.bottom() - 1), (626, 1054));
        // The frame's stem is centred on 411.5, so an integer finger either
        // side of it draws the same 358 px.
        let stem = PORTRAIT.ask_stem(box_, 412);
        assert_eq!((stem.x, stem.right() - 1), (233, 590), "on the finger");
        assert_eq!(stem.bottom() + geom::ASK_NOTCH_H - 1, 1097, "the point reaches the row");
        // The two buttons.
        let cancel = PORTRAIT.ask_button(box_, 0);
        let go_on = PORTRAIT.ask_button(box_, 1);
        assert_eq!((cancel.x, cancel.y, cancel.h), (248, 917, 80));
        assert_eq!(go_on.x, 468, "stock's 466, two px out of one width for both");
        assert_eq!(Ask::Annotation.heading(), "Delete annotation");
    }

    #[test]
    fn a_highlight_with_a_note_asks_a_different_question_from_one_without() {
        let mut a = Annotation {
            kind: Kind::Highlight,
            start: "a".to_string(),
            end: "b".to_string(),
            created: 0,
            passage: "allure".to_string(),
            note: String::new(),
            page: 109,
            chapter: "Chapter 10".to_string(),
        };
        assert_eq!(Popup::for_annotation(&a), Popup::Made);
        assert_eq!(Ask::for_annotation(&a), Ask::Highlight);
        a.note = "I love this".to_string();
        assert_eq!(Popup::for_annotation(&a), Popup::Noted);
        assert_eq!(Ask::for_annotation(&a), Ask::Annotation);
        // A bookmark is neither: it quotes nothing and carries nothing.
        a.kind = Kind::Bookmark;
        a.note.clear();
        assert_eq!(Ask::for_annotation(&a), Ask::Bookmark);
    }

    #[test]
    fn a_tap_lands_on_the_annotation_whose_ink_is_under_it() {
        let marks = vec![
            (0usize, vec![Rect { x: 96, y: 812, w: 400, h: 96 }]),
            (1usize, vec![Rect { x: 300, y: 812, w: 400, h: 96 }]),
            (2usize, vec![Rect { x: 96, y: 1092, w: 200, h: 96 }]),
        ];
        assert_eq!(hit(&marks, 120, 850), Some(0));
        assert_eq!(hit(&marks, 600, 850), Some(1));
        // Where two overlap the later record wins.
        assert_eq!(hit(&marks, 350, 850), Some(1));
        assert_eq!(hit(&marks, 150, 1100), Some(2));
        assert_eq!(hit(&marks, 900, 1100), None, "the paper beside them is not a tap");
    }

    #[test]
    fn every_row_of_every_menu_has_a_label_and_a_name() {
        for popup in [Popup::Selection, Popup::Made, Popup::Noted, Popup::Search] {
            let rows = popup.rows();
            assert_eq!(rows.len(), popup.rows_tall());
            assert!(popup.width() >= geom::POPUP_MIN_W);
            for item in rows {
                assert!(!item.label().is_empty());
                assert!(!item.as_str().is_empty());
                assert!(!item.label().contains('\u{2014}'), "no em-dashes on the glass");
            }
        }
        // The submenu is the only one with an arrow, and the Search row is the
        // only one with a chevron.
        assert!(Item::Back.arrow());
        assert!(Item::Search.chevron());
        assert!(!Item::Highlight.chevron());
        // The future-release notice wraps to four text lines on the device.
        assert_eq!(Popup::NoBrowser(Web::TheWeb).rows_tall(), 3);
        assert!(no_browser(Web::Wikipedia).contains("no browser"));
    }

    #[test]
    fn web_browser_notice_explains_the_future_release() {
        assert_eq!(no_browser(Web::TheWeb),
            "Web browser: work in progress. Coming in a future release.");
        assert_eq!(Popup::NoBrowser(Web::TheWeb).rows_tall(), 3);
    }
}

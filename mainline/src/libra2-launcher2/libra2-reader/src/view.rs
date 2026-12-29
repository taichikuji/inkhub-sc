//! What the reading view is showing, and the one function that puts it there.
//!
//! `publish` is here rather than in `libra2-reader/src/app.rs` for `wifi::publish`'s
//! own reason: the preview harness and the hit test call this same function,
//! so what the owner is shown and what a synthetic tap lands on are composed
//! by the code the device runs. A harness that set the window's properties
//! itself would be shooting a design.
//!
//! Every string in it comes from `libra2-ui/src/bands.rs` and every pixel of
//! geometry from `libra2-ui/src/geom.rs`. Nothing is composed here.

use crate::bands::{self, Value};
use crate::conf::{Conf, Rotate};
use crate::details::{self, Line as BodyLine, Tab};
use crate::geom::{self, Geom, Icon, Rect, Vertical};
use libra2_ui::platform::PageButtons;
use crate::links;
use crate::notes::{self, Annotation, Filter, Sort};
use crate::readerui::{
    AnnotRow, FontRow, KeyCap, ListRow, MenuRow, PopupRow, ReaderWindow, SenseRow, SetRow,
};
use crate::select::{self, Ask, Editor, Mark, Popup};
use crate::settings::{self, Kind, Row};
use crate::sheets::{self, Line, Match, Sheet, TocItem};
use crate::speed::{self, Speed};
use crate::typography::{Control, Face, Justify, Typography, PUBLISHER_DEFAULT};

/// Which drop panel is down.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Panel {
    #[default]
    None,
    Rotate,
    Light,
    /// The Aa panel: six controls and no more (reader round 5).
    Aa,
    /// Its font list, which hangs off the dropdown and leaves the panel open
    /// behind it, so a tap off the list goes back to the panel.
    FaceList,
    /// The Advanced sheet, which is a DIALOG and not a drop panel: it covers
    /// the whole surface, so it does not need the bars to be up.
    Advanced,
    /// The sheet's OWN font list (reader round 10c). The sheet stays up behind
    /// it exactly as the panel stays up behind [`Panel::FaceList`], and a tap
    /// off the list goes back to the sheet rather than closing both.
    AdvancedFaceList,
    /// The Margins sheet (round 56): the top and bottom box, `Kobo` or
    /// `Compact`, hung off the `Margins:` label on the Aa panel.
    ///
    /// A DIALOG like [`Panel::Advanced`] and for the same reason: the Aa panel
    /// is a measured frame with five rows on it and a sixth control would move
    /// stock's own layout. The label takes the press and the panel keeps every
    /// pixel it had.
    Margins,
    /// The one-line sheet a control with nothing behind it drops, and the icon
    /// it hangs off. Drawn rather than logged, because a control that says
    /// nothing at all is indistinguishable from one that is broken, and greying
    /// it out is the one thing this project does not do.
    ///
    /// Round 8 leaves NO BAR ICON dropping one: the gear opens Reading settings
    /// and the overflow opens its menu. What still uses the sheet is two rows
    /// of that menu, through [`Panel::Said`].
    NotYet(Icon),
    /// The overflow's own menu: View Details, Dictionary, Hints and Tips
    /// (IMG_2513).
    More,
    /// The one-line sheet two of that menu's rows drop, which is this
    /// project's standing answer to a control whose answer is a sentence
    /// rather than a screen. It reuses the sheet the icons used to drop,
    /// because it is the same shell saying the same kind of thing.
    Said(Say),
}

/// The two overflow rows whose answer is a sentence.
///
/// OURS, both of them, and they are here rather than presented as stock's:
/// stock's `Dictionary` opens a lookup over a word and its `Hints and Tips`
/// opens a help book this device does not carry. What ships is what is true,
/// in full ink, taking the press, which is round 7's own answer for the two
/// web rows in the selection popup.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Say {
    Dictionary,
    Hints,
}

pub fn say_text(which: Say) -> &'static str {
    match which {
        Say::Dictionary => "Press and hold a word to look it up.",
        Say::Hints => "Tap the middle of the page for the bars, and hold the Aa to undo.",
    }
}

impl Panel {
    pub fn as_str(self) -> &'static str {
        match self {
            Panel::None => "",
            Panel::Rotate => "rotate",
            Panel::Light => "light",
            Panel::Aa => "aa",
            Panel::FaceList => "facelist",
            Panel::Advanced => "advanced",
            Panel::AdvancedFaceList => "advfacelist",
            Panel::Margins => "margins",
            Panel::NotYet(_) => "notyet",
            Panel::More => "more",
            Panel::Said(_) => "notyet",
        }
    }

    /// The panel one bar icon drops, or the one-line sheet for the two that
    /// open nothing yet.
    ///
    /// The gear and the overflow are round 6's. They still take the press and
    /// the hit test still walks them, because a control that is drawn and
    /// inert is this project's standing answer and a control that is drawn and
    /// untested is not.
    pub fn for_icon(icon: Icon) -> Panel {
        match icon {
            Icon::Rotate => Panel::Rotate,
            Icon::Light => Panel::Light,
            Icon::Aa => Panel::Aa,
            // Round 8: the gear opens its own sheet rather than a panel, so
            // the reader's own act arm takes it before this is asked; the
            // overflow drops its menu.
            Icon::Gear => Panel::None,
            Icon::More => Panel::More,
        }
    }

    /// The icon this panel hangs off, which is what its notch points at.
    pub fn anchor(self) -> Option<Icon> {
        match self {
            Panel::None => None,
            Panel::Rotate => Some(Icon::Rotate),
            Panel::Light => Some(Icon::Light),
            Panel::Aa
            | Panel::FaceList
            | Panel::Advanced
            | Panel::AdvancedFaceList
            | Panel::Margins => Some(Icon::Aa),
            Panel::NotYet(icon) => Some(icon),
            Panel::More | Panel::Said(_) => Some(Icon::More),
        }
    }

    /// Whether the Advanced sheet is up, with or without its own font list
    /// over it.
    ///
    /// It is one question asked in three places - which record the panels
    /// draw, which record `retypeset` lays the page out from, and whether the
    /// AFTER pane is re-cut - and the answer is the same in all three: the
    /// sheet edits a DRAFT, and the list it drops is part of the sheet.
    pub fn drafting(self) -> bool {
        matches!(self, Panel::Advanced | Panel::AdvancedFaceList)
    }
}

/// The sentence one inert control puts on the glass.
///
/// One per control, in the reader's own words rather than the project's: it
/// says what is not ready and not which round owns it, because a round number
/// is a fact about us. The log line names the round; the glass does not.
///
/// SHORT ENOUGH TO FIT, which is a measurement rather than a preference: the
/// sheet is 560 by 200 with a 480 px column, and the sloped serif at 34 px
/// puts about 28 characters on a line, so a sentence of three lines was
/// clipped by the sheet's own foot on the first render.
/// **Round 8 leaves no bar icon reaching this.** All five open something now:
/// the rotate menu, the brightness panel, the Aa panel, Reading settings and
/// the overflow menu. The function is kept because the SHEET is kept - two
/// rows of the overflow menu drop it, through [`say_text`] - and because a
/// sixth icon added later would want an answer here rather than a panic.
pub fn not_yet_text(icon: Icon) -> &'static str {
    match icon {
        Icon::Aa => "Type settings are here.",
        Icon::Gear => "Reading settings are here.",
        Icon::More => "This menu is here.",
        Icon::Rotate => "The rotation menu is here.",
        Icon::Light => "The brightness panel is here.",
    }
}

/// The whole of what the window draws, in one struct Rust owns.
#[derive(Clone, Debug)]
pub struct View {
    /// The surface, as the reader is holding the device.
    pub w: usize,
    pub h: usize,
    /// The settings, as `reader.conf` has them.
    pub conf: Conf,
    pub has_gyro: bool,
    /// Where this board's page keys are, from the profile
    /// (`inkhub_platform::page_buttons`).
    ///
    /// THREE STATES AND NOT TWO, and the third is what this field exists for.
    /// Reading settings page one carries a BUTTON CONTROLS band: a drawing of
    /// the device with `PREVIOUS` and `NEXT` called out beside its keys, and a
    /// `Default` / `Inverted` control that swaps them. The Kobo's drawing is
    /// of side keys and the reMarkable 1's of bottom keys; the reMarkable 2
    /// has no page key at all, so on that board the whole band is absent -
    /// header, drawing, words and control. It is not greyed: nothing in this
    /// UI is.
    ///
    /// The default is `Side`, which is the Kobo, because `View::new` is what
    /// every harness and every test builds and the Kobo is the board this
    /// sheet was drawn on.
    pub page_buttons: PageButtons,
    /// Where the reader is in the book.
    pub at: bands::Where,
    /// `library` or `home`, out of `LIBRA2_OPEN_FROM`.
    pub from: String,
    pub clock: String,
    /// Below zero means no gauge, which is the shell's own convention.
    pub battery: i32,
    pub battery_status: String,
    pub panel: Panel,
    /// The page the finger is on mid-drag, which is NOT the page the engine is
    /// showing: the thumb and the progress line follow the finger and the page
    /// turns on release.
    pub drag: Option<usize>,
    /// The page a jump came from, which is what `Back to page N` and the dot
    /// on the track are about.
    pub origin: Option<usize>,
    pub brightness: f32,
    pub warmth: f32,
    pub warmth_available: bool,
    pub natural_auto: bool,

    // --- reader round 5 ----------------------------------------------------
    /// This book's own typography record, out of its sidecar.
    pub book_type: Typography,
    /// The device's, out of `reader.conf`.
    pub device_type: Typography,
    /// The Advanced sheet's DRAFT. It is a draft and not the live record
    /// because that sheet has BEFORE and AFTER panes and an Apply: a control
    /// moved in it changes the page under the sheet so the AFTER pane can show
    /// it, and only Apply writes it into the book.
    pub draft: Typography,
    /// The families the font directory actually carries, in `fonts::pick`'s
    /// own order, which is the list under `Publisher Default`.
    pub faces: Vec<String>,
    /// Which page of that list is showing.
    pub face_page: usize,
    /// The family `Publisher Default` falls back to, which is what
    /// `fonts::pick` chose.
    pub fallback: String,

    // --- reader round 6 ----------------------------------------------------
    /// Which of the three sheets is up.
    pub sheet: Sheet,
    /// The book's own table of contents, with the depth and the xpointer the
    /// engine gave for every entry.
    pub toc: Vec<TocItem>,
    /// Which page of it is showing.
    pub toc_page: usize,
    /// This book's annotations, as `libra2-ui/src/notes.rs` read them.
    pub notes: Vec<Annotation>,
    pub filter: Filter,
    pub sort: Sort,
    pub annot_page: usize,
    /// Which of the two menus is down, if either.
    pub menu: Menu,
    pub annot_notice: String,
    /// The in-book search, all of it.
    pub search: Search,
    /// The dictionary panel, when a word has been looked up.
    pub dict: Option<Lookup>,
    /// Every dictionary this device has, as the Dictionaries page draws them
    /// (round 54): the image's own first, then one per folder on the card.
    ///
    /// THE ROWS AND NOT THE SHELF. `dict::Shelf` holds every open index,
    /// which is 3.6 MB for WordNet alone, and this struct is `Clone` because
    /// the Advanced sheet's BEFORE and AFTER panes clone it. So the view
    /// carries the four strings a row draws and `libra2-reader/src/app.rs` keeps the
    /// shelf itself, which is where the lookups happen anyway.
    pub dicts: Vec<Shelved>,
    /// The book's own `dc:language`, out of the OPF, which is what decides
    /// which dictionary is asked first. Empty for a book that names none,
    /// which is an ordinary book and not a fault.
    pub book_language: String,
    /// The seconds since the epoch and the reader's own UTC offset, which is
    /// all `notes::when` needs to say `TODAY`.
    pub now: i64,
    pub utc_offset: i32,
    /// The search sheet's board, as `libra2-ui/src/keyboard.rs` laid it out, and which
    /// key is under a finger.
    ///
    /// IN THE VIEW rather than published from the loop, so that the hit test
    /// and the preview harness draw the board the reader would be typing on
    /// rather than one of their own. `libra2-launcher/src/board.rs` does the same for the
    /// launcher and cannot be reused: the two Slint roots each generate their
    /// own `KeyCap`.
    pub keys: Vec<crate::keyboard::Cap>,
    pub key_down: i32,
    pub keyboard_top: usize,

    // --- reader round 7 ----------------------------------------------------
    /// What is selected, or which annotation was tapped, with the rectangles
    /// the engine gave for it on the page showing.
    pub mark: Option<Mark>,
    /// The menu over it.
    pub popup: Popup,
    /// Every annotation with ink on the page showing, as `(index, rects)`,
    /// which is what the wash is painted from and what a tap is tested
    /// against. Filled after every render by the reader's own loop.
    pub page_marks: Vec<(usize, Vec<Rect>)>,
    /// The confirmation, and which annotation it is about.
    pub ask: Option<(Ask, usize)>,
    /// Round 30's one question: another device is further on in this book.
    /// It is the same dialog with no stem, and it is mutually exclusive with
    /// the one above by construction - `publish` draws the annotation's first,
    /// because that one is about something the reader has this instant put
    /// their finger on and this one is about a book they have just opened.
    pub sync_ask: Option<crate::sheets::SyncAsk>,
    /// The note editor, when it is up.
    pub editor: Option<Editor>,
    /// True when a bookmark record names this page, which is the dog-ear.
    pub bookmarked: bool,
    /// The page the scrub preview's card is showing, which is the page under
    /// the finger and not the page the engine is on.
    pub card: Option<usize>,

    // --- reader round 8 ----------------------------------------------------
    /// True while the gear's own sheet is up, and which of its two pages.
    pub settings: bool,
    pub set_page: usize,
    /// Which chooser row has dropped its menu, if any.
    pub set_menu: Option<Row>,
    /// This device's own reading-speed record, out of `reader.conf`, and this
    /// book's, out of its `.read` sidecar. `Time remaining` and the statistics
    /// sheet both read `speed()`, which is the book's over the device's.
    pub device_speed: Speed,
    pub book_speed: Speed,
    /// The book's own page list, when it has one and the reader asked for it:
    /// the `page-list` an EPUB 3 carries and the `page-map` an EPUB 2 does,
    /// as `(label, page)` in document order.
    pub page_list: Vec<(String, usize)>,
    /// Which of the details sheet's two tabs is up, or `None` for a sheet that
    /// is not.
    pub details: Option<Tab>,
    /// Which page of that tab's own list.
    pub detail_page: usize,
    /// The book's synopsis, wrapped, and the facts under the second tab.
    pub synopsis: Vec<details::Line>,
    pub facts: details::Facts,
    /// The book's author, which both new sheets draw under the title. It is
    /// the engine's own `getAuthor`, read once at open beside the title.
    pub author: String,
    /// True when a cover has been handed to the window, which is what decides
    /// whether the two sheets draw a plate or a blank box.
    pub has_cover: bool,
    /// True while the statistics sheet is up.
    pub stats: bool,

    // --- reader round 12 ---------------------------------------------------
    /// The card a footnote reference or a link out of the book opens, and the
    /// whole of what a link puts on the glass. A link INSIDE the book opens no
    /// card at all: it moves the page and leaves `Back to page N` behind.
    pub note: Option<NoteCard>,

    // --- round 58b ---------------------------------------------------------
    /// What this book's last relayout cost, in milliseconds, and the whole of
    /// what decides whether a turn draws once or twice (`turn::draws`).
    ///
    /// Out of the book's own `.pos` sidecar at open, and replaced by every
    /// relayout this session, so a book turned once is measured for every turn
    /// after it. `None` is a book this device has never turned, which is drawn
    /// twice: see `turn::draws` for why the unknown falls that way.
    pub relayout_ms: Option<u128>,

    // --- round 58c ---------------------------------------------------------
    /// What this reader knows about the OTHER layout of this book: a second
    /// document of the same file, laid out for the orientation the front one
    /// is not, so that a turn is a swap and one page render.
    ///
    /// It is here rather than a local of the reading loop for one reason:
    /// `retypeset` is the single funnel every setting change that re-lays the
    /// book goes through, from fifteen call sites, and the second document
    /// owes a layout after every one of them. A field the funnel can mark is
    /// one place to forget it; a parameter would be fifteen.
    ///
    /// `libra2-reader/src/turn.rs` carries the states and the reasoning.
    pub other: crate::turn::Other,
}

/// What the note card is showing.
///
/// One type for both of the things it shows, because they are the same card
/// with a different word at the foot: a footnote's own text with `Go to note`
/// under it, and the address of a link this device cannot open with `Back`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NoteCard {
    /// Which of the two, which is also what the foot row says and does.
    pub kind: links::Kind,
    /// The words, wrapped into the card's own column by `links::body`.
    pub lines: Vec<BodyLine>,
    /// Which page of them is showing. A note longer than one card pages by
    /// swipe rather than growing past a third of the page.
    pub page: usize,
    /// The note's own place, which is where `Go to note` goes. Empty for an
    /// address, which is nowhere.
    pub target: String,
}

/// Which of the Annotations tab's two menus is down.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Menu {
    #[default]
    None,
    Filter,
    Sort,
    More,
}

impl Menu {
    pub fn as_str(self) -> &'static str {
        match self {
            Menu::None => "",
            Menu::Filter => "filter",
            Menu::Sort => "sort",
            Menu::More => "more",
        }
    }

    pub fn parse(name: &str) -> Option<Menu> {
        match name {
            "filter" => Some(Menu::Filter),
            "sort" => Some(Menu::Sort),
            "more" => Some(Menu::More),
            _ => None,
        }
    }
}

/// Everything the Search sheet holds.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Search {
    /// What has been typed.
    pub text: String,
    /// The last ten, most recent first (`libra2-reader/src/sheets.rs`).
    pub recent: Vec<String>,
    /// What the last search found.
    pub results: Vec<Match>,
    pub page: usize,
    /// True while the engine is being walked, which is what puts
    /// `Searching. Please wait...` on the glass.
    pub running: bool,
    /// True once a search has finished, so an empty `results` can say "no
    /// matches" rather than showing the remembered searches again.
    pub ran: bool,
}

/// One dictionary on the shelf, as the Dictionaries page draws it (round 54).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shelved {
    /// The folder's own name, which is what the row's press carries and what
    /// `reader.conf` switches off by.
    pub folder: String,
    /// The `.ifo`'s bookname, on the left of the row.
    pub name: String,
    /// The language pair, already in words, on the right of it. Empty for a
    /// dictionary whose header did not say, which `dict::Languages::of`
    /// explains at length.
    pub languages: String,
    pub enabled: bool,
}

impl Shelved {
    /// The rows for a whole shelf, in the shelf's own order.
    pub fn of(shelf: &crate::dict::Shelf) -> Vec<Shelved> {
        shelf
            .entries
            .iter()
            .map(|e| Shelved {
                folder: e.folder.clone(),
                name: e.name.clone(),
                languages: e.languages.label(),
                enabled: e.enabled,
            })
            .collect()
    }
}

/// One dictionary's answer, as the panel draws it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    /// The dictionary's own name, which the panel puts in the row stock puts
    /// its language chooser in.
    pub dictionary: String,
    pub headword: String,
    /// The whole entry as the panel draws it, headword first. A lookup that
    /// landed on a stem carries the line that says so, right under the
    /// headword: see `sheets::hit_lines`.
    pub lines: Vec<Line>,
}

/// What the dictionary panel is showing.
///
/// ROUND 54 MADE THIS A LIST. One word can be in several of the dictionaries
/// on the shelf, and the brief's ruling is that the panel names the one that
/// answered and pages between the answers with the chevrons it already has.
/// So `page` is a page of the WHOLE panel, running through the first answer,
/// then the second, and `sheets::locate` is what turns it back into an answer
/// and a page within it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lookup {
    pub raw_lines: Option<Vec<Vec<Line>>>,
    pub width: usize,
    /// In `dict::Shelf::order`'s order, so the dictionary of the book's own
    /// language is the first page.
    pub answers: Vec<Entry>,
    pub page: usize,
}

impl View {
    pub fn new(w: usize, h: usize) -> View {
        View {
            w,
            h,
            conf: Conf::default(),
            has_gyro: true,
            page_buttons: PageButtons::Side,
            at: bands::Where {
                title: String::new(),
                chapter: String::new(),
                page: 1,
                pages: 1,
                chapter_page: 0,
                chapter_pages: 0,
                cover: false,
            },
            from: "home".to_string(),
            clock: String::new(),
            battery: -1,
            battery_status: String::new(),
            panel: Panel::None,
            drag: None,
            origin: None,
            brightness: 0.0,
            warmth: 0.0,
            warmth_available: false,
            natural_auto: false,
            book_type: Typography::default(),
            device_type: Typography::default(),
            draft: Typography::default(),
            faces: Vec::new(),
            face_page: 0,
            fallback: String::new(),
            sheet: Sheet::None,
            toc: Vec::new(),
            toc_page: 0,
            notes: Vec::new(),
            filter: Filter::All,
            sort: Sort::Location,
            annot_page: 0,
            menu: Menu::None,
            annot_notice: String::new(),
            search: Search::default(),
            dict: None,
            dicts: Vec::new(),
            book_language: String::new(),
            now: 0,
            utc_offset: 0,
            keys: Vec::new(),
            key_down: -1,
            keyboard_top: 0,
            mark: None,
            popup: Popup::None,
            page_marks: Vec::new(),
            ask: None,
            sync_ask: None,
            editor: None,
            bookmarked: false,
            card: None,
            settings: false,
            set_page: 0,
            set_menu: None,
            device_speed: Speed::default(),
            book_speed: Speed::default(),
            page_list: Vec::new(),
            details: None,
            detail_page: 0,
            synopsis: Vec::new(),
            facts: details::Facts::default(),
            author: String::new(),
            has_cover: false,
            stats: false,
            note: None,
            relayout_ms: None,
            other: crate::turn::Other::NotYet,
        }
    }

    // --- reader round 8 ----------------------------------------------------

    /// The record `Time remaining` divides and the statistics sheet reads:
    /// this book's own when it has enough in it, the device's otherwise.
    pub fn speed(&self) -> Speed {
        *self.book_speed.over(&self.device_speed)
    }

    /// Publisher labels are references, never units for reading-speed maths.
    pub fn publisher_pages_available(&self) -> bool {
        self.page_list.iter().any(|(label, page)| *page > 0 && !label.trim().is_empty())
    }

    pub fn publisher_page_label(&self) -> Option<&str> {
        if !self.conf.adobe_pages { return None; }
        self.page_list.iter().rev()
            .find(|(label, page)| *page > 0 && *page <= self.shown_page() && !label.trim().is_empty())
            .map(|(label, _)| label.as_str())
    }

    /// How many pages the Reading settings sheet has, which the dictionaries
    /// on the shelf decide from round 54 on.
    pub fn set_pages(&self) -> usize {
        settings::pages(self.dicts.len())
    }

    /// The rows of the Reading settings page showing, placed.
    ///
    /// Two shapes, and the page number is what picks between them: stock's own
    /// two pages are [`Row`]'s, and every page after them is one row per
    /// dictionary on the shelf.
    pub fn set_rows(&self) -> Vec<SetRow> {
        if self.set_page >= settings::DICT_PAGE {
            return self.dict_rows();
        }
        let g = self.geom();
        self.set_page_rows()
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let rect = g.set_row(self.set_page, i);
                SetRow {
                    key: row.key().into(),
                    label: row.label().into(),
                    value: self.set_value(*row).into(),
                    kind: if *row == Row::Adobe && !self.publisher_pages_available() { 5 } else { kind_code(row.kind()) },
                    checked: self.set_checked(*row),
                    y: rect.y as f32,
                    h: rect.h as f32,
                    cap: g.set_label_cap_top(self.set_page, i) as f32,
                    rule: g.set_row_rule(self.set_page, i).map(|r| r.y as f32).unwrap_or(0.0),
                }
            })
            .collect()
    }

    /// One row per dictionary on the page showing, placed on this sheet's own
    /// row idiom (round 54).
    ///
    /// The dictionary's own name on the left, the language pair its `.ifo`
    /// named on the right, and the switch beyond that. A dictionary whose
    /// languages are not known shows its name and no pair, which is the
    /// honest thing and is `dict::Languages::of`'s own last case.
    fn dict_rows(&self) -> Vec<SetRow> {
        let g = self.geom();
        let (start, end) = settings::dict_slice(self.dicts.len(), self.set_page);
        self.dicts[start..end]
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let rect = g.set_row(self.set_page, i);
                SetRow {
                    key: settings::dict_key(&e.folder).into(),
                    label: e.name.as_str().into(),
                    value: e.languages.as_str().into(),
                    kind: kind_code(Kind::Switch),
                    checked: e.enabled,
                    y: rect.y as f32,
                    h: rect.h as f32,
                    cap: g.set_label_cap_top(self.set_page, i) as f32,
                    rule: g.set_row_rule(self.set_page, i).map(|r| r.y as f32).unwrap_or(0.0),
                }
            })
            .collect()
    }

    /// The italic value on one chooser row.
    pub fn set_value(&self, row: Row) -> String {
        match row {
            Row::Header => settings::band_labels(true)[value_index(self.conf.header)].clone(),
            Row::Footer => settings::band_labels(false)[value_index(self.conf.footer)].clone(),
            Row::Refresh => self.conf.refresh.label(),
            Row::Orientation => self.conf.rotate.label().to_string(),
            Row::TurnBy => self.conf.turn_by.label().to_string(),
            // A missing page list becomes an informational row with no checkbox.
            Row::Adobe if !self.publisher_pages_available() => settings::NO_PAGE_LIST.to_string(),
            _ => String::new(),
        }
    }

    /// Whether one checkbox row's box carries its tick.
    pub fn set_checked(&self, row: Row) -> bool {
        match row {
            Row::Progress => self.conf.progress,
            Row::Adobe => self.conf.adobe_pages && self.publisher_pages_available(),
            Row::Dark => self.conf.dark,
            Row::Pinch => self.conf.pinch,
            Row::Brightness => self.conf.edge_brightness,
            _ => false,
        }
    }

    /// The values one chooser row's menu offers, and which of them is ticked.
    pub fn set_menu_rows(&self, row: Row) -> Vec<(String, bool)> {
        match row {
            Row::Header => settings::band_labels(true)
                .iter()
                .enumerate()
                .map(|(i, label)| (label.clone(), i == value_index(self.conf.header)))
                .collect(),
            Row::Footer => settings::band_labels(false)
                .iter()
                .enumerate()
                .map(|(i, label)| (label.clone(), i == value_index(self.conf.footer)))
                .collect(),
            Row::Refresh => crate::settings::Refresh::all()
                .into_iter()
                .map(|r| (r.label(), r == self.conf.refresh))
                .collect(),
            Row::Orientation => Rotate::choices(self.has_gyro)
                .iter()
                .map(|r| (r.label().to_string(), *r == self.conf.rotate))
                .collect(),
            Row::TurnBy => crate::settings::TurnBy::ALL
                .iter()
                .map(|t| (t.label().to_string(), *t == self.conf.turn_by))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Where one row is in the page showing, which is what places its menu.
    pub fn set_row_index(&self, row: Row) -> usize {
        self.set_page_rows().iter().position(|r| *r == row).unwrap_or(0)
    }

    /// The rows of the Reading settings page showing, on THIS board.
    ///
    /// One call rather than `Row::page` at three sites, so a board with no
    /// page keys cannot lose the row in the list and keep it in the placement
    /// or in whatever a menu is hung off.
    pub fn set_page_rows(&self) -> &'static [Row] {
        Row::page_with_keys(self.set_page, self.has_page_buttons())
    }

    /// Has this board any page key at all?
    pub fn has_page_buttons(&self) -> bool {
        self.page_buttons != PageButtons::None
    }

    /// Does the drawing of the device show keys along the BOTTOM edge?
    ///
    /// The reMarkable 1's do; the Kobo's are down its side. A board with no
    /// keys draws neither, and `has_page_buttons` is what says so.
    pub fn bottom_page_buttons(&self) -> bool {
        self.page_buttons == PageButtons::Bottom
    }

    /// The lines the details sheet draws on the page showing, and how many
    /// pages there are.
    pub fn detail_lines(&self) -> Vec<details::Line> {
        let all = self.detail_all_lines();
        let (start, end) =
            sheets::page_slice(all.len(), details::layout(self.h).lines, self.detail_page);
        all[start..end].to_vec()
    }

    pub fn detail_all_lines(&self) -> Vec<details::Line> {
        match self.details {
            Some(Tab::Details) => self.facts.lines(),
            _ => {
                if self.synopsis.is_empty() {
                    details::wrap(details::NO_SYNOPSIS, details::CHARS_PER_LINE)
                } else {
                    self.synopsis.clone()
                }
            }
        }
    }

    pub fn detail_pages(&self) -> usize {
        sheets::pages(self.detail_all_lines().len(), details::layout(self.h).lines)
    }

    // --- the three sheets (reader round 6) ---------------------------------

    /// Which entry of the table of contents the reader is inside, if any.
    pub fn toc_current(&self) -> Option<usize> {
        sheets::current_entry(&self.toc, self.at.page)
    }

    /// The rows of the table of contents on the page showing, and which of
    /// them is the current entry.
    pub fn toc_rows(&self) -> Vec<ListRow> {
        let g = self.geom();
        let per = g.list_capacity();
        let (start, end) = sheets::page_slice(self.toc.len(), per, self.toc_page);
        let current = self.toc_current();
        self.toc[start..end]
            .iter()
            .enumerate()
            .map(|(i, e)| ListRow {
                label: e.title.as_str().into(),
                indent: sheets::indent_of(e.depth) as i32,
                current: current == Some(start + i),
            })
            .collect()
    }

    /// The annotations this sheet is drawing, filtered and sorted, with the
    /// page and the chapter each one belongs to already in place.
    pub fn annot_list(&self) -> Vec<Annotation> {
        notes::arrange(&self.notes, self.filter, self.sort)
    }

    /// How many pages of whatever the sheet is showing there are.
    pub fn sheet_pages(&self) -> usize {
        let g = self.geom();
        match self.sheet {
            Sheet::Toc => sheets::pages(self.toc.len(), g.list_capacity()),
            Sheet::Annot => sheets::pages(self.annot_list().len(), g.annot_capacity()),
            Sheet::Search => {
                sheets::pages(self.search.results.len(), g.search_capacity())
            }
            Sheet::None => 1,
        }
    }

    /// Which page of it is showing.
    pub fn sheet_page(&self) -> usize {
        match self.sheet {
            Sheet::Toc => self.toc_page,
            Sheet::Annot => self.annot_page,
            Sheet::Search => self.search.page,
            Sheet::None => 0,
        }
    }

    /// How many lines each of the panel's answers has, which is what the
    /// panel's paging is made of.
    fn dict_answer_lines(&self) -> Vec<usize> {
        match &self.dict {
            Some(look) => look.answers.iter().map(|a| a.lines.len()).collect(),
            None => Vec::new(),
        }
    }

    /// The lines of the dictionary panel on the page showing.
    pub fn dict_page_lines(&self) -> Vec<Line> {
        let Some(look) = &self.dict else { return Vec::new() };
        let per = self.geom().dict_lines();
        let Some((answer, page)) = sheets::locate(&self.dict_answer_lines(), per, look.page) else {
            return Vec::new();
        };
        let lines = &look.answers[answer].lines;
        let (start, end) = sheets::page_slice(lines.len(), per, page);
        lines[start..end].to_vec()
    }

    /// The first page of the NEXT answer, or -1 when only one dictionary
    /// answered.
    ///
    /// It wraps, because the row is a chooser over a short list and a chooser
    /// that stopped at the end of it would be a control that stopped working
    /// on the last page. -1 for one answer is what keeps stock's own control
    /// over a list of one doing nothing, which is round 6's ruling.
    pub fn dict_next_answer(&self) -> i32 {
        let Some(look) = &self.dict else { return -1 };
        if look.answers.len() < 2 {
            return -1;
        }
        let each = self.dict_answer_lines();
        let per = self.geom().dict_lines();
        let Some((answer, _)) = sheets::locate(&each, per, look.page) else { return -1 };
        let next = (answer + 1) % each.len();
        each[..next].iter().map(|n| sheets::pages(*n, per)).sum::<usize>() as i32
    }

    /// The headword of the answer the page showing belongs to.
    ///
    /// Not the first answer's: `mercury` asked of two dictionaries can come
    /// back as `Mercury` from one and `mercury` from the other, and the panel
    /// draws one page at a time.
    pub fn dict_headword(&self) -> String {
        let Some(look) = &self.dict else { return String::new() };
        let per = self.geom().dict_lines();
        match sheets::locate(&self.dict_answer_lines(), per, look.page) {
            Some((answer, _)) => look.answers[answer].headword.clone(),
            None => String::new(),
        }
    }

    /// Which dictionary the page showing came from, which is what the panel
    /// says in the row stock puts its language chooser in.
    pub fn dict_answering(&self) -> String {
        let Some(look) = &self.dict else { return String::new() };
        let per = self.geom().dict_lines();
        match sheets::locate(&self.dict_answer_lines(), per, look.page) {
            Some((answer, _)) => look.answers[answer].dictionary.clone(),
            None => String::new(),
        }
    }

    /// How many lines of the note the card is drawing, which is what its own
    /// height is made of: a page of them, or the whole note when it is
    /// shorter than a page.
    pub fn notecard_shown(&self) -> usize {
        match &self.note {
            Some(card) => card.lines.len().clamp(1, self.geom().notecard_lines()),
            None => 1,
        }
    }

    /// The lines of the card on the page showing.
    pub fn notecard_page_lines(&self) -> Vec<BodyLine> {
        let Some(card) = &self.note else { return Vec::new() };
        let per = self.geom().notecard_lines();
        let (start, end) = sheets::page_slice(card.lines.len(), per, card.page);
        card.lines[start..end].to_vec()
    }

    /// How many cards the note takes.
    pub fn notecard_pages(&self) -> usize {
        match &self.note {
            Some(card) => sheets::pages(card.lines.len(), self.geom().notecard_lines()),
            None => 1,
        }
    }

    pub fn dict_pages(&self) -> usize {
        if self.dict.is_none() {
            return 1;
        }
        sheets::answer_pages(&self.dict_answer_lines(), self.geom().dict_lines())
    }

    /// The record the panel draws from, which is this book's over the
    /// device's. `libra2-ui/src/typography.rs` owns the precedence and this is
    /// the only place the view asks for it.
    pub fn typography(&self) -> Typography {
        self.book_type.over(&self.device_type)
    }

    /// Every row of the font list, `Publisher Default` first, before paging.
    pub fn face_rows(&self) -> Vec<String> {
        let mut rows = vec![PUBLISHER_DEFAULT.to_string()];
        rows.extend(self.faces.iter().cloned());
        rows
    }

    /// The rows on the page that is showing, and whether there is another.
    pub fn face_page_rows(&self) -> (Vec<String>, bool) {
        let rows = self.face_rows();
        // The sheet's list is clipped to the sheet and the panel's is not, so
        // the two hold different numbers of rows in landscape.
        let per = if self.panel.drafting() {
            self.geom().adv_font_list_capacity()
        } else {
            self.geom().font_list_capacity()
        }
        .max(1);
        let pages = rows.len().div_ceil(per).max(1);
        let page = self.face_page % pages;
        let start = page * per;
        let end = (start + per).min(rows.len());
        (rows[start..end].to_vec(), rows.len() > per)
    }

    /// Which face the list ticks, which is the one the dropdown shows.
    pub fn shown_face(&self) -> Face {
        let t =
            if self.panel.drafting() { self.draft.clone() } else { self.book_type.clone() };
        t.shown_face(&self.device_type, &self.fallback)
    }

    pub fn geom(&self) -> Geom {
        Geom::new(self.w, self.h)
    }

    /// The vertical choice in force, which is one of the two things that moves
    /// the box the engine was handed.
    pub fn vertical(&self) -> Vertical {
        self.typography().shown_vertical(&Typography::default())
    }

    /// The rows the page owns with the bars away, for the bands and the
    /// vertical choice in force. `libra2-ui/src/fuse.rs` is what they mean.
    pub fn page_rows(&self) -> (usize, usize) {
        crate::fuse::rows(&self.geom(), self.conf.bands(), self.vertical())
    }

    /// IS THERE NOTHING ON THIS SCREEN BUT THE PAGE AND ITS TWO BANDS?
    ///
    /// The fused turn's own question, and the reason it is written as a
    /// destructuring rather than a list of tests: a field added to [`View`]
    /// stops this function compiling until somebody has said whether a scene
    /// carrying it is still bare. A scene that is bare is one where the only
    /// pixels Slint owns are the running head, the footer and the progress
    /// rule, all three of them in the page's own margin, so the turn can write
    /// the box itself and leave Slint the band it damaged.
    ///
    /// Everything it names is something that DRAWS. The rest - the table of
    /// contents this book has, the faces on the card, how fast this reader
    /// reads - is carried by the view whether or not any of it is on the
    /// glass, and is bound here to a name that says so.
    ///
    /// Dark Mode is not bare, and that is not an oversight: the complement
    /// rides in the blit, so the frame holds the light page and the panel gets
    /// the dark one, and a fused pass that wrote the light page into the box
    /// would be right - but the image Slint still holds would then be the page
    /// before it, under a band, complemented. It is a page of its own to
    /// prove and it is not this one.
    pub fn bare(&self) -> bool {
        let View {
            // The surface and the record.
            w: _,
            h: _,
            conf,
            has_gyro: _,
            page_buttons: _,
            at: _,
            from: _,
            clock: _,
            battery: _,
            battery_status: _,
            // The drop panels and the slider's drag, which are the bars'.
            panel,
            drag,
            origin: _,
            brightness: _,
            warmth: _,
            warmth_available: _,
            natural_auto: _,
            // Typography: read by the bands and by the engine, drawn by the
            // Aa panel, which is `panel` above.
            book_type: _,
            device_type: _,
            draft: _,
            faces: _,
            face_page: _,
            fallback: _,
            // The sheets, and the lists they draw.
            sheet,
            toc: _,
            toc_page: _,
            notes: _,
            filter: _,
            sort: _,
            annot_page: _,
            menu,
            annot_notice: _,
            search: _,
            dict,
            dicts: _,
            book_language: _,
            now: _,
            utc_offset: _,
            keys: _,
            key_down: _,
            keyboard_top: _,
            // The marks, which are pixels OF the page: a wash or a reversed
            // block is painted into the image and cannot be fused.
            mark,
            popup,
            page_marks,
            ask,
            sync_ask,
            editor,
            bookmarked,
            card,
            // Reading settings, the details sheet and the statistics.
            settings,
            set_page: _,
            set_menu,
            device_speed: _,
            book_speed: _,
            page_list: _,
            details,
            detail_page: _,
            synopsis: _,
            facts: _,
            author: _,
            has_cover: _,
            stats,
            // A footnote or a link out of the book.
            note,
            // What the last relayout cost and the other orientation's
            // document: neither draws anything.
            relayout_ms: _,
            other: _,
        } = self;
        !conf.bars
            && !conf.dark
            && *panel == Panel::None
            && drag.is_none()
            && *sheet == Sheet::None
            && *menu == Menu::None
            && dict.is_none()
            && mark.is_none()
            && *popup == Popup::None
            && page_marks.is_empty()
            && ask.is_none()
            && sync_ask.is_none()
            && editor.is_none()
            && !*bookmarked
            && card.is_none()
            && !*settings
            && set_menu.is_none()
            && details.is_none()
            && !*stats
            && note.is_none()
    }

    /// The page the CHROME is drawn for, which is the finger's page mid-drag
    /// and the engine's page otherwise.
    pub fn shown_page(&self) -> usize {
        self.drag.unwrap_or(self.at.page)
    }

    /// The band's own view of where we are, with the drag applied.
    ///
    /// A drag moves the progress line and nothing else in the bands, because
    /// the bands are not drawn while the bars are up and the chapter row names
    /// the chapter the engine is in rather than the one under the finger. What
    /// this exists for is `PAGE 83 OF 501` following the thumb, which is what
    /// `fb-120020` catches mid-scrub.
    pub fn shown_where(&self) -> bands::Where {
        let mut at = self.at.clone();
        if let Some(page) = self.drag {
            at.page = page;
            // A dragged page is not the cover even when the book's own first
            // page is, and the fraction has to appear the moment the thumb
            // leaves the start.
            at.cover = at.cover && page <= 1;
        }
        at
    }
}

/// The rectangle the selection popup's dismiss area must leave alone.
///
/// # The fault this exists for
///
/// A word looked up puts TWO things on the glass at once, and that is stock's
/// own arrangement (`fb-114806`): the selection popup over the word, and the
/// dictionary panel at the foot of the page. `look_up_selection` is called
/// from the same place that sets `v.popup = Popup::Selection`, so the two are
/// always up together.
///
/// The popup's dismiss area is EVERY PIXEL OF THE SURFACE - it has to be, or a
/// reader with a menu up would turn a page with the finger that put it away -
/// and `ui/reader.slint` declares the popup after the lookup sheet, so that
/// area sat on top of the sheet's own controls. A tap on the panel's up or
/// down chevron therefore never reached `dict-paged`: it reached
/// `popup-dismissed`, which clears the selection AND the dictionary, and the
/// reader was returned to the book page instead of to the next page of the
/// entry. The bench called it "the dictionary exits when you page it".
///
/// So the dismiss area has a hole in it, and the hole is published from here
/// rather than written into the .slint for the reason every rectangle in this
/// UI is: the panel that draws the controls and the area that must not swallow
/// them cannot be allowed to disagree, and two sets of literals is how they
/// would.
///
/// An empty rectangle when there is no dictionary up, which is the whole
/// surface dismissing exactly as it always did.
///
/// # Which boxes get the hole, and which panel it is cut at
///
/// EVERY BOX THAT CAN STAND OVER THE PANEL, and not the selection menu
/// alone. `Popup::NoBrowser` is the notice the two web rows put up on a
/// device with no browser, and it is raised from the selection menu with
/// the dictionary still on the glass, so it sits over the panel exactly as
/// the menu did. The rule is about the PANEL, not about which box is in
/// front of it: the panel draws its own paging controls and they belong to
/// it under either. A reader who wants the notice away still has every
/// pixel that is not the panel, which is most of the page.
///
/// WIKIPEDIA IS NEVER ONE OF THEM, and the hole would be in the wrong
/// place if it were: the lookup sheet is drawn at a completely different
/// geometry when `wiki-open`, so a hole at `dict_panel()` would swallow
/// Wikipedia's own controls and leave a dead strip over the book. It
/// cannot happen because the two are mutually exclusive in `app.rs`:
/// `Item::SearchWikipedia` clears the selection and sets `v.dict = None`
/// before opening the page, and a new selection is gated on
/// `wiki.is_none() && v.dict.is_none()`. With no dictionary there is no
/// hole, which is what the test below pins.
pub fn popup_keep_out(g: &Geom, v: &View) -> Rect {
    const NONE: Rect = Rect { x: 0, y: 0, w: 0, h: 0 };
    match (v.popup, &v.dict) {
        // No box, so no dismiss area, so nothing to cut a hole in.
        (Popup::None, _) => NONE,
        (_, Some(_)) => g.dict_panel(),
        (_, None) => NONE,
    }
}

/// Push the whole view at the window.
pub fn publish(win: &ReaderWindow, v: &View) {
    let g = v.geom();
    let at = v.shown_where();
    let page = v.shown_page();
    let publisher = v.publisher_page_label();
    let speed = v.speed();

    win.set_surface_w(v.w as f32);
    win.set_surface_h(v.h as f32);

    win.set_bars(v.conf.bars);
    win.set_from_library(bands::origin_label(&v.from) == "Back to My Books");

    // The two bands, and the progress bar's own fill.
    win.set_header_text(bands::header(v.conf.header, &at, &speed).into());
    win.set_footer_text(bands::publisher_footer(v.conf.footer, &at, &speed, publisher).into());
    // The slider navigates screen pages, so its caption always uses that unit.
    win.set_progress_line(bands::progress_line(v.conf.footer, &at, &speed).into());
    win.set_chapter_row(bands::chapter_row(&at).into());
    win.set_show_progress(v.conf.progress);
    win.set_progress_fill_w(g.progress_fill(at.percent()).w as f32);

    win.set_clock(v.clock.clone().into());
    win.set_battery(v.battery);
    win.set_battery_status(v.battery_status.clone().into());

    // The slider.
    win.set_thumb_cx(g.thumb_cx(page, at.pages) as f32);
    win.set_slider_fill_w(g.slider_fill(page, at.pages).w as f32);

    match v.origin {
        Some(from) => {
            win.set_back_to_page(bands::back_to_page(from).into());
            win.set_origin_dot_cx(g.thumb_cx(from, at.pages) as f32);
            win.set_show_origin_dot(true);
        }
        None => {
            win.set_back_to_page("".into());
            win.set_show_origin_dot(false);
        }
    }

    // The panels.
    win.set_panel(v.panel.as_str().into());
    match v.panel {
        Panel::NotYet(icon) => {
            win.set_notyet_text(not_yet_text(icon).into());
            win.set_notyet_anchor(g.icon_cx(icon) as f32);
        }
        // Round 8's two: the same sheet, hung off the ellipsis, saying what is
        // true rather than what is missing.
        Panel::Said(which) => {
            win.set_notyet_text(say_text(which).into());
            win.set_notyet_anchor(g.icon_cx(Icon::More) as f32);
        }
        _ => win.set_notyet_text("".into()),
    }
    win.set_rotate_choice(v.conf.rotate.as_str().into());

    // --- the Aa panel (reader round 5) -------------------------------------
    //
    // Every value here comes out of typography.rs's precedence rather than off
    // one record, so the panel draws what the ENGINE was told and not what the
    // last thing somebody typed was.
    let t = v.typography();
    win.set_face_label(t.shown_face(&Typography::default(), &v.fallback).label().into());
    win.set_justify_cell(match t.shown_justify(&Typography::default()) {
        Justify::Off => 0,
        Justify::Left => 1,
        Justify::Full => 2,
    });
    // The Margins sheet (round 56): which box is chosen, and the rows the box
    // in force is actually on, which is what makes the choice a measurement a
    // reader can check rather than two words.
    let vertical = t.shown_vertical(&Typography::default());
    win.set_vertical_cell(vertical.cell() as i32);
    win.set_vertical_rows(sheets::vertical_rows(&g, v.conf.bands(), vertical).into());
    for (row, control) in [(0usize, Control::Size), (1, Control::Spacing), (2, Control::Margins)] {
        let steps = control.steps().unwrap_or(1);
        let step = t.shown_step(&Typography::default(), control);
        let cx = g.aa_thumb_cx(row, step, steps) as f32;
        let fill = g.aa_fill(row, step, steps).w as f32;
        match control {
            Control::Size => {
                win.set_size_thumb_cx(cx);
                win.set_size_fill_w(fill);
            }
            Control::Spacing => {
                win.set_spacing_thumb_cx(cx);
                win.set_spacing_fill_w(fill);
            }
            _ => {
                win.set_margins_thumb_cx(cx);
                win.set_margins_fill_w(fill);
            }
        }
    }

    // The font list, one page of it, each row carrying which of the two baked
    // families to set its own name in.
    let (rows, more) = v.face_page_rows();
    let ticked = v.shown_face();
    let model: Vec<FontRow> = rows
        .iter()
        .map(|label| FontRow {
            label: label.as_str().into(),
            sans: row_is_sans(label),
            ticked: *label == ticked.label(),
        })
        .collect();
    win.set_face_rows(std::rc::Rc::new(slint::VecModel::from(model)).into());
    win.set_face_more(more);

    // The Advanced sheet, which draws its DRAFT and not the book's record.
    win.set_adv_divider_x((g.adv_divider().x - g.adv_panes().x) as f32);
    win.set_adv_panes_h(g.adv_panes().h as f32);
    win.set_adv_button_y(g.adv_button(0).y as f32);
    let draft = v.draft.over(&v.device_type);
    win.set_adv_face_label(draft.shown_face(&Typography::default(), &v.fallback).label().into());
    for (row, control) in [(0usize, Control::Size), (1, Control::Weight)] {
        let steps = control.steps().unwrap_or(1);
        let step = draft.shown_step(&Typography::default(), control);
        let cx = g.adv_thumb_cx(row, step, steps) as f32;
        let fill = g.adv_fill(row, step, steps).w as f32;
        if row == 0 {
            win.set_adv_size_thumb_cx(cx);
            win.set_adv_size_fill_w(fill);
        } else {
            win.set_adv_weight_thumb_cx(cx);
            win.set_adv_weight_fill_w(fill);
        }
    }

    win.set_brightness(v.brightness);
    win.set_warmth(v.warmth);
    win.set_warmth_available(v.warmth_available);
    win.set_natural_auto(v.natural_auto);

    win.set_dark(v.conf.dark);

    publish_sheets(win, v, &g);
    publish_marks(win, v, &g);
    publish_settings(win, v, &g);
}

/// Reading settings, the overflow menu, the details sheet and the statistics
/// (reader round 8).
///
/// Split out of [`publish`] for `publish_sheets`'s reason, and the rule is the
/// same again: not one string or coordinate below is made here. The rows come
/// from `libra2-ui/src/settings.rs`, the geometry from `libra2-ui/src/geom.rs`, the
/// two lists from `libra2-reader/src/details.rs` and every number on the statistics
/// sheet from `libra2-ui/src/speed.rs`.
fn publish_settings(win: &ReaderWindow, v: &View, g: &Geom) {
    win.set_settings_open(v.settings);
    // The one capability this sheet reads, as the profile's own three-state.
    win.set_page_buttons(page_buttons_code(v.page_buttons));
    win.set_set_page(v.set_page as i32);
    win.set_set_page_count(v.set_pages() as i32);
    win.set_set_page_label(settings::page_of(v.set_page, v.set_pages()).into());
    win.set_set_rows(std::rc::Rc::new(slint::VecModel::from(v.set_rows())).into());
    // AND THE BAND GOES WITH THE ROW. On a board with no page key at all
    // there is no BUTTON CONTROLS band on page TWO: no header, no drawing, no
    // `PREVIOUS` and `NEXT`, and no `Default` / `Inverted` control. The four
    // rows above it are untouched and so is the page count, and the space it
    // leaves is at the foot of the last page of rows, which is round 6's
    // whole point. See settings::PAGE_2_NO_KEYS and DEVIATIONS 546.
    let (band_1, band_2, note, note_y) = if v.set_page == 0 {
        (
            settings::BAND_PROGRESS,
            settings::BAND_APPEARANCE,
            settings::PROGRESS_NOTE,
            geom::SET_NOTE_CAP_TOP,
        )
    } else if v.set_page == 1 {
        (
            settings::BAND_ONSCREEN,
            if v.has_page_buttons() { settings::BAND_BUTTONS } else { "" },
            settings::ZONES_NOTE,
            geom::SET_ZONES_NOTE_CAP_TOP,
        )
    } else {
        // ONE BAND, and the note only where there is nothing under it: a page
        // of dictionaries needs no sentence, and a device with none needs the
        // one that says where to put them.
        (
            settings::BAND_DICTIONARIES,
            "",
            if v.dicts.is_empty() { settings::NO_DICTIONARIES } else { "" },
            geom::SET_P3_NOTE_CAP_TOP,
        )
    };
    win.set_set_band_1(band_1.into());
    win.set_set_band_2(band_2.into());
    win.set_set_band_1_y(g.set_band(v.set_page, 0).y as f32);
    win.set_set_band_2_y(g.set_band(v.set_page, 1).y as f32);
    win.set_set_note(note.into());
    win.set_set_note_y(note_y as f32);
    win.set_set_segment_cell(if v.conf.buttons.swapped() { 1 } else { 0 });
    win.set_set_cell(v.conf.layout.cell() as i32);

    match v.set_menu {
        Some(row) => {
            let rows = v.set_menu_rows(row);
            let box_ = g.set_menu(v.set_page, v.set_row_index(row), rows.len());
            win.set_set_menu_key(row.key().into());
            win.set_set_menu_x(box_.x as f32);
            win.set_set_menu_y(box_.y as f32);
            win.set_set_menu_h(box_.h as f32);
            let model: Vec<MenuRow> = rows
                .into_iter()
                .map(|(label, ticked)| MenuRow { label: label.into(), ticked })
                .collect();
            win.set_set_menu_rows(std::rc::Rc::new(slint::VecModel::from(model)).into());
        }
        None => {
            win.set_set_menu_key("".into());
            win.set_set_menu_rows(
                std::rc::Rc::new(slint::VecModel::<MenuRow>::from(Vec::new())).into(),
            );
        }
    }

    // The overflow menu.
    win.set_more_open(v.panel == Panel::More);
    let more: Vec<MenuRow> = MORE_ROWS
        .iter()
        .map(|label| MenuRow { label: (*label).into(), ticked: false })
        .collect();
    win.set_more_rows(std::rc::Rc::new(slint::VecModel::from(more)).into());

    // The details sheet.
    win.set_details(match v.details {
        Some(tab) => tab.as_str().into(),
        None => slint::SharedString::new(),
    });
    let detail_layout = details::layout(v.h);
    win.set_detail_tabs_y(detail_layout.tabs_y as f32);
    win.set_detail_body_y(detail_layout.body_y as f32);
    win.set_detail_footer_y(detail_layout.footer_y as f32);
    win.set_detail_title(v.at.title.as_str().into());
    win.set_detail_author(v.author.as_str().into());
    win.set_detail_has_cover(v.has_cover);
    let lines: Vec<slint::SharedString> =
        v.detail_lines().iter().map(|l| l.text.as_str().into()).collect();
    win.set_detail_lines(std::rc::Rc::new(slint::VecModel::from(lines)).into());
    let pages = v.detail_pages();
    win.set_detail_page_label(format!("Page {} of {pages}", v.detail_page + 1).into());
    win.set_detail_can_page(pages > 1);

    // And the statistics, every number of it formatted by speed.rs.
    win.set_stats_open(v.stats);
    let book = v.speed();
    win.set_stat_hours(speed::tenths(book.hours_tenths()).into());
    win.set_stat_session(book.minutes_per_session().to_string().into());
    win.set_stat_rate(speed::tenths(book.pages_per_minute_tenths()).into());
    win.set_stat_total_hours(speed::tenths(v.device_speed.hours_tenths()).into());
    win.set_stat_finished(v.conf.roll.finished.to_string().into());
    win.set_stat_book_percent(v.at.percent() as i32);
    win.set_stat_chapter_percent(chapter_percent(&v.at) as i32);
    win.set_stat_donut_percent(v.conf.roll.finished_percent() as i32);
}

/// The three rows of the overflow menu, word for word off IMG_2513.
pub const MORE_ROWS: [&str; 3] = ["View Details", "Dictionary", "Hints and Tips"];

/// How far through its own chapter the reader is, which is the second bar on
/// the statistics sheet.
///
/// Truncated rather than rounded, which is `Where::percent`'s own rule and the
/// number the progress bar draws.
pub fn chapter_percent(at: &bands::Where) -> u32 {
    if at.chapter_pages == 0 {
        return 0;
    }
    ((at.chapter_page.saturating_sub(1).min(at.chapter_pages) * 100) / at.chapter_pages) as u32
}

/// The number `ui/reader.slint` draws a settings row's control by.
///
/// ONE PLACE, because the .slint tests the number and Rust owns the enum: two
/// spellings of the same five cases is the way a Switch ends up drawn as a
/// chooser on one page and a checkbox on another.
fn kind_code(kind: Kind) -> i32 {
    match kind {
        Kind::Chooser => 0,
        Kind::Check => 1,
        Kind::Segment => 2,
        Kind::Cells => 3,
        Kind::Switch => 4,
    }
}

/// The number `ui/reader.slint` draws the device by.
///
/// The profile's three-state, as one integer, for `kind_code`'s own reason:
/// Rust owns the enum and the scene tests the number, and two spellings of
/// three cases is how a board ends up drawn with somebody else's buttons.
/// 0 is keys down the side (the Kobo), 1 is keys along the bottom edge (the
/// reMarkable 1) and 2 is no key at all (the reMarkable 2), where the whole
/// band is absent.
pub fn page_buttons_code(buttons: PageButtons) -> i32 {
    match buttons {
        PageButtons::Side => 0,
        PageButtons::Bottom => 1,
        PageButtons::None => 2,
    }
}

/// Which of the four band values a setting is, which is its place in the menu.
fn value_index(v: Value) -> usize {
    VALUES.iter().position(|x| *x == v).unwrap_or(0)
}

/// The selection, its popup, the confirmation, the note editor and the scrub
/// preview's own tabs (reader round 7).
///
/// The wash and the reversed block are NOT here: they are pixels of the page
/// and `libra2-reader/src/marks.rs` paints them into the buffer before it becomes an
/// image. What this publishes is everything that goes OVER the page: two
/// handles, a bordered box with a notch, a dialog with a stem, a sheet and two
/// chevron tabs.
fn publish_marks(win: &ReaderWindow, v: &View, g: &Geom) {
    // The handles, which are on the glass whenever there is a mark with ink on
    // this page: a live selection has them (fb-114806) and so does an
    // annotation the reader has just tapped (fb-115458).
    let mark = v.mark.as_ref().filter(|m| m.on_page());
    win.set_handles(mark.is_some());
    if let Some(m) = mark {
        let first = m.first().unwrap_or_default();
        let last = m.last().unwrap_or_default();
        for (start, rect) in [(true, first), (false, last)] {
            let ring = g.handle_ring(rect, start);
            let stalk = g.handle_stalk(rect, start);
            let target = g.handle_target(rect, start);
            if start {
                win.set_handle_a_x(ring.x as f32);
                win.set_handle_a_y(ring.y as f32);
                win.set_handle_a_stalk_x(stalk.x as f32);
                win.set_handle_a_stalk_y(stalk.y as f32);
                win.set_handle_a_hit_x(target.x as f32);
                win.set_handle_a_hit_y(target.y as f32);
                win.set_handle_hit(target.w as f32);
            } else {
                win.set_handle_b_x(ring.x as f32);
                win.set_handle_b_y(ring.y as f32);
                win.set_handle_b_stalk_x(stalk.x as f32);
                win.set_handle_b_stalk_y(stalk.y as f32);
                win.set_handle_b_hit_x(target.x as f32);
                win.set_handle_b_hit_y(target.y as f32);
            }
        }
    }

    // The popup.
    win.set_popup(v.popup.as_str().into());
    // AND THE HOLE IN ITS DISMISS AREA. See `popup_keep_out`.
    let keep = popup_keep_out(&g, v);
    win.set_popup_keep_x(keep.x as f32);
    win.set_popup_keep_y(keep.y as f32);
    win.set_popup_keep_w(keep.w as f32);
    win.set_popup_keep_h(keep.h as f32);
    let placed = mark.and_then(|m| select::place(g, v.popup, m));
    if let Some(p) = placed {
        win.set_popup_x(p.rect.x as f32);
        win.set_popup_y(p.rect.y as f32);
        win.set_popup_w(p.rect.w as f32);
        win.set_popup_h(p.rect.h as f32);
        win.set_popup_notch_x(p.notch_x as f32);
        win.set_popup_above(p.above);
        let rows: Vec<PopupRow> = v
            .popup
            .rows()
            .iter()
            .map(|item| PopupRow {
                label: item.label().into(),
                chevron: item.chevron(),
                arrow: item.arrow(),
            })
            .collect();
        win.set_popup_rows(std::rc::Rc::new(slint::VecModel::from(rows)).into());
        win.set_popup_said(match v.popup {
            Popup::NoBrowser(which) => select::no_browser(which).into(),
            _ => slint::SharedString::new(),
        });
    } else {
        win.set_popup("".into());
        win.set_popup_rows(std::rc::Rc::new(slint::VecModel::<PopupRow>::from(Vec::new())).into());
    }

    // The confirmation, which stands over the page with no backdrop behind it:
    // it is about the thing under it and a reader has to see that it is still
    // there (fb-115924).
    match (&v.ask, mark) {
        (Some((ask, _)), Some(m)) => {
            let rect = m.last().unwrap_or_default();
            let box_ = g.ask_box(rect);
            let stem = g.ask_stem(box_, m.anchor);
            win.set_ask(ask.as_str().into());
            win.set_ask_heading(ask.heading().into());
            win.set_ask_body(ask.body().into());
            win.set_ask_stem(true);
            win.set_ask_x(box_.x as f32);
            win.set_ask_y(box_.y as f32);
            win.set_ask_w(box_.w as f32);
            win.set_ask_h(box_.h as f32);
            win.set_ask_above(g.ask_above(rect));
            win.set_ask_stem_x(stem.x as f32);
            win.set_ask_stem_y(stem.y as f32);
            let cancel = g.ask_button(box_, 0);
            let go_on = g.ask_button(box_, 1);
            win.set_ask_cancel_x(cancel.x as f32);
            win.set_ask_continue_x(go_on.x as f32);
            win.set_ask_button_y(cancel.y as f32);
            win.set_ask_cancel(crate::select::ASK_CANCEL.into());
            win.set_ask_continue(crate::select::ASK_CONTINUE.into());
        }
        // ROUND 30'S OWN, and it is the same dialog with the stem left off:
        // there is nothing on the page for a stem to point at, because this
        // question is about the book rather than about a mark in it.
        _ => match &v.sync_ask {
            Some(ask) => {
                let box_ = g.plain_ask_box();
                win.set_ask(crate::sheets::SYNC_ASK.into());
                win.set_ask_heading(ask.heading.as_str().into());
                win.set_ask_body(ask.body.as_str().into());
                win.set_ask_stem(false);
                win.set_ask_x(box_.x as f32);
                win.set_ask_y(box_.y as f32);
                win.set_ask_w(box_.w as f32);
                win.set_ask_h(box_.h as f32);
                win.set_ask_above(true);
                win.set_ask_stem_x(box_.x as f32);
                win.set_ask_stem_y(box_.bottom() as f32);
                let no = g.ask_button(box_, 0);
                let yes = g.ask_button(box_, 1);
                win.set_ask_cancel_x(no.x as f32);
                win.set_ask_continue_x(yes.x as f32);
                win.set_ask_button_y(no.y as f32);
                win.set_ask_cancel(crate::sheets::SYNC_ASK_NO.into());
                win.set_ask_continue(crate::sheets::SYNC_ASK_YES.into());
            }
            None => win.set_ask("".into()),
        },
    }

    // The note editor, which is the 25 px dialog with the shell's board under
    // it (fb-115301).
    match &v.editor {
        Some(e) => {
            win.set_note_open(true);
            win.set_note_heading(e.heading().into());
            win.set_note_passage(e.passage.as_str().into());
            win.set_note_text(e.text.as_str().into());
            let box_ = g.note_box(v.keyboard_top);
            win.set_note_box_y(box_.y as f32);
            win.set_note_box_h(box_.h as f32);
        }
        None => win.set_note_open(false),
    }
    let (column_x, column_right) = g.note_column();
    win.set_note_column_x(column_x as f32);
    win.set_note_column_w(column_right.saturating_sub(column_x) as f32);

    // The scrub preview's card and its two chevron tabs. The card's own image
    // is set by whoever has the engine; what is placed here is the box.
    win.set_card(v.card.is_some());
    let card = g.card();
    win.set_card_x(card.x as f32);
    win.set_card_y(card.y as f32);
    win.set_card_w(card.w as f32);
    win.set_card_h(card.h as f32);
    let left = g.card_tab(true);
    let right = g.card_tab(false);
    win.set_card_tab_y(left.y as f32);
    win.set_card_tab_h(left.h as f32);
    win.set_card_tab_w(left.w as f32);
    win.set_card_tab_right_x(right.x as f32);

    // The board is on the glass for the search sheet and for the note editor,
    // and its commit key says a different word in each.
    win.set_show_keyboard(keyboard_visible(v));
}

/// Completed results own the whole sheet; tapping the query returns to typing.
fn keyboard_visible(v: &View) -> bool {
    !v.keys.is_empty() && (v.editor.is_some()
        || (v.sheet == Sheet::Search && !v.search.ran && !v.search.running))
}

/// The three sheets and the dictionary panel (reader round 6).
///
/// Split out of [`publish`] because it is a screenful of its own and because
/// the rule is the same either way: not one string or coordinate below is made
/// here. The words come from `libra2-ui/src/notes.rs` and `libra2-reader/src/sheets.rs`
/// and every pixel from `libra2-ui/src/geom.rs`.
fn publish_sheets(win: &ReaderWindow, v: &View, g: &Geom) {
    win.set_sheet(v.sheet.as_str().into());
    win.set_sheet_title(v.at.title.as_str().into());

    // The two tabs' boxes, from geom's own measured ink widths.
    let tab0 = g.tab(0);
    let tab1 = g.tab(1);
    win.set_tab1_x(tab0.x as f32);
    win.set_tab1_w(tab0.w as f32);
    win.set_tab2_x(tab1.x as f32);
    win.set_tab2_w(tab1.w as f32);

    // The paging bar, which all three lists share. Round 36: the THUMB is not
    // published any more. `PagingBar` puts it at `track_h * page / pages` and
    // makes it `track_h / pages` tall, which is `geom::scroll_thumb`'s own
    // division; publishing a rectangle as well would be a second answer to one
    // question, and a drag moves the thumb between two of Rust's passes.
    let pages = v.sheet_pages();
    let page = v.sheet_page();
    let track = g.scroll_track();
    win.set_scroll_cx((g.w - geom::SCROLL_FROM_RIGHT) as f32);
    win.set_scroll_track_y(track.y as f32);
    win.set_scroll_track_h(track.h as f32);
    win.set_scroll_down_y(g.chevron(false).y as f32);
    win.set_sheet_page(page as i32);
    win.set_sheet_pages(pages as i32);
    // A list of one page draws no bar at all, which is My Library's own rule
    // and now every paged surface's.
    win.set_show_scroll(pages > 1 && v.sheet != Sheet::None && !keyboard_visible(v) && !v.search.running);

    // The table of contents.
    win.set_toc_rows(std::rc::Rc::new(slint::VecModel::from(v.toc_rows())).into());
    win.set_toc_empty(if v.sheet == Sheet::Toc && v.toc.is_empty() {
        TOC_EMPTY.into()
    } else {
        "".into()
    });

    // The Annotations tab.
    let list = v.annot_list();
    let per = g.annot_capacity();
    let (start, end) = sheets::page_slice(list.len(), per, v.annot_page);
    let rows: Vec<AnnotRow> = list[start..end]
        .iter()
        .enumerate()
        .map(|(i, a)| AnnotRow {
            // A band opens a chapter, which is a RUN and not a grouping: the
            // first row of the page always carries one, because the reader
            // cannot see the row above it.
            band: if i == 0 || list[start + i - 1].chapter != a.chapter {
                a.chapter.to_uppercase().into()
            } else {
                "".into()
            },
            kind: match a.kind {
                notes::Kind::Highlight => 0,
                notes::Kind::Note => 1,
                notes::Kind::Bookmark => 2,
            },
            date: notes::when(a.created, v.now, v.utc_offset).into(),
            passage: a.passage.as_str().into(),
            note: a.note.as_str().into(),
        })
        .collect();
    win.set_annot_rows(std::rc::Rc::new(slint::VecModel::from(rows)).into());
    win.set_filter_label(format!("Filter: {}", v.filter.label()).into());
    win.set_sort_label(format!("Sort: {}", v.sort.label()).into());
    win.set_sort_filled(v.menu != Menu::Filter);
    win.set_annot_menu(v.menu.as_str().into());
    win.set_annot_notice(v.annot_notice.as_str().into());
    win.set_annot_empty(if v.sheet == Sheet::Annot && list.is_empty() {
        notes::EMPTY_STATE.into()
    } else {
        "".into()
    });
    win.set_annot_list_top(g.annot_list_top() as f32);
    let band = g.annot_band(0);
    win.set_band_x(band.x as f32);
    win.set_band_w(band.w as f32);
    let wash = g.annot_wash(0);
    win.set_wash_x(wash.x as f32);
    win.set_wash_w(wash.w as f32);
    let menu: Vec<MenuRow> = match v.menu {
        Menu::Filter => Filter::ALL
            .iter()
            .map(|f| MenuRow { label: f.label().into(), ticked: *f == v.filter })
            .collect(),
        Menu::Sort => Sort::ALL
            .iter()
            .map(|s| MenuRow { label: s.label().into(), ticked: *s == v.sort })
            .collect(),
        Menu::More => vec![MenuRow { label: "Export".into(), ticked: false }],
        Menu::None => Vec::new(),
    };
    win.set_menu_rows(std::rc::Rc::new(slint::VecModel::from(menu)).into());

    // The Search sheet.
    win.set_search_text(v.search.text.as_str().into());
    win.set_search_book(v.at.title.as_str().into());
    win.set_search_notice(search_notice(&v.search).into());
    win.set_search_notice_y(g.search_waiting_y() as f32);
    let recent: Vec<slint::SharedString> =
        if v.search.ran { Vec::new() } else { v.search.recent.iter().map(|w| w.into()).collect() };
    win.set_search_recent(std::rc::Rc::new(slint::VecModel::from(recent)).into());
    let (start, end) =
        sheets::page_slice(v.search.results.len(), g.search_capacity(), v.search.page);
    let results: Vec<AnnotRow> = v.search.results[start..end]
        .iter()
        .enumerate()
        .map(|(i, m)| AnnotRow {
            band: if i == 0 || v.search.results[start + i - 1].chapter != m.chapter {
                m.chapter.to_uppercase().into()
            } else {
                "".into()
            },
            kind: 0,
            date: "".into(),
            passage: m.passage.as_str().into(),
            note: "".into(),
        })
        .collect();
    win.set_search_results(std::rc::Rc::new(slint::VecModel::from(results)).into());

    // The board, which `publish_marks` turns on: round 7 gave it a second
    // sheet to sit under.
    win.set_keyboard_top(v.keyboard_top as f32);
    win.set_keys(std::rc::Rc::new(slint::VecModel::from(key_caps(&v.keys, v.key_down))).into());

    // The dictionary panel.
    win.set_dict(v.dict.is_some());
    if let Some(look) = &v.dict {
        let p = g.dict_panel();
        win.set_dict_x(p.x as f32);
        win.set_dict_y(p.y as f32);
        win.set_dict_w(p.w as f32);
        win.set_dict_h(p.h as f32);
        win.set_dict_rule_y(g.dict_chooser_rule().y as f32);
        win.set_dict_body_y(g.dict_body().y as f32);
        win.set_dict_foot_y(g.dict_body().bottom() as f32);
        let pages = v.dict_pages();
        let track = g.dict_track();
        win.set_dict_track_y(track.y as f32);
        win.set_dict_track_h(track.h as f32);
        win.set_dict_page(look.page as i32);
        win.set_dict_pages(pages as i32);
        // WHICH DICTIONARY ANSWERED, in the row stock puts its language
        // chooser in. It was the word `English` typed into the .slint while
        // there was one dictionary; from round 54 there can be several and the
        // panel says which of them this page came from.
        win.set_dict_language(v.dict_answering().into());
        win.set_dict_next_answer(v.dict_next_answer());
        win.set_dict_chevron_x(
            (p.right() - geom::DICT_CHOOSER_CHEVRON_FROM_RIGHT - p.x) as f32,
        );
        // THE HEADWORD OF THE ANSWER SHOWING and not of the first one, for
        // `dict_answering`'s own reason: two dictionaries can land on two
        // spellings of one word (`Welt` and `welt`), and a panel that named
        // the first while drawing the second would say a false thing.
        win.set_dict_headword(v.dict_headword().into());
        let lines: Vec<SenseRow> = v
            .dict_page_lines()
            .iter()
            .map(|l| SenseRow {
                text: l.text.as_str().into(),
                indent: l.indent as i32,
                head: l.head,
            })
            .collect();
        win.set_dict_lines(std::rc::Rc::new(slint::VecModel::from(lines)).into());
    }

    // The note card (reader round 12).
    win.set_note_card(v.note.is_some());
    if let Some(card) = &v.note {
        let shown = v.notecard_shown();
        let box_ = g.notecard(shown);
        let body = g.notecard_body(shown);
        let rule = g.notecard_rule(shown);
        let foot = g.notecard_foot(shown);
        win.set_note_card_x(box_.x as f32);
        win.set_note_card_y(box_.y as f32);
        win.set_note_card_w(box_.w as f32);
        win.set_note_card_h(box_.h as f32);
        win.set_note_body_x(body.x as f32);
        win.set_note_body_y(body.y as f32);
        win.set_note_body_w(body.w as f32);
        win.set_note_rule_y(rule.y as f32);
        win.set_note_foot_y(foot.y as f32);
        win.set_note_foot_h(foot.h as f32);
        win.set_note_foot_label(links::foot_label(card.kind).into());
        let pages = v.notecard_pages();
        win.set_note_scroll(pages > 1);
        let track = g.notecard_track(shown);
        win.set_note_track_y(track.y as f32);
        win.set_note_track_h(track.h as f32);
        let thumb = g.notecard_scroll(shown, card.page, pages);
        win.set_note_thumb_y(thumb.y as f32);
        win.set_note_thumb_h(thumb.h as f32);
        let lines: Vec<slint::SharedString> =
            v.notecard_page_lines().iter().map(|l| l.text.as_str().into()).collect();
        win.set_note_card_lines(std::rc::Rc::new(slint::VecModel::from(lines)).into());
    }
}

/// What a book with no table of contents gets.
///
/// One line in the reader's own register, because stock's own wording for this
/// is not in the survey: no frame in the set opens the sheet on a book that
/// has none. GUESSED, and `docs/reader/round-6-sheets.md` lists it.
pub const TOC_EMPTY: &str = "This book has no table of contents.";

/// What the Search sheet says, and when it says nothing at all.
///
/// `Searching. Please wait...` is stock's own, word for word off `fb-115140`.
/// The other two sentences are ours, because the set carries no frame of a
/// search that found nothing and none of one that found something.
pub fn search_notice(s: &Search) -> &'static str {
    if s.running {
        "Searching. Please wait..."
    } else if s.ran && s.results.is_empty() {
        "No matches in this book."
    } else {
        ""
    }
}

/// The keyboard's own rows, as the reading view's generated struct.
///
/// `libra2-launcher/src/board.rs` does the same for the launcher and cannot be reused: the two
/// Slint roots each generate their own `KeyCap`, so a cap built for one is not
/// the type the other takes. The FIELDS are `libra2-ui/src/keyboard.rs`'s either way,
/// which is the thing that must not be said twice, and it is not.
pub fn key_caps(caps: &[crate::keyboard::Cap], pressed: i32) -> Vec<KeyCap> {
    caps.iter()
        .enumerate()
        .map(|(i, c)| KeyCap {
            x: c.x as f32,
            y: c.y as f32,
            w: c.w as f32,
            h: c.h as f32,
            hx: c.hx as f32,
            hy: c.hy as f32,
            hw: c.hw as f32,
            hh: c.hh as f32,
            label: c.label.as_str().into(),
            glyph: c.glyph,
            filled: c.filled,
            locked: c.locked,
            pressed: i as i32 == pressed,
        })
        .collect()
}

/// What one key of the board did to the words in the search field.
///
/// `true` means the commit key: `Go`, which is the word stock puts on it
/// (IMG_2497).
///
/// THE BOARD IS NOT REIMPLEMENTED HERE. `libra2-ui/src/keyboard.rs` decides what a key
/// emits and hands back the character `slint::platform::Key` maps it to, which
/// is what a focused `TextInput` would be listening for. This reader has no
/// text input, so the two characters it cares about are named rather than
/// dispatched, and every other control character is dropped rather than typed
/// into the field.
pub fn type_key(text: &mut String, emit: &crate::keyboard::Emit) -> bool {
    let backspace = char::from(slint::platform::Key::Backspace);
    let commit = char::from(slint::platform::Key::Return);
    for ch in emit.text.chars() {
        if ch == commit {
            return true;
        } else if ch == backspace {
            text.pop();
        } else if !ch.is_control() {
            text.push(ch);
        }
    }
    false
}

/// Which of the two families baked into this view a font name is set in.
///
/// THE LIST SETS EACH NAME IN ITS OWN FACE (IMG_2504) and this is as far as a
/// software renderer will let that go. Glyphs are baked at COMPILE time and
/// collected by family name from the literals the compiler can see, so a
/// `font-family` bound to a string would draw a row of gaps. The two families
/// this view carries are the theme's serif and its sans, and the engine's own
/// font directory on this image holds exactly Noto Serif and Noto Sans, so
/// every family the list can offer today has a face here. A family that
/// arrives on a future card and is not one of the two is set in the serif, and
/// `docs/reader/round-5-aa.md` says so.
pub fn row_is_sans(family: &str) -> bool {
    family == "Noto Sans"
}

/// The page, as the window's `image` property wants it.
///
/// # Why there are two buffers and not one
///
/// Round 3's rule: a page turn must not allocate. The engine renders into an 8
/// bit buffer that `page.rs` owns; this widens it into a `SharedPixelBuffer`
/// the window can hold. A `SharedPixelBuffer` handed to a `slint::Image` is
/// shared, so writing into it again would COPY it - six megabytes per turn,
/// on a device with 509 MB and a page turn that has to be fast and cannot
/// fail. So there are two and they alternate: the one being filled is the one
/// the window let go of when it took the other, so its reference count is one
/// and `make_mut_bytes` writes in place. Two allocations for the life of the
/// reader, and none per turn.
///
/// # Why RGB and not grey
///
/// Because `slint::Image` has no 8 bit greyscale form. The widening is three
/// copies of the same byte, and the renderer's own `Rgb565Pixel::from_rgb`
/// then takes it back to the 5/6/5 the panel wants with exactly the
/// arithmetic `libra2-ui/src/grey.rs`'s table uses: `(r & 0xf8) << 8 | (g &
/// 0xfc) << 3 | b >> 3`. So a page that goes through the window comes out of
/// the renderer as the same word the round 3 blit would have written, which is
/// what `page_on_glass` in `libra2-preview/src/main.rs` measures rather than asserts.
pub struct Pages {
    w: usize,
    h: usize,
    buffers: Vec<slint::SharedPixelBuffer<slint::Rgb8Pixel>>,
    next: usize,
    /// Round 7's third buffer: the page with the reader's own marks on it.
    ///
    /// A wash and a reversed block are pixels OF the page (see
    /// `libra2-reader/src/marks.rs`), so they cannot be drawn over it in the scene;
    /// and they cannot be drawn into the engine's own buffer either, because
    /// that buffer is the page as the engine rendered it and a mark that came
    /// and went would leave the last one behind. So the marked page is built
    /// here, into a buffer allocated once with the other two: a highlight
    /// costs one pass over the page and no allocation, and a page with no
    /// marks on it does not touch this buffer at all.
    marked: Vec<u8>,
    /// WHAT THE WINDOW IS STILL HOLDING, as the fused turn has to know it.
    ///
    /// A bare turn does not touch the `page` property, so the image the
    /// software renderer composites inside the band it damaged is the page
    /// BEFORE this one. That is the same picture as this page only where both
    /// of them are paper, which is the margin outside the engine's own box.
    ///
    /// So this is `Some((top, bottom))` when the image the window holds is
    /// paper everywhere outside those rows, and `None` when it is not or when
    /// there is no telling: a page with a fold or a wash in the margin, a
    /// plate, a dark page, and every surface before the first image goes into
    /// it. `libra2-ui/src/fuse.rs` carries the whole argument.
    ///
    /// A FUSED TURN DOES NOT CHANGE IT, because a fused turn does not touch
    /// the image at all: it writes the FRAME, inside the page's own rows, and
    /// the margin of the image the window holds is the paper it already was.
    /// So this survives a bare turn and consecutive bare turns fuse
    /// ([`Pages::left_behind`]).
    held: Option<(usize, usize)>,
    /// True when the image the window holds is not the page the reader is on,
    /// which is what a fused turn leaves behind and the only thing that sets
    /// it. `held` is about what is IN that image; this is about WHICH page it
    /// is, and the two are separate questions: a page with a fold in it is a
    /// current image that a bare turn may not leave alone, and an image three
    /// fused turns old is a stale image whose margin is still paper.
    behind: bool,
}

impl Pages {
    pub fn new(w: usize, h: usize) -> Pages {
        Pages {
            w,
            h,
            buffers: (0..2)
                .map(|_| slint::SharedPixelBuffer::new(w as u32, h as u32))
                .collect(),
            next: 0,
            marked: vec![0xff; w * h],
            held: None,
            // Nothing has been published into it and nothing has been rendered
            // from it: the first frame publishes before it draws.
            behind: false,
        }
    }

    /// Whether the image the window holds is paper outside these rows, which
    /// is what a bare turn needs of the page it is leaving.
    ///
    /// NOT "is the image current". That is [`Pages::behind`], and the two are
    /// asked by different callers for different reasons: this is the fused
    /// turn's own gate, because the band items are composited over the image
    /// and the fused pass writes only inside the rows; `behind` is what
    /// `ensure_page` pays before a route that renders the scene with something
    /// else on it. A stale image whose margin is paper answers true here, and
    /// that is what lets one bare turn follow another.
    pub fn holds_paper_outside(&self, rows: (usize, usize)) -> bool {
        self.held == Some(rows)
    }

    /// Say what the image just handed to the window is: the rows it is paper
    /// outside of, or `None` for one there is no telling about.
    ///
    /// Called by the reader's own `publish_page` with the answer it worked out
    /// from the page and the marks it has just put in, rather than worked out
    /// here: this module widens a buffer and does not know what a bookmark is.
    pub fn took(&mut self, rows: Option<(usize, usize)>) {
        self.held = rows;
        self.behind = false;
    }

    /// Is the window's image a page behind?
    pub fn behind(&self) -> bool {
        self.behind
    }

    /// Say that the window's image is a page behind, which is what a fused
    /// turn leaves. The next route that is not bare owes it a publish.
    ///
    /// **AND WHAT IS IN THAT IMAGE IS UNCHANGED**, which is the whole of the
    /// difference between this and [`Pages::took`]. This used to clear `held`
    /// as well, and the gate a bare turn asks reads `held`, so a fused turn
    /// disqualified the turn straight after it: the bench of 18 September
    /// measured strict alternation, 21 fused turns of 49, and every other turn
    /// paid the old route's three passes for nothing. The property the gate
    /// exists for is that the image is paper OUTSIDE the page's rows, and a
    /// fused turn writes the frame inside those rows and never touches the
    /// image, so that property is exactly as true after a fused turn as it was
    /// before one. `libra2-preview`'s `bare_turn_is_the_same_frame` proves it
    /// over three consecutive fused turns, byte for byte over the whole
    /// surface, against the old route rendered from scratch.
    ///
    /// The other caller is the publish that FAILED to make an image: the
    /// window keeps the image it had, so what it is holding is what it was
    /// holding, which is what its own line has always said.
    pub fn left_behind(&mut self) {
        self.behind = true;
    }

    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    /// Reallocate for a surface of another shape, which is what a rotation is.
    pub fn resize(&mut self, w: usize, h: usize) {
        if (w, h) != (self.w, self.h) {
            *self = Pages::new(w, h);
        }
    }

    /// Widen one 8 bit page into the next buffer and hand back the image.
    ///
    /// `grey` is `w * h` bytes with tight rows, which is what the engine draws
    /// into at the panel's own pitch. A slice of any other length is refused
    /// rather than padded: a short buffer would put the previous page's bottom
    /// rows under this one's text.
    pub fn image(&mut self, grey: &[u8]) -> Result<slint::Image, String> {
        self.image_marked(grey, &[], false)
    }

    /// The same page with the reader's own marks painted into it.
    ///
    /// With nothing to paint this is `image` exactly, byte for byte and copy
    /// for copy, which is what keeps round 4's `page_on_glass` measuring the
    /// thing it was written to measure.
    pub fn image_marked(
        &mut self,
        grey: &[u8],
        ops: &[crate::marks::Op],
        bookmarked: bool,
    ) -> Result<slint::Image, String> {
        self.image_with_pictures(grey, ops, bookmarked, &[])
    }

    /// Image pixels are counter-inverted before marks and UI are composited.
    /// The final dark-frame inversion restores their original tones.
    pub fn image_with_pictures(
        &mut self,
        grey: &[u8],
        ops: &[crate::marks::Op],
        bookmarked: bool,
        pictures: &[(usize, usize, usize, usize)],
    ) -> Result<slint::Image, String> {
        if ops.is_empty() && !bookmarked && pictures.is_empty() {
            return self.widen(grey);
        }
        let want = self.w * self.h;
        if grey.len() != want {
            return Err(format!(
                "the page is {} by {}, which is {want} bytes, and {} arrived",
                self.w,
                self.h,
                grey.len()
            ));
        }
        self.marked.copy_from_slice(grey);
        let (w, h) = (self.w, self.h);
        crate::dark::preserve_pictures(&mut self.marked, w, pictures);
        crate::marks::paint(&mut self.marked, w, h, ops, bookmarked);
        let marked = std::mem::take(&mut self.marked);
        let image = self.widen(&marked);
        self.marked = marked;
        image
    }

    fn widen(&mut self, grey: &[u8]) -> Result<slint::Image, String> {
        let want = self.w * self.h;
        if grey.len() != want {
            return Err(format!(
                "the page is {} by {}, which is {want} bytes, and {} arrived",
                self.w,
                self.h,
                grey.len()
            ));
        }
        let i = self.next;
        self.next = (self.next + 1) % self.buffers.len();
        let buffer = &mut self.buffers[i];
        {
            let bytes = buffer.make_mut_bytes();
            for (px, level) in bytes.chunks_exact_mut(3).zip(grey.iter()) {
                px[0] = *level;
                px[1] = *level;
                px[2] = *level;
            }
        }
        Ok(slint::Image::from_rgb8(buffer.clone()))
    }
}

/// Every mark to paint on the page showing, in the order they go on.
///
/// The washes first, one per rectangle of every annotation with ink on this
/// page, and then the reversed block of a live selection over the top of them.
/// A BOOKMARK WASHES NOTHING: it marks a place and quotes no words, and what
/// it draws is the fold in the corner, which `Pages::image_marked` takes as
/// its own argument.
pub fn page_ops(v: &View) -> Vec<crate::marks::Op> {
    let mut ops = Vec::new();
    for (index, rects) in &v.page_marks {
        match v.notes.get(*index) {
            Some(a) if a.kind != notes::Kind::Bookmark => {
                ops.extend(rects.iter().map(|r| crate::marks::Op::Wash(*r)));
            }
            _ => {}
        }
    }
    // A selection that is not yet an annotation is the reversed block; one
    // that IS an annotation keeps the wash it was made with, which is what
    // `fb-114940` draws over a highlight that has just been tapped.
    if let Some(m) = &v.mark {
        if m.of.is_none() {
            ops.extend(m.rects.iter().map(|r| crate::marks::Op::Reverse(*r)));
        }
    }
    ops
}

/// The scrub preview's card: the destination page at three fifths.
///
/// # Why a scaled page and not a second layout
///
/// Because the card is the page a release will land on, and a page laid out
/// at card size would be a different pagination of the whole book: `PAGE 90 OF
/// 501` under the card would name a page that does not exist at that size, and
/// laying a 501 page book out again takes seconds. Stock scales too, and the
/// frame says so to the pixel: `fb-120048`'s card is 758 by 1008 against the
/// panel's 1264 by 1680, and the chapter opening inside it has its numeral,
/// its double rule and its first line of text at the same fractions of the
/// card that the full page has them at.
///
/// The scale is a BOX FILTER and not a sample: every destination pixel is the
/// mean of the source pixels it covers. A nearest-neighbour scale of a page of
/// 300 dpi type drops whole stems and the card comes out speckled.
pub struct Card {
    w: usize,
    h: usize,
}

impl Card {
    pub fn new(g: &Geom) -> Card {
        let card = g.card();
        Card { w: card.w, h: card.h }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    /// Scale one 8 bit page into an image the card can draw.
    pub fn scale(&self, grey: &[u8], page_w: usize, page_h: usize) -> slint::Image {
        let mut buffer =
            slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(self.w as u32, self.h as u32);
        {
            let bytes = buffer.make_mut_bytes();
            for y in 0..self.h {
                let sy0 = y * page_h / self.h.max(1);
                let sy1 = (((y + 1) * page_h) / self.h.max(1)).max(sy0 + 1).min(page_h);
                for x in 0..self.w {
                    let sx0 = x * page_w / self.w.max(1);
                    let sx1 = (((x + 1) * page_w) / self.w.max(1)).max(sx0 + 1).min(page_w);
                    let mut sum = 0u32;
                    let mut n = 0u32;
                    for sy in sy0..sy1 {
                        for sx in sx0..sx1 {
                            let i = sy * page_w + sx;
                            if i < grey.len() {
                                sum += grey[i] as u32;
                                n += 1;
                            }
                        }
                    }
                    let level = if n == 0 { 255 } else { (sum / n) as u8 };
                    let o = (y * self.w + x) * 3;
                    bytes[o] = level;
                    bytes[o + 1] = level;
                    bytes[o + 2] = level;
                }
            }
        }
        slint::Image::from_rgb8(buffer)
    }
}

/// The book's cover, widened into an image the two new sheets can draw.
///
/// Reader round 8. The engine hands a cover back as 8 bit grey
/// (`Document::cover`, DEVIATIONS 406's own call) and `slint::Image` has no 8
/// bit greyscale form, so it is widened exactly as a page is: three copies of
/// the same byte, which the renderer takes back to the panel's 5/6/5 with
/// `libra2-ui/src/grey.rs`'s own arithmetic.
///
/// ONE ALLOCATION, at the moment a sheet first wants it, and never on a page
/// turn: a cover cannot change while a book is open.
pub struct Thumb;

impl Thumb {
    /// Widen `w` by `h` bytes of grey into an image.
    ///
    /// A buffer that is not `w * h` bytes is refused rather than padded, which
    /// is `Pages::widen`'s own rule: a short one would put the bottom of the
    /// cover under its own top.
    pub fn image(grey: &[u8], w: usize, h: usize) -> Result<slint::Image, String> {
        if w == 0 || h == 0 || grey.len() != w * h {
            return Err(format!(
                "the cover is {w} by {h}, which is {} bytes, and {} arrived",
                w * h,
                grey.len()
            ));
        }
        let mut buffer = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(w as u32, h as u32);
        {
            let bytes = buffer.make_mut_bytes();
            for (px, level) in bytes.chunks_exact_mut(3).zip(grey.iter()) {
                px[0] = *level;
                px[1] = *level;
                px[2] = *level;
            }
        }
        Ok(slint::Image::from_rgb8(buffer))
    }
}

/// The two preview panes in the Advanced sheet, cut out of real page renders.
///
/// # Why a crop and not a second render through the engine
///
/// The brief asks for two small renders of the same paragraph at the old and
/// the new settings. Two renders at two settings CANNOT EXIST AT THE SAME
/// MOMENT on this engine: crengine keeps the base weight in one static in its
/// renderer and the gamma on its one font manager, both process wide (see the
/// two setters' own comments in `crengine_shim.h`), so a second view would
/// share them with the first. And a page at a different size is a different
/// pagination of the whole book, which is seconds of work on a 501 page one.
///
/// So the panes are crops of the page the reader is on: the BEFORE pane is the
/// buffer as it stood when the sheet opened, and the AFTER pane is the buffer
/// the draft settings just laid out - which is a render the sheet was going to
/// pay for anyway, because the page under it changes with every control. Both
/// are the real book at the real settings, both are clipped at the right edge
/// rather than wrapped, which is what `fb-120449` draws, and the panes cost
/// one copy of 530 by 708 bytes each.
pub struct Panes {
    w: usize,
    h: usize,
}

impl Panes {
    pub fn new(w: usize, h: usize) -> Panes {
        Panes { w, h }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    /// Cut this pane out of an 8 bit page, from the body box's own top left
    /// corner, and widen it into an image the sheet can draw.
    ///
    /// The corner is round 4's measured page box and NOT the box the margins
    /// slider is currently asking for, so the two panes are cut from the same
    /// rectangle whatever either of them is set to. A page shorter or narrower
    /// than the crop is padded with paper rather than refused: the sheet has
    /// to draw something.
    pub fn crop(&self, grey: &[u8], page_w: usize, page_h: usize) -> slint::Image {
        self.crop_with_pictures(grey, page_w, page_h, &[])
    }

    pub fn crop_with_pictures(&self, grey: &[u8], page_w: usize, page_h: usize,
        pictures: &[(usize, usize, usize, usize)]) -> slint::Image {
        let mut buffer = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(
            self.w as u32,
            self.h as u32,
        );
        {
            let bytes = buffer.make_mut_bytes();
            for y in 0..self.h {
                let sy = geom::MARGIN_TOP + y;
                for x in 0..self.w {
                    let sx = geom::MARGIN_LEFT + x;
                    let level = if sx < page_w && sy < page_h && sy * page_w + sx < grey.len() {
                        grey[sy * page_w + sx]
                    } else {
                        255
                    };
                    let level = if pictures.iter().any(|&(px, py, pw, ph)|
                        sx >= px && sx < px.saturating_add(pw) && sy >= py && sy < py.saturating_add(ph)) {
                        !level
                    } else { level };
                    let o = (y * self.w + x) * 3;
                    bytes[o] = level;
                    bytes[o + 1] = level;
                    bytes[o + 2] = level;
                }
            }
        }
        slint::Image::from_rgb8(buffer)
    }
}

/// What one tap on the page means.
///
/// The outer thirds turn and the middle one toggles the bars, which is round
/// 3's `zones.rs` with the middle third finally doing something. It is here
/// rather than in `zones.rs` because it is a decision about the chrome and
/// that file is about the page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tap {
    Back,
    Forward,
    ToggleBars,
}

pub fn tap_means(x: usize, w: usize) -> Tap {
    match crate::zones::zone(x, w) {
        crate::zones::Zone::Back => Tap::Back,
        crate::zones::Zone::Forward => Tap::Forward,
        crate::zones::Zone::Nothing => Tap::ToggleBars,
    }
}

/// The same question under the reader's own two settings (reader round 8).
///
/// `layout` is which of the four onscreen-control arrangements is chosen and
/// `taps_turn` is `Page forward and back by` (IMG_2512). With `Swiping only`
/// a tap in a page-turn zone does NOTHING - it is not a turn and it is not the
/// bars either, because the bars have a zone of their own in every layout and
/// giving them the whole page would make the setting mean something it does
/// not say.
pub fn tap_means_at(
    layout: crate::zones::Layout,
    taps_turn: bool,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) -> Option<Tap> {
    match crate::zones::zone_at(layout, x, y, w, h) {
        crate::zones::Zone::Nothing => Some(Tap::ToggleBars),
        _ if !taps_turn => None,
        crate::zones::Zone::Back => Some(Tap::Back),
        crate::zones::Zone::Forward => Some(Tap::Forward),
    }
}

/// And what a swipe across the page means, which is a page turn under both
/// settings of that row.
pub fn swipe_means(down: (usize, usize), up: (usize, usize)) -> Option<Tap> {
    match crate::zones::swipe(down, up) {
        Some(crate::zones::Zone::Back) => Some(Tap::Back),
        Some(crate::zones::Zone::Forward) => Some(Tap::Forward),
        _ => None,
    }
}

// --- one paging behaviour, everywhere (round 36) ----------------------------

/// Which paged surface a vertical swipe belongs to right now, if any.
///
/// THE TOPMOST ONE WINS, and the order below is the order these things are
/// drawn in: a swipe over a sheet must not page the dictionary panel under it.
/// A surface with one page is not paged at all, which is My Library's own rule
/// and the reason a one page list draws no bar either.
///
/// The reading page itself is NOT in this list. A swipe there is a page turn
/// and `swipe_means` has owned it since round 3; a surface that answered a
/// gesture the page already answers would turn two pages at once.
///
/// The note card is not here either, and for the opposite reason: round 12
/// gave the card its own area which reports both ends of the gesture, so the
/// card pages itself and this would be the second thing doing it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Paged {
    /// The dictionary panel's long entries.
    Dict,
    /// The Reading settings sheet's two pages.
    Settings,
    /// The details sheet's list.
    Details,
    /// The table of contents, the annotations or the search results.
    Sheet,
}

pub fn paged_by_swipe(v: &View) -> Option<Paged> {
    // A selection, a menu, a question or the note editor has taken the
    // gesture: a list paged out from under an open menu is a page turn nobody
    // asked for. The launcher's `library::pages_by_swipe` refuses on the same
    // grounds.
    if v.sync_ask.is_some() || v.ask.is_some() || v.editor.is_some() || v.note.is_some() {
        return None;
    }
    // A word lookup keeps its selection menu on screen. That menu must not
    // steal swipes from the dictionary beneath it; the Search submenu does.
    if v.dict.is_some() && v.dict_pages() > 1 && v.popup != Popup::Search {
        return Some(Paged::Dict);
    }
    if v.popup != Popup::None { return None; }
    if v.settings && v.set_pages() > 1 {
        return Some(Paged::Settings);
    }
    // The statistics sheet is one page and is deliberately absent.
    if v.details.is_some() && v.detail_pages() > 1 {
        return Some(Paged::Details);
    }
    let board_up = keyboard_visible(v);
    if v.sheet != Sheet::None && v.sheet_pages() > 1 && v.menu == Menu::None && !board_up {
        return Some(Paged::Sheet);
    }
    None
}

/// Dictionary ownership includes a one-page result and either end of a long
/// result: a page button must never turn the book underneath the panel.
pub fn page_dictionary(v: &mut View, by: i32) -> Option<bool> {
    v.dict.as_ref()?;
    if v.popup == Popup::Search || v.sync_ask.is_some() || v.ask.is_some() || v.editor.is_some() || v.note.is_some() {
        return Some(false);
    }
    let pages = v.dict_pages();
    let look = v.dict.as_mut()?;
    let want = sheets::step_page(look.page, pages, by);
    let moved = want != look.page;
    look.page = want;
    Some(moved)
}

/// A foreground sheet owns page keys even when it has one page or is at an
/// endpoint. Returning None is the only permission to turn the book itself.
pub fn page_overlay(v: &mut View, by: i32) -> Option<bool> {
    if v.sync_ask.is_some() || v.ask.is_some() || v.editor.is_some() || v.set_menu.is_some()
        || v.menu != Menu::None {
        return Some(false);
    }
    if v.note.is_some() {
        let pages=v.notecard_pages();
        let card=v.note.as_mut().unwrap();
        let page=sheets::step_page(card.page,pages,by);
        let moved=page!=card.page;
        card.page=page;
        return Some(moved);
    }
    if let Some(moved)=page_dictionary(v,by) { return Some(moved); }
    if v.popup != Popup::None || v.panel != Panel::None || v.stats {
        return Some(false);
    }
    if v.settings || v.details.is_some() || v.sheet != Sheet::None {
        return Some(page_by_swipe(v,by));
    }
    None
}

/// Turn the page a swipe asked for on whichever surface owns it.
///
/// `by` is 1 for the next page and -1 for the one before, which is
/// `zones::swipe_up_down`'s own answer: up is the next page, because that is
/// what the page under the finger does. It goes through `sheets::step_page`,
/// which is the same clamp the bar's chevrons use, so a page a swipe cannot
/// reach is a page a chevron cannot reach either.
///
/// Returns true when something actually moved.
pub fn page_by_swipe(v: &mut View, by: i32) -> bool {
    let Some(which) = paged_by_swipe(v) else { return false };
    match which {
        Paged::Dict => page_dictionary(v, by).unwrap_or(false),
        Paged::Settings => {
            // `set_pages` and not `settings::PAGES`, which was the whole count
            // until round 54 gave the sheet a page per screenful of
            // dictionaries: at the constant a swipe could not reach them.
            let want = sheets::step_page(v.set_page, v.set_pages(), by);
            let moved = want != v.set_page;
            v.set_page = want;
            if moved {
                v.set_menu = None;
            }
            moved
        }
        Paged::Details => {
            let want = sheets::step_page(v.detail_page, v.detail_pages(), by);
            let moved = want != v.detail_page;
            v.detail_page = want;
            moved
        }
        Paged::Sheet => {
            let want = sheets::step_page(v.sheet_page(), v.sheet_pages(), by);
            match v.sheet {
                Sheet::Toc => {
                    let moved = want != v.toc_page;
                    v.toc_page = want;
                    moved
                }
                Sheet::Annot => {
                    let moved = want != v.annot_page;
                    v.annot_page = want;
                    moved
                }
                Sheet::Search => {
                    let moved = want != v.search.page;
                    v.search.page = want;
                    moved
                }
                Sheet::None => false,
            }
        }
    }
}

/// Did a press land in a paging bar's own column?
///
/// A DRAG ON THE THUMB IS NOT A SWIPE, and it travels further than one: the
/// loop measures the gesture and would otherwise page the list twice, once
/// from the bar and once from the swipe, and then dispatch the release off the
/// panel so the bar never saw the finger lift at all.
///
/// The column is 100 px wide, which is the target the bar draws, centred on
/// whichever track is up. `x` is in surface coordinates.
pub fn on_paging_bar(v: &View, g: &Geom, x: usize) -> bool {
    const HALF: usize = 50;
    let cx = match paged_by_swipe(v) {
        Some(Paged::Dict) => g.w.saturating_sub(geom::DICT_SCROLL_FROM_RIGHT),
        Some(Paged::Settings) => geom::SET_SCROLL_CX,
        Some(Paged::Sheet) => g.w.saturating_sub(geom::SCROLL_FROM_RIGHT),
        // The details sheet's own pager is one chevron at the foot and not a
        // column, so nothing here can be grabbed.
        Some(Paged::Details) | None => return false,
    };
    x + HALF >= cx && x <= cx + HALF
}

/// A turn puts the bars away, which is the brief's own rule and stock's:
/// `fb-114418` is the frame after a turn from `fb-114501`.
pub fn turn_hides_bars(conf: &mut Conf) -> bool {
    let was = conf.bars;
    conf.bars = false;
    was
}

/// The two panel-owning icons, and what the three others do.
pub fn icon_named(name: &str) -> Option<Icon> {
    Icon::ALL.iter().copied().find(|i| i.as_str() == name)
}

pub fn rotate_named(name: &str) -> Option<Rotate> {
    match name {
        "auto" => Some(Rotate::Auto),
        "portrait" => Some(Rotate::Portrait),
        "landscape" => Some(Rotate::Landscape),
        _ => None,
    }
}

/// Which of the four band settings the footer's own row cycles to.
///
/// Not on the glass this round: the Reading settings page is round 5's. It is
/// here because `reader.conf` has to be able to hold every value the page will
/// offer, and because the order is stock's own menu order (`fb-120817`).
pub const VALUES: [Value; 4] =
    [Value::Pages, Value::Percent, Value::TimeRemaining, Value::Off];

/// How long a press on a bar icon has to be to count as a long one.
///
/// The launcher's own (`libra2-ui/src/input.rs`), because a reader should not have to
/// learn two: 800 ms. It is here rather than in the scene for the reason
/// `BarIcon::touched` gives - the scene owns the box and Rust owns the clock -
/// and it is a function rather than a bare constant so that the test can walk
/// it without a stopwatch.
pub const LONG_PRESS_MS: u128 = 800;

pub fn is_long_press(held_ms: u128) -> bool {
    held_ms >= LONG_PRESS_MS
}

/// Which control the panel's own callbacks name, out of the string they carry.
///
/// The name IS the key the two records take (`libra2-ui/src/typography.rs`), so
/// there is one spelling of each control in the whole round rather than one in
/// the scene and one in the file.
pub fn control_named(name: &str) -> Option<Control> {
    Control::ALL.iter().copied().find(|c| c.key() == name)
}

/// Which slider row of the Aa panel a control sits on, and which row of the
/// Advanced sheet.
pub fn panel_row(which: Control) -> Option<usize> {
    match which {
        Control::Size => Some(0),
        Control::Spacing => Some(1),
        Control::Margins => Some(2),
        _ => None,
    }
}

pub fn advanced_row(which: Control) -> Option<usize> {
    match which {
        Control::Size => Some(0),
        Control::Weight => Some(1),
        _ => None,
    }
}

/// The three cells of the segmented control, in the order the frame draws them.
pub fn justify_of(cell: i32) -> Justify {
    match cell {
        1 => Justify::Left,
        2 => Justify::Full,
        _ => Justify::Off,
    }
}

/// The two cells of the Margins sheet, in the order it draws them (round 56).
pub fn vertical_of(cell: i32) -> Vertical {
    Vertical::of_cell(cell.max(0) as usize)
}

/// The geometry the harnesses ask about by name, so a tap in `hittest.rs` and
/// a row in `preview.rs` are placed from the same table the window lays out
/// on rather than from numbers typed into a harness.
pub fn icon_at(g: &Geom, icon: Icon) -> (f32, f32) {
    (g.icon_cx(icon) as f32, geom::BAR_MID as f32)
}

// ------------------------------- Reading settings page two, board by board
//
// The BUTTON CONTROLS band is about a piece of hardware, so it is drawn about
// the hardware the board has and not at all where there is none. One
// capability decides all of it: the profile's `page_buttons`.
//
// ROUND 6 MOVED THE BAND TO THE FOOT OF PAGE TWO, on every board, so the
// paper a keyless board leaves empty is at the foot of the last page of rows
// rather than in the middle of page one. DEVIATIONS 546 carries the
// operator's reason.
#[cfg(test)]
mod page_two_button_band_tests {
    use super::*;
    use libra2_ui::platform::{DeviceProfile, KOBO_LIBRA2, REMARKABLE1, REMARKABLE2};

    #[test]
    fn publisher_pages_preserve_labels_and_disable_missing_maps() {
        let mut v = View::new(1404, 1872);
        v.conf.adobe_pages = true;
        assert!(!v.publisher_pages_available());
        assert_eq!(v.publisher_page_label(), None);
        let row = v.set_rows().into_iter().find(|r| r.key == "adobe-pages").unwrap();
        assert_eq!(row.kind, 5);
        assert_eq!(row.value, "Not supplied");
        v.page_list = vec![("bad".into(), 0), ("iii".into(), 3), ("123".into(), 8), ("A-3".into(), 12)];
        assert!(v.publisher_pages_available());
        for (page, label) in [(1, None), (3, Some("iii")), (7, Some("iii")), (8, Some("123")), (12, Some("A-3"))] {
            v.at.page = page;
            assert_eq!(v.publisher_page_label(), label);
            assert_eq!(v.shown_where().page, page);
        }
        v.conf.adobe_pages = false;
        assert_eq!(v.publisher_page_label(), None);
        v.page_list = vec![("".into(), 1), ("invalid".into(), 0)];
        assert!(!v.publisher_pages_available());
    }

    fn page_two(profile: &DeviceProfile) -> View {
        let mut v = View::new(1264, 1680);
        v.page_buttons = profile.page_buttons;
        v.set_page = 1;
        v
    }

    fn keys(v: &View) -> Vec<&'static str> {
        v.set_page_rows().iter().map(|r| r.key()).collect()
    }

    #[test]
    fn the_kobo_keeps_its_five_rows_and_its_side_key_drawing() {
        let v = page_two(&KOBO_LIBRA2);
        assert_eq!(keys(&v), ["layout", "pinch", "edge-brightness", "turn-by", "buttons"]);
        assert!(v.has_page_buttons());
        assert!(!v.bottom_page_buttons(), "the Kobo's keys are down its side");
        assert_eq!(page_buttons_code(v.page_buttons), 0);
        assert_eq!(v.set_rows().len(), 5);
        assert_eq!(v.set_rows()[4].kind, kind_code(Kind::Segment));
    }

    #[test]
    fn the_remarkable_1_keeps_its_five_rows_and_its_bottom_key_drawing() {
        let v = page_two(&REMARKABLE1);
        assert_eq!(keys(&v), ["layout", "pinch", "edge-brightness", "turn-by", "buttons"]);
        assert!(v.has_page_buttons());
        assert!(v.bottom_page_buttons(), "the reMarkable 1's keys are along its foot");
        assert_eq!(page_buttons_code(v.page_buttons), 1);
        assert_eq!(v.set_rows().len(), 5);
    }

    #[test]
    fn the_remarkable_2_has_no_band_at_all() {
        let v = page_two(&REMARKABLE2);
        // The four rows that stay, and NOT the fifth.
        assert_eq!(keys(&v), ["layout", "pinch", "edge-brightness", "turn-by"]);
        assert!(!v.has_page_buttons());
        assert!(!v.bottom_page_buttons(), "no keys, so neither drawing");
        assert_eq!(page_buttons_code(v.page_buttons), 2);
        let rows = v.set_rows();
        assert_eq!(rows.len(), 4);
        assert!(
            !rows.iter().any(|r| r.kind == kind_code(Kind::Segment)),
            "the Default / Inverted control is not on this page"
        );
        // And the last row that stays keeps its own row and its chooser.
        assert_eq!(rows[3].label.as_str(), Row::TurnBy.label());
        assert_eq!(rows[3].kind, kind_code(Kind::Chooser));
    }

    #[test]
    fn the_four_rows_that_stay_are_in_the_same_place_on_every_board() {
        // NOTHING MOVES. The band is at the FOOT of the page, so a board
        // without it draws the four rows above exactly where the Kobo does,
        // and the empty paper is under them.
        let kobo = page_two(&KOBO_LIBRA2).set_rows();
        let rm2 = page_two(&REMARKABLE2).set_rows();
        for i in 0..4 {
            assert_eq!((rm2[i].y, rm2[i].h, rm2[i].cap, rm2[i].rule),
                (kobo[i].y, kobo[i].h, kobo[i].cap, kobo[i].rule),
                "row {i} moved");
        }
    }

    #[test]
    fn page_one_is_the_same_seven_rows_on_every_board() {
        // ROUND 6: the two bands of page one are about the PAGE and not about
        // the case, so no board loses anything from it.
        for profile in [&KOBO_LIBRA2, &REMARKABLE1, &REMARKABLE2] {
            let mut v = page_two(profile);
            v.set_page = 0;
            assert_eq!(keys(&v),
                ["header", "footer", "progress", "refresh", "rotate", "adobe-pages", "dark"]);
            assert_eq!(v.set_rows().len(), 7);
        }
    }

    #[test]
    fn the_sheet_keeps_its_page_count_and_its_numbering() {
        // No renumbering: the rows pages are still two and the dictionaries
        // still begin at page three, on every board.
        for profile in [&KOBO_LIBRA2, &REMARKABLE1, &REMARKABLE2] {
            let mut v = page_two(profile);
            assert_eq!(v.set_pages(), settings::pages(0));
            assert_eq!(settings::DICT_PAGE, 2);
            assert_eq!(settings::PAGES, 2);
            v.set_page = 0;
            assert_eq!(v.set_page_rows(), &settings::PAGE_1);
        }
    }

    #[test]
    fn a_menu_on_a_keyless_board_is_hung_off_the_right_row() {
        // `set_row_index` places a chooser menu, and it has to count the rows
        // this board actually draws. Header and Footer are the two chooser
        // rows on page one and they are the first two on every board; on page
        // two the chooser is the fourth row wherever the keys are.
        let mut v = page_two(&REMARKABLE2);
        assert_eq!(v.set_row_index(Row::TurnBy), 3);
        v.set_page = 0;
        assert_eq!(v.set_row_index(Row::Header), 0);
        assert_eq!(v.set_row_index(Row::Footer), 1);
        assert_eq!(v.set_row_index(Row::Refresh), 3);
    }
}

#[cfg(test)]
mod dictionary_navigation_tests {
    use super::*;
    fn lookup(lines: usize) -> View {
        let mut v = View::new(1264, 1680);
        v.at.page = 17;
        v.popup = Popup::Selection;
        v.dict = Some(Lookup { raw_lines: None, width: 0, page: 0, answers: vec![Entry {
            dictionary: "English".into(), headword: "word".into(),
            lines: (0..lines).map(|i| Line { text: format!("sense {i}"), head: false, indent: 0 }).collect(),
        }] });
        v
    }
    #[test]
    fn selection_menu_does_not_block_dictionary_swipes() {
        let mut v = lookup(100);
        assert_eq!(paged_by_swipe(&v), Some(Paged::Dict));
        assert!(page_by_swipe(&mut v, 1));
        assert!(page_by_swipe(&mut v, -1));
        assert_eq!(v.dict.as_ref().unwrap().page, 0);
        assert_eq!(v.at.page, 17);
    }
    #[test]
    fn buttons_belong_to_dictionary_even_at_boundaries() {
        for lines in [1, 100] {
            let mut v = lookup(lines);
            assert_eq!(page_dictionary(&mut v, -1), Some(false));
            while page_dictionary(&mut v, 1) == Some(true) {}
            assert_eq!(page_dictionary(&mut v, 1), Some(false));
            assert_eq!(v.at.page, 17);
        }
        assert_eq!(page_dictionary(&mut View::new(1264, 1680), 1), None);
    }
    #[test]
    fn search_submenu_keeps_dictionary_in_place() {
        let mut v = lookup(100);
        v.popup = Popup::Search;
        assert_eq!(paged_by_swipe(&v), None);
        assert_eq!(page_dictionary(&mut v, 1), Some(false));
    }

    // --- the hole in the popup's dismiss area ------------------------------
    //
    // The bug these are the regression for: a tap on the dictionary panel's
    // up or down chevron closed the sheet and went back to the book, because
    // the selection popup is up at the same time (`look_up_selection` is
    // called from the same place that raises the menu) and its dismiss area
    // is every pixel of the surface. See `popup_keep_out`.

    #[test]
    fn the_dismiss_area_leaves_the_dictionary_panel_alone() {
        let v = lookup(100);
        assert_eq!(v.popup, Popup::Selection, "the menu is up with the panel");
        let g = v.geom();
        let keep = popup_keep_out(&g, &v);
        assert_eq!(keep, g.dict_panel(), "the hole IS the panel, to the pixel");
        // And the two controls the bench tapped are inside it. They are the
        // bottom half of the panel, split left and right, which is what
        // ui/reader.slint draws at `dict-foot-y`.
        let foot = g.dict_body().bottom();
        for (name, x) in [("up", keep.x + keep.w / 4), ("down", keep.x + keep.w * 3 / 4)] {
            let y = foot + 40;
            assert!(
                x >= keep.x && x < keep.right() && y >= keep.y && y < keep.bottom(),
                "the {name} chevron at {x},{y} is outside the hole {keep:?}"
            );
        }
    }

    #[test]
    fn a_page_with_no_dictionary_up_dismisses_everywhere() {
        // Nothing owns its own taps under the menu, so the hole is empty and
        // the dismiss area is the whole surface, exactly as it always was.
        let mut v = lookup(100);
        v.dict = None;
        let g = v.geom();
        assert_eq!(popup_keep_out(&g, &v), Rect { x: 0, y: 0, w: 0, h: 0 });
    }

    #[test]
    fn the_no_browser_notice_keeps_the_hole_because_the_panel_is_still_there() {
        // The notice the two web rows put up is raised FROM the menu with
        // the dictionary still on the glass, so it stands over the panel in
        // exactly the same way. The panel owns its controls under either
        // box; the notice is put away by a tap anywhere off the panel, which
        // is most of the page.
        let mut v = lookup(100);
        v.popup = Popup::NoBrowser(select::Web::TheWeb);
        let g = v.geom();
        assert_eq!(popup_keep_out(&g, &v), g.dict_panel());
    }

    #[test]
    fn a_page_with_no_box_up_has_no_hole_at_all() {
        // There is no dismiss area without a box, so there is nothing to cut.
        let mut v = lookup(100);
        v.popup = Popup::None;
        let g = v.geom();
        assert_eq!(popup_keep_out(&g, &v), Rect { x: 0, y: 0, w: 0, h: 0 });
    }

    #[test]
    fn wikipedia_never_shares_the_glass_with_a_hole() {
        // The invariant the doc comment rests on, pinned from this side.
        // `Item::SearchWikipedia` clears the selection and the dictionary
        // before the page opens, and app.rs gates a new selection on both
        // being absent. A reader with Wikipedia up is therefore a reader
        // with `dict: None` and `popup: None`, and the hole at the
        // DICTIONARY's rectangle - which is nowhere near where the wiki
        // sheet is drawn - is never published under it.
        let mut v = lookup(100);
        v.dict = None;
        v.mark = None;
        v.popup = Popup::None;
        let g = v.geom();
        assert_eq!(popup_keep_out(&g, &v), Rect { x: 0, y: 0, w: 0, h: 0 });
    }

    #[test]
    fn the_hole_follows_the_panel_onto_a_landscape_surface() {
        // The panel is placed off the surface's own height, so a rotated
        // reader must not leave the hole where the portrait panel was.
        let mut v = lookup(100);
        v.w = 1680;
        v.h = 1264;
        let g = v.geom();
        let keep = popup_keep_out(&g, &v);
        assert_eq!(keep, g.dict_panel());
        assert!(keep.bottom() <= 1264, "the hole is on the surface: {keep:?}");
        assert_ne!(keep, Geom::new(1264, 1680).dict_panel(), "and it moved");
    }
}

/// Keep the original senses for reflow after rotation; never elide a definition.
pub fn prepare_dictionary(win: &ReaderWindow, v: &mut View) {
    let width = v.geom().dict_panel().w;
    let Some(look) = &mut v.dict else { return };
    if look.width == width { return; }
    let originals = look.raw_lines.get_or_insert_with(|| look.answers.iter().map(|a| a.lines.clone()).collect());
    for (answer, lines) in look.answers.iter_mut().zip(originals.iter()) {
        answer.lines = lines.iter().flat_map(|line| {
            win.set_wiki_probe_italic(line.indent == 2);
            let room = width.saturating_sub(124 + if line.indent == 2 { 145 } else { 74 });
            crate::wikipedia::wrap(&line.text, room as f32, |text| {
                win.set_wiki_probe(text.into()); win.get_wiki_probe_width()
            }).into_iter().map(|text| sheets::Line { text, indent: line.indent, head: line.head }).collect::<Vec<_>>()
        }).collect();
    }
    look.width = width;
    let pages = sheets::answer_pages(&look.answers.iter().map(|a| a.lines.len()).collect::<Vec<_>>(), geom::Geom::new(v.w, v.h).dict_lines());
    look.page = look.page.min(pages.saturating_sub(1));
}

#[cfg(test)]
mod search_keyboard_tests {
    use super::*;

    #[test]
    fn submitted_search_releases_the_results_area() {
        let mut v = View::new(1404, 1872);
        v.sheet = Sheet::Search;
        v.keys = libra2_ui::keyboard::Keyboard::on_surface("Go", 1404, 1872).caps();
        assert!(keyboard_visible(&v));
        v.search.running = true;
        assert!(!keyboard_visible(&v));
        v.search.running = false;
        v.search.ran = true;
        assert!(!keyboard_visible(&v));
        v.search.ran = false;
        assert!(keyboard_visible(&v));
    }
}

#[cfg(test)]
mod page_key_ownership_tests {
    use super::*;
    #[test]
    fn settings_keys_page_the_sheet_and_consume_its_endpoints() {
        let mut v=View::new(1404,1872);
        v.at.page=10;
        v.settings=true;
        assert_eq!(page_overlay(&mut v,-1),Some(false));
        assert_eq!(page_overlay(&mut v,1),Some(true));
        assert_eq!(v.set_page,1);
        for _ in 0..20 {page_overlay(&mut v,1);}
        assert_eq!(v.set_page,v.set_pages()-1);
        assert_eq!(page_overlay(&mut v,1),Some(false));
        assert_eq!(v.at.page,10);
    }
    #[test]
    fn one_page_sheets_and_popups_never_release_keys_to_the_book() {
        let mut v=View::new(1404,1872);
        assert_eq!(page_overlay(&mut v,1),None);
        v.sheet=Sheet::Toc;
        assert_eq!(page_overlay(&mut v,1),Some(false));
        v.sheet=Sheet::None;
        v.stats=true;
        assert_eq!(page_overlay(&mut v,1),Some(false));
        v.stats=false;
        v.popup=Popup::Selection;
        assert_eq!(page_overlay(&mut v,1),Some(false));
        v.popup=Popup::None;
        assert_eq!(page_overlay(&mut v,1),None);
    }
    #[test]
    fn sync_confirmation_keeps_navigation_on_its_question() {
        let mut v=View::new(1872,1404);
        v.at.page=1;
        v.sync_ask=Some(crate::sheets::SyncAsk {
            position: "/body/p[18]".into(), heading: "Reading progress".into(), body: "Continue?".into(),
        });
        for by in [-1,1] {
            assert_eq!(page_overlay(&mut v,by),Some(false));
            assert_eq!(paged_by_swipe(&v),None);
            assert!(!page_by_swipe(&mut v,by));
            assert_eq!(v.at.page,1);
        }
    }
    #[test]
    fn orientation_choices_follow_device_capability() {
        let mut v = View::new(1404, 1872);
        v.has_gyro = false;
        v.conf.rotate = Rotate::Portrait;
        let rows = v.set_menu_rows(crate::settings::Row::Orientation);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0, "Portrait");
        assert_eq!(rows[1].0, "Landscape");
        v.has_gyro = true;
        assert_eq!(v.set_menu_rows(crate::settings::Row::Orientation).len(), 3);
    }

}

#[cfg(test)]
mod settings_band_label_tests {
    use super::*;

    /// The three words beside the drawing of the device, at geometry's rows.
    ///
    /// ROUND 6A. The BUTTON CONTROLS band moved to the foot of page two and
    /// every part of it moved with `SET_P2_BAND_Y[1]` except these: the
    /// drawing, the two-cell control and the four tap zones are `SetDevice`,
    /// `SetSegment` and `SetCell`, which `tools/hittest.sh` holds to geom
    /// through their rects, and `PREVIOUS`, `NEXT` and `CENTRE: HOME` are
    /// plain `Text` at literal rows in `ui/reader.slint`, held to nothing at
    /// all. A band moved again with these left behind would put the words on
    /// the wrong keys and no gate would say so.
    ///
    /// The `- 10.3px` in the scene is the face's own cap shim and is not
    /// geometry, so it is matched rather than computed.
    #[test]
    fn the_three_labels_beside_the_device_are_at_the_geometrys_own_rows() {
        let scene = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/reader.slint"),
        )
        .expect("ui/reader.slint");
        for (what, cap) in [
            ("PREVIOUS", geom::SET_KEY_LABEL_CAP[0]),
            ("NEXT", geom::SET_KEY_LABEL_CAP[1]),
        ] {
            let want = format!("y: {cap}px - 10.3px;");
            assert!(scene.contains(&want), "{what} is not drawn at `{want}`");
        }
        let home = format!("y: {}px; width: 360px;", geom::SET_HOME_LABEL_CAP);
        assert!(scene.contains(&home), "CENTRE: HOME is not drawn at `{home}`");
        // And the column all three share, which is the drawing's own.
        let column = format!("x: {}px + (root.surface-w - 1264px) / 2", geom::SET_KEY_LABEL_X);
        assert_eq!(scene.matches(&column).count(), 3, "the three labels share one column");
    }
}

// ---------------------------------------------------------------------------
// WHAT COUNTS AS A BARE SCENE (the fused turn)
//
// `View::bare` is what decides whether a page turn may write the page into the
// frame itself and leave the renderer the band it damaged. Getting it wrong in
// one direction costs a turn its saving; in the other it puts the page over
// the top of a sheet. So every state that draws anything over the page is
// named here, one test per state, rather than held by the one that says a
// fresh view is bare.
#[cfg(test)]
mod bare_scene_tests {
    use super::*;

    fn reading() -> View {
        let mut v = View::new(1264, 1680);
        v.conf.bars = false;
        v
    }

    #[test]
    fn a_book_with_the_bars_away_is_bare() {
        let v = reading();
        assert!(v.bare(), "a page with nothing on it but its bands is not bare");
        // And the rows it owns are the box the ENGINE was handed, which is not
        // the body box: the first ascender is FIRST_LINE_LEAD lower.
        let g = v.geom();
        assert_eq!(
            v.page_rows(),
            (g.box_head(v.conf.bands(), v.vertical()), g.box_foot(v.conf.bands(), v.vertical()))
        );
        assert!(v.page_rows().0 < g.body().y, "the fused rows start at the body's first ink");
    }

    #[test]
    fn everything_that_draws_over_the_page_takes_it_away() {
        // One per state, and each on its own view, so a test that passes
        // because a previous one was still set cannot happen.
        let states: Vec<(&str, Box<dyn Fn(&mut View)>)> = vec![
            ("the bars", Box::new(|v: &mut View| v.conf.bars = true)),
            ("dark mode", Box::new(|v: &mut View| v.conf.dark = true)),
            ("a drop panel", Box::new(|v: &mut View| v.panel = Panel::Aa)),
            ("the advanced sheet", Box::new(|v: &mut View| v.panel = Panel::Advanced)),
            ("the margins sheet", Box::new(|v: &mut View| v.panel = Panel::Margins)),
            ("a slider drag", Box::new(|v: &mut View| v.drag = Some(4))),
            ("the contents sheet", Box::new(|v: &mut View| v.sheet = Sheet::Toc)),
            ("the search sheet", Box::new(|v: &mut View| v.sheet = Sheet::Search)),
            ("a list menu", Box::new(|v: &mut View| v.menu = Menu::Sort)),
            ("a mark on the page", Box::new(|v: &mut View| {
                v.page_marks.push((0, vec![Rect { x: 0, y: 0, w: 10, h: 10 }]))
            })),
            ("a bookmark's fold", Box::new(|v: &mut View| v.bookmarked = true)),
            ("the scrub card", Box::new(|v: &mut View| v.card = Some(200))),
            ("reading settings", Box::new(|v: &mut View| v.settings = true)),
            ("the statistics sheet", Box::new(|v: &mut View| v.stats = true)),
            ("the details sheet", Box::new(|v: &mut View| v.details = Some(Tab::Synopsis))),
        ];
        for (what, set) in states {
            let mut v = reading();
            assert!(v.bare(), "{what}: the view was not bare before the state was set");
            set(&mut v);
            assert!(!v.bare(), "{what} is drawn over the page and did not take bareness away");
        }
    }

    #[test]
    fn the_window_says_what_image_it_is_holding() {
        let mut pages = Pages::new(1264, 1680);
        let rows = reading().page_rows();
        // Nothing has been published into it, so it holds nothing worth
        // fusing over and nothing is owed either.
        assert!(!pages.holds_paper_outside(rows));
        assert!(!pages.behind());
        pages.took(Some(rows));
        assert!(pages.holds_paper_outside(rows));
        assert!(!pages.holds_paper_outside((rows.0 + 1, rows.1)));
        // A fused turn leaves it a page behind, and the debt is due. What is
        // IN the image is unchanged, because a fused turn does not touch it.
        pages.left_behind();
        assert!(pages.holds_paper_outside(rows),
            "a fused turn writes the frame inside the page's rows and leaves the image alone, \
             so its margin is the paper it already was");
        assert!(pages.behind());
        // A page with a fold in the margin is a current image that no bare
        // turn may leave alone.
        pages.took(None);
        assert!(!pages.holds_paper_outside(rows));
        assert!(!pages.behind());
        // And a surface that changed shape forgets all of it.
        pages.took(Some(rows));
        pages.resize(1680, 1264);
        assert!(!pages.holds_paper_outside(rows));
    }

    #[test]
    fn one_bare_turn_after_another_may_still_be_bare() {
        // THE DEFECT THIS IS FOR. `left_behind` cleared `held` as well as
        // setting `behind`, and the gate a bare turn asks is `held`, so a
        // fused turn disqualified the one straight after it and the tablet
        // alternated: 21 fused turns of 49 on the bench of 18 September, every
        // other one paying three full passes over the surface for nothing.
        //
        // The two facts are separate. `held` is what is IN the image, which a
        // fused turn does not touch; `behind` is WHICH page it is, which a
        // fused turn moves on from. Ten turns in a row, and the gate is open
        // on every one of them while the debt stays owed.
        let mut pages = Pages::new(1264, 1680);
        let rows = reading().page_rows();
        pages.took(Some(rows));
        for turn in 1..=10 {
            assert!(pages.holds_paper_outside(rows), "turn {turn} could not fuse");
            pages.left_behind();
            assert!(pages.behind(), "turn {turn} left no debt behind it");
        }
        // And the route that is not bare pays it: one publish and the image is
        // the page again.
        pages.took(Some(rows));
        assert!(!pages.behind());
        assert!(pages.holds_paper_outside(rows));
    }
}

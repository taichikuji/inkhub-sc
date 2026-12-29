//! The Notes app's own state: which screen is up, what is on it, and what
//! every control does to it (round 41c).
//!
//! # What this is
//!
//! Three screens and three boxes. The LIST is My Library's own list register
//! (`ui/list.slint`) with one row per file under
//! `/mnt/onboard/libra2-linux/notes/`; READ is the note's Markdown drawn
//! (`libra2-notes/src/notesread.rs`, round 41c-2), which is what a row of the list opens;
//! the EDITOR is the note's own text with the reader's keyboard under it, one
//! word away in the bar. The boxes are the rename sheet, the delete
//! confirmation and the sentence a Share says, and every one of the three is a
//! thing this device already has rather than a thing this app invented.
//!
//! # Why it is under `src/notes/` and declared by the launcher
//!
//! `libra2-ui/src/browse.rs`'s reason: `libra2-launcher/src/lib.rs` declares it by path and calls
//! none of it, so the crate's ordinary `cargo test` walks the paging, the
//! menus, the screen changes and the comparison that decides whether the panel
//! is touched on any machine with no app built and no panel anywhere.
//!
//! # What it does NOT do
//!
//! It draws nothing and it names no Slint type. `libra2-notes/src/notesview.rs` publishes
//! this state at the window and `libra2-notes/src/lib.rs` turns a callback back into a
//! call on it, which is the division every screen in this tree keeps.
//!
//! IT DOES NOT HOLD THE TEXT BEING TYPED EITHER, and that is the same
//! arrangement the rename sheet has had since round 7: the focused `TextInput`
//! owns the buffer, the caret, the selection and the scrolling, the keyboard
//! dispatches keystrokes at the window, and this side holds only what is on the
//! CARD. [`App::loaded`] is that, and the difference between it and the buffer
//! is the whole of "there is something to save".

use std::path::PathBuf;

use crate::notestore::{self as store, Note};

// ---------------------------------------------------------------------------
// the page, in the coordinates every screen in this tree is written in
//
// EVERY NUMBER HERE IS `ui/theme.slint`'s OWN, written in Rust because Rust
// cannot read a .slint and both harnesses need the same numbers.
// `libra2-files/src/view.rs` and `libra2-launcher/src/library.rs` keep the launcher's the same way.
// They are the LIST's, and the list is My Library's.

pub const PAGE_W: f32 = 1264.0;
pub const PAGE_H: f32 = 1680.0;
pub const STATUS_H: f32 = 160.0;
pub const MARGIN: f32 = 64.0;
pub const EDGE: f32 = 67.0;
pub const EDGE_RIGHT: f32 = 1196.0;

/// Keep the list geometry relative to the shared app header. Compared with
/// My Library's tab strip, the header and its breathing room add 25 px.
pub const HEAD_SHIFT: f32 = 25.0;

/// The bottom of AppHeader; editor/read content starts another 24 px below.
pub const HEAD_RULE_Y: f32 = 223.0;

pub const CHIP_Y: f32 = 206.0 + HEAD_SHIFT;
pub const CHIP_H: f32 = 124.0;
pub const OVER_X: f32 = 1144.0;
pub const OVER_Y: f32 = 266.0 + HEAD_SHIFT;
pub const LIST_TOP: f32 = 319.5 + HEAD_SHIFT;
pub const LIST_ROW: f32 = 242.5;

/// Where a note row's title and its first line begin.
///
/// THE PAGE'S OWN MARGIN, 80, AND NOT MY LIBRARY'S 232 (round 41c-2). A book's
/// row sets its title at 232 because there is a PLATE at 88 in front of it and
/// the words have to clear it. A note has no plate - round 41c said so and
/// hands the row no child at all - so a note's row was setting its words in a
/// column reserved for a picture that is not there, with 165 px of paper down
/// the left of every row. The bench read that back as "listings are not
/// aligned left properly", and it was right.
///
/// 80 is this device's own left margin and not a number chosen here: it is
/// `home-margin`, and it is the column stock's own first tab label is set on
/// (`lib-tab-x`'s first entry, measured off screen_002). It sits inside the
/// Sort chip's box, which starts at `lib-edge`, and under the chip's own
/// words, which start at `lib-edge + lib-chip-pad`, so the head of the list
/// and the list agree down one edge.
pub const ROW_TEXT_X: f32 = 80.0;

/// The room kept under the last row of a page, for the notice line.
///
/// One line of the caps sans at the foot of the page, which is where My
/// Library, My Apps and the Files app all put a refusal. It is kept whether
/// or not there is a notice today, because a list whose last row moved when a
/// sentence appeared would be a list that jumps under the finger.
pub const FOOT: f32 = 60.0;

pub const CONTENT_RIGHT: f32 = 1143.0;
pub const VALUE_INSET: f32 = 20.0;
pub const DOTS_HALF: f32 = 13.0;
pub const MENU_W: f32 = 380.0;
pub const MENU_BORDER: f32 = 3.0;
pub const MENU_PAD: f32 = 6.0;
pub const MENU_ROW_H: f32 = 91.0;
pub const MENU_GAP: f32 = 28.0;

/// The rail, in My Library's own offsets from the block and from the foot.
///
/// 51 and a half, and the half is not a rounding error: the list's own top is
/// 319 and a half - the pitch is 242 and two thirds and stock rounds every
/// element at its own absolute position - and the up chevron is at 371, so the
/// gap between them is 51.5 exactly.
pub const RAIL_UP_GAP: f32 = 51.5;
pub const RAIL_TRACK_GAP: f32 = 68.0;
pub const RAIL_DOWN_FROM_FOOT: f32 = 208.0;
/// The gap between the foot of the track and the chevron under it. My
/// Library's track ends at 1418 and its down chevron is at 1472.
pub const RAIL_TRACK_TO_DOWN: f32 = 54.0;
pub const RAIL_TRACK_X: f32 = 1193.0;
pub const RAIL_X: f32 = 1187.0;

/// The rail, as `PagingBar` takes it: the centre line, the thumb's own column,
/// the track's top and height, and the two chevrons.
///
/// MY LIBRARY'S OWN OFFSETS, applied to this list's own top and to this
/// surface's own foot rather than to the portrait's. It is here rather than
/// beside the publishing it feeds for `paint.rs`'s reason: it is arithmetic,
/// and arithmetic is the half of a screen that can be wrong on the bench.
pub fn rail(sw: f32, sh: f32) -> (f32, f32, f32, f32, f32, f32) {
    let d = dx(sw);
    let up_y = LIST_TOP + RAIL_UP_GAP;
    let track_y = up_y + RAIL_TRACK_GAP;
    let down_y = sh - RAIL_DOWN_FROM_FOOT;
    let track_h = (down_y - RAIL_TRACK_TO_DOWN) - track_y;
    (RAIL_TRACK_X + d, RAIL_X + d, track_y, track_h.max(LIST_ROW), up_y, down_y)
}

/// The editor's text box: the page's own margin, under the head rule, down to
/// the top of the keyboard.
pub const BODY_X: f32 = MARGIN;
pub const BODY_TOP: f32 = HEAD_RULE_Y + 24.0;

/// The panel's two surfaces, in the coordinates an app is handed them in.
///
/// PORTRAIT FIRST because it is the one the device boots into. The
/// framebuffer reports the landscape 1680x1264 and the platform layer turns
/// it, so what an app that follows the device sees is one of these two
/// (DEVIATIONS 5942).
pub const PORTRAIT: (i32, i32) = (1264, 1680);
pub const LANDSCAPE: (i32, i32) = (1680, 1264);

/// How far the right-hand edge of this surface is from the portrait's.
///
/// Everything anchored to the right - the ellipsis, the row's own value
/// column, the rail - moves by exactly this and by nothing else, which is
/// round 41a's own arrangement for the status strip's icon cluster. It is zero
/// on the portrait, so every number above is the number it has always been.
pub fn dx(surface_w: f32) -> f32 {
    surface_w - PAGE_W
}

/// How many rows of the list a surface of this height holds.
///
/// Five on the portrait, which is My Library's own count, and three on the
/// landscape, which is what a shorter surface leaves at the same pitch. It is
/// derived rather than tabulated so that one pitch answers for both ways up.
///
/// AND EVERY ONE OF THEM IS A NOTE SINCE ROUND 41c-3. Rounds 41c and 41c-2
/// spent the first row of every page on a New note row, and the bench read
/// that screen back as "we have new note twice, the button is redundant and
/// occupies unnecessary real estate": the row and the overflow's one menu item
/// were two controls for one act. The dots stayed, because they are this
/// design language's own place for "make a new one of these" - My Library's
/// overflow carries Add books - and because a menu behind three dots costs the
/// list no row where a row cost it a note on every page. So the page count and
/// [`App::first`] use the whole row count, and every page gained a note back.
pub fn slots(surface_h: f32) -> usize {
    let room = surface_h - LIST_TOP - FOOT;
    ((room / LIST_ROW).floor().max(1.0)) as usize
}

/// How many pages `n` notes make. Never zero: an empty folder is one page with
/// words on it saying there is nothing here yet.
pub fn pages(n: usize, per: usize) -> usize {
    n.div_ceil(per.max(1)).max(1)
}

// ---------------------------------------------------------------------------
// what is up

/// Which of the app's three screens the reader is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    List,
    /// The note, rendered (round 41c-2). A list row opens THIS, and the editor
    /// is one tap away from it.
    Read,
    Editor,
}

impl Screen {
    /// The one word `ui/notes.slint` switches on.
    pub fn word(self) -> &'static str {
        match self {
            Screen::List => "list",
            Screen::Read => "read",
            Screen::Editor => "edit",
        }
    }
}

/// The two words in the editor's top bar, and which one is under the reader.
///
/// A TOGGLE AND NOT A MODE THIS APP KEEPS TO ITSELF. Both words are on the bar
/// at full ink weight, the one showing carries stock's own 6 px rule under it -
/// which is how the tab strip in My Library says "you are here" - and either
/// can be pressed. Nothing is greyed, because nothing on this device is.
pub const READ_WORD: &str = "Read";
pub const EDIT_WORD: &str = "Edit";

/// Which menu is open, and what it is about.
///
/// One value rather than three flags, which is `libra2-ui/src/browse.rs`'s own
/// rule: two menus open at once is a state nothing should be able to reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    None,
    /// A row's own, by index into the whole list.
    Row(usize),
    /// The one at the end of the chip row.
    Overflow,
    /// The sort chooser, hanging off the chip.
    Sort,
}

impl Menu {
    pub fn word(self) -> &'static str {
        match self {
            Menu::None => "",
            Menu::Row(_) => "row",
            Menu::Overflow => "over",
            Menu::Sort => "sort",
        }
    }
}

/// What a row's menu offers, in the order it is drawn.
///
/// Three rows and all three act. Delete is in the middle rather than last,
/// which is deliberate: the destructive row is not the one a thumb lands on
/// when it slips off the end of the box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAction {
    Rename,
    Delete,
    Share,
}

impl RowAction {
    pub const ALL: [RowAction; 3] = [RowAction::Rename, RowAction::Delete, RowAction::Share];

    pub fn label(self) -> &'static str {
        match self {
            RowAction::Rename => "Rename",
            RowAction::Delete => "Delete",
            RowAction::Share => "Share",
        }
    }

    pub fn of_row(i: usize) -> Option<RowAction> {
        Self::ALL.get(i).copied()
    }
}

/// What the overflow offers, and since round 41c-3 it is the ONE WAY IN.
///
/// Rounds 41c and 41c-2 had two: this row and a New note row at the top of
/// every page of the list. The bench ruled on 6 September 2026, off
/// `out/shots/20260906-125857-notes-newnote.png`: "leave the dots button,
/// remove the row." The dots are the one that stays because they are where
/// this design language already puts "make a new one of these" - My Library's
/// own overflow carries Add books - and because a menu behind three dots costs
/// the list no row.
pub const OVERFLOW_LABELS: [&str; 1] = [NEW_NOTE];

/// The words on the one row of the overflow.
pub const NEW_NOTE: &str = "New note";

/// What the sort chip says, and the one row its chooser has.
///
/// A CHIP AND NOT A RUN OF TEXT, which is My Apps' own arrangement and its
/// reason: a word set in this register that could not be pressed would be the
/// only dead control on the screen. A second order - by title, by the day it
/// was made - is a row in that chooser whenever there is a reason for one.
pub const SORT_LABEL: &str = "Modified";

/// What a Share says.
///
/// A SENTENCE AND NOT A DIALOGUE. There is nothing for this device to do that
/// a reader cannot already do better: the file is on the card, the card goes
/// into a computer, and round 28's Wi-Fi share serves the same folder over the
/// network. So the honest answer is to say where the note IS, once, on the
/// line this UI says everything else on.
pub const SHARE_LINE: &str = "On the card under notes/, and the Wi-Fi share serves that folder.";

/// The two lines an empty folder says.
pub const EMPTY_HEAD: &str = "No notes yet";
pub const EMPTY_LINE: &str =
    "Notes you write here are Markdown files on the card, under notes/. Anything you drop \
     into that folder appears here too.";

/// And what a device with no card says instead, which is a different thing.
pub const NO_CARD: &str =
    "The card is not there. Notes live on the card, and this comes back on its own the \
     moment it does.";

/// Which sheet is up, and what it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sheet {
    None,
    /// A title for the open note, with the unsaved editor buffer retained.
    Title { text: String },
    /// Rename the note at this index, with the identity it had when the list
    /// was drawn.
    Rename { row: usize, from: String, id: crate::files::FileId },
    /// Delete it, with the same identity.
    Confirm { row: usize, name: String, id: crate::files::FileId },
}

impl Sheet {
    /// The one word `ui/notes.slint` switches on.
    ///
    /// Named here rather than where it is published because it is also what
    /// decides whether a pass is a page change: raising a sheet replaces the
    /// whole surface, and two states that differ by their sheet are two pages.
    pub fn kind(&self) -> &'static str {
        match self {
            Sheet::None => "",
            Sheet::Title { .. } => "title",
            Sheet::Rename { .. } => "name",
            Sheet::Confirm { .. } => "confirm",
        }
    }
}

// ---------------------------------------------------------------------------
// what a pass owes the panel

/// Round 26b's question, asked of this app.
///
/// Ordered, so a pass that owes two things owes the larger: `max` is how the
/// loop folds them together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Frame {
    /// The glass already holds this. Publish nothing and send nothing.
    #[default]
    None,
    /// Something inside the page moved: a menu, a notice, a row, a keystroke.
    InPage,
    /// The page itself changed, and a page change is cleaned on this panel.
    Screen,
}

/// Everything about the app that reaches the glass, taken at a moment.
///
/// THE LIST IS NOT IN IT, for `libra2-ui/src/browse.rs`'s reason: a folder can hold
/// a thousand notes and copying their titles twice a pass would be the very
/// cost this type exists to remove. The list only ever changes when
/// [`App::rescan`] runs, so the count of those runs stands for it exactly.
///
/// NEITHER IS THE TEXT BEING TYPED. It lives in the window's own `TextInput`
/// and a keystroke is owed a frame by the loop directly, exactly as the Files
/// app's rename sheet is: comparing a page of prose twice a pass would be the
/// same mistake in a different place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub screen: Screen,
    pub mounted: bool,
    pub page: usize,
    pub notice: String,
    pub sheet_notice: String,
    pub menu: Menu,
    pub sheet: Sheet,
    /// Which note is open, and what its top bar says.
    pub open: Option<String>,
    pub open_title: String,
    /// Which page of the Read view is up, and how many times the text it is
    /// laid out from has changed.
    ///
    /// THE TEXT ITSELF IS NOT IN HERE, for the reason the list is not: a note
    /// is a page of prose and comparing one twice a pass is the cost this type
    /// exists to remove. Every change to it goes through
    /// [`App::set_read_text`], which counts, so the count stands for the text
    /// exactly.
    pub read_page: usize,
    pub read_rev: u64,
    /// How many times the folder has been read.
    pub scans: u64,
}

/// The frame the panel is owed for the move from one state to the other.
///
/// A PAGE CHANGE IS CLEANED, which is the launcher's own rule and the launcher
/// says so out loud when it fires: opening a note, coming back out of one, a
/// sheet raised or dismissed and the card arriving or going are all a different
/// surface on the glass, and a partial update over one of those leaves the last
/// page showing through.
pub fn frame_between(before: &Shown, after: &Shown) -> Frame {
    if before == after {
        return Frame::None;
    }
    if before.screen != after.screen
        || before.mounted != after.mounted
        || before.sheet.kind() != after.sheet.kind()
        // A PAGE OF THE READ VIEW IS A PAGE, and it is cleaned like one. What
        // replaces it is a different page of prose, usually a shorter one at
        // the foot, and a partial over that leaves the last page's own
        // descenders showing through under the new page's last line.
        || before.read_page != after.read_page
    {
        return Frame::Screen;
    }
    Frame::InPage
}

// ---------------------------------------------------------------------------
// one update in flight, and never a dropped key (round 41c-2)

/// What the loop does about the panel this pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing is owed. Sleep until something happens.
    Idle,
    /// Something is owed and the panel is still driving the last one. Wait for
    /// it, then READ THE INPUT AGAIN before drawing: that is the whole of "a
    /// press is applied even while an update is in flight".
    Wait,
    /// Send this, now, and it carries everything owed since the last one.
    Send(Frame),
}

/// The panel's queue depth, which is ONE.
///
/// THE BENCH FAULT THIS TYPE EXISTS FOR: "in a note tapping New Line lags or
/// needs tapping several times to register". A loop that draws inside the same
/// pass that read the key, and then waits on the panel before reading again,
/// spends a whole waveform per keystroke with its eyes shut; the presses that
/// arrive during the drive are still in the kernel's own buffer, and a reader
/// who taps twice because nothing happened gets both taps a second later or
/// neither.
///
/// So the loop reads input on EVERY pass and applies every press the moment it
/// arrives - a keystroke is dispatched at the window, which is where the text
/// lives, and costs nothing until something is drawn - and this type decides
/// when the drawing happens. At most one update is outstanding at the driver;
/// everything owed while it is outstanding is folded into the next one with
/// [`Frame`]'s own `max`; and nothing is ever dropped, because [`Drive::owe`]
/// only ever raises what is owed and [`Drive::step`] only clears it by sending
/// it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drive {
    owed: Frame,
    /// Is an update outstanding at the driver?
    busy: bool,
}

impl Drive {
    /// The panel is owed this, on top of whatever it was owed already.
    pub fn owe(&mut self, frame: Frame) {
        self.owed = self.owed.max(frame);
    }

    /// What is owed right now, for a caller that wants to look without acting.
    pub fn owed(&self) -> Frame {
        self.owed
    }

    /// Is an update outstanding?
    pub fn busy(&self) -> bool {
        self.busy
    }

    /// Nothing was actually driven, so nothing is outstanding.
    ///
    /// The one honest way out of `busy` that is not a completed update: a
    /// pass that owed a partial and found that no pixel of the surface
    /// differed sent no ioctl, so there is nothing to wait for.
    pub fn sent_nothing(&mut self) {
        self.busy = false;
    }

    /// What to do about the panel this pass.
    pub fn step(&mut self) -> Step {
        if self.owed == Frame::None {
            return Step::Idle;
        }
        if self.busy {
            // The caller waits for the outstanding update and comes round
            // again. What is owed is kept, so nothing is lost by waiting.
            self.busy = false;
            return Step::Wait;
        }
        let frame = std::mem::replace(&mut self.owed, Frame::None);
        self.busy = true;
        Step::Send(frame)
    }
}

// ---------------------------------------------------------------------------
// what a keystroke really damages (round 41c-2)

/// One row of the surface that changed: the row, and the columns `x0..x1`.
pub type ChangedRow = (usize, usize, usize);

/// One rectangle the panel is driven over: x, y, w, h.
pub type Band = (usize, usize, usize, usize);

/// How far apart two damaged bands have to be before they are worth two drives.
///
/// ONE LINE BOX OF THE BODY SERIF, which is the editor's own 64 px. Under
/// that, the paper between two bands is thinner than the type they are made
/// of and a second waveform costs more than the pixels it saves; over it, the
/// two are different parts of the page - the line being typed and the key
/// under the thumb are seven hundred pixels apart - and one rectangle round
/// both of them is most of the panel.
pub const BAND_GAP: usize = 64;

/// Fold the rows that changed into the rectangles the panel is driven over.
///
/// THIS IS THE 48 PER CENT, ANSWERED. Round 41c measured one keystroke at one
/// update over 48 per cent of the panel, and the honest half of that number
/// was never the key cap: it was the editor's whole text box, which Slint
/// invalidates entire whenever the text in it changes, because Slint has no
/// smaller unit than an element. What actually changed is a letter and a
/// caret. So the loop renders into a surface it keeps, compares it against
/// what it last put on the glass, and drives the rows that really differ -
/// which is this function's input.
///
/// `rows` must be in ascending row order, which is the order a scan of a
/// rendered region produces them in.
pub fn bands(rows: &[ChangedRow], gap: usize) -> Vec<Band> {
    let mut out: Vec<Band> = Vec::new();
    for &(y, x0, x1) in rows {
        if x1 <= x0 {
            continue;
        }
        match out.last_mut() {
            Some(band) if y < band.1 + band.3 + gap => {
                let left = band.0.min(x0);
                let right = (band.0 + band.2).max(x1);
                band.0 = left;
                band.2 = right - left;
                band.3 = y + 1 - band.1;
            }
            _ => out.push((x0, y, x1 - x0, 1)),
        }
    }
    out
}

// ---------------------------------------------------------------------------

/// The Notes app, and everything a finger can change about it.
pub struct App {
    /// The notes folder. Nothing outside it is ever listed or written.
    pub dir: PathBuf,
    pub private_storage: bool,
    pub notes: Vec<Note>,
    pub mounted: bool,
    pub page: usize,
    pub screen: Screen,
    pub menu: Menu,
    pub sheet: Sheet,
    /// One line saying what happened, or where a note is. Empty the rest of
    /// the time.
    pub notice: String,
    /// Why the last name was refused, shown inside the sheet with the typing
    /// still in it.
    pub sheet_notice: String,
    /// The note open in the editor: its file name, or `None` for one that has
    /// never been saved.
    pub open: Option<String>,
    /// What is on the CARD for it. The window holds what is being typed; the
    /// difference between the two is the whole of "there is something to save".
    pub loaded: String,
    /// What the editor's top bar says.
    ///
    /// It is the title AS OF THE LAST SAVE and not as of the last keystroke,
    /// which is a waveform decision: a bar that followed the first line would
    /// put the page head inside the damaged region of every keystroke, and the
    /// whole of this editor's cost argument is that a keystroke damages the
    /// band the text is in and nothing else.
    pub open_title: String,
    /// THE READ VIEW (round 41c-2): the text it is laid out from, that text
    /// laid out down this surface's column, and which page of it is up.
    ///
    /// The text is held here rather than read off the window because the
    /// window holds what is being TYPED and the Read view holds what has been
    /// SAVED, and the toggle in the bar is the one place they
    /// meet.
    pub read: String,
    pub read_doc: crate::notesread::Doc,
    /// The width the doc above was laid out for. A turn of the device is a
    /// different column, so the note is laid out again and the reader stays on
    /// the words they were on.
    pub read_col_w: f32,
    pub read_page: usize,
    pub read_rev: u64,
    /// How many times the folder has been read.
    pub scans: u64,
}

impl App {
    pub fn new(dir: PathBuf, mounted: bool) -> App {
        App {
            dir,
            private_storage: false,
            notes: Vec::new(),
            mounted,
            page: 0,
            screen: Screen::List,
            menu: Menu::None,
            sheet: Sheet::None,
            notice: String::new(),
            sheet_notice: String::new(),
            open: None,
            loaded: String::new(),
            open_title: store::UNTITLED.to_string(),
            read: String::new(),
            read_doc: crate::notesread::Doc::default(),
            read_col_w: 0.0,
            read_page: 0,
            read_rev: 0,
            scans: 0,
        }
    }

    /// What this app is showing, for the loop to compare against what it put
    /// on the glass last time.
    pub fn shown(&self) -> Shown {
        Shown {
            screen: self.screen,
            mounted: self.mounted,
            page: self.page,
            notice: self.notice.clone(),
            sheet_notice: self.sheet_notice.clone(),
            menu: self.menu,
            sheet: self.sheet.clone(),
            open: self.open.clone(),
            open_title: self.open_title.clone(),
            read_page: self.read_page,
            read_rev: self.read_rev,
            scans: self.scans,
        }
    }

    /// Re-read the folder.
    ///
    /// Loud on failure: an app that silently showed an empty list when it could
    /// not read the folder would be lying about the card.
    pub fn rescan(&mut self, mounted: bool, surface_h: f32) {
        // Counted first, so every route out of this function - including the
        // one that clears the list because the card has gone - tells the loop
        // the rows have moved.
        self.scans += 1;
        self.mounted = mounted;
        if !self.mounted {
            self.notes.clear();
            self.page = 0;
            return;
        }
        match store::list(&self.dir) {
            Ok(v) => self.notes = v,
            Err(e) => {
                say!("libra2-notes: cannot read {}: {e}", self.dir.display());
                self.notes.clear();
                self.notice = format!("Could not read the notes folder: {e}");
            }
        }
        let pages = self.pages(surface_h);
        if self.page >= pages {
            self.page = pages - 1;
        }
    }

    pub fn pages(&self, surface_h: f32) -> usize {
        pages(self.notes.len(), slots(surface_h))
    }

    /// The first note of the page showing, which is slot zero of it.
    pub fn first(&self, surface_h: f32) -> usize {
        self.page * slots(surface_h)
    }

    /// The notes on the page showing, with their indices into the whole list.
    pub fn page_notes(&self, surface_h: f32) -> Vec<(usize, &Note)> {
        let per = slots(surface_h);
        self.notes
            .iter()
            .enumerate()
            .skip(self.page * per)
            .take(per)
            .collect()
    }

    /// Open a note in the editor.
    ///
    /// A note that will not read is said out loud and the list stays up: an
    /// editor holding nothing, over a file that holds something, is how a
    /// reader's note gets written over with an empty one.
    /// A LIST ROW OPENS THE READ VIEW and not the editor (round 41c-2). A note
    /// is opened to be read far more often than to be changed, and the editor
    /// is one word away in the bar above.
    pub fn open_note(&mut self, i: usize) -> Option<String> {
        let name = self.notes.get(i)?.name.clone();
        match store::read(&self.dir, &name) {
            Ok(text) => {
                self.open_title = store::title_of(&text, &name);
                self.open = Some(name);
                self.loaded = text.clone();
                self.set_read_text(&text);
                self.read_page = 0;
                self.screen = Screen::Read;
                self.notice.clear();
                Some(text)
            }
            Err(e) => {
                say!("libra2-notes: cannot read {name}: {e}");
                self.notice = format!("That note could not be opened: {e}");
                None
            }
        }
    }

    /// Start one that has no file yet.
    ///
    /// NOTHING IS WRITTEN HERE. A note that made a file the moment it was
    /// started would leave an empty file on the card every time a reader opened
    /// the editor and thought better of it. The file appears on the first save,
    /// which is the first two second pause with something typed in it.
    pub fn start_note(&mut self) {
        self.open = None;
        self.loaded = store::empty_note();
        self.open_title = store::UNTITLED.to_string();
        self.screen = Screen::Editor;
        self.menu = Menu::None;
        self.notice.clear();
    }

    /// Save whatever is in `text`, if it is not already what is on the card.
    ///
    /// Distinguish a failed write from unchanged text or an empty new note.
    pub fn has_unsaved(&self, text: &str) -> bool {
        text != self.loaded && (self.open.is_some() || !text.trim().is_empty())
    }

    /// Returns `true` when the card was written. `false` is the common answer
    /// and it is the point: this runs on every two second pause and on every
    /// way out of the editor, and a note nobody has touched must not be
    /// rewritten - that is what keeps round 31's markers, and every other byte
    /// of a file this app did not author, exactly as they were.
    ///
    /// An UNTOUCHED, NEVER SAVED, EMPTY note writes nothing at all, so opening
    /// the editor and leaving leaves no file.
    pub fn save(&mut self, text: &str, now: i64) -> bool {
        if text == self.loaded {
            return false;
        }
        let name = match &self.open {
            Some(name) => name.clone(),
            None => {
                if text.trim().is_empty() {
                    return false;
                }
                // THE NAME IS CHOSEN ONCE, when the file is made, and never
                // again. A name derived from the first line on every save
                // would rename the file under the reader's hand as they typed
                // the title, and would silently undo the Rename they made from
                // the row's own menu.
                let taken: Vec<String> = self.notes.iter().map(|n| n.name.clone()).collect();
                store::file_name_for(text, now, &taken)
            }
        };
        match store::save(&self.dir, &name, text) {
            Ok(()) => {
                say!("libra2-notes: saved {} bytes to {name}", text.len());
                self.loaded = text.to_string();
                self.open_title = store::title_of(text, &name);
                self.open = Some(name);
                self.notice.clear();
                true
            }
            Err(why) => {
                self.notice = why;
                false
            }
        }
    }

    // -----------------------------------------------------------------------
    // the Read view (round 41c-2)

    /// Hold this text as the one the Read view draws, and lay it out again.
    ///
    /// It is the ONE way the read text changes, and it counts, which is what
    /// lets [`Shown`] stand for a page of prose with one integer.
    pub fn set_read_text(&mut self, text: &str) {
        if self.read == text {
            return;
        }
        self.read = text.to_string();
        self.read_rev += 1;
        self.read_col_w = 0.0;
    }

    /// Lay the note out for this surface, if it is not already.
    ///
    /// Called on every publish and does nothing on all but the first, which is
    /// what keeps a clock tick from re-breaking every line of a long note.
    pub fn relayout(&mut self, surface_w: f32) {
        let col = crate::notesread::col_w(surface_w);
        if (self.read_col_w - col).abs() < 0.01 {
            return;
        }
        self.read_doc = crate::notesread::lay_out(&store::reading_text(&self.read), col);
        self.read_col_w = col;
    }

    /// How many pages the note makes on this surface.
    pub fn read_pages(&self, surface_h: f32) -> usize {
        crate::notesread::page_starts(&self.read_doc, crate::notesread::page_h(surface_h)).len()
    }

    /// Turn to another page of it, held inside the note either way.
    ///
    /// `by` is `1` for the next page and `-1` for the one before, which is
    /// `press::page_swipe`'s own answer and the page keys' own, so a swipe and
    /// a key are one code path.
    pub fn read_by(&mut self, by: i32, surface_h: f32) {
        let pages = self.read_pages(surface_h);
        let want = self.read_page as i32 + by;
        self.read_page = want.clamp(0, pages.saturating_sub(1) as i32) as usize;
    }

    /// Turn a task over, in the file, from a tap on its box in Read.
    ///
    /// Returns `true` when the card was written. A line that is not a task any
    /// more - the file changed under the reader's hand - writes nothing and
    /// says nothing, which is `read::toggle`'s own refusal.
    pub fn toggle_task(&mut self, line: i32, now: i64) -> bool {
        if line < 0 {
            return false;
        }
        let Some(after) = crate::notesread::toggle(&self.read, line as usize) else {
            say!("libra2-notes: line {line} is not a task any more, so nothing was written");
            return false;
        };
        let wrote = self.save(&after, now);
        if wrote {
            self.set_read_text(&after);
        }
        wrote
    }

    /// What a row's menu row does.
    pub fn row_action(&mut self, row: usize, chosen: usize) {
        let Some(note) = self.notes.get(row).cloned() else { return };
        match RowAction::of_row(chosen) {
            Some(RowAction::Rename) => {
                self.sheet_notice.clear();
                self.sheet = Sheet::Rename { row, from: note.name.clone(), id: note.id() };
            }
            Some(RowAction::Delete) => {
                self.sheet = Sheet::Confirm { row, name: note.name.clone(), id: note.id() };
            }
            // A SENTENCE, on the line this UI says everything on. See
            // [`SHARE_LINE`].
            Some(RowAction::Share) => self.notice = if self.private_storage {
                "Turn on Connect over Wi-Fi in Settings, then open Notes in your browser to download this note."
            } else { SHARE_LINE }.to_string(),
            None => {}
        }
    }

    /// Rename the note the sheet is about. `true` means the sheet can close.
    ///
    /// A REFUSAL KEEPS THE SHEET OPEN with the typing still in it, which is the
    /// launcher's own rule: a refusal that closed the sheet would throw the
    /// name away and tell the reader to type it again.
    pub fn commit_rename(&mut self, typed: &str) -> bool {
        let taken = std::mem::replace(&mut self.sheet, Sheet::None);
        let Sheet::Rename { row, from, id } = taken else {
            self.sheet = taken;
            return true;
        };
        let to = store::with_ext(typed);
        match crate::files::rename(&self.dir, &from, &to, id) {
            Ok(()) => {
                say!("libra2-notes: renamed {from:?} to {to:?}");
                self.sheet_notice.clear();
                // The open note follows its own file, so a rename made from
                // the list while a note is open does not leave the editor
                // writing to a name that has gone.
                if self.open.as_deref() == Some(from.as_str()) {
                    self.open = Some(to);
                }
                true
            }
            Err(e @ (crate::files::RenameError::Gone | crate::files::RenameError::Changed)) => {
                // The row is not what it was. The sheet closes because there is
                // nothing left to retype it against.
                say!("libra2-notes: {from:?} was not renamed: {e:?}");
                self.notice = e.message();
                true
            }
            Err(e) => {
                say!("libra2-notes: {from:?} was not renamed: {e:?}");
                self.sheet_notice = e.message();
                self.sheet = Sheet::Rename { row, from, id };
                false
            }
        }
    }

    /// Delete the note the confirmation is about.
    pub fn commit_delete(&mut self) {
        let taken = std::mem::replace(&mut self.sheet, Sheet::None);
        let Sheet::Confirm { name, id, .. } = taken else {
            self.sheet = taken;
            return;
        };
        let path = self.dir.join(&name);
        match crate::files::delete(&path, id) {
            Ok(()) => {
                say!("libra2-notes: deleted {}", path.display());
                self.notice.clear();
                if self.open.as_deref() == Some(name.as_str()) {
                    // The note under the editor has gone. The editor is not
                    // open on it, so there is nothing to do but forget it;
                    // saving it again would put the file back.
                    self.open = None;
                    self.loaded.clear();
                }
            }
            Err(e) => {
                say!("libra2-notes: {} was not deleted: {e:?}", path.display());
                self.notice = e.message();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_save_keeps_the_old_snapshot_and_unsaved_text_is_detectable() {
        let path = std::env::temp_dir().join(format!("notes-save-refusal-{}", std::process::id()));
        // A regular file cannot contain a note, even when tests run as root.
        std::fs::write(&path, b"not a directory").unwrap();
        let mut a = App::new(path.clone(), true);
        assert!(!a.has_unsaved("  "));
        a.open = Some("kept.md".into());
        a.loaded = "Original".into();
        assert!(!a.save("Changed", 0));
        assert_eq!(a.loaded, "Original");
        assert!(a.has_unsaved("Changed"));
        assert!(a.has_unsaved(""), "clearing an existing note is an edit");
        assert!(!a.has_unsaved("Original"));
        assert!(!a.notice.is_empty());
        std::fs::remove_file(path).unwrap();
    }

    fn app() -> App {
        App::new(PathBuf::from("/mnt/onboard/libra2-linux/notes"), true)
    }

    fn note(name: &str, mtime: i64) -> Note {
        Note {
            name: name.to_string(),
            title: name.to_string(),
            line: String::new(),
            mtime,
            size: 10,
        }
    }

    #[test]
    fn the_page_holds_what_the_surface_leaves_at_my_librarys_own_pitch() {
        assert_eq!(slots(PAGE_H), 5, "the portrait is My Library's own five rows");
        assert_eq!(slots(LANDSCAPE.1 as f32), 3, "the landscape is what a shorter page leaves");
    }

    #[test]
    fn round_41c_3_gave_every_page_a_note_back() {
        // The New note row was slot zero of every page and the notes began at
        // slot one, so a page held one fewer note than it had rows. It is
        // gone, and the page holds its rows: five on the portrait where it
        // held four, three on the landscape where it held two.
        let a = {
            let mut a = app();
            a.notes = (0..12).map(|i| note(&format!("n{i}.md"), i)).collect();
            a
        };
        assert_eq!(a.page_notes(PAGE_H).len(), 5, "five notes on the portrait's five rows");
        assert_eq!(a.page_notes(PAGE_H).len(), slots(PAGE_H));
        let lh = LANDSCAPE.1 as f32;
        assert_eq!(a.page_notes(lh).len(), slots(lh));
        // And the second page starts at the row count and not one short of it.
        assert_eq!(a.first(PAGE_H), 0);
        let mut a = a;
        a.page = 1;
        assert_eq!(a.first(PAGE_H), slots(PAGE_H));
        assert_eq!(a.page_notes(PAGE_H)[0].0, 5);
    }

    #[test]
    fn an_empty_folder_is_still_one_page() {
        let per = slots(PAGE_H);
        assert_eq!(pages(0, per), 1);
        assert_eq!(pages(1, per), 1);
        assert_eq!(pages(per, per), 1);
        assert_eq!(pages(per + 1, per), 2);
        assert_eq!(pages(3 * per, per), 3);
    }

    #[test]
    fn a_page_of_notes_is_the_slice_the_screen_draws() {
        let mut a = app();
        a.notes = (0..12).map(|i| note(&format!("n{i}.md"), i)).collect();
        let per = slots(PAGE_H);
        assert_eq!(per, 5);
        let names: Vec<&str> =
            a.page_notes(PAGE_H).iter().map(|(_, n)| n.name.as_str()).collect();
        assert_eq!(names, ["n0.md", "n1.md", "n2.md", "n3.md", "n4.md"]);
        a.page = 2;
        let rows = a.page_notes(PAGE_H);
        assert_eq!(rows.len(), 2, "the last page pads with paper");
        assert_eq!(rows[0].0, 10, "and a row still knows its index into the whole list");
    }

    #[test]
    fn the_rail_is_my_librarys_own_rail_moved_down_by_the_head_shift() {
        // Every one of the five numbers is My Library's plus HEAD_SHIFT, which
        // is what makes this the same rail rather than a second one: 371, 439,
        // 979 and 1472 are `lib-rail-up-y`, `lib-rail-y`, `lib-rail-h` and
        // `lib-rail-down-y` off stock's own capture.
        let (cx, thumb_x, track_y, track_h, up_y, down_y) = rail(PAGE_W, PAGE_H);
        assert_eq!(cx, 1193.0);
        assert_eq!(thumb_x, 1187.0);
        assert_eq!(up_y, 371.0 + HEAD_SHIFT);
        assert_eq!(track_y, 439.0 + HEAD_SHIFT);
        assert_eq!(down_y, 1472.0);
        // The track ends where the chevron under it begins, less the gap, which
        // is the one thing the rail must not get wrong: a track that ran past
        // its own chevron is a thumb a finger cannot reach the end of.
        assert_eq!(track_y + track_h, down_y - RAIL_TRACK_TO_DOWN);
        assert!(track_h > 0.0);

        // And on the landscape it is the same rail against the other two
        // edges: the column moves with the right-hand edge and nothing else
        // does.
        let (lsw, lsh) = (LANDSCAPE.0 as f32, LANDSCAPE.1 as f32);
        let (lcx, lthumb, ltrack_y, ltrack_h, lup, ldown) = rail(lsw, lsh);
        assert_eq!(lcx - cx, dx(lsw));
        assert_eq!(lthumb - thumb_x, dx(lsw));
        assert_eq!(lup, up_y, "the top of the rail is the top of the list, either way up");
        assert_eq!(ltrack_y, track_y);
        assert_eq!(ldown, lsh - RAIL_DOWN_FROM_FOOT);
        assert_eq!(ltrack_y + ltrack_h, ldown - RAIL_TRACK_TO_DOWN);
        assert!(ltrack_h > 0.0 && ltrack_h < track_h, "a shorter page has a shorter track");
    }

    #[test]
    fn a_rows_menu_has_three_rows_and_the_destructive_one_is_not_the_last() {
        let labels: Vec<&str> = RowAction::ALL.iter().map(|a| a.label()).collect();
        assert_eq!(labels, ["Rename", "Delete", "Share"]);
        assert_eq!(RowAction::of_row(0), Some(RowAction::Rename));
        assert_eq!(RowAction::of_row(2), Some(RowAction::Share));
        assert_eq!(RowAction::of_row(3), None, "a row off the end chooses nothing");
    }

    #[test]
    fn the_overflow_is_the_one_way_to_a_new_note() {
        // ROUND 41c-3. One control for one act: the row went and the dots
        // stayed, so this menu is the whole of the way in and its one row
        // still says what it always said.
        assert_eq!(OVERFLOW_LABELS, [NEW_NOTE]);
        assert_eq!(NEW_NOTE, "New note");
        assert_eq!(OVERFLOW_LABELS.len(), 1);
    }

    #[test]
    fn share_is_one_sentence_and_it_fits_the_line_it_is_drawn_on() {
        // The notice line is the page's width less two margins, set in the
        // caps sans at `size-label`. Measured the way round 41b measured its
        // own message box: about 45 characters at the body serif's 40 px over
        // 904 px, which is 22 px a character, and this line is set smaller and
        // wider. Seventy is the bound and this is inside it.
        assert!(SHARE_LINE.len() <= 70, "{} characters", SHARE_LINE.len());
        assert!(SHARE_LINE.ends_with('.'), "a sentence ends in a full stop");
        assert!(SHARE_LINE.contains("notes/"));
        assert!(SHARE_LINE.contains("Wi-Fi share"));
    }

    #[test]
    fn share_says_where_the_note_is_and_changes_nothing() {
        let mut a = app();
        a.notes = vec![note("groceries.md", 1)];
        let before = a.shown();
        a.row_action(0, 2);
        assert_eq!(a.notice, SHARE_LINE);
        assert_eq!(a.sheet, Sheet::None, "a sentence is not a sheet");
        assert_eq!(frame_between(&before, &a.shown()), Frame::InPage);
    }

    #[test]
    fn every_sheet_has_a_kind_and_the_two_screens_have_a_word() {
        let id = crate::files::FileId { size: 0, mtime: 0 };
        assert_eq!(Sheet::None.kind(), "");
        assert_eq!(Sheet::Rename { row: 0, from: "a.md".into(), id }.kind(), "name");
        assert_eq!(Sheet::Confirm { row: 0, name: "a.md".into(), id }.kind(), "confirm");
        assert_eq!(Screen::List.word(), "list");
        assert_eq!(Screen::Editor.word(), "edit");
        assert_eq!(Menu::None.word(), "");
        assert_eq!(Menu::Row(3).word(), "row");
        assert_eq!(Menu::Overflow.word(), "over");
        assert_eq!(Menu::Sort.word(), "sort");
    }

    #[test]
    fn a_pass_that_changed_nothing_owes_the_panel_nothing() {
        let a = app();
        assert_eq!(frame_between(&a.shown(), &a.shown()), Frame::None);
    }

    #[test]
    fn a_menu_a_page_turn_and_a_notice_are_inside_the_page() {
        let mut a = app();
        a.notes = (0..20).map(|i| note(&format!("n{i}.md"), i)).collect();
        let before = a.shown();
        a.menu = Menu::Row(1);
        assert_eq!(frame_between(&before, &a.shown()), Frame::InPage);

        let before = a.shown();
        a.menu = Menu::None;
        assert_eq!(frame_between(&before, &a.shown()), Frame::InPage, "and closing it too");

        let before = a.shown();
        a.page = 1;
        assert_eq!(frame_between(&before, &a.shown()), Frame::InPage);

        let before = a.shown();
        a.notice = SHARE_LINE.to_string();
        assert_eq!(frame_between(&before, &a.shown()), Frame::InPage);
    }

    #[test]
    fn opening_a_note_a_sheet_and_the_card_going_are_page_changes() {
        let mut a = app();
        a.notes = vec![note("groceries.md", 1)];

        let before = a.shown();
        a.start_note();
        assert_eq!(frame_between(&before, &a.shown()), Frame::Screen, "the editor is a page");

        let before = a.shown();
        a.screen = Screen::List;
        assert_eq!(frame_between(&before, &a.shown()), Frame::Screen, "and coming back is one");

        let before = a.shown();
        a.row_action(0, 1);
        assert_eq!(a.sheet.kind(), "confirm");
        assert_eq!(frame_between(&before, &a.shown()), Frame::Screen);

        let before = a.shown();
        a.sheet = Sheet::None;
        assert_eq!(frame_between(&before, &a.shown()), Frame::Screen, "and dismissing it");

        let before = a.shown();
        a.rescan(false, PAGE_H);
        assert_eq!(frame_between(&before, &a.shown()), Frame::Screen);
        assert!(a.notes.is_empty());
        assert_eq!(a.page, 0);
    }

    #[test]
    fn the_frames_are_ordered_so_a_pass_owing_two_things_owes_the_larger() {
        assert!(Frame::Screen > Frame::InPage);
        assert!(Frame::InPage > Frame::None);
        assert_eq!(Frame::None.max(Frame::Screen), Frame::Screen);
        assert_eq!(Frame::InPage.max(Frame::None), Frame::InPage);
    }

    #[test]
    fn a_new_note_makes_no_file_until_there_is_something_in_it() {
        // Opening the editor and leaving must leave nothing on the card.
        let mut a = App::new(std::env::temp_dir().join("libra2-notes-never"), true);
        a.start_note();
        assert!(!a.save("", 0), "an empty new note writes nothing");
        assert!(!a.save("   \n\n", 0), "and neither does a note of whitespace");
        assert_eq!(a.open, None);
        assert!(!a.dir.exists(), "nothing was written, so nothing was made");
    }

    #[test]
    fn a_note_that_has_not_moved_is_not_written_again() {
        // The half of round 31's bargain that lives in this file: the save runs
        // on every two second pause and on every way out, and a note nobody
        // touched must not reach the card.
        let mut a = app();
        a.open = Some("riddle.md".to_string());
        a.loaded = "unchanged\n".to_string();
        assert!(!a.save("unchanged\n", 0), "the card was written for nothing");
    }

    #[test]
    fn a_note_row_sets_its_words_on_the_pages_own_margin_and_not_a_plates() {
        // ROUND 41c-2, ITEM 1. A note has no plate, so nothing stands between
        // the page's edge and its title. 232 is where a book's title sits,
        // and it sits there because a 124 px plate at 88 is in front of it.
        assert_eq!(ROW_TEXT_X, 80.0);
        assert!(ROW_TEXT_X > EDGE, "inside the chip's own box, which starts at the list's edge");
        assert!(ROW_TEXT_X < EDGE + 25.0, "and under the chip's own words");
    }

    #[test]
    fn a_list_row_opens_the_read_view_and_the_editor_is_one_tap_from_it() {
        assert_eq!(Screen::Read.word(), "read");
        assert_eq!(READ_WORD, "Read");
        assert_eq!(EDIT_WORD, "Edit");
        let dir = std::env::temp_dir().join(format!("libra2-notes-read-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        std::fs::write(dir.join("a.md"), b"# A note\n\n- [ ] one\n").expect("the fixture");
        let mut a = App::new(dir.clone(), true);
        a.rescan(true, PAGE_H);
        let before = a.shown();
        let text = a.open_note(0).expect("it opens");
        assert_eq!(a.screen, Screen::Read, "a row opens the note to be READ");
        assert_eq!(a.read, text);
        assert_eq!(frame_between(&before, &a.shown()), Frame::Screen);

        // And a tap on its box turns the task over in the file.
        a.relayout(PAGE_W);
        let box_line = a
            .read_doc
            .rows
            .iter()
            .flat_map(|r| r.marks.iter())
            .find(|m| m.line >= 0)
            .expect("the task's box")
            .line;
        assert!(a.toggle_task(box_line, 1), "the card was written");
        assert_eq!(std::fs::read_to_string(dir.join("a.md")).unwrap(), "# A note\n\n- [x] one\n");
        assert!(a.read.contains("[x]"), "and the page draws the tick");
        // A line that is not a task writes nothing rather than guessing.
        assert!(!a.toggle_task(0, 2));
        assert!(!a.toggle_task(-1, 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn task_toggling_keeps_the_separate_title_and_uses_document_line_numbers() {
        let dir = std::env::temp_dir().join(format!("libra2-notes-title-task-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let original = store::with_title("- [ ] one\n", "A separate title").unwrap();
        std::fs::write(dir.join("a.md"), &original).unwrap();
        let mut a = App::new(dir.clone(), true);
        a.rescan(true, PAGE_H);
        a.open_note(0).unwrap();
        a.relayout(PAGE_W);
        let line = a.read_doc.rows.iter().flat_map(|r| &r.marks)
            .find(|m| m.line >= 0).unwrap().line;
        assert!(a.toggle_task(line, 1));
        let saved = std::fs::read_to_string(dir.join("a.md")).unwrap();
        assert_eq!(saved, original.replace("[ ]", "[x]"));
        assert_eq!(store::title_of(&saved, "a.md"), "A separate title");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_page_of_the_read_view_is_a_page_and_is_cleaned() {
        let mut a = app();
        a.screen = Screen::Read;
        a.set_read_text(&(0..200).map(|i| format!("Line {i}.\n")).collect::<String>());
        a.relayout(PAGE_W);
        assert!(a.read_pages(PAGE_H) > 1);
        let before = a.shown();
        a.read_by(1, PAGE_H);
        assert_eq!(a.read_page, 1);
        assert_eq!(frame_between(&before, &a.shown()), Frame::Screen);
        // And it is held inside the note at both ends.
        a.read_by(-9, PAGE_H);
        assert_eq!(a.read_page, 0);
        a.read_by(-1, PAGE_H);
        assert_eq!(a.read_page, 0, "there is no page before the first");
        let last = a.read_pages(PAGE_H) - 1;
        a.read_by(9999, PAGE_H);
        assert_eq!(a.read_page, last, "and none after the last");
        // A turn of the device lays the note out again for the other column.
        a.relayout(LANDSCAPE.0 as f32);
        assert!((a.read_col_w - crate::notesread::col_w(LANDSCAPE.0 as f32)).abs() < 0.01);
    }

    #[test]
    fn the_text_the_read_view_draws_is_counted_rather_than_compared() {
        let mut a = app();
        let before = a.shown();
        a.set_read_text("something");
        assert_eq!(a.read_rev, 1);
        assert_ne!(before, a.shown(), "the page has to be redrawn for it");
        let after = a.shown();
        a.set_read_text("something");
        assert_eq!(a.read_rev, 1, "the same text is not a change");
        assert_eq!(frame_between(&after, &a.shown()), Frame::None);
    }

    #[test]
    fn a_press_during_a_drive_is_kept_and_one_update_carries_them_all() {
        // ROUND 41c-2, ITEM 2. Five keystrokes arriving while the panel is
        // driving cost ONE more update, not five, and not one of them is lost.
        let mut d = Drive::default();
        assert_eq!(d.step(), Step::Idle, "nothing owed is nothing done");
        d.owe(Frame::InPage);
        assert_eq!(d.step(), Step::Send(Frame::InPage));
        assert!(d.busy(), "and now the panel is driving it");
        for _ in 0..5 {
            d.owe(Frame::InPage);
        }
        assert_eq!(d.step(), Step::Wait, "one update is outstanding, so this one waits");
        assert_eq!(d.owed(), Frame::InPage, "and what the five presses owe is still owed");
        assert_eq!(d.step(), Step::Send(Frame::InPage), "one update for the five");
        assert_eq!(d.step(), Step::Idle, "and then there is nothing left to send");
        // The panel is still driving that one, so the next thing owed waits
        // for it rather than queueing behind it.
        assert!(d.busy());
        d.owe(Frame::InPage);
        assert_eq!(d.step(), Step::Wait);
        // And a pass that finds nothing on the glass differs sent no ioctl, so
        // there is nothing outstanding to wait for.
        d.owe(Frame::InPage);
        assert_eq!(d.step(), Step::Send(Frame::InPage));
        d.sent_nothing();
        assert!(!d.busy());
    }

    #[test]
    fn a_page_change_owed_during_a_drive_is_still_a_page_change() {
        // The fold is `max`, so a screen change that lands while a keystroke's
        // update is in flight is not talked down into a partial.
        let mut d = Drive::default();
        d.owe(Frame::InPage);
        assert_eq!(d.step(), Step::Send(Frame::InPage));
        d.owe(Frame::InPage);
        d.owe(Frame::Screen);
        d.owe(Frame::InPage);
        assert_eq!(d.step(), Step::Wait);
        assert_eq!(d.step(), Step::Send(Frame::Screen));
    }

    #[test]
    fn the_rows_that_changed_become_the_bands_the_panel_is_driven_over() {
        // A keystroke: one line of type changed, and a key cap 700 px below
        // it. Two bands, because the paper between them is a page.
        let mut rows: Vec<ChangedRow> = Vec::new();
        for y in 300..364 {
            rows.push((y, 500, 560));
        }
        for y in 1100..1200 {
            rows.push((y, 200, 357));
        }
        let two = bands(&rows, BAND_GAP);
        assert_eq!(two, vec![(500, 300, 60, 64), (200, 1100, 157, 100)]);
        // Neither is anywhere near the panel.
        let panel = 1264 * 1680;
        let area: usize = two.iter().map(|b| b.2 * b.3).sum();
        assert!(area * 100 / panel < 15, "{area} of {panel}");

        // Two rows a hair apart are ONE band: the paper between them is
        // thinner than the type either side of it.
        let close = [(10usize, 0usize, 100usize), (40, 50, 200)];
        assert_eq!(bands(&close, BAND_GAP), vec![(0, 10, 200, 31)]);
        // And an empty row is not a band at all.
        assert!(bands(&[(5, 20, 20)], BAND_GAP).is_empty());
        assert!(bands(&[], BAND_GAP).is_empty());
    }

    #[test]
    fn the_shown_state_carries_everything_the_two_screens_draw() {
        let mut a = app();
        let base = a.shown();

        let mut b = a.shown();
        b.open_title = "Something else".into();
        assert_ne!(base, b, "the editor's top bar is part of what is on the glass");

        a.scans += 1;
        assert_ne!(base, a.shown(), "a read is what moves the list");
    }
}

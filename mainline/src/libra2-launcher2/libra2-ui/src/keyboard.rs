//! The on-screen keyboard: its layout, its geometry and its state machine.
//!
//! This device has no keys to type on, and nothing in this stack drew a
//! keyboard. That is why My Library ships browse, open and delete but not
//! rename, and it is why a terminal would be an ornament. So the keyboard is
//! not a feature of anything; it is launcher infrastructure that several
//! things are waiting on, and it is written where the launcher can test it.
//!
//! # Why this is Rust and not .slint
//!
//! Everything else in this UI puts its geometry in ui/theme.slint, because one
//! definition is what stops two screens drifting apart. The keyboard inverts
//! that, deliberately.
//!
//! A keyboard is a GRID DERIVED FROM A TABLE. Forty six key rectangles written
//! out as .slint literals would be forty six chances for a rect and its
//! character to disagree, and no test could catch it, because a hit test
//! written against the same literals is a copy checking a copy. Here the table
//! is the only definition: the .slint draws whatever rectangles it is handed,
//! `cargo test` walks this table, and `hittest` taps the centre of every box
//! this file produces. Change a width and all three follow.
//!
//! The one number that still lives in Theme is where the RENAME SHEET sits,
//! because that is ordinary page furniture. main.rs holds an assertion that
//! the sheet finishes above [`TOP`], so the two cannot drift into each other.
//!
//! # Where the layout came from
//!
//! Stock Nickel's keyboard, measured off the reference photographs in
//! ~/Downloads/kobostockui/jpg: IMG_2533 (the Create-new-collection modal,
//! which is the same shape as our rename), IMG_2525 (store search) and
//! IMG_2497 (in-book search). All three show the identical board.
//!
//! What the photographs settle, and every one of these is copied rather than
//! invented:
//!
//!   - FIVE ROWS, TEN COLUMNS. Rows one to four are ten keys of one column.
//!     The bottom row is 1.5, 1.5, 3, 1, 1, 2, which sums to ten exactly.
//!     Measured from IMG_2533: predicted key centres land within 9 photo
//!     pixels of the ink on a hand-held shot, which is what makes the ratios
//!     trustworthy where absolute pixels are not.
//!   - The digit row is DIGITS, above q-w-e-r-t-y. Not a shifted layer.
//!   - Row three is shift, z-x-c-v-b-n-m, a full stop, backspace. Stock gives
//!     shift and backspace ONE column each, not the column and a half
//!     KOReader uses.
//!   - Row four is #&+, ÉÀÇ, the space rule, a left arrow, a right arrow, and
//!     a commit key.
//!   - NO KEY HAS A BORDER OR A BACKGROUND. Every key is a glyph on the page.
//!     The single exception is the commit key, which is a filled rectangle
//!     with reversed text, and that is the whole of Nickel's emphasis idiom.
//!   - One hairline across the full width at the top of the band, and nothing
//!     else separating the keyboard from the page above it.
//!   - The keyboard COVERS the bottom navigation, it does not sit above it.
//!     IMG_2533 has no nav bar under the board.
//!
//! What the photographs do NOT settle, said plainly rather than dressed up as
//! parity: what each of stock's shifted and symbol layers actually contains,
//! and what its modifier keys do on a second tap. Those are designed here, on
//! KOReader's model, and marked as such below.
//!
//! # This module types, it does not hold text
//!
//! A key press comes out of here as TEXT TO DISPATCH, never as an edit to a
//! buffer of ours, and that is the decision docs/osk-survey.md settles.
//!
//! The alternative - a private callback into whichever screen raised the board
//! - works exactly once, for exactly the screen it was written for. Dispatching
//! `WindowEvent::KeyPressed`/`KeyReleased` at the window instead means whatever
//! `TextInput` currently has focus receives the keystroke, and every field this
//! OS ever grows gets the keyboard for free: the rename sheet today, a terminal
//! next round, a search box and a Wi-Fi password after that. It is also the
//! pattern Slint's own `examples/virtual_keyboard` uses.
//!
//! Two things fall out of it that are worth naming, because they are work this
//! module now does not have to do and cannot get wrong:
//!
//!   - THE CARET IS NOT OURS. `TextInput` owns the cursor, the selection and
//!     the scrolling, so there is no caret arithmetic here to walk off the end
//!     of a string, and a backspace cannot cut a multi-byte character in half -
//!     which matters, because two of the six layers are nothing but accented
//!     letters.
//!   - NEITHER IS THE TEXT. Backspace, the two caret arrows and the commit key
//!     emit the corresponding `slint::platform::Key`, and the focused input
//!     does what it already knows how to do with them.
//!
//! # The terminal key strip, which is a row of this table and not a widget
//!
//! Stock's board types into text fields, so it has no Ctrl, no Tab, no Escape
//! and no vertical arrows anywhere in its six layers. DEVIATIONS 260 reported
//! that as the reason a running program on the Terminal page could not be
//! interrupted and the shell had no history or completion: `term::key_bytes`
//! mapped all four already and nothing on the glass could reach them.
//!
//! The answer is ONE EXTRA ROW, drawn directly above the five stock rows and
//! shown only while the Terminal page has focus. KOReader's terminal plugin
//! does the same thing, and it is the parity reference here because stock has
//! no terminal at all.
//!
//! It is a FLAG ON THIS TABLE rather than a second widget, and that is the
//! whole design decision. [`layout`] takes a bool; with it set the band grows
//! by one [`ROW_H`], the five stock rows move up by exactly that much, and the
//! strip's nine keys come out of the same function in the same reading order
//! as everything else. So `cargo test` walks the strip, `hittest` taps the
//! centre and the four corners of every key on it, and the .slint draws it
//! without knowing it exists. A second widget would have needed its own
//! geometry, its own hit test and its own tests, which is three more places
//! for a rect and its character to disagree.
//!
//! The strip does NOT change with the layer. Shift, #&+ and ÉÀÇ relabel the
//! board underneath it and leave these nine keys alone: a row whose Ctrl
//! became something else under a modifier would be worse than no row.
//!
//! Ctrl latches exactly the way shift does - one shot, then locked, then off -
//! and is delivered as Slint's own modifier state rather than as a byte. See
//! [`dispatch`].
//!
//! # What the strip costs the grid, said out loud
//!
//! The band is 120 px taller while the strip is up, so the terminal's grid has
//! 120 px less to live in. `term::ROWS` is derived from [`STRIP_TOP`] for that
//! reason, and it comes out four rows shorter than it was. There is no way
//! round it: the page is 1680 px tall, the board is stock's, and the grid is
//! the only thing on the page that can give.

/// How many output layers a key carries.
///
/// Six, from two independent things: a MODE, which is one of letters, symbols
/// or accents, and a SHIFT, which is on or off. KOReader's own layout format
/// is the same idea - `min_layer`/`max_layer` with shift and symbol flags
/// crossed against each other (frontend/ui/data/keyboardlayouts/en_keyboard.lua
/// declares four, and its German layout adds an umlaut flag for eight). Ours
/// is three modes rather than two flags because stock draws #&+ and ÉÀÇ as two
/// separate keys, so they cannot both be on at once.
pub const LAYERS: usize = 6;

/// Columns. Every row is exactly this wide; the assertion is in the tests.
pub const COLS: i32 = 10;

/// The panel, in the portrait coordinates the whole UI is written in.
pub const PANEL_W: i32 = 1264;
pub const PANEL_H: i32 = 1680;

/// The gap between the outermost column and the bezel.
///
/// 52, not Theme.margin's 64, and it is measured rather than chosen: ten
/// columns on stock's own pitch leave about this much at each end. It is not a
/// dead strip - see [`Cap::hx`], which grows the outer columns' touch targets
/// out over it and onto the bezel.
pub const SIDE: i32 = 52;

/// Half a column on a surface of a given width, so key widths can be integers.
///
/// The bottom row needs 1.5-column keys, and a float width would put a key
/// edge on a fraction of a pixel and leave the hit test and the paint
/// disagreeing about which side of it a finger landed.
///
/// THE HALF IS DIVIDED OUT FIRST AND THE COLUMN IS TWICE IT, which is round
/// 41c's one change to this arithmetic and it is not cosmetic. Dividing the
/// column out first and halving it loses up to a pixel per half on a surface
/// whose width is not a multiple of twenty, and every row would then be a
/// column short of the margin. On the portrait it is the same number it always
/// was: (1264 - 104) / 20 is 58, exactly, with nothing left over.
pub const fn half_w_on(w: i32) -> i32 {
    (w - 2 * SIDE) / (2 * COLS)
}

/// Half a column on the panel's own portrait.
pub const HALF_W: i32 = half_w_on(PANEL_W);

/// One column. (1264 - 2 x 52) / 10, exactly, with nothing left over.
pub const COL_W: i32 = 2 * HALF_W;

/// What a surface of this width leaves over after ten whole columns.
///
/// Zero on the portrait. On the landscape (1680 - 104) / 20 is 78 and a
/// fifth, so ten columns come to 1560 and sixteen pixels are left; they go to
/// the last column's TOUCH target, which reaches the bezel either way, so
/// there is still no point inside the band that answers to nothing.
pub const fn spare_on(w: i32) -> i32 {
    w - 2 * SIDE - 2 * COLS * half_w_on(w)
}

pub const ROWS: usize = 5;

/// A row's height, and therefore the shorter side of the smallest key.
///
/// 120, from the same measurement: stock's rows are about 4% taller than its
/// columns are wide, so its keys are marginally taller than square. Kept,
/// because it also puts the smallest key comfortably past the number below.
pub const ROW_H: i32 = 120;

/// The air above the top row and below the bottom one.
pub const PAD: i32 = 20;

/// The whole band.
pub const BAND_H: i32 = ROWS as i32 * ROW_H + 2 * PAD;

/// Where the band starts. The keyboard is anchored to the bottom of the panel
/// and covers the navigation bar, which is what stock does (IMG_2533).
pub const TOP: i32 = PANEL_H - BAND_H;

/// The band with the terminal key strip up: one more row of exactly the same
/// height, so the strip reads as part of the same board rather than as a
/// second thing sitting on top of one.
pub const STRIP_BAND_H: i32 = BAND_H + ROW_H;

/// Where the band starts with the strip up. The board is still anchored to the
/// bottom of the panel; it is the TOP that moves, by one row.
pub const STRIP_TOP: i32 = PANEL_H - STRIP_BAND_H;

/// Where the band starts, with or without the strip. One function so that the
/// UI, the tests, the hit test and `term::ROWS` all read the same number.
pub const fn top(strip: bool) -> i32 {
    if strip {
        STRIP_TOP
    } else {
        TOP
    }
}

/// The whole band, with or without the strip.
#[allow(dead_code)]
pub const fn band_h(strip: bool) -> i32 {
    if strip {
        STRIP_BAND_H
    } else {
        BAND_H
    }
}

/// Where the band starts on a surface of a given height (round 41c).
///
/// The board is anchored to the bottom of whatever surface it is on, which is
/// what stock does on the portrait (IMG_2533) and what a turned device wants
/// for the same reason: the thumb comes at the bottom bezel. [`top`] is this
/// with the panel's own portrait height, so every existing caller is
/// unchanged.
#[allow(dead_code)]
pub const fn top_on(strip: bool, h: i32) -> i32 {
    h - band_h(strip)
}

/// The smallest touch target this keyboard is allowed to produce.
///
/// Onyx publish the only vendor guidance for e-ink there is: 36dp in the
/// middle of the screen and 48dp at the edges, which at this panel's ~300 ppi
/// is 76 px and 101 px. A keyboard is almost entirely edge-adjacent - every
/// key is one row from the bottom bezel or one column from a side one - so
/// this takes the LARGER number for every key, not just for the outer ones.
///
/// The tests hold every box in this file against it, and so does
/// libra2-hittest/src/main.rs. Neither is a use the launcher binary's own dead-code
/// pass can see, hence the allow: the number is API for the harnesses, not
/// something the launcher reads at run time.
#[allow(dead_code)]
pub const EDGE_MIN: i32 = 101;

// Which glyph a key draws, for keys whose mark is not a character. The .slint
// switches on these; they are declared here because this file is what sets
// them, and a second copy of the numbering is how a backspace key comes to
// draw an arrow.
pub const GLYPH_NONE: i32 = 0;
pub const GLYPH_SHIFT: i32 = 1;
pub const GLYPH_BACKSPACE: i32 = 2;
pub const GLYPH_SPACE: i32 = 3;
pub const GLYPH_LEFT: i32 = 4;
pub const GLYPH_RIGHT: i32 = 5;
pub const GLYPH_UP: i32 = 6;
pub const GLYPH_DOWN: i32 = 7;

/// What a key does when it is pressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Types its output on the current layer.
    Char,
    Shift,
    /// #&+
    Sym,
    /// ÉÀÇ
    Accent,
    Space,
    Backspace,
    Left,
    Right,
    /// The filled key at the end of the bottom row.
    Commit,

    // --- the terminal key strip ---------------------------------------------
    //
    // Five keys that exist nowhere in stock's six layers, because stock's
    // board types into text fields. None of them changes what any other key
    // produces; each one sends the key code a shell is already listening for.
    /// The control modifier. Latches like [`Kind::Shift`] and is delivered as
    /// Slint's own modifier state - see [`dispatch`].
    Ctrl,
    Escape,
    Tab,
    Up,
    Down,
}

/// Letters, symbols or accents. The two mode keys are mutually exclusive
/// because stock draws them as two separate keys.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Letters,
    Sym,
    Accent,
}

/// A modifier's three states.
///
/// LOCK IS THE SECOND TAP, not a hold and not a double-tap timer, and the
/// reason is latency rather than taste. KOReader disables double-tap by
/// default on e-ink purely because with it on, every single tap has to wait
/// 300 ms to find out whether a second one is coming. A modifier that locks on
/// the next press of the same key needs no timer at all: the first press
/// shifts, the second locks, the third releases, and each of them is on the
/// glass as soon as it is made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Latch {
    Off,
    /// One shot: it releases itself after the next character.
    On,
    Locked,
}

// --- the layout, as data ---------------------------------------------------
//
// One row per array, one array per layer, in this order:
//
//   0 letters        1 letters shifted
//   2 symbols        3 symbols shifted
//   4 accents        5 accents shifted
//
// THE DIGIT ROW NEVER CHANGES. That is a design decision rather than a
// measurement, and it is the one place this file deliberately does something
// stock may not: on a panel where a wrong guess costs a 400 ms repaint, a
// digit that is always in the same place is worth more than ten more symbols.
// Stock shows digits there in the letters layer (IMG_2525); what it shows in
// its own symbol layer is not in any photograph we hold.

const ROW_DIGITS: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];

const R0: [[&str; 10]; LAYERS] =
    [ROW_DIGITS, ROW_DIGITS, ROW_DIGITS, ROW_DIGITS, ROW_DIGITS, ROW_DIGITS];

const R1: [[&str; 10]; LAYERS] = [
    ["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
    ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
    ["!", "\"", "£", "$", "%", "^", "&", "*", "(", ")"],
    ["€", "¥", "¢", "§", "©", "®", "°", "±", "×", "÷"],
    ["à", "á", "â", "ä", "ã", "å", "è", "é", "ê", "ë"],
    ["À", "Á", "Â", "Ä", "Ã", "Å", "È", "É", "Ê", "Ë"],
];

const R2: [[&str; 10]; LAYERS] = [
    ["a", "s", "d", "f", "g", "h", "j", "k", "l", "@"],
    ["A", "S", "D", "F", "G", "H", "J", "K", "L", "@"],
    ["+", "-", "=", "_", "/", "\\", ":", ";", "'", "\""],
    ["<", ">", "[", "]", "{", "}", "«", "»", "¬", "¦"],
    ["ì", "í", "î", "ï", "ò", "ó", "ô", "ö", "ù", "ú"],
    ["Ì", "Í", "Î", "Ï", "Ò", "Ó", "Ô", "Ö", "Ù", "Ú"],
];

/// Row three's eight character keys, between shift and backspace.
const R3: [[&str; 8]; LAYERS] = [
    ["z", "x", "c", "v", "b", "n", "m", "."],
    ["Z", "X", "C", "V", "B", "N", "M", "."],
    ["@", "#", "~", "`", "|", "?", "!", ","],
    ["½", "¼", "¾", "µ", "¶", "·", "¿", "¡"],
    ["û", "ü", "ç", "ñ", "ý", "ÿ", "ø", "æ"],
    ["Û", "Ü", "Ç", "Ñ", "Ý", "Ÿ", "Ø", "Æ"],
];

/// The four characters on the terminal key strip, left to right.
///
/// The ones a shell reaches for that the letter layer hides. A pipe and a
/// slash are in every second command line; a hyphen starts every option; a
/// tilde is where `cd` goes on its own. All four are reachable on the symbol
/// layers already - `|` and `~` on layer 2's third row, `-` and `/` on layer
/// 2's second - and that is two taps and a relabelled board each time, on a
/// panel where a relabel is a whole-band repaint.
///
/// They are ordinary [`Kind::Char`] keys whose output is the same on all six
/// layers, which is what makes the strip stand still while the board under it
/// changes.
const STRIP_CHARS: [&str; 4] = ["|", "/", "-", "~"];

/// The labels on the three word keys of the strip. Written out here for the
/// same reason [`SYM_LABEL`] is: main.rs holds them against ui/app.slint's
/// glyph declarations, and a label typed twice is a label that can differ.
pub const ESC_LABEL: &str = "Esc";
pub const TAB_LABEL: &str = "Tab";
pub const CTRL_LABEL: &str = "Ctrl";

/// The label on the symbol key. Stock's own (IMG_2533).
pub const SYM_LABEL: &str = "#&+";
/// The label on the accent key. Stock's own, and the three characters in it
/// have to be declared in ui/app.slint like any other non-ASCII the launcher
/// composes: see the test in main.rs.
pub const ACCENT_LABEL: &str = "ÉÀÇ";

/// One key, laid out.
///
/// Two rectangles, and the difference between them is the whole of this
/// keyboard's hit-target argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cap {
    pub kind: Kind,

    /// The VISUAL cell: where the glyph is centred, and exactly what the press
    /// highlight inverts. Cells tile the band evenly, so the board keeps its
    /// rhythm and an inverted key looks the same wherever it is.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,

    /// The TOUCH target, which is the visual cell grown out to the panel's
    /// edges wherever the key is against one.
    ///
    /// Onyx's guidance inverts the usual rule: a control at an edge needs to
    /// be BIGGER than one in the middle, because the hand comes at it on the
    /// slant and cannot correct against a screen that has not repainted.
    /// My Library's bin already does this - its target runs out to the bezel
    /// rather than stopping at the page margin - and every key in the outer
    /// two columns and the top and bottom rows does the same.
    ///
    /// The targets tile the band with no gaps and no overlaps, so there is no
    /// point inside the keyboard that answers to nothing. Tap slop in both
    /// KOReader and Plato is 6 to 8 mm for the same reason.
    pub hx: i32,
    pub hy: i32,
    pub hw: i32,
    pub hh: i32,

    /// What the key draws, when it draws a character or a word.
    pub label: String,
    /// What the key draws, when it draws a mark. One of the GLYPH_ constants.
    pub glyph: i32,
    /// Reversed: ink ground, paper mark. The commit key always; a modifier
    /// whose latch is not off.
    pub filled: bool,
    /// A locked modifier, which draws a bar under its glyph on top of the
    /// fill. Two marks rather than one, because "on for the next character"
    /// and "on until I say otherwise" are different enough to be worth
    /// telling apart at a glance.
    pub locked: bool,
}

impl Cap {
    /// The middle of the touch target, which is where a synthetic tap goes.
    ///
    /// For libra2-hittest/src/main.rs, which taps every key on the real board rather
    /// than at coordinates typed into the harness. The launcher itself never
    /// needs it, which is why it is allowed to look dead here.
    #[allow(dead_code)]
    pub fn hit_centre(&self) -> (f32, f32) {
        (self.hx as f32 + self.hw as f32 / 2.0, self.hy as f32 + self.hh as f32 / 2.0)
    }
}

/// What a press produced.
///
/// Two independent facts rather than one enum, because a single press can be
/// both at once: typing a character while shift is on one shot emits a capital
/// AND drops every letter on the board back to lower case.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Emit {
    /// What to dispatch at the window, as a `KeyPressed` followed by a
    /// `KeyReleased`. Empty when the key only changed the board.
    ///
    /// For an ordinary key this is the character on it. For backspace, the two
    /// arrows and the commit key it is the character `slint::platform::Key`
    /// maps that key to, which is what a focused `TextInput` is already
    /// listening for.
    pub text: String,
    /// The layer changed, or a modifier's mark did, so at least one cap
    /// carries something different now and the whole board has to be
    /// republished.
    pub relabelled: bool,
    /// Control was latched when this key was pressed, so `text` is to be
    /// dispatched with the control modifier held. See [`dispatch`], which is
    /// the only place that turns this into window events.
    pub ctrl: bool,
}

impl Emit {
    /// A key that only changed the board.
    fn layer() -> Self {
        Emit { text: String::new(), relabelled: true, ctrl: false }
    }
}

/// Dispatch what a press produced at the window.
///
/// THE ONE DEFINITION OF DELIVERY, for the same reason [`layout`] is the one
/// definition of the geometry: main.rs's loop and libra2-hittest/src/main.rs both call
/// this, so the harness cannot prove a chain the launcher does not use.
///
/// A press and a release, in that order, because that is the pair a text input
/// and a FocusScope are both written against.
///
/// CONTROL IS A KEY EVENT OF ITS OWN, wrapped round the keystroke, and that is
/// not a trick. Slint tracks the modifiers itself: a `KeyPressed` carrying
/// `Key::Control` sets its internal control flag, every event after it reports
/// `modifiers.control`, and the matching `KeyReleased` clears it again. So the
/// terminal's FocusScope reads `event.modifiers.control` from Slint rather
/// than from anything of ours, `term::key_bytes` takes it as an argument, and
/// the day a USB keyboard is plugged in the same path serves it unchanged.
/// This is what DEVIATIONS 260 said was already there and waiting.
pub fn dispatch(window: &slint::Window, emit: &Emit) {
    use slint::platform::{Key, WindowEvent};

    if emit.text.is_empty() {
        return;
    }
    let modifier: slint::SharedString = char::from(Key::Control).to_string().into();
    if emit.ctrl {
        window.dispatch_event(WindowEvent::KeyPressed { text: modifier.clone() });
    }
    let text: slint::SharedString = emit.text.as_str().into();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
    if emit.ctrl {
        window.dispatch_event(WindowEvent::KeyReleased { text: modifier });
    }
}

/// Which layer the board is on, and what its commit key says.
///
/// There is no text in here and no caret. See the header: the focused
/// `TextInput` owns both.
#[derive(Clone, Debug)]
pub struct Keyboard {
    mode: Mode,
    mode_latch: Latch,
    shift: Latch,
    ctrl: Latch,
    /// The terminal key strip is up, which makes the band one row taller and
    /// puts nine more keys at the front of the layout.
    strip: bool,
    /// The surface this board is laid out on (round 41c). The panel's own
    /// portrait unless a caller says otherwise, so every screen that existed
    /// before that round draws the board it always drew.
    w: i32,
    h: i32,
    commit: String,
}

impl Keyboard {
    /// A keyboard with nothing typed into it. `commit` is the word on the
    /// filled key: "Go" is stock's, and a caller with a better word for what
    /// the key does should say so.
    pub fn new(commit: &str) -> Self {
        Keyboard {
            mode: Mode::Letters,
            mode_latch: Latch::Off,
            shift: Latch::Off,
            ctrl: Latch::Off,
            strip: false,
            w: PANEL_W,
            h: PANEL_H,
            commit: commit.to_string(),
        }
    }

    /// The same board on a surface of any shape (round 41c).
    ///
    /// One caller: the Notes app, which follows all four ways up the way the
    /// Calculator does. Nothing about the board changes but the arithmetic
    /// underneath it - the same five rows, the same six layers, the same
    /// latches - because [`layout_on`] derives every rectangle from the
    /// surface it is handed.
    #[allow(dead_code)]
    pub fn on_surface(commit: &str, w: i32, h: i32) -> Self {
        Keyboard { w, h, ..Self::new(commit) }
    }

    /// Follow the device round, keeping the layer and the latches.
    ///
    /// A reader who turns the device halfway through a word has turned the
    /// device, not pressed shift.
    #[allow(dead_code)]
    pub fn resize(&mut self, w: i32, h: i32) {
        self.w = w;
        self.h = h;
    }

    /// The same board with the terminal key strip above it.
    ///
    /// The Terminal page is the only caller, and it makes one of these when
    /// the page opens rather than toggling a flag on the board it already has,
    /// because the commit key's word changes at the same moment and both are
    /// baked into the caps.
    pub fn with_strip(commit: &str) -> Self {
        Keyboard { strip: true, ..Self::new(commit) }
    }

    /// The state of the three modifiers, for the tests and the hit test. The
    /// launcher does not need them: what a modifier did is already in the
    /// caps it produced.
    #[allow(dead_code)]
    pub fn shift(&self) -> Latch {
        self.shift
    }

    #[allow(dead_code)]
    pub fn ctrl(&self) -> Latch {
        self.ctrl
    }

    #[allow(dead_code)]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Whether the terminal key strip is up.
    #[allow(dead_code)]
    pub fn strip(&self) -> bool {
        self.strip
    }

    /// Where this board's band starts, which is what the UI has to be told so
    /// that the paper, the hairline and the swallowing area move with the
    /// keys. Published by the same call that publishes the caps.
    pub fn top(&self) -> i32 {
        top_on(self.strip, self.h)
    }

    /// Which of the six output arrays is live.
    pub fn layer(&self) -> usize {
        let base = match self.mode {
            Mode::Letters => 0,
            Mode::Sym => 2,
            Mode::Accent => 4,
        };
        base + usize::from(self.shift != Latch::Off)
    }

    /// A modifier's next state. Off, then one shot, then locked, then off.
    fn advance(latch: Latch) -> Latch {
        match latch {
            Latch::Off => Latch::On,
            Latch::On => Latch::Locked,
            Latch::Locked => Latch::Off,
        }
    }

    /// Spend a one-shot modifier, which is what makes shift behave the way a
    /// person expects: one capital, then back to lower case. A LOCKED
    /// modifier is untouched, which is the whole point of locking it.
    fn spend(&mut self) -> bool {
        let mut changed = false;
        if self.shift == Latch::On {
            self.shift = Latch::Off;
            changed = true;
        }
        if self.mode_latch == Latch::On {
            self.mode = Mode::Letters;
            self.mode_latch = Latch::Off;
            changed = true;
        }
        changed
    }

    /// Whether control is held for the keystroke being made, and whether
    /// taking it changed the board.
    ///
    /// Separate from [`Self::spend`] because it is spent by MORE keys. Shift
    /// and the mode keys are spent only by a key that types a character, which
    /// is what they did before this row existed and what a person expects of
    /// them. Ctrl latches "for one keystroke", and a keystroke is any of them:
    /// Ctrl then Tab, Ctrl then an arrow and Ctrl then Enter are all real
    /// things to want, and a Ctrl that survived one of them would still be on
    /// for the letter after it.
    fn take_ctrl(&mut self) -> (bool, bool) {
        let held = self.ctrl != Latch::Off;
        let spent = self.ctrl == Latch::On;
        if spent {
            self.ctrl = Latch::Off;
        }
        (held, spent)
    }

    /// A key that types a character on the current layer.
    fn typed(&mut self, text: String) -> Emit {
        let (ctrl, spent) = self.take_ctrl();
        let relabelled = self.spend();
        Emit { text, relabelled: relabelled || spent, ctrl }
    }

    /// A key that sends a key code rather than a character. The focused input
    /// or FocusScope does what it already knows how to do with it, which is
    /// the whole delivery decision at the top of this file.
    fn sent(&mut self, k: slint::platform::Key) -> Emit {
        let (ctrl, spent) = self.take_ctrl();
        Emit { text: char::from(k).to_string(), relabelled: spent, ctrl }
    }

    /// Press the key at `index` in [`Self::caps`].
    ///
    /// Out of range is a no-op rather than a panic. The index comes from a
    /// TouchArea in a model the UI rebuilt on the last layer change, and this
    /// binary is built with panic = "abort": a stale index must not be able to
    /// take the launcher down.
    pub fn press(&mut self, index: usize) -> Emit {
        use slint::platform::Key;

        let defs = layout_on(self.strip, self.w, self.h);
        let Some(def) = defs.get(index) else {
            say!(
                "libra2-launcher2: keyboard: key {index} is not on the board, which has {}",
                defs.len()
            );
            return Emit::default();
        };

        match def.kind {
            Kind::Char => self.typed(def.out[self.layer()].to_string()),
            Kind::Space => self.typed(" ".to_string()),

            // The modifiers. None of them types anything; each one advances
            // its own latch and relabels the board.
            Kind::Shift => {
                self.shift = Self::advance(self.shift);
                Emit::layer()
            }
            Kind::Ctrl => {
                self.ctrl = Self::advance(self.ctrl);
                Emit::layer()
            }
            Kind::Sym => {
                self.toggle_mode(Mode::Sym);
                Emit::layer()
            }
            Kind::Accent => {
                self.toggle_mode(Mode::Accent);
                Emit::layer()
            }

            // The keys that move, remove, finish or interrupt rather than
            // type. Every one of them is handed straight to whatever has
            // focus as the key it really is, so the caret arithmetic, the
            // UTF-8 boundaries, the "enter means accepted" contract and the
            // shell's own idea of what an escape sequence means are all
            // theirs, and none of them is reimplemented here.
            Kind::Backspace => self.sent(Key::Backspace),
            Kind::Left => self.sent(Key::LeftArrow),
            Kind::Right => self.sent(Key::RightArrow),
            Kind::Up => self.sent(Key::UpArrow),
            Kind::Down => self.sent(Key::DownArrow),
            Kind::Escape => self.sent(Key::Escape),
            Kind::Tab => self.sent(Key::Tab),
            Kind::Commit => self.sent(Key::Return),
        }
    }

    fn toggle_mode(&mut self, want: Mode) {
        if self.mode == want {
            match Self::advance(self.mode_latch) {
                Latch::Off => {
                    self.mode = Mode::Letters;
                    self.mode_latch = Latch::Off;
                }
                next => self.mode_latch = next,
            }
        } else {
            self.mode = want;
            self.mode_latch = Latch::On;
        }
    }

    fn latch_of(&self, kind: Kind) -> Latch {
        match kind {
            Kind::Shift => self.shift,
            Kind::Ctrl => self.ctrl,
            Kind::Sym if self.mode == Mode::Sym => self.mode_latch,
            Kind::Accent if self.mode == Mode::Accent => self.mode_latch,
            _ => Latch::Off,
        }
    }

    /// Every key, laid out and labelled for the layer this keyboard is on.
    ///
    /// This is what the UI draws and what the hit test taps. It is rebuilt on
    /// a layer change and NOT on an ordinary keystroke: a press highlight is
    /// one key's worth of damage, and republishing the model would dirty the
    /// whole band and cost a full-height repaint for one character.
    pub fn caps(&self) -> Vec<Cap> {
        let layer = self.layer();
        layout_on(self.strip, self.w, self.h)
            .into_iter()
            .map(|d| {
                let latch = self.latch_of(d.kind);
                Cap {
                    kind: d.kind,
                    x: d.x,
                    y: d.y,
                    w: d.w,
                    h: d.h,
                    hx: d.hx,
                    hy: d.hy,
                    hw: d.hw,
                    hh: d.hh,
                    label: match d.kind {
                        Kind::Char => d.out[layer].to_string(),
                        Kind::Sym => SYM_LABEL.to_string(),
                        Kind::Accent => ACCENT_LABEL.to_string(),
                        Kind::Escape => ESC_LABEL.to_string(),
                        Kind::Tab => TAB_LABEL.to_string(),
                        Kind::Ctrl => CTRL_LABEL.to_string(),
                        Kind::Commit => self.commit.clone(),
                        _ => String::new(),
                    },
                    glyph: d.glyph,
                    filled: d.kind == Kind::Commit || latch != Latch::Off,
                    locked: latch == Latch::Locked,
                }
            })
            .collect()
    }
}

/// A key before it knows which layer is showing.
#[derive(Clone, Debug)]
pub struct KeyDef {
    pub kind: Kind,
    pub out: [&'static str; LAYERS],
    pub glyph: i32,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub hx: i32,
    pub hy: i32,
    pub hw: i32,
    pub hh: i32,
}

/// The board, in reading order: row 0 left to right, then row 1, and so on.
///
/// THE ONE DEFINITION. The UI draws these rectangles, `cargo test` walks them
/// and `hittest` taps their centres, so there is no second copy of the
/// geometry anywhere for a rect and a character to disagree across.
///
/// `strip` puts the terminal key strip at the front, which is one more row at
/// the top of the band and therefore a band that starts one row higher. Every
/// stock key keeps its size, its shape and its order; only its `y` moves, and
/// it moves by exactly [`ROW_H`].
pub fn layout(strip: bool) -> Vec<KeyDef> {
    layout_on(strip, PANEL_W, PANEL_H)
}

/// The same board, on a surface of any shape (round 41c).
///
/// [`layout`] is this with the panel's own portrait, so nothing that existed
/// before this function moved by a pixel. The Notes app is the one caller that
/// passes anything else: it follows all four ways up, exactly as the
/// Calculator does, and an app that followed the device round while its
/// keyboard stayed portrait would be an app with its board off the glass.
///
/// EVERY RECTANGLE IS STILL DERIVED, not tabulated. The column is
/// [`half_w_on`] doubled, the band is anchored to the foot of the surface by
/// [`top_on`], and what a width leaves over after ten whole columns goes to
/// the last column's touch target ([`spare_on`]), so the targets tile the band
/// with no gap and no overlap on either surface. The tests below walk both.
pub fn layout_on(strip: bool, w: i32, h: i32) -> Vec<KeyDef> {
    let band = Band {
        top: top_on(strip, h),
        rows: if strip { ROWS + 1 } else { ROWS },
        half: half_w_on(w),
        spare: spare_on(w),
    };
    let mut out = Vec::with_capacity(if strip { 55 } else { 46 });

    // The terminal key strip: nine keys across the same ten columns.
    //
    // Esc, Tab, Ctrl, the two vertical arrows, then the four characters in
    // STRIP_CHARS. That is the brief's order and it is a reading order rather
    // than a frequency one: the three word keys together on the left, the two
    // arrows in the middle where a thumb finds them without looking, and the
    // punctuation as a group on the right.
    //
    // Eight single columns and one double, and the double is CTRL. It is the
    // key the row exists for, it is the only one here that latches, and it
    // carries a four-letter word plus a fill plus the lock bar. Nine keys into
    // ten columns has to put the spare column somewhere, and this is the key
    // that has a use for it.
    if strip {
        let mut halves = 0;
        for (kind, glyph, text, w) in [
            (Kind::Escape, GLYPH_NONE, "", 2),
            (Kind::Tab, GLYPH_NONE, "", 2),
            (Kind::Ctrl, GLYPH_NONE, "", 4),
            (Kind::Up, GLYPH_UP, "", 2),
            (Kind::Down, GLYPH_DOWN, "", 2),
            (Kind::Char, GLYPH_NONE, STRIP_CHARS[0], 2),
            (Kind::Char, GLYPH_NONE, STRIP_CHARS[1], 2),
            (Kind::Char, GLYPH_NONE, STRIP_CHARS[2], 2),
            (Kind::Char, GLYPH_NONE, STRIP_CHARS[3], 2),
        ] {
            // The same output on all six layers, so the strip stands still
            // while shift and the two mode keys relabel the board under it.
            out.push(band.place(kind, [text; LAYERS], glyph, 0, halves, w));
            halves += w;
        }
    }

    // Where the stock board starts: on the band's own first row, or on the one
    // under the strip.
    let base = usize::from(strip);

    // Rows nought to two: ten character keys each.
    for (row, table) in [&R0, &R1, &R2].into_iter().enumerate() {
        let mut halves = 0;
        for col in 0..10usize {
            let mut o = [""; LAYERS];
            for (l, layer) in table.iter().enumerate() {
                o[l] = layer[col];
            }
            out.push(band.place(Kind::Char, o, GLYPH_NONE, base + row, halves, 2));
            halves += 2;
        }
    }

    // Row three: shift, eight characters, backspace. One column each, which is
    // stock's arrangement and not KOReader's column and a half.
    let mut halves = 0;
    out.push(band.place(Kind::Shift, [""; LAYERS], GLYPH_SHIFT, base + 3, halves, 2));
    halves += 2;
    for col in 0..8usize {
        let mut o = [""; LAYERS];
        for (l, layer) in R3.iter().enumerate() {
            o[l] = layer[col];
        }
        out.push(band.place(Kind::Char, o, GLYPH_NONE, base + 3, halves, 2));
        halves += 2;
    }
    out.push(band.place(Kind::Backspace, [""; LAYERS], GLYPH_BACKSPACE, base + 3, halves, 2));

    // Row four: 1.5, 1.5, 3, 1, 1, 2. Twenty halves, which is ten columns.
    let mut halves = 0;
    for (kind, glyph, w) in [
        (Kind::Sym, GLYPH_NONE, 3),
        (Kind::Accent, GLYPH_NONE, 3),
        (Kind::Space, GLYPH_SPACE, 6),
        (Kind::Left, GLYPH_LEFT, 2),
        (Kind::Right, GLYPH_RIGHT, 2),
        (Kind::Commit, GLYPH_NONE, 4),
    ] {
        out.push(band.place(kind, [""; LAYERS], glyph, base + 4, halves, w));
        halves += w;
    }

    out
}

/// The band a key is being placed in: where it starts and how many rows it
/// holds. Both change when the terminal key strip is up, and every rectangle
/// on the board is derived from them, so they travel together.
#[derive(Clone, Copy)]
struct Band {
    top: i32,
    rows: usize,
    /// Half a column on the surface this band is being laid out on.
    half: i32,
    /// What that surface leaves over after ten whole columns. It goes to the
    /// last column's touch target and nowhere else.
    spare: i32,
}

impl Band {
    /// Turn a row, an offset in half-columns and a width in half-columns into
    /// the two rectangles.
    fn place(
        self,
        kind: Kind,
        out: [&'static str; LAYERS],
        glyph: i32,
        row: usize,
        halves: i32,
        w_half: i32,
    ) -> KeyDef {
        let x = SIDE + halves * self.half;
        let y = self.top + PAD + row as i32 * ROW_H;
        let w = w_half * self.half;

        // Grow the target onto the bezel wherever the key is against one, and
        // nowhere else. The band's own top edge is the limit going up: the
        // page above the keyboard belongs to whatever raised it.
        let first = halves == 0;
        let last = halves + w_half == 2 * COLS;
        let hx = if first { 0 } else { x };
        let hw = if first { w + SIDE } else { w } + if last { SIDE + self.spare } else { 0 };
        let hy = if row == 0 { self.top } else { y };
        let hh = ROW_H
            + if row == 0 { PAD } else { 0 }
            + if row == self.rows - 1 { PAD } else { 0 };

        KeyDef { kind, out, glyph, x, y, w, h: ROW_H, hx, hy, hw, hh }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index_of(strip: bool, kind: Kind) -> usize {
        layout(strip).iter().position(|d| d.kind == kind).expect("that key is on the board")
    }

    /// The index of the character key whose output on `layer` is `s`.
    fn key_for(strip: bool, layer: usize, s: &str) -> usize {
        layout(strip)
            .iter()
            .position(|d| d.kind == Kind::Char && d.out[layer] == s)
            .unwrap_or_else(|| panic!("no key produces {s:?} on layer {layer}"))
    }

    #[test]
    fn every_row_is_exactly_ten_columns_wide() {
        // The property the whole layout rests on: a row that summed to 9.5 or
        // 10.5 would leave the board either short of the margin or over it,
        // and every key after the mistake would be in the wrong place.
        //
        // BOTH BOARDS, because the strip is a row of this table like any
        // other and its nine keys have to sum to ten columns too.
        for strip in [false, true] {
            let mut per_row = [0i32; ROWS + 1];
            for d in layout(strip) {
                let row = (d.y - top(strip) - PAD) / ROW_H;
                per_row[row as usize] += d.w;
            }
            let rows = if strip { ROWS + 1 } else { ROWS };
            for (i, total) in per_row.iter().take(rows).enumerate() {
                assert_eq!(
                    *total,
                    COLS * COL_W,
                    "with strip {strip}, row {i} is {total} px wide, and ten columns is {}",
                    COLS * COL_W
                );
            }
        }
    }

    #[test]
    fn the_board_is_forty_six_keys_and_thirty_eight_of_them_type() {
        // Ten, ten, ten in the first three rows; ten in row three, of which
        // eight type and two are shift and backspace; and six in row four, of
        // which one types a space. Forty six keys, thirty eight characters.
        //
        // A plain count, and it earns its place: the row loops below build
        // this list, so a row that silently lost or gained a key would move
        // every key after it and change nothing else a test can see.
        let l = layout(false);
        assert_eq!(l.len(), 46);
        assert_eq!(l.iter().filter(|d| d.kind == Kind::Char).count(), 38);
        assert_eq!(l.iter().filter(|d| d.kind == Kind::Space).count(), 1);
    }

    #[test]
    fn every_key_clears_onyx_s_edge_minimum() {
        // 101 px, the 48dp figure, applied to every key rather than only to
        // the outer ones: a keyboard is edge-adjacent almost everywhere. The
        // smallest key on the board is an interior single column.
        for strip in [false, true] {
            for d in layout(strip) {
                assert!(
                    d.hw >= EDGE_MIN && d.hh >= EDGE_MIN,
                    "with strip {strip}, a {}x{} target at {},{} is under the \
                     {EDGE_MIN} px edge minimum",
                    d.hw,
                    d.hh,
                    d.hx,
                    d.hy
                );
            }
        }
    }

    #[test]
    fn the_targets_tile_the_band_with_no_gaps_and_no_overlaps() {
        // Two faults in one assertion. An overlap means one tap reaches two
        // keys and the winner is whichever the UI happened to declare last. A
        // gap means a tap inside the keyboard does nothing at all, which on a
        // panel that repaints in 400 ms reads as a device that has hung.
        //
        // Sampled on a 4 px lattice rather than per pixel: 1264 x 640 is
        // 809k points and this has to stay a unit test.
        for strip in [false, true] {
            let l = layout(strip);
            let mut y = top(strip);
            while y < PANEL_H {
                let mut x = 0;
                while x < PANEL_W {
                    let hits = l
                        .iter()
                        .filter(|d| {
                            x >= d.hx && x < d.hx + d.hw && y >= d.hy && y < d.hy + d.hh
                        })
                        .count();
                    assert_eq!(
                        hits, 1,
                        "with strip {strip}, the point {x},{y} in the band is answered \
                         by {hits} keys"
                    );
                    x += 4;
                }
                y += 4;
            }
        }
    }

    #[test]
    fn the_band_is_anchored_to_the_bottom_of_the_panel() {
        // It covers the navigation bar rather than sitting above it, which is
        // what stock does (IMG_2533 has no nav bar under the board).
        assert_eq!(TOP + BAND_H, PANEL_H);
        assert_eq!(BAND_H, 640);
        assert_eq!(TOP, 1040);
        // And the nav bar, at 1553, really is underneath it.
        assert!(TOP < 1553, "the keyboard must cover the navigation bar");

        // The strip grows the band upwards by exactly one row and leaves the
        // bottom where it is, which is the whole of the geometry change.
        assert_eq!(STRIP_TOP + STRIP_BAND_H, PANEL_H);
        assert_eq!(STRIP_BAND_H - BAND_H, ROW_H);
        assert_eq!(STRIP_TOP, 920);
        assert_eq!(top(false), TOP);
        assert_eq!(top(true), STRIP_TOP);
        assert_eq!(band_h(false), BAND_H);
        assert_eq!(band_h(true), STRIP_BAND_H);
    }

    #[test]
    fn every_key_produces_its_declared_character_on_every_layer() {
        // Drives the real table rather than a copy of it: for each layer, and
        // for each character key on that layer, press the key and check what
        // it asks the window to dispatch. Locked modifiers, so nothing
        // releases itself half way through the sweep.
        //
        // BOTH BOARDS. On the strip board this is also what says the strip's
        // four characters do not move with the layer: they are declared the
        // same on all six, so the sweep presses each of them six times and
        // gets the same character out every time.
        for strip in [false, true] {
            for layer in 0..LAYERS {
                for (i, d) in layout(strip).iter().enumerate() {
                    if d.kind != Kind::Char {
                        continue;
                    }
                    let mut kb =
                        if strip { Keyboard::with_strip("Go") } else { Keyboard::new("Go") };
                    kb.mode = match layer / 2 {
                        0 => Mode::Letters,
                        1 => Mode::Sym,
                        _ => Mode::Accent,
                    };
                    kb.mode_latch =
                        if kb.mode == Mode::Letters { Latch::Off } else { Latch::Locked };
                    kb.shift = if layer % 2 == 1 { Latch::Locked } else { Latch::Off };
                    assert_eq!(kb.layer(), layer, "the layer arithmetic is what it says it is");

                    let emit = kb.press(i);
                    assert_eq!(
                        emit.text,
                        d.out[layer],
                        "key {i} on layer {layer} emitted {:?} and its table says {:?}",
                        emit.text,
                        d.out[layer]
                    );
                    assert!(!emit.ctrl, "nothing latched control, so nothing may claim it");
                    // And the cap the UI draws carries the same character, so
                    // what is written on the key is what the key does.
                    assert_eq!(kb.caps()[i].label, d.out[layer]);
                }
            }
        }
    }

    #[test]
    fn no_two_keys_share_an_output_on_the_same_layer() {
        // A duplicate is not wrong in itself, but on the letters layers it
        // means a typo in the table: two keys drawn with the same letter. The
        // strip board too, which is what stops one of its four characters
        // being one the letter layer already carries.
        for layer in [0usize, 1] {
            let mut seen = Vec::new();
            for d in layout(true) {
                if d.kind != Kind::Char {
                    continue;
                }
                assert!(
                    !seen.contains(&d.out[layer]),
                    "layer {layer} has two keys drawn {:?}",
                    d.out[layer]
                );
                seen.push(d.out[layer]);
            }
        }
    }

    #[test]
    fn shift_is_one_shot_and_the_letters_come_back_down() {
        let mut kb = Keyboard::new("Go");
        let a = key_for(false, 0, "a");
        let b = key_for(false, 0, "b");

        let e = kb.press(index_of(false, Kind::Shift));
        assert!(e.relabelled, "the whole board changes when the layer does");
        assert_eq!(e.text, "", "a modifier types nothing");
        assert_eq!(kb.shift(), Latch::On);
        assert_eq!(kb.caps()[a].label, "A", "the key says what it will type");

        let e = kb.press(a);
        assert_eq!(e.text, "A");
        assert!(e.relabelled, "typing spent the shift, so the board changed too");
        assert_eq!(kb.press(b).text, "b", "one capital, then back to lower case");
    }

    #[test]
    fn a_second_tap_locks_shift_and_a_third_releases_it() {
        // Lock on the second tap rather than on a hold or a double-tap timer:
        // a timer would make every single tap wait to see whether another is
        // coming, which is the exact latency KOReader turns double-tap off to
        // avoid.
        let mut kb = Keyboard::new("Go");
        let shift = index_of(false, Kind::Shift);
        let a = key_for(false, 0, "a");
        let b = key_for(false, 0, "b");

        kb.press(shift);
        kb.press(shift);
        assert_eq!(kb.shift(), Latch::Locked);
        assert!(kb.caps()[shift].locked, "a locked modifier is marked differently");

        assert_eq!(kb.press(a).text, "A");
        assert_eq!(kb.press(b).text, "B", "a lock is not spent by typing");

        kb.press(shift);
        assert_eq!(kb.shift(), Latch::Off);
        assert_eq!(kb.press(a).text, "a");
    }

    #[test]
    fn a_modifier_that_is_on_is_drawn_reversed() {
        // The only mark available: no grey anywhere in this UI, and a fill is
        // two levels, so it stays on the fast waveform.
        let mut kb = Keyboard::new("Go");
        let shift = index_of(false, Kind::Shift);
        assert!(!kb.caps()[shift].filled);
        kb.press(shift);
        assert!(kb.caps()[shift].filled);
        assert!(!kb.caps()[shift].locked);
    }

    #[test]
    fn the_commit_key_is_always_filled_and_carries_its_caller_s_word() {
        let kb = Keyboard::new("Rename");
        let c = index_of(false, Kind::Commit);
        assert!(kb.caps()[c].filled, "stock's one emphasised key is a filled rectangle");
        assert_eq!(kb.caps()[c].label, "Rename");
    }

    #[test]
    fn the_symbol_key_latches_the_same_way_shift_does() {
        let mut kb = Keyboard::new("Go");
        let sym = index_of(false, Kind::Sym);
        let slot = key_for(false, 2, "£");

        kb.press(sym);
        assert_eq!(kb.mode(), Mode::Sym);
        assert_eq!(kb.press(slot).text, "£");
        assert_eq!(kb.mode(), Mode::Letters, "one shot, then back to letters");

        kb.press(sym);
        kb.press(sym);
        assert_eq!(kb.press(slot).text, "£");
        assert_eq!(kb.press(slot).text, "£", "locked, so it stays on symbols");
        assert_eq!(kb.mode(), Mode::Sym);
    }

    #[test]
    fn the_accent_key_reaches_the_accented_letters_and_shift_capitalises_them() {
        let mut kb = Keyboard::new("Go");
        kb.press(index_of(false, Kind::Accent));
        assert_eq!(kb.layer(), 4);
        assert_eq!(kb.press(key_for(false, 4, "é")).text, "é");

        kb.press(index_of(false, Kind::Accent));
        kb.press(index_of(false, Kind::Accent));
        kb.press(index_of(false, Kind::Shift));
        assert_eq!(kb.layer(), 5);
        assert_eq!(kb.press(key_for(false, 5, "É")).text, "É");
    }

    #[test]
    fn the_two_mode_keys_cannot_both_be_on() {
        // Stock draws them as two separate keys, so they are one mode rather
        // than two flags. Pressing the second must take over from the first
        // and not leave both marked.
        let mut kb = Keyboard::new("Go");
        kb.press(index_of(false, Kind::Sym));
        kb.press(index_of(false, Kind::Accent));
        assert_eq!(kb.mode(), Mode::Accent);
        assert!(kb.caps()[index_of(false, Kind::Accent)].filled);
        assert!(!kb.caps()[index_of(false, Kind::Sym)].filled);
    }

    #[test]
    fn the_keys_that_do_not_type_emit_the_codes_a_text_input_understands() {
        // THE WHOLE DELIVERY DECISION, as an assertion. Backspace, the two
        // arrows and the commit key are handed to the focused input as the
        // keys they really are, so the caret arithmetic, the UTF-8 boundaries
        // and "enter means accepted" are all the input's and none of them is
        // reimplemented here. A private callback into one screen could not
        // have any of that.
        use slint::platform::Key;
        let mut kb = Keyboard::new("Rename");
        for (kind, key) in [
            (Kind::Backspace, Key::Backspace),
            (Kind::Left, Key::LeftArrow),
            (Kind::Right, Key::RightArrow),
            (Kind::Commit, Key::Return),
        ] {
            let e = kb.press(index_of(false, kind));
            assert_eq!(e.text, char::from(key).to_string(), "{kind:?}");
            assert!(!e.relabelled, "{kind:?} does not change the board");
        }
    }

    #[test]
    fn a_modifier_emits_nothing_at_all() {
        // It must not put a character into the field. Shift used to be the one
        // key on a board that typed a space by accident.
        let mut kb = Keyboard::new("Go");
        for kind in [Kind::Shift, Kind::Sym, Kind::Accent] {
            let e = kb.press(index_of(false, kind));
            assert_eq!(e.text, "", "{kind:?} typed something");
            assert!(e.relabelled);
        }
    }

    #[test]
    fn the_space_key_types_a_space() {
        let mut kb = Keyboard::new("Go");
        assert_eq!(kb.press(index_of(false, Kind::Space)).text, " ");
    }

    #[test]
    fn the_board_emits_the_sequence_a_rename_needs() {
        // The rename, key by key, as the exact list of things the window will
        // be asked to dispatch. This is the half of the round trip that needs
        // no window; libra2-hittest/src/main.rs runs the other half against a real
        // TextInput and a real file.
        use slint::platform::Key;
        let mut kb = Keyboard::new("Rename");
        let bksp = index_of(false, Kind::Backspace);
        let mut emitted = Vec::new();
        for _ in 0..4 {
            emitted.push(kb.press(bksp).text);
        }
        kb.press(index_of(false, Kind::Shift));
        emitted.push(kb.press(key_for(false, 0, "n")).text);
        for c in ["o", "v", "e", "l"] {
            emitted.push(kb.press(key_for(false, 0, c)).text);
        }
        emitted.push(kb.press(index_of(false, Kind::Commit)).text);

        let b = char::from(Key::Backspace).to_string();
        let ret = char::from(Key::Return).to_string();
        assert_eq!(
            emitted,
            vec![
                b.clone(), b.clone(), b.clone(), b,
                "N".into(), "o".into(), "v".into(), "e".into(), "l".into(),
                ret,
            ]
        );
    }

    #[test]
    fn a_key_that_is_not_on_the_board_is_ignored_rather_than_fatal() {
        // This binary is built with panic = "abort". A stale index out of a
        // model the UI rebuilt must not be able to stop the launcher, and it
        // must not dispatch a stray character into whatever has focus either.
        let mut kb = Keyboard::new("Go");
        assert_eq!(kb.press(9_999), Emit::default());
        assert_eq!(kb.press(9_999).text, "");
    }

    // --- the terminal key strip ---------------------------------------------

    #[test]
    fn the_strip_is_nine_more_keys_and_the_stock_board_is_untouched_below_it() {
        // The claim the whole design rests on: the strip is a ROW of this
        // table, so every stock key keeps its kind, its size, its order AND
        // its place on the glass. The band's TOP moves up by one row height;
        // the five stock rows do not move at all.
        //
        // That is the only arrangement the panel allows, and it is worth
        // saying why rather than just asserting it. The board is anchored to
        // the bottom bezel, which is where stock puts it and where a thumb
        // reaches; the outer keys' targets grow onto that bezel, which is
        // Onyx's edge rule. Sliding the five rows up by a row would leave a
        // 120 px dead strip along the bottom, take the bottom row off the
        // bezel and cost it its grown target. So the new row goes on top and
        // the band's ceiling is what rises.
        let plain = layout(false);
        let with = layout(true);
        assert_eq!(with.len(), plain.len() + 9);

        for (a, b) in plain.iter().zip(with.iter().skip(9)) {
            assert_eq!(a.kind, b.kind, "the stock board changed shape under the strip");
            assert_eq!((a.x, a.w, a.h), (b.x, b.w, b.h));
            assert_eq!(a.out, b.out, "a stock key changed what it types");
            assert_eq!(a.glyph, b.glyph);
            assert_eq!(b.y, a.y, "a stock key left the place stock put it");
        }
        // The bottom row still reaches the bezel, with the target it had.
        let last = with.last().expect("the board has keys");
        assert_eq!(last.hy + last.hh, PANEL_H);

        // And the nine, in the brief's order.
        let kinds: Vec<Kind> = with.iter().take(9).map(|d| d.kind).collect();
        assert_eq!(
            kinds,
            vec![
                Kind::Escape,
                Kind::Tab,
                Kind::Ctrl,
                Kind::Up,
                Kind::Down,
                Kind::Char,
                Kind::Char,
                Kind::Char,
                Kind::Char,
            ]
        );
        let chars: Vec<&str> = with.iter().take(9).skip(5).map(|d| d.out[0]).collect();
        assert_eq!(chars, STRIP_CHARS.to_vec());

        // The strip is the TOP row of the band, so its targets reach the band
        // edge and nothing of the page above it is inside them.
        for d in with.iter().take(9) {
            assert_eq!(d.hy, STRIP_TOP);
            assert_eq!(d.y, STRIP_TOP + PAD);
        }
    }

    #[test]
    fn the_strip_keys_send_the_codes_a_shell_is_already_listening_for() {
        // The other half of DEVIATIONS 260: term::key_bytes mapped Escape,
        // Tab and the two vertical arrows from the day it was written, and
        // nothing on the glass could reach them. These four presses are what
        // reaches them, and each is the key code rather than a byte, so the
        // mapping stays in one testable place.
        use slint::platform::Key;
        let mut kb = Keyboard::with_strip("Enter");
        for (kind, key) in [
            (Kind::Escape, Key::Escape),
            (Kind::Tab, Key::Tab),
            (Kind::Up, Key::UpArrow),
            (Kind::Down, Key::DownArrow),
        ] {
            let e = kb.press(index_of(true, kind));
            assert_eq!(e.text, char::from(key).to_string(), "{kind:?}");
            assert!(!e.relabelled, "{kind:?} does not change the board");
            assert!(!e.ctrl);
        }
    }

    #[test]
    fn ctrl_is_one_shot_then_locked_then_off_exactly_as_shift_is() {
        // The state machine, and it is deliberately shift's rather than a new
        // one: a keyboard with two modifiers that latch differently is a
        // keyboard you have to think about.
        let mut kb = Keyboard::with_strip("Enter");
        let ctrl = index_of(true, Kind::Ctrl);
        let c = key_for(true, 0, "c");
        let d = key_for(true, 0, "d");

        assert_eq!(kb.ctrl(), Latch::Off);
        assert!(!kb.press(c).ctrl, "nothing is held until it is asked for");

        let e = kb.press(ctrl);
        assert_eq!(e.text, "", "a modifier types nothing");
        assert!(e.relabelled, "the mark on the key changed, so the board is republished");
        assert_eq!(kb.ctrl(), Latch::On);

        let e = kb.press(c);
        assert_eq!(e.text, "c", "the character is still the character");
        assert!(e.ctrl, "and control was held for it");
        assert!(e.relabelled, "spending the latch took the mark off the key");
        assert_eq!(kb.ctrl(), Latch::Off);
        assert!(!kb.press(d).ctrl, "one keystroke, then off");

        // A second tap locks, and a lock is not spent by typing.
        kb.press(ctrl);
        kb.press(ctrl);
        assert_eq!(kb.ctrl(), Latch::Locked);
        assert!(kb.press(c).ctrl);
        assert!(kb.press(d).ctrl, "a lock survives a keystroke");

        // A third clears it.
        kb.press(ctrl);
        assert_eq!(kb.ctrl(), Latch::Off);
        assert!(!kb.press(c).ctrl);
    }

    #[test]
    fn a_latched_ctrl_is_drawn_the_way_a_latched_shift_is() {
        // One idiom for "this modifier is on" across the whole board: the cap
        // is reversed, and a locked one takes the bar as well. No grey, no
        // second decoration, nothing this UI does not already do.
        let mut kb = Keyboard::with_strip("Enter");
        let ctrl = index_of(true, Kind::Ctrl);
        let shift = index_of(true, Kind::Shift);

        assert!(!kb.caps()[ctrl].filled);
        assert!(!kb.caps()[ctrl].locked);
        assert_eq!(kb.caps()[ctrl].label, CTRL_LABEL);

        kb.press(ctrl);
        assert!(kb.caps()[ctrl].filled, "one shot is a reversed cap");
        assert!(!kb.caps()[ctrl].locked);

        kb.press(ctrl);
        assert!(kb.caps()[ctrl].filled);
        assert!(kb.caps()[ctrl].locked, "locked takes the bar too");

        // And the same press marks nothing else: shift and Ctrl are two
        // independent latches on one board.
        assert!(!kb.caps()[shift].filled);
        assert_eq!(kb.shift(), Latch::Off);
    }

    #[test]
    fn a_one_shot_ctrl_is_spent_by_any_keystroke_and_not_only_by_a_letter() {
        // "Latches for one keystroke" has to mean any keystroke. A Ctrl that
        // survived a Tab or an arrow would still be on for the letter after
        // it, and the reader would have no way to tell until a control code
        // reached the shell that they never asked for.
        for kind in [Kind::Tab, Kind::Escape, Kind::Up, Kind::Down, Kind::Commit, Kind::Backspace]
        {
            let mut kb = Keyboard::with_strip("Enter");
            kb.press(index_of(true, Kind::Ctrl));
            let e = kb.press(index_of(true, kind));
            assert!(e.ctrl, "{kind:?} did not carry the latched control");
            assert!(e.relabelled, "{kind:?} spent the latch, so the cap has to be redrawn");
            assert_eq!(kb.ctrl(), Latch::Off, "{kind:?} left control latched");
        }
    }

    #[test]
    fn the_strip_does_not_move_when_shift_or_a_mode_key_relabels_the_board() {
        // A row whose Ctrl became something else under a modifier would be
        // worse than no row at all. The board under it changes; these nine
        // caps do not.
        let mut kb = Keyboard::with_strip("Enter");
        let before: Vec<String> = kb.caps().into_iter().take(9).map(|c| c.label).collect();

        for kind in [Kind::Shift, Kind::Sym, Kind::Accent] {
            let mut kb2 = Keyboard::with_strip("Enter");
            kb2.press(index_of(true, kind));
            let after: Vec<String> = kb2.caps().into_iter().take(9).map(|c| c.label).collect();
            assert_eq!(after, before, "{kind:?} relabelled the strip");
        }

        // And the layer really did change underneath, so this is not a test
        // that passes because nothing happened.
        kb.press(index_of(true, Kind::Shift));
        assert_eq!(kb.layer(), 1);
        assert_eq!(kb.caps()[key_for(true, 0, "a")].label, "A");
    }

    #[test]
    fn the_strip_types_the_four_characters_the_letter_layer_hides() {
        // Two taps and a whole-band relabel each on the symbol layer, one tap
        // here. The characters themselves are ordinary: what the strip buys
        // is the tap count on a panel where a relabel costs a repaint.
        let mut kb = Keyboard::with_strip("Enter");
        let mut typed = String::new();
        for c in STRIP_CHARS {
            let e = kb.press(key_for(true, 0, c));
            assert!(!e.relabelled, "an unlatched board does not change when it types");
            typed.push_str(&e.text);
        }
        assert_eq!(typed, "|/-~");
        assert_eq!(kb.layer(), 0, "and the board is still on letters");
    }

    // --- the board on a surface of another shape (round 41c) ----------------

    /// The landscape, in the coordinates an app is handed it in. The
    /// framebuffer reports 1680x1264 and the platform layer turns it, so what
    /// an app that follows the device sees is the panel's two surfaces
    /// (DEVIATIONS 5942).
    const LANDSCAPE: (i32, i32) = (PANEL_H, PANEL_W);

    #[test]
    fn the_portrait_is_exactly_what_it_was_before_the_surface_was_a_parameter() {
        // The whole of what keeps every existing screen unmoved: `layout` is
        // `layout_on` with the panel's own portrait, and not one rectangle in
        // it differs from the numbers this file has always produced.
        for strip in [false, true] {
            assert_eq!(
                format!("{:?}", layout(strip)),
                format!("{:?}", layout_on(strip, PANEL_W, PANEL_H))
            );
        }
        assert_eq!(HALF_W, 58);
        assert_eq!(COL_W, 116);
        assert_eq!(spare_on(PANEL_W), 0, "ten columns fit the portrait exactly");
        assert_eq!(top_on(false, PANEL_H), TOP);
        assert_eq!(top_on(true, PANEL_H), STRIP_TOP);
    }

    #[test]
    fn the_landscape_board_is_the_same_table_on_a_wider_surface() {
        let (w, h) = LANDSCAPE;
        let land = layout_on(false, w, h);
        let port = layout(false);
        assert_eq!(land.len(), port.len(), "a turn is a relayout, not a second board");
        for (a, b) in port.iter().zip(land.iter()) {
            assert_eq!(a.kind, b.kind, "a key changed what it is on the turn");
            assert_eq!(a.out, b.out, "a key changed what it types on the turn");
            assert_eq!(a.glyph, b.glyph);
            assert_eq!(a.h, b.h, "a row is the same height either way up");
        }
        // The band is anchored to the foot of the surface it is on, which is
        // where the thumb comes at it from on either.
        let last = land.last().expect("the board has keys");
        assert_eq!(last.hy + last.hh, h);
        assert_eq!(top_on(false, h), h - BAND_H);
        // And it is WIDER, which is the whole point of laying it out again.
        assert!(land[0].w > port[0].w, "a wider surface has wider keys");
    }

    #[test]
    fn the_landscape_targets_tile_the_band_with_no_gaps_and_no_overlaps() {
        // The property the portrait board rests on, asked of the other
        // surface: a gap is a tap that does nothing on a panel that repaints
        // in 400 ms, and an overlap is a tap that reaches whichever key the UI
        // happened to declare last.
        let (w, h) = LANDSCAPE;
        for strip in [false, true] {
            let l = layout_on(strip, w, h);
            let mut y = top_on(strip, h);
            while y < h {
                let mut x = 0;
                while x < w {
                    let hits = l
                        .iter()
                        .filter(|d| x >= d.hx && x < d.hx + d.hw && y >= d.hy && y < d.hy + d.hh)
                        .count();
                    assert_eq!(
                        hits, 1,
                        "with strip {strip}, the landscape point {x},{y} is answered by {hits} keys"
                    );
                    x += 4;
                }
                y += 4;
            }
        }
    }

    #[test]
    fn every_landscape_key_clears_onyx_s_edge_minimum_too() {
        let (w, h) = LANDSCAPE;
        for strip in [false, true] {
            for d in layout_on(strip, w, h) {
                assert!(
                    d.hw >= EDGE_MIN && d.hh >= EDGE_MIN,
                    "with strip {strip}, a {}x{} landscape target at {},{} is under the \
                     {EDGE_MIN} px edge minimum",
                    d.hw,
                    d.hh,
                    d.hx,
                    d.hy
                );
            }
        }
    }

    #[test]
    fn a_board_on_a_surface_types_what_the_portrait_board_types() {
        // A turn must not move a character. Same index, same output, same
        // latches, both ways up.
        let (w, h) = LANDSCAPE;
        let mut port = Keyboard::new("Go");
        let mut land = Keyboard::on_surface("Go", w, h);
        for i in [0usize, 12, 25, 40] {
            assert_eq!(port.press(i), land.press(i), "key {i} differs across the turn");
        }
        // And resizing keeps the layer and the latches, because a reader who
        // turned the device did not press shift.
        let mut kb = Keyboard::new("Go");
        kb.press(index_of(false, Kind::Shift));
        kb.resize(w, h);
        assert_eq!(kb.shift(), Latch::On);
        assert_eq!(kb.top(), h - BAND_H);
        assert_eq!(kb.caps().len(), layout_on(false, w, h).len());
    }

    #[test]
    fn the_stock_board_has_none_of_the_strip_s_keys_on_it() {
        // The other side of "do not change the stock board", as an assertion
        // rather than a promise. If one of these ever appears in the five
        // rows, the parity argument in this file's header is no longer true.
        let plain = layout(false);
        for kind in [Kind::Ctrl, Kind::Escape, Kind::Tab, Kind::Up, Kind::Down] {
            assert!(
                !plain.iter().any(|d| d.kind == kind),
                "{kind:?} is on the stock board, which was measured off Nickel's own"
            );
        }
    }
}

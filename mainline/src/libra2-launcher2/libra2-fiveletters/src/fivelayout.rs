//! Where the board, the sentence and the two controls are (round 41d).
//!
//! `libra2-ui/src/keyboard.rs`'s rule and `libra2-notes/src/notesapp.rs`'s use of it: the .slint owns
//! no geometry, every rectangle arrives in a model computed here, `cargo test`
//! walks them and `libra2-hittest/src/main.rs` taps their centres.
//!
//! # The board this game is typed on is the reader's own
//!
//! Not a board of this app's, and that is the brief's own instruction: it is
//! `libra2-ui/src/keyboard.rs`, the round 7 keyboard, with `Enter` on the commit key. So
//! this file lays out everything ABOVE the band and asks that module where the
//! band starts, which is [`keyboard::top_on`] and is the same number the .slint
//! is handed. Nothing here decides where a key is.
//!
//! # Both ways up
//!
//! The band is a fixed 640 px tall whichever way the device is held, so the
//! landscape has 624 px above it against the portrait's 1040. That is the whole
//! of why the two arrangements differ: the portrait can afford a band of its
//! own across the top for the sentence and the two controls, and the landscape
//! cannot, so it puts the board on the left and the sentence and the controls
//! in a rail beside it. [`Layout::caps_beside`] is which.

use crate::fivegame::GUESSES;
use crate::fivewords::LEN;
use crate::keyboard;

/// The gap between the board and the bezel. The board's own 52.
pub const SIDE: i32 = 52;
/// The air around things.
pub const PAD: i32 = 20;
/// The shared AppHeader rule.
pub const HEAD: i32 = 223;
/// `keyboard::EDGE_MIN`.
pub const EDGE_MIN: i32 = 101;
/// A row of caps, and the height of the sentence beside them.
pub const ROW_H: i32 = 130;

/// The smallest a board cell may be.
///
/// A cell carries one letter at the body size and a rule round it, and 48 px
/// is where that stops being readable across a desk. It is not `EDGE_MIN`,
/// because a cell of this board is not a touch target: nothing on the board is
/// tapped, the letters arrive from the keyboard.
pub const MIN_CELL: i32 = 48;

/// The cell below which the letter in it is set at the smaller of the two
/// sizes `ui/fiveletters.slint` carries.
///
/// A BOOLEAN AND NOT A SIZE, which is round 41a's own measurement said again:
/// the software renderer bakes glyphs at the sizes it can FOLD out of a
/// font-size binding, and a size arriving as a property folds to nothing at
/// all. So the .slint has two literal sizes and this is which. 72 px is where
/// the big size stops leaving air round the letter: the portrait's cell is
/// 97 px and the landscape's is 53, and this puts one either side of it.
pub const SMALL_CELL: i32 = 72;

/// What a control does. Two of them, and BOTH mean something in both modes,
/// which is why there is no third and no cap that is ever dead.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    /// A new round on a word nobody chose. In practice already, another word.
    Practice,
    /// Back to the day's word, and whatever of it has been played.
    Today,
}

/// The controls, in the order they are drawn.
pub const CONTROLS: [Control; 2] = [Control::Practice, Control::Today];

/// One cap, laid out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cap {
    pub control: Control,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub hx: i32,
    pub hy: i32,
    pub hw: i32,
    pub hh: i32,
    pub label: String,
    pub filled: bool,
}

/// A rectangle of the page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Box {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Box {
    pub fn overlaps(&self, o: &Box) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
}

/// The whole screen above the keyboard band, laid out for one surface.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Layout {
    pub w: i32,
    pub h: i32,
    pub board_x: i32,
    pub board_y: i32,
    pub cell: i32,
    pub caps: Vec<Cap>,
    pub note: Box,
    /// Where the reader's own keyboard band starts, from `libra2-ui/src/keyboard.rs`.
    pub keyboard_top: i32,
    pub caps_beside: bool,
}

/// How many slots the board has: six guesses of five letters.
pub const SLOTS: usize = GUESSES * LEN;

impl Layout {
    /// Where one slot of the board is. `i` counts across the rows, so slot `i`
    /// is guess `i / LEN`, letter `i % LEN`.
    pub fn slot_rect(&self, i: usize) -> Box {
        let (r, c) = (i / LEN, i % LEN);
        Box {
            x: self.board_x + c as i32 * self.cell,
            y: self.board_y + r as i32 * self.cell,
            w: self.cell,
            h: self.cell,
        }
    }

    /// The whole board.
    pub fn board(&self) -> Box {
        Box {
            x: self.board_x,
            y: self.board_y,
            w: self.cell * LEN as i32,
            h: self.cell * GUESSES as i32,
        }
    }

    pub fn hit_cap(&self, x: i32, y: i32) -> Option<usize> {
        self.caps
            .iter()
            .position(|c| x >= c.hx && x < c.hx + c.hw && y >= c.hy && y < c.hy + c.hh)
    }

    pub fn cap_of(&self, control: Control) -> Option<usize> {
        self.caps.iter().position(|c| c.control == control)
    }

    /// The keyboard this board is typed on, laid out for this surface.
    ///
    /// THE COMMIT KEY SAYS ENTER. Stock's word is "Go", which is right for a
    /// search field and wrong here: what the key does is submit a guess, and
    /// "Enter" is what the key on a keyboard is called.
    pub fn keyboard(&self) -> keyboard::Keyboard {
        keyboard::Keyboard::on_surface(COMMIT, self.w, self.h)
    }
}

/// The word on the commit key.
pub const COMMIT: &str = "Enter";

/// The word on a control.
pub fn label_of(control: Control) -> String {
    match control {
        Control::Practice => "Practice".to_string(),
        Control::Today => "Today".to_string(),
    }
}

/// Lay the screen out. `Err` is one sentence.
pub fn lay_out(w: i32, h: i32) -> Result<Layout, String> {
    let caps_beside = w > h;
    let keyboard_top = keyboard::top_on(false, h);
    if keyboard_top <= HEAD + PAD {
        return Err(format!(
            "a {w}x{h} surface puts the keyboard band at {keyboard_top}, which is over the page \
             title"
        ));
    }

    let (note, cap_area, board_area) = if caps_beside {
        // The board on the left and everything else in a rail beside it.
        //
        // THE RAIL IS TWO FIFTHS OF THE PAGE AND THE BOARD IS CENTRED IN THE
        // REST. The board's size is decided by the HEIGHT here - six rows
        // between the title and the keyboard band, and that is all there is -
        // so a rail sized to what is left of the width after it would be a
        // thousand pixels of paper with a sentence in it, and a board pushed
        // into the top left corner. Two fifths is what the sentence and the
        // two controls want; the board takes the middle of what is left.
        let top = HEAD + PAD;
        let room_h = keyboard_top - PAD - top;
        let rail_w = (w - 2 * SIDE) * 2 / 5;
        let rail_x = w - SIDE - rail_w;
        if rail_w < EDGE_MIN {
            return Err(format!(
                "a {w}x{h} surface leaves {rail_w} px beside the board, which is under the \
                 {EDGE_MIN} px the controls need"
            ));
        }
        (
            Box { x: rail_x, y: top, w: rail_w, h: ROW_H },
            Box { x: rail_x, y: top + ROW_H + PAD, w: rail_w, h: ROW_H },
            Box { x: SIDE, y: top, w: rail_x - PAD - SIDE, h: room_h },
        )
    } else {
        // A band across the top: the sentence on the left and the two controls
        // flush right, so the controls are where a thumb reaches and the words
        // are where the eye starts.
        let band_y = HEAD + PAD;
        let caps_w = 2 * PORTRAIT_CAP_W;
        let caps_x = w - SIDE - caps_w;
        let note_w = caps_x - PAD - SIDE;
        if note_w < EDGE_MIN {
            return Err(format!(
                "a {w}x{h} surface leaves {note_w} px for the sentence beside the controls"
            ));
        }
        let top = band_y + ROW_H + PAD;
        (
            Box { x: SIDE, y: band_y, w: note_w, h: ROW_H },
            Box { x: caps_x, y: band_y, w: caps_w, h: ROW_H },
            Box { x: SIDE, y: top, w: w - 2 * SIDE, h: keyboard_top - PAD - top },
        )
    };

    if board_area.h <= 0 || board_area.w <= 0 {
        return Err(format!(
            "a {w}x{h} surface leaves {}x{} for the board, which is not one",
            board_area.w, board_area.h
        ));
    }
    let cell = (board_area.h / GUESSES as i32).min(board_area.w / LEN as i32);
    if cell < MIN_CELL {
        return Err(format!(
            "a {w}x{h} surface gives a {cell} px cell, which is under the {MIN_CELL} px a letter \
             needs to be read"
        ));
    }
    let board_w = cell * LEN as i32;
    let board_h = cell * GUESSES as i32;
    let board_x = board_area.x + (board_area.w - board_w) / 2;
    let board_y = board_area.y + (board_area.h - board_h) / 2;

    let n = CONTROLS.len() as i32;
    let mut caps = Vec::with_capacity(CONTROLS.len());
    for (i, &control) in CONTROLS.iter().enumerate() {
        let i = i as i32;
        let cw = cap_area.w / n;
        let x = cap_area.x + i * cw;
        // The target grows onto the bezel the last cap is against, which is
        // the rule every touch target in this UI follows.
        let hx = x;
        // The last cap is against the right bezel in both arrangements, so its
        // target runs out to the edge of the glass.
        let hw = if i == n - 1 { w - x } else { cw };
        caps.push(Cap {
            control,
            x,
            y: cap_area.y,
            w: cw,
            h: cap_area.h,
            hx,
            hy: cap_area.y,
            hw,
            hh: cap_area.h,
            label: label_of(control),
            // NOTHING HERE IS EMPHASISED. Stock's filled cap means "this is
            // the commit", and neither of these two is.
            filled: false,
        });
        if hw < EDGE_MIN || cap_area.h < EDGE_MIN {
            return Err(format!(
                "a {w}x{h} surface gives the {control:?} cap a {hw}x{} target, which is under the \
                 {EDGE_MIN} px a finger needs",
                cap_area.h
            ));
        }
    }

    Ok(Layout {
        w,
        h,
        board_x,
        board_y,
        cell,
        caps,
        note,
        keyboard_top,
        caps_beside,
    })
}

/// How wide a control is in the portrait band.
///
/// 260, which is what "Practice" needs at the cap size with air round it and
/// is comfortably over the 101 px a finger needs.
pub const PORTRAIT_CAP_W: i32 = 260;

#[cfg(test)]
mod tests {
    use super::*;

    const PORTRAIT: (i32, i32) = (1264, 1680);
    const LANDSCAPE: (i32, i32) = (1680, 1264);

    fn both() -> [(i32, i32); 2] {
        [PORTRAIT, LANDSCAPE]
    }

    fn at(s: (i32, i32)) -> Layout {
        lay_out(s.0, s.1).expect("the panel's own surface")
    }

    #[test]
    fn the_panel_lays_out_both_ways_up() {
        for s in both() {
            let l = at(s);
            assert_eq!(l.caps.len(), CONTROLS.len());
            assert!(l.cell >= MIN_CELL, "{s:?} gave a {} px cell", l.cell);
            let b = l.board();
            assert!(b.y >= HEAD, "{s:?} draws the board over the title");
            assert!(b.x >= 0 && b.x + b.w <= s.0, "{s:?} runs off the side");
            assert!(
                b.y + b.h <= l.keyboard_top,
                "{s:?} the board runs into the keyboard band"
            );
            assert_eq!(b.w, l.cell * LEN as i32);
            assert_eq!(b.h, l.cell * GUESSES as i32);
        }
    }

    #[test]
    fn the_keyboard_is_the_reader_s_own_and_this_file_does_not_place_a_key() {
        for s in both() {
            let l = at(s);
            assert_eq!(l.keyboard_top, keyboard::top_on(false, s.1), "{s:?}");
            let board = l.keyboard();
            let caps = board.caps();
            assert!(caps.len() > 26, "{s:?} that is not the reader's keyboard");
            assert_eq!(board.top(), l.keyboard_top, "{s:?}");
            // Every key is inside the band and inside the surface, which is
            // libra2-ui/src/keyboard.rs's own promise, asked again on this surface.
            for c in &caps {
                assert!(c.hy >= l.keyboard_top, "{s:?} a key is above the band");
                assert!(c.hx >= 0 && c.hx + c.hw <= s.0, "{s:?} a key runs off the side");
                assert!(c.hw >= EDGE_MIN && c.hh >= EDGE_MIN, "{s:?} a key is too small");
            }
            // And the commit key says what it does.
            assert!(
                caps.iter().any(|c| c.label == COMMIT),
                "{s:?} there is no {COMMIT} key on this board"
            );
        }
    }

    #[test]
    fn the_portrait_puts_the_controls_across_the_top_and_the_landscape_in_a_rail() {
        let p = at(PORTRAIT);
        assert!(!p.caps_beside);
        assert_eq!(p.caps[0].y, p.note.y, "the sentence and the controls share a band");
        assert!(p.caps[0].x > p.note.x + p.note.w, "and the controls are right of it");
        assert!(p.board().y > p.note.y + p.note.h, "and the board is under both");

        let l = at(LANDSCAPE);
        assert!(l.caps_beside);
        assert!(l.note.x > l.board().x + l.board().w, "the rail is right of the board");
        assert!(l.caps[0].y > l.note.y, "and the controls are under the sentence in it");
        // AND THE BOARD IS CENTRED IN WHAT IS LEFT rather than pushed into the
        // corner: the paper to its left and the paper to its right are within
        // a pixel of each other.
        let left = l.board().x - SIDE;
        let right = (l.note.x - PAD) - (l.board().x + l.board().w);
        assert!((left - right).abs() <= 1, "{left} px one side and {right} px the other");
    }

    #[test]
    fn the_slots_are_square_and_tile_the_board() {
        for s in both() {
            let l = at(s);
            assert_eq!(SLOTS, 30);
            for i in 0..SLOTS {
                let r = l.slot_rect(i);
                assert_eq!(r.w, l.cell);
                assert_eq!(r.h, l.cell);
            }
            let b = l.board();
            assert_eq!(l.slot_rect(0).x, b.x);
            assert_eq!(l.slot_rect(0).y, b.y);
            let last = l.slot_rect(SLOTS - 1);
            assert_eq!(last.x + l.cell, b.x + b.w);
            assert_eq!(last.y + l.cell, b.y + b.h);
            // Slot five is the first of the second guess.
            assert_eq!(l.slot_rect(LEN).y, b.y + l.cell);
            assert_eq!(l.slot_rect(LEN).x, b.x);
        }
    }

    #[test]
    fn both_controls_answer_at_their_own_centres_and_are_big_enough_for_a_finger() {
        for s in both() {
            let l = at(s);
            for (i, c) in l.caps.iter().enumerate() {
                assert_eq!(
                    l.hit_cap(c.x + c.w / 2, c.y + c.h / 2),
                    Some(i),
                    "{s:?} {:?}",
                    c.control
                );
                assert!(c.hw >= EDGE_MIN && c.hh >= EDGE_MIN, "{s:?} {:?}", c.control);
                assert!(!c.filled, "nothing on this page is emphasised");
                assert!(!c.label.is_empty());
            }
            assert_eq!(l.caps[l.cap_of(Control::Practice).unwrap()].label, "Practice");
            assert_eq!(l.caps[l.cap_of(Control::Today).unwrap()].label, "Today");
            // NEITHER CAP IS EVER DEAD, which is why there are two and not
            // three: each does something whichever mode the app is in.
            assert_eq!(CONTROLS.len(), 2);
        }
    }

    #[test]
    fn nothing_on_this_page_is_drawn_over_anything_else() {
        for s in both() {
            let l = at(s);
            let b = l.board();
            let band = Box { x: 0, y: l.keyboard_top, w: s.0, h: s.1 - l.keyboard_top };
            assert!(!b.overlaps(&l.note), "{s:?} the sentence is over the board");
            assert!(!b.overlaps(&band), "{s:?} the board is over the keyboard");
            assert!(!l.note.overlaps(&band), "{s:?} the sentence is over the keyboard");
            for c in &l.caps {
                let target = Box { x: c.hx, y: c.hy, w: c.hw, h: c.hh };
                assert!(!target.overlaps(&b), "{s:?} {:?} is over the board", c.control);
                assert!(!target.overlaps(&l.note), "{s:?} {:?} is over the sentence", c.control);
                assert!(!target.overlaps(&band), "{s:?} {:?} is over the keyboard", c.control);
            }
            // And the two controls do not overlap each other.
            let a = Box { x: l.caps[0].hx, y: l.caps[0].hy, w: l.caps[0].hw, h: l.caps[0].hh };
            let z = Box { x: l.caps[1].hx, y: l.caps[1].hy, w: l.caps[1].hw, h: l.caps[1].hh };
            assert!(!a.overlaps(&z), "{s:?}");
        }
    }

    #[test]
    fn a_surface_this_screen_cannot_take_is_refused_in_a_sentence() {
        // A surface whose keyboard band leaves nothing above it.
        let e = lay_out(1264, 700).expect_err("700 px is 60 px above the band");
        assert!(e.contains("over the page title") || e.contains("px cell"), "{e}");
        let e = lay_out(400, 1680).expect_err("400 px is too narrow");
        assert!(
            e.contains("px cell") || e.contains("the sentence beside") || e.contains("a finger needs"),
            "{e}"
        );
    }
}

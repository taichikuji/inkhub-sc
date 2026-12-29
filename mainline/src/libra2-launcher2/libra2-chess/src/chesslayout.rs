//! Where the board and its controls are, on either surface (round 41b).
//!
//! # One definition, and it is this one
//!
//! `libra2-ui/src/keyboard.rs`'s rule and `libra2-calculator/src/calcpad.rs`'s use of it, taken as
//! they stand: the .slint owns no geometry, every rectangle arrives in a model
//! computed here, `cargo test` walks them and `libra2-hittest/src/main.rs` taps their
//! centres. There is no second copy anywhere for a rectangle and its meaning
//! to disagree across.
//!
//! # Both ways up, and the landscape is not the portrait stretched
//!
//! A chess board is square and a panel is not, so the turn is the one place in
//! round 41b where the layout genuinely changes shape rather than changing
//! numbers. In the portrait the board is as wide as the page allows and the
//! controls go under it; in the landscape the board is as TALL as the page
//! allows and the controls go beside it, because a landscape board stretched
//! to the width would be a board with nothing under it and nothing to the side
//! of it either.
//!
//! Both are arithmetic on a width and a height, so `lay_out` is one function
//! with one branch in it, and `libra2-hittest/src/main.rs` taps all 64 squares and
//! every control on both.
//!
//! # The controls are the board's own caps
//!
//! `ui/keyboard.slint`'s `KeyCaps`, which round 41b lifted out of `Keyboard`
//! for exactly this: a control on this device is a mark on the paper with no
//! border and no background, one of them may be emphasised, and a press
//! reverses the ink. A chess app that drew its own buttons would be a second
//! answer to what a control looks like on this machine.

use crate::chessboard::{Colour, Kind};

/// The gap between the board and the bezel. The board's own 52, so the board,
/// the keyboard and the Calculator's pad all start the same distance from the
/// edge of the same glass.
pub const SIDE: i32 = 52;

/// The air between the board and what is under or beside it.
pub const PAD: i32 = 20;

/// The shared AppHeader rule. Everything this
/// app draws is under it.
pub const HEAD: i32 = 223;

/// The smallest touch target this app is allowed to produce.
///
/// `keyboard::EDGE_MIN`, said again for its own reason: Onyx's guidance is
/// 48dp at the edge of an e-ink screen, which is 101 px at this panel's
/// density. It is held against the CONTROLS and not against a square: a chess
/// board has 64 squares and a panel has 1264 px, so a square is 145 px in the
/// portrait and 120 in the landscape, and both are over it anyway.
pub const EDGE_MIN: i32 = 101;

/// A row of controls at the foot of the portrait.
///
/// The Calculator's own cap height, because a control here is pressed as hard
/// and as deliberately as an equals is. It is reserved BEFORE the board is
/// sized, which is the one ordering this layout has to get right.
pub const ROW_H: i32 = 150;

/// The sentence under the board, and the room it is given.
pub const MESSAGE_H: i32 = 56;

/// Maximum measured ink extent of the twelve glyphs at the UI's literal
/// 116px / 90px font sizes. Font line-box estimates do not describe visible
/// centring; examples/alignment.rs checks the actual rendered pixels.
pub const PIECE_INK_TALL: i32 = 93;
pub const PIECE_INK_WIDE: i32 = 72;

/// The moves played, on one line beside or above the sentence.
pub const MOVES_H: i32 = 44;

/// What a control does when it is pressed.
///
/// FOUR THINGS AND NOT A MENU. Undo, how hard the engine tries, and a new
/// game are the whole of what a chess app has to offer that is not a move;
/// the four promotion choices replace all three for exactly as long as a pawn
/// is standing on the eighth rank, which is the one moment this app asks the
/// reader a question.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    Undo,
    Strength,
    NewGame,
    Promote(Kind),
}

/// One control, laid out. `libra2-calculator/src/calcpad.rs::Cap`'s twelve fields, minus
/// the glyph a chess control has no use for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cap {
    pub control: Control,
    /// The visual cell: what the press highlight reverses.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// The touch target, grown onto the bezel wherever the control is against
    /// one.
    pub hx: i32,
    pub hy: i32,
    pub hw: i32,
    pub hh: i32,
    pub label: String,
    /// Reversed: ink ground, paper mark. At most one at a time.
    pub filled: bool,
}

/// A rectangle of the page that holds words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Box {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// The whole screen, laid out for one surface.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Layout {
    pub w: i32,
    pub h: i32,
    /// The board's own square, and where its top left corner is.
    pub board_x: i32,
    pub board_y: i32,
    pub square: i32,
    pub controls: Vec<Cap>,
    /// The sentence: whose move it is, or how the game ended.
    pub message: Box,
    /// The moves played so far, most recent last.
    pub moves: Box,
    /// True when the controls are down the right-hand side rather than under
    /// the board, which is the landscape. Kept so the .slint can put its one
    /// hairline on the correct edge without deciding anything.
    pub controls_beside: bool,
}

impl Layout {
    /// Where a square is drawn. `sq` is the board's own numbering, 0 for a1.
    ///
    /// WHITE AT THE BOTTOM, always. The reader plays White (`src/chess/
    /// game.rs`), so rank 1 is the rank nearest the hand and file a is at the
    /// left, which is how every chess board a reader has ever seen is set out.
    pub fn square_rect(&self, sq: u8) -> Box {
        let file = (sq % 8) as i32;
        let rank = (sq / 8) as i32;
        Box {
            x: self.board_x + file * self.square,
            y: self.board_y + (7 - rank) * self.square,
            w: self.square,
            h: self.square,
        }
    }

    /// Where a square is TAPPED, which is the cell grown onto the bezel
    /// wherever the board is against one AND THERE IS NOTHING IN THE WAY.
    ///
    /// Only the outer ring grows: the board's own inner edges are shared with
    /// a neighbouring square, and a square that grew inwards would take taps
    /// off its neighbour. And a square only grows towards a BEZEL: in the
    /// landscape the controls are down the right-hand side, so the h file
    /// stops at half the gap instead of running under them. A control that a
    /// square had taken the taps from would be a control that stopped working
    /// when the device was turned.
    pub fn square_target(&self, sq: u8) -> Box {
        let cell = self.square_rect(sq);
        let file = (sq % 8) as i32;
        let rank = (sq / 8) as i32;
        // Nothing is ever to the left of the board or above it, so those two
        // grow on both surfaces.
        let x = if file == 0 { 0 } else { cell.x };
        let right = if file == 7 {
            if self.controls_beside {
                cell.x + cell.w + PAD / 2
            } else {
                self.w
            }
        } else {
            cell.x + cell.w
        };
        let y = if rank == 7 { HEAD } else { cell.y };
        // Half the air under the board, which is the board's; the other half
        // belongs to whatever is under it.
        let bottom =
            if rank == 0 { cell.y + cell.h + PAD / 2 } else { cell.y + cell.h };
        Box { x, y, w: right - x, h: bottom - y }
    }

    /// Which square a point is on, if any.
    pub fn hit_square(&self, x: i32, y: i32) -> Option<u8> {
        (0..64u8).find(|&sq| {
            let t = self.square_target(sq);
            x >= t.x && x < t.x + t.w && y >= t.y && y < t.y + t.h
        })
    }

    /// Which control a point is on, if any.
    pub fn hit_control(&self, x: i32, y: i32) -> Option<usize> {
        self.controls
            .iter()
            .position(|c| x >= c.hx && x < c.hx + c.hw && y >= c.hy && y < c.hy + c.hh)
    }
}

/// The word on a control.
pub fn label_of(control: Control, strength: crate::chessengine::Strength) -> String {
    match control {
        Control::Undo => "Undo".to_string(),
        // The strength control says what it IS rather than what pressing it
        // does, because a reader looking at it wants to know how hard the game
        // is, and pressing it is how they find out that it changes.
        Control::Strength => strength.as_str().to_string(),
        Control::NewGame => "New game".to_string(),
        Control::Promote(k) => k.word().to_string(),
    }
}

/// Lay the screen out on a surface, with these controls under or beside the
/// board.
///
/// `Err` is a surface this screen cannot be drawn on, said in one sentence.
/// The only two surfaces this app is ever handed are the panel's two and both
/// are walked in the tests below, so an error here is a panel nobody has seen.
pub fn lay_out(
    w: i32,
    h: i32,
    controls: &[Control],
    strength: crate::chessengine::Strength,
) -> Result<Layout, String> {
    if controls.is_empty() {
        return Err("a board with no controls at all is a board with no way out".to_string());
    }
    // WIDER THAN IT IS TALL PUTS THE CONTROLS BESIDE THE BOARD. It is the one
    // branch in this function and it is the only honest way to keep a square
    // board square: the landscape has 1000 px under the title and 1680 across
    // it, so a board sized to the width would not fit on the glass at all.
    let controls_beside = w > h;

    let below_head = h - HEAD;
    if below_head < 8 * EDGE_MIN / 4 {
        return Err(format!(
            "a {w}x{h} surface leaves {below_head} px under the title, which is not a board"
        ));
    }

    let (square, board_x, board_y, controls_box, message, moves) = if controls_beside {
        // The board takes the height it is given, and everything else takes
        // the width that is left.
        let square = (h - HEAD - 2 * PAD - MESSAGE_H) / 8;
        let side = square * 8;
        let board_x = SIDE;
        let board_y = HEAD + PAD;
        let rail_x = board_x + side + 2 * PAD;
        let rail_w = w - rail_x - SIDE;
        if rail_w < EDGE_MIN {
            return Err(format!(
                "a {w}x{h} surface leaves {rail_w} px beside the board, which is under the \
                 {EDGE_MIN} px a finger needs"
            ));
        }
        let message = Box { x: board_x, y: board_y + side + PAD, w: side, h: MESSAGE_H };
        let moves = Box { x: rail_x, y: board_y, w: rail_w, h: MOVES_H };
        let stack = Box {
            x: rail_x,
            y: moves.y + moves.h + PAD,
            w: rail_w,
            h: h - (moves.y + moves.h + PAD) - PAD,
        };
        (square, board_x, board_y, stack, message, moves)
    } else {
        // PLACED FROM THE FOOT UP, and that is the one thing this branch has
        // to get right: the controls are a fixed row of keys and the board is
        // whatever is left, rather than the other way round. Sized the other
        // way round the board took the full width, the arithmetic left 76 px
        // under it, and every control on the page was under what a finger
        // needs.
        let row = Box { x: 0, y: h - ROW_H, w, h: ROW_H };
        let message =
            Box { x: SIDE, y: row.y - PAD - MESSAGE_H, w: w - 2 * SIDE, h: MESSAGE_H };
        let moves = Box { x: SIDE, y: HEAD + PAD, w: w - 2 * SIDE, h: MOVES_H };
        let top = moves.y + moves.h + PAD;
        let room = (message.y - PAD - top).min(w - 2 * SIDE);
        let square = room / 8;
        let side = square * 8;
        let board_x = (w - side) / 2;
        (square, board_x, top, row, message, moves)
    };

    if square < EDGE_MIN / 2 {
        return Err(format!("a {w}x{h} surface gives a {square} px square, which is not a board"));
    }

    let n = controls.len() as i32;
    let mut caps = Vec::with_capacity(controls.len());
    for (i, &control) in controls.iter().enumerate() {
        let i = i as i32;
        let (x, y, cw, ch) = if controls_beside {
            let ch = controls_box.h / n;
            (controls_box.x, controls_box.y + i * ch, controls_box.w, ch)
        } else {
            let cw = controls_box.w / n;
            (controls_box.x + i * cw, controls_box.y, cw, controls_box.h)
        };
        // The target grows onto the bezel wherever the control is against one,
        // which is the board's own rule and Onyx's guidance: a hand comes at an
        // edge control on the slant.
        let (hx, hw) = if controls_beside {
            (x, w - x)
        } else if i == 0 {
            (0, cw)
        } else if i == n - 1 {
            (x, w - x)
        } else {
            (x, cw)
        };
        let (hy, hh) = if controls_beside {
            if i == n - 1 {
                (y, h - y)
            } else {
                (y, ch)
            }
        } else {
            (y, h - y)
        };
        if hw < EDGE_MIN || hh < EDGE_MIN {
            return Err(format!(
                "a {w}x{h} surface with {n} controls gives a {hw}x{hh} target, which is under \
                 the {EDGE_MIN} px a finger needs"
            ));
        }
        caps.push(Cap {
            control,
            x,
            y,
            w: cw,
            h: ch,
            hx,
            hy,
            hw,
            hh,
            label: label_of(control, strength),
            // ONE EMPHASISED CONTROL AT MOST, and only while the app is asking
            // a question: the queen is the piece a promoting pawn becomes
            // nineteen times in twenty, so it carries stock's own mark for the
            // answer a reader probably wants. Nothing on the ordinary row is
            // emphasised, because none of the three is a commit.
            filled: control == Control::Promote(Kind::Queen),
        });
    }

    Ok(Layout {
        w,
        h,
        board_x,
        board_y,
        square,
        controls: caps,
        message,
        moves,
        controls_beside,
    })
}

/// The controls a game that is being played shows.
pub const PLAYING: [Control; 3] = [Control::Undo, Control::Strength, Control::NewGame];

/// The controls a promoting pawn shows instead, in the order a reader wants
/// them: the queen first, and the knight last but present, because
/// underpromotion to a knight is the one that mates.
pub const PROMOTING: [Control; 4] = [
    Control::Promote(Kind::Queen),
    Control::Promote(Kind::Rook),
    Control::Promote(Kind::Bishop),
    Control::Promote(Kind::Knight),
];

/// Which way round the letters and numbers go round the board.
///
/// Drawn by the .slint from this, rather than typed into it, for the file's
/// own rule: a board that had its own opinion about which end file a is at
/// would be a board that can disagree with `square_rect`.
pub fn file_letters() -> Vec<String> {
    (0..8).map(|f| ((b'a' + f) as char).to_string()).collect()
}

/// Top to bottom, which is 8 down to 1.
pub fn rank_numbers() -> Vec<String> {
    (0..8).rev().map(|r| ((b'1' + r) as char).to_string()).collect()
}

/// Is this square the dark one? a1 is dark, which is the one fact everybody
/// checks a drawn board against.
///
/// The panel is two levels, so a dark square is not grey: it is a hairline
/// frame and a paper ground like every other square, with a small ink mark in
/// its corner. `ui/chess.slint` draws that; this says which squares get one.
pub fn is_dark(sq: u8) -> bool {
    let file = sq % 8;
    let rank = sq / 8;
    (file + rank) % 2 == 0
}

/// The one place a colour becomes the words under the board.
pub fn side_word(c: Colour) -> &'static str {
    c.as_str()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chessengine::Strength;

    /// The panel's two surfaces, in the coordinates the app is handed them in.
    /// `libra2-calculator/src/calcpad.rs`'s own pair.
    const PORTRAIT: (i32, i32) = (1264, 1680);
    const LANDSCAPE: (i32, i32) = (1680, 1264);

    fn both() -> [(i32, i32); 2] {
        [PORTRAIT, LANDSCAPE]
    }

    fn at(s: (i32, i32)) -> Layout {
        lay_out(s.0, s.1, &PLAYING, Strength::Steady).expect("the panel's own surface")
    }

    #[test]
    fn the_panel_lays_out_both_ways_up() {
        for s in both() {
            let l = at(s);
            assert_eq!(l.controls.len(), 3, "{s:?}");
            assert!(l.square > 0, "{s:?}");
            assert!(l.board_y >= HEAD, "{s:?} draws the board over the title");
            assert!(
                l.board_x + 8 * l.square <= s.0,
                "{s:?} runs the board off the right of the glass"
            );
            assert!(
                l.board_y + 8 * l.square <= s.1,
                "{s:?} runs the board off the foot of the glass"
            );
        }
    }

    #[test]
    fn the_portrait_puts_the_controls_under_the_board_and_the_landscape_beside_it() {
        let p = at(PORTRAIT);
        assert!(!p.controls_beside);
        // Under: every control shares a top edge and they tile the width.
        let top = p.controls[0].y;
        assert!(p.controls.iter().all(|c| c.y == top));
        assert_eq!(p.controls[0].hx, 0);
        let last = p.controls.last().unwrap();
        assert_eq!(last.hx + last.hw, PORTRAIT.0);
        assert!(top > p.board_y + 8 * p.square, "the controls are below the board");

        let l = at(LANDSCAPE);
        assert!(l.controls_beside);
        // Beside: every control shares a left edge and they stack.
        let left = l.controls[0].x;
        assert!(l.controls.iter().all(|c| c.x == left));
        assert!(left > l.board_x + 8 * l.square, "the controls are right of the board");
        let last = l.controls.last().unwrap();
        assert_eq!(last.hy + last.hh, LANDSCAPE.1);
    }

    #[test]
    fn the_board_is_square_on_both_surfaces() {
        for s in both() {
            let l = at(s);
            for sq in 0..64u8 {
                let r = l.square_rect(sq);
                assert_eq!(r.w, l.square, "{s:?} square {sq}");
                assert_eq!(r.h, l.square, "{s:?} square {sq}");
            }
        }
    }

    #[test]
    fn the_squares_tile_the_board_with_no_gap_and_no_overlap() {
        for s in both() {
            let l = at(s);
            for a in 0..64u8 {
                let ra = l.square_rect(a);
                for b in (a + 1)..64 {
                    let rb = l.square_rect(b);
                    let apart = ra.x + ra.w <= rb.x
                        || rb.x + rb.w <= ra.x
                        || ra.y + ra.h <= rb.y
                        || rb.y + rb.h <= ra.y;
                    assert!(apart, "{s:?} squares {a} and {b} overlap");
                }
            }
            // And the eight files and eight ranks account for the whole board.
            assert_eq!(l.square_rect(0).x, l.board_x);
            assert_eq!(l.square_rect(7).x + l.square, l.board_x + 8 * l.square);
            assert_eq!(l.square_rect(56).y, l.board_y);
            assert_eq!(l.square_rect(0).y + l.square, l.board_y + 8 * l.square);
        }
    }

    #[test]
    fn white_is_at_the_bottom_and_file_a_is_at_the_left() {
        for s in both() {
            let l = at(s);
            // a1 bottom left, h1 bottom right, a8 top left, h8 top right.
            let a1 = l.square_rect(0);
            let h1 = l.square_rect(7);
            let a8 = l.square_rect(56);
            let h8 = l.square_rect(63);
            assert_eq!(a1.x, a8.x, "{s:?} the a file is one column");
            assert!(h1.x > a1.x, "{s:?} h is to the right of a");
            assert!(a8.y < a1.y, "{s:?} the eighth rank is above the first");
            assert_eq!(h8.y, a8.y);
        }
    }

    #[test]
    fn every_square_centre_hits_its_own_square_and_no_other() {
        for s in both() {
            let l = at(s);
            for sq in 0..64u8 {
                let r = l.square_rect(sq);
                assert_eq!(
                    l.hit_square(r.x + r.w / 2, r.y + r.h / 2),
                    Some(sq),
                    "{s:?} square {sq}"
                );
            }
        }
    }

    #[test]
    fn the_targets_of_the_outer_ring_reach_every_bezel_they_are_against() {
        for s in both() {
            let l = at(s);
            for sq in 0..64u8 {
                let t = l.square_target(sq);
                // Nothing is ever left of the board or above it.
                if sq % 8 == 0 {
                    assert_eq!(t.x, 0, "{s:?} square {sq} leaves a dead strip at the left");
                }
                if sq / 8 == 7 {
                    assert_eq!(t.y, HEAD, "{s:?} square {sq} does not take the air above it");
                }
                // And the right is a bezel only when the controls are under
                // the board rather than beside it.
                if sq % 8 == 7 && !l.controls_beside {
                    assert_eq!(t.x + t.w, s.0, "{s:?} square {sq} stops short of the right");
                }
            }
            // A tap in the very corner of the glass under the title is a8's.
            assert_eq!(l.hit_square(0, HEAD), Some(56));
            if !l.controls_beside {
                assert_eq!(l.hit_square(s.0 - 1, HEAD), Some(63));
            }
        }
    }

    #[test]
    fn a_piece_fits_the_square_it_is_drawn_in_on_both_surfaces() {
        for (surface, ink) in [(PORTRAIT, PIECE_INK_TALL), (LANDSCAPE, PIECE_INK_WIDE)] {
            let l = at(surface);
            // The centered paper backing occupies 72% of a square. Leave
            // at least three clear pixels above and below the tallest glyph.
            assert!(ink + 6 <= l.square * 72 / 100);
        }
    }

    #[test]
    fn no_two_square_targets_share_a_pixel() {
        for s in both() {
            let l = at(s);
            for a in 0..64u8 {
                let ra = l.square_target(a);
                for b in (a + 1)..64 {
                    let rb = l.square_target(b);
                    let apart = ra.x + ra.w <= rb.x
                        || rb.x + rb.w <= ra.x
                        || ra.y + ra.h <= rb.y
                        || rb.y + rb.h <= ra.y;
                    assert!(apart, "{s:?} targets {a} and {b} overlap");
                }
            }
        }
    }

    #[test]
    fn no_square_target_reaches_a_control() {
        for s in both() {
            let l = at(s);
            for sq in 0..64u8 {
                let t = l.square_target(sq);
                for c in &l.controls {
                    let apart = t.x + t.w <= c.hx
                        || c.hx + c.hw <= t.x
                        || t.y + t.h <= c.hy
                        || c.hy + c.hh <= t.y;
                    assert!(apart, "{s:?} square {sq} overlaps the {:?} control", c.control);
                }
            }
        }
    }

    #[test]
    fn every_control_target_is_at_least_what_a_finger_needs() {
        for s in both() {
            for controls in [&PLAYING[..], &PROMOTING[..]] {
                let l = lay_out(s.0, s.1, controls, Strength::Steady).expect("both surfaces");
                for c in &l.controls {
                    assert!(
                        c.hw >= EDGE_MIN && c.hh >= EDGE_MIN,
                        "{s:?} {:?} is {}x{}",
                        c.control,
                        c.hw,
                        c.hh
                    );
                }
            }
        }
    }

    #[test]
    fn every_control_answers_at_its_own_centre() {
        for s in both() {
            for controls in [&PLAYING[..], &PROMOTING[..]] {
                let l = lay_out(s.0, s.1, controls, Strength::Steady).expect("both surfaces");
                for (i, c) in l.controls.iter().enumerate() {
                    assert_eq!(
                        l.hit_control(c.x + c.w / 2, c.y + c.h / 2),
                        Some(i),
                        "{s:?} control {i}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_promotion_row_emphasises_the_queen_and_nothing_else() {
        for s in both() {
            let l = lay_out(s.0, s.1, &PROMOTING, Strength::Steady).expect("both surfaces");
            let filled: Vec<&Cap> = l.controls.iter().filter(|c| c.filled).collect();
            assert_eq!(filled.len(), 1, "{s:?}");
            assert_eq!(filled[0].control, Control::Promote(Kind::Queen));
            assert_eq!(filled[0].label, "Queen");
            // All four are offered, and the knight is one of them.
            let words: Vec<&str> = l.controls.iter().map(|c| c.label.as_str()).collect();
            assert_eq!(words, vec!["Queen", "Rook", "Bishop", "Knight"]);
        }
        // And nothing on the ordinary row is emphasised.
        for s in both() {
            assert!(at(s).controls.iter().all(|c| !c.filled), "{s:?}");
        }
    }

    #[test]
    fn the_strength_control_says_which_strength_it_is() {
        for st in Strength::ALL {
            let l = lay_out(1264, 1680, &PLAYING, st).expect("the portrait");
            let strength = l
                .controls
                .iter()
                .find(|c| c.control == Control::Strength)
                .expect("a strength control");
            assert_eq!(strength.label, st.as_str());
        }
    }

    #[test]
    fn a_surface_this_screen_cannot_take_is_refused_in_a_sentence() {
        let e = lay_out(1264, 400, &PLAYING, Strength::Steady).expect_err("400 px is no board");
        assert!(e.contains("not a board"), "{e}");
        let e = lay_out(1264, 1680, &[], Strength::Steady).expect_err("no controls is no way out");
        assert!(e.contains("no way out"), "{e}");
    }

    #[test]
    fn a1_is_the_dark_square_every_reader_checks() {
        assert!(is_dark(0), "a1 is dark");
        assert!(!is_dark(1), "b1 is light");
        assert!(!is_dark(56), "a8 is light");
        assert!(is_dark(63), "h8 is dark");
        // Thirty-two of each, which is the only other thing worth asserting
        // about a chequer.
        assert_eq!((0..64u8).filter(|&sq| is_dark(sq)).count(), 32);
    }

    #[test]
    fn the_letters_and_numbers_run_the_way_the_board_is_drawn() {
        assert_eq!(file_letters(), vec!["a", "b", "c", "d", "e", "f", "g", "h"]);
        assert_eq!(rank_numbers(), vec!["8", "7", "6", "5", "4", "3", "2", "1"]);
        assert_eq!(side_word(Colour::White), "White");
        assert_eq!(side_word(Colour::Black), "Black");
    }

    #[test]
    fn the_sentence_and_the_move_list_are_on_the_page_and_over_nothing() {
        for s in both() {
            let l = at(s);
            for b in [l.message, l.moves] {
                assert!(b.x >= 0 && b.y >= HEAD, "{s:?} {b:?} is off the page");
                assert!(b.x + b.w <= s.0 && b.y + b.h <= s.1, "{s:?} {b:?} runs off the glass");
            }
            // Neither is over the board.
            for b in [l.message, l.moves] {
                let over = b.x < l.board_x + 8 * l.square
                    && b.x + b.w > l.board_x
                    && b.y < l.board_y + 8 * l.square
                    && b.y + b.h > l.board_y;
                assert!(!over, "{s:?} {b:?} is drawn over the board");
            }
        }
    }
}

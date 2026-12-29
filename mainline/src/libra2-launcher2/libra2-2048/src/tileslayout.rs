//! Where the board, the scores and the control are (round 41b).
//!
//! `libra2-ui/src/keyboard.rs`'s rule and `libra2-calculator/src/calcpad.rs`'s use of it: the
//! .slint owns no geometry, every rectangle arrives in a model computed here,
//! `cargo test` walks them and `libra2-hittest/src/main.rs` taps their centres.
//!
//! # There is one control, and that is the point
//!
//! 2048 is played by swiping and by nothing else. The only thing this app has
//! to offer that is not a swipe is a new game, so there is one cap on the
//! glass and the rest of the page is the board. An Undo would be the obvious
//! second one and it is deliberately absent: 2048 with an undo is a different
//! game, because the whole of the difficulty is that a bad swipe cannot be
//! taken back.
//!
//! # Both ways up
//!
//! The board is square, so the same argument the Chess and Sudoku layouts make
//! applies: the portrait puts the scores over the board and the control under
//! it; the landscape puts the board on the left and the scores and the control
//! in a rail beside it.

use crate::tilesboard::{CELLS, SIDE as BOARD_SIDE};

/// The gap between the board and the bezel. The board's own 52.
pub const SIDE: i32 = 52;
/// The air around things. The board's own.
pub const PAD: i32 = 20;
/// The shared AppHeader rule.
pub const HEAD: i32 = 223;
/// `keyboard::EDGE_MIN`.
pub const EDGE_MIN: i32 = 101;
/// A row of caps.
pub const ROW_H: i32 = 130;
/// The score and the best, side by side.
pub const SCORE_H: i32 = 72;
/// The sentence under the board.
pub const MESSAGE_H: i32 = 56;

/// What a control does. One of them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    NewGame,
}

/// The controls, in the order they are drawn.
pub const CONTROLS: [Control; 1] = [Control::NewGame];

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
    pub board_x: i32,
    pub board_y: i32,
    pub cell: i32,
    pub caps: Vec<Cap>,
    pub score: Box,
    pub best: Box,
    pub message: Box,
    pub caps_beside: bool,
}

impl Layout {
    /// Where a tile is drawn. `i` is the board's own numbering, 0 top left.
    pub fn tile_rect(&self, i: usize) -> Box {
        let (r, c) = (i / BOARD_SIDE, i % BOARD_SIDE);
        Box {
            x: self.board_x + c as i32 * self.cell,
            y: self.board_y + r as i32 * self.cell,
            w: self.cell,
            h: self.cell,
        }
    }

    /// The whole board, which is the one region a swipe is read on.
    ///
    /// A TILE HAS NO TOUCH TARGET OF ITS OWN, and that is the difference from
    /// the other two games in this round: nothing here is tapped. The board is
    /// one area, a finger going down and coming up somewhere else on it is a
    /// swipe, and `libra2-2048/src/tilesboard.rs::swipe_of` turns the difference into a
    /// direction. Sixteen targets would be sixteen ways to do nothing.
    pub fn board(&self) -> Box {
        let side = self.cell * BOARD_SIDE as i32;
        Box { x: self.board_x, y: self.board_y, w: side, h: side }
    }

    /// Is this point somewhere a swipe may start or end?
    ///
    /// The board grown onto every bezel it is against, which is the same rule
    /// every touch target in this UI follows and matters more here: a swipe
    /// starts with a finger landing, and a finger landing at the edge of the
    /// glass is exactly how a person swipes.
    pub fn swipe_area(&self) -> Box {
        // NEVER OVER THE CONTROL, which is the one thing on this page that is
        // tapped: the area stops where the control's own target starts, and
        // which edge that is depends on which way up the device is.
        let y = HEAD;
        if self.caps_beside {
            let right = self.caps.iter().map(|c| c.hx).min().unwrap_or(self.w);
            Box { x: 0, y, w: right, h: self.h - y }
        } else {
            let bottom = self.caps.iter().map(|c| c.hy).min().unwrap_or(self.h);
            Box { x: 0, y, w: self.w, h: bottom - y }
        }
    }

    pub fn in_swipe_area(&self, x: i32, y: i32) -> bool {
        let a = self.swipe_area();
        x >= a.x && x < a.x + a.w && y >= a.y && y < a.y + a.h
    }

    pub fn hit_cap(&self, x: i32, y: i32) -> Option<usize> {
        self.caps
            .iter()
            .position(|c| x >= c.hx && x < c.hx + c.hw && y >= c.hy && y < c.hy + c.hh)
    }

    /// How far a finger has to travel before it is a swipe rather than a tap.
    ///
    /// ONE TILE. A swipe is at least as long as the thing it moves, which is a
    /// fact about this panel rather than a number somebody liked: a finger
    /// resting on the glass shifts a few pixels and a finger that meant to
    /// move a board crosses a tile.
    pub fn least_swipe(&self) -> i32 {
        self.cell
    }
}

/// The word on a control.
pub fn label_of(control: Control) -> String {
    match control {
        Control::NewGame => "New game".to_string(),
    }
}

/// Lay the screen out. `Err` is one sentence.
pub fn lay_out(w: i32, h: i32) -> Result<Layout, String> {
    let caps_beside = w > h;

    let (cell, board_x, board_y, score, best, message, cap_area) = if caps_beside {
        let room = h - HEAD - 2 * PAD - MESSAGE_H;
        let cell = room / BOARD_SIDE as i32;
        let side = cell * BOARD_SIDE as i32;
        let board_x = SIDE;
        let board_y = HEAD + PAD;
        let message = Box { x: board_x, y: board_y + side + PAD, w: side, h: MESSAGE_H };
        let rail_x = board_x + side + 2 * PAD;
        let rail_w = w - rail_x - SIDE;
        if rail_w < EDGE_MIN {
            return Err(format!(
                "a {w}x{h} surface leaves {rail_w} px beside the board, which is under the \
                 {EDGE_MIN} px a finger needs"
            ));
        }
        let score = Box { x: rail_x, y: board_y, w: rail_w, h: SCORE_H };
        let best = Box { x: rail_x, y: board_y + SCORE_H + PAD, w: rail_w, h: SCORE_H };
        let caps = Box {
            x: rail_x,
            y: h - PAD - ROW_H,
            w: rail_w,
            h: ROW_H,
        };
        (cell, board_x, board_y, score, best, message, caps)
    } else {
        let caps = Box { x: 0, y: h - ROW_H, w, h: ROW_H };
        let message =
            Box { x: SIDE, y: caps.y - PAD - MESSAGE_H, w: w - 2 * SIDE, h: MESSAGE_H };
        // The two scores share the line under the title, half each.
        let half = (w - 2 * SIDE) / 2;
        let score = Box { x: SIDE, y: HEAD + PAD, w: half, h: SCORE_H };
        let best = Box { x: SIDE + half, y: HEAD + PAD, w: half, h: SCORE_H };
        let top = score.y + SCORE_H + PAD;
        let room = (message.y - PAD - top).min(w - 2 * SIDE);
        let cell = room / BOARD_SIDE as i32;
        let side = cell * BOARD_SIDE as i32;
        (cell, (w - side) / 2, top, score, best, message, caps)
    };

    if cell < EDGE_MIN {
        return Err(format!("a {w}x{h} surface gives a {cell} px tile, which is not a board"));
    }

    let n = CONTROLS.len() as i32;
    let mut caps = Vec::with_capacity(CONTROLS.len());
    for (i, &control) in CONTROLS.iter().enumerate() {
        let i = i as i32;
        let (x, y, cw, ch) = if caps_beside {
            let ch = cap_area.h / n;
            (cap_area.x, cap_area.y + i * ch, cap_area.w, ch)
        } else {
            let cw = cap_area.w / n;
            (cap_area.x + i * cw, cap_area.y, cw, cap_area.h)
        };
        // The target grows onto every bezel this cap is against, which for a
        // single control across the foot is three of them.
        let (hx, hw) = if caps_beside { (x, w - x) } else { (0, w) };
        let hh = h - y;
        caps.push(Cap {
            control,
            x,
            y,
            w: cw,
            h: ch,
            hx,
            hy: y,
            hw,
            hh,
            label: label_of(control),
            // NOTHING HERE IS EMPHASISED. Stock's filled cap means "this is
            // the commit" or "this modifier is on", and a new game is neither.
            filled: false,
        });
        if hw < EDGE_MIN || hh < EDGE_MIN {
            return Err(format!(
                "a {w}x{h} surface gives the {control:?} cap a {hw}x{hh} target, which is under \
                 the {EDGE_MIN} px a finger needs"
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
        score,
        best,
        message,
        caps_beside,
    })
}

/// How many cells the board has, so the view has one place to ask.
pub const TILES: usize = CELLS;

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
            assert_eq!(l.caps.len(), 1);
            assert!(l.cell >= EDGE_MIN, "{s:?} gave a {} px tile", l.cell);
            assert!(l.board_y >= HEAD, "{s:?} draws the board over the title");
            assert!(l.board_x + 4 * l.cell <= s.0, "{s:?} runs off the right");
            assert!(l.board_y + 4 * l.cell <= s.1, "{s:?} runs off the foot");
        }
    }

    #[test]
    fn the_portrait_puts_the_control_under_the_board_and_the_landscape_beside_it() {
        let p = at(PORTRAIT);
        assert!(!p.caps_beside);
        assert!(p.caps[0].y > p.board_y + 4 * p.cell);
        assert_eq!(p.caps[0].hx, 0);
        assert_eq!(p.caps[0].hx + p.caps[0].hw, PORTRAIT.0);
        assert_eq!(p.caps[0].hy + p.caps[0].hh, PORTRAIT.1);
        // The two scores share the line under the title.
        assert_eq!(p.score.y, p.best.y);
        assert!(p.best.x > p.score.x);

        let l = at(LANDSCAPE);
        assert!(l.caps_beside);
        assert!(l.caps[0].x > l.board_x + 4 * l.cell, "the rail is right of the board");
        assert!(l.best.y > l.score.y, "the scores stack in the rail");
    }

    #[test]
    fn the_tiles_are_square_and_tile_the_board() {
        for s in both() {
            let l = at(s);
            for i in 0..TILES {
                let r = l.tile_rect(i);
                assert_eq!(r.w, l.cell);
                assert_eq!(r.h, l.cell);
            }
            for a in 0..TILES {
                let ra = l.tile_rect(a);
                for b in (a + 1)..TILES {
                    let rb = l.tile_rect(b);
                    let apart = ra.x + ra.w <= rb.x
                        || rb.x + rb.w <= ra.x
                        || ra.y + ra.h <= rb.y
                        || rb.y + rb.h <= ra.y;
                    assert!(apart, "{s:?} tiles {a} and {b} overlap");
                }
            }
            let b = l.board();
            assert_eq!(b.w, 4 * l.cell);
            assert_eq!(b.h, 4 * l.cell);
            assert_eq!(l.tile_rect(0).x, b.x);
            assert_eq!(l.tile_rect(TILES - 1).x + l.cell, b.x + b.w);
        }
    }

    #[test]
    fn the_swipe_area_covers_the_board_and_never_the_control() {
        for s in both() {
            let l = at(s);
            let b = l.board();
            // Every corner of the board is somewhere a swipe may start.
            for (x, y) in [
                (b.x, b.y),
                (b.x + b.w - 1, b.y),
                (b.x, b.y + b.h - 1),
                (b.x + b.w - 1, b.y + b.h - 1),
            ] {
                assert!(l.in_swipe_area(x, y), "{s:?} ({x},{y}) is on the board");
            }
            // And no point of the control is.
            let c = &l.caps[0];
            for (x, y) in [
                (c.hx, c.hy),
                (c.hx + c.hw - 1, c.hy),
                (c.hx + c.hw / 2, c.hy + c.hh - 1),
            ] {
                assert!(!l.in_swipe_area(x, y), "{s:?} ({x},{y}) is on the control");
            }
            // The bezel beside the board is, which is the whole point of
            // growing the area rather than using the board itself.
            assert!(l.in_swipe_area(0, b.y + b.h / 2), "{s:?} the left bezel");
        }
    }

    #[test]
    fn the_control_answers_at_its_own_centre_and_is_big_enough_for_a_finger() {
        for s in both() {
            let l = at(s);
            let c = &l.caps[0];
            assert_eq!(l.hit_cap(c.x + c.w / 2, c.y + c.h / 2), Some(0), "{s:?}");
            assert!(c.hw >= EDGE_MIN && c.hh >= EDGE_MIN, "{s:?} {}x{}", c.hw, c.hh);
            assert_eq!(c.label, "New game");
            assert!(!c.filled, "nothing on this page is emphasised");
        }
    }

    #[test]
    fn a_swipe_has_to_cross_a_tile_before_it_is_one() {
        for s in both() {
            let l = at(s);
            assert_eq!(l.least_swipe(), l.cell);
            assert!(l.least_swipe() >= EDGE_MIN, "{s:?}");
        }
    }

    #[test]
    fn the_words_are_on_the_page_and_over_nothing() {
        for s in both() {
            let l = at(s);
            let b = l.board();
            for (name, r) in [("score", l.score), ("best", l.best), ("message", l.message)] {
                assert!(r.x >= 0 && r.y >= HEAD, "{s:?} the {name} is off the page");
                assert!(r.x + r.w <= s.0 && r.y + r.h <= s.1, "{s:?} the {name} runs off");
                let over = r.x < b.x + b.w && r.x + r.w > b.x && r.y < b.y + b.h && r.y + r.h > b.y;
                assert!(!over, "{s:?} the {name} is drawn over the board");
                let c = &l.caps[0];
                let on_cap = r.x < c.hx + c.hw
                    && r.x + r.w > c.hx
                    && r.y < c.hy + c.hh
                    && r.y + r.h > c.hy;
                assert!(!on_cap, "{s:?} the {name} is drawn over the control");
            }
            assert_ne!(l.score, l.best, "two boxes and not one");
        }
    }

    #[test]
    fn a_surface_this_screen_cannot_take_is_refused_in_a_sentence() {
        let e = lay_out(1264, 700).expect_err("700 px is no board");
        assert!(e.contains("not a board"), "{e}");
        let e = lay_out(500, 1680).expect_err("500 px is too narrow");
        assert!(e.contains("not a board") || e.contains("a finger needs"), "{e}");
    }
}

//! Where the grid, the digits and the controls are, on either surface (41b).
//!
//! # One definition, and it is this one
//!
//! `libra2-ui/src/keyboard.rs`'s rule and `libra2-calculator/src/calcpad.rs`'s use of it: the
//! .slint owns no geometry, every rectangle arrives in a model computed here,
//! `cargo test` walks them and `libra2-hittest/src/main.rs` taps their centres.
//!
//! # The nine-key board is round 7's band with nine keys on it
//!
//! The brief asks for the digits to be entered "through a nine-key board in
//! the round 7 register", and that is what this is: nine caps drawn by
//! `ui/keyboard.slint`'s own `KeyCaps`, no borders, no backgrounds, a press
//! reverses the ink, and the one cap that is emphasised is the pencil control
//! when pencil is on, which is the board's own mark for a modifier that is
//! latched.
//!
//! # Both ways up, and the arrangement changes rather than the numbers
//!
//! A sudoku grid is square, exactly as a chess board is, so the same argument
//! applies: the portrait puts the digits and the controls in two rows under
//! the grid, and the landscape puts the digits in their own three by three
//! block beside it with the controls stacked below them. Nine digits in a
//! three by three block are the shape of a sudoku box, which is a thing a
//! reader recognises, and nine across a landscape rail would be nine keys 70
//! px wide.

use crate::sudokugen::Level;
use crate::sudokugrid::{CELLS, N};

/// The gap between the grid and the bezel. The board's own 52.
pub const SIDE: i32 = 52;

/// The air between the grid and what is under or beside it. The board's own.
pub const PAD: i32 = 20;

/// The shared AppHeader rule.
pub const HEAD: i32 = 223;

/// The smallest touch target this app is allowed to produce.
/// `keyboard::EDGE_MIN`.
pub const EDGE_MIN: i32 = 101;

/// A row of keys. The Calculator's cap is 150 and the board's is 120; this is
/// between them, because there are two rows here and the grid above them wants
/// every pixel it can get.
pub const ROW_H: i32 = 130;

/// The sentence under the grid.
pub const MESSAGE_H: i32 = 56;

/// What a control does.
///
/// FIVE, AND ALL FIVE ARE ALWAYS THERE. Nothing appears, nothing disappears
/// and nothing is greyed: Check on an empty grid finds nothing wrong and says
/// so, and Erase on an empty cell does nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    /// A digit makes a note rather than an answer.
    Pencil,
    /// Mark what is wrong.
    Check,
    /// Take the chosen cell back to empty.
    Erase,
    /// A new puzzle at the next level up.
    Level,
    /// A new puzzle at this level.
    NewPuzzle,
}

/// The five, in the order they are drawn.
pub const CONTROLS: [Control; 5] =
    [Control::Pencil, Control::Check, Control::Erase, Control::Level, Control::NewPuzzle];

/// What a cap is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Digit(u8),
    Control(Control),
}

/// One cap, laid out. `libra2-chess/src/chesslayout.rs::Cap`'s shape.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cap {
    pub key: Key,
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
    pub grid_x: i32,
    pub grid_y: i32,
    /// One cell of the grid.
    pub cell: i32,
    /// THE NINE DIGITS FIRST AND THE FIVE CONTROLS AFTER THEM, in one list,
    /// because `ui/keyboard.slint`'s `KeyCaps` draws one model and a screen
    /// with two of them would be two repeaters with two sets of indices for
    /// one tap to be reported through.
    pub caps: Vec<Cap>,
    pub message: Box,
    /// True when the digits and the controls are down the right-hand side,
    /// which is the landscape.
    pub caps_beside: bool,
}

/// How many caps are digits. Everything after them is a control.
pub const DIGITS: usize = 9;

impl Layout {
    /// Where a cell is drawn. `i` is the grid's own numbering, 0 top left.
    pub fn cell_rect(&self, i: usize) -> Box {
        let (r, c) = (i / N, i % N);
        Box {
            x: self.grid_x + c as i32 * self.cell,
            y: self.grid_y + r as i32 * self.cell,
            w: self.cell,
            h: self.cell,
        }
    }

    /// Where a cell is TAPPED, which is the cell grown onto the bezel wherever
    /// the grid is against one AND THERE IS NOTHING IN THE WAY.
    ///
    /// Nothing is ever left of the grid or above it, so those two grow on both
    /// surfaces. The right is a bezel only in the portrait: in the landscape
    /// the keys are down that side, and a cell that grew under them would be a
    /// digit that stopped working when the device was turned.
    pub fn cell_target(&self, i: usize) -> Box {
        let rect = self.cell_rect(i);
        let (r, c) = (i / N, i % N);
        let x = if c == 0 { 0 } else { rect.x };
        let right = if c == N - 1 {
            if self.caps_beside {
                rect.x + rect.w + PAD / 2
            } else {
                self.w
            }
        } else {
            rect.x + rect.w
        };
        let y = if r == 0 { HEAD } else { rect.y };
        // The bottom row grows down into half the air below the grid, and
        // never onto what is under it.
        let bottom = if r == N - 1 { rect.y + rect.h + PAD / 2 } else { rect.y + rect.h };
        Box { x, y, w: right - x, h: bottom - y }
    }

    pub fn hit_cell(&self, x: i32, y: i32) -> Option<usize> {
        (0..CELLS).find(|&i| {
            let t = self.cell_target(i);
            x >= t.x && x < t.x + t.w && y >= t.y && y < t.y + t.h
        })
    }

    pub fn hit_cap(&self, x: i32, y: i32) -> Option<usize> {
        self.caps
            .iter()
            .position(|c| x >= c.hx && x < c.hx + c.hw && y >= c.hy && y < c.hy + c.hh)
    }

    /// Which of the three boxes across and down this cell is in, so the .slint
    /// can draw the heavier rule between them without owning any geometry.
    pub fn is_box_edge(i: usize) -> (bool, bool) {
        let (r, c) = (i / N, i % N);
        (c % 3 == 0 && c != 0, r % 3 == 0 && r != 0)
    }
}

/// The word on a control.
pub fn label_of(control: Control, level: Level) -> String {
    match control {
        Control::Pencil => "Pencil".to_string(),
        Control::Check => "Check".to_string(),
        Control::Erase => "Erase".to_string(),
        // The level control says which level it is, so a reader looking at it
        // knows what they are playing; pressing it is how they find out that
        // it moves on.
        Control::Level => level.as_str().to_string(),
        Control::NewPuzzle => "New".to_string(),
    }
}

/// Lay the screen out.
///
/// `Err` is a surface this screen cannot be drawn on, said in one sentence.
pub fn lay_out(w: i32, h: i32, level: Level, pencil: bool) -> Result<Layout, String> {
    let caps_beside = w > h;

    let (cell, grid_x, grid_y, message, digit_area, control_area) = if caps_beside {
        // The grid takes the height it is given, and the rail takes what is
        // left across.
        let cell = (h - HEAD - 2 * PAD - MESSAGE_H) / N as i32;
        let side = cell * N as i32;
        let grid_x = SIDE;
        let grid_y = HEAD + PAD;
        let message = Box { x: grid_x, y: grid_y + side + PAD, w: side, h: MESSAGE_H };
        let rail_x = grid_x + side + 2 * PAD;
        let rail_w = w - rail_x - SIDE;
        let rail_top = grid_y;
        let rail_h = h - rail_top - PAD;
        // EIGHT ROWS IN THE RAIL: three of digits and five of controls, so
        // both blocks are on one pitch and the rail reads as one column.
        let row = rail_h / 8;
        let digits = Box { x: rail_x, y: rail_top, w: rail_w, h: row * 3 };
        let controls =
            Box { x: rail_x, y: rail_top + row * 3, w: rail_w, h: rail_h - row * 3 };
        (cell, grid_x, grid_y, message, digits, controls)
    } else {
        // Placed from the foot up, because the two rows of keys and the
        // sentence are what the grid has to fit above.
        let controls = Box { x: 0, y: h - ROW_H, w, h: ROW_H };
        let digits = Box { x: 0, y: h - 2 * ROW_H, w, h: ROW_H };
        let message =
            Box { x: SIDE, y: digits.y - PAD - MESSAGE_H, w: w - 2 * SIDE, h: MESSAGE_H };
        let top = HEAD + PAD;
        let room = (message.y - PAD - top).min(w - 2 * SIDE);
        let cell = room / N as i32;
        let side = cell * N as i32;
        let grid_x = (w - side) / 2;
        (cell, grid_x, top, message, digits, controls)
    };

    if cell < EDGE_MIN / 2 {
        return Err(format!("a {w}x{h} surface gives a {cell} px cell, which is not a grid"));
    }

    let mut caps = Vec::with_capacity(DIGITS + CONTROLS.len());

    // The digits. Nine across the portrait's row, and a three by three block
    // in the landscape's rail, which is the shape of a sudoku box.
    for d in 0..DIGITS {
        let v = d as u8 + 1;
        let (x, y, cw, ch) = if caps_beside {
            let cw = digit_area.w / 3;
            let ch = digit_area.h / 3;
            (
                digit_area.x + (d % 3) as i32 * cw,
                digit_area.y + (d / 3) as i32 * ch,
                cw,
                ch,
            )
        } else {
            let cw = digit_area.w / DIGITS as i32;
            (digit_area.x + d as i32 * cw, digit_area.y, cw, digit_area.h)
        };
        let (hx, hw) = grow_across(x, cw, w, caps_beside, d % if caps_beside { 3 } else { 9 },
            if caps_beside { 3 } else { 9 });
        caps.push(Cap {
            key: Key::Digit(v),
            x,
            y,
            w: cw,
            h: ch,
            hx,
            hy: y,
            hw,
            hh: ch,
            label: v.to_string(),
            filled: false,
        });
    }

    // The controls.
    let n = CONTROLS.len() as i32;
    for (i, &control) in CONTROLS.iter().enumerate() {
        let i = i as i32;
        let (x, y, cw, ch) = if caps_beside {
            let ch = control_area.h / n;
            (control_area.x, control_area.y + i * ch, control_area.w, ch)
        } else {
            let cw = control_area.w / n;
            (control_area.x + i * cw, control_area.y, cw, control_area.h)
        };
        let (hx, hw) = if caps_beside {
            (x, w - x)
        } else {
            grow_across(x, cw, w, false, i as usize, n as usize)
        };
        // The foot of the glass belongs to the last row either way.
        let hh = if caps_beside {
            if i == n - 1 {
                h - y
            } else {
                ch
            }
        } else {
            h - y
        };
        caps.push(Cap {
            key: Key::Control(control),
            x,
            y,
            w: cw,
            h: ch,
            hx,
            hy: y,
            hw,
            hh,
            label: label_of(control, level),
            // ONE EMPHASISED CAP AT MOST, and it is the pencil when pencil is
            // on. That is the board's own mark for a modifier that is latched
            // (`ui/keyboard.slint`), and it is the whole of this UI's
            // vocabulary for a control that is doing something.
            filled: control == Control::Pencil && pencil,
        });
    }

    for c in &caps {
        if c.hw < EDGE_MIN || c.hh < EDGE_MIN {
            return Err(format!(
                "a {w}x{h} surface gives the {:?} cap a {}x{} target, which is under the \
                 {EDGE_MIN} px a finger needs",
                c.key, c.hw, c.hh
            ));
        }
    }

    Ok(Layout { w, h, grid_x, grid_y, cell, caps, message, caps_beside })
}

/// Grow a cap onto the left and right bezel when it is against one.
///
/// Onyx's guidance and the board's own rule: an edge control needs to be
/// BIGGER, because the hand comes at it on the slant.
fn grow_across(x: i32, cw: i32, w: i32, beside: bool, col: usize, cols: usize) -> (i32, i32) {
    if beside {
        // In the rail nothing is against the left bezel and the last column is
        // against the right one.
        if col == cols - 1 {
            (x, w - x)
        } else {
            (x, cw)
        }
    } else if col == 0 {
        (0, x + cw)
    } else if col == cols - 1 {
        (x, w - x)
    } else {
        (x, cw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PORTRAIT: (i32, i32) = (1264, 1680);
    const LANDSCAPE: (i32, i32) = (1680, 1264);

    fn both() -> [(i32, i32); 2] {
        [PORTRAIT, LANDSCAPE]
    }

    fn at(s: (i32, i32)) -> Layout {
        lay_out(s.0, s.1, Level::Steady, false).expect("the panel's own surface")
    }

    #[test]
    fn the_panel_lays_out_both_ways_up() {
        for s in both() {
            let l = at(s);
            assert_eq!(l.caps.len(), DIGITS + CONTROLS.len());
            assert!(l.cell > 0);
            assert!(l.grid_y >= HEAD, "{s:?} draws the grid over the title");
            assert!(l.grid_x + 9 * l.cell <= s.0, "{s:?} runs the grid off the glass");
            assert!(l.grid_y + 9 * l.cell <= s.1, "{s:?} runs the grid off the foot");
        }
    }

    #[test]
    fn the_portrait_puts_the_keys_under_the_grid_and_the_landscape_beside_it() {
        let p = at(PORTRAIT);
        assert!(!p.caps_beside);
        // Nine digits across one row, then five controls across another.
        let digits = &p.caps[..DIGITS];
        assert!(digits.iter().all(|c| c.y == digits[0].y));
        let controls = &p.caps[DIGITS..];
        assert!(controls.iter().all(|c| c.y == controls[0].y));
        assert!(controls[0].y > digits[0].y, "the controls are under the digits");
        assert!(digits[0].y > p.grid_y + 9 * p.cell, "and both are under the grid");

        let l = at(LANDSCAPE);
        assert!(l.caps_beside);
        // Three by three, which is the shape of a sudoku box.
        let d = &l.caps[..DIGITS];
        assert_eq!(d[0].y, d[1].y);
        assert_eq!(d[0].y, d[2].y);
        assert!(d[3].y > d[0].y);
        assert_eq!(d[0].x, d[3].x);
        assert!(d[0].x > l.grid_x + 9 * l.cell, "the rail is right of the grid");
    }

    #[test]
    fn the_grid_is_nine_by_nine_of_square_cells_and_they_tile_it() {
        for s in both() {
            let l = at(s);
            for i in 0..CELLS {
                let r = l.cell_rect(i);
                assert_eq!(r.w, l.cell);
                assert_eq!(r.h, l.cell);
            }
            for a in 0..CELLS {
                let ra = l.cell_rect(a);
                for b in (a + 1)..CELLS {
                    let rb = l.cell_rect(b);
                    let apart = ra.x + ra.w <= rb.x
                        || rb.x + rb.w <= ra.x
                        || ra.y + ra.h <= rb.y
                        || rb.y + rb.h <= ra.y;
                    assert!(apart, "{s:?} cells {a} and {b} overlap");
                }
            }
            assert_eq!(l.cell_rect(0).x, l.grid_x);
            assert_eq!(l.cell_rect(0).y, l.grid_y);
            assert_eq!(l.cell_rect(CELLS - 1).x + l.cell, l.grid_x + 9 * l.cell);
        }
    }

    #[test]
    fn every_cell_centre_hits_its_own_cell_and_no_other() {
        for s in both() {
            let l = at(s);
            for i in 0..CELLS {
                let r = l.cell_rect(i);
                assert_eq!(l.hit_cell(r.x + r.w / 2, r.y + r.h / 2), Some(i), "{s:?} cell {i}");
            }
        }
    }

    #[test]
    fn no_two_cell_targets_share_a_pixel_and_the_outer_ring_reaches_the_bezel() {
        for s in both() {
            let l = at(s);
            for a in 0..CELLS {
                let ra = l.cell_target(a);
                if a % N == 0 {
                    assert_eq!(ra.x, 0, "{s:?} cell {a} leaves a dead strip at the left");
                }
                if a % N == N - 1 && !l.caps_beside {
                    assert_eq!(ra.x + ra.w, s.0, "{s:?} cell {a} stops short of the right");
                }
                if a / N == 0 {
                    assert_eq!(ra.y, HEAD, "{s:?} cell {a} does not take the air above it");
                }
                for b in (a + 1)..CELLS {
                    let rb = l.cell_target(b);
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
    fn no_cell_target_reaches_a_cap() {
        for s in both() {
            let l = at(s);
            for i in 0..CELLS {
                let t = l.cell_target(i);
                for c in &l.caps {
                    let apart = t.x + t.w <= c.hx
                        || c.hx + c.hw <= t.x
                        || t.y + t.h <= c.hy
                        || c.hy + c.hh <= t.y;
                    assert!(apart, "{s:?} cell {i} overlaps the {:?} cap", c.key);
                }
            }
        }
    }

    #[test]
    fn every_cap_answers_at_its_own_centre_and_is_big_enough_for_a_finger() {
        for s in both() {
            let l = at(s);
            for (i, c) in l.caps.iter().enumerate() {
                assert_eq!(l.hit_cap(c.x + c.w / 2, c.y + c.h / 2), Some(i), "{s:?} cap {i}");
                assert!(c.hw >= EDGE_MIN, "{s:?} {:?} is {} px wide", c.key, c.hw);
                assert!(c.hh >= EDGE_MIN, "{s:?} {:?} is {} px tall", c.key, c.hh);
            }
        }
    }

    #[test]
    fn no_two_caps_share_a_pixel() {
        for s in both() {
            let l = at(s);
            for (i, a) in l.caps.iter().enumerate() {
                for (j, b) in l.caps.iter().enumerate().skip(i + 1) {
                    let apart = a.hx + a.hw <= b.hx
                        || b.hx + b.hw <= a.hx
                        || a.hy + a.hh <= b.hy
                        || b.hy + b.hh <= a.hy;
                    assert!(apart, "{s:?} caps {i} and {j} overlap");
                }
            }
        }
    }

    #[test]
    fn the_nine_digits_are_one_to_nine_in_order_and_then_the_five_controls() {
        for s in both() {
            let l = at(s);
            let digits: Vec<Key> = l.caps[..DIGITS].iter().map(|c| c.key).collect();
            assert_eq!(
                digits,
                (1..=9u8).map(Key::Digit).collect::<Vec<Key>>(),
                "{s:?}"
            );
            let controls: Vec<Key> =
                l.caps[DIGITS..].iter().map(|c| c.key).collect();
            assert_eq!(
                controls,
                CONTROLS.iter().map(|&c| Key::Control(c)).collect::<Vec<Key>>(),
                "{s:?}"
            );
            // And every digit draws its own number.
            for (d, cap) in l.caps[..DIGITS].iter().enumerate() {
                assert_eq!(cap.label, (d + 1).to_string());
            }
        }
    }

    #[test]
    fn the_pencil_is_the_one_cap_that_is_ever_emphasised() {
        for s in both() {
            let off = lay_out(s.0, s.1, Level::Steady, false).expect("both surfaces");
            assert!(off.caps.iter().all(|c| !c.filled), "{s:?} nothing is on");
            let on = lay_out(s.0, s.1, Level::Steady, true).expect("both surfaces");
            let filled: Vec<&Cap> = on.caps.iter().filter(|c| c.filled).collect();
            assert_eq!(filled.len(), 1, "{s:?}");
            assert_eq!(filled[0].key, Key::Control(Control::Pencil));
        }
    }

    #[test]
    fn the_level_control_says_which_level_it_is() {
        for level in Level::ALL {
            let l = lay_out(1264, 1680, level, false).expect("the portrait");
            let cap = l
                .caps
                .iter()
                .find(|c| c.key == Key::Control(Control::Level))
                .expect("a level control");
            assert_eq!(cap.label, level.as_str());
        }
    }

    #[test]
    fn the_heavier_rules_fall_between_the_boxes_and_never_at_the_edge() {
        // Down the grid: after the third and sixth column and row.
        for i in 0..CELLS {
            let (across, down) = Layout::is_box_edge(i);
            assert_eq!(across, matches!(i % N, 3 | 6), "cell {i}");
            assert_eq!(down, matches!(i / N, 3 | 6), "cell {i}");
        }
        assert_eq!(Layout::is_box_edge(0), (false, false), "the corner is the frame's job");
    }

    #[test]
    fn a_surface_this_screen_cannot_take_is_refused_in_a_sentence() {
        let e = lay_out(1264, 700, Level::Steady, false).expect_err("700 px is no grid");
        assert!(e.contains("not a grid") || e.contains("a finger needs"), "{e}");
        let e = lay_out(400, 1680, Level::Steady, false).expect_err("400 px is too narrow");
        assert!(e.contains("a finger needs") || e.contains("not a grid"), "{e}");
    }

    #[test]
    fn the_sentence_is_on_the_page_and_over_nothing() {
        for s in both() {
            let l = at(s);
            assert!(l.message.x >= 0 && l.message.y >= HEAD, "{s:?}");
            assert!(l.message.x + l.message.w <= s.0, "{s:?}");
            assert!(l.message.y + l.message.h <= s.1, "{s:?}");
            let over_grid = l.message.y < l.grid_y + 9 * l.cell
                && l.message.y + l.message.h > l.grid_y
                && l.message.x < l.grid_x + 9 * l.cell
                && l.message.x + l.message.w > l.grid_x;
            assert!(!over_grid, "{s:?} the sentence is over the grid");
            for c in &l.caps {
                let over = l.message.y < c.hy + c.hh
                    && l.message.y + l.message.h > c.hy
                    && l.message.x < c.hx + c.hw
                    && l.message.x + l.message.w > c.hx;
                assert!(!over, "{s:?} the sentence is over the {:?} cap", c.key);
            }
        }
    }
}

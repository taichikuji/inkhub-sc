//! The Calculator's keys: where each one is, and what it means (round 41a).
//!
//! # One definition, and it is this one
//!
//! `libra2-ui/src/keyboard.rs`'s rule, taken as it stands: the .slint owns no geometry
//! and every rectangle arrives in a model computed here. `ui/calculator.slint`
//! draws these rectangles, `cargo test` walks them and `libra2-hittest/src/main.rs`
//! taps their centres, so there is no second copy anywhere for a rect and its
//! meaning to disagree across.
//!
//! # The register is the board's
//!
//! Round 7's keyboard is the one grid of controls this device has, and a
//! calculator is a grid of controls, so the pad is that board's look with a
//! different table behind it: no key has a border or a background, the band is
//! separated from the display by one hairline, and exactly one key is
//! emphasised. On the board that key is the commit key; here it is the equals,
//! which is the same thing said in arithmetic. Nothing is greyed, because
//! nothing on this pad is ever unavailable.
//!
//! [`Cap`] is `keyboard::Cap`'s eight geometry fields and its four drawing
//! ones, minus the modifier latch a calculator has no use for and plus the
//! [`Key`] the press means. It is a type of its own rather than the board's
//! because `keyboard::Cap` carries `keyboard::Kind`, and a pad whose keys were
//! keyboard kinds would be a pad that had to name a letter for the equals.
//!
//! # Both ways up
//!
//! The launcher follows only the two portraits, because its pages are laid out
//! on a fixed portrait (`libra2-ui/src/orient.rs`). This app is the reader's other case:
//! there is no fixed geometry in it at all, the whole layout is arithmetic on
//! a width and a height, and so all four of the daemon's words mean something
//! here. `libra2-reader/src/app.rs` reached the same place by the same argument.

use crate::calcengine::{Key, Op};

/// The gap between the outermost column and the bezel.
///
/// The board's own 52, so the pad and the keyboard start at the same distance
/// from the edge of the glass on the same device. It is not a dead strip: the
/// outer columns' touch targets grow out over it, exactly as the board's do.
pub const SIDE: i32 = 52;

/// The air above the top row and below the bottom one. The board's own.
pub const PAD: i32 = 20;

/// Columns and rows. Four across is what a calculator has been since a
/// calculator had keys, and six down is what the four operations, the ten
/// digits, the point, the sign, the percent, the clear, the backspace, the
/// equals and the four memory keys come to.
pub const COLS: i32 = 4;
pub const ROWS: i32 = 6;

/// The tallest a pad row is allowed to be.
///
/// The board's 120 and a quarter. A calculator key is pressed harder and
/// oftener than a letter is - a reader types a file name once and a sum a
/// hundred times - and there are 24 keys here against the board's 46, so the
/// room the smaller table leaves goes into the keys rather than into the air
/// around them.
pub const ROW_H_MAX: i32 = 150;

/// What the display is left, whatever the panel is.
///
/// The shared app header ends at 223 px. The expression starts 232 px
/// above the pad; leave another 14 px clear below the header. The remaining
/// height goes to the keys, up to their existing maximum size.
pub const DISPLAY_MIN: i32 = 469;

/// The smallest touch target this pad is allowed to produce.
///
/// `keyboard::EDGE_MIN`, said again and for its own reason: Onyx's guidance is
/// 48dp at the edge of an e-ink screen, which is 101 px at this panel's
/// density, and a pad is edge-adjacent everywhere. The tests hold every box
/// here against it.
pub const EDGE_MIN: i32 = 101;

/// The board's glyph numbering, for the one mark this pad borrows.
///
/// Backspace, and it is the board's own `GLYPH_BACKSPACE`. A calculator that
/// drew its own backspace would be a second backspace on one device.
pub const GLYPH_NONE: i32 = crate::keyboard::GLYPH_NONE;
pub const GLYPH_BACKSPACE: i32 = crate::keyboard::GLYPH_BACKSPACE;

/// One key, laid out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cap {
    /// What pressing it means. The engine's own enum, so the pad and the
    /// arithmetic cannot disagree about which key this is.
    pub key: Key,

    /// The VISUAL cell: where the mark is centred and exactly what the press
    /// highlight inverts. Cells tile the band evenly.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,

    /// The TOUCH target, which is the cell grown out to the panel's edges
    /// wherever the key is against one. `keyboard::Cap` carries the argument.
    pub hx: i32,
    pub hy: i32,
    pub hw: i32,
    pub hh: i32,

    /// What the key draws, when it draws characters.
    pub label: String,
    /// What it draws instead, when it draws a mark: one of the GLYPH_
    /// constants above.
    pub glyph: i32,
    /// Reversed: ink ground, paper mark. The equals key and nothing else,
    /// which is stock's whole vocabulary for a primary control.
    pub filled: bool,
}

/// The pad, laid out for one surface.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pad {
    /// The surface this was laid out for.
    pub w: i32,
    pub h: i32,
    /// Where the band starts, which is where the display ends.
    pub top: i32,
    /// A row's height on this surface.
    pub row_h: i32,
    /// The keys, in reading order: row 0 left to right, then row 1.
    pub caps: Vec<Cap>,
}

impl Pad {
    /// Which key a point is inside, if any.
    ///
    /// The targets tile the band exactly, so a point inside the band is always
    /// inside a key; this is here for the harnesses and for the loop's own
    /// sanity rather than for the .slint, which places a `TouchArea` per key.
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        self.caps.iter().position(|c| {
            x >= c.hx && x < c.hx + c.hw && y >= c.hy && y < c.hy + c.hh
        })
    }
}

/// The word on the key, for the keys that carry words rather than characters.
pub const CLEAR_LABEL: &str = "C";
pub const PERCENT_LABEL: &str = "%";
pub const SIGN_LABEL: &str = "\u{b1}";
pub const POINT_LABEL: &str = ".";
pub const EQUALS_LABEL: &str = "=";
pub const MEM_CLEAR_LABEL: &str = "MC";
pub const MEM_RECALL_LABEL: &str = "MR";
pub const MEM_ADD_LABEL: &str = "M+";
pub const MEM_STORE_LABEL: &str = "MS";

/// The table, in reading order.
///
/// THE ONE PLACE THE PAD IS SPELLED. Four keys a row, six rows, and the order
/// is the one every desk calculator has: the memory row at the top where it is
/// out of the way, then the clearing and the two operations that are not
/// arithmetic, then the digits in the three-by-three block a hand knows
/// without looking, then the zero row.
///
/// The right-hand column is the operations, top to bottom in the order they
/// are learnt, with the equals under them: a thumb that has found the divide
/// has found all four and the answer.
const TABLE: [(Key, &str, i32); 24] = [
    (Key::MemClear, MEM_CLEAR_LABEL, GLYPH_NONE),
    (Key::MemRecall, MEM_RECALL_LABEL, GLYPH_NONE),
    (Key::MemAdd, MEM_ADD_LABEL, GLYPH_NONE),
    (Key::MemStore, MEM_STORE_LABEL, GLYPH_NONE),
    //
    (Key::Clear, CLEAR_LABEL, GLYPH_NONE),
    (Key::Back, "", GLYPH_BACKSPACE),
    (Key::Percent, PERCENT_LABEL, GLYPH_NONE),
    (Key::Op(Op::Div), "\u{f7}", GLYPH_NONE),
    //
    (Key::Digit(7), "7", GLYPH_NONE),
    (Key::Digit(8), "8", GLYPH_NONE),
    (Key::Digit(9), "9", GLYPH_NONE),
    (Key::Op(Op::Mul), "\u{d7}", GLYPH_NONE),
    //
    (Key::Digit(4), "4", GLYPH_NONE),
    (Key::Digit(5), "5", GLYPH_NONE),
    (Key::Digit(6), "6", GLYPH_NONE),
    (Key::Op(Op::Sub), "-", GLYPH_NONE),
    //
    (Key::Digit(1), "1", GLYPH_NONE),
    (Key::Digit(2), "2", GLYPH_NONE),
    (Key::Digit(3), "3", GLYPH_NONE),
    (Key::Op(Op::Add), "+", GLYPH_NONE),
    //
    (Key::Sign, SIGN_LABEL, GLYPH_NONE),
    (Key::Digit(0), "0", GLYPH_NONE),
    (Key::Point, POINT_LABEL, GLYPH_NONE),
    (Key::Equals, EQUALS_LABEL, GLYPH_NONE),
];

/// Lay the pad out on a surface.
///
/// `Err` is a surface this pad cannot be drawn on, said in one sentence. It is
/// not a defensive stub: the only two surfaces this app is ever handed are the
/// panel's two, and both are checked in the tests below, so an error here is a
/// panel nobody has seen and the app says so and exits rather than drawing
/// keys of a negative height.
pub fn lay_out(w: i32, h: i32) -> Result<Pad, String> {
    if w < 2 * SIDE + COLS {
        return Err(format!("a {w}x{h} surface is narrower than the {COLS} columns of a pad"));
    }
    let room = h - DISPLAY_MIN - 2 * PAD;
    let row_h = (room / ROWS).min(ROW_H_MAX);
    if row_h < EDGE_MIN {
        return Err(format!(
            "a {w}x{h} surface leaves {room} px under the display, which is {row_h} px a row \
             for {ROWS} rows and under the {EDGE_MIN} px a finger needs"
        ));
    }
    let band_h = ROWS * row_h + 2 * PAD;
    let top = h - band_h;
    // The column pitch, and the whole width of the pad, so a division that
    // does not come out exactly leaves its remainder at the right-hand end
    // rather than inside the grid: a key edge on a fraction of a pixel is a
    // hit test and a paint disagreeing about which side of it a finger landed.
    let col_w = (w - 2 * SIDE) / COLS;

    let mut caps = Vec::with_capacity(TABLE.len());
    for (i, (key, label, glyph)) in TABLE.iter().enumerate() {
        let col = i as i32 % COLS;
        let row = i as i32 / COLS;
        let x = SIDE + col * col_w;
        let y = top + PAD + row * row_h;

        // Grow the target onto the bezel wherever the key is against one, and
        // nowhere else. The band's own top edge is the limit going up: the
        // display above the pad belongs to the display.
        let first = col == 0;
        let last = col == COLS - 1;
        let hx = if first { 0 } else { x };
        // The last column takes everything left over as well as the margin, so
        // the targets reach the right-hand bezel with no gap whatever the
        // division left behind.
        let hw = if last {
            w - hx
        } else if first {
            col_w + SIDE
        } else {
            col_w
        };
        let hy = if row == 0 { top } else { y };
        let hh = row_h
            + if row == 0 { PAD } else { 0 }
            + if row == ROWS - 1 { PAD } else { 0 };

        caps.push(Cap {
            key: *key,
            x,
            y,
            w: col_w,
            h: row_h,
            hx,
            hy,
            hw,
            hh,
            label: (*label).to_string(),
            glyph: *glyph,
            // ONE EMPHASISED KEY, and it is the equals. Stock emphasises the
            // commit key at the end of the board's bottom row and nothing
            // else; this is that key on this pad.
            filled: *key == Key::Equals,
        });
    }
    Ok(Pad { w, h, top, row_h, caps })
}

/// The panel's two surfaces, in the coordinates the app is handed them in.
///
/// PORTRAIT IS FIRST because it is the one the device boots into. The
/// framebuffer reports the landscape 1680x1264 and the platform layer turns
/// it, so what an app sees is one of these two (DEVIATIONS 5942).
pub const PORTRAIT: (i32, i32) = (1264, 1680);
pub const LANDSCAPE: (i32, i32) = (1680, 1264);

#[cfg(test)]
mod tests {
    use super::*;

    fn both() -> [(i32, i32); 2] {
        [PORTRAIT, LANDSCAPE]
    }

    fn pad(s: (i32, i32)) -> Pad {
        lay_out(s.0, s.1).expect("the panel's own surface")
    }

    #[test]
    fn the_panel_lays_out_both_ways_up() {
        for s in both() {
            let p = pad(s);
            assert_eq!(p.caps.len(), 24, "{s:?}");
            assert!(p.row_h >= EDGE_MIN, "{s:?} gave {} px rows", p.row_h);
            assert!(p.top >= DISPLAY_MIN, "{s:?} left the display {} px", p.top);
            assert_eq!(p.top + ROWS * p.row_h + 2 * PAD, s.1, "{s:?} band does not reach the foot");
        }
    }

    #[test]
    fn the_portrait_pad_is_the_boards_own_key_size_and_a_quarter() {
        let p = pad(PORTRAIT);
        assert_eq!(p.row_h, ROW_H_MAX);
        assert_eq!(p.caps[0].w, (1264 - 2 * SIDE) / COLS);
        assert_eq!(p.top, 1680 - (ROWS * ROW_H_MAX + 2 * PAD));
    }

    #[test]
    fn the_landscape_pad_takes_what_the_shorter_side_leaves() {
        let p = pad(LANDSCAPE);
        assert!(p.row_h < ROW_H_MAX, "a short panel must not keep the tall row");
        assert!(p.row_h >= EDGE_MIN);
        assert!(p.caps[0].w > pad(PORTRAIT).caps[0].w, "a wider panel has wider keys");
    }

    #[test]
    fn the_cells_tile_the_band_evenly() {
        for s in both() {
            let p = pad(s);
            for (i, c) in p.caps.iter().enumerate() {
                let col = i as i32 % COLS;
                let row = i as i32 / COLS;
                assert_eq!(c.x, SIDE + col * c.w, "{s:?} key {i} x");
                assert_eq!(c.y, p.top + PAD + row * p.row_h, "{s:?} key {i} y");
                assert_eq!(c.h, p.row_h, "{s:?} key {i} h");
                assert!(c.x + c.w <= s.0 - SIDE, "{s:?} key {i} runs past the margin");
            }
        }
    }

    #[test]
    fn the_targets_tile_the_band_with_no_gap_and_no_overlap() {
        // The property the whole layout rests on: there is no point inside the
        // band that answers to nothing, and none that answers to two keys.
        // `libra2-ui/src/keyboard.rs` holds the board to the same thing.
        for s in both() {
            let p = pad(s);
            for y in [p.top, p.top + 1, p.top + p.row_h, s.1 - 1] {
                for x in [0, 1, s.0 / 2, s.0 - 1] {
                    assert!(p.hit(x, y).is_some(), "{s:?} ({x},{y}) is in the band and hits nothing");
                }
            }
            // Every centre hits its own key and no other.
            for (i, c) in p.caps.iter().enumerate() {
                assert_eq!(p.hit(c.x + c.w / 2, c.y + c.h / 2), Some(i), "{s:?} key {i}");
            }
            // And no two targets share a pixel.
            for (i, a) in p.caps.iter().enumerate() {
                for (j, b) in p.caps.iter().enumerate().skip(i + 1) {
                    let apart = a.hx + a.hw <= b.hx
                        || b.hx + b.hw <= a.hx
                        || a.hy + a.hh <= b.hy
                        || b.hy + b.hh <= a.hy;
                    assert!(apart, "{s:?} keys {i} and {j} overlap");
                }
            }
        }
    }

    #[test]
    fn the_targets_reach_every_bezel_the_pad_is_against() {
        for s in both() {
            let p = pad(s);
            for (i, c) in p.caps.iter().enumerate() {
                let col = i as i32 % COLS;
                let row = i as i32 / COLS;
                if col == 0 {
                    assert_eq!(c.hx, 0, "{s:?} key {i} leaves a dead strip at the left");
                }
                if col == COLS - 1 {
                    assert_eq!(c.hx + c.hw, s.0, "{s:?} key {i} stops short of the right bezel");
                }
                if row == 0 {
                    assert_eq!(c.hy, p.top, "{s:?} key {i} does not take the air above it");
                }
                if row == ROWS - 1 {
                    assert_eq!(c.hy + c.hh, s.1, "{s:?} key {i} stops short of the foot");
                }
            }
        }
    }

    #[test]
    fn every_target_is_at_least_what_a_finger_needs() {
        for s in both() {
            for (i, c) in pad(s).caps.iter().enumerate() {
                assert!(c.hw >= EDGE_MIN, "{s:?} key {i} is {} px wide", c.hw);
                assert!(c.hh >= EDGE_MIN, "{s:?} key {i} is {} px tall", c.hh);
            }
        }
    }

    #[test]
    fn every_key_the_engine_has_is_on_the_pad_exactly_once() {
        let mut want: Vec<Key> = (0..=9).map(Key::Digit).collect();
        want.extend([
            Key::Point,
            Key::Sign,
            Key::Op(Op::Add),
            Key::Op(Op::Sub),
            Key::Op(Op::Mul),
            Key::Op(Op::Div),
            Key::Equals,
            Key::Percent,
            Key::Clear,
            Key::Back,
            Key::MemClear,
            Key::MemRecall,
            Key::MemStore,
            Key::MemAdd,
        ]);
        let caps = pad(PORTRAIT).caps;
        assert_eq!(caps.len(), want.len());
        for k in want {
            assert_eq!(
                caps.iter().filter(|c| c.key == k).count(),
                1,
                "{k:?} is not on the pad exactly once"
            );
        }
    }

    #[test]
    fn exactly_one_key_is_emphasised_and_it_is_the_equals() {
        for s in both() {
            let caps = pad(s).caps;
            let filled: Vec<&Cap> = caps.iter().filter(|c| c.filled).collect();
            assert_eq!(filled.len(), 1, "{s:?}");
            assert_eq!(filled[0].key, Key::Equals);
        }
    }

    #[test]
    fn every_key_draws_either_a_label_or_a_mark_and_never_both() {
        for c in pad(PORTRAIT).caps {
            let has_label = !c.label.is_empty();
            let has_glyph = c.glyph != GLYPH_NONE;
            assert!(has_label != has_glyph, "{:?} draws {:?} and glyph {}", c.key, c.label, c.glyph);
        }
    }

    #[test]
    fn the_backspace_borrows_the_boards_own_mark() {
        let caps = pad(PORTRAIT).caps;
        let back = caps.iter().find(|c| c.key == Key::Back).expect("a backspace key");
        assert_eq!(back.glyph, crate::keyboard::GLYPH_BACKSPACE);
    }

    #[test]
    fn the_digits_are_in_the_block_a_hand_knows() {
        let caps = pad(PORTRAIT).caps;
        let at = |k: Key| caps.iter().position(|c| c.key == k).expect("that key");
        // Three rows of three, seven at the top left.
        assert_eq!(at(Key::Digit(7)) + 1, at(Key::Digit(8)));
        assert_eq!(at(Key::Digit(8)) + 1, at(Key::Digit(9)));
        assert_eq!(at(Key::Digit(7)) + COLS as usize, at(Key::Digit(4)));
        assert_eq!(at(Key::Digit(4)) + COLS as usize, at(Key::Digit(1)));
        // And the zero on the bottom row between the sign and the point.
        assert_eq!(at(Key::Sign) + 1, at(Key::Digit(0)));
        assert_eq!(at(Key::Digit(0)) + 1, at(Key::Point));
    }

    #[test]
    fn the_operations_are_the_right_hand_column() {
        let caps = pad(PORTRAIT).caps;
        let right: Vec<Key> =
            caps.iter().enumerate().filter(|(i, _)| *i as i32 % COLS == COLS - 1).map(|(_, c)| c.key).collect();
        assert_eq!(
            right,
            vec![
                Key::MemStore,
                Key::Op(Op::Div),
                Key::Op(Op::Mul),
                Key::Op(Op::Sub),
                Key::Op(Op::Add),
                Key::Equals,
            ]
        );
    }

    #[test]
    fn every_mark_on_the_pad_is_a_character_the_font_carries() {
        // ui/calculator.slint declares each of these, so the software
        // renderer bakes their glyphs in. A mark composed here that no literal
        // carries is drawn as a blank key on the glass.
        // The set `engine::Op::mark` is held to, plus the words on the memory
        // and clear keys. The subtraction mark is the ASCII hyphen and that is
        // a measurement rather than a preference: see `Op::mark`.
        let allowed = "0123456789.+-\u{d7}\u{f7}=%\u{b1}CMRS";
        for c in pad(PORTRAIT).caps {
            for ch in c.label.chars() {
                assert!(allowed.contains(ch), "{:?} draws {ch:?}", c.key);
            }
        }
    }

    #[test]
    fn a_surface_this_pad_cannot_take_is_refused_in_a_sentence() {
        let e = lay_out(1264, 600).expect_err("600 px is not a panel this pad fits");
        assert!(e.contains("under the"), "{e}");
        let e = lay_out(40, 1680).expect_err("40 px is not a panel at all");
        assert!(e.contains("narrower"), "{e}");
    }

    #[test]
    fn the_two_surfaces_are_the_panels_own() {
        // The launcher's own numbers, so a pad laid out for a panel this
        // device does not have would fail here rather than on the glass.
        assert_eq!(PORTRAIT, (crate::keyboard::PANEL_W, crate::keyboard::PANEL_H));
        assert_eq!(LANDSCAPE, (PORTRAIT.1, PORTRAIT.0));
    }
}

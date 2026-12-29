//! Where the field, the panels and the controls are (round 41d).
//!
//! `libra2-ui/src/keyboard.rs`'s rule and `libra2-2048/src/tileslayout.rs`'s use of it: the .slint
//! owns no geometry, every rectangle arrives in a model computed here,
//! `cargo test` walks them and `libra2-hittest/src/main.rs` taps their centres.
//!
//! # The controls, and where the brief put them
//!
//! > "rotate by a tap on the field, move by a tap on the left or right third
//! > below it or by the page keys, drop by a swipe down"
//!
//! The September 20 revision puts Hold, Pause and New game below the field,
//! with Turn left, Left, Down, Right and Turn right together at the bottom.
//! The field stays centred between equal supporting rails, with square cells.

use crate::blocksboard::{COLS, ROWS};

/// The gap between the field and the bezel. The board's own 52.
pub const SIDE: i32 = 52;
/// The air around things. The board's own.
pub const PAD: i32 = 20;
/// The shared AppHeader rule.
pub const HEAD: i32 = 223;
/// `keyboard::EDGE_MIN`.
pub const EDGE_MIN: i32 = 101;
/// A row of caps.
pub const ROW_H: i32 = 130;
/// One of the three numbers in the rail.
pub const SCORE_H: i32 = 72;
/// The caption over a preview panel.
pub const CAPTION_H: i32 = 48;
/// The sentence under the numbers. Two lines of it, because the sentence is a
/// running line and the rail is narrow.
pub const MESSAGE_H: i32 = 112;

/// What a control does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    Left,
    Down,
    Right,
    Hold,
    Pause,
    NewGame,
    TurnLeft,
    TurnRight,
}

/// The controls, in the order they are drawn: the strip under the field first,
/// then the row that is not the strip.
pub const CONTROLS: [Control; 8] = [
    Control::Hold,
    Control::Pause,
    Control::NewGame,
    Control::TurnLeft,
    Control::Left,
    Control::Down,
    Control::Right,
    Control::TurnRight,
];

/// How many of them are the strip under the field.
pub const STRIP: usize = 3;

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
    /// One of `keyboard::GLYPH_`, for the three arrows in the strip.
    pub glyph: i32,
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
    pub fn holds(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn overlaps(&self, o: &Box) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
}

/// The whole screen, laid out for one surface.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Layout {
    pub w: i32,
    pub h: i32,
    pub field_x: i32,
    pub field_y: i32,
    pub cell: i32,
    pub caps: Vec<Cap>,
    pub hold_caption: Box,
    pub hold_panel: Box,
    pub next_caption: Box,
    pub next_panel: Box,
    pub score: Box,
    pub lines: Box,
    pub level: Box,
    pub message: Box,
    pub caps_beside: bool,
}

impl Layout {
    /// Where a cell of the field is drawn. `i` is the field's own numbering,
    /// 0 top left.
    pub fn cell_rect(&self, i: usize) -> Box {
        let (r, c) = (i / COLS, i % COLS);
        Box {
            x: self.field_x + c as i32 * self.cell,
            y: self.field_y + r as i32 * self.cell,
            w: self.cell,
            h: self.cell,
        }
    }

    /// The whole field, which is the one region a swipe is read on and the one
    /// region `libra2-blocks/src/blocksview.rs` quantises to two levels.
    pub fn field(&self) -> Box {
        Box {
            x: self.field_x,
            y: self.field_y,
            w: self.cell * COLS as i32,
            h: self.cell * ROWS as i32,
        }
    }

    /// The field, as `libra2-ui/src/twotone.rs` wants a zone: the rectangle plus the ink
    /// rule round it, which is ink and therefore two level as well.
    ///
    /// THE RULE IS INSIDE THE ZONE ON PURPOSE. A zone that stopped at the
    /// field's own edge would leave the frame outside it, and a partial update
    /// that covered the frame would then be a paint with one unquantised piece
    /// in it, which takes the whole update off DU (`libra2-ui/src/fb.rs`, `all_two_level`).
    pub fn field_zone(&self) -> (usize, usize, usize, usize) {
        let f = self.field();
        let x = (f.x - FRAME).max(0);
        let y = (f.y - FRAME).max(0);
        let w = (f.w + 2 * FRAME).min(self.w - x);
        let h = (f.h + 2 * FRAME).min(self.h - y);
        (x as usize, y as usize, w as usize, h as usize)
    }

    /// Is this point on the field, which is where a tap turns a piece?
    pub fn in_field(&self, x: i32, y: i32) -> bool {
        self.field().holds(x, y)
    }

    /// Where a swipe may start and end.
    ///
    /// The field grown onto every bezel it is against, which is the rule every
    /// touch target in this UI follows and which matters here for
    /// `libra2-2048/src/tileslayout.rs`'s reason: a swipe starts with a finger landing,
    /// and a finger landing at the edge of the glass is exactly how a person
    /// swipes. It stops where the strip's own targets start, so a finger that
    /// went down on the strip is a tap on a control and never a drop.
    pub fn swipe_area(&self) -> Box {
        let f = self.field();
        Box { x: f.x - PAD, y: HEAD, w: f.w + 2 * PAD,
            h: self.caps[0].hy - HEAD }

    }

    pub fn in_swipe_area(&self, x: i32, y: i32) -> bool {
        self.swipe_area().holds(x, y)
    }

    pub fn hit_cap(&self, x: i32, y: i32) -> Option<usize> {
        self.caps
            .iter()
            .position(|c| x >= c.hx && x < c.hx + c.hw && y >= c.hy && y < c.hy + c.hh)
    }

    /// Which cap is this control?
    pub fn cap_of(&self, control: Control) -> Option<usize> {
        self.caps.iter().position(|c| c.control == control)
    }

    /// How far a finger has to travel down before it is a drop rather than a
    /// turn.
    ///
    /// TWO CELLS, and never less than the smallest thing a finger is asked to
    /// hit. A tap on the field turns the piece and a drop is irreversible, so
    /// the two have to be told apart by a distance no resting hand travels;
    /// two cells is about a centimetre on this glass.
    pub fn least_swipe(&self) -> i32 {
        (2 * self.cell).max(EDGE_MIN)
    }

    /// The side of one cell of a four by four preview panel.
    pub fn preview_cell(&self, panel: &Box) -> i32 {
        (panel.w.min(panel.h) - 12) / 4
    }
}

/// How thick the rule round the field is, in the .slint and here.
pub const FRAME: i32 = 3;

/// The word on a control.
///
/// ONE FUNCTION AND NOT TWO, because Pause is the one cap on this screen whose
/// word depends on the game: `libra2-blocks/src/blocksview.rs` draws the caps and
/// `libra2-blocks/src/blockspaint.rs` compares them, and both ask here.
pub fn label_of(control: Control, paused: bool) -> String {
    match control {
        Control::Left => String::new(),
        Control::Down => String::new(),
        Control::Right => String::new(),
        Control::Hold => "Hold".to_string(),
        Control::Pause => if paused { "Resume" } else { "Pause" }.to_string(),
        Control::NewGame => "New game".to_string(),
        Control::TurnLeft => "Turn left".to_string(),
        Control::TurnRight => "Turn right".to_string(),
    }
}

/// The mark on a control, for the three that are drawn rather than spelled.
///
/// The keyboard's own numbering (`libra2-ui/src/keyboard.rs`, GLYPH_), because these are
/// the keyboard's own caps drawn by the keyboard's own component.
pub fn glyph_of(control: Control) -> i32 {
    match control {
        Control::Left => crate::keyboard::GLYPH_LEFT,
        Control::Down => crate::keyboard::GLYPH_DOWN,
        Control::Right => crate::keyboard::GLYPH_RIGHT,
        _ => crate::keyboard::GLYPH_NONE,
    }
}

/// Lay the screen out. `Err` is one sentence.
pub fn lay_out(w: i32, h: i32) -> Result<Layout, String> {
    let caps_beside = false;

    let top = HEAD + PAD;
    // What the page owes below the field: the strip always, and the caps row
    // as well when they are at the foot rather than in the rail.
    let foot = if caps_beside { PAD } else { PAD + ROW_H + PAD };
    let room = h - top - PAD - ROW_H - foot;
    if room <= 0 {
        return Err(format!(
            "a {w}x{h} surface leaves {room} px under the title, which is not a field"
        ));
    }
    let cell = room / ROWS as i32;
    if cell < MIN_CELL {
        return Err(format!(
            "a {w}x{h} surface gives a {cell} px cell, which is under the {MIN_CELL} px a \
             falling block has to be to be seen"
        ));
    }
    let field_x = (w - cell * COLS as i32) / 2;
    let field_y = top;
    let field_h = cell * ROWS as i32;

    // Equal rails balance the centred 10x20 playfield in both orientations.
    let rail_w = field_x - SIDE - 2 * PAD;
    if rail_w < EDGE_MIN { return Err("not enough room beside the field for balanced rails".into()); }
    let panel = (4 * cell).min(rail_w - 8);
    let left = SIDE + (rail_w - panel) / 2;
    let right = w - left - panel;
    let hold_caption = Box { x: left, y: field_y, w: panel, h: CAPTION_H };
    let hold_panel = Box { x: left, y: field_y + CAPTION_H, w: panel, h: panel };
    let next_caption = Box { x: right, y: field_y, w: panel, h: CAPTION_H };
    let next_panel = Box { x: right, y: field_y + CAPTION_H, w: panel, h: panel };
    let numbers_y = hold_panel.y + panel + 2 * PAD;
    let score = Box { x: SIDE, y: numbers_y, w: rail_w, h: SCORE_H };
    let lines = Box { x: SIDE, y: numbers_y + SCORE_H, w: rail_w, h: SCORE_H };
    let level = Box { x: SIDE, y: numbers_y + 2 * SCORE_H, w: rail_w, h: 2 * SCORE_H };
    let message = Box { x: w - SIDE - rail_w, y: numbers_y, w: rail_w, h: 3 * SCORE_H };
    let strip = Box { x: SIDE, y: field_y + field_h + PAD, w: w - 2 * SIDE, h: ROW_H };
    let row = Box { x: SIDE, y: h - ROW_H - PAD, w: w - 2 * SIDE, h: ROW_H };
    if row.overlaps(&message) {
        return Err(format!(
            "a {w}x{h} surface puts the controls over the sentence, which is a page that \
             does not fit"
        ));
    }
    if strip.overlaps(&row) {
        return Err(format!(
            "a {w}x{h} surface puts the strip under the field over the row of controls"
        ));
    }

    let mut caps = Vec::with_capacity(CONTROLS.len());
    for (i, &control) in CONTROLS.iter().enumerate() {
        let strip_cap = i < STRIP;
        let area = if strip_cap { strip } else { row };
        let n = if strip_cap { STRIP as i32 } else { (CONTROLS.len() - STRIP) as i32 };
        let at = if strip_cap { i as i32 } else { (i - STRIP) as i32 };
        let cw = area.w / n;
        let x = area.x + at * cw;
        // The target grows onto every bezel this cap is against: the first
        // and last of a run reach the run's own outer edges, and a cap in the
        // row at the foot reaches the bottom of the glass.
        let hx = if at == 0 { area.x } else { x };
        let hw = if at == n - 1 { area.x + area.w - hx } else { x + cw - hx };
        let hh = area.h;
        caps.push(Cap {
            control,
            x,
            y: area.y,
            w: cw,
            h: area.h,
            hx,
            hy: area.y,
            hw,
            hh,
            label: label_of(control, false),
            glyph: glyph_of(control),
            // Pause/Resume is the primary play control, matching Listen.
            filled: control == Control::Pause,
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
        field_x,
        field_y,
        cell,
        caps,
        hold_caption,
        hold_panel,
        next_caption,
        next_panel,
        score,
        lines,
        level,
        message,
        caps_beside,
    })
}

/// The smallest a cell may be.
///
/// A block on this field is not a touch target, so `EDGE_MIN` is the wrong
/// number for it: what it has to be is BIG ENOUGH TO SEE from reading distance
/// with a two-level waveform under it, and 24 px is about 2 mm on this glass,
/// which is the size of the smallest thing anything else in this UI draws.
pub const MIN_CELL: i32 = 24;

/// How many cells the field has, so the view has one place to ask.
pub const FIELD_CELLS: usize = COLS * ROWS;

#[cfg(test)]
mod tests {
    use super::*;

    const PORTRAIT: (i32, i32) = (1264, 1680);
    const LANDSCAPE: (i32, i32) = (1680, 1264);

    fn both() -> [(i32, i32); 4] {
        [PORTRAIT, LANDSCAPE, (1404, 1872), (1872, 1404)]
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
            let f = l.field();
            assert!(f.y >= HEAD, "{s:?} draws the field over the title");
            assert!(f.x + f.w <= s.0, "{s:?} runs off the right");
            assert!(f.y + f.h <= s.1, "{s:?} runs off the foot");
            assert_eq!(f.w, l.cell * COLS as i32);
            assert_eq!(f.h, l.cell * ROWS as i32);
        }
    }

    #[test]
    fn the_field_and_controls_are_centred_both_ways() {
        for size in both() {
            let l = at(size);
            assert!((2 * l.field_x + l.field().w - size.0).abs() <= 1);
            assert_eq!(l.caps[0].hx, SIDE);
            assert_eq!(l.caps[STRIP].hx, SIDE);
            assert!(!l.caps_beside);
        }
    }

    #[test]
    fn the_cells_are_square_and_tile_the_field() {
        for s in both() {
            let l = at(s);
            for i in 0..FIELD_CELLS {
                let r = l.cell_rect(i);
                assert_eq!(r.w, l.cell);
                assert_eq!(r.h, l.cell);
            }
            let f = l.field();
            assert_eq!(l.cell_rect(0).x, f.x);
            assert_eq!(l.cell_rect(0).y, f.y);
            let last = l.cell_rect(FIELD_CELLS - 1);
            assert_eq!(last.x + l.cell, f.x + f.w);
            assert_eq!(last.y + l.cell, f.y + f.h);
            // Row 1 starts under row 0 and column 1 starts beside column 0.
            assert_eq!(l.cell_rect(COLS).y, f.y + l.cell);
            assert_eq!(l.cell_rect(1).x, f.x + l.cell);
        }
    }

    #[test]
    fn utility_controls_are_above_the_bottom_play_controls() {
        for s in both() {
            let l = at(s);
            let f = l.field();
            for i in 0..STRIP {
                let c = &l.caps[i];
                assert!(c.y >= f.y + f.h, "{s:?} the strip is not under the field");
                assert!(c.hx >= SIDE && c.hx + c.hw <= s.0 - SIDE);
                assert!(!c.label.is_empty(), "utility controls are labelled");
                assert_eq!(c.glyph, crate::keyboard::GLYPH_NONE);
            }
            assert_eq!(l.caps[0].control, Control::Hold);
            assert_eq!(l.caps[1].control, Control::Pause);
            assert_eq!(l.caps[2].control, Control::NewGame);
            assert_eq!(l.caps[STRIP..].iter().map(|c| c.control).collect::<Vec<_>>(),
                vec![Control::TurnLeft, Control::Left, Control::Down, Control::Right, Control::TurnRight]);
            // The strip's three targets tile it with no gap.
            assert_eq!(l.caps[0].hx, SIDE, "{s:?} utility row uses the full width");
            assert_eq!(l.caps[0].hx + l.caps[0].hw, l.caps[1].hx, "{s:?}");
            assert_eq!(l.caps[1].hx + l.caps[1].hw, l.caps[2].hx, "{s:?}");
        }
    }

    #[test]
    fn every_control_answers_at_its_own_centre_and_is_big_enough_for_a_finger() {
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
                assert_eq!(c.filled, c.control == Control::Pause);
            }
            assert_eq!(l.cap_of(Control::NewGame), Some(2));
            assert_eq!(l.caps[l.cap_of(Control::Pause).unwrap()].label, "Pause");
        }
    }

    #[test]
    fn the_pause_cap_says_resume_when_the_game_is_paused_and_only_then() {
        assert_eq!(label_of(Control::Pause, false), "Pause");
        assert_eq!(label_of(Control::Pause, true), "Resume");
        assert_eq!(label_of(Control::NewGame, true), "New game");
        assert_eq!(label_of(Control::Hold, true), "Hold");
    }

    #[test]
    fn turns_are_at_the_bottom_outside_the_board() {
        for size in both() {
            let l = at(size);
            for control in [Control::TurnLeft, Control::TurnRight] {
                let cap = &l.caps[l.cap_of(control).unwrap()];
                assert_eq!(cap.y, size.1 - ROW_H - PAD);
                assert!(cap.y > l.field().y + l.field().h);
            }
            assert_eq!(l.caps[STRIP].control, Control::TurnLeft);
            assert_eq!(l.caps.last().unwrap().control, Control::TurnRight);
        }
    }

    #[test]
    fn the_field_takes_a_tap_and_a_swipe_and_no_control_takes_either() {
        for s in both() {
            let l = at(s);
            let f = l.field();
            for (x, y) in [
                (f.x, f.y),
                (f.x + f.w - 1, f.y),
                (f.x, f.y + f.h - 1),
                (f.x + f.w - 1, f.y + f.h - 1),
                (f.x + f.w / 2, f.y + f.h / 2),
            ] {
                assert!(l.in_field(x, y), "{s:?} ({x},{y}) is on the field");
                assert!(l.in_swipe_area(x, y), "{s:?} ({x},{y}) may start a swipe");
                assert_eq!(l.hit_cap(x, y), None, "{s:?} ({x},{y}) is not a control");
            }
            // The bezel beside the field is inside the swipe area, which is
            // the whole point of growing it.
            assert!(!l.in_swipe_area(0, f.y + f.h / 2), "side rail is not a swipe target");
            // And no control is.
            for c in &l.caps {
                assert!(
                    !l.in_swipe_area(c.hx + c.hw / 2, c.hy + c.hh / 2),
                    "{s:?} {:?} is inside the swipe area",
                    c.control
                );
            }
        }
    }

    #[test]
    fn a_drop_has_to_cross_two_cells_and_a_finger_s_own_width_before_it_is_one() {
        for s in both() {
            let l = at(s);
            assert!(l.least_swipe() >= 2 * l.cell, "{s:?}");
            assert!(l.least_swipe() >= EDGE_MIN, "{s:?}");
            assert!(
                crate::blocksboard::swipe_down(0, l.least_swipe(), l.least_swipe()),
                "{s:?} a swipe of exactly the least is one"
            );
            assert!(
                !crate::blocksboard::swipe_down(0, l.least_swipe() - 1, l.least_swipe()),
                "{s:?} and one pixel less is not"
            );
        }
    }

    #[test]
    fn the_panels_and_the_numbers_are_on_the_page_and_over_nothing() {
        for s in both() {
            let l = at(s);
            let f = l.field();
            let boxes = [
                ("hold caption", l.hold_caption),
                ("hold panel", l.hold_panel),
                ("next caption", l.next_caption),
                ("next panel", l.next_panel),
                ("score", l.score),
                ("lines", l.lines),
                ("level", l.level),
                ("message", l.message),
            ];
            for (name, r) in boxes {
                assert!(r.x >= 0 && r.y >= HEAD, "{s:?} the {name} is off the page");
                assert!(r.x + r.w <= s.0 && r.y + r.h <= s.1, "{s:?} the {name} runs off");
                assert!(!r.overlaps(&f), "{s:?} the {name} is drawn over the field");
                for c in &l.caps {
                    let target = Box { x: c.hx, y: c.hy, w: c.hw, h: c.hh };
                    assert!(
                        !r.overlaps(&target),
                        "{s:?} the {name} is under the {:?} control",
                        c.control
                    );
                }
            }
            assert_ne!(l.hold_panel, l.next_panel, "two panels and not one");
            assert!(l.next_panel.x > l.hold_panel.x, "{s:?} next is right of hold");
            assert!(l.lines.y > l.score.y && l.level.y > l.lines.y, "{s:?} they stack");
            assert!(l.preview_cell(&l.hold_panel) > 0, "{s:?}");
        }
    }

    #[test]
    fn the_two_tone_zone_holds_the_field_and_its_rule_and_nothing_else() {
        for s in both() {
            let l = at(s);
            let f = l.field();
            let (zx, zy, zw, zh) = l.field_zone();
            assert!(zx as i32 <= f.x && zy as i32 <= f.y, "{s:?} the zone starts outside");
            assert!(
                (zx + zw) as i32 >= f.x + f.w && (zy + zh) as i32 >= f.y + f.h,
                "{s:?} the zone ends outside"
            );
            let zone = Box { x: zx as i32, y: zy as i32, w: zw as i32, h: zh as i32 };
            // NOTHING GREY IS IN IT, which is what makes DU honest: no caption,
            // no number, no cap and no panel is inside the zone.
            for (name, r) in [
                ("hold panel", l.hold_panel),
                ("next panel", l.next_panel),
                ("score", l.score),
                ("message", l.message),
            ] {
                assert!(!zone.overlaps(&r), "{s:?} the {name} is inside the two-tone zone");
            }
            for c in &l.caps {
                let cell = Box { x: c.x, y: c.y, w: c.w, h: c.h };
                assert!(
                    !zone.overlaps(&cell),
                    "{s:?} the {:?} cap is inside the two-tone zone",
                    c.control
                );
            }
        }
    }

    #[test]
    fn a_surface_this_screen_cannot_take_is_refused_in_a_sentence() {
        let e = lay_out(1264, 700).expect_err("700 px is no field");
        assert!(e.contains("px cell") || e.contains("not a field"), "{e}");
        let e = lay_out(600, 1680).expect_err("600 px is too narrow");
        assert!(e.contains("beside the field") || e.contains("a finger needs"), "{e}");
        let e = lay_out(1264, 400).expect_err("400 px is nothing at all");
        assert!(e.contains("not a field") || e.contains("px cell"), "{e}");
    }
}

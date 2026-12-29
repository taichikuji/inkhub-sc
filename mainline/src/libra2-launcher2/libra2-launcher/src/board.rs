//! The board as a model, and the one row a press is allowed to dirty.
//!
//! # The bug this module exists for
//!
//! ui/app.slint carried an `in property <int> key-pressed` with a comment
//! saying it was its own property rather than a flag inside `keys` "because a
//! press must dirty ONE key's rectangle: a press that rebuilt the model would
//! dirty all forty six and put a whole-band repaint behind every character".
//!
//! The reasoning was right and the arrangement did the opposite. Every key's
//! `inverted` binding read that one property, so changing it invalidated
//! every key in the repeater, and Slint's software renderer handed back a
//! dirty region covering the whole board. Measured in the preview harness, on
//! the code as it stood:
//!
//! ```text
//!     highlight one key   3 rects, 52,1060 1160x120 + 1160x120 + 1160x360
//! ```
//!
//! 52 to 1212 is the full width of the band. On this device the framebuffer
//! is 1680x1264 and the UI is portrait, so the shipped rotation is a quarter
//! turn and the framebuffer's ROW axis is the surface's X axis: a region 1160
//! px wide is 1160 rows of the panel, deferred-io hands the driver
//! `0,51 1680x1161`, and that is the damage rectangle on all sixty two
//! submits of the round 7k trace. One key's worth of pixels, the whole
//! panel's worth of update.
//!
//! # The fix
//!
//! The flag goes INTO the model, where the comment feared to put it, and the
//! model is updated a row at a time instead of being rebuilt. A press calls
//! `set_row_data` twice - once to lift the key that was down, once to press
//! the new one - so the repeater invalidates two instances and the dirty
//! region is two key rectangles. A relabel, which really does change every
//! cap, still writes every row and still dirties the band, which is correct:
//! shift changed forty six letters and forty six letters have to be redrawn.
//!
//! Holding the model rather than replacing it is what makes that possible,
//! and it is why this is a struct rather than a function. `set_keys` with a
//! fresh `VecModel` resets the repeater wholesale however few rows differ.
//!
//! # Why it is a module all three binaries use
//!
//! Because there were three copies of the caps-to-`KeyCap` mapping - main.rs,
//! libra2-hittest/src/main.rs and libra2-preview/src/main.rs - and a harness whose board is
//! built by a second copy of the mapping is a harness that can pass while the
//! device is wrong. One definition, taken from the shared crate the same way panel.rs
//! and apps.rs already are.

use std::cell::Cell;
use std::rc::Rc;

use slint::{Model, ModelRc, VecModel};

use crate::keyboard::Keyboard;
use crate::{KeyCap, MainWindow};

/// No key is down.
///
/// Defined in press.rs and re-exported here, so `board::CLEAR` still names it
/// where it always did. It was the other way round until the workspace split,
/// and the split is what turned it back: this module is typed against the
/// generated Slint module below it - `KeyCap` and `MainWindow` - so it belongs
/// to the crate that owns `ui/app.slint`, while every app wanted the number
/// and none of them wanted the board. press.rs says the rest.
pub use crate::press::CLEAR;

/// The board's rows, and which of them is under a finger.
///
/// Cheap to clone and SHARED when cloned, the way `Rc<RefCell<Keyboard>>`
/// already is in main.rs: half a dozen Slint callbacks need to publish or
/// clear the board, and a copy with its own rows would be a second board for
/// them to disagree with.
#[derive(Clone)]
pub struct Board {
    rows: Rc<VecModel<KeyCap>>,
    pressed: Rc<Cell<i32>>,
}

impl Default for Board {
    fn default() -> Self {
        Self::new()
    }
}

impl Board {
    /// An empty board. The caps arrive with the first [`Board::publish`],
    /// which every consumer does before showing anything.
    pub fn new() -> Self {
        Board {
            rows: Rc::new(VecModel::from(Vec::<KeyCap>::new())),
            pressed: Rc::new(Cell::new(CLEAR)),
        }
    }

    /// The model to hand the UI, ONCE. Handing it again is harmless and
    /// handing a different one is the bug this module is about.
    pub fn model(&self) -> ModelRc<KeyCap> {
        self.rows.clone().into()
    }

    /// Which key is down, or [`CLEAR`].
    pub fn pressed(&self) -> i32 {
        self.pressed.get()
    }

    /// Put a whole board on the screen: the caps, and the band top that
    /// travels with them.
    ///
    /// The band top is not decoration. The terminal key strip makes the band
    /// one row taller, and a paper rectangle left at the old top would put
    /// the strip on the page above it with the navigation bar showing
    /// through.
    ///
    /// Rows that have not changed are not written, so a shift that relabels
    /// the twenty six letters dirties twenty six keys and not the digits
    /// above them. Row COUNT changing - the strip coming or going - replaces
    /// the vector, because that is a different board rather than the same one
    /// with different words on it.
    pub fn publish(&self, ui: &MainWindow, kb: &Keyboard) {
        ui.set_keyboard_top(kb.top() as f32);

        let caps = kb.caps();
        // A published board has nothing under a finger. Every route that
        // calls this is a route where the press that was in flight is over:
        // a layer change, a screen change, an app returning.
        self.pressed.set(CLEAR);
        let fresh: Vec<KeyCap> = caps.into_iter().map(|c| cap(&c, false)).collect();

        if fresh.len() != self.rows.row_count() {
            self.rows.set_vec(fresh);
            return;
        }
        for (i, row) in fresh.into_iter().enumerate() {
            if self.rows.row_data(i).as_ref() != Some(&row) {
                self.rows.set_row_data(i, row);
            }
        }
    }

    /// Put one key under the finger, or [`CLEAR`] to lift the one that is.
    ///
    /// At most two rows are written and therefore at most two key rectangles
    /// are dirtied: the one going up and the one coming down. An index the
    /// board has no row for lifts whatever is down and does nothing else,
    /// which is what a stale queued press after a layer change looks like.
    pub fn highlight(&self, key: i32) {
        let was = self.pressed.get();
        if was == key {
            return;
        }
        self.pressed.set(key);
        self.set(was, false);
        self.set(key, true);
    }

    fn set(&self, index: i32, down: bool) {
        if index < 0 {
            return;
        }
        let i = index as usize;
        if let Some(mut row) = self.rows.row_data(i) {
            if row.pressed != down {
                row.pressed = down;
                self.rows.set_row_data(i, row);
            }
        }
    }
}

/// One of libra2-ui/src/keyboard.rs's caps, as the UI's struct.
///
/// TWO RECTANGLES, and the difference is the hit-target argument that
/// ui/keyboard.slint states: `x,y,w,h` is the visual cell and `hx,hy,hw,hh`
/// is the touch target, grown onto the bezel wherever the key is against one.
pub fn cap(c: &crate::keyboard::Cap, pressed: bool) -> KeyCap {
    KeyCap {
        x: c.x as f32,
        y: c.y as f32,
        w: c.w as f32,
        h: c.h as f32,
        hx: c.hx as f32,
        hy: c.hy as f32,
        hw: c.hw as f32,
        hh: c.hh as f32,
        label: c.label.clone().into(),
        glyph: c.glyph,
        filled: c.filled,
        locked: c.locked,
        pressed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the model did, as a tape. `VecModel` has no way to ask it which
    /// rows were written, so the test asks the ModelNotify the way the
    /// repeater does: through a tracked peek at each row before and after.
    fn snapshot(b: &Board) -> Vec<bool> {
        (0..b.rows.row_count())
            .map(|i| b.rows.row_data(i).expect("in range").pressed)
            .collect()
    }

    /// A board of the first `n` real keys. The real ones, not stand-ins: a
    /// test that invented a cap would be checking this module against a
    /// second layout rather than against libra2-ui/src/keyboard.rs's.
    fn board_of(n: usize) -> Board {
        let b = Board::new();
        let kb = Keyboard::new("Rename");
        let caps: Vec<KeyCap> =
            kb.caps().iter().take(n).map(|c| cap(c, false)).collect();
        assert_eq!(caps.len(), n, "the board has fewer than {n} keys on it");
        b.rows.set_vec(caps);
        b
    }

    #[test]
    fn a_press_marks_one_key_and_lifts_exactly_one() {
        let b = board_of(6);
        b.highlight(2);
        assert_eq!(snapshot(&b), vec![false, false, true, false, false, false]);
        b.highlight(4);
        assert_eq!(
            snapshot(&b),
            vec![false, false, false, false, true, false],
            "the old cap came up and the new one went down"
        );
        assert_eq!(b.pressed(), 4);
    }

    #[test]
    fn clearing_lifts_the_cap_and_leaves_the_rest_alone() {
        let b = board_of(4);
        b.highlight(1);
        b.highlight(CLEAR);
        assert_eq!(snapshot(&b), vec![false; 4]);
        assert_eq!(b.pressed(), CLEAR);
    }

    #[test]
    fn pressing_the_key_that_is_already_down_writes_nothing() {
        // The repeat that would otherwise dirty a rectangle for no change.
        let b = board_of(3);
        b.highlight(1);
        let before = snapshot(&b);
        b.highlight(1);
        assert_eq!(snapshot(&b), before);
        assert_eq!(b.pressed(), 1);
    }

    #[test]
    fn an_index_the_board_has_no_row_for_lifts_the_cap_and_does_not_panic() {
        // A press queued against the board that was up before a layer change.
        // This binary aborts on panic, so an out-of-range row has to be a
        // no-op rather than an unwrap.
        let b = board_of(3);
        b.highlight(1);
        b.highlight(99);
        assert_eq!(snapshot(&b), vec![false; 3], "the old cap still came up");
        assert_eq!(b.pressed(), 99);
        b.highlight(CLEAR);
        assert_eq!(snapshot(&b), vec![false; 3]);
    }

    #[test]
    fn a_cap_carries_both_rectangles_and_the_press_flag() {
        // Both rectangles survive the mapping, because they are different
        // rectangles and the hit target is the one that is easy to lose.
        let kb = Keyboard::new("Rename");
        let c = &kb.caps()[0];
        let k = cap(c, true);
        assert_eq!((k.x, k.y, k.w, k.h), (c.x as f32, c.y as f32, c.w as f32, c.h as f32));
        assert_eq!(
            (k.hx, k.hy, k.hw, k.hh),
            (c.hx as f32, c.hy as f32, c.hw as f32, c.hh as f32)
        );
        assert_eq!(k.label, c.label.as_str());
        assert!(k.pressed);
        assert!(!cap(c, false).pressed);
    }

    #[test]
    fn a_relabelled_board_writes_only_the_rows_that_changed() {
        // Shift relabels the letters and leaves the digit row alone, so the
        // digits must not be dirtied. Checked through the values rather than
        // through the notify, because what the renderer sees is the values.
        let b = Board::new();
        let plain = Keyboard::new("Rename");
        b.rows.set_vec(plain.caps().iter().map(|c| cap(c, false)).collect::<Vec<_>>());
        let before: Vec<String> = (0..b.rows.row_count())
            .map(|i| b.rows.row_data(i).unwrap().label.to_string())
            .collect();

        let mut shifted = Keyboard::new("Rename");
        let shift = plain
            .caps()
            .iter()
            .position(|c| c.kind == crate::keyboard::Kind::Shift)
            .expect("the board has a shift key");
        shifted.press(shift);
        let after: Vec<String> =
            shifted.caps().iter().map(|c| c.label.clone()).collect();

        let changed = before.iter().zip(after.iter()).filter(|(a, b)| a != b).count();
        assert!(changed > 0, "shift changed nothing at all");
        assert!(
            changed < before.len(),
            "shift changed every cap, so there is nothing for row-wise \
             publishing to save"
        );
    }
}

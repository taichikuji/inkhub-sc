//! What a pass of the Calculator's loop owes the panel (round 41a).
//!
//! # Why it is a module of its own rather than part of view.rs
//!
//! `libra2-ui/src/browse.rs`'s arrangement, and its reason. `src/calculator/
//! view.rs` names the generated Slint module, so only the app and the two
//! harnesses can compile it and nothing in it is ever walked by `cargo test`.
//! This file names no window at all, so `libra2-launcher/src/lib.rs` declares it and the
//! crate's ordinary test run walks the comparison that decides whether the
//! panel is touched - which is the half of the loop that can be wrong on the
//! bench rather than on the glass.
//!
//! # The measurement behind it
//!
//! Round 26b, in full: the Files app published its whole state and painted it
//! on every pass, and publishing hands a repeater a fresh model, which resets
//! it wholesale however few rows differ. An idle pass dirtied the whole page
//! and the driver was handed `(0, 0, 1680, 1264)` - over four hundred
//! milliseconds during which nothing reads `/dev/input`, so the kernel's evdev
//! buffer overran and the tap that caused it was thrown away.
//!
//! A calculator is the worst possible screen to make that mistake on. A sum is
//! twenty presses and each one is worth one key and two short lines; a pass
//! that repainted the pad would flash the panel twenty times for one answer.

use crate::calcengine as engine;
use crate::refresh;

/// What a pass owes the panel.
///
/// TWO ANSWERS AND NOT THREE. `libra2-ui/src/browse.rs` has a third for a page
/// change, which is the one thing on that screen that replaces everything on
/// the glass at once and therefore earns a flash. Nothing a key on this pad can
/// do ever does. The turn is the exception, and it goes straight to
/// [`refresh::Reason::ScreenChange`] from the loop, where the panel really has
/// changed shape and every pixel on it is going to move.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Frame {
    None,
    InPage,
}

impl Frame {
    /// The panel's own word for it, or nothing at all.
    ///
    /// [`Frame::None`] has no answer on purpose: a pass that owes nothing does
    /// not reach the panel, and a `Reason` for it would be a refresh nobody
    /// asked for.
    pub fn reason(self) -> Option<refresh::Reason> {
        match self {
            Frame::None => None,
            Frame::InPage => Some(refresh::Reason::InPage),
        }
    }
}

/// What is on the glass, so the next pass can tell what moved.
///
/// Everything a press can change is in here, which is what makes the
/// comparison total: three lines, whether the big one is a fault, and which
/// key is under a finger.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Shown {
    pub display: String,
    pub fault: bool,
    pub expression: String,
    pub memory: String,
    pub down: i32,
}

/// What the window would be showing for this state.
pub fn shown(c: &engine::Calc, down: i32) -> Shown {
    Shown {
        display: c.display(),
        fault: c.is_fault(),
        expression: c.expression(),
        memory: c.memory_line().unwrap_or_default(),
        down,
    }
}

/// What changed between two of those.
pub fn frame_between(before: &Shown, after: &Shown) -> Frame {
    if before == after {
        Frame::None
    } else {
        Frame::InPage
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calcengine::{Calc, Key, Op};

    /// No key is under a finger. `view::NO_KEY`, written here because this
    /// module must not name the one that names a window.
    const NONE_DOWN: i32 = -1;

    #[test]
    fn a_pass_that_moved_nothing_owes_the_panel_nothing() {
        let c = Calc::new();
        assert_eq!(frame_between(&shown(&c, NONE_DOWN), &shown(&c, NONE_DOWN)), Frame::None);
        assert_eq!(Frame::None.reason(), None);
    }

    #[test]
    fn a_press_that_changed_a_line_owes_one_update_and_it_is_not_a_flash() {
        let mut c = Calc::new();
        let before = shown(&c, NONE_DOWN);
        c.press(Key::Digit(7));
        assert_eq!(frame_between(&before, &shown(&c, NONE_DOWN)), Frame::InPage);
        assert_eq!(Frame::InPage.reason(), Some(refresh::Reason::InPage));
        // The whole round's rule, asserted rather than remembered: no press on
        // this pad asks the panel for a flash.
        assert!(!refresh::for_reason(refresh::Reason::InPage).flashes());
    }

    #[test]
    fn a_cap_going_down_under_a_finger_is_a_change() {
        // Even when the arithmetic did not move: the reader is looking at the
        // key, and a press with no feedback is a press they make twice.
        let c = Calc::new();
        assert_eq!(frame_between(&shown(&c, NONE_DOWN), &shown(&c, 3)), Frame::InPage);
        assert_eq!(frame_between(&shown(&c, 3), &shown(&c, 3)), Frame::None);
    }

    #[test]
    fn the_comparison_sees_every_line_the_window_draws() {
        let mut c = Calc::new();
        c.press(Key::Digit(5));
        let base = shown(&c, NONE_DOWN);

        let mut a = c.clone();
        a.press(Key::Op(Op::Add));
        assert_ne!(shown(&a, NONE_DOWN).expression, base.expression);
        assert_eq!(frame_between(&base, &shown(&a, NONE_DOWN)), Frame::InPage);

        let mut b = c.clone();
        b.press(Key::MemStore);
        assert_ne!(shown(&b, NONE_DOWN).memory, base.memory);
        assert_eq!(frame_between(&base, &shown(&b, NONE_DOWN)), Frame::InPage);

        let mut d = c.clone();
        for k in [Key::Op(Op::Div), Key::Digit(0), Key::Equals] {
            d.press(k);
        }
        let faulted = shown(&d, NONE_DOWN);
        assert!(faulted.fault);
        assert_ne!(faulted.display, base.display);
        assert_eq!(frame_between(&base, &faulted), Frame::InPage);
    }

    #[test]
    fn every_key_of_a_whole_sum_owes_exactly_one_update() {
        // A press that changed nothing at all on the glass would be a press
        // that costs nothing, and there is not one in an ordinary sum: every
        // key here moves the display, the line above it, or both.
        let mut c = Calc::new();
        let script = [
            Key::Digit(1),
            Key::Digit(2),
            Key::Op(Op::Add),
            Key::Digit(3),
            Key::Op(Op::Mul),
            Key::Digit(4),
            Key::Equals,
        ];
        let mut owed = 0;
        for k in script {
            let before = shown(&c, NONE_DOWN);
            c.press(k);
            if frame_between(&before, &shown(&c, NONE_DOWN)) == Frame::InPage {
                owed += 1;
            }
        }
        assert_eq!(owed, script.len());
        assert_eq!(c.display(), "24");
    }
}

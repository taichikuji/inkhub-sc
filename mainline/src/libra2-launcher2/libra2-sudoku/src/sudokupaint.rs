//! What a pass of the Sudoku app's loop owes the panel (round 41b).
//!
//! `libra2-calculator/src/calcpaint.rs`'s arrangement and its reason, said again for a
//! grid: this file names no window, so `libra2-launcher/src/lib.rs` declares it and the
//! crate's ordinary test run walks the comparison that decides whether the
//! panel is touched at all.
//!
//! # Three answers, and the third is a puzzle that was replaced
//!
//! A digit, a pencil mark, a chosen cell and a Check are all one partial
//! update over the part that moved. A NEW PUZZLE is the one thing on this
//! screen that replaces every cell on the glass at once, and it earns the
//! panel's full waveform for the same reason a new game does in Chess: what is
//! under it has to go, and eighty-one cells changing under a fast two-level
//! update is what leaves a panel full of ghosts.

use crate::refresh;

/// What a pass owes the panel.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Frame {
    None,
    InPage,
    /// The puzzle itself was replaced.
    WholeGrid,
}

impl Frame {
    pub fn reason(self) -> Option<refresh::Reason> {
        match self {
            Frame::None => None,
            Frame::InPage => Some(refresh::Reason::InPage),
            Frame::WholeGrid => Some(refresh::Reason::ScreenChange),
        }
    }
}

/// No cell is chosen and no cap is under a finger.
pub const NONE: i32 = -1;

/// What is on the glass, so the next pass can tell what moved.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Shown {
    /// The clues, which are the puzzle itself. A new puzzle is exactly a
    /// change to this and to nothing else that matters.
    pub puzzle: String,
    /// The grid as it stands, clues and answers together.
    pub grid: String,
    /// The pencil marks, as one string, so the comparison is total.
    pub marks: String,
    pub selected: i32,
    pub wrong: Vec<usize>,
    pub message: String,
    pub caps: Vec<String>,
    pub filled: Vec<bool>,
    pub down: i32,
}

/// What the window would be showing for this state.
pub fn shown(
    game: &crate::sudokugame::Game,
    caps: &[crate::sudokulayout::Cap],
    down: i32,
) -> Shown {
    Shown {
        puzzle: game.puzzle.givens.to_line(),
        grid: game.grid().to_line(),
        marks: (0..crate::sudokugrid::CELLS)
            .map(|i| format!("{:03x}", game.marks(i)))
            .collect(),
        selected: game.selected.map(|i| i as i32).unwrap_or(NONE),
        wrong: game.wrong().to_vec(),
        message: game.message(),
        caps: caps.iter().map(|c| c.label.clone()).collect(),
        filled: caps.iter().map(|c| c.filled).collect(),
        down,
    }
}

/// What changed between two of those.
pub fn frame_between(before: &Shown, after: &Shown) -> Frame {
    if before == after {
        return Frame::None;
    }
    // A DIFFERENT SET OF CLUES IS A DIFFERENT PUZZLE, read off the clues
    // themselves rather than flagged by the caller. Nothing a reader does
    // inside a puzzle can change them, so there is no flag to set wrongly.
    if before.puzzle != after.puzzle {
        return Frame::WholeGrid;
    }
    Frame::InPage
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sudokugame::{Game, Tap};
    use crate::sudokugen::Level;
    use crate::sudokugrid::CELLS;
    use crate::sudokulayout::{lay_out, Control};

    fn a_game() -> Game {
        Game::new(Level::Steady, 41)
    }

    fn snap(g: &Game, down: i32) -> Shown {
        let l = lay_out(1264, 1680, g.level(), g.pencil).expect("the portrait");
        shown(g, &l.caps, down)
    }

    fn a_gap(g: &Game) -> usize {
        (0..CELLS).find(|&i| !g.is_given(i)).expect("a puzzle has gaps")
    }

    #[test]
    fn a_pass_that_moved_nothing_owes_the_panel_nothing() {
        let g = a_game();
        assert_eq!(frame_between(&snap(&g, NONE), &snap(&g, NONE)), Frame::None);
        assert_eq!(Frame::None.reason(), None);
    }

    #[test]
    fn a_digit_is_one_update_and_it_is_not_a_flash() {
        let mut g = a_game();
        let i = a_gap(&g);
        g.tap(Tap::Cell(i));
        let before = snap(&g, NONE);
        g.tap(Tap::Digit(5));
        let frame = frame_between(&before, &snap(&g, NONE));
        assert_eq!(frame, Frame::InPage);
        assert_eq!(Frame::InPage.reason(), Some(refresh::Reason::InPage));
        assert!(!refresh::for_reason(refresh::Reason::InPage).flashes());
    }

    #[test]
    fn a_new_puzzle_is_the_one_thing_on_this_screen_that_earns_a_flash() {
        let mut g = a_game();
        let before = snap(&g, NONE);
        g.tap(Tap::Control(Control::NewPuzzle));
        let frame = frame_between(&before, &snap(&g, NONE));
        assert_eq!(frame, Frame::WholeGrid);
        assert!(refresh::for_reason(frame.reason().unwrap()).flashes());

        // And so does the level control, because it brings a new puzzle too.
        let mut g = a_game();
        let before = snap(&g, NONE);
        g.tap(Tap::Control(Control::Level));
        assert_eq!(frame_between(&before, &snap(&g, NONE)), Frame::WholeGrid);
    }

    #[test]
    fn the_comparison_sees_every_mark_the_window_draws() {
        let mut g = a_game();
        let i = a_gap(&g);
        let base = snap(&g, NONE);

        // The chosen cell.
        let mut a = g.clone();
        a.tap(Tap::Cell(i));
        assert_ne!(snap(&a, NONE).selected, base.selected);
        assert_eq!(frame_between(&base, &snap(&a, NONE)), Frame::InPage);

        // A pencil mark, which changes nothing else at all.
        let mut b = g.clone();
        b.tap(Tap::Cell(i));
        b.tap(Tap::Control(Control::Pencil));
        b.tap(Tap::Digit(3));
        let noted = snap(&b, NONE);
        assert_ne!(noted.marks, base.marks);
        assert_eq!(noted.grid, base.grid, "a note is not an answer");

        // The pencil cap, which is the one that is ever emphasised.
        assert_ne!(noted.filled, base.filled);

        // Check, which changes the marked cells and the sentence.
        g.tap(Tap::Cell(i));
        let right = g.puzzle.answer.at(i);
        g.tap(Tap::Digit(if right == 9 { 1 } else { right + 1 }));
        g.tap(Tap::Control(Control::Check));
        let checked = snap(&g, NONE);
        assert_eq!(checked.wrong, vec![i]);
        assert_ne!(checked.message, base.message);
    }

    #[test]
    fn a_cap_going_down_under_a_finger_is_a_change() {
        let g = a_game();
        assert_eq!(frame_between(&snap(&g, NONE), &snap(&g, 4)), Frame::InPage);
        assert_eq!(frame_between(&snap(&g, 4), &snap(&g, 4)), Frame::None);
    }

    #[test]
    fn every_digit_of_a_filled_in_puzzle_owes_exactly_one_update() {
        // A press that changed nothing at all on the glass would be a press
        // that costs nothing, and there is not one in filling a puzzle in.
        let mut g = a_game();
        let mut owed = 0;
        let mut wrote = 0;
        for i in 0..CELLS {
            if g.is_given(i) {
                continue;
            }
            let before = snap(&g, NONE);
            g.tap(Tap::Cell(i));
            g.tap(Tap::Digit(g.puzzle.answer.at(i)));
            if frame_between(&before, &snap(&g, NONE)) == Frame::InPage {
                owed += 1;
            }
            wrote += 1;
        }
        assert_eq!(owed, wrote);
        assert!(g.is_finished());
    }
}

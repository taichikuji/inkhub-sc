//! What a pass of the 2048 app's loop owes the panel (round 41b).
//!
//! # ONE PARTIAL REFRESH PER MOVE, which is the brief's own words
//!
//! It is the whole reason this file exists, and it is a harder promise here
//! than on the Calculator's pad. A press on a pad moves one key and two lines;
//! a swipe here moves up to sixteen tiles at once, and a loop that redrew the
//! board as each of them settled would be four updates for one swipe on a
//! panel that takes a quarter of a second each time.
//!
//! So there is no animation and there is no intermediate state: a swipe is
//! read, `libra2-2048/src/tilesboard.rs` computes the board it arrives at, the new tile
//! is placed, and the whole of that reaches the glass in ONE update over the
//! part that changed. `libra2-hittest/src/main.rs` counts what the driver is handed
//! and holds this to it.
//!
//! # And it is a partial one
//!
//! A move never asks for a flash. Tiles cross the board and a two-level panel
//! carries a little ghosting of the old numbers, and the answer to that is
//! the same as everywhere else in this UI: a NEW GAME is the one thing here
//! that replaces the whole board at once, and it takes the full waveform,
//! which cleans up whatever the last game left behind.

use crate::refresh;

/// What a pass owes the panel.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Frame {
    None,
    InPage,
    /// The board was replaced wholesale. A new game and nothing else.
    WholeBoard,
}

impl Frame {
    pub fn reason(self) -> Option<refresh::Reason> {
        match self {
            Frame::None => None,
            Frame::InPage => Some(refresh::Reason::InPage),
            Frame::WholeBoard => Some(refresh::Reason::ScreenChange),
        }
    }
}

/// No cap is under a finger.
pub const NONE: i32 = -1;

/// What is on the glass, so the next pass can tell what moved.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Shown {
    pub board: String,
    pub score: u32,
    pub best: u32,
    pub message: String,
    /// How many moves have been played. It is in here because a swipe that
    /// merged nothing and scored nothing still moved tiles, and the board
    /// alone would tell the comparison so; this is what makes a NEW GAME on a
    /// board that happens to look the same tell itself apart.
    pub moves: u32,
    pub caps: Vec<String>,
    pub down: i32,
}

/// What the window would be showing for this state.
pub fn shown(game: &crate::tilesgame::Game, caps: &[crate::tileslayout::Cap], down: i32) -> Shown {
    Shown {
        board: game.board.to_line(),
        score: game.score,
        best: game.best,
        message: game.message(),
        moves: game.moves,
        caps: caps.iter().map(|c| c.label.clone()).collect(),
        down,
    }
}

/// What changed between two of those.
pub fn frame_between(before: &Shown, after: &Shown) -> Frame {
    if before == after {
        return Frame::None;
    }
    // A GAME THAT WENT BACK TO NO MOVES IS A NEW GAME, read off the move count
    // rather than flagged by the caller: nothing else can take it back to
    // zero, and a new game is the one thing on this screen that replaces every
    // tile at once.
    if after.moves == 0 && before.moves > 0 {
        return Frame::WholeBoard;
    }
    Frame::InPage
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tilesboard::{Board, Direction};
    use crate::tilesgame::Game;
    use crate::tileslayout::{lay_out, Control};

    fn caps() -> Vec<crate::tileslayout::Cap> {
        lay_out(1264, 1680).expect("the portrait").caps
    }

    fn snap(g: &Game, down: i32) -> Shown {
        shown(g, &caps(), down)
    }

    #[test]
    fn a_pass_that_moved_nothing_owes_the_panel_nothing() {
        let g = Game::new(41, 0);
        assert_eq!(frame_between(&snap(&g, NONE), &snap(&g, NONE)), Frame::None);
        assert_eq!(Frame::None.reason(), None);
    }

    #[test]
    fn a_move_is_exactly_one_update_and_it_is_not_a_flash() {
        // The brief's own promise, asserted: one partial refresh per move.
        let mut g = Game::new(41, 0);
        g.board = Board::from_line("2 2 0 0 0 0 0 0 0 0 0 0 0 0 0 0").unwrap();
        let before = snap(&g, NONE);
        assert!(g.swipe(Direction::Left));
        let frame = frame_between(&before, &snap(&g, NONE));
        assert_eq!(frame, Frame::InPage, "one update");
        assert!(
            !refresh::for_reason(frame.reason().unwrap()).flashes(),
            "and it is a partial one"
        );
    }

    #[test]
    fn a_swipe_that_moved_nothing_owes_the_panel_nothing_at_all() {
        let mut g = Game::new(41, 0);
        g.board =
            Board::from_line("2 4 8 16 32 64 128 256 512 1024 2048 4096 8192 16384 32768 65536")
                .unwrap();
        let before = snap(&g, NONE);
        assert!(!g.swipe(Direction::Left));
        assert_eq!(frame_between(&before, &snap(&g, NONE)), Frame::None);
    }

    #[test]
    fn a_new_game_is_the_one_thing_on_this_screen_that_earns_a_flash() {
        let mut g = Game::new(41, 0);
        g.board = Board::from_line("2 2 0 0 0 0 0 0 0 0 0 0 0 0 0 0").unwrap();
        g.swipe(Direction::Left);
        let before = snap(&g, NONE);
        g.restart(42);
        let frame = frame_between(&before, &snap(&g, NONE));
        assert_eq!(frame, Frame::WholeBoard);
        assert!(refresh::for_reason(frame.reason().unwrap()).flashes());
    }

    #[test]
    fn the_comparison_sees_every_line_the_window_draws() {
        let mut g = Game::new(41, 0);
        g.board = Board::from_line("2 2 0 0 0 0 0 0 0 0 0 0 0 0 0 0").unwrap();
        let base = snap(&g, NONE);
        g.swipe(Direction::Left);
        let after = snap(&g, NONE);
        assert_ne!(after.board, base.board);
        assert_ne!(after.score, base.score);
        assert_ne!(after.best, base.best);
        assert_ne!(after.message, base.message);
        assert_ne!(after.moves, base.moves);
    }

    #[test]
    fn a_cap_going_down_under_a_finger_is_a_change() {
        let g = Game::new(41, 0);
        assert_eq!(frame_between(&snap(&g, NONE), &snap(&g, 0)), Frame::InPage);
        assert_eq!(frame_between(&snap(&g, 0), &snap(&g, 0)), Frame::None);
        assert_eq!(caps()[0].control, Control::NewGame);
    }

    #[test]
    fn a_whole_game_of_swipes_owes_one_update_for_every_move_that_moved() {
        let mut g = Game::new(31, 0);
        let mut owed = 0;
        let mut moved = 0;
        for step in 0..200 {
            let before = snap(&g, NONE);
            let d = Direction::ALL[step % 4];
            if g.swipe(d) {
                moved += 1;
            }
            match frame_between(&before, &snap(&g, NONE)) {
                Frame::None => {}
                Frame::InPage => owed += 1,
                Frame::WholeBoard => panic!("a swipe asked for a flash"),
            }
            if g.is_over() {
                break;
            }
        }
        assert!(moved > 0);
        assert_eq!(owed, moved, "one update per move that moved, and none for one that did not");
    }
}

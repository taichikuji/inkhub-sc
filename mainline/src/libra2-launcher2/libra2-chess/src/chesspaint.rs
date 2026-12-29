//! What a pass of the Chess app's loop owes the panel (round 41b).
//!
//! # Why it is a module of its own
//!
//! `libra2-calculator/src/calcpaint.rs`'s arrangement and its reason, said again.
//! `libra2-chess/src/chessview.rs` names the generated Slint module, so only the app and
//! the two harnesses can compile it and nothing in it is ever walked by
//! `cargo test`. This file names no window at all, so `libra2-launcher/src/lib.rs` declares
//! it and the crate's ordinary test run walks the comparison that decides
//! whether the panel is touched.
//!
//! # Three answers here and not the Calculator's two
//!
//! A pad has nothing on it that replaces the whole glass at once. A chess
//! board has two things that do: a new game, which puts thirty-two pieces back
//! where they started, and a resumed game, which puts a board on an app that
//! was showing none. Both earn the flash the panel's own full waveform is for,
//! and everything else on this screen - a piece picked up, a move played, a
//! control pressed, the engine's answer - is one partial update over the part
//! that moved.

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

/// What is on the glass, so the next pass can tell what moved.
///
/// Everything a tap can change is in here, which is what makes the comparison
/// total. `board` is the position's own FEN, which is the shortest complete
/// description of a board there is and which round 41b already writes to the
/// card, so nothing had to be invented for it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Shown {
    pub board: String,
    pub selected: i32,
    pub targets: Vec<u8>,
    pub from: i32,
    pub to: i32,
    pub message: String,
    pub moves: String,
    pub controls: Vec<String>,
    pub filled: Vec<bool>,
    pub down: i32,
}

/// No square is picked up and no control is under a finger.
///
/// `calcview::NO_KEY`'s own value, spelled here because this module must not
/// name the one that names a window.
pub const NONE: i32 = -1;

/// What the window would be showing for this state.
pub fn shown(
    game: &crate::chessgame::Game,
    controls: &[crate::chesslayout::Cap],
    down: i32,
) -> Shown {
    let last = game.last_move();
    Shown {
        board: game.position().to_fen(),
        selected: game.selected.map(|s| s as i32).unwrap_or(NONE),
        targets: game.targets(),
        from: last.map(|m| m.from as i32).unwrap_or(NONE),
        to: last.map(|m| m.to as i32).unwrap_or(NONE),
        message: game.message(),
        moves: moves_line(game.notation()),
        controls: controls.iter().map(|c| c.label.clone()).collect(),
        filled: controls.iter().map(|c| c.filled).collect(),
        down,
    }
}

/// The move list, on the one line there is room for.
///
/// THE END OF IT AND NOT THE START. A reader looking at that line wants to
/// know what just happened, so the line carries the last few moves and the
/// game before them is the board itself. The number of pairs is what fits, and
/// what fits is a property of the line's width, which is why the caller passes
/// nothing and this is a fixed count: six pairs is about sixty characters at
/// `Theme.size-label`, which is what the narrower of the two surfaces has room
/// for.
pub const PAIRS_SHOWN: usize = 6;

pub fn moves_line(notation: &[String]) -> String {
    if notation.is_empty() {
        return String::new();
    }
    // Pairs, numbered the way a score sheet is: one number per White move,
    // with Black's answer beside it.
    let mut pairs: Vec<String> = Vec::new();
    let mut i = 0;
    while i < notation.len() {
        let n = i / 2 + 1;
        let white = &notation[i];
        match notation.get(i + 1) {
            Some(black) => pairs.push(format!("{n}. {white} {black}")),
            None => pairs.push(format!("{n}. {white}")),
        }
        i += 2;
    }
    let from = pairs.len().saturating_sub(PAIRS_SHOWN);
    pairs[from..].join("   ")
}

/// What changed between two of those.
pub fn frame_between(before: &Shown, after: &Shown) -> Frame {
    if before == after {
        return Frame::None;
    }
    // A BOARD THAT WENT BACK TO THE START IS A NEW GAME, and a new game is the
    // one thing on this screen that replaces every piece on the glass at once.
    // Read off the position rather than flagged by the caller, so there is no
    // flag to set wrongly: the starting position is reachable no other way,
    // because undo to the start is the same event and wants the same flash.
    let start = crate::chessboard::Position::start().to_fen();
    if after.board == start && before.board != start {
        return Frame::WholeBoard;
    }
    Frame::InPage
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chessboard::{square_from_name, Move};
    use crate::chessengine::Strength;
    use crate::chessgame::{Game, Tap};
    use crate::chesslayout::{lay_out, Control, PLAYING};

    fn at(name: &str) -> u8 {
        square_from_name(name).expect(name)
    }

    fn caps(game: &Game) -> Vec<crate::chesslayout::Cap> {
        lay_out(1264, 1680, game.controls(), game.strength).expect("the portrait").controls
    }

    fn snap(game: &Game, down: i32) -> Shown {
        shown(game, &caps(game), down)
    }

    #[test]
    fn a_pass_that_moved_nothing_owes_the_panel_nothing() {
        let g = Game::new(Strength::Steady);
        assert_eq!(frame_between(&snap(&g, NONE), &snap(&g, NONE)), Frame::None);
        assert_eq!(Frame::None.reason(), None);
    }

    #[test]
    fn picking_a_piece_up_is_one_update_and_it_is_not_a_flash() {
        let mut g = Game::new(Strength::Steady);
        let before = snap(&g, NONE);
        g.tap(Tap::Square(at("e2")));
        assert_eq!(frame_between(&before, &snap(&g, NONE)), Frame::InPage);
        assert_eq!(Frame::InPage.reason(), Some(refresh::Reason::InPage));
        assert!(!refresh::for_reason(refresh::Reason::InPage).flashes());
    }

    #[test]
    fn a_move_is_one_update_and_it_is_not_a_flash() {
        let mut g = Game::new(Strength::Steady);
        g.tap(Tap::Square(at("e2")));
        let before = snap(&g, NONE);
        g.tap(Tap::Square(at("e4")));
        let frame = frame_between(&before, &snap(&g, NONE));
        assert_eq!(frame, Frame::InPage);
        assert!(!refresh::for_reason(frame.reason().unwrap()).flashes());
    }

    #[test]
    fn a_new_game_is_the_one_thing_on_this_screen_that_earns_a_flash() {
        let mut g = Game::new(Strength::Steady);
        g.tap(Tap::Square(at("e2")));
        g.tap(Tap::Square(at("e4")));
        g.engine_played(Move::plain(at("e7"), at("e5")));
        let before = snap(&g, NONE);
        g.tap(Tap::Control(Control::NewGame));
        let frame = frame_between(&before, &snap(&g, NONE));
        assert_eq!(frame, Frame::WholeBoard);
        assert!(refresh::for_reason(frame.reason().unwrap()).flashes());
    }

    #[test]
    fn a_board_that_was_already_at_the_start_does_not_flash_again() {
        let mut g = Game::new(Strength::Steady);
        let before = snap(&g, NONE);
        g.tap(Tap::Square(at("e2")));
        // Picking a piece up on the starting board is a partial update, not a
        // second flash of a board that never moved.
        assert_eq!(frame_between(&before, &snap(&g, NONE)), Frame::InPage);
    }

    #[test]
    fn a_control_going_down_under_a_finger_is_a_change() {
        let g = Game::new(Strength::Steady);
        assert_eq!(frame_between(&snap(&g, NONE), &snap(&g, 1)), Frame::InPage);
        assert_eq!(frame_between(&snap(&g, 1), &snap(&g, 1)), Frame::None);
    }

    #[test]
    fn the_comparison_sees_every_line_the_window_draws() {
        let mut g = Game::new(Strength::Steady);
        let base = snap(&g, NONE);

        // The strength, which changes a control's word and nothing else.
        let mut a = g.clone();
        a.tap(Tap::Control(Control::Strength));
        assert_ne!(snap(&a, NONE).controls, base.controls);
        assert_eq!(frame_between(&base, &snap(&a, NONE)), Frame::InPage);

        // The picked-up square and the squares it offers.
        let mut b = g.clone();
        b.tap(Tap::Square(at("g1")));
        let picked = snap(&b, NONE);
        assert_ne!(picked.selected, base.selected);
        assert_ne!(picked.targets, base.targets);

        // The sentence, and the marks on the two squares that moved.
        g.tap(Tap::Square(at("e2")));
        g.tap(Tap::Square(at("e4")));
        let moved = snap(&g, NONE);
        assert_ne!(moved.message, base.message);
        assert_ne!(moved.moves, base.moves);
        assert_eq!(moved.from, at("e2") as i32);
        assert_eq!(moved.to, at("e4") as i32);
    }

    #[test]
    fn the_move_list_is_numbered_the_way_a_score_sheet_is() {
        assert_eq!(moves_line(&[]), "");
        assert_eq!(moves_line(&["e4".into()]), "1. e4");
        assert_eq!(moves_line(&["e4".into(), "e5".into()]), "1. e4 e5");
        assert_eq!(
            moves_line(&["e4".into(), "e5".into(), "Nf3".into()]),
            "1. e4 e5   2. Nf3"
        );
    }

    #[test]
    fn the_move_list_keeps_the_end_of_the_game_and_never_the_start() {
        let long: Vec<String> = (0..40).map(|i| format!("m{i}")).collect();
        let line = moves_line(&long);
        assert!(line.starts_with("15. "), "{line}");
        assert!(line.ends_with("m39"), "{line}");
        assert_eq!(line.matches(". ").count(), PAIRS_SHOWN);
    }

    #[test]
    fn the_promotion_row_and_the_ordinary_row_are_different_screens() {
        let mut g = Game::new(Strength::Steady);
        g.tap(Tap::Square(at("e2")));
        let before = snap(&g, NONE);
        assert_eq!(before.controls, vec!["Undo", "Steady", "New game"]);
        assert_eq!(before.filled, vec![false, false, false]);

        let mut p = Game::new(Strength::Steady);
        p.tap(Tap::Control(Control::Undo));
        let promoting = lay_out(1264, 1680, &crate::chesslayout::PROMOTING, p.strength)
            .expect("the portrait");
        let after = shown(&p, &promoting.controls, NONE);
        assert_ne!(after.controls, before.controls);
        assert_eq!(after.filled, vec![true, false, false, false]);
        assert_eq!(frame_between(&before, &after), Frame::InPage);
        // And PLAYING is what an ordinary board shows.
        assert_eq!(g.controls(), &PLAYING);
    }
}

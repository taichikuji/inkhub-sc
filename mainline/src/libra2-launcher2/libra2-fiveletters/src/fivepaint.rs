//! What a pass of the Five letters app's loop owes the panel (round 41d).
//!
//! # A keystroke is one partial update and a round is one flash
//!
//! This app is typed on, so its budget is the Notes app's rather than the
//! Blocks app's: a letter lands, one slot of the board changes, one key cap
//! goes down and comes back up, and none of that is worth a flash. What IS
//! worth one is a new round, because the whole board and every mark on the
//! keyboard are replaced at once and a panel that has been taking partials for
//! six guesses carries the ghosts of all of them.
//!
//! # The keyboard's marks are part of the comparison
//!
//! They have to be: submitting a guess changes five slots on the board AND up
//! to five caps 700 px away, and a comparison that only watched the board
//! would put the guess on the glass and leave the keyboard saying what it said
//! before. [`Shown::keys`] is the twenty six marks as one line.

use crate::refresh;

/// What a pass owes the panel.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Frame {
    None,
    InPage,
    /// The board was replaced wholesale. A new round, and nothing else.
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

/// What is on the glass, so the next pass can tell what changed.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Shown {
    /// The six rows, letters and marks together.
    pub board: String,
    /// The twenty six letters' marks, in alphabetical order.
    pub keys: String,
    /// The sentence under the title.
    pub note: String,
    /// Which round this is: the mode and the answer, so a new round tells
    /// itself apart from a board that happens to look the same.
    pub round: String,
    pub caps: Vec<String>,
    /// The keyboard's own caps, which change when a layer or a latch does.
    pub layer: Vec<String>,
    pub down: i32,
    pub key_down: i32,
}

/// The letter and mark of every slot, as one line.
///
/// A LETTER AND A MARK PER SLOT, because both can change on their own: a
/// letter appears as it is typed with no mark at all, and the five marks
/// arrive together when the guess is submitted.
pub fn board_line(g: &crate::fivegame::Game) -> String {
    let rows = g.rows();
    let mut out = String::with_capacity(crate::fivelayout::SLOTS * 2);
    for row in 0..crate::fivegame::GUESSES {
        let guessed = g.guesses.get(row);
        let typing = row == g.guesses.len();
        for i in 0..crate::fivewords::LEN {
            let (letter, mark) = match (guessed, typing) {
                (Some(word), _) => (
                    word.chars().nth(i).unwrap_or(' '),
                    match rows[row][i] {
                        crate::fivegame::Mark::Right => 'R',
                        crate::fivegame::Mark::Elsewhere => 'E',
                        crate::fivegame::Mark::Miss => 'M',
                    },
                ),
                (None, true) => (g.typing.chars().nth(i).unwrap_or(' '), '.'),
                (None, false) => (' ', '.'),
            };
            out.push(letter);
            out.push(mark);
        }
    }
    out
}

/// The twenty six letters' marks, in alphabetical order.
pub fn keys_line(g: &crate::fivegame::Game) -> String {
    ('a'..='z')
        .map(|c| match g.key_mark(c) {
            Some(crate::fivegame::Mark::Right) => 'R',
            Some(crate::fivegame::Mark::Elsewhere) => 'E',
            Some(crate::fivegame::Mark::Miss) => 'M',
            None => '.',
        })
        .collect()
}

/// Which round this is, in a form the comparison can hold on to.
pub fn round_of(g: &crate::fivegame::Game) -> String {
    match g.mode {
        crate::fivegame::Mode::Daily(day) => format!("daily {day} {}", g.answer),
        crate::fivegame::Mode::Practice => format!("practice {}", g.answer),
    }
}

/// What the window would be showing for this state.
pub fn shown(
    game: &crate::fivegame::Game,
    caps: &[crate::fivelayout::Cap],
    keys: &[crate::keyboard::Cap],
    down: i32,
    key_down: i32,
) -> Shown {
    Shown {
        board: board_line(game),
        keys: keys_line(game),
        note: game.message(),
        round: round_of(game),
        caps: caps.iter().map(|c| c.label.clone()).collect(),
        layer: keys.iter().map(|c| c.label.clone()).collect(),
        down,
        key_down,
    }
}

/// What changed between two of those.
pub fn frame_between(before: &Shown, after: &Shown) -> Frame {
    if before == after {
        return Frame::None;
    }
    // A DIFFERENT ROUND IS A DIFFERENT BOARD, read off the round rather than
    // flagged by the caller: nothing else changes it, and a new round is the
    // one thing on this screen that replaces every slot and every mark at once.
    if after.round != before.round {
        return Frame::WholeBoard;
    }
    Frame::InPage
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fivegame::{Game, Mark, Record};
    use crate::fivelayout::lay_out;
    use crate::fivewords::Words;

    fn words() -> Words {
        let mut list = vec![
            "abbey", "brace", "crane", "erase", "geese", "slate", "steel", "toast",
        ];
        list.sort_unstable();
        Words::load(&list.join("\n")).expect("a list this test wrote")
    }

    fn page() -> (Vec<crate::fivelayout::Cap>, Vec<crate::keyboard::Cap>) {
        let l = lay_out(1264, 1680).expect("the portrait");
        let keys = l.keyboard().caps();
        (l.caps, keys)
    }

    fn snap(g: &Game, down: i32, key_down: i32) -> Shown {
        let (caps, keys) = page();
        shown(g, &caps, &keys, down, key_down)
    }

    #[test]
    fn a_pass_that_changed_nothing_owes_the_panel_nothing() {
        let g = Game::daily(&words(), 0, Record::default());
        assert_eq!(frame_between(&snap(&g, NONE, NONE), &snap(&g, NONE, NONE)), Frame::None);
        assert_eq!(Frame::None.reason(), None);
    }

    #[test]
    fn a_letter_typed_is_one_partial_update_and_it_is_not_a_flash() {
        let w = words();
        let mut g = Game::daily(&w, 0, Record::default());
        let before = snap(&g, NONE, NONE);
        assert!(g.letter('c'));
        let frame = frame_between(&before, &snap(&g, NONE, NONE));
        assert_eq!(frame, Frame::InPage);
        assert!(!refresh::for_reason(frame.reason().unwrap()).flashes());
    }

    #[test]
    fn a_guess_submitted_moves_the_board_and_the_keyboard_together() {
        let w = words();
        let mut g = Game::daily(&w, 0, Record::default());
        g.answer = "crane".to_string();
        let before = snap(&g, NONE, NONE);
        g.typing = "slate".to_string();
        assert!(g.submit(&w));
        let after = snap(&g, NONE, NONE);
        assert_ne!(after.board, before.board, "the row was marked");
        assert_ne!(after.keys, before.keys, "and so were the caps");
        assert_eq!(frame_between(&before, &after), Frame::InPage);
    }

    #[test]
    fn a_new_round_is_the_one_thing_on_this_screen_that_earns_a_flash() {
        let w = words();
        let mut g = Game::daily(&w, 0, Record::default());
        g.typing = "slate".to_string();
        g.submit(&w);
        let before = snap(&g, NONE, NONE);
        let fresh = Game::practice(&w, 41, g.record);
        let frame = frame_between(&before, &snap(&fresh, NONE, NONE));
        assert_eq!(frame, Frame::WholeBoard);
        assert!(refresh::for_reason(frame.reason().unwrap()).flashes());
    }

    #[test]
    fn a_cap_and_a_key_going_down_under_a_finger_are_both_changes() {
        let g = Game::daily(&words(), 0, Record::default());
        assert_eq!(frame_between(&snap(&g, NONE, NONE), &snap(&g, 0, NONE)), Frame::InPage);
        assert_eq!(frame_between(&snap(&g, NONE, NONE), &snap(&g, NONE, 4)), Frame::InPage);
        assert_eq!(frame_between(&snap(&g, 0, 4), &snap(&g, 0, 4)), Frame::None);
    }

    #[test]
    fn the_board_line_carries_a_letter_and_a_mark_for_every_slot() {
        let w = words();
        let mut g = Game::daily(&w, 0, Record::default());
        g.answer = "crane".to_string();
        let empty = board_line(&g);
        assert_eq!(empty.len(), crate::fivelayout::SLOTS * 2);
        assert!(empty.chars().all(|c| c == ' ' || c == '.'), "{empty:?}");
        g.typing = "cr".to_string();
        assert_eq!(&board_line(&g)[0..4], "c.r.", "typed letters carry no mark yet");
        g.typing = "crane".to_string();
        g.submit(&w);
        assert_eq!(&board_line(&g)[0..10], "cRrRaRnReR", "and a guess carries five");
    }

    #[test]
    fn the_keys_line_is_the_twenty_six_letters_in_order() {
        let w = words();
        let mut g = Game::daily(&w, 0, Record::default());
        g.answer = "crane".to_string();
        assert_eq!(keys_line(&g), ".".repeat(26));
        g.typing = "abbey".to_string();
        g.submit(&w);
        let line: Vec<char> = keys_line(&g).chars().collect();
        assert_eq!(line[0], 'E', "a is somewhere else");
        assert_eq!(line[1], 'M', "b is not in the word");
        assert_eq!(line[4], 'E', "e is somewhere else");
        assert_eq!(line[24], 'M', "y is not in the word");
        assert_eq!(line[2], '.', "c has not been tried");
        assert_eq!(g.key_mark('a'), Some(Mark::Elsewhere));
    }

    #[test]
    fn a_whole_round_of_typing_never_asks_for_a_flash() {
        let w = words();
        let mut g = Game::daily(&w, 0, Record::default());
        g.answer = "crane".to_string();
        let mut shown_now = snap(&g, NONE, NONE);
        let mut updates = 0;
        for guess in ["slate", "toast", "brace", "erase", "geese", "steel"] {
            for c in guess.chars() {
                g.letter(c);
                let after = snap(&g, NONE, NONE);
                match frame_between(&shown_now, &after) {
                    Frame::None => {}
                    Frame::InPage => updates += 1,
                    Frame::WholeBoard => panic!("a letter asked for a flash"),
                }
                shown_now = after;
            }
            g.submit(&w);
            let after = snap(&g, NONE, NONE);
            assert_eq!(frame_between(&shown_now, &after), Frame::InPage);
            shown_now = after;
            updates += 1;
        }
        assert_eq!(updates, 6 * 5 + 6, "one update per letter and one per guess");
    }
}

//! What a pass of the Blocks app's loop owes the panel (round 41d).
//!
//! # The field goes down on the FAST waveform, on every step
//!
//! It is the reason this file exists and it is a harder promise than 2048's.
//! 2048 moves once a swipe; this game moves a piece down a row every 800 ms at
//! level 1 and every 200 ms at level 10, which is five updates a second on a
//! panel whose sixteen-level mode takes about 400 ms and flashes. A game drawn
//! that way would be unplayable and would strobe.
//!
//! So the field is TWO LEVELS by construction (`libra2-blocks/src/blocksboard.rs`: a cell is
//! filled or it is not), `libra2-blocks/src/blockslayout.rs::field_zone` is the rectangle it
//! occupies, and `libra2-blocks/src/blocksview.rs::draw` blits every piece of a step's
//! damage through the quantiser inside that zone. A paint whose every piece
//! was quantised is a paint `libra2-ui/src/fb.rs` knows is two level, and
//! `refresh::Refresh::over_two_level_pixels` turns the in-page AUTO partial it
//! would otherwise have sent into DU: about 260 ms and no flash.
//!
//! `libra2-hittest/src/main.rs` counts what the driver is handed, reads the waveform
//! off it and holds this app to it.
//!
//! # And the panels beside the field update only when they change
//!
//! The score, the lines, the level, the two previews and the sentence are
//! ordinary page content in ordinary greys, and they change perhaps once every
//! few seconds. They are a SECOND update, of their own, over their own
//! rectangles, and a step that only moved a piece down a row does not touch
//! them at all. [`Frame`] carries the two facts separately so the loop can act
//! on them separately.
//!
//! # One thing on this screen flashes, and it is a new game
//!
//! A new game replaces the whole field at once, and a two-level panel that has
//! been driven with DU for a few hundred steps carries the ghosts of every
//! piece that has been on it. The flash is what cleans that up, and it is the
//! same answer every other app of ours gives to the same question.

use crate::refresh;

/// What a pass owes the panel.
///
/// Two independent facts and a third that overrides both, rather than one
/// enum, because a line clear is genuinely both at once: the field changed AND
/// the score did, and they go down as two updates with two waveforms.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Frame {
    /// The field changed. A two-level partial over the field's own rectangle.
    pub field: bool,
    /// Something beside the field changed. An ordinary in-page partial.
    pub page: bool,
    /// The whole screen was replaced. A new game, and nothing else.
    pub whole: bool,
}

impl Frame {
    /// Nothing at all, which is the ordinary state of an idle pass.
    pub const NOTHING: Frame = Frame { field: false, page: false, whole: false };

    /// Only the field, which is what a step of gravity owes.
    pub const FIELD: Frame = Frame { field: true, page: false, whole: false };

    pub fn nothing(self) -> bool {
        self == Frame::NOTHING
    }

    /// How many updates the driver is handed for this pass.
    pub fn updates(self) -> usize {
        if self.whole {
            return 1;
        }
        usize::from(self.field) + usize::from(self.page)
    }

    /// Why this paint is happening, or nothing at all.
    pub fn reason(self) -> Option<refresh::Reason> {
        if self.whole {
            Some(refresh::Reason::ScreenChange)
        } else if self.field || self.page {
            Some(refresh::Reason::InPage)
        } else {
            None
        }
    }
}

/// No cap is under a finger.
pub const NONE: i32 = -1;

/// What is on the glass, so the next pass can tell what moved.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Shown {
    /// The field with the falling piece drawn into it, which is what the glass
    /// actually carries: a piece one row lower is a different field.
    pub field: String,
    pub hold: String,
    pub next: String,
    pub score: u32,
    pub lines: u32,
    pub level: u32,
    pub message: String,
    /// How many games this file has held, which is what tells a new game on an
    /// empty field from the empty field it started on.
    pub games: u32,
    pub caps: Vec<String>,
    pub down: i32,
}

/// The field with the falling piece in it, as one line.
///
/// A SECOND LINE AND NOT THE FIELD'S OWN. `blocksboard::Field::to_line` is the
/// LOCKED field, which is what goes on the card; this is what is drawn, which
/// is that plus the four cells of the piece on its way down. The comparison
/// has to see the second one or a piece falling through empty space would owe
/// the panel nothing.
pub fn drawn_field(g: &crate::blocksgame::Game) -> String {
    let mut cells: Vec<char> = g.field.to_line().chars().collect();
    if !g.over {
        for (r, c) in g.falling.cells() {
            if r >= 0 && c >= 0 && r < crate::blocksboard::ROWS as i32 && c < crate::blocksboard::COLS as i32
            {
                cells[r as usize * crate::blocksboard::COLS + c as usize] = '#';
            }
        }
    }
    cells.into_iter().collect()
}

/// What the window would be showing for this state.
pub fn shown(
    game: &crate::blocksgame::Game,
    caps: &[crate::blockslayout::Cap],
    down: i32,
) -> Shown {
    Shown {
        field: drawn_field(game),
        hold: game.hold.map(|p| p.as_char().to_string()).unwrap_or_default(),
        next: game.next.as_char().to_string(),
        score: game.score,
        lines: game.lines,
        level: game.level(),
        message: game.message(),
        games: game.games,
        caps: caps
            .iter()
            .map(|c| crate::blockslayout::label_of(c.control, game.paused))
            .collect(),
        down,
    }
}

/// What changed between two of those.
pub fn frame_between(before: &Shown, after: &Shown) -> Frame {
    if before == after {
        return Frame::NOTHING;
    }
    // A GAME THAT COUNTED ONE MORE GAME IS A NEW GAME, read off the count
    // rather than flagged by the caller: nothing else moves it, and a new game
    // is the one thing on this screen that replaces every cell at once.
    if after.games != before.games {
        return Frame { field: true, page: true, whole: true };
    }
    Frame {
        field: after.field != before.field,
        page: after.hold != before.hold
            || after.next != before.next
            || after.score != before.score
            || after.lines != before.lines
            || after.level != before.level
            || after.message != before.message
            || after.caps != before.caps
            || after.down != before.down,
        whole: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocksboard::{Field, Piece, COLS, ROWS};
    use crate::blocksgame::Game;
    use crate::blockslayout::{lay_out, Control};

    fn caps() -> Vec<crate::blockslayout::Cap> {
        lay_out(1264, 1680).expect("the portrait").caps
    }

    fn snap(g: &Game, down: i32) -> Shown {
        shown(g, &caps(), down)
    }

    #[test]
    fn a_pass_that_moved_nothing_owes_the_panel_nothing() {
        let g = Game::new(41, 0);
        let frame = frame_between(&snap(&g, NONE), &snap(&g, NONE));
        assert!(frame.nothing());
        assert_eq!(frame.reason(), None);
        assert_eq!(frame.updates(), 0);
    }

    #[test]
    fn a_step_of_gravity_is_the_field_alone_and_it_is_not_a_flash() {
        let mut g = Game::new(41, 0);
        let before = snap(&g, NONE);
        assert!(g.step());
        let frame = frame_between(&before, &snap(&g, NONE));
        assert_eq!(frame, Frame::FIELD, "the field moved and nothing beside it did");
        assert_eq!(frame.updates(), 1, "one update");
        assert!(
            !refresh::for_reason(frame.reason().unwrap()).flashes(),
            "and it is a partial one"
        );
    }

    #[test]
    fn a_turn_and_a_move_are_the_field_alone_as_well() {
        let mut g = Game::new(41, 0);
        for act in ["rotate", "left", "right", "soft"] {
            let before = snap(&g, NONE);
            let moved = match act {
                "rotate" => g.rotate(),
                "left" => g.shift(-1),
                "right" => g.shift(1),
                _ => g.soft_drop(),
            };
            let frame = frame_between(&before, &snap(&g, NONE));
            if moved {
                assert_eq!(frame, Frame::FIELD, "{act}");
            } else {
                assert!(frame.nothing(), "{act} moved nothing and owes nothing");
            }
        }
    }

    #[test]
    fn a_line_clear_is_the_field_and_the_page_and_two_updates() {
        let mut g = Game::new(41, 0);
        for c in 0..COLS as i32 {
            g.field.set(ROWS as i32 - 1, c, !(3..7).contains(&c));
        }
        g.falling = crate::blocksboard::Falling { piece: Piece::I, turn: 0, row: 0, col: 3 };
        let before = snap(&g, NONE);
        assert!(g.hard_drop());
        let frame = frame_between(&before, &snap(&g, NONE));
        assert!(frame.field, "the row came out");
        assert!(frame.page, "and the score went up");
        assert!(!frame.whole, "and the panel is not flashed for it");
        assert_eq!(frame.updates(), 2, "one for the field and one for the numbers");
    }

    #[test]
    fn a_new_game_is_the_one_thing_on_this_screen_that_earns_a_flash() {
        let mut g = Game::new(41, 0);
        g.hard_drop();
        let before = snap(&g, NONE);
        g.restart(42);
        let frame = frame_between(&before, &snap(&g, NONE));
        assert!(frame.whole);
        assert_eq!(frame.updates(), 1);
        assert!(refresh::for_reason(frame.reason().unwrap()).flashes());
    }

    #[test]
    fn a_paused_game_owes_the_panel_nothing_however_long_it_sits_there() {
        let mut g = Game::new(41, 0);
        g.set_paused(true);
        let shown_now = snap(&g, NONE);
        for pass in 0..50 {
            assert!(!g.step(), "pass {pass}");
            assert!(frame_between(&shown_now, &snap(&g, NONE)).nothing(), "pass {pass}");
        }
    }

    #[test]
    fn pausing_is_the_page_and_not_the_field() {
        let mut g = Game::new(41, 0);
        let before = snap(&g, NONE);
        assert!(g.set_paused(true));
        let frame = frame_between(&before, &snap(&g, NONE));
        assert!(!frame.field, "no piece moved");
        assert!(frame.page, "the sentence and the Pause cap both changed");
        assert_eq!(frame.updates(), 1);
    }

    #[test]
    fn the_comparison_sees_the_piece_on_its_way_down_and_not_only_the_locked_field() {
        let mut g = Game::new(41, 0);
        let locked = g.field.to_line();
        let before = snap(&g, NONE);
        assert!(g.step());
        assert_eq!(g.field.to_line(), locked, "nothing has locked yet");
        assert_ne!(snap(&g, NONE).field, before.field, "and the glass changed anyway");
    }

    #[test]
    fn a_cap_going_down_under_a_finger_is_the_page_and_not_the_field() {
        let g = Game::new(41, 0);
        let frame = frame_between(&snap(&g, NONE), &snap(&g, 0));
        assert!(frame.page && !frame.field);
        assert!(frame_between(&snap(&g, 0), &snap(&g, 0)).nothing());
        assert_eq!(caps()[0].control, Control::Hold);
    }

    #[test]
    fn a_field_that_is_drawn_is_the_locked_field_plus_the_four_cells_falling() {
        let g = Game::new(41, 0);
        let line = drawn_field(&g);
        assert_eq!(line.len(), COLS * ROWS);
        assert_eq!(line.chars().filter(|&c| c == '#').count(), 4, "one piece, four cells");
        // An over game draws no falling piece at all.
        let mut over = Game::new(41, 0);
        over.over = true;
        over.field = Field::empty();
        assert_eq!(drawn_field(&over).chars().filter(|&c| c == '#').count(), 0);
    }

    #[test]
    fn a_whole_game_owes_one_field_update_for_every_step_that_moved_something() {
        let mut g = Game::new(31, 0);
        let mut field_updates = 0;
        let mut page_updates = 0;
        let mut steps = 0;
        let mut ended = false;
        for _ in 0..5_000 {
            let before = snap(&g, NONE);
            let moved = g.step();
            let frame = frame_between(&before, &snap(&g, NONE));
            assert!(!frame.whole, "a step of gravity asked for a flash");
            if g.over {
                // THE LAST STEP IS THE ONE STEP THAT MOVES NOTHING ON THE
                // FIELD. It locks a piece into the cells it was already drawn
                // in and no piece comes down after it, so the picture is the
                // one that was already there; what it owes is the sentence.
                assert!(moved, "the step that ended the game did something");
                assert!(frame.page, "and it said so under the field");
                ended = true;
                break;
            }
            if moved {
                steps += 1;
                assert!(frame.field, "a step that moved something owes the field");
            } else {
                assert!(frame.nothing(), "a step that moved nothing owes nothing");
            }
            if frame.field {
                field_updates += 1;
            }
            if frame.page {
                page_updates += 1;
            }
        }
        assert!(ended, "five thousand steps did not fill a ten by twenty field");
        assert!(steps > 0);
        assert_eq!(field_updates, steps, "one field update per step that moved something");
        assert!(page_updates < field_updates, "the panels change far less often than the field");
    }
}

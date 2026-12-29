//! The game as the reader plays it, and how it is kept (round 41b).
//!
//! # What is here that is not in `board.rs`
//!
//! `board.rs` is the merge rule and nothing else. This is the things around
//! it: two tiles to start with, a new tile after every move that moved
//! something, a score, a BEST score that outlives the game it was set in, the
//! sentence when there is nothing left to do, and a board on the card that is
//! there when the app is opened again.
//!
//! # The new tile is a 2 nine times out of ten, and the tenth is a 4
//!
//! The original's own numbers (`GameManager.js`: `Math.random() < 0.9 ? 2 :
//! 4`), and they are what makes the game the length it is: fours arriving too
//! often fills a board before the reader can build anything.
//!
//! # The randomness is seeded and the seed is saved
//!
//! `libra2-ui/src/sudokugen.rs`'s xorshift, used here for the same reason and one
//! more: the generator's STATE goes on the card with the board, so a game
//! resumed off the card carries on with the tiles it was going to get rather
//! than starting a new sequence. A reader cannot tell the difference and it
//! costs one number in a file, but a game that reset its luck every time the
//! app was closed would be a game somebody could farm.

use crate::sudokugen::Rng;
use crate::tilesboard::{Board, Direction, Moved, CELLS, GOAL};

/// A game, in progress.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Game {
    pub board: Board,
    pub score: u32,
    /// The best score this device has seen. It outlives a game, which is the
    /// whole of what "best" means.
    pub best: u32,
    rng: Rng,
    /// Whether a 2048 has been made in THIS game, so it is said once.
    pub reached: bool,
    /// How many moves have been played, for the sentence under the board.
    pub moves: u32,
}

impl Game {
    /// A new game: an empty board with two tiles on it.
    ///
    /// TWO, which is the original's own start. One would be a first move with
    /// nothing to merge with and three would be a board that is already a
    /// quarter full.
    pub fn new(seed: u64, best: u32) -> Game {
        let mut g = Game {
            board: Board::empty(),
            score: 0,
            best,
            rng: Rng::new(seed),
            reached: false,
            moves: 0,
        };
        g.drop_tile();
        g.drop_tile();
        g
    }

    /// Put one new tile on an empty cell.
    ///
    /// Does nothing on a full board, which cannot happen after a move that
    /// moved something (a move that moved something freed a cell or merged
    /// into one) and can happen to a caller who asks twice.
    fn drop_tile(&mut self) {
        let empties = self.board.empties();
        if empties.is_empty() {
            return;
        }
        let at = empties[self.rng.below(empties.len())];
        // The original's own nine in ten.
        let v = if self.rng.below(10) == 0 { 4 } else { 2 };
        self.board.set(at, v);
    }

    /// Swipe.
    ///
    /// `false` is a swipe that moved nothing, which is not a move: no tile
    /// appears, the score does not change, and the panel is not touched.
    pub fn swipe(&mut self, dir: Direction) -> bool {
        if self.is_over() {
            return false;
        }
        let Some(Moved { board, gained, made }) = self.board.swipe(dir) else {
            return false;
        };
        self.board = board;
        self.score += gained;
        self.best = self.best.max(self.score);
        self.moves += 1;
        if made >= GOAL {
            self.reached = true;
        }
        self.drop_tile();
        true
    }

    /// Is there nothing left to do?
    pub fn is_over(&self) -> bool {
        !self.board.can_move()
    }

    /// Start again, keeping the best score, because the best score is the
    /// device's and not the game's.
    pub fn restart(&mut self, seed: u64) {
        *self = Game::new(seed, self.best);
    }

    /// The one sentence under the board.
    pub fn message(&self) -> String {
        let unit = if self.moves == 1 { "move" } else { "moves" };
        if self.is_over() {
            return format!("No moves left. {} in {} {unit}.", self.score, self.moves);
        }
        if self.reached {
            // Said once a game and then kept, because a reader who made 2048
            // and carried on is still playing the game they won.
            return format!("2048. Keep going: {} so far.", self.score);
        }
        if self.moves == 0 {
            return "Swipe to move the tiles.".to_string();
        }
        format!("{} {unit}.", self.moves)
    }

    // --- the card ------------------------------------------------------------

    /// The saved game, as it goes on the card.
    pub fn to_save(&self) -> String {
        let mut s = String::with_capacity(200);
        s.push_str("# The 2048 app's saved game (round 41b). One game, kept on the card.\n");
        s.push_str("# best= outlives the game it was set in, which is what a best score is.\n");
        s.push_str("# luck= is the tile generator's own state, so a resumed game carries on\n");
        s.push_str("# with the tiles it was going to get rather than starting its luck again.\n");
        s.push_str("version=1\n");
        s.push_str(&format!("score={}\n", self.score));
        s.push_str(&format!("best={}\n", self.best));
        s.push_str(&format!("moves={}\n", self.moves));
        s.push_str(&format!("reached={}\n", if self.reached { "yes" } else { "no" }));
        s.push_str(&format!("luck={}\n", self.rng.state()));
        s.push_str(&format!("board={}\n", self.board.to_line()));
        s
    }

    /// And back again. `Err` is one sentence.
    ///
    /// A BEST SCORE SURVIVES A BOARD THAT WILL NOT LOAD, which is why the
    /// caller is handed the error rather than this deciding: `libra2-2048/src/lib.rs`
    /// reads `best=` out of the same file on its own and starts a new game
    /// with it, so a damaged board costs a game and never a record.
    pub fn from_save(text: &str) -> Result<Game, String> {
        let value = |key: &str| -> Option<String> {
            text.lines().map(str::trim).find_map(|l| {
                l.strip_prefix(key)?.strip_prefix('=').map(|v| v.trim().to_string())
            })
        };
        let version = value("version").unwrap_or_default();
        if version != "1" {
            return Err(format!(
                "the saved game says version={version:?} and this app writes version=1"
            ));
        }
        let number = |key: &str| -> Result<u64, String> {
            value(key)
                .ok_or_else(|| format!("the saved game names no {key}"))?
                .parse()
                .map_err(|_| format!("the saved game's {key} is not a number"))
        };
        let board = Board::from_line(
            &value("board").ok_or_else(|| "the saved game names no board".to_string())?,
        )?;
        let score = number("score")? as u32;
        let best = number("best")? as u32;
        let moves = number("moves")? as u32;
        let luck = number("luck")?;
        Ok(Game {
            board,
            score,
            // The best is at least the score, whatever the file said: a file
            // that had been edited into a game worth more than its own record
            // is a file whose record is simply out of date.
            best: best.max(score),
            rng: Rng::from_state(luck),
            reached: value("reached").as_deref() == Some("yes")
                || board.biggest() >= GOAL,
            moves,
        })
    }

    /// The best score alone, out of a file whose board may not load.
    pub fn best_of(text: &str) -> Option<u32> {
        text.lines().map(str::trim).find_map(|l| {
            l.strip_prefix("best")?.strip_prefix('=')?.trim().parse::<u32>().ok()
        })
    }
}

/// The file the saved game lives in, under the app's own directory on the card.
pub const SAVE_FILE: &str = "game.save";

/// How many cells there are, re-exported so the view and the layout have one
/// place to ask.
pub const BOARD_CELLS: usize = CELLS;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_game_is_an_empty_board_with_two_tiles_on_it() {
        for seed in [1u64, 2, 3, 41, 20_260_906] {
            let g = Game::new(seed, 0);
            let filled: Vec<u32> =
                g.board.cells().iter().copied().filter(|&v| v != 0).collect();
            assert_eq!(filled.len(), 2, "seed {seed}");
            assert!(filled.iter().all(|&v| v == 2 || v == 4), "seed {seed}: {filled:?}");
            assert_eq!(g.score, 0);
            assert_eq!(g.moves, 0);
            assert!(!g.is_over());
            assert_eq!(g.message(), "Swipe to move the tiles.");
        }
    }

    #[test]
    fn a_move_that_moved_something_puts_a_new_tile_on_the_board() {
        let mut g = Game::new(7, 0);
        let before = g.board.empties().len();
        // Find a direction that does something on this board.
        let dir = Direction::ALL
            .into_iter()
            .find(|&d| g.board.swipe(d).is_some())
            .expect("a two-tile board always has a move");
        assert!(g.swipe(dir));
        assert_eq!(g.board.empties().len(), before, "one cell freed, one cell filled");
        assert_eq!(g.moves, 1);
    }

    #[test]
    fn a_swipe_that_moved_nothing_changes_nothing_at_all() {
        let mut g = Game::new(1, 0);
        // Put the board somewhere nothing can move to the left.
        g.board = Board::from_line("2 4 8 16 32 64 128 256 512 1024 2048 4096 8192 16384 32768 65536").unwrap();
        let before = g.clone();
        assert!(!g.swipe(Direction::Left));
        assert_eq!(g, before, "no tile, no score, no move counted");
    }

    #[test]
    fn the_score_gains_what_the_merges_were_worth() {
        let mut g = Game::new(1, 0);
        g.board = Board::from_line("2 2 0 0 0 0 0 0 0 0 0 0 0 0 0 0").unwrap();
        assert!(g.swipe(Direction::Left));
        assert_eq!(g.score, 4);
        assert_eq!(g.best, 4, "the best follows the score up");
    }

    #[test]
    fn the_best_score_outlives_the_game_it_was_set_in() {
        let mut g = Game::new(1, 0);
        g.board = Board::from_line("8 8 0 0 0 0 0 0 0 0 0 0 0 0 0 0").unwrap();
        g.swipe(Direction::Left);
        assert_eq!(g.score, 16);
        assert_eq!(g.best, 16);
        g.restart(2);
        assert_eq!(g.score, 0, "a new game scores nothing");
        assert_eq!(g.best, 16, "and the best is the device's, not the game's");
        assert_eq!(g.moves, 0);
    }

    #[test]
    fn a_game_with_no_moves_left_is_over_and_says_so() {
        let mut g = Game::new(1, 0);
        g.board =
            Board::from_line("2 4 2 4 4 2 4 2 2 4 2 4 4 2 4 2").unwrap();
        assert!(g.is_over());
        assert!(!g.swipe(Direction::Left), "an over game takes no more swipes");
        assert!(g.message().starts_with("No moves left."));
    }

    #[test]
    fn making_a_2048_is_said_once_and_the_game_carries_on() {
        let mut g = Game::new(1, 0);
        g.board = Board::from_line("1024 1024 0 0 0 0 0 0 0 0 0 0 0 0 0 0").unwrap();
        assert!(!g.reached);
        assert!(g.swipe(Direction::Left));
        assert!(g.reached);
        assert!(g.message().starts_with("2048."));
        assert!(!g.is_over(), "the game is not over just because it was won");
    }

    #[test]
    fn a_game_written_to_the_card_comes_back_exactly_as_it_was() {
        let mut g = Game::new(20_260_906, 4096);
        for _ in 0..20 {
            for d in Direction::ALL {
                if g.swipe(d) {
                    break;
                }
            }
        }
        let back = Game::from_save(&g.to_save()).expect("a game this app wrote");
        assert_eq!(back, g);
        // And the tiles it gets next are the tiles it was going to get, which
        // is what carrying the generator's state buys.
        let mut a = g.clone();
        let mut b = back;
        for d in Direction::ALL {
            a.swipe(d);
            b.swipe(d);
        }
        assert_eq!(a.board, b.board);
    }

    #[test]
    fn a_saved_game_that_has_been_damaged_says_what_is_wrong_with_it() {
        let e = Game::from_save("").expect_err("nothing is not a saved game");
        assert!(e.contains("version"), "{e}");
        let e = Game::from_save("version=1\n").expect_err("no board");
        assert!(e.contains("no board"), "{e}");
        let good = Game::new(1, 0).to_save();
        let bent = good.replace("score=0", "score=x");
        let e = Game::from_save(&bent).expect_err("a score that is not a number");
        assert!(e.contains("not a number"), "{e}");
        let bent = good.lines().filter(|l| !l.starts_with("luck=")).collect::<Vec<_>>().join("\n");
        let e = Game::from_save(&bent).expect_err("no luck");
        assert!(e.contains("no luck"), "{e}");
    }

    #[test]
    fn a_best_score_survives_a_board_that_will_not_load() {
        let text = "version=1\nbest=31337\nboard=nonsense\n";
        assert!(Game::from_save(text).is_err());
        assert_eq!(Game::best_of(text), Some(31337));
        assert_eq!(Game::best_of("nothing at all"), None);
    }

    #[test]
    fn a_file_whose_best_is_less_than_its_score_is_corrected_rather_than_refused() {
        let mut g = Game::new(1, 0);
        g.board = Board::from_line("8 8 0 0 0 0 0 0 0 0 0 0 0 0 0 0").unwrap();
        g.swipe(Direction::Left);
        let text = g.to_save().replace("best=16", "best=1");
        let back = Game::from_save(&text).expect("it loads");
        assert_eq!(back.best, back.score);
    }

    #[test]
    fn a_board_that_already_has_a_2048_on_it_is_a_game_that_was_won() {
        // A file that lost its `reached=` line still knows, because the board
        // says so.
        let text = format!(
            "version=1\nscore=100\nbest=100\nmoves=10\nluck=99\nboard={}\n",
            Board::from_line("2048 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0").unwrap().to_line()
        );
        assert!(Game::from_save(&text).expect("it loads").reached);
    }

    #[test]
    fn a_long_game_never_leaves_the_board_in_a_state_the_rules_do_not_allow() {
        // The property under the module: however it is played, every tile is a
        // power of two of at least 2, the score never goes down, and the best
        // is never under the score.
        let mut g = Game::new(31, 0);
        let mut last = 0;
        for step in 0..400 {
            let d = Direction::ALL[step % 4];
            g.swipe(d);
            for (i, &v) in g.board.cells().iter().enumerate() {
                assert!(
                    v == 0 || (v >= 2 && v.is_power_of_two()),
                    "cell {i} holds {v} after {step} swipes"
                );
            }
            assert!(g.score >= last);
            assert!(g.best >= g.score);
            last = g.score;
            if g.is_over() {
                break;
            }
        }
        assert!(g.moves > 0, "400 swipes moved nothing at all");
        assert_eq!(BOARD_CELLS, 16);
    }
}

//! 2048's board and its merge rule (round 41b).
//!
//! # The rule is the original's, and it is copied deliberately
//!
//! 2048 is Gabriele Cirulli's, MIT, and what makes it the game it is is four
//! sentences of merge rule that everybody who reimplements it gets subtly
//! wrong in one of two ways. `docs/apps.md`'s use-OSS rule asks for a survey
//! and the survey's answer here is unusual: the original is 400 lines of
//! JavaScript with a DOM behind it and there is no JavaScript on this image,
//! so what is reused is the RULE rather than the code, transcribed from
//! `Grid.js` and `GameManager.js` and held to the original's own behaviour by
//! the tests at the foot of this file.
//!
//! The four sentences, and each one is a test below:
//!
//! 1. Every tile slides as far as it can in the direction of the swipe.
//! 2. Two tiles of the same value that meet become one of twice the value, and
//!    the score gains what the new tile is worth.
//! 3. A tile that has just been made by a merge cannot merge again in the same
//!    move. `[4, 4, 8]` swiped left is `[8, 8]` and never `[16]`.
//! 4. Tiles nearer the edge being swiped towards merge first. `[2, 2, 2]`
//!    swiped left is `[4, 2]` and swiped right is `[2, 4]`.
//!
//! A swipe that moves nothing is not a move: nothing slides, nothing merges,
//! the score does not change and no new tile appears. That is the fifth rule
//! and it is the one that decides when the game is over.

/// Four.
pub const SIDE: usize = 4;
/// Sixteen.
pub const CELLS: usize = SIDE * SIDE;

/// The tile the game is named after.
pub const GOAL: u32 = 2048;

/// The value at and above which a tile is drawn reversed.
///
/// A DECISION ABOUT A TWO-LEVEL PANEL. The original tells its tiles apart by
/// colour, which gets darker as the numbers get bigger; this panel has ink and
/// paper and nothing between them, so the same idea is the same idea with two
/// values instead of eleven: a tile from 128 up is ink with a paper number on
/// it. The line is at 128 because that is where a board stops being mostly
/// small tiles, so at any moment a few tiles are reversed and the eye finds
/// them.
pub const REVERSED_FROM: u32 = 128;

/// Which way a swipe went.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    pub const ALL: [Direction; 4] =
        [Direction::Up, Direction::Down, Direction::Left, Direction::Right];

    pub fn as_str(self) -> &'static str {
        match self {
            Direction::Up => "up",
            Direction::Down => "down",
            Direction::Left => "left",
            Direction::Right => "right",
        }
    }
}

/// The board. `0` is an empty cell; everything else is a power of two.
///
/// Cell `i` is row `i / 4`, column `i % 4`, counting from the top left, which
/// is the numbering `libra2-2048/src/tileslayout.rs` draws and the numbering the save
/// file on the card is written in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Board {
    cells: [u32; CELLS],
}

impl Default for Board {
    fn default() -> Self {
        Board::empty()
    }
}

/// What a swipe did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Moved {
    pub board: Board,
    /// What the merges in this move were worth, which is what the score gains.
    pub gained: u32,
    /// The biggest tile a merge in this move made, or zero for a move that
    /// only slid. This is what tells the app that a 2048 has just appeared,
    /// rather than that one is sitting there from three moves ago.
    pub made: u32,
}

impl Board {
    pub fn empty() -> Board {
        Board { cells: [0; CELLS] }
    }

    pub fn at(&self, i: usize) -> u32 {
        self.cells[i]
    }

    pub fn set(&mut self, i: usize, v: u32) {
        self.cells[i] = v;
    }

    pub fn cells(&self) -> &[u32; CELLS] {
        &self.cells
    }

    /// Every cell with nothing in it.
    pub fn empties(&self) -> Vec<usize> {
        (0..CELLS).filter(|&i| self.cells[i] == 0).collect()
    }

    /// The biggest tile on the board.
    pub fn biggest(&self) -> u32 {
        self.cells.iter().copied().max().unwrap_or(0)
    }

    /// The cells of one line, in the order a swipe reaches them: the tile
    /// nearest the edge being swiped towards comes first.
    ///
    /// This is the whole of what makes four directions one piece of code, and
    /// it is where rule 4 lives: merging is done from the head of this list,
    /// so `[2, 2, 2]` left is `[4, 2]` and right is `[2, 4]`.
    fn line(dir: Direction, k: usize) -> [usize; SIDE] {
        let mut out = [0usize; SIDE];
        for (j, slot) in out.iter_mut().enumerate() {
            *slot = match dir {
                Direction::Left => k * SIDE + j,
                Direction::Right => k * SIDE + (SIDE - 1 - j),
                Direction::Up => j * SIDE + k,
                Direction::Down => (SIDE - 1 - j) * SIDE + k,
            };
        }
        out
    }

    /// Swipe.
    ///
    /// `None` is a swipe that moved nothing, which is not a move: no tile
    /// appears, the score does not change, and a board where all four answer
    /// `None` is a board where the game is over.
    pub fn swipe(&self, dir: Direction) -> Option<Moved> {
        let mut next = Board::empty();
        let mut gained = 0u32;
        let mut made = 0u32;
        for k in 0..SIDE {
            let line = Board::line(dir, k);
            let values: Vec<u32> =
                line.iter().map(|&i| self.cells[i]).filter(|&v| v != 0).collect();
            let mut out: Vec<u32> = Vec::with_capacity(SIDE);
            let mut j = 0;
            while j < values.len() {
                // RULE 3 IS THIS `j += 2` AND NOTHING ELSE. A merged tile is
                // pushed and both of its halves are stepped over, so it cannot
                // take part in another merge in the same pass.
                if j + 1 < values.len() && values[j] == values[j + 1] {
                    let v = values[j] * 2;
                    out.push(v);
                    gained += v;
                    made = made.max(v);
                    j += 2;
                } else {
                    out.push(values[j]);
                    j += 1;
                }
            }
            for (slot, &i) in line.iter().enumerate() {
                next.cells[i] = out.get(slot).copied().unwrap_or(0);
            }
        }
        if next == *self {
            None
        } else {
            Some(Moved { board: next, gained, made })
        }
    }

    /// Is there anything left to do?
    ///
    /// Asked as "does any of the four do something", which is the definition
    /// rather than a shortcut: a full board can still have a move in it, and a
    /// board with a gap always does.
    pub fn can_move(&self) -> bool {
        Direction::ALL.iter().any(|&d| self.swipe(d).is_some())
    }

    /// The board as one line of sixteen numbers, for the card.
    pub fn to_line(&self) -> String {
        self.cells.iter().map(|v| v.to_string()).collect::<Vec<String>>().join(" ")
    }

    /// And back again. `Err` is one sentence.
    pub fn from_line(line: &str) -> Result<Board, String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.len() != CELLS {
            return Err(format!("a board is {CELLS} numbers and that is {}", words.len()));
        }
        let mut b = Board::empty();
        for (i, w) in words.into_iter().enumerate() {
            let v: u32 = w.parse().map_err(|_| format!("{w:?} is not a number"))?;
            // A TILE IS A POWER OF TWO OF AT LEAST 2, or it is nothing. A file
            // that had been edited into a board with a 3 on it would be a board
            // this game's rules say nothing about.
            if v != 0 && (v < 2 || !v.is_power_of_two()) {
                return Err(format!("{v} is not a tile this game can make"));
            }
            b.cells[i] = v;
        }
        Ok(b)
    }
}

/// Which way a finger went, if it went far enough to mean anything.
///
/// PURE, AND IT IS THE HALF THAT CAN BE WRONG. `libra2-2048/src/lib.rs` takes a touch
/// down and a touch up off `/dev/input` and hands the difference here; the
/// decision about what counts as a swipe is a function `cargo test` can walk.
///
/// `least` is how far a finger has to travel before it is a swipe rather than
/// a tap. It is the caller's, because it is a fact about a panel: on this one
/// it is a tile's width, so a swipe is at least as long as the thing it moves
/// and a finger that shifted while resting on the glass moves nothing.
pub fn swipe_of(dx: i32, dy: i32, least: i32) -> Option<Direction> {
    if dx.abs().max(dy.abs()) < least.max(1) {
        return None;
    }
    // THE LONGER AXIS WINS, and a tie is not a swipe. A diagonal is a finger
    // that has not decided, and guessing which way it meant is how a board
    // ends up somewhere the reader did not put it.
    if dx.abs() == dy.abs() {
        return None;
    }
    if dx.abs() > dy.abs() {
        Some(if dx > 0 { Direction::Right } else { Direction::Left })
    } else {
        Some(if dy > 0 { Direction::Down } else { Direction::Up })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A board from four rows, written the way it looks on the glass.
    fn board(rows: [[u32; SIDE]; SIDE]) -> Board {
        let mut b = Board::empty();
        for (r, row) in rows.iter().enumerate() {
            for (c, &v) in row.iter().enumerate() {
                b.set(r * SIDE + c, v);
            }
        }
        b
    }

    fn rows(b: &Board) -> [[u32; SIDE]; SIDE] {
        let mut out = [[0u32; SIDE]; SIDE];
        for r in 0..SIDE {
            for c in 0..SIDE {
                out[r][c] = b.at(r * SIDE + c);
            }
        }
        out
    }

    #[test]
    fn rule_one_every_tile_slides_as_far_as_it_can() {
        let b = board([[0, 0, 0, 2], [0, 4, 0, 0], [0, 0, 8, 0], [16, 0, 0, 0]]);
        let left = b.swipe(Direction::Left).expect("something moved");
        assert_eq!(rows(&left.board), [[2, 0, 0, 0], [4, 0, 0, 0], [8, 0, 0, 0], [16, 0, 0, 0]]);
        assert_eq!(left.gained, 0, "sliding is not scoring");
        let right = b.swipe(Direction::Right).expect("something moved");
        assert_eq!(
            rows(&right.board),
            [[0, 0, 0, 2], [0, 0, 0, 4], [0, 0, 0, 8], [0, 0, 0, 16]]
        );
    }

    #[test]
    fn rule_two_two_of_the_same_become_one_of_twice_and_the_score_gains_it() {
        let b = board([[2, 2, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]]);
        let m = b.swipe(Direction::Left).expect("something moved");
        assert_eq!(rows(&m.board)[0], [4, 0, 0, 0]);
        assert_eq!(m.gained, 4, "the score gains what the NEW tile is worth");
        assert_eq!(m.made, 4);

        let b = board([[8, 8, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]]);
        assert_eq!(b.swipe(Direction::Left).unwrap().gained, 16);
    }

    #[test]
    fn rule_three_a_tile_made_by_a_merge_cannot_merge_again_in_the_same_move() {
        // The case everybody gets wrong. [4, 4, 8] left is [8, 8] and never
        // [16], because the 8 that arrives was made this move.
        let b = board([[4, 4, 8, 0], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]]);
        let m = b.swipe(Direction::Left).expect("something moved");
        assert_eq!(rows(&m.board)[0], [8, 8, 0, 0]);
        assert_eq!(m.gained, 8);

        // And a full row of one value is two merges, not one and then another.
        let b = board([[2, 2, 2, 2], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]]);
        let m = b.swipe(Direction::Left).expect("something moved");
        assert_eq!(rows(&m.board)[0], [4, 4, 0, 0]);
        assert_eq!(m.gained, 8, "two merges of four each");
    }

    #[test]
    fn rule_four_the_tiles_nearest_the_edge_being_swiped_towards_merge_first() {
        let b = board([[2, 2, 2, 0], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]]);
        assert_eq!(rows(&b.swipe(Direction::Left).unwrap().board)[0], [4, 2, 0, 0]);
        assert_eq!(rows(&b.swipe(Direction::Right).unwrap().board)[0], [0, 0, 2, 4]);

        // Vertically, which is the same rule down a column.
        let b = board([[2, 0, 0, 0], [2, 0, 0, 0], [2, 0, 0, 0], [0, 0, 0, 0]]);
        let up = b.swipe(Direction::Up).unwrap();
        assert_eq!(rows(&up.board).map(|r| r[0]), [4, 2, 0, 0]);
        let down = b.swipe(Direction::Down).unwrap();
        assert_eq!(rows(&down.board).map(|r| r[0]), [0, 0, 2, 4]);
    }

    #[test]
    fn rule_five_a_swipe_that_moves_nothing_is_not_a_move() {
        // A full top row of four different values: it is already as far left,
        // as far right and as far up as it goes, and nothing in it merges.
        let b = board([[2, 4, 8, 16], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]]);
        assert_eq!(b.swipe(Direction::Left), None, "already as far left as it goes");
        assert_eq!(b.swipe(Direction::Right), None, "and as far right");
        assert_eq!(b.swipe(Direction::Up), None, "and as far up");
        assert!(b.swipe(Direction::Down).is_some(), "and down is the one move it has");
        // A row that is not against the edge has a move in both directions.
        let b = board([[0, 4, 8, 0], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]]);
        assert!(b.swipe(Direction::Left).is_some());
        assert!(b.swipe(Direction::Right).is_some());
    }

    #[test]
    fn a_full_board_with_a_pair_in_it_is_not_over_and_one_without_is() {
        // The chequered board: no two neighbours are equal, so nothing merges.
        let stuck = board([
            [2, 4, 2, 4],
            [4, 2, 4, 2],
            [2, 4, 2, 4],
            [4, 2, 4, 2],
        ]);
        assert!(!stuck.can_move());
        for d in Direction::ALL {
            assert_eq!(stuck.swipe(d), None, "{d:?}");
        }
        assert!(stuck.empties().is_empty());

        // One pair anywhere and it is not over.
        let mut alive = stuck;
        alive.set(15, 4);
        assert!(alive.can_move());

        // And a board with a gap always has a move.
        let mut gap = stuck;
        gap.set(0, 0);
        assert!(gap.can_move());
    }

    #[test]
    fn a_whole_column_and_a_whole_row_behave_the_same_way() {
        // The property under `line`: the four directions are one piece of code
        // and a board turned on its side plays the same.
        let b = board([[2, 2, 4, 4], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]]);
        let left = b.swipe(Direction::Left).unwrap();
        assert_eq!(rows(&left.board)[0], [4, 8, 0, 0]);

        let t = board([[2, 0, 0, 0], [2, 0, 0, 0], [4, 0, 0, 0], [4, 0, 0, 0]]);
        let up = t.swipe(Direction::Up).unwrap();
        assert_eq!(rows(&up.board).map(|r| r[0]), [4, 8, 0, 0]);
        assert_eq!(up.gained, left.gained);
    }

    #[test]
    fn the_biggest_tile_and_the_one_a_move_made_are_different_questions() {
        let b = board([[1024, 1024, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]]);
        let m = b.swipe(Direction::Left).unwrap();
        assert_eq!(m.made, GOAL, "this move made a 2048");
        assert_eq!(m.board.biggest(), GOAL);

        // A move that only slid made nothing, even with a 2048 sitting there.
        let sitting = board([[0, 0, 0, GOAL], [0, 0, 0, 0], [0, 0, 0, 0], [0, 0, 0, 0]]);
        let m = sitting.swipe(Direction::Left).unwrap();
        assert_eq!(m.made, 0);
        assert_eq!(m.board.biggest(), GOAL);
    }

    #[test]
    fn a_board_survives_a_round_trip_through_its_own_line() {
        let b = board([[2, 4, 8, 16], [32, 64, 128, 256], [512, 1024, 2048, 4096], [0, 0, 0, 2]]);
        assert_eq!(Board::from_line(&b.to_line()).expect("our own line"), b);
        assert_eq!(Board::from_line(&Board::empty().to_line()).unwrap(), Board::empty());
    }

    #[test]
    fn a_line_that_is_not_a_board_is_refused_in_a_sentence() {
        let e = Board::from_line("1 2 3").expect_err("three numbers is not a board");
        assert!(e.contains("16 numbers"), "{e}");
        let e = Board::from_line(&"x ".repeat(CELLS)).expect_err("x is not a number");
        assert!(e.contains("not a number"), "{e}");
        let mut odd = vec!["0"; CELLS];
        odd[3] = "3";
        let e = Board::from_line(&odd.join(" ")).expect_err("3 is not a tile");
        assert!(e.contains("not a tile"), "{e}");
        odd[3] = "1";
        assert!(Board::from_line(&odd.join(" ")).is_err(), "a 1 is not a tile either");
    }

    #[test]
    fn a_swipe_is_the_longer_axis_and_a_short_one_is_a_tap() {
        assert_eq!(swipe_of(200, 10, 100), Some(Direction::Right));
        assert_eq!(swipe_of(-200, 10, 100), Some(Direction::Left));
        assert_eq!(swipe_of(10, 200, 100), Some(Direction::Down));
        assert_eq!(swipe_of(10, -200, 100), Some(Direction::Up));
        // Not far enough is a tap and not a swipe.
        assert_eq!(swipe_of(50, 50, 100), None);
        assert_eq!(swipe_of(0, 0, 100), None);
        // A perfect diagonal is a finger that has not decided.
        assert_eq!(swipe_of(200, 200, 100), None);
        assert_eq!(swipe_of(-200, 200, 100), None);
        // And a threshold of nothing still refuses a finger that did not move.
        assert_eq!(swipe_of(0, 0, 0), None);
    }

    #[test]
    fn no_swipe_ever_loses_or_invents_value() {
        // The property under the whole rule: a move rearranges and merges, so
        // the sum of the tiles is unchanged. A merge turns two n into one 2n,
        // which is the same total.
        let boards = [
            board([[2, 2, 2, 2], [4, 4, 8, 8], [2, 0, 2, 0], [0, 16, 16, 0]]),
            board([[2, 4, 8, 16], [32, 64, 128, 256], [2, 2, 2, 2], [0, 0, 0, 4]]),
            board([[0, 0, 0, 0], [0, 2, 2, 0], [0, 2, 2, 0], [0, 0, 0, 0]]),
        ];
        for b in boards {
            let before: u32 = b.cells().iter().sum();
            for d in Direction::ALL {
                if let Some(m) = b.swipe(d) {
                    let after: u32 = m.board.cells().iter().sum();
                    assert_eq!(before, after, "{d:?} on {:?}", rows(&b));
                }
            }
        }
    }

    #[test]
    fn a_swipe_never_leaves_a_gap_before_a_tile() {
        // Every line comes out packed against the edge it was swiped towards,
        // which is rule 1 said as a property rather than as an example.
        let b = board([[0, 2, 0, 4], [8, 0, 8, 0], [0, 0, 2, 2], [4, 0, 0, 4]]);
        for d in Direction::ALL {
            let Some(m) = b.swipe(d) else { continue };
            for k in 0..SIDE {
                let line = Board::line(d, k);
                let values: Vec<u32> = line.iter().map(|&i| m.board.at(i)).collect();
                let first_gap = values.iter().position(|&v| v == 0).unwrap_or(SIDE);
                assert!(
                    values[first_gap..].iter().all(|&v| v == 0),
                    "{d:?} line {k} came out {values:?}"
                );
            }
        }
    }

    #[test]
    fn the_reversed_tiles_are_the_big_ones_and_the_line_is_one_number() {
        assert!(REVERSED_FROM.is_power_of_two());
        assert_eq!(REVERSED_FROM, 128);
        assert!(GOAL >= REVERSED_FROM, "the tile the game is named after is a reversed one");
    }
}

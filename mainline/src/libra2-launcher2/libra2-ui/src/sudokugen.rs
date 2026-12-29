//! Where a puzzle comes from, and what makes one harder than another (41b).
//!
//! # Two properties, and they are separate
//!
//! **One answer.** A sudoku with two answers is not a sudoku: a reader who
//! fills it in correctly and is told they are wrong has been lied to by the
//! program. So the digger asks `count_solutions(.., 2) == 1` after every
//! single clue it takes out, and puts the clue back when the answer is no.
//! That is the expensive way of generating a puzzle and it is the only way
//! that is right, which is why `libra2-ui/src/sudokugrid.rs`'s solver takes a cap: the
//! question is "one or more than one", and it is settled at two.
//!
//! **How hard it is.** Not the same question and not answered by the same
//! thing. The number of clues is the number everybody quotes and it is a poor
//! grade on its own: a 26-clue puzzle can fall to naked singles and a 32-clue
//! one can need real work. So a level here is a PAIR of rules, a floor on the
//! clues and a technique the puzzle must still yield to, and the digger stops
//! when either would be broken by the next removal.
//!
//! # The five levels are five rules and not five numbers
//!
//! | level | dig down to | must still fall to |
//! | --- | --- | --- |
//! | Gentle | 45 clues | cells with one candidate, alone |
//! | Steady | 36 clues | those and hidden singles |
//! | Tricky | 30 clues | those and hidden singles |
//! | Hard | 26 clues | nothing beyond having one answer |
//! | Fiendish | as far as it goes | nothing beyond having one answer |
//!
//! Every one of them terminates, because "as far as it goes" is a walk over a
//! shuffled list of 81 cells that either removes a clue or does not. Nothing
//! here retries, nothing here gives up after a number of attempts, and nothing
//! here can fail to produce a puzzle: the constraints are all of the form
//! "stop removing", so the worst case is a puzzle with more clues than the
//! floor asked for, which is a valid puzzle of that level and not a failure.
//!
//! THE FLOORS ARE NOT DECORATION AND THE MIDDLE THREE WERE MEASURED. Tricky
//! and Hard were first written as "as far as it goes" and "28 clues", and the
//! test that asks whether a harder level gives fewer clues caught it: digging
//! all the way with the singles rule reaches about 24 clues, which is FEWER
//! than an unconstrained dig stopped at 28, so the two middle levels came out
//! in the wrong order. The floors above are what put them back in it, and the
//! test that found it is still there.
//!
//! # The randomness is ours and it is written down
//!
//! One xorshift, seeded by the caller. `rand` is not in this crate's
//! dependency tree and is not worth putting there for a shuffle: what a
//! generator needs from a random number is that the puzzles differ, and what a
//! TEST needs from one is that the same seed gives the same puzzle. A named
//! seed gives both.

use crate::sudokugrid::{by_singles, count_solutions, solve, Grid, Singles, CELLS};

/// How hard the puzzle is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    Gentle,
    Steady,
    Tricky,
    Hard,
    Fiendish,
}

impl Level {
    /// In the order they climb, which is the order the control cycles.
    pub const ALL: [Level; 5] =
        [Level::Gentle, Level::Steady, Level::Tricky, Level::Hard, Level::Fiendish];

    /// The word on the control and in the saved puzzle.
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Gentle => "Gentle",
            Level::Steady => "Steady",
            Level::Tricky => "Tricky",
            Level::Hard => "Hard",
            Level::Fiendish => "Fiendish",
        }
    }

    pub fn from_str(s: &str) -> Option<Level> {
        Level::ALL.into_iter().find(|l| l.as_str() == s)
    }

    /// The next one round.
    pub fn next(self) -> Level {
        let i = Level::ALL.iter().position(|&l| l == self).unwrap_or(0);
        Level::ALL[(i + 1) % Level::ALL.len()]
    }

    /// How far the digger may go. Zero is "as far as it goes".
    pub fn floor(self) -> usize {
        match self {
            Level::Gentle => 45,
            Level::Steady => 36,
            Level::Tricky => 30,
            Level::Hard => 26,
            Level::Fiendish => 0,
        }
    }

    /// What the puzzle must still yield to after every removal.
    ///
    /// `None` means nothing beyond having one answer, which is what makes the
    /// two hardest levels hard: they are allowed to need a technique this app
    /// does not implement, or a guess.
    pub fn technique(self) -> Option<Singles> {
        match self {
            Level::Gentle => Some(Singles::Naked),
            Level::Steady | Level::Tricky => Some(Singles::Hidden),
            Level::Hard | Level::Fiendish => None,
        }
    }

    /// Does a puzzle meet this level's technique rule?
    pub fn accepts(self, grid: &Grid) -> bool {
        match self.technique() {
            None => true,
            Some(Singles::Naked) => by_singles(grid) == Singles::Naked,
            Some(_) => by_singles(grid) != Singles::NotEnough,
        }
    }
}

/// A puzzle and its answer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Puzzle {
    pub level: Level,
    /// The clues, which never move.
    pub givens: Grid,
    /// The one way it finishes.
    pub answer: Grid,
    /// The seed it came from, so the same puzzle can be made again.
    pub seed: u64,
}

impl Puzzle {
    pub fn clues(&self) -> usize {
        self.givens.filled()
    }

    pub fn is_given(&self, i: usize) -> bool {
        self.givens.at(i) != 0
    }
}

/// One xorshift, written down.
///
/// Not a cryptographic generator and not trying to be: it shuffles a list of
/// 81 numbers and picks digits. The constants are Marsaglia's own 13, 7, 17.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        // Zero is the one state an xorshift cannot leave, so it is replaced
        // rather than refused: a caller who seeds with nothing gets a
        // generator rather than a grid of zeroes.
        Rng { state: if seed == 0 { 0x9e37_79b9_7f4a_7c15 } else { seed } }
    }

    /// Where the sequence has got to.
    ///
    /// Public because `libra2-2048/src/tilesgame.rs` writes it to the card: a 2048 game
    /// resumed off the card carries on with the tiles it was going to get
    /// rather than starting its luck again, and the state is the whole of what
    /// that takes.
    pub fn state(&self) -> u64 {
        self.state
    }

    /// Pick a sequence up where it was left.
    ///
    /// The same guard `new` has, for the same reason: a state of zero is the
    /// one an xorshift cannot leave, and a file that carried one must give a
    /// generator rather than a board that never changes.
    pub fn from_state(state: u64) -> Rng {
        Rng::new(state)
    }

    pub fn next(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// A number below `n`.
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        (self.next() % n as u64) as usize
    }

    /// Fisher and Yates, in place.
    pub fn shuffle<T>(&mut self, xs: &mut [T]) {
        for i in (1..xs.len()).rev() {
            xs.swap(i, self.below(i + 1));
        }
    }
}

/// A finished grid, chosen at random.
///
/// The solver with the digits tried in a shuffled order, which is the shortest
/// correct way to get one: an empty grid has about 6.7 sextillion answers and
/// the walk to any of them is a few hundred steps.
pub fn full_grid(rng: &mut Rng) -> Grid {
    let mut grid = Grid::empty();
    // THE THREE BOXES DOWN THE DIAGONAL, filled at random, and it is not a
    // shortcut: those three share no row, no column and no box with each
    // other, so ANY permutation of 1 to 9 in each of them is legal, and a
    // grid seeded that way can always be finished. It also turns the search
    // that follows into a walk, because 27 of the 81 cells are already there.
    //
    // 9! cubed is more starting points than this device will ever be asked
    // for, and the digging below shuffles its own order on top of that.
    for box_index in [0usize, 4, 8] {
        let (br, bc) = (box_index / 3 * 3, box_index % 3 * 3);
        let mut digits: Vec<u8> = (1..=9).collect();
        rng.shuffle(&mut digits);
        for (k, &v) in digits.iter().enumerate() {
            grid.set((br + k / 3) * 9 + bc + k % 3, v);
        }
    }
    solve(&grid).expect("the three diagonal boxes are always part of a finished grid")
}

/// Make a puzzle.
///
/// Deterministic in the seed: the same seed and level give the same puzzle for
/// ever, which is what lets the saved puzzle on the card be two numbers and
/// what lets the tests below assert anything at all.
pub fn make(level: Level, seed: u64) -> Puzzle {
    let mut rng = Rng::new(seed);
    let answer = full_grid(&mut rng);
    let mut givens = answer;

    let mut order: Vec<usize> = (0..CELLS).collect();
    rng.shuffle(&mut order);

    let floor = level.floor();
    for i in order {
        if givens.filled() <= floor {
            break;
        }
        let was = givens.at(i);
        if was == 0 {
            continue;
        }
        givens.set(i, 0);
        // ONE ANSWER, ASKED AFTER EVERY SINGLE REMOVAL. See the header.
        let unique = count_solutions(&givens, 2) == 1;
        if !unique || !level.accepts(&givens) {
            givens.set(i, was);
        }
    }

    Puzzle { level, givens, answer, seed }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three seeds per level. Enough that a property holds over more than one
    /// puzzle and few enough that the whole file is a second of `cargo test`.
    const SEEDS: [u64; 3] = [1, 20_260_906, 0xdead_beef];

    fn every_puzzle() -> Vec<Puzzle> {
        let mut out = Vec::new();
        for level in Level::ALL {
            for seed in SEEDS {
                out.push(make(level, seed));
            }
        }
        out
    }

    #[test]
    fn every_puzzle_has_exactly_one_answer() {
        // The property the whole app rests on. A puzzle with two answers is
        // one where a reader who fills it in correctly is told they are wrong.
        for p in every_puzzle() {
            assert_eq!(
                count_solutions(&p.givens, 2),
                1,
                "{:?} seed {} has more than one answer",
                p.level,
                p.seed
            );
        }
    }

    #[test]
    fn the_answer_kept_beside_the_puzzle_is_the_puzzles_own_answer() {
        for p in every_puzzle() {
            assert!(p.answer.is_solved(), "{:?} seed {}", p.level, p.seed);
            assert_eq!(
                solve(&p.givens).map(|g| g.to_line()),
                Some(p.answer.to_line()),
                "{:?} seed {}",
                p.level,
                p.seed
            );
            // And every clue agrees with it, which is what makes Check able to
            // mark a wrong cell.
            for i in 0..CELLS {
                if p.givens.at(i) != 0 {
                    assert_eq!(p.givens.at(i), p.answer.at(i), "{:?} clue {i}", p.level);
                }
            }
        }
    }

    #[test]
    fn every_level_keeps_its_own_floor_and_its_own_technique() {
        for p in every_puzzle() {
            assert!(
                p.clues() >= p.level.floor(),
                "{:?} seed {} dug to {} clues, past its floor of {}",
                p.level,
                p.seed,
                p.clues(),
                p.level.floor()
            );
            assert!(
                p.level.accepts(&p.givens),
                "{:?} seed {} does not meet its own technique rule",
                p.level,
                p.seed
            );
        }
    }

    #[test]
    fn the_easiest_level_falls_to_the_one_rule_a_beginner_knows() {
        for seed in SEEDS {
            let p = make(Level::Gentle, seed);
            assert_eq!(
                by_singles(&p.givens),
                Singles::Naked,
                "a Gentle puzzle must never need a hidden single (seed {seed})"
            );
        }
    }

    #[test]
    fn the_middle_levels_fall_to_singles_and_the_hard_ones_need_not() {
        for seed in SEEDS {
            for level in [Level::Steady, Level::Tricky] {
                assert_ne!(
                    by_singles(&make(level, seed).givens),
                    Singles::NotEnough,
                    "{level:?} seed {seed} must be finishable with singles"
                );
            }
        }
        // And at least one of the six middle puzzles genuinely NEEDS the
        // hidden rule, which is what separates the middle levels from the
        // easiest one rather than being an accident of the digging.
        let middle: Vec<Singles> = SEEDS
            .iter()
            .flat_map(|&s| [Level::Steady, Level::Tricky].map(move |l| (l, s)))
            .map(|(l, s)| by_singles(&make(l, s).givens))
            .collect();
        assert!(
            middle.contains(&Singles::Hidden),
            "not one of the six middle puzzles needs a hidden single: {middle:?}"
        );
        // And at least one of the six hardest puzzles genuinely needs more,
        // which is what makes the top two levels different from the middle.
        // Asserted over the set rather than per puzzle, because a Fiendish
        // grid that happened to fall to singles is a valid Fiendish grid: the
        // level's rule is a floor on the digging, not a promise about the
        // shape of every answer.
        let hard: Vec<Singles> = SEEDS
            .iter()
            .flat_map(|&s| [Level::Hard, Level::Fiendish].map(move |l| (l, s)))
            .map(|(l, s)| by_singles(&make(l, s).givens))
            .collect();
        assert!(
            hard.contains(&Singles::NotEnough),
            "not one of the six hardest puzzles needs anything beyond a single: {hard:?}"
        );
    }

    #[test]
    fn a_harder_level_gives_fewer_clues_on_the_average() {
        // Not per puzzle, because digging is a search and a seed can be lucky.
        // Across three seeds it is a property of the levels.
        let mean = |level: Level| -> f64 {
            SEEDS.iter().map(|&s| make(level, s).clues() as f64).sum::<f64>()
                / SEEDS.len() as f64
        };
        let means: Vec<f64> = Level::ALL.iter().map(|&l| mean(l)).collect();
        for pair in means.windows(2) {
            assert!(
                pair[0] > pair[1],
                "the levels do not get harder: {means:?} for {:?}",
                Level::ALL
            );
        }
        // And the easiest is genuinely easy and the hardest genuinely sparse.
        assert!(means[0] >= 45.0, "Gentle averaged {} clues", means[0]);
        assert!(means[4] <= 32.0, "Fiendish averaged {} clues", means[4]);
    }

    #[test]
    fn the_same_seed_makes_the_same_puzzle_for_ever() {
        // What the saved puzzle on the card rests on: two numbers and nothing
        // else, and the grid comes back.
        for level in Level::ALL {
            let a = make(level, 42);
            let b = make(level, 42);
            assert_eq!(a, b, "{level:?}");
        }
        // And different seeds make different puzzles.
        assert_ne!(make(Level::Steady, 1).givens, make(Level::Steady, 2).givens);
    }

    #[test]
    fn a_full_grid_is_a_full_grid() {
        for seed in [1u64, 2, 3, 99, 1_000_000] {
            let g = full_grid(&mut Rng::new(seed));
            assert!(g.is_solved(), "seed {seed}");
        }
        // Two seeds do not give one grid.
        assert_ne!(full_grid(&mut Rng::new(1)), full_grid(&mut Rng::new(2)));
    }

    #[test]
    fn the_levels_climb_cycle_and_survive_being_written_down() {
        assert_eq!(Level::ALL.len(), 5);
        let mut sorted = Level::ALL;
        sorted.sort();
        assert_eq!(sorted, Level::ALL, "the enum is already in the order it climbs");
        let mut l = Level::Gentle;
        for _ in 0..5 {
            l = l.next();
        }
        assert_eq!(l, Level::Gentle, "five presses come back where they started");
        for level in Level::ALL {
            assert_eq!(Level::from_str(level.as_str()), Some(level));
        }
        assert_eq!(Level::from_str("Impossible"), None);
    }

    #[test]
    fn the_shuffle_is_a_shuffle_and_the_seed_is_the_whole_of_it() {
        let mut a: Vec<usize> = (0..20).collect();
        let mut b = a.clone();
        Rng::new(7).shuffle(&mut a);
        Rng::new(7).shuffle(&mut b);
        assert_eq!(a, b, "one seed, one order");
        let mut c: Vec<usize> = (0..20).collect();
        Rng::new(8).shuffle(&mut c);
        assert_ne!(a, c, "two seeds, two orders");
        // Nothing is lost or repeated.
        let mut back = a.clone();
        back.sort_unstable();
        assert_eq!(back, (0..20).collect::<Vec<usize>>());
        // A seed of zero is a generator rather than a stuck one.
        let mut rng = Rng::new(0);
        assert_ne!(rng.next(), rng.next());
    }
}

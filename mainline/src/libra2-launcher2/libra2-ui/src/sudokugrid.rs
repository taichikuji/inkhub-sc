//! A sudoku grid, its rules, and how many ways it can be finished (41b).
//!
//! # Why this is ours
//!
//! `docs/apps.md`'s use-OSS rule asks for a survey before a line is written.
//! For chess it came back with an engine to talk to over a pipe; for sudoku it
//! comes back empty in the same way it did for the Calculator. There are
//! sudoku libraries, and every one of them is a crate that would have to be
//! vendored into a static armv7 build to save about two hundred lines of
//! backtracking that this file can hold and `cargo test` can prove. The
//! generator is the part worth writing carefully and it is the part no library
//! would have got right for a five-level e-ink puzzle anyway.
//!
//! # Candidates are a bitmask and that is the whole of the performance story
//!
//! One `u16` per cell, bit `v` set meaning "v may go here". Everything in this
//! file and in `libra2-ui/src/sudokugen.rs` is that mask and `count_ones`, which
//! is what makes a uniqueness check cheap enough to run after every single
//! cell a generator removes. A generator that could not afford to ask
//! "is it still unique" on every step is a generator that produces puzzles
//! with two answers.

/// Nine, said once.
pub const N: usize = 9;
/// Eighty-one, said once.
pub const CELLS: usize = N * N;

/// The nine digits as a mask, which is what an empty cell's candidates are.
pub const ALL: u16 = 0b111_111_111;

/// A grid. `0` is an empty cell and 1 to 9 are the digits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Grid {
    cells: [u8; CELLS],
}

impl Default for Grid {
    fn default() -> Self {
        Grid::empty()
    }
}

impl Grid {
    pub fn empty() -> Grid {
        Grid { cells: [0; CELLS] }
    }

    pub fn at(&self, i: usize) -> u8 {
        self.cells[i]
    }

    pub fn set(&mut self, i: usize, v: u8) {
        self.cells[i] = v;
    }

    pub fn cells(&self) -> &[u8; CELLS] {
        &self.cells
    }

    /// How many cells are filled.
    pub fn filled(&self) -> usize {
        self.cells.iter().filter(|&&v| v != 0).count()
    }

    pub fn is_full(&self) -> bool {
        self.filled() == CELLS
    }

    /// Which digits this cell may take, given everything else on the grid.
    ///
    /// It is asked of the cell whether or not the cell is empty, because the
    /// pencil marks and the generator both want the same answer and a version
    /// that refused a filled cell would need a second one.
    pub fn candidates(&self, i: usize) -> u16 {
        let mut mask = ALL;
        for &p in peers(i) {
            let v = self.cells[p];
            if v != 0 {
                mask &= !(1 << (v - 1));
            }
        }
        mask
    }

    /// Is putting this digit here allowed by the rules?
    pub fn allows(&self, i: usize, v: u8) -> bool {
        (1..=9).contains(&v) && self.candidates(i) & (1 << (v - 1)) != 0
    }

    /// Every cell that breaks a rule: the same digit twice in a row, a column
    /// or a box.
    ///
    /// BOTH CELLS OF A CLASH, not one of them. A grid that marked only the
    /// second of two fives in a row would be telling the reader which one to
    /// change, and it does not know.
    pub fn clashes(&self) -> Vec<usize> {
        let mut out = Vec::new();
        for i in 0..CELLS {
            let v = self.cells[i];
            if v == 0 {
                continue;
            }
            if peers(i).iter().any(|&p| self.cells[p] == v) {
                out.push(i);
            }
        }
        out
    }

    /// Is it finished and right?
    pub fn is_solved(&self) -> bool {
        self.is_full() && self.clashes().is_empty()
    }

    /// The grid as one line of 81 characters, with a dot for an empty cell.
    ///
    /// The format every sudoku on the internet is written in, which is what
    /// makes the saved puzzle on the card a thing a reader could paste into
    /// anything else.
    pub fn to_line(&self) -> String {
        self.cells
            .iter()
            .map(|&v| if v == 0 { '.' } else { (b'0' + v) as char })
            .collect()
    }

    /// And back again. `Err` is one sentence.
    pub fn from_line(line: &str) -> Result<Grid, String> {
        let chars: Vec<char> = line.trim().chars().collect();
        if chars.len() != CELLS {
            return Err(format!("a grid is {CELLS} characters and that is {}", chars.len()));
        }
        let mut g = Grid::empty();
        for (i, c) in chars.into_iter().enumerate() {
            g.cells[i] = match c {
                '.' | '0' => 0,
                '1'..='9' => c as u8 - b'0',
                other => return Err(format!("{other:?} is not a digit or a gap")),
            };
        }
        Ok(g)
    }
}

/// The twenty cells that share a row, a column or a box with this one.
///
/// A TABLE, WORKED OUT ONCE. Every candidate mask in this file and every step
/// of the generator walks it, and the arithmetic behind it is the same six
/// lines every time. `OnceLock` rather than a `const fn` because the loops
/// that build it are clearer than the const arithmetic would be and it is
/// built once per process.
pub fn peers(i: usize) -> &'static [usize; 20] {
    static TABLE: std::sync::OnceLock<Vec<[usize; 20]>> = std::sync::OnceLock::new();
    &TABLE.get_or_init(|| {
        (0..CELLS)
            .map(|i| {
                let (r, c) = (i / N, i % N);
                let (br, bc) = (r / 3 * 3, c / 3 * 3);
                let mut set = Vec::with_capacity(20);
                for k in 0..N {
                    for p in [r * N + k, k * N + c, (br + k / 3) * N + bc + k % 3] {
                        if p != i && !set.contains(&p) {
                            set.push(p);
                        }
                    }
                }
                set.sort_unstable();
                let mut out = [0usize; 20];
                out.copy_from_slice(&set);
                out
            })
            .collect()
    })[i]
}

/// The nine cells of a row, a column or a box, for the hidden-single rule.
///
/// Twenty-seven of them, in that order.
pub fn units() -> &'static Vec<[usize; N]> {
    static TABLE: std::sync::OnceLock<Vec<[usize; N]>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut out = Vec::with_capacity(27);
        for r in 0..N {
            let mut u = [0usize; N];
            for (c, slot) in u.iter_mut().enumerate() {
                *slot = r * N + c;
            }
            out.push(u);
        }
        for c in 0..N {
            let mut u = [0usize; N];
            for (r, slot) in u.iter_mut().enumerate() {
                *slot = r * N + c;
            }
            out.push(u);
        }
        for b in 0..N {
            let (br, bc) = (b / 3 * 3, b % 3 * 3);
            let mut u = [0usize; N];
            for (k, slot) in u.iter_mut().enumerate() {
                *slot = (br + k / 3) * N + bc + k % 3;
            }
            out.push(u);
        }
        out
    })
}

/// How many ways this grid can be finished, counting no further than `cap`.
///
/// THE CAP IS NOT AN ARBITRARY LIMIT, it is the question being asked. A
/// generator wants to know whether the answer is one or more than one, and a
/// grid with a thousand answers would otherwise be counted a thousand times
/// for a question that was settled at two. Pass a cap of 2 to ask "is this
/// puzzle unique", which is the only thing anything in this app asks.
///
/// The cell with the FEWEST candidates is taken first, which is the one
/// heuristic that turns this from a search into a walk: an empty grid is
/// finished in a few thousand steps rather than a few million.
pub fn count_solutions(grid: &Grid, cap: usize) -> usize {
    let mut work = *grid;
    let mut found = 0;
    search(&mut work, cap, &mut found, &mut None);
    found
}

/// Finish the grid, if it can be. The first answer found.
pub fn solve(grid: &Grid) -> Option<Grid> {
    let mut work = *grid;
    let mut found = 0;
    let mut answer = Some(Grid::empty());
    search(&mut work, 1, &mut found, &mut answer);
    if found == 0 {
        None
    } else {
        answer
    }
}

fn search(grid: &mut Grid, cap: usize, found: &mut usize, keep: &mut Option<Grid>) {
    if *found >= cap {
        return;
    }
    // The most constrained empty cell.
    let mut best: Option<(usize, u16, u32)> = None;
    for i in 0..CELLS {
        if grid.cells[i] != 0 {
            continue;
        }
        let mask = grid.candidates(i);
        let n = mask.count_ones();
        if n == 0 {
            // A cell with nothing that can go in it: this branch is dead.
            return;
        }
        if best.map(|(_, _, bn)| n < bn).unwrap_or(true) {
            best = Some((i, mask, n));
            if n == 1 {
                break;
            }
        }
    }
    let Some((i, mask, _)) = best else {
        // Nothing empty, so the grid is finished.
        *found += 1;
        if let Some(slot) = keep.as_mut() {
            *slot = *grid;
        }
        return;
    };
    for v in 1..=9u8 {
        if mask & (1 << (v - 1)) == 0 {
            continue;
        }
        grid.cells[i] = v;
        search(grid, cap, found, keep);
        grid.cells[i] = 0;
        if *found >= cap {
            return;
        }
    }
}

/// How far the two rules a person actually uses will get on their own.
///
/// A NAKED SINGLE is a cell with one candidate. A HIDDEN SINGLE is a digit
/// with one place left in a row, a column or a box. Between them they are what
/// a newspaper's easy and medium puzzles are made of, and the line between
/// "solvable by these" and "not" is what
/// `libra2-ui/src/sudokugen.rs` grades a puzzle by.
///
/// `Hidden::No` means naked singles alone were enough, which is the easiest
/// grade there is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Singles {
    /// Finished using nothing but cells with one candidate.
    Naked,
    /// Finished, but a hidden single was needed somewhere.
    Hidden,
    /// Not finished. Something beyond a single is needed.
    NotEnough,
}

/// Solve as far as singles go, and say which kind were needed.
pub fn by_singles(grid: &Grid) -> Singles {
    let mut work = *grid;
    let mut used_hidden = false;
    loop {
        let mut moved = false;
        // Naked singles first, because they are cheaper and because a puzzle
        // that never needs anything else is the easiest grade.
        for i in 0..CELLS {
            if work.cells[i] != 0 {
                continue;
            }
            let mask = work.candidates(i);
            if mask.count_ones() == 1 {
                work.cells[i] = mask.trailing_zeros() as u8 + 1;
                moved = true;
            }
        }
        if moved {
            continue;
        }
        // Hidden singles.
        'units: for unit in units() {
            for v in 1..=9u8 {
                let bit = 1u16 << (v - 1);
                if unit.iter().any(|&i| work.cells[i] == v) {
                    continue;
                }
                let mut only = None;
                let mut count = 0;
                for &i in unit {
                    if work.cells[i] == 0 && work.candidates(i) & bit != 0 {
                        only = Some(i);
                        count += 1;
                        if count > 1 {
                            break;
                        }
                    }
                }
                if count == 1 {
                    work.cells[only.expect("counted one")] = v;
                    used_hidden = true;
                    moved = true;
                    break 'units;
                }
            }
        }
        if !moved {
            break;
        }
    }
    if !work.is_full() {
        Singles::NotEnough
    } else if used_hidden {
        Singles::Hidden
    } else {
        Singles::Naked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A puzzle with one answer, and the answer.
    const PUZZLE: &str =
        "53..7....6..195....98....6.8...6...34..8.3..17...2...6.6....28....419..5....8..79";
    const ANSWER: &str =
        "534678912672195348198342567859761423426853791713924856961537284287419635345286179";

    #[test]
    fn a_cells_peers_are_its_row_its_column_and_its_box_and_nothing_else() {
        // The corner: eight along the row, eight down the column, four more in
        // the box, twenty in all and no duplicates.
        let p = peers(0);
        assert_eq!(p.len(), 20);
        let mut seen = p.to_vec();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 20, "a cell must not be its own peer twice");
        assert!(!p.contains(&0), "a cell is not its own peer");
        assert!(p.contains(&1) && p.contains(&8), "the row");
        assert!(p.contains(&9) && p.contains(&72), "the column");
        assert!(p.contains(&10) && p.contains(&20), "the box");
        assert!(!p.contains(&30), "and nothing outside all three");

        // And the relation is symmetric, which is the property everything in
        // this file rests on.
        for i in 0..CELLS {
            for &p in peers(i) {
                assert!(peers(p).contains(&i), "{i} sees {p} and {p} does not see {i}");
            }
        }
    }

    #[test]
    fn there_are_twenty_seven_units_of_nine_cells_each() {
        let u = units();
        assert_eq!(u.len(), 27);
        for unit in u {
            let mut seen = unit.to_vec();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), N);
        }
        // Every cell is in exactly three of them: its row, its column and its
        // box.
        for i in 0..CELLS {
            assert_eq!(u.iter().filter(|unit| unit.contains(&i)).count(), 3, "cell {i}");
        }
    }

    #[test]
    fn a_grid_survives_a_round_trip_through_its_own_line() {
        for line in [PUZZLE, ANSWER] {
            assert_eq!(Grid::from_line(line).expect(line).to_line(), line);
        }
        assert_eq!(Grid::empty().to_line(), ".".repeat(CELLS));
    }

    #[test]
    fn a_line_that_is_not_a_grid_is_refused_in_a_sentence() {
        let e = Grid::from_line("123").expect_err("three characters is not a grid");
        assert!(e.contains("81 characters"), "{e}");
        let e = Grid::from_line(&"x".repeat(CELLS)).expect_err("x is not a digit");
        assert!(e.contains("not a digit"), "{e}");
    }

    #[test]
    fn the_rules_are_the_rules() {
        let g = Grid::from_line(PUZZLE).unwrap();
        // The top left cell holds a 5, so no peer of it may.
        assert!(!g.allows(1, 5), "another 5 in the same row");
        assert!(!g.allows(9, 5), "another 5 in the same column");
        assert!(!g.allows(10, 5), "another 5 in the same box");
        assert!(g.allows(4, 5) || g.at(4) != 0, "a cell out of its sight may");
        // And nothing outside 1 to 9 is a digit.
        assert!(!g.allows(2, 0));
        assert!(!g.allows(2, 10));
    }

    #[test]
    fn a_grid_that_breaks_a_rule_names_both_cells_of_the_clash() {
        let mut g = Grid::empty();
        g.set(0, 5);
        assert!(g.clashes().is_empty());
        g.set(1, 5);
        let mut clash = g.clashes();
        clash.sort_unstable();
        assert_eq!(clash, vec![0, 1], "both cells, not one of them");
        g.set(1, 0);
        g.set(80, 5);
        assert!(g.clashes().is_empty(), "the far corner sees nothing of the near one");
    }

    #[test]
    fn a_finished_grid_is_finished_and_a_wrong_one_is_not() {
        let answer = Grid::from_line(ANSWER).unwrap();
        assert!(answer.is_solved());
        assert!(answer.is_full());
        assert_eq!(answer.filled(), CELLS);

        let puzzle = Grid::from_line(PUZZLE).unwrap();
        assert!(!puzzle.is_solved());
        assert_eq!(puzzle.filled(), 30);

        // Full and wrong is not solved, which is the case the Check control
        // exists for.
        let mut wrong = answer;
        wrong.set(0, wrong.at(1));
        assert!(wrong.is_full());
        assert!(!wrong.is_solved());
    }

    #[test]
    fn a_puzzle_with_one_answer_has_one_answer() {
        let g = Grid::from_line(PUZZLE).unwrap();
        assert_eq!(count_solutions(&g, 2), 1);
        assert_eq!(solve(&g).map(|s| s.to_line()).as_deref(), Some(ANSWER));
    }

    #[test]
    fn a_puzzle_with_more_than_one_answer_is_counted_as_more_than_one() {
        // The same puzzle with one clue taken out. Whether it has two answers
        // or two hundred is not the question and the cap says so.
        let mut g = Grid::from_line(PUZZLE).unwrap();
        let mut open = 0;
        for i in 0..CELLS {
            if g.at(i) != 0 {
                g.set(i, 0);
                open += 1;
                if open == 8 {
                    break;
                }
            }
        }
        assert!(count_solutions(&g, 2) >= 2);
    }

    #[test]
    fn a_grid_that_cannot_be_finished_has_no_answer_at_all() {
        let mut g = Grid::empty();
        // Eight of the nine cells of the top row, leaving a ninth that can
        // only be a 9, and a 9 already in that cell's own column.
        for (i, v) in (0..8).zip(1..=8u8) {
            g.set(i, v);
        }
        assert_eq!(g.candidates(8).count_ones(), 1, "one digit is left for the last cell");
        g.set(17, 9);
        assert_eq!(g.candidates(8), 0, "and its column has taken that one");
        assert_eq!(count_solutions(&g, 2), 0);
        assert_eq!(solve(&g), None);
    }

    #[test]
    fn the_empty_grid_is_full_of_answers_and_the_cap_stops_the_counting() {
        assert_eq!(count_solutions(&Grid::empty(), 1), 1);
        assert_eq!(count_solutions(&Grid::empty(), 5), 5);
        assert!(solve(&Grid::empty()).expect("an empty grid can be filled").is_solved());
    }

    #[test]
    fn the_two_rules_a_person_uses_are_told_apart() {
        // An ordinary newspaper puzzle falls to the two rules together.
        let easy = Grid::from_line(PUZZLE).unwrap();
        assert_ne!(by_singles(&easy), Singles::NotEnough);

        // A grid that is nearly finished takes naked singles alone.
        let mut nearly = Grid::from_line(ANSWER).unwrap();
        for i in [0, 40, 80] {
            nearly.set(i, 0);
        }
        assert_eq!(by_singles(&nearly), Singles::Naked);

        // WHERE THE THIRD ANSWER IS ASSERTED, and it is not here. A grid that
        // needs a hidden single is a grid somebody dug holes in, so the
        // example lives where the holes are dug:
        // `sudokugen::tests::the_middle_levels_fall_to_singles_and_the_hard
        // _ones_need_not` walks six generated puzzles and requires that at
        // least one of them needs the hidden rule. A hand-built example here
        // would be a grid chosen to make a test pass rather than a puzzle
        // anybody would be handed.
        //
        // What IS asserted here is that the three answers are three different
        // answers, so a future edit cannot quietly collapse two of them.
        assert_ne!(Singles::Naked, Singles::Hidden);
        assert_ne!(Singles::Hidden, Singles::NotEnough);
        assert_ne!(Singles::Naked, Singles::NotEnough);

        // And a famously hard one takes more than either.
        let hard = Grid::from_line(
            "8..........36......7..9.2...5...7.......457.....1...3...1....68..85...1..9....4..",
        )
        .unwrap();
        assert_eq!(by_singles(&hard), Singles::NotEnough);
        // It is still a real puzzle with one answer, which is the whole point
        // of grading a puzzle separately from checking it.
        assert_eq!(count_solutions(&hard, 2), 1);
    }

    #[test]
    fn candidates_are_the_digits_no_peer_has_taken() {
        let g = Grid::from_line(ANSWER).unwrap();
        let mut nearly = g;
        nearly.set(40, 0);
        let mask = nearly.candidates(40);
        assert_eq!(mask.count_ones(), 1, "one hole has one answer");
        assert_eq!(mask.trailing_zeros() as u8 + 1, g.at(40));
        // An empty grid's cell may take anything.
        assert_eq!(Grid::empty().candidates(0), ALL);
        assert_eq!(ALL.count_ones(), 9);
    }
}

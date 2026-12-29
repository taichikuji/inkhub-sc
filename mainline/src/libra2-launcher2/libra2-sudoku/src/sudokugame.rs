//! The puzzle as the reader fills it in, and how it is kept (round 41b).
//!
//! # What is here that is not in `grid.rs` or `generate.rs`
//!
//! Those two know sudoku. This knows the things a person does: that a cell is
//! chosen and then a digit is pressed, that a digit pressed twice takes itself
//! back, that a pencil mark is not an answer, that Check marks what is wrong
//! rather than telling the reader what is right, and that a puzzle left half
//! filled has to be there when the app is opened again.
//!
//! # Two taps, the same as the board next door
//!
//! Round 41b's three games share one interaction and it is the one an e-ink
//! panel can actually have: tap the thing, then tap what to do with it. Chess
//! picks a piece up and puts it down; this picks a cell and then presses a
//! digit. A drag is worse here than a tap for the reason
//! `libra2-chess/src/chessgame.rs` sets out at length, and a keyboard that typed into a
//! grid would be a keyboard covering the grid.
//!
//! # The saved puzzle is two numbers and what the reader wrote
//!
//! `libra2-ui/src/sudokugen.rs` is deterministic in its seed, so the puzzle itself
//! is a level and a seed. What has to be written down beside them is only what
//! the reader put there: their digits and their pencil marks. That is a file
//! of about four hundred characters for a whole puzzle, and it means a saved
//! puzzle cannot disagree with the generator that made it.

use crate::sudokugen::{make, Level, Puzzle};
use crate::sudokugrid::{Grid, CELLS};
use crate::sudokulayout::Control;

/// A puzzle, in progress.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Game {
    pub puzzle: Puzzle,
    /// What the reader has put in, `0` for a cell they have not answered. A
    /// clue's cell is always `0` here: the clues live in the puzzle and are
    /// never overwritten, so there is no way for the two to disagree.
    entries: [u8; CELLS],
    /// The pencil marks, one bit per digit.
    marks: [u16; CELLS],
    pub selected: Option<usize>,
    /// Whether a digit press writes a pencil mark rather than an answer.
    pub pencil: bool,
    /// The cells the last Check found wrong. Cleared by the next thing the
    /// reader does, because a mark that stayed after the cell was corrected
    /// would be a mark that lies.
    wrong: Vec<usize>,
    /// Whether the last Check found nothing wrong, so the sentence can say so.
    checked: bool,
}

/// What a tap turned out to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tap {
    Cell(usize),
    Digit(u8),
    Control(Control),
}

impl Game {
    /// A new puzzle at this level.
    pub fn new(level: Level, seed: u64) -> Game {
        Game {
            puzzle: make(level, seed),
            entries: [0; CELLS],
            marks: [0; CELLS],
            selected: None,
            pencil: false,
            wrong: Vec::new(),
            checked: false,
        }
    }

    pub fn level(&self) -> Level {
        self.puzzle.level
    }

    /// The grid as it stands: the clues, with the reader's answers over the
    /// gaps.
    pub fn grid(&self) -> Grid {
        let mut g = self.puzzle.givens;
        for i in 0..CELLS {
            if g.at(i) == 0 && self.entries[i] != 0 {
                g.set(i, self.entries[i]);
            }
        }
        g
    }

    /// What is drawn in a cell: the clue, the answer, or nothing.
    pub fn at(&self, i: usize) -> u8 {
        let given = self.puzzle.givens.at(i);
        if given != 0 {
            given
        } else {
            self.entries[i]
        }
    }

    /// Is this cell one of the clues, which never move?
    pub fn is_given(&self, i: usize) -> bool {
        self.puzzle.is_given(i)
    }

    /// The pencil marks in a cell.
    pub fn marks(&self, i: usize) -> u16 {
        self.marks[i]
    }

    /// The cells the last Check found wrong.
    pub fn wrong(&self) -> &[usize] {
        &self.wrong
    }

    /// Is it finished and right?
    pub fn is_finished(&self) -> bool {
        self.grid().is_solved()
    }

    /// How many gaps are left.
    pub fn gaps(&self) -> usize {
        CELLS - self.grid().filled()
    }

    /// Which controls are on the glass.
    ///
    /// ALWAYS THE SAME FIVE. Nothing here appears and disappears, and nothing
    /// is greyed: Check on an empty grid finds nothing wrong and says so,
    /// Erase on a cell with nothing in it does nothing, and neither is a
    /// control the reader has to wonder about.
    pub fn controls(&self) -> &'static [Control] {
        &crate::sudokulayout::CONTROLS
    }

    /// The one sentence under the grid.
    pub fn message(&self) -> String {
        if self.is_finished() {
            return format!("Finished. That was a {} one.", self.level().as_str().to_lowercase());
        }
        if !self.wrong.is_empty() {
            return match self.wrong.len() {
                1 => "One of those is wrong.".to_string(),
                n => format!("{n} of those are wrong."),
            };
        }
        if self.checked {
            return "Nothing wrong so far.".to_string();
        }
        if self.pencil {
            // SHORT ON PURPOSE, for the reason `libra2-chess/src/chessgame.rs` states: the
            // message box is the width of the grid, which is 900 px on the
            // landscape, and the body serif at 40 px runs about 45 characters
            // into that.
            return "Pencil. A digit makes a note.".to_string();
        }
        format!("{}. {} to go.", self.level().as_str(), self.gaps())
    }

    /// A tap.
    ///
    /// Nothing here has an engine to tell or a pipe to write to, so it answers
    /// nothing: the loop redraws whatever changed and that is all a sudoku
    /// needs. `true` when the tap ought to be written to the card, which is
    /// anything that changed the reader's own work.
    pub fn tap(&mut self, tap: Tap) -> bool {
        // A CHECK'S MARKS ARE CLEARED BY THE NEXT THING THE READER DOES, and
        // that is every tap and not only a correction: a mark that stayed
        // while the reader worked on the other side of the grid would be a
        // mark about a cell they had already fixed.
        let had_marks = !self.wrong.is_empty() || self.checked;
        if !matches!(tap, Tap::Control(Control::Check)) {
            self.wrong.clear();
            self.checked = false;
        }
        match tap {
            Tap::Cell(i) => {
                if i >= CELLS {
                    return false;
                }
                // A cell that is already chosen is put down again, so a reader
                // can clear the highlight without moving it somewhere else.
                self.selected = if self.selected == Some(i) { None } else { Some(i) };
                had_marks
            }
            Tap::Digit(v) => self.digit(v) || had_marks,
            Tap::Control(c) => self.control(c) || had_marks,
        }
    }

    fn digit(&mut self, v: u8) -> bool {
        if !(1..=9).contains(&v) {
            return false;
        }
        let Some(i) = self.selected else { return false };
        // A CLUE IS NOT WRITTEN OVER. It is not greyed either: the cell can be
        // chosen, and a digit pressed on it does nothing, which is what a
        // printed puzzle does when you press a pencil against printed ink.
        if self.is_given(i) {
            return false;
        }
        if self.pencil {
            let bit = 1u16 << (v - 1);
            self.marks[i] ^= bit;
            return true;
        }
        // The same digit twice takes itself back, which is what every sudoku a
        // reader has used does and what saves an Erase press.
        if self.entries[i] == v {
            self.entries[i] = 0;
        } else {
            self.entries[i] = v;
            // An answer replaces the notes that led to it. A cell holding both
            // an answer and five pencil marks is a cell nobody can read.
            self.marks[i] = 0;
        }
        true
    }

    fn control(&mut self, c: Control) -> bool {
        match c {
            Control::Pencil => {
                self.pencil = !self.pencil;
                false
            }
            Control::Check => {
                // WHAT IS WRONG, AND NOT WHAT IS RIGHT. The answer is beside
                // the puzzle, so this could fill the grid in; a Check that
                // filled cells in would be a Check nobody presses twice.
                self.wrong = (0..CELLS)
                    .filter(|&i| {
                        self.entries[i] != 0 && self.entries[i] != self.puzzle.answer.at(i)
                    })
                    .collect();
                self.checked = true;
                false
            }
            Control::Erase => {
                let Some(i) = self.selected else { return false };
                if self.is_given(i) {
                    return false;
                }
                let had = self.entries[i] != 0 || self.marks[i] != 0;
                self.entries[i] = 0;
                self.marks[i] = 0;
                had
            }
            Control::Level => {
                // THE LEVEL CONTROL STARTS A PUZZLE AT THAT LEVEL, and that is
                // a decision. A control that changed only which level the NEXT
                // puzzle would be would be a control whose effect a reader
                // cannot see, and this app has exactly one puzzle at a time.
                // It is the same bargain the Chess app's New game control
                // makes with one tap, and the sentence under the grid says
                // which level arrived.
                let level = self.level().next();
                let seed = self.puzzle.seed.wrapping_add(1);
                *self = Game::new(level, seed);
                true
            }
            Control::NewPuzzle => {
                let level = self.level();
                let seed = self.puzzle.seed.wrapping_add(1);
                *self = Game::new(level, seed);
                true
            }
        }
    }

    // --- the card ------------------------------------------------------------

    /// The saved puzzle, as it goes on the card.
    ///
    /// The level and the seed make the puzzle, because
    /// `libra2-ui/src/sudokugen.rs` is deterministic in them; everything else in
    /// the file is what the reader put there.
    pub fn to_save(&self) -> String {
        let mut s = String::with_capacity(600);
        s.push_str("# The Sudoku app's saved puzzle (round 41b). One puzzle, kept on the card.\n");
        s.push_str("# level= and seed= make the grid: the generator is deterministic in them,\n");
        s.push_str("# so a saved puzzle cannot disagree with the generator that made it.\n");
        s.push_str("version=1\n");
        s.push_str(&format!("level={}\n", self.level().as_str()));
        s.push_str(&format!("seed={}\n", self.puzzle.seed));
        s.push_str(&format!("pencil={}\n", if self.pencil { "yes" } else { "no" }));
        let entries: String = self
            .entries
            .iter()
            .map(|&v| if v == 0 { '.' } else { (b'0' + v) as char })
            .collect();
        s.push_str(&format!("entries={entries}\n"));
        // Three hex digits a cell, which is what a nine-bit mask needs and
        // which keeps the line a fixed 243 characters however full it is.
        let marks: String = self.marks.iter().map(|m| format!("{m:03x}")).collect();
        s.push_str(&format!("marks={marks}\n"));
        s
    }

    /// And back again. `Err` is one sentence.
    pub fn from_save(text: &str) -> Result<Game, String> {
        let value = |key: &str| -> Option<String> {
            text.lines().map(str::trim).find_map(|l| {
                l.strip_prefix(key)?.strip_prefix('=').map(|v| v.trim().to_string())
            })
        };
        let version = value("version").unwrap_or_default();
        if version != "1" {
            return Err(format!(
                "the saved puzzle says version={version:?} and this app writes version=1"
            ));
        }
        let level = value("level")
            .and_then(|s| Level::from_str(&s))
            .ok_or_else(|| "the saved puzzle names no level this app has".to_string())?;
        let seed: u64 = value("seed")
            .ok_or_else(|| "the saved puzzle names no seed".to_string())?
            .parse()
            .map_err(|_| "the saved puzzle's seed is not a number".to_string())?;
        let mut game = Game::new(level, seed);
        game.pencil = value("pencil").as_deref() == Some("yes");

        if let Some(entries) = value("entries") {
            let chars: Vec<char> = entries.chars().collect();
            if chars.len() != CELLS {
                return Err(format!(
                    "the saved puzzle has {} entries and a grid has {CELLS}",
                    chars.len()
                ));
            }
            for (i, c) in chars.into_iter().enumerate() {
                let v = match c {
                    '.' | '0' => 0,
                    '1'..='9' => c as u8 - b'0',
                    other => return Err(format!("{other:?} is not a digit or a gap")),
                };
                // A CLUE'S CELL IS ALWAYS EMPTY HERE. A file that put an entry
                // over a clue would be a file that had disagreed with the
                // generator, and the generator wins.
                if v != 0 && !game.is_given(i) {
                    game.entries[i] = v;
                }
            }
        }
        if let Some(marks) = value("marks") {
            if marks.len() != CELLS * 3 {
                return Err(format!(
                    "the saved puzzle has {} characters of pencil marks and a grid needs {}",
                    marks.len(),
                    CELLS * 3
                ));
            }
            for i in 0..CELLS {
                let m = u16::from_str_radix(&marks[i * 3..i * 3 + 3], 16)
                    .map_err(|_| format!("cell {i}'s pencil marks are not a number"))?;
                game.marks[i] = m & crate::sudokugrid::ALL;
            }
        }
        Ok(game)
    }
}

/// The file the saved puzzle lives in, under the app's own directory on the
/// card.
pub const SAVE_FILE: &str = "puzzle.save";

#[cfg(test)]
mod tests {
    use super::*;

    fn a_game() -> Game {
        Game::new(Level::Steady, 20_260_906)
    }

    /// The first cell this puzzle leaves empty, which is where every test that
    /// wants to write a digit writes one.
    fn a_gap(g: &Game) -> usize {
        (0..CELLS).find(|&i| !g.is_given(i)).expect("a puzzle has gaps")
    }

    #[test]
    fn a_new_puzzle_has_its_clues_and_nothing_of_the_readers() {
        let g = a_game();
        assert_eq!(g.level(), Level::Steady);
        assert!(g.gaps() > 0);
        assert_eq!(g.grid(), g.puzzle.givens);
        assert!(!g.is_finished());
        assert_eq!(g.selected, None);
        assert!(!g.pencil);
        assert!(g.wrong().is_empty());
        assert_eq!(g.controls().len(), 5);
    }

    #[test]
    fn a_cell_is_chosen_and_then_a_digit_is_pressed() {
        let mut g = a_game();
        let i = a_gap(&g);
        g.tap(Tap::Cell(i));
        assert_eq!(g.selected, Some(i));
        assert!(g.tap(Tap::Digit(5)));
        assert_eq!(g.at(i), 5);
    }

    #[test]
    fn a_digit_with_no_cell_chosen_does_nothing_at_all() {
        let mut g = a_game();
        assert!(!g.tap(Tap::Digit(5)));
        assert_eq!(g.grid(), g.puzzle.givens);
    }

    #[test]
    fn the_same_digit_twice_takes_itself_back() {
        let mut g = a_game();
        let i = a_gap(&g);
        g.tap(Tap::Cell(i));
        g.tap(Tap::Digit(7));
        assert_eq!(g.at(i), 7);
        g.tap(Tap::Digit(7));
        assert_eq!(g.at(i), 0, "the same digit again is an undo");
        g.tap(Tap::Digit(7));
        g.tap(Tap::Digit(3));
        assert_eq!(g.at(i), 3, "a different digit replaces it");
    }

    #[test]
    fn tapping_a_chosen_cell_again_puts_it_down() {
        let mut g = a_game();
        let i = a_gap(&g);
        g.tap(Tap::Cell(i));
        g.tap(Tap::Cell(i));
        assert_eq!(g.selected, None);
    }

    #[test]
    fn a_clue_is_not_written_over_and_is_not_greyed_either() {
        let mut g = a_game();
        let clue = (0..CELLS).find(|&i| g.is_given(i)).expect("a puzzle has clues");
        let was = g.at(clue);
        g.tap(Tap::Cell(clue));
        assert_eq!(g.selected, Some(clue), "a clue can still be chosen");
        assert!(!g.tap(Tap::Digit(if was == 1 { 2 } else { 1 })));
        assert_eq!(g.at(clue), was);
        assert!(!g.tap(Tap::Control(Control::Erase)));
        assert_eq!(g.at(clue), was);
    }

    #[test]
    fn pencil_makes_a_note_rather_than_an_answer_and_a_note_toggles() {
        let mut g = a_game();
        let i = a_gap(&g);
        g.tap(Tap::Cell(i));
        g.tap(Tap::Control(Control::Pencil));
        assert!(g.pencil);
        g.tap(Tap::Digit(4));
        assert_eq!(g.at(i), 0, "a note is not an answer");
        assert_eq!(g.marks(i), 1 << 3);
        g.tap(Tap::Digit(9));
        assert_eq!(g.marks(i), (1 << 3) | (1 << 8));
        g.tap(Tap::Digit(4));
        assert_eq!(g.marks(i), 1 << 8, "a note pressed twice is rubbed out");
    }

    #[test]
    fn an_answer_rubs_out_the_notes_that_led_to_it() {
        let mut g = a_game();
        let i = a_gap(&g);
        g.tap(Tap::Cell(i));
        g.tap(Tap::Control(Control::Pencil));
        for v in [1, 2, 3] {
            g.tap(Tap::Digit(v));
        }
        assert_eq!(g.marks(i).count_ones(), 3);
        g.tap(Tap::Control(Control::Pencil));
        g.tap(Tap::Digit(2));
        assert_eq!(g.at(i), 2);
        assert_eq!(g.marks(i), 0);
    }

    #[test]
    fn erase_takes_the_answer_and_the_notes_together() {
        let mut g = a_game();
        let i = a_gap(&g);
        g.tap(Tap::Cell(i));
        g.tap(Tap::Digit(6));
        g.tap(Tap::Control(Control::Pencil));
        g.tap(Tap::Digit(8));
        g.tap(Tap::Control(Control::Pencil));
        assert!(g.tap(Tap::Control(Control::Erase)));
        assert_eq!(g.at(i), 0);
        assert_eq!(g.marks(i), 0);
        // And erasing nothing does nothing, without being greyed for it.
        assert!(!g.tap(Tap::Control(Control::Erase)));
    }

    #[test]
    fn check_marks_what_is_wrong_and_never_fills_anything_in() {
        let mut g = a_game();
        let i = a_gap(&g);
        let right = g.puzzle.answer.at(i);
        let wrong = if right == 9 { 1 } else { right + 1 };
        let before = g.grid();

        g.tap(Tap::Cell(i));
        g.tap(Tap::Digit(wrong));
        g.tap(Tap::Control(Control::Check));
        assert_eq!(g.wrong(), &[i]);
        assert_eq!(g.message(), "One of those is wrong.");

        // Nothing was filled in for the reader.
        let mut expected = before;
        expected.set(i, wrong);
        assert_eq!(g.grid(), expected);

        // The right digit is not marked. Twice, because a cell that is
        // already chosen is put down by the first tap and picked up again by
        // the second, which is what `tapping_a_chosen_cell_again` asserts.
        g.tap(Tap::Cell(i));
        g.tap(Tap::Cell(i));
        assert_eq!(g.selected, Some(i));
        g.tap(Tap::Digit(right));
        g.tap(Tap::Control(Control::Check));
        assert!(g.wrong().is_empty());
        assert_eq!(g.message(), "Nothing wrong so far.");
    }

    #[test]
    fn a_checks_marks_are_cleared_by_the_next_thing_the_reader_does() {
        let mut g = a_game();
        let i = a_gap(&g);
        let right = g.puzzle.answer.at(i);
        g.tap(Tap::Cell(i));
        g.tap(Tap::Digit(if right == 9 { 1 } else { right + 1 }));
        g.tap(Tap::Control(Control::Check));
        assert_eq!(g.wrong().len(), 1);
        g.tap(Tap::Cell(i));
        assert!(g.wrong().is_empty(), "a tap anywhere clears the marks");
    }

    #[test]
    fn check_on_an_empty_grid_finds_nothing_and_says_so() {
        let mut g = a_game();
        g.tap(Tap::Control(Control::Check));
        assert!(g.wrong().is_empty());
        assert_eq!(g.message(), "Nothing wrong so far.");
    }

    #[test]
    fn a_puzzle_filled_in_correctly_is_finished() {
        let mut g = a_game();
        for i in 0..CELLS {
            if g.is_given(i) {
                continue;
            }
            g.tap(Tap::Cell(i));
            g.tap(Tap::Digit(g.puzzle.answer.at(i)));
        }
        assert!(g.is_finished());
        assert_eq!(g.gaps(), 0);
        assert_eq!(g.message(), "Finished. That was a steady one.");
    }

    #[test]
    fn the_level_control_brings_a_new_puzzle_at_the_next_level() {
        let mut g = a_game();
        let was = g.puzzle.givens;
        assert!(g.tap(Tap::Control(Control::Level)));
        assert_eq!(g.level(), Level::Tricky);
        assert_ne!(g.puzzle.givens, was);
        // Five more presses come back to the level it is on, with a different
        // puzzle each time.
        for _ in 0..5 {
            g.tap(Tap::Control(Control::Level));
        }
        assert_eq!(g.level(), Level::Tricky);
    }

    #[test]
    fn a_new_puzzle_keeps_the_level_and_is_a_different_puzzle() {
        let mut g = Game::new(Level::Hard, 5);
        let was = g.puzzle.givens;
        g.tap(Tap::Control(Control::NewPuzzle));
        assert_eq!(g.level(), Level::Hard);
        assert_ne!(g.puzzle.givens, was);
        assert_eq!(g.gaps(), CELLS - g.puzzle.clues());
    }

    #[test]
    fn a_puzzle_written_to_the_card_comes_back_exactly_as_it_was() {
        let mut g = Game::new(Level::Tricky, 777);
        let gaps: Vec<usize> = (0..CELLS).filter(|&i| !g.is_given(i)).take(6).collect();
        for (k, &i) in gaps.iter().enumerate() {
            g.tap(Tap::Cell(i));
            if k % 2 == 0 {
                g.tap(Tap::Digit(g.puzzle.answer.at(i)));
            } else {
                g.tap(Tap::Control(Control::Pencil));
                g.tap(Tap::Digit(1));
                g.tap(Tap::Digit(5));
                g.tap(Tap::Control(Control::Pencil));
            }
        }
        let back = Game::from_save(&g.to_save()).expect("a puzzle this app wrote");
        assert_eq!(back.puzzle, g.puzzle);
        assert_eq!(back.grid(), g.grid());
        for i in 0..CELLS {
            assert_eq!(back.marks(i), g.marks(i), "cell {i}");
        }
        assert_eq!(back.pencil, g.pencil);
    }

    #[test]
    fn a_saved_puzzle_that_has_been_damaged_says_what_is_wrong_with_it() {
        let e = Game::from_save("").expect_err("nothing is not a saved puzzle");
        assert!(e.contains("version"), "{e}");
        let e = Game::from_save("version=1\n").expect_err("no level");
        assert!(e.contains("no level"), "{e}");
        let e = Game::from_save("version=1\nlevel=Steady\n").expect_err("no seed");
        assert!(e.contains("no seed"), "{e}");
        let e = Game::from_save("version=1\nlevel=Steady\nseed=x\n").expect_err("not a number");
        assert!(e.contains("not a number"), "{e}");
        let e = Game::from_save("version=1\nlevel=Steady\nseed=1\nentries=123\n")
            .expect_err("a short grid");
        assert!(e.contains("a grid has"), "{e}");
        let e = Game::from_save(&format!(
            "version=1\nlevel=Steady\nseed=1\nentries={}\nmarks=zzz\n",
            ".".repeat(CELLS)
        ))
        .expect_err("short marks");
        assert!(e.contains("pencil marks"), "{e}");
    }

    #[test]
    fn a_saved_file_that_wrote_over_a_clue_is_ignored_rather_than_obeyed() {
        // The generator wins, because the generator is what made the puzzle.
        let g = Game::new(Level::Gentle, 3);
        let clue = (0..CELLS).find(|&i| g.is_given(i)).expect("clues");
        let mut entries = vec!['.'; CELLS];
        entries[clue] = '9';
        let text = format!(
            "version=1\nlevel=Gentle\nseed=3\nentries={}\n",
            entries.into_iter().collect::<String>()
        );
        let back = Game::from_save(&text).expect("it loads");
        assert_eq!(back.at(clue), g.at(clue));
        assert_eq!(back.grid(), g.grid());
    }

    #[test]
    fn the_sentence_says_which_level_it_is_and_how_much_is_left() {
        let mut g = Game::new(Level::Fiendish, 11);
        let gaps = g.gaps();
        assert_eq!(g.message(), format!("Fiendish. {gaps} to go."));
        let i = a_gap(&g);
        g.tap(Tap::Cell(i));
        g.tap(Tap::Digit(g.puzzle.answer.at(i)));
        assert_eq!(g.message(), format!("Fiendish. {} to go.", gaps - 1));
        g.tap(Tap::Control(Control::Pencil));
        assert_eq!(g.message(), "Pencil. A digit makes a note.");
    }

    #[test]
    fn every_sentence_this_screen_can_say_fits_the_box_it_is_drawn_in() {
        // The landscape's message box is the width of the grid, 900 px, and
        // the body serif at 40 px runs about 45 characters into that. A
        // sentence longer than that is elided on one surface and not on the
        // other, which is the fault the preview harness caught on the first
        // render of this screen.
        let mut g = a_game();
        let mut said = vec![g.message()];
        g.tap(Tap::Control(Control::Pencil));
        said.push(g.message());
        g.tap(Tap::Control(Control::Pencil));
        g.tap(Tap::Control(Control::Check));
        said.push(g.message());
        let i = a_gap(&g);
        let right = g.puzzle.answer.at(i);
        g.tap(Tap::Cell(i));
        g.tap(Tap::Digit(if right == 9 { 1 } else { right + 1 }));
        g.tap(Tap::Control(Control::Check));
        said.push(g.message());
        for i in 0..CELLS {
            if g.is_given(i) {
                continue;
            }
            g.tap(Tap::Cell(i));
            if g.selected != Some(i) {
                g.tap(Tap::Cell(i));
            }
            g.tap(Tap::Digit(g.puzzle.answer.at(i)));
        }
        assert!(g.is_finished());
        said.push(g.message());
        for s in &said {
            assert!(s.len() <= 45, "{s:?} is {} characters", s.len());
        }
    }

    #[test]
    fn a_tap_outside_the_grid_is_ignored_rather_than_a_panic() {
        // It arrives from a hit test and from a harness, so it answers.
        let mut g = a_game();
        assert!(!g.tap(Tap::Cell(CELLS)));
        assert!(!g.tap(Tap::Cell(9999)));
        assert!(!g.tap(Tap::Digit(0)));
        assert!(!g.tap(Tap::Digit(10)));
    }
}

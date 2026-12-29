//! The marking, the six guesses and what is kept between them (round 41d).
//!
//! # The marking is two passes and it has to be
//!
//! [`marks`] is the one function in this app that everybody gets wrong the
//! first time, and the thing it gets wrong is repeated letters. The rule is
//! not "is this letter in the word": it is that each letter of the ANSWER can
//! account for exactly one letter of the guess, and the letters in the right
//! place get first claim on it.
//!
//! So: one pass marks every letter that is right where it stands and takes
//! that letter of the answer out of the pool; a second pass gives an outline
//! to a letter that can still find one of what is left. Guess `abbey` against
//! answer `bobby` marks the first `b` as elsewhere and the second as right,
//! and the reader who has been told `b` twice knows there are two.
//!
//! # The keyboard's caps take the same marks, and the best one wins
//!
//! A letter guessed once in the wrong place and later in the right one is
//! FILLED on the board, so the cap has to be filled too: [`Mark`] is ordered
//! for exactly that, and [`Game::key_mark`] is a maximum over every guess.
//! A mark never goes backwards, which is the property a player relies on.
//!
//! # What is kept, and what is not
//!
//! The day's guesses, the streak, the best streak, how many days have been
//! played and how many won. The PRACTICE rounds are not kept and do not touch
//! any of it: a practice word is a word nobody chose and a streak it could
//! break would not be a streak.

use crate::fivewords::{Words, LEN};
use crate::sudokugen::Rng;

/// How many guesses there are.
pub const GUESSES: usize = 6;

/// What one letter of a guess turned out to be.
///
/// ORDERED, and the order is the point: `Miss` is less than `Elsewhere` is
/// less than `Right`, so the mark a keyboard cap carries is a maximum over
/// every guess and a letter's mark can only ever get better.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Mark {
    /// Not in the answer at all, or not in it any more: paper.
    #[default]
    Miss,
    /// In the answer, somewhere else: an outlined cell.
    Elsewhere,
    /// In the answer, right here: a filled cell.
    Right,
}

impl Mark {
    /// The word for it, for the legend and for a harness that prints one.
    pub fn as_str(self) -> &'static str {
        match self {
            Mark::Miss => "miss",
            Mark::Elsewhere => "elsewhere",
            Mark::Right => "right",
        }
    }
}

/// Mark one guess against one answer.
///
/// Both are expected to be five lower-case letters; a guess of another length
/// is marked as far as it goes and the rest is [`Mark::Miss`], because this is
/// a pure function and a caller that has not checked its input should get an
/// answer rather than a panic.
pub fn marks(answer: &str, guess: &str) -> [Mark; LEN] {
    let a: Vec<char> = answer.chars().collect();
    let g: Vec<char> = guess.chars().collect();
    let mut out = [Mark::Miss; LEN];
    // A letter of the answer is SPENT once it has accounted for a letter of
    // the guess. This vector is the whole of the repeated-letter rule.
    let mut spent = vec![false; a.len()];

    // Pass one: right letter, right place. It goes first because a letter in
    // the right place has first claim on the answer's letter.
    for i in 0..LEN.min(g.len()).min(a.len()) {
        if g[i] == a[i] {
            out[i] = Mark::Right;
            spent[i] = true;
        }
    }
    // Pass two: right letter, wrong place, out of what is left.
    for i in 0..LEN.min(g.len()) {
        if out[i] == Mark::Right {
            continue;
        }
        if let Some(at) = (0..a.len()).find(|&j| !spent[j] && a[j] == g[i]) {
            spent[at] = true;
            out[i] = Mark::Elsewhere;
        }
    }
    out
}

/// Which word this round is playing for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// The day's word, counting days from the epoch in UTC.
    Daily(i64),
    /// A word nobody chose.
    Practice,
}

/// How a round ended, or that it has not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Playing,
    Won,
    Lost,
}

/// What outlives a round.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Record {
    /// Days won in a row, counting back from the last day played.
    pub streak: u32,
    /// The longest that has ever been.
    pub best: u32,
    /// How many days have been finished.
    pub played: u32,
    /// How many of them were won.
    pub won: u32,
    /// The last day whose result is already in the four numbers above, so a
    /// day cannot be counted twice.
    pub settled: i64,
    /// Whether the legend has been shown and the reader has played past it.
    pub legend_seen: bool,
}

/// A round, in progress.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Game {
    pub mode: Mode,
    pub answer: String,
    pub guesses: Vec<String>,
    /// What has been typed and not yet submitted.
    pub typing: String,
    /// The one sentence under the board, when there is a reason for one.
    pub note: String,
    pub record: Record,
}

impl Game {
    /// The day's round: the day's word, and whatever of it has been played.
    pub fn daily(words: &Words, day: i64, record: Record) -> Game {
        Game {
            mode: Mode::Daily(day),
            answer: words.for_day(day).to_string(),
            guesses: Vec::new(),
            typing: String::new(),
            note: String::new(),
            record,
        }
    }

    /// A practice round: a word nobody chose, and no record touched.
    pub fn practice(words: &Words, seed: u64, record: Record) -> Game {
        let mut rng = Rng::new(seed);
        Game {
            mode: Mode::Practice,
            answer: words.any(&mut rng).to_string(),
            guesses: Vec::new(),
            typing: String::new(),
            note: String::new(),
            record,
        }
    }

    /// Has this round finished, and how?
    pub fn state(&self) -> State {
        if self.guesses.last().map(String::as_str) == Some(self.answer.as_str()) {
            State::Won
        } else if self.guesses.len() >= GUESSES {
            State::Lost
        } else {
            State::Playing
        }
    }

    /// Type one letter. `false` is a letter that changed nothing.
    pub fn letter(&mut self, c: char) -> bool {
        if self.state() != State::Playing {
            return false;
        }
        let c = c.to_ascii_lowercase();
        if !c.is_ascii_lowercase() || self.typing.chars().count() >= LEN {
            return false;
        }
        self.typing.push(c);
        self.note = String::new();
        true
    }

    /// Take one letter back.
    pub fn backspace(&mut self) -> bool {
        if self.typing.pop().is_none() {
            return false;
        }
        self.note = String::new();
        true
    }

    /// Submit what has been typed. `false` is an ask that changed nothing.
    ///
    /// A GUESS HAS TO BE IN THE LIST, which is the brief's own rule and is
    /// what stops the game being solved by typing the five most useful letters
    /// twice. A guess that is not is refused in one sentence and the letters
    /// stay where they are, so the reader edits rather than retypes.
    pub fn submit(&mut self, words: &Words) -> bool {
        if self.state() != State::Playing {
            return false;
        }
        if self.typing.chars().count() != LEN {
            self.note = format!("{LEN} letters.");
            return true;
        }
        if !words.contains(&self.typing) {
            self.note = "Not in the word list.".to_string();
            return true;
        }
        let guess = std::mem::take(&mut self.typing);
        self.guesses.push(guess);
        self.note = String::new();
        // The legend has done its job the moment a guess has been marked.
        self.record.legend_seen = true;
        self.settle();
        true
    }

    /// Put a finished day into the record, once.
    fn settle(&mut self) {
        let Mode::Daily(day) = self.mode else { return };
        let state = self.state();
        if state == State::Playing || self.record.settled == day {
            return;
        }
        // A DAY THAT IS NOT THE DAY AFTER THE LAST ONE BREAKS THE STREAK, and
        // it is the day rather than the result that decides it: a reader who
        // did not play at all yesterday has not kept a streak going, whatever
        // they do today.
        let carried = self.record.settled + 1 == day;
        self.record.settled = day;
        self.record.played += 1;
        if state == State::Won {
            self.record.won += 1;
            self.record.streak = if carried { self.record.streak + 1 } else { 1 };
            self.record.best = self.record.best.max(self.record.streak);
        } else {
            self.record.streak = 0;
        }
    }

    /// The marks of every guess that has been made.
    pub fn rows(&self) -> Vec<[Mark; LEN]> {
        self.guesses.iter().map(|g| marks(&self.answer, g)).collect()
    }

    /// The best mark this letter has ever earned, or nothing at all.
    pub fn key_mark(&self, letter: char) -> Option<Mark> {
        let letter = letter.to_ascii_lowercase();
        let mut best: Option<Mark> = None;
        for guess in &self.guesses {
            let m = marks(&self.answer, guess);
            for (i, c) in guess.chars().enumerate().take(LEN) {
                if c == letter {
                    best = Some(best.map_or(m[i], |b: Mark| b.max(m[i])));
                }
            }
        }
        best
    }

    /// The one sentence under the board.
    pub fn message(&self) -> String {
        if !self.note.is_empty() {
            return self.note.clone();
        }
        match (self.state(), self.mode) {
            (State::Won, Mode::Daily(_)) => format!(
                "Got it in {}. Streak {}, best {}.",
                self.guesses.len(),
                self.record.streak,
                self.record.best
            ),
            (State::Won, Mode::Practice) => {
                format!("Got it in {}. Practice, so nothing is counted.", self.guesses.len())
            }
            (State::Lost, _) => format!("It was {}.", self.answer),
            (State::Playing, _) if !self.record.legend_seen => {
                "Filled: right place. Outline: elsewhere.\nPlain: not in the word."
                    .to_string()
            }
            (State::Playing, Mode::Practice) => "Practice. Nothing is counted.".to_string(),
            (State::Playing, Mode::Daily(_)) => format!(
                "Streak {}, best {}, played {}.",
                self.record.streak, self.record.best, self.record.played
            ),
        }
    }

    // --- the card ------------------------------------------------------------

    /// The round and the record, as they go on the card.
    ///
    /// THE ANSWER IS NOT WRITTEN DOWN. It is derived from the day and the list
    /// both times, so a reader who went looking through the card for today's
    /// word would find the day number and the guesses they have already made
    /// and nothing else. A practice round is not saved at all, for the same
    /// reason it is not counted.
    pub fn to_save(&self) -> String {
        let mut s = String::with_capacity(300);
        s.push_str("# The Five letters app's saved game (round 41d), kept on the card.\n");
        s.push_str("# THE DAY'S WORD IS NOT IN HERE. day= and the word list give it back.\n");
        s.push_str("version=1\n");
        s.push_str(&format!(
            "day={}\n",
            match self.mode {
                Mode::Daily(day) => day,
                // A practice round keeps the day it interrupted, so going back
                // to today finds today's guesses where they were left.
                Mode::Practice => self.record.settled,
            }
        ));
        s.push_str(&format!("streak={}\n", self.record.streak));
        s.push_str(&format!("best={}\n", self.record.best));
        s.push_str(&format!("played={}\n", self.record.played));
        s.push_str(&format!("won={}\n", self.record.won));
        s.push_str(&format!("settled={}\n", self.record.settled));
        s.push_str(&format!(
            "legend={}\n",
            if self.record.legend_seen { "seen" } else { "new" }
        ));
        s.push_str(&format!(
            "guesses={}\n",
            match self.mode {
                Mode::Daily(_) => self.guesses.join(" "),
                Mode::Practice => String::new(),
            }
        ));
        s
    }

    /// The record and the day's guesses, off the card. `Err` is one sentence.
    ///
    /// Returns the day the guesses belong to alongside them, because the
    /// caller is the one that knows what day it is now: guesses for a day that
    /// has passed are yesterday's game and are dropped.
    pub fn from_save(text: &str) -> Result<(Record, i64, Vec<String>), String> {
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
        let number = |key: &str| -> Result<i64, String> {
            value(key)
                .ok_or_else(|| format!("the saved game names no {key}"))?
                .parse()
                .map_err(|_| format!("the saved game's {key} is not a number"))
        };
        let mut guesses = Vec::new();
        for word in value("guesses").unwrap_or_default().split_whitespace() {
            if !crate::fivewords::eligible(word) {
                return Err(format!(
                    "the saved game holds the guess {word:?}, which is not five lower-case letters"
                ));
            }
            guesses.push(word.to_string());
        }
        if guesses.len() > GUESSES {
            return Err(format!(
                "the saved game holds {} guesses and a round has {GUESSES}",
                guesses.len()
            ));
        }
        let record = Record {
            streak: number("streak")? as u32,
            best: number("best")? as u32,
            played: number("played")? as u32,
            won: number("won")? as u32,
            settled: number("settled")?,
            legend_seen: value("legend").as_deref() == Some("seen"),
        };
        Ok((record, number("day")?, guesses))
    }
}

/// The file the saved game lives in, under the app's own directory on the card.
pub const SAVE_FILE: &str = "game.save";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fivewords::Words;

    fn words() -> Words {
        let mut list = vec![
            "abbey", "abbot", "bobby", "brace", "crane", "eerie", "erase", "geese", "level",
            "llama", "sissy", "slate", "speed", "steel", "sweet", "toast", "vivid",
        ];
        list.sort_unstable();
        Words::load(&list.join("\n")).expect("a list this test wrote")
    }

    fn m(answer: &str, guess: &str) -> Vec<&'static str> {
        marks(answer, guess).into_iter().map(Mark::as_str).collect()
    }

    #[test]
    fn a_letter_in_the_right_place_is_right_and_one_that_is_not_there_is_a_miss() {
        assert_eq!(
            m("crane", "crane"),
            ["right", "right", "right", "right", "right"]
        );
        assert_eq!(m("crane", "vivid"), ["miss", "miss", "miss", "miss", "miss"]);
        assert_eq!(m("crane", "toast"), ["miss", "miss", "right", "miss", "miss"]);
    }

    #[test]
    fn a_letter_somewhere_else_is_outlined() {
        assert_eq!(m("crane", "abbey"), ["elsewhere", "miss", "miss", "elsewhere", "miss"]);
        assert_eq!(m("crane", "erase"), ["miss", "right", "right", "miss", "right"]);
    }

    #[test]
    fn a_repeated_letter_is_marked_as_many_times_as_the_answer_has_it() {
        // THE EDGE THE BRIEF NAMED. `bobby` has two b's; `abbey` has two.
        assert_eq!(m("bobby", "abbey"), ["miss", "elsewhere", "right", "miss", "right"]);
        // One b in the answer, two in the guess: the one in the right place
        // takes it and the other gets nothing.
        assert_eq!(m("brace", "abbey"), ["elsewhere", "elsewhere", "miss", "elsewhere", "miss"]);
        // Three e's guessed against one: the first that can claim it does.
        assert_eq!(m("slate", "geese"), ["miss", "miss", "miss", "elsewhere", "right"]);
        // And the reverse: two in the answer, one in the guess.
        assert_eq!(m("speed", "erase"), ["elsewhere", "miss", "miss", "elsewhere", "elsewhere"]);
    }

    #[test]
    fn a_letter_in_the_right_place_takes_the_answer_s_letter_before_one_that_is_not() {
        // The whole reason the passes are in this order. If the second `l` of
        // the guess were marked first it would take the answer's only `l` and
        // the one that is actually in the right place would come out a miss.
        assert_eq!(m("llama", "level"), ["right", "miss", "miss", "miss", "elsewhere"]);
    }

    #[test]
    fn a_guess_of_the_wrong_length_is_answered_rather_than_a_panic() {
        assert_eq!(m("crane", ""), ["miss", "miss", "miss", "miss", "miss"]);
        assert_eq!(m("crane", "cr"), ["right", "right", "miss", "miss", "miss"]);
        assert_eq!(m("", "crane"), ["miss", "miss", "miss", "miss", "miss"]);
    }

    #[test]
    fn a_keyboard_cap_takes_the_best_mark_that_letter_has_ever_earned() {
        let w = words();
        let mut g = Game::daily(&w, 0, Record::default());
        g.answer = "crane".to_string();
        g.typing = "abbey".to_string();
        assert!(g.submit(&w));
        assert_eq!(g.key_mark('a'), Some(Mark::Elsewhere));
        assert_eq!(g.key_mark('e'), Some(Mark::Elsewhere));
        assert_eq!(g.key_mark('b'), Some(Mark::Miss));
        assert_eq!(g.key_mark('z'), None, "a letter never guessed has no mark at all");
        // A MARK NEVER GOES BACKWARDS.
        g.typing = "crane".to_string();
        assert!(g.submit(&w));
        assert_eq!(g.key_mark('a'), Some(Mark::Right));
        assert_eq!(g.key_mark('e'), Some(Mark::Right));
        assert_eq!(g.key_mark('b'), Some(Mark::Miss), "and a letter not guessed again is where it was");
    }

    #[test]
    fn a_guess_has_to_be_five_letters_and_has_to_be_in_the_list() {
        let w = words();
        let mut g = Game::daily(&w, 0, Record::default());
        g.answer = "crane".to_string();
        g.typing = "cra".to_string();
        assert!(g.submit(&w));
        assert!(g.message().contains("5 letters"), "{}", g.message());
        assert_eq!(g.guesses.len(), 0, "and nothing was used up");
        assert_eq!(g.typing, "cra", "and the letters stay where they are");

        g.typing = "zzzzz".to_string();
        assert!(g.submit(&w));
        assert!(g.message().contains("Not in the word list"), "{}", g.message());
        assert_eq!(g.guesses.len(), 0);
        assert_eq!(g.typing, "zzzzz");

        g.typing = "slate".to_string();
        assert!(g.submit(&w));
        assert_eq!(g.guesses, vec!["slate".to_string()]);
        assert!(g.typing.is_empty());
    }

    #[test]
    fn typing_takes_five_letters_and_no_more_and_backspace_takes_them_off() {
        let w = words();
        let mut g = Game::daily(&w, 0, Record::default());
        for c in "crane".chars() {
            assert!(g.letter(c));
        }
        assert_eq!(g.typing, "crane");
        assert!(!g.letter('s'), "a sixth letter goes nowhere");
        assert!(g.backspace());
        assert_eq!(g.typing, "cran");
        for _ in 0..10 {
            g.backspace();
        }
        assert!(g.typing.is_empty());
        assert!(!g.backspace(), "and an empty line takes nothing off");
        assert!(!g.letter('1'), "and a key that is not a letter types nothing");
        assert!(g.letter('C'), "a capital is a letter");
        assert_eq!(g.typing, "c");
    }

    #[test]
    fn six_guesses_and_then_the_round_is_lost_and_says_the_word() {
        let w = words();
        let mut g = Game::daily(&w, 0, Record::default());
        g.answer = "crane".to_string();
        for _ in 0..GUESSES {
            assert_eq!(g.state(), State::Playing);
            g.typing = "slate".to_string();
            assert!(g.submit(&w));
        }
        assert_eq!(g.state(), State::Lost);
        assert_eq!(g.message(), "It was crane.");
        g.typing = "crane".to_string();
        assert!(!g.submit(&w), "a finished round takes nothing more");
        assert!(!g.letter('a'));
    }

    #[test]
    fn a_round_won_early_takes_no_more_guesses() {
        let w = words();
        let mut g = Game::daily(&w, 0, Record::default());
        g.answer = "crane".to_string();
        g.typing = "crane".to_string();
        assert!(g.submit(&w));
        assert_eq!(g.state(), State::Won);
        assert_eq!(g.guesses.len(), 1);
        g.typing = "slate".to_string();
        assert!(!g.submit(&w));
    }

    #[test]
    fn the_streak_counts_days_in_a_row_and_a_day_missed_breaks_it() {
        let w = words();
        let mut record = Record { settled: -1, ..Record::default() };
        // Three days in a row, all won.
        for day in 0..3i64 {
            let mut g = Game::daily(&w, day, record);
            g.answer = "crane".to_string();
            g.typing = "crane".to_string();
            g.submit(&w);
            record = g.record;
            assert_eq!(record.streak, day as u32 + 1);
        }
        assert_eq!(record.best, 3);
        assert_eq!(record.played, 3);
        assert_eq!(record.won, 3);
        // A day missed: day 5 won, and the streak starts again at one.
        let mut g = Game::daily(&w, 5, record);
        g.answer = "crane".to_string();
        g.typing = "crane".to_string();
        g.submit(&w);
        record = g.record;
        assert_eq!(record.streak, 1, "a day not played is a streak broken");
        assert_eq!(record.best, 3, "and the best is still the best");
        // And a day lost puts it back to nothing.
        let mut g = Game::daily(&w, 6, record);
        g.answer = "crane".to_string();
        for _ in 0..GUESSES {
            g.typing = "slate".to_string();
            g.submit(&w);
        }
        assert_eq!(g.record.streak, 0);
        assert_eq!(g.record.played, 5);
        assert_eq!(g.record.won, 4);
    }

    #[test]
    fn a_day_is_counted_once_however_many_times_it_is_submitted() {
        let w = words();
        let record = Record { settled: -1, ..Record::default() };
        let mut g = Game::daily(&w, 0, record);
        g.answer = "crane".to_string();
        g.typing = "crane".to_string();
        g.submit(&w);
        let after = g.record;
        // Submitting again on a finished round does nothing at all.
        g.typing = "slate".to_string();
        g.submit(&w);
        assert_eq!(g.record, after);
    }

    #[test]
    fn a_practice_round_counts_nothing_at_all() {
        let w = words();
        let record = Record { streak: 4, best: 9, played: 20, won: 15, settled: 100, legend_seen: true };
        let mut g = Game::practice(&w, 41, record);
        assert!(w.contains(&g.answer));
        let answer = g.answer.clone();
        g.typing = answer;
        g.submit(&w);
        assert_eq!(g.state(), State::Won);
        assert_eq!(g.record.streak, 4, "not one number moved");
        assert_eq!(g.record.played, 20);
        assert_eq!(g.record.settled, 100);
        assert!(g.message().contains("nothing is counted"), "{}", g.message());
    }

    #[test]
    fn the_legend_is_up_until_the_first_guess_has_been_marked() {
        let w = words();
        let mut g = Game::daily(&w, 0, Record::default());
        assert!(!g.record.legend_seen);
        assert!(g.message().contains("Outline:"), "{}", g.message());
        g.typing = "slate".to_string();
        g.submit(&w);
        assert!(g.record.legend_seen);
        assert!(!g.message().contains("Outline:"), "{}", g.message());
    }

    #[test]
    fn a_round_written_to_the_card_comes_back_exactly_as_it_was() {
        let w = words();
        let mut g = Game::daily(&w, 20_702, Record { settled: 20_701, ..Record::default() });
        assert_eq!(g.answer, "slate", "the day's word, out of the list and the day");
        g.typing = "crane".to_string();
        g.submit(&w);
        g.typing = "toast".to_string();
        g.submit(&w);
        assert_eq!(g.state(), State::Playing);
        let (record, day, guesses) = Game::from_save(&g.to_save()).expect("a round this app wrote");
        assert_eq!(record, g.record);
        assert_eq!(day, 20_702);
        assert_eq!(guesses, g.guesses);
        // AND THE ANSWER IS NOT IN THE FILE, which is the whole of why the day
        // is.
        assert!(!g.to_save().contains("answer"), "the day's word is written down");
    }

    #[test]
    fn a_practice_round_is_not_written_down() {
        let w = words();
        let record = Record { settled: 20_702, ..Record::default() };
        let mut g = Game::practice(&w, 7, record);
        g.typing = g.answer.clone();
        g.submit(&w);
        let (_, day, guesses) = Game::from_save(&g.to_save()).expect("it loads");
        assert!(guesses.is_empty(), "a practice round keeps no guesses");
        assert_eq!(day, 20_702, "and leaves the day it interrupted alone");
    }

    #[test]
    fn a_saved_game_that_has_been_damaged_says_what_is_wrong_with_it() {
        let e = Game::from_save("").expect_err("nothing is not a saved game");
        assert!(e.contains("version"), "{e}");
        let e = Game::from_save("version=1\n").expect_err("no numbers");
        assert!(e.contains("names no"), "{e}");
        let good = Game::daily(&words(), 3, Record::default()).to_save();
        let bent = good.replace("streak=0", "streak=x");
        let e = Game::from_save(&bent).expect_err("not a number");
        assert!(e.contains("not a number"), "{e}");
        let bent = good.replace("guesses=", "guesses=CRANE");
        let e = Game::from_save(&bent).expect_err("a capital is not a guess");
        assert!(e.contains("five lower-case letters"), "{e}");
        let bent = good.replace("guesses=", "guesses=crane slate abbey bobby brace eerie erase");
        let e = Game::from_save(&bent).expect_err("seven guesses");
        assert!(e.contains("a round has 6"), "{e}");
    }
}

//! The list, and the day's word out of it (round 41d).
//!
//! # Where the list comes from, and when
//!
//! WordNet 3.1, Princeton's own, which this image already carries: reader
//! round 6 converts it to the StarDict dictionary at `/usr/share/dict/wordnet`
//! and 147,478 headwords is what came out. The five-letter words are derived
//! from the same database, at IMAGE BUILD TIME, by
//! `tools/wordnet-five-letters.py`, and the list goes into the app's own card
//! image as one word per line. Nothing here reads WordNet at run time: a
//! reader tapping a guess must not wait on a twenty megabyte index, and a game
//! whose answer depended on a file another app owns would be a game that
//! changed when that app did.
//!
//! # The rules the derivation applies, and the rules this file enforces
//!
//! The tool picks the five-letter lemmas of NOUNS, VERBS and ADJECTIVES that
//! WordNet's own data files spell in lower case, which is what excludes the
//! proper nouns; and it takes only lemmas written with the twenty six letters,
//! which is what excludes the hyphens, the apostrophes and the collocations.
//!
//! [`Words::load`] then holds the file it is handed to the SHAPE half of those
//! rules again, and refuses the whole list rather than one line if anything in
//! it is not five lower-case letters or is out of order. That is deliberate:
//! the tool and this file are two programs, and a list that had drifted would
//! otherwise show up as one strange word one day months later rather than as a
//! refusal at the app's first start.
//!
//! # The day's word is the same word for everybody
//!
//! It is a pure function of the date and the list's length, and it is a full
//! CYCLE rather than a hash: [`step_for`] picks a stride coprime with the
//! list, so consecutive days land far apart alphabetically and no word comes
//! round again until every other word has had its day. A hash modulo the
//! length would repeat inside a fortnight, which for a once-a-day game is the
//! one thing a reader notices.

/// Five.
pub const LEN: usize = 5;

/// Is this the shape of a word this game may use?
///
/// Five characters, every one of the twenty six lower-case ASCII letters. That
/// one line is what excludes the hyphens, the apostrophes, the digits, the
/// collocations WordNet writes with underscores and the proper nouns WordNet
/// writes with a capital.
pub fn eligible(word: &str) -> bool {
    word.len() == LEN && word.bytes().all(|b| b.is_ascii_lowercase())
}

/// The list, as it comes off the card.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Words {
    list: Vec<String>,
}

impl Words {
    /// Read the list. `Err` is one sentence naming the first thing wrong.
    ///
    /// Blank lines and `#` comments are skipped, because the file the build
    /// writes carries a header saying where it came from and by what rules.
    pub fn load(text: &str) -> Result<Words, String> {
        let mut list: Vec<String> = Vec::new();
        for (number, line) in text.lines().enumerate() {
            let word = line.trim();
            if word.is_empty() || word.starts_with('#') {
                continue;
            }
            if !eligible(word) {
                return Err(format!(
                    "line {} of the word list is {word:?}, and a word here is five lower-case \
                     letters",
                    number + 1
                ));
            }
            if let Some(last) = list.last() {
                if word <= last.as_str() {
                    return Err(format!(
                        "the word list is out of order at line {}: {word:?} comes after {last:?}",
                        number + 1
                    ));
                }
            }
            list.push(word.to_string());
        }
        if list.is_empty() {
            return Err("the word list has no words in it at all".to_string());
        }
        Ok(Words { list })
    }

    /// How many words there are.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Is this a word a guess may be?
    ///
    /// A binary search, which the sorted-and-unique rule `load` enforces is
    /// what buys: a few thousand words is nothing to walk, but the answer has
    /// to arrive between a finger leaving the Enter key and the panel being
    /// driven, and this is the cheap way to be sure of that.
    pub fn contains(&self, word: &str) -> bool {
        self.list.binary_search_by(|w| w.as_str().cmp(word)).is_ok()
    }

    pub fn at(&self, i: usize) -> &str {
        &self.list[i % self.list.len()]
    }

    /// The word for a day, counting days from the epoch.
    pub fn for_day(&self, day: i64) -> &str {
        self.at(index_for_day(day, self.list.len()))
    }

    /// A word nobody chose, for the practice mode.
    pub fn any(&self, rng: &mut crate::sudokugen::Rng) -> &str {
        self.at(rng.below(self.list.len()))
    }

    /// Every word, for a harness that wants to walk the list.
    pub fn all(&self) -> &[String] {
        &self.list
    }
}

/// Which day it is, counting whole days from the epoch in UTC.
///
/// UTC AND NOT THE READER'S ZONE, and it is the same decision every
/// word-a-day game makes: the point of the daily word is that it is the same
/// word everybody has, and a word that changed at local midnight would be two
/// different words for two people in the same room on a video call.
pub fn day_of(epoch_secs: i64) -> i64 {
    epoch_secs.div_euclid(86_400)
}

/// The stride the day's word walks the list by.
///
/// A NUMBER COPRIME WITH THE LENGTH, which is the whole requirement: stepping
/// by one of those visits every word before it visits any word twice, so the
/// day's word repeats after the list is exhausted and never before. Where it
/// starts from is the golden section of the length, because a stride near
/// there is what puts consecutive days far apart in the list rather than a few
/// words along from each other; the first coprime at or above it is taken, and
/// 1 is the backstop because everything is coprime with 1.
pub fn step_for(len: usize) -> usize {
    if len <= 2 {
        return 1;
    }
    let mut step = (len as u64 * 618 / 1000) as usize;
    if step == 0 {
        step = 1;
    }
    while gcd(step, len) != 1 {
        step += 1;
        if step >= len {
            step = 1;
        }
    }
    step
}

/// Where in the list the word for a day is.
pub fn index_for_day(day: i64, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let step = step_for(len);
    (day.rem_euclid(len as i64) as usize).wrapping_mul(step) % len
}

fn gcd(a: usize, b: usize) -> usize {
    let (mut a, mut b) = (a, b);
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

/// The file the derived list lives in, at the root of the app's card image.
pub const LIST_FILE: &str = "words.txt";

#[cfg(test)]
mod tests {
    use super::*;

    fn list(words: &[&str]) -> Words {
        let mut sorted: Vec<&str> = words.to_vec();
        sorted.sort_unstable();
        Words::load(&sorted.join("\n")).expect("a list this test wrote")
    }

    #[test]
    fn a_word_is_five_lower_case_letters_and_nothing_else_is() {
        assert!(eligible("crane"));
        assert!(eligible("zzzzz"));
        assert!(!eligible("cran"), "four is not five");
        assert!(!eligible("crates"), "six is not five");
        assert!(!eligible("Crane"), "no proper nouns");
        assert!(!eligible("cra-e"), "no hyphens");
        assert!(!eligible("cra'e"), "no apostrophes");
        assert!(!eligible("cra_e"), "no collocations");
        assert!(!eligible("cran3"), "no digits");
        assert!(!eligible("créme"), "and nothing outside the twenty six");
    }

    #[test]
    fn the_list_is_read_past_its_own_header() {
        let w = Words::load("# where this came from\n# and by what rules\n\napple\ncrane\n")
            .expect("a header and two words");
        assert_eq!(w.len(), 2);
        assert!(w.contains("apple"));
        assert!(w.contains("crane"));
        assert!(!w.contains("zebra"));
    }

    #[test]
    fn a_list_that_has_drifted_is_refused_whole_and_says_why() {
        let e = Words::load("apple\nCrane\n").expect_err("a capital");
        assert!(e.contains("five lower-case letters"), "{e}");
        let e = Words::load("crane\napple\n").expect_err("out of order");
        assert!(e.contains("out of order"), "{e}");
        let e = Words::load("apple\napple\n").expect_err("a word twice");
        assert!(e.contains("out of order"), "{e}");
        let e = Words::load("# nothing but a header\n").expect_err("no words");
        assert!(e.contains("no words"), "{e}");
    }

    #[test]
    fn the_day_is_whole_days_from_the_epoch_in_utc() {
        assert_eq!(day_of(0), 0);
        assert_eq!(day_of(86_399), 0);
        assert_eq!(day_of(86_400), 1);
        // 6 September 2026, 00:00:00 UTC is 1788652800.
        assert_eq!(day_of(1_788_652_800), 20_702);
        assert_eq!(day_of(1_788_652_800 + 86_399), 20_702, "and all of that day");
        assert_eq!(day_of(1_788_652_800 + 86_400), 20_703, "and the next is the next");
        // A clock set before the epoch still gives a day, and it is the day
        // before day zero rather than day zero.
        assert_eq!(day_of(-1), -1);
    }

    #[test]
    fn the_day_s_word_is_the_same_word_all_day_and_a_different_one_tomorrow() {
        let w = list(&["apple", "crane", "flint", "mango", "opera", "quilt", "trove"]);
        let day = day_of(1_788_652_800);
        assert_eq!(w.for_day(day), w.for_day(day));
        assert_ne!(w.for_day(day), w.for_day(day + 1));
    }

    #[test]
    fn no_word_comes_round_again_until_every_other_one_has_had_its_day() {
        // The property the stride exists for, asked of every length a list of
        // this kind could plausibly be.
        for len in [3usize, 4, 7, 10, 100, 1000, 2311, 4096, 5000] {
            let step = step_for(len);
            assert_eq!(gcd(step, len), 1, "{len}: the stride shares a factor with the length");
            let mut seen = vec![false; len];
            for day in 0..len as i64 {
                let at = index_for_day(day, len);
                assert!(at < len, "{len}: day {day} is off the end");
                assert!(!seen[at], "{len}: day {day} repeats a word inside one cycle");
                seen[at] = true;
            }
            assert!(seen.into_iter().all(|s| s), "{len}: a word never comes up at all");
            // And the cycle really is the length: the day after a whole cycle
            // is the word day zero had.
            assert_eq!(index_for_day(len as i64, len), index_for_day(0, len));
        }
    }

    #[test]
    fn consecutive_days_are_not_next_to_each_other_in_the_list() {
        // Not a rule, a property worth keeping: a stride of one would make the
        // daily word walk the alphabet, which a reader would spot in a week.
        let len = 4_096;
        let step = step_for(len);
        assert!(step > len / 4 && step < len, "the stride is {step} of {len}");
    }

    #[test]
    fn a_clock_before_the_epoch_still_gets_a_word() {
        let w = list(&["apple", "crane", "flint", "mango"]);
        for day in [-1i64, -365, -100_000] {
            let word = w.for_day(day);
            assert!(w.contains(word), "day {day} gave {word:?}, which is not in the list");
        }
    }

    #[test]
    fn a_practice_word_is_always_one_of_the_list_s_own() {
        let w = list(&["apple", "crane", "flint", "mango", "opera"]);
        let mut rng = crate::sudokugen::Rng::new(41);
        for _ in 0..200 {
            let word = w.any(&mut rng);
            assert!(w.contains(word));
        }
    }
}

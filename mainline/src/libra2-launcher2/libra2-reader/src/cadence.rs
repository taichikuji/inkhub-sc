//! How often the page flashes.
//!
//! One number and one question: after this turn, does the panel get the clean
//! GC16 full update or the partial one.
//!
//! # Why there is a number at all
//!
//! A partial update leaves the last page's ink behind it, a little at a time.
//! GC16 drives every pixel to black and back, so the flash IS the clean and
//! nothing else on this glass removes what came before (`libra2-ui/src/refresh.rs` rule
//! 1). Every e-reader therefore trades the two off against each other, and
//! every one of them exposes the trade as a number of page turns:
//!
//!   - **stock**, Reading settings page 2, "Refresh the screen every:" 1 to 10
//!     pages or Chapter, and the survey's unit is set to **1 page**
//!     (`docs/plans/reader-parity-survey.md`, IMG_2509/IMG_2510). Its config
//!     key is `numPartialUpdatePageTurns`, which names the mechanism exactly:
//!     count the partial turns, then flash.
//!   - **Plato** defaults to **8** and calls the same setting refresh-rate:
//!     `page_turns % refresh_rate == 0` picks the full update
//!     (`docs/reader-survey/public-sources.md`).
//!
//! Six was between them and was round 3's choice rather than a measurement.
//! **Reader round 8 makes it stock's own row.** `Refresh the screen every:` is
//! the first control on Reading settings page 2 and it offers 1 to 10 pages or
//! Chapter (IMG_2510), and the survey unit is on 5 pages (`fb-120625`). Round
//! 3's own six is gone, and what replaced it is `settings::Refresh::default()`,
//! which is that five.
//!
//! # And Dark Mode takes the smaller of the two
//!
//! A dark page is mostly ink and a partial update over mostly ink is where
//! this panel's ghosting is worst. `libra2-reader/src/dark.rs` carries the number and
//! the argument; what this file does with it is take the smaller of the
//! reader's own setting and `dark::DARK_FLASH_EVERY`, so a reader who asked
//! for 10 pages and turned Dark Mode on gets 2 and a reader who asked for 1
//! keeps 1.
//!
//! # Why this file imports one neighbour
//!
//! `libra2-ui/src/settings.rs` for `Refresh` and `libra2-reader/src/dark.rs` for the one
//! constant, both of which are already in the pure set, so the tests below
//! still run in the crate's ordinary `cargo test` with no feature and no
//! duplication. `libra2-reader/src/app.rs` turns the answer into a
//! `refresh::Reason` at the one call site.

use crate::dark::DARK_FLASH_EVERY;
use crate::settings::Refresh;

/// Both sides matter: a text page must clear the photograph it replaces.
/// Apply this only when the reading page changes, not for clock/control updates.
pub fn image_transition(previous_has_images: bool, next_has_images: bool) -> bool {
    previous_has_images || next_has_images
}

/// Does the turn that has just been counted flash?
///
/// `turns` is how many turns have happened since the book opened, counting
/// from one. `every` is the reader's own `Refresh the screen every:` setting.
///
/// The first frame is not a turn and never reaches here: it is
/// `refresh::Reason::FirstFrame`, which is a GC16 full update in its own
/// right, because the glass is holding the launcher's page when a book opens.
///
/// `chapter_changed` is true when the turn that has just happened moved the
/// reader into a different entry of the table of contents, which is the whole
/// of what `Chapter` means: stock's own row offers it beside the page counts,
/// and a chapter is the only other boundary a book has.
///
/// A count of pages still counts PARTIAL turns, so the sequence is the same
/// one round 3 shipped with a different modulus.
pub fn flashes_at(turns: u32, every: Refresh, dark: bool, chapter_changed: bool) -> bool {
    match every {
        Refresh::Chapter => {
            // In Dark Mode a chapter is not enough on its own: the cap below
            // still applies, so a long chapter still gets its clean.
            chapter_changed || (dark && flashes_every(turns, DARK_FLASH_EVERY))
        }
        Refresh::Pages(n) => {
            let n = if dark { n.min(DARK_FLASH_EVERY) } else { n };
            flashes_every(turns, n)
        }
    }
}

/// `turns` counted from one, flashing every `every`.
///
/// A zero `every` would divide by zero and cannot come out of
/// `settings::Refresh`, which parses 1 to 10; it is answered rather than
/// panicked on because this binary aborts on panic.
fn flashes_every(turns: u32, every: u32) -> bool {
    let every = every.max(1);
    turns != 0 && turns % every == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_pages_clear_on_entry_exit_and_between_photographs() {
        assert!(image_transition(false, true));
        assert!(image_transition(true, false));
        assert!(image_transition(true, true));
        assert!(!image_transition(false, false));
        // Images also clean in a long chapter between periodic refreshes.
        assert!(!flashes_at(1, Refresh::Chapter, false, false));
        assert!(image_transition(false, true)
            || flashes_at(1, Refresh::Chapter, false, false));
    }

    #[test]
    fn the_frame_before_the_first_turn_is_not_a_turn() {
        // Zero is "nothing has been turned yet", and the first frame is the
        // FirstFrame reason rather than this. If this said true the reader
        // would flash twice on open.
        assert!(!flashes_at(0, Refresh::default(), false, false));
        assert!(!flashes_at(0, Refresh::Pages(1), true, true));
    }

    /// Stock's own row, arm by arm.
    #[test]
    fn the_refresh_row_is_the_modulus_and_dark_mode_caps_it() {
        // 1 page is a flash on every turn, which is what the photographs of
        // 2026-08-29 caught the unit set to.
        for t in 1..=6 {
            assert!(flashes_at(t, Refresh::Pages(1), false, false), "turn {t}");
        }
        // 5 pages is what fb-120625 has, and it is the fifth and the tenth.
        let flashed: Vec<u32> =
            (1..=12).filter(|t| flashes_at(*t, Refresh::Pages(5), false, false)).collect();
        assert_eq!(flashed, vec![5, 10]);
        // 10 pages is the far end of stock's own menu.
        let flashed: Vec<u32> =
            (1..=25).filter(|t| flashes_at(*t, Refresh::Pages(10), false, false)).collect();
        assert_eq!(flashed, vec![10, 20]);
        // And nothing flashes on turn zero, which is the frame the book opens
        // to and is a FirstFrame in its own right.
        for r in Refresh::all() {
            assert!(!flashes_at(0, r, false, false), "{r:?} flashed before a turn");
            assert!(!flashes_at(0, r, true, false));
        }
    }

    #[test]
    fn chapter_flashes_where_the_chapter_changes_and_not_on_a_count() {
        assert!(flashes_at(3, Refresh::Chapter, false, true));
        assert!(!flashes_at(3, Refresh::Chapter, false, false));
        // Fifty turns inside one long chapter still cost no flash, which is
        // the setting's whole point and its whole cost.
        assert!(!(1..=50).any(|t| flashes_at(t, Refresh::Chapter, false, false)));
    }

    #[test]
    fn dark_mode_takes_the_smaller_of_the_two() {
        // A reader who asked for ten pages gets two.
        let flashed: Vec<u32> =
            (1..=8).filter(|t| flashes_at(*t, Refresh::Pages(10), true, false)).collect();
        assert_eq!(flashed, vec![2, 4, 6, 8]);
        // A reader who asked for one keeps one: the cap is a ceiling on the
        // interval and not a replacement for it.
        assert!((1..=8).all(|t| flashes_at(t, Refresh::Pages(1), true, false)));
        // And Chapter in Dark Mode still gets its clean inside a long chapter.
        let flashed: Vec<u32> =
            (1..=8).filter(|t| flashes_at(*t, Refresh::Chapter, true, false)).collect();
        assert_eq!(flashed, vec![2, 4, 6, 8]);
        assert!(flashes_at(1, Refresh::Chapter, true, true), "and the boundary still counts");
    }

    #[test]
    fn the_probes_twelve_turns_carry_exactly_two_flashes() {
        // tools/page-turn-probe.sh injects twelve turns, six forward and six
        // back, and the stage table it produces is read against this: two of
        // the twelve rows are full updates and the other ten are partials.
        // A change to the shipping cadence that nobody told the probe about
        // shows up here rather than as an unexplained row in a report.
        //
        // It was two at round 3's six and it is two at the survey unit's own
        // five, which is what the file now ships.
        assert_eq!(
            (1..=12).filter(|t| flashes_at(*t, Refresh::default(), false, false)).count(),
            2
        );
    }
}

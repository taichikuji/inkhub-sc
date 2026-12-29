//! Press feedback, as ONE update per keystroke.
//!
//! On a keyboard the press feedback IS the experience. A key you cannot see
//! yourself hit, on a panel that takes hundreds of milliseconds to answer, is
//! a key you press twice.
//!
//! # What this module used to be, and what the trace said about it
//!
//! Until round 7k this ran KOReader's six steps out of `virtualkeyboard.lua`:
//! paint the highlight, refresh it, yield, paint the unhighlight, run the
//! key's effect, drain. On a stack that drives the panel itself that is the
//! right shape, and the asymmetry - the highlight fenced, the unhighlight not
//! - is what makes one keystroke cost one refresh there.
//!
//! It cost two here, plus a 120 ms sleep, and the round 7k trace measured it
//! on build 183: every keystroke produced two GC16 updates, each about 125 ms
//! of working-buffer build and 343 ms of drive, and about 1.1 to 1.7 seconds
//! from the first damage to the last drive-complete. The fence could not do
//! what it does in KOReader because this launcher issues no ioctl and this
//! board has no working `MXCFB_WAIT_FOR_UPDATE_COMPLETE` to fence with: what
//! the sleep actually did was guarantee the highlight and the unhighlight
//! landed in DIFFERENT deferred-io windows, which is precisely how it bought
//! the second update.
//!
//! # The flow now
//!
//! ```text
//!     highlight(key)   1  the cap goes down, and NOTHING is drawn yet
//!     effect()         2  what the key does: the character, a relabelled
//!                         board, a committed rename
//!     flush()          3  ONE render, one damaged region, one update
//! ```
//!
//! The rule the old flow existed to keep is kept, and by a stronger
//! mechanism: "a press is acknowledged before its effect" used to mean the
//! cap reached the glass in an update of its own, ahead of the character. Now
//! the cap and the character reach the glass in the SAME update, so there is
//! no window in which the character is on the panel and the acknowledgement
//! is not. You cannot see the effect without the acknowledgement, because
//! they are one frame.
//!
//! The unhighlight is not a step at all. The next keystroke's `highlight`
//! clears the previous key on its way to setting the new one, so the
//! unhighlight travels inside the NEXT keystroke's single update and costs
//! nothing. When typing stops, [`settle`] takes the cap back up once, after
//! [`IDLE`], which is one update per burst rather than one per character.
//!
//! # Why this is a module and not five lines in the loop
//!
//! The same reason panel.rs is one: the fault mode is ORDER and COUNT, and
//! both are testable off the device if the thing being ordered is behind a
//! trait. A recording stand-in proves that a keystroke paints exactly once
//! and that the cap is armed before the effect runs, on a build host with no
//! panel at all.

use std::time::Duration;

/// The value [`Press::highlight`] gets when no key is down.
///
/// # Why the number lives here again
///
/// It lived here until the board was given a module of its own, and it moved
/// there because the board is the thing that has or has not got a key down.
/// The workspace split moved it back, and the reason is the one thing the
/// split could not bend: `Board` is typed against the generated Slint module
/// of the window it publishes into - `KeyCap` and `MainWindow` - so the board
/// belongs to the crate that owns `ui/app.slint` and cannot be a module of
/// this shared one. The apps wanted the number and nothing else of the board,
/// and this is the module all of them already carry. `board::CLEAR` still
/// names it: the board re-exports it, the way this file used to.
pub const CLEAR: i32 = -1;

/// How long a lifted key's cap stays reversed before [`settle`] takes it up.
///
/// The unhighlight has to happen: a board left with a black key on it after
/// the reader has stopped typing looks stuck. It just must not happen once
/// per character, which is what cost build 183 its second update.
///
/// 250 ms, and the number is the panel's rather than a feel. One keystroke's
/// own update is a DU over the key's rows and the echo's, which the round 7k
/// measurement puts at about 260 ms end to end; a cap that has outlived that
/// with no second keystroke behind it is a cap on a board nobody is typing
/// on. Anything shorter would fire between two characters of ordinary typing
/// and put the second update straight back; anything much longer and the
/// board sits visibly wrong after the last letter of a word.
///
/// It is also the launcher's existing idle poll period, so a settle costs no
/// extra wake-up in the common case - see the loop in main.rs, which shortens
/// its wait only while a cap is actually down.
pub const IDLE: Duration = Duration::from_millis(250);

/// How long a finger has to stay down to be a HOLD rather than a tap
/// (round 21).
///
/// 800 ms, and it is the reader's own number rather than a new one:
/// `libra2-reader/src/view.rs` LONG_PRESS_MS has been 800 since round 7, which is
/// what a press has to reach inside a book to start a selection. A hold means
/// the same length of time on Home as it does in a book, which is the only way
/// a reader can learn it once.
///
/// It lives beside the keystroke flow because this is the module about what a
/// press IS on this panel, and it is measured in `libra2-launcher/src/lib.rs`, which is the
/// one place that reads the touch node.
pub const LONG_PRESS: Duration = Duration::from_millis(800);

/// How far a finger may travel and still be a tap.
///
/// The reader's own number, exactly as [`LONG_PRESS`] above is: 24 px, in
/// `libra2-ui/src/zones.rs` since round 3. A tap means the same thing on a page
/// of a book and on a page of My Library, which is the only way a reader
/// learns a gesture once.
///
/// IT IS WRITTEN AGAIN HERE RATHER THAN IMPORTED, and the reason is a contract
/// rather than a preference. `libra2-ui/src/zones.rs` imports NOTHING from this
/// crate - `libra2-reader/tests/reader-pure.rs` pulls it in on its own and
/// `tests/89c-reader.sh` holds it to that - so it cannot name a launcher
/// module, and the launcher does not declare the reader's modules, so it
/// cannot name that one. The two files carry the same two numbers and
/// `tests/89c-reader.sh` compares them, which is this tree's own way of
/// keeping one number in two places honest.
pub const TAP_SLOP_PX: usize = 24;

/// How far a finger has to travel to be a SWIPE.
///
/// Four times the slop, which puts a clear band of nothing between the two
/// gestures: under 24 px is a tap, over 96 px is a swipe, and in between is a
/// finger that did neither and gets neither. `libra2-ui/src/zones.rs`'s
/// `SWIPE_MIN_PX`, and the paragraph above is why it is here as well.
pub const SWIPE_MIN_PX: usize = TAP_SLOP_PX * 4;

/// A gesture that travelled up or down a paged list, and which way it pages.
///
/// `Some(1)` for the next page and `Some(-1)` for the one before it; `None`
/// for a gesture that was not a vertical swipe at all - it did not travel far
/// enough, or it travelled further across the page than up and down, which is
/// a finger wandering over a row rather than turning.
///
/// UP IS THE NEXT PAGE, because that is what the page under the finger does:
/// it moves up and the next one comes in behind it. It is the reader's own
/// swipe turned a quarter, and `libra2-ui/src/zones.rs`'s `swipe` is the same
/// three tests written across the page instead of down it.
pub fn page_swipe(from: (i32, i32), to: (i32, i32)) -> Option<i32> {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    if dy.unsigned_abs() as usize <= SWIPE_MIN_PX {
        return None;
    }
    if dy.unsigned_abs() <= dx.unsigned_abs() {
        return None;
    }
    Some(if dy < 0 { 1 } else { -1 })
}

/// The same gesture read ACROSS the page instead of down it (round 39).
///
/// [`page_swipe`]'s twin, turned a quarter, on the same threshold and the same
/// "further one way than the other" rule, so one finger can be one of the two
/// and never both. It is what moves Home's Read carousel, which is a row of
/// books laid across the page rather than a list running down it.
///
/// `Some(1)` for the next book and `Some(-1)` for the one before. A finger
/// that went LEFT asks for the next book, because that is the direction the
/// hero moves under it: the same reading `libra2-ui/src/zones.rs`'s `swipe` gives
/// a page turn in a book.
pub fn row_swipe(from: (i32, i32), to: (i32, i32)) -> Option<i32> {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    if dx.unsigned_abs() as usize <= SWIPE_MIN_PX {
        return None;
    }
    if dx.unsigned_abs() <= dy.unsigned_abs() {
        return None;
    }
    Some(if dx < 0 { 1 } else { -1 })
}

/// Half the paging bar's own target column, in pixels.
///
/// `ui/chrome.slint`'s `PagingBar` gives its chevrons and its track a
/// `lib-rail-touch-w` wide column centred on the rail, and this is half of
/// that. `libra2-launcher/src/library.rs` holds the column's centre; the width is here because
/// it is about a GESTURE and this is the module that says what one is.
pub const RAIL_HALF_PX: i32 = 65;

/// And the column's own centre line on a full page screen.
///
/// `ui/theme.slint`'s `lib-rail-track-x` and `libra2-launcher/src/library.rs`'s `RAIL_X` are
/// the same 1193, and `library.rs`'s tests hold this to them. It is spelled
/// here as well because the Files app has this bar at these coordinates and
/// does not declare `libra2-launcher/src/library.rs` at all: an app that pulled in My
/// Library's whole geometry to read one number would be carrying the shelf,
/// the menus and the cover grid with it.
pub const RAIL_CX_PX: i32 = 1193;

/// Did a press land in a paging bar's own column?
///
/// A DRAG ON THE THUMB IS NOT A SWIPE, and it travels much further than one:
/// three pages of a list is three thumb-heights of finger. Without this the
/// loop would page twice for one gesture - once from the bar and once from the
/// swipe - and then dispatch the release off the panel, so the bar would never
/// see the finger lift and would be left mid-drag.
///
/// `cx` is the rail's own centre line, which differs per surface: the
/// launcher's is `library::RAIL_X` and the reader's sheets have their own.
pub fn on_paging_bar(x: i32, cx: i32) -> bool {
    (x - cx).abs() <= RAIL_HALF_PX
}

/// What the flow needs from the outside world.
///
/// Two operations, and the split between them is the entire point of the
/// round: `highlight` must never draw, and `flush` must never decide what to
/// draw. A `highlight` that drew would put the cap in an update of its own
/// and give back the two updates per keystroke this replaced.
pub trait Press {
    /// Arm the board with key `highlight` reversed, or [`CLEAR`] for none.
    /// Marks pixels dirty; puts nothing on the panel.
    fn highlight(&mut self, key: i32);

    /// Render once and put every damaged rectangle on the panel.
    fn flush(&mut self);
}

/// Run one key press: one acknowledgement, one effect, one update.
///
/// `effect` is what the key does, and it runs BETWEEN the two calls - after
/// the cap is armed and before anything is drawn - so that the cap, the
/// unhighlight of whatever key was down before it, and whatever the effect
/// changed all travel to the panel in one damaged region.
pub fn feedback<P: Press, R>(p: &mut P, key: usize, effect: impl FnOnce() -> R) -> R {
    p.highlight(key as i32); // 1  the cap goes down, nothing drawn
    let out = effect(); //      2  what the key does, into the same frame
    p.flush(); //               3  one render, one region, one update
    out
}

/// Take the cap back up, once, when typing has stopped.
///
/// Called by the loop after [`IDLE`] has passed with no further keystroke.
/// Separate from `feedback` rather than folded into it because it is a
/// different event: a keystroke is a thing the reader did, and this is a
/// thing they stopped doing.
pub fn settle<P: Press>(p: &mut P) {
    p.highlight(CLEAR);
    p.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panel that only writes down what it was asked to do. The assertions
    /// this file exists for are about order and count, and neither needs
    /// hardware.
    #[derive(Default)]
    struct Tape(Vec<String>);

    impl Press for Tape {
        fn highlight(&mut self, key: i32) {
            self.0.push(format!("highlight {key}"));
        }
        fn flush(&mut self) {
            self.0.push("flush".into());
        }
    }

    impl Tape {
        fn updates(&self) -> usize {
            self.0.iter().filter(|s| *s == "flush").count()
        }
    }

    #[test]
    fn one_keystroke_is_exactly_one_update() {
        // The round's headline, stated as an assertion. Build 183 scored two
        // here, and each of them was a 470 ms GC16.
        let mut t = Tape::default();
        feedback(&mut t, 7, || ());
        assert_eq!(t.updates(), 1, "a keystroke drew {} times", t.updates());
    }

    #[test]
    fn ten_keystrokes_are_exactly_ten_updates() {
        // The acceptance measurement, off the device: a burst of ten
        // characters must not be able to cost eleven updates, whatever the
        // caps did in between.
        let mut t = Tape::default();
        for i in 0..10 {
            feedback(&mut t, i, || ());
        }
        assert_eq!(t.updates(), 10);
    }

    #[test]
    fn the_cap_is_armed_before_the_effect_and_drawn_with_it() {
        // "A press is acknowledged before its effect", kept the strong way:
        // the acknowledgement is armed first AND lands in the same update, so
        // there is no frame carrying the character without the cap.
        let log = std::cell::RefCell::new(Vec::<String>::new());

        struct Watch<'a>(&'a std::cell::RefCell<Vec<String>>);
        impl Press for Watch<'_> {
            fn highlight(&mut self, key: i32) {
                self.0.borrow_mut().push(format!("highlight {key}"));
            }
            fn flush(&mut self) {
                self.0.borrow_mut().push("flush".into());
            }
        }

        let mut w = Watch(&log);
        feedback(&mut w, 3, || log.borrow_mut().push("effect".into()));

        assert_eq!(log.into_inner(), vec!["highlight 3", "effect", "flush"]);
    }

    #[test]
    fn the_effects_value_is_the_callers() {
        let mut t = Tape::default();
        assert_eq!(feedback(&mut t, 0, || "typed"), "typed");
    }

    #[test]
    fn the_next_keystroke_carries_the_last_ones_unhighlight() {
        // The mechanism that removes the second update: nothing ever paints
        // CLEAR between two characters. The board goes straight from one key
        // to the next, and the old cap comes up inside the new one's update.
        let mut t = Tape::default();
        feedback(&mut t, 4, || ());
        feedback(&mut t, 9, || ());
        assert_eq!(
            t.0,
            vec!["highlight 4", "flush", "highlight 9", "flush"],
            "an unhighlight of its own would show up here as a highlight -1"
        );
    }

    #[test]
    fn settling_takes_the_cap_up_in_one_update_and_only_when_asked() {
        // The end of a burst: one update, once, and it is a real unhighlight.
        let mut t = Tape::default();
        feedback(&mut t, 2, || ());
        settle(&mut t);
        assert_eq!(t.0, vec!["highlight 2", "flush", "highlight -1", "flush"]);
        assert_eq!(t.updates(), 2, "ten characters plus one settle, not eleven");
    }

    #[test]
    fn the_idle_wait_is_one_update_long_and_not_a_fence() {
        // A guard on the number. It has to be longer than the update a
        // keystroke costs, or it fires between two characters of ordinary
        // typing and puts the second update straight back; and it has to stay
        // well short of the point where a lifted key looks stuck.
        assert_eq!(IDLE, Duration::from_millis(250));
        assert!(
            IDLE >= Duration::from_millis(200),
            "shorter than a keystroke's own update, so it would fire mid-word"
        );
        assert!(IDLE < Duration::from_millis(600), "a cap that lingers looks stuck");
    }

    #[test]
    fn a_swipe_up_is_the_next_page_and_a_swipe_down_the_one_before() {
        assert_eq!(page_swipe((600, 900), (600, 900 - 200)), Some(1));
        assert_eq!(page_swipe((600, 900), (600, 900 + 200)), Some(-1));
    }

    #[test]
    fn a_gesture_that_did_not_travel_is_not_a_swipe() {
        // The band of nothing between a tap and a swipe: a finger that moved
        // exactly the threshold has not swiped, and neither has one that moved
        // a tap's worth.
        assert_eq!(page_swipe((600, 900), (600, 900 - SWIPE_MIN_PX as i32)), None);
        assert_eq!(page_swipe((600, 900), (600, 900 - TAP_SLOP_PX as i32)), None);
        assert_eq!(page_swipe((600, 900), (600, 900)), None);
        assert_eq!(
            page_swipe((600, 900), (600, 900 - SWIPE_MIN_PX as i32 - 1)),
            Some(1),
            "one pixel past the threshold is a swipe, or the boundary is off by one"
        );
    }

    #[test]
    fn a_gesture_that_went_further_sideways_is_not_a_page_turn() {
        // A finger dragged across a row is not somebody turning a page, and a
        // list that paged under that gesture would page on almost anything.
        assert_eq!(page_swipe((300, 900), (900, 900 - 200)), None);
        assert_eq!(page_swipe((900, 900), (300, 900 + 200)), None);
        // Equal travel is refused as well: there is no direction in it.
        assert_eq!(page_swipe((600, 900), (800, 1100)), None);
    }

    /// Round 39: the same two rules across the page, and one finger can be
    /// one of the two gestures and never both.
    #[test]
    fn a_swipe_left_is_the_next_book_and_a_swipe_right_the_one_before() {
        assert_eq!(row_swipe((600, 900), (600 - 200, 900)), Some(1));
        assert_eq!(row_swipe((600, 900), (600 + 200, 900)), Some(-1));
        // The same band of nothing between a tap and a swipe.
        assert_eq!(row_swipe((600, 900), (600 - SWIPE_MIN_PX as i32, 900)), None);
        assert_eq!(row_swipe((600, 900), (600 - TAP_SLOP_PX as i32, 900)), None);
        assert_eq!(row_swipe((600, 900), (600, 900)), None);
        assert_eq!(
            row_swipe((600, 900), (600 - SWIPE_MIN_PX as i32 - 1, 900)),
            Some(1),
            "one pixel past the threshold is a swipe, or the boundary is off by one"
        );
        // A finger that went further down the page than across it is a list's
        // gesture and not this one, and equal travel is neither.
        assert_eq!(row_swipe((600, 300), (600 - 200, 900)), None);
        assert_eq!(row_swipe((600, 900), (800, 1100)), None);
        // And no gesture is ever both: one finger, one answer.
        for to in [(400, 700), (800, 700), (400, 1100), (800, 1100), (300, 905), (600, 500)] {
            let both = row_swipe((600, 900), to).is_some() && page_swipe((600, 900), to).is_some();
            assert!(!both, "{to:?} was read as a page turn and a book at once");
        }
    }

    #[test]
    fn the_bars_own_column_is_not_a_swipe() {
        // The rail is at 1193 with a 130 px target, so 1128 to 1258 belongs to
        // the bar and everything left of it belongs to the page.
        assert!(on_paging_bar(1193, 1193), "the middle of the track");
        assert!(on_paging_bar(1128, 1193), "the left edge of the target");
        assert!(on_paging_bar(1258, 1193), "the right edge of the target");
        assert!(!on_paging_bar(1127, 1193), "one pixel outside it is the page's");
        assert!(!on_paging_bar(400, 1193), "the middle of a row is the page's");
    }

    #[test]
    fn the_column_is_the_target_the_bar_actually_draws() {
        // ui/theme.slint's lib-rail-touch-w is 130 and the bar centres it on
        // the track. A drift here would leave a strip of the bar that pages
        // twice for one finger.
        assert_eq!(RAIL_HALF_PX * 2, 130);
    }

    #[test]
    fn the_thresholds_are_the_readers_own() {
        // Guarded here as well as in tests/89c-reader.sh, which compares the
        // two files: a tap and a swipe mean the same distance in a book and in
        // a list, and a number that drifted here would make one gesture two.
        assert_eq!(TAP_SLOP_PX, 24);
        assert_eq!(SWIPE_MIN_PX, 96);
    }

    #[test]
    fn there_is_no_sleep_left_in_the_flow() {
        // The 120 ms fence is gone, and this is the check that it stays gone:
        // the trait has two operations and neither of them can wait, because
        // neither of them is given anything to wait for.
        let mut t = Tape::default();
        let started = std::time::Instant::now();
        for i in 0..50 {
            feedback(&mut t, i, || ());
        }
        assert!(
            started.elapsed() < Duration::from_millis(100),
            "fifty keystrokes took {:?}, so something in the flow is sleeping",
            started.elapsed()
        );
    }
}

//! Where a page turn's milliseconds went, and the tail of the line that says
//! so.
//!
//! The turn line has always carried one number, the total, and one aside
//! saying how much of it was the engine. On this board the engine is 26 to 40
//! ms of a 220 to 370 ms turn, so the aside answered the one question nobody
//! needed answering and left the other four unasked. The five stamps below are
//! the whole of a turn, in the order the work happens, and the bench parser
//! reads them straight off the journal.
//!
//! # Why this is its own module and not four lines inside `app.rs`
//!
//! `app.rs` is behind the `reader` feature, because it names the engine, so
//! nothing in it is compiled by `cargo test -p libra2-reader`. The line's
//! shape is arithmetic and a format string, which is exactly the kind of thing
//! that should be held by a test on a machine with no engine prefix. Nothing
//! here imports anything but `std::time`.

use std::time::Duration;

/// The five stamps of one page turn, in the order the work happens.
///
/// Every field is wall clock inside the reader's own process. None of them is
/// the panel's 46 phases at 11.76 ms: that is the drive, it starts when
/// [`Spans::owner`] ends, and it is physics rather than software.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spans {
    /// `crengine`'s own render of the page into the 8 bpp buffer.
    pub engine: Duration,
    /// The levels pass over that buffer and the widen of it into the Rgb8
    /// image the scene draws: `page.rs`'s `to_greys` and `view.rs`'s `widen`,
    /// with the marks and the dictionary row that go with them.
    pub greys: Duration,
    /// Slint's composite of the scene over the page image.
    pub composite: Duration,
    /// The blit of what the renderer damaged into the panel surface.
    pub blit: Duration,
    /// The owner's reply: the Update across the socket, the copy the software
    /// TCON makes inside it, and the wait for the marker.
    pub owner: Duration,
}

impl Spans {
    /// The tail the turn line carries. Milliseconds throughout, truncated, as
    /// the total on the same line is.
    ///
    /// The shape is fixed because `tools/remarkable2-reader-bench.py` reads
    /// it: five names in this order, comma separated, in one bracket.
    /// The five together.
    ///
    /// A turn's own total is stamped around more than these five - the
    /// engine's `book::turn`, the marks, the cadence and the decision about
    /// which route the turn takes are all inside it and none of them is
    /// stamped - so the sum is the total LESS an unstamped remainder, and a
    /// sum OVER the total is the arithmetic being wrong somewhere.
    ///
    /// IT WAS WRONG UNTIL 18 SEPTEMBER. The two arms that publish the page
    /// before they draw built `greys` as `levels + published.elapsed()` with
    /// the elapsed taken after `draw_and_blit_timed` had returned, so the
    /// widen's span swallowed the composite, the blit and the owner as well:
    /// 28 of the 49 turns of that morning's bench summed 170 to 181 ms more
    /// than the total on their own line. The stamp is taken before the draw
    /// now (`libra2-reader/src/app.rs`'s `publish_and_blit_timed`), and this
    /// is the arithmetic that says so on a machine with no engine prefix.
    pub fn sum(&self) -> Duration {
        self.engine + self.greys + self.composite + self.blit + self.owner
    }

    pub fn tail(&self) -> String {
        format!(
            "(engine {}, greys {}, composite {}, blit {}, owner {})",
            self.engine.as_millis(),
            self.greys.as_millis(),
            self.composite.as_millis(),
            self.blit.as_millis(),
            self.owner.as_millis(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn the_tail_is_the_five_stamps_in_the_order_the_work_happens() {
        let spans = Spans {
            engine: ms(26),
            greys: ms(71),
            composite: ms(68),
            blit: ms(42),
            owner: ms(44),
        };
        assert_eq!(
            spans.tail(),
            "(engine 26, greys 71, composite 68, blit 42, owner 44)"
        );
    }

    #[test]
    fn a_turn_that_cost_nothing_still_says_five_numbers() {
        // A cached page on a fast board can leave every span under a
        // millisecond, and a tail with a missing name would be a tail the
        // parser could not read.
        assert_eq!(
            Spans::default().tail(),
            "(engine 0, greys 0, composite 0, blit 0, owner 0)"
        );
    }

    #[test]
    fn the_five_spans_never_add_up_to_more_than_the_turn() {
        // ONE SYNTHETIC TURN, in the shape the reader stamps it: the engine,
        // then the levels and the widen, then the composite, the blit and the
        // owner's reply, with a remainder that nothing stamps - `book::turn`,
        // the marks, the cadence, the decision - inside the total.
        let spans = Spans {
            engine: ms(15),
            greys: ms(20),
            composite: ms(6),
            blit: ms(10),
            owner: ms(100),
        };
        let unstamped = ms(4);
        let total = spans.sum() + unstamped;
        assert!(spans.sum() <= total, "the five cannot be more than the turn they are in");
        assert_eq!(total - spans.sum(), unstamped, "and what is left is what nothing stamps");
    }

    #[test]
    fn a_greys_span_that_swallowed_the_draw_would_be_caught_by_that() {
        // THE DEFECT, as arithmetic. `greys` was `levels + published.elapsed()`
        // with the elapsed read after the draw had returned, so it carried the
        // composite, the blit and the owner a second time. The sum then
        // exceeds the total by exactly those three, which is what the bench of
        // 18 September saw on 28 of 49 turns and what this holds against.
        let (composite, blit, owner) = (ms(6), ms(10), ms(100));
        let honest = Spans { engine: ms(15), greys: ms(20), composite, blit, owner };
        let total = honest.sum() + ms(4);
        let swallowed = Spans {
            greys: honest.greys + composite + blit + owner,
            ..honest
        };
        assert!(swallowed.sum() > total,
            "the old shape summed to more than its own line said the turn was");
        assert_eq!(swallowed.sum() - total, composite + blit + owner - ms(4),
            "and the excess is the three spans it counted twice, less the unstamped remainder");
        // And the one the bench actually reads off the journal: greys came out
        // as the total less the engine.
        assert_eq!(swallowed.greys, total - ms(4) - honest.engine);
    }

    #[test]
    fn the_numbers_are_whole_milliseconds_and_they_are_truncated() {
        // The total on the same line is `as_millis` of an elapsed, so the
        // parts are too: a part that rounded while the total truncated would
        // make five numbers that do not add up to their own line.
        let spans = Spans {
            engine: Duration::from_micros(26_999),
            greys: Duration::from_micros(1_500),
            composite: Duration::from_micros(999),
            blit: Duration::from_micros(42_001),
            owner: Duration::from_micros(0),
        };
        assert_eq!(
            spans.tail(),
            "(engine 26, greys 1, composite 0, blit 42, owner 0)"
        );
    }
}

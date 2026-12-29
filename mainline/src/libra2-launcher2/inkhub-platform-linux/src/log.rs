//! One stamp on the front of every line this system writes.
//!
//! # The fault this exists for
//!
//! Round 37's brief opens with a measurement nobody could take: "the way out
//! of a book takes five seconds". Five seconds was a reader's word, and the
//! log of the device it happened on could not say whether it was five or two,
//! because not one line in it carried a time. What the log DID carry was the
//! order - the reader wrote a cover, then a thumbnail, then two records, then
//! the session, then the settings, and only then handed the panel back - and
//! the order was enough to find the fault. It was not enough to say what
//! fixing it bought.
//!
//! # What the stamp is
//!
//! `CLOCK_MONOTONIC`, printed as seconds and milliseconds in dmesg's own
//! shape:
//!
//! ```text
//!     [   184.216] libra2-reader: parking (back): the page, then the panel.
//!     [   184.219] libra2-reader: the panel is free (...) and the launcher was told
//!     [   184.263] libra2-launcher2: back from Reader, to library
//! ```
//!
//! **Since boot and not since the process started**, and that is the whole of
//! why it is this clock. The number this round exists to take is measured
//! ACROSS two processes: the reader's last line before it lets the panel go
//! and the launcher's first line after it takes it back. Two per-process
//! clocks could not be subtracted from each other; one machine clock can.
//!
//! It is also the clock the kernel's own lines carry, so a line here and a
//! line of `epdc-trace` can be read against each other with no arithmetic at
//! all - which is what `tools/page-turn-probe.sh` has been doing by hand since
//! reader round 3.
//!
//! **Not the wall clock.** This device wakes with an RTC that can read 1970
//! (`clock::bar_text` refuses to name a time on one), the launcher is running
//! long before anything has set the time, and a log whose stamps went
//! backwards halfway down would be worse than a log with none.
//!
//! # The stamp goes in FRONT of the program's name
//!
//! `[   184.216] libra2-reader: ...` and not `libra2-reader: [   184.216] ...`,
//! for one reason: every line in this project is found by grepping the log for
//! `libra2-reader: something`, and a stamp in the middle would have broken
//! every one of those greps at once - in the shell tests, in the tools, and in
//! the hands of whoever is reading the log on the day something goes wrong.
//!
//! # Why it is a macro and not a wrapper round eprintln
//!
//! The name of the program stays in the format string, exactly where it has
//! always been. `say!("libra2-reader: ...")` is `eprintln!` with the stamp put
//! in front, and nothing else: four programs write into this log under four
//! names, and several modules are shared between them, so a macro that decided
//! the name itself would have to be told which binary it was in.

/// The stamp, ready to go in front of a line.
///
/// A `String` and not a formatter: it is one allocation per line written, and
/// the lines this system writes are counted in hundreds over a session rather
/// than in thousands a second. Nothing in the draw loop calls it.
pub fn line() -> String {
    let (secs, millis) = monotonic();
    format!("[{secs:>6}.{millis:03}]")
}

/// `CLOCK_MONOTONIC`, as whole seconds and the milliseconds after them.
///
/// A clock that cannot be read gives zeroes rather than a panic: a log line is
/// not worth taking a reader's book away for, and a run of `[     0.000]` says
/// what happened as clearly as any error would.
pub fn monotonic() -> (u64, u64) {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime with a clock this platform has and a timespec we
    // own. It cannot write anywhere else.
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) } != 0 {
        return (0, 0);
    }
    (ts.tv_sec.max(0) as u64, (ts.tv_nsec.max(0) as u64) / 1_000_000)
}

/// One line of the log, stamped.
///
/// The name of the program stays in the format string where it has always
/// been; this only puts the clock in front of it. See the head of this file.
/// It is brought into scope by `#[macro_use] mod log;` at the top of every
/// binary that writes into this log, which is what puts it in front of every
/// module declared after it.
#[macro_export]
macro_rules! say {
    ($($arg:tt)*) => {
        eprintln!("{} {}", $crate::log::line(), format_args!($($arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape, and the two things a person reading a log needs from it: it
    /// is fixed width for the first eleven days of an uptime, and it goes up.
    #[test]
    fn the_stamp_is_dmesgs_own_shape_and_never_goes_backwards() {
        let s = line();
        assert!(s.starts_with('['), "{s}");
        assert!(s.ends_with(']'), "{s}");
        assert_eq!(s.len(), 12, "{s} is not the width every other line is");
        let inner = &s[1..s.len() - 1];
        let (secs, millis) = inner.split_once('.').expect("seconds and milliseconds");
        assert_eq!(millis.len(), 3, "{s}");
        assert!(secs.trim().parse::<u64>().is_ok(), "{s}");
        assert!(millis.parse::<u64>().unwrap() < 1000, "{s}");

        // Monotonic, which is the whole reason it is this clock: two lines
        // from two processes are subtractable, and neither can go backwards
        // when something sets the wall clock.
        let (a_s, a_ms) = monotonic();
        let (b_s, b_ms) = monotonic();
        assert!(
            (b_s, b_ms) >= (a_s, a_ms),
            "the clock went backwards: {a_s}.{a_ms} then {b_s}.{b_ms}"
        );
    }

    /// The stamp goes in FRONT of the program's name, so every grep anybody
    /// has ever written against this log still finds its line.
    #[test]
    fn the_programs_name_is_still_where_every_grep_looks_for_it() {
        let out = format!("{} libra2-launcher2: home: 4 book(s) on the row", line());
        assert!(out.contains("libra2-launcher2: home: 4 book(s) on the row"));
        assert!(out.starts_with('['));
    }
}

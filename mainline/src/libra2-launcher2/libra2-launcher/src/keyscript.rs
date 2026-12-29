//! Typing on a unit that cannot be typed on.
//!
//! # Why this exists, and why it is behind a cargo feature
//!
//! Round 7k's acceptance is measured from the panel: one update per
//! keystroke, DU rather than GC16, and the time from the key to the glyph on
//! glass. Taking that measurement means typing a known burst at a known
//! moment with `update_trace=1` armed, twice, before and after.
//!
//! The obvious way to do that from a workstation is to synthesise touches on
//! an evdev node, which is what `uinput` is for. This kernel does not have
//! it: `CONFIG_INPUT_UINPUT is not set` on the dev unit's running 7.1.10, so
//! there is no `/dev/uinput`, no `/sys/class/misc/uinput`, and no way to put
//! a finger on the glass from a shell.
//!
//! So the injection point is the QUEUE the hit test fills, one step past the
//! decode: `pending_keys`, the same vector `on_key_tapped` pushes into, drained
//! by the same loop, through the same `press::feedback`, drawing through the
//! same blit. What is NOT exercised is input.rs's evdev decode and
//! keyboard.rs's hit test, and this module says so rather than letting a
//! reader of the numbers assume otherwise. Neither of those touches the panel,
//! which is what the round is about.
//!
//! It is a cargo feature, off by default, so the shipped binary does not carry
//! it at all: `cargo build --release --locked` is what mainline/build-
//! launcher2.sh runs and it does not name a feature. Nothing in the image
//! turns this on, and there is nothing to turn on in the image's binary.
//!
//! # What it prints, and why the clock matters
//!
//! One line per injected key, carrying `CLOCK_MONOTONIC` in nanoseconds. The
//! EPDC trace's `t=` is `ktime_get_ns()`, which is the same clock, so a key
//! line and a `drive-complete` line can be subtracted directly and the answer
//! is the real time from the keystroke to the glyph on glass - with no
//! stopwatch, no video frame counting, and no guess about where in the 50 ms
//! deferred-io window the write landed.

use std::time::Duration;

use crate::keyboard;

/// How long to leave the opened page alone before the first key.
///
/// Entering the Terminal page or raising the rename sheet repaints most of
/// the panel, and on this glass that is a full GC16: the trace puts the
/// damage at 1680x1264, the build at 138 ms and the drive at 343 ms, with the
/// deferred-io window and the render in front of them. Two and a half seconds
/// clears all of it with room to spare, so what the burst measures is
/// keystrokes and not the page they were typed on.
const WARMUP: Duration = Duration::from_millis(2500);

/// One scripted burst.
pub struct Script {
    keys: Vec<usize>,
    at: usize,
    every: Duration,
    next: Option<std::time::Instant>,
    open: Open,
}

/// Where the burst is to be typed. A keyboard needs a consumer, and this
/// harness has no finger to tap one open with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Open {
    /// Wherever the launcher already is. Nothing is typed unless something
    /// else has raised a board.
    Nothing,
    /// The Terminal page, which raises the board with the key strip.
    Terminal,
    /// My Library with the rename sheet up on a name, which is what the
    /// pencil on a row does.
    Rename,
}

/// Now, on the clock the kernel's trace stamps its lines with.
fn monotonic_ns() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime writes the timespec it is given and nothing else.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64
}

impl Script {
    /// Read the script out of the environment, or none if there is not one.
    ///
    /// `LIBRA2_KEY_SCRIPT` is the characters to type, in order.
    /// `LIBRA2_KEY_MS` is how long to leave between them, defaulting to a
    /// second and a half - long enough on build 183 that two keystrokes never
    /// overlapped, so a before and an after run are comparable.
    /// `LIBRA2_KEY_OPEN` is `terminal` or `rename`: which page to put the
    /// board on, since there is no finger to tap one open with. The terminal
    /// board is the one with the key strip, so the layout the script resolves
    /// its characters against follows from the same answer.
    pub fn from_env() -> Option<Self> {
        let text = std::env::var("LIBRA2_KEY_SCRIPT").ok()?;
        if text.is_empty() {
            return None;
        }
        let open = match std::env::var("LIBRA2_KEY_OPEN").as_deref() {
            Ok("terminal") => Open::Terminal,
            Ok("rename") => Open::Rename,
            _ => Open::Nothing,
        };
        let strip = open == Open::Terminal;
        let every = Duration::from_millis(
            std::env::var("LIBRA2_KEY_MS").ok().and_then(|s| s.parse().ok()).unwrap_or(1500),
        );
        let layout = keyboard::layout(strip);
        let mut keys = Vec::new();
        for ch in text.chars() {
            let want = ch.to_string();
            match layout
                .iter()
                .position(|d| d.kind == keyboard::Kind::Char && d.out[0] == want)
            {
                Some(i) => keys.push(i),
                // Loud, and fatal to the script rather than to the launcher:
                // a burst that silently dropped a character would be a
                // measurement of a different burst.
                None => {
                    say!(
                        "libra2-launcher2: keyscript: {ch:?} is not a character key on \
                         the {} board, so nothing will be typed",
                        if strip { "terminal" } else { "stock" }
                    );
                    return None;
                }
            }
        }
        say!(
            "libra2-launcher2: keyscript: {} key(s), one every {} ms, on the {} board. \
             THIS IS A MEASUREMENT BUILD.",
            keys.len(),
            every.as_millis(),
            if strip { "terminal" } else { "stock" }
        );
        Some(Script { keys, at: 0, every, next: None, open })
    }

    /// Which page the burst is to be typed on.
    pub fn open(&self) -> Open {
        self.open
    }

    /// Push the next key if it is due. Called once per pass of the loop.
    pub fn feed(&mut self, now: std::time::Instant, queue: &mut Vec<usize>) {
        if self.at >= self.keys.len() {
            return;
        }
        // The first key waits for the page to be ON THE GLASS, not just for
        // one interval. Entering the terminal repaints the whole panel, which
        // is a GC16 of about two seconds end to end, and a burst that started
        // inside it would have its first keystrokes coalesced into the page
        // and measured as part of it. WARMUP is that wait, and it is never
        // shorter than the interval.
        let due = *self.next.get_or_insert(now + self.every.max(WARMUP));
        if now < due {
            return;
        }
        let key = self.keys[self.at];
        self.at += 1;
        self.next = Some(now + self.every);
        say!(
            "libra2-launcher2: keyscript: key {} of {} (index {key}) at t={}",
            self.at,
            self.keys.len(),
            monotonic_ns()
        );
        queue.push(key);
    }

    /// How long the loop may sleep before the next key is due.
    pub fn wait_ms(&self, now: std::time::Instant) -> Option<i32> {
        if self.at >= self.keys.len() {
            return None;
        }
        let due = self.next?;
        Some(due.saturating_duration_since(now).as_millis().max(1) as i32)
    }
}

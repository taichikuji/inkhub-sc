//! The way back from a session that will not start, on a board with no
//! key to hold.
//!
//! The reMarkable 1 chooses stock by a page key held at boot: no
//! network, no shell, nothing to remember. The reMarkable 2 has one
//! button on the whole device and it is the power button, so the
//! override there is a count. `startup/select.sh` raises
//! `preferences/boot-count` every time it hands the tablet to InkHub,
//! and three starts in a row that never reach a session put stock back
//! by themselves.
//!
//! This module is the other half: the session clears the count once a
//! touch has been delivered to it. Anything that stops it before that (a
//! panel fault, a missing file, a crash loop) therefore spends the count,
//! and the tablet comes back on its own.
//!
//! A TOUCH RATHER THAN A FRAME, and the difference is the whole point. A
//! session that draws is not the same as a session that can be used: the
//! reMarkable 2's touch mirrors and pen map are admitted guesses, so the
//! first InkHub boot can put a correct Home screen on the glass whose
//! taps land somewhere else. Clearing on the first frame would spend
//! nothing and protect nothing, on a board with no key to hold and no way
//! back except the cable. One event from the node is the cheapest honest
//! proof that input reaches the session.

//! AND THE SECOND GUARD, ROUND 2. The counter above is spent by a start that
//! never reached a session, and it is cleared by one touch. That is the right
//! test for it and a cheap one for anything else: a session that takes one tap
//! and then dies clears the counter on every boot, which happened on 16
//! September 2026, the first evening there was a session to fail. The selector
//! raised the count to 1, Home drew, the operator tapped, the touch cleared the
//! counter, the first wake faulted on the resume borrow and the tablet was left
//! selecting InkHub again with nothing counted against it.
//!
//! So a session also leaves a mark that says it LIVED, and the selector judges
//! the PREVIOUS selection by it. The mark is the epoch second, written once,
//! when the session has been up past `settle`; nothing ever removes it, because
//! it is compared against the last selection rather than consumed. The clear
//! path still clears only `boot-count`.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where the count lives, beside the startup choice it guards.
pub fn file(root: &Path) -> PathBuf { root.join("preferences/boot-count") }

/// Where the mark lives, beside the count it stands against.
pub fn mark_file(root: &Path) -> PathBuf { root.join("preferences/session-up") }

/// How long a session has to run before it counts as one.
///
/// Two minutes, below any session a person would call a session, and
/// overridable in the shape select.sh's own four variables take
/// (`INKHUB_SESSION_SETTLE_SECONDS`): the session's environment is
/// inkhub.service's, a unit file the installer owns and backs up.
pub fn settle() -> Duration {
    Duration::from_secs(
        std::env::var("INKHUB_SESSION_SETTLE_SECONDS")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(120),
    )
}

/// What the selector has counted, or zero when it has counted nothing.
pub fn count(root: &Path) -> u32 {
    std::fs::read_to_string(file(root))
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
}

/// This session is up: the count goes away.
///
/// Called once, on the first touch event the session is handed, and
/// never before: a count cleared by a session nobody can tap is a count
/// that protects nothing.
pub fn mark_session_up(root: &Path) -> io::Result<()> {
    let path = file(root);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// This session lived: the epoch second, written once and never removed.
///
/// THE CLOCK THAT MEASURES `settle` IS THE MONOTONIC ONE and the VALUE written
/// is the wall clock, and the two are different on purpose. What is being
/// measured is time this session was alive and running, which is why the
/// monotonic clock is right even though it does not advance across this
/// board's deep sleep: a session suspended at thirty seconds and woken an hour
/// later marks ninety awake seconds later. What is being compared is this mark
/// against the selector's own epoch for the last selection, which is why the
/// value is the wall clock.
///
/// THE MARK LANDS ON A TICK AND NOT ON THE SECOND. The caller tests it inside
/// the fifteen second status tick the session loop already runs, so a session
/// marks at the first tick at or after `settle`, up to about fifteen seconds
/// late. No test may assert the mark at the settle second.
pub fn mark_session_live(root: &Path) -> io::Result<()> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| io::Error::other("the wall clock is before the epoch"))?;
    let path = mark_file(root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, format!("{}\n", now.as_secs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("inkhub-boot-count-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("preferences")).unwrap();
        root
    }

    #[test]
    fn a_session_that_draws_clears_the_count() {
        let root = tree("clears");
        std::fs::write(file(&root), "2\n").unwrap();
        assert_eq!(count(&root), 2);
        mark_session_up(&root).unwrap();
        assert_eq!(count(&root), 0);
        assert!(!file(&root).exists());
        // Idempotent: the session marks itself up once, and a second
        // call after a wake must not be an error.
        mark_session_up(&root).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_count_that_is_not_a_number_reads_as_none_at_all() {
        let root = tree("junk");
        for text in ["", "  ", "three", "-1", "2 3"] {
            std::fs::write(file(&root), text).unwrap();
            assert_eq!(count(&root), 0, "{text:?}");
        }
        std::fs::write(file(&root), "3").unwrap();
        assert_eq!(count(&root), 3);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_session_that_lived_leaves_a_mark_the_selector_can_compare() {
        let root = tree("mark");
        assert!(!mark_file(&root).exists());
        mark_session_live(&root).unwrap();
        let text = std::fs::read_to_string(mark_file(&root)).unwrap();
        assert!(text.ends_with('\n'), "a decimal integer and a trailing newline: {text:?}");
        let written: u64 = text.trim().parse().unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert!(written <= now && now - written < 5, "the wall clock second: {written} against {now}");
        // AND NOTHING REMOVES IT. The clear path takes the counter and only
        // the counter: the mark is compared against the last selection rather
        // than consumed by it, so a mark older than that selection is what a
        // loop pass looks like.
        mark_session_up(&root).unwrap();
        assert!(mark_file(&root).exists());
        assert!(!file(&root).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_settle_is_two_minutes_and_takes_the_override_select_sh_takes() {
        // No override in this process, so the default answers.
        assert_eq!(settle(), Duration::from_secs(120));
    }

    #[test]
    fn a_tree_with_no_count_in_it_is_a_tablet_that_has_never_failed_to_start() {
        let root = tree("absent");
        assert_eq!(count(&root), 0);
        mark_session_up(&root).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }
}

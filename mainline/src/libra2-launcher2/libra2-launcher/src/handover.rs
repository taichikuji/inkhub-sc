//! The hand-over card: the last thing the launcher draws before an app has
//! the panel.
//!
//! # The fault this exists for
//!
//! DEVIATIONS 350 measured it on the bench. A tap on an app tile is
//! acknowledged inside 0.2 s, and then the launcher gives the panel up and
//! stops drawing while the app starts: about five seconds on a warm start,
//! about twenty on a device that has never run it, and on e-ink the glass
//! holds its last frame the whole time with no power behind it. So the reader
//! taps a tile and watches the screen they tapped from sit there, doing
//! nothing, for five seconds. The owner called that bad UX and was right; it
//! is not a hang, and there is no way to tell from the outside.
//!
//! Four of those seconds belong to the app and cannot be had back without a
//! design change that is not briefed. What CAN be had is the reader knowing
//! their tap was heard, and on this panel that is free: one frame drawn as the
//! launcher's last act stays on the glass, unpowered, for as long as the app
//! takes to draw its first one.
//!
//! # What the card says
//!
//! One sentence, centred, ink on paper: "Opening KOReader." The name comes
//! from the app's own `name=` in its manifest (libra2-ui/src/apps.rs), so this file
//! carries no app's name and a second app installed tomorrow gets its own
//! sentence for nothing. It is the register DEVIATIONS 243 set for every
//! surface in this launcher: one plain sentence a reader understands, en-GB,
//! and nothing about panels, waveforms or processes.
//!
//! # Why it is one line and not a name over a line
//!
//! The brief for round 13 asked for "the app's name and one line". Drawn
//! literally that is the name twice - a heading reading "KOReader" over a
//! sentence reading "Opening KOReader." - which is the redundancy DEVIATIONS
//! 243 took off every other page in this UI. So the name is IN the line and
//! appears once. Recorded as a deviation (item 356) rather than taken
//! silently: it is a copy decision, and copy decisions are the owner's.
//!
//! # Why the card has to be waited for
//!
//! The launcher CLOSES /dev/fb0 on its way out - it has to, or the driver's
//! open count never reaches zero and the mxcfb latch never releases
//! (libra2-ui/src/panel.rs) - and then hands the node to a program that opens it, takes
//! the latch, and starts drawing. A card that is issued but not yet driven
//! when that happens is a card nobody sees.
//!
//! libra2-splash writes its frame and exits without waiting, and says so in a
//! comment so nobody adds a sleep to it. That is right there and wrong here,
//! and the difference is the paragraph above.
//!
//! # How it is waited for, and what changed in round 16a
//!
//! This file used to say the wait could not be an ioctl: "there is no
//! `MXCFB_WAIT_FOR_UPDATE_COMPLETE` on this board to fence with, so the card
//! is on the glass is a question about elapsed time and nothing else."
//!
//! That was a consequence of the launcher's own silence rather than a fact
//! about the board. `MXCFB_WAIT_FOR_UPDATE_COMPLETE` has been in this kernel
//! since patch 0012; what was missing was an update of ours to wait on,
//! because the launcher issued no ioctl and had no marker. Round 16a gives it
//! both (libra2-ui/src/refresh.rs, libra2-ui/src/fb.rs), so the fence is real and [`wait_for_card`]
//! uses it: the card goes down as a GC16 full update and the launcher blocks
//! until the driver says the panel has been driven.
//!
//! Two honest caveats, stated rather than left to be found.
//!
//! The marker is not what the driver waits ON. It keeps no marker bookkeeping,
//! so it waits for every outstanding update instead (0012's own note). That is
//! a strict superset of the wait asked for, and here it is the same thing
//! anyway: the card is the launcher's last paint and nothing else is in
//! flight.
//!
//! The bound on the wait is the KERNEL'S and cannot be tightened from here.
//! `mxc_epdc_flush_updates` waits on `priv->updates_done` with an eight-second
//! completion timeout (patch 0022) and then returns whether or not the panel
//! answered, so a driver that never completes an update cannot hang the
//! hand-over for ever. It can hang it for [`WAIT_BOUND`], which is that
//! timeout named here so a test can hold the two numbers against each other.
//! Nothing in this process can do better: the kernel's wait is
//! uninterruptible, so neither a signal nor a timer of ours would cut it
//! short, and a helper thread would only move the stuck wait somewhere else in
//! a process that is about to fork.
//!
//! [`SETTLE`] therefore stops being the wait and becomes the FALLBACK: what
//! the launcher sleeps for when the ioctl is refused, which is what a kernel
//! without patch 0012 does. Every stage number below still stands, because
//! that fallback is the old path exactly.
//!
//! # The waveform
//!
//! Chosen here now, and it is GC16 with `UPDATE_MODE_FULL` over the whole
//! panel (libra2-ui/src/refresh.rs, rule 1). The card replaces a page, and the page it
//! replaces is precisely the residue that would otherwise show through it. It
//! used to be whatever patch 0013 resolved from the content - DU for a
//! strictly two-level rectangle, GL16 for anything with a grey in it, and the
//! card's anti-aliased glyph edges made it GL16 in practice.

use std::time::Duration;

use crate::fb::Framebuffer;

/// The screen name ui/app.slint routes the card at.
///
/// A constant rather than a literal in three files, and there is a test below
/// that the .slint really routes it and that both bars really stay off it: a
/// status bar over the hand-over card would be the launcher's chrome sitting
/// on the glass over another program.
pub const SCREEN: &str = "handover";

/// Where Home is, when there is nowhere better to go back to.
pub const HOME: &str = "home";

/// The screen the launcher returns to when an app gives the panel back.
///
/// ROUND 22, AND THE FAULT IT ANSWERS IS ONE LINE OF A LOG. On the dev unit on
/// 4 September: `Reader exited exit status: 2`, and then
/// `home: the page changed`. The reader had tapped from somewhere and came
/// back to Home, and the band that says why the tile did nothing is under the
/// grid on the screen they tapped from - so the sentence landed where nobody
/// was looking.
///
/// The launch site did already put the screen back. What it put back was
/// `ui.get_screen()` READ AT THE HAND-OVER, which is a pass or more after the
/// tap that asked for the launch: the request is queued by a callback and
/// performed at the top of the next pass, and anything that navigates in
/// between - a resume that lands on the screen the sleep began on, a page key,
/// a second tap already in the queue - moves the screen out from under it. So
/// the screen is recorded WITH the request now, at the tap, and this is what
/// turns that record into a destination.
///
/// Two names are not destinations and are mapped to Home rather than restored:
/// this module's own card, which is the frame the launcher draws while it has
/// no screen of its own, and `power::SCREEN`, which since round 14j is an
/// empty page - the sleeping face is a composed picture and not a scene, and
/// what the name routes is a sheet of paper with nothing on it and nothing to
/// press. Landing on either would be a page with no way out of it. An empty
/// name is the same case: a launch asked for before the window had a screen at
/// all.
pub fn back_to(tapped_from: &str) -> String {
    match tapped_from.trim() {
        "" | SCREEN | crate::power::SCREEN => HOME.to_string(),
        other => other.to_string(),
    }
}

/// What `LIBRA2_OPEN_FROM` says to a child started from `tapped_from`.
///
/// TWO WORDS AND NO OTHERS, which is the contract (docs/apps.md section 4,
/// reader round 4): `library` is My Library and everything else is `home`,
/// because Home is where a launcher lands when it cannot say better. Our own
/// reader's top bar reads "Back to My Books" or "Back to Home" off this and
/// off nothing else, and an app that has never heard of the variable is
/// unaffected by it.
///
/// IT WAS INLINE IN `Launchpad::command` UNTIL ROUND 6 OF THE reMARKABLE 2
/// PORT, and it is a function now for one reason: the reMarkable session is a
/// different program driving the same `MainWindow`, it hands its children the
/// same contract, and two spellings of a two-word rule is how the two boards
/// would come to disagree about what "back" means. Same words, same order,
/// same answers.
pub fn open_from(tapped_from: &str) -> &'static str {
    if tapped_from == "library" { "library" } else { HOME }
}

/// What `LIBRA2_APP_BACK_LABEL` says to a child started from `tapped_from`.
///
/// The words a child draws on its own way out, and the four the launcher has:
/// Home, My Library and Settings name themselves, and everything else is My
/// Apps, which is where a tile was tapped. See [`open_from`] for why this is
/// a function rather than a match in one launch site.
pub fn back_label(tapped_from: &str) -> &'static str {
    match tapped_from {
        "home" => "Home",
        "library" => "My Library",
        "settings" => "Settings",
        _ => "My Apps",
    }
}

/// Everything a launch has to know about where it came from, in one answer.
///
/// `(LIBRA2_OPEN_FROM, LIBRA2_APP_BACK_LABEL, the screen to come back to)`,
/// which is the whole of the rule and the three parts of it that must agree.
/// The third is [`back_to`]: two names are not destinations and become Home.
pub fn origin(tapped_from: &str) -> (&'static str, &'static str, String) {
    (open_from(tapped_from), back_label(tapped_from), back_to(tapped_from))
}

// --- how long the card needs -------------------------------------------------
//
// Every number below is measured, in this tree, and cited. They are added
// rather than guessed at so that a stage which changes can be changed here and
// the sum follows.

/// fbdev's deferred-io coalescing window: how long our writes may sit before
/// the driver is told anything changed at all. `defio_delay_ms`, patch 0014,
/// and the number libra2-ui/src/fb.rs's `rows_for_rect` is written against.
pub const DEFIO_WINDOW: Duration = Duration::from_millis(50);

/// Bringing the panel's rails up, which every update pays when the last one
/// let them go. 31 ms, measured in DEVIATIONS 327.
pub const POWER_UP: Duration = Duration::from_millis(31);

/// Building the working buffer for the update. 13.9 ms median across both legs
/// of the DEVIATIONS 326 A/B, rounded up.
pub const BUILD: Duration = Duration::from_millis(14);

/// Driving it onto the glass. The DEVIATIONS 326 table prices the sixteen-level
/// partial at 272.8 ms with `mxcfb_gl16=1` and 343.4 ms with the gate off,
/// where it falls back to GC16; round 7k puts a two-level DU at about 260 ms
/// end to end. The gate is live at 0644, so the slowest of the three is the
/// only honest number to wait on.
pub const DRIVE: Duration = Duration::from_millis(344);

/// What the four stages come to, and the least the wait may be.
pub const STAGES: Duration = Duration::from_millis(
    DEFIO_WINDOW.as_millis() as u64
        + POWER_UP.as_millis() as u64
        + BUILD.as_millis() as u64
        + DRIVE.as_millis() as u64,
);

/// What is added to [`STAGES`], and why anything is added at all: every number
/// above is a MEDIAN off a trace rather than a bound, and the failure being
/// guarded against is not a slow launch but the card never appearing, on the
/// one screen the reader is looking at while nothing else is happening. 61 ms
/// is about 14% over the measured cost, and it is what takes the whole wait to
/// half a second.
pub const MARGIN: Duration = Duration::from_millis(61);

/// How long the launcher sleeps for, after writing the card, when it cannot
/// fence on the driver: 500 ms, and it is the sum above rather than a number
/// chosen and then explained. Change a stage and this follows it.
///
/// It is a wait, not a cap: nothing is refused or truncated when it expires,
/// and the launcher is not doing anything else. What it costs is half a second
/// added to a launch that DEVIATIONS 350 measured at 5.9 s warm and 23 s cold,
/// in exchange for the reader seeing an answer at about half a second instead
/// of at five.
///
/// Round 16a demoted it from the wait to the FALLBACK. [`wait_for_card`] asks
/// the driver now, and reaches for this only when the driver has no ioctl to
/// ask - a kernel without patch 0012, where deferred-io is still driving the
/// panel and elapsed time is once again the only thing there is to go on.
pub const SETTLE: Duration =
    Duration::from_millis(STAGES.as_millis() as u64 + MARGIN.as_millis() as u64);

/// The longest `MXCFB_WAIT_FOR_UPDATE_COMPLETE` can take to come back.
///
/// Not ours. It is `wait_for_completion_timeout(&priv->updates_done,
/// msecs_to_jiffies(8000))` in `mxc_epdc_flush_updates` (patch 0022), which is
/// why a driver that never finishes an update cannot hang the hand-over for
/// ever: the kernel gives up, logs "Flush updates timeout!" and returns. It is
/// named here so the numbers above can be held against it, and because a bound
/// nobody has written down is a bound nobody can check.
///
/// Eight seconds is a long time to hold a launch. It is also a driver that has
/// stopped driving the panel, which is not a state a shorter wait would
/// improve: the alternative to waiting is handing an app a panel with a card
/// half on it.
pub const WAIT_BOUND: Duration = Duration::from_millis(8000);

/// The one line the card carries, from the app's own display name.
///
/// A full stop because it is a sentence, and en-GB plain because that is what
/// every other sentence on this device is (DEVIATIONS 243).
pub fn line(app_name: &str) -> String {
    let name = app_name.trim();
    if name.is_empty() {
        // Loud, and never silent. libra2-ui/src/apps.rs takes `name=` at its word, so a
        // manifest with an empty one really does reach here, and a card that
        // quietly made a name up would be the invented content the preview
        // harness has been caught with three times.
        say!(
            "libra2-launcher2: handover: this app's manifest gives it no name, so the \
             card cannot say which app is opening"
        );
        return "Opening the app.".to_string();
    }
    format!("Opening {name}.")
}

/// What the wait cost, handed back rather than printed.
///
/// ROUND 14J, AND IT IS ABOUT THE LOG RATHER THAN ABOUT THE PANEL. A sleep
/// draws exactly one frame now, and the brief asks the log to say the whole
/// order in one line. Two were being written: this module's "the sleep card is
/// on the glass, the driver took 397 ms" and then main.rs's "the card for a
/// deep sleep is on the glass and pm was told". The wait has not changed at
/// all; what changed is that it answers instead of printing, so the sleep path
/// can say the order once and the hand-over path can go on saying exactly what
/// it has always said.
///
/// The loud lines stay HERE, because they are about the driver rather than
/// about the card: a refused ioctl, an update that was never sent, and the
/// kernel's own flush timeout expiring are all facts this function is the only
/// witness to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Waited {
    /// The driver was asked and it answered: how long it took, and the update
    /// it was asked about.
    Driven { ms: u128, marker: u32 },
    /// There was no fence to take - no update to wait on, or an ioctl this
    /// kernel does not have - so [`SETTLE`] was slept instead. Why is already
    /// in the log, on the line written beside this answer.
    Slept,
}

impl Waited {
    /// The clause a log line puts after the card's name.
    pub fn clause(&self) -> String {
        match self {
            Waited::Driven { ms, marker } => {
                format!("the driver took {ms} ms (update {marker})")
            }
            Waited::Slept => format!(
                "the driver had no fence to give, so the launcher slept {} ms",
                SETTLE.as_millis()
            ),
        }
    }
}

/// Do not come back until the card is on the glass.
///
/// Used by both cards, because they need the same guarantee for two different
/// reasons: the hand-over card is the last frame before another program owns
/// the panel, and the sleep card is the last frame before the machine stops.
/// `main.rs` writes `/run/libra2-sleep-card-drawn` immediately after this
/// returns, and what that file means to pm is exactly what this function
/// establishes (docs/power/sleep.md section 6).
///
/// `what` names the card for the log, in the launcher's own voice. It is used
/// on the exceptional paths only: the ordinary "it is on the glass" line
/// belongs to the caller, which is the one that knows what else it did.
pub fn wait_for_card(panel: &Framebuffer, marker: Option<u32>, what: &str) -> Waited {
    let Some(marker) = marker else {
        // The paint asked the driver for nothing, which for a whole-frame card
        // means the update was refused or the panel has no area. There is
        // nothing to fence on, so fall back to the measured sleep and say why
        // rather than handing the panel over on the strength of a write.
        say!(
            "libra2-launcher2: handover: {what} produced no update to wait on, so the \
             driver was never told about it. Sleeping {} ms instead, which is what this \
             launcher did before it asked for its own refreshes.",
            SETTLE.as_millis()
        );
        std::thread::sleep(SETTLE);
        return Waited::Slept;
    };

    let began = std::time::Instant::now();
    match panel.wait_for_update(marker) {
        Ok(()) => {
            let waited = began.elapsed();
            if waited >= WAIT_BOUND {
                // The kernel's own timeout expired, which means the panel did
                // not answer and the driver gave up rather than the update
                // completing. The card may not be on the glass at all.
                say!(
                    "libra2-launcher2: handover: that is the driver's {} ms flush timeout, \
                     so the panel did not answer and {what} may not have been driven",
                    WAIT_BOUND.as_millis()
                );
            }
            Waited::Driven { ms: waited.as_millis(), marker }
        }
        Err(e) => {
            say!(
                "libra2-launcher2: handover: MXCFB_WAIT_FOR_UPDATE_COMPLETE was refused \
                 ({e}), so there is no fence for {what}. Sleeping {} ms instead.",
                SETTLE.as_millis()
            );
            std::thread::sleep(SETTLE);
            Waited::Slept
        }
    }
}

/// Put the card on the page. The drawing and the waiting are main.rs's, which
/// is where the panel is.
///
/// Split this way for the reason every `publish` in this crate is: what the
/// card SAYS is testable with no framebuffer, and both harnesses set the state
/// through this function rather than through a copy of it.
pub fn publish(ui: &crate::MainWindow, app_name: &str) {
    ui.set_handover_line(line(app_name).into());
    // Nothing may be left standing over the card. The four things in this UI
    // that draw on top of whatever screen is showing are a quick-settings
    // card, the delete confirmation and the two sheets, and any one of them
    // left up would be handed to the app sitting on the card. None of them
    // can be up at a launch today - a tile and a library row are both BEHIND
    // all four - so this is belt and braces, and it costs four property
    // writes on a path that is about to fork a process.
    ui.set_open_card("".into());
    ui.set_confirm_name("".into());
    ui.set_rename_open(false);
    ui.set_place_open(false);
    ui.set_screen(SCREEN.into());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_origin_answers_the_same_three_things_for_every_screen() {
        // THE TABLE IS THE CONTRACT, and it is here rather than in the
        // reMarkable session because both boards read it. Every column is a
        // literal off the Kobo's own launch site as it stood before this was
        // a function: `library` or `home` for the variable an app reads to
        // draw its way out, the four words for the label, and `back_to` for
        // the screen.
        let table = [
            ("home", "home", "Home", "home"),
            ("library", "library", "My Library", "library"),
            ("apps", "home", "My Apps", "apps"),
            ("settings", "home", "Settings", "settings"),
            ("search", "home", "My Apps", "search"),
            // The Terminal's own origin, which is `apps` until a page opens
            // it from somewhere else (the search does).
            ("apps", "home", "My Apps", "apps"),
            // And the three names that are not destinations.
            ("", "home", "My Apps", "home"),
            (SCREEN, "home", "My Apps", "home"),
            (crate::power::SCREEN, "home", "My Apps", "home"),
        ];
        for (from, open, label, screen) in table {
            assert_eq!(origin(from), (open, label, screen.to_string()), "from {from:?}");
        }
    }

    #[test]
    fn the_card_names_the_app_from_its_display_name() {
        assert_eq!(line("KOReader"), "Opening KOReader.");
        assert_eq!(line("Another Reader"), "Opening Another Reader.");
        // A manifest written with a space either side of the value is a
        // manifest, not a fault: libra2-ui/src/apps.rs trims and so does this.
        assert_eq!(line("  KOReader  "), "Opening KOReader.");
    }

    #[test]
    fn the_line_is_the_shipped_manifests_own_name() {
        // The rule the preview harness broke three times, kept here: the card
        // this device draws is composed from the app tree this repository
        // ships, not from a name typed into a test. If the manifest is renamed
        // the card is renamed with it, and this is what says so.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../apps")
            .canonicalize()
            .expect("mainline/apps must exist next to the launcher source");
        let found = crate::apps::scan_apps(&[dir.as_path()]);
        let first = found.first().expect("mainline/apps holds at least one app");
        assert_eq!(line(&first.name), format!("Opening {}.", first.name));
        // Whichever app the scan finds first, by name. Round 26 added `files`,
        // which sorts before `koreader`; round 41a added `calculator`, which
        // sorts before that; round 41b added `2048`, which sorts before
        // everything because a digit sorts before a letter. The card is
        // renamed with the manifest rather than with this line, which is the
        // whole point of the test above it.
        assert_eq!(line(&first.name), "Opening 2048.");
    }

    #[test]
    fn the_card_carries_no_apps_name_of_its_own() {
        // The whole of "never a literal product name": the sentence is a
        // function of its argument, so nothing baked in can leak into another
        // app's card.
        let other = line("Notes");
        assert!(!other.contains("KOReader"), "{other}");
        assert_eq!(other, "Opening Notes.");
    }

    #[test]
    fn a_manifest_with_no_name_is_said_out_loud_rather_than_invented() {
        // Reachable: read_manifest takes `name=` with nothing after it as a
        // name. The card says the true thing it can say, and the log says why
        // it is not saying the app's name.
        assert_eq!(line(""), "Opening the app.");
        assert_eq!(line("   "), "Opening the app.");
    }

    #[test]
    fn the_fallback_sleep_covers_every_stage_the_panel_charges_for() {
        // The property that matters when there is no ioctl to fence on: the
        // launcher must not let go of the panel before the card has been
        // driven. Written against the stages rather than against 500 so that
        // changing one of the measured numbers moves the assertion with it.
        assert_eq!(STAGES, Duration::from_millis(439));
        assert_eq!(SETTLE, Duration::from_millis(500));
        assert!(
            SETTLE > STAGES,
            "the settle is {SETTLE:?} and the panel charges {STAGES:?}: the card would \
             be handed over half drawn"
        );
        // And the other way. A wait longer than this stops being the price of
        // the card and starts being a delay the reader pays on every launch.
        assert!(SETTLE <= Duration::from_millis(1000), "{SETTLE:?}");
    }

    #[test]
    fn the_bound_on_the_real_wait_is_the_drivers_and_is_longer_than_the_fallback() {
        // WAIT_BOUND is not a number this file picked: it is the kernel's own
        // completion timeout in mxc_epdc_flush_updates (patch 0022), named
        // here so it can be checked. The ordering is the point - a fallback
        // sleep longer than the fence would mean the slow path was the fast
        // one - and so is the fact that it is a bound at all, which is what
        // stops a driver that never answers from hanging the hand-over.
        assert_eq!(WAIT_BOUND, Duration::from_millis(8000));
        assert!(WAIT_BOUND > SETTLE, "{WAIT_BOUND:?} vs {SETTLE:?}");
    }

    /// A panel with no fbdev node behind it: it records what it would have
    /// sent and answers a wait immediately. See fb::Framebuffer::over_slice.
    fn stand_in(mem: &mut [u8]) -> crate::fb::Framebuffer {
        // SAFETY: every caller below keeps `mem` in a local that outlives the
        // Framebuffer, which is the one thing over_slice asks for.
        unsafe { crate::fb::Framebuffer::over_slice(64, 48, 16, crate::fb::Rotation::Cw90, mem) }
    }

    #[test]
    fn the_card_is_fenced_on_the_driver_rather_than_slept_through() {
        // The round 16a change, as a property rather than as a comment: a card
        // that produced an update is waited for through the driver, and the
        // wait does not also cost the fallback sleep on top.
        let mut mem = vec![0u8; 64 * 48 * 2];
        let panel = stand_in(&mut mem);
        let frame = vec![slint::platform::software_renderer::Rgb565Pixel(0); 48 * 64];
        let reason = crate::refresh::for_reason(crate::refresh::Reason::HandoverCard);
        let marker = panel.paint(reason, |paint| paint.frame(&frame, 48));
        assert!(marker.is_some(), "the card produced no update at all");

        let began = std::time::Instant::now();
        let waited = wait_for_card(&panel, marker, "the test card");
        assert_eq!(panel.waits(), 1, "the driver was not asked to fence");
        assert!(
            began.elapsed() < SETTLE,
            "the fence cost the fallback sleep as well: {:?}",
            began.elapsed()
        );
        // And the answer names the update it fenced on, which is what the one
        // line a sleep writes carries (round 14j).
        assert!(
            matches!(waited, Waited::Driven { marker: m, .. } if Some(m) == marker),
            "{waited:?}"
        );
        assert!(waited.clause().starts_with("the driver took "), "{}", waited.clause());
        assert!(waited.clause().ends_with(&format!("(update {})", marker.expect("a marker"))));
    }

    #[test]
    fn a_card_with_no_update_behind_it_falls_back_to_the_measured_sleep() {
        // The kernel-without-0012 case, and the loud one: nothing was sent, so
        // there is nothing to wait on and the launcher pays the old price
        // rather than handing over on the strength of a write.
        let mut mem = vec![0u8; 64 * 48 * 2];
        let panel = stand_in(&mut mem);
        let began = std::time::Instant::now();
        let waited = wait_for_card(&panel, None, "the test card");
        assert_eq!(panel.waits(), 0, "there was no update to fence on");
        assert!(began.elapsed() >= STAGES, "{:?}", began.elapsed());
        // And the caller is told, so the line it writes says the panel was
        // slept through rather than fenced on.
        assert_eq!(waited, Waited::Slept);
        assert_eq!(
            waited.clause(),
            "the driver had no fence to give, so the launcher slept 500 ms"
        );
    }

    #[test]
    fn the_card_is_a_screen_the_ui_routes_and_the_bars_stay_off_it() {
        // Two facts about ui/app.slint, and the second one is why this is a
        // test. The card is drawn as the launcher's last frame and then an app
        // owns the glass, so a status bar or a navigation bar left on it would
        // be our chrome sitting on the panel over somebody else's program for
        // as long as they run.
        let app = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/app.slint"),
        )
        .expect("ui/app.slint");
        assert!(
            app.contains(&format!("root.screen == \"{SCREEN}\"")),
            "{SCREEN} is not a screen this UI routes"
        );
        let bars = app.matches(&format!("root.screen != \"{SCREEN}\"")).count();
        assert_eq!(
            bars, 2,
            "the status bar and the navigation bar are the two things that must not \
             draw over the hand-over card, and {bars} of them exclude it"
        );
    }
}

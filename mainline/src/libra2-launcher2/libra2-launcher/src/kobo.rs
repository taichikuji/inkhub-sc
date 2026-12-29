//! Going back to Kobo: the page's half of the round 12 contract.
//!
//! # One program does the work and does not draw
//!
//! `/usr/sbin/libra2-return-to-kobo` puts Kobo's own software back, by driving
//! Kobo's own recovery (docs/apps.md section 14). Every byte it writes is
//! Kobo's own, taken off the recovery partition the device has always carried.
//! This module knows how to start it, how to read what it says, and what each
//! answer means for what is on the glass. It writes nothing itself and it
//! decides nothing about the card.
//!
//! # THE WORDS ARE THE HELPER'S
//!
//! docs/apps.md sections 13 and 14 say to draw the helper's stderr unedited,
//! and DEVIATIONS 325 says why that is safe: since round 9c-2 every line these
//! helpers print is written for a reader, a short plain sentence first and the
//! engineering in brackets after it. So the body of the sheet is literally
//! `--explain`'s output. The launcher does not have a second copy of that
//! explanation, and a wording that is wrong is wrong in one file.
//!
//! What the launcher DOES own is the asking. The helper does not ask: "`p2
//! /etc/init.d/rcS` has no flag file, no prompt, no confirmation and no test
//! of any kind between `init` starting and the first `mkfs` ... THE CALLER IS
//! WHAT ASKS" (docs/apps.md section 14). So [`Page::statement`] and the two
//! action labels are the launcher's own sentences, and they are the only ones
//! on the page that are.
//!
//! # Nothing waits
//!
//! `--explain` returns at once and the real run takes as long as four raw
//! writes and their read-backs take, and then does not return at all: it
//! reboots. Both are a child process started by a tap and reaped by the main
//! loop with `try_wait`, with the stderr pipe drained on every pass, exactly
//! as `libra2-launcher/src/update.rs` and `libra2-launcher/src/wifi.rs` run theirs. `update::Feed` is that
//! pipe, used rather than copied.
//!
//! # There may be no helper at all
//!
//! The Live image has no p2 to mount and ships no helper, so a device can
//! reach this page with nothing behind it. That is not an error and not a
//! blank page: it is a state with a sentence of its own, in the same shape
//! `update::Page::absent` gives the update page.

use std::process::{Child, Command, Stdio};

use crate::update;

/// The helper, and the one place its path is written down.
pub const HELPER: &str = "/usr/sbin/libra2-return-to-kobo";

/// The prefix it puts on every line of its own stderr.
const PREFIX: &str = "libra2-return-to-kobo: ";

/// The helper the launcher will actually run. Overridable in the field without
/// a rebuild, in the tradition of LIBRA2_WIFI and LIBRA2_UPDATE.
pub fn helper() -> String {
    std::env::var("LIBRA2_RETURN").unwrap_or_else(|_| HELPER.to_string())
}

/// How many of the helper's lines the page keeps while it runs.
///
/// Derived from the page rather than picked. The narration starts at 372 and
/// a line of it is 40px tall, and `ReturnScreen` puts the launcher's own
/// sentence 40px under the last of them, so the list pushes everything below
/// it down the page. At nineteen lines that sentence starts at 1172 and the
/// way out finishes at 1418, which is the last position clear of the
/// navigation bar at 1553. The whole of an armed run is eighteen lines, so
/// nothing is dropped on an ordinary run; the cap is what keeps a run that
/// says more than expected from pushing its own way out off the glass.
pub const LINES: usize = 19;

/// What one run of the helper was asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    /// `--explain`: what it would do and why, touching nothing at all.
    Explain,
    /// No argument: do it. This is the one that erases the device.
    Return,
}

impl Job {
    pub fn args(self) -> &'static [&'static str] {
        match self {
            Job::Explain => &["--explain"],
            Job::Return => &[],
        }
    }
}

/// Start one run of the helper.
///
/// Stdin is null: the helper reads none, and a launcher started from a shell
/// must not hand its terminal to a child. STDOUT IS NULL TOO, and that is not
/// tidiness: this helper says everything on stderr, so a piped stdout would be
/// a pipe nothing ever drains, and a child that filled one would stop in the
/// middle of writing raw slots. `libra2-update` pipes both because it answers
/// in `key<TAB>value` lines on stdout; this one has no answer to give.
pub fn spawn(helper: &str, job: Job) -> std::io::Result<Child> {
    Command::new(helper)
        .args(job.args())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
}

/// One line of a helper's narration, cleaned up the shared way.
pub fn narrate_line(raw: &str) -> String {
    update::narrated(raw, PREFIX)
}

/// The helper's own last line, which is why it refused.
pub fn reason(stderr: &str) -> String {
    update::last_sentence(
        stderr,
        PREFIX,
        "Going back to Kobo did not start, and nothing said why.",
    )
}

// -------------------------------------------------------- the state machine

/// Where the page is. Every one of these differs from every other only in its
/// words: nothing here is drawn in grey and nothing is left out (DEVIATIONS
/// 242).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    /// The page has just been opened and `--explain` is out. Nothing to read
    /// yet and nothing to press.
    Opening,
    /// The helper has explained itself and the first of the two actions is up.
    Explained,
    /// The reader has taken the first step, so the second action is up as
    /// well. Both are in ink and both take a press.
    Armed,
    /// The real run is out. The card is being written.
    Running,
    /// It finished and said so. The device is on its way to Kobo's restore.
    Restarting,
    /// It refused, or could not read something. Nothing has been written and
    /// the last line says why.
    Refused,
    /// There is no helper on this device.
    Missing,
}

/// Everything the page is drawn from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Page {
    pub stage: Stage,
    pub running: Option<Job>,
    /// `--explain`'s own lines, in its own order, unedited.
    pub explain: Vec<String>,
    /// The real run's narration, newest last.
    pub lines: Vec<String>,
    /// Its last line, when it refused.
    pub notice: String,
}

impl Default for Page {
    fn default() -> Page {
        Page {
            stage: Stage::Opening,
            running: None,
            explain: Vec::new(),
            lines: Vec::new(),
            notice: String::new(),
        }
    }
}

impl Page {
    pub fn new() -> Page {
        Page::default()
    }

    /// The reader has opened the page. Says whether `--explain` should be run.
    ///
    /// A visit STARTS AGAIN. The confirmation is a two-step and both steps
    /// belong to one visit, so a reader who backed out of an armed page and
    /// came back to it must find it unarmed: an arming that survived a
    /// departure would be a page one stray tap from erasing the device.
    ///
    /// The two states a visit does not reset are the two where something is
    /// still true of the device: a run that is out, and a run that finished
    /// and left the device restarting. Neither is undone by walking away and
    /// neither may be redrawn as an invitation to start again.
    pub fn opened(&mut self) -> bool {
        if self.running.is_some() || self.stage == Stage::Restarting {
            return false;
        }
        if self.stage == Stage::Missing {
            // Nothing to ask a helper that is not there, and the page already
            // has its sentence.
            return false;
        }
        *self = Page::new();
        true
    }

    pub fn began(&mut self, job: Job) {
        self.notice.clear();
        match job {
            Job::Explain => {
                self.explain.clear();
                self.stage = Stage::Opening;
            }
            Job::Return => {
                self.lines.clear();
                self.stage = Stage::Running;
            }
        }
        self.running = Some(job);
    }

    /// One line as it arrives, into whichever of the two lists the running job
    /// owns.
    pub fn narrate(&mut self, raw: &str) {
        let line = narrate_line(raw);
        if line.is_empty() {
            return;
        }
        match self.running {
            Some(Job::Explain) => self.explain.push(line),
            Some(Job::Return) => {
                self.lines.push(line);
                while self.lines.len() > LINES {
                    self.lines.remove(0);
                }
            }
            None => say!("libra2-launcher2: kobo: a line arrived with nothing running: {line}"),
        }
    }

    /// A run has ended. This is the whole state machine.
    pub fn finished(&mut self, ok: bool, stderr: &str) {
        let Some(job) = self.running.take() else {
            say!("libra2-launcher2: kobo: a helper finished that nothing had started");
            return;
        };
        match job {
            // `--explain` touches nothing and exits 0. A non-zero status from
            // it is the helper refusing to start at all, and there is no state
            // in which the page may then offer to run the real thing.
            Job::Explain => {
                if ok {
                    self.stage = Stage::Explained;
                } else {
                    self.notice = reason(stderr);
                    self.stage = Stage::Refused;
                }
            }
            // A run that RETURNS with 0 has made all four writes and read them
            // back, and has issued the restart. Anything else is a refusal
            // with nothing written: the helper has no partial success above
            // status 0 (docs/apps.md section 14).
            Job::Return => {
                if ok {
                    self.stage = Stage::Restarting;
                } else {
                    self.notice = reason(stderr);
                    // The reason IS the last line of the narration, and it is
                    // about to be drawn whole under it. Leaving it in the list
                    // as well puts the same sentence on the glass twice, once
                    // elided and once not, which reads as the helper saying it
                    // twice rather than as the page saying it once.
                    if self.lines.last().is_some_and(|l| self.notice.starts_with(l.as_str())) {
                        self.lines.pop();
                    }
                    self.stage = Stage::Refused;
                }
            }
        }
    }

    /// The first of the two steps. Nothing is started by it: it puts the
    /// second action on the page and that is all it does.
    pub fn offered(&mut self) {
        if self.stage == Stage::Explained {
            self.stage = Stage::Armed;
        } else {
            say!("libra2-launcher2: kobo: the first step was taken from {:?}", self.stage);
        }
    }

    /// Is the second step a press the launcher may act on?
    ///
    /// NEVER RUN THE HELPER WITHOUT THIS. The helper does not ask and there is
    /// nothing behind it that will: this is the whole of the confirmation.
    pub fn can_return(&self) -> bool {
        self.stage == Stage::Armed
    }

    /// The helper is not on this device. Not an error: the Live image has no
    /// recovery partition to read and ships without it.
    pub fn absent(&mut self) {
        self.stage = Stage::Missing;
        self.running = None;
        self.explain.clear();
        self.lines.clear();
        self.notice.clear();
    }

    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// The explanation, and only while it is what the page is for.
    ///
    /// It is kept once a run starts - a second visit while the helper is out
    /// must not re-ask for it - and it is not DRAWN once a run starts, because
    /// what the page is then is a report of what is happening to the device.
    /// The rule is here rather than in the .slint so that the two lists cannot
    /// come to be on the glass at the same time, which is what they did the
    /// first time this was written.
    pub fn explanation(&self) -> &[String] {
        match self.stage {
            Stage::Explained | Stage::Armed => &self.explain,
            _ => &[],
        }
    }

    // --- the words the launcher owns -----------------------------------------

    /// The sentence this page owes the reader, in the launcher's own words.
    ///
    /// The only ones on the page that are. The helper explains what it does;
    /// this is the caller asking, which docs/apps.md section 14 says is the
    /// caller's job and nobody else's, and then telling the reader what the
    /// wait looks like, which the same section says a reader who does not know
    /// will read as a device that has died.
    pub fn statement(&self) -> String {
        match self.stage {
            Stage::Explained | Stage::Armed => {
                "Everything on this device will be erased. Copy anything you want to keep \
                 to a computer first, because nothing here can be brought back afterwards."
                    .to_string()
            }
            Stage::Restarting => {
                "The screen goes dark now. It stays dark for several minutes while Kobo's \
                 software is put back, and the device turns itself off when it has \
                 finished. Leave it alone until then."
                    .to_string()
            }
            Stage::Missing => {
                "This device cannot put Kobo's software back by itself. Plug it into a \
                 computer and put Kobo's software on over the cable."
                    .to_string()
            }
            Stage::Opening | Stage::Running | Stage::Refused => String::new(),
        }
    }

    /// The first action's label, or nothing when there is no first action.
    pub fn offer(&self) -> &'static str {
        match self.stage {
            Stage::Explained | Stage::Armed => "Put Kobo's software back",
            _ => "",
        }
    }

    /// The second action's label. It appears only after the first has been
    /// taken, which is the whole of the two-step: stock asks twice before a
    /// factory reset and so does this.
    pub fn confirm(&self) -> &'static str {
        match self.stage {
            Stage::Armed => "Yes, erase everything on this device",
            _ => "",
        }
    }

    /// The way out, drawn as an action rather than left to the chevron in the
    /// two states where the reader has been told something went wrong or
    /// cannot happen at all.
    pub fn leave(&self) -> &'static str {
        match self.stage {
            Stage::Refused | Stage::Missing => "Go back",
            _ => "",
        }
    }
}

// --------------------------------------------------------------- the drawing

/// Push the whole of the page at the UI.
///
/// HERE rather than in main.rs, for the reason `update::publish` is here: the
/// preview harness and the hit test call this same function, so what the owner
/// is shown is composed by the code the device runs.
pub fn publish(ui: &crate::MainWindow, page: &Page) {
    let explain: Vec<slint::SharedString> =
        page.explanation().iter().map(|l| l.as_str().into()).collect();
    ui.set_return_explain(slint::ModelRc::new(slint::VecModel::from(explain)));
    let lines: Vec<slint::SharedString> = page.lines.iter().map(|l| l.as_str().into()).collect();
    ui.set_return_lines(slint::ModelRc::new(slint::VecModel::from(lines)));
    ui.set_return_statement(page.statement().into());
    ui.set_return_notice(page.notice.as_str().into());
    ui.set_return_offer(page.offer().into());
    ui.set_return_confirm(page.confirm().into());
    ui.set_return_leave(page.leave().into());
}

#[cfg(test)]
mod tests {
    use super::*;

    // The helper's own output, recorded by driving
    // mainline/rootfs/usr/sbin/libra2-return-to-kobo the way
    // tests/83-return-to-kobo.sh drives it: the recovery payload dumped out of
    // the development unit's own card backup
    // (backups/libra2-dev-system-regions.img) with debugfs, the unit's own
    // hardware record from backups/recon/hwconfig-sector.bin at sector 1024,
    // and a card image the four writes really landed in. Nothing here is
    // typed out by hand.
    //
    // The armed run was taken with --no-reboot, which is the flag that exists
    // so the write path can be driven at all, so its last line is that flag's
    // rather than the "Restarting now." the device prints. The page does not
    // read the last line of a successful run, so nothing depends on which of
    // the two it is: on exit 0 the launcher says what the wait looks like.
    const EXPLAIN: &str = include_str!("../fixtures/return-explain.txt");
    const DRY_RUN: &str = include_str!("../fixtures/return-dry-run.txt");
    const ARMED: &str = include_str!("../fixtures/return-armed.txt");
    const BATTERY_LOW: &str = include_str!("../fixtures/return-battery-low.txt");

    /// Drive a whole run: start it, feed it its lines, reap it.
    fn run(p: &mut Page, job: Job, ok: bool, stderr: &str) {
        p.began(job);
        for line in stderr.lines() {
            p.narrate(line);
        }
        p.finished(ok, stderr);
    }

    /// The page as a reader finds it: opened, and the explanation in.
    fn explained() -> Page {
        let mut p = Page::new();
        assert!(p.opened(), "opening the page asks the helper to explain itself");
        run(&mut p, Job::Explain, true, EXPLAIN);
        p
    }

    #[test]
    fn the_body_is_the_helpers_own_explanation_word_for_word() {
        let p = explained();
        assert_eq!(p.stage, Stage::Explained);
        assert_eq!(p.explain.len(), 8, "{:?}", p.explain);
        // Unedited but for the prefix and the capital the shared shaper puts
        // on: the sentence, the brackets and the order are the helper's.
        assert_eq!(p.explain[0], "This puts Kobo's own software back on the device.");
        assert!(
            p.explain[4].starts_with("Everything on the device is erased."),
            "{:?}",
            p.explain[4]
        );
        assert!(
            p.explain[4].contains("(the restore reformats both the system partition"),
            "the engineering stays in its brackets: {:?}",
            p.explain[4]
        );
        // And every one of them is the helper's line with the prefix taken
        // off, in the helper's own order.
        let want: Vec<String> = EXPLAIN
            .lines()
            .map(|l| l.trim_start_matches("libra2-return-to-kobo: ").to_string())
            .collect();
        assert_eq!(p.explain, want);
    }

    #[test]
    fn the_launcher_asks_because_the_helper_never_does() {
        let p = explained();
        let s = p.statement();
        assert!(s.contains("erased"), "it says what happens: {s:?}");
        assert!(s.contains("Copy anything you want to keep"), "and what to do first: {s:?}");
        // The sentence is the launcher's, and it is not a second copy of the
        // helper's: the helper's own line is in the body above it.
        assert!(!p.explain.iter().any(|l| *l == s));
    }

    #[test]
    fn the_second_action_is_not_there_until_the_first_is_taken() {
        let mut p = explained();
        assert_eq!(p.offer(), "Put Kobo's software back");
        assert_eq!(p.confirm(), "", "one tap must not be enough");
        assert!(!p.can_return(), "and the launcher may not run it on one tap");

        p.offered();
        assert_eq!(p.stage, Stage::Armed);
        assert_eq!(p.offer(), "Put Kobo's software back", "the first action stays put");
        assert_eq!(p.confirm(), "Yes, erase everything on this device");
        assert!(p.can_return());
    }

    #[test]
    fn walking_off_the_page_disarms_it() {
        let mut p = explained();
        p.offered();
        assert!(p.can_return());
        // The reader leaves and comes back. A visit starts again, so what is
        // on the page is the explanation and one action.
        assert!(p.opened(), "the helper is asked to explain itself again");
        assert_eq!(p.stage, Stage::Opening);
        assert!(!p.can_return());
        assert_eq!(p.confirm(), "");
    }

    #[test]
    fn a_run_shows_the_helpers_lines_as_they_arrive() {
        let mut p = explained();
        p.offered();
        p.began(Job::Return);
        assert_eq!(p.stage, Stage::Running);
        assert!(p.busy());
        // The lines land one at a time, which is what the non-blocking pipe
        // hands the loop, and the page has them before the child has gone.
        let mut seen = 0;
        for line in ARMED.lines() {
            p.narrate(line);
            seen += 1;
            assert_eq!(p.lines.len(), seen.min(LINES));
            assert!(p.busy(), "nothing here waits for the child");
        }
        assert!(
            p.lines.iter().any(|l| l.starts_with("Writing Kobo's start-up file.")),
            "{:?}",
            p.lines
        );
        assert!(
            p.lines.iter().any(|l| l.starts_with("Telling the device to start Kobo's restore.")),
            "{:?}",
            p.lines
        );
        assert!(p.lines.iter().any(|l| l.starts_with("Everything went in and was read back.")));
    }

    #[test]
    fn the_explanation_leaves_the_page_when_the_run_starts() {
        let mut p = explained();
        assert_eq!(p.explanation().len(), 8);
        p.offered();
        assert_eq!(p.explanation().len(), 8, "it is still what the page is for");
        p.began(Job::Return);
        // The two lists must never be on the glass together: what the page is
        // now is a report of what is happening to the device.
        assert!(p.explanation().is_empty());
        assert_eq!(p.explain.len(), 8, "and it is kept, so a second visit re-asks nothing");
        p.narrate("libra2-return-to-kobo: Read what this device says it is. (E70K10)");
        assert!(p.explanation().is_empty());
        p.finished(true, ARMED);
        assert!(p.explanation().is_empty());
    }

    #[test]
    fn a_run_that_finished_says_the_screen_goes_dark() {
        let mut p = explained();
        p.offered();
        run(&mut p, Job::Return, true, ARMED);
        assert_eq!(p.stage, Stage::Restarting);
        assert!(!p.busy());
        let s = p.statement();
        assert!(s.contains("screen goes dark now"), "{s:?}");
        assert!(s.contains("several minutes"), "how long it looks dead for: {s:?}");
        assert!(s.contains("turns itself off"), "and what the end of it looks like: {s:?}");
        // Nothing left to press: the device is on its way down.
        assert_eq!(p.offer(), "");
        assert_eq!(p.confirm(), "");
        assert_eq!(p.leave(), "");
        assert_eq!(p.notice, "");
        // And a reader who leaves and comes back does not find an invitation
        // to start it again.
        assert!(!p.opened());
        assert_eq!(p.stage, Stage::Restarting);
    }

    #[test]
    fn a_run_that_refused_carries_the_helpers_own_last_line() {
        let mut p = explained();
        p.offered();
        run(&mut p, Job::Return, false, BATTERY_LOW);
        assert_eq!(p.stage, Stage::Refused);
        assert_eq!(
            p.notice,
            "Battery too low to do this. Charge to 30 percent and try again. \
             (the battery is at 11 percent, and Kobo's restore runs for minutes \
             after the writes)."
        );
        // The narration it managed before it stopped is still on the page.
        assert!(p.lines.iter().any(|l| l.starts_with("Read what this device says it is.")));
        // But the reason is not in it twice: it is drawn whole below the list.
        assert_eq!(p.lines.len(), BATTERY_LOW.lines().count() - 1);
        assert!(
            !p.lines.iter().any(|l| l.starts_with("Battery too low")),
            "{:?}",
            p.lines
        );
        // And the way out is drawn, rather than left to a chevron.
        assert_eq!(p.leave(), "Go back");
        assert_eq!(p.offer(), "", "a refusal is not an invitation to try again on this page");
        assert_eq!(p.confirm(), "");
        // Coming back opens a fresh page, which asks the helper again: the
        // battery may have been charged since.
        assert!(p.opened());
        assert_eq!(p.stage, Stage::Opening);
    }

    #[test]
    fn the_reason_is_the_last_line_because_the_helper_narrates_first() {
        // The whole of a refused run's stderr: five lines of narration and
        // then why it stopped. A reason taken from the FIRST line would show
        // the reader what the board is called.
        assert_eq!(
            reason(BATTERY_LOW),
            "Battery too low to do this. Charge to 30 percent and try again. \
             (the battery is at 11 percent, and Kobo's restore runs for minutes \
             after the writes)."
        );
        assert_eq!(reason(""), "Going back to Kobo did not start, and nothing said why.");
    }

    #[test]
    fn a_device_with_no_helper_on_it_says_that_plainly() {
        let mut p = Page::new();
        p.absent();
        assert_eq!(p.stage, Stage::Missing);
        let s = p.statement();
        assert!(s.contains("cannot put Kobo's software back by itself"), "{s:?}");
        assert!(s.contains("over the cable"), "and what a reader can do instead: {s:?}");
        assert_eq!(p.offer(), "", "nothing is offered that cannot be done");
        assert_eq!(p.confirm(), "");
        assert_eq!(p.leave(), "Go back");
        assert!(p.explain.is_empty(), "there is nothing to explain");
        assert!(!p.can_return());
        // And a second visit does not go looking for it again, which would be
        // a page that flickered between two sentences.
        assert!(!p.opened());
        assert_eq!(p.stage, Stage::Missing);
    }

    #[test]
    fn an_explain_that_refused_is_a_notice_rather_than_an_empty_page() {
        // The one way --explain can fail is the helper refusing to start at
        // all, which is what a bad argument does. Nothing may be offered
        // after it: the launcher has not been told what this device would do.
        let mut p = Page::new();
        p.opened();
        run(
            &mut p,
            Job::Explain,
            false,
            "libra2-return-to-kobo: This did not start. (unknown argument: --nope)\n",
        );
        assert_eq!(p.stage, Stage::Refused);
        // The full stop lands outside the bracket, because the shared shaper
        // puts one on any line that does not end in a stop and the helper's
        // detail is the last thing on the line. Round 9c-2 settled that shape
        // for the update page's notices and this is the same one.
        assert_eq!(p.notice, "This did not start. (unknown argument: --nope).");
        assert_eq!(p.offer(), "");
        assert!(!p.can_return());
        assert_eq!(p.leave(), "Go back");
    }

    #[test]
    fn the_dry_run_is_the_same_narration_and_the_page_never_asks_for_it() {
        // The helper has a --dry-run that reads everything and writes nothing.
        // The page does not use it: a reader who has tapped twice wants the
        // thing done, and a rehearsal whose lines look identical to the real
        // ones is a reader who cannot tell which they are watching. It is
        // recorded here because the run the page DOES make says the same
        // things down to the last check, so a page that draws one draws both.
        assert_eq!(Job::Explain.args(), &["--explain"]);
        assert_eq!(Job::Return.args(), &[] as &[&str]);
        let mut p = Page::new();
        p.opened();
        p.began(Job::Return);
        for line in DRY_RUN.lines() {
            p.narrate(line);
        }
        for want in [
            "Read what this device says it is.",
            "Opened Kobo's own recovery files.",
            "Checked that this really is Kobo's recovery area.",
            "Found Kobo's own start-up files for this device.",
        ] {
            assert!(p.lines.iter().any(|l| l.starts_with(want)), "{want:?} in {:?}", p.lines);
        }
    }

    #[test]
    fn a_run_that_says_more_than_the_page_holds_keeps_the_newest() {
        let mut p = explained();
        p.offered();
        p.began(Job::Return);
        for i in 0..(LINES + 5) {
            p.narrate(&format!("libra2-return-to-kobo: line {i}"));
        }
        assert_eq!(p.lines.len(), LINES);
        assert_eq!(p.lines[0], format!("Line {}", 5));
        assert_eq!(p.lines[LINES - 1], format!("Line {}", LINES + 4));
    }

    #[test]
    fn nothing_the_launcher_says_here_talks_like_an_engineer() {
        // The round 7e rule, applied to the four sentences this module owns.
        // The helper's own lines are exempt by contract and are not checked:
        // where they talk like an engineer the fix is in the helper, which is
        // the whole of DEVIATIONS 319 and 325.
        let mut p = Page::new();
        let mut ours: Vec<String> = Vec::new();
        for stage in [Stage::Explained, Stage::Armed, Stage::Restarting, Stage::Missing] {
            p.stage = stage;
            ours.push(p.statement());
            ours.push(p.offer().to_string());
            ours.push(p.confirm().to_string());
            ours.push(p.leave().to_string());
        }
        for word in [
            "kernel", "device tree", "sector", "partition", "u-boot", "recovery area",
            "mmcblk", "raw slot", "blob", "sha256",
        ] {
            for s in &ours {
                assert!(
                    !s.to_lowercase().contains(word),
                    "{word:?} reaches the glass in the launcher's own words: {s:?}"
                );
            }
        }
        assert!(ours.iter().filter(|s| !s.is_empty()).count() >= 8, "{ours:?}");
    }
}

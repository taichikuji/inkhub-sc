//! Which waveform, over which region, and when to flash.
//!
//! # The fault this exists for
//!
//! Build 278, on the dev unit: "the ghosting in Home / My Library / My Apps
//! and Settings is still there (no black flash on moving around the menus)".
//!
//! Patch 0030 was meant to answer exactly that. Its rule is that a whole-panel
//! deferred-io AUTO partial is a page change and a page change is cleaned with
//! GC16, and the module parameter was confirmed live on the unit. It never
//! fires for this launcher, because the rule needs the damage rect to be the
//! EXACT frame and the launcher does not paint the exact frame. It paints
//! RECTS: `blit_rect`, `blit_rect_quantised`, and even the whole-frame blit is
//! a run of row copies. What deferred-io sees is which PAGES of the mapping
//! were written inside a 50 ms window, which is a row span rather than the
//! panel, so the driver takes the partial default and the ghosts of the page
//! before accumulate with nothing to clear them.
//!
//! There was never a way for the launcher to ask, either. It writes into the
//! mmap and waits for the timer; it has never spoken to the driver at all.
//!
//! # So the launcher asks
//!
//! Through the mxcfb ioctl surface the driver already has
//! (`mainline/patches/0012`, and `libra2-ui/src/mxcfb.rs` for the ABI), which is what
//! KOReader and stock's own Nickel do and the reason they feel right on this
//! glass. This module is the whole of the judgement, as two pure functions the
//! tests can walk: [`Tracker::paint`] turns what the loop knows into a
//! [`Reason`], and [`for_reason`] turns a [`Reason`] into a [`Refresh`].
//!
//! Neither of them touches a panel, which is the point: the rules are settled
//! here, on the bench, and `libra2-ui/src/fb.rs` only carries them out.
//!
//! # The rules, and why each one is what it is
//!
//! 1. **A screen change is a GC16 full update over the whole panel.** That is
//!    the flash the owner asked for and it is what stock does. GC16 drives
//!    every pixel to black and back, so the flash IS the clean; nothing else
//!    on this panel removes the previous page. Whole panel rather than the
//!    damage rect because what has to be true is that every pixel of the glass
//!    carries the new page, not that our scene changed somewhere.
//!
//! 2. **Everything else inside a page is an AUTO partial over what was
//!    painted.** A toggle, a chooser, a list scroll, the clock's minute, the
//!    battery figure. Through the ioctl path AUTO resolves to GL16, which is
//!    patch 0024's sixteen-level partial at 70.6 ms with no flash (DEVIATIONS
//!    326) and is what patch 0030's own note means by "ioctl AUTO stays GL16".
//!    A forecast arriving on SIGUSR1 is in this class deliberately: flashing
//!    the reader's home page because the weather changed is the regression
//!    this whole line of work exists to avoid.
//!
//! 3. **A paint whose every piece was quantised two-level is a DU partial.**
//!    That is the keyboard, and it is the one place the launcher knows more
//!    than the driver: `libra2-ui/src/twotone.rs` has already thrown the greys away over
//!    those rectangles, so DU is exact rather than approximate, and it is half
//!    GC16's drive. The merge is conservative in the kernel's own direction -
//!    one un-quantised piece in the pass takes the whole update back to AUTO -
//!    because DU over a grey is the wrong picture and AUTO over two levels is
//!    merely a slower right one.
//!
//! 3a. **Returning to the launcher always cleans the whole panel.** This
//!    includes resident apps parking as well as apps exiting. Home, My
//!    Library, My Apps and Settings transitions retain full refreshes to
//!    prevent ghosting (owner confirmation, 9 September 2026).
//!
//! 4. **One update per paint, over the union of what it painted.** The
//!    terminal repaints many cells in a pass and would otherwise send an ioctl
//!    per cell; so would a Slint damage region that came back as several
//!    rectangles. `fb::Framebuffer::paint` is the scope that collects them.

use crate::mxcfb;

/// Which rectangle the update names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Region {
    /// Every pixel of the panel, whatever was actually blitted. What a page
    /// change needs: the question is not "what did our scene change" but "is
    /// the whole of the glass now this page".
    WholePanel,
    /// The union of the rectangles this paint blitted.
    Painted,
}

/// One answer: what to drive, how, and where.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Refresh {
    pub waveform: u32,
    pub mode: u32,
    pub region: Region,
}

impl Refresh {
    /// The same answer, told that every pixel this paint touched is either
    /// pure ink or pure paper.
    ///
    /// Only an in-page AUTO partial can take it. A screen change stays GC16
    /// FULL however two-level its content is - the flash is there to clean the
    /// page before it, not to render this one - and a whole-panel repaint
    /// keeps AUTO because a whole page is never two levels.
    pub fn over_two_level_pixels(self) -> Refresh {
        if self.waveform == mxcfb::WAVEFORM_MODE_AUTO
            && self.mode == mxcfb::UPDATE_MODE_PARTIAL
            && self.region == Region::Painted
        {
            return Refresh { waveform: mxcfb::WAVEFORM_MODE_DU, ..self };
        }
        self
    }

    /// True when this update flashes.
    pub fn flashes(self) -> bool {
        (self.waveform == mxcfb::WAVEFORM_MODE_GC16
            || self.waveform == WAVEFORM_MODE_GCK16)
            && self.mode == mxcfb::UPDATE_MODE_FULL
    }

    /// The same answer, told that the pixels going down are INVERTED: white
    /// text on a black page, which is the reader's Dark Mode.
    ///
    /// GC16 becomes GCK16 and AUTO becomes GLKW16, which are the two eclipse
    /// waveforms this panel carries and nothing in this system has ever asked
    /// for. See [`WAVEFORM_MODE_GCK16`] for the numbering, for what the
    /// kernel does with them today, and for why asking is right anyway.
    ///
    /// DU is left alone: it is two levels by definition and its own two levels
    /// are whatever the buffer holds, so there is no light-optimised and
    /// dark-optimised version of it to choose between.
    pub fn inverted(self) -> Refresh {
        let waveform = match self.waveform {
            mxcfb::WAVEFORM_MODE_GC16 => WAVEFORM_MODE_GCK16,
            mxcfb::WAVEFORM_MODE_AUTO => WAVEFORM_MODE_GLKW16,
            other => other,
        };
        Refresh { waveform, ..self }
    }
}

/// The two ECLIPSE waveforms, in the NTX client numbering the mxcfb ioctl
/// surface takes, and the reader's Dark Mode is the first thing in this
/// system that has ever asked for either.
///
/// **The numbers are the vendor's and they are cited rather than chosen.**
/// `docs/reader-survey/public-sources.md` has the whole table off Plato's
/// `mxcfb_sys.rs` and FBInk's `mxcfb-kobo.h`, both fetched: `DU 1, GC16 2,
/// GC4 3, A2 4, GL16 5, GLR16 6, GLD16 7, DU4 8, GCK16 9, GLKW16 10, AUTO
/// 0x101`. FBInk's own device table says the Libra 2 has them
/// (`hasEclipseWfm = true`), and KOReader's night mode swaps `GC16 -> GCK16`
/// and `GLR16 -> GLKW16` on exactly this hardware. GCK16 is the flashing one
/// for a black background and GLKW16 is the non-flashing white-on-black
/// partial.
///
/// The Linux adapter owns these protocol values. This module re-exports
/// them for refresh policy; the adapter translates them for each backend.
///
/// **What the kernel does with them today, stated rather than assumed.**
/// `epdc_sanitize_waveform` (patch 0012, widened by 0016) answers DU with DU,
/// GC16 with GC16, GL16 and REAGL with GL16, AUTO downstream, and EVERYTHING
/// ELSE with GC16 and a `dev_dbg` saying it is not proven on this panel. So a
/// Dark Mode update asking for GCK16 is driven as GC16 and one asking for
/// GLKW16 is driven as GC16 today. That is not a fault and it is not a
/// regression: the reader inverts its own frame before the blit
/// (`libra2-reader/src/dark.rs`), so the PICTURE is right whichever waveform drives
/// it, and what the eclipse modes would add is a drive tuned for a mostly-ink
/// page rather than a different image. Asking for them costs nothing, is what
/// every other reader on this hardware does, and is the half of the work that
/// does not need a kernel change. `docs/display-parity/epdc-parity.md` already
/// carries the other half as a known functional gap.
pub const WAVEFORM_MODE_GCK16: u32 = mxcfb::WAVEFORM_MODE_GCK16;
pub const WAVEFORM_MODE_GLKW16: u32 = mxcfb::WAVEFORM_MODE_GLKW16;

// ---------------------------------------------------------------- the wake
//
// Round 14k item 3. Everything in this block is about ONE frame: the first
// one after a deep sleep, drawn over whatever the sleeping face left on the
// glass, which on a device with a book open is a photographic cover.

/// Does the wake's first frame drive the panel to white before it draws?
///
/// **`false`, and it is a reading of this driver's own record rather than a
/// preference.** Stock clears to white on a wake, so the question is real; the
/// argument for not copying it here is that the one thing a white pass buys is
/// a scrub this panel already gets from the pass that follows it.
///
/// - **A FULL update drives every pixel of its rect whatever was there
///   before, and that IS the scrub.** DEVIATIONS 248 says it in the driver's
///   own terms: patch 0017 bounds the working-buffer build to the pixels whose
///   requested Y4 changed, and it applies that bound to `UPDATE_MODE_PARTIAL`
///   ONLY, because "a FULL update is the flashing refresh and its job is to
///   drive every pixel of its rect regardless, which is how ghosting is
///   scrubbed". The wake's frame is GC16 FULL over the whole panel, so the
///   cover's pixels are driven whether or not the page replacing them differs.
/// - **What this stack permanently lacks is REAGL, and REAGL is not this.**
///   DEVIATIONS 106 and 247: without the PXP the missing thing is
///   "REAGL-class ghosting reduction and nothing else", and REAGL is the
///   light non-flashing PARTIAL algorithm. It has never been what cleaned a
///   page here; GC16 FULL has.
/// - **The one recorded case of a full-panel white GC16 failing to scrub was
///   a wiring fault, and it is fixed.** DEVIATIONS 145 and 147: the "Powered
///   off" ghost survived every session because the panel was latched at
///   `PIXELS_PER_SDCLK_4` on a 16-bit bus, so no pass had ever driven more
///   than half the source columns. Patch 0006 puts `SDDO_WIDTH_16BIT` back and
///   every column is driven. A white pass added on top of that fix would be
///   answering a fault that no longer exists.
/// - **And it is not free.** A GC16 full on this glass is around 400 ms
///   measured (the sleep card's own `the driver took 397 ms`, and DEVIATIONS
///   231's 405 ms for KOReader's turns). Two of them is most of a second on a
///   wake whose whole target is under 700 ms, so the second pass has to be
///   earned by a photograph rather than assumed.
///
/// **Switching it on is this one word.** `true` here, and both the launcher's
/// own wake frame and the reader's first page after a parked sleep open with
/// [`Reason::WakeClear`], which the log names on the line it draws. Nothing
/// else moves: the reason, the waveform and the region are already written.
/// The bench evidence that would justify it is a photograph of the glass
/// after a wake from a book with a dark cover, showing the cover under the
/// page.
pub const WAKE_CLEARS_FIRST: bool = false;

/// What the log calls the wake's first frame, in the words of whichever of the
/// two it was.
///
/// It reads [`WAKE_CLEARS_FIRST`] rather than taking an argument, because the
/// two callers - the launcher's resume branch and the reader's resume draw -
/// must not be able to say different things about the same frame.
pub fn wake_frame_words() -> &'static str {
    if WAKE_CLEARS_FIRST {
        "two passes, white and then the content, both GC16 full"
    } else {
        "one GC16 full over what the sleep left on the glass"
    }
}

/// How long after the wake's frame a `SIGUSR1` is folded into it.
///
/// Round 14k item 4. The wake wakes more than the panel: `libra2-weather`'s
/// crontab entry and `libra2-orientd` both come back with the device and both
/// signal, and the log from build 449 has three of those inside five seconds
/// of one press, each of them a whole-panel repaint on top of the wake's own.
/// A device that answers one button with four flashes is what a reader calls
/// slow.
///
/// Two seconds is the width of that burst and not a round number chosen for
/// looking like one: `pm`'s `restore_after` starts the radios AFTER the
/// launcher is signalled now (DEVIATIONS 444), so everything those daemons
/// need arrives inside it. After the window they are ordinary senders again
/// and keep their own reasons - a forecast is a partial, a turn is a flash.
pub const WAKE_FOLD: std::time::Duration = std::time::Duration::from_secs(2);

/// Does this `SIGUSR1` fold into the frame the wake has already drawn?
///
/// Round 14k item 4, as a function rather than three conditions in the loop,
/// for this module's own reason: the rule is settled on the bench and `main.rs`
/// only carries it out.
///
/// - `since_the_wake` is how long ago the wake's frame went down, or `None` on
///   a launcher that has not woken since it started.
/// - `trigger` is what this signal turned out to be, decided AFTER the files
///   have been read, because nothing before that can tell a forecast from a
///   resume.
/// - `turned` is whether the panel really changed shape on this signal.
///
/// **A turn that really happened is never folded**, and that is a departure
/// from a literal reading of the rule rather than an oversight:
/// `follow_orientation` has by then given the window a new shape, and a frame
/// that is never drawn for it would leave the glass holding the old one for
/// good. **A resume is never folded either**: two of those inside the window
/// means the device slept and woke twice, and the second wake owes its own
/// frame. What is left is exactly what the wake's own frame could have
/// carried - a forecast, and an orientation signal that moved nothing, which
/// on a wake is most of them.
pub fn folds_into_the_wake(
    since_the_wake: Option<std::time::Duration>,
    trigger: Trigger,
    turned: bool,
) -> bool {
    since_the_wake.is_some_and(|d| d < WAKE_FOLD) && !turned && trigger == Trigger::Weather
}

/// How long after a return's frame the app's own park signal is folded into it.
///
/// Round 14m. An app that hands the panel back sends `SIGUSR1` as it does so,
/// and the launch site has by then already painted the landing screen with the
/// GC16 that another program's pixels are owed. The flag that signal raised
/// is found at the foot of the same pass, and build 464 answered it with a
/// second whole-panel repaint: the eye sees the landing screen go down and
/// then flash again. Stock puts the black flash first and the screen behind
/// it, once.
///
/// The width is `WAKE_FOLD`'s, for a like reason: the signal is in flight
/// while the launch site re-reads the card, the records and the weather, and
/// the whole of that is well inside two seconds. What is folded is exactly
/// what the return's frame already carried; a turn or a resume in the window
/// keeps its own frame, by the rule below.
pub const RETURN_FOLD: std::time::Duration = WAKE_FOLD;

/// Does this `SIGUSR1` fold into the frame the return from an app already drew?
///
/// Round 14m, and the same shape as [`folds_into_the_wake`] measured from a
/// different frame: the launch site's paint of the landing screen. The three
/// arguments mean what they mean there. A pm request for the sleeping face is
/// not a question for this function: the loop reads that file before it asks
/// either fold, and a face asked for in the window is drawn.
pub fn folds_into_the_return(
    since_the_return: Option<std::time::Duration>,
    trigger: Trigger,
    turned: bool,
) -> bool {
    since_the_return.is_some_and(|d| d < RETURN_FOLD) && !turned && trigger == Trigger::Weather
}

/// Why this paint is happening. The output of [`Tracker::paint`] and the input
/// to [`for_reason`], so the two halves of the judgement can be walked apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    /// Nothing has been on this panel yet. The glass holds the splash, or
    /// another program's pixels, or whatever it wore on a shelf.
    FirstFrame,
    /// The `screen` property is not what it was: a top level page, a sub page,
    /// or a back navigation.
    ScreenChange,
    /// An app has handed the panel back and exited.
    AppReturn,
    /// A RESIDENT app has handed the panel back and is still running: the
    /// reader parked, and the screen coming up is the one it was launched
    /// from (round 37).
    AppPark,
    /// The device is awake again and the sleep card, or the suspend splash, is
    /// on the glass.
    Resume,
    /// The white pass that OPENS the wake's first frame, when this build asks
    /// for one: every pixel driven to paper, and the content behind it in the
    /// update that follows.
    ///
    /// It is a reason of its own rather than a flag on [`Reason::Resume`] so
    /// that the log names the pass that actually went down, and so that the
    /// reader - which reaches this table directly and has no
    /// [`Tracker`] - asks for the same thing by the same name.
    /// [`WAKE_CLEARS_FIRST`] is whether it happens at all.
    WakeClear,
    /// The device was turned and the surface has a new shape.
    Orientation,
    /// The hand-over card, the launcher's last frame before an app.
    HandoverCard,
    /// The sleep card, the frame the device wears while it is off.
    SleepCard,
    /// A forecast arrived and nothing else did.
    Weather,
    /// Anything inside a page that is already up.
    InPage,
}

/// The table, and it is a table rather than a chain of conditions so that a
/// test can walk every arm of it.
pub fn for_reason(reason: Reason) -> Refresh {
    use Reason::*;
    match reason {
        // Rule 1. Every one of these is "the glass is not showing what it
        // should be showing any more", and the answer to that is the same
        // answer whichever route brought it about.
        // WakeClear is in this arm and not beside it: a pass that drives the
        // whole panel to paper is the same drive as a pass that drives it to a
        // page, and the only thing that distinguishes it is what is in the
        // mapping underneath. Giving it its own Refresh would be two ways to
        // spell GC16 FULL over the whole panel.
        FirstFrame | ScreenChange | AppReturn | AppPark | Resume | WakeClear
        | Orientation | HandoverCard | SleepCard => Refresh {
            waveform: mxcfb::WAVEFORM_MODE_GC16,
            mode: mxcfb::UPDATE_MODE_FULL,
            region: Region::WholePanel,
        },
        // A forecast changes only its damaged widgets. A caller that really
        // copies a whole frame still gets a whole-panel union.
        Weather => Refresh {
            waveform: mxcfb::WAVEFORM_MODE_AUTO,
            mode: mxcfb::UPDATE_MODE_PARTIAL,
            region: Region::Painted,
        },
        // Rule 2, over a damage rect.
        InPage => Refresh {
            waveform: mxcfb::WAVEFORM_MODE_AUTO,
            mode: mxcfb::UPDATE_MODE_PARTIAL,
            region: Region::Painted,
        },
    }
}

/// What the loop knows about why it is painting, before the screen is looked
/// at.
///
/// Every variant except `Damage` is a paint main.rs asks for by name, so the
/// loop never has to work out which one it is: the branch it is standing in
/// already knows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trigger {
    /// The ordinary pass: whatever Slint's damage region says changed.
    Damage,
    /// The unconditional whole-frame repaint after an app exits.
    AppReturn,
    /// The same frame after a resident app PARKED, which is round 37's rule
    /// 3a: every row blitted and no flash.
    AppPark,
    /// The whole-frame repaint on a SIGUSR1 where the sleep cycle resumed.
    Resume,
    /// The same, where the device was turned.
    Orientation,
    /// The same, with neither: a forecast, and nothing to flash for.
    Weather,
    /// The hand-over card.
    Handover,
    /// The sleep card.
    Sleep,
}

/// Which screen was last put on the glass.
///
/// It is kept HERE rather than read off the UI at paint time because the
/// question is "what does the panel currently hold", and the only thing that
/// can answer it is what was last painted. `last_nav` in main.rs answers a
/// different question - what has the reader navigated to - and it moves at a
/// different moment in the pass.
#[derive(Default)]
pub struct Tracker {
    shown: Option<String>,
}

impl Tracker {
    pub fn new() -> Tracker {
        Tracker::default()
    }

    /// Has anything at all been on the glass yet?
    ///
    /// False until the first paint, which is what makes the first frame flash:
    /// the glass is carrying the splash. Round 38 asks it for a second reason
    /// - the pre-open of the current read waits for the launcher's own first
    /// frame, because seconds of another process parsing a book in front of
    /// the frame a reader has just pressed the power button for would be worse
    /// than a slow first open.
    pub fn has_painted(&self) -> bool {
        self.shown.is_some()
    }

    /// Classify one paint, and record the screen it puts up.
    ///
    /// Recording on EVERY trigger is what gives "exactly one full update per
    /// change": the card, the app return and the resume all set the screen
    /// they drew, so the ordinary pass that follows them sees no change and
    /// asks for a partial.
    pub fn paint(&mut self, screen: &str, trigger: Trigger) -> Reason {
        let reason = match trigger {
            Trigger::Handover => Reason::HandoverCard,
            Trigger::Sleep => Reason::SleepCard,
            Trigger::AppReturn => Reason::AppReturn,
            Trigger::AppPark => Reason::AppPark,
            Trigger::Resume => Reason::Resume,
            Trigger::Orientation => Reason::Orientation,
            // A forecast on a screen the reader has meanwhile walked away
            // from is a screen change first: the flash is owed to the page,
            // and the weather is riding on a repaint that had to happen.
            Trigger::Weather | Trigger::Damage => {
                if self.shown.is_none() {
                    Reason::FirstFrame
                } else if self.shown.as_deref() != Some(screen) {
                    Reason::ScreenChange
                } else if trigger == Trigger::Weather {
                    Reason::Weather
                } else {
                    Reason::InPage
                }
            }
        };
        // Allocating only when the screen really changed keeps this off the
        // hot path: an ordinary pass compares two strings and does nothing.
        if self.shown.as_deref() != Some(screen) {
            self.shown = Some(screen.to_string());
        }
        reason
    }
}

// --------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    fn gc16_full(r: Refresh) {
        assert_eq!(r.waveform, mxcfb::WAVEFORM_MODE_GC16);
        assert_eq!(r.mode, mxcfb::UPDATE_MODE_FULL);
        assert_eq!(r.region, Region::WholePanel);
        assert!(r.flashes());
    }

    #[test]
    fn every_screen_change_flashes_the_whole_panel() {
        // Rule 1, arm by arm. The list is exhaustive on purpose: a Reason
        // added later and left out of it would silently take the AUTO arm.
        for reason in [
            Reason::FirstFrame,
            Reason::ScreenChange,
            Reason::AppReturn,
            Reason::Resume,
            Reason::WakeClear,
            Reason::Orientation,
            Reason::HandoverCard,
            Reason::SleepCard,
        ] {
            gc16_full(for_reason(reason));
        }
    }

    #[test]
    fn nothing_inside_a_page_flashes() {
        // Rule 2. AUTO resolves to GL16 downstream, which is the no-flash
        // sixteen-level partial; what matters here is that neither of these
        // is a GC16 full.
        for reason in [Reason::InPage, Reason::Weather] {
            let r = for_reason(reason);
            assert_eq!(r.waveform, mxcfb::WAVEFORM_MODE_AUTO);
            assert_eq!(r.mode, mxcfb::UPDATE_MODE_PARTIAL);
            assert!(!r.flashes(), "{reason:?} would flash");
        }
        // Both follow the pixels actually painted; neither expands a widget
        // change into a whole-panel refresh.
        assert_eq!(for_reason(Reason::Weather).region, Region::Painted);
        assert_eq!(for_reason(Reason::InPage).region, Region::Painted);
        // ROUND 37 made a park the weather's answer; the glass came back
        // ghosted (5 September 2026), so a park is the app return's answer.
        assert_eq!(for_reason(Reason::AppPark).region, Region::WholePanel);
        // Since the ghosting seen on 5 September 2026 a park is refreshed like
        // any return: same waveform, same mode, same region.
        assert_eq!(for_reason(Reason::AppPark), for_reason(Reason::AppReturn));
    }

    #[test]
    fn a_two_level_paint_inside_a_page_is_du() {
        // Rule 3, and the whole of what it may touch.
        let inpage = for_reason(Reason::InPage).over_two_level_pixels();
        assert_eq!(inpage.waveform, mxcfb::WAVEFORM_MODE_DU);
        assert_eq!(inpage.mode, mxcfb::UPDATE_MODE_PARTIAL);
        assert_eq!(inpage.region, Region::Painted);
    }

    #[test]
    fn two_level_content_never_takes_the_flash_away_from_a_page_change() {
        // The keyboard band is two-level and covers most of the page, so a
        // screen change that lands on it must not be talked out of its flash.
        for reason in [
            Reason::FirstFrame,
            Reason::ScreenChange,
            Reason::AppReturn,
            Reason::Resume,
            Reason::WakeClear,
            Reason::Orientation,
            Reason::HandoverCard,
            Reason::SleepCard,
        ] {
            let r = for_reason(reason);
            assert_eq!(r.over_two_level_pixels(), r, "{reason:?} lost its flash");
        }
        // A weather update now follows its actual painted content. Only an
        // explicitly quantised region qualifies for DU, just like InPage;
        // Paint::frame never marks an entire frame as two-level.
        let wx = for_reason(Reason::Weather).over_two_level_pixels();
        assert_eq!(wx.waveform, mxcfb::WAVEFORM_MODE_DU);
        assert_eq!(wx.mode, mxcfb::UPDATE_MODE_PARTIAL);
        assert_eq!(wx.region, Region::Painted);
    }

    /// Reader round 8: the two eclipse waveforms, and the one rule that puts
    /// them on an update.
    #[test]
    fn an_inverted_page_asks_for_the_eclipse_waveforms() {
        // The numbering is the vendor's, cited in the constants' own comment.
        assert_eq!(WAVEFORM_MODE_GCK16, 9);
        assert_eq!(WAVEFORM_MODE_GLKW16, 10);

        // Rule 1 inverted: the flash becomes GCK16 and is still a full update
        // over the whole panel, and it is still a flash.
        for reason in [
            Reason::FirstFrame,
            Reason::ScreenChange,
            Reason::AppReturn,
            Reason::Resume,
            Reason::WakeClear,
            Reason::Orientation,
            Reason::HandoverCard,
            Reason::SleepCard,
        ] {
            let r = for_reason(reason).inverted();
            assert_eq!(r.waveform, WAVEFORM_MODE_GCK16, "{reason:?}");
            assert_eq!(r.mode, mxcfb::UPDATE_MODE_FULL);
            assert_eq!(r.region, Region::WholePanel);
            assert!(r.flashes(), "{reason:?} stopped being a flash when it went dark");
        }

        // Rule 2 inverted: the partial becomes GLKW16 and still does not
        // flash, which is the whole point of it.
        for reason in [Reason::InPage, Reason::Weather] {
            let r = for_reason(reason).inverted();
            assert_eq!(r.waveform, WAVEFORM_MODE_GLKW16, "{reason:?}");
            assert_eq!(r.mode, mxcfb::UPDATE_MODE_PARTIAL);
            assert!(!r.flashes(), "{reason:?} would flash");
        }
        // The region is untouched by the inversion in every arm.
        for reason in [Reason::InPage, Reason::Weather, Reason::ScreenChange] {
            assert_eq!(for_reason(reason).inverted().region, for_reason(reason).region);
        }

        // DU is left alone: two levels are two levels whichever way up they
        // are, and there is no eclipse DU to swap to.
        let du = for_reason(Reason::InPage).over_two_level_pixels();
        assert_eq!(du.waveform, mxcfb::WAVEFORM_MODE_DU);
        assert_eq!(du.inverted().waveform, mxcfb::WAVEFORM_MODE_DU);

        // And it is not an involution: asking twice is asking once, because
        // GCK16 has no light-mode partner to go back to. The reader never
        // does, and this says so rather than leaving it to be discovered.
        let once = for_reason(Reason::ScreenChange).inverted();
        assert_eq!(once.inverted(), once);
    }

    #[test]
    fn the_first_frame_is_a_flash_and_the_second_one_is_not() {
        // The glass is carrying the splash when the launcher starts, so the
        // first frame is owed a clean whatever screen it is.
        let mut t = Tracker::new();
        assert_eq!(t.paint("home", Trigger::Damage), Reason::FirstFrame);
        assert!(for_reason(Reason::FirstFrame).flashes());
        assert_eq!(t.paint("home", Trigger::Damage), Reason::InPage);
        assert_eq!(t.paint("home", Trigger::Damage), Reason::InPage);
    }

    #[test]
    fn exactly_one_flash_per_screen_change() {
        // The property the round is for: walk the four pages the owner named,
        // and count the flashes. One per arrival, none for sitting still.
        let mut t = Tracker::new();
        let mut flashes = 0;
        let walk = [
            "home", "home", "home", // the first frame and two idle passes
            "library", "library", // an arrival and a scroll
            "apps", "apps", "apps", "settings", "settings", "home",
        ];
        for screen in walk {
            if for_reason(t.paint(screen, Trigger::Damage)).flashes() {
                flashes += 1;
            }
        }
        // home (first frame), library, apps, settings, home: five.
        assert_eq!(flashes, 5);
    }

    #[test]
    fn back_navigation_is_a_screen_change_like_any_other() {
        // Down into a sub page and back out. Both directions are a change,
        // because both replace the page on the glass.
        let mut t = Tracker::new();
        t.paint("settings", Trigger::Damage);
        assert_eq!(t.paint("wifi", Trigger::Damage), Reason::ScreenChange);
        assert_eq!(t.paint("settings", Trigger::Damage), Reason::ScreenChange);
    }

    #[test]
    fn a_forecast_does_not_flash_the_page_the_reader_is_on() {
        let mut t = Tracker::new();
        t.paint("home", Trigger::Damage);
        let r = for_reason(t.paint("home", Trigger::Weather));
        assert_eq!(r, for_reason(Reason::Weather));
        assert!(!r.flashes());
        // Twice, because the fetcher signals whenever what it wrote differs
        // from what was there, and two forecasts in a row must cost two
        // partials rather than a flash.
        assert!(!for_reason(t.paint("home", Trigger::Weather)).flashes());
    }

    #[test]
    fn a_resume_and_a_turn_flash_even_though_the_screen_did_not_change() {
        let mut t = Tracker::new();
        t.paint("home", Trigger::Damage);
        assert_eq!(t.paint("home", Trigger::Resume), Reason::Resume);
        assert_eq!(t.paint("home", Trigger::Orientation), Reason::Orientation);
        assert!(for_reason(t.paint("home", Trigger::Resume)).flashes());
    }

    #[test]
    fn the_card_and_the_return_are_one_flash_each_and_the_pass_after_is_not() {
        // The whole launch round trip, in the order main.rs runs it. This is
        // the "check that the first paint after the reopen is the full GC16"
        // property, and the pass that follows it must NOT be a second one.
        let mut t = Tracker::new();
        t.paint("home", Trigger::Damage); // the first frame
        assert!(for_reason(t.paint("handover", Trigger::Handover)).flashes());
        // launch() consumes the panel here and a fresh one comes back.
        assert!(for_reason(t.paint("home", Trigger::AppReturn)).flashes());
        // And the ordinary pass that follows the return repaints nothing new.
        assert_eq!(t.paint("home", Trigger::Damage), Reason::InPage);
    }

    #[test]
    fn a_sleep_cycle_flashes_the_card_and_flashes_the_page_back() {
        let mut t = Tracker::new();
        t.paint("library", Trigger::Damage);
        assert!(for_reason(t.paint("sleep", Trigger::Sleep)).flashes());
        // pm resumes, main.rs routes back to the screen the reader left, and
        // the repaint is a resume - which would flash on the screen change
        // alone, and flashes on its own account too.
        assert_eq!(t.paint("library", Trigger::Resume), Reason::Resume);
        assert_eq!(t.paint("library", Trigger::Damage), Reason::InPage);
    }

    #[test]
    fn a_forecast_that_arrives_on_a_page_the_reader_has_left_is_a_screen_change() {
        // The one place the two triggers meet. The repaint is owed to the new
        // page, and the page is owed its flash; the weather is riding on it.
        let mut t = Tracker::new();
        t.paint("home", Trigger::Damage);
        assert_eq!(t.paint("settings", Trigger::Weather), Reason::ScreenChange);
    }

    // --- round 14k: the wake -------------------------------------------------

    #[test]
    fn the_wakes_white_pass_is_the_same_drive_as_the_page_that_follows_it() {
        // The point of WakeClear being a reason rather than a flag: it is
        // named separately and driven identically, so a build that switches it
        // on sends two updates that differ only in what is in the mapping.
        assert_eq!(for_reason(Reason::WakeClear), for_reason(Reason::Resume));
        gc16_full(for_reason(Reason::WakeClear));
        // And it inverts with the rest of rule 1, because the reader's Dark
        // Mode is on the same resume path.
        assert_eq!(
            for_reason(Reason::WakeClear).inverted().waveform,
            WAVEFORM_MODE_GCK16
        );
    }

    #[test]
    fn this_build_wakes_in_one_pass_and_says_so_in_the_words_the_log_uses() {
        // The default, asserted rather than described: DEVIATIONS 248's rule
        // that a FULL update drives every pixel of its rect regardless is what
        // makes the second pass unnecessary, and the constant's own comment
        // carries the argument. A round that switches it on changes this
        // assertion in the same commit, which is the point of having it.
        assert!(!WAKE_CLEARS_FIRST, "the wake is one pass on this build");
        assert_eq!(
            wake_frame_words(),
            "one GC16 full over what the sleep left on the glass"
        );
        // The words come from the constant and nowhere else, so the launcher
        // and the reader cannot describe the same frame differently.
        assert_eq!(
            wake_frame_words().contains("two passes"),
            WAKE_CLEARS_FIRST
        );
    }

    #[test]
    fn the_fold_window_is_two_seconds() {
        // Item 4's number, in one place so the loop and the hit test read the
        // same one. The burst it covers is in the constant's own comment.
        assert_eq!(WAKE_FOLD.as_millis(), 2_000);
    }

    #[test]
    fn a_daemons_signal_inside_the_wake_is_folded_and_the_same_signal_after_it_is_not() {
        use std::time::Duration;
        let inside = Some(Duration::from_millis(1_999));
        let outside = Some(Duration::from_millis(2_000));

        // The case this exists for: the weather daemon comes back with the
        // device and signals half a second after the wake's frame.
        assert!(folds_into_the_wake(Some(Duration::from_millis(500)), Trigger::Weather, false));
        assert!(folds_into_the_wake(inside, Trigger::Weather, false));
        // The boundary is exclusive, so exactly two seconds is outside.
        assert!(!folds_into_the_wake(outside, Trigger::Weather, false));
        assert!(!folds_into_the_wake(
            Some(Duration::from_secs(600)),
            Trigger::Weather,
            false
        ));
        // A launcher that has never woken folds nothing at all.
        assert!(!folds_into_the_wake(None, Trigger::Weather, false));

        // The orientation daemon re-reads the accelerometer on a wake and
        // signals whatever it finds. A reading that moved nothing is folded.
        assert!(folds_into_the_wake(inside, Trigger::Weather, false));
        // A turn that really reshaped the window is NOT, at any distance.
        assert!(!folds_into_the_wake(inside, Trigger::Weather, true));
        assert!(!folds_into_the_wake(inside, Trigger::Orientation, true));
        assert!(!folds_into_the_wake(inside, Trigger::Orientation, false));

        // And a second resume inside the window owes its own frame: the
        // device slept and woke again.
        assert!(!folds_into_the_wake(inside, Trigger::Resume, false));
    }

    // Round 14m: the return's own fold is the wake's rule measured from the
    // launch site's frame. The width is shared on purpose, so a change to one
    // window is a change to both and the bench sees it in one place.
    #[test]
    fn a_park_signal_inside_the_return_window_is_folded() {
        use std::time::Duration;
        assert_eq!(RETURN_FOLD, WAKE_FOLD);
        let inside = Some(RETURN_FOLD - Duration::from_millis(1));
        let outside = Some(RETURN_FOLD);
        // The reader's park signal, 144 ms behind the launch site's paint.
        assert!(folds_into_the_return(Some(Duration::from_millis(144)), Trigger::Weather, false));
        assert!(folds_into_the_return(inside, Trigger::Weather, false));
        assert!(!folds_into_the_return(outside, Trigger::Weather, false));
        // No return has happened on this launcher yet.
        assert!(!folds_into_the_return(None, Trigger::Weather, false));
        // A resume in the window is a wake and keeps its frame; a turn that
        // moved the panel keeps its frame.
        assert!(!folds_into_the_return(inside, Trigger::Resume, false));
        assert!(!folds_into_the_return(inside, Trigger::Weather, true));
        assert!(!folds_into_the_return(inside, Trigger::Orientation, false));
    }
}

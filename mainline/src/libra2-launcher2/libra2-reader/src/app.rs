//! The reader itself: the loop, the window, the sub-commands and every route
//! between them.
//!
//! # Why it is a module rather than the crate root
//!
//! Because it speaks to the engine, and the engine is behind the `reader`
//! feature. `cargo test -p libra2-reader` on a machine with no engine prefix
//! has to compile and run the reader's pure half - which is what
//! `libra2-reader/tests/reader-pure.rs` has always been about - and a crate root cannot be
//! put behind a feature. The root is the module list; this is the program.
//!
//! `use crate::*;` below is what makes that a move rather than a rewrite:
//! every module name this file uses is re-exported at the crate root, exactly
//! where it was when this file WAS the root.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};

// Every module of this crate, under the bare names this file has always used
// them by. See the head.
use crate::*;

/// The panel, named the same way the launcher names it. The contract hands it
/// over in `LIBRA2_FB` and both must mean the same node, or the handover in
/// `panel.rs` lets go of one thing and this opens another.
const FB_PATH: &str = "/dev/fb0";

/// The release file, for the one field the clock needs: when this system was
/// made. `clock::bar_text` refuses to name a time on a device whose RTC reads
/// earlier than its own software, which is the state a fresh Libra 2 is in.
const RELEASE_FILE: &str = "/etc/libra2-linux-release";

/// There was no book to open.
const EXIT_NO_BOOK: i32 = 2;
/// Anything else went wrong, and the line above says what.
const EXIT_FAILED: i32 = 1;

/// The word on the search board's commit key, which is stock's own (IMG_2497).
const COMMIT_WORD: &str = "Go";

/// Where in the book to land, from the launcher (round 21).
///
/// The contract's own name for it, spelled here and in `libra2-launcher/src/lib.rs` and
/// nowhere else. It is an ENVIRONMENT VARIABLE as well as a key in the
/// residency open file for one reason: a cold start never reads that file,
/// and every row of Home's menu has to work on a device whose reader is not
/// already parked. `docs/apps.md` section 4 carries both.
const OPEN_TO_VAR: &str = "LIBRA2_OPEN_TO";

/// The launch variable that says "open this book but draw nothing until you
/// are asked" (round 38, `docs/apps.md` section 4a).
///
/// One word in the environment and not a key in the open file, for round 21's
/// own reason said the other way round: this is a fact about a START and never
/// about a resume, so the only place it could be read is the environment a
/// start is given. It is spelled here and in the launcher's `pre_open` and
/// nowhere else.
const PARKED_VAR: &str = "LIBRA2_START_PARKED";

/// What a pre-opened reader runs at until somebody taps.
///
/// 19 is the lowest priority Linux has. The pre-open is seconds of parsing and
/// laying out on a single 1 GHz core, started the moment Home's first frame is
/// on the glass, and the one thing it must never do is make the screen in
/// front of a reader worse than it was before this round. At nice 19 it gets
/// what nothing else wants and no more; on a device sitting on Home doing
/// nothing, that is the whole core.
///
/// It is given back the instant the book is tapped, because from that moment
/// somebody IS waiting. Setting a priority back down needs privilege, which
/// this process has: the launcher is init's respawn child and runs as root, so
/// the reader it starts does too. A device where that is not true says so and
/// carries on slowly rather than refusing to open the book.
const PREOPEN_NICE: i32 = 19;

/// How long the loop waits for a finger before waking to look around.
///
/// A minute, where the launcher's own wait is a quarter of a second. The
/// launcher has a clock on its screen and a keyboard that has to un-highlight;
/// a page of a book has nothing that changes on its own, so every wake between
/// two page turns is a wake that costs battery for nothing. The timeout is not
/// a poll interval: a key or a finger wakes this immediately, and so does a
/// signal, because the handler below is installed WITHOUT `SA_RESTART` on
/// purpose so that a `SIGTERM` returns from `poll` rather than resuming it.
const IDLE_WAIT_MS: i32 = 60_000;

/// How long a finger has to stay on one of the slider's end buttons before the
/// button starts repeating, and how fast it repeats once it has.
///
/// OURS, and said so: no frame in the survey is two frames, so nothing in
/// `~/Downloads/kobostockui/reader2/png/` can be measured for a rate. Half a
/// second is the wait every repeating key on every keyboard has, and five
/// pages a second is fast enough to cross a chapter and slow enough that a
/// finger lifted a moment late has not crossed two.
const SCRUB_HOLD_MS: u64 = 500;
const SCRUB_REPEAT_MS: u64 = 200;

/// Where a release is dispatched when the gesture turned out to be a swipe.
///
/// Off the panel, so the scene gets its press back and nothing is clicked:
/// `libra2-launcher/src/lib.rs` does the same with the same reason written out. It is a
/// coordinate no element contains rather than a negative one, because
/// `dispatch` speaks in surface coordinates and those are unsigned.
const OFF_PANEL: usize = 100_000;

/// The same wait while the rotation is set to Auto rotate.
///
/// The orientation daemon publishes to a file and sends SIGUSR1 to THE
/// LAUNCHER, whose pid it knows (`docs/plans/round-8d-orientation.md`). It
/// does not know ours, so a reader following the device has to look at the
/// file. It is only paid while Auto rotate is the choice AND a daemon is
/// publishing: a locked orientation goes back to the minute above.
///
/// ROUND 58 SPENDS IT OUT OF THE TURN'S OWN BUDGET, which is why the value
/// lives in `libra2-reader/src/turn.rs` and not here: the look is the reader's whole
/// latency in front of the first frame, and `turn::frame_budget_ms` is what is
/// left of the brief's 600 ms for the frame itself. It was 500 from round 4 to
/// round 58, and 500 left 100 ms for a frame that costs about 260 ms on this
/// device.
const AUTO_ROTATE_WAIT_MS: i32 = turn::POLL_MS;

// ---------------------------------------------------------------------------
// leaving

/// Set by the signal handler, read by the loop.
static STOPPING: AtomicBool = AtomicBool::new(false);

/// SIGUSR1: give up the panel and wait (docs/apps.md section 4a).
static PARKING: AtomicBool = AtomicBool::new(false);

/// SIGUSR2: take the panel back and open what the open file says.
static WAKING: AtomicBool = AtomicBool::new(false);

/// The handler: a store and a return, because that is all a signal handler may
/// safely do. Saving the position reaches the engine, the allocator and the
/// filesystem, none of which is re-entrant, so it happens in the loop.
extern "C" fn on_stop(_sig: libc::c_int) {
    STOPPING.store(true, Ordering::SeqCst);
}

extern "C" fn on_park(_sig: libc::c_int) {
    PARKING.store(true, Ordering::SeqCst);
}

extern "C" fn on_wake(_sig: libc::c_int) {
    WAKING.store(true, Ordering::SeqCst);
}

/// Ask to be told about the three signals that mean "stop now".
///
/// `sa_flags` is ZERO, which is the one thing to notice here. `main.rs` uses
/// `SA_RESTART` for its own handlers so that a signal arriving mid-`poll` does
/// not surface as an `EINTR` its input layer would log. This wants the
/// opposite: the loop below spends its life blocked in `poll` for up to a
/// minute, and a restarted `poll` would swallow the signal and leave the
/// reader running with a page nobody is looking at. Without the flag the wait
/// ends, the loop comes round, sees the flag, saves the page and exits.
///
/// It matters because the page-turn probe kills this reader rather than asking
/// it politely to close, and a probe run must not cost the reader their place.
/// Put this process at `nice`, and say so if the kernel refuses.
///
/// Round 38's pre-open runs at [`PREOPEN_NICE`] and comes back to 0 when the
/// book is tapped. Lowering the number needs `CAP_SYS_NICE`, which this
/// process has because the launcher runs as init's respawn child; a device
/// where it does not gets a reader that opens at the wrong priority and says
/// which, rather than one that refuses to open the book.
fn renice(nice: i32) {
    // SAFETY: setpriority with PRIO_PROCESS and a `who` of 0 is this process,
    // and the value is checked by the kernel.
    let rc = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, nice) };
    if rc != 0 {
        say!(
            "libra2-reader: the kernel would not put this process at nice {nice}: {}. It \
             carries on at whatever it was.",
            std::io::Error::last_os_error()
        );
    }
}

fn install_stop_signals() -> bool {
    let mut ready=true;
    // ROUND 9 ADDED TWO, and they are why the flag argument above matters even
    // more than it did. SIGUSR1 is "give up the panel and wait" and SIGUSR2 is
    // "take it back and open this"; both arrive while this process is blocked
    // in `poll` for up to a minute, and a restarted `poll` would swallow them.
    //
    // Their DEFAULT DISPOSITION IS TO KILL THE PROCESS, which is the whole
    // reason a resident app has to say `resident=yes` in its manifest before
    // the launcher will send it either: a launcher that signalled an app that
    // had never heard of residency would kill it, and the reader would watch
    // their book vanish.
    for (sig, handler) in [
        (libc::SIGTERM, on_stop as extern "C" fn(libc::c_int)),
        (libc::SIGINT, on_stop as extern "C" fn(libc::c_int)),
        (libc::SIGHUP, on_stop as extern "C" fn(libc::c_int)),
        (libc::SIGUSR1, on_park as extern "C" fn(libc::c_int)),
        (libc::SIGUSR2, on_wake as extern "C" fn(libc::c_int)),
    ] {
        // SAFETY: sigaction is zeroed and then filled, which is the supported
        // way to get an empty mask without naming the platform's layout.
        unsafe {
            let mut act: libc::sigaction = std::mem::zeroed();
            // Through the function POINTER type rather than straight to an
            // integer: casting a function item to a usize in one step is a
            // lint of its own now, and the two-step cast says what is meant.
            act.sa_sigaction = handler as usize;
            act.sa_flags = 0;
            libc::sigemptyset(&mut act.sa_mask);
            if libc::sigaction(sig, &act, std::ptr::null_mut()) != 0 {
                ready=false;
                say!(
                    "libra2-reader: could not install the handler for signal {sig}: {}. A \
                     kill will not save the page.",
                    std::io::Error::last_os_error()
                );
            }
        }
    }
    ready
}

fn stopping() -> bool {
    STOPPING.load(Ordering::SeqCst)
}

/// Has the launcher asked for the panel back? Taken rather than read, so one
/// signal is one park.
fn parking() -> bool {
    PARKING.swap(false, Ordering::SeqCst)
}

/// Has the launcher asked for the page back? Taken for `parking`'s reason.
fn waking() -> bool {
    WAKING.swap(false, Ordering::SeqCst)
}

/// How long the parked reader sleeps between looks for a wake.
///
/// A quarter of a second, which is the launcher's own wait and
/// `panel::RESIDENT_POLL`. The signal interrupts this sleep, so a resume is
/// answered the moment it is asked for; this is the backstop against a SIGUSR2
/// delivered in the window between the flag being taken and the sleep
/// beginning, which would otherwise be a reader parked for ever.
const PARKED_POLL_MS: i32 = 250;

/// How much the distance between two fingers has to change for one step of the
/// font size.
///
/// A twentieth of where the gesture started. `typography::SIZE_STEPS` is 24,
/// so a pinch that doubles the distance walks 20 of them and one that halves
/// it walks 10 the other way; the asymmetry is the hand's rather than a
/// choice, because fingers open much further than they close.
const PINCH_STEP: f32 = 0.05;

/// How long a gap between two spans ends the gesture.
///
/// This panel reports a moving contact at tens of hertz, so a third of a
/// second with nothing is two fingers that have left the glass. It matters
/// because the second contact's lift is not always announced - a protocol-A
/// driver says it by not mentioning the finger - and a gesture that stayed
/// armed would take its next span as a continuation of the last one and jump
/// the font size.
const PINCH_GAP_MS: u128 = 300;

/// How much of the book's digest names a screenshot (round 20).
///
/// The launcher's shots are named after the page they were taken on and a
/// book has no page name, so the reader's are named after the book: the front
/// of the same digest `libra2-ui/src/store.rs` names the position file with, so a
/// shot and the state behind it are found by the same twelve characters.
/// Twelve because it has to be a name a person can copy and still be the one
/// book on a card of thousands.
const SHOT_DIGEST: usize = 12;

// ---------------------------------------------------------------------------
// the platform

/// The one window this binary has, handed to Slint.
///
/// `cursor_flash_cycle` is ZERO, and it is the same answer `main.rs` and the
/// preview harness give for the same reason: Slint's default is a one second
/// visible-hidden-visible caret cycle, and on an EPDC a blink is a refresh
/// twice a second for no information at all. This reader has no field to type
/// in and would not notice, and the answer is here anyway so that all three
/// binaries build the same scene.
struct ReaderPlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for ReaderPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> std::time::Duration {
        self.start.elapsed()
    }
    fn cursor_flash_cycle(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

// ---------------------------------------------------------------------------
// what a tap asked for

/// One thing the reader has been asked to do, recorded by a Slint callback and
/// performed by the loop.
///
/// A QUEUE AND NOT A CLOSURE THAT ACTS, which is `main.rs`'s own arrangement
/// and its own reason: a callback runs inside the renderer's own call stack,
/// and turning a page from in there would reach the engine, reallocate the
/// page image and re-enter the window while it is mid-frame. So a callback
/// records what was asked and the loop below does it.
#[derive(Clone, PartialEq, Debug)]
enum Act {
    /// A finger landed on the page: where it went down and where it came up,
    /// so `zones::is_tap` can decide whether it was a tap at all.
    PageTap((usize, usize), (usize, usize)),
    Back,
    Icon(String),
    Rotate(String),
    Dismiss,
    Drag(usize),
    /// A finger coming off the slider at `Some(x)`, or the scrub card being
    /// accepted with `None` - a tap on the card or on the page it stands over.
    /// One act, because it is one answer: go to the page the card is showing.
    Release(Option<usize>),
    BackToPage,
    Light(f32, f32),
    // --- reader round 5 ----------------------------------------------------
    /// A finger on one of the Aa panel's three tracks: the control's own key
    /// and where the finger is.
    PanelDrag(String, usize),
    /// Its minus or its plus, which is a step either way.
    PanelNudge(String, i32),
    Justify(i32),
    FaceList,
    FaceChosen(usize),
    FacePaged,
    AdvancedOpen,
    AdvancedClose,
    AdvancedRevert,
    AdvancedApply,
    AdvancedDrag(String, usize),
    AdvancedNudge(String, i32),
    /// The Advanced sheet's own face box, and a row of the list it drops
    /// (reader round 10c). Its own two acts because what they move is the
    /// DRAFT: `FaceList` and `FaceChosen` write the book's record and the
    /// device's, and these two write nothing until Apply.
    AdvFaceList,
    AdvFaceChosen(usize),
    // --- round 56 ----------------------------------------------------------
    /// The `Margins:` label was pressed, which opens the Margins sheet, and
    /// its X, which closes it.
    MarginsSheetOpen,
    MarginsSheetClose,
    /// One of its two cells: the vertical box this book is set in.
    Vertical(i32),
    // --- reader round 6 ----------------------------------------------------
    /// One of the footer's three controls opened a sheet.
    SheetOpen(sheets::Sheet),
    SheetClose,
    TabChosen(String),
    /// A page of whichever list is showing, BY NUMBER (round 36). The bar's
    /// chevrons, its track and its thumb all name a page; a swipe and a page
    /// key add their step to the page showing before they get here, so there
    /// is one code path into a list's page wherever the ask came from.
    SheetPaged(usize),
    TocPicked(usize),
    AnnotPicked(usize),
    ResultPicked(usize),
    SearchEdit,
    MenuOpened(String),
    MenuPicked(usize),
    /// A key of the search sheet's board, by its index in the layout.
    Key(i32),
    RecentPicked(usize),
    HistoryCleared,
    /// A page of a long dictionary entry, by number, for `SheetPaged`'s
    /// reason.
    DictPaged(usize),
    DictClose,
    WikiClose,
    WikiMore,
    WikiStep(i32),
    // --- reader round 12 ---------------------------------------------------
    /// The one row at the foot of the note card: `Go to note`, or `Back`.
    NoteCardAct,
    /// A tap anywhere off it.
    NoteCardClose,
    /// A finger on the card itself, both ends of it, so a swipe can page a
    /// note too long for one card.
    NoteCardTap((usize, usize), (usize, usize)),
    /// A bar icon pressed and released, with the moment it happened, so the
    /// loop can tell a long press from a tap. See `view::is_long_press`.
    IconTouched(String, bool, Instant),
    // --- reader round 7 ----------------------------------------------------
    /// A finger on the PAGE, down and then up, with the point and the moment.
    /// The same shape as `IconTouched` and for the same reason: the scene owns
    /// the box and this binary owns the clock.
    PageTouched(bool, usize, usize, Instant),
    /// A selection handle being dragged: the start one or the end one, and
    /// where the finger is now.
    HandleDragged(bool, usize, usize),
    /// A row of the popup, by its index in the menu showing.
    PopupPicked(usize),
    PopupDismissed,
    /// The confirmation: true for `Continue`.
    AskAnswered(bool),
    NoteClosed,
    /// A chevron tab beside the scrub card: -1 back a page and 1 on.
    CardStepped(i32),
    /// One of the slider's two end buttons: the finger landing or lifting, and
    /// -1 for `|<` or 1 for `>|`.
    SliderEnd(bool, i32, Instant),
    /// The top right corner of the page.
    BookmarkToggled,
    // --- reader round 8 ----------------------------------------------------
    SettingsClose,
    /// A page of the Reading settings sheet, by number.
    SettingsPaged(usize),
    SettingsRow(String),
    SettingsMenuPicked(usize),
    SettingsCell(usize),
    SettingsSegment(usize),
    MorePicked(usize),
    DetailsClose,
    DetailsTab(String),
    DetailsPaged(i32),
    DetailsReadNow,
    DetailsMore,
    StatsClose,
}

type Queue = Rc<RefCell<VecDeque<Act>>>;

fn wire(win: &readerui::ReaderWindow, queue: &Queue) {
    // The page's own thirds. The tap test stays in Rust, in round 3's
    // `zones::is_tap`, rather than becoming whatever a Slint TouchArea counts
    // as a click: a swipe across a page is not a page turn, and that rule was
    // measured on the unit.
    {
        let q = queue.clone();
        win.on_page_tapped(move |dx, dy, ux, uy| {
            q.borrow_mut().push_back(Act::PageTap(
                (dx.max(0.0) as usize, dy.max(0.0) as usize),
                (ux.max(0.0) as usize, uy.max(0.0) as usize),
            ));
        });
    }
    {
        let q = queue.clone();
        win.on_back_pressed(move || q.borrow_mut().push_back(Act::Back));
    }
    {
        let q = queue.clone();
        win.on_icon_pressed(move |name| {
            q.borrow_mut().push_back(Act::Icon(name.to_string()));
        });
    }
    {
        let q = queue.clone();
        win.on_rotate_chosen(move |name| {
            q.borrow_mut().push_back(Act::Rotate(name.to_string()));
        });
    }
    {
        let q = queue.clone();
        win.on_panel_dismissed(move || q.borrow_mut().push_back(Act::Dismiss));
    }
    {
        let q = queue.clone();
        win.on_slider_dragged(move |x| {
            q.borrow_mut().push_back(Act::Drag(x.max(0.0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_slider_released(move |x| {
            q.borrow_mut().push_back(Act::Release(Some(x.max(0.0) as usize)));
        });
    }
    {
        let q = queue.clone();
        win.on_back_to_page_pressed(move || q.borrow_mut().push_back(Act::BackToPage));
    }
    {
        let q = queue.clone();
        win.on_list_pressed(move || {
            q.borrow_mut().push_back(Act::SheetOpen(sheets::Sheet::Toc));
        });
    }
    {
        let q = queue.clone();
        win.on_annotations_pressed(move || {
            q.borrow_mut().push_back(Act::SheetOpen(sheets::Sheet::Annot));
        });
    }
    {
        let q = queue.clone();
        win.on_search_pressed(move || {
            q.borrow_mut().push_back(Act::SheetOpen(sheets::Sheet::Search));
        });
    }
    {
        let q = queue.clone();
        win.on_light_changed(move |b, w| q.borrow_mut().push_back(Act::Light(b, w)));
    }
    // --- reader round 5 ------------------------------------------------------
    {
        let q = queue.clone();
        win.on_panel_dragged(move |name, x| {
            q.borrow_mut().push_back(Act::PanelDrag(name.to_string(), x.max(0.0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_panel_nudged(move |name, d| {
            q.borrow_mut().push_back(Act::PanelNudge(name.to_string(), d));
        });
    }
    {
        let q = queue.clone();
        win.on_justify_chosen(move |cell| q.borrow_mut().push_back(Act::Justify(cell)));
    }
    {
        let q = queue.clone();
        win.on_face_list_toggled(move || q.borrow_mut().push_back(Act::FaceList));
    }
    {
        let q = queue.clone();
        win.on_face_chosen(move |i| {
            q.borrow_mut().push_back(Act::FaceChosen(i.max(0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_face_list_paged(move || q.borrow_mut().push_back(Act::FacePaged));
    }
    {
        let q = queue.clone();
        win.on_advanced_opened(move || q.borrow_mut().push_back(Act::AdvancedOpen));
    }
    {
        let q = queue.clone();
        win.on_advanced_closed(move || q.borrow_mut().push_back(Act::AdvancedClose));
    }
    {
        let q = queue.clone();
        win.on_advanced_reverted(move || q.borrow_mut().push_back(Act::AdvancedRevert));
    }
    {
        let q = queue.clone();
        win.on_advanced_applied(move || q.borrow_mut().push_back(Act::AdvancedApply));
    }
    {
        let q = queue.clone();
        win.on_advanced_dragged(move |name, x| {
            q.borrow_mut().push_back(Act::AdvancedDrag(name.to_string(), x.max(0.0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_advanced_nudged(move |name, d| {
            q.borrow_mut().push_back(Act::AdvancedNudge(name.to_string(), d));
        });
    }
    {
        let q = queue.clone();
        win.on_margins_sheet_opened(move || q.borrow_mut().push_back(Act::MarginsSheetOpen));
    }
    {
        let q = queue.clone();
        win.on_margins_sheet_closed(move || q.borrow_mut().push_back(Act::MarginsSheetClose));
    }
    {
        let q = queue.clone();
        win.on_vertical_chosen(move |cell| q.borrow_mut().push_back(Act::Vertical(cell)));
    }
    {
        let q = queue.clone();
        win.on_advanced_face_list_toggled(move || q.borrow_mut().push_back(Act::AdvFaceList));
    }
    {
        let q = queue.clone();
        win.on_advanced_face_chosen(move |i| {
            q.borrow_mut().push_back(Act::AdvFaceChosen(i.max(0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_icon_touched(move |name, down| {
            q.borrow_mut().push_back(Act::IconTouched(name.to_string(), down, Instant::now()));
        });
    }
    // --- reader round 6 ------------------------------------------------------
    {
        let q = queue.clone();
        win.on_sheet_closed(move || q.borrow_mut().push_back(Act::SheetClose));
    }
    {
        let q = queue.clone();
        win.on_tab_chosen(move |name| {
            q.borrow_mut().push_back(Act::TabChosen(name.to_string()));
        });
    }
    {
        let q = queue.clone();
        win.on_sheet_paged(move |p| q.borrow_mut().push_back(Act::SheetPaged(p.max(0) as usize)));
    }
    {
        let q = queue.clone();
        win.on_toc_picked(move |i| {
            q.borrow_mut().push_back(Act::TocPicked(i.max(0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_annot_picked(move |i| {
            q.borrow_mut().push_back(Act::AnnotPicked(i.max(0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_search_edit(move || q.borrow_mut().push_back(Act::SearchEdit));
    }
    {
        let q = queue.clone();
        win.on_result_picked(move |i| {
            q.borrow_mut().push_back(Act::ResultPicked(i.max(0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_annot_menu_opened(move |name| {
            q.borrow_mut().push_back(Act::MenuOpened(name.to_string()));
        });
    }
    {
        let q = queue.clone();
        win.on_annot_menu_picked(move |i| {
            q.borrow_mut().push_back(Act::MenuPicked(i.max(0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_key_tapped(move |i| q.borrow_mut().push_back(Act::Key(i)));
    }
    {
        let q = queue.clone();
        win.on_recent_picked(move |i| {
            q.borrow_mut().push_back(Act::RecentPicked(i.max(0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_history_cleared(move || q.borrow_mut().push_back(Act::HistoryCleared));
    }
    {
        let q = queue.clone();
        win.on_wiki_closed(move || q.borrow_mut().push_back(Act::WikiClose));
    }
    {
        let q = queue.clone();
        win.on_wiki_more(move || q.borrow_mut().push_back(Act::WikiMore));
    }
    {
        let q = queue.clone();
        win.on_wiki_stepped(move |by| q.borrow_mut().push_back(Act::WikiStep(by)));
    }
    {
        let q = queue.clone();
        win.on_dict_paged(move |p| q.borrow_mut().push_back(Act::DictPaged(p.max(0) as usize)));
    }
    {
        let q = queue.clone();
        win.on_dict_closed(move || q.borrow_mut().push_back(Act::DictClose));
    }
    // --- reader round 12 -----------------------------------------------------
    {
        let q = queue.clone();
        win.on_note_card_acted(move || q.borrow_mut().push_back(Act::NoteCardAct));
    }
    {
        let q = queue.clone();
        win.on_note_card_dismissed(move || q.borrow_mut().push_back(Act::NoteCardClose));
    }
    {
        let q = queue.clone();
        win.on_note_card_tapped(move |dx, dy, ux, uy| {
            q.borrow_mut().push_back(Act::NoteCardTap(
                (dx.max(0.0) as usize, dy.max(0.0) as usize),
                (ux.max(0.0) as usize, uy.max(0.0) as usize),
            ));
        });
    }
    // --- reader round 7 ------------------------------------------------------
    {
        let q = queue.clone();
        win.on_page_touched(move |down, x, y| {
            q.borrow_mut().push_back(Act::PageTouched(
                down,
                x.max(0.0) as usize,
                y.max(0.0) as usize,
                Instant::now(),
            ));
        });
    }
    {
        let q = queue.clone();
        win.on_handle_dragged(move |start, x, y| {
            q.borrow_mut().push_back(Act::HandleDragged(
                start,
                x.max(0.0) as usize,
                y.max(0.0) as usize,
            ));
        });
    }
    {
        let q = queue.clone();
        win.on_popup_picked(move |i| {
            q.borrow_mut().push_back(Act::PopupPicked(i.max(0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_popup_dismissed(move || q.borrow_mut().push_back(Act::PopupDismissed));
    }
    {
        let q = queue.clone();
        win.on_ask_answered(move |yes| q.borrow_mut().push_back(Act::AskAnswered(yes)));
    }
    {
        let q = queue.clone();
        win.on_note_closed(move || q.borrow_mut().push_back(Act::NoteClosed));
    }
    {
        let q = queue.clone();
        win.on_card_stepped(move |d| q.borrow_mut().push_back(Act::CardStepped(d)));
    }
    {
        let q = queue.clone();
        win.on_slider_end(move |down, which| {
            q.borrow_mut().push_back(Act::SliderEnd(down, which, Instant::now()));
        });
    }
    {
        let q = queue.clone();
        win.on_card_released(move || q.borrow_mut().push_back(Act::Release(None)));
    }
    {
        let q = queue.clone();
        win.on_bookmark_toggled(move || q.borrow_mut().push_back(Act::BookmarkToggled));
    }
    // --- reader round 8 ------------------------------------------------------
    {
        let q = queue.clone();
        win.on_settings_closed(move || q.borrow_mut().push_back(Act::SettingsClose));
    }
    {
        let q = queue.clone();
        win.on_settings_paged(move |p| {
            q.borrow_mut().push_back(Act::SettingsPaged(p.max(0) as usize))
        });
    }
    {
        let q = queue.clone();
        win.on_settings_row_pressed(move |key| {
            q.borrow_mut().push_back(Act::SettingsRow(key.to_string()));
        });
    }
    {
        let q = queue.clone();
        win.on_settings_menu_picked(move |i| {
            q.borrow_mut().push_back(Act::SettingsMenuPicked(i.max(0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_settings_cell_chosen(move |i| {
            q.borrow_mut().push_back(Act::SettingsCell(i.max(0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_settings_segment_chosen(move |i| {
            q.borrow_mut().push_back(Act::SettingsSegment(i.max(0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_more_picked(move |i| {
            q.borrow_mut().push_back(Act::MorePicked(i.max(0) as usize));
        });
    }
    {
        let q = queue.clone();
        win.on_details_closed(move || q.borrow_mut().push_back(Act::DetailsClose));
    }
    {
        let q = queue.clone();
        win.on_details_tab_chosen(move |name| {
            q.borrow_mut().push_back(Act::DetailsTab(name.to_string()));
        });
    }
    {
        let q = queue.clone();
        win.on_details_paged(move |d| q.borrow_mut().push_back(Act::DetailsPaged(d)));
    }
    {
        let q = queue.clone();
        win.on_details_read_now(move || q.borrow_mut().push_back(Act::DetailsReadNow));
    }
    {
        let q = queue.clone();
        win.on_details_more(move || q.borrow_mut().push_back(Act::DetailsMore));
    }
    {
        let q = queue.clone();
        win.on_stats_closed(move || q.borrow_mut().push_back(Act::StatsClose));
    }
}

// ---------------------------------------------------------------------------

pub fn main() {
    // ONE ARGUMENT AND ONE MODE, and everything else is the reader.
    //
    // `--preview` is reader round 10's bench mode: it renders one page of one
    // book to a PNG and exits, with no panel, no input and no signal handlers,
    // so `tools/reader-compare.py` can put our page beside a stock screenshot
    // of the same page. `--thumb` is the launcher's cover maker and
    // `--relayout` is round 58b's measuring verb, which times a quarter turn
    // of one book on the device with nothing on the glass. The reader itself
    // takes no arguments at all - the book arrives in LIBRA2_OPEN
    // (docs/apps.md section 4) - so an argument that is not one of these is a
    // mistake worth naming rather than ignoring.
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => std::process::exit(run()),
        Some("--preview") => std::process::exit(preview(&args[1..])),
        Some("--thumb") => std::process::exit(thumb(&args[1..])),
        Some("--fit") => std::process::exit(fit_image_cli(&args[1..])),
        Some("--export-all-notes") => std::process::exit(export_all_notes(&args[1..])),
        Some("--export-notes") => std::process::exit(export_notes_cli(&args[1..])),
        Some("--words") => std::process::exit(words(&args[1..])),
        Some("--relayout") => std::process::exit(relayout(&args[1..])),
        Some(other) => {
            say!(
                "libra2-reader: {other:?} is not an argument this reader takes. The book to \
                 open arrives in LIBRA2_OPEN; the available modes include\n  \
                 libra2-reader --preview BOOK POSITION OUT.png\n  \
                 libra2-reader --thumb BOOK OUT.pgm [WIDTH HEIGHT]\n  \
                 libra2-reader --words BOOK DIR
                 libra2-reader --fit IMAGE OUT.pgm
                 libra2-reader --relayout BOOK [TURNS] [--two] [--image PAGE DIR] [--tap]"
            );
            std::process::exit(EXIT_FAILED);
        }
    }
}

fn fit_image_cli(args: &[String]) -> i32 {
    let fit = || -> Result<(), String> {
        if args.len()!=2 { return Err("usage: libra2-reader --fit IMAGE OUT.pgm".into()); }
        let path=Path::new(&args[0]);
        if std::fs::metadata(path).map_err(|e|e.to_string())?.len()>32*1024*1024 { return Err("Image exceeds 32 MB".into()); }
        let grey=if path.extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("pgm")) {
            let g=facecard::read_pgm(&std::fs::read(path).map_err(|e|e.to_string())?)?;
            let (w,h)=facecard::fit(g.w,g.h,facecard::PANEL_W as i32,facecard::PANEL_H as i32);
            let image=facecard::resample(&g,w,h); let mut panel=facecard::Grey::paper(facecard::PANEL_W,facecard::PANEL_H);
            let x=(panel.w-w)/2;let y=(panel.h-h)/2;
            for row in 0..h { panel.px[(y+row)*panel.w+x..(y+row)*panel.w+x+w].copy_from_slice(&image.px[row*w..(row+1)*w]); }
            panel
        } else {
            facecard::Grey { w:facecard::PANEL_W,h:facecard::PANEL_H,
                px:crengine::Engine::fit_raster(path,facecard::PANEL_W as u32,facecard::PANEL_H as u32).map_err(|e|e.to_string())? }
        };
        std::fs::write(&args[1],grey.pgm()).map_err(|e|e.to_string())
    };
    match fit() {Ok(())=>0,Err(e)=>{eprintln!("Could not fit image: {e}");EXIT_FAILED}}
}

/// Export reads all saved annotations, independent of the visible filter.
/// A bad record or unresolved position stops replacement of the previous export.
pub fn export_current_notes(doc: &mut crengine::Document<'_>, path: &Path, title: &str, author: &str,
    toc: &[chapter::Entry], pages: usize, out: &Path) -> Result<PathBuf, String> {
    let file = store::notes_file_for_in(&store::data_dir(), path);
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let mut list = notes::parse_strict(&text)?;
    list.retain(|a| a.kind != notes::Kind::Bookmark);
    for a in &mut list {
        a.page = doc.position_page(&crengine::Position::new(a.start.clone())).map_err(|e| e.to_string())? as usize;
        a.chapter = chapter::locate(toc, a.page, pages).title;
    }
    let mut failure = None;
    list.sort_by(|a, b| match doc.compare_positions(&crengine::Position::new(a.start.clone()), &crengine::Position::new(b.start.clone())) {
        Ok(order) => order,
        Err(e) => { failure = Some(e.to_string()); std::cmp::Ordering::Equal }
    });
    if let Some(e) = failure { return Err(e); }
    libra2_ui::annotexport::write(out, &store::digest_of(path), title, author, &list)
}

fn export_one_book(path: &Path, out: &Path) -> Result<PathBuf, String> {
    let config = store::data_dir().join(conf::FILE);
    let settings = conf::Conf::parse(&std::fs::read_to_string(config).unwrap_or_default());
    let engine_settings = book::Settings::read(PREVIEW_W as u32, PREVIEW_H as u32)?.without_document_cache();
    let mut engine = book::start(&engine_settings)?;
    let applied = store::load_typography(path).resolve(&settings.typography, &engine_settings.face);
    book::apply(&mut engine, &applied, engine_settings.font_px_override, PREVIEW_W, PREVIEW_H, settings.bands())?;
    let mut doc = engine.open(path).map_err(|e| e.to_string())?;
    let pages = doc.page_count().map_err(|e| e.to_string())? as usize;
    let toc = doc.toc().map_err(|e| e.to_string())?.into_iter()
        .map(|e| chapter::Entry { title: e.title, page: e.page as usize }).collect::<Vec<_>>();
    let title = doc.title().map_err(|e| e.to_string())?;
    let author = doc.author().map_err(|e| e.to_string())?;
    export_current_notes(&mut doc, path, &title, &author, &toc, pages, out)
}

fn export_notes_cli(args: &[String]) -> i32 {
    if args.len() != 2 { eprintln!("usage: libra2-reader --export-notes BOOK OUT_DIR"); return EXIT_FAILED; }
    match export_one_book(Path::new(&args[0]), Path::new(&args[1])) {
        Ok(path) => { println!("{}", path.display()); 0 }
        Err(e) => { eprintln!("Could not export notes: {e}"); EXIT_FAILED }
    }
}

fn export_all_notes(args: &[String]) -> i32 {
    if !args.is_empty() { eprintln!("usage: libra2-reader --export-all-notes"); return EXIT_FAILED; }
    let data = store::data_dir();
    let books = libra2_ui::recents::list(&data, Path::new(libra2_ui::face::DIR), 0);
    let mut done = 0;
    let mut failed = 0;
    let known: std::collections::HashSet<_> = books.iter().map(|b| store::digest_of(&b.path)).collect();
    // Keep orphaned or missing books visible in the result rather than
    // reporting that all notes were exported when their book could not open.
    match std::fs::read_dir(&data) {
        Ok(entries) => for entry in entries {
            let Ok(entry) = entry else { failed += 1; continue };
            let path = entry.path();
            if path.extension().and_then(|x| x.to_str()) != Some(notes::EXT) { continue; }
            if known.contains(path.file_stem().and_then(|x| x.to_str()).unwrap_or("")) { continue; }
            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| notes::parse_strict(&s)) {
                Ok(list) if !list.iter().any(|a| a.kind != notes::Kind::Bookmark) => {},
                _ => { failed += 1; say!("libra2-reader: notes export: no available book for {}", path.display()); }
            }
        },
        Err(e) => { println!("Could not read the notes records: {e}"); return EXIT_FAILED; }
    }
    for book in books {
        let source = store::notes_file_for_in(&data, &book.path);
        let text = match std::fs::read_to_string(&source) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => { failed += 1; say!("libra2-reader: notes export: {e}"); continue; }
        };
        match notes::parse_strict(&text) {
            Ok(list) if !list.iter().any(|a| a.kind != notes::Kind::Bookmark) => continue,
            Err(e) => { failed += 1; say!("libra2-reader: notes export: {e}"); continue; }
            _ => {}
        }
        // A separate one-shot process keeps the engine singleton and memory
        // lifetime bounded to one book. It opens no panel or document cache.
        match std::process::Command::new(std::env::current_exe().unwrap_or_else(|_| PathBuf::from("/apps/reader/libra2-reader")))
            .arg("--export-notes").arg(&book.path).arg(libra2_ui::annotexport::folder())
            .stdout(std::process::Stdio::null()).status() {
            Ok(status) if status.success() => done += 1,
            _ => failed += 1,
        }
    }
    if done == 0 && failed == 0 {
        println!("Nothing to export yet. Add highlights or notes in a book.");
    } else {
        println!("Exported notes from {done} {}. Find them in Notes.{}", if done == 1 {"book"} else {"books"},
            if failed > 0 {format!(" Could not export {failed} {}.",if failed==1 {"book"} else {"books"})} else {String::new()});
    }
    if failed == 0 { 0 } else { EXIT_FAILED }
}

#[cfg(target_os = "linux")]
fn direct_thumb(book_path: &Path, out_path: &Path, bounds: (u32, u32)) -> Option<i32> {
    // A declared raster jacket needs no document parse. A memfd is private
    // to this child and disappears even if idle work is cancelled mid-decode.
    let started = Instant::now();
    if let Ok(Some((bytes, width, height))) = libra2_ui::coverfile::read(book_path) {
        use std::io::Write;
        use std::os::fd::{AsRawFd, FromRawFd};
        // SAFETY: constant NUL-terminated name; ownership transfers to File.
        let fd = unsafe { libc::memfd_create(b"inkhub-cover\0".as_ptr().cast(), libc::MFD_CLOEXEC) };
        if fd >= 0 {
            let mut file = unsafe { std::fs::File::from_raw_fd(fd) };
            let max_w = bounds.0 as u64;
            let max_h = bounds.1 as u64;
            let (w, h) = if u64::from(width) * max_h <= u64::from(height) * max_w {
                ((u64::from(width) * max_h / u64::from(height)).max(1) as u32, max_h as u32)
            } else {
                (max_w as u32, (u64::from(height) * max_w / u64::from(width)).max(1) as u32)
            };
            if file.write_all(&bytes).is_ok() {
                let path = PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()));
                if let Ok(pixels) = crengine::Engine::fit_raster(&path, w, h) {
                    let errors = face::write_thumb(&out_path, w, h, &pixels);
                    if errors.is_empty() {
                        say!("libra2-reader: direct cover {}x{} in {} ms: {}",
                             w, h, started.elapsed().as_millis(), book_path.display());
                        return Some(0);
                    }
                    for error in errors { say!("libra2-reader: {error}"); }
                    return Some(EXIT_FAILED);
                }
            }
        }
    }
    None
}

/// `--thumb BOOK OUT.pgm [WIDTH HEIGHT]`: a cover as a binary PGM.
/// The existing two-argument call keeps its thumbnail size; larger Home
/// artwork requests an explicit bounded size.
///
/// # What it is for
///
/// My Library shows a cover for every book on the card and there is exactly
/// one thing in this system that knows how to turn a book into a picture: the
/// engine inside this binary. So the launcher's scanner runs this, one book at
/// a time, niced to the bottom of the run queue, behind whatever is on the
/// glass (`libra2-launcher/src/scan.rs`).
///
/// The default remains 256 by 339 for existing library callers. The
/// reMarkable carousel requests 768 by 1024 in a separate bounded cache.
///
/// # What it does not do
///
/// It opens no panel, reads no input, installs no signal handler, takes no
/// sleep hook, and writes nothing but the PGM. In particular it does not save
/// the position and does not touch `face.conf`: making a cover for a book
/// nobody has opened must not make the device think somebody has opened it.
///
/// # What it exits with, and why the three cases are different
///
/// 0 and a file written is a cover. 0 and NO file is a book that carries no
/// artwork, which is an answer and not a failure: the launcher records it and
/// never asks again. Anything else is a failure, and the launcher leaves the
/// book to be tried again on the next start.
fn thumb(args: &[String]) -> i32 {
    let bounds = match crate::thumbargs::bounds(args) {
        Ok(bounds) => bounds,
        Err(error) => { say!("libra2-reader: {error}; usage: --thumb BOOK OUT.pgm [WIDTH HEIGHT]"); return EXIT_FAILED; }
    };
    let book_path = PathBuf::from(&args[0]);
    let out_path = PathBuf::from(&args[1]);
    if !book_path.is_file() {
        say!(
            "libra2-reader: {} is not a file, so there is no cover to make.",
            book_path.display()
        );
        return EXIT_NO_BOOK;
    }

    #[cfg(target_os = "linux")]
    if let Some(code) = direct_thumb(&book_path, &out_path, bounds) {
        return code;
    }

    // The engine at the panel's own size, because that is what its settings
    // want and the cover is fitted to a box afterwards anyway. No typography,
    // no sidecar, no reader.conf: none of them changes a jacket.
    let engine_settings = match book::Settings::read(PREVIEW_W as u32, PREVIEW_H as u32) {
        // NOT THE READER'S CACHE FILE: see `Settings::without_document_cache`.
        Ok(s) => s.without_document_cache(),
        Err(e) => {
            say!("libra2-reader: {e}");
            return EXIT_FAILED;
        }
    };
    let mut engine = match book::start(&engine_settings) {
        Ok(engine) => engine,
        Err(e) => {
            say!("libra2-reader: {e}");
            return EXIT_FAILED;
        }
    };
    let mut doc = match engine.open(&book_path) {
        Ok(doc) => doc,
        Err(e) => {
            say!("libra2-reader: {} would not open: {e}", book_path.display());
            return EXIT_FAILED;
        }
    };
    let grey = match doc.cover(bounds.0, bounds.1) {
        Ok(Some(grey)) => grey,
        Ok(None) => {
            // THE ANSWER, not a failure. A stale file is removed with it, for
            // `face::write_home`'s reason: a plate showing the last book's
            // jacket over this book's title would be worse than no plate.
            match std::fs::remove_file(&out_path) {
                Ok(()) | Err(_) => {}
            }
            say!(
                "libra2-reader: {} carries no artwork, so there is no cover to write.",
                book_path.display()
            );
            return 0;
        }
        Err(e) => {
            say!("libra2-reader: the engine would not give the cover ({e}).");
            return EXIT_FAILED;
        }
    };
    if let Some(dir) = out_path.parent() {
        if let Err(e) = std::fs::create_dir_all(dir) {
            say!("libra2-reader: cannot make {}: {e}", dir.display());
            return EXIT_FAILED;
        }
    }
    // Fitted and centred on paper at exactly the plate's size, through the
    // same composer the reader's own record uses, and written whole and
    // renamed into place like every other file this binary writes.
    let said = face::write_thumb(&out_path, grey.width(), grey.height(), grey.pixels());
    for line in &said {
        say!("libra2-reader: {line}");
    }
    if !said.is_empty() {
        return EXIT_FAILED;
    }
    say!(
        "libra2-reader: wrote {} by {} of cover to {}",
        grey.width(),
        grey.height(),
        out_path.display()
    );
    0
}

/// `--words BOOK DIR`: this book's words, written as the index
/// `libra2-ui/src/words.rs` describes, into the directory `DIR` (round 55).
///
/// # What it is for
///
/// Search looks inside every book on the card, and there is exactly one thing
/// in this system that can turn a book into text: the engine inside this
/// binary. So the launcher's idle housekeeping runs this, one book at a time,
/// niced to the bottom of the run queue, behind whatever is on the glass
/// (`libra2-launcher/src/scan.rs`), exactly as it runs `--thumb`.
///
/// # THE FILE'S NAME IS THIS PROGRAM'S TO DECIDE
///
/// It is the book's own digest, `store::digest_of`, which names every other
/// per-book file this reader writes. The launcher is handed the DIRECTORY and
/// not the name, and that is the point: round 21 settled that the launcher
/// computes no digest, and it still does not. Every index file says inside
/// itself which book it is of, so the launcher reads the directory and matches
/// on the path.
///
/// # What a chunk is, and the one page that is short
///
/// One page of the book as the engine has just laid it out, from that page's
/// own position to the next page's. The last page has no next page, and the
/// engine offers no position for the end of a document, so it contributes the
/// paragraph its first line is in rather than the whole page. That is a real
/// gap of a few hundred words at the very end of a book, it is written down in
/// `DEVIATIONS.md` and in the round note, and the two ways round it are a shim
/// call this round did not add and a probe of the page's own pixels.
///
/// # What it does not do
///
/// It opens no panel, reads no input, installs no signal handler, takes no
/// sleep hook, and writes nothing but the index. In particular it does not
/// save the position and does not touch `face.conf`: indexing a book nobody
/// has opened must not make the device think somebody has opened it.
///
/// # What it exits with
///
/// 0 and a file written. Anything else is a failure, and the launcher leaves
/// the book to be tried again on the next start. A book with no text at all
/// still gets a file, holding no words: that is an ANSWER and not a failure,
/// and it is what stops the housekeeping asking the same question of the same
/// file for the life of the device.
fn words(args: &[String]) -> i32 {
    let usage = "usage: libra2-reader --words BOOK DIR";
    if args.len() != 2 {
        say!(
            "libra2-reader: --words takes two arguments and was given {}.\n{usage}",
            args.len()
        );
        return EXIT_FAILED;
    }
    let book_path = PathBuf::from(&args[0]);
    let out_dir = PathBuf::from(&args[1]);
    let Ok(meta) = std::fs::metadata(&book_path) else {
        say!(
            "libra2-reader: {} is not a file, so there are no words to index.",
            book_path.display()
        );
        return EXIT_NO_BOOK;
    };
    if !meta.is_file() {
        say!("libra2-reader: {} is not a file.", book_path.display());
        return EXIT_NO_BOOK;
    }
    let size = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    // The engine at the panel's own size, which is what decides where the
    // pages fall. It does not matter that a reader may be reading at another
    // one: the POSITION of each chunk is an xpointer and does not move with
    // the type, and the words in a chunk are the same words in any layout.
    let engine_settings = match book::Settings::read(PREVIEW_W as u32, PREVIEW_H as u32) {
        // NOT THE READER'S CACHE FILE: see `Settings::without_document_cache`.
        Ok(s) => s.without_document_cache(),
        Err(e) => {
            say!("libra2-reader: {e}");
            return EXIT_FAILED;
        }
    };
    let mut engine = match book::start(&engine_settings) {
        Ok(engine) => engine,
        Err(e) => {
            say!("libra2-reader: {e}");
            return EXIT_FAILED;
        }
    };
    let mut doc = match engine.open(&book_path) {
        Ok(doc) => doc,
        Err(e) => {
            say!("libra2-reader: {} would not open: {e}", book_path.display());
            return EXIT_FAILED;
        }
    };
    let started = std::time::Instant::now();
    let pages = match doc.page_count() {
        Ok(n) => n,
        Err(e) => {
            say!("libra2-reader: the engine would not say how long {} is ({e}).", book_path.display());
            return EXIT_FAILED;
        }
    };

    // Every page's own position, in one walk. `go_to_page` then `position` is
    // the only way to ask where a page begins, and the two together are cheap
    // once the layout is done, which it is by the time `page_count` answered.
    let mut marks: Vec<crengine::Position> = Vec::with_capacity(pages as usize);
    for p in 1..=pages {
        if let Err(e) = doc.go_to_page(p) {
            say!("libra2-reader: the engine would not turn to page {p} ({e}).");
            return EXIT_FAILED;
        }
        match doc.position() {
            Ok(pos) => marks.push(pos),
            Err(e) => {
                say!("libra2-reader: the engine would not say where page {p} starts ({e}).");
                return EXIT_FAILED;
            }
        }
    }

    let mut chunks: Vec<words::Chunk> = Vec::with_capacity(marks.len());
    for (i, mark) in marks.iter().enumerate() {
        let text = match marks.get(i + 1) {
            Some(next) => doc.range_text(mark, next),
            // THE LAST PAGE, and see the note above: there is no position for
            // the end of a document, so what this page contributes is the
            // paragraph its first line is in.
            None => doc.position_text(mark),
        };
        match text {
            Ok(text) => {
                chunks.push(words::Chunk { position: mark.as_str().to_string(), text })
            }
            // ONE PAGE THAT WILL NOT READ IS NOT A BOOK THAT WILL NOT INDEX.
            // A page whose range the engine refuses - a page of one image is
            // the ordinary case - is an empty chunk, so every page after it
            // keeps its own number and its own position.
            Err(e) => {
                say!("libra2-reader: page {} has no text the engine would give ({e}).", i + 1);
                chunks
                    .push(words::Chunk { position: mark.as_str().to_string(), text: String::new() })
            }
        }
    }
    let read_seconds = started.elapsed();

    let name = store::digest_of(&book_path);
    match words::write(&out_dir, &name, &book_path, size, mtime, &chunks) {
        Ok(path) => {
            let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            say!(
                "libra2-reader: indexed {} pages of {} into {} ({} bytes) in {} ms",
                chunks.len(),
                book_path.display(),
                path.display(),
                bytes,
                read_seconds.as_millis()
            );
            0
        }
        Err(why) => {
            say!("libra2-reader: {why}");
            EXIT_FAILED
        }
    }
}

/// The panel's own portrait surface, which is what a stock screenshot is.
///
/// Not read off a framebuffer, because `--preview` opens none: Kobo's own
/// capture is 1264 by 1680 and the harness compares two frames of the same
/// size, so a preview at any other size would be a picture of a device that
/// does not exist.
const PREVIEW_W: usize = 1264;
const PREVIEW_H: usize = 1680;

/// `--preview BOOK POSITION OUT.png`: one page, rendered as the device would
/// draw it, written as a 1264 by 1680 greyscale PNG.
///
/// # What it is for
///
/// `docs/plans/reader-round-10-fidelity.md` item 3 asks for a harness that
/// puts a stock screenshot of a reading page beside OUR render of the same
/// page and reports every difference. `tools/reader-compare.py` is that
/// harness and this is the half of it that produces the second frame.
///
/// # What it renders, and why it is the whole frame
///
/// The page AND the chrome, composited by the same code that composites them
/// on the glass: `libra2-reader/src/page.rs` renders the engine's page, `publish_page`
/// puts it into the window's image and publishes the bands, and Slint's own
/// software renderer draws the lot. Nothing here draws a picture of its own.
/// A preview that rendered the engine's page alone would be measuring the
/// engine rather than the reader, and would give the harness no header and no
/// footer to find the body block between.
///
/// THE BARS ARE AWAY, which is not a default but the state stock's own
/// reference frame is in: `fb-114418` is the frame after a page turn, and
/// `photos.md` 4.2 proved the body does not move between the two states. So
/// the two frames the harness compares have the same furniture round the same
/// text.
///
/// # What it does not do
///
/// It opens no panel, reads no input, installs no signal handler, takes no
/// sleep hook and writes nothing but the PNG. In particular it does not save
/// the position: running the harness over ten pages of somebody's book must
/// not move their bookmark.
///
/// POSITION is a page number, or an xpointer as `libra2-ui/src/store.rs` saves
/// one. A page number is what a stock screenshot is identified by, and an
/// xpointer is what a saved place is, so both are taken and the log says
/// which was used.
fn preview(args: &[String]) -> i32 {
    let usage = "usage: libra2-reader --preview BOOK POSITION OUT.png\n  \
                 POSITION is a page number, or an xpointer like /html/body/p[4]/text().0";
    if args.len() != 3 {
        say!("libra2-reader: --preview takes three arguments and was given {}.\n{usage}", args.len());
        return EXIT_FAILED;
    }
    let book_path = PathBuf::from(&args[0]);
    let want = args[1].trim().to_string();
    let out_path = PathBuf::from(&args[2]);
    if !book_path.is_file() {
        say!("libra2-reader: {} is not a file, so there is nothing to render.", book_path.display());
        return EXIT_NO_BOOK;
    }

    let (lw, lh) = (PREVIEW_W, PREVIEW_H);

    // THE READER'S OWN SETTINGS, both records, because a preview of a page
    // set differently from the way the reader sets it would be a picture of
    // nothing. reader.conf is the device's and the sidecar is this book's,
    // exactly as `run` reads them.
    let data = store::data_dir();
    let mut settings = match std::fs::read_to_string(data.join(conf::FILE)) {
        Ok(text) => conf::Conf::parse(&text),
        Err(_) => conf::Conf::default(),
    };
    settings.bars = false;
    let mut book_type = store::load_typography(&book_path);

    let engine_settings = match book::Settings::read(lw as u32, lh as u32) {
        Ok(s) => s,
        Err(e) => {
            say!("libra2-reader: {e}");
            return EXIT_FAILED;
        }
    };
    if let Some(typography::Face::Named(name)) = book_type.face.clone() {
        if !engine_settings.faces.iter().any(|f| *f == name) {
            say!(
                "libra2-reader: this book asks for {name:?}, which is not in {}. Rendering on \
                 Publisher Default.",
                engine_settings.font_dir.display()
            );
            book_type.face = None;
        }
    }
    let mut engine = match book::start(&engine_settings) {
        Ok(engine) => engine,
        Err(e) => {
            say!("libra2-reader: {e}");
            return EXIT_FAILED;
        }
    };
    let applied = book_type.resolve(&settings.typography, &engine_settings.face);
    let bands = settings.bands();
    let (box_l, box_t, box_r, box_b) =
        book::page_box(applied.margin_extra, applied.vertical, bands, lw, lh);
    say!(
        "libra2-reader: preview {lw}x{lh}, {face} at {px} px, leading {leading} %, page box \
         {box_l},{box_t} to {right},{bottom} ({vertical}), dark {dark}, fonts {fonts}",
        vertical = applied.vertical.as_str(),
        dark = if settings.dark { "on" } else { "off" },
        face = applied.face,
        px = book::font_pixels(applied.font_px, engine_settings.font_px_override),
        leading = applied.spacing_percent,
        right = lw - box_r as usize,
        bottom = lh - box_b as usize,
        fonts = engine_settings.font_dir.display()
    );
    if let Err(e) = book::apply(&mut engine, &applied, engine_settings.font_px_override, lw, lh, bands)
    {
        say!("libra2-reader: {e}");
        return EXIT_FAILED;
    }

    let mut doc = match engine.open(&book_path) {
        Ok(doc) => doc,
        Err(e) => {
            say!("libra2-reader: {} would not open: {e}", book_path.display());
            return EXIT_FAILED;
        }
    };
    let pages = match doc.page_count() {
        Ok(pages) => pages,
        Err(e) => {
            say!("libra2-reader: {} laid out to no pages: {e}", book_path.display());
            return EXIT_FAILED;
        }
    };
    match want.parse::<u32>() {
        Ok(page) if page >= 1 && page <= pages => {
            if let Err(e) = doc.go_to_page(page) {
                say!("libra2-reader: the engine would not turn to page {page}: {e}");
                return EXIT_FAILED;
            }
            say!("libra2-reader: preview of page {page} of {pages}");
        }
        Ok(page) => {
            say!("libra2-reader: this book has {pages} pages and {page} is not one of them.");
            return EXIT_FAILED;
        }
        Err(_) => {
            if let Err(e) = doc.go_to_position(&crengine::Position::new(want.clone())) {
                say!("libra2-reader: {want:?} is neither a page number nor a position this book has: {e}");
                return EXIT_FAILED;
            }
            say!(
                "libra2-reader: preview of {want:?}, which is page {} of {pages}",
                doc.current_page().unwrap_or(0)
            );
        }
    }

    let title = doc.title().unwrap_or_default();
    let author = doc.author().unwrap_or_default();
    let toc: Vec<chapter::Entry> = match doc.toc() {
        Ok(entries) => entries
            .into_iter()
            .map(|e| chapter::Entry { title: e.title, page: e.page as usize })
            .collect(),
        Err(_) => Vec::new(),
    };

    let mut surface = page::Surface::new(lw, lh);
    if let Err(e) = surface.render(&mut doc) {
        say!("libra2-reader: {e}");
        return EXIT_FAILED;
    }

    // --- the window, with no panel under it ---------------------------------
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    if let Err(e) = slint::platform::set_platform(Box::new(ReaderPlatform {
        window: window.clone(),
        start: Instant::now(),
    })) {
        say!("libra2-reader: Slint would not take the platform: {e:?}");
        return EXIT_FAILED;
    }
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
    let win = match readerui::ReaderWindow::new() {
        Ok(win) => win,
        Err(e) => {
            say!("libra2-reader: the reading view would not build: {e:?}");
            return EXIT_FAILED;
        }
    };

    // Read the book's page list just as run() does beside the contents.
    // Publisher labels are footer references, not replacement units for
    // screen-page navigation, chapter counts or reading-speed calculations.
    let page_list: Vec<(String, usize)> = match doc.page_list() {
        Ok(list) => list.into_iter().map(|e| (e.label, e.page as usize)).collect(),
        Err(_) => Vec::new(),
    };
    say!(
        "libra2-reader: {} entr(ies) in the page list, Adobe page numbers {}",
        page_list.len(),
        if settings.adobe_pages { "on" } else { "off" }
    );

    let mut pages_image = view::Pages::new(lw, lh);
    let mut v = view::View::new(lw, lh);
    v.conf = settings;
    v.at.title = title;
    v.author = author;
    v.book_type = book_type;
    v.page_list = page_list;
    v.faces = engine_settings.faces.clone();
    v.fallback = engine_settings.face.clone();
    // NO BATTERY AND NO CLOCK, and they are not drawn in this state anyway:
    // the status strip belongs to the bars, and `fb-114418` has neither. A
    // preview that read the bench's own battery would be putting a number on
    // the glass that has nothing to do with the device.
    update_where(&mut v, &mut doc, &toc);
    publish_page(&win, &mut pages_image, &surface, &mut doc, &mut v);

    // Two passes, as `libra2-preview/src/main.rs` does and for the same reason: the
    // first settles the layout and the second draws what the settling moved.
    let mut frame = vec![Rgb565Pixel(0xffff); lw * lh];
    for _ in 0..2 {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|renderer| {
            renderer.render(&mut frame[..], lw);
        });
    }

    // The frame as the panel would be handed it: `libra2-ui/src/fb.rs`'s own 8 bpp
    // arm, which is `grey::from_rgb565`.
    //
    // ROUND 57: AND DARK MODE, because the glass has it. `draw_and_blit`
    // complements the frame between the render and the blit, so the buffer in
    // memory is always the light version of what a reader is looking at, and a
    // preview that wrote the buffer would be writing a picture of a page
    // nobody sees. `png::from_frame` is the screenshot's own path and takes
    // the same flag for the same reason. The setting is the one in the state
    // directory's `reader.conf`, which is what `--preview` reads everything
    // else from, so an empty state directory still previews a light page.
    let px = png::from_frame(frame.iter().map(|p| p.0), v.conf.dark);
    let png = match png::grey(&px, lw, lh) {
        Ok(png) => png,
        Err(e) => {
            say!("libra2-reader: the frame would not encode: {e}");
            return EXIT_FAILED;
        }
    };
    if let Err(e) = std::fs::write(&out_path, &png) {
        say!("libra2-reader: cannot write {}: {e}", out_path.display());
        return EXIT_FAILED;
    }
    say!(
        "libra2-reader: wrote {} ({} bytes, {lw} by {lh}, 8 bit grey)",
        out_path.display(),
        png.len()
    );
    0
}

/// `--relayout BOOK [TURNS]`: what a quarter turn of this book costs, on this
/// device, with nothing on the glass (round 58b item 1).
///
/// # What it is for
///
/// From the bench, 6 September 2026: "there are 2 draws on orientation change
/// which is not what our device was doing when we first switched on the gyro."
/// Round 58's stamp had already said that the relayout is the whole wait, at
/// 2.4 seconds on Regime Change, and round 58b's brief says to find out WHERE
/// those seconds go before designing anything. This is the verb that answers
/// it, and it answers it on the device the question is about, because the
/// build host is a laptop with a different processor, a different memory
/// budget and a different disk.
///
/// # What it measures, and what the four settings are
///
/// The book is opened at the panel's own portrait surface exactly as the
/// reader opens it, and then turned to landscape and back `TURNS` times, which
/// is what the reader's own `turn_panel` does to a book when the device is
/// turned. Each turn prints:
///
/// * `layout`, the engine's own relayout: the page size, the margins and the
///   page count, which is the call that runs crengine's `checkRender`;
/// * `total`, that plus putting the reader's position back and rendering the
///   page, which is what `turn_panel` times and what the reader waits;
/// * `swap`, the milliseconds the engine spent inside its own chunk writes and
///   chunk reads, which is zlib plus the cache file (`Document::storage_traffic`);
/// * `format`, `layout` less `swap`, which is the formatter's own share.
///
/// The four settings the round's table needs are all environment, so that one
/// binary takes every one of them and no measurement is a build of its own:
///
/// ```text
/// as shipped                 (nothing set)
/// with the cache off         LIBRA2_READER_NO_CACHE=1
/// with a bigger budget       LIBRA2_READER_STORAGE_MB=64
/// with both                  both of them
/// ```
///
/// `LIBRA2_READER_STATE_DIR` moves the position record AND the document cache
/// together, which is what lets a measuring run keep its own and leave the
/// reader's alone.
///
/// # `--two`, round 58c
///
/// The same run with the book's SECOND layout open, which is what the reader
/// itself keeps at idle: a second document of the same file, laid out for the
/// other orientation. The open is timed and reported on its own, because it is
/// a parse and a full layout and is the whole of what the arrangement costs;
/// each turn afterwards is `swap_aside`, the position put back and one page
/// rendered, and it is reported through the same four fields as a relayout so
/// the two columns of the round's table are comparable line by line.
///
/// # What it does not do
///
/// It opens no panel, reads no input, installs no signal handler, takes no
/// sleep hook, and writes nothing at all: not the position, not `face.conf`,
/// not a plate. Measuring a book must not make the device think somebody has
/// read it.
fn relayout(args: &[String]) -> i32 {
    let usage =
        "usage: libra2-reader --relayout BOOK [TURNS] [--two] [--image PAGE DIR] [--tap] \
         [--resume]";
    // ROUND 58c: `--two` is the same measurement of the same turns with the
    // book's SECOND layout open, which is what the reader itself keeps at
    // idle. Everything else about the run is identical, so the two columns of
    // the round's table are one binary measuring one book two ways.
    let two = args.iter().any(|a| a == "--two");
    // ROUND 64 item 1: `--image PAGE DIR` measures one page's own draw rather
    // than a turn, which is what the posterised photograph needed. It is a
    // mode of this verb and not a verb of its own because everything it needs
    // before the measurement - the settings, the typography, the engine, the
    // open, the surface - is this function's first sixty lines.
    let image = args.iter().position(|a| a == "--image").map(|at| (at + 1, at + 2));
    // ROUND 64 item 2: `--tap` is the proof, not a measurement. It puts a
    // synthetic tap into the middle of the window the second layout opens in
    // and says how long it waited.
    let tap = args.iter().any(|a| a == "--tap");
    // ROUND 64b ITEM 1: `--resume` is the same shape of proof for the other
    // moment. It builds the second layout the way a PARKED reader builds it and
    // puts a synthetic resume in the middle of the parse, which is the one
    // thing that phase can still cost a reader.
    let resume = args.iter().any(|a| a == "--resume");
    let image_args: Option<(String, PathBuf)> = match image {
        None => None,
        Some((page_at, dir_at)) => match (args.get(page_at), args.get(dir_at)) {
            (Some(page), Some(dir)) => Some((page.clone(), PathBuf::from(dir))),
            _ => {
                say!("libra2-reader: --image takes a page number and a directory.\n{usage}");
                return EXIT_FAILED;
            }
        },
    };
    let mut skip = 0usize;
    let args: Vec<&String> = args
        .iter()
        .filter(|a| {
            if skip > 0 {
                skip -= 1;
                return false;
            }
            if *a == "--image" {
                skip = 2;
                return false;
            }
            *a != "--two" && *a != "--tap" && *a != "--resume"
        })
        .collect();
    if args.is_empty() || args.len() > 2 {
        say!(
            "libra2-reader: --relayout takes a book and an optional number of turns, and was \
             given {}.\n{usage}",
            args.len()
        );
        return EXIT_FAILED;
    }
    let book_path = PathBuf::from(args[0]);
    let turns: usize = match args.get(1) {
        None => 4,
        Some(text) => match text.trim().parse::<usize>() {
            Ok(n) if n >= 1 => n,
            _ => {
                say!("libra2-reader: {text:?} is not a number of turns.\n{usage}");
                return EXIT_FAILED;
            }
        },
    };
    if !book_path.is_file() {
        say!("libra2-reader: {} is not a file, so there is nothing to turn.", book_path.display());
        return EXIT_NO_BOOK;
    }

    // THE PANEL'S OWN TWO SURFACES, and they are the reader's own numbers
    // rather than a framebuffer's: this verb opens none. A quarter turn takes
    // the first to the second and back again (`libra2-reader/src/turn.rs`).
    let portrait = (PREVIEW_W, PREVIEW_H);
    let landscape = (PREVIEW_H, PREVIEW_W);

    // The reader's own settings, both records, exactly as `--preview` reads
    // them: a relayout measured with different type would be a measurement of
    // a book nobody is reading.
    let data = store::data_dir();
    let mut settings = match std::fs::read_to_string(data.join(conf::FILE)) {
        Ok(text) => conf::Conf::parse(&text),
        Err(_) => conf::Conf::default(),
    };
    // THE BARS OFF FOR A TURN AND ON FOR A PICTURE, and both are deliberate.
    // Round 58b measures a relayout with them off because they change the page
    // box and it wanted one number for the formatter. Round 64's `--image`
    // measures a PAGE, and which page a picture falls on, and whether it falls
    // there alone, both move with the page box: the plate the bench
    // photographed in Salt is alone on its page with the bars on, which is
    // round 43's draw, and shares its page with its caption with them off,
    // which is the engine's. Measuring the wrong one would be measuring a page
    // nobody is looking at.
    if image_args.is_none() {
        settings.bars = false;
    }
    let book_type = store::load_typography(&book_path);

    let (mut lw, mut lh) = portrait;
    let engine_settings = match book::Settings::read(lw as u32, lh as u32) {
        Ok(s) => s,
        Err(e) => {
            say!("libra2-reader: {e}");
            return EXIT_FAILED;
        }
    };
    let mut engine = match book::start(&engine_settings) {
        Ok(engine) => engine,
        Err(e) => {
            say!("libra2-reader: {e}");
            return EXIT_FAILED;
        }
    };
    let applied = book_type.resolve(&settings.typography, &engine_settings.face);
    let bands = settings.bands();
    if let Err(e) =
        book::apply(&mut engine, &applied, engine_settings.font_px_override, lw, lh, bands)
    {
        say!("libra2-reader: {e}");
        return EXIT_FAILED;
    }
    say!(
        "libra2-reader: relayout {} at {lw}x{lh}, {face} at {px} px, storage {storage} MB, \
         cache {cache}",
        book_path.display(),
        face = applied.face,
        px = book::font_pixels(applied.font_px, engine_settings.font_px_override),
        storage = engine_settings.storage_mb,
        cache = match &engine_settings.cache_dir {
            Some(dir) => dir.display().to_string(),
            None => "off".to_string(),
        }
    );

    // --- the open, which is the cold render every turn below is measured
    //     against ------------------------------------------------------------
    let opening = Instant::now();
    let mut doc = match engine.open(&book_path) {
        Ok(doc) => doc,
        Err(e) => {
            say!("libra2-reader: {} would not open: {e}", book_path.display());
            return EXIT_FAILED;
        }
    };
    let pages = match doc.page_count() {
        Ok(pages) => pages as usize,
        Err(e) => {
            say!("libra2-reader: {} laid out to no pages: {e}", book_path.display());
            return EXIT_FAILED;
        }
    };
    let open_ms = opening.elapsed().as_millis();
    // The cache entry finished the way the reader finishes it, so that the
    // second and later runs of this verb are measuring a reader that opened
    // from the cache rather than one that parsed (round 38, DEVIATIONS 447).
    let from_cache = doc.finish_cache().unwrap_or(false);
    say!(
        "libra2-reader: opened in {open_ms} ms, {pages} pages, {}",
        if from_cache { "from the cache" } else { "parsed" }
    );

    // --- one page's levels, when that is what was asked for (round 64) -----
    if let Some((page_text, dir)) = image_args {
        return image_levels(&mut doc, &book_path, page_text.trim(), &dir, lw, lh);
    }

    // --- the resume that lands mid-parse (round 64b item 1) -----------------
    if resume {
        return resume_bound(
            &mut doc,
            &book_path,
            &applied,
            engine_settings.font_px_override,
            bands,
            lw,
            lh,
        );
    }

    // --- the tap that must not wait (round 64 item 2) -----------------------
    if tap {
        return tap_bound(
            &mut doc,
            &book_path,
            &applied,
            engine_settings.font_px_override,
            bands,
            lh,
            lw,
        );
    }

    let mut surface = page::Surface::new(lw, lh);
    if let Err(e) = surface.render(&mut doc) {
        say!("libra2-reader: {e}");
        return EXIT_FAILED;
    }

    // --- the second layout, when one was asked for (round 58c) --------------
    //
    // Opened for the OTHER surface, which is this one transposed, and timed on
    // its own: it is a parse and a full layout, because the engine keeps one
    // cache file per book and the front document owns it. That figure is what
    // the reader spends at idle, once a session, to make every turn afterwards
    // a page render.
    if two {
        let before_kb = resident_now_kb();
        let started = Instant::now();
        let other = (lh, lw);
        match book::open_aside(
            &mut doc,
            &book_path,
            &applied,
            engine_settings.font_px_override,
            bands,
            other.0,
            other.1,
        ) {
            Ok(pages) => {
                let after_kb = resident_now_kb();
                say!(
                    "libra2-reader: a second layout at {}x{}, {pages} pages, in {} ms, {} KB \
                     peak resident; RSS before {before_kb} KB, after {after_kb} KB, marginal {} KB",
                    other.0,
                    other.1,
                    started.elapsed().as_millis(),
                    resident_kb(),
                    after_kb.saturating_sub(before_kb)
                );
            }
            Err(e) => {
                say!("libra2-reader: {e}");
                return EXIT_FAILED;
            }
        }
    }

    // --- the turns ----------------------------------------------------------
    let mut layouts: Vec<u128> = Vec::new();
    let mut totals: Vec<u128> = Vec::new();
    for n in 1..=turns {
        let (nw, nh) = if (lw, lh) == portrait { landscape } else { portrait };
        // THE POSITION FIRST, before anything changes shape, which is
        // `turn::Order`'s own rule and is what the reader does.
        let here = match doc.position() {
            Ok(here) => here,
            Err(e) => {
                say!("libra2-reader: the engine lost the position: {e}");
                return EXIT_FAILED;
            }
        };
        if let Err(e) = doc.storage_traffic(true) {
            say!("libra2-reader: the engine would not reset its storage counters: {e}");
            return EXIT_FAILED;
        }
        if let Err(e) = doc.render_phases(true) {
            say!("libra2-reader: the engine would not reset its render counters: {e}");
            return EXIT_FAILED;
        }

        let started = Instant::now();
        if two {
            // ROUND 58c: THE TURN IS THE TWO DOCUMENTS TRADING PLACES. The one
            // coming to the front was laid out for this surface already, so
            // nothing is set and nothing is formatted; the one going behind
            // stays laid out for the surface being left, which is what makes
            // the next turn free as well.
            if let Err(e) = doc.swap_aside() {
                say!("libra2-reader: the other layout would not come to the front: {e}");
                return EXIT_FAILED;
            }
        } else {
            if let Err(e) = doc.set_page_size(nw as u32, nh as u32) {
                say!("libra2-reader: the engine refused a {nw}x{nh} page: {e}");
                return EXIT_FAILED;
            }
            let (ml, mt, mr, mb) =
                book::page_box(applied.margin_extra, applied.vertical, bands, nw, nh);
            if let Err(e) = doc.set_margins(ml, mt, mr, mb) {
                say!("libra2-reader: the engine refused the margins: {e}");
                return EXIT_FAILED;
            }
        }
        // AND THIS IS THE LINE THAT COSTS THE SECONDS, said in `turn_panel`
        // too: `page_count` runs the engine's `checkRender`, and a page size
        // that moved has left the document unrendered.
        let now_pages = doc.page_count().unwrap_or(0) as usize;
        let layout_ms = started.elapsed().as_millis();
        if let Err(e) = doc.go_to_position(&here) {
            say!("libra2-reader: the position did not survive the turn: {e}");
        }
        surface = page::Surface::new(nw, nh);
        if let Err(e) = surface.render(&mut doc) {
            say!("libra2-reader: {e}");
            return EXIT_FAILED;
        }
        let total_ms = started.elapsed().as_millis();
        let traffic = doc.storage_traffic(false).unwrap_or_default();
        let swap_ms = traffic.total_ms() as u128;
        let phases = doc.render_phases(false).unwrap_or_default();
        let (styles, rend, format, pages_ms) = phases.ms();

        say!(
            "libra2-reader: turn {n} to {nw}x{nh}, {now_pages} pages: {layout_ms} ms of \
             layout, {total_ms} ms in all, {swap_ms} ms of swap ({} out, {} MB; {} in, {} MB), \
             {} ms of render, {} KB resident",
            traffic.writes,
            traffic.write_bytes / (1024 * 1024),
            traffic.reads,
            traffic.read_bytes / (1024 * 1024),
            layout_ms.saturating_sub(swap_ms),
            resident_kb()
        );
        // AND WHERE THAT RENDER'S OWN TIME WENT, which is round 58b item 2's
        // question once the table said the storage was not the cost: a
        // relayout is four pieces of work and only the third is what a reader
        // would call laying the book out.
        say!(
            "libra2-reader:   {} render(s): {styles} ms of styles, {rend} ms of render \
             methods, {format} ms of formatter, {pages_ms} ms of pages",
            phases.renders
        );
        layouts.push(layout_ms);
        totals.push(total_ms);
        lw = nw;
        lh = nh;
    }

    // The headline, which is what goes in the round's table. The median rather
    // than the mean: one turn that landed while something else on the device
    // wanted the processor should not move the number a design is read off.
    layouts.sort_unstable();
    totals.sort_unstable();
    say!(
        "libra2-reader: {} turns of {}: layout {} to {} ms, median {}; in all {} to {} ms, \
         median {}; {} KB resident at the end",
        turns,
        book_path.display(),
        layouts[0],
        layouts[layouts.len() - 1],
        layouts[layouts.len() / 2],
        totals[0],
        totals[totals.len() - 1],
        totals[totals.len() / 2],
        resident_kb()
    );
    0
}

/// One page's own draw, stage by stage, with the levels counted at each one
/// (round 64 item 1).
///
/// # What it is for
///
/// From the bench, 7 September 2026, in Salt: "the images are badly rendered".
/// The plate on page 1757 draws in a handful of greys with hard banding. There
/// are three places that could be born in - crengine's JPEG decode, crengine's
/// scaler, or this reader's own quantiser - and the round's brief says to find
/// out which before changing anything. This is the verb that answers it, and
/// it answers it on the device, because the panel's sixteen levels and the
/// engine's arithmetic are both the device's.
///
/// # What it writes, and where
///
/// Six PGMs into `dir`, which is `/tmp` on the device and removed afterwards:
///
/// ```text
/// raw.pgm     the whole page as the engine drew it, 256 levels
/// raw.pic.pgm the picture's own rectangle out of that
/// old.pgm     the same page through grey::quantise_body, which is what this
/// old.pic.pgm reader shipped before this round: eight levels everywhere
/// now.pgm     the same page through Surface::to_greys, which is eight levels
/// now.pic.pgm of body and sixteen dithered inside the picture
/// ```
///
/// and one line of levels and milliseconds for each. The whole-page figure at
/// the foot is what the brief's 250 ms is measured against.
fn image_levels(
    doc: &mut crengine::Document<'_>,
    book: &Path,
    page_text: &str,
    dir: &Path,
    lw: usize,
    lh: usize,
) -> i32 {
    let page: u32 = match page_text.parse() {
        Ok(n) if n >= 1 => n,
        _ => {
            say!("libra2-reader: {page_text:?} is not a page number.");
            return EXIT_FAILED;
        }
    };
    if let Err(e) = std::fs::create_dir_all(dir) {
        say!("libra2-reader: cannot make {}: {e}", dir.display());
        return EXIT_FAILED;
    }

    // THE PAGE NUMBER IS WHERE THE SEARCH STARTS AND NOT WHERE IT ENDS, and
    // that is not laziness. A book's page numbers move with the settings: the
    // shot the bench sent is page 1757 of 2978 with the bars on, and the same
    // plate in the same book with the bars off - which is what this verb
    // measures, because that is what round 58b's verb has always measured - is
    // a different number, and the caption that fell on the page before it
    // there falls on the page WITH it here. So the verb is given a page to
    // start at and walks forward to the first page that carries a picture at
    // all, by either path.
    const LOOK_AHEAD: u32 = 400;
    let mut surface = page::Surface::new(lw, lh);
    let mut found: Option<(u32, page::Drawn)> = None;
    for at_page in page..page + LOOK_AHEAD {
        if let Err(e) = doc.go_to_page(at_page) {
            say!("libra2-reader: this book has no page {at_page}: {e}");
            break;
        }
        let drawn = match surface.draw(doc) {
            Ok(drawn) => drawn,
            Err(e) => {
                say!("libra2-reader: {e}");
                return EXIT_FAILED;
            }
        };
        if !drawn.pictures().is_empty() {
            if at_page != page {
                say!(
                    "libra2-reader: page {page} carries no picture; the first that does, at or \
                     after it, is page {at_page}"
                );
            }
            found = Some((at_page, drawn));
            break;
        }
    }
    let (page, drawn) = match found {
        Some(what) => what,
        // NOT A FAILURE OF THE DRAW: a page of type is a page of type and the
        // round's change does not touch it. Saying so is the answer to "is
        // there a photograph here at all", which is the first thing the
        // diagnosis has to settle.
        None => {
            say!(
                "libra2-reader: no page of {} between {page} and {} carries a picture, so there \
                 is nothing here to measure.",
                book.display(),
                page + LOOK_AHEAD
            );
            return EXIT_FAILED;
        }
    };
    let at = {
        let (x, y, w, h) = drawn.pictures()[0];
        crate::geom::Rect { x, y, w, h }
    };
    let raw = surface.grey().to_vec();
    say!(
        "libra2-reader: page {page} of {} at {lw}x{lh}: the engine drew it in {} ms and its {} \
         picture(s) cost {} ms; the first is at {}..{} by {}..{}, {} pixels, drawn by {}",
        book.display(),
        drawn.engine_ms,
        drawn.pictures().len(),
        drawn.image_ms,
        at.x,
        at.right(),
        at.y,
        at.bottom(),
        at.w * at.h,
        "the engine, at the publisher's size and position"
    );

    // The picture's own rectangle, lifted out of a page so that the levels
    // reported are the PICTURE'S and not the paper's: a plate in eight levels
    // inside a page that is nine tenths white would report nine levels and
    // look almost continuous.
    let cut = |px: &[u8]| -> Vec<u8> {
        let mut out = Vec::with_capacity(at.w * at.h);
        for row in 0..at.h {
            let from = (at.y + row) * lw + at.x;
            out.extend_from_slice(&px[from..from + at.w]);
        }
        out
    };
    let write = |name: &str, px: &[u8], w: usize, h: usize| -> bool {
        let mut bytes = format!("P5\n{w} {h}\n255\n").into_bytes();
        bytes.extend_from_slice(px);
        let path = dir.join(name);
        match std::fs::write(&path, &bytes) {
            Ok(()) => true,
            Err(e) => {
                say!("libra2-reader: cannot write {}: {e}", path.display());
                false
            }
        }
    };
    let report = |what: &str, whole: &[u8], ms: Option<u128>| {
        let (page_distinct, page_solid) = grey::levels(whole);
        let picture = cut(whole);
        let (pic_distinct, pic_solid) = grey::levels(&picture);
        let cost = match ms {
            Some(ms) => format!(", in {ms} ms"),
            None => String::new(),
        };
        say!(
            "libra2-reader:   {what}: the picture is {pic_distinct} distinct levels \
             ({pic_solid} of them over 0.05 % of it) and the whole page is {page_distinct} \
             ({page_solid} over the floor){cost}"
        );
    };

    report("as the engine drew it", &raw, None);
    if !write("raw.pgm", &raw, lw, lh) || !write("raw.pic.pgm", &cut(&raw), at.w, at.h) {
        return EXIT_FAILED;
    }

    // WHAT THIS READER SHIPPED BEFORE THIS ROUND, run here on the same buffer
    // rather than measured in a second binary: `grey::quantise_body` is
    // unchanged and is still what a page of type gets, so the before column
    // and the after column are one run of one binary.
    let mut old = raw.clone();
    let began = Instant::now();
    grey::quantise_body(&mut old);
    let old_ms = began.elapsed().as_millis();
    report("through the body's eight levels", &old, Some(old_ms));
    if !write("old.pgm", &old, lw, lh) || !write("old.pic.pgm", &cut(&old), at.w, at.h) {
        return EXIT_FAILED;
    }

    let began = Instant::now();
    surface.to_greys(&drawn);
    let now_ms = began.elapsed().as_millis();
    let now = surface.grey().to_vec();
    report("through round 64's dither", &now, Some(now_ms));
    if !write("now.pgm", &now, lw, lh) || !write("now.pic.pgm", &cut(&now), at.w, at.h) {
        return EXIT_FAILED;
    }

    // AND THE WHOLE PAGE, WHICH IS THE BRIEF'S OWN BUDGET: the engine's
    // render, round 43's picture and the greys, which is everything
    // `Surface::render` does and everything a page turn on this page waits
    // for.
    let whole = drawn.engine_ms + drawn.image_ms;
    say!(
        "libra2-reader: the whole page is {} ms before ({} engine, {} picture, {old_ms} grey) \
         and {} ms after ({} engine, {} picture, {now_ms} grey)",
        whole + old_ms,
        drawn.engine_ms,
        drawn.image_ms,
        whole + now_ms,
        drawn.engine_ms,
        drawn.image_ms
    );
    say!("libra2-reader: six PGMs in {}", dir.display());
    0
}

/// A synthetic tap in the middle of the window the second layout opens in, and
/// how long it waited (round 64 item 2).
///
/// # What it proves, and why a thread is the honest way to do it
///
/// The reader's loop looks at the touchscreen when it comes round. The idle
/// slot calls into crengine, which has no interruption point in a parse or a
/// render, so a tap that arrives while the slot runs is not seen until the
/// slot is done: the reader is not polling slowly, it is not looking at all.
///
/// So the tap is a thread that notes `Instant::now()` a moment after the slot
/// starts, and the wait is the difference between that instant and the moment
/// the main thread comes back to look. A thread can do this without touching
/// the panel or the input device, which is what makes it measurable headlessly
/// and what makes it the same measurement on any book.
///
/// The run reports the wait TWICE: once with round 64's gate in force, which
/// is what the reader ships, and once with the gate bypassed, which is what
/// round 58c did. The second figure is the swallowed tap.
fn tap_bound(
    doc: &mut crengine::Document<'_>,
    book: &Path,
    applied: &typography::Applied,
    px_override: Option<u32>,
    bands: geom::Bands,
    ow: usize,
    oh: usize,
) -> i32 {
    use std::sync::mpsc;
    let bytes = std::fs::metadata(book).map(|m| m.len()).unwrap_or_default();
    let fits = turn::aside_fits_the_tap_bound(bytes);
    say!(
        "libra2-reader: {} is {bytes} bytes, and the gate says {}",
        book.display(),
        match &fits {
            Ok(()) => "a second layout may be opened at idle".to_string(),
            Err(why) => format!("no second layout: {why}"),
        }
    );

    // The tap: a thread that waits `TAP_AT_MS` and then says when it arrived.
    // Long enough that the slot has certainly started, short enough that it is
    // inside every open measured on this card.
    const TAP_AT_MS: u64 = 200;
    let tap = |work: &mut dyn FnMut() -> Result<usize, String>| -> (u128, Result<usize, String>) {
        let (send, take) = mpsc::channel::<Instant>();
        let hand = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(TAP_AT_MS));
            let _ = send.send(Instant::now());
        });
        let done = work();
        // The instant the loop comes back to look, which on the device is the
        // instant `inputs.wait` is called again.
        let looked = Instant::now();
        let _ = hand.join();
        let waited = match take.recv() {
            Ok(at) => looked.saturating_duration_since(at).as_millis(),
            Err(_) => 0,
        };
        (waited, done)
    };

    // WITH THE GATE, which is what the reader ships. A refused book does no
    // engine work at all in the slot, so the tap waits for the slot's own
    // arithmetic and nothing else.
    let mut with_the_gate = || -> Result<usize, String> {
        match &fits {
            Err(why) => Err(why.clone()),
            Ok(()) => book::open_aside(doc, book, applied, px_override, bands, ow, oh),
        }
    };
    let (gated_ms, gated) = tap(&mut with_the_gate);
    say!(
        "libra2-reader: with round 64's gate, a tap {TAP_AT_MS} ms into the idle slot waited \
         {gated_ms} ms, and the slot {}",
        match &gated {
            Ok(pages) => format!("laid the book out to {pages} pages"),
            Err(_) => "did no engine work at all".to_string(),
        }
    );
    if gated.is_ok() {
        doc.close_aside();
    }

    // WITHOUT IT, which is round 58c. This is the swallowed tap.
    let mut without_it =
        || -> Result<usize, String> { book::open_aside(doc, book, applied, px_override, bands, ow, oh) };
    let (open_ms, opened) = tap(&mut without_it);
    match &opened {
        Ok(pages) => say!(
            "libra2-reader: with the gate bypassed, the same tap waited {open_ms} ms while the \
             second layout parsed and laid the book out to {pages} pages"
        ),
        Err(e) => say!("libra2-reader: with the gate bypassed the second layout would not open: {e}"),
    }
    doc.close_aside();

    let bound = turn::TAP_BOUND_MS;
    if gated_ms > bound {
        say!(
            "libra2-reader: THE BOUND IS BROKEN: {gated_ms} ms is over the {bound} ms nothing \
             on the tap path may block for"
        );
        return EXIT_FAILED;
    }
    say!(
        "libra2-reader: the bound holds: {gated_ms} ms against {bound} ms, where round 58c was \
         {open_ms} ms"
    );
    0
}

/// A resume that lands in the middle of the second layout's parse, and what it
/// costs (round 64b item 1).
///
/// # What is being measured, and why it is not a tap
///
/// Round 64's `--tap` measures the reading loop: the reader owns the input
/// there, so work with no interruption point in it is a finger nobody answers,
/// and `turn::TAP_BOUND_MS` is the promise. This measures the other moment.
/// While the reader is PARKED - round 38's pre-open, or the park after Back -
/// the launcher owns the panel and the input and this process is blocked on a
/// signal, so there is no tap here to swallow at all. What there is is the
/// SIGUSR2 the launcher sends when somebody taps the plate: the handler sets a
/// flag, the parked loop reads it, and a flag set while crengine is parsing is
/// not read until crengine comes back.
///
/// So the wait is the parse's TAIL, and this measures it the way `--tap` does:
/// a thread notes `Instant::now()` a fixed moment into the work, and the wait is
/// the difference between that instant and the moment the loop comes back to
/// look. A thread rather than a real signal because the signal's own delivery
/// is instant and is not what is being measured, and because a handler
/// installed here would make this verb a different program from the one round
/// 58b's harness has always been.
///
/// # The four figures it reports
///
/// 1. what each of the two moments' rules says about this book;
/// 2. **the resume that lands mid-parse**, which is the round's own question;
/// 3. what the idle slot would have swallowed if it paid an Owed layout, which
///    is why that is gated too; and
/// 4. **a tap 200 ms after the resume**, with the second layout ready, which is
///    the reading loop doing no engine work at all.
fn resume_bound(
    doc: &mut crengine::Document<'_>,
    book: &Path,
    applied: &typography::Applied,
    px_override: Option<u32>,
    bands: geom::Bands,
    lw: usize,
    lh: usize,
) -> i32 {
    use std::sync::mpsc;
    let other = (lh, lw);
    let bytes = std::fs::metadata(book).map(|m| m.len()).unwrap_or_default();

    // 1. THE TWO RULES, on this book, side by side.
    for at in [turn::Moment::TheParkedWait, turn::Moment::TheIdleSlot] {
        say!(
            "libra2-reader: {} bytes in {}: {:?}",
            bytes,
            at.as_str(),
            turn::ask(turn::Other::NotYet, at, other, bytes)
        );
    }

    /// When the synthetic signal arrives, in milliseconds after the work
    /// starts. Round 64's own figure, so the two verbs are comparable.
    const AT_MS: u64 = 200;
    let synthetic =
        |work: &mut dyn FnMut() -> Result<usize, String>| -> (u128, Result<usize, String>) {
            let (send, take) = mpsc::channel::<Instant>();
            let hand = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(AT_MS));
                let _ = send.send(Instant::now());
            });
            let done = work();
            // The instant the parked loop comes back to look, which in
            // `parked_wait` is the `waking()` at the top of the next pass with
            // no sleep in between.
            let looked = Instant::now();
            let _ = hand.join();
            let waited = match take.recv() {
                Ok(at) => looked.saturating_duration_since(at).as_millis(),
                Err(_) => 0,
            };
            (waited, done)
        };

    // 2. THE RESUME, MID-PARSE. This is the work the parked wait does and the
    //    tail is the whole of what a reader who tapped would wait.
    let started = Instant::now();
    let mut open = || book::open_aside(doc, book, applied, px_override, bands, other.0, other.1);
    let (resume_ms, opened) = synthetic(&mut open);
    let parse_ms = started.elapsed().as_millis();
    match &opened {
        Ok(pages) => say!(
            "libra2-reader: the second layout parsed and laid the book out to {pages} pages in \
             {parse_ms} ms, and a resume {AT_MS} ms into it waited {resume_ms} ms"
        ),
        Err(e) => {
            say!("libra2-reader: the second layout would not open in the parked wait: {e}");
            return EXIT_FAILED;
        }
    }

    // 3. WHAT AN OWED LAYOUT COSTS, which is what a turn that could not swap
    //    leaves behind: the second document laid out for the shape the front is
    //    now in, owing one for the other. No parse this time, the formatter
    //    alone, and it is measured here because it is the figure the idle
    //    slot's Owed gate turns on.
    //
    //    AT THE FRONT'S OWN SURFACE AND NOT THE SECOND DOCUMENT'S, which is the
    //    whole of what makes it a relayout: a page size that has not moved
    //    meets `checkRenderContext` reporting nothing changed and the engine
    //    does no work at all (measured, 0 ms), which would be a measurement of
    //    nothing.
    let began = Instant::now();
    let mut again = || book::lay_out_aside(doc, applied, px_override, bands, lw, lh);
    let (owed_ms, laid) = synthetic(&mut again);
    let relayout_ms = began.elapsed().as_millis();
    match &laid {
        Ok(pages) => say!(
            "libra2-reader: the same second layout laid out again at {lw}x{lh} to {pages} \
             pages in {relayout_ms} ms, and a tap {AT_MS} ms into that waited {owed_ms} ms, \
             which is what the idle slot would swallow if it paid an Owed layout on this book"
        ),
        Err(e) => say!("libra2-reader: the second layout would not lay out again: {e}"),
    }

    // 4. AND THE TAP AFTER THE RESUME. The reader is back in front of the book
    //    with its second layout READY, so the idle slot asks its question and
    //    does no engine work at all. This is the decision the shipped reader
    //    takes, run here rather than described.
    let ready = turn::Other::Ready(other);
    let mut nothing = || -> Result<usize, String> {
        match turn::ask(ready, turn::Moment::TheIdleSlot, other, bytes) {
            turn::Ask::Nothing => Ok(0),
            asked => Err(format!("the idle slot asked for {asked:?} with a ready layout")),
        }
    };
    let (tap_ms, answered) = synthetic(&mut nothing);
    if let Err(e) = &answered {
        say!("libra2-reader: {e}");
        doc.close_aside();
        return EXIT_FAILED;
    }
    say!(
        "libra2-reader: with the second layout ready, a tap {AT_MS} ms into the idle slot waited \
         {tap_ms} ms and the slot did no engine work at all"
    );
    doc.close_aside();

    let bound = turn::TAP_BOUND_MS;
    if tap_ms > bound {
        say!(
            "libra2-reader: THE BOUND IS BROKEN: {tap_ms} ms is over the {bound} ms nothing on \
             the tap path may block for"
        );
        return EXIT_FAILED;
    }
    say!(
        "libra2-reader: the bound holds: {tap_ms} ms against {bound} ms; the resume that lands \
         mid-parse is {resume_ms} ms of the parse's own {parse_ms}, and it is the launcher's to \
         hold, not this reader's to answer"
    );
    0
}

/// This process's high water mark of resident memory, in kilobytes, or 0 where
/// the kernel does not say.
///
/// `VmHWM` and not `VmRSS`: the question a storage budget raises is how much
/// this reader ever needed at once, and a peak that has already been given
/// back is still a peak the device had to have. It is read from
/// `/proc/self/status`, which every Linux this runs on carries.
fn resident_kb() -> u64 {
    status_kb("VmHWM:")
}

/// What this process is holding RIGHT NOW, in kilobytes, or 0 where the kernel
/// does not say (round 58c).
///
/// `VmRSS` and not `VmHWM`, and here the difference is the other way round
/// from [`resident_kb`]: the question a second layout raises is what this
/// reader is holding at the moment it is about to ask for more, and a peak
/// from an hour ago that has since been given back is memory the device has.
fn resident_now_kb() -> u64 {
    status_kb("VmRSS:")
}

/// One kilobyte field out of `/proc/self/status`, which every Linux this runs
/// on carries.
fn status_kb(field: &str) -> u64 {
    let text = match std::fs::read_to_string("/proc/self/status") {
        Ok(text) => text,
        Err(_) => return 0,
    };
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(field) {
            return rest.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0);
        }
    }
    0
}

/// What this device can hand out without taking it from something, in
/// kilobytes, or 0 where `/proc/meminfo` cannot be read or parsed.
///
/// `libra2-ui/src/panel.rs`'s own reader does the work and carries the argument for
/// `MemAvailable` over `MemFree`. 0 is what the caller treats as "no room",
/// which is `available_kb`'s own rule said again: the answer to "I cannot
/// measure the memory" must not be "carry on as though it were fine".
fn memory_available_kb() -> u64 {
    match std::fs::read_to_string("/proc/meminfo") {
        Ok(text) => panel::available_kb(&text).unwrap_or(0),
        Err(_) => 0,
    }
}

/// The second layout of this book, opened or laid out again, at whichever of
/// the two moments the reader is in (round 58c, round 64b).
///
/// # Why the two moments are one function
///
/// The RULE differs between them and nothing else does: the idle slot asks
/// `turn::aside_fits_the_tap_bound` because a tap arriving while the engine
/// runs is not seen until it comes back, and a parked wait does not, because
/// the launcher owns the panel and the input there and no tap can reach this
/// loop at all. `turn::ask` is that one difference, with no engine near it and
/// a test for every arm; everything below is the same engine work said once.
///
/// The memory guard is asked HERE rather than in `turn::ask` because it is the
/// only part of the decision that needs the device: `/proc/meminfo` and
/// `/proc/self/status` as they are this second.
///
/// True when this call did engine work or changed the state, which is what says
/// the reader was not idle after all.
fn tend_the_aside(
    doc: &mut crengine::Document<'_>,
    v: &mut view::View,
    book_path: &Path,
    px_override: Option<u32>,
    at: turn::Moment,
    other: (usize, usize),
) -> bool {
    // A device without a gyro changes orientation only on explicit request.
    // Do not parse a second copy of a large book speculatively while parked.
    if !v.has_gyro {
        return false;
    }
    // The book's own size, which is what the idle slot's gate is asked about.
    // A book whose size cannot be read is a book too big (`turn.rs`), and in a
    // parked wait it is not asked about at all.
    let bytes = std::fs::metadata(book_path).map(|m| m.len()).unwrap_or_default();
    let applied = v.book_type.resolve(&v.device_type, &v.fallback);
    let bands = v.conf.bands();
    match turn::ask(v.other, at, other, bytes) {
        turn::Ask::Nothing => false,
        turn::Ask::Refuse(why) => {
            say!(
                "libra2-reader: no second layout of this book: {why}. Every quarter turn lays \
                 the book out again, which is what this reader did before round 58c."
            );
            v.other = turn::Other::Refused;
            true
        }
        // ROUND 64b: AN OWED LAYOUT THE LOOP MAY NOT PAY. The document is given
        // back rather than kept: a turn will not swap to one that owes a
        // layout, and every turn that cannot swap owes it another, so keeping
        // it would be megabytes held for a swap that can never happen here.
        // The next park builds a fresh one.
        turn::Ask::Drop(why) => {
            doc.close_aside();
            v.other = turn::Other::Dropped;
            say!(
                "libra2-reader: the second layout of this book owes a layout {} may not pay: \
                 {why}. It is given back, and the next park builds another.",
                at.as_str()
            );
            true
        }
        turn::Ask::Open(surface) => {
            let available = memory_available_kb();
            let resident = resident_now_kb();
            if let Err(why) = turn::room_for_a_second_layout(available, panel::MEMORY_FLOOR_KB) {
                say!(
                    "libra2-reader: no second layout of this book: {why}. Every quarter turn \
                     lays the book out again, which is what this reader did before round 58c."
                );
                v.other = turn::Other::Refused;
                return true;
            }
            let started = Instant::now();
            match book::open_aside(
                doc,
                book_path,
                &applied,
                px_override,
                bands,
                surface.0,
                surface.1,
            ) {
                Ok(pages) => {
                    let after_available = memory_available_kb();
                    let after_resident = resident_now_kb();
                    if after_available < panel::MEMORY_FLOOR_KB {
                        doc.close_aside();
                        v.other = turn::Other::Refused;
                        say!(
                            "libra2-reader: optional layout released: {after_available} kB \
                             available is below the {} kB reserve",
                            panel::MEMORY_FLOOR_KB
                        );
                        return true;
                    }
                    say!(
                        "libra2-reader: layout memory: RSS {resident} -> {after_resident} kB, \
                         marginal {} kB; available {available} -> {after_available} kB",
                        after_resident.saturating_sub(resident)
                    );
                    v.other = turn::Other::Ready(surface);
                    say!(
                        "libra2-reader: a second layout of this book is open at {}x{}, {pages} \
                         pages, in {} ms in {}, with {available} kB available and {resident} kB \
                         resident. A quarter turn is now a page render.",
                        surface.0,
                        surface.1,
                        started.elapsed().as_millis(),
                        at.as_str()
                    );
                }
                Err(e) => {
                    say!(
                        "libra2-reader: {e}. This book keeps one layout, so every quarter turn \
                         lays it out again."
                    );
                    doc.close_aside();
                    v.other = turn::Other::Refused;
                }
            }
            true
        }
        turn::Ask::LayOutAgain(surface) => {
            let started = Instant::now();
            match book::lay_out_aside(doc, &applied, px_override, bands, surface.0, surface.1) {
                Ok(pages) => {
                    v.other = turn::Other::Ready(surface);
                    say!(
                        "libra2-reader: the second layout of this book is laid out again at \
                         {}x{}, {pages} pages, in {} ms in {}",
                        surface.0,
                        surface.1,
                        started.elapsed().as_millis(),
                        at.as_str()
                    );
                }
                Err(e) => {
                    say!(
                        "libra2-reader: {e}. The second layout is being given up, so every \
                         quarter turn lays the book out again."
                    );
                    doc.close_aside();
                    v.other = turn::Other::Refused;
                }
            }
            true
        }
    }
}

/// How a parked wait ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Parked {
    /// The launcher asked for the page back.
    Woke,
    /// A stop signal arrived.
    Stopped,
    /// The launcher that parked this reader is gone, so nobody will ever ask.
    Orphaned,
}

/// Wait for a reopen or shutdown while the launcher owns the panel.
///
/// A tap on Home can request this reader at any time. The same size gate as
/// the foreground loop therefore applies to optional orientation preparation.
/// Large books keep the current layout ready and defer the other layout until
/// an actual rotation, avoiding an uninterruptible parse on the reopen path.
#[allow(clippy::too_many_arguments)]
fn parked_wait(
    doc: &mut crengine::Document<'_>,
    v: &mut view::View,
    book_path: &Path,
    px_override: Option<u32>,
    other: (usize, usize),
    nice_after: i32,
    idle_work: &mut libra2_ui::idlework::Work,
    mut each_pass: impl FnMut(),
) -> Parked {
    let began = Instant::now();
    // The settle is spent once. Whatever the ask answers - a second layout
    // open, the device saying no, nothing to do - the state it leaves means the
    // next pass asks for nothing, so this is a belt on top of that rather than
    // the rule itself.
    let mut settled = false;
    loop {
        if waking() {
            return Parked::Woke;
        }
        if stopping() {
            return Parked::Stopped;
        }
        each_pass();
        // A LAUNCHER THAT DIED WHILE THIS WAS WAITING. init respawns it and the
        // fresh one knows nothing about this process, so nobody will ever send
        // the signal that ends this wait.
        if hold::launcher_pid().is_none() {
            return Parked::Orphaned;
        }
        if !settled && began.elapsed().as_millis() >= turn::PARKED_ASIDE_SETTLE_MS {
            settled = true;
            // THE LOWEST PRIORITY THERE IS, for as long as nobody is waiting
            // for this, which is round 38's own rule for the pre-open's parse
            // and the same argument: the launcher is drawing a screen somebody
            // is looking at, on one core, and this is work nobody has asked
            // for. `nice_after` is what the caller holds afterwards - 19 for a
            // pre-open, which gets its priority back at the tap, and 0 for a
            // park, which never gave it up.
            renice(PREOPEN_NICE);
            let did = tend_the_aside(
                doc,
                v,
                book_path,
                px_override,
                turn::Moment::TheParkedWait,
                other,
            );
            if nice_after != PREOPEN_NICE {
                renice(nice_after);
            }
            // AND THE TWO FLAGS AGAIN AT ONCE, with no sleep in between: a wake
            // that landed while the engine ran has been sitting in the flag for
            // as long as the parse's tail, and every millisecond after this
            // line is one the reader who tapped would wait on top of it.
            if did {
                continue;
            }
        }
        // AND THE WORK LOCK IS DROPPED ACROSS THIS SLEEP, which is what
        // lets the device suspend behind the screen while a book is parked.
        //
        // A parked reader is the quietest this process ever is: laid out,
        // drawn, nothing owed, waiting to be tapped. It is also the state the
        // device spends most of its life in. Until round 91 the lock taken at
        // startup was simply held through all of it, so libra2-powerd could
        // never take the exclusive lock and transparent idle was silently off
        // in the app it matters most in. Found on the bench, 22 September
        // 2026: the reader held it through ninety seconds of an untouched
        // device.
        //
        // Only the sleep is unlocked. tend_the_aside above is real work and
        // keeps the lock, which is the whole point of a cooperative lease.
        //
        // SAFETY: poll with a null array and a length of zero is a sleep with
        // no descriptors, and this process's handlers are installed without
        // SA_RESTART, so a signal ends it at once.
        let slept = idle_work.wait(true, || unsafe {
            libc::poll(std::ptr::null_mut(), 0, PARKED_POLL_MS as libc::c_int);
        });
        if let Err(error) = slept {
            say!("libra2-reader: lost idle work ownership while parked: {error}");
            return Parked::Stopped;
        }
    }
}

fn run() -> i32 {
    let mut idle_work = match libra2_ui::idlework::Work::from_env() {
        Ok(work) => work,
        Err(error) => {
            say!("libra2-reader: cannot acquire idle work ownership: {error}");
            return 1;
        }
    };
    let opened_at = Instant::now();
    // Throttle for the not-quiet diagnostic below; see its comment.
    let mut not_quiet_said = Instant::now() - Duration::from_secs(120);
    let signals_ready=install_stop_signals();
    if libra2_ui::platform::session::LifecyclePaths::from_env().acknowledge_ready(signals_ready).is_err() {
        say!("libra2-reader: could not confirm lifecycle readiness");
        return 1;
    }

    // --- what to open ------------------------------------------------------
    //
    // LIBRA2_OPEN is the contract's "open THIS" (docs/apps.md section 4). My
    // Library sets it when a reader taps a file this app's manifest claims; a
    // tile launch does not set it at all. This reader has no browser of its
    // own, so a tile launch has nothing to do and says so rather than opening
    // something nobody asked for.
    let book_path = match std::env::var_os("LIBRA2_OPEN") {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => {
            say!(
                "libra2-reader: no LIBRA2_OPEN, so there is no book to open: tap a book in My \
                 Library, because this reader has no file browser of its own yet."
            );
            return EXIT_NO_BOOK;
        }
    };
    // Checked here rather than trusted, for the same reason koreader-launch.sh
    // checks it: the listing the reader tapped can be a minute old on a panel
    // that holds its last frame with no power, and a card can be pulled
    // between the listing and the tap.
    if !book_path.is_file() {
        say!(
            "libra2-reader: {} is not there any more, so there is nothing to open.",
            book_path.display()
        );
        return EXIT_NO_BOOK;
    }
    let source = resident::Source::read(&book_path);
    // WHERE THE BOOK WAS OPENED FROM, which is the whole of the top bar's Back
    // label: `library` reads "Back to My Books" and anything else reads "Back
    // to Home" (docs/apps.md section 4, and libra2-ui/src/bands.rs for the rule).
    // Absent is not a fault: the probe starts this binary by hand, and a
    // wrapper from an older launcher will not set it either.
    let mut from = std::env::var("LIBRA2_OPEN_FROM").unwrap_or_default();
    // AND WHETHER IT IS A BOOK OR A DOCUMENT (round 49, docs/apps.md section
    // 4). THE READER TRUSTS THE LAUNCHER AND SAYS WHICH IT GOT: the launcher
    // is the process that knows where the tap came from and whether the
    // library indexes the path, and a second opinion here would be a second
    // rule about what a book is.
    //
    // Absent is a book, which is every launch before this round and every
    // start by hand; a word this build has never heard of is said out loud and
    // then read the same way, which is `wake=`'s own rule.
    let kind_word = std::env::var(openkind::KIND_VAR).unwrap_or_default();
    if openkind::unknown(&kind_word) {
        say!(
            "libra2-reader: {}={kind_word:?} is not a word this build knows, so this open \
             is being treated as a book",
            openkind::KIND_VAR
        );
    }
    let mut kind = openkind::Kind::parse(&kind_word);
    say!("libra2-reader: {}", openkind::said(kind, &book_path));
    // AND WHERE IN THE BOOK TO LAND (round 21, docs/apps.md section 4).
    //
    // Home's long-press menu has three rows that are about a book rather than
    // in it - View Details, Annotations, and the Stats card's own tap - and
    // all three are this reader's sheets. The launcher names the destination
    // in one word; `sheets::Landing` decides what landing there means, and an
    // absent variable is the ordinary open, which is every other launch there
    // has ever been.
    //
    // ROUND 55 PUT A FOURTH KIND OF DESTINATION IN THE SAME VALUE: a PLACE in
    // the book, which is what Search's IN BOOKS row taps to. `sheets::position`
    // is what tells one from a sheet, and the word is kept beside the landing
    // because the two are halves of one value.
    let mut open_to = std::env::var(OPEN_TO_VAR).unwrap_or_default();

    // --- what this reader is allowed to hold -------------------------------
    //
    // THE HOOK BEFORE THE PANEL, because it is what decides who owns the power
    // key for the whole of this run and the answer has to be settled before a
    // finger or a button can arrive. libra2-ui/src/hold.rs carries the argument;
    // the short version is that `powerd_core.c` holds the BUTTON off as well
    // as the idle clock while the file is there, so taking the hook and not
    // also taking the key would be a book you cannot sleep out of.
    //
    // ROUND 38 MADE "BEFORE THE PANEL" THE WHOLE OF THE RULE. It used to be
    // taken on this line; it is taken below, once it is known whether this
    // reader is going to draw at all, and again at the tap for one that is
    // not. A pre-opened book must not hold a device awake.
    let mut hook = hold::Hook::new();

    // AND WHETHER THIS READER CAN PARK. Parking is giving the panel to
    // somebody and blocking until they give it back, so it needs a launcher to
    // give it to; started by hand - the probe, a shell - closing the book is
    // still exiting, exactly as it was in every build before round 9.
    let resident = hold::launcher_pid().is_some();
    say!(
        "libra2-reader: this reader {} park: {}",
        if resident { "can" } else { "cannot" },
        if resident {
            "the launcher started it, so Back gives the panel back and keeps the book open"
        } else {
            "no launcher started it, so Back closes the book and exits"
        }
    );

    // --- ROUND 38: IS THIS THE PRE-OPEN OF THE CURRENT READ? ---------------
    //
    // `docs/apps.md` section 4a's own vocabulary, one more variable in the
    // launch environment: this reader was started with nobody looking at it,
    // to do the expensive half of an open - the engine, the parse, the layout,
    // the table of contents, the annotations - and then WAIT. The first tap on
    // Home's plate is therefore a resume and not a start, and it costs what a
    // resume costs.
    //
    // What it must not do is anything a reader would see or feel: it does not
    // open the panel, it does not take the sleep hook, it draws no frame, it
    // writes no record, it asks no network anything, and it starts no reading
    // session. Every one of those belongs to the moment somebody actually
    // opens the book, and all of them are below the wait.
    //
    // IT ONLY MEANS ANYTHING WITH A LAUNCHER BEHIND IT. Nobody else can send
    // the SIGUSR2 that ends the wait, so a reader started by hand with this
    // set would park itself for ever. It is reported and ignored.
    let asked_parked = std::env::var_os(PARKED_VAR).is_some_and(|v| v == "1");
    let start_parked = asked_parked && resident;
    if asked_parked && !resident {
        say!(
            "libra2-reader: {PARKED_VAR} is set but no launcher started this reader, so there \
             is nobody to ask for the page back. Opening the book normally."
        );
    }
    // THE SLEEP HOOK, and it is taken here for every start that is going to
    // draw something. A PRE-OPEN DOES NOT TAKE IT: the hook holds the idle
    // clock AND the power button off (`powerd_core.c`), so a reader parked
    // behind Home holding it would be a device that never slept and a power
    // key nobody answered. It is taken at the tap instead, below, which is the
    // first moment this process owns a screen.
    if !start_parked {
        hook.take();
    }
    if start_parked {
        // THE LOWEST PRIORITY THERE IS, for as long as nobody is waiting for
        // this. Home has just drawn its first frame and the reader is about to
        // spend seconds of CPU parsing a book nobody has asked for yet, on a
        // single core; a launcher that stuttered under its own pre-open would
        // be worse than a slow first open. It is given back at the wake.
        renice(PREOPEN_NICE);
        say!(
            "libra2-reader: starting parked at nice {PREOPEN_NICE}: {} is being opened before \
             it is tapped, and nothing is drawn until it is",
            book_path.display()
        );
    }

    // --- the panel, measured and then given straight back -------------------
    //
    // ROUND 38 MOVED THE OPEN DOWN TO THE FIRST FRAME, and what is left here
    // is the measurement: how big the surface is and which way up it is, which
    // the engine needs before it can lay a page out.
    //
    // The reason is the pre-open. A reader that starts parked must not be an
    // OPENER of /dev/fb0, because the driver's explicit-update latch is
    // released when the last opener closes the node (`libra2-ui/src/panel.rs` carries the
    // whole argument), and a parked reader holding the node open would leave
    // the launcher with a panel nothing could drive after the next app exited.
    // So the node is opened, asked two questions and closed again, and the
    // real one is opened at the moment there is a frame to put on it.
    //
    // It costs an open, two ioctls, an mmap and a close on every start,
    // parked or not, and it takes no latch: the latch is taken by the first
    // MXCFB_SEND_UPDATE and nothing here sends one.
    //
    // AND ON THE reMARKABLE 2 IT IS NOT EVEN A CONNECTION. There the panel is
    // the session's and this process is a client of it, so `panel_facts`
    // answers from the profile: no socket, no SCM_RIGHTS memfd and no 5 MB
    // MAP_SHARED mapping made and dropped one line later. The claim is taken
    // by the first Update there, which is the same sentence round 38 already
    // writes about the mxcfb latch.
    let fb_path = std::env::var("LIBRA2_FB").unwrap_or_else(|_| FB_PATH.to_string());
    let (panel_natural, panel_xres, panel_yres) = match fb::Framebuffer::panel_facts(&fb_path) {
        Ok(facts) => (facts.rotation, facts.xres, facts.yres),
        Err(e) => {
            say!("libra2-reader: cannot open the panel at {fb_path}: {e}");
            return EXIT_FAILED;
        }
    };
    {
        let (lw, lh) = panel_natural.logical_size(panel_xres, panel_yres);
        if lw == 0 || lh == 0 {
            say!("libra2-reader: the panel reports a {lw} by {lh} surface, which is not one.");
            return EXIT_FAILED;
        }
    }

    // --- where this reader's two homes are, reader round 11 ----------------
    //
    // `state` is the contract's LIBRA2_STATE_DIR on p1 and is CACHE: the two
    // handshake files below live in it, and so does the powered-off face the
    // launcher pre-renders for a halt that reads it from p1 by an absolute
    // path. `data` is LIBRA2_DATA_DIR on the card and is everything a reader
    // would be upset to lose - every position, every note, every highlight,
    // the reading record, `reader.conf`, `face.conf` and `cover.pgm`.
    //
    // The launcher sets LIBRA2_DATA_DIR only when p3 is mounted, so with the
    // card on a computer the two are the same directory and `store` says so
    // twice. Loud and not fatal: refusing to open a book because a partition
    // is missing helps nobody, and a reader whose notes are about to be thrown
    // away by the next flash should be told rather than find out afterwards.
    let state = store::state_dir();
    let data = store::data_dir();
    for line in store::fallback_warnings() {
        say!("libra2-reader: {line}");
    }
    // AND WHAT AN EARLIER BUILD LEFT ON p1 COMES ACROSS, ONCE. Every build
    // before this one kept all of it in `state`, so a reader upgrading through
    // the updater has positions and notes on a partition the update has just
    // replaced - or is about to.
    for line in store::migrate(&state, &data) {
        say!("libra2-reader: {line}");
    }
    // AND ROUND 37'S CARRY, WHICH GOES THE OTHER WAY, ONCE. Every build
    // between reader round 11 and this one kept `cover.pgm` and every book's
    // `<sha>.thumb.pgm` on the card beside the durable records. They are
    // pictures this engine can make again out of a book that has not changed,
    // which is the definition of cache in `docs/apps.md` section 4, so they
    // move to p1 - and they are MOVED rather than copied, because what "left
    // behind" would mean here is dead weight on a reader's card for ever.
    for line in store::migrate_cache(&data, &state) {
        say!("libra2-reader: {line}");
    }
    if data != state {
        say!(
            "libra2-reader: reading state: {} (on the card, survives a p1 flash)",
            data.display()
        );
    }

    // --- the settings ------------------------------------------------------
    let conf_path = data.join(conf::FILE);
    let mut settings = match std::fs::read_to_string(&conf_path) {
        Ok(text) => conf::Conf::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => conf::Conf::default(),
        Err(e) => {
            say!(
                "libra2-reader: cannot read {}: {e}. Running on the shipping settings.",
                conf_path.display()
            );
            conf::Conf::default()
        }
    };
    if !libra2_ui::platform::capabilities().gyro && settings.rotate == conf::Rotate::Auto {
        settings.rotate = conf::Rotate::Portrait;
    }
    // WHERE THE TWO HANDSHAKE FILES ARE (docs/apps.md section 4a). The
    // launcher hands both over; the defaults under the state directory are
    // what a reader started by hand gets, so tools/page-turn-probe.sh can
    // drive the whole park-and-resume cycle with no launcher in front of it.
    let panel_file = hold::panel_file(&state);
    let open_file = hold::open_file(&state);

    // THIS BOOK'S OWN BARS, reader round 9, out of the second line of its
    // position file.
    //
    // Round 4 shipped `bars=` in reader.conf as the LAST state and said what
    // per book would cost; this is that, and the fallback is what makes it
    // free: a book with no state of its own opens with the bars where the
    // device left them, which is exactly the behaviour round 4 shipped. So no
    // book anybody already has changes on the first open, and every book gets
    // a state of its own on the first close.
    // RULING OF 5 SEPTEMBER 2026: A BOOK OPENS WITH THE BARS AWAY, ALWAYS.
    // Stock opens every book on the page alone, and Justin asked for the same
    // ("it opens with top and bottom bars on which should not be the default").
    // The per-book state round 9 keeps is still written on the way out and is
    // still read here, but only to say what it was: the page comes up bare,
    // and a tap in the middle brings the bars up as it always did.
    match store::load_bars(&book_path) {
        Some(b) => say!(
            "libra2-reader: this book was closed with the bars {}, and opens with them away",
            if b { "up" } else { "away" }
        ),
        None => say!("libra2-reader: this book has no bars state of its own yet, and opens with them away"),
    }
    settings.bars = false;

    // THIS BOOK'S OWN TYPOGRAPHY, out of the sidecar beside its position
    // (reader round 5). An absent file is an untouched record, which is what
    // every book that has never had a control moved in it has, and an
    // untouched record overrides nothing about the book.
    let mut book_type = store::load_typography(&book_path);

    // The rotation the settings ask for, applied before anything is laid out:
    // a locked landscape is a landscape surface from the first frame and not a
    // portrait one that turns a moment later.
    let mut want = wanted_rotation(settings.rotate, panel_natural);
    if want != panel_natural {
        say!(
            "libra2-reader: reader.conf locks the screen to {}, so the panel starts on              {want:?} rather than {:?}",
            settings.rotate.as_str(),
            panel_natural
        );
    }
    let (mut lw, mut lh) = want.logical_size(panel_xres, panel_yres);

    // --- the engine --------------------------------------------------------
    let engine_settings = match book::Settings::read(lw as u32, lh as u32) {
        Ok(settings) => settings,
        Err(e) => {
            say!("libra2-reader: {e}");
            return EXIT_FAILED;
        }
    };
    say!(
        "libra2-reader: {lw}x{lh}, the engine renders at {panel} dpi so a CSS pixel is \
         {dots} dot(s), fallback face {face}, {faces} face(s) in the \
         list, page box {bx},{by} {bw}x{bh}, hyphenation {hyph}, fonts {fonts}, data {data}",
        panel = book::render_dpi(),
        dots = libra2_ui::geom::css_px_at(1, book::render_dpi()),
        face = engine_settings.face,
        faces = engine_settings.faces.len(),
        bx = geom::MARGIN_LEFT,
        by = geom::MARGIN_TOP,
        bw = lw - geom::MARGIN_LEFT - geom::MARGIN_RIGHT,
        // The shipping box, which is what the engine is started with; the two
        // bands and the Margins sheet move it, and the line that says so is
        // the typography one below.
        bh = geom::Geom::new(lw, lh).body().h,
        hyph = book::HYPHENATION,
        fonts = engine_settings.font_dir.display(),
        data = engine_settings.data_dir.display()
    );
    let mut engine = match book::start(&engine_settings) {
        Ok(engine) => engine,
        Err(e) => {
            say!("libra2-reader: {e}");
            return EXIT_FAILED;
        }
    };

    // A FACE THIS DEVICE NO LONGER HAS IS NOT A FACE. A record can name a
    // family that has since come off the card, and the engine's answer to a
    // family it does not have is to fall back silently, which is the one thing
    // libra2-reader/src/fonts.rs exists to prevent. So it is reported and the book
    // goes back to Publisher Default.
    if let Some(typography::Face::Named(name)) = book_type.face.clone() {
        if !engine_settings.faces.iter().any(|f| *f == name) {
            say!(
                "libra2-reader: this book asks for {name:?}, which is not in {}. Opening on \
                 Publisher Default.",
                engine_settings.font_dir.display()
            );
            book_type.face = None;
        }
    }

    // THE TYPOGRAPHY GOES IN BEFORE THE OPEN, and it has to: the shim records
    // what it is told on the handle and applies the whole set as the document
    // is built, so setting it afterwards would lay the book out twice.
    // libra2-reader/src/book.rs's `Typeset` says the same thing at length.
    let applied = book_type.resolve(&settings.typography, &engine_settings.face);
    let bands = settings.bands();
    let box_ = book::page_box(applied.margin_extra, applied.vertical, bands, lw, lh);
    say!(
        "libra2-reader: typography: {} ({}) at {} px, leading {} %, side margins {} and {}, \
         page rows {} to {} ({} box, header {}, footer {}), justification {}, weight {}",
        applied.face,
        // ROUND 44: WHICH FACE POLICY IS IN FORCE, said out loud, because the
        // difference is invisible on a book that names no family and is the
        // whole page on a book that does.
        if applied.face_chosen {
            "the body face, so the publisher's stay on headings"
        } else {
            "a fallback only, so the publisher's stand everywhere"
        },
        book::font_pixels(applied.font_px, engine_settings.font_px_override),
        applied.spacing_percent,
        box_.0,
        box_.2,
        box_.1,
        lh - box_.3 as usize,
        applied.vertical.as_str(),
        if bands.header { "on" } else { "off" },
        if bands.footer { "on" } else { "off" },
        match applied.justify {
            None => "the publisher's".to_string(),
            Some(true) => "full".to_string(),
            Some(false) => "left".to_string(),
        },
        match applied.weight {
            None => "the engine's own".to_string(),
            Some((w, g)) => format!("{w} at gamma {}.{:02}", g / 100, g % 100),
        }
    );
    if let Err(e) = book::apply(&mut engine, &applied, engine_settings.font_px_override, lw, lh, bands)
    {
        say!("libra2-reader: {e}");
        return EXIT_FAILED;
    }

    let mut doc = match engine.open(&book_path) {
        Ok(doc) => doc,
        Err(e) => {
            say!("libra2-reader: {} would not open: {e}", book_path.display());
            return EXIT_FAILED;
        }
    };
    let pages = match doc.page_count() {
        Ok(pages) => pages,
        Err(e) => {
            say!("libra2-reader: {} laid out to no pages: {e}", book_path.display());
            return EXIT_FAILED;
        }
    };
    let resumed = book::restore(&mut doc, &book_path);
    say!(
        "libra2-reader: {} laid out to {pages} pages in {} ms, {}",
        book_path.display(),
        opened_at.elapsed().as_millis(),
        if resumed { "resuming where it was left" } else { "opening at the beginning" }
    );

    // The book's own facts, read once: they cannot change while it is open.
    let title = doc.title().unwrap_or_default();
    let author = doc.author().unwrap_or_default();
    // ONE CALL, TWO SHAPES. `chapter::Entry` is the header band's own view of
    // the table - a title and a start page, and nothing the engine has to be
    // asked for twice - and `sheets::TocItem` is the sheet's, which also needs
    // the depth for the indent and the xpointer for the tap. Both come out of
    // the same `doc.toc()`, so the band and the sheet cannot disagree about
    // what chapter a page is in.
    let entries = match doc.toc() {
        Ok(entries) => entries,
        Err(e) => {
            say!(
                "libra2-reader: the engine would not give the table of contents ({e}), so the \
                 header band names the book rather than the chapter and the sheet says the book \
                 has none."
            );
            Vec::new()
        }
    };
    let mut toc: Vec<chapter::Entry> = entries
        .iter()
        .map(|e| chapter::Entry { title: e.title.clone(), page: e.page as usize })
        .collect();
    let toc_items: Vec<sheets::TocItem> = entries
        .into_iter()
        .map(|e| sheets::TocItem {
            title: e.title,
            depth: e.depth,
            page: e.page as usize,
            position: e.position.into_string(),
        })
        .collect();
    // Read the printed-page map beside the contents for the first frame.
    // Both are refreshed after layout changes, not on ordinary repaints.
    // EPUB 3 may carry a page-list and EPUB 2 a page-map; many books have neither.
    let page_list: Vec<(String, usize)> = match doc.page_list() {
        Ok(list) => list.into_iter().map(|e| (e.label, e.page as usize)).collect(),
        Err(e) => {
            say!(
                "libra2-reader: the engine would not give the page list ({e}), so Adobe page \
                 numbers have nothing to count in this book."
            );
            Vec::new()
        }
    };
    // THE BOOK'S OWN LANGUAGE, which is the OPF's `dc:language` (round 54).
    // Read once beside the table of contents, for the page list's reason: the
    // dictionary order needs it and a call per long press would be a call per
    // long press. A book that names none is an ordinary book and this is
    // empty, which every reader of it treats as "no preference".
    let book_language = match doc.language() {
        Ok(tag) => tag.trim().to_string(),
        Err(e) => {
            say!(
                "libra2-reader: the engine would not say what language this book is ({e}), so \
                 the dictionaries are asked in the order they are on the shelf."
            );
            String::new()
        }
    };
    say!(
        "libra2-reader: {:?} by {:?}, {} entries in the table of contents, {} in the page list, \
         language {:?}",
        title,
        author,
        toc.len(),
        page_list.len(),
        book_language
    );

    // THIS BOOK'S ANNOTATIONS, out of the third sidecar (reader round 6).
    //
    // Round 7 writes them; this round reads them, and resolving each one to a
    // page and a chapter happens ONCE, here, because it is a call into the
    // engine per annotation and the sheet is opened over and over.
    let mut annotations = store::load_notes(&book_path);
    resolve_notes(&mut doc, &mut annotations, &toc, pages as usize);
    if !annotations.is_empty() {
        say!("libra2-reader: {} annotation(s) in this book", annotations.len());
    }

    // EVERY DICTIONARY THIS DEVICE HAS (round 54): the image's, if it carries
    // one, then one per folder on the card. An empty shelf is not a failure:
    // it is an image built without the payload and a card nobody has copied a
    // dictionary onto, and everything else in this reader still works.
    //
    // ONCE, here, which is what makes a broken folder one sentence rather than
    // one per long press.
    let mut dictionaries =
        dict::Shelf::open(&dict_dir(), &card_dict_dir(), &settings.dictionaries_off);
    if dictionaries.entries.is_empty() {
        say!(
            "libra2-reader: no dictionary at {} and none under {}, so a lookup says so rather \
             than opening an empty panel.",
            dict_dir().display(),
            card_dict_dir().display()
        );
    }
    for d in &dictionaries.entries {
        // THE HEADER'S NUMBER AND NOT THE INDEX'S. `Dictionary::len` walks the
        // index, and walking it is exactly what this shelf no longer does in
        // front of the first frame: WordNet's is 3 MB off the card. The header
        // says how many headwords it claims; where the index disagrees, the
        // first lookup says so, as it always did.
        say!(
            "libra2-reader: dictionary {:?} in {:?}, {}, {}{}, {}",
            d.name,
            d.folder,
            match d.dictionary.headwords_claimed() {
                Some(n) => format!("{n} headwords by its header"),
                None => "no headword count in its header".to_string(),
            },
            if d.languages.known() { d.languages.label() } else { "languages not named".into() },
            if d.dictionary.compressed() { ", compressed" } else { "" },
            if d.enabled { "on" } else { "off" }
        );
    }

    // --- the window --------------------------------------------------------
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    if let Err(e) = slint::platform::set_platform(Box::new(ReaderPlatform {
        window: window.clone(),
        start: Instant::now(),
    })) {
        say!("libra2-reader: Slint would not take the platform: {e:?}");
        return EXIT_FAILED;
    }
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
    let win = match readerui::ReaderWindow::new() {
        Ok(win) => win,
        Err(e) => {
            say!("libra2-reader: the reading view would not build: {e:?}");
            return EXIT_FAILED;
        }
    };
    let queue: Queue = Rc::new(RefCell::new(VecDeque::new()));
    wire(&win, &queue);

    let mut frame = vec![Rgb565Pixel(0xffff); lw * lh];
    // THE SAME PAGE IN THE PANEL'S OWN LAYOUT, MADE AT A PARK FOR A SLEEP
    // (round 14p part A).
    //
    // Round 14o part B made the wake's frame a blit of `frame` rather than a
    // render of it, and the bench then measured that blit at 296 ms: a
    // transpose of 2.1 million pixels and a widening of each one, on a 1 GHz
    // core, with a reader standing over the panel. None of it depends on the
    // moment of the press, so it is done at the PARK, after the panel has been
    // handed back and while the launcher is drawing the face, and the wake
    // copies. `libra2-ui/src/fb.rs`'s `Native` carries the argument.
    //
    // THE FLAG BESIDE IT IS DARK MODE, because an inverted page is inverted
    // into this buffer at the park rather than at the wake. It cannot move
    // while this reader is parked - nobody can reach the settings sheet - and
    // it is checked at the wake all the same, because a copy is a picture and
    // an unchecked one would be the wrong picture rather than a slower right
    // one.
    //
    // 8.5 MB, held from a park for a sleep until the frame that ends it. A
    // park for anything else keeps nothing: the ordinary resume renders.
    let mut parked_native: Option<(fb::Native, bool)> = None;
    let mut surface = page::Surface::new(lw, lh);
    let mut pages_image = view::Pages::new(lw, lh);
    // The Advanced sheet's two panes, at the two widths fb-120449 measures.
    // They are different by design: stock's divider is at x 632 in a box
    // running 100 to 1163, which leaves 530 px on the left and 528 on the
    // right (libra2-ui/src/geom.rs).
    let g0 = geom::Geom::new(lw, lh);
    let mut after_pane = view::Panes::new(g0.adv_pane(1).w, g0.adv_pane(1).h);
    // The scrub preview's own page, and the card it is scaled into (round 7).
    //
    // A SECOND PAGE BUFFER, allocated here with the other two and never again,
    // which is round 3's rule kept: the card is the destination page rendered
    // whole and then scaled, so it needs a page of its own and a drag must not
    // allocate one. 2.1 MB on a device with 509.
    let mut card_grey = vec![0xffu8; lw * lh];
    let card = view::Card::new(&g0);

    // --- the view ----------------------------------------------------------
    win.set_has_frontlight(libra2_ui::platform::capabilities().frontlight);
    win.set_page_buttons(view::page_buttons_code(libra2_ui::platform::page_buttons()));
    win.set_has_gyro(libra2_ui::platform::capabilities().gyro);
    let fl = sysfs::frontlight(Path::new(sysfs::BACKLIGHT));
    let (light_total, light_warmth) = sysfs::frontlight_adopt(&fl);
    let mut v = view::View::new(lw, lh);
    v.conf = settings.clone();
    v.has_gyro = libra2_ui::platform::capabilities().gyro;
    // The board's page keys, as the profile has them. Reading settings page
    // one draws its BUTTON CONTROLS band off this and drops the band whole
    // on a board with no key at all.
    v.page_buttons = libra2_ui::platform::page_buttons();
    v.from = from.clone();
    v.at.title = title.clone();
    v.at.pages = pages as usize;
    v.brightness = light_total;
    v.warmth = light_warmth;
    // NATURAL LIGHT (round 53): the minute last looked at and the percent
    // last written, so the channel moves once a minute and only when the
    // schedule has moved it a whole percent.
    let mut natural_minute: i64 = -1;
    let mut battery_checked = std::time::Instant::now();
    let mut natural_step: Option<u8> = None;
    v.warmth_available = fl.can_warm();
    v.book_type = book_type.clone();
    v.device_type = settings.typography.clone();
    v.faces = engine_settings.faces.clone();
    v.fallback = engine_settings.face.clone();
    update_battery(&mut v);
    v.clock = strip_clock();
    v.toc = toc_items;
    v.notes = annotations;
    v.author = author.clone();
    v.page_list = page_list;
    // THE SHELF AND THE BOOK'S OWN LANGUAGE (round 54). The engine's
    // `getLanguage` is the OPF's `dc:language`, and it is what puts the
    // dictionary of this book's language on the panel's first page.
    v.dicts = view::Shelved::of(&dictionaries);
    v.book_language = book_language.clone();
    // WHAT THE FIRST TURN OF THIS BOOK WILL BE DECIDED ON (round 58b item 3).
    // The last relayout this device measured for this book, out of the book's
    // own sidecar. `None` is a book nobody has turned, and it means the first
    // turn answers with a frame and measures the number for every turn after.
    v.relayout_ms = store::load_relayout(&book_path);
    // THE TWO READING RECORDS (reader round 8). The device's is five keys in
    // reader.conf and the book's is its fourth sidecar; `Time remaining` and
    // the statistics sheet read the book's over the device's.
    let mut book_speed = store::load_speed(&book_path);
    v.device_speed = settings.speed;
    v.book_speed = book_speed;
    if book_speed.pages > 0 {
        say!(
            "libra2-reader: this book's record: {} page(s) in {} second(s) over {} session(s)",
            book_speed.pages, book_speed.seconds, book_speed.sessions
        );
    }
    let (v_now, v_offset) = clock_now();
    v.now = v_now;
    v.utc_offset = v_offset;

    // The search sheet's own board, which is the shell's: libra2-ui/src/keyboard.rs lays
    // it out, and `Go` is the word stock's own search sheet commits with
    // (IMG_2497).
    let mut board = keyboard::Keyboard::on_surface(COMMIT_WORD, lw as i32, lh as i32);
    v.keyboard_top = board.top().max(0) as usize;
    v.search.recent = settings.searches.clone();

    // THE BENCH'S WAY INTO THE DICTIONARY PANEL, and it is no longer the only
    // one: round 7's long press opens it with the word under the finger,
    // through the engine's own point to node call (`cre_word_at` over
    // `getNodeByPoint`), which is what round 6 said this was waiting for. The
    // hook stays because it is what a bench with no finger uses, and because
    // `tests/89d` and the probe both drive it.
    if let Ok(word) = std::env::var("LIBRA2_READER_LOOK_UP") {
        if !word.trim().is_empty() {
            look_up(&mut v, &dictionaries, word.trim());
        }
    }

    if let Err(e) = surface.render(&mut doc) {
        say!("libra2-reader: {e}");
        return EXIT_FAILED;
    }
    update_where(&mut v, &mut doc, &toc);

    // --- ROUND 38: THE PRE-OPEN'S WAIT --------------------------------------
    //
    // Everything above this line is the expensive half of an open and none of
    // it is visible: the engine, the document, the layout, the table of
    // contents, the page list, the annotations, the dictionary and the first
    // page rendered into a buffer nobody can see. Everything BELOW it is the
    // half a reader can feel, and none of it happens until somebody taps.
    //
    // THIS IS NOT A PARK. A park hands the panel back, and this reader has
    // never had it: it writes no panel file and sends the launcher no signal,
    // because the launcher is not waiting for anything and a SIGUSR1 would
    // have it repaint a screen nothing had changed. What it shares with a park
    // is the wait itself and the two ways out of it, so the shapes match on
    // purpose.
    // WHEN THE PLATE WAS TAPPED, for a reader that was pre-opened, and none
    // for one that was not. It is what the first frame's own line is measured
    // from below: `opened_at` for a pre-opened reader is the moment the
    // launcher started it, which can be an hour ago, and a first-frame time
    // measured from there would be true and useless.
    let mut tapped_at: Option<Instant> = None;
    if start_parked {
        say!(
            "libra2-reader: parked before the first frame, {} ms after start, with {} laid \
             out to {pages} pages. Waiting to be tapped.",
            opened_at.elapsed().as_millis(),
            book_path.display()
        );
        // ROUND 64b ITEM 1: AND THE SECOND LAYOUT IS BUILT IN THIS WAIT. The
        // launcher owns the panel and the input, this reader owns neither and
        // is looking at neither, so the 2.9 seconds a second layout costs
        // cannot swallow a tap here. It stays at `PREOPEN_NICE` for it, which
        // is what this whole phase runs at.
        let ended = parked_wait(
            &mut doc,
            &mut v,
            &book_path,
            engine_settings.font_px_override,
            (lh, lw),
            PREOPEN_NICE,
            &mut idle_work,
            || {},
        );
        if ended != Parked::Woke {
            // The second document first, which is the park's own order and the
            // way out's: the front one owns this book's cache file, and the two
            // must never be alive around a write of it.
            doc.close_aside();
            v.other = turn::Other::NotYet;
        }
        match ended {
            // Nothing has been read and nothing has been written, so the honest
            // answer is to go quietly.
            Parked::Orphaned => {
                say!(
                    "libra2-reader: the launcher that pre-opened this book is gone, so nobody \
                     will ask for the page. Nothing was read and nothing was written; closing."
                );
                return EXIT_NO_BOOK;
            }
            Parked::Stopped => {
                say!(
                    "libra2-reader: asked to stop while parked before the first frame. Nothing \
                     was read and nothing was written."
                );
                return EXIT_NO_BOOK;
            }
            Parked::Woke => {}
        }
        tapped_at = Some(Instant::now());
        // THE PRIORITY GOES BACK, because somebody is now waiting for this.
        renice(0);
        // AND WHAT THE LAUNCHER ACTUALLY ASKED FOR. A pre-open is a guess -
        // the Home record's own current read - and a reader is entitled to tap
        // a different book in My Library instead. That is reader round 9's own
        // answer and it is the same one: a fresh start of this process, in
        // place, so the launcher's bookkeeping does not change.
        if let Some(req) = hold::requested(&open_file) {
            if !resident::reusable(&book_path, source, &req.book) {
                say!(
                    "libra2-reader: the launcher asked for {}, which differs from the file that was \
                     pre-opened. Starting again in place.",
                    req.book.display()
                );
                // exec does not run Rust or engine destructors. Release both
                // layouts and their archive/cache handles before replacing us.
                doc.close_aside();
                drop(doc);
                drop(engine);
                let e = std::os::unix::process::CommandExt::exec(
                    std::process::Command::new("/proc/self/exe")
                        .env("LIBRA2_OPEN", &req.book)
                        .env("LIBRA2_OPEN_FROM", &req.from)
                        .env(OPEN_TO_VAR, &req.to)
                        // ROUND 49: AND WHAT THE LAUNCHER SAYS THIS ONE IS.
                        // It comes off the open file rather than out of this
                        // process's environment, which holds the kind of the
                        // book that was PRE-OPENED and not of the one somebody
                        // has just tapped.
                        .env(openkind::KIND_VAR, &req.kind)
                        .env_remove(PARKED_VAR),
                );
                say!(
                    "libra2-reader: could not start again for {}: {e}. Closing.",
                    req.book.display()
                );
                return EXIT_FAILED;
            }
            // The same book, so the only things that can have moved are where
            // the reader came from and where in the book to land.
            if req.from != from {
                from = req.from.clone();
                v.from = from.clone();
            }
            // AND THE KIND, for completeness rather than because it can move:
            // this is the same book, and the kind is a fact about the path.
            // Refreshing it costs nothing and means the one place that decides
            // is the launcher on every route rather than on most of them.
            kind = openkind::Kind::parse(&req.kind);
            open_to = req.to;
        }
        // AND NOW THE THINGS A READER CAN FEEL, in the order the ordinary
        // start does them: the sleep hook first, because it decides who owns
        // the power key, and then the panel below.
        hook.take();
        // AND WHAT THE WAIT BUILT, which is round 64b's own stamp: a reader
        // that comes out of the pre-open with its second layout ready turns in
        // one page render from its first quarter turn.
        say!(
            "libra2-reader: tapped, {} ms after this reader was pre-opened, with the second \
             layout {}",
            opened_at.elapsed().as_millis(),
            v.other.as_str()
        );
    }

    // --- the panel, for real ------------------------------------------------
    //
    // Opened HERE and not at the top, which is round 38's change: see the
    // measurement above. From this line on this process is an opener of
    // /dev/fb0 and must stay one until it parks or exits.
    let mut panel = match fb::Framebuffer::open(&fb_path) {
        Ok(panel) => panel,
        Err(e) => {
            say!("libra2-reader: cannot open the panel at {fb_path}: {e}");
            return EXIT_FAILED;
        }
    };
    // The rotation the settings asked for, which the measurement above
    // settled. A fresh Framebuffer knows only what the node says.
    panel.rotation = want;
    let (pw, ph) = panel.logical_size();
    if (pw, ph) != (lw, lh) {
        say!(
            "libra2-reader: the panel came up {pw}x{ph} where the book was laid out for \
             {lw}x{lh}. Closing rather than drawing a page through geometry nobody laid it \
             out for."
        );
        return EXIT_FAILED;
    }

    // WHERE THE LAUNCHER ASKED THIS OPEN TO LAND (round 21), composed INTO
    // the first frame. It sat after the frame until 6 September 2026, so that
    // "open to first frame" measured the page alone, and the bench saw what
    // that buys: a tap on the Reading stats card flashed the last page read
    // and then drew the sheet over it. The first thing on the glass is the
    // thing the finger asked for; the timing line simply includes the sheet.
    let landing = sheets::Landing::parse(&open_to);
    let land_at = sheets::position(&open_to).map(str::to_string);
    if landing != sheets::Landing::Page || land_at.is_some() {
        match &land_at {
            Some(at) => land_at_position(&mut v, &mut doc, &mut surface, &toc, at),
            None => land_on(&mut v, &mut doc, &book_path, landing),
        }
    }

    // --- the first frame ---------------------------------------------------
    //
    // GC16 over the whole panel, because what is on the glass at this moment
    // is the launcher's own screen and every pixel of it has to go. This is
    // the frame the probe's "open to first frame" measures, so it is also the
    // one paint this reader WAITS for: the number is only honest if it ends
    // when the panel has actually been driven.
    publish_page(&win, &mut pages_image, &surface, &mut doc, &mut v);
    match draw_and_blit(&window, &panel, &mut frame, lw, lh, refresh::Reason::FirstFrame, settings.dark) {
        Some(marker) => {
            if let Err(e) = panel.wait_for_update(marker) {
                // Not fatal: the page is in the framebuffer and the update was
                // sent. Only the waiting failed, and the driver's own bound is
                // eight seconds either way.
                say!("libra2-reader: the panel would not say when it was done: {e}");
            }
        }
        None => say!("libra2-reader: the first frame painted nothing, which cannot be right."),
    }
    match tapped_at {
        // A PRE-OPENED READER MEASURES FROM THE TAP (round 38), because that
        // is the wait a reader actually had; the number from the start is said
        // beside it so the two are never confused for one another.
        Some(tapped) => say!(
            "libra2-reader: first frame on the glass {} ms after the tap, and {} ms after \
             this reader was pre-opened",
            tapped.elapsed().as_millis(),
            opened_at.elapsed().as_millis()
        ),
        None => say!(
            "libra2-reader: first frame on the glass {} ms after start",
            opened_at.elapsed().as_millis()
        ),
    }

    // THE INPUT IS OPENED THE MOMENT THE FIRST FRAME IS ON THE GLASS, before
    // the cache entry, the cover, the powered-off face and the landing below,
    // which between them take a second or more (2.8 s on a cold open of A
    // Trade of Blood, 6 September 2026). evdev hands a client nothing from
    // before its open, so a tap in that window reached nobody: the first tap
    // on a freshly opened book did nothing and the second worked. The block
    // used to sit after the housekeeping; nothing in it depends on any of it.
    // --- the way in --------------------------------------------------------
    // THE POWER KEY COMES WITH THE HOOK AND ONLY WITH IT. With the hook ours,
    // libra2-powerd has stood down for both the idle clock and the button, so
    // the short press is this reader's to answer; without it the daemon is
    // still doing what it does on the launcher's own pages and a reader that
    // answered the key as well would be a third owner of a key that has two.
    let watching = if hook.ours() { input::Watch::WithPower } else { input::Watch::PagesAndTouch };
    let mut inputs = match input::Input::open_watching(watching) {
        Ok(inputs) => inputs,
        Err(e) => {
            say!("libra2-reader: cannot read /dev/input: {e}");
            book::remember(&mut doc, &book_path, settings.bars, v.relayout_ms);
            return EXIT_FAILED;
        }
    };
    // Copied out before the loop: `poll` takes the whole Input by &mut, so the
    // mapping below cannot borrow it. They are read once at open and do not
    // change.
    let (x_min, x_max, y_min, y_max) = (inputs.x_min, inputs.x_max, inputs.y_min, inputs.y_max);
    if x_max <= x_min || y_max <= y_min {
        say!(
            "libra2-reader: no touch axes were read off any node, so nothing on the glass can \
             be tapped. The page keys still turn pages."
        );
    }

    // THE ENGINE'S CACHE ENTRY FOR THIS BOOK, FINISHED HERE (round 38).
    //
    // AFTER THE FIRST FRAME, for the cover's own reason: nothing on the glass
    // depends on it and it is a write to p1.
    //
    // AND IT HAS TO BE DONE BY HAND. The engine creates the cache file during
    // the first render, gives itself a tenth of a second and then postpones
    // the body of the write; the only thing that finishes it on its own is the
    // document's destructor. This reader `exec`s itself for a different book
    // (reader round 9), and an exec runs no destructor at all, so without this
    // call the second open of a book would find a cache file with nothing in
    // it and parse the book again. `Document::finish_cache` is the write, with
    // no time limit, and it says in the same breath which kind of open this
    // was.
    match doc.finish_cache() {
        Ok(true) => say!(
            "libra2-reader: this open read {} back out of the engine's cache rather than \
             parsing it",
            book_path.display()
        ),
        Ok(false) => say!(
            "libra2-reader: this open parsed {}, and its cache entry is written, so the next \
             open of it is a warm one",
            book_path.display()
        ),
        Err(e) => say!(
            "libra2-reader: the engine could not finish this book's cache entry: {e}. The \
             book is open and correct; the next open of it is a cold one."
        ),
    }

    // The cover and the facts, on the way IN as well as on the way out: the
    // launcher's sleep card is composed from them and a reader can put the
    // device to sleep on the first page (round 17c part B2).
    //
    // AFTER THE FIRST FRAME, and deliberately: the cover is a scaled decode
    // that DEVIATIONS 406 measured at 5.6 ms native and 34.7 under qemu, and
    // "open to first frame" is the number the probe exists to take. Nothing on
    // the glass depends on it, so it happens once the page is up.
    //
    // AND THIS IS THE ONLY PLACE EITHER PICTURE IS EVER RENDERED (round 37).
    // A book's cover does not change, so the second open of a book asks the
    // engine for nothing and the way OUT asks it for nothing at all.
    write_face(&mut doc, &book_path, &win, &mut v, &data, &state, kind, Pictures::IfMissing);
    // AND THE PICTURE A SWITCHED-OFF DEVICE WEARS, composed here rather than
    // by the launcher on the way back from every app. After the first frame,
    // for the cover's own reason.
    prerender_off_face(&data, &state, "after the first frame");

    // The launcher's own escape hatch, honoured here so that a unit set up
    // once is set up for everything on it.
    let mirror_x = libra2_ui::platform::touch_mirror_x();
    let mirror_y = libra2_ui::platform::touch_mirror_y();

    // The stale-tap window, armed once, here. The tap that started this reader
    // was on the glass a moment ago in a list of books; the first page is on
    // the glass now, in the same place. Refusing touch for the launcher's own
    // 800 ms is what stops that one finger from turning a page nobody asked to
    // turn. Page keys are not inhibited: a key is not a place on the screen
    // and cannot be aimed at the wrong thing.
    let mut inhibit = input::Inhibit::new();
    inhibit.arm(Instant::now());

    // THE POWER KEY'S OWN WINDOW AFTER A RESUME (round 14l item 2).
    //
    // The press that ends a sleep is classified on its release and the release
    // lands the instant userspace runs again, at a reader that has just
    // retaken the hook and the key. On build 460 that read as a fresh short
    // press 55 ms after the page came back, this reader parked for a second
    // sleep, and the kernel refused it because the first cycle was still on
    // its way up. `hold::Woke` is the second in which that press is one press
    // arriving twice, and it opens on the launcher's `wake=deep` and on this
    // reader's own two clocks - the rule `libra2-powerd` uses, so a sleep
    // nobody mentioned is seen here too.
    let mut woke = hold::Woke::new();

    let mut turns: u32 = 0;
    let mut wiki: Option<wikipedia::Page> = None;
    let mut wiki_fetch = wikipedia::Fetch::new(data.join("wikipedia"));
    // ROUND 30. The account is read once, here, and never again: it is on the
    // card and a card that goes to a computer takes the book with it. Opening
    // it costs one small file read on a device that has one and nothing at all
    // on a device that has not.
    let mut syncer =
        sync::Sync::open(Path::new(sysfs::BOOKS_MOUNT), &data, &sync::scratch_dir());
    if syncer.on() {
        say!(
            "libra2-reader: reading progress is shared as {:?} with {}",
            syncer.account.username,
            syncer.account.server
        );
    }
    // What `turns` was at the last push, so that the once-a-minute rule is
    // only ever asked about after a page has actually moved. Nothing is pushed
    // by a reader sitting on one page for an hour.
    let mut pushed_at_turn: u32 = 0;
    // AND THE ONE QUESTION, asked here rather than in the loop: this is the
    // moment a reader has just picked the device up, and it is the only moment
    // where "you were further on somewhere else" is worth interrupting for.
    //
    // THIS ONE DOES WAIT, and it is the only thing in this round that does.
    // The answer is what decides whether a question is drawn at all, so there
    // is nothing to do with it later; it is bounded at `kosync::PROGRESS_TIMEOUT`,
    // which is KOReader's own five seconds; it happens once per open; and it
    // is AFTER the first frame above, so the page a reader came for is already
    // on the glass while it runs. What it can cost, on a device with an
    // account and a network that is up but not answering, is up to five
    // seconds before the first finger is acted on. Every other call this round
    // makes is started and collected instead.
    open_sync(&mut syncer, &mut doc, &book_path, pages, &mut v);
    // The first frame predates the network reply. Publish the question now,
    // before accepting input, so it cannot remain invisible until a page tap.
    if v.sync_ask.is_some() {
        publish_page(&win, &mut pages_image, &surface, &mut doc, &mut v);
        let _ = draw_and_blit(
            &window, &panel, &mut frame, lw, lh,
            refresh::Reason::ScreenChange, settings.dark,
        );
    }
    let mut admitted = false;
    let mut code = 0;
    // The Aa icon's own clock, for the long press that puts every control back
    // to untouched. See `view::is_long_press`.
    let mut aa_down: Option<Instant> = None;
    // And the PAGE's, which is round 7's selection: where the finger landed and
    // when. It is armed by the scene's own page area, disarmed by a lift or by
    // a finger that travels further than a tap, and fired at the foot of this
    // loop when the 800 ms is up with the finger still down - which is what
    // makes it a press and not a lift.
    let mut page_down: Option<(Instant, (usize, usize))> = None;
    // AND WHETHER THIS GESTURE HAS ALREADY BEEN A LONG PRESS.
    //
    // Slint reports `clicked` on the way up whatever happened while the finger
    // was down, and a finger that rested on one word for a second has not
    // travelled, so `zones::is_tap` would call it a tap and the page would
    // turn out from under the selection that had just appeared. This is set
    // when the press fires and read by the tap that follows it.
    let mut long_pressed = false;
    // THE LEFT EDGE'S OWN DRAG, which is round 8's `Swipe left edge to adjust
    // brightness` row (fb-120625). It is armed on a finger landing inside
    // `zones::EDGE_BAND_PX` with nothing else on the glass, moved by the raw
    // touch events - which is where a drag of this kind can be read, because
    // the scene reports a move to whichever element is under it - and
    // disarmed on the lift.
    /// Which light an edge swipe moves (round 53, item 2): the left edge is
    /// brightness, as it has been since round 8, and the right edge is warmth.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum EdgeLight {
        Brightness,
        Warmth,
    }
    let mut edge_drag: Option<(usize, f32, EdgeLight)> = None;
    // A hand on the warmth wins for the rest of the sitting: the schedule
    // does not take back a warmth the reader has just set with a finger.
    let mut natural_held = false;
    // WHERE THE FINGER WENT DOWN, so the release can ask whether the gesture
    // between them was a page swipe (round 36). It is the only thing in this
    // loop that has both ends of a gesture: the scene is handed a press and a
    // release and has no ruler between them, exactly as it has no clock for
    // the long press.
    let mut down_at: Option<(usize, usize)> = None;
    // AND WHETHER IT WENT DOWN ON A PAGING BAR. A drag on the thumb travels
    // further than a swipe does, so a gesture that started in the bar's own
    // column belongs to the bar and to nothing else: paging on the swipe as
    // well would turn two pages, and dispatching the release off the panel
    // would take the finger's lift away from the bar altogether.
    let mut down_on_bar = false;
    // WHICH END BUTTON OF THE SLIDER IS HELD, and when its next step is due.
    // The scene reports the finger landing and lifting and owns no clock, so
    // the repeat is measured here, exactly as the long press is.
    let mut scrub_held: Option<(i32, Instant)> = None;
    // AND THE READING RECORD. `reading` is this session's own, folded into the
    // book's and the device's on the way out; `last_turn` is when the last
    // page was counted, which is what bounds a gap.
    let mut reading = speed::Speed::default();
    let mut last_turn = Instant::now();
    // AND WHEN THIS SITTING BEGAN, which is round 22 and the whole of what
    // makes a week tellable from this record. It travels with `reading`: both
    // are reset at a park and both are set again on the resume, because a park
    // and a resume are two sittings and that is also the truth - the reader
    // went Home.
    let mut session_started = started_now();
    // THE PINCH, reader round 9: where this gesture started and what the font
    // size step was then, plus when the last span arrived so a gesture can be
    // told from the next one. `libra2-ui/src/input.rs` reports the distance between two
    // fingers and nothing more; everything a pinch IS lives here.
    let mut pinch: Option<(i32, u32)> = None;
    let mut pinch_at: Option<Instant> = None;
    // AND WHETHER THIS GESTURE HAS BEEN A PINCH, which is `long_pressed`'s
    // rule for the same reason: two fingers that come off the glass report a
    // click through the scene, and a lift that turned the page after a pinch
    // would turn it out from under the size the reader had just chosen.
    let mut pinched = false;
    // WHY THIS READER IS ABOUT TO GIVE THE PANEL BACK, when it is.
    //
    // Set by the Back control, by a held page key, by the power key, and by
    // the launcher's own SIGUSR1. It is read at the top of the loop rather
    // than acted on where it is set, for the reason every other act in this
    // reader is: parking closes the framebuffer, and doing that inside a
    // callback or halfway through a batch of events would pull the panel out
    // from under the pass that is still running.
    let mut park_now: Option<panel::Release> = None;
    // HOW LONG THIS READER HAS BEEN LEFT ALONE (round 58c), which is the whole
    // of what says whether the seconds a second layout costs may be spent now.
    // Put back to now by every pass that did anything at all: an event off the
    // nodes, a frame on the glass, a turn, a park.
    let mut still_since = Instant::now();
    let mut typography_due: Option<Instant> = None;

    'reading: loop {
        if stopping() {
            say!("libra2-reader: asked to stop; saving the page and closing the book.");
            break 'reading;
        }

        // THE PANEL FAILED UNDER US. On the reMarkable 2 the timing
        // controller belongs to the session: when a drive fails the session
        // parks and blanks the panel, exits 70 and lets the tablet go back to
        // stock, and every frame this process paints into the shared surface
        // after that goes nowhere. The twelve apps get this through
        // `appsleep::checkpoint`; the reader is not an appsleep app, so it
        // gets the same check once a pass, beside the stop. The session's own
        // cancel is what actually ends this process, and this is the belt
        // beside that brace: it saves the page rather than being SIGTERMed
        // mid-frame.
        if fb::panel_fault_seen() {
            say!("libra2-reader: the panel failed under the display owner; saving the page and \
                  closing the book.");
            break 'reading;
        }

        // ROUND 30: THE PUSH THAT IS OUT, COLLECTED. One Option test on every
        // pass and a waitpid with WNOHANG only when there is something to
        // collect. Nothing here ever waits: see libra2-reader/src/sync.rs.
        syncer.reap_push();

        // ROUND 30: A PAGE TURN PUSHES, AT MOST ONCE A MINUTE.
        //
        // At the top of the loop rather than at each of the three places a
        // page is turned, for `park_now`'s reason: this forks a process, and
        // doing that halfway through a batch of input events would be a
        // hundred milliseconds of a finger's gesture spent on a network. It is
        // two integer comparisons on every other pass.
        if turns != pushed_at_turn && syncer.due_on_turn(Instant::now()) {
            pushed_at_turn = turns;
            share_position(&mut syncer, &mut doc, &book_path, pages, false);
        }

        // THE LAUNCHER ASKED FOR THE PANEL. It is a park and not a stop: the
        // book stays open, the engine stays up, and the next SIGUSR2 puts the
        // page back without paying for any of it again.
        if parking() {
            if resident {
                // The reMarkable session only uses this signal for sleep.
                // Its Back and power-off paths request an orderly exit.
                let reason=if std::env::var("INKHUB_REMARKABLE_SESSION").as_deref()==Ok("1") {
                    panel::Release::Sleep
                } else {panel::Release::Back};
                park_now.get_or_insert(reason);
            } else {
                // A SIGUSR1 arriving at a reader with no launcher behind it is
                // somebody's mistake, and parking would be a dead screen. Say
                // so and carry on reading.
                say!(
                    "libra2-reader: a SIGUSR1 arrived but no launcher started this reader, \
                     so there is nobody to hand the panel to. Carrying on."
                );
            }
        }

        // --- the park ------------------------------------------------------
        //
        // docs/apps.md section 4a, in order, and the order is the contract:
        // save, close the framebuffer and the input, release the hook, write
        // the panel file, signal, block. The file is written AFTER the
        // framebuffer is closed because its presence means the panel is free -
        // not that it is about to be - and the launcher acts on it the instant
        // it sees it.
        //
        // ROUND 37 REORDERED WHAT "SAVE" MEANS, and `hold::Step` carries the
        // argument at length. The position is one small file and the only
        // thing the launcher's next frame could be wrong about, so it goes
        // first; the panel goes second; everything else happens while the
        // launcher is already drawing and this reader is parked with all the
        // time in the world. Build 425 wrote two engine-rendered covers,
        // 1.6 MB of PGM, two records, the reading record, the sittings file, a
        // network push and reader.conf, all onto a card mounted `flush`, and
        // ALL OF IT in front of the launcher's first frame.
        if let Some(why) = park_now.take() {
            wiki_fetch.cancel();
            wiki = None;
            win.set_wiki_open(false);
            say!("libra2-reader: parking ({}): the page, then the panel.", why.as_str());
            let mut order = hold::Order::new();

            // 0. THE SECOND LAYOUT, GIVEN BACK BEFORE ANYTHING ELSE (round
            //    58c). A parked reader is holding memory at the exact moment
            //    `panel::MEMORY_FLOOR_KB` exists to protect, which is a second
            //    app being started, so it holds as little as it can: the whole
            //    of the second document goes here, and the idle slot opens
            //    another one after the tap that brings this reader back.
            //
            //    It is also what keeps the two documents from ever being alive
            //    around a write of this book's cache file, which the front one
            //    owns.
            if v.other.open() {
                doc.close_aside();
                say!(
                    "libra2-reader: the second layout of this book is given back with the panel"
                );
            }
            v.other = turn::Other::NotYet;

            // 1. THE POSITION. One small file, and the only one that has to be
            //    right before anybody else draws anything.
            order.did(hold::Step::Position);
            book::remember(&mut doc, &book_path, settings.bars, v.relayout_ms);

            // 1b. THE SITTING, before the panel (round 79). The launcher
            //    composes Home's stats card off sessions.read the moment it
            //    sees the panel is free, so a sitting written after the
            //    handback is a card one sitting behind on every return. The
            //    percentage first, because the two records carry it: engine
            //    bookkeeping in memory, no file. Then three records of tens
            //    of bytes each. And it is still the safe half rather than the
            //    tidy one: a parked reader taken down by the memory floor has
            //    already counted its reading.
            update_where(&mut v, &mut doc, &toc);
            order.did(hold::Step::Session);
            book_speed =
                end_session(&mut settings, &book_speed, &reading, session_started, &book_path, &v);
            reading = speed::Speed::default();

            // 2. THE PANEL, and nothing else between here and there.
            //
            //    The panel and the input, in that order and both really gone:
            //    the driver's explicit-update latch releases when the LAST
            //    opener of /dev/fb0 closes it, so a leaked mapping here would
            //    leave the launcher with a panel it cannot drive
            //    (libra2-ui/src/panel.rs).
            order.did(hold::Step::Panel);
            // WHAT THE PANEL WAS, taken before it goes: the shape, the pixel
            // format, the stride and the rotation are what a surface has to be
            // turned into for the wake to be a copy (round 14p part A), and
            // once the mapping is closed there is nothing left to ask.
            let layout = panel.layout();
            drop(panel);
            drop(inputs);
            // The daemon gets its key and its idle clock back for as long as
            // this reader is not in front.
            hook.release();

            hold::release_panel(&panel_file, why.as_str());
            let told = hold::tell_launcher();
            say!(
                "libra2-reader: the panel is free ({}) and the launcher was {}",
                panel_file.display(),
                if told { "told" } else { "NOT told, so it will notice on its next look" }
            );

            // 3. AND EVERYTHING ELSE, while the launcher draws.
            order.did(hold::Step::Face);
            write_face(&mut doc, &book_path, &win, &mut v, &data, &state, kind, Pictures::Never);
            // The picture a switched-off device wears. It is composed here
            // rather than by the launcher on the way back, which is the whole
            // of round 37 item 3: the page has moved, so the face has to say
            // so, and this process is the one with nothing else to do.
            order.did(hold::Step::OffFace);
            prerender_off_face(&data, &state, "on the way out of the book");
            order.did(hold::Step::Conf);
            save_conf(&conf_path, &settings);

            // ROUND 30: THE POSITION GOES NOW, and now is AFTER the panel has
            // been handed over rather than before it.
            //
            // A park is one of the two moments the other device is about to be
            // picked up, so it pushes whatever the once-a-minute clock says.
            // But the launcher is waiting for this panel, and putting anything
            // at all between "the reader was asked to park" and "the panel is
            // free" is putting it in front of the launcher's next frame. The
            // position is already written to the `.pos` above, which is what
            // says who moved last, so pushing it a few milliseconds later
            // costs nothing and costs the reader nothing at all.
            //
            // The parked wait below reaps it.
            order.did(hold::Step::Push);
            share_position(&mut syncer, &mut doc, &book_path, pages, true);
            pushed_at_turn = turns;

            // ROUND 14P PART A: AND THE PAGE GOES INTO THE PANEL'S OWN LAYOUT,
            // so that the wake is a copy rather than a transpose.
            //
            // LAST OF ALL THE PARK'S STEPS, and that is the whole of where it
            // belongs. The panel has been free since step 2 and the launcher
            // has been drawing the face over it since; this is one core, so
            // anything this process does now is time the face is not getting.
            // The position, the records and the push are the ones somebody is
            // owed if this reader is taken down by the memory floor while it
            // waits. This one is owed to nobody: what it buys is a quarter of
            // a second at the wake, and the wake is at least a `pm` and a
            // kernel suspend away.
            //
            // ONLY FOR A SLEEP. A park for the launcher's own screen ends in
            // an ordinary resume, which renders (the tap that ends it may have
            // been on a different book, a different way back or a sheet), so a
            // buffer kept for it would be 8.5 MB held for a copy nothing asks
            // for.
            //
            // AND DARK MODE IS BAKED IN HERE. `blit_last_frame` inverts the
            // frame on its way past when the page is dark; a copy has nothing
            // to invert on the way past, so the inversion happens now, into
            // the buffer, and is put back in `frame` immediately after.
            if why == panel::Release::Sleep {
                let began = Instant::now();
                if settings.dark {
                    invert_frame(&mut frame, lw, 0, 0, lw, lh);
                }
                parked_native = Some((fb::Native::of(layout, &frame, lw), settings.dark));
                if settings.dark {
                    invert_frame(&mut frame, lw, 0, 0, lw, lh);
                }
                say!(
                    "libra2-reader: this page is kept in the panel's own layout for the wake, \
                     {} ms, and the wake's frame is a copy of it",
                    began.elapsed().as_millis()
                );
            }

            // AND THE ORDER IS SAID OUT LOUD, so that it is a fact in the log
            // of the device it happened on rather than a claim in a comment.
            report_order(&order, "park");

            // Blocked, and cheaply.
            //
            // `poll` with no descriptors and a timeout, rather than a sleep,
            // because this reader's handlers are installed WITHOUT SA_RESTART
            // (see install_stop_signals) and a poll interrupted by a signal
            // returns EINTR rather than being restarted. So a SIGUSR2 ends
            // this wait the instant it arrives; the timeout is only the
            // backstop against one delivered between the flag being taken and
            // this loop beginning, and the clock the orphan check runs on.
            // ROUND 64b ITEM 1: AND THE SECOND LAYOUT IS BUILT IN THIS WAIT
            // TOO. The park gave it back a moment ago, at the handover, because
            // that is the instant `panel::MEMORY_FLOOR_KB` exists to protect
            // and the launcher may be about to start another app. Ten still
            // seconds later the launch has happened or it has not, the memory
            // guard is asked again with the figures as they are then, and the
            // parse is spent where no tap can reach this loop. The pre-open's
            // wait is the same function and the same rule.
            //
            // The push started at the park is collected on every pass of it:
            // that loop is already awake every PARKED_POLL_MS and a waitpid
            // with WNOHANG is nothing beside it.
            let ended = parked_wait(
                &mut doc,
                &mut v,
                &book_path,
                engine_settings.font_px_override,
                (lh, lw),
                0,
                &mut idle_work,
                || {
                    syncer.reap_push();
                },
            );
            // THE NUMBER THIS ROUND IS JUDGED ON starts here: from the wake to
            // the page on the glass, which is what the probe's resumed leg
            // measures from the other side.
            let woke_at = Instant::now();
            if ended != Parked::Woke {
                // The second document goes first, which is this park's own
                // order: the front one owns this book's cache file and the two
                // must never be alive around a write of it.
                doc.close_aside();
                v.other = turn::Other::NotYet;
            }
            match ended {
                Parked::Orphaned => {
                    say!(
                        "libra2-reader: the launcher that parked this reader is gone, so nobody \
                         will ask for the page back. The book is saved; closing."
                    );
                    return code;
                }
                Parked::Stopped => {
                    say!("libra2-reader: asked to stop while parked; the book is saved.");
                    return code;
                }
                Parked::Woke => {}
            }

            // --- and back ---------------------------------------------------
            //
            // A DIFFERENT BOOK IS A FRESH START, and it is a fresh start of
            // THIS PROCESS rather than a new one. Everything this function
            // holds is about one book - the table of contents, the page list,
            // the annotations resolved to pages, the surfaces the engine
            // renders into - so opening another one means building all of it
            // again, and an exec is the honest way to say so: the launcher's
            // bookkeeping does not change because the pid does not change, and
            // the reader pays exactly the cold start they would have paid.
            //
            // Resuming the SAME book is the fast path this whole round exists
            // for, and it is the branch below: two opens and a paint.
            let mut land = sheets::Landing::Page;
            // ROUND 55: the place in the book, when the launcher named one.
            let mut land_at: Option<String> = None;
            // ROUND 14K ITEM 2: is the page this reader is about to draw the
            // first frame after a DEEP SLEEP?
            //
            // It cannot be worked out here: a SIGUSR2 is the same signal
            // whether this reader has been parked behind My Library for a
            // second or behind an unpowered panel for a fortnight. The
            // launcher was awake for the difference and says so in the open
            // file, and false is what every path that could not read one gives
            // - which is safe, because the page goes down as one GC16 full
            // either way.
            let mut waking = false;
            // ROUND 14O PART B: IS THE SCENE THIS READER IS ABOUT TO DRAW THE
            // SCENE IT ALREADY HAS IN ITS BUFFER?
            //
            // `frame` is not touched by the park - the panel and the input are
            // dropped, the buffer is not - so what it holds is the last frame
            // this reader put on the glass. If nothing about the scene has
            // moved, a second software render of 1264 by 1680 would produce
            // those same pixels, and on the bench that was 233 to 318 ms of a
            // wake with a reader standing over it.
            //
            // Two things can move it, and both are read out of the open file
            // below: a different way back, which changes the label the bands
            // and the sheets carry, and a landing sheet, which is a different
            // screen entirely. A different BOOK never reaches the question -
            // that branch execs.
            let mut scene_unchanged = true;
            if let Some(req) = hold::requested(&open_file) {
                waking = req.wake;
                let (next, next_from) = (req.book, req.from);
                if !resident::reusable(&book_path, source, &next) {
                    say!(
                        "libra2-reader: the launcher asked for {}, which differs from the file this \
                         process has open. Starting again in place.",
                        next.display()
                    );
                    // AND THE LANDING GOES WITH IT. A different book is a
                    // fresh start of this process, so the one thing the exec
                    // has to carry is everything the environment would have
                    // carried into a start: the book, the way back, and
                    // round 21's open-to.
                    // The position was saved when parking. Close the engine
                    // now: exec would otherwise inherit its old book handles.
                    doc.close_aside();
                    drop(doc);
                    drop(engine);
                    let e = std::os::unix::process::CommandExt::exec(
                        std::process::Command::new("/proc/self/exe")
                            .env("LIBRA2_OPEN", &next)
                            .env("LIBRA2_OPEN_FROM", &next_from)
                            .env(OPEN_TO_VAR, &req.to)
                            // ROUND 49: and which kind of thing it is, off the
                            // open file. An exec inherits this process's
                            // environment, which carries the kind of the book
                            // being closed and not of the one being opened.
                            .env(openkind::KIND_VAR, &req.kind)
                            // ROUND 38: an exec inherits the environment, and
                            // this process may have been STARTED as a
                            // pre-open. The book being started here is one
                            // somebody has just tapped and is waiting for, so
                            // it opens the ordinary way.
                            .env_remove(PARKED_VAR),
                    );
                    // exec only returns on failure, and a reader that cannot
                    // start again has nothing to draw with: it has already
                    // given the panel up.
                    say!(
                        "libra2-reader: could not start again for {}: {e}. Closing.",
                        next.display()
                    );
                    return EXIT_FAILED;
                }
                land = sheets::Landing::parse(&req.to);
                // ROUND 55: and a place in the book, which is the same value
                // read the other way. It MOVES THE SCENE - it is another page
                // of the book - so the wake cannot blit the frame it already
                // has, which is what this flag decides three lines of code
                // from here.
                land_at = sheets::position(&req.to).map(str::to_string);
                if land_at.is_some() {
                    scene_unchanged = false;
                }
                // The same book, so the kind cannot have moved; it is read
                // again all the same, so the launcher's word is the one this
                // process holds on every route into a page.
                kind = openkind::Kind::parse(&req.kind);
                if next_from != from {
                    // The way back has a NAME and the name is where the reader
                    // came from (docs/apps.md section 4). A resume from My
                    // Library after a park from Home has to say the other one.
                    from = next_from;
                    v.from = from.clone();
                    scene_unchanged = false;
                }
            }

            // ROUND 14L ITEM 2: THE WINDOW OPENS BEFORE THE KEY DOES.
            //
            // The launcher was awake for the sleep and says so in the open
            // file, which is exact and costs nothing; the gap between the two
            // clocks is taken at the same moment and RECORDED rather than
            // read, so the pass after this one does not find the same sleep in
            // it and say so a second time (`pd_core_baseline_clocks`, and its
            // reason). An ordinary resume - a tap on a parked book - opens no
            // window, because nothing slept.
            if waking {
                woke.resumed(woke_at, hold::slept_since_boot_ms());
                say!(
                    "libra2-reader: the launcher says this resume is a wake, so the power key \
                     is ignored for {} ms",
                    hold::RESUME_SETTLE_MS
                );
            } else {
                // Home can change the light while this reader is parked.
                // Adopt that setting before either the controls or natural
                // light can reuse the stale level captured at pre-open.
                let (total, warmth) = sysfs::frontlight_adopt(&fl);
                v.brightness = total;
                v.warmth = warmth;
                natural_step = None;
            }

            hook.take();
            let watching =
                if hook.ours() { input::Watch::WithPower } else { input::Watch::PagesAndTouch };
            inputs = match input::Input::open_watching(watching) {
                Ok(i) => i,
                Err(e) => {
                    say!("libra2-reader: cannot read /dev/input after a resume: {e}");
                    return EXIT_FAILED;
                }
            };
            panel = match fb::Framebuffer::open(&fb_path) {
                Ok(p) => p,
                Err(e) => {
                    say!(
                        "libra2-reader: the panel at {fb_path} would not come back: {e}. \
                         Closing, so the launcher gets a screen it can draw on."
                    );
                    return EXIT_FAILED;
                }
            };
            // The rotation this reader was on. A fresh Framebuffer knows only
            // what the node says, and the loop's own Auto rotate pass below
            // will follow the device from here; what must not happen is a
            // frame blitted through a rotation nobody chose.
            panel.rotation = want;
            let (nw, nh) = panel.logical_size();
            if (nw, nh) != (lw, lh) {
                say!(
                    "libra2-reader: the panel came back {nw}x{nh} where it was {lw}x{lh}. \
                     Closing rather than drawing a page through geometry nobody laid it out \
                     for; the launcher will start this reader again."
                );
                return EXIT_FAILED;
            }
            // The stale-tap window again, for the reason it is armed at the
            // start: the tap that resumed this reader was on the glass a
            // moment ago in a list of books, and the page is on the glass now
            // in the same place.
            inhibit.arm(Instant::now());
            last_turn = Instant::now();
            // A NEW SITTING STARTS HERE, for the reason the park ended the
            // last one: what is being timed is a person reading, and the hours
            // a device spent parked behind a home screen are not that.
            session_started = started_now();
            // ROUND 14O PART B: THE WAKE'S FRAME IS A BLIT AND NOT A RENDER.
            //
            // All three have to be true. It is a WAKE, so the glass is
            // carrying the launcher's sleeping face and every pixel of it has
            // to be replaced with this reader's page; the scene has not moved,
            // so the buffer already holds that page; and there is no landing
            // sheet, which would be a different screen going down over it.
            //
            // What is skipped is `publish_page` - the engine's marks, the
            // 1264 by 1680 greymap turned into an image, the properties - and
            // the software render behind it. What is not skipped is the
            // update: the same GC16 full, over the same rectangle, carrying
            // the same pixels.
            //
            // THE CLOCK IS NOT A PROBLEM HERE AND IT IS WORTH SAYING WHY. The
            // strip's clock and its battery are composed when the bars are
            // RAISED and do not tick while they are up (the middle third's own
            // rule, above), so the numbers in that buffer are the numbers a
            // render would put back. Nothing on this page is live.
            //
            // AN ORDINARY RESUME STILL RENDERS. It comes up over the
            // launcher's own screen after a tap on a parked book, and the tap
            // may have been on a different book's row, a different way back or
            // a sheet - none of which this reader can rule out from here.
            let blitting = waking && scene_unchanged && land == sheets::Landing::Page;
            // AND THE LANDING, COMPOSED INTO THIS FRAME (6 September 2026).
            // It sat after the resume's own draw so the resume was measured to
            // the page alone, and the bench saw what that buys: a tap on the
            // Reading stats card flashed the last page read and then drew the
            // sheet. `blitting` is already false whenever there is a landing,
            // so the render below picks the sheet up and one frame goes down.
            if land != sheets::Landing::Page || land_at.is_some() {
                match &land_at {
                    Some(at) => land_at_position(&mut v, &mut doc, &mut surface, &toc, at),
                    None => land_on(&mut v, &mut doc, &book_path, land),
                }
            }
            // ANOTHER PROGRAM OWNED THE PANEL, so this is a whole new screen
            // and it goes down flashing: our damage region describes only what
            // our scene changed, which after a park is nothing at all.
            if !blitting {
                publish_page(&win, &mut pages_image, &surface, &mut doc, &mut v);
            }
            // ROUND 14K ITEM 3: THE WAKE'S FRAME MAY OPEN WITH A WHITE PASS,
            // and on this build it does not.
            //
            // `refresh::WAKE_CLEARS_FIRST` is the one word and its own comment
            // is the argument for the default: on this driver a GC16 FULL
            // drives every pixel of its rect whatever was there before, so the
            // flash that puts the page up is already the scrub. When it is
            // switched on the white goes down first as its own named update
            // and is WAITED FOR, because two updates with no wait between them
            // are one update as far as the glass is concerned.
            //
            // ONLY ON A WAKE. An ordinary resume comes up over the launcher's
            // own page, which this reader has just flashed away from and which
            // was itself drawn with a GC16 full a moment ago; the case the
            // second pass is for is a photographic cover that has been sitting
            // unpowered on the glass.
            //
            // AND IT IS NOT INVERTED IN DARK MODE, which is the one place this
            // differs from every other paint in this file. `Refresh::inverted`
            // asks for the eclipse waveform because the PIXELS going down are
            // white on black, and the pixels going down here are white and
            // nothing else. GC16 is the waveform for that whichever way up the
            // page behind it is, and a dark page landing on white is the
            // widest swing this panel can make, which is what a scrub is.
            if waking && refresh::WAKE_CLEARS_FIRST {
                let clear = refresh::for_reason(refresh::Reason::WakeClear);
                if let Some(marker) = panel.paint(clear, |paint| paint.white()) {
                    if let Err(e) = panel.wait_for_update(marker) {
                        say!(
                            "libra2-reader: wake: the white pass could not be waited for \
                             ({e}), so the page behind it may land on a panel that is still \
                             clearing"
                        );
                    }
                }
            }
            // A WAKE IS A RESUME AND AN ORDINARY ONE IS A SCREEN CHANGE, and
            // the two are the same drive - GC16 full over the whole panel - so
            // what this chooses is the word in the log rather than the
            // waveform. It is worth choosing: the wake is the frame round 14k
            // is measured on, and a log that could not tell the two apart
            // could not be read against `power.log`.
            // THE BUFFER KEPT AT THE PARK, if this is still the panel and
            // still the mode it was made for. Taken either way: a resume that
            // renders has no use for it, and 8.5 MB is not held on the chance
            // of a second one.
            let kept = parked_native.take();
            let mut copied = false;
            if blitting {
                let native = kept
                    .as_ref()
                    .filter(|(_, dark)| *dark == settings.dark)
                    .map(|(native, _)| native)
                    .filter(|native| native.fits(&panel));
                let (_, was_copy) = blit_last_frame(
                    &panel,
                    native,
                    &mut frame,
                    lw,
                    lh,
                    refresh::Reason::Resume,
                    settings.dark,
                );
                copied = was_copy;
            } else {
                // A render, so the debt a fused turn may have left is due: the
                // window's image would otherwise be composited a page behind
                // under whatever this frame damages.
                ensure_page(&win, &mut pages_image, &surface, &mut doc, &mut v);
                let _ = draw_and_blit(
                    &window,
                    &panel,
                    &mut frame,
                    lw,
                    lh,
                    if waking { refresh::Reason::Resume } else { refresh::Reason::ScreenChange },
                    settings.dark,
                );
            }
            if waking {
                say!(
                    "libra2-reader: this page is the wake's frame, {}: {}",
                    if !blitting {
                        "rendered again"
                    } else if copied {
                        "blitted rather than rendered, and the blit is one copy of the \
                         panel's own bytes"
                    } else {
                        "blitted rather than rendered, rotated at the wake because the park \
                         kept no surface in the panel's layout"
                    },
                    refresh::wake_frame_words()
                );
            }
            say!(
                "libra2-reader: back on page {} of {} in {} ms, with the second layout {}",
                v.at.page,
                v.at.pages,
                woke_at.elapsed().as_millis(),
                v.other.as_str()
            );
        }

        // The settings as this pass found them, so the pass can tell whether
        // it changed any of them. "Read at open, written on change" is the
        // brief's own wording for reader.conf, and a comparison at the foot of
        // the loop is the one arrangement in which no route can forget to say
        // it changed something: a turn puts the bars away deep inside `turn`,
        // a tap in the middle third toggles them here, and the rotate menu
        // writes a third key.
        let settings_at_top = settings.clone();
        // `settings` is the one source of truth for every value in
        // reader.conf and `v.conf` is what the scene draws from, so the two
        // are held together HERE rather than at every arm that moves one:
        // round 8 added eight settings and eight places to forget it.
        v.conf = settings.clone();
        // Where the reader was when this pass began, which is how a page READ
        // is told from a page JUMPED to: one page either way is reading and
        // anything further is a slider, a chapter or a search result.
        // `libra2-ui/src/speed.rs` says what a second of reading is and bounds
        // the gap between two of them.
        let page_at_top = v.at.page;

        // What the device is doing, when the reader has asked to follow it.
        //
        // `following` is what decides the wait at the foot of the loop, and it
        // is the FILE rather than the setting: with Auto rotate chosen and no
        // daemon publishing - the switch off, the sensor absent, the service
        // stopped - a wake twice a second would buy nothing and cost battery
        // for the length of a book.
        let mut following = false;
        // WHEN THE DAEMON WROTE IT (round 58 item 1). Read beside the value
        // rather than after the relayout, because the relayout is the thing
        // being measured and the file could be written again while it runs.
        let mut wrote: Option<std::time::SystemTime> = None;
        if settings.rotate == conf::Rotate::Auto {
            let path = orient::file_path();
            let path = Path::new(&path);
            match orient::read(path) {
                Ok(Some(o)) => {
                    following = true;
                    let r = rotation_of(o);
                    if r != panel.rotation {
                        want = r;
                        wrote = std::fs::metadata(path).and_then(|m| m.modified()).ok();
                    }
                }
                Ok(None) => {}
                Err(e) => say!("libra2-reader: the orientation file says {e}"),
            }
        }
        if want != panel.rotation {
            match turn_panel(
                &mut panel,
                want,
                &window,
                &mut frame,
                &mut surface,
                &mut pages_image,
                &mut doc,
                &mut v,
                &win,
                &mut toc,
                wrote,
            ) {
                // THE WHOLE CHOREOGRAPHY IS INSIDE `turn_panel` NOW (round 58
                // item 2): the frame that answers the turn goes down before
                // the relayout starts and the page goes down after it, so
                // there is no moment in this loop where the surface has one
                // shape and the document another.
                Ok((nw, nh)) => {
                    lw = nw;
                    lh = nh;
                    board.resize(lw as i32, lh as i32);
                    v.keys = board.caps();
                    v.keyboard_top = board.top().max(0) as usize;
                    // WHERE THE TURN ACTUALLY ENDED UP, which is not always
                    // what this pass asked for: a device turned again while
                    // the book was being laid out is honoured inside
                    // `turn_panel` rather than a pass and a poll later (round
                    // 58b item 4). Without this line the next pass would see a
                    // rotation nobody asked for and turn back.
                    want = panel.rotation;
                }
                Err(e) => {
                    say!("libra2-reader: {e}");
                    want = panel.rotation;
                }
            }
        }

        // Raw axis reading to a point on the page, in three steps and in this
        // order: onto the panel, mirrored, then turned. It is main.rs's own
        // `to_logical`, which lives inside the launcher's event loop and could
        // not be taken from the shared crate; libra2-ui/src/zones.rs carries the arithmetic
        // and says so at length.
        let xres = panel.xres;
        let yres = panel.yres;
        let to_logical = |x: i32, y: i32| -> (usize, usize) {
            let fx = zones::panel_point(x, x_min, x_max, xres);
            let fy = zones::panel_point(y, y_min, y_max, yres);
            // The touch frame is mirrored along X against the framebuffer's,
            // which is stock's own touch_mirrored_x and was measured on this
            // unit (DEVIATIONS 5858).
            let fx = zones::mirror(fx, xres, mirror_x);
            let fy = zones::mirror(fy, yres, mirror_y);
            panel.touch_to_logical(fx, fy)
        };

        // Set by anything read off the RAW touch events rather than off the
        // scene - the brightness edge and the page swipe - and folded into
        // `dirty` below.
        let mut dirty_in_events = false;

        // THE TWO CLOCKS, BEFORE A SINGLE BYTE OF INPUT IS FED IN (round 14l
        // item 2), which is where `libra2-powerd` reads them and for the same
        // reason: the wake press is in the poll below, and a window opened
        // after it had been decoded would be a window that opened too late.
        //
        // This covers the sleep nobody told this reader about, which since
        // round 97 is powerd's sleep behind the page. It keeps the clocks
        // baselined and says so once; it no longer drops the power key (a
        // press that ends a sleep behind the page sleeps the device, as on
        // stock). It is silent on every ordinary pass: the gap does not grow
        // while a device is awake.
        if let Some(gap) = hold::slept_since_boot_ms() {
            let slept = woke.clocks(gap, Instant::now());
            if slept > 0 {
                say!(
                    "libra2-reader: the device slept {slept} ms behind the page; the power \
                     key still sleeps it on the first press, as stock's does"
                );
            }
        }

        // NATURAL LIGHT (round 53), once a minute: the same schedule the
        // launcher runs, out of the same four keys in home.conf, applied here
        // while a book is open. The file is read again each minute rather
        // than once, because the launcher may have moved the switch or a time
        // behind this reader's back; it is a few hundred bytes on the card.
        {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let minute = now.div_euclid(60);
            if minute != natural_minute {
                natural_minute = minute;
                let home = read_home_preferences();
                let schedule = libra2_ui::natural::Schedule::parse(&home);
                if schedule.on && !natural_held && fl.can_warm() && v.brightness > 0.0 {
                    let (zone, _) = conf::clock_prefs(&home);
                    let mut page = clock::Page::new();
                    page.chosen = zone;
                    let offset = i64::from(page.offset(now));
                    let warmth = libra2_ui::natural::warmth_now(
                        &schedule,
                        libra2_ui::natural::place(&home),
                        now,
                        offset,
                    );
                    let step = libra2_ui::natural::step(warmth);
                    if natural_step != Some(step) {
                        natural_step = Some(step);
                        v.warmth = warmth;
                        let wrote = sysfs::set_frontlight(&fl, v.brightness, warmth);
                        for e in &wrote.errors {
                            say!("libra2-reader: the frontlight refused: {e}");
                        }
                        say!("libra2-reader: natural light: warmth {step}%");
                    }
                } else {
                    natural_step = None;
                }
            }
        }

        for event in inputs.poll() {
            // THE PAGE KEYS ARE PHYSICAL AND THE PANEL TURNS UNDER THEM.
            // Applied here, once, where the events come off the nodes, so
            // everything below reads "the key at the top" rather than "F23".
            // Touch is turned by the same rotation in `to_logical` through
            // `touch_to_logical`, which is the pattern this follows.
            let event = orient::through(event, panel.rotation);
            match event {
                // The way out that has been there since round 3, kept beside
                // the Back control the bars now carry: either key, held.
                input::Event::Home | input::Event::PageUp { long: true } | input::Event::PageDown { long: true } => {
                    if resident {
                        say!(
                            "libra2-reader: Home or a held page key: giving the panel back and \
                             waiting."
                        );
                        park_now = Some(panel::Release::Back);
                    } else {
                        say!("libra2-reader: Home or a held page key: closing the book.");
                        break 'reading;
                    }
                }
                // THE POWER KEY, and it only arrives at all when this reader
                // holds the daemon's hook (libra2-ui/src/input.rs, `Watch::WithPower`).
                //
                // The reader parks for a SLEEP, which is a different word in
                // the panel file from an ordinary Back and means one more
                // thing to the launcher: draw the face, sleep the device, and
                // put this page back on the resume. What it does NOT do is
                // sleep the device itself. The face is composed from the two
                // files this reader has already written (round 17c B2) and
                // composing it here would be a second copy of the launcher's
                // own; and a book on the glass under a sleeping device is
                // exactly the fault round 3 named.
                input::Event::Power => {
                    // AND NOT THE PRESS THAT WOKE THE DEVICE (round 14l item
                    // 2). It is the same press, arriving twice: once at the
                    // kernel as a wakeup source and once here as a release,
                    // and answering it puts a device that has just come back
                    // straight down again. The window is a second, it is the
                    // daemon's own `resume_settle_ms`, and the same key works
                    // the moment it has passed.
                    let now = Instant::now();
                    if woke.swallows(now) {
                        say!(
                            "libra2-reader: the power key {} ms after a resume, so it is the \
                             press that woke the device arriving twice: dropped.",
                            hold::RESUME_SETTLE_MS - woke.left_ms(now)
                        );
                    } else if resident {
                        say!(
                            "libra2-reader: the power key: giving the panel back for a sleep."
                        );
                        park_now = Some(panel::Release::Sleep);
                    } else {
                        // Nobody to hand the panel to, so nobody can draw the
                        // face. Say so rather than sleeping under a page.
                        say!(
                            "libra2-reader: the power key, with no launcher behind this \
                             reader: closing the book so whatever started it can decide."
                        );
                        break 'reading;
                    }
                }
                // BOTH PAGE BUTTONS, HELD TOGETHER: a picture of the page
                // (round 20). `libra2-ui/src/input.rs` has the timing and swallows the
                // two presses, so the page does not turn under the shot.
                //
                // THE FRAME IS THE ONE THE PANEL IS CARRYING: this loop draws
                // at the foot of the pass, so `frame` is the render that was
                // last blitted. Dark Mode is passed through because the frame
                // in memory is the light version of what the glass has - the
                // complement happens between the render and the blit - and
                // the picture has to be the glass.
                input::Event::Screenshot => {
                    let px = png::from_frame(frame.iter().map(|p| p.0), settings.dark);
                    let digest = store::digest_of(&book_path);
                    match png::save(&px, lw, lh, &digest[..SHOT_DIGEST]) {
                        Ok(path) => say!("libra2-reader: screenshot: {}", path.display()),
                        // No band on a page and none wanted: a book is what
                        // this screen is for. The flash below says a shot was
                        // taken and the log says what became of it.
                        Err(e) => say!("libra2-reader: screenshot: {e}"),
                    }
                    // THE ACKNOWLEDGEMENT: a GC16 full over the whole panel
                    // with the frame that was just saved, so the panel blinks
                    // once and the page is exactly where it was. The shot
                    // itself is off the frame and needs nothing; the render
                    // under the acknowledgement is what the debt is due on.
                    ensure_page(&win, &mut pages_image, &surface, &mut doc, &mut v);
                    let _ = draw_and_blit(
                        &window,
                        &panel,
                        &mut frame,
                        lw,
                        lh,
                        refresh::Reason::ScreenChange,
                        settings.dark,
                    );
                }
                input::Event::PageUp { long: false } => {
                    // WHICH KEY TURNS WHICH WAY is the BUTTON CONTROLS row on
                    // Reading settings page 1 (fb-120604): Default is the way
                    // the drawing labels them and Inverted swaps the two.
                    let which = if settings.buttons.swapped() {
                        book::Turn::Forward
                    } else {
                        book::Turn::Back
                    };
                    let by = if which == book::Turn::Forward { 1 } else { -1 };
                    if let Some(page) = &mut wiki {
                        dirty_in_events |= page.step(by);
                        continue;
                    }
                    if let Some(moved) = view::page_overlay(&mut v, by) {
                        dirty_in_events |= moved;
                        continue;
                    }
                    if let Err(e) = turn(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &mut v, &toc, which, &mut turns, lw, lh,
                        &mut settings,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }
                input::Event::PageDown { long: false } => {
                    let which = if settings.buttons.swapped() {
                        book::Turn::Back
                    } else {
                        book::Turn::Forward
                    };
                    let by = if which == book::Turn::Forward { 1 } else { -1 };
                    if let Some(page) = &mut wiki {
                        dirty_in_events |= page.step(by);
                        continue;
                    }
                    if let Some(moved) = view::page_overlay(&mut v, by) {
                        dirty_in_events |= moved;
                        continue;
                    }
                    if let Err(e) = turn(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &mut v, &toc, which, &mut turns, lw, lh,
                        &mut settings,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }
                input::Event::TouchDown { x, y } => {
                    // Judged at the press and remembered for the whole
                    // gesture: dispatching a release whose press was refused
                    // would be handing the scene half a tap.
                    admitted = inhibit.accepts(Instant::now());
                    if admitted {
                        let (lx, ly) = to_logical(x, y);
                        // The brightness edge, armed here and nowhere else: a
                        // finger that lands inside the band with no sheet, no
                        // panel and no popup on the glass owns the light for
                        // the length of this gesture.
                        // AND THE WARMTH EDGE ON THE RIGHT (round 53, item 2),
                        // the same band mirrored and the same switch, offered
                        // only on a device with two lights to balance.
                        let glass_is_free = wiki.is_none() && v.dict.is_none()
                            && v.sheet == sheets::Sheet::None
                            && v.panel == view::Panel::None
                            && !v.settings
                            && v.details.is_none()
                            && !v.stats
                            && v.popup == select::Popup::None;
                        edge_drag = if libra2_ui::platform::capabilities().frontlight && settings.edge_brightness && glass_is_free && zones::on_left_edge(lx)
                        {
                            Some((ly, v.brightness, EdgeLight::Brightness))
                        } else if settings.edge_brightness
                            && glass_is_free
                            && fl.can_warm()
                            && zones::on_right_edge(lx, lw)
                        {
                            Some((ly, v.warmth, EdgeLight::Warmth))
                        } else {
                            None
                        };
                        down_at = Some((lx, ly));
                        down_on_bar = if let Some(page) = &wiki {
                            let cx = lw.saturating_sub(if page.article { 47 } else { 78 });
                            lx + 50 >= cx && lx <= cx + 50
                        } else { view::on_paging_bar(&v, &geom::Geom::new(lw, lh), lx) };
                        dispatch(&window, Pointer::Down, lx, ly);
                    }
                }
                input::Event::TouchMove { x, y } => {
                    if admitted {
                        let (lx, ly) = to_logical(x, y);
                        // A FINGER THAT TRAVELS IS NOT A PRESS. Read off the
                        // raw event rather than off the scene, because the
                        // scene reports a move to whichever element is under
                        // it and the question here is about the gesture.
                        if let Some((_, (dx, dy))) = page_down {
                            if !zones::is_tap((dx, dy), (lx, ly)) {
                                page_down = None;
                            }
                        }
                        // THE BRIGHTNESS SWIPE: up the edge is brighter and
                        // down it is dimmer, over the whole height of the
                        // panel, which is what a swipe on a 1680 px edge can
                        // reach without a second gesture. OURS: no frame in
                        // the survey shows the gesture, only the row that
                        // turns it on.
                        if let Some((from_y, was, edge)) = edge_drag {
                            let travel = from_y as f32 - ly as f32;
                            let want = (was + travel / lh as f32).clamp(0.0, 1.0);
                            let current = match edge {
                                EdgeLight::Brightness => v.brightness,
                                EdgeLight::Warmth => v.warmth,
                            };
                            if (want - current).abs() > 0.004 {
                                match edge {
                                    EdgeLight::Brightness => v.brightness = want,
                                    EdgeLight::Warmth => {
                                        v.warmth = want;
                                        natural_held = true;
                                    }
                                }
                                let wrote = sysfs::set_frontlight(&fl, v.brightness, v.warmth);
                                for e in &wrote.errors {
                                    say!("libra2-reader: the frontlight refused: {e}");
                                }
                                dirty_in_events = true;
                            }
                        }
                        dispatch(&window, Pointer::Move, lx, ly);
                    }
                }
                // TWO FINGERS, reader round 9, and this is where round 8's
                // persisted `Pinch to adjust font size` finally does
                // something.
                //
                // `libra2-ui/src/input.rs` reports the distance between the contacts and
                // nothing else; a gesture is made here, out of a run of them.
                // The first span of a run is the reference, and every span
                // after it is a ratio against that one, so a pinch that wanders
                // does not accumulate: put the fingers back where they started
                // and the size goes back to where it started.
                input::Event::Pinch { span } => {
                    if wiki.is_some() || v.dict.is_some() || !settings.pinch || !admitted || span <= 0 {
                        continue;
                    }
                    let now = Instant::now();
                    // A NEW GESTURE, when the last span is old enough that the
                    // fingers have been off the glass. The second contact's
                    // lift is not always announced - a protocol-A driver says
                    // it by not mentioning the finger - so a gap is the only
                    // honest end of a run.
                    let fresh = pinch_at
                        .map(|t| now.duration_since(t).as_millis() > PINCH_GAP_MS)
                        .unwrap_or(true);
                    pinch_at = Some(now);
                    let which = typography::Control::Size;
                    if fresh || pinch.is_none() {
                        let at = v.book_type.shown_step(&v.device_type, which);
                        pinch = Some((span, at));
                        // Everything else this gesture might have been, it is
                        // not. A page turn, a long press and a brightness
                        // swipe all start with one finger landing, and the
                        // second finger is what says which of them this is.
                        page_down = None;
                        edge_drag = None;
                        pinched = true;
                        continue;
                    }
                    let Some((from_span, from_step)) = pinch else { continue };
                    let steps = which.steps().unwrap_or(1);
                    let moved = (span - from_span) as f32 / (from_span as f32 * PINCH_STEP);
                    let want_step =
                        (from_step as i32 + moved.round() as i32).clamp(0, steps as i32 - 1) as u32;
                    if v.book_type.shown_step(&v.device_type, which) == want_step
                        && !v.book_type.untouched(which)
                    {
                        continue;
                    }
                    v.book_type.set_step(which, want_step);
                    settings.typography.set_step(which, want_step);
                    v.device_type = settings.typography.clone();
                    store::save_typography(&book_path, &v.book_type);
                    say!(
                        "libra2-reader: a pinch: {from_span} to {span} is font size step \
                         {want_step} of {}",
                        steps - 1
                    );
                    if let Err(e) = retypeset(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &after_pane, &mut v, &mut toc,
                        engine_settings.font_px_override, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }
                input::Event::TouchUp { x, y } => {
                    if admitted {
                        // `edge_drag` is deliberately NOT cleared here. The
                        // scene reports its click after this, in the same pass,
                        // and the PageTap arm reads the flag to know that this
                        // gesture was a brightness swipe and not a page turn.
                        // It is re-decided on the next TouchDown, which is the
                        // only place it is armed.
                        // The scene's own areas decide what this landed on,
                        // and the page's callback carries BOTH ends of the
                        // gesture so that `zones::is_tap` can still refuse a
                        // swipe. Nothing is remembered here.
                        //
                        // `pinch` IS forgotten here, and it is the opposite of
                        // `edge_drag` for the opposite reason: the edge drag is
                        // read by the click that follows, and a pinch's
                        // reference span must not survive the fingers coming
                        // off. `pinched` is what the click reads instead.
                        pinch = None;
                        pinch_at = None;
                        let (lx, ly) = to_logical(x, y);

                        // A VERTICAL SWIPE PAGES WHATEVER PAGED SURFACE IS UP,
                        // and then it is not a tap on whatever was under the
                        // finger (round 36). My Library has had this since
                        // round 26 and the bench asked for it everywhere:
                        // "swipes in a multi page screen scrolls the items
                        // (like we do for My Library)".
                        //
                        // Decided here, where both ends of the gesture are
                        // known, and when it is a swipe the release goes OFF
                        // THE PANEL so nothing is clicked. `zones::swipe_up_down`
                        // is the reader's own rule and the launcher's:
                        // `libra2-ui/src/press.rs` carries the same two numbers.
                        if let Some(page) = &mut wiki {
                            if let Some(zone) = down_at.filter(|_| !down_on_bar).and_then(|from| zones::swipe_up_down(from, (lx, ly))) {
                                down_at = None;
                                dirty_in_events |= page.step(if zone == zones::Zone::Forward { 1 } else { -1 });
                                dispatch(&window, Pointer::Move, OFF_PANEL, OFF_PANEL);
                                dispatch(&window, Pointer::Up, OFF_PANEL, OFF_PANEL);
                                continue;
                            }
                        }
                        let swiped = down_at
                            .take()
                            .filter(|_| !down_on_bar)
                            .and_then(|from| zones::swipe_up_down(from, (lx, ly)))
                            .filter(|_| view::paged_by_swipe(&v).is_some());
                        if let Some(zone) = swiped {
                            let by = if zone == zones::Zone::Forward { 1 } else { -1 };
                            if view::page_by_swipe(&mut v, by) {
                                dirty_in_events = true;
                            }
                            dispatch(&window, Pointer::Move, OFF_PANEL, OFF_PANEL);
                            dispatch(&window, Pointer::Up, OFF_PANEL, OFF_PANEL);
                            continue;
                        }
                        dispatch(&window, Pointer::Up, lx, ly);
                    }
                }
            }
        }

        // What those events asked for, performed here rather than in the
        // callbacks. See Act.
        let mut acts: Vec<Act> = queue.borrow_mut().drain(..).collect();
        let mut dirty = dirty_in_events;
        if settings.bars && battery_checked.elapsed() >= std::time::Duration::from_secs(5) {
            battery_checked = std::time::Instant::now();
            dirty |= update_battery(&mut v);
        }
        // A SHEET IS EVERY PIXEL OF THE SURFACE, so putting one up or taking
        // one down is the flashing update by the same rule a re-layout is: a
        // partial over a whole new screen is what leaves the ghosts this
        // reader flashes every sixth turn to clear. A band, a panel or a menu
        // inside a sheet is still an in-page change.
        let mut flash = wiki.is_some() && dirty_in_events;
        if let Some(result) = wiki_fetch.poll() {
            if let Some(page) = &mut wiki {
                page.finish(result);
                dirty = true;
                flash = true;
            }
        }
        if wiki.as_ref().is_some_and(|p| p.width != lw || p.height != lh) { dirty = true; }


        // THE GESTURE'S OWN CLOCK, settled before anything is performed.
        //
        // A press and a release reach this queue as two acts and the CLICK
        // reaches it as a third, and the scene may report the release and the
        // click in either order. So the batch is read once for the two touch
        // acts and the verdict is in hand before the click is acted on.
        let mut long_aa = false;
        for act in &acts {
            if let Act::IconTouched(name, down, at) = act {
                if name != geom::Icon::Aa.as_str() {
                    continue;
                }
                if *down {
                    aa_down = Some(*at);
                } else {
                    long_aa = aa_down
                        .map(|d| view::is_long_press(at.duration_since(d).as_millis()))
                        .unwrap_or(false);
                    aa_down = None;
                }
            }
        }
        while let Some(act) = acts.first().cloned() {
            acts.remove(0);
            if typography_due.is_some() && !matches!(&act,Act::PanelDrag(..) | Act::PanelNudge(..) | Act::IconTouched(..)) {
                typography_due = None;
                if let Err(e) = retypeset(
                    &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                    &mut pages_image, &after_pane, &mut v, &mut toc,
                    engine_settings.font_px_override, lw, lh,
                ) { say!("libra2-reader: {e}"); code=EXIT_FAILED; break 'reading; }
            }
            match act {
                Act::PageTap(down, up) => {
                    // A GESTURE THAT WAS A LONG PRESS IS NOT ALSO A TAP. The
                    // finger rested on a word, the selection came up under it,
                    // and the lift that follows must not turn the page out
                    // from under what it just made.
                    if long_pressed {
                        long_pressed = false;
                        continue;
                    }
                    // AND A GESTURE THAT WAS A PINCH IS NOT ALSO A TAP, for
                    // exactly the same reason one step down: two fingers that
                    // come off the glass report a click through the scene, and
                    // a page turned out from under the size the reader has
                    // just chosen is the same fault wearing two fingers.
                    if pinched {
                        pinched = false;
                        continue;
                    }
                    if !zones::is_tap(down, up) {
                        // A FINGER THAT TRAVELLED MIGHT BE A SWIPE, which
                        // turns a page under both settings of `Page forward
                        // and back by` (IMG_2512). A drag that went further up
                        // and down than side to side is neither and is
                        // dropped, exactly as it was before this round.
                        //
                        // A gesture that started in the left edge band while
                        // `Swipe left edge to adjust brightness` is on has
                        // already changed the light, so it is not also a turn.
                        if edge_drag.take().is_some() {
                            continue;
                        }
                        match view::swipe_means(down, up) {
                            Some(which) => {
                                let turn_which = match which {
                                    view::Tap::Back => book::Turn::Back,
                                    _ => book::Turn::Forward,
                                };
                                if let Err(e) = turn(
                                    &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                                    &mut pages_image, &mut v, &toc, turn_which, &mut turns,
                                    lw, lh, &mut settings,
                                ) {
                                    say!("libra2-reader: {e}");
                                    code = EXIT_FAILED;
                                    break 'reading;
                                }
                            }
                            None => {}
                        }
                        continue;
                    }
                    // A TAP ON A HIGHLIGHT IS NOT A PAGE TURN. It opens that
                    // annotation's own menu, which is `fb-114940` and
                    // `fb-115401`, and it is tested first because the wash is
                    // on top of the page's own thirds.
                    if let Some(of) = select::hit(&v.page_marks, up.0, up.1) {
                        let rects = v
                            .page_marks
                            .iter()
                            .find(|(i, _)| *i == of)
                            .map(|(_, r)| r.clone())
                            .unwrap_or_default();
                        let Some(a) = v.notes.get(of).cloned() else { continue };
                        v.popup = select::Popup::for_annotation(&a);
                        v.mark = Some(select::Mark {
                            start: a.start.clone(),
                            end: a.end.clone(),
                            text: a.passage.clone(),
                            rects,
                            anchor: up.0,
                            of: Some(of),
                        });
                        say!(
                            "libra2-reader: a {} at {},{}: {}",
                            a.kind.as_str(),
                            up.0,
                            up.1,
                            v.popup.as_str()
                        );
                        look_up_selection(&mut v, &dictionaries);
                        dirty = true;
                        continue;
                    }
                    // A TAP ON A LINK IS NOT A PAGE TURN, and it is asked
                    // before the zones because stock asks it first: a link is
                    // a thing on the page and the thirds are what is left of
                    // the page after the things on it. The engine decides
                    // whether there is one under the finger (`cre_link_at`,
                    // with strict bounds, so the margin beside a line that
                    // ends in a link is still the margin) and
                    // `libra2-reader/src/links.rs` decides what it is.
                    if let Some(anchor) = link_at(&mut doc, up.0, up.1) {
                        let kind = anchor.kind();
                        say!(
                            "libra2-reader: a {} link at {},{}: {}",
                            kind.as_str(),
                            up.0,
                            up.1,
                            anchor.href
                        );
                        match kind {
                            links::Kind::Jump => {
                                // The bars come up with the jump, and that is
                                // OURS: `Back to page N` lives beside the
                                // progress line, so a jump made with the bars
                                // away would leave a way back nobody can see.
                                // A turn puts them away again, which is the
                                // rule round 4 measured.
                                settings.bars = true;
                                v.conf.bars = true;
                                if let Err(e) = go_to_position(
                                    &mut doc, &mut surface, &panel, &window, &mut frame,
                                    &win, &mut pages_image, &mut v, &toc,
                                    Destination::Link(&anchor.href), &mut turns, lw, lh,
                                ) {
                                    say!("libra2-reader: {e}");
                                    code = EXIT_FAILED;
                                    break 'reading;
                                }
                            }
                            _ => {
                                open_note_card(&mut doc, &mut v, &anchor, kind);
                                dirty = true;
                                flash = true;
                            }
                        }
                        continue;
                    }
                    // ROUND 8: the four onscreen-control arrangements and the
                    // `Page forward and back by` row. A swipe is asked about
                    // first, because a gesture that travelled is not a tap and
                    // `zones::is_tap` has already refused one; what is left
                    // here is a finger that did not travel.
                    let Some(meant) = view::tap_means_at(
                        settings.layout,
                        settings.turn_by.taps_turn(),
                        up.0,
                        up.1,
                        lw,
                        lh,
                    ) else {
                        continue;
                    };
                    match meant {
                        view::Tap::Back => {
                            if let Err(e) = turn(
                                &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                                &mut pages_image, &mut v, &toc, book::Turn::Back, &mut turns,
                                lw, lh, &mut settings,
                            ) {
                                say!("libra2-reader: {e}");
                                code = EXIT_FAILED;
                                break 'reading;
                            }
                        }
                        view::Tap::Forward => {
                            if let Err(e) = turn(
                                &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                                &mut pages_image, &mut v, &toc, book::Turn::Forward, &mut turns,
                                lw, lh, &mut settings,
                            ) {
                                say!("libra2-reader: {e}");
                                code = EXIT_FAILED;
                                break 'reading;
                            }
                        }
                        view::Tap::ToggleBars => {
                            settings.bars = !settings.bars;
                            v.conf.bars = settings.bars;
                            v.panel = view::Panel::None;
                            say!(
                                "libra2-reader: the middle third: the bars are {}",
                                if settings.bars { "up" } else { "away" }
                            );
                            // The strip's clock is composed when the bars are
                            // RAISED and does not tick while they are up: a
                            // minute's repaint of the corner is a partial
                            // update on a page nobody asked to change, and the
                            // bars go away on a turn, so the clock is right
                            // whenever it is looked at.
                            if settings.bars {
                                v.clock = strip_clock();
                                update_battery(&mut v);
                            }
                            dirty = true;
                        }
                    }
                }
                Act::Back => {
                    let where_ = if bands::origin_label(&from) == "Back to My Books" {
                        "My Library"
                    } else {
                        "Home"
                    };
                    if resident {
                        // THE WHOLE OF ROUND 9 IN ONE BRANCH. The book is not
                        // closed, the engine is not taken down and the page is
                        // not laid out again: the panel goes back and this
                        // process waits for the tap that asks for it again.
                        say!(
                            "libra2-reader: Back: giving the panel back and waiting, so {} \
                             is one signal away.",
                            book_path.display()
                        );
                        park_now = Some(panel::Release::Back);
                    } else {
                        say!(
                            "libra2-reader: Back: closing the book and returning to {where_}."
                        );
                        break 'reading;
                    }
                }
                Act::Icon(name) => {
                    let Some(icon) = view::icon_named(&name) else {
                        say!("libra2-reader: an icon called {name:?}, which the bar has not");
                        continue;
                    };
                    // A LONG PRESS ON Aa PUTS EVERY CONTROL BACK, for this
                    // book and for the device, and does not open the panel.
                    // It is the one gesture in the reading view that undoes
                    // rather than does, and it is here because a reader who
                    // has made a book unreadable needs one move that cannot go
                    // wrong.
                    if icon == geom::Icon::Aa && long_aa {
                        v.book_type.clear_all();
                        settings.typography.clear_all();
                        v.device_type = settings.typography.clone();
                        v.draft.clear_all();
                        store::save_typography(&book_path, &v.book_type);
                        say!(
                            "libra2-reader: a long press on Aa: every type setting is back to \
                             the publisher's, for this book and for the device."
                        );
                        if let Err(e) = retypeset(
                            &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                            &mut pages_image, &after_pane, &mut v, &mut toc,
                            engine_settings.font_px_override, lw, lh,
                        ) {
                            say!("libra2-reader: {e}");
                            code = EXIT_FAILED;
                            break 'reading;
                        }
                        continue;
                    }
                    // THE GEAR OPENS READING SETTINGS, which is round 8's own
                    // and is a SHEET rather than a panel: it covers the whole
                    // surface, so putting it up is a screen change.
                    if icon == geom::Icon::Gear {
                        v.settings = !v.settings;
                        v.set_page = 0;
                        v.set_menu = None;
                        v.panel = view::Panel::None;
                        say!(
                            "libra2-reader: Reading settings {}",
                            if v.settings { "is up" } else { "is away" }
                        );
                        dirty = true;
                        flash = true;
                        continue;
                    }
                    // A second press on the icon whose panel is down puts it
                    // away, which is what stock does: the icon is a filled
                    // disc while its panel is open, so pressing it again is
                    // pressing the thing that is showing.
                    let wanted = view::Panel::for_icon(icon);
                    v.panel = if v.panel == wanted { view::Panel::None } else { wanted };
                    if let view::Panel::NotYet(_) = v.panel {
                        // Drawn on the glass as one sentence AND said in the
                        // log, because the log is what a bench reads.
                        say!(
                            "libra2-reader: {name}: {} The gear and the overflow are round \
                             6's.",
                            view::not_yet_text(icon)
                        );
                    }
                    dirty = true;
                }
                Act::Rotate(name) => {
                    let Some(choice) = view::rotate_named(&name) else {
                        say!("libra2-reader: a rotation called {name:?}, which is not one");
                        continue;
                    };
                    if !v.has_gyro && choice == conf::Rotate::Auto {
                        continue;
                    }
                    settings.rotate = choice;
                    v.conf.rotate = choice;
                    v.panel = view::Panel::None;
                    want = wanted_rotation(choice, panel.rotation);
                    write_auto_rotate(choice);
                    dirty = true;
                }
                Act::Dismiss => {
                    if v.panel != view::Panel::None {
                        v.panel = view::Panel::None;
                        dirty = true;
                    }
                }
                Act::Drag(x) => {
                    let page = geom::Geom::new(lw, lh).page_at(x, v.at.pages);
                    if v.drag != Some(page) {
                        v.drag = Some(page);
                        // THE CARD IS A RENDER, so a drag that has already
                        // been overtaken does not pay for one: a finger
                        // crossing the track fills this queue with a dozen
                        // acts and only the last of them is the page anybody
                        // will see.
                        let overtaken = acts
                            .iter()
                            .any(|a| matches!(a, Act::Drag(_) | Act::Release(_)));
                        if !overtaken {
                            if let Err(e) = show_card(
                                &mut doc, &mut card_grey, &card, &win, &mut v, lw, lh,
                            ) {
                                say!("libra2-reader: {e}");
                            }
                        }
                        dirty = true;
                    }
                }
                Act::Release(x) => {
                    let g = geom::Geom::new(lw, lh);
                    // THE CARD'S OWN PAGE, which is the page under the finger
                    // unless a chevron tab or an end button has stepped it
                    // since. With no finger at all - the card accepted by a
                    // tap - there is nothing to fall back to but the page the
                    // reader is already on, which does nothing.
                    let page = v.drag.unwrap_or_else(|| match x {
                        Some(x) => g.page_at(x, v.at.pages),
                        None => v.at.page,
                    });
                    let was = v.at.page;
                    v.drag = None;
                    v.card = None;
                    if page != was {
                        // The dot on the track and the `Back to page N` word
                        // are what a jump leaves behind (IMG_2498), and the
                        // origin is where the finger started rather than where
                        // it stopped.
                        v.origin = Some(was);
                        if let Err(e) = go_to(
                            &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                            &mut pages_image, &mut v, &toc, page, &mut turns, lw, lh,
                        ) {
                            say!("libra2-reader: {e}");
                            code = EXIT_FAILED;
                            break 'reading;
                        }
                    } else {
                        dirty = true;
                    }
                }
                Act::BackToPage => {
                    let Some(page) = v.origin else { continue };
                    v.origin = None;
                    if let Err(e) = go_to(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &mut v, &toc, page, &mut turns, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }
                Act::Light(total, warmth) => {
                    if (warmth - v.warmth).abs() > 0.004 {
                        natural_held = true;
                    }
                    v.brightness = total;
                    v.warmth = warmth;
                    let wrote = sysfs::set_frontlight(&fl, total, warmth);
                    for e in &wrote.errors {
                        say!("libra2-reader: the frontlight refused: {e}");
                    }
                    dirty = true;
                }

                // --- the Aa panel (reader round 5) -------------------------
                //
                // Every one of these ends the same way: the record is changed,
                // it is written to this book AND to the device, and the book
                // is laid out again and put back at the same xpointer. The
                // one exception is the Advanced sheet, whose controls change a
                // DRAFT and whose page is laid out so the AFTER pane can show
                // it, but which does not touch either record until Apply.
                Act::IconTouched(..) => {}
                Act::PanelDrag(name, x) => {
                    let Some(which) = view::control_named(&name) else { continue };
                    let Some(row) = view::panel_row(which) else { continue };
                    let steps = which.steps().unwrap_or(1);
                    let step = geom::Geom::new(lw, lh).aa_step_at(row, x, steps);
                    if v.book_type.step(which) == Some(step)
                        && !v.book_type.untouched(which)
                    {
                        continue;
                    }
                    v.book_type.set_step(which, step);
                    settings.typography.set_step(which, step);
                    v.device_type = settings.typography.clone();
                    store::save_typography(&book_path, &v.book_type);
                    // A burst of slider/nudge inputs changes the labels now and
                    // pays for one full-book layout after the controls settle.
                    typography_due = Some(Instant::now() + Duration::from_millis(650));
                    dirty = true;
                }
                Act::PanelNudge(name, delta) => {
                    let Some(which) = view::control_named(&name) else { continue };
                    let steps = which.steps().unwrap_or(1);
                    let now = v.book_type.shown_step(&v.device_type, which) as i32;
                    let step = (now + delta).clamp(0, steps as i32 - 1) as u32;
                    if step as i32 == now && !v.book_type.untouched(which) {
                        continue;
                    }
                    v.book_type.set_step(which, step);
                    settings.typography.set_step(which, step);
                    v.device_type = settings.typography.clone();
                    store::save_typography(&book_path, &v.book_type);
                    // A burst of slider/nudge inputs changes the labels now and
                    // pays for one full-book layout after the controls settle.
                    typography_due = Some(Instant::now() + Duration::from_millis(650));
                    dirty = true;
                }
                Act::Justify(cell) => {
                    let choice = view::justify_of(cell);
                    v.book_type.justify = Some(choice);
                    settings.typography.justify = Some(choice);
                    v.device_type = settings.typography.clone();
                    store::save_typography(&book_path, &v.book_type);
                    say!(
                        "libra2-reader: justification: {}{}",
                        choice.as_str(),
                        if choice == typography::Justify::Off {
                            ", which leaves the publisher's own text-align standing"
                        } else {
                            ""
                        }
                    );
                    if let Err(e) = retypeset(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &after_pane, &mut v, &mut toc,
                        engine_settings.font_px_override, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }
                Act::MarginsSheetOpen => {
                    v.panel = view::Panel::Margins;
                    dirty = true;
                }
                Act::MarginsSheetClose => {
                    // BACK TO THE PANEL IT CAME OFF, which is what the font
                    // list does: the sheet hangs off the `Margins:` label and
                    // closing it is not closing the Aa panel.
                    v.panel = view::Panel::Aa;
                    dirty = true;
                }
                Act::Vertical(cell) => {
                    let choice = view::vertical_of(cell);
                    v.book_type.vertical = Some(choice);
                    settings.typography.vertical = Some(choice);
                    v.device_type = settings.typography.clone();
                    store::save_typography(&book_path, &v.book_type);
                    let g = geom::Geom::new(lw, lh);
                    say!(
                        "libra2-reader: the page box is the {} one: rows {} to {}, header {}, \
                         footer {}",
                        choice.as_str(),
                        g.box_head(settings.bands(), choice),
                        g.box_foot(settings.bands(), choice),
                        if settings.bands().header { "on" } else { "off" },
                        if settings.bands().footer { "on" } else { "off" }
                    );
                    if let Err(e) = retypeset(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &after_pane, &mut v, &mut toc,
                        engine_settings.font_px_override, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }
                Act::FaceList => {
                    v.panel = if v.panel == view::Panel::FaceList {
                        view::Panel::Aa
                    } else {
                        v.face_page = 0;
                        view::Panel::FaceList
                    };
                    dirty = true;
                }
                Act::FacePaged => {
                    v.face_page += 1;
                    dirty = true;
                }
                Act::FaceChosen(i) => {
                    let (rows, _) = v.face_page_rows();
                    let Some(label) = rows.get(i).cloned() else { continue };
                    let chosen = typography::Face::of_row(&label);
                    v.panel = view::Panel::Aa;
                    v.book_type.face = Some(chosen.clone());
                    settings.typography.face = Some(chosen);
                    v.device_type = settings.typography.clone();
                    store::save_typography(&book_path, &v.book_type);
                    say!(
                        "libra2-reader: font face: {label}{}",
                        if label == typography::PUBLISHER_DEFAULT {
                            format!(", so the book's own fonts stand and {} is what it falls back to", v.fallback)
                        } else {
                            String::new()
                        }
                    );
                    if let Err(e) = retypeset(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &after_pane, &mut v, &mut toc,
                        engine_settings.font_px_override, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }
                Act::AdvancedOpen => {
                    // Rotation may have changed the visible preview dimensions.
                    // Crop at the current size so Slint does not stretch the text.
                    let geometry = geom::Geom::new(lw, lh);
                    let before = geometry.adv_pane(0);
                    let after = geometry.adv_pane(1);
                    let before_pane = view::Panes::new(before.w, before.h);
                    after_pane = view::Panes::new(after.w, after.h);
                    // The BEFORE pane is the page as it stands NOW, cut out
                    // before anything moves. The AFTER pane starts as the same
                    // picture, because a sheet that has just opened has
                    // changed nothing.
                    let crop = before_pane.crop_with_pictures(surface.grey(), lw, lh, if v.conf.dark { surface.pictures() } else { &[] });
                    win.set_before_pane(crop);
                    win.set_after_pane(after_pane.crop_with_pictures(surface.grey(), lw, lh, if v.conf.dark { surface.pictures() } else { &[] }));
                    v.draft = v.book_type.clone();
                    v.panel = view::Panel::Advanced;
                    dirty = true;
                }
                Act::AdvancedClose => {
                    // The X abandons the draft, so the book goes back to the
                    // settings the sheet opened with.
                    let abandoned = v.draft != v.book_type;
                    v.draft = v.book_type.clone();
                    v.panel = view::Panel::Aa;
                    if abandoned {
                        say!("libra2-reader: the Advanced sheet was closed without applying.");
                        if let Err(e) = retypeset(
                            &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                            &mut pages_image, &after_pane, &mut v, &mut toc,
                            engine_settings.font_px_override, lw, lh,
                        ) {
                            say!("libra2-reader: {e}");
                            code = EXIT_FAILED;
                            break 'reading;
                        }
                    } else {
                        dirty = true;
                    }
                }
                Act::AdvancedRevert => {
                    // The three controls this sheet owns, back to untouched.
                    for which in [
                        typography::Control::Face,
                        typography::Control::Size,
                        typography::Control::Weight,
                    ] {
                        v.draft.clear(which);
                    }
                    say!(
                        "libra2-reader: Revert: the face, the size and the weight are back to \
                         untouched in the draft. Apply writes it."
                    );
                    if let Err(e) = retypeset(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &after_pane, &mut v, &mut toc,
                        engine_settings.font_px_override, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }
                Act::AdvancedApply => {
                    // The draft becomes this book's record, and the three
                    // controls the sheet owns go to the device as well -
                    // including a Revert, which sends an untouched control
                    // there too, because a reader who reverted meant it.
                    v.book_type = v.draft.clone();
                    settings.typography.face = v.draft.face.clone();
                    for which in [typography::Control::Size, typography::Control::Weight] {
                        match v.draft.step(which) {
                            Some(step) => settings.typography.set_step(which, step),
                            None => settings.typography.clear(which),
                        }
                    }
                    v.device_type = settings.typography.clone();
                    store::save_typography(&book_path, &v.book_type);
                    v.panel = view::Panel::Aa;
                    say!("libra2-reader: Apply: the draft is this book's and the device's.");
                    dirty = true;
                }
                Act::AdvancedDrag(name, x) => {
                    let Some(which) = view::control_named(&name) else { continue };
                    let Some(row) = view::advanced_row(which) else { continue };
                    let steps = which.steps().unwrap_or(1);
                    let step = geom::Geom::new(lw, lh).adv_step_at(row, x, steps);
                    if v.draft.step(which) == Some(step) {
                        continue;
                    }
                    v.draft.set_step(which, step);
                    if let Err(e) = retypeset(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &after_pane, &mut v, &mut toc,
                        engine_settings.font_px_override, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }
                Act::AdvancedNudge(name, delta) => {
                    let Some(which) = view::control_named(&name) else { continue };
                    let steps = which.steps().unwrap_or(1);
                    let now = v.draft.shown_step(&v.device_type, which) as i32;
                    let step = (now + delta).clamp(0, steps as i32 - 1) as u32;
                    if step as i32 == now && !v.draft.untouched(which) {
                        continue;
                    }
                    v.draft.set_step(which, step);
                    if let Err(e) = retypeset(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &after_pane, &mut v, &mut toc,
                        engine_settings.font_px_override, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }

                // Reader round 10c: the sheet's own face box and its list.
                //
                // The panel's two acts write the book's record and the
                // device's and lay the book out; these two write the DRAFT,
                // which is what Apply commits and Revert discards. Everything
                // else is the same list: the same rows, the same page, the
                // same tick.
                Act::AdvFaceList => {
                    v.panel = if v.panel == view::Panel::AdvancedFaceList {
                        view::Panel::Advanced
                    } else {
                        v.face_page = 0;
                        view::Panel::AdvancedFaceList
                    };
                    dirty = true;
                }
                Act::AdvFaceChosen(i) => {
                    let (rows, _) = v.face_page_rows();
                    let Some(label) = rows.get(i).cloned() else { continue };
                    let chosen = typography::Face::of_row(&label);
                    let same = v.draft.face.as_ref() == Some(&chosen);
                    v.panel = view::Panel::Advanced;
                    if same {
                        // The row already ticked: the list closes and the two
                        // panes stand, because nothing about the page moved.
                        dirty = true;
                        continue;
                    }
                    v.draft.face = Some(chosen);
                    say!(
                        "libra2-reader: the Advanced sheet's draft face is {label}. Apply writes it."
                    );
                    // The AFTER pane is re-cut by retypeset while the sheet is
                    // up, exactly as it is for the weight slider.
                    if let Err(e) = retypeset(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &after_pane, &mut v, &mut toc,
                        engine_settings.font_px_override, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }

                // --- the three sheets (reader round 6) ---------------------
                //
                // A sheet is a DIALOG over the whole surface, so it does not
                // need the bars up and opening one puts every drop panel away.
                Act::SheetOpen(which) => {
                    v.sheet = which;
                    v.panel = view::Panel::None;
                    v.menu = view::Menu::None;
                    v.dict = None;
                    match which {
                        sheets::Sheet::Toc => v.toc_page = page_of_current(&v),
                        sheets::Sheet::Annot => v.annot_page = 0,
                        sheets::Sheet::Search => {
                            v.search.ran = false;
                            v.search.results.clear();
                            v.search.page = 0;
                            v.search.text.clear();
                            board = keyboard::Keyboard::on_surface(COMMIT_WORD, lw as i32, lh as i32);
                            v.keys = board.caps();
                            v.keyboard_top = board.top().max(0) as usize;
                        }
                        sheets::Sheet::None => {}
                    }
                    say!("libra2-reader: the {} sheet is up", which.as_str());
                    dirty = true;
                    flash = true;
                }
                Act::SheetClose => {
                    if v.sheet != sheets::Sheet::None {
                        v.sheet = sheets::Sheet::None;
                        v.menu = view::Menu::None;
                        dirty = true;
                        flash = true;
                    }
                }
                Act::TabChosen(name) => {
                    let Some(which) = sheets::Sheet::parse(&name) else { continue };
                    if v.sheet != which {
                        v.sheet = which;
                        v.menu = view::Menu::None;
                        dirty = true;
                        flash = true;
                    }
                }
                Act::SheetPaged(want) => {
                    let pages = v.sheet_pages();
                    let page = want.min(pages.saturating_sub(1));
                    let moved = match v.sheet {
                        sheets::Sheet::Toc => {
                            let was = v.toc_page;
                            v.toc_page = page;
                            was != page
                        }
                        sheets::Sheet::Annot => {
                            let was = v.annot_page;
                            v.annot_page = page;
                            was != page
                        }
                        sheets::Sheet::Search => {
                            let was = v.search.page;
                            v.search.page = page;
                            was != page
                        }
                        sheets::Sheet::None => false,
                    };
                    if moved {
                        v.menu = view::Menu::None;
                        dirty = true;
                    }
                }
                Act::TocPicked(row) => {
                    let per = geom::Geom::new(lw, lh).list_capacity();
                    let (start, _) =
                        sheets::page_slice(v.toc.len(), per, v.toc_page);
                    let Some(entry) = v.toc.get(start + row).cloned() else { continue };
                    say!(
                        "libra2-reader: the table of contents: {:?}, page {}",
                        entry.title, entry.page
                    );
                    v.sheet = sheets::Sheet::None;
                    if let Err(e) = go_to_position(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &mut v, &toc, Destination::Position(&entry.position),
                        &mut turns, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }
                Act::AnnotPicked(row) => {
                    let per = geom::Geom::new(lw, lh).annot_capacity();
                    let list = v.annot_list();
                    let (start, _) = sheets::page_slice(list.len(), per, v.annot_page);
                    let Some(a) = list.get(start + row).cloned() else { continue };
                    say!(
                        "libra2-reader: an annotation of {} on page {}",
                        a.kind.as_str(),
                        a.page
                    );
                    v.sheet = sheets::Sheet::None;
                    if let Err(e) = go_to_position(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &mut v, &toc, Destination::Position(&a.start),
                        &mut turns, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }
                Act::SearchEdit => {
                    if v.sheet == sheets::Sheet::Search && !v.search.running {
                        v.search.ran = false;
                        v.search.results.clear();
                        v.search.page = 0;
                        dirty = true;
                        flash = true;
                    }
                }
                Act::ResultPicked(row) => {
                    let per = geom::Geom::new(lw, lh).search_capacity();
                    let (start, _) =
                        sheets::page_slice(v.search.results.len(), per, v.search.page);
                    let Some(m) = v.search.results.get(start + row).cloned() else { continue };
                    say!("libra2-reader: a result in {:?}", m.chapter);
                    v.sheet = sheets::Sheet::None;
                    if let Err(e) = go_to_position(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &mut v, &toc, Destination::Position(&m.position),
                        &mut turns, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }
                Act::MenuOpened(name) => {
                    if name.is_empty() { v.annot_notice.clear(); dirty = true; continue; }
                    let Some(which) = view::Menu::parse(&name) else { continue };
                    v.menu = if v.menu == which { view::Menu::None } else { which };
                    dirty = true;
                }
                Act::MenuPicked(i) => {
                    match v.menu {
                        view::Menu::Filter => {
                            if let Some(f) = notes::Filter::ALL.get(i) {
                                v.filter = *f;
                            }
                        }
                        view::Menu::Sort => {
                            if let Some(s) = notes::Sort::ALL.get(i) {
                                v.sort = *s;
                            }
                        }
                        view::Menu::More => {
                            if i == 0 {
                                v.annot_notice = match export_current_notes(&mut doc, &book_path, &v.at.title, &v.author,
                                    &toc, v.at.pages, &libra2_ui::annotexport::folder()) {
                                    Ok(path) => format!("Exported to Notes\n{}", path.file_name().unwrap_or_default().to_string_lossy()),
                                    Err(e) => format!("Could not export notes\n{e}"),
                                };
                            }
                        }
                        view::Menu::None => {}
                    }
                    v.menu = view::Menu::None;
                    // A filter or a sort is a different list, so the page goes
                    // back to the first: a reader on page three of the
                    // highlights who asks for the bookmarks is not asking for
                    // page three of the bookmarks.
                    v.annot_page = 0;
                    say!(
                        "libra2-reader: annotations: filter {}, sort {}",
                        v.filter.as_str(),
                        v.sort.as_str()
                    );
                    dirty = true;
                }
                Act::Key(index) => {
                    let emit = board.press(index.max(0) as usize);
                    // TWO SHEETS TYPE NOW, and the editor is the one on top:
                    // its own board is up whenever it is open, so a key while
                    // it is open belongs to the note.
                    if v.editor.is_some() {
                        let mut editor = v.editor.take().unwrap_or_default();
                        let commit = view::type_key(&mut editor.text, &emit);
                        v.editor = Some(editor);
                        if commit {
                            save_note(&mut v, &book_path);
                            board = keyboard::Keyboard::on_surface(COMMIT_WORD, lw as i32, lh as i32);
                            v.keys = board.caps();
                            v.keyboard_top = board.top().max(0) as usize;
                            flash = true;
                        }
                    } else if view::type_key(&mut v.search.text, &emit) {
                        start_search(&mut v);
                    }
                    if emit.relabelled {
                        v.keys = board.caps();
                    }
                    dirty = true;
                }
                Act::RecentPicked(i) => {
                    let Some(word) = v.search.recent.get(i).cloned() else { continue };
                    v.search.text = word;
                    start_search(&mut v);
                    dirty = true;
                }
                Act::HistoryCleared => {
                    v.search.recent.clear();
                    settings.searches.clear();
                    say!("libra2-reader: the remembered searches are gone.");
                    dirty = true;
                }
                Act::WikiClose => {
                    wiki_fetch.cancel();
                    wiki = None;
                    dirty = true;
                    flash = true;
                }
                Act::WikiStep(by) => {
                    if let Some(page) = &mut wiki {
                        let moved = page.step(by); dirty |= moved; flash |= moved;
                    }
                }
                Act::WikiMore => {
                    if let Some(old) = wiki.as_ref().filter(|p| p.ready && !p.article) {
                        let title = old.title.clone();
                        let mut page = wikipedia::Page::loading(title.clone(), true);
                        match wikipedia::Request::new(&title, true).and_then(|r| wiki_fetch.start(r)) {
                            Ok(Some(answer)) => page.finish(Ok(answer)),
                            Ok(None) => {},
                            Err(error) => page.finish(Err(error)),
                        }
                        wiki = Some(page);
                        dirty = true;
                        flash = true;
                    }
                }
                Act::DictPaged(want) => {
                    let pages = v.dict_pages();
                    if let Some(look) = &mut v.dict {
                        let page = want.min(pages.saturating_sub(1));
                        if page != look.page {
                            look.page = page;
                            dirty = true;
                        }
                    }
                }
                Act::DictClose => {
                    if v.dict.is_some() {
                        v.dict = None;
                        dirty = true;
                        flash = true;
                    }
                }
                // --- links and footnotes (reader round 12) -----------------
                Act::NoteCardAct => {
                    let Some(card) = v.note.clone() else { continue };
                    v.note = None;
                    if card.target.is_empty() {
                        // The address card's own row is `Back`, and back is
                        // the page it was opened over.
                        say!("libra2-reader: the address card is away.");
                        dirty = true;
                        flash = true;
                        continue;
                    }
                    say!("libra2-reader: Go to note: {}", card.target);
                    if let Err(e) = go_to_position(
                        &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                        &mut pages_image, &mut v, &toc,
                        Destination::Position(&card.target), &mut turns, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                        code = EXIT_FAILED;
                        break 'reading;
                    }
                }
                Act::NoteCardClose => {
                    if v.note.is_some() {
                        v.note = None;
                        dirty = true;
                        flash = true;
                    }
                }
                Act::NoteCardTap(down, up) => {
                    // A SWIPE PAGES THE NOTE and a tap does nothing at all.
                    // The card is not a page turn and not a way out: the way
                    // out is the paper round it, which is the drop panels'
                    // own rule.
                    let pages = v.notecard_pages();
                    if pages <= 1 {
                        continue;
                    }
                    let Some(which) = zones::swipe_up_down(down, up) else { continue };
                    // Up the card is the next page of it, which is the
                    // direction the words move under a finger.
                    let delta = if which == zones::Zone::Forward { 1 } else { -1 };
                    if let Some(card) = &mut v.note {
                        let page = sheets::step_page(card.page, pages, delta);
                        if page != card.page {
                            card.page = page;
                            dirty = true;
                        }
                    }
                }
                // --- the selection (reader round 7) ------------------------
                Act::PageTouched(down, x, y, at) => {
                    if down {
                        long_pressed = false;
                        // Armed here and fired at the foot of the loop, which
                        // is what makes it a press and not a lift: the wait
                        // below comes back when the 800 ms is up, with the
                        // finger still on the glass.
                        page_down = Some((at, (x, y)));
                    } else {
                        page_down = None;
                    }
                }
                Act::HandleDragged(start, x, y) => {
                    // A drag extends the selection to the WORD under the
                    // finger, which is the granularity the engine's own word
                    // range gives and the granularity stock's own handles
                    // land on in `fb-115458`. Dragging the start past the end
                    // is ordinary and the shim sorts the pair.
                    let Some(mark) = v.mark.clone() else { continue };
                    if mark.of.is_some() {
                        // An annotation that was tapped is not being edited by
                        // its handles: stock draws them and this round does
                        // not move them. `docs/reader/round-7-annotations.md`
                        // says so under what it does not do.
                        continue;
                    }
                    let Some(word) = word_at(&mut doc, x, y) else { continue };
                    let mut next = mark.clone();
                    if start {
                        next.start = word.start.into_string();
                    } else {
                        next.end = word.end.into_string();
                    }
                    if next.start == mark.start && next.end == mark.end {
                        continue;
                    }
                    next.text = range_text(&mut doc, &next.start, &next.end)
                        .unwrap_or_else(|| next.text.clone());
                    next.rects = rects_of(&mut doc, &next.start, &next.end);
                    if next.rects.is_empty() {
                        continue;
                    }
                    v.mark = Some(next);
                    dirty = true;
                }
                Act::PopupDismissed => {
                    if v.popup != select::Popup::None || v.mark.is_some() {
                        clear_selection(&mut v);
                        v.dict = None;
                        dirty = true;
                        flash = true;
                    }
                }
                Act::PopupPicked(row) => {
                    let Some(item) = v.popup.rows().get(row).copied() else { continue };
                    say!("libra2-reader: the popup: {}", item.as_str());
                    match item {
                        select::Item::Highlight => {
                            let now = clock_now().0;
                            match make_annotation(&mut v, notes::Kind::Highlight, String::new(), now)
                            {
                                Some(_) => {
                                    write_notes(&book_path, &v);
                                    clear_selection(&mut v);
                                }
                                None => say!(
                                    "libra2-reader: there is nothing selected to highlight."
                                ),
                            }
                            dirty = true;
                            flash = true;
                        }
                        select::Item::AddNote | select::Item::EditNote => {
                            let Some(mark) = v.mark.clone() else { continue };
                            let of = mark.of;
                            let text = of
                                .and_then(|i| v.notes.get(i))
                                .map(|a| a.note.clone())
                                .unwrap_or_default();
                            let passage = of
                                .and_then(|i| v.notes.get(i))
                                .map(|a| a.passage.clone())
                                .unwrap_or_else(|| mark.text.clone());
                            v.editor = Some(select::Editor { text, passage, of });
                            v.popup = select::Popup::None;
                            v.dict = None;
                            board = keyboard::Keyboard::on_surface(select::NOTE_COMMIT, lw as i32, lh as i32);
                            v.keys = board.caps();
                            v.keyboard_top = board.top().max(0) as usize;
                            dirty = true;
                            flash = true;
                        }
                        select::Item::RemoveHighlight | select::Item::DeleteAnnotation => {
                            let Some(of) = v.mark.as_ref().and_then(|m| m.of) else { continue };
                            let Some(a) = v.notes.get(of) else { continue };
                            v.ask = Some((select::Ask::for_annotation(a), of));
                            v.popup = select::Popup::None;
                            v.dict = None;
                            dirty = true;
                            flash = true;
                        }
                        select::Item::Search => {
                            v.popup = select::Popup::Search;
                            dirty = true;
                        }
                        select::Item::Back => {
                            // Back is where this menu came from, which the
                            // mark itself says: a selection that is not an
                            // annotation yet came from the first menu, and one
                            // that is came from whichever of the other two its
                            // own note decides.
                            v.popup = match v.mark.as_ref().and_then(|m| m.of) {
                                Some(i) => v
                                    .notes
                                    .get(i)
                                    .map(select::Popup::for_annotation)
                                    .unwrap_or(select::Popup::Selection),
                                None => select::Popup::Selection,
                            };
                            dirty = true;
                        }
                        select::Item::SearchInBook => {
                            let query = v
                                .mark
                                .as_ref()
                                .map(|m| m.text.trim().to_string())
                                .unwrap_or_default();
                            clear_selection(&mut v);
                            v.dict = None;
                            v.sheet = sheets::Sheet::Search;
                            v.search.results.clear();
                            v.search.page = 0;
                            v.search.ran = false;
                            v.search.text = query;
                            board = keyboard::Keyboard::on_surface(COMMIT_WORD, lw as i32, lh as i32);
                            v.keys = board.caps();
                            v.keyboard_top = board.top().max(0) as usize;
                            // The sheet opens with the words already in the
                            // field and the search already running, which is
                            // what "search in book" means: a reader who
                            // selected a word and asked for it does not want
                            // to type it again.
                            start_search(&mut v);
                            dirty = true;
                            flash = true;
                        }
                        select::Item::SearchWikipedia => {
                            let query = v.mark.as_ref().map(|m| m.text.clone()).unwrap_or_default();
                            clear_selection(&mut v);
                            v.dict = None;
                            let mut page = wikipedia::Page::loading(query.clone(), false);
                            match wikipedia::Request::new(&query, false).and_then(|r| wiki_fetch.start(r)) {
                                Ok(Some(answer)) => page.finish(Ok(answer)),
                                Ok(None) => {},
                                Err(error) => page.finish(Err(error)),
                            }
                            wiki = Some(page);
                            dirty = true;
                            flash = true;
                        }
                        select::Item::SearchTheWeb => {
                            v.popup = select::Popup::NoBrowser(select::Web::TheWeb);
                            say!(
                                "libra2-reader: {}",
                                select::no_browser(select::Web::TheWeb)
                            );
                            dirty = true;
                        }
                    }
                }
                Act::AskAnswered(yes) => {
                    // ROUND 30'S QUESTION, and it is answered first because
                    // the two are mutually exclusive on the glass and this one
                    // is the one that is up when a book has only just opened.
                    if v.ask.is_none() {
                        let Some(ask) = v.sync_ask.take() else { continue };
                        if yes {
                            say!(
                                "libra2-reader: continuing from the other device's page."
                            );
                            syncer.accepted(&book_path);
                            if let Err(e) = go_to_position(
                                &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                                &mut pages_image, &mut v, &toc,
                                Destination::Position(&ask.position), &mut turns, lw, lh,
                            ) {
                                say!("libra2-reader: {e}");
                                code = EXIT_FAILED;
                                break 'reading;
                            }
                            // AND THE POSITION IS WRITTEN AT ONCE, rather than
                            // waiting for the park. A reader who said Yes and
                            // then ran the battery flat would otherwise be
                            // asked the same question again on the next open,
                            // about a page they had already agreed to.
                            book::remember(&mut doc, &book_path, settings.bars, v.relayout_ms);
                        } else {
                            say!("libra2-reader: leaving this book where it is.");
                            syncer.decline(&book_path, &ask.position);
                            dirty = true;
                            flash = true;
                        }
                        continue;
                    }
                    let Some((ask, of)) = v.ask else { continue };
                    v.ask = None;
                    if yes && of < v.notes.len() {
                        let gone = v.notes.remove(of);
                        say!(
                            "libra2-reader: the {} of {:?} is gone.",
                            ask.as_str(),
                            gone.passage
                        );
                        write_notes(&book_path, &v);
                    } else {
                        say!("libra2-reader: the {} is kept.", ask.as_str());
                    }
                    clear_selection(&mut v);
                    dirty = true;
                    flash = true;
                }
                Act::NoteClosed => {
                    if v.editor.is_some() {
                        v.editor = None;
                        clear_selection(&mut v);
                        board = keyboard::Keyboard::on_surface(COMMIT_WORD, lw as i32, lh as i32);
                        v.keys = board.caps();
                        v.keyboard_top = board.top().max(0) as usize;
                        say!("libra2-reader: the note was not saved.");
                        dirty = true;
                        flash = true;
                    }
                }
                Act::CardStepped(delta) => {
                    let Some(page) = v.drag else { continue };
                    let want = (page as i64 + delta as i64).clamp(1, v.at.pages as i64) as usize;
                    if want == page {
                        continue;
                    }
                    v.drag = Some(want);
                    if let Err(e) = show_card(
                        &mut doc, &mut card_grey, &card, &win, &mut v, lw, lh,
                    ) {
                        say!("libra2-reader: {e}");
                    }
                    dirty = true;
                }
                // --- the slider's two end buttons (round 36) ---------------
                //
                // They used to be part of the track, so a tap on `|<` released
                // the slider at x 73 and the reader landed on page one of the
                // book. Stock opens the scrub card from them and steps ONE
                // page a tap (fb-114501 for the glyphs, fb-120020 and
                // fb-120048 for the card); the card stays up so its own
                // chevron tabs can step it too, and the page is taken by
                // touching the card or the paper it stands on. Nothing on this
                // bar jumps to an end of the book any more.
                Act::SliderEnd(down, which, at) => {
                    if !down {
                        scrub_held = None;
                        continue;
                    }
                    // The repeat's own clock starts at the landing and the
                    // first step happens at once, which is what a button that
                    // repeats does everywhere: press, then wait, then run.
                    scrub_held = Some((which, at + Duration::from_millis(SCRUB_HOLD_MS)));
                    if step_scrub(
                        &mut doc, &mut card_grey, &card, &win, &mut v, which, lw, lh,
                    ) {
                        dirty = true;
                    }
                }
                Act::BookmarkToggled => {
                    let now = clock_now().0;
                    match v.notes.iter().position(|a| {
                        a.kind == notes::Kind::Bookmark && a.page == v.at.page
                    }) {
                        Some(i) => {
                            v.notes.remove(i);
                            say!("libra2-reader: page {} is not bookmarked now.", v.at.page);
                        }
                        None => {
                            match doc.position() {
                                Ok(at) => {
                                    let position = at.into_string();
                                    let chapter = v.at.chapter.clone();
                                    let page = v.at.page;
                                    v.notes.push(notes::Annotation {
                                        kind: notes::Kind::Bookmark,
                                        start: position.clone(),
                                        end: position,
                                        created: now,
                                        // A BOOKMARK QUOTES NOTHING, which is
                                        // the format's own rule: it marks a
                                        // place and not a passage.
                                        passage: String::new(),
                                        note: String::new(),
                                        page,
                                        chapter,
                                    });
                                    say!("libra2-reader: page {page} is bookmarked.");
                                }
                                Err(e) => {
                                    say!(
                                        "libra2-reader: the engine would not say where this \
                                         page starts ({e}), so it cannot be bookmarked."
                                    );
                                    continue;
                                }
                            }
                        }
                    }
                    write_notes(&book_path, &v);
                    dirty = true;
                }
                // --- Reading settings (reader round 8) ---------------------
                //
                // Nothing on these two pages lays the book out again
                // (settings::Row::relayouts), so every arm below ends in a
                // repaint rather than a re-typeset. The one exception is the
                // panel itself: Dark Mode changes every pixel of the surface,
                // so it is a flashing update the way a sheet is.
                Act::SettingsClose => {
                    if v.settings {
                        v.settings = false;
                        v.set_menu = None;
                        dirty = true;
                        flash = true;
                    }
                }
                Act::SettingsPaged(want) => {
                    let page = want.min(v.set_pages().saturating_sub(1));
                    if page != v.set_page {
                        v.set_page = page;
                        v.set_menu = None;
                        dirty = true;
                        flash = true;
                    }
                }
                Act::SettingsRow(key) => {
                    // A DICTIONARY'S OWN SWITCH (round 54), which is not one
                    // of the sheet's named rows: the rows on those pages are
                    // one per folder on the shelf, so the key carries the
                    // folder and the shelf is what it reaches.
                    if let Some(folder) = settings::dict_folder(&key) {
                        match dictionaries.toggle(folder) {
                            Some(on) => {
                                say!(
                                    "libra2-reader: the dictionary in {folder:?} is {}.",
                                    if on { "on" } else { "off" }
                                );
                                settings.dictionaries_off = dictionaries.switched_off();
                                v.dicts = view::Shelved::of(&dictionaries);
                                v.conf = settings.clone();
                                save_conf(&conf_path, &settings);
                                // The panel showing was answered by a shelf
                                // that has just changed, so it comes off
                                // rather than standing over a dictionary
                                // nobody is asking any more.
                                v.dict = None;
                                dirty = true;
                            }
                            None => say!(
                                "libra2-reader: a switch for a dictionary in {folder:?}, which \
                                 is not on the shelf."
                            ),
                        }
                        continue;
                    }
                    let Some(row) = settings::Row::named(&key) else {
                        say!("libra2-reader: a settings row called {key:?}, which there is not");
                        continue;
                    };
                    match row.kind() {
                        settings::Kind::Chooser => {
                            v.set_menu = if v.set_menu == Some(row) { None } else { Some(row) };
                            dirty = true;
                        }
                        settings::Kind::Check => {
                            match row {
                                settings::Row::Progress => {
                                    settings.progress = !settings.progress;
                                }
                                settings::Row::Adobe => {
                                    if !v.publisher_pages_available() {
                                        continue;
                                    }
                                    settings.adobe_pages = !settings.adobe_pages;
                                }
                                settings::Row::Dark => {
                                    settings.dark = !settings.dark;
                                    say!(
                                        "libra2-reader: Dark Mode {}: the frame is inverted \
                                         before the blit and the panel is asked for the eclipse \
                                         waveforms, and the clean comes every {} turns at most.",
                                        if settings.dark { "on" } else { "off" },
                                        dark::DARK_FLASH_EVERY
                                    );
                                    // Every pixel of the glass changes, which
                                    // is exactly what a screen change is.
                                    flash = true;
                                }
                                settings::Row::Pinch => settings.pinch = !settings.pinch,
                                settings::Row::Brightness => {
                                    settings.edge_brightness = !settings.edge_brightness;
                                }
                                _ => {}
                            }
                            v.conf = settings.clone();
                            dirty = true;
                        }
                        _ => {}
                    }
                }
                Act::SettingsMenuPicked(i) => {
                    let Some(row) = v.set_menu else { continue };
                    v.set_menu = None;
                    // ROUND 56: THE TWO BANDS MOVE THE PAGE BOX, so what the
                    // box was before the pick is kept and compared after it.
                    // The row and not the value: `pages` to `percent` changes
                    // no box, and a 4,000 page book is not laid out again for
                    // a word.
                    let bands_were = settings.bands();
                    match row {
                        settings::Row::Header => {
                            if let Some(value) = view::VALUES.get(i) {
                                settings.header = *value;
                            }
                        }
                        settings::Row::Footer => {
                            if let Some(value) = view::VALUES.get(i) {
                                settings.footer = *value;
                            }
                        }
                        settings::Row::Refresh => {
                            if let Some(value) = settings::Refresh::all().get(i) {
                                settings.refresh = *value;
                            }
                        }
                        settings::Row::Orientation => {
                            if let Some(choice) = conf::Rotate::choices(v.has_gyro).get(i) {
                                settings.rotate = *choice;
                                want = wanted_rotation(*choice, panel.rotation);
                                write_auto_rotate(*choice);
                            }
                        }
                        settings::Row::TurnBy => {
                            if let Some(value) = settings::TurnBy::ALL.get(i) {
                                settings.turn_by = *value;
                            }
                        }
                        _ => {}
                    }
                    v.conf = settings.clone();
                    say!(
                        "libra2-reader: {}: {}",
                        row.label().trim_end_matches(':'),
                        v.set_value(row)
                    );
                    dirty = true;
                    if row.relayouts() && settings.bands() != bands_were {
                        let g = geom::Geom::new(lw, lh);
                        let vertical =
                            v.book_type.shown_vertical(&v.device_type);
                        say!(
                            "libra2-reader: the band moved the page box: rows {} to {}, so the \
                             book is laid out again",
                            g.box_head(settings.bands(), vertical),
                            g.box_foot(settings.bands(), vertical)
                        );
                        if let Err(e) = retypeset(
                            &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                            &mut pages_image, &after_pane, &mut v, &mut toc,
                            engine_settings.font_px_override, lw, lh,
                        ) {
                            say!("libra2-reader: {e}");
                            code = EXIT_FAILED;
                            break 'reading;
                        }
                    }
                }
                Act::SettingsCell(i) => {
                    let Some(layout) = settings::ZONE_LAYOUTS.get(i) else { continue };
                    settings.layout = *layout;
                    v.conf = settings.clone();
                    say!("libra2-reader: onscreen controls: {}", layout.as_str());
                    dirty = true;
                }
                Act::SettingsSegment(i) => {
                    let Some(which) = settings::Buttons::ALL.get(i) else { continue };
                    settings.buttons = *which;
                    v.conf = settings.clone();
                    say!("libra2-reader: the page keys are {}", which.as_str());
                    dirty = true;
                }

                // --- the overflow menu and the two sheets it opens ---------
                Act::MorePicked(i) => {
                    v.panel = match i {
                        0 => {
                            open_details(&mut v, &mut doc, &book_path);
                            view::Panel::None
                        }
                        1 => view::Panel::Said(view::Say::Dictionary),
                        _ => view::Panel::Said(view::Say::Hints),
                    };
                    if i > 0 {
                        say!("libra2-reader: {}", view::say_text(match i {
                            1 => view::Say::Dictionary,
                            _ => view::Say::Hints,
                        }));
                    }
                    dirty = true;
                    // Never cancel a full clean already owed by this event batch.
                    flash |= i == 0;
                }
                Act::DetailsClose => {
                    if v.details.is_some() || v.stats {
                        v.details = None;
                        v.stats = false;
                        dirty = true;
                        flash = true;
                    }
                }
                Act::DetailsTab(name) => {
                    let Some(tab) = details::Tab::parse(&name) else { continue };
                    if v.details != Some(tab) {
                        v.details = Some(tab);
                        v.detail_page = 0;
                        dirty = true;
                        flash = true;
                    }
                }
                Act::DetailsPaged(delta) => {
                    let pages = v.detail_pages();
                    let page = sheets::step_page(v.detail_page, pages, delta);
                    // Round rather than clamp at the last page: this sheet has
                    // one chevron where the reading sheets have two, so the
                    // only way back to page one is round the end.
                    let page = if page == v.detail_page && delta > 0 { 0 } else { page };
                    if page != v.detail_page {
                        v.detail_page = page;
                        dirty = true;
                        flash = true;
                    }
                }
                Act::DetailsReadNow => {
                    // THE BOOK IS ALREADY OPEN, which is the one thing this
                    // sheet knows that the library's own copy of it does not.
                    // So Read now closes the sheet and puts the reader back on
                    // their page, which is what the words mean here.
                    v.details = None;
                    v.stats = false;
                    say!("libra2-reader: Read now: back to the page.");
                    dirty = true;
                    flash = true;
                }
                Act::DetailsMore => {
                    // OURS. Stock's own ellipsis menu here is Mark as unread,
                    // Mark as finished, Add to collection and Remove
                    // (IMG_2516), and all four are library operations this
                    // reader has no library to perform. The reading record IS
                    // something it has, so this is where the statistics sheet
                    // is reached from.
                    v.stats = true;
                    v.details = None;
                    say!(
                        "libra2-reader: Reading Stats: {} page(s) in {} second(s) over {} \
                         session(s) in this book",
                        v.book_speed.pages, v.book_speed.seconds, v.book_speed.sessions
                    );
                    dirty = true;
                    flash = true;
                }
                Act::StatsClose => {
                    if v.stats {
                        v.stats = false;
                        dirty = true;
                        flash = true;
                    }
                }
            }
        }

        if typography_due.is_some_and(|at|Instant::now() >= at) {
            typography_due = None;
            if let Err(e) = retypeset(
                &mut doc, &mut surface, &panel, &window, &mut frame, &win,
                &mut pages_image, &after_pane, &mut v, &mut toc,
                engine_settings.font_px_override, lw, lh,
            ) { say!("libra2-reader: {e}"); code=EXIT_FAILED; break 'reading; }
        }

        // THE SEARCH, A SLICE AT A TIME AND ON THIS THREAD.
        //
        // The brief asks for it off the UI thread. It cannot be: crengine's
        // font manager and hyphenation list are process globals, `Document`
        // borrows its `Engine` for as long as it lives, and the whole binding
        // is Send and deliberately not Sync (`crengine-rs`'s own Engine). A
        // second thread would be a second owner of one engine.
        //
        // So the search runs where the engine is and gives the loop back
        // between slices: `Searching. Please wait...` goes on the glass first,
        // then a few dozen matches are gathered per pass, and a finger or a
        // page key is still read in between. The sheet stays alive, which is
        // what the sentence is for.
        if v.search.running {
            match search_slice(&mut doc, &mut v, &toc) {
                Ok(true) => {}
                Ok(false) => {
                    v.search.running = false;
                    v.search.ran = true;
                    say!(
                        "libra2-reader: {:?}: {} match(es)",
                        v.search.text,
                        v.search.results.len()
                    );
                    sheets::remember(&mut v.search.recent, &v.search.text.clone());
                    settings.searches = v.search.recent.clone();
                }
                Err(e) => {
                    say!("libra2-reader: the search stopped: {e}");
                    v.search.running = false;
                    v.search.ran = true;
                }
            }
            dirty = true;
        }

        // THE END BUTTON'S REPEAT, fired here for the long press's reason: a
        // finger that is still down is a thing only a loop that woke up with
        // it down can know. The wait below is shortened to whenever the next
        // step is due, so this is not a poll.
        if let Some((which, due)) = scrub_held {
            if Instant::now() >= due {
                if step_scrub(&mut doc, &mut card_grey, &card, &win, &mut v, which, lw, lh) {
                    dirty = true;
                }
                scrub_held = Some((which, due + Duration::from_millis(SCRUB_REPEAT_MS)));
            }
        }

        // THE LONG PRESS, fired here rather than on the lift.
        //
        // A press is 800 ms of a finger not moving, and the only place that
        // can be known is a loop that woke up because the wait below ran out
        // with the finger still down. `view::is_long_press` is the same
        // threshold the Aa icon uses and the launcher's own.
        if let Some((at, (x, y))) = page_down {
            if view::is_long_press(at.elapsed().as_millis()) {
                page_down = None;
                if v.sheet == sheets::Sheet::None
                    && v.editor.is_none()
                    && v.popup == select::Popup::None
                {
                    // Whether or not it found a word: the finger was held,
                    // and the lift that follows it is not a page turn either
                    // way. A press on the paper does nothing at all, which is
                    // what stock does with one.
                    long_pressed = true;
                    if press_and_hold(&mut doc, &mut v, &dictionaries, x, y) {
                        dirty = true;
                        flash = true;
                    }
                }
            }
        }

        // ONE PAGE EITHER WAY IS READING.
        if v.at.page.abs_diff(page_at_top) == 1 {
            let now = Instant::now();
            reading.turned(now.duration_since(last_turn).as_secs());
            last_turn = now;
            v.book_speed = session_over(&book_speed, &reading);
        }

        if settings != settings_at_top {
            save_conf(&conf_path, &settings);
        }
        if dirty {
            publish_wikipedia(&win, wiki.as_mut(), lw, lh);
            publish_page(&win, &mut pages_image, &surface, &mut doc, &mut v);
            // InPage, which is the AUTO partial over what changed. The chrome
            // is a band or a panel and not a page, so it goes down the way any
            // in-page change in the shell does. A sheet is the exception: see
            // `flash`.
            let reason =
                if flash { refresh::Reason::ScreenChange } else { refresh::Reason::InPage };
            if win.get_show_keyboard() {
                let mut zones = twotone::Zones::new(twotone::shipped());
                let top = (win.get_keyboard_top() as usize + 1).min(lh);
                zones.add((0,top,lw,lh-top));
                if win.get_note_open() {
                    zones.add((win.get_note_column_x() as usize,win.get_note_box_y() as usize,
                        win.get_note_column_w() as usize,win.get_note_box_h() as usize));
                } else if win.get_sheet() == "search" {
                    zones.add((61,137,lw.saturating_sub(122),86));
                }
                let update = refresh::for_reason(reason);
                let update = if settings.dark { update.inverted() } else { update };
                libra2_ui::typing::draw(&window,&panel,&mut frame,lw,update,&zones,
                    if settings.dark { twotone::Ink::Inverted } else { twotone::Ink::Normal });
            } else {
                let _ = draw_and_blit(&window, &panel, &mut frame, lw, lh, reason, settings.dark);
            }
        }

        // WHETHER THIS PASS DID ANYTHING AT ALL (round 58c). Anything the
        // reader can see, anything a finger asked for, and anything that is
        // still in flight: a reader in the middle of a search is not idle
        // because no pixel moved this pass.
        if dirty
            || dirty_in_events
            || park_now.is_some()
            || v.search.running
            || wiki_fetch.busy()
            || scrub_held.is_some()
            || page_down.is_some()
            || want != panel.rotation
            || v.at.page != page_at_top
        {
            still_since = Instant::now();
        }

        // --- THE OTHER LAYOUT OF THIS BOOK (round 58c) ---------------------
        //
        // A quarter turn costs a full render of the book, 2.4 seconds on the
        // largest book on this card, because the engine has no partial layout
        // and every line breaks somewhere else at the new width. The device
        // has 370 MB free and this whole process is 38 MB with that book open,
        // so the second layout is cheap to KEEP: the reader opens a second
        // document of the same file at the other orientation's page box, lays
        // it out, and every turn afterwards is the two trading places, the
        // position put back and one page rendered.
        //
        // WHAT IT COSTS, SAID PLAINLY: the second document has no cache entry
        // of its own, because the engine keeps one per book and the front
        // document owns it, so opening it is a PARSE and a layout, about four
        // seconds on Regime Change. crengine has no interruption point in
        // either, and its font manager is process wide so there is no thread
        // to put it on. So it is spent here, at the foot of a pass in which
        // nothing happened, after `turn::SECOND_LAYOUT_IDLE_MS` of a device
        // nobody is touching, with no sheet open and nothing in flight. That
        // is round 52's rule for the launcher's own warm queue and the same
        // ten seconds.
        let idle_enough = park_now.is_none()
            && !dirty
            && v.sheet == sheets::Sheet::None
            && v.editor.is_none()
            && v.popup == select::Popup::None
            && v.note.is_none()
            && !v.search.running
            && !wiki_fetch.busy()
            && scrub_held.is_none()
            && page_down.is_none()
            && still_since.elapsed().as_millis() >= turn::SECOND_LAYOUT_IDLE_MS;
        if idle_enough {
            // THE OTHER ORIENTATION'S SURFACE IS THIS ONE TRANSPOSED. The
            // panel presents exactly two shapes, 1264 by 1680 and 1680 by
            // 1264, and `fb::Rotation::logical_size` is what says so: every
            // rotation answers one of the pair (`libra2-ui/src/orient.rs`, round 8d).
            //
            // ROUND 64 ITEM 2 IS KEPT WHOLE HERE, and round 64b changes not one
            // thing about this moment: the reader owns the input, a parse or a
            // render with no interruption point in it is a tap nobody answers,
            // and `turn::aside_fits_the_tap_bound` is the gate. What round 64b
            // adds is the OTHER moment, in `parked_wait`, where the same work
            // costs no tap at all. `turn::ask` is the one place the two rules
            // are written down.
            let other = (lh, lw);
            if tend_the_aside(
                &mut doc,
                &mut v,
                &book_path,
                engine_settings.font_px_override,
                turn::Moment::TheIdleSlot,
                other,
            ) {
                still_since = Instant::now();
            }
        }

        // A search that is still running wants the loop back at once, so the
        // next slice happens rather than waiting a minute for a finger. A
        // finger resting on the page wants it back when its own 800 ms is up,
        // which is what makes a long press a press.
        let wait = if park_now.is_some() {
            // A PARK ASKED FOR IN THIS PASS IS ACTED ON AT THE TOP OF THE
            // NEXT ONE, and a minute of waiting for a finger between the two
            // would be a minute of the reader looking at a page they have just
            // left. Nothing here is a poll: the loop comes straight round.
            0
        } else if v.search.running {
            0
        } else if wiki_fetch.busy() {
            100
        } else if let Some((_, due)) = scrub_held {
            // A held end button wants the loop back when its next page is due.
            let left = due.saturating_duration_since(Instant::now()).as_millis() as i32;
            left.max(1)
        } else if let Some((at, _)) = page_down {
            let gone = at.elapsed().as_millis();
            let left = view::LONG_PRESS_MS.saturating_sub(gone) as i32;
            left.max(1)
        } else if following {
            AUTO_ROTATE_WAIT_MS
        } else {
            IDLE_WAIT_MS
        };
        // Keep the visible gauge live even with orientation locked. Hidden
        // bars retain the long idle wait and do no battery polling.
        let wait = if settings.bars { wait.min(5_000) } else { wait };
        // SLINT'S OWN TIMERS ARE RUN HERE (23 September 2026). This loop
        // draws for itself and had never called update_timers_and_animations,
        // so the zero-delay single shot Slint queues whenever a window
        // property changes never fired, stayed pending for good, and made
        // every pass "not quiet: a slint timer is pending". The book held the
        // idle work lock for as long as it was open and never slept behind
        // the screen. Anything still due later bounds the wait instead.
        slint::platform::update_timers_and_animations();
        let wait = match slint::platform::duration_until_next_timer_update() {
            Some(next) => wait.min(next.as_millis().min(i32::MAX as u128) as i32),
            None => wait,
        };
        let wait = typography_due.map_or(wait, |at| wait.min(at.saturating_duration_since(Instant::now()).as_millis().max(1) as i32));
        let quiet = typography_due.is_none() && park_now.is_none() && !dirty && !v.search.running
            && !wiki_fetch.busy() && scrub_held.is_none() && page_down.is_none()
            && !slint::platform::WindowAdapter::window(window.as_ref()).has_active_animations()
            && slint::platform::duration_until_next_timer_update().is_none();
        // WHY THIS READER IS NOT QUIET, said at most once a minute.
        //
        // The work lock is what stops libra2-powerd suspending behind the
        // screen, and a reader that is never quiet holds it for ever and
        // silently disables transparent idle for the app it matters most in.
        // On the bench, 22 September 2026, this reader held the lock through
        // ninety seconds of an untouched device and nothing said why. One
        // line naming the first condition that is false is the difference
        // between a five minute answer and a build cycle per guess.
        if !quiet && not_quiet_said.elapsed() >= Duration::from_secs(60) {
            not_quiet_said = Instant::now();
            let why = if park_now.is_some() { "a park is due" }
                else if dirty { "the page is dirty" }
                else if v.search.running { "a search is running" }
                else if wiki_fetch.busy() { "a wiki fetch is busy" }
                else if scrub_held.is_some() { "an end button is held" }
                else if page_down.is_some() { "a page key is down" }
                else if slint::platform::WindowAdapter::window(window.as_ref())
                    .has_active_animations() { "an animation is running" }
                else { "a slint timer is pending" };
            say!("libra2-reader: not quiet, so the idle work lock stays held and this device will not suspend behind the screen: {why}");
        }
        if let Err(error) = idle_work.wait(quiet, || inputs.wait(&[], wait)) {
            say!("libra2-reader: lost idle work ownership: {error}");
            return 1;
        }
    }

    // --- the way out -------------------------------------------------------
    //
    // THE PARK'S OWN ORDER, WITH THE PROCESS ENDING AFTER THE BOOKKEEPING
    // (round 37). The position first, while the engine is still open; the
    // sitting (round 79, so Home's card counts it); then the
    // panel, really closed, because the driver's explicit-update latch
    // releases when the LAST opener of /dev/fb0 closes it and the launcher
    // otherwise gets a panel frozen on this page (libra2-ui/src/panel.rs has the field
    // measurement of exactly that failure); and then everything else, while
    // the launcher is already drawing.
    //
    // An exit is rarer than a park - a resident reader parks, and this is the
    // path for a reader nobody started, a stop signal, or an error - and it is
    // the same order for the same reason rather than a second answer.
    let mut order = hold::Order::new();
    // THE SECOND LAYOUT FIRST (round 58c), for the park's own reason: the
    // front document owns this book's cache file and is about to write it, and
    // the two must never be alive around that write.
    doc.close_aside();
    v.other = turn::Other::NotYet;
    order.did(hold::Step::Position);
    book::remember(&mut doc, &book_path, settings.bars, v.relayout_ms);

    // The sitting before the panel, for the park's reason (round 79).
    update_where(&mut v, &mut doc, &toc);
    order.did(hold::Step::Session);
    end_session(&mut settings, &book_speed, &reading, session_started, &book_path, &v);

    order.did(hold::Step::Panel);
    drop(panel);
    drop(inputs);
    // The hook goes here as well as in `Drop`, so the order is the order:
    // released before the launcher's first frame back, so that frame is drawn
    // on a device whose daemon is already counting again.
    hook.release();

    order.did(hold::Step::Face);
    write_face(&mut doc, &book_path, &win, &mut v, &data, &state, kind, Pictures::Never);
    order.did(hold::Step::OffFace);
    prerender_off_face(&data, &state, "on the way out of the book");
    order.did(hold::Step::Conf);
    save_conf(&conf_path, &settings);
    // ROUND 30. Closing a book is the other moment the next device is about to
    // be picked up, so it pushes whatever the clock says - and it does not
    // wait for the answer. The client is a child of this process; this process
    // is about to exit, so it is reparented to init and finishes on its own.
    // What that costs is the last-sync line, which this one push does not
    // update because nobody is left to collect it. What it buys is a Back that
    // gives the launcher its panel back at once.
    //
    // LAST, as it is on the park, so the two ways out are one order (round 37).
    order.did(hold::Step::Push);
    share_position(&mut syncer, &mut doc, &book_path, pages, true);
    report_order(&order, "exit");
    say!("libra2-reader: closed after {turns} page turn(s).");
    code
}

/// Say what the way out did and in what order, and say loudly when the order
/// is not the one round 37 settled.
///
/// It is in the log rather than in a comment because it is the only place the
/// rule can be checked on the device it matters on: `hold::Order` can be
/// walked by a test with no panel anywhere near it, and this is the same walk
/// over the run that actually happened.
fn report_order(order: &hold::Order, what: &str) {
    match order.panel_is_third() {
        Ok(()) => say!("libra2-reader: the {what} went: {}", order.line()),
        Err(why) => say!(
            "libra2-reader: WARNING: the {what} went: {}, and {why}",
            order.line()
        ),
    }
}

// ---------------------------------------------------------------------------
// round 30: reading progress shared

/// Send this device's position for the book that is open.
///
/// `forced` is a park or an exit, which push whatever the clock says: those
/// are the two moments the other device is about to be picked up, and a
/// minute's rate limit standing between a reader closing one reader and
/// opening another would be the one time this has to work and does not. A page
/// turn is not forced, and the caller has already asked
/// `Sync::due_on_turn`.
///
/// NOTHING HERE WAITS. The client is STARTED and the loop collects it; a push
/// that is still out when the next one is due keeps the slot and the newer
/// position goes at the next opportunity. `libra2-reader/src/sync.rs` says why at
/// length: five seconds is KOReader's own budget for one of these calls, and
/// five seconds is a very long time to answer no finger.
///
/// THE SIDECAR IS WRITTEN ON THE FORCED PATH AND ONLY THERE, and that is a
/// decision rather than an omission. It is a file on a vfat card, so a write
/// per page turn would be a card write per page turn on a class 4 card for the
/// benefit of a reader who is not, this second, in KOReader. A park and an
/// exit are exactly when they might be about to be.
///
/// Nothing here can fail in a way a reader hears about: every path says what
/// happened on stderr and carries on, because a book that would not close
/// because a server did not answer would be this round breaking the reader it
/// is meant to be helping.
fn share_position(
    syncer: &mut sync::Sync,
    doc: &mut crengine::Document<'_>,
    book: &Path,
    pages: u32,
    forced: bool,
) {
    let position = match doc.position() {
        Ok(p) => p.into_string(),
        Err(e) => {
            say!("libra2-reader: sync: the engine would not say where we are ({e})");
            return;
        }
    };
    let page = doc.current_page().unwrap_or(0) as usize;
    let total = pages as usize;
    if forced {
        // KOReader's own file for the same book, so that the reader beside
        // this one finds the page even on a device with no network and no
        // account at all.
        match doc.position_version() {
            Ok(version) => sync::sidecar_write(book, &position, page, total, version),
            Err(e) => say!("libra2-reader: sync: no position format supplied by engine ({e}); sidecar unchanged"),
        }
    }
    if syncer.start_push(book, &position, page, total) {
        say!("libra2-reader: sync: sending page {page} of {total}.");
    }
}

/// What a book opening asks of the two other readers this position can come
/// from, and the one question it may raise.
///
/// THE SERVER FIRST AND THE SIDECAR AFTER IT. When somebody is logged in, the
/// server is the fact: it is the only one of the two that knows about a device
/// that is not this one. The sidecar is asked when the server had nothing to
/// say - no account, no network, a book it has never heard of, or a position
/// this device is already at or past - which is exactly the case the sidecar
/// exists for: the KOReader on this same card, with nobody logged in anywhere.
///
/// At most ONE question reaches the glass, because a reader who has just
/// opened a book should be asked once or not at all.
fn open_sync(
    syncer: &mut sync::Sync,
    doc: &mut crengine::Document<'_>,
    book: &Path,
    pages: u32,
    v: &mut view::View,
) {
    let here = doc.position().map(|p| p.into_string()).unwrap_or_default();
    let page = doc.current_page().unwrap_or(0) as usize;
    let percent = kosync::percent_of(page, pages as usize);

    if let Some(remote) = syncer.pull(book) {
        let verdict = syncer.judge(book, &remote, &here, percent);
        say!(
            "libra2-reader: sync: the server has {:.1}% from {:?}: {verdict:?}",
            remote.percentage * 100.0,
            remote.device
        );
        if verdict == kosync::Pulled::Ahead {
            let device = if remote.device.trim().is_empty() {
                kosync::UNNAMED_DEVICE.to_string()
            } else {
                remote.device.clone()
            };
            v.sync_ask = ask_for(doc, &remote.progress, &device);
            if v.sync_ask.is_some() {
                return;
            }
        }
    }

    // The other reader on this same card.
    let Some(theirs) = sync::sidecar_ahead(book, &syncer.data) else { return };
    let Some(position) = theirs.xpointer else { return };
    if position == here {
        return;
    }
    if sync::load_book_in(&syncer.data, book).declined == position {
        say!("libra2-reader: sync: KOReader's page was already offered and declined.");
        return;
    }
    say!("libra2-reader: sync: KOReader's sidecar is newer than this reader's record.");
    v.sync_ask = ask_for(doc, &position, OTHER_READER);
}

/// What the sidecar's own page is called in the question.
///
/// The name of the OTHER PROGRAM and not of a device, because that is what it
/// is: the same reader, the same card, a different app. Round 25 put KOReader
/// on the card and My Apps has a tile for it, so this is a name a reader has
/// already met on this device.
const OTHER_READER: &str = "KOReader";

/// The question, with the other device's page resolved in THIS reader's own
/// layout.
///
/// A PAGE NUMBER AND NOT A PERCENTAGE. The server keeps both, and the
/// percentage is a number about somebody else's margins and font size; the
/// position is an xpointer, which this engine resolves to a page in the type
/// this reader is actually set to. `None` when it will not resolve, which is
/// an edition of the book that is not this one - and then no question is asked
/// at all rather than one naming a page that is not there.
fn ask_for(
    doc: &mut crengine::Document<'_>,
    position: &str,
    device: &str,
) -> Option<sheets::SyncAsk> {
    if position.is_empty() {
        return None;
    }
    let page = match doc.position_page(&crengine::Position::new(position.to_string())) {
        Ok(page) => page as usize,
        Err(e) => {
            say!(
                "libra2-reader: sync: the other device's position does not resolve in this                  copy of the book ({e}), so nothing is offered."
            );
            return None;
        }
    };
    Some(sheets::SyncAsk {
        position: position.to_string(),
        heading: kosync::ASK_HEADING.to_string(),
        body: kosync::ask_body(page, device),
    })
}

/// Fold this sitting into the book's record and the device's, and say what the
/// book's record now is.
///
/// Reader round 8 wrote this at the exit; round 9 calls it at every PARK as
/// well, and that is the safe half rather than the tidy one. A parked reader
/// can be taken down by the launcher's memory floor without running another
/// line of `run`, so a record still sitting in a local variable would go with
/// it. The cost is that a park and a resume are two sessions rather than one,
/// which is also the truth: the reader went Home.
///
/// A session that turned no page adds NOTHING and is not counted as a session,
/// which is what keeps a reader who opened a book to look at the cover out of
/// the average. A book that reaches its own last page is finished, and the
/// first time that happens the device's own count of finished books moves with
/// it - which is the donut on the statistics sheet and the one moment either
/// fact is knowable.
fn end_session(
    settings: &mut conf::Conf,
    at_open: &speed::Speed,
    reading: &speed::Speed,
    started: Option<u64>,
    book_path: &Path,
    v: &view::View,
) -> speed::Speed {
    if reading.pages == 0 {
        return *at_open;
    }
    let was_finished = at_open.finished;
    let mut book = session_over(at_open, reading);
    book.sessions = at_open.sessions + 1;
    book.finished = was_finished || (v.at.pages > 0 && v.at.page >= v.at.pages);
    store::save_speed(book_path, &book);
    if at_open.pages == 0 {
        settings.roll.books += 1;
    }
    if book.finished && !was_finished {
        settings.roll.finished += 1;
        say!("libra2-reader: this book is finished.");
    }
    let mut device = settings.speed;
    device.pages += reading.pages;
    device.seconds += reading.seconds;
    device.sessions += 1;
    settings.speed = device;
    // AND THE SITTING'S OWN LINE, round 22. The three counters above are a
    // total and a total has no date in it, so this is the only record that can
    // answer what Home's Reading Stats card asks. Appended after the two
    // records are folded, so a device that dies between them has counted the
    // reading once rather than twice.
    store::append_session(&speed::Session {
        started,
        pages: reading.pages,
        seconds: reading.seconds,
    });
    say!(
        "libra2-reader: this session read {} page(s) in {} second(s); this book has {} in \
         {}, and this device {} in {} over {} session(s)",
        reading.pages,
        reading.seconds,
        book.pages,
        book.seconds,
        device.pages,
        device.seconds,
        device.sessions
    );
    book
}

// ---------------------------------------------------------------------------
// the pieces

/// Which quarter turn each of the daemon's four words asks for.
///
/// `orient::Orientation::rotation` answers this for the LAUNCHER, which
/// follows the two portraits and holds what it has through the two landscapes,
/// because every page in ui/screens.slint is laid out on a fixed portrait.
/// This reader is the other case: the reading view has a landscape layout -
/// `screen_008` is stock's own and `libra2-ui/src/geom.rs` reproduces it - so all
/// four words mean something here. It is a different POLICY over the same
/// four words rather than a second copy of one, which is why it is a function
/// of this binary's and not a change to `libra2-ui/src/orient.rs`.
///
/// WHICH LANDSCAPE IS WHICH IS NOT VERIFIED, and it cannot be without the
/// device. The two portraits are the launcher's own measured pair (Cw90 and
/// Cw270, DEVIATIONS 5942), so the two landscapes are the other two quarter
/// turns and differ from each other by 180 degrees; which of `None` and
/// `Cw180` goes with `buttons-down` is the fact nobody has photographed. If it
/// is the wrong way round, a landscape page is upside down and swapping the
/// two lines below is the whole fix.
fn rotation_of(o: orient::Orientation) -> fb::Rotation {
    turn::sensor_rotation(o, libra2_ui::platform::native_portrait())
}

/// Lock orientation using the device's framebuffer geometry.
fn wanted_rotation(choice: conf::Rotate, now: fb::Rotation) -> fb::Rotation {
    turn::locked_rotation(choice, now, libra2_ui::platform::native_portrait())
}

/// The turn's own stamp: how long ago the orientation daemon wrote the file
/// this turn came from.
///
/// `duration_since` fails when the clock has gone backwards over the turn,
/// which is a stamp this program cannot make and says so. A turn the ROTATE
/// MENU asked for has no daemon write to measure from at all, and says that
/// rather than reporting a figure of nothing.
fn since_the_write(wrote: Option<std::time::SystemTime>) -> String {
    match wrote.and_then(|t| std::time::SystemTime::now().duration_since(t).ok()) {
        Some(d) => format!("{} ms from the daemon's write", d.as_millis()),
        None => "no daemon write to measure from".to_string(),
    }
}

/// Turn the panel, and everything that has to change shape with it.
///
/// # The two turns, and only one of them costs anything
///
/// `libra2-reader/src/turn.rs` carries the reasoning and the arithmetic; this is what
/// the reader does with it.
///
/// **A HALF TURN IS A REPAINT.** Cw90 and Cw270 both present this panel as
/// 1264 by 1680, so a reader who turns the device over is looking at the same
/// pagination through a different mapping: every line breaks where it broke
/// and the page in the surface is the page. The rotation moves, the whole
/// frame goes down turned, and the engine is not asked for anything at all.
/// Until round 58 this path paid a full relayout for a turn that cannot move a
/// line.
///
/// **A QUARTER TURN IS A REFLOW**, and it has to be: the engine's page size is
/// what decides where every line breaks, so a surface of another shape is a
/// different pagination, and crengine-ng has no way to lay out one page at a
/// new width without laying out the book. On Regime Change that is about 2.4
/// seconds (round 58 item 1's stamp), and it used to be 2.4 seconds of the old
/// page the old way up.
///
/// # What goes on the glass first (round 58 item 2)
///
/// The panel turns, the chrome is redrawn at the new shape, and **the page as
/// it stands is letterboxed into the new surface** with the reader's own marks
/// carried onto it, all inside the brief's 600 ms of the daemon's write. Then
/// the book is laid out again on this thread, and the real page replaces the
/// letterboxed one with NO SECOND FLASH: the panel was driven whole to paper a
/// moment ago, so there is nothing left to clear and a second GC16 is exactly
/// the double flash the round is about.
///
/// The position is kept across the reflow as an xpointer, which is a path into
/// the document tree and survives a reflow when a page number does not
/// (`docs/reader/round-2-binding.md` section 4). `turn::Order` records the
/// order it happens in and `turn::Order::kept_the_position` is the rule, so a
/// turn that has drifted says so in the log rather than in a comment.
///
/// # One draw, or two (round 58b item 3)
///
/// The letterboxed frame above is what a reader gets INSTEAD of the right page
/// when the right page cannot be had in time, and on a book whose relayout
/// fits inside `turn::ANSWER_MS` it is a frame nobody needs: the real page can
/// be on the glass inside the budget, so it is the only frame the turn draws.
/// The decision is `turn::draws`, and it is made from this book's own last
/// relayout out of its own sidecar rather than from a guess about long books.
/// A book this device has never turned is drawn twice and measures itself.
///
/// # A turn that arrives during a relayout (round 58b item 4)
///
/// The relayout runs on this thread, so for the seconds it takes the reader
/// looks at nothing. The orientation file is therefore looked at again at the
/// two moments when looking is free: before the engine is called, where a
/// second turn costs nothing to honour and the book is laid out ONCE for where
/// the device ended up, and after the relayout, where the page about to go
/// down belongs to a surface the reader has already turned away from and is
/// not drawn at all. Both are `turn::Step::Again` in the order, and the loop
/// inside this function is what goes round for the next orientation with no
/// poll to wait for.
///
/// # The stamp, round 58 item 1
///
/// `wrote` is when the orientation daemon wrote the file this turn came from,
/// which is the file's own mtime read at the poll. The line at the foot
/// carries TWO figures: the milliseconds from that write to the end of the
/// relayout, which is what a reader waited before this round, and the relayout
/// alone, which is what this program is responsible for. The line ABOVE it is
/// round 58 item 2's own: when the glass answered.
#[allow(clippy::too_many_arguments)]
fn turn_panel(
    panel: &mut fb::Framebuffer,
    want: fb::Rotation,
    window: &Rc<MinimalSoftwareWindow>,
    frame: &mut Vec<Rgb565Pixel>,
    surface: &mut page::Surface,
    pages_image: &mut view::Pages,
    doc: &mut crengine::Document<'_>,
    v: &mut view::View,
    win: &readerui::ReaderWindow,
    toc: &mut Vec<chapter::Entry>,
    wrote: Option<std::time::SystemTime>,
) -> Result<(usize, usize), String> {
    // WHAT THE DEVICE IS ASKING FOR, which is not always what this call was
    // asked for by the time the frame is down (round 58b item 4). The two are
    // the same on every ordinary turn and differ when the reader keeps turning
    // while this one is being answered.
    let mut want = want;
    let mut wrote = wrote;
    let mut wanted: turn::Wanted<fb::Rotation> = turn::Wanted::new();
    // THE SHAPE THE BOOK IS LAID OUT FOR, which is the surface's shape
    // everywhere except after a turn that gave itself up between the frame and
    // the engine: there the surface has changed shape and the book has not, so
    // the next turn is a reflow even when the two surfaces match.
    let mut laid_out_for = (v.w, v.h);
    loop {
        let was = (v.w, v.h);
        // The shape the panel is about to present, worked out BEFORE anything
        // is moved, because it is what decides which of the two turns this is.
        let (lw, lh) = want.logical_size(panel.xres, panel.yres);
        let mut order = turn::Order::new();

        if turn::kind(was, (lw, lh)) == turn::Kind::Repaint && laid_out_for == (lw, lh) {
            panel.rotation = want;
            order.did(turn::Step::Panel);
            // Nothing in the scene changed and nothing in the book did: only
            // the mapping from this surface onto the panel.
            // `Reason::Orientation` is GC16 over the whole panel, and
            // `draw_and_blit` sends the whole frame when the renderer reports
            // no damage, which is exactly this case. The debt a fused turn may
            // have left is still due first: no damage is what this arm expects
            // and not what it is entitled to.
            ensure_page(win, pages_image, surface, doc, v);
            let _ = draw_and_blit(
                window,
                panel,
                frame,
                lw,
                lh,
                refresh::Reason::Orientation,
                v.conf.dark,
            );
            order.did(turn::Step::Frame);
            say!(
                "libra2-reader: turned to a {lw}x{lh} surface, {} pages, {} and no relayout: a \
                 half turn is the same shape, so every line breaks where it broke",
                v.at.pages,
                since_the_write(wrote)
            );
            if let Err(e) = order.kept_the_position() {
                say!("libra2-reader: the turn's own order is wrong: {e} ({})", order.as_words());
            }
            return Ok((lw, lh));
        }

        // --- the reflow, and how many frames it is worth --------------------
        //
        // THE POSITION FIRST, and before a single buffer changes shape.
        let here = doc.position().map_err(|e| format!("the engine lost the position: {e}"))?;
        order.did(turn::Step::Position);
        let origin = origin_position(doc, v.origin, &here)?;

        // A prepared layout avoids reflow; either path presents only once.
        let cost = turn::Cost {
            waited_ms: waited_ms(wrote),
            relayout_ms: v.relayout_ms,
            other_layout_ready: v.other.ready_for((lw, lh)),
        };
        let draws = turn::draws(cost);

        panel.rotation = want;
        window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
        *frame = vec![Rgb565Pixel(0xffff); lw * lh];
        *surface = page::Surface::new(lw, lh);
        pages_image.resize(lw, lh);
        v.w = lw;
        v.h = lh;
        order.did(turn::Step::Panel);

        // Keep the existing physical page until the settled layout is ready.
        // A scaled old page followed by a second refresh looks like a zoom jump.
        // The only presentation below is the final full Orientation refresh.

        // --- the book, laid out again for the new shape ---------------------
        //
        // Measured on its own, so the figure is the one round 58 item 1 took
        // on Regime Change and the two are comparable.
        let laying = Instant::now();
        // ROUND 58b: the engine's own counters, put back to zero here so the
        // line at the foot says what THIS relayout did rather than what the
        // whole session has.
        let _ = doc.storage_traffic(true);
        let _ = doc.render_phases(true);
        // ROUND 58c: THE TURN THAT IS NOT A RELAYOUT.
        //
        // The second document is already laid out for this surface, so the two
        // trade places and nothing is set, parsed or formatted at all. The
        // document this turn LEAVES BEHIND is still laid out for the surface
        // it was showing, which is what makes the turn back a swap as well:
        // once both exist, every quarter turn of this book in either direction
        // is a position and one page for as long as the book is open.
        let swapped = if cost.other_layout_ready {
            match doc.swap_aside() {
                Ok(()) => true,
                // Loud, and the turn goes on as it did before this round: the
                // only way this fails is a second document that is not there,
                // and a reader who turned their device must get their page
                // either way.
                Err(e) => {
                    say!(
                        "libra2-reader: the other layout of this book would not come to the \
                         front ({e}), so this turn lays the book out instead."
                    );
                    v.other = turn::Other::NotYet;
                    false
                }
            }
        } else {
            false
        };
        if !swapped {
            doc.set_page_size(lw as u32, lh as u32)
                .map_err(|e| format!("the engine refused a {lw}x{lh} page: {e}"))?;
            // THE MARGINS COME BACK FROM THE RECORD AND NOT FROM THE TABLE,
            // which is reader round 5's change to this function: the Margins
            // slider adds an inset to round 4's measured box, so a turn that
            // reset it to the box would undo the reader's own setting halfway
            // through a book.
            let applied = v.book_type.resolve(&v.device_type, &v.fallback);
            let (ml, mt, mr, mb) =
                book::page_box(applied.margin_extra, applied.vertical, v.conf.bands(), lw, lh);
            doc.set_margins(ml, mt, mr, mb)
                .map_err(|e| format!("the engine refused the margins: {e}"))?;
        }
        // AND THIS IS THE LINE THAT COSTS THE SECONDS. `cre_page_count` calls
        // the engine's `checkRender`, and a page size or a margin that moved
        // has left the document unrendered, so this is where crengine lays the
        // whole book out. It is asked for HERE, in front of the position, so
        // the position goes back into the new pagination rather than
        // triggering it. After a swap it is free: that document was laid out
        // at idle and its page list is the one it already has.
        v.at.pages = doc.page_count().unwrap_or(0) as usize;
        laid_out_for = (lw, lh);
        order.did(turn::Step::Layout);
        if let Err(e) = doc.go_to_position(&here) {
            say!(
                "libra2-reader: the page moved in the turn and the engine could not find it \
                 again ({e}); the book is where the reflow left it."
            );
        }
        order.did(turn::Step::Back);
        surface.render(doc)?;
        let relayout = laying.elapsed().as_millis();
        // WHAT THE NEXT TURN OF THIS BOOK IS DECIDED ON (round 58b item 3),
        // kept in the view and written into the book's own sidecar with the
        // position, on the park or the close. It is the whole relayout and not
        // the engine call alone, because that is what a reader waits.
        //
        // NOT WRITTEN BY A SWAP (round 58c). A turn that traded two documents
        // over cost a page render, and recording that as this book's relayout
        // would tell a later turn on a device with no second layout that
        // Regime Change turns in thirty milliseconds. The figure is what the
        // ENGINE costs to lay THIS book out, so only a turn that made it pay
        // is allowed to measure it.
        if !swapped {
            v.relayout_ms = Some(relayout);
        }
        // AND WHAT THE OTHER LAYOUT IS NOW, which either way is the surface
        // this turn has just left. After a swap, the document left behind is
        // still laid out for it and a turn back is free. After a relayout, a
        // second document that exists is laid out for the shape the front is
        // now in, which is no use to anybody, and it owes one layout for the
        // other; the idle slot pays it.
        v.other = match (swapped, v.other.open()) {
            (true, _) => turn::Other::Ready(was),
            (false, true) => turn::Other::Owed(was),
            (false, false) => v.other,
        };
        let traffic = doc.storage_traffic(false).unwrap_or_default();
        let phases = doc.render_phases(false).unwrap_or_default();

        refresh_pagination(doc, v, toc, origin.as_ref());
        update_where(v, doc, toc);
        // EVERY PAGE NUMBER IN THE BOOK HAS JUST MOVED, and the annotations
        // carry one each. The xpointers are untouched, which is why they are
        // what the file keeps, so this is a re-resolve and not a loss.
        let pages = v.at.pages;
        let mut list = std::mem::take(&mut v.notes);
        resolve_notes(doc, &mut list, toc, pages);
        v.notes = list;
        // Prepare the scene, then check whether another orientation superseded
        // it before presenting any pixels to the panel.
        publish_page(win, pages_image, surface, doc, v);

        // ITEM 4, THE SECOND LOOK, and the reason it is HERE rather than after
        // the blit: the page about to go down is a page of a surface the
        // reader has already turned away from. Drawing it would cost a frame,
        // a flash, and the poll before anybody could turn back.
        if let Some((next, at)) = asked_for_now(v, panel.rotation) {
            wanted.asked(next);
            if let Some(next) = wanted.take(panel.rotation) {
                order.did(turn::Step::Again);
                say!(
                    "libra2-reader: turned to a {lw}x{lh} surface, {} pages, {} and {relayout} \
                     ms of relayout, and the device has turned again since, so this page is \
                     not drawn",
                    v.at.pages,
                    since_the_write(wrote)
                );
                if let Err(e) = order.kept_the_position() {
                    say!(
                        "libra2-reader: the turn's own order is wrong: {e} ({})",
                        order.as_words()
                    );
                }
                want = next;
                wrote = at;
                continue;
            }
        }

        let _ = draw_and_blit(
            window, panel, frame, lw, lh, refresh::Reason::Orientation, v.conf.dark,
        );
        order.did(turn::Step::Page);
        let (styles, rend, format, page_list) = phases.ms();
        say!(
            "libra2-reader: turned to a {lw}x{lh} surface, {} pages, {} and {relayout} ms of \
             {}, drawn {} with the settled page: {styles} ms of styles, {rend} ms of render methods, \
             {format} ms of formatter, {page_list} ms of pages, {} ms of storage ({} chunks \
             out, {} in)",
            v.at.pages,
            since_the_write(wrote),
            if swapped { "swapping to the other layout" } else { "relayout" },
            draws.as_str(),
            traffic.total_ms(),
            traffic.writes,
            traffic.reads
        );
        if let Err(e) = order.kept_the_position() {
            say!("libra2-reader: the turn's own order is wrong: {e} ({})", order.as_words());
        }
        return Ok((lw, lh));
    }
}

/// How long ago the orientation daemon wrote the file this turn came from, in
/// milliseconds, and 0 when there is no write to measure from.
///
/// 0 rather than a guess, and it is the safe direction: a turn the ROTATE MENU
/// asked for has no daemon write at all, and counting it as no time gone gives
/// the whole of [`turn::ANSWER_MS`] to a decision that is not being made
/// against a reader's own wait.
fn waited_ms(wrote: Option<std::time::SystemTime>) -> u128 {
    wrote
        .and_then(|t| std::time::SystemTime::now().duration_since(t).ok())
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// What the orientation daemon is asking for THIS INSTANT, when it is not what
/// the panel is already showing (round 58b item 4).
///
/// The look costs an `open`, a `read` and a `close` on fifteen bytes of tmpfs,
/// which is the poll's own cost and is nothing beside a relayout. It is taken
/// only while Auto rotate is the choice: a locked orientation is not following
/// the device and must not be turned by it.
///
/// The second value is the file's own mtime, which is what every figure in
/// this reader's turn log is measured from.
fn asked_for_now(
    v: &view::View,
    now: fb::Rotation,
) -> Option<(fb::Rotation, Option<std::time::SystemTime>)> {
    if v.conf.rotate != conf::Rotate::Auto {
        return None;
    }
    let path = orient::file_path();
    let path = Path::new(&path);
    match orient::read(path) {
        Ok(Some(o)) => {
            let r = rotation_of(o);
            if r == now {
                return None;
            }
            Some((r, std::fs::metadata(path).and_then(|m| m.modified()).ok()))
        }
        _ => None,
    }
}

/// Page numbers change after a reflow or a swap to another prepared layout.
/// Keep the return destination as a document position across that change.
fn origin_position(
    doc: &mut crengine::Document<'_>, origin: Option<usize>, here: &crengine::Position,
) -> Result<Option<crengine::Position>, String> {
    let Some(page) = origin else { return Ok(None) };
    let saved = doc.go_to_page(page as u32).and_then(|_| doc.position()).ok();
    doc.go_to_position(here).map_err(|e| format!("could not restore the reading position: {e}"))?;
    Ok(saved)
}

/// Refresh the header, contents, printed-page map and remembered search bands
/// from the active layout before any of them is drawn.
fn refresh_pagination(
    doc: &mut crengine::Document<'_>, v: &mut view::View,
    toc: &mut Vec<chapter::Entry>, origin: Option<&crengine::Position>,
) {
    let entries = doc.toc().unwrap_or_else(|e| {
        say!("libra2-reader: could not refresh contents after reflow: {e}");
        Vec::new()
    });
    *toc = entries.iter().map(|e| chapter::Entry {
        title: e.title.clone(), page: e.page as usize,
    }).collect();
    v.toc = entries.into_iter().map(|e| sheets::TocItem {
        title: e.title, depth: e.depth, page: e.page as usize,
        position: e.position.into_string(),
    }).collect();
    v.page_list = doc.page_list().unwrap_or_else(|e| {
        say!("libra2-reader: could not refresh printed pages after reflow: {e}");
        Vec::new()
    }).into_iter().map(|e| (e.label, e.page as usize)).collect();
    v.origin = origin.and_then(|at| doc.position_page(at).ok()).filter(|p| *p > 0).map(|p| p as usize);
    let pages = doc.page_count().unwrap_or(0) as usize;
    for result in &mut v.search.results {
        let page = doc.position_page(&crengine::Position::new(result.position.clone())).unwrap_or(0);
        result.chapter = chapter::locate(toc, page as usize, pages).title;
    }
}

/// Read where the engine is and put it in the view.
fn update_where(v: &mut view::View, doc: &mut crengine::Document<'_>, toc: &[chapter::Entry]) {
    v.at.page = doc.current_page().unwrap_or(1) as usize;
    v.at.pages = doc.page_count().unwrap_or(1) as usize;
    let at = chapter::locate(toc, v.at.page, v.at.pages);
    v.at.chapter = at.title;
    v.at.chapter_page = at.page;
    v.at.chapter_pages = at.pages;
    // THE COVER IS A PAGE THE ENGINE NAMES, not a page number: `fb-120134`'s
    // header reads `COVER · 1 OF 2` because the book's own table of contents
    // has an entry called Cover on page 1. So the cover state is "the chapter
    // this page is in is called Cover", which is also right for a book whose
    // cover spans two pages.
    v.at.cover = v.at.chapter.eq_ignore_ascii_case("cover");
}

/// Widen the page into an image, hand it to the window, and publish the rest.
fn publish_page(
    win: &readerui::ReaderWindow,
    pages_image: &mut view::Pages,
    surface: &page::Surface,
    doc: &mut crengine::Document<'_>,
    v: &mut view::View,
) {
    // WHERE THE READER'S OWN MARKS COME FROM, and why it is here rather than
    // at seven call sites: every one of them has just changed the page or the
    // list, and the rectangles a wash is painted on are the engine's answer
    // for the page SHOWING. Asking once, here, is what makes it impossible to
    // publish a page whose highlights are the last page's.
    view::prepare_dictionary(win, v);
    refresh_marks(doc, v);
    let rows = v.page_rows();
    publish_page_after_marks(win, pages_image, surface, v, rows);
}

/// The rest of [`publish_page`], for the one caller that has already asked the
/// engine where this page's marks are.
///
/// The page turn asks first, because whether this page carries a mark is one
/// of the four things that decide whether it can be fused, and it has to know
/// that before it knows which route it is on. Every other caller goes through
/// [`publish_page`] and never sees this.
///
/// `rows` is `View::page_rows`, passed rather than asked for again so that the
/// answer recorded here is the answer the turn made its decision on.
fn publish_page_after_marks(
    win: &readerui::ReaderWindow,
    pages_image: &mut view::Pages,
    surface: &page::Surface,
    v: &mut view::View,
    rows: (usize, usize),
) {
    let ops = view::page_ops(v);
    // WHAT THIS IMAGE WILL BE WORTH TO THE NEXT TURN. A bare turn composites
    // the band it damaged over whatever image the window is still holding, so
    // the next one is allowed to leave the image alone only if this one is
    // paper everywhere the bands are drawn. A page with a wash, a fold, a
    // photograph or a dark complement in it is not, and says so.
    let plain = ops.is_empty() && !v.bookmarked && !v.conf.dark;
    let held = (plain
        && fuse::margins_are_paper(surface.grey(), v.w, rows.0, rows.1))
    .then_some(rows);
    match pages_image.image_with_pictures(surface.grey(), &ops, v.bookmarked,
        if v.conf.dark { surface.pictures() } else { &[] }) {
        Ok(image) => {
            win.set_page(image);
            pages_image.took(held);
        }
        Err(e) => {
            // The window keeps the image it had, so what it is holding is
            // what it was holding: the debt is unchanged and is said here
            // rather than guessed at.
            pages_image.left_behind();
            say!("libra2-reader: the page would not go into an image: {e}");
        }
    }
    view::publish(win, v);
}

/// Pay the debt a fused turn left, if there is one.
///
/// A bare turn does not touch the `page` property, so the image the window is
/// holding is the page before it. Any route that renders the scene with
/// something else on it - a sheet, the bars, a wake, the shot's own
/// acknowledgement - would have that image composited under whatever it
/// damaged, so every such route calls this first and it is a no-op unless a
/// fused turn has been through.
fn ensure_page(
    win: &readerui::ReaderWindow,
    pages_image: &mut view::Pages,
    surface: &page::Surface,
    doc: &mut crengine::Document<'_>,
    v: &mut view::View,
) {
    if !pages_image.behind() {
        return;
    }
    publish_page(win, pages_image, surface, doc, v);
}

/// Ask the engine what page and what chapter every annotation is in.
///
/// Round 6 did this once at open, in line. Round 7 has two more moments that
/// need it: a record that has just been made, and a re-layout, which moves
/// every page number in the book while the xpointers stay exactly where they
/// were. It is a call per annotation, so it happens when the LAYOUT changes
/// and not when the page does.
fn resolve_notes(
    doc: &mut crengine::Document<'_>,
    list: &mut [notes::Annotation],
    toc: &[chapter::Entry],
    pages: usize,
) {
    for a in list.iter_mut() {
        let position = crengine::Position::new(a.start.clone());
        match doc.position_page(&position) {
            Ok(page) => {
                a.page = page as usize;
                a.chapter = chapter::locate(toc, a.page, pages).title;
            }
            Err(e) => say!(
                "libra2-reader: an annotation names a place this book no longer has ({e}); it \
                 is listed at the beginning."
            ),
        }
    }
}

/// How many pages either side of the one showing an annotation is asked about.
///
/// One, and it is not an arbitrary number: a highlight can start on this page
/// and end on the next, so the record whose own start resolves to the page
/// before this one can still have ink on it. Anything further away cannot, and
/// asking the engine about it would be a call per annotation per repaint for
/// a book somebody has marked up properly.
const MARKS_NEAR: usize = 1;

/// Ask the engine where every annotation near this page lands, and where the
/// live selection's own rectangles are.
///
/// A record whose position the book no longer has is reported once by
/// `rects_of` and then draws nothing, which is the same answer round 6 gives
/// when one will not resolve to a page.
fn refresh_marks(doc: &mut crengine::Document<'_>, v: &mut view::View) {
    v.page_marks.clear();
    v.bookmarked = false;
    let page = v.at.page;
    for i in 0..v.notes.len() {
        let a = &v.notes[i];
        if a.page.abs_diff(page) > MARKS_NEAR {
            continue;
        }
        // A BOOKMARK WASHES NOTHING. It marks a place and quotes no words, so
        // what it draws is the fold in the corner of the page it is on.
        if a.kind == notes::Kind::Bookmark {
            if a.page == page {
                v.bookmarked = true;
            }
            continue;
        }
        let (start, end) = (a.start.clone(), a.end.clone());
        let rects = rects_of(doc, &start, &end);
        if !rects.is_empty() {
            v.page_marks.push((i, rects));
        }
    }
    if let Some(m) = &mut v.mark {
        let (start, end) = (m.start.clone(), m.end.clone());
        m.rects = rects_of(doc, &start, &end);
    }
}

/// The rectangles one range covers on the page showing, in page pixels.
fn rects_of(doc: &mut crengine::Document<'_>, start: &str, end: &str) -> Vec<geom::Rect> {
    let a = crengine::Position::new(start.to_string());
    let b = crengine::Position::new(end.to_string());
    match doc.select(&a, &b) {
        Ok(rects) => rects
            .iter()
            .map(|r| geom::Rect {
                x: r.x.max(0) as usize,
                y: r.y.max(0) as usize,
                w: r.w.max(0) as usize,
                h: r.h.max(0) as usize,
            })
            .collect(),
        Err(e) => {
            say!("libra2-reader: the engine would not place a mark ({e}); it is not drawn.");
            Vec::new()
        }
    }
}

/// A page turn takes the selection with it.
///
/// The words are still there and the record, if one was made, is in the file;
/// what goes is the live selection, its popup and any question that was being
/// asked about it. A popup left standing over a page it is not about would be
/// a menu whose `Delete Annotation` deletes something the reader can no longer
/// see.
///
/// THE NOTE CARD GOES WITH IT, for the same reason and since round 12: it is a
/// card about a reference on the page that was showing, and this function is
/// called from every place that stops showing it - a turn, a jump, a re-layout
/// and the way out.
fn clear_selection(v: &mut view::View) {
    v.mark = None;
    v.popup = select::Popup::None;
    v.ask = None;
    v.note = None;
}

/// Which way a pointer event is going.
enum Pointer {
    Down,
    Move,
    Up,
}

/// One touch, as the scene wants it.
///
/// Dispatched into Slint rather than hit-tested in Rust, which is the whole
/// reason the chrome is a scene at all: every control's target is the element
/// that draws it, so a control cannot drift away from the box that takes its
/// press. `libra2-hittest/src/main.rs` drives these same three events at known points.
fn dispatch(window: &Rc<MinimalSoftwareWindow>, which: Pointer, x: usize, y: usize) {
    let position = slint::LogicalPosition::new(x as f32, y as f32);
    match which {
        Pointer::Down => {
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed {
                position,
                button: PointerEventButton::Left,
            });
        }
        Pointer::Move => window.dispatch_event(WindowEvent::PointerMoved { position }),
        Pointer::Up => {
            window.dispatch_event(WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            });
            window.dispatch_event(WindowEvent::PointerExited);
        }
    }
}

/// Render the scene and put what changed on the glass, in one update.
///
/// `main.rs`'s `draw_and_blit` without the two-tone zones: the reader has no
/// keyboard and no terminal, so every rectangle goes down with its greys. The
/// damage region is Slint's own, so a band that changed costs a band and a
/// page turn costs the page.
/// Put the frame this reader already has straight on the glass (round 14o
/// part B).
///
/// No render and no damage region: the whole panel, unconditionally, which is
/// what a wake is owed. It is `draw_and_blit`'s own `flashes() && !painted()`
/// arm with the render taken out of the middle, and the inversion is handled
/// the same way and for the same reason - the buffer holds the page the right
/// way up, Slint owns it under `ReusedBuffer` and is entitled to find its own
/// pixels in it, so dark mode inverts, blits and puts it back.
///
/// Returns the update marker, for a caller that wants to fence on it. Nothing
/// does today; the wake's own next frame is a finger away.
fn blit_last_frame(
    panel: &fb::Framebuffer,
    native: Option<&fb::Native>,
    frame: &mut Vec<Rgb565Pixel>,
    lw: usize,
    lh: usize,
    reason: refresh::Reason,
    inverted: bool,
) -> (Option<u32>, bool) {
    let refresh = refresh::for_reason(reason);
    let refresh = if inverted { refresh.inverted() } else { refresh };
    let mut copied = false;
    let marker = panel.paint(refresh, |paint| {
        // ROUND 14P PART A: ONE COPY WHEN THE PARK LEFT ONE.
        //
        // The buffer was rotated into this panel's layout at the park, dark
        // mode and all, so there is nothing to turn, nothing to widen and
        // nothing to invert: the whole press-time cost is one contiguous run.
        // The waveform is chosen above and is the same either way.
        if let Some(native) = native {
            copied = paint.frame_native(native);
        }
        if !copied {
            // No buffer, or one made for a panel that has moved since. The
            // rotated blit this arm always did, which is still a blit rather
            // than a render.
            if inverted {
                invert_frame(frame, lw, 0, 0, lw, lh);
            }
            paint.frame(frame, lw);
            if inverted {
                invert_frame(frame, lw, 0, 0, lw, lh);
            }
        }
    });
    (marker, copied)
}

fn draw_and_blit(
    window: &Rc<MinimalSoftwareWindow>,
    panel: &fb::Framebuffer,
    frame: &mut Vec<Rgb565Pixel>,
    lw: usize,
    lh: usize,
    reason: refresh::Reason,
    inverted: bool,
) -> Option<u32> {
    draw_and_blit_timed(window, panel, frame, lw, lh, reason, inverted).0
}

/// The same, with the three stamps a page turn's line asks for.
///
/// `(marker, composite, blit, owner)`. The composite is Slint's render of the
/// scene, the blit is what this process copies into the panel surface, and the
/// owner is everything else inside [`fb::Framebuffer::paint`]: the Update
/// across the socket, the copy the software TCON makes inside it, and the wait
/// for the marker. It is taken as the paint's whole cost less the two spans
/// measured inside it, so no moment of the paint is left out of all three.
///
/// Only the page turn calls this. Every other route through the reader goes
/// through [`draw_and_blit`] and drops the stamps, so no call site outside the
/// turn pays a format string for a line it does not print.
#[allow(clippy::too_many_arguments)]
fn draw_and_blit_timed(
    window: &Rc<MinimalSoftwareWindow>,
    panel: &fb::Framebuffer,
    frame: &mut Vec<Rgb565Pixel>,
    lw: usize,
    lh: usize,
    reason: refresh::Reason,
    inverted: bool,
) -> (Option<u32>, Duration, Duration, Duration) {
    // DARK MODE IS TWO THINGS AND THIS IS BOTH OF THEM (reader round 8): the
    // frame goes down complemented, and the panel is asked for the eclipse
    // waveform that suits an inverted page. `libra2-reader/src/dark.rs` carries the
    // arithmetic and `libra2-ui/src/refresh.rs` carries the two waveform numbers.
    let refresh = refresh::for_reason(reason);
    let refresh = if inverted { refresh.inverted() } else { refresh };
    let mut composite = Duration::ZERO;
    let mut blit = Duration::ZERO;
    let painted = Instant::now();
    let marker = panel.paint(refresh, |paint| {
        // THE COMPLEMENT RIDES IN THE BLIT NOW (the reader performance round).
        // This used to be three passes over the damaged box - invert it in the
        // frame, blit, invert it back - and the two extra ones existed only
        // because the renderer owns that buffer under `ReusedBuffer` and is
        // entitled to find its own frame in it. The blit already touches every
        // pixel it has anything to do to, so the complement goes there and the
        // renderer's buffer is never written to at all. The pixels on the glass
        // are the same pixels: `libra2-ui/src/fb.rs` holds the two routes
        // together byte for byte.
        paint.complemented(if inverted { twotone::Ink::Inverted } else { twotone::Ink::Normal });
        window.request_redraw();
        window.draw_if_needed(|renderer| {
            let drawing = Instant::now();
            let region = renderer.render(&mut frame[..], lw);
            composite += drawing.elapsed();
            let rects: Vec<(usize, usize, usize, usize)> = region
                .iter()
                .filter_map(|(origin, size)| {
                    let x0 = origin.x.max(0) as usize;
                    let y0 = origin.y.max(0) as usize;
                    if x0 >= lw || y0 >= lh {
                        return None;
                    }
                    Some((x0, y0, (size.width as usize).min(lw - x0), (size.height as usize).min(lh - y0)))
                })
                .collect();
            // A full update copies the complete frame below, even when Slint
            // reports only partial damage. An image clear has made all other
            // framebuffer pixels white, while Slint still owns its intact frame.
            if refresh.flashes() {
                return;
            }
            // AND THE UNION IS NO LONGER NEEDED. It existed because two damage
            // rectangles that overlap would have had their intersection
            // inverted twice, which is not at all; a complement applied as each
            // pixel is written cannot reach one pixel twice, whatever the
            // rectangles do. `dark::union` keeps its own tests, which is where
            // the rule now lives: this was its only caller.
            let blitting = Instant::now();
            for (x, y, w, h) in &rects {
                paint.rect_quantised(frame, lw, *x, *y, *w, *h, twotone::Quantise::Off);
            }
            blit += blitting.elapsed();
        });
        // A PAINT THAT WAS GOING TO FLASH MUST REACH THE GLASS, which is
        // main.rs's own line and its own reason: the renderer can report no
        // damage for a frame it has already drawn, and a scope that painted
        // nothing sends nothing.
        if refresh.flashes() {
            let blitting = Instant::now();
            paint.frame(frame, lw);
            blit += blitting.elapsed();
        }
    });
    // Everything the paint cost that was not this process's own two passes:
    // the Update, the owner's copy and the reply. Saturating because the two
    // spans are read off the same clock as the whole and a monotonic clock
    // that went backwards would otherwise panic in a release build.
    let owner = painted.elapsed().saturating_sub(composite + blit);
    (marker, composite, blit, owner)
}

/// What one fused paint cost, and whether it was allowed to happen.
struct FusedPaint {
    /// The one pass: the levels and the widen together, which is what the turn
    /// line's `greys` span has always been.
    greys: Duration,
    /// Slint's own render, which on a bare turn is the band items it damaged
    /// and nothing else.
    composite: Duration,
    blit: Duration,
    owner: Duration,
    /// False when the renderer damaged the page's own rows, in which case
    /// nothing was fused, nothing was painted and no update was sent.
    fused: bool,
    /// The rectangle that reached them, for the line that says so.
    strayed: Option<(usize, usize, usize, usize)>,
}

/// A BARE PAGE TURN: the band Slint damaged, the page in one pass, one update.
///
/// [`draw_and_blit_timed`]'s shape with the page taken out of the scene. The
/// caller has already decided that the only pixels Slint owns on this frame
/// are the running head, the footer and the progress rule, all three of them
/// in the page's own margin, and has NOT touched the window's `page` property
/// - so the image is not damaged, the renderer composites the bands alone, and
/// this writes the box itself straight from the engine's buffer through
/// `grey::FUSED`.
///
/// # The order, and why it is this way round
///
/// The render goes first and the fused pass second, because the rectangles the
/// renderer reports are the one thing this route has to check before it writes
/// anything: a rectangle that reaches the page's own rows means something is
/// drawn over the page that the caller did not know about, and a fused pass
/// would put the page over the top of it. So the rectangles are read, the
/// route gives itself up if any of them strays, and the caller draws the turn
/// the long way round.
///
/// # What reaches the panel
///
/// The page's rows in one blit and the damaged bands in one each, which is
/// less than the whole surface today's route sends; the update over their
/// union is the same one update either way. A paint that was going to flash
/// sends the whole frame, exactly as it does on every other route, because a
/// flash is owed the panel whatever the damage was.
///
/// No `Paint::complemented`: `View::bare` requires light mode, so the ink is
/// `Ink::Normal`, which is what a paint opens with.
#[allow(clippy::too_many_arguments)]
fn draw_and_blit_fused(
    window: &Rc<MinimalSoftwareWindow>,
    panel: &fb::Framebuffer,
    frame: &mut Vec<Rgb565Pixel>,
    surface: &mut page::Surface,
    lw: usize,
    lh: usize,
    reason: refresh::Reason,
    rows: (usize, usize),
) -> FusedPaint {
    let (top, bottom) = rows;
    let refresh = refresh::for_reason(reason);
    let mut composite = Duration::ZERO;
    let mut blit = Duration::ZERO;
    let mut greys = Duration::ZERO;
    let mut strayed: Option<(usize, usize, usize, usize)> = None;
    let painted = Instant::now();
    // The marker is dropped: a bare turn does not fence on its own update, the
    // same as every other turn. A paint that fused nothing painted nothing,
    // and `Paint::finish` sends no update for a paint that painted nothing.
    let _ = panel.paint(refresh, |paint| {
        window.request_redraw();
        let mut rects: Vec<(usize, usize, usize, usize)> = Vec::new();
        window.draw_if_needed(|renderer| {
            let drawing = Instant::now();
            let region = renderer.render(&mut frame[..], lw);
            composite += drawing.elapsed();
            rects = region
                .iter()
                .filter_map(|(origin, size)| {
                    let x0 = origin.x.max(0) as usize;
                    let y0 = origin.y.max(0) as usize;
                    if x0 >= lw || y0 >= lh {
                        return None;
                    }
                    Some((
                        x0,
                        y0,
                        (size.width as usize).min(lw - x0),
                        (size.height as usize).min(lh - y0),
                    ))
                })
                .collect();
        });
        strayed = rects.iter().copied().find(|(_, y, _, h)| *y < bottom && y + h > top);
        if strayed.is_some() {
            return;
        }
        let fusing = Instant::now();
        surface.fuse_into(&mut frame[..], lw, top, bottom);
        greys = fusing.elapsed();
        let blitting = Instant::now();
        if refresh.flashes() {
            paint.frame(frame, lw);
        } else {
            paint.rect_quantised(frame, lw, 0, top, lw, bottom - top, twotone::Quantise::Off);
            for (x, y, w, h) in &rects {
                paint.rect_quantised(frame, lw, *x, *y, *w, *h, twotone::Quantise::Off);
            }
        }
        blit += blitting.elapsed();
    });
    // Everything the paint cost that was not this process's own three passes,
    // which is `draw_and_blit_timed`'s own arithmetic with the fused pass in
    // the subtraction beside the other two.
    let owner = painted.elapsed().saturating_sub(composite + blit + greys);
    FusedPaint { greys, composite, blit, owner, fused: strayed.is_none(), strayed }
}

/// PUBLISH THE PAGE, RENDER THE SCENE, PUT IT ON THE GLASS, and stamp the four
/// spans of a turn that is not fused.
///
/// `(greys, composite, blit, owner)`, which is the tail of
/// [`turnline::Spans`] less the engine's own stamp.
///
/// # THE GREYS SPAN IS STAMPED BEFORE THE DRAW, and that is the whole of this
/// function's reason to exist
///
/// Both arms that take this route used to read
/// `(levels + published.elapsed(), composite, blit, owner)`, with
/// `published.elapsed()` taken AFTER `draw_and_blit_timed` had returned, so
/// the widen's span swallowed the composite, the blit and the owner as well:
/// on 28 of the 49 turns of the bench of 18 September the five spans summed
/// 170 to 181 ms MORE than the total on their own line, and `greys` read as
/// the total less the engine on every one of them. The stamp is taken here,
/// before the draw, and handed on.
///
/// The widen is inside it because `publish_page_after_marks` asks
/// `view::Pages` for the image and that is the pass which writes the page's
/// levels out as three bytes each. The marks and the dictionary row are in the
/// same stamp because they are in the same call and neither is measurable
/// beside it.
#[allow(clippy::too_many_arguments)]
fn publish_and_blit_timed(
    window: &Rc<MinimalSoftwareWindow>,
    panel: &fb::Framebuffer,
    frame: &mut Vec<Rgb565Pixel>,
    win: &readerui::ReaderWindow,
    pages_image: &mut view::Pages,
    surface: &mut page::Surface,
    v: &mut view::View,
    rows: (usize, usize),
    lw: usize,
    lh: usize,
    reason: refresh::Reason,
    inverted: bool,
) -> (Duration, Duration, Duration, Duration) {
    let levels = surface.levels_now();
    let published = Instant::now();
    publish_page_after_marks(win, pages_image, surface, v, rows);
    let greys = levels + published.elapsed();
    let (_, composite, blit, owner) =
        draw_and_blit_timed(window, panel, frame, lw, lh, reason, inverted);
    (greys, composite, blit, owner)
}

/// One rectangle of the composited frame, complemented in place.
///
/// `dark::invert_rect` is the same walk over a `&mut [u16]` and is what the
/// tests drive; this is the four lines that cross a `Rgb565Pixel` slice into
/// it. The two are held together by `dark::invert_word` being the only place
/// the arithmetic lives.
fn invert_frame(
    frame: &mut [Rgb565Pixel],
    stride: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) {
    if stride == 0 {
        return;
    }
    let rows = frame.len() / stride;
    let x1 = (x + w).min(stride);
    let y1 = (y + h).min(rows);
    for row in y..y1 {
        let base = row * stride;
        for i in base + x..base + x1 {
            frame[i] = Rgb565Pixel(dark::invert_word(frame[i].0));
        }
    }
}

/// Turn a page and put it on the glass.
///
/// Entering or leaving an image page clears the whole panel. Text-only turns
/// use the configured periodic/chapter cadence, with the existing dark-mode cap.
/// First frames, orientation changes and contents jumps already clear the panel.
///
/// A TURN PUTS THE BARS AWAY, which is stock's own behaviour: `fb-114418` is
/// the frame after a turn from `fb-114501`.
#[allow(clippy::too_many_arguments)]
fn turn(
    doc: &mut crengine::Document<'_>,
    surface: &mut page::Surface,
    panel: &fb::Framebuffer,
    window: &Rc<MinimalSoftwareWindow>,
    frame: &mut Vec<Rgb565Pixel>,
    win: &readerui::ReaderWindow,
    pages_image: &mut view::Pages,
    v: &mut view::View,
    toc: &[chapter::Entry],
    which: book::Turn,
    turns: &mut u32,
    lw: usize,
    lh: usize,
    settings: &mut conf::Conf,
) -> Result<(), String> {
    let started = Instant::now();
    if !book::turn(doc, which)? {
        // Not a fault and not a repaint: a thumb at the end of a book asking
        // for one more page must not make the panel flash.
        say!(
            "libra2-reader: already at the {} of the book.",
            match which {
                book::Turn::Forward => "end",
                book::Turn::Back => "beginning",
            }
        );
        return Ok(());
    }
    *turns += 1;
    // A turn hides the bars for this view. It does not change the saved
    // reader preference or write reader.conf on every page turn.
    if view::turn_hides_bars(settings) {
        v.conf.bars = false;
        v.panel = view::Panel::None;
    }
    v.drag = None;
    v.card = None;
    clear_selection(v);
    let chapter_was = v.at.chapter.clone();
    let previous_has_images = surface.has_images();
    // THE ENGINE FIRST, AND THE LEVELS AFTER THE DECISION (the fused turn).
    // A bare turn pays for the levels inside the one pass that also writes the
    // frame, so this half stops at the engine's own render and the buffer
    // carries the 256 levels the engine drew until one of the two routes below
    // finishes it. Nothing may read `surface.grey()` in between, and nothing
    // between here and there does.
    let engine = surface.draw_timed(doc)?;
    update_where(v, doc, toc);
    let chapter_changed = v.at.chapter != chapter_was;
    // THE MARKS BEFORE THE DECISION, because a wash or a fold is a pixel OF
    // the page and a page carrying one is not bare. `publish_page`'s own first
    // two lines, hoisted, so that both routes below start from the same
    // answer about this page.
    view::prepare_dictionary(win, v);
    refresh_marks(doc, v);
    // THE CADENCE IS THE READER'S OWN ROW NOW (reader round 8): `Refresh the
    // screen every:` is 1 to 10 pages or Chapter, and Dark Mode takes the
    // smaller of that and two. `libra2-reader/src/cadence.rs` holds both rules.
    let image_refresh = cadence::image_transition(previous_has_images, surface.has_images());
    let flash = image_refresh
        || cadence::flashes_at(*turns, settings.refresh, settings.dark, chapter_changed);
    let reason = if flash { refresh::Reason::ScreenChange } else { refresh::Reason::InPage };

    // IS THIS TURN THE ONE THAT CAN BE ONE PASS?
    //
    // Four things have to be true, and every one of them is asked rather than
    // assumed. The scene is nothing but the page and its two bands
    // (`View::bare`); the page has no photograph on it, because a photograph
    // keeps the panel's sixteen levels dithered and the fused table has the
    // body's eight; this page is paper everywhere outside the box the engine
    // was handed, because that margin is where the bands are drawn and the
    // fused pass does not write there; and the image the window is STILL
    // holding is paper there too, because the band items are composited over
    // it. `libra2-ui/src/fuse.rs` carries the whole of the argument.
    //
    // THE FOURTH IS NOT "THE IMAGE IS CURRENT", and until 18 September it was
    // asked as if it were: `left_behind` cleared what the window was holding
    // as well as saying the debt was owed, so a fused turn disqualified the
    // one straight after it and the tablet alternated, 21 fused of 49 turns.
    // A fused turn writes the FRAME, inside the page's own rows, and never
    // touches the image, so the margin of the image it leaves is the paper it
    // already was. `view::Pages` keeps the two facts apart now.
    let rows = v.page_rows();
    let bare = v.bare()
        && !settings.dark
        && !surface.has_images()
        // The page and the frame have to be the same shape for one index to
        // serve for both, which is every moment except the one between a
        // rotation and the relayout that follows it.
        && surface.grey().len() == lw * lh
        && fuse::margins_are_paper(surface.grey(), lw, rows.0, rows.1)
        && pages_image.holds_paper_outside(rows);
    let (greys, composite, blit, owner) = if bare {
        view::publish(win, v);
        let paint = draw_and_blit_fused(window, panel, frame, surface, lw, lh, reason, rows);
        if paint.fused {
            // The window's image is a page behind from here until something
            // that is not bare publishes one. `view::Pages` carries the debt
            // and `ensure_page` is what pays it. What is IN that image is
            // untouched, so the next turn may be bare as well.
            pages_image.left_behind();
            (paint.greys, paint.composite, paint.blit, paint.owner)
        } else {
            // THE RENDERER DAMAGED THE PAGE'S OWN BOX, which is the one thing
            // this route is not allowed to meet: something in the scene draws
            // over the page and this turn did not know about it. Nothing was
            // painted and nothing was fused, so the page goes on the glass the
            // way every page went on it before the fused turn existed.
            let (x, y, w, h) = paint.strayed.unwrap_or((0, 0, 0, 0));
            say!(
                "libra2-reader: a bare turn's own render damaged {w}x{h} at {x},{y}, which \
                 reaches the page's own rows {}..{}. Nothing was fused and nothing was \
                 painted, so this turn goes on the glass the way every turn did before the \
                 fused one.",
                rows.0,
                rows.1
            );
            publish_and_blit_timed(
                window, panel, frame, win, pages_image, surface, v, rows, lw, lh, reason,
                settings.dark,
            )
        }
    } else {
        // TODAY'S ROUTE, unchanged, and it is the same four lines as the arm
        // above: one function, so that a fix to the arithmetic of one of them
        // cannot leave the other holding the old one, which is exactly what
        // the bench caught on 18 September.
        publish_and_blit_timed(
            window, panel, frame, win, pages_image, surface, v, rows, lw, lh, reason,
            settings.dark,
        )
    };
    // WHERE THE TIME WENT, ON THE LINE THAT SAYS HOW MUCH THERE WAS. The
    // total was always here; what was not is that the engine is 26 to 40 ms of
    // it and the other two hundred are five passes over 2,628,288 pixels in
    // our own code. `libra2-reader/src/turnline.rs` owns the shape, and
    // `tools/remarkable2-reader-bench.py` reads it back off the journal.
    let spans = turnline::Spans { engine, greys, composite, blit, owner };
    say!(
        "libra2-reader: page {}, turn {turns}, {} ms to render and blit{} {}",
        v.at.page,
        started.elapsed().as_millis(),
        if image_refresh {
            " (flashed, image transition)".to_string()
        } else if flash {
            format!(" (flashed, every {})", settings.refresh.label())
        } else {
            // The engine's own share used to be said here and is now the
            // first of the five, so this arm adds nothing to the tail.
            String::new()
        },
        spans.tail(),
    );
    Ok(())
}

/// Lay the book out again at whatever the typography record now says, and put
/// the reader back where they were.
///
/// THE POSITION IS AN XPOINTER AND NOT A PAGE, which is the whole reason round
/// 2 chose one: a font size change moves every page boundary in the book, so a
/// page number is meaningless across it and a path into the document tree is
/// not (`docs/reader/round-2-binding.md` section 4). `PAGE P OF Q` and the
/// slider follow from the new page count, which is read back afterwards.
///
/// ONE PAGE UPDATE, and it is a FLASHING one. Every pixel of the page is
/// different after a re-layout, which is exactly what `Reason::ScreenChange`
/// means, and a partial update over a whole new page of text is what leaves
/// the ghosts this reader flashes every sixth turn to clear.
#[allow(clippy::too_many_arguments)]
fn retypeset(
    doc: &mut crengine::Document<'_>,
    surface: &mut page::Surface,
    panel: &fb::Framebuffer,
    window: &Rc<MinimalSoftwareWindow>,
    frame: &mut Vec<Rgb565Pixel>,
    win: &readerui::ReaderWindow,
    pages_image: &mut view::Pages,
    after_pane: &view::Panes,
    v: &mut view::View,
    toc: &mut Vec<chapter::Entry>,
    px_override: Option<u32>,
    lw: usize,
    lh: usize,
) -> Result<(), String> {
    let started = Instant::now();
    let here = doc.position().map_err(|e| format!("the engine lost the position: {e}"))?;
    let origin = origin_position(doc, v.origin, &here)?;
    let positioned = Instant::now();
    let _ = doc.render_phases(true);
    let _ = doc.storage_traffic(true);
    // The DRAFT while the Advanced sheet is open, so its AFTER pane shows the
    // page the reader is about to get; this book's own record otherwise.
    let record = if v.panel.drafting() { v.draft.clone() } else { v.book_type.clone() };
    let applied = record.resolve(&v.device_type, &v.fallback);
    book::apply(doc, &applied, px_override, lw, lh, v.conf.bands())?;
    let applied_at = Instant::now();
    if let Err(e) = doc.go_to_position(&here) {
        say!(
            "libra2-reader: the page moved in the re-layout and the engine could not find it \
             again ({e}); the book is where the reflow left it."
        );
    }
    let restored = Instant::now();
    surface.render(doc)?;
    let rendered = Instant::now();
    refresh_pagination(doc, v, toc, origin.as_ref());
    let paginated = Instant::now();
    update_where(v, doc, toc);
    // AND THE OTHER LAYOUT OF THIS BOOK OWES ONE TOO (round 58c).
    //
    // THE FRONT ONE FIRST, which is the two lines above, because that is the
    // page a reader who has just moved a slider is looking at. The second
    // document is not thrown away and its settings are not applied here: it is
    // marked as owing a layout, and the idle slot lays it out again with
    // whatever the record says at that moment, which is the same set of
    // settings by construction. Between the two it reads `Owed`, which no turn
    // will swap to, so a reader who moves a slider and turns the device
    // straight afterwards gets the relayout this reader always gave them and
    // never a page in the last font.
    //
    // It is here rather than at fifteen call sites because this function is
    // the funnel every one of them goes through.
    v.other = v.other.went_stale();
    // EVERY PAGE NUMBER IN THE BOOK HAS JUST MOVED, and the annotations carry
    // one each. The xpointers are untouched, which is why they are what the
    // file keeps, so this is a re-resolve and not a loss.
    let pages = v.at.pages;
    let mut list = std::mem::take(&mut v.notes);
    resolve_notes(doc, &mut list, toc, pages);
    v.notes = list;
    let resolved = Instant::now();
    publish_page(win, pages_image, surface, doc, v);
    if v.panel.drafting() {
        win.set_after_pane(after_pane.crop_with_pictures(surface.grey(), lw, lh, if v.conf.dark { surface.pictures() } else { &[] }));
    }
    let _ = draw_and_blit(window, panel, frame, lw, lh, refresh::Reason::ScreenChange, v.conf.dark);
    let phases = doc.render_phases(false).unwrap_or_default();
    let (styles, methods, format, page_list) = phases.ms();
    let traffic = doc.storage_traffic(false).unwrap_or_default();
    say!(
        "libra2-reader: reflow storage: {}ms, {} writes, {} reads; resident={}KB",
        traffic.total_ms(), traffic.writes, traffic.reads, resident_now_kb()
    );
    say!("libra2-reader: reflow stages: position={}ms settings={}ms restore={}ms page={}ms maps={}ms notes={}ms draw={}ms; engine styles={}ms methods={}ms format={}ms pages={}ms",
        positioned.duration_since(started).as_millis(), applied_at.duration_since(positioned).as_millis(),
        restored.duration_since(applied_at).as_millis(), rendered.duration_since(restored).as_millis(),
        paginated.duration_since(rendered).as_millis(), resolved.duration_since(paginated).as_millis(),
        resolved.elapsed().as_millis(), styles, methods, format, page_list);
    say!(
        "libra2-reader: laid out again at {} px, leading {} %, page rows {} to {} ({} box), \
         page {} of {}, {} ms",
        book::font_pixels(applied.font_px, px_override),
        applied.spacing_percent,
        geom::Geom::new(lw, lh).box_head(v.conf.bands(), applied.vertical),
        geom::Geom::new(lw, lh).box_foot(v.conf.bands(), applied.vertical),
        applied.vertical.as_str(),
        v.at.page,
        v.at.pages,
        started.elapsed().as_millis()
    );
    Ok(())
}

/// Go to a page the slider asked for.
///
/// A slider jump keeps the bars visible and counts toward the refresh cadence.
/// Entering or leaving an image page always clears the panel.
#[allow(clippy::too_many_arguments)]
fn go_to(
    doc: &mut crengine::Document<'_>,
    surface: &mut page::Surface,
    panel: &fb::Framebuffer,
    window: &Rc<MinimalSoftwareWindow>,
    frame: &mut Vec<Rgb565Pixel>,
    win: &readerui::ReaderWindow,
    pages_image: &mut view::Pages,
    v: &mut view::View,
    toc: &[chapter::Entry],
    page: usize,
    turns: &mut u32,
    lw: usize,
    lh: usize,
) -> Result<(), String> {
    doc.go_to_page(page as u32)
        .map_err(|e| format!("the engine would not go to page {page}: {e}"))?;
    *turns += 1;
    v.card = None;
    clear_selection(v);
    let previous_has_images = surface.has_images();
    surface.render(doc)?;
    update_where(v, doc, toc);
    publish_page(win, pages_image, surface, doc, v);
    // The jump itself is a whole new page under a slider that is still up, so
    // it is the periodic clean's own reason when the cadence says so and an
    // in-page partial otherwise. A jump is never a chapter boundary for the
    // Chapter setting's purposes: it is one move and not a page turn.
    let image_refresh = cadence::image_transition(previous_has_images, surface.has_images());
    let reason = if image_refresh || cadence::flashes_at(*turns, v.conf.refresh, v.conf.dark, false) {
        refresh::Reason::ScreenChange
    } else {
        refresh::Reason::InPage
    };
    let _ = draw_and_blit(window, panel, frame, lw, lh, reason, v.conf.dark);
    say!("libra2-reader: jumped to page {} of {}{}", v.at.page, v.at.pages,
        if image_refresh { " (flashed, image transition)" } else { "" });
    Ok(())
}

/// Where the dictionary is installed, and the bench's way to point elsewhere.
///
/// `/usr/share/dict/wordnet` is where the image build puts the StarDict files
/// it converts WordNet into. An absent directory is not a failure: an image
/// built without the payload is a reader with no dictionary and everything
/// else working.
fn dict_dir() -> PathBuf {
    match std::env::var_os("LIBRA2_READER_DICT") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(dict::DICT_DIR),
    }
}

/// Where a reader's own dictionaries are, and the bench's way to point
/// elsewhere (round 54).
///
/// One folder each under `/mnt/onboard/dict`. An absent directory is the
/// ordinary state of a device nobody has copied a dictionary onto and says
/// nothing at all.
fn card_dict_dir() -> PathBuf {
    match std::env::var_os("LIBRA2_READER_DICTS") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(dict::CARD_DICT_DIR),
    }
}

/// The seconds since the epoch and the reader's own UTC offset, which is all
/// the annotations list needs to say `TODAY`.
///
/// The zone comes out of the launcher's own `home.conf`, exactly as the status
/// strip's clock does, so a note made today is dated today in the reader's own
/// place rather than in UTC.
fn clock_now() -> (i64, i32) {
    let home = read_home_preferences();
    let (zone, twenty_four) = conf::clock_prefs(&home);
    let mut page = clock::Page::new();
    page.chosen = zone;
    page.twenty_four = twenty_four;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    (now, page.offset(now))
}

/// Which page of the table of contents the reader's own entry is on, so the
/// sheet opens where they are rather than at the front of the book.
///
/// Stock does the same: `fb-114619` is page two of the table with `Chapter 10`
/// on it, and the reader was on page 109.
fn page_of_current(v: &view::View) -> usize {
    let per = v.geom().list_capacity();
    match v.toc_current() {
        Some(i) => sheets::page_of(i, per),
        None => 0,
    }
}

/// Look a word up and put the panel on the glass, or say why not.
///
/// `open_dictionary(word)` in the brief's own words. It never fails silently:
/// no dictionary, or a word that is not in any of them, both leave a line on
/// stderr and no panel, because a panel with nothing in it is worse than no
/// panel.
///
/// EVERY DICTIONARY ON THE SHELF (round 54), in the order the book's own
/// language puts them in, and every one that answers gets a page of the panel.
fn look_up(v: &mut view::View, dicts: &dict::Shelf, word: &str) {
    if !dicts.any_enabled() {
        say!(
            "libra2-reader: no dictionary is switched on, so {word:?} cannot be looked up. \
             Reading settings, Dictionaries."
        );
        dictionary_notice(v, word, "No dictionary is enabled. Open Reading settings, then Dictionaries.");
        return;
    }
    let answers = dicts.look_up(word, &v.book_language);
    if answers.is_empty() {
        say!("libra2-reader: {word:?} is in none of the dictionaries that are on.");
        dictionary_notice(v, word, "No definition found. Try another word, or Search Wikipedia.");
        return;
    }
    for answer in &answers {
        say!(
            "libra2-reader: {:?} -> {:?} in {:?}, {} sense(s)",
            answer.hit.asked,
            answer.hit.matched,
            answer.dictionary,
            answer.hit.definition.senses.len()
        );
    }
    v.dict = Some(view::Lookup { raw_lines: None, width: 0,
        answers: answers
            .into_iter()
            .map(|a| view::Entry {
                dictionary: a.dictionary,
                headword: a.hit.definition.headword.clone(),
                lines: sheets::hit_lines(&a.hit),
            })
            .collect(),
        page: 0,
    });
}

/// The word under a point on the page showing, or nothing.
///
/// `None` is the ordinary answer to a finger in a margin, between two lines or
/// on a page of pictures: the engine says so and this says so back, and the
/// reader's own act arm does nothing rather than selecting the nearest word to
/// somewhere the reader did not press.
fn word_at(doc: &mut crengine::Document<'_>, x: usize, y: usize) -> Option<crengine::Word> {
    match doc.word_at(x as u32, y as u32) {
        Ok(word) => word,
        Err(e) => {
            say!("libra2-reader: the engine would not look at {x},{y} ({e}).");
            None
        }
    }
}

/// The link under a point on the page showing, as `libra2-reader/src/links.rs` wants
/// it (reader round 12).
///
/// `None` is the ordinary answer to a finger on prose, in a margin or between
/// two lines: the engine says so and this says so back, and the tap goes on to
/// the zones. An ERROR is a different thing and is logged: the engine refusing
/// to look is not the same as there being nothing there.
fn link_at(doc: &mut crengine::Document<'_>, x: usize, y: usize) -> Option<links::Anchor> {
    match doc.link_at(x as u32, y as u32) {
        Ok(Some(link)) => Some(links::Anchor {
            href: link.href,
            role: link.role,
            superscript: link.superscript,
            chain: link
                .chain
                .into_iter()
                .map(|a| links::Node {
                    position: a.position.into_string(),
                    tag: a.tag,
                    role: a.role,
                    class: a.class,
                })
                .collect(),
        }),
        Ok(None) => None,
        Err(e) => {
            say!("libra2-reader: the engine would not look for a link at {x},{y} ({e}).");
            None
        }
    }
}

/// Put the card up over a footnote reference or over a link out of the book.
///
/// A NOTE'S WORDS COME FROM THE ENGINE and an address's come from the href, so
/// this is the one place either becomes lines. A note whose target renders no
/// text at all opens no card and says so: a card with nothing in it is worse
/// than no card, which is the dictionary panel's own rule.
fn open_note_card(
    doc: &mut crengine::Document<'_>,
    v: &mut view::View,
    anchor: &links::Anchor,
    kind: links::Kind,
) {
    let g = v.geom();
    let (text, target) = match kind {
        links::Kind::Away => (anchor.href.clone(), String::new()),
        _ => {
            let Some(block) = anchor.note_block() else { return };
            let at = crengine::Position::new(block.position.clone());
            match doc.position_text(&at) {
                Ok(text) => (text, block.position.clone()),
                Err(e) => {
                    say!("libra2-reader: the engine would not read that note ({e}).");
                    return;
                }
            }
        }
    };
    let lines = links::body(&g, &text);
    if lines.is_empty() {
        say!("libra2-reader: {} names nothing that can be read.", anchor.href);
        return;
    }
    say!(
        "libra2-reader: the note card: {} line(s), {} card(s)",
        lines.len(),
        sheets::pages(lines.len(), g.notecard_lines())
    );
    // The selection and the dictionary come off with it: the card stands over
    // the foot of the page, which is where the dictionary panel is, and two
    // boxes in one place is one too many.
    clear_selection(v);
    v.dict = None;
    v.note = Some(view::NoteCard { kind, lines, page: 0, target });
}

/// The text between two positions, for a selection that has been dragged.
fn range_text(doc: &mut crengine::Document<'_>, start: &str, end: &str) -> Option<String> {
    let a = crengine::Position::new(start.to_string());
    let b = crengine::Position::new(end.to_string());
    match doc.range_text(&a, &b) {
        Ok(text) => Some(text),
        Err(e) => {
            say!("libra2-reader: the engine would not quote that range ({e}).");
            None
        }
    }
}

/// A long press on the page: select the word under it, put the menu up, and
/// look the word up.
///
/// THE DICTIONARY OPENS WITH IT, which is what `fb-114806` draws: the panel is
/// under the popup in the same frame. Round 6 shipped the panel with a bench
/// hook for its only way in and said in as many words that a long press needed
/// `getNodeByPoint`; this is that call, and this is the wiring it was waiting
/// for.
fn press_and_hold(
    doc: &mut crengine::Document<'_>,
    v: &mut view::View,
    dicts: &dict::Shelf,
    x: usize,
    y: usize,
) -> bool {
    let Some(word) = word_at(doc, x, y) else {
        say!("libra2-reader: a long press at {x},{y}, which is not on a word.");
        return false;
    };
    let start = word.start.into_string();
    let end = word.end.into_string();
    let rects = rects_of(doc, &start, &end);
    if rects.is_empty() {
        say!("libra2-reader: {:?} is under the finger but not on this page.", word.text);
        return false;
    }
    say!(
        "libra2-reader: a long press at {x},{y}: {:?}, {} line(s)",
        word.text,
        rects.len()
    );
    v.mark = Some(select::Mark {
        start,
        end,
        text: word.text,
        rects,
        anchor: x,
        of: None,
    });
    v.popup = select::Popup::Selection;
    look_up_selection(v, dicts);
    true
}

/// Look up whatever is selected, which is the panel round 6 built.
///
/// The FIRST word of the selection, trimmed of the punctuation a sentence
/// leaves on it: a dictionary is a list of headwords and `tariffs,` is not one
/// of them. A selection of several words is looked up by its first, because
/// that is the word a reader who dragged from it asked about.
fn look_up_selection(v: &mut view::View, dicts: &dict::Shelf) {
    let Some(mark) = &v.mark else { return };
    let word = mark
        .text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_string();
    if word.is_empty() {
        v.dict = None;
        return;
    }
    look_up(v, dicts, &word);
}

/// Make an annotation out of what is selected and put it in the list.
///
/// The record's page and chapter are filled in here rather than by
/// `resolve_notes`, because the reader is looking at the page it is on and one
/// call into the engine is one call more than that is worth.
fn make_annotation(
    v: &mut view::View,
    kind: notes::Kind,
    note: String,
    now: i64,
) -> Option<usize> {
    let mark = v.mark.clone()?;
    if mark.start.is_empty() || mark.end.is_empty() {
        return None;
    }
    v.notes.push(notes::Annotation {
        kind,
        start: mark.start,
        end: mark.end,
        created: now,
        passage: mark.text,
        note,
        page: v.at.page,
        chapter: v.at.chapter.clone(),
    });
    Some(v.notes.len() - 1)
}

/// Write the annotations file, and say so if it will not write.
///
/// LOUD, and deliberately: this is the first thing this project keeps that a
/// reader would be upset to lose, so a highlight that did not reach the card
/// says so on the log rather than looking as if it did.
fn write_notes(book: &Path, v: &view::View) {
    match store::save_notes(book, &v.notes) {
        Ok(()) => say!(
            "libra2-reader: {} annotation(s) written to {}",
            v.notes.len(),
            store::notes_file_for(book).display()
        ),
        Err(e) => say!("libra2-reader: {e}. That annotation is only in memory."),
    }
}

/// Save whatever is in the note editor, over the annotation it belongs to or
/// as a new one, and put the editor away.
fn save_note(v: &mut view::View, book: &Path) {
    let Some(editor) = v.editor.take() else { return };
    let text = editor.text.trim().to_string();
    match editor.of {
        Some(i) if i < v.notes.len() => {
            v.notes[i].note = text;
            say!("libra2-reader: the note on {:?} is saved.", v.notes[i].passage);
        }
        _ => {
            // A NOTE IS A KIND OF ITS OWN, which is the file format's own
            // ruling: `kind` is what the reader MADE, and what they made here
            // is a note. A highlight that is given a note later stays a
            // highlight, which is why the branch above writes the field and
            // not the kind.
            let now = clock_now().0;
            match make_annotation(v, notes::Kind::Note, text, now) {
                Some(i) => say!(
                    "libra2-reader: a note on {:?}, {} in this book.",
                    v.notes[i].passage,
                    v.notes.len()
                ),
                None => say!("libra2-reader: there is nothing selected to note."),
            }
        }
    }
    write_notes(book, v);
    clear_selection(v);
}

/// Render the page the scrub preview is over and hand the card its image.
///
/// The engine is asked to go there, draw into a buffer of its own, and come
/// back, which costs one page turn and one render and no re-layout: the
/// pagination does not move, so `PAGE 90 OF 501` under the card names the page
/// the card is showing.
fn show_card(
    doc: &mut crengine::Document<'_>,
    grey: &mut [u8],
    card: &view::Card,
    win: &readerui::ReaderWindow,
    v: &mut view::View,
    lw: usize,
    lh: usize,
) -> Result<(), String> {
    let Some(want) = v.drag else {
        v.card = None;
        return Ok(());
    };
    if v.card == Some(want) {
        return Ok(());
    }
    let here = doc.current_page().map_err(|e| format!("the engine lost the page: {e}"))?;
    doc.go_to_page(want as u32)
        .map_err(|e| format!("the engine would not look at page {want}: {e}"))?;
    let drawn = doc.render_page(grey, lw);
    let pictures = if v.conf.dark { doc.page_image_rects().unwrap_or_default() } else { Vec::new() };
    // BACK FIRST, whatever the render did: a reader whose preview failed must
    // not be left on a page they were only looking at.
    doc.go_to_page(here)
        .map_err(|e| format!("the engine would not come back to page {here}: {e}"))?;
    drawn.map_err(|e| format!("the engine would not draw page {want}: {e}"))?;
    // The body's own eight levels here as well, for `page::Surface::render`'s
    // reason: this is the engine's page, drawn into a buffer of its own
    // because the reader is still showing another one. The scale below
    // resamples it, as any thumbnail does; what it resamples is the page as
    // the page is drawn.
    grey::quantise_body(grey);
    let pictures: Vec<_> = pictures.iter().map(|r| (r.x as usize, r.y as usize, r.w as usize, r.h as usize)).collect();
    dark::preserve_pictures(grey, lw, &pictures);
    win.set_card_page(card.scale(grey, lw, lh));
    v.card = Some(want);
    Ok(())
}

/// One step of the slider's end buttons: the card, one page along.
///
/// The card is opened at the page the reader is on when it is not up already,
/// which is what "open the card at the current page and step one page per tap"
/// asks for: the first press puts the card on the glass showing where a step
/// would land, and every press after it moves that by one. Clamped at both
/// ends of the book, so a held button stops rather than wrapping.
///
/// Returns true when something changed and the pass therefore owes a frame.
#[allow(clippy::too_many_arguments)]
fn step_scrub(
    doc: &mut crengine::Document<'_>,
    grey: &mut [u8],
    card: &view::Card,
    win: &readerui::ReaderWindow,
    v: &mut view::View,
    delta: i32,
    lw: usize,
    lh: usize,
) -> bool {
    let was_open = v.drag.is_some();
    let from = v.drag.unwrap_or(v.at.page);
    let want =
        (from as i64 + delta as i64).clamp(1, v.at.pages.max(1) as i64) as usize;
    if was_open && want == from {
        // An end of the book with the card already showing it. Nothing moved,
        // and a repaint of the same card is a repaint for nothing.
        return false;
    }
    v.drag = Some(want);
    if let Err(e) = show_card(doc, grey, card, win, v, lw, lh) {
        say!("libra2-reader: {e}");
    }
    true
}

/// Start a search: put the sentence on the glass and let the loop do the work.
fn start_search(v: &mut view::View) {
    let word = v.search.text.trim().to_string();
    if word.is_empty() {
        return;
    }
    v.search.text = word.clone();
    v.search.results.clear();
    v.search.page = 0;
    v.search.ran = false;
    v.search.running = true;
    say!("libra2-reader: searching this book for {word:?}");
}

/// How many matches one pass of the loop gathers.
///
/// Enough that a search of a whole book finishes in a handful of passes, and
/// few enough that a finger put on the glass mid-search is still read within a
/// blink. It is a slice size and not a cap: the search ends when the engine
/// says there is no further match, however many that took.
const SEARCH_SLICE: usize = 24;

/// One slice of a running search. `Ok(true)` means there is more to do.
fn search_slice(
    doc: &mut crengine::Document<'_>,
    v: &mut view::View,
    toc: &[chapter::Entry],
) -> Result<bool, String> {
    let needle = v.search.text.clone();
    for _ in 0..SEARCH_SLICE {
        let from = v.search.results.last().map(|m| crengine::Position::new(m.position.clone()));
        let found = doc
            .find(&needle, from.as_ref(), true)
            .map_err(|e| format!("the engine refused the search: {e}"))?;
        let Some(at) = found else { return Ok(false) };
        // A match that is not after the one before it would loop forever, and
        // the shim promises it cannot happen. Believed, and checked anyway.
        if v.search.results.last().map(|m| m.position.as_str()) == Some(at.as_str()) {
            return Err(format!(
                "the engine gave the same place twice for {needle:?}, at {}",
                at.as_str()
            ));
        }
        let page = doc.position_page(&at).map(|p| p as usize).unwrap_or(0);
        let passage = doc.position_text(&at).unwrap_or_default();
        v.search.results.push(sheets::Match {
            position: at.into_string(),
            chapter: chapter::locate(toc, page, v.at.pages).title,
            passage: sheets::snippet(&passage, &needle),
        });
    }
    Ok(true)
}

/// Go to a place named by an xpointer, which is what every row of every sheet
/// does.
///
/// `go_to` takes a page and this takes a position, and the difference is the
/// whole reason a position is what the sheets carry: a page number moves when
/// the type does and a path into the document tree does not
/// (`docs/reader/round-2-binding.md` section 4).
///
/// IT LEAVES `Back to page N` BEHIND, exactly as the slider's own jump does
/// (IMG_2498): a reader who taps a chapter and finds the wrong one wants the
/// page they were on, and the footer already knows how to offer it.
/// Where a jump is going, and which engine call takes it there.
///
/// One function serves both, because everything AFTER the call is the same:
/// the origin the `Back to page N` chip is made of, the render, the bands and
/// the flashing update. What differs is one line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Destination<'a> {
    /// An xpointer, which is what every row of every sheet carries and what a
    /// note's own place is.
    Position(&'a str),
    /// A link's own href, which is what a tap on the page carries. The engine
    /// resolves the id itself (`cre_go_to_link`), and it refuses anything that
    /// would leave this book.
    Link(&'a str),
}

#[allow(clippy::too_many_arguments)]
fn go_to_position(
    doc: &mut crengine::Document<'_>,
    surface: &mut page::Surface,
    panel: &fb::Framebuffer,
    window: &Rc<MinimalSoftwareWindow>,
    frame: &mut Vec<Rgb565Pixel>,
    win: &readerui::ReaderWindow,
    pages_image: &mut view::Pages,
    v: &mut view::View,
    toc: &[chapter::Entry],
    dest: Destination<'_>,
    turns: &mut u32,
    lw: usize,
    lh: usize,
) -> Result<(), String> {
    let was = v.at.page;
    let went = match dest {
        Destination::Position(position) => {
            doc.go_to_position(&crengine::Position::new(position.to_string()))
        }
        Destination::Link(href) => doc.go_to_link(href),
    };
    if let Err(e) = went {
        say!(
            "libra2-reader: that place is not in this book any more ({e}); the page has not \
             moved."
        );
    } else {
        v.origin = Some(was);
        *turns += 1;
    }
    clear_selection(v);
    surface.render(doc)?;
    update_where(v, doc, toc);
    publish_page(win, pages_image, surface, doc, v);
    // A SHEET CAME OFF AND A NEW PAGE WENT ON, which is every pixel of the
    // surface, so it is the flashing update by the same rule a re-layout is.
    let _ = draw_and_blit(window, panel, frame, lw, lh, refresh::Reason::ScreenChange, v.conf.dark);
    say!("libra2-reader: went to page {} of {}", v.at.page, v.at.pages);
    Ok(())
}

/// Whether the way through here may ask the engine for a picture (round 37).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pictures {
    /// The way IN. Anything this book still owes is rendered, once, after the
    /// first frame is on the glass.
    IfMissing,
    /// The way OUT. The facts are written and the engine is not asked for
    /// anything at all: the page has moved and a book's cover has not.
    Never,
}

/// The cover and the facts, for the launcher's sleep and powered-off faces
/// (round 17c part B2), and Home's own record for this book (round 21).
///
/// TWO DIRECTORIES SINCE ROUND 37. `data` is the card: `face.conf` and the
/// `.home` record go there, because they are the only record of which books a
/// reader has opened and a p1 flash must not take them. `cache` is p1:
/// `cover.pgm` and `<sha>.thumb.pgm` go there, because they are pictures this
/// engine can make again out of a book that has not changed. The powered-off
/// pre-render has been on p1 all along, for the same reason and one more of
/// its own: the halt reads it there by an absolute path.
///
/// AND A COVER IS RENDERED ONCE PER BOOK, EVER. Until this round both pictures
/// were rendered on the way out of every book, which is two engine calls and
/// 1.6 MB of synchronous writes to a card mounted `flush`, with the launcher
/// waiting for the panel. `face::wanted` is the question that replaced it, and
/// on the way out the answer is not even asked for.
#[allow(clippy::too_many_arguments)]
fn write_face(
    doc: &mut crengine::Document<'_>,
    book: &Path,
    win: &readerui::ReaderWindow,
    v: &mut view::View,
    data: &Path,
    cache: &Path,
    // ROUND 49: a book, or a document. A DOCUMENT LEAVES THE SHELL NOTHING.
    kind: openkind::Kind,
    pictures: Pictures,
) {
    // ROUND 49, AND IT IS THE WHOLE OF THE ROUND ON THIS SIDE.
    //
    // From the bench: "I opened a txt file in Reader and now it shows in Home
    // carousel, but it doesn't have a cover and is not really a book." Every
    // one of the four files below is the SHELL's - `face.conf` and `cover.pgm`
    // for the sleeping and powered-off faces, `<sha>.home` and
    // `<sha>.thumb.pgm` for Home's row and carousel - and a document belongs
    // in none of them.
    //
    // THE EARLY RETURN IS THE POINT: nothing is written, so the sleeping face
    // still shows the last BOOK's cover, or the splash, and Home's row is
    // still the books. What a document KEEPS is everything that is this app's
    // own - its position, its typography, its annotations, its reading record
    // and its share of the device total - because a reader who read for twenty
    // minutes read for twenty minutes.
    if !kind.keeps_shell_records() {
        say!(
            "libra2-reader: {} is a document, so no face, no Home record and no thumbnail \
             were written for it; the sleeping face is still the last book's",
            book.display()
        );
        // And the sheets' plate is what a document has: none. Said here rather
        // than left to a default, because this is the function that owns it.
        win.set_detail_cover(slint::Image::default());
        v.has_cover = false;
        return;
    }
    let digest = store::digest_of(book);
    let facts = face::Facts {
        path: book.display().to_string(),
        title: v.at.title.clone(),
        author: doc.author().unwrap_or_default(),
        percent: v.at.percent(),
        digest: digest.clone(),
    };
    let thumb_path = store::thumb_file_for_in(cache, book);

    // WHAT THIS BOOK STILL OWES, and on the way out it owes nothing by
    // construction. `last` is the book the cover on the disk is of, read out
    // of the face.conf that is already there.
    // ONE PARSER, and it is the launcher's, which is the module that reads
    // this file on the device: a second reader of `face.conf` written here
    // would be a second opinion about what `digest=` means.
    let last = match std::fs::read_to_string(face::face_path(data)) {
        Ok(text) => facecard::Facts::parse(&text).digest,
        Err(_) => String::new(),
    };
    let owed = match pictures {
        Pictures::IfMissing => face::wanted(cache, &thumb_path, &digest, &last),
        Pictures::Never => face::Wanted::default(),
    };

    // ONE ENGINE CALL PER PICTURE AND NOT ONE PER WAY THROUGH. The thumbnail
    // is a SECOND, SMALLER call rather than a scaling of the cover, and the
    // reason is that this reader has no resampler: the engine already fits a
    // cover to a box, where a box filter written here would be a second thing
    // deciding what a cover looks like. Both calls happen after the first
    // frame is on the glass, so neither is in the number the probe takes.
    let cover = if owed.cover { ask_engine_for_cover(doc, face::COVER_W, face::COVER_H) } else { None };
    let thumb = if owed.thumb { ask_engine_for_cover(doc, face::THUMB_W, face::THUMB_H) } else { None };

    let said = face::write(data, cache, &facts, as_cover(owed.cover, &cover));
    for line in said {
        say!("libra2-reader: {line}");
    }
    match (&cover, owed.cover) {
        (Some(grey), _) => say!(
            "libra2-reader: wrote {}x{} of cover into the cache and {} at {} per cent",
            grey.width(),
            grey.height(),
            face::FACE_FILE,
            facts.percent
        ),
        (None, false) => say!(
            "libra2-reader: the cover in the cache is already this book's, so nothing was \
             rendered; {} says {} per cent",
            face::FACE_FILE,
            facts.percent
        ),
        (None, true) => {}
    }

    // AND HOME'S OWN RECORD FOR THIS BOOK (round 21). The two go in together
    // and the pair is per book, which is what separates them from the two
    // files above: those describe the LAST book and Home shows four.
    store::save_home_in(data, cache, book, &facts, as_cover(owed.thumb, &thumb));

    // AND THE SHEETS' OWN PLATE, off the same picture (round 36).
    //
    // The bench: "Reading stats does not render the cover, just a blank
    // placeholder". `has_cover` was declared in reader round 8 and never set
    // by anything but the preview harness, and `detail-cover` was never handed
    // an image at all, so both sheets drew an empty box with a grey line round
    // it since the day they shipped.
    //
    // ROUND 37: IT COMES OFF THE PLATE ON THE DISK when there is one, and only
    // off a fresh render when there is not. The file IS the plate - the cover
    // fitted and centred on paper at 256 by 339 - so a second open reads
    // 87 kB instead of asking the engine, and the sheets show the same picture
    // either way. There is only one thing to do on the way out, which is
    // nothing: the plate on the window is already this book's.
    if pictures == Pictures::IfMissing {
        let plate = match &thumb {
            Some(g) => match face::plate(face::THUMB_W, face::THUMB_H, g.width(), g.height(), g.pixels()) {
                Ok(px) => Some(px),
                Err(e) => {
                    say!("libra2-reader: the cover would not fit the sheets' plate: {e}");
                    None
                }
            },
            None if !owed.thumb => read_plate(&thumb_path),
            None => None,
        };
        // Widened by `view::Thumb::image`, which is the same call the preview
        // harness makes: one place decides what a grey plate becomes, so what
        // a shot shows and what the device draws are one picture.
        match plate.map(|px| view::Thumb::image(&px, face::THUMB_W as usize, face::THUMB_H as usize)) {
            Some(Ok(image)) => {
                win.set_detail_cover(image);
                v.has_cover = true;
            }
            Some(Err(e)) => {
                say!("libra2-reader: the cover would not go into an image: {e}");
                win.set_detail_cover(slint::Image::default());
                v.has_cover = false;
            }
            None => {
                win.set_detail_cover(slint::Image::default());
                v.has_cover = false;
            }
        }
    }

    say!(
        "libra2-reader: Home's record for this book is {} at {} per cent, {}",
        store::home_file_for_in(data, book).display(),
        facts.percent,
        match (owed.thumb, thumb.is_some()) {
            (false, _) => "with the thumbnail it already had",
            (true, true) => "with a thumbnail",
            (true, false) => "with no thumbnail",
        }
    );
}

/// The engine's answer for a cover at one size, or none with a line saying why.
fn ask_engine_for_cover(
    doc: &mut crengine::Document<'_>,
    w: u32,
    h: u32,
) -> Option<crengine::Grey> {
    match doc.cover(w, h) {
        Ok(Some(grey)) => Some(grey),
        Ok(None) => {
            say!(
                "libra2-reader: this book has no cover, so the sleep face gets the title and \
                 the author and no picture."
            );
            None
        }
        Err(e) => {
            say!("libra2-reader: the engine would not give the cover ({e}).");
            None
        }
    }
}

/// Which of `face::Cover`'s three answers this is.
///
/// `asked` is whether the engine was asked at all, and it is the whole of the
/// difference between "this book has no artwork, so take the last one's
/// picture away" and "nothing was asked, so leave the picture exactly where
/// it is" (round 37).
fn as_cover<'a>(asked: bool, grey: &'a Option<crengine::Grey>) -> face::Cover<'a> {
    match (asked, grey) {
        (false, _) => face::Cover::Kept,
        (true, Some(g)) => face::Cover::Rendered(g.width(), g.height(), g.pixels()),
        (true, None) => face::Cover::Absent,
    }
}

/// This book's plate for the two sheets, read back off the disk.
///
/// ROUND 39B: THE FILE IS THE JACKET AND THE SHEETS WANT A PLATE. Until this
/// round `<sha>.thumb.pgm` was the cover already centred on paper at 256 by
/// 339, so this was a read and a header check; the file now carries the jacket
/// at its own size, because Home's row, the carousel and My Library's grid all
/// hug it. The sheets are NOT part of that round - their box is a measured 256
/// by 339 in `ui/reader.slint` and stock's own detail card has the same fixed
/// plate - so the centring that used to be in the file happens here instead,
/// through `face::plate`, which is the very call the fresh-render path above
/// makes. One rule for the sheets' picture, whichever way it arrived.
///
/// A jacket bigger than the plate in either axis is refused by `face::plate`
/// and reported: it would mean something wrote a thumbnail the engine was never
/// asked for at this size.
///
/// `None` is one line in the log and the library's own paper plate on the two
/// sheets, which is what a book with no artwork draws.
fn read_plate(path: &Path) -> Option<Vec<u8>> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            say!("libra2-reader: cannot read {}: {e}", path.display());
            return None;
        }
    };
    match facecard::read_pgm(&bytes) {
        Ok(g) => match face::plate(
            facecard::THUMB_W as u32,
            facecard::THUMB_H as u32,
            g.w as u32,
            g.h as u32,
            &g.px,
        ) {
            Ok(px) => Some(px),
            Err(e) => {
                say!(
                    "libra2-reader: {} will not go on the sheets' plate: {e}",
                    path.display()
                );
                None
            }
        },
        Err(e) => {
            say!("libra2-reader: {} is not a picture this can read: {e}", path.display());
            None
        }
    }
}

/// What the gauge says, in the launcher's own two words.
///
/// The launcher's `face_power` in the one shape this reader needs it: e-ink
/// holds its last frame with no power, so the number on a powered-off face is
/// a reading from the moment the device stopped and not a live one.
fn face_power() -> facecard::Power {
    let Some((_dir, b)) = sysfs::find_battery(Path::new(sysfs::POWER_SUPPLY)) else {
        return facecard::Power::Unknown;
    };
    facecard::Power::from_battery(b.display_capacity(), b.status.as_deref())
}

/// Compose the powered-off face, if the one on the disk is not this book's
/// already (round 37).
///
/// THE READER MAKES IT AND THE LAUNCHER CHECKS IT. Until this round the
/// launcher composed it on the way back from every app, and on the way back
/// from a book that was always: this reader rewrites `face.conf` every time
/// because the percentage has moved. So the launcher read a 1.5 MB cover off
/// the card, composed 1264 by 1680 and wrote 2 MB, with a finger waiting on
/// the glass and the home screen not yet drawn.
///
/// It is made HERE, at the two moments this process has time: after the first
/// frame is on the glass, and after the panel has been handed back. The record
/// `prerender` writes beside it is what lets the launcher answer the same
/// question with two small file reads.
///
/// Both composition choices come from the launcher's `home.conf`; the shared
/// face module keeps its parser in agreement with the preference store.
fn prerender_off_face(data: &Path, cache: &Path, why: &str) {
    let options = facecard::Options::read(Path::new(facecard::HOME_CONF));
    if facecard::off_face_is_current(data, cache, options) {
        return;
    }
    let said = facecard::prerender(data, cache, options, face_power());
    say!("libra2-reader: face: {why}: {said}");
}

/// Write `reader.conf`, whole and then renamed into place.
fn save_conf(path: &Path, settings: &conf::Conf) {
    if let Some(dir) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(dir) {
            say!(
                "libra2-reader: cannot make {}: {e}. The settings will not be remembered.",
                dir.display()
            );
            return;
        }
    }
    let temp = path.with_extension("conf.new");
    if let Err(e) = std::fs::write(&temp, settings.render().as_bytes()) {
        say!("libra2-reader: cannot write {}: {e}", temp.display());
        return;
    }
    if let Err(e) = std::fs::rename(&temp, path) {
        say!("libra2-reader: cannot put {} in place: {e}", path.display());
        let _ = std::fs::remove_file(&temp);
    }
}

/// Write the shell's own rotation switch, so a lock chosen in a book is a lock
/// for the whole device.
///
/// THE MOUNT IS CHECKED FIRST, which is `prefs.rs`'s rule and its reason: with
/// p3 unmounted, `/mnt/onboard` is an ordinary empty directory on p1, so
/// writing "to the card" would put the file on the very partition that rule
/// exists to escape and would look as though it had worked.
fn write_auto_rotate(choice: conf::Rotate) {
    if !libra2_ui::platform::capabilities().gyro {
        return;
    }
    let table = std::fs::read_to_string(prefs_mounts()).unwrap_or_default();
    if !sysfs::is_mounted(&table, conf::ONBOARD) {
        say!(
            "libra2-reader: {} is not mounted, so the device's own rotation switch cannot be \
             written. The choice holds for this book and is in reader.conf.",
            conf::ONBOARD
        );
        return;
    }
    let path = Path::new(conf::AUTO_ROTATE_PATH);
    if let Some(dir) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(dir) {
            say!("libra2-reader: cannot make {}: {e}", dir.display());
            return;
        }
    }
    match std::fs::write(path, choice.switch_word()) {
        Ok(()) => say!(
            "libra2-reader: {} is now {}, so the shell follows the same choice from its next \
             start.",
            path.display(),
            choice.switch_word().trim()
        ),
        Err(e) => say!("libra2-reader: cannot write {}: {e}", path.display()),
    }
}

fn prefs_mounts() -> &'static str {
    // The launcher's own constant, spelled here rather than reaching for
    // prefs.rs, which pulls the weather and the whole home screen in with it.
    "/proc/mounts"
}

/// The status strip's clock, composed by the shell's own clock code.
///
/// The zone comes out of the launcher's `home.conf` on the card, because that
/// is where the reader's choice lives and the app contract has no key for it.
/// A device nobody has told anything gets UTC, which is what the shell shows
/// them too.
fn read_home_preferences() -> String {
    let store=libra2_ui::prefs::Store::open(Path::new(conf::ONBOARD),Path::new(prefs_mounts()));
    store.path().and_then(|path|std::fs::read_to_string(path).ok()).unwrap_or_default()
}

fn strip_clock() -> String {
    let home = read_home_preferences();
    let (zone, twenty_four) = conf::clock_prefs(&home);
    let mut page = clock::Page::new();
    page.chosen = zone;
    page.twenty_four = twenty_four;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let built = std::env::var("LIBRA2_BUILD_EPOCH").ok().and_then(|s|s.parse().ok())
        .or_else(|| std::fs::read_to_string(RELEASE_FILE).ok()
            .and_then(|text| conf::value(&text, "LIBRA2_LINUX_P1_BUILD_DATE"))
            .and_then(|stamp| sysfs::epoch_from_iso8601(&stamp)));
    clock::bar_text(now, built, page.offset(now), page.twenty_four, page.named())
}

/// This book's record as it stands: what was in the file when the book opened
/// plus what this session has read.
///
/// Kept as a function rather than a field so there is one place that adds the
/// two, and so the file on disk is never the running total: a session that is
/// killed writes what it had, and a session that ends writes this.
fn session_over(at_open: &speed::Speed, session: &speed::Speed) -> speed::Speed {
    let mut out = *at_open;
    out.pages += session.pages;
    out.seconds += session.seconds;
    out
}

/// When a sitting is starting, as the record keeps it: UTC seconds.
///
/// `None` when the system clock will not say, which on this device is not
/// hypothetical: the RTC can come up at the epoch after a flat battery, and a
/// sitting stamped 1970 would be a date this reader made up. An unstamped line
/// is the record's own shape for exactly that (`libra2-ui/src/speed.rs`): the
/// reading is counted in every total and in no week.
fn started_now() -> Option<u64> {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(d) if d.as_secs() > 0 => Some(d.as_secs()),
        _ => None,
    }
}

/// The book's own facts, its synopsis and its page list, read once and put in
/// the view.
///
/// Called when `View Details` is chosen rather than at open, because a book
/// most readers never ask about should not pay for a description decode and a
/// `stat` on the way to its first page. The page list is NOT here: the two
/// bands need it from the first frame, so it is read at open with the table of
/// contents.
fn open_details(v: &mut view::View, doc: &mut crengine::Document<'_>, book: &Path) {
    if v.synopsis.is_empty() {
        match doc.description() {
            Ok(text) => {
                v.synopsis = details::synopsis(&text);
                say!(
                    "libra2-reader: the synopsis is {} character(s) of description, {} line(s)",
                    text.chars().count(),
                    v.synopsis.len()
                );
            }
            Err(e) => say!(
                "libra2-reader: the engine would not give the description ({e}), so the \
                 Synopsis tab says the book carries none."
            ),
        }
    }
    v.facts = details::Facts {
        language: doc.language().unwrap_or_default(),
        file_name: book
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: book
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        bytes: std::fs::metadata(book).map(|m| m.len()).unwrap_or(0),
        format: book
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_default(),
    };
    v.details = Some(details::Tab::Synopsis);
    v.detail_page = 0;
    v.stats = false;
}

/// Put the book where the launcher asked for it (round 21).
///
/// One function and not three arms in two places, because a cold start and a
/// resume both land and a second copy of "what Annotations means" is a second
/// thing that can be wrong. Every arm is the SAME state the finger's own route
/// reaches - `Act::MorePicked(0)`, `Act::SheetOpen(Sheet::Annot)` and
/// `Act::DetailsMore` - so a book opened to a sheet from Home is in exactly
/// the state it would be in had the reader walked there.
///
/// [`sheets::Landing::Page`] never reaches here: the caller skips the repaint
/// as well, because an ordinary open must cost what it has always cost.
fn land_on(
    v: &mut view::View,
    doc: &mut crengine::Document<'_>,
    book: &Path,
    where_to: sheets::Landing,
) {
    match where_to {
        sheets::Landing::Page => return,
        sheets::Landing::Details => open_details(v, doc, book),
        sheets::Landing::Annotations => {
            v.sheet = sheets::Sheet::Annot;
            v.annot_page = 0;
            v.panel = view::Panel::None;
            v.menu = view::Menu::None;
            v.dict = None;
        }
        sheets::Landing::Stats => {
            v.stats = true;
            v.details = None;
        }
    }
    say!("libra2-reader: opened to {:?}, as the launcher asked", where_to.as_str());
}

/// Open the book AT a place rather than at a sheet (round 55).
///
/// Search's IN BOOKS row taps to a book and a position: the launcher hands
/// both over in `open-to`, and this is what landing there means. It is
/// deliberately NOT `go_to_position`, the loop's own jump: that one records an
/// origin so `Back to page N` can undo it, and there is nothing to go back to
/// on a book that has only just opened.
///
/// A place that is not in this book any more is SAID and the book opens at the
/// page it was left on, which is what every other value the launcher can send
/// does when this reader cannot honour it: the tap still opened the book.
fn land_at_position(
    v: &mut view::View,
    doc: &mut crengine::Document<'_>,
    surface: &mut page::Surface,
    toc: &[chapter::Entry],
    at: &str,
) {
    if let Err(e) = doc.go_to_position(&crengine::Position::new(at.to_string())) {
        say!(
            "libra2-reader: the launcher asked for {at:?} and this book has no such place              ({e}); it is open where it was left instead."
        );
        return;
    }
    if let Err(e) = surface.render(doc) {
        say!("libra2-reader: {e}");
        return;
    }
    update_where(v, doc, toc);
    say!(
        "libra2-reader: opened at {at:?}, which is page {} of {}",
        v.at.page,
        v.at.pages
    );
}

/// The gauge beside it, from the shell's own reading of the pack.
fn update_battery(v: &mut view::View) -> bool {
    let battery = sysfs::find_battery(Path::new(sysfs::POWER_SUPPLY)).map(|(_, b)| b);
    let percent = battery.as_ref().and_then(|b| b.display_capacity()).unwrap_or(-1);
    let status = battery.and_then(|b| b.status).unwrap_or_default();
    let changed = v.battery != percent || v.battery_status != status;
    v.battery = percent;
    v.battery_status = status;
    changed
}

/// Lay out text only when an answer or orientation changes.
fn publish_wikipedia(win: &readerui::ReaderWindow, page: Option<&mut wikipedia::Page>, w: usize, h: usize) {
    win.set_wiki_open(page.is_some());
    let Some(page) = page else { return };
    if page.width != w || page.height != h {
        win.set_wiki_probe_italic(false);
        page.lines = wikipedia::wrap(&page.text, w.saturating_sub(if page.article { 198 } else { 260 }) as f32, |text| {
            win.set_wiki_probe(text.into());
            win.get_wiki_probe_width()
        });
        page.width = w; page.height = h;
        page.page = page.page.min(page.pages().saturating_sub(1));
    }
    win.set_wiki_full(page.article);
    win.set_wiki_ready(page.ready);
    win.set_wiki_title(page.title.clone().into());
    win.set_wiki_page(page.page as i32);
    win.set_wiki_pages(page.pages() as i32);
    let mut lines = vec![readerui::SenseRow { text: page.title.as_str().into(), indent: 0, head: true }];
    lines.extend(page.lines.iter().skip(page.page * page.per_page()).take(page.per_page()).map(|l| readerui::SenseRow { text: l.as_str().into(), indent: 0, head: false }));
    win.set_wiki_lines(Rc::new(slint::VecModel::from(lines)).into());
}


fn dictionary_notice(v: &mut view::View, word: &str, message: &str) {
    v.dict = Some(view::Lookup { raw_lines: None, width: 0, page: 0, answers: vec![view::Entry {
        dictionary: "Dictionary".into(), headword: word.into(), lines: vec![
            sheets::Line { text: word.into(), indent: 0, head: true },
            sheets::Line { text: message.into(), indent: 0, head: false },
        ],
    }] });
}

//! libra2-stats: the reading record, on two pages of its own (round 63).
//!
//! # The ruling, and what it asked for
//!
//! > "we need a separate stats app feeding the widget, not each book's
//! > individual reading stats page" (7 September 2026).
//!
//! So the statistics are an APP. The Home card's tap opens it the way a My
//! Apps row opens anything else, and the reader's own in-book Reading Stats
//! sheet is untouched and keeps its route from inside a book.
//!
//! # Two pages
//!
//! **Overview**: the three device-wide figure blocks the reader's sheet has -
//! total hours, average sitting, pages a minute - then ALL ITEMS with the
//! finished donut and its two figures, then THIS WEEK with the week drawn as
//! bars and three figures beside them, then BOOKS and every rich row that
//! fits.
//!
//! **Books**: the rest of the list, one rich row a book, newest sitting
//! first.
//!
//! `statsmodel::flow` cuts the list, and the pager's row is reserved before a
//! row is counted: a row that would touch the dots' clearance falls to the
//! next page.
//!
//! # What it does NOT do, and each is a decision
//!
//! The reader owns the reading records. Bulk annotation export belongs to My Library.
//!
//! **A book row opens nothing.** The rows are INFORMATION in round one, which
//! is the brief's own word, so there is no touch area on one - a control in
//! ink that answered nothing is the fault round 48 exists to fix, and a row
//! with no target is a row, not a control.
//!
//! **It follows only the two portraits.** The launcher's own rule
//! (`libra2-ui/src/orient.rs`): every page here is laid out on a fixed
//! portrait, so a landscape would be a second design rather than a relayout.
//! The Calculator is the other case and says so in its own header.
//!
//! **It draws nothing through fbink**, ever, for the reason `docs/apps.md`
//! section 4 gives at length.
//!
//! **Sleep preserves the selected page.** The shared lifecycle returns the
//! panel to the launcher and restores one full frame on wake.
//!
//! # Failures
//!
//! One sentence on stderr and a non-zero exit, every time. The launcher logs
//! our stderr, so a reader whose stats would not open leaves a line saying
//! why rather than a blank screen. Exit 0 is a reader who left.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::ComponentHandle;

// ---------------------------------------------------------------------------
// The shared crate's. One copy of each, compiled once for the whole workspace,
// under the names this file uses them by.

// FIRST, and it has to be: `#[macro_use]` puts `say!` in front of every module
// declared after it and of nothing declared before it.
#[macro_use]
extern crate libra2_ui;
pub use libra2_ui::log;

pub use libra2_ui::fb;
pub use libra2_ui::input;
pub use libra2_ui::mxcfb;
pub use libra2_ui::orient;
pub use libra2_ui::refresh;
pub use libra2_ui::twotone;
// AND THE THREE THINGS twotone.rs NEEDS THAT A STATS PAGE DOES NOT, which is
// the boundary `libra2-calculator/src/lib.rs` names at length and for the same
// reason: a module is type-checked whole, so the names have to resolve, and
// link-time dead code elimination takes all of it back out.
pub use libra2_ui::keyboard;
pub use libra2_ui::press;
pub use libra2_ui::term;
pub use libra2_ui::termdraw;
// The clock and the gauge in the status strip are the shell's own, and
// `listgeom` comes with the clock because `clock::ROWS` is `listgeom::ZONES`.
pub use libra2_ui::clock;
pub use libra2_ui::listgeom;
// The records themselves, and the arithmetic the launcher's card is composed
// from. This app reads exactly what that card reads.
pub use libra2_ui::face;
pub use libra2_ui::recents;
pub use libra2_ui::speed;
pub use libra2_ui::stats;
// The device, as files, and the status strip's own model.
pub use libra2_ui::sysfs;

/// This app's own two pure modules, which `cargo test -p libra2-stats` walks.
pub mod statsmodel;
/// And the two that name the generated Slint module.
pub mod statsui;
pub mod statsview;

use statsmodel::{Frame, Model};

/// The panel, named the same way the launcher names it. The contract hands it
/// over in `LIBRA2_FB` and both must mean the same node.
const FB_PATH: &str = "/dev/fb0";

/// Anything went wrong, and the line above says what.
const EXIT_FAILED: i32 = 1;

/// Where the reader's durable records are, and it is NEVER `LIBRA2_DATA_DIR`.
///
/// The first build read that variable, and `docs/apps.md` section 4 says what
/// it actually names: THIS app's own durable home, `<card>/libra2-linux/stats`,
/// which the launcher makes and which is empty. The records this app draws are
/// the READER's, read only, at the reader's own directory, so it asks the
/// question the launcher asks - is /mnt/onboard really mounted - and takes
/// `face::dir`'s answer: the card's reader directory when the card is there
/// and p1's when it is not. The bench found the first build showing a device
/// with 45 sittings as zeros (7 September 2026, DEVIATIONS 523).

/// No periodic work is pending on this read-only page. Input, hotplug and
/// signals wake the wait; the input layer still bounds pending key chords.
const IDLE_WAIT_MS: i32 = -1;

/// How long a pass may take before it is worth a line in the log: the Files
/// app's budget, which every app of ours is held to.
const SLOW_PASS_MS: u128 = 250;

// ---------------------------------------------------------------------------
// the platform

struct StatsPlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for StatsPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> std::time::Duration {
        self.start.elapsed()
    }
    /// ZERO, which is the answer every binary in this workspace gives: on an
    /// EPDC a caret blink is a refresh twice a second for no information at
    /// all, and there is no caret on this screen.
    fn cursor_flash_cycle(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

// ---------------------------------------------------------------------------
// what a tap asked for

/// One thing this app has been asked to do, recorded by a Slint callback and
/// performed by the loop.
///
/// A QUEUE AND NOT A CLOSURE THAT ACTS, which is the launcher's arrangement
/// and its reason: a callback runs inside the renderer's own call stack, and
/// re-entering the window from in there is how a frame ends up half drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Paged(i32),
    Back,
}

type Queue = Rc<RefCell<std::collections::VecDeque<Act>>>;

fn wire(win: &statsui::StatsWindow, q: &Queue) {
    {
        let q = q.clone();
        win.on_paged(move |by| q.borrow_mut().push_back(Act::Paged(by)));
    }
    {
        let q = q.clone();
        win.on_back(move || q.borrow_mut().push_back(Act::Back));
    }

}

// ---------------------------------------------------------------------------
// signals

static STOPPING: AtomicBool = AtomicBool::new(false);

extern "C" fn on_term(_sig: libc::c_int) {
    STOPPING.store(true, Ordering::SeqCst);
}

fn install_term() {
    // Without SA_RESTART on purpose, so a SIGTERM returns from `poll` rather
    // than resuming it. Every app of ours installs its handler this way.
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = on_term as usize;
        sa.sa_flags = 0;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(libc::SIGTERM, &sa, std::ptr::null_mut());
        libc::sigaction(libc::SIGINT, &sa, std::ptr::null_mut());
    }
}

// ---------------------------------------------------------------------------

pub fn main() {
    std::process::exit(run());
}

/// Is the card really there? The launcher's own question, asked the launcher's
/// own way: with p3 unmounted, /mnt/onboard is an ordinary empty directory on
/// p1 and a record found under it would be a file nobody wrote.
fn card_is_mounted() -> bool {
    let mounts = std::fs::read_to_string(libra2_ui::prefs::MOUNTS).unwrap_or_default();
    sysfs::is_mounted(&mounts, sysfs::BOOKS_MOUNT)
}

/// The reader's durable directory, and the launcher's plate cache.
///
/// TWO DIRECTORIES ON TWO PARTITIONS, which is round 37's split and not this
/// app's invention: a `.home` and a `.read` are durable and live on the card,
/// and a `.thumb.pgm` is a picture the engine can make again and lives on p1
/// with the powered-off face. Explicit reader-data and reader-cache overrides
/// support other devices without confusing the reader records with this app's
/// own durable directory. Kobo keeps its existing default paths.
fn dirs() -> (PathBuf, PathBuf) {
    let roots = libra2_ui::platform::storage::AppRoots::from_env();
    let data = roots.stats_reader_data(|| face::dir(card_is_mounted()));
    let cache = roots.stats_reader_cache(Path::new(face::DIR));
    (data, cache)
}

fn surface_scale(width: usize) -> f32 {
    libra2_ui::platform::ui_scale(width as u32)
}

fn run() -> i32 {
    install_term();

    let fb_path = std::env::var("LIBRA2_FB").unwrap_or_else(|_| FB_PATH.to_string());
    let mut panel = match libra2_ui::appsleep::Surface::open(&fb_path) {
        Ok(p) => p,
        Err(e) => {
            say!("libra2-stats: cannot open {fb_path}: {e}");
            return EXIT_FAILED;
        }
    };
    // WHICH WAY UP THE DEVICE IS, BEFORE THE FIRST FRAME, and it is the
    // launcher's two portraits and not the Calculator's four: every page here
    // is laid out on a fixed portrait.
    if std::env::var("LIBRA2_AUTO_ROTATE").as_deref() == Ok("1") {
        match orient::read(Path::new(&orient::file_path())) {
            Ok(Some(o)) => {
                if let Some(r) = o.rotation() {
                    panel.rotation = r;
                    say!("libra2-stats: the device is {}, so that is the way up", o.as_str());
                }
            }
            Ok(None) => {}
            Err(e) => say!("libra2-stats: the orientation file says {e}"),
        }
    }

    let (mut lw, mut lh) = panel.logical_size();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    if let Err(e) = slint::platform::set_platform(Box::new(StatsPlatform {
        window: window.clone(),
        start: Instant::now(),
    })) {
        say!("libra2-stats: Slint would not take the platform: {e:?}");
        return EXIT_FAILED;
    }
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
    let win = match statsui::StatsWindow::new() {
        Ok(win) => win,
        Err(e) => {
            say!("libra2-stats: the window would not build: {e:?}");
            return EXIT_FAILED;
        }
    };
    let queue: Queue = Rc::new(RefCell::new(std::collections::VecDeque::new()));
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: surface_scale(lw) });
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
    let home = libra2_ui::prefs::Store::open(
        Path::new(sysfs::BOOKS_MOUNT), Path::new(libra2_ui::prefs::MOUNTS),
    ).load();
    win.global::<statsui::Appearance>().set_dark(home.dark_mode);
    wire(&win, &queue);
    win.set_back_label(std::env::var("LIBRA2_APP_BACK_LABEL").unwrap_or_else(|_| "My Apps".into()).into());

    let (data, cache) = dirs();
    let offset = zone_offset();
    let mut model = Model::read(&data, &cache, now_seconds(), offset);
    let mut flow = statsmodel::flow(model.books.len());
    say!(
        "libra2-stats: {} book(s) with a record, over {} page(s); {} h read in all",
        model.books.len(),
        flow.pages,
        model.hours
    );
    let mut plates = statsview::Plates::in_dir(&cache);
    let mut page = 0usize;

    statsview::publish(&win, &model, page, &mut plates);

    let mut frame = vec![Rgb565Pixel(0xffff); lw * lh];
    let mut inputs = match input::Input::open_watching(input::Watch::PagesAndTouch) {
        Ok(inputs) => inputs,
        Err(e) => {
            say!("libra2-stats: cannot read /dev/input: {e}");
            return EXIT_FAILED;
        }
    };
    let (x_min, x_max, y_min, y_max) = (inputs.x_min, inputs.x_max, inputs.y_min, inputs.y_max);
    let mirror_x = libra2_ui::platform::touch_mirror_x();

    // The stale-tap window, armed once, here: the tap that started this app
    // was on a card a moment ago and the first page is on the glass now.
    let mut inhibit = input::Inhibit::new();
    inhibit.arm(Instant::now());
    let mut admitted = false;
    // Where the finger went down, for the swipe that turns the page.
    let mut went_down: Option<(i32, i32)> = None;

    statsview::draw(&window, &panel, &mut frame, lw, refresh::Reason::ScreenChange);


    'working: loop {
        if STOPPING.load(Ordering::SeqCst) {
            say!("libra2-stats: asked to stop.");
            break 'working;
        }
        match panel.checkpoint(&STOPPING, &mut inputs, &mut inhibit, || {}) {
            Ok(libra2_ui::appsleep::Wake::Idle) => {},
            Ok(libra2_ui::appsleep::Wake::Stopped) => break 'working,
            Ok(libra2_ui::appsleep::Wake::Resumed) => {
                admitted = false;
                went_down = None;
                queue.borrow_mut().clear();
                window.dispatch_event(WindowEvent::PointerExited);
                // Match the launcher's portrait orientation before the one
                // wake frame, retaining the selected statistics page.
                if std::env::var("LIBRA2_AUTO_ROTATE").as_deref() == Ok("1") {
                    if let Ok(Some(o)) = orient::read(Path::new(&orient::file_path())) {
                        if let Some(rotation) = o.rotation() { panel.rotation = rotation; }
                    }
                }
                let after = panel.logical_size();
                libra2_ui::appsleep::resize_reused(&window, &mut frame, (lw, lh), after);
                (lw, lh) = after;
                window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: surface_scale(lw) });
                // An overnight sleep can change Today without any input.
                let (data, cache) = dirs();
                model = Model::read(&data, &cache, now_seconds(), zone_offset());
                flow = statsmodel::flow(model.books.len());
                page = page.min(flow.pages.saturating_sub(1));
                statsview::publish(&win, &model, page, &mut plates);
                say!("libra2-stats: resumed page {}; full wake refresh", page + 1);
            }
            Err(e) => {
                say!("libra2-stats: sleep handover failed: {e}");
                return EXIT_FAILED;
            }
        }
        let began = Instant::now();
        let mut owed = Frame::None;

        for event in inputs.poll() {
            let event = orient::through(event, panel.rotation);
            match event {
                input::Event::TouchDown { x, y } => {
                    admitted = inhibit.accepts(Instant::now());
                    if !admitted {
                        continue;
                    }
                    let (lx, ly) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
                    went_down = Some((lx as i32, ly as i32));
                    let position = slint::LogicalPosition::new(lx as f32, ly as f32);
                    window.dispatch_event(WindowEvent::PointerMoved { position });
                    window.dispatch_event(WindowEvent::PointerPressed {
                        position,
                        button: PointerEventButton::Left,
                    });
                }
                input::Event::TouchMove { x, y } => {
                    if !admitted {
                        continue;
                    }
                    let (lx, ly) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
                    window.dispatch_event(WindowEvent::PointerMoved {
                        position: slint::LogicalPosition::new(lx as f32, ly as f32),
                    });
                }
                input::Event::TouchUp { x, y } => {
                    let from = went_down.take();
                    if !admitted {
                        continue;
                    }
                    let (lx, ly) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
                    // A SWIPE TURNS THE PAGE, which is what a swipe does on
                    // every paged surface on this device (the bench, 7
                    // September 2026: "swiping Books doesn't react"). It is
                    // `press::row_swipe`, the across reading Home's carousel
                    // uses, on the same threshold as everywhere else, and a
                    // finger that swiped is not also a tap: the release is
                    // dispatched off the panel, the way Notes' Read does it.
                    let swipe = if win.get_overlay_open() { None } else { from.and_then(|f| press::row_swipe(f, (lx as i32, ly as i32))) };
                    let position = match swipe {
                        Some(_) => slint::LogicalPosition::new(-1000.0, -1000.0),
                        None => slint::LogicalPosition::new(lx as f32, ly as f32),
                    };
                    window.dispatch_event(WindowEvent::PointerReleased {
                        position,
                        button: PointerEventButton::Left,
                    });
                    window.dispatch_event(WindowEvent::PointerExited);
                    if let Some(by) = swipe {
                        queue.borrow_mut().push_back(Act::Paged(by));
                    }
                }
                // THE PAGE KEYS TURN THE PAGE, which is what they do on every
                // paged surface on this device, and they are this device's
                // recovery path for a dead touchscreen. A key with no page to
                // turn to is answered in the log and not on the glass.
                input::Event::PageUp { .. } if !win.get_overlay_open() => queue.borrow_mut().push_back(Act::Paged(-1)),
                input::Event::PageDown { .. } if !win.get_overlay_open() => queue.borrow_mut().push_back(Act::Paged(1)),
                _ => {}
            }
        }

        let acts: Vec<Act> = queue.borrow_mut().drain(..).collect();
        for act in acts {
            match act {
                // A PAGE TURN IS A FLASH, because it replaces every pixel on
                // the page at once. A turn past either end is not a turn: the
                // pager is a position and not a ring.
                Act::Paged(by) => {
                    let want = (page as i64 + by as i64)
                        .clamp(0, flow.pages.saturating_sub(1) as i64)
                        as usize;
                    if want == page {
                        say!("libra2-stats: already on page {} of {}", page + 1, flow.pages);
                        continue;
                    }
                    page = want;
                    statsview::publish(&win, &model, page, &mut plates);
                    owed = owed.max(Frame::Page);
                }
                Act::Back => break 'working,
            }
        }

        if let Some(reason) = panel.take_refresh(owed.reason()) {
            statsview::draw(&window, &panel, &mut frame, lw, reason);
            let took = began.elapsed().as_millis();
            if took > SLOW_PASS_MS {
                say!(
                    "libra2-stats: that pass took {took} ms from the press to the update, \
                     which is over the {SLOW_PASS_MS} ms a tap is answered in."
                );
            }
        }

        // AND THEN SLEEP UNTIL SOMETHING HAPPENS. `poll` never blocks, so a
        // loop without this would spin a CPU on a battery-powered device for
        // as long as the app is open.
        // Round 97: nothing of this app's own runs between inputs, so
        // every wait is quiet and the device may sleep behind the screen.
        if let Err(e) = panel.wait(
            &inputs,
            &[],
            libra2_ui::appsleep::Wait::quiet(IDLE_WAIT_MS),
            &window,
        ) {
            say!("libra2-stats: lost idle work ownership: {e}");
            break 'working;
        }
    }

    say!("libra2-stats: closing.");
    0
}

/// Raw touch to the surface's own coordinates.
#[allow(clippy::too_many_arguments)]
fn to_logical(
    panel: &fb::Framebuffer,
    x: i32,
    y: i32,
    x_min: i32,
    x_max: i32,
    y_min: i32,
    y_max: i32,
    mirror_x: bool,
) -> (usize, usize) {
    let (pw, ph) = (panel.xres, panel.yres);
    let span_x = (x_max - x_min).max(1) as f32;
    let span_y = (y_max - y_min).max(1) as f32;
    let fx = ((x - x_min) as f32 / span_x * pw as f32) as usize;
    let fy = ((y - y_min) as f32 / span_y * ph as f32) as usize;
    let fx = if mirror_x { pw.saturating_sub(1).saturating_sub(fx.min(pw - 1)) } else { fx };
    let (x,y)=panel.app_touch_to_logical(fx.min(pw - 1), fy.min(ph - 1));
    let scale=surface_scale(panel.logical_size().0);
    ((x as f32 / scale) as usize,(y as f32 / scale) as usize)
}

/// The wall clock, in whole seconds.
fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The reader's own zone, east of UTC in seconds.
///
/// READ OUT OF THE LAUNCHER'S OWN home.conf, which is where the reader chose
/// it, rather than guessed at here: a Stats app that decided for itself which
/// day it was would draw a week that disagreed with the card that opened it.
/// An unreadable file is UTC, which is what every other reader of it does.
fn zone_offset() -> i64 {
    let store = libra2_ui::prefs::Store::open(
        Path::new(sysfs::BOOKS_MOUNT),
        Path::new(libra2_ui::prefs::MOUNTS),
    );
    let mut page = clock::Page::new();
    page.chosen = store.load().zone;
    i64::from(page.offset(now_seconds()))
}

//! libra2-files: the card, as a place the reader can work in (round 26).
//!
//! # The ruling, and what it moved
//!
//! > "a SOTA file manager should be its own app under My Apps" (4 September
//! > 2026)
//!
//! The launcher had a folder browser from round 5. Round 23 put My Library at
//! parity with stock's My Books and kept the browser on the overflow under
//! `Manage books`; this round takes it out of the launcher altogether. Manage
//! books is the library's own books now, and the card itself is this app.
//!
//! The survey came first, as `docs/apps.md`'s use-OSS rule asks: there is no
//! open touch file manager built for an e-ink panel that fits this stack.
//! KOReader's is inside KOReader and cannot be lifted out of it; Plato's is
//! its whole program. So this is ours, and it is ours cheaply, because
//! everything it does was already written: `libra2-ui/src/files.rs` lists, sorts,
//! renames, deletes and formats, `libra2-ui/src/browse.rs` is the state, and this
//! file is the panel, the input and the wiring between them.
//!
//! # What it does NOT do, and each is a decision
//!
//! **It opens nothing itself.** A file manager that opened books would be a
//! second reader. A tap on a file writes the launcher's own request file and
//! EXITS, and the launcher opens it through the same `opens=` routing My
//! Library uses: `docs/apps.md` section 4c, `LIBRA2_ASK_FILE`.
//!
//! **It goes nowhere off the card.** Everything on this device runs as root,
//! so a browser that could walk to `/etc` is a browser that can destroy the
//! device in two taps. `libra2-ui/src/browse.rs` checks every path against the
//! card's own mount point.
//!
//! **It draws nothing through fbink**, ever, for the reason `docs/apps.md`
//! section 4 gives at length.
//!
//! **Sleep preserves the folder and open dialog.** Shared lifecycle support
//! hands the screen to the launcher and restores one full frame on wake.
//!
//! # Failures
//!
//! One sentence on stderr and a non-zero exit, every time. The launcher logs
//! our stderr, so a reader who cannot browse leaves a line saying why rather
//! than a blank screen. Exit 0 is a reader who left the app, including one who
//! left it by tapping a file.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::ComponentHandle;

// ---------------------------------------------------------------------------
// The shared crate's. One copy of each, compiled once for the whole
// workspace, under the names this file has always used them by.: a file
// manager that reimplemented the panel would be a second thing to keep right.
// #[allow(dead_code)] on each because this app uses a fraction of what a
// launcher does with them, and a warning per unused function would bury a real
// one.

// ROUND 37: THE STAMP ON THE FRONT OF EVERY LINE THIS PROGRAM WRITES.
//
// FIRST, and it has to be: `#[macro_use]` puts `say!` in front of every module
// declared after it and of nothing declared before it. `libra2-ui/src/log.rs` says what
// the stamp is and why it is CLOCK_MONOTONIC.
// The shared crate's macros, `say!` above all: `#[macro_use]` on the
// extern crate is what puts it in front of every module of this one,
// exactly as `#[macro_use] mod log;` did when there was one crate.
#[macro_use]
extern crate libra2_ui;
pub use libra2_ui::log;

pub use libra2_ui::mxcfb;
pub use libra2_ui::refresh;
pub use libra2_ui::twotone;
// AND THE THREE THINGS twotone.rs NEEDS THAT A FILE MANAGER DOES NOT, which is
// the boundary libra2-reader/src/app.rs names at length and for the same reason:
// fb.rs blits through `twotone::apply`, and `twotone::for_page` is written
// against `crate::MainWindow` and `crate::termdraw::area()`. Nothing in this
// binary calls it, but a module is type-checked whole, so the names have to
// resolve and the only honest way to resolve them is the real ones. Link-time
// dead code elimination takes all of it back out.
pub use libra2_ui::keyboard;
pub use libra2_ui::term;
pub use libra2_ui::termdraw;
pub use libra2_ui::fb;
pub use libra2_ui::input;
pub use libra2_ui::orient;
// Shared frontlight model and sysfs driver.
pub use libra2_ui::clock;
pub use libra2_ui::frontlight_table;
pub use libra2_ui::sysfs;
pub use libra2_ui::strip;
// The board as a model, and the press flow that keeps one keystroke to one
// panel update.
pub use libra2_ui::press;
// The operations themselves, and the state over them.
pub use libra2_ui::files;
pub use libra2_ui::listgeom;
pub use libra2_ui::browse;
// And the half that publishes it. It is a module rather than part of this file
// for libra2-reader/src/view.rs's reason: libra2-hittest/src/main.rs taps the window this
// module publishes, so a control that moves moves the tap with it, and a
// harness that built its own screen would prove a chain the app does not use.
#[allow(dead_code)]
pub mod view;
mod storage;
mod moves;
// How an app asks the launcher to open a file: the variable, the key and the
// refusals, named once in the module the launcher reads them back with.
pub use libra2_ui::apps;
// This app's own generated Slint module. It is a THIRD compilation root: see
// libra2-files/src/filesui.rs and build.rs.
pub mod filesui;

/// The panel, named the same way the launcher names it. The contract hands it
/// over in `LIBRA2_FB` and both must mean the same node.
const FB_PATH: &str = "/dev/fb0";

/// Anything went wrong, and the line above says what.
const EXIT_FAILED: i32 = 1;

/// Input and signals wake the app; there is no clock to poll.
const IDLE_WAIT_MS: i32 = -1;

/// How long a pass may take before it is worth a line in the log.
///
/// The reader's own budget, which round 26b is held to: a frame on the glass
/// within a quarter second of the finger. A pass that goes over it is a pass
/// that was doing something it should not have been doing between the tap and
/// the frame, and this device has no profiler, so it says so on the way past.
const SLOW_PASS_MS: u128 = 250;

// ---------------------------------------------------------------------------
// the platform

/// The one window this binary has, handed to Slint.
///
/// `cursor_flash_cycle` is ZERO, and it is the answer all four binaries in this
/// crate give for one reason: Slint's default is a one second caret cycle, and
/// on an EPDC a blink is a refresh twice a second for no information at all.
/// The rename sheet has a caret and it sits still.
struct FilesPlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for FilesPlatform {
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

/// One thing this app has been asked to do, recorded by a Slint callback and
/// performed by the loop.
///
/// A QUEUE AND NOT A CLOSURE THAT ACTS, which is `libra2-launcher/src/lib.rs`'s arrangement
/// and its reason: a callback runs inside the renderer's own call stack, and
/// re-entering the window from in there is how a frame ends up half drawn.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    LightOpened,
    LightClosed,
    LightChanged,
    Open(usize),
    RowMenu(usize),
    Back,
    Overflow,
    Paged(i32),
    MenuChosen(i32),
    MenuDismissed,
    SheetCommitted,
    SheetCancelled,
    MovePicked(i32),
    Key(i32),
}

type Queue = Rc<RefCell<std::collections::VecDeque<Act>>>;

/// Wire every callback to the queue. Nothing here acts.
fn wire(win: &filesui::FilesWindow, q: &Queue) {
    macro_rules! push {
        ($set:ident, $act:expr) => {{
            let q = q.clone();
            win.$set(move || q.borrow_mut().push_back($act));
        }};
    }
    macro_rules! push1 {
        ($set:ident, $act:expr) => {{
            let q = q.clone();
            win.$set(move |i| q.borrow_mut().push_back($act(i)));
        }};
    }
    push1!(on_opened, |i: i32| Act::Open(i.max(0) as usize));
    push1!(on_row_menu, |i: i32| Act::RowMenu(i.max(0) as usize));
    push!(on_back, Act::Back);
    push!(on_overflow, Act::Overflow);
    push1!(on_paged, Act::Paged);
    push1!(on_menu_chosen, Act::MenuChosen);
    push!(on_menu_dismissed, Act::MenuDismissed);
    push!(on_sheet_committed, Act::SheetCommitted);
    push!(on_sheet_cancelled, Act::SheetCancelled);
    push1!(on_move_picked, Act::MovePicked);
    push1!(on_key_pressed, Act::Key);
    push!(on_light_pressed, Act::LightOpened);
    {
        let q = q.clone();
        win.on_light_dismissed(move || q.borrow_mut().push_back(Act::LightClosed));
    }
    {
        let q = q.clone();
        win.on_light_changed(move || q.borrow_mut().push_back(Act::LightChanged));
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
    // than resuming it. The reader installs its handler the same way.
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

fn run() -> i32 {
    install_term();

    let storage=storage::Storage::open();
    if let Err(e)=moves::recover() {say!("libra2-files: {e}");return EXIT_FAILED;}
    let mounted = storage.available();
    if !mounted {
        say!(
            "libra2-files: {} is not mounted, so there is nothing to browse. The page says \
             so rather than showing an empty folder that looks like a card with nothing on \
             it.",
            storage.root.display()
        );
    }

    // What is installed, so a row can say whether anything will open it. It is
    // the launcher's own scan over the launcher's own two directories, so the
    // glyph on a row and the routing a tap gets are one answer.
    let installed = if let Some(root)=libra2_ui::platform::storage::AppRoots::from_env().files_apps {
        // A signed app package carries its own manifest beside bin/app.
        // Prefer it to the built-in copy; Kobo's roots stay unchanged.
        let packaged=libra2_ui::platform::storage::port_root().map(|p|p.join("apps"));
        let mut roots=Vec::new();
        if let Some(path)=packaged.as_deref() {roots.push(path);}
        roots.push(root.as_path());
        apps::scan_apps(&roots)
    } else { apps::offered(&[Path::new("/apps"),Path::new("/apps-user")]) };
    say!("libra2-files: {} app(s) can be handed a file", installed.len());

    let fb_path = std::env::var("LIBRA2_FB").unwrap_or_else(|_| FB_PATH.to_string());
    let mut panel = match libra2_ui::appsleep::Surface::open(&fb_path) {
        Ok(p) => p,
        Err(e) => {
            say!("libra2-files: cannot open {fb_path}: {e}");
            return EXIT_FAILED;
        }
    };
    let (mut lw, mut lh) = panel.logical_size();

    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    if let Err(e) = slint::platform::set_platform(Box::new(FilesPlatform {
        window: window.clone(),
        start: Instant::now(),
    })) {
        say!("libra2-files: Slint would not take the platform: {e:?}");
        return EXIT_FAILED;
    }
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
    let win = match filesui::FilesWindow::new() {
        Ok(win) => win,
        Err(e) => {
            say!("libra2-files: the window would not build: {e:?}");
            return EXIT_FAILED;
        }
    };
    let scale=libra2_ui::platform::ui_scale(lw as u32);
    window.dispatch_event(WindowEvent::ScaleFactorChanged {scale_factor:scale});
    window.set_size(slint::PhysicalSize::new(lw as u32,lh as u32));
    win.set_has_frontlight(libra2_ui::platform::capabilities().frontlight);
    win.set_private_storage(storage.private);
    let preferences=libra2_ui::prefs::Store::open(Path::new(sysfs::BOOKS_MOUNT),Path::new(libra2_ui::prefs::MOUNTS)).load();
    win.global::<filesui::Appearance>().set_dark(preferences.dark_mode);
    let queue: Queue = Rc::new(RefCell::new(std::collections::VecDeque::new()));
    wire(&win, &queue);
    win.set_back_label(std::env::var("LIBRA2_APP_BACK_LABEL").unwrap_or_else(|_| "My Apps".into()).into());

    // THE FRONTLIGHT, AS THE PANEL IS ACTUALLY SET (round 48). Adopted rather
    // than assumed, for the reason the launcher adopts it when an app hands the
    // screen back: this process did not set the level, and a sheet that opened
    // on a number of its own would move the light the moment it was touched.
    {
        let light = strip::Light::adopt(std::path::Path::new(sysfs::BACKLIGHT));
        win.set_brightness(light.brightness);
        win.set_warmth(light.warmth);
        win.set_warmth_available(light.available);
    }

    // The card's own root, from the contract's variable when it is set and
    // from the mount point otherwise. It is the ceiling as well as the start:
    // nothing above it is ever listed, entered or written to.
    let root = storage.root.clone();
    let mut b = browse::Browser::new(root, mounted);
    b.rescan(mounted);
    storage.filter(&mut b);

    // The board, laid out once. It is the shell's own, so a rename here is
    // typed on the board a rename anywhere else on this device is typed on.
    let mut kb = keyboard::Keyboard::new(view::COMMIT_RENAME);
    win.set_keyboard_top(kb.top() as f32);
    view::press_keys(&win, &kb.caps(), press::CLEAR);

    view::publish(&win, &b, &installed);

    let mut frame = vec![Rgb565Pixel(0xffff); lw * lh];
    let mut inputs = match input::Input::open_watching(input::Watch::PagesAndTouch) {
        Ok(inputs) => inputs,
        Err(e) => {
            say!("libra2-files: cannot read /dev/input: {e}");
            return EXIT_FAILED;
        }
    };
    let (x_min, x_max, y_min, y_max) = (inputs.x_min, inputs.x_max, inputs.y_min, inputs.y_max);
    let mirror_x = libra2_ui::platform::touch_mirror_x();

    // The stale-tap window, armed once, here: the tap that started this app was
    // on a tile a moment ago and the first listing is on the glass now.
    let mut inhibit = input::Inhibit::new();
    inhibit.arm(Instant::now());
    let mut admitted = false;
    let mut down_at: Option<(usize, usize)> = None;
    // Whether that press landed in the paging bar's own column, which makes
    // the gesture the bar's and not the listing's.
    let mut down_on_bar = false;

    let mut code = 0;
    // What the reader asked the launcher to open, if anything. Written on the
    // way out rather than the moment it is tapped, so that a file the reader
    // taps and then thinks better of is still one exit and one request.
    let mut asked: Option<PathBuf> = None;

    view::draw(&window, &panel, &mut frame, lw, refresh::Reason::ScreenChange);

    // WHAT IS ON THE GLASS, so the next pass can tell what moved.
    //
    // Round 26's loop published the whole state and painted it on every pass,
    // and publishing hands a repeater a fresh model, which resets it wholesale
    // however few rows differ. So an idle pass - a finger landing, a finger
    // moving - dirtied the whole page and the driver was
    // handed `(0, 0, 1680, 1264)`, every pixel of the panel, measured on the
    // bench in `libra2-hittest/src/main.rs`. On this device that update is over four
    // hundred milliseconds during which nothing reads `/dev/input`, so the
    // kernel's evdev buffer overran and reported SYN_DROPPED and the tap that
    // caused it was thrown away. That is the ten second delay and the tap that
    // never opened a menu, and this pair of lines is the whole of the answer:
    // the pass compares, and a pass that moved nothing costs nothing.
    let mut shown = b.shown();
    'browsing: loop {
        if STOPPING.load(Ordering::SeqCst) {
            say!("libra2-files: asked to stop.");
            break 'browsing;
        }
        match panel.checkpoint(&STOPPING, &mut inputs, &mut inhibit, || {}) {
            Ok(libra2_ui::appsleep::Wake::Idle) => {},
            Ok(libra2_ui::appsleep::Wake::Stopped) => break 'browsing,
            Ok(libra2_ui::appsleep::Wake::Resumed) => {
                admitted = false;
                down_at = None;
                down_on_bar = false;
                queue.borrow_mut().clear();
                window.dispatch_event(WindowEvent::PointerExited);
                view::press_keys(&win, &kb.caps(), press::CLEAR);
                if std::env::var("LIBRA2_AUTO_ROTATE").as_deref() == Ok("1") {
                    if let Ok(Some(o)) = orient::read(Path::new(&orient::file_path())) {
                        if let Some(rotation) = o.rotation() { panel.rotation = rotation; }
                    }
                }
                let after = panel.logical_size();
                libra2_ui::appsleep::resize_reused(&window, &mut frame, (lw, lh), after);
                (lw, lh) = after;
                say!("libra2-files: resumed folder {}, page {}; full wake refresh", b.here.display(), b.page + 1);
            }
            Err(e) => {
                say!("libra2-files: sleep handover failed: {e}");
                code = EXIT_FAILED;
                break 'browsing;
            }
        }
        let began = Instant::now();
        // What THIS pass owes the panel for reasons the browser cannot see: a
        // press that moved a caret, a keystroke that put a letter in the
        // field. Everything the browser CAN see is the
        // comparison at the foot of the pass.
        let mut owed = browse::Frame::None;

        for event in inputs.poll() {
            let event = orient::through(event, panel.rotation);
            match event {
                input::Event::TouchDown { x, y } => {
                    admitted = inhibit.accepts(Instant::now());
                    if !admitted {
                        continue;
                    }
                    let (px, py) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
                    let (lx,ly)=((px as f32 / scale) as usize,(py as f32 / scale) as usize);
                    down_at = Some((lx, ly));
                    // A gesture that started in the paging bar's own column is
                    // the bar's: the launcher's own rule, and the same
                    // predicate. See libra2-ui/src/press.rs::on_paging_bar.
                    down_on_bar = press::on_paging_bar(lx as i32, press::RAIL_CX_PX);
                    let position = slint::LogicalPosition::new(lx as f32, ly as f32);
                    window.dispatch_event(WindowEvent::PointerMoved { position });
                    window.dispatch_event(WindowEvent::PointerPressed {
                        position,
                        button: PointerEventButton::Left,
                    });
                    // A press can move something the browser knows nothing
                    // about: the caret in the rename field is Slint's own and
                    // it follows the finger. The render below is what decides
                    // whether that is true this time, and a press that changed
                    // no pixel blits nothing and sends nothing.
                    owed = owed.max(browse::Frame::InPage);
                }
                input::Event::TouchMove { x, y } => {
                    if !admitted {
                        continue;
                    }
                    let (px, py) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
                    let (lx,ly)=((px as f32 / scale) as usize,(py as f32 / scale) as usize);
                    window.dispatch_event(WindowEvent::PointerMoved {
                        position: slint::LogicalPosition::new(lx as f32, ly as f32),
                    });
                }
                input::Event::TouchUp { x, y } => {
                    if !admitted {
                        continue;
                    }
                    let (px, py) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
                    let (lx,ly)=((px as f32 / scale) as usize,(py as f32 / scale) as usize);
                    // A PAGE SWIPE, AND THEN IT IS NOT A TAP ON WHATEVER WAS
                    // UNDER THE FINGER. The launcher's own rule and the
                    // launcher's own function: Slint measures no distance, so
                    // a finger dragged up a listing would otherwise open the
                    // file it started on.
                    let swipe = down_at
                        .take()
                        .filter(|_| !down_on_bar)
                        .filter(|_| view::pages_by_swipe(&win))
                        .and_then(|from| {
                            press::page_swipe(
                                (from.0 as i32, from.1 as i32),
                                (lx as i32, ly as i32),
                            )
                        });
                    if let Some(by) = swipe {
                        let away = slint::LogicalPosition::new(-1000.0, -1000.0);
                        window.dispatch_event(WindowEvent::PointerMoved { position: away });
                        window.dispatch_event(WindowEvent::PointerReleased {
                            position: away,
                            button: PointerEventButton::Left,
                        });
                        window.dispatch_event(WindowEvent::PointerExited);
                        let want = b.page as i32 + by;
                        if want >= 0 && (want as usize) < b.pages() {
                            b.page = want as usize;
                        }
                        owed = owed.max(browse::Frame::InPage);
                        continue;
                    }
                    let position = slint::LogicalPosition::new(lx as f32, ly as f32);
                    window.dispatch_event(WindowEvent::PointerReleased {
                        position,
                        button: PointerEventButton::Left,
                    });
                    window.dispatch_event(WindowEvent::PointerExited);
                    owed = owed.max(browse::Frame::InPage);
                }
                // The page keys turn the listing, which is what they do on
                // every paged screen this device has.
                input::Event::PageUp { .. } => {
                    if view::pages_by_swipe(&win) && b.page > 0 {
                        b.page -= 1;
                    }
                }
                input::Event::PageDown { .. } => {
                    if view::pages_by_swipe(&win) && b.page + 1 < b.pages() {
                        b.page += 1;
                    }
                }
                _ => {}
            }
        }

        // The move chooser's own paging bar writes straight into the window
        // through a two-way binding, so it is taken back before anything is
        // compared. Without this the state and the glass disagree and the
        // chooser's chevrons do nothing at all.
        view::take_move_page(&win, &mut b);

        // --- what the taps asked for ----------------------------------------
        let acts: Vec<Act> = queue.borrow_mut().drain(..).collect();
        for act in acts {
            match act {
                Act::LightOpened => {
                    win.set_light_open(!win.get_light_open());
                    owed = owed.max(browse::Frame::Screen);
                    continue;
                }
                Act::LightClosed => {
                    win.set_light_open(false);
                    owed = owed.max(browse::Frame::Screen);
                    continue;
                }
                // ONE SYSFS WRITE EACH WAY, and a refusal is said out loud: a
                // frontlight that has stopped answering is something the reader
                // can see, and an app that quietly did nothing would send them
                // to the launcher to try the same control again.
                Act::LightChanged => {
                    for why in strip::Light::drive(
                        std::path::Path::new(sysfs::BACKLIGHT),
                        win.get_brightness(),
                        win.get_warmth(),
                    ) {
                        say!("libra2-files: the frontlight refused: {why}");
                    }
                    owed = owed.max(browse::Frame::InPage);
                    continue;
                }
                Act::Open(i) => {
                    b.notice.clear();
                    let Some(e) = b.entries.get(i).cloned() else { continue };
                    if e.is_dir {
                        b.enter(&e.name, storage.available());
                        storage.filter(&mut b);
                    } else if apps::claimant(&installed, &e.ext()).is_some() {
                        // THE WHOLE OF HOW THIS APP OPENS A FILE: it writes
                        // the request down and leaves. docs/apps.md 4c.
                        asked = b.path_of(i);
                        break 'browsing;
                    } else {
                        b.notice = apps::ASK_UNCLAIMED_NOTICE.to_string();
                    }
                }
                Act::RowMenu(i) => {
                    b.notice.clear();
                    if b.entries.get(i).is_some() {
                        b.menu = browse::Menu::Row(i);
                    }
                }
                Act::Overflow => {
                    b.notice.clear();
                    b.menu = browse::Menu::Overflow;
                }
                Act::MenuDismissed => b.menu = browse::Menu::None,
                Act::Back => {
                    // Out of a folder, and out of the app at the top of the
                    // card: an app that trapped the reader in its own root
                    // would be an app with no way out, which is the one thing
                    // the contract's lifecycle will not have.
                    let moved_up=b.up(storage.available());
                    storage.filter(&mut b);
                    if !moved_up {
                        break 'browsing;
                    }
                }
                Act::Paged(p) => {
                    let p = p.max(0) as usize;
                    if p < b.pages() {
                        b.page = p;
                    }
                }
                Act::MenuChosen(i) => {
                    let i = i.max(0) as usize;
                    match b.menu {
                        browse::Menu::Row(row) => {
                            b.menu = browse::Menu::None;
                            view::row_action(&win, &mut b, row, i);
                            if i == 0 {
                                kb = keyboard::Keyboard::new(view::COMMIT_RENAME);
                                view::press_keys(&win, &kb.caps(), press::CLEAR);
                            }
                        }
                        browse::Menu::Overflow => {
                            b.menu = browse::Menu::None;
                            match browse::OverflowAction::of_row(i) {
                                Some(browse::OverflowAction::NewFolder) => {
                                    b.sheet_notice.clear();
                                    win.set_sheet_text("".into());
                                    b.sheet = browse::Sheet::NewFolder;
                                    kb = keyboard::Keyboard::new(view::COMMIT_MAKE);
                                    view::press_keys(&win, &kb.caps(), press::CLEAR);
                                    inhibit.arm(Instant::now());
                                }
                                Some(browse::OverflowAction::ToggleHidden) => {
                                    b.hidden = !b.hidden;
                                    b.page = 0;
                                    b.rescan(storage.available());
                                storage.filter(&mut b);
                                }
                                None => {}
                            }
                        }
                        browse::Menu::None => {}
                    }
                }
                Act::MovePicked(i) => {
                    let picked = i.max(0) as usize;
                    let taken = std::mem::replace(&mut b.sheet, browse::Sheet::None);
                    if let browse::Sheet::Move { row, folders, .. } = taken {
                        if let Some(f) = folders.get(picked) {
                            if f.current {
                                // The folder it is already in. It is drawn like
                                // every other row and it simply does nothing,
                                // which is this UI's rule rather than a grey.
                                b.sheet = browse::Sheet::Move {
                                    row,
                                    name: b
                                        .entries
                                        .get(row)
                                        .map(|e| e.name.clone())
                                        .unwrap_or_default(),
                                    folders: folders.clone(),
                                    page: win.get_move_page().max(0) as usize,
                                };
                            } else {
                                let id = b
                                    .entries
                                    .get(row)
                                    .map(|e| e.id())
                                    .unwrap_or(files::FileId { size: 0, mtime: 0 });
                                let Some(entry)=b.entries.get(row) else {
                                    b.notice="That file is no longer listed.".into();continue;
                                };
                                let from=b.here.join(&entry.name);
                                let to=f.path.join(&entry.name);
                                match moves::run(&from,&to,||b.move_into(row, &f.path.clone(), id)) {
                                    Ok(()) => {
                                        say!(
                                            "libra2-files: moved row {row} into {}",
                                            f.path.display()
                                        );
                                        b.notice.clear();
                                    }
                                    Err(why) => b.notice = why,
                                }
                                b.rescan(storage.available());
                                storage.filter(&mut b);
                            }
                        }
                    }
                }
                Act::SheetCancelled => {
                    b.sheet = browse::Sheet::None;
                    b.sheet_notice.clear();
                    view::close_board(&win);
                    inhibit.clear();
                }
                Act::SheetCommitted => {
                    let done = view::commit(&mut b, &win, &mut kb);
                    if done {
                        view::close_board(&win);
                        inhibit.clear();
                        b.rescan(storage.available());
                                storage.filter(&mut b);
                    }
                }
                Act::Key(i) => {
                    // ONE KEYSTROKE, ONE PANEL UPDATE. The cap goes down, the
                    // key's effect runs, and the pass below draws both in one
                    // damaged region: libra2-ui/src/press.rs carries the argument and
                    // the measurement.
                    //
                    // The keystroke goes to the WINDOW and not to a screen,
                    // which is the launcher's own arrangement and the reason
                    // the rename sheet needed no plumbing of its own: whatever
                    // TextInput has focus receives it, and the commit key is a
                    // Key::Return that the field turns into `accepted`.
                    // `keyboard::dispatch` owns what the events are, so this
                    // loop, the launcher's and the hit test deliver the
                    // identical sequence.
                    let emit = kb.press(i.max(0) as usize);
                    let down = if emit.relabelled { press::CLEAR } else { i };
                    view::press_keys(&win, &kb.caps(), down);
                    keyboard::dispatch(win.window(), &emit);
                    // The letter lands in a TextInput and the cap goes down,
                    // and neither of those is anything the browser can see.
                    owed = owed.max(browse::Frame::InPage);
                }
            }
        }

        // --- and what the pass owes the panel -------------------------------
        //
        // The browser's own answer, folded in with what the window was already
        // owed. A tap on paper, a finger dragged and lifted, a wake with no action: all of them land here owing
        // nothing, and a pass that owes nothing publishes nothing and paints
        // nothing.
        let after = b.shown();
        let owed = owed.max(browse::frame_between(&shown, &after));
        if let Some(reason) = panel.take_refresh(view::reason_for(owed)) {
            if owed == browse::Frame::Screen {
                // The line the bench reads to tell whether the flash the page
                // change asked for actually fired. `libra2-launcher/src/lib.rs` says the same
                // thing for the same reason and in nearly the same words.
                say!("libra2-files: the page changed, so the whole panel is cleaned");
            }
            view::publish(&win, &b, &installed);
            shown = after;
            if win.get_keyboard_showing() {
                let mut zones = twotone::Zones::new(twotone::shipped());
                let logical_w = (lw as f32 / scale).round() as usize;
                let logical_h = (lh as f32 / scale).round() as usize;
                let top = (win.get_keyboard_top() as usize + 1).min(logical_h);
                zones.add((0,top,logical_w,logical_h-top));
                zones.add((win.get_typing_field_x() as usize,win.get_typing_field_y() as usize,
                    win.get_typing_field_w() as usize,win.get_typing_field_h() as usize));
                let zones = zones.scaled(scale);
                libra2_ui::typing::draw(&window,&panel,&mut frame,lw,
                    refresh::for_reason(reason),&zones,twotone::Ink::Normal);
            } else {
                view::draw(&window, &panel, &mut frame, lw, reason);
            }
            let took = began.elapsed().as_millis();
            if took > SLOW_PASS_MS {
                say!(
                    "libra2-files: that pass took {took} ms from the event to the update, \
                     which is over the {SLOW_PASS_MS} ms a tap is answered in. Nothing \
                     between a tap and its frame should walk the card."
                );
            }
        }

        // AND THEN SLEEP UNTIL SOMETHING HAPPENS. `poll` never blocks, so a
        // loop without this would spin a CPU on a battery-powered device for
        // as long as the app is open. A finger, a page key or a signal wakes it immediately.
        // Round 97: nothing of this app's own runs between inputs, so
        // every wait is quiet and the device may sleep behind the screen.
        if let Err(e) = panel.wait(
            &inputs,
            &[],
            libra2_ui::appsleep::Wait::quiet(IDLE_WAIT_MS),
            &window,
        ) {
            say!("libra2-files: lost idle work ownership: {e}");
            break 'browsing;
        }
    }

    // The request, written after the panel is given back rather than before,
    // which is the shape section 4a's own release file takes: the file means
    // "this is what I was asked to open", and the launcher reads it once this
    // process has gone.
    if let Some(path) = asked {
        match std::env::var(apps::ASK_VAR) {
            Ok(file) if !file.is_empty() => {
                let line = format!("{}{}\n", apps::ASK_KEY, path.display());
                match std::fs::write(&file, line) {
                    Ok(()) => say!(
                        "libra2-files: asking the launcher to open {}",
                        path.display()
                    ),
                    Err(e) => {
                        say!("libra2-files: cannot write {file}: {e}");
                        code = EXIT_FAILED;
                    }
                }
            }
            _ => {
                // A launcher too old to have handed us the variable. Say so
                // rather than exiting silently on a tap that did nothing.
                say!(
                    "libra2-files: {} is not set, so there is nowhere to ask for {} to be \
                     opened. Tap it in My Library instead.",
                    apps::ASK_VAR,
                    path.display()
                );
                code = EXIT_FAILED;
            }
        }
    }

    say!("libra2-files: closing.");
    code
}


/// Raw touch to the surface's own coordinates.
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
    panel.app_touch_to_logical(fx.min(pw - 1), fy.min(ph - 1))
}

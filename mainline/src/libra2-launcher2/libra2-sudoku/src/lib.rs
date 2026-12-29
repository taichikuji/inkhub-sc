//! libra2-sudoku: a grid, five levels and a pencil (round 41b).
//!
//! # The ruling, and what it asked for
//!
//! > "Games: chess against GNU Chess, sudoku, 2048" (6 September 2026).
//!
//! # The survey came first and came back empty
//!
//! `docs/apps.md`'s use-OSS rule asks for one before a line is written. For
//! chess it came back with an engine to talk to over a pipe; here it comes
//! back the way it did for the Calculator in round 41a. There are sudoku
//! crates, and every one of them is a dependency to vendor into a static armv7
//! build in order to save about two hundred lines of backtracking that
//! `libra2-ui/src/sudokugrid.rs` can hold and `cargo test` can prove. The part worth
//! writing carefully is the GENERATOR, and no library would have got a
//! five-level e-ink generator right for us anyway: the levels are a decision
//! about who is holding the device, not a library's constant.
//!
//! # What this file is
//!
//! The loop between a panel and a touch node, and nothing else. Every decision
//! in it belongs to a module `cargo test` walks: `sudokugrid` is the rules,
//! `sudokugen` is where a puzzle comes from, `sudokugame` is what a tap did,
//! `sudokulayout` is where everything is and `sudokupaint` says whether the
//! panel is touched at all.
//!
//! # Failures
//!
//! One sentence on stderr and a non-zero exit, every time.

use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};

// ---------------------------------------------------------------------------
// The shared crate's. One copy of each, compiled once for the whole
// workspace, under the names this file has always used them by.

// The shared crate's macros, `say!` above all: `#[macro_use]` on the
// extern crate is what puts it in front of every module of this one,
// exactly as `#[macro_use] mod log;` did when there was one crate.
#[macro_use]
extern crate libra2_ui;
pub use libra2_ui::log;

pub use libra2_ui::mxcfb;
pub use libra2_ui::refresh;
pub use libra2_ui::twotone;
pub use libra2_ui::keyboard;
pub use libra2_ui::term;
pub use libra2_ui::termdraw;
pub use libra2_ui::fb;
pub use libra2_ui::input;
pub use libra2_ui::orient;
pub use libra2_ui::press;
pub use libra2_ui::clock;
// AND `listgeom` COMES WITH THE CLOCK (round 60): `clock::ROWS` is
// `listgeom::ZONES.rows()`, so the module that decides how many rows a list
// holds has to be here or this binary does not link. It imports nothing, and
// link-time dead code elimination takes it back out of an app with no list.
pub use libra2_ui::listgeom;
pub use libra2_ui::frontlight_table;
pub use libra2_ui::sysfs;
// AND THE STATUS STRIP'S OWN MODEL (round 48): which of the six controls
// answer in this process, what each one opens, the four facts the strip
// shows and the frontlight the sun's sheet drives. It is the shared
// crate's, so `cargo test` walks it once whichever binary is built.
pub use libra2_ui::strip;
// The app's own. The first five are `libra2-launcher/src/lib.rs`'s as well, so the crate's
// ordinary `cargo test` walks them; the last two name a generated Slint module
// and only the three programs that draw this screen can compile them.
pub use libra2_ui::sudokugrid;
pub use libra2_ui::sudokugen;
#[allow(dead_code)]
pub mod sudokugame;
#[allow(dead_code)]
pub mod sudokulayout;
#[allow(dead_code)]
pub mod sudokupaint;
#[allow(dead_code)]
pub mod sudokuview;
pub mod sudokuui;

use sudokugame::{Game, Tap};
use sudokulayout::{Key, DIGITS};

const FB_PATH: &str = "/dev/fb0";
const EXIT_FAILED: i32 = 1;

/// How long the loop waits for a finger before waking to look around.
const IDLE_WAIT_MS: i32 = -1;
/// The same wait while the device is being followed round.
const AUTO_ROTATE_WAIT_MS: i32 = 500;
/// How long a pass may take before it is worth a line in the log.
const SLOW_PASS_MS: u128 = 250;

/// The level a device with no saved puzzle opens on.
///
/// THE MIDDLE ONE. A reader who has never opened this app should be handed a
/// puzzle they can finish, and the level control is right there when they want
/// another.
const FIRST_LEVEL: sudokugen::Level = sudokugen::Level::Steady;

struct SudokuPlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for SudokuPlatform {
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

/// One thing this app has been asked to do, recorded by a Slint callback and
/// performed by the loop. A QUEUE AND NOT A CLOSURE THAT ACTS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    LightOpened,
    LightClosed,
    LightChanged,
    Cell(usize),
    Cap(usize),
    Back,
}

type Queue = Rc<RefCell<std::collections::VecDeque<Act>>>;

fn wire(win: &sudokuui::SudokuWindow, q: &Queue) {
    {
        let q = q.clone();
        win.on_cell_pressed(move |i| q.borrow_mut().push_back(Act::Cell(i.max(0) as usize)));
    }
    {
        let q = q.clone();
        win.on_cap_pressed(move |i| q.borrow_mut().push_back(Act::Cap(i.max(0) as usize)));
    }
    {
        let q = q.clone();
        win.on_back(move || q.borrow_mut().push_back(Act::Back));
    }
    {
        let q = q.clone();
        win.on_light_pressed(move || q.borrow_mut().push_back(Act::LightOpened));
    }
    {
        let q = q.clone();
        win.on_light_dismissed(move || q.borrow_mut().push_back(Act::LightClosed));
    }
    {
        let q = q.clone();
        win.on_light_changed(move || q.borrow_mut().push_back(Act::LightChanged));
    }
}

static STOPPING: AtomicBool = AtomicBool::new(false);

extern "C" fn on_term(_sig: libc::c_int) {
    STOPPING.store(true, Ordering::SeqCst);
}

fn install_term() {
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = on_term as usize;
        sa.sa_flags = 0;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(libc::SIGTERM, &sa, std::ptr::null_mut());
        libc::sigaction(libc::SIGINT, &sa, std::ptr::null_mut());
    }
}

pub fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    install_term();

    let save = save_path();

    let fb_path = std::env::var("LIBRA2_FB").unwrap_or_else(|_| FB_PATH.to_string());
    let mut panel = match libra2_ui::appsleep::Surface::open(&fb_path) {
        Ok(p) => p,
        Err(e) => {
            say!("libra2-sudoku: cannot open {fb_path}: {e}");
            return EXIT_FAILED;
        }
    };

    let auto_rotate = orient::app_auto_rotate();
    let mut following = false;
    if auto_rotate {
        match orient::read(Path::new(&orient::file_path())) {
            Ok(Some(o)) => {
                panel.rotation = rotation_of(o);
                say!("libra2-sudoku: the device is {}, so that is the way up", o.as_str());
            }
            Ok(None) => {}
            Err(e) => say!("libra2-sudoku: the orientation file says {e}"),
        }
    }

    // THE PUZZLE, OFF THE CARD IF THERE IS ONE.
    let mut game = match std::fs::read_to_string(&save) {
        Ok(text) => match Game::from_save(&text) {
            Ok(g) => {
                say!(
                    "libra2-sudoku: resuming the {} puzzle on the card, {} to go",
                    g.level().as_str(),
                    g.gaps()
                );
                g
            }
            Err(why) => {
                say!("libra2-sudoku: {} will not load: {why}", save.display());
                say!("libra2-sudoku: making a new puzzle rather than refusing to open");
                Game::new(FIRST_LEVEL, fresh_seed())
            }
        },
        Err(_) => Game::new(FIRST_LEVEL, fresh_seed()),
    };

    let (mut lw, mut lh) = panel.logical_size();
    let mut layout = match sudokulayout::lay_out(lw as i32, lh as i32, game.level(), game.pencil) {
        Ok(l) => l,
        Err(why) => {
            say!("libra2-sudoku: {why}");
            return EXIT_FAILED;
        }
    };

    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    if let Err(e) = slint::platform::set_platform(Box::new(SudokuPlatform {
        window: window.clone(),
        start: Instant::now(),
    })) {
        say!("libra2-sudoku: Slint would not take the platform: {e:?}");
        return EXIT_FAILED;
    }
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
    let win = match sudokuui::SudokuWindow::new() {
        Ok(win) => win,
        Err(e) => {
            say!("libra2-sudoku: the window would not build: {e:?}");
            return EXIT_FAILED;
        }
    };
    let preferences = libra2_ui::prefs::Store::open(Path::new(sysfs::BOOKS_MOUNT), Path::new(libra2_ui::prefs::MOUNTS)).load();
    win.global::<sudokuui::Appearance>().set_dark(preferences.dark_mode);
    let queue: Queue = Rc::new(RefCell::new(std::collections::VecDeque::new()));
    wire(&win, &queue);
    win.set_has_frontlight(libra2_ui::platform::capabilities().frontlight);
    if let Ok(label) = std::env::var("LIBRA2_APP_BACK_LABEL") {
        if !label.trim().is_empty() { win.set_back_label(label.into()); }
    }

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

    let mut down = sudokuview::NONE;
    let mut settle_at: Option<Instant> = None;

    sudokuview::publish_page(&win, &layout);
    sudokuview::publish(&win, &layout, &game, down);

    let mut frame = vec![Rgb565Pixel(0xffff); lw * lh];
    let mut inputs = match input::Input::open_watching(input::Watch::PagesAndTouch) {
        Ok(inputs) => inputs,
        Err(e) => {
            say!("libra2-sudoku: cannot read /dev/input: {e}");
            return EXIT_FAILED;
        }
    };
    let (x_min, x_max, y_min, y_max) = (inputs.x_min, inputs.x_max, inputs.y_min, inputs.y_max);
    let mirror_x = libra2_ui::platform::touch_mirror_x();

    let mut inhibit = input::Inhibit::new();
    inhibit.arm(Instant::now());
    let mut admitted = false;

    sudokuview::draw(&window, &panel, &mut frame, lw, refresh::Reason::ScreenChange);
    say!(
        "libra2-sudoku: open on a {lw}x{lh} surface, {} px cells, keys {}",
        layout.cell,
        if layout.caps_beside { "beside the grid" } else { "under the grid" }
    );

    let mut shown = sudokupaint::shown(&game, &layout.caps, down);

    'working: loop {
        if STOPPING.load(Ordering::SeqCst) {
            say!("libra2-sudoku: asked to stop.");
            break 'working;
        }
        match panel.checkpoint(&STOPPING, &mut inputs, &mut inhibit, || {
            write_save(&save, &game);
        }) {
            Ok(libra2_ui::appsleep::Wake::Idle) => {},
            Ok(libra2_ui::appsleep::Wake::Stopped) => break 'working,
            Ok(libra2_ui::appsleep::Wake::Resumed) => {
                admitted = false;
                down = sudokuview::NONE;
                settle_at = None;
                queue.borrow_mut().clear();
                window.dispatch_event(WindowEvent::PointerExited);
                say!("libra2-sudoku: resumed game; full wake refresh");
            }
            Err(e) => {
                say!("libra2-sudoku: sleep handover failed: {e}");
                return EXIT_FAILED;
            }
        }
        let began = Instant::now();
        let mut owed = sudokupaint::Frame::None;

        for event in inputs.poll() {
            let event = orient::through(event, panel.rotation);
            match event {
                input::Event::TouchDown { x, y } => {
                    admitted = inhibit.accepts(Instant::now());
                    if !admitted {
                        continue;
                    }
                    let (lx, ly) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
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
                    if !admitted {
                        continue;
                    }
                    let (lx, ly) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
                    let position = slint::LogicalPosition::new(lx as f32, ly as f32);
                    window.dispatch_event(WindowEvent::PointerReleased {
                        position,
                        button: PointerEventButton::Left,
                    });
                    window.dispatch_event(WindowEvent::PointerExited);
                }
                // THE PAGE KEYS DO NOTHING HERE, for the Calculator's own
                // reason: they turn a page everywhere else on this device and
                // this screen has none.
                _ => {}
            }
        }

        // --- what the presses asked for -------------------------------------
        let acts: Vec<Act> = queue.borrow_mut().drain(..).collect();
        let mut relaid = false;
        for act in acts {
            let tap = match act {
                Act::LightOpened => {
                    win.set_light_open(true);
                    owed = owed.max(sudokupaint::Frame::WholeGrid);
                    continue;
                }
                Act::LightClosed => {
                    win.set_light_open(false);
                    owed = owed.max(sudokupaint::Frame::WholeGrid);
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
                        say!("libra2-sudoku: the frontlight refused: {why}");
                    }
                    owed = owed.max(sudokupaint::Frame::InPage);
                    continue;
                }
                Act::Back => break 'working,
                Act::Cell(i) => {
                    if win.get_light_open() { continue; }
                    Tap::Cell(i)
                },
                Act::Cap(i) => {
                    if win.get_light_open() { continue; }
                    let Some(cap) = layout.caps.get(i) else {
                        say!("libra2-sudoku: cap {i} is not on a board of {}", layout.caps.len());
                        continue;
                    };
                    down = i as i32;
                    settle_at = Some(Instant::now() + press::IDLE);
                    match cap.key {
                        Key::Digit(v) => Tap::Digit(v),
                        Key::Control(c) => Tap::Control(c),
                    }
                }
            };
            let level_was = game.level();
            let pencil_was = game.pencil;
            if game.tap(tap) {
                write_save(&save, &game);
            }
            if game.level() != level_was || game.pencil != pencil_was {
                relaid = true;
            }
        }
        if relaid {
            match sudokulayout::lay_out(lw as i32, lh as i32, game.level(), game.pencil) {
                Ok(l) => {
                    layout = l;
                    sudokuview::publish_page(&win, &layout);
                }
                Err(why) => say!("libra2-sudoku: the keys would not lay out: {why}"),
            }
        }

        // --- the cap goes back up, once, after the last press ---------------
        if let Some(at) = settle_at {
            if Instant::now() >= at {
                settle_at = None;
                down = sudokuview::NONE;
            }
        }

        // --- and which way up the device is ---------------------------------
        if auto_rotate {
            following = false;
            match orient::read(Path::new(&orient::file_path())) {
                Ok(Some(o)) => {
                    following = true;
                    let want = rotation_of(o);
                    if want != panel.rotation {
                        match turn(&mut panel, want, &window, &mut frame, &game) {
                            Ok((nw, nh, fresh)) => {
                                lw = nw;
                                lh = nh;
                                layout = fresh;
                                sudokuview::publish_page(&win, &layout);
                                sudokuview::publish(&win, &layout, &game, down);
                                sudokuview::draw(
                                    &window,
                                    &panel,
                                    &mut frame,
                                    lw,
                                    panel.take_refresh(Some(refresh::Reason::Orientation)).unwrap(),
                                );
                                shown = sudokupaint::shown(&game, &layout.caps, down);
                                say!(
                                    "libra2-sudoku: turned to {}, a {lw}x{lh} surface with {} px \
                                     cells",
                                    o.as_str(),
                                    layout.cell
                                );
                                continue;
                            }
                            Err(why) => say!("libra2-sudoku: that turn was refused: {why}"),
                        }
                    }
                }
                Ok(None) => {}
                Err(e) => say!("libra2-sudoku: the orientation file says {e}"),
            }
        }

        // --- and what the pass owes the panel -------------------------------
        let after = sudokupaint::shown(&game, &layout.caps, down);
        let owed = owed.max(sudokupaint::frame_between(&shown, &after));
        if let Some(reason) = panel.take_refresh(owed.reason()) {
            sudokuview::publish(&win, &layout, &game, down);
            shown = after;
            sudokuview::draw(&window, &panel, &mut frame, lw, reason);
            let took = began.elapsed().as_millis();
            if took > SLOW_PASS_MS {
                say!(
                    "libra2-sudoku: that pass took {took} ms from the press to the update, which \
                     is over the {SLOW_PASS_MS} ms a tap is answered in."
                );
            }
        }

        // Round 97: a settling press is work; a rotation follow and a wait
        // for input are quiet, and the device may sleep behind the screen.
        let wait = libra2_ui::appsleep::Wait::press_follow_idle(
            settle_at.is_some(),
            following,
            AUTO_ROTATE_WAIT_MS,
            IDLE_WAIT_MS,
        );
        if let Err(e) = panel.wait(&inputs, &[], wait, &window) {
            say!("libra2-sudoku: lost idle work ownership: {e}");
            break 'working;
        }
    }

    write_save(&save, &game);
    say!("libra2-sudoku: closing.");
    0
}

/// Where the saved puzzle lives. The card first, p1 second, this app's own
/// directory last. `libra2-chess/src/lib.rs::save_path`'s own rule and its reason: a
/// half-filled puzzle is not a cache.
fn save_path() -> PathBuf {
    libra2_ui::platform::session::AppStorage::from_env().save_file(sudokugame::SAVE_FILE)
}

fn write_save(path: &Path, game: &Game) {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(dir);
        }
    }
    if let Err(e) = std::fs::write(path, game.to_save()) {
        say!("libra2-sudoku: could not write {}: {e}", path.display());
    }
}

/// A seed for a puzzle nobody has seen.
///
/// THE CLOCK, and it is the only source of newness this device has that is not
/// a file. There is no `/dev/urandom` read here because there is nothing
/// secret about a sudoku, and a puzzle that is the same on two devices at the
/// same second is a puzzle two people could compare notes on.
fn fresh_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
}

/// Which quarter turn each of the daemon's four words asks for.
/// `libra2-calculator/src/lib.rs::rotation_of`, and the same doubt about which
/// landscape is which.
fn rotation_of(o: orient::Orientation) -> fb::Rotation {
    o.app_rotation()
}

/// Turn the panel, and everything that has to change shape with it.
///
/// A TURN IS A RELAYOUT. The puzzle is untouched: a reader who turns the
/// device halfway through has turned the device, not started again.
fn turn(
    panel: &mut fb::Framebuffer,
    want: fb::Rotation,
    window: &Rc<MinimalSoftwareWindow>,
    frame: &mut Vec<Rgb565Pixel>,
    game: &Game,
) -> Result<(usize, usize, sudokulayout::Layout), String> {
    let before = panel.logical_size();
    let was = panel.rotation;
    panel.rotation = want;
    let (lw, lh) = panel.logical_size();
    let layout = match sudokulayout::lay_out(lw as i32, lh as i32, game.level(), game.pencil) {
        Ok(l) => l,
        Err(why) => {
            panel.rotation = was;
            return Err(why);
        }
    };
    libra2_ui::appsleep::resize_reused(window, frame, before, (lw, lh));
    Ok((lw, lh, layout))
}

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

/// The nine digits come first in the cap model, which is the one fact the loop
/// above takes from the layout without asking. Named so a reader of this file
/// can see it is not a guess.
#[allow(dead_code)]
const DIGIT_CAPS: usize = DIGITS;

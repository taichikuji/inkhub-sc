//! libra2-2048: sixteen squares and a swipe (round 41b).
//!
//! # The ruling, and what it asked for
//!
//! > "Games: chess against GNU Chess, sudoku, 2048" (6 September 2026).
//!
//! # The survey, and what was reused
//!
//! `docs/apps.md`'s use-OSS rule asks for one before a line is written, and
//! for 2048 the answer is unusual enough to be worth stating. The original is
//! Gabriele Cirulli's, MIT, and it is 400 lines of JavaScript with a DOM under
//! it: there is no JavaScript on this image and there is not going to be one.
//! So what is reused is the RULE rather than the code, transcribed from
//! `Grid.js` and `GameManager.js` into `libra2-2048/src/tilesboard.rs` and held to the
//! original's own behaviour by four tests, one per sentence of it. That is the
//! honest reading of the rule: what must not be reinvented is the THING, and
//! the thing here is four sentences about how tiles merge.
//!
//! # This is the one app of ours that is not tapped
//!
//! Every other screen on this device answers a tap. This one answers a swipe,
//! because 2048 is a swipe: the whole page under the title is one area, a
//! finger going down and coming up somewhere else on it is a direction, and
//! `libra2-2048/src/tilesboard.rs::swipe_of` is the pure function that decides which. The
//! one thing that IS tapped is the New game control, and the swipe area stops
//! where its target starts.
//!
//! # One partial refresh per move, which is the brief's own words
//!
//! There is no animation and there is no intermediate state. A swipe is read,
//! the board it arrives at is computed, the new tile is placed, and the whole
//! of that reaches the glass in one update. `libra2-hittest/src/main.rs` counts what
//! the driver is handed and holds this app to it.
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
// The generator's own xorshift, which this app takes rather than writing a
// second one: a game resumed off the card carries on with the tiles it was
// going to get, and that is the generator's STATE in a file.
pub use libra2_ui::sudokugrid;
pub use libra2_ui::sudokugen;
// The app's own. They were declared by the launcher as well until round 50,
// so that one `cargo test` walked them; they are tested in this crate now.
#[allow(dead_code)]
pub mod tilesboard;
#[allow(dead_code)]
pub mod tilesgame;
#[allow(dead_code)]
pub mod tileslayout;
#[allow(dead_code)]
pub mod tilespaint;
#[allow(dead_code)]
pub mod tilesview;
pub mod tilesui;

use tilesboard::swipe_of;
use tilesgame::Game;
use tileslayout::Control;

const FB_PATH: &str = "/dev/fb0";
const EXIT_FAILED: i32 = 1;

const IDLE_WAIT_MS: i32 = -1;
const AUTO_ROTATE_WAIT_MS: i32 = 500;
const SLOW_PASS_MS: u128 = 250;

struct TilesPlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for TilesPlatform {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    LightOpened,
    LightClosed,
    LightChanged,
    Cap(usize),
    Back,
}

type Queue = Rc<RefCell<std::collections::VecDeque<Act>>>;

fn wire(win: &tilesui::TilesWindow, q: &Queue) {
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
            say!("libra2-2048: cannot open {fb_path}: {e}");
            return EXIT_FAILED;
        }
    };

    let auto_rotate = orient::app_auto_rotate();
    let mut following = false;
    if auto_rotate {
        match orient::read(Path::new(&orient::file_path())) {
            Ok(Some(o)) => {
                panel.rotation = rotation_of(o);
                say!("libra2-2048: the device is {}, so that is the way up", o.as_str());
            }
            Ok(None) => {}
            Err(e) => say!("libra2-2048: the orientation file says {e}"),
        }
    }

    // THE GAME, OFF THE CARD IF THERE IS ONE. A board that will not load costs
    // the game and never the record: the best score is read out of the same
    // file on its own, which is what `Game::best_of` is for.
    let text = std::fs::read_to_string(&save).unwrap_or_default();
    let mut game = match Game::from_save(&text) {
        Ok(g) => {
            say!(
                "libra2-2048: resuming the game on the card, {} moves in, {} and best {}",
                g.moves,
                g.score,
                g.best
            );
            g
        }
        Err(why) => {
            if !text.is_empty() {
                say!("libra2-2048: {} will not load: {why}", save.display());
                say!("libra2-2048: starting a new game and keeping the best score");
            }
            Game::new(fresh_seed(), Game::best_of(&text).unwrap_or(0))
        }
    };

    let (mut lw, mut lh) = panel.logical_size();
    let mut layout = match tileslayout::lay_out(lw as i32, lh as i32) {
        Ok(l) => l,
        Err(why) => {
            say!("libra2-2048: {why}");
            return EXIT_FAILED;
        }
    };

    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    if let Err(e) = slint::platform::set_platform(Box::new(TilesPlatform {
        window: window.clone(),
        start: Instant::now(),
    })) {
        say!("libra2-2048: Slint would not take the platform: {e:?}");
        return EXIT_FAILED;
    }
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
    let win = match tilesui::TilesWindow::new() {
        Ok(win) => win,
        Err(e) => {
            say!("libra2-2048: the window would not build: {e:?}");
            return EXIT_FAILED;
        }
    };
    let preferences = libra2_ui::prefs::Store::open(Path::new(sysfs::BOOKS_MOUNT), Path::new(libra2_ui::prefs::MOUNTS)).load();
    win.global::<tilesui::Appearance>().set_dark(preferences.dark_mode);
    let queue: Queue = Rc::new(RefCell::new(std::collections::VecDeque::new()));
    wire(&win, &queue);
    win.set_has_frontlight(libra2_ui::platform::capabilities().frontlight);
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

    let mut down = tilesview::NONE;
    let mut settle_at: Option<Instant> = None;

    tilesview::publish_page(&win, &layout);
    tilesview::publish(&win, &layout, &game, down);

    let mut frame = vec![Rgb565Pixel(0xffff); lw * lh];
    let mut inputs = match input::Input::open_watching(input::Watch::PagesAndTouch) {
        Ok(inputs) => inputs,
        Err(e) => {
            say!("libra2-2048: cannot read /dev/input: {e}");
            return EXIT_FAILED;
        }
    };
    let (x_min, x_max, y_min, y_max) = (inputs.x_min, inputs.x_max, inputs.y_min, inputs.y_max);
    let mirror_x = libra2_ui::platform::touch_mirror_x();

    let mut inhibit = input::Inhibit::new();
    inhibit.arm(Instant::now());
    let mut admitted = false;

    // WHERE THE FINGER WENT DOWN, which is the whole of the swipe reader. It
    // is here in the loop rather than in a module because it is two integers
    // and the DECISION it feeds is `tilesboard::swipe_of`, which is pure and
    // which `cargo test` walks.
    let mut down_at: Option<(i32, i32)> = None;

    tilesview::draw(&window, &panel, &mut frame, lw, refresh::Reason::ScreenChange);
    say!(
        "libra2-2048: open on a {lw}x{lh} surface, {} px tiles, a swipe is {} px",
        layout.cell,
        layout.least_swipe()
    );

    let mut shown = tilespaint::shown(&game, &layout.caps, down);

    'working: loop {
        if STOPPING.load(Ordering::SeqCst) {
            say!("libra2-2048: asked to stop.");
            break 'working;
        }
        match panel.checkpoint(&STOPPING, &mut inputs, &mut inhibit, || {
            write_save(&save, &game);
        }) {
            Ok(libra2_ui::appsleep::Wake::Idle) => {},
            Ok(libra2_ui::appsleep::Wake::Stopped) => break 'working,
            Ok(libra2_ui::appsleep::Wake::Resumed) => {
                admitted = false;
                down_at = None;
                down = tilesview::NONE;
                settle_at = None;
                queue.borrow_mut().clear();
                window.dispatch_event(WindowEvent::PointerExited);
                say!("libra2-2048: resumed board; full wake refresh");
            }
            Err(e) => {
                say!("libra2-2048: sleep handover failed: {e}");
                return EXIT_FAILED;
            }
        }
        let began = Instant::now();
        let mut owed = tilespaint::Frame::None;
        let mut swiped = None;

        for event in inputs.poll() {
            let event = orient::through(event, panel.rotation);
            match event {
                input::Event::TouchDown { x, y } => {
                    admitted = inhibit.accepts(Instant::now());
                    if !admitted {
                        continue;
                    }
                    let (lx, ly) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
                    down_at = Some((lx as i32, ly as i32));
                    let position = slint::LogicalPosition::new(lx as f32, ly as f32);
                    window.dispatch_event(WindowEvent::PointerMoved { position });
                    window.dispatch_event(WindowEvent::PointerPressed {
                        position,
                        button: PointerEventButton::Left,
                    });
                }
                // A MOVE IS NOT DISPATCHED AT THE WINDOW, and that is this
                // app's one difference from the other two. Slint's own
                // TouchArea cancels a click when the pointer leaves it, which
                // is exactly what a swipe does; the control still gets its
                // press and its release, and the swipe is read off the two
                // points below rather than out of the drag.
                input::Event::TouchMove { x, y } => {
                    if admitted && win.get_light_open() {
                        let (lx, ly) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
                        window.dispatch_event(WindowEvent::PointerMoved {
                            position: slint::LogicalPosition::new(lx as f32, ly as f32),
                        });
                    }
                }
                input::Event::TouchUp { x, y } => {
                    if !admitted {
                        continue;
                    }
                    let (lx, ly) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
                    let position = slint::LogicalPosition::new(lx as f32, ly as f32);
                    if let Some((sx, sy)) = down_at.take() {
                        if !win.get_light_open() && layout.in_swipe_area(sx, sy) {
                            swiped =
                                swipe_of(lx as i32 - sx, ly as i32 - sy, layout.least_swipe());
                        }
                    }
                    // The control's own press still has to complete, because
                    // a finger that went down on New game and came back up on
                    // it is a tap and not a swipe.
                    if swiped.is_none() {
                        window.dispatch_event(WindowEvent::PointerReleased {
                            position,
                            button: PointerEventButton::Left,
                        });
                    }
                    window.dispatch_event(WindowEvent::PointerExited);
                }
                _ => {}
            }
        }

        if let Some(dir) = swiped {
            if game.swipe(dir) {
                write_save(&save, &game);
            }
        }

        // --- what the presses asked for -------------------------------------
        let acts: Vec<Act> = queue.borrow_mut().drain(..).collect();
        for act in acts {
            match act {
                Act::LightOpened => {
                    win.set_light_open(true);
                    owed = owed.max(tilespaint::Frame::WholeBoard);
                    continue;
                }
                Act::LightClosed => {
                    win.set_light_open(false);
                    owed = owed.max(tilespaint::Frame::WholeBoard);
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
                        say!("libra2-2048: the frontlight refused: {why}");
                    }
                    owed = owed.max(tilespaint::Frame::InPage);
                    continue;
                }
                Act::Back => break 'working,
                Act::Cap(i) => {
                    if win.get_light_open() { continue; }
                    let Some(cap) = layout.caps.get(i) else {
                        say!("libra2-2048: cap {i} is not on a page of {}", layout.caps.len());
                        continue;
                    };
                    down = i as i32;
                    settle_at = Some(Instant::now() + press::IDLE);
                    match cap.control {
                        Control::NewGame => {
                            game.restart(fresh_seed());
                            write_save(&save, &game);
                        }
                    }
                }
            }
        }

        if let Some(at) = settle_at {
            if Instant::now() >= at {
                settle_at = None;
                down = tilesview::NONE;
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
                        match turn(&mut panel, want, &window, &mut frame) {
                            Ok((nw, nh, fresh)) => {
                                lw = nw;
                                lh = nh;
                                layout = fresh;
                                tilesview::publish_page(&win, &layout);
                                tilesview::publish(&win, &layout, &game, down);
                                tilesview::draw(
                                    &window,
                                    &panel,
                                    &mut frame,
                                    lw,
                                    panel.take_refresh(Some(refresh::Reason::Orientation)).unwrap(),
                                );
                                shown = tilespaint::shown(&game, &layout.caps, down);
                                say!(
                                    "libra2-2048: turned to {}, a {lw}x{lh} surface with {} px \
                                     tiles",
                                    o.as_str(),
                                    layout.cell
                                );
                                continue;
                            }
                            Err(why) => say!("libra2-2048: that turn was refused: {why}"),
                        }
                    }
                }
                Ok(None) => {}
                Err(e) => say!("libra2-2048: the orientation file says {e}"),
            }
        }

        // --- and what the pass owes the panel -------------------------------
        let after = tilespaint::shown(&game, &layout.caps, down);
        let owed = owed.max(tilespaint::frame_between(&shown, &after));
        if let Some(reason) = panel.take_refresh(owed.reason()) {
            tilesview::publish(&win, &layout, &game, down);
            shown = after;
            tilesview::draw(&window, &panel, &mut frame, lw, reason);
            let took = began.elapsed().as_millis();
            if took > SLOW_PASS_MS {
                say!(
                    "libra2-2048: that pass took {took} ms from the swipe to the update, which is \
                     over the {SLOW_PASS_MS} ms a finger is answered in."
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
            say!("libra2-2048: lost idle work ownership: {e}");
            break 'working;
        }
    }

    write_save(&save, &game);
    say!("libra2-2048: closing.");
    0
}

/// Where the saved game lives. `libra2-chess/src/lib.rs::save_path`'s own rule.
fn save_path() -> PathBuf {
    libra2_ui::platform::session::AppStorage::from_env().save_file(tilesgame::SAVE_FILE)
}

fn write_save(path: &Path, game: &Game) {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(dir);
        }
    }
    if let Err(e) = std::fs::write(path, game.to_save()) {
        say!("libra2-2048: could not write {}: {e}", path.display());
    }
}

/// A seed for a game nobody has played. `libra2-sudoku/src/lib.rs::fresh_seed`.
fn fresh_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
}

fn rotation_of(o: orient::Orientation) -> fb::Rotation {
    o.app_rotation()
}

/// Turn the panel. A TURN IS A RELAYOUT and the board is untouched.
fn turn(
    panel: &mut fb::Framebuffer,
    want: fb::Rotation,
    window: &Rc<MinimalSoftwareWindow>,
    frame: &mut Vec<Rgb565Pixel>,
) -> Result<(usize, usize, tileslayout::Layout), String> {
    let before = panel.logical_size();
    let was = panel.rotation;
    panel.rotation = want;
    let (lw, lh) = panel.logical_size();
    let layout = match tileslayout::lay_out(lw as i32, lh as i32) {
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

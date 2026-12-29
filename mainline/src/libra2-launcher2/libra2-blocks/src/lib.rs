//! libra2-blocks: a ten by twenty field and seven shapes (round 41d).
//!
//! # The ruling, and what it asked for
//!
//! > "Blocks and Five letters first, Minesweeper and Solitaire as the next
//! > pair" (6 September 2026), and for this app: a ten by twenty field in ink
//! > and paper, the seven pieces, rotate by a tap on the field, move by a tap
//! > on the left or right third below it or by the page keys, drop by a swipe
//! > down, hold and next pieces beside the field, score, lines and level.
//!
//! # The survey, and what was reused
//!
//! `docs/apps.md`'s use-OSS rule asks for one before a line is written, and it
//! came back the way it came back for 2048: every open falling-blocks engine
//! is a PROGRAM, with a window, a renderer and a sound device in it, and there
//! is no crate that is only the rules. What is genuinely shared knowledge is
//! the seven shapes and their spawn states, which are the Tetris Guideline's
//! and are transcribed into `libra2-blocks/src/blocksboard.rs` with a test each.
//!
//! # The field is driven with the FAST waveform, and that is the whole design
//!
//! A piece falls a row every 800 ms at level 1 and every 200 ms at level 10.
//! The sixteen-level waveform on this panel takes about 400 ms and flashes, so
//! a game drawn with it would be unplayable and would strobe. The field is
//! therefore two levels by construction, `libra2-blocks/src/blocksview.rs::draw` cuts each
//! pass's damage on the field's boundary and blits the inside of it through
//! the quantiser, and `libra2-ui/src/fb.rs` then asks the driver for DU: about 260 ms,
//! no flash. The panels beside the field keep their greys and their own
//! update. `libra2-hittest/src/main.rs` reads the waveform off what the driver was
//! handed and holds this app to both halves.
//!
//! # A game that is put down is PAUSED
//!
//! A piece must never fall into a screen nobody is watching. So the game comes
//! off the card paused, the device waking under this app pauses it, and the
//! reader taps Resume. `libra2-blocks/src/blocksgame.rs::device_slept` is the decision and
//! it is pure.
//!
//! # Failures
//!
//! One sentence on stderr and a non-zero exit, every time.

use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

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
// second one: the bag goes on the card with its generator's STATE, so a game
// resumed off the card carries on with the pieces it was going to get.
pub use libra2_ui::sudokugrid;
pub use libra2_ui::sudokugen;
// The app's own. They were declared by the launcher as well until round 50,
// so that one `cargo test` walked them; they are tested in this crate now.
#[allow(dead_code)]
pub mod blocksboard;
#[allow(dead_code)]
pub mod blocksgame;
#[allow(dead_code)]
pub mod blockslayout;
#[allow(dead_code)]
pub mod blockspaint;
#[allow(dead_code)]
pub mod blocksview;
pub mod blocksui;

use blocksboard::swipe_down;
use blocksgame::Game;
use blockslayout::Control;

const FB_PATH: &str = "/dev/fb0";
const EXIT_FAILED: i32 = 1;

/// How long the loop sits still when there is nothing falling.
const IDLE_WAIT_MS: i32 = -1;
const AUTO_ROTATE_WAIT_MS: i32 = 500;
/// A pass that took longer than this from the finger to the update is worth a
/// line in the log, because at 200 ms a row it is the difference between a
/// game and a slideshow.
const SLOW_PASS_MS: u128 = 250;

struct BlocksPlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for BlocksPlatform {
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
    Field,
    Back,
}

type Queue = Rc<RefCell<std::collections::VecDeque<Act>>>;

fn wire(win: &blocksui::BlocksWindow, q: &Queue) {
    {
        let q = q.clone();
        win.on_cap_pressed(move |i| q.borrow_mut().push_back(Act::Cap(i.max(0) as usize)));
    }
    {
        let q = q.clone();
        win.on_field_tapped(move || q.borrow_mut().push_back(Act::Field));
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
            say!("libra2-blocks: cannot open {fb_path}: {e}");
            return EXIT_FAILED;
        }
    };

    let auto_rotate = orient::app_auto_rotate();
    let mut following = false;
    if auto_rotate {
        match orient::read(Path::new(&orient::file_path())) {
            Ok(Some(o)) => {
                panel.rotation = rotation_of(o);
                say!("libra2-blocks: the device is {}, so that is the way up", o.as_str());
            }
            Ok(None) => {}
            Err(e) => say!("libra2-blocks: the orientation file says {e}"),
        }
    }

    // THE GAME, OFF THE CARD IF THERE IS ONE, and it comes back PAUSED: see
    // `Game::from_save`. A field that will not load costs the game and never
    // the record, which is what `Game::best_of` is for.
    let text = std::fs::read_to_string(&save).unwrap_or_default();
    let mut game = match Game::from_save(&text) {
        Ok(g) => {
            say!(
                "libra2-blocks: resuming the game on the card, {} pieces in, {} lines, {} and \
                 best {}. It is paused.",
                g.locks,
                g.lines,
                g.score,
                g.best
            );
            g
        }
        Err(why) => {
            if !text.is_empty() {
                say!("libra2-blocks: {} will not load: {why}", save.display());
                say!("libra2-blocks: starting a new game and keeping the best score");
            }
            Game::new(fresh_seed(), Game::best_of(&text).unwrap_or(0))
        }
    };

    let (mut lw, mut lh) = panel.logical_size();
    let mut layout = match blockslayout::lay_out(lw as i32, lh as i32) {
        Ok(l) => l,
        Err(why) => {
            say!("libra2-blocks: {why}");
            return EXIT_FAILED;
        }
    };

    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    if let Err(e) = slint::platform::set_platform(Box::new(BlocksPlatform {
        window: window.clone(),
        start: Instant::now(),
    })) {
        say!("libra2-blocks: Slint would not take the platform: {e:?}");
        return EXIT_FAILED;
    }
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
    let win = match blocksui::BlocksWindow::new() {
        Ok(win) => win,
        Err(e) => {
            say!("libra2-blocks: the window would not build: {e:?}");
            return EXIT_FAILED;
        }
    };
    let preferences = libra2_ui::prefs::Store::open(Path::new(libra2_ui::sysfs::BOOKS_MOUNT), Path::new(libra2_ui::prefs::MOUNTS)).load();
    win.global::<blocksui::Appearance>().set_dark(preferences.dark_mode);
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

    let mut down = blocksview::NONE;
    let mut settle_at: Option<Instant> = None;

    blocksview::publish_page(&win, &layout);
    blocksview::publish(&win, &layout, &game, down);

    // THE DITHER IS AN OVERRIDE AND NOT A PER-PASS DECISION, which is
    // libra2-ui/src/twotone.rs's own rule and the launcher's own reading of it.
    let dither = twotone::shipped();
    let mut zones = blocksview::zones(&layout, dither);

    let mut frame = vec![Rgb565Pixel(0xffff); lw * lh];
    let mut inputs = match input::Input::open_watching(input::Watch::PagesAndTouch) {
        Ok(inputs) => inputs,
        Err(e) => {
            say!("libra2-blocks: cannot read /dev/input: {e}");
            return EXIT_FAILED;
        }
    };
    let (x_min, x_max, y_min, y_max) = (inputs.x_min, inputs.x_max, inputs.y_min, inputs.y_max);
    let mirror_x = libra2_ui::platform::touch_mirror_x();

    let mut inhibit = input::Inhibit::new();
    inhibit.arm(Instant::now());
    let mut admitted = false;

    // WHERE THE FINGER WENT DOWN, which is the whole of the drop reader. It is
    // here in the loop rather than in a module because it is two integers and
    // the DECISION it feeds is `blocksboard::swipe_down`, which is pure and
    // which `cargo test` walks.
    let mut down_at: Option<(i32, i32)> = None;

    blocksview::draw(
        &window,
        &panel,
        &mut frame,
        lw,
        lh,
        &zones,
        refresh::Reason::ScreenChange,
    );
    say!(
        "libra2-blocks: open on a {lw}x{lh} surface, {} px cells, a drop is a {} px swipe, the \
         field goes down two level over {:?}",
        layout.cell,
        layout.least_swipe(),
        layout.field_zone()
    );

    let mut shown = blockspaint::shown(&game, &layout.caps, down);
    let mut saved_at = (game.locks, game.games, game.paused, game.over);

    // The two clocks the sleep test compares. Monotonic time does not run
    // while the device is suspended and wall time does, so a gap between them
    // is a sleep and nothing else.
    let mut last_mono = Instant::now();
    let mut last_wall = wall_ms();
    let mut next_step = Instant::now() + Duration::from_millis(game.pace_ms() as u64);

    'working: loop {
        if STOPPING.load(Ordering::SeqCst) {
            say!("libra2-blocks: asked to stop.");
            break 'working;
        }
        match panel.checkpoint(&STOPPING, &mut inputs, &mut inhibit, || {
            // Freeze and persist before releasing the display to the launcher.
            game.set_paused(true);
            write_save(&save, &game);
        }) {
            Ok(libra2_ui::appsleep::Wake::Idle) => {},
            Ok(libra2_ui::appsleep::Wake::Stopped) => break 'working,
            Ok(libra2_ui::appsleep::Wake::Resumed) => {
                admitted = false;
                down_at = None;
                down = blocksview::NONE;
                settle_at = None;
                queue.borrow_mut().clear();
                window.dispatch_event(WindowEvent::PointerExited);
                last_mono = Instant::now();
                last_wall = wall_ms();
                next_step = last_mono + Duration::from_millis(game.pace_ms() as u64);
                saved_at = (game.locks, game.games, game.paused, game.over);
                say!("libra2-blocks: resumed paused game; full wake refresh");
            }
            Err(e) => {
                say!("libra2-blocks: sleep handover failed: {e}");
                return EXIT_FAILED;
            }
        }
        let began = Instant::now();
        let mut dropped = false;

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
                // A MOVE IS NOT DISPATCHED AT THE WINDOW, for libra2-2048/src/lib.rs's
                // reason: Slint's own TouchArea cancels a click when the
                // pointer leaves it, which is exactly what a swipe does. The
                // field still gets its press and its release, and the drop is
                // read off the two points below.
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
                        if !win.get_light_open() && layout.in_swipe_area(sx, sy)
                            && swipe_down(lx as i32 - sx, ly as i32 - sy, layout.least_swipe())
                        {
                            dropped = true;
                        }
                    }
                    // The control's own press still has to complete, because a
                    // finger that went down on the field and came back up on it
                    // is a tap and turns the piece.
                    if !dropped {
                        window.dispatch_event(WindowEvent::PointerReleased {
                            position,
                            button: PointerEventButton::Left,
                        });
                    }
                    window.dispatch_event(WindowEvent::PointerExited);
                }
                // THE PAGE KEYS MOVE THE PIECE, which the brief asked for. They
                // go through the same queue a tap fills, so the cap under the
                // key lights up and there is one path from an ask to a move.
                input::Event::PageUp { .. } => {
                    if let Some(i) = layout.cap_of(Control::TurnLeft) {
                        queue.borrow_mut().push_back(Act::Cap(i));
                    }
                }
                input::Event::PageDown { .. } => {
                    if let Some(i) = layout.cap_of(Control::TurnRight) {
                        queue.borrow_mut().push_back(Act::Cap(i));
                    }
                }
                _ => {}
            }
        }

        if dropped {
            game.hard_drop();
        }

        // --- what the presses asked for -------------------------------------
        // WHAT THE STATUS STRIP OWES THE PANEL THIS PASS (round 48). The
        // frontlight sheet is not part of `blockspaint::shown` - it is chrome
        // over the field rather than a state of the game - so its frame is
        // carried here and folded into the pass's own below.
        let mut chrome = blockspaint::Frame::NOTHING;
        let acts: Vec<Act> = queue.borrow_mut().drain(..).collect();
        for act in acts {
            match act {
                Act::LightOpened => {
                    blocksview::open_light(&win, &mut game);
                    chrome.whole = true;
                    continue;
                }
                Act::LightClosed => {
                    win.set_light_open(false);
                    chrome.whole = true;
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
                        say!("libra2-blocks: the frontlight refused: {why}");
                    }
                    chrome.page = true;
                    continue;
                }
                Act::Back => break 'working,
                Act::Field => {
                    if win.get_light_open() { continue; }
                    game.rotate();
                }
                Act::Cap(i) => {
                    if win.get_light_open() { continue; }
                    let Some(cap) = layout.caps.get(i) else {
                        say!("libra2-blocks: cap {i} is not on a page of {}", layout.caps.len());
                        continue;
                    };
                    down = i as i32;
                    settle_at = Some(Instant::now() + press::IDLE);
                    match cap.control {
                        Control::TurnLeft => { game.rotate_direction(false); }
                        Control::TurnRight => { game.rotate_direction(true); }
                        Control::Left => {
                            game.shift(-1);
                        }
                        Control::Down => {
                            game.soft_drop();
                        }
                        Control::Right => {
                            game.shift(1);
                        }
                        Control::Hold => {
                            game.hold_piece();
                        }
                        Control::Pause => {
                            let want = !game.paused;
                            game.set_paused(want);
                            // A game restarted after a pause gets a fresh row
                            // of gravity rather than the remainder of the one
                            // it was paused in the middle of.
                            next_step =
                                Instant::now() + Duration::from_millis(game.pace_ms() as u64);
                        }
                        Control::NewGame => {
                            game.restart(fresh_seed());
                            next_step =
                                Instant::now() + Duration::from_millis(game.pace_ms() as u64);
                        }
                    }
                }
            }
        }

        if let Some(at) = settle_at {
            if Instant::now() >= at {
                settle_at = None;
                down = blocksview::NONE;
            }
        }

        // --- did the device sleep under us? ---------------------------------
        let now = Instant::now();
        let wall = wall_ms();
        if blocksgame::device_slept(
            wall.saturating_sub(last_wall),
            now.duration_since(last_mono).as_millis(),
        ) && game.set_paused(true)
        {
            say!(
                "libra2-blocks: the device slept for about {} s under this game, so it is paused.",
                (wall.saturating_sub(last_wall)) / 1000
            );
        }
        last_mono = now;
        last_wall = wall;

        // --- gravity ---------------------------------------------------------
        if !game.paused && !game.over {
            if now >= next_step {
                game.step();
                next_step = now + Duration::from_millis(game.pace_ms() as u64);
            }
        } else {
            next_step = now + Duration::from_millis(game.pace_ms() as u64);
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
                                zones = blocksview::zones(&layout, dither);
                                blocksview::publish_page(&win, &layout);
                                blocksview::publish(&win, &layout, &game, down);
                                blocksview::draw(
                                    &window,
                                    &panel,
                                    &mut frame,
                                    lw,
                                    lh,
                                    &zones,
                                    panel.take_refresh(Some(refresh::Reason::Orientation)).unwrap(),
                                );
                                shown = blockspaint::shown(&game, &layout.caps, down);
                                say!(
                                    "libra2-blocks: turned to {}, a {lw}x{lh} surface with {} px \
                                     cells",
                                    o.as_str(),
                                    layout.cell
                                );
                                continue;
                            }
                            Err(why) => say!("libra2-blocks: that turn was refused: {why}"),
                        }
                    }
                }
                Ok(None) => {}
                Err(e) => say!("libra2-blocks: the orientation file says {e}"),
            }
        }

        // --- the card, when something worth keeping happened ----------------
        //
        // NOT EVERY STEP. At level 10 a piece moves five times a second and a
        // card written five times a second is a card being worn out to record
        // a row of gravity nobody would miss. What is written is what a reader
        // would notice losing: a piece locked, a game started, a pause, an end.
        let worth_keeping = (game.locks, game.games, game.paused, game.over);
        if worth_keeping != saved_at {
            saved_at = worth_keeping;
            write_save(&save, &game);
        }

        // --- and what the pass owes the panel -------------------------------
        let mut owed = blockspaint::Frame::NOTHING;
        let after = blockspaint::shown(&game, &layout.caps, down);
        let between = blockspaint::frame_between(&shown, &after);
        owed.field |= between.field | chrome.field;
        owed.page |= between.page | chrome.page;
        owed.whole |= between.whole | chrome.whole;
        if let Some(reason) = panel.take_refresh(owed.reason()) {
            blocksview::publish(&win, &layout, &game, down);
            shown = after;
            let (updates, _) =
                blocksview::draw(&window, &panel, &mut frame, lw, lh, &zones, reason);
            let took = began.elapsed().as_millis();
            if took > SLOW_PASS_MS {
                say!(
                    "libra2-blocks: that pass took {took} ms and {updates} update(s), which is \
                     over the {SLOW_PASS_MS} ms a falling piece is answered in."
                );
            }
        }

        // Round 97: a game in play has a clock in it and keeps the device
        // awake; a paused or finished one may sleep behind the screen.
        let wait = next_wait(
            settle_at.is_some(),
            (!game.paused && !game.over).then(|| next_step.saturating_duration_since(Instant::now())),
            following,
        );
        if let Err(e) = panel.wait(&inputs, &[], wait, &window) {
            say!("libra2-blocks: lost idle work ownership: {e}");
            break 'working;
        }
    }

    write_save(&save, &game);
    say!("libra2-blocks: closing.");
    0
}

/// Where the saved game lives. `libra2-2048/src/lib.rs::save_path`'s own rule.
fn save_path() -> PathBuf {
    libra2_ui::platform::session::AppStorage::from_env().save_file(blocksgame::SAVE_FILE)
}

fn write_save(path: &Path, game: &Game) {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(dir);
        }
    }
    if let Err(e) = std::fs::write(path, game.to_save()) {
        say!("libra2-blocks: could not write {}: {e}", path.display());
    }
}

/// A seed for a game nobody has played. `libra2-sudoku/src/lib.rs::fresh_seed`.
fn fresh_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
}

/// The wall clock, in milliseconds. The half of the sleep test that keeps
/// running while the device is suspended.
fn wall_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn rotation_of(o: orient::Orientation) -> fb::Rotation {
    o.app_rotation()
}

/// Turn the panel. A TURN IS A RELAYOUT and the field is untouched.
fn turn(
    panel: &mut fb::Framebuffer,
    want: fb::Rotation,
    window: &Rc<MinimalSoftwareWindow>,
    frame: &mut Vec<Rgb565Pixel>,
) -> Result<(usize, usize, blockslayout::Layout), String> {
    let before = panel.logical_size();
    let was = panel.rotation;
    panel.rotation = want;
    let (lw, lh) = panel.logical_size();
    let layout = match blockslayout::lay_out(lw as i32, lh as i32) {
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

/// The next wait, and whether the device may sleep behind the well during it
/// (round 97). A game in play has a clock in it: the wait runs to the next
/// row, never longer, and the device stays awake for it. So does a press
/// still settling. A paused or finished game is quiet.
fn next_wait(
    settling: bool,
    next_row: Option<std::time::Duration>,
    following: bool,
) -> libra2_ui::appsleep::Wait {
    match next_row {
        Some(left) if !settling => {
            libra2_ui::appsleep::Wait::busy(left.as_millis().max(1) as i32)
        }
        _ => libra2_ui::appsleep::Wait::press_follow_idle(
            settling,
            following,
            AUTO_ROTATE_WAIT_MS,
            IDLE_WAIT_MS,
        ),
    }
}

#[cfg(test)]
mod round97_tests {
    use super::*;
    use libra2_ui::appsleep::Wait;
    use std::time::Duration;

    #[test]
    fn a_game_in_play_keeps_the_device_awake_and_a_paused_one_does_not() {
        assert_eq!(next_wait(false, Some(Duration::from_millis(300)), false), Wait::busy(300));
        assert_eq!(next_wait(false, Some(Duration::ZERO), true), Wait::busy(1), "never a spin");
        assert!(!next_wait(true, Some(Duration::from_millis(300)), false).quiet);
        assert_eq!(next_wait(false, None, true), Wait::quiet(AUTO_ROTATE_WAIT_MS));
        assert_eq!(next_wait(false, None, false), Wait::quiet(IDLE_WAIT_MS));
    }
}

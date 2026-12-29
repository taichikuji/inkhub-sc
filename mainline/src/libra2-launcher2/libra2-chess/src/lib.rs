//! libra2-chess: a board, and GNU Chess on the other end of a pipe (41b).
//!
//! # The ruling, and what it asked for
//!
//! > "Tools: a calculator, a typed notes app; Games: chess against GNU Chess,
//! > sudoku, 2048" (6 September 2026).
//!
//! # The survey came first, and it came back with half an answer
//!
//! `docs/apps.md`'s use-OSS rule asks for a survey before a line is written,
//! and for chess it splits cleanly in two.
//!
//! **The player is not ours.** GNU Chess has been playing since 1984, is
//! GPL-3.0-or-later, cross builds with a `--host=` and nothing else, and
//! speaks a protocol every chess board on earth already talks.
//! `mainline/gnuchess.lock` carries the survey and the pin and
//! `mainline/build-gnuchess.sh` builds it; it ships in this app's own image on
//! the card, so p1 carries not one byte of it.
//!
//! **The board is.** There is no open touch chess board built for an e-ink
//! panel that fits this stack, exactly as there was no calculator in round
//! 41a, and an engine is not a rules service: asking one where a bishop may go
//! would be a round trip through a pipe for every tap. So `libra2-chess/src/chessboard.rs`
//! is the rules, it is pure, and the perft tests in it are the proof.
//!
//! # What this file is
//!
//! The loop between a panel, a touch node and a pipe, and nothing else. Every
//! decision in it belongs to a module `cargo test` walks: `chessgame` says what
//! a tap did and what the engine is owed, `chesslayout` says where everything
//! is, `chesspaint` says whether the panel is touched at all, and
//! `chessengine` says what to send and what came back.
//!
//! # Failures
//!
//! One sentence on stderr and a non-zero exit, every time. An app that could
//! not start its engine says so and leaves; there is no fallback and there
//! must not be one, because an app that quietly played itself would be worse
//! than one that says it cannot play.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use slint::ComponentHandle;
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
// AND THE THREE THINGS twotone.rs NEEDS THAT A CHESS BOARD DOES NOT, which is
// the boundary libra2-calculator/src/lib.rs names at length and for the same reason:
// a module is type-checked whole, so the names have to resolve and the only
// honest way to resolve them is the real ones. Link-time dead code elimination
// takes all of it back out.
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
// ordinary `cargo test` walks them; the last three name a generated Slint
// module or a process, and only the programs that draw this screen or run an
// engine can compile them.
#[allow(dead_code)]
pub mod chessboard;
#[allow(dead_code)]
pub mod chessengine;
#[allow(dead_code)]
pub mod chessgame;
#[allow(dead_code)]
pub mod chesslayout;
#[allow(dead_code)]
pub mod chesspaint;
#[allow(dead_code)]
pub mod chesspipe;
#[allow(dead_code)]
pub mod chessview;
pub mod chessui;

use chessengine::{Engine, Heard, Talker};
use chessgame::{Ask, Game, Phase, Tap};

/// The panel, named the same way the launcher names it.
const FB_PATH: &str = "/dev/fb0";

/// The engine, beside this app in its own image.
const ENGINE_NAME: &str = "gnuchess";

/// Anything went wrong, and the line above says what.
const EXIT_FAILED: i32 = 1;

/// How long the loop waits for a finger before waking to look around.
const IDLE_WAIT_MS: i32 = -1;

/// The same wait while the engine is thinking.
///
/// A FIFTH OF A SECOND, and it is a poll because a pipe is not a thing
/// `input::wait` can be told about: this loop waits on `/dev/input` and the
/// engine answers on a file descriptor of its own. A fifth of a second is
/// under what this panel takes to draw the answer anyway, so the wait costs
/// the reader nothing they can see, and it is paid only while a search is
/// actually outstanding.
const THINKING_WAIT_MS: i32 = 200;

/// The same wait while the device is being followed round.
const AUTO_ROTATE_WAIT_MS: i32 = 500;

/// How long a pass may take before it is worth a line in the log.
const SLOW_PASS_MS: u128 = 250;

// ---------------------------------------------------------------------------
// the platform

struct ChessPlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for ChessPlatform {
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
/// and its reason: a callback runs inside the renderer's own call stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    LightOpened,
    LightClosed,
    LightChanged,
    Square(usize),
    Control(usize),
    Back,
}

type Queue = Rc<RefCell<std::collections::VecDeque<Act>>>;

fn wire(win: &chessui::ChessWindow, q: &Queue) {
    {
        let q = q.clone();
        win.on_square_pressed(move |i| q.borrow_mut().push_back(Act::Square(i.max(0) as usize)));
    }
    {
        let q = q.clone();
        win.on_control_pressed(move |i| q.borrow_mut().push_back(Act::Control(i.max(0) as usize)));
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

// ---------------------------------------------------------------------------
// signals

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

// ---------------------------------------------------------------------------

pub fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    install_term();

    let app_dir = PathBuf::from(
        std::env::var("LIBRA2_APP_DIR").unwrap_or_else(|_| ".".to_string()),
    );

    // WHERE THE GAME IS KEPT, and it is the card when there is one.
    //
    // `LIBRA2_DATA_DIR` is the contract's DURABLE home and it is on the card
    // (docs/apps.md section 4); `LIBRA2_STATE_DIR` is on p1 and is cache-class
    // by design, so a p1 rebuild takes it. A half-played game is not a cache,
    // so it goes on the card, and the state directory is the fallback for a
    // device whose card is not mounted rather than the first choice.
    let save = save_path();

    let fb_path = std::env::var("LIBRA2_FB").unwrap_or_else(|_| FB_PATH.to_string());
    let mut panel = match libra2_ui::appsleep::Surface::open(&fb_path) {
        Ok(p) => p,
        Err(e) => {
            say!("libra2-chess: cannot open {fb_path}: {e}");
            return EXIT_FAILED;
        }
    };

    let auto_rotate = orient::app_auto_rotate();
    let mut following = false;
    if auto_rotate {
        match orient::read(Path::new(&orient::file_path())) {
            Ok(Some(o)) => {
                panel.rotation = rotation_of(o);
                say!("libra2-chess: the device is {}, so that is the way up", o.as_str());
            }
            Ok(None) => {}
            Err(e) => say!("libra2-chess: the orientation file says {e}"),
        }
    }

    // THE GAME, OFF THE CARD IF THERE IS ONE. A game that will not load says
    // why in the log and a new one is started, which is the only other thing
    // this app could do with a damaged file and is better than refusing to
    // open at all.
    let mut game = match std::fs::read_to_string(&save) {
        Ok(text) => match Game::from_save(&text) {
            Ok(g) => {
                say!(
                    "libra2-chess: resuming the game on the card, {} moves in, {}",
                    g.plies(),
                    g.strength.as_str()
                );
                g
            }
            Err(why) => {
                say!("libra2-chess: {} will not load: {why}", save.display());
                say!("libra2-chess: starting a new game rather than refusing to open");
                Game::default()
            }
        },
        Err(_) => Game::default(),
    };

    let (mut lw, mut lh) = panel.logical_size();
    let mut layout =
        match chesslayout::lay_out(lw as i32, lh as i32, game.controls(), game.strength) {
            Ok(l) => l,
            Err(why) => {
                say!("libra2-chess: {why}");
                return EXIT_FAILED;
            }
        };

    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    if let Err(e) = slint::platform::set_platform(Box::new(ChessPlatform {
        window: window.clone(),
        start: Instant::now(),
    })) {
        say!("libra2-chess: Slint would not take the platform: {e:?}");
        return EXIT_FAILED;
    }
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
    let win = match chessui::ChessWindow::new() {
        Ok(win) => win,
        Err(e) => {
            say!("libra2-chess: the window would not build: {e:?}");
            return EXIT_FAILED;
        }
    };
    let preferences = libra2_ui::prefs::Store::open(Path::new(sysfs::BOOKS_MOUNT), Path::new(libra2_ui::prefs::MOUNTS)).load();
    win.global::<chessui::Appearance>().set_dark(preferences.dark_mode);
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

    // THE ENGINE. No fallback: see the header.
    let exe = app_dir.join(ENGINE_NAME);
    let pipe = match chesspipe::Pipe::open(&exe, &app_dir) {
        Ok(p) => p,
        Err(why) => {
            say!("libra2-chess: {why}");
            say!(
                "libra2-chess: the image was built without out/gnuchess (run \
                 ./mainline/build-gnuchess.sh, then ./mainline/mkp1.sh)"
            );
            return EXIT_FAILED;
        }
    };
    let engine_pid = pipe.pid();
    let mut engine = match Engine::open(pipe, game.strength) {
        Ok(e) => e,
        Err(why) => {
            say!("libra2-chess: the engine would not take the handshake: {why}");
            return EXIT_FAILED;
        }
    };
    // A RESUMED GAME IS REPLAYED INTO THE ENGINE, move by move, with no search
    // asked for on the way. It is the only thing an xboard engine takes, and
    // it is why the saved game on the card is a move list.
    for word in game.coordinates() {
        let Some(m) = chessboard::Move::from_coordinates(&word) else { continue };
        if let Err(why) = engine.played(m) {
            say!("libra2-chess: the engine would not take {word}: {why}");
            return EXIT_FAILED;
        }
    }
    if game.plies() > 0 {
        say!("libra2-chess: the engine has the same {} moves", game.plies());
    }

    let mut down = chessview::NONE;
    let mut settle_at: Option<Instant> = None;

    chessview::publish_page(&win, &layout);
    chessview::publish(&win, &layout, &game, down);

    let mut frame = vec![Rgb565Pixel(0xffff); lw * lh];
    let mut inputs = match input::Input::open_watching(input::Watch::PagesAndTouch) {
        Ok(inputs) => inputs,
        Err(e) => {
            say!("libra2-chess: cannot read /dev/input: {e}");
            return EXIT_FAILED;
        }
    };
    let (x_min, x_max, y_min, y_max) = (inputs.x_min, inputs.x_max, inputs.y_min, inputs.y_max);
    let mirror_x = libra2_ui::platform::touch_mirror_x();

    let mut inhibit = input::Inhibit::new();
    inhibit.arm(Instant::now());
    let mut admitted = false;

    chessview::draw(&window, &panel, &mut frame, lw, refresh::Reason::ScreenChange);
    say!(
        "libra2-chess: open on a {lw}x{lh} surface, {} px squares, controls {}",
        layout.square,
        if layout.controls_beside { "beside the board" } else { "under the board" }
    );

    let mut shown = chesspaint::shown(&game, &layout.controls, down);

    'working: loop {
        if STOPPING.load(Ordering::SeqCst) {
            say!("libra2-chess: asked to stop.");
            break 'working;
        }
        match panel.checkpoint(&STOPPING, &mut inputs, &mut inhibit, || {
            write_save(&save, &game);
            unsafe { libc::kill(engine_pid, libc::SIGSTOP); }
        }) {
            Ok(libra2_ui::appsleep::Wake::Idle) => {},
            Ok(libra2_ui::appsleep::Wake::Stopped) => break 'working,
            Ok(libra2_ui::appsleep::Wake::Resumed) => {
                admitted = false;
                down = chessview::NONE;
                settle_at = None;
                unsafe { libc::kill(engine_pid, libc::SIGCONT); }
                queue.borrow_mut().clear();
                window.dispatch_event(WindowEvent::PointerExited);
                say!("libra2-chess: resumed game; full wake refresh");
            }
            Err(e) => {
                say!("libra2-chess: sleep handover failed: {e}");
                return EXIT_FAILED;
            }
        }
        let began = Instant::now();
        let mut owed = chesspaint::Frame::None;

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
                // THE PAGE KEYS DO NOTHING HERE. They turn a page on every
                // screen on this device that has pages; this one has none, and
                // a physical key that meant "undo" here and "next page"
                // everywhere else would be a key a reader cannot learn.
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
                    owed = owed.max(chesspaint::Frame::WholeBoard);
                    continue;
                }
                Act::LightClosed => {
                    win.set_light_open(false);
                    owed = owed.max(chesspaint::Frame::WholeBoard);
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
                        say!("libra2-chess: the frontlight refused: {why}");
                    }
                    owed = owed.max(chesspaint::Frame::InPage);
                    continue;
                }
                Act::Back => break 'working,
                Act::Square(i) => {
                    if win.get_light_open() { continue; }
                    if i >= 64 {
                        say!("libra2-chess: square {i} is not on a board of 64");
                        continue;
                    }
                    Tap::Square(i as u8)
                }
                Act::Control(i) => {
                    if win.get_light_open() { continue; }
                    let Some(cap) = layout.controls.get(i) else {
                        say!(
                            "libra2-chess: control {i} is not on a row of {}",
                            layout.controls.len()
                        );
                        continue;
                    };
                    down = i as i32;
                    settle_at = Some(Instant::now() + press::IDLE);
                    Tap::Control(cap.control)
                }
            };
            let asked = game.tap(tap);
            if !tell_the_engine(&mut engine, asked, &game) {
                say!("libra2-chess: the engine stopped listening.");
                break 'working;
            }
            if asked != Ask::Nothing && asked != Ask::SetStrength(game.strength) {
                write_save(&save, &game);
            }
            // The controls change while a pawn is promoting, so the row is
            // laid out again whenever the set of them is not the set that is
            // on the glass.
            if layout.controls.len() != game.controls().len()
                || layout.controls.iter().zip(game.controls()).any(|(c, w)| c.control != *w)
                || layout.controls.iter().any(|c| {
                    c.label != chesslayout::label_of(c.control, game.strength)
                })
            {
                relaid = true;
            }
        }
        if relaid {
            match chesslayout::lay_out(lw as i32, lh as i32, game.controls(), game.strength) {
                Ok(l) => {
                    layout = l;
                    chessview::publish_page(&win, &layout);
                }
                Err(why) => say!("libra2-chess: the controls would not lay out: {why}"),
            }
        }

        // --- what the engine said -------------------------------------------
        match engine.listen() {
            Ok(heard) => {
                for what in heard {
                    match what {
                        Heard::Played(m) => {
                            if game.engine_played(m) {
                                write_save(&save, &game);
                            } else {
                                say!(
                                    "libra2-chess: the engine played {}, which is not legal in \
                                     {}. The board stands and the game cannot go on.",
                                    m.coordinates(),
                                    game.position().to_fen()
                                );
                                game.phase = Phase::Yours;
                            }
                        }
                        Heard::Refused(what) => {
                            say!("libra2-chess: the engine says {what:?}");
                            game.phase = Phase::Yours;
                        }
                        Heard::Result(what) => {
                            say!("libra2-chess: the engine calls it: {what}");
                            game.phase = Phase::Yours;
                        }
                        Heard::Chatter(_) => {}
                    }
                }
            }
            Err(why) => {
                say!("libra2-chess: could not read the engine: {why}");
                break 'working;
            }
        }
        if game.phase == Phase::Waiting && !engine.alive() {
            say!("libra2-chess: the engine has stopped. Leaving rather than waiting for a move.");
            break 'working;
        }

        // --- the cap goes back up, once, after the last press ---------------
        if let Some(at) = settle_at {
            if Instant::now() >= at {
                settle_at = None;
                down = chessview::NONE;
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
                                chessview::publish_page(&win, &layout);
                                chessview::publish(&win, &layout, &game, down);
                                chessview::draw(
                                    &window,
                                    &panel,
                                    &mut frame,
                                    lw,
                                    panel.take_refresh(Some(refresh::Reason::Orientation)).unwrap(),
                                );
                                shown = chesspaint::shown(&game, &layout.controls, down);
                                say!(
                                    "libra2-chess: turned to {}, a {lw}x{lh} surface with {} px \
                                     squares",
                                    o.as_str(),
                                    layout.square
                                );
                                continue;
                            }
                            Err(why) => say!("libra2-chess: that turn was refused: {why}"),
                        }
                    }
                }
                Ok(None) => {}
                Err(e) => say!("libra2-chess: the orientation file says {e}"),
            }
        }

        // --- and what the pass owes the panel -------------------------------
        let after = chesspaint::shown(&game, &layout.controls, down);
        let owed = owed.max(chesspaint::frame_between(&shown, &after));
        if let Some(reason) = panel.take_refresh(owed.reason()) {
            chessview::publish(&win, &layout, &game, down);
            shown = after;
            chessview::draw(&window, &panel, &mut frame, lw, reason);
            let took = began.elapsed().as_millis();
            if took > SLOW_PASS_MS {
                say!(
                    "libra2-chess: that pass took {took} ms from the press to the update, which \
                     is over the {SLOW_PASS_MS} ms a tap is answered in."
                );
            }
        }

        // Round 97: the engine thinking is work, and so is a settling
        // press; otherwise the device may sleep behind the board.
        let wait = next_wait(settle_at.is_some(), game.phase == Phase::Waiting, following);
        if let Err(e) = panel.wait(&inputs, &[], wait, &window) {
            say!("libra2-chess: lost idle work ownership: {e}");
            break 'working;
        }
    }

    engine.close();
    write_save(&save, &game);
    say!("libra2-chess: closing.");
    0
}

/// Turn what the game asked for into lines down the pipe.
///
/// `false` is a pipe that has gone, which is the one failure this loop cannot
/// carry on past.
fn tell_the_engine<T: Talker>(engine: &mut Engine<T>, asked: Ask, game: &Game) -> bool {
    let done = match asked {
        Ask::Nothing => Ok(()),
        Ask::Play(m) => engine.played(m).and_then(|_| engine.think()),
        Ask::TakeBack(plies) => engine.take_back(plies),
        Ask::Restart => engine.new_game(game.strength),
        Ask::SetStrength(s) => engine.set_strength(s),
    };
    match done {
        Ok(()) => true,
        Err(why) => {
            say!("libra2-chess: {why}");
            false
        }
    }
}

/// Where the saved game lives.
///
/// The card first, p1 second, and this app's own directory last. The third is
/// for an app started by hand with neither variable set, which is what the
/// harnesses do and what a developer does over a serial line.
fn save_path() -> PathBuf {
    libra2_ui::platform::session::AppStorage::from_env().save_file(chessgame::SAVE_FILE)
}

/// Write the game down, and say so in the log when it will not go.
///
/// A GAME IS WRITTEN ON EVERY MOVE, which is two lines of text every few
/// seconds at the very fastest a person plays chess. The alternative is
/// writing it on the way out, and the way out of an app on this device
/// includes the battery going flat.
fn write_save(path: &Path, game: &Game) {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(dir);
        }
    }
    if let Err(e) = std::fs::write(path, game.to_save()) {
        say!("libra2-chess: could not write {}: {e}", path.display());
    }
}

/// Which quarter turn each of the daemon's four words asks for.
///
/// `libra2-calculator/src/lib.rs::rotation_of`, and it carries the same doubt: which
/// of the two landscapes is `buttons-down` is the one fact nobody has
/// photographed, and if it is the wrong way round the fix is the same two
/// lines in all three files.
fn rotation_of(o: orient::Orientation) -> fb::Rotation {
    o.app_rotation()
}

/// Turn the panel, and everything that has to change shape with it.
///
/// A TURN IS A RELAYOUT, and on this screen it is a relayout that changes the
/// arrangement rather than the numbers: the portrait puts the controls under
/// the board and the landscape puts them beside it. The GAME is untouched, so
/// a reader who turns the device halfway through a game has turned the device.
fn turn(
    panel: &mut fb::Framebuffer,
    want: fb::Rotation,
    window: &Rc<MinimalSoftwareWindow>,
    frame: &mut Vec<Rgb565Pixel>,
    game: &Game,
) -> Result<(usize, usize, chesslayout::Layout), String> {
    let before = panel.logical_size();
    let was = panel.rotation;
    panel.rotation = want;
    let (lw, lh) = panel.logical_size();
    let layout = match chesslayout::lay_out(lw as i32, lh as i32, game.controls(), game.strength) {
        Ok(l) => l,
        Err(why) => {
            panel.rotation = was;
            return Err(why);
        }
    };
    libra2_ui::appsleep::resize_reused(window, frame, before, (lw, lh));
    Ok((lw, lh, layout))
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

/// The next wait, and whether the device may sleep behind the board during it
/// (round 97). The engine thinking is work, and so is a press still settling;
/// following the rotation and waiting for a move are quiet.
fn next_wait(settling: bool, thinking: bool, following: bool) -> libra2_ui::appsleep::Wait {
    if thinking && !settling {
        libra2_ui::appsleep::Wait::busy(THINKING_WAIT_MS)
    } else {
        libra2_ui::appsleep::Wait::press_follow_idle(
            settling,
            following,
            AUTO_ROTATE_WAIT_MS,
            IDLE_WAIT_MS,
        )
    }
}

#[cfg(test)]
mod round97_tests {
    use super::*;
    use libra2_ui::appsleep::Wait;

    #[test]
    fn the_engine_thinking_keeps_the_device_awake_and_a_waiting_board_does_not() {
        assert_eq!(next_wait(false, true, false), Wait::busy(THINKING_WAIT_MS));
        assert_eq!(next_wait(false, true, true), Wait::busy(THINKING_WAIT_MS));
        assert!(!next_wait(true, true, false).quiet, "a settling press is work too");
        assert_eq!(next_wait(false, false, true), Wait::quiet(AUTO_ROTATE_WAIT_MS));
        assert_eq!(next_wait(false, false, false), Wait::quiet(IDLE_WAIT_MS));
    }
}

//! libra2-fiveletters: a word a day, six guesses (round 41d).
//!
//! # The ruling, and what it asked for
//!
//! > "A daily word from the shipped WordNet ... the same word for everyone on
//! > a given date derived from the date; six guesses on the round 7 keyboard
//! > board with the reader's keyboard, the marks in ink ... a guess must be in
//! > the list; the day's result and a streak kept on the card; a Practice mode
//! > with a random word." (6 September 2026)
//!
//! # The list is not in this binary and is not read from WordNet at run time
//!
//! `tools/wordnet-five-letters.py` derives it at IMAGE BUILD time from the same
//! WordNet 3.1 database reader round 6 makes the dictionary out of, and
//! `scripts/in-container/build-p1-image.sh` puts the result in this app's own
//! card image as `words.txt`. This binary reads that file at start, holds it to
//! its own shape rules and REFUSES TO OPEN if it is not there or is not a word
//! list. There is no fallback list built in: a word game that quietly played a
//! different game because a file was missing would be worse than one that says
//! so.
//!
//! # The board it is typed on is the reader's own
//!
//! `libra2-ui/src/keyboard.rs` and `ui/keyboard.slint`, with `Enter` on the commit key.
//! Nothing about the keys is this app's; what is this app's is the MARKS the
//! caps carry, and `libra2-fiveletters/src/fiveview.rs` says how those are drawn without
//! a new field on a component every other screen in this tree shares.
//!
//! # Failures
//!
//! One sentence on stderr and a non-zero exit, every time.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use slint::ComponentHandle;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Key, Platform, PointerEventButton, WindowAdapter, WindowEvent};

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
// The generator's own xorshift, for the practice word and nothing else.
pub use libra2_ui::sudokugrid;
pub use libra2_ui::sudokugen;
// The app's own. They were declared by the launcher as well until round 50,
// so that one `cargo test` walked them; they are tested in this crate now.
#[allow(dead_code)]
pub mod fivewords;
#[allow(dead_code)]
pub mod fivegame;
#[allow(dead_code)]
pub mod fivelayout;
#[allow(dead_code)]
pub mod fivepaint;
#[allow(dead_code)]
pub mod fiveview;
pub mod fiveui;

use fivegame::Game;
use fivelayout::Control;
use fivewords::Words;

const FB_PATH: &str = "/dev/fb0";
const EXIT_FAILED: i32 = 1;

const IDLE_WAIT_MS: i32 = -1;
const AUTO_ROTATE_WAIT_MS: i32 = 500;
const SLOW_PASS_MS: u128 = 250;

struct FivePlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for FivePlatform {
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
    Key(usize),
    Back,
}

type Queue = Rc<RefCell<std::collections::VecDeque<Act>>>;

fn wire(win: &fiveui::FiveWindow, q: &Queue) {
    {
        let q = q.clone();
        win.on_cap_pressed(move |i| q.borrow_mut().push_back(Act::Cap(i.max(0) as usize)));
    }
    {
        let q = q.clone();
        win.on_key_pressed(move |i| q.borrow_mut().push_back(Act::Key(i.max(0) as usize)));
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

    // THE LIST FIRST, because without it there is no game and the honest thing
    // is to say so before the panel is ever opened.
    let list_path = list_path();
    let words = match std::fs::read_to_string(&list_path) {
        Ok(text) => match Words::load(&text) {
            Ok(words) => words,
            Err(why) => {
                say!("libra2-fiveletters: {} is not a word list: {why}", list_path.display());
                say!(
                    "libra2-fiveletters: it is derived from WordNet by \
                     tools/wordnet-five-letters.py when the image is built. Rebuild the app \
                     image."
                );
                return EXIT_FAILED;
            }
        },
        Err(e) => {
            say!("libra2-fiveletters: cannot read {}: {e}", list_path.display());
            say!(
                "libra2-fiveletters: this app image was built without a word list, which happens \
                 when the WordNet database was not fetched. Run ./mainline/reader/fetch.sh and \
                 rebuild the image."
            );
            return EXIT_FAILED;
        }
    };
    say!(
        "libra2-fiveletters: {} words in {}",
        words.len(),
        list_path.display()
    );

    let save = save_path();
    let today = fivewords::day_of(epoch_secs());
    let mut game = open_round(&words, &save, today);

    let fb_path = std::env::var("LIBRA2_FB").unwrap_or_else(|_| FB_PATH.to_string());
    let mut panel = match libra2_ui::appsleep::Surface::open(&fb_path) {
        Ok(p) => p,
        Err(e) => {
            say!("libra2-fiveletters: cannot open {fb_path}: {e}");
            return EXIT_FAILED;
        }
    };

    let auto_rotate = orient::app_auto_rotate();
    let mut following = false;
    if auto_rotate {
        match orient::read(Path::new(&orient::file_path())) {
            Ok(Some(o)) => {
                panel.rotation = rotation_of(o);
                say!("libra2-fiveletters: the device is {}, so that is the way up", o.as_str());
            }
            Ok(None) => {}
            Err(e) => say!("libra2-fiveletters: the orientation file says {e}"),
        }
    }

    let (mut lw, mut lh) = panel.logical_size();
    let mut layout = match fivelayout::lay_out(lw as i32, lh as i32) {
        Ok(l) => l,
        Err(why) => {
            say!("libra2-fiveletters: {why}");
            return EXIT_FAILED;
        }
    };
    let mut board = layout.keyboard();

    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    if let Err(e) = slint::platform::set_platform(Box::new(FivePlatform {
        window: window.clone(),
        start: Instant::now(),
    })) {
        say!("libra2-fiveletters: Slint would not take the platform: {e:?}");
        return EXIT_FAILED;
    }
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
    let win = match fiveui::FiveWindow::new() {
        Ok(win) => win,
        Err(e) => {
            say!("libra2-fiveletters: the window would not build: {e:?}");
            return EXIT_FAILED;
        }
    };
    let preferences = libra2_ui::prefs::Store::open(Path::new(sysfs::BOOKS_MOUNT), Path::new(libra2_ui::prefs::MOUNTS)).load();
    win.global::<fiveui::Appearance>().set_dark(preferences.dark_mode);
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

    let mut down = fiveview::NONE;
    let mut key_down = fiveview::NONE;
    let mut settle_at: Option<Instant> = None;
    let mut caps = board.caps();

    fiveview::publish_page(&win, &layout);
    fiveview::publish(&win, &layout, &caps, &game, down, key_down);

    let mut frame = vec![Rgb565Pixel(0xffff); lw * lh];
    let mut inputs = match input::Input::open_watching(input::Watch::PagesAndTouch) {
        Ok(inputs) => inputs,
        Err(e) => {
            say!("libra2-fiveletters: cannot read /dev/input: {e}");
            return EXIT_FAILED;
        }
    };
    let (x_min, x_max, y_min, y_max) = (inputs.x_min, inputs.x_max, inputs.y_min, inputs.y_max);
    let mirror_x = libra2_ui::platform::touch_mirror_x();

    let mut inhibit = input::Inhibit::new();
    inhibit.arm(Instant::now());
    let mut admitted = false;

    fiveview::draw(&window, &panel, &mut frame, lw, refresh::Reason::ScreenChange);
    say!(
        "libra2-fiveletters: open on a {lw}x{lh} surface, {} px slots, the board starts at {}",
        layout.cell,
        layout.keyboard_top
    );

    let mut shown = fivepaint::shown(&game, &layout.caps, &caps, down, key_down);

    'working: loop {
        if STOPPING.load(Ordering::SeqCst) {
            say!("libra2-fiveletters: asked to stop.");
            break 'working;
        }
        match panel.checkpoint(&STOPPING, &mut inputs, &mut inhibit, || {
            write_save(&save, &game);
        }) {
            Ok(libra2_ui::appsleep::Wake::Idle) => {},
            Ok(libra2_ui::appsleep::Wake::Stopped) => break 'working,
            Ok(libra2_ui::appsleep::Wake::Resumed) => {
                admitted = false;
                down = fiveview::NONE;
                settle_at = None;
                key_down = fiveview::NONE;
                queue.borrow_mut().clear();
                window.dispatch_event(WindowEvent::PointerExited);
                say!("libra2-fiveletters: resumed game; full wake refresh");
            }
            Err(e) => {
                say!("libra2-fiveletters: sleep handover failed: {e}");
                return EXIT_FAILED;
            }
        }
        let began = Instant::now();
        let mut owed = fivepaint::Frame::None;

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
                _ => {}
            }
        }

        // --- what the presses asked for -------------------------------------
        let acts: Vec<Act> = queue.borrow_mut().drain(..).collect();
        for act in acts {
            match act {
                Act::LightOpened => {
                    win.set_light_open(true);
                    owed = owed.max(fivepaint::Frame::WholeBoard);
                    continue;
                }
                Act::LightClosed => {
                    win.set_light_open(false);
                    owed = owed.max(fivepaint::Frame::WholeBoard);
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
                        say!("libra2-fiveletters: the frontlight refused: {why}");
                    }
                    owed = owed.max(fivepaint::Frame::InPage);
                    continue;
                }
                Act::Back => break 'working,
                Act::Cap(i) => {
                    if win.get_light_open() { continue; }
                    let Some(cap) = layout.caps.get(i) else {
                        say!(
                            "libra2-fiveletters: cap {i} is not on a page of {}",
                            layout.caps.len()
                        );
                        continue;
                    };
                    down = i as i32;
                    key_down = fiveview::NONE;
                    settle_at = Some(Instant::now() + press::IDLE);
                    match cap.control {
                        Control::Practice => {
                            game = Game::practice(&words, fresh_seed(), game.record);
                            say!("libra2-fiveletters: a practice round on a word nobody chose");
                        }
                        Control::Today => {
                            game = open_round(&words, &save, today);
                            say!("libra2-fiveletters: back to the word for day {today}");
                        }
                    }
                }
                Act::Key(i) => {
                    if win.get_light_open() { continue; }
                    down = fiveview::NONE;
                    key_down = i as i32;
                    settle_at = Some(Instant::now() + press::IDLE);
                    let emit = board.press(i);
                    if emit.relabelled {
                        caps = board.caps();
                    }
                    let mut typed = emit.text.chars();
                    match (typed.next(), typed.next()) {
                        (Some(c), None) if c == char::from(Key::Return) => {
                            let before = game.guesses.len();
                            game.submit(&words);
                            if game.guesses.len() != before {
                                write_save(&save, &game);
                            }
                        }
                        (Some(c), None) if c == char::from(Key::Backspace) => {
                            game.backspace();
                        }
                        (Some(c), None) if c.is_ascii_alphabetic() => {
                            game.letter(c);
                        }
                        // Every other key on this board types something this
                        // game has no use for: a digit, a symbol, an accent, an
                        // arrow. It moves the board's own latches and nothing
                        // else, which the relabel above has already taken care
                        // of.
                        _ => {}
                    }
                }
            }
        }

        if let Some(at) = settle_at {
            if Instant::now() >= at {
                settle_at = None;
                down = fiveview::NONE;
                key_down = fiveview::NONE;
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
                                // THE BOARD FOLLOWS THE DEVICE ROUND AND KEEPS
                                // ITS LATCHES, which is libra2-ui/src/keyboard.rs's own
                                // rule: a reader who turned the device has
                                // turned the device, not pressed shift.
                                board.resize(lw as i32, lh as i32);
                                caps = board.caps();
                                fiveview::publish_page(&win, &layout);
                                fiveview::publish(&win, &layout, &caps, &game, down, key_down);
                                fiveview::draw(
                                    &window,
                                    &panel,
                                    &mut frame,
                                    lw,
                                    panel.take_refresh(Some(refresh::Reason::Orientation)).unwrap(),
                                );
                                shown = fivepaint::shown(
                                    &game,
                                    &layout.caps,
                                    &caps,
                                    down,
                                    key_down,
                                );
                                say!(
                                    "libra2-fiveletters: turned to {}, a {lw}x{lh} surface with \
                                     {} px slots",
                                    o.as_str(),
                                    layout.cell
                                );
                                continue;
                            }
                            Err(why) => say!("libra2-fiveletters: that turn was refused: {why}"),
                        }
                    }
                }
                Ok(None) => {}
                Err(e) => say!("libra2-fiveletters: the orientation file says {e}"),
            }
        }

        // --- and what the pass owes the panel -------------------------------
        let after = fivepaint::shown(&game, &layout.caps, &caps, down, key_down);
        let owed = owed.max(fivepaint::frame_between(&shown, &after));
        if let Some(reason) = panel.take_refresh(owed.reason()) {
            fiveview::publish(&win, &layout, &caps, &game, down, key_down);
            shown = after;
            fiveview::draw(&window, &panel, &mut frame, lw, reason);
            let took = began.elapsed().as_millis();
            if took > SLOW_PASS_MS {
                say!(
                    "libra2-fiveletters: that pass took {took} ms from the key to the update, \
                     which is over the {SLOW_PASS_MS} ms a finger is answered in."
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
            say!("libra2-fiveletters: lost idle work ownership: {e}");
            break 'working;
        }
    }

    write_save(&save, &game);
    say!("libra2-fiveletters: closing.");
    0
}

/// The day's round, with whatever of it is on the card already played into it.
///
/// A SAVED DAY THAT IS NOT TODAY IS YESTERDAY'S GAME, and its guesses are
/// dropped: the record is what carries forward, and a board of yesterday's
/// guesses against today's word would be five wrong marks nobody made.
fn open_round(words: &Words, save: &Path, today: i64) -> Game {
    let text = std::fs::read_to_string(save).unwrap_or_default();
    let (record, day, guesses) = match Game::from_save(&text) {
        Ok(parts) => parts,
        Err(why) => {
            if !text.is_empty() {
                say!("libra2-fiveletters: {} will not load: {why}", save.display());
                say!("libra2-fiveletters: starting today's word with no record behind it");
            }
            (fivegame::Record { settled: today - 1, ..fivegame::Record::default() }, today, Vec::new())
        }
    };
    let mut game = Game::daily(words, today, record);
    if day != today {
        if !guesses.is_empty() {
            say!(
                "libra2-fiveletters: the card holds {} guesses for day {day} and it is day \
                 {today}, so today starts fresh",
                guesses.len()
            );
        }
        return game;
    }
    let wanted = guesses.len();
    for guess in guesses {
        game.typing = guess;
        game.submit(words);
    }
    if game.guesses.len() != wanted {
        say!(
            "libra2-fiveletters: the card holds {wanted} guesses for today and {} of them are \
             still words in the list, so the rest were dropped",
            game.guesses.len()
        );
    }
    say!(
        "libra2-fiveletters: day {today}, {} of {} guesses played, streak {}",
        game.guesses.len(),
        fivegame::GUESSES,
        game.record.streak
    );
    game
}

/// Where the word list lives: at the root of the app's own card image.
fn list_path() -> PathBuf {
    let dir = std::env::var("LIBRA2_APP_DIR").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(dir).join(fivewords::LIST_FILE)
}

/// Where the saved game lives. `libra2-2048/src/lib.rs::save_path`'s own rule.
fn save_path() -> PathBuf {
    libra2_ui::platform::session::AppStorage::from_env().save_file(fivegame::SAVE_FILE)
}

fn write_save(path: &Path, game: &Game) {
    // Practice must never replace the daily guesses already on the card.
    if game.mode == fivegame::Mode::Practice { return; }
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(dir);
        }
    }
    if let Err(e) = std::fs::write(path, game.to_save()) {
        say!("libra2-fiveletters: could not write {}: {e}", path.display());
    }
}

/// A seed for a practice word nobody chose.
fn fresh_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
}

fn epoch_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn rotation_of(o: orient::Orientation) -> fb::Rotation {
    o.app_rotation()
}

/// Turn the panel. A TURN IS A RELAYOUT and the round is untouched.
fn turn(
    panel: &mut fb::Framebuffer,
    want: fb::Rotation,
    window: &Rc<MinimalSoftwareWindow>,
    frame: &mut Vec<Rgb565Pixel>,
) -> Result<(usize, usize, fivelayout::Layout), String> {
    let before = panel.logical_size();
    let was = panel.rotation;
    panel.rotation = want;
    let (lw, lh) = panel.logical_size();
    let layout = match fivelayout::lay_out(lw as i32, lh as i32) {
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

#[cfg(test)]
mod persistence_tests {
    use super::*;

    #[test]
    fn practice_submission_and_exit_preserve_daily_progress() {
        let words = Words::load("abbey\nbrace\ncrane\nerase\ngeese\nslate\nsteel\ntoast\n").unwrap();
        let dir = std::env::temp_dir().join(format!("fiveletters-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("game.save");
        let mut daily = Game::daily(&words, 42, fivegame::Record::default());
        daily.typing = "crane".into();
        daily.submit(&words);
        write_save(&path, &daily);
        let saved = std::fs::read(&path).unwrap();
        let mut practice = Game::practice(&words, 7, daily.record);
        practice.typing = practice.answer.clone();
        practice.submit(&words);
        write_save(&path, &practice);
        write_save(&path, &practice); // The same persistence path runs on exit.
        assert_eq!(std::fs::read(&path).unwrap(), saved);
        let reopened = open_round(&words, &path, 42);
        assert_eq!(reopened.guesses, daily.guesses);
        assert_eq!(reopened.record, daily.record);
        std::fs::remove_file(&path).unwrap();
        write_save(&path, &practice);
        assert!(!path.exists(), "practice must not create a daily save either");
        std::fs::remove_dir(&dir).unwrap();
    }
}

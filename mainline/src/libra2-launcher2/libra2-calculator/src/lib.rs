//! libra2-calculator: the first app of ours that is not about books (round 41a).
//!
//! # The ruling, and what it asked for
//!
//! > "Tools: a calculator, a typed notes app; Games: chess against GNU Chess,
//! > sudoku, 2048" (6 September 2026), amended the same week to "drop Notes
//! > from the plan".
//!
//! So the Tools half is this, alone. The survey `docs/apps.md` asks for came
//! first and came back empty: there is no open touch calculator built for an
//! e-ink panel that fits this stack. KOReader has none, Plato has none, and
//! every calculator on the shelf is a phone application with a toolkit under
//! it. So it is ours, and it is ours cheaply, because the two halves of a
//! calculator were both already here in some form: round 7's key band is the
//! one grid of controls this device has, and arithmetic is arithmetic.
//!
//! # What it does NOT do, and each is a decision
//!
//! **No scientific keys.** No roots, no powers, no trigonometry, no
//! parentheses. A reader with a book in one hand wants a bill split and a
//! percentage off, and a second layer of keys is a second layer to learn on a
//! panel that takes a quarter of a second to answer. The engine's precedence
//! is what buys the one thing parentheses would have bought most often.
//!
//! **It remembers nothing between sittings.** Not the display, not the memory.
//! A sum is a thing you finish; a calculator that opened holding somebody's
//! shopping bill from Tuesday would be a calculator you have to clear before
//! you can use it. The Files app's wrapper carries the same argument about
//! folders.
//!
//! **It draws nothing through fbink**, ever, for the reason `docs/apps.md`
//! section 4 gives at length.
//!
//! **Sleep preserves the calculation.** Residency lets the launcher own the
//! sleep artwork, then restores this pad with one full refresh. Leaving with
//! Back still exits; opening another app may evict the sleeping calculation.
//!
//! # What it DOES do that no other app of ours does
//!
//! **It follows all four ways up.** The launcher follows only the two
//! portraits, because every one of its pages is laid out on a fixed portrait
//! (`libra2-ui/src/orient.rs`). There is no fixed geometry in this app at all: the pad
//! is arithmetic on a width and a height and every element in
//! `ui/calculator.slint` is placed off the surface it was handed. So a turn is
//! a relayout and not a second design, and the reader can hold the thing
//! whichever way suits the hand that is not holding the book.
//!
//! # Failures
//!
//! One sentence on stderr and a non-zero exit, every time. The launcher logs
//! our stderr, so a reader whose calculator would not open leaves a line
//! saying why rather than a blank screen. Exit 0 is a reader who left.

use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};

// ---------------------------------------------------------------------------
// The shared crate's. One copy of each, compiled once for the whole
// workspace, under the names this file has always used them by.: an app
// that reimplemented the panel would be a second thing to keep right.
// #[allow(dead_code)] on each because this app uses a fraction of what a
// launcher does with them, and a warning per unused function would bury a real
// one.

// ROUND 37: THE STAMP ON THE FRONT OF EVERY LINE THIS PROGRAM WRITES.
//
// FIRST, and it has to be: `#[macro_use]` puts `say!` in front of every module
// declared after it and of nothing declared before it.
// The shared crate's macros, `say!` above all: `#[macro_use]` on the
// extern crate is what puts it in front of every module of this one,
// exactly as `#[macro_use] mod log;` did when there was one crate.
#[macro_use]
extern crate libra2_ui;
pub use libra2_ui::log;

pub use libra2_ui::mxcfb;
pub use libra2_ui::refresh;
pub use libra2_ui::twotone;
// AND THE THREE THINGS twotone.rs NEEDS THAT A CALCULATOR DOES NOT, which is
// the boundary libra2-files/src/lib.rs names at length and for the same reason:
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
// What a press IS on this panel, for the one number this app takes from it:
// how long a lifted cap stays reversed before it goes back up. libra2-launcher/src/board.rs
// comes with it because press.rs re-exports that module's CLEAR, and a module
// is type-checked whole even where nothing in this binary calls it: this pad
// has no board and its own "no key is down" is libra2-calculator/src/calcview.rs's.
pub use libra2_ui::press;
// The clock and the gauge in the status strip are the shell's own, composed by
// the shell's own code out of the zone table the image ships and the battery
// curve in our own device tree. An app that formatted a time itself would be a
// second place that decides what a time looks like on this device.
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
// The app's own four. The first three are `libra2-launcher/src/lib.rs`'s as well, so the
// crate's ordinary `cargo test` walks them; the fourth names the generated
// Slint module and only the three programs that draw this screen can.
#[allow(dead_code)]
pub mod calcengine;
#[allow(dead_code)]
pub mod calcpad;
#[allow(dead_code)]
pub mod calcpaint;
#[allow(dead_code)]
pub mod calcview;
// This app's own generated Slint module. It is a FOURTH compilation root: see
// libra2-calculator/src/calcui.rs and build.rs.
pub mod calcui;

/// The panel, named the same way the launcher names it. The contract hands it
/// over in `LIBRA2_FB` and both must mean the same node.
const FB_PATH: &str = "/dev/fb0";

/// Anything went wrong, and the line above says what.
const EXIT_FAILED: i32 = 1;

/// With no clock or background status polling, wait for input or a signal.
const IDLE_WAIT_MS: i32 = -1;

/// The same wait while the device is being followed round.
///
/// `libra2-reader/src/app.rs`'s own number and its own reason: the orientation daemon
/// publishes to a file and signals THE LAUNCHER, whose pid it knows. It does
/// not know ours, so an app that follows the device has to look at the file,
/// and a wake every half second is what makes a turn feel like a turn. It is
/// paid only while there is a daemon publishing.
const AUTO_ROTATE_WAIT_MS: i32 = 500;

/// How long a pass may take before it is worth a line in the log.
///
/// The Files app's budget, which this app is held to: a frame on the glass
/// within a quarter second of the finger. A pass that goes over it was doing
/// something between the tap and the frame that it should not have been.
const SLOW_PASS_MS: u128 = 250;

// ---------------------------------------------------------------------------
// the platform

/// The one window this binary has, handed to Slint.
///
/// `cursor_flash_cycle` is ZERO, which is the answer all five binaries in this
/// crate give for one reason: Slint's default is a one second caret cycle, and
/// on an EPDC a blink is a refresh twice a second for no information at all.
/// There is no caret on this screen and there is not going to be one.
struct CalcPlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for CalcPlatform {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    LightOpened,
    LightClosed,
    LightChanged,
    Key(usize),
    Back,
}

type Queue = Rc<RefCell<std::collections::VecDeque<Act>>>;

/// Wire every callback to the queue. Nothing here acts.
fn wire(win: &calcui::CalcWindow, q: &Queue) {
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

// ---------------------------------------------------------------------------
// signals

static STOPPING: AtomicBool = AtomicBool::new(false);

extern "C" fn on_term(_sig: libc::c_int) {
    STOPPING.store(true, Ordering::SeqCst);
}

fn install_term() {
    // Without SA_RESTART on purpose, so a SIGTERM returns from `poll` rather
    // than resuming it. The reader and the Files app install theirs the same
    // way.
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

    let fb_path = std::env::var("LIBRA2_FB").unwrap_or_else(|_| FB_PATH.to_string());
    let mut panel = match libra2_ui::appsleep::Surface::open(&fb_path) {
        Ok(p) => p,
        Err(e) => {
            say!("libra2-calculator: cannot open {fb_path}: {e}");
            return EXIT_FAILED;
        }
    };

    // WHICH WAY UP THE DEVICE IS, BEFORE THE FIRST FRAME. An app that opened
    // portrait and turned a beat later would flash the panel on the way in.
    // `following` is the FILE rather than the setting, which is the reader's
    // own rule: with Auto rotate chosen and no daemon publishing - the switch
    // off, the sensor absent, the service stopped - a wake twice a second
    // would buy nothing and cost battery for as long as the app is open.
    let auto_rotate = orient::app_auto_rotate();
    // Whether there is a daemon publishing, which is what decides the wait at
    // the foot of the loop. It is answered on every pass, so the entry read
    // below sets only the rotation.
    let mut following = false;
    if auto_rotate {
        match orient::read(Path::new(&orient::file_path())) {
            Ok(Some(o)) => {
                panel.rotation = rotation_of(o);
                say!("libra2-calculator: the device is {}, so that is the way up", o.as_str());
            }
            Ok(None) => {}
            Err(e) => say!("libra2-calculator: the orientation file says {e}"),
        }
    }

    let (mut lw, mut lh) = panel.logical_size();
    let mut pad = match calcpad::lay_out(lw as i32, lh as i32) {
        Ok(p) => p,
        Err(why) => {
            say!("libra2-calculator: {why}");
            return EXIT_FAILED;
        }
    };

    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    if let Err(e) = slint::platform::set_platform(Box::new(CalcPlatform {
        window: window.clone(),
        start: Instant::now(),
    })) {
        say!("libra2-calculator: Slint would not take the platform: {e:?}");
        return EXIT_FAILED;
    }
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
    let win = match calcui::CalcWindow::new() {
        Ok(win) => win,
        Err(e) => {
            say!("libra2-calculator: the window would not build: {e:?}");
            return EXIT_FAILED;
        }
    };
    let preferences = libra2_ui::prefs::Store::open(Path::new(libra2_ui::sysfs::BOOKS_MOUNT), Path::new(libra2_ui::prefs::MOUNTS)).load();
    win.global::<calcui::Appearance>().set_dark(preferences.dark_mode);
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

    // THE CALCULATION, AND IT STARTS EMPTY EVERY TIME. See the header.
    let mut calc = calcengine::Calc::new();
    let mut down = calcview::NO_KEY;
    // When the cap that is down goes back up. `press::IDLE` is the board's own
    // number: the unhighlight has to happen, because a pad left with a black
    // key on it after the reader has stopped looks stuck; it just must not
    // happen once per press, which would be a second update per key.
    let mut settle_at: Option<Instant> = None;

    calcview::publish_pad(&win, &pad);
    calcview::publish(&win, &calc);

    let mut frame = vec![Rgb565Pixel(0xffff); lw * lh];
    let mut inputs = match input::Input::open_watching(input::Watch::PagesAndTouch) {
        Ok(inputs) => inputs,
        Err(e) => {
            say!("libra2-calculator: cannot read /dev/input: {e}");
            return EXIT_FAILED;
        }
    };
    let (x_min, x_max, y_min, y_max) = (inputs.x_min, inputs.x_max, inputs.y_min, inputs.y_max);
    let mirror_x = libra2_ui::platform::touch_mirror_x();

    // The stale-tap window, armed once, here: the tap that started this app
    // was on a tile a moment ago and the first pad is on the glass now.
    let mut inhibit = input::Inhibit::new();
    inhibit.arm(Instant::now());
    let mut admitted = false;

    calcview::draw(&window, &panel, &mut frame, lw, refresh::Reason::ScreenChange, win.get_light_open());
    say!(
        "libra2-calculator: open on a {lw}x{lh} surface, {} keys over {} rows of {} px",
        pad.caps.len(),
        calcpad::ROWS,
        pad.row_h
    );

    // WHAT IS ON THE GLASS, so the next pass can tell what moved. Round 26b's
    // rule and its measurement: a pass that moved nothing publishes nothing
    // and paints nothing, because publishing resets a repeater wholesale and
    // painting is an update the driver has to drive.
    let mut shown = calcpaint::shown(&calc, down);

    'working: loop {
        if STOPPING.load(Ordering::SeqCst) {
            say!("libra2-calculator: asked to stop.");
            break 'working;
        }
        match panel.checkpoint(&STOPPING, &mut inputs, &mut inhibit, || {}) {
            Ok(libra2_ui::appsleep::Wake::Idle) => {},
            Ok(libra2_ui::appsleep::Wake::Stopped) => break 'working,
            Ok(libra2_ui::appsleep::Wake::Resumed) => {
                admitted = false;
                down = calcview::NO_KEY;
                settle_at = None;
                window.dispatch_event(WindowEvent::PointerExited);
                say!("libra2-calculator: resumed calculation; full wake refresh");
            }
            Err(e) => {
                say!("libra2-calculator: sleep handover failed: {e}");
                return EXIT_FAILED;
            }
        };
        let began = Instant::now();
        let mut owed = calcpaint::Frame::None;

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
                // THE PAGE KEYS DO NOTHING HERE, and that is a decision rather
                // than an omission. They turn a page on every screen on this
                // device that has pages; this one has none, and a physical key
                // that meant "plus" on one screen and "next page" everywhere
                // else would be a key a reader cannot learn.
                _ => {}
            }
        }

        // --- what the presses asked for -------------------------------------
        let acts: Vec<Act> = queue.borrow_mut().drain(..).collect();
        for act in acts {
            match act {
                Act::LightOpened => {
                    win.set_light_open(!win.get_light_open());
                    owed = owed.max(calcpaint::Frame::InPage);
                    continue;
                }
                Act::LightClosed => {
                    win.set_light_open(false);
                    owed = owed.max(calcpaint::Frame::InPage);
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
                        say!("libra2-calculator: the frontlight refused: {why}");
                    }
                    owed = owed.max(calcpaint::Frame::InPage);
                    continue;
                }
                Act::Key(i) => {
                    let Some(cap) = pad.caps.get(i) else {
                        say!("libra2-calculator: key {i} is not on a pad of {} keys", pad.caps.len());
                        continue;
                    };
                    // ONE PRESS, ONE PANEL UPDATE. The cap goes down, the key's
                    // effect runs, and the pass below draws both in one damaged
                    // region: libra2-ui/src/press.rs carries the argument and the
                    // measurement, and this is that flow written out for a pad
                    // whose keys need no layer change.
                    down = i as i32;
                    calc.press(cap.key);
                    settle_at = Some(Instant::now() + press::IDLE);
                }
                Act::Back => break 'working,
            }
        }

        // --- the cap goes back up, once, after the last press ---------------
        if let Some(at) = settle_at {
            if Instant::now() >= at {
                settle_at = None;
                down = calcview::NO_KEY;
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
                                pad = fresh;
                                calcview::publish_pad(&win, &pad);
                                calcview::publish(&win, &calc);
                                calcview::press_keys(&win, &pad, down);
                                calcview::draw(
                                    &window,
                                    &panel,
                                    &mut frame,
                                    lw,
                                    panel.take_refresh(Some(refresh::Reason::Orientation)).unwrap(),
                                    win.get_light_open(),
                                );
                                shown = calcpaint::shown(&calc, down);
                                say!(
                                    "libra2-calculator: turned to {}, a {lw}x{lh} surface with \
                                     {} px rows",
                                    o.as_str(),
                                    pad.row_h
                                );
                                continue;
                            }
                            Err(why) => say!("libra2-calculator: that turn was refused: {why}"),
                        }
                    }
                }
                Ok(None) => {}
                Err(e) => say!("libra2-calculator: the orientation file says {e}"),
            }
        }

        // --- and what the pass owes the panel -------------------------------
        let after = calcpaint::shown(&calc, down);
        let owed = owed.max(calcpaint::frame_between(&shown, &after));
        if let Some(reason) = panel.take_refresh(owed.reason()) {
            calcview::publish(&win, &calc);
            calcview::press_keys(&win, &pad, down);
            shown = after;
            calcview::draw(&window, &panel, &mut frame, lw, reason, win.get_light_open());
            let took = began.elapsed().as_millis();
            if took > SLOW_PASS_MS {
                say!(
                    "libra2-calculator: that pass took {took} ms from the press to the update, \
                     which is over the {SLOW_PASS_MS} ms a tap is answered in."
                );
            }
        }

        // AND THEN SLEEP UNTIL SOMETHING HAPPENS. `poll` never blocks, so a
        // loop without this would spin a CPU on a battery-powered device for
        // as long as the app is open. None of the three waits is a poll
        // interval: a finger or a signal wakes it immediately.
        // Round 97: a settling press is work; a rotation follow and a wait
        // for input are quiet, and the device may sleep behind the screen.
        let wait = libra2_ui::appsleep::Wait::press_follow_idle(
            settle_at.is_some(),
            following,
            AUTO_ROTATE_WAIT_MS,
            IDLE_WAIT_MS,
        );
        if let Err(e) = panel.wait(&inputs, &[], wait, &window) {
            say!("libra2-calculator: lost idle work ownership: {e}");
            break 'working;
        }
    }

    say!("libra2-calculator: closing.");
    // Exit 0 is a reader who left, which is every way out of this app that is
    // not one of the refusals above.
    0
}

/// Which quarter turn each of the daemon's four words asks for.
///
/// `orient::Orientation::rotation` answers this for the LAUNCHER, which
/// follows the two portraits and holds what it has through the two landscapes,
/// because every page in ui/screens.slint is laid out on a fixed portrait. This
/// app is the other case, exactly as `libra2-reader/src/app.rs` is, and for the same
/// reason: it has a landscape layout, because it has no fixed layout at all.
/// It is a different POLICY over the same four words rather than a second copy
/// of one.
///
/// WHICH LANDSCAPE IS WHICH IS NOT VERIFIED, and it cannot be without the
/// device. The two portraits are the launcher's own measured pair (Cw90 and
/// Cw270, DEVIATIONS 5942), so the two landscapes are the other two quarter
/// turns and differ from each other by 180 degrees; which of `None` and
/// `Cw180` goes with `buttons-down` is the fact nobody has photographed.
/// `libra2-reader/src/app.rs::rotation_of` is the same table and the same doubt, and
/// if it is the wrong way round the fix is the same two lines in both.
fn rotation_of(o: orient::Orientation) -> fb::Rotation {
    o.app_rotation()
}

/// Turn the panel, and everything that has to change shape with it.
///
/// A TURN IS A RELAYOUT. The pad is arithmetic on a width and a height, so a
/// surface of another shape is another pad, and the whole of what a turn costs
/// is one `lay_out`. The calculation itself is untouched: a reader who turns
/// the device halfway through a sum has turned the device, not cleared it.
///
/// A surface `lay_out` refuses is a turn that does not happen, said out loud,
/// with the panel left exactly as it was.
fn turn(
    panel: &mut fb::Framebuffer,
    want: fb::Rotation,
    window: &Rc<MinimalSoftwareWindow>,
    frame: &mut Vec<Rgb565Pixel>,
) -> Result<(usize, usize, calcpad::Pad), String> {
    let before = panel.logical_size();
    let was = panel.rotation;
    panel.rotation = want;
    let (lw, lh) = panel.logical_size();
    let pad = match calcpad::lay_out(lw as i32, lh as i32) {
        Ok(p) => p,
        Err(why) => {
            panel.rotation = was;
            return Err(why);
        }
    };
    libra2_ui::appsleep::resize_reused(window, frame, before, (lw, lh));
    Ok((lw, lh, pad))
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

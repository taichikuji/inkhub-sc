//! libra2-notes: somewhere to write things down (round 41c).
//!
//! # The ruling, and what it asked for
//!
//! > "Tools: a calculator, a typed notes app" (6 September 2026), amended the
//! > same week to "drop Notes from the plan" and then, after the question of
//! > the file format was answered, "add Notes back as 41c after the games".
//!
//! So this is the second half of the Tools half, and the format is the thing
//! that settled it: Markdown, one file per note, plain UTF-8 with the `.md`
//! extension, under `/mnt/onboard/libra2-linux/notes/` on the card beside the
//! reader's annotation exports.
//!
//! # It is three screens, and two of them already existed
//!
//! The LIST is My Library's list register with a note in each row, because a
//! note is a title, a first line and a date and that is what that row draws.
//! The EDITOR is round 7's keyboard with a page of the body serif over it,
//! because that board is the one way to type on this device and a second one
//! would be a second thing to learn. Neither is a design of this round's; what
//! this round wrote is the arithmetic between them.
//!
//! # What it does NOT do, and each is a decision
//!
//! **The EDITOR does not render Markdown**, and round 41c-2 did not change
//! that: what is typed is what the file holds, because a panel whose full
//! waveform is 402 ms cannot reflow a heading into a bigger face under the
//! reader's hand. What round 41c-2 added is the READ view, one word away in
//! the bar, where the same file is drawn as the six constructs it is written
//! in (`libra2-notes/src/notesread.rs`). A row of the list opens THAT.
//!
//! **No stylus and no drawing.** This panel has no digitiser and this app is
//! about words.
//!
//! **It writes nothing per keystroke.** The card is vfat on a class-4 SD card
//! and a write per character would be a write per character. The note is
//! written whole and renamed into place on a two second pause and on the way
//! out, and a note nobody has touched is not written at all - which is what
//! keeps round 31's export markers, and every other byte of a file this app
//! did not author, exactly as they were.
//!
//! **It goes nowhere off the notes folder.** Everything on this device runs as
//! root. The Files app is where a reader works on the card.
//!
//! **It draws nothing through fbink**, ever, for the reason `docs/apps.md`
//! section 4 gives at length.
//!
//! **Sleep saves the editor and preserves its place.** The shared lifecycle
//! hands the panel to the launcher and restores one complete frame on wake.
//!
//! # What it does that no other app of ours does
//!
//! **It follows all four ways up with a KEYBOARD on it.** The Calculator
//! follows the device round because its pad is arithmetic on a width and a
//! height; this app does the same with the reader's own board, which is why
//! `keyboard::layout_on` exists. The list is My Library's register laid out on
//! whichever surface it is handed, so a turn is a relayout and not a second
//! design.
//!
//! # Failures
//!
//! One sentence on stderr and a non-zero exit, every time. The launcher logs
//! our stderr, so a reader whose notes would not open leaves a line saying why
//! rather than a blank screen. Exit 0 is a reader who left.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::ComponentHandle;

// ---------------------------------------------------------------------------
// The shared crate's. One copy of each, compiled once for the whole
// workspace, under the names this file has always used them by.: an app
// that reimplemented the panel would be a second thing to keep right.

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
// AND THE THREE THINGS twotone.rs NEEDS, which is the boundary
// libra2-files/src/lib.rs names at length and for the same reason: fb.rs blits
// through `twotone::apply`, and `twotone::for_page` is written against
// `crate::MainWindow` and `crate::termdraw::area()`. A module is type-checked
// whole, so the names have to resolve and the only honest way to resolve them
// is the real ones. Link-time dead code elimination takes all of it back out.
pub use libra2_ui::keyboard;
pub use libra2_ui::term;
pub use libra2_ui::termdraw;
pub use libra2_ui::fb;
pub use libra2_ui::input;
pub use libra2_ui::orient;
// What a press IS on this panel, for the one number this app takes from it:
// how long a lifted cap stays reversed before it goes back up. libra2-launcher/src/board.rs
// comes with it because press.rs re-exports that module's CLEAR.
pub use libra2_ui::press;
// The clock and the gauge in the status strip are the shell's own, composed by
// the shell's own code out of the zone table the image ships and the battery
// curve in our own device tree.
//
// AND `listgeom` COMES WITH THE CLOCK (round 60), for the reason the three
// modules above come with `twotone`: `clock::ROWS` is
// `listgeom::ZONES.rows()`, a module is type-checked whole, and the only
// honest way to resolve a name is the real one. It is `i32` arithmetic that
// imports nothing, and link-time dead code elimination takes it back out.
pub use libra2_ui::listgeom;
pub use libra2_ui::clock;
pub use libra2_ui::frontlight_table;
pub use libra2_ui::sysfs;
// AND THE STATUS STRIP'S OWN MODEL (round 48): which of the six controls
// answer in this process, what each one opens, the four facts the strip
// shows and the frontlight the sun's sheet drives. It is the shared
// crate's, so `cargo test` walks it once whichever binary is built.
pub use libra2_ui::strip;
// The card's own operations: the rename with its stale-identity refusal, the
// delete with the same, the date formatter and the name rules. Nothing in this
// app reimplements one of them.
pub use libra2_ui::files;
// The app's own four. The first two are `libra2-launcher/src/lib.rs`'s as well, so the
// crate's ordinary `cargo test` walks them; the third names the generated
// Slint module and only the three programs that draw this screen can.
#[allow(dead_code)]
pub mod notestore;
#[allow(dead_code)]
pub mod notesapp;
#[allow(dead_code)]
pub mod notesread;
#[allow(dead_code)]
pub mod notesview;
// This app's own generated Slint module. It is an EIGHTH compilation root: see
// libra2-notes/src/notesui.rs and build.rs.
pub mod notesui;

/// The panel, named the same way the launcher names it. The contract hands it
/// over in `LIBRA2_FB` and both must mean the same node.
const FB_PATH: &str = "/dev/fb0";

/// Anything went wrong, and the line above says what.
const EXIT_FAILED: i32 = 1;

/// How long the loop waits for a finger before waking to look around.
///
/// No status polling: wait for input or a signal when no save/rotation is due.
const IDLE_WAIT_MS: i32 = -1;

/// The same wait while the device is being followed round.
const AUTO_ROTATE_WAIT_MS: i32 = 500;

/// How long a hand rests before the note is written back.
///
/// TWO SECONDS, from the brief, and the number is a measurement of a person
/// rather than of a card: a touch typist's gap between words is about a fifth
/// of a second and a gap between sentences about a second, so two seconds is
/// "they have stopped" and not "they are thinking about the next word". What
/// it buys is that a save never lands between two keystrokes, where the write
/// would be paid for out of the reader's own typing.
const SAVE_PAUSE: Duration = Duration::from_secs(2);

/// How long a pass may take before it is worth a line in the log.
const SLOW_PASS_MS: u128 = 250;

// ---------------------------------------------------------------------------
// the platform

/// The one window this binary has, handed to Slint.
///
/// `cursor_flash_cycle` is ZERO, which is the answer every binary in this
/// crate gives for one reason: Slint's default is a one second caret cycle,
/// and on an EPDC a blink is a refresh twice a second for no information at
/// all. THIS app is the one with a caret in it that a reader looks at for
/// minutes, so it is the one where that would have cost the most.
struct NotesPlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
    clipboard: RefCell<String>,
}

impl Platform for NotesPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> std::time::Duration {
        self.start.elapsed()
    }
    fn cursor_flash_cycle(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
    fn set_clipboard_text(&self, text: &str, clipboard: slint::platform::Clipboard) {
        if matches!(clipboard, slint::platform::Clipboard::DefaultClipboard) {
            *self.clipboard.borrow_mut() = text.to_owned();
        }
    }
    fn clipboard_text(&self, clipboard: slint::platform::Clipboard) -> Option<String> {
        matches!(clipboard, slint::platform::Clipboard::DefaultClipboard).then(|| self.clipboard.borrow().clone())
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
    Open(usize),
    RowMenu(usize),
    Back,
    Chip,
    Overflow,
    Paged(i32),
    MenuChosen(i32),
    MenuDismissed,
    SheetCommitted,
    SheetCancelled,
    Key(i32),
    BodyEdited,
    Title,
    EditAction(i32),
    /// The toggle in the bar, both ways, and a tap on a task's box in Read.
    ToRead,
    ToEdit,
    Task(i32),
}

type Queue = Rc<RefCell<std::collections::VecDeque<Act>>>;

/// Wire every callback to the queue. Nothing here acts.
fn wire(win: &notesui::NotesWindow, q: &Queue) {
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
    push!(on_chip, Act::Chip);
    push!(on_overflow, Act::Overflow);
    push1!(on_paged, Act::Paged);
    push1!(on_menu_chosen, Act::MenuChosen);
    push!(on_menu_dismissed, Act::MenuDismissed);
    push!(on_sheet_committed, Act::SheetCommitted);
    push!(on_sheet_cancelled, Act::SheetCancelled);
    push1!(on_key_pressed, Act::Key);
    push!(on_body_edited, Act::BodyEdited);
    push!(on_title_pressed, Act::Title);
    push1!(on_edit_action, Act::EditAction);
    push!(on_to_read, Act::ToRead);
    push!(on_to_edit, Act::ToEdit);
    push1!(on_task_toggled, Act::Task);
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

/// Where a release is dispatched when the gesture turned out to be a swipe.
///
/// `libra2-launcher/src/lib.rs`'s own `OFF_PANEL`, and its reason: Slint decides a click by
/// where the RELEASE landed, so a release outside the element the press was in
/// is a press let go of, which is exactly what a swipe is. Minus a thousand is
/// not a magic number, it is simply nowhere.
const OFF_PANEL: slint::LogicalPosition = slint::LogicalPosition { x: -1000.0, y: -1000.0 };

// ---------------------------------------------------------------------------
// signals

static STOPPING: AtomicBool = AtomicBool::new(false);

extern "C" fn on_term(_sig: libc::c_int) {
    STOPPING.store(true, Ordering::SeqCst);
}

fn install_term() {
    // Without SA_RESTART on purpose, so a SIGTERM returns from `poll` rather
    // than resuming it.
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

    let dir = notestore::folder();
    let mut mounted = notesview::card_is_mounted();
    if mounted {
        if let Err(why) = notestore::ensure_folder(&dir) {
            say!("libra2-notes: {why}");
            mounted = false;
        }
    } else {
        say!(
            "libra2-notes: {} is not mounted, so there is nothing to list. The page says so \
             rather than showing an empty folder that looks like a card with no notes on it.",
            sysfs::BOOKS_MOUNT
        );
    }

    let fb_path = std::env::var("LIBRA2_FB").unwrap_or_else(|_| FB_PATH.to_string());
    let mut panel = match libra2_ui::appsleep::Surface::open(&fb_path) {
        Ok(p) => p,
        Err(e) => {
            say!("libra2-notes: cannot open {fb_path}: {e}");
            return EXIT_FAILED;
        }
    };

    // WHICH WAY UP THE DEVICE IS, BEFORE THE FIRST FRAME. An app that opened
    // portrait and turned a beat later would flash the panel on the way in.
    let auto_rotate = orient::app_auto_rotate();
    let mut following = false;
    if auto_rotate {
        match orient::read(Path::new(&orient::file_path())) {
            Ok(Some(o)) => {
                panel.rotation = rotation_of(o);
                say!("libra2-notes: the device is {}, so that is the way up", o.as_str());
            }
            Ok(None) => {}
            Err(e) => say!("libra2-notes: the orientation file says {e}"),
        }
    }

    let (mut lw, mut lh) = panel.logical_size();

    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    if let Err(e) = slint::platform::set_platform(Box::new(NotesPlatform {
        window: window.clone(),
        start: Instant::now(),
        clipboard: RefCell::new(String::new()),
    })) {
        say!("libra2-notes: Slint would not take the platform: {e:?}");
        return EXIT_FAILED;
    }
    window.set_size(slint::PhysicalSize::new(lw as u32, lh as u32));
    let win = match notesui::NotesWindow::new() {
        Ok(win) => win,
        Err(e) => {
            say!("libra2-notes: the window would not build: {e:?}");
            return EXIT_FAILED;
        }
    };
    let preferences = libra2_ui::prefs::Store::open(Path::new(sysfs::BOOKS_MOUNT), Path::new(libra2_ui::prefs::MOUNTS)).load();
    win.global::<notesui::Appearance>().set_dark(preferences.dark_mode);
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

    let mut a = notesapp::App::new(dir, mounted);
    a.private_storage = libra2_ui::platform::storage_policy().private_tree;
    a.rescan(mounted, lh as f32);

    // The board, laid out on the surface this app opened on. It is the
    // shell's own, so a note here is typed on the board a rename anywhere else
    // on this device is typed on.
    // THE WORD ON THE COMMIT KEY IS THE ONE THING THE BOARD KNOWS ABOUT WHICH
    // SCREEN IT IS ON. It is baked into the caps, so the board is built again
    // when it changes, which happens exactly twice: when the rename sheet goes
    // up and when it comes down. See `notesview::commit_word`.
    let mut commit = notesview::commit_word(&a.sheet);
    let mut kb = keyboard::Keyboard::new(commit);
    kb.fit_editor(lw as i32, lh as i32);
    let mut physical = libra2_ui::physical_keyboard::Keyboard::default();
    let mut physical_connected = false;
    let mut down = press::CLEAR;
    let mut settle_at: Option<Instant> = None;
    // When the note is written back, if there is anything to write.
    let mut save_at: Option<Instant> = None;
    let mut dirty_since: Option<Instant> = None;

    win.set_board_top(kb.top() as f32);
    notesview::press_keys(&win, &kb.caps(), press::CLEAR);

    // Which quantiser the two-tone zones use, read once: it is a field
    // override and not a per-pass decision (libra2-ui/src/twotone.rs).
    let dither = twotone::shipped();

    notesview::publish(&win, &mut a, lw as f32, lh as f32);

    let mut frame = vec![Rgb565Pixel(0xffff); lw * lh];
    // WHAT IS ON THE GLASS, pixel for pixel, so that a keystroke can be driven
    // over the rows that really changed rather than over the element Slint had
    // to invalidate whole. See `notesview::draw`; it is the whole of round
    // 41c-2's answer to 48 per cent.
    let mut last = vec![Rgb565Pixel(0xffff); lw * lh];
    let mut inputs = match input::Input::open_watching(input::Watch::WithKeyboard) {
        Ok(inputs) => inputs,
        Err(e) => {
            say!("libra2-notes: cannot read /dev/input: {e}");
            return EXIT_FAILED;
        }
    };
    let (x_min, x_max, y_min, y_max) = (inputs.x_min, inputs.x_max, inputs.y_min, inputs.y_max);
    let mirror_x = libra2_ui::platform::touch_mirror_x();

    // The stale-tap window, armed once, here: the tap that started this app
    // was on a tile a moment ago and the first list is on the glass now.
    let mut inhibit = input::Inhibit::new();
    inhibit.arm(Instant::now());
    let mut admitted = false;

    let zones = notesview::zones(&a, win.get_keyboard_top(), dither, lw, lh);
    let mut in_flight = notesview::draw(
        &window,
        &panel,
        &mut frame,
        &mut last,
        lw,
        lh,
        &zones,
        refresh::Reason::ScreenChange,
    )
    .1;
    say!(
        "libra2-notes: open on a {lw}x{lh} surface, {} note(s), {} to a page",
        a.notes.len(),
        notesapp::slots(lh as f32)
    );

    // WHAT IS ON THE GLASS, so the next pass can tell what moved. Round 26b's
    // rule and its measurement: a pass that moved nothing publishes nothing
    // and paints nothing.
    let mut shown = a.shown();
    // AT MOST ONE UPDATE PENDING, and every press applied even while it is
    // driving. `notesapp::Drive` owns the rule and carries the argument.
    let mut drive = notesapp::Drive::default();
    // Where the finger went down, for the swipe that turns a page in Read.
    let mut went_down: Option<(i32, i32)> = None;

    'writing: loop {
        if STOPPING.load(Ordering::SeqCst) {
            say!("libra2-notes: asked to stop.");
            break 'writing;
        }
        let woke = match panel.checkpoint(&STOPPING, &mut inputs, &mut inhibit, || {
            if a.screen == notesapp::Screen::Editor {
                a.save(&notesview::typed(&win), now_secs());
                save_at = None;
                dirty_since = None;
            }
        }) {
            Ok(libra2_ui::appsleep::Wake::Idle) => false,
            Ok(libra2_ui::appsleep::Wake::Stopped) => break 'writing,
            Ok(libra2_ui::appsleep::Wake::Resumed) => {
                physical.reset();
                let _ = inputs.take_keyboard_events();
                admitted = false;
                went_down = None;
                down = press::CLEAR;
                settle_at = None;
                in_flight = None;
                drive = notesapp::Drive::default();
                window.dispatch_event(WindowEvent::PointerExited);
                notesview::press_keys(&win, &kb.caps(), down);
                say!("libra2-notes: resumed saved editor; full wake refresh");
                true
            }
            Err(e) => {
                say!("libra2-notes: sleep handover failed: {e}");
                break 'writing;
            }
        };
        let began = Instant::now();
        let mut owed = if woke { notesapp::Frame::Screen } else { notesapp::Frame::None };

        for event in inputs.poll() {
            let event = orient::through(event, panel.rotation);
            match event {
                input::Event::TouchDown { x, y } => {
                    admitted = inhibit.accepts(Instant::now());
                    if !admitted {
                        continue;
                    }
                    let (px, py) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
                    went_down = if a.screen==notesapp::Screen::List &&
                        press::on_paging_bar(px as i32,notesapp::rail(lw as f32,lh as f32).0 as i32) {
                        None
                    } else {Some((px as i32, py as i32))};
                    let position = slint::LogicalPosition::new(px as f32, py as f32);
                    window.dispatch_event(WindowEvent::PointerMoved { position });
                    window.dispatch_event(WindowEvent::PointerPressed {
                        position,
                        button: PointerEventButton::Left,
                    });
                    // A press moves the caret, which the app cannot see: it is
                    // the window's own and it follows the finger. The render
                    // below decides whether that is true this time, and a
                    // press that changed no pixel blits nothing.
                    owed = owed.max(notesapp::Frame::InPage);
                }
                input::Event::TouchMove { x, y } => {
                    if !admitted {
                        continue;
                    }
                    let (px, py) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
                    window.dispatch_event(WindowEvent::PointerMoved {
                        position: slint::LogicalPosition::new(px as f32, py as f32),
                    });
                }
                input::Event::TouchUp { x, y } => {
                    let from = went_down.take();
                    if !admitted {
                        continue;
                    }
                    let (px, py) = to_logical(&panel, x, y, x_min, x_max, y_min, y_max, mirror_x);
                    // Lists and reading pages share the paging gesture. Menus,
                    // sheets, the light control and editor keep their own touch.
                    let swipe = from
                        .filter(|_| matches!(a.screen,notesapp::Screen::Read|notesapp::Screen::List)
                            && a.menu==notesapp::Menu::None && a.sheet==notesapp::Sheet::None
                            && !win.get_light_open())
                        .and_then(|f| press::page_swipe(f, (px as i32, py as i32)));
                    let position = match swipe {
                        Some(_) => OFF_PANEL,
                        None => slint::LogicalPosition::new(px as f32, py as f32),
                    };
                    window.dispatch_event(WindowEvent::PointerReleased {
                        position,
                        button: PointerEventButton::Left,
                    });
                    window.dispatch_event(WindowEvent::PointerExited);
                    if let Some(by) = swipe {
                        if a.screen==notesapp::Screen::List {
                            a.page=a.page.saturating_add_signed(by as isize).min(a.pages(lh as f32).saturating_sub(1));
                        } else {a.read_by(by, lh as f32);}
                    }
                    owed = owed.max(notesapp::Frame::InPage);
                }
                // THE PAGE KEYS TURN A PAGE, which is what they do on every
                // screen on this device that has one. On the list that is a
                // page of notes; in the editor there are no pages, so they
                // move the caret by a LINE, which is the nearest thing the
                // brief asked for and is what a page key means to a hand
                // holding a page of text.
                input::Event::PageUp { .. } => match a.screen {
                    notesapp::Screen::List => {
                        if a.page > 0 {
                            a.page -= 1;
                        }
                    }
                    // AND IN READ THEY TURN A PAGE OF THE NOTE, which is what
                    // they do on every screen on this device that has pages.
                    notesapp::Screen::Read => a.read_by(-1, lh as f32),
                    notesapp::Screen::Editor => {
                        caret_by_a_line(win.window(), slint::platform::Key::UpArrow);
                        owed = owed.max(notesapp::Frame::InPage);
                    }
                },
                input::Event::PageDown { .. } => match a.screen {
                    notesapp::Screen::List => {
                        if a.page + 1 < a.pages(lh as f32) {
                            a.page += 1;
                        }
                    }
                    notesapp::Screen::Read => a.read_by(1, lh as f32),
                    notesapp::Screen::Editor => {
                        caret_by_a_line(win.window(), slint::platform::Key::DownArrow);
                        owed = owed.max(notesapp::Frame::InPage);
                    }
                },
                _ => {}
            }
        }

        let connected = inputs.keyboard_connected();
        if connected != physical_connected {
            physical_connected = connected;
            win.set_physical_keyboard(connected);
            win.set_keyboard_visible(!connected);
            owed = owed.max(notesapp::Frame::Screen);
        }
        for event in inputs.take_keyboard_events() {
            if let Some(stroke) = physical.feed(event) {
                if a.screen == notesapp::Screen::Editor || matches!(a.sheet, notesapp::Sheet::Rename { .. }) {
                    stroke.dispatch(win.window());
                    owed = owed.max(notesapp::Frame::InPage);
                }
            }
        }

        // --- what the taps asked for ----------------------------------------
        loop {
            let act = queue.borrow_mut().pop_front();
            let Some(act) = act else { break };
            match act {
                Act::BodyEdited => {
                    if a.screen == notesapp::Screen::Editor {
                        let now = Instant::now();
                        let first = *dirty_since.get_or_insert(now);
                        // Continuous typing still reaches durable storage.
                        save_at = Some((now + SAVE_PAUSE).min(first + Duration::from_secs(30)));
                        win.set_save_status("Unsaved changes".into());
                        owed = owed.max(notesapp::Frame::InPage);
                    }
                }
                Act::Title => {
                    if a.screen == notesapp::Screen::List { continue; }
                    let text = if a.screen == notesapp::Screen::Editor { notesview::typed(&win) } else { a.read.clone() };
                    win.set_sheet_text(notestore::title_of(&text, "").into());
                    a.sheet_notice.clear();
                    a.sheet = notesapp::Sheet::Title { text };
                    inhibit.arm(Instant::now());
                }
                Act::EditAction(i) => {
                    if a.screen != notesapp::Screen::Editor { continue; }
                    if i == 5 {
                        win.set_keyboard_visible(!win.get_keyboard_visible());
                    } else if i == 6 {
                        use libra2_ui::physical_keyboard::Layout;
                        physical.layout = if physical.layout == Layout::Us { Layout::Uk } else { Layout::Us };
                        win.set_keyboard_layout(if physical.layout == Layout::Us { "US" } else { "UK" }.into());
                    } else if let Some(stroke) = editor_shortcut(i) {
                        stroke.dispatch(win.window());
                    }
                    owed = owed.max(notesapp::Frame::InPage);
                }
                Act::LightOpened => {
                    win.set_light_open(!win.get_light_open());
                    owed = owed.max(notesapp::Frame::Screen);
                    continue;
                }
                Act::LightClosed => {
                    win.set_light_open(false);
                    owed = owed.max(notesapp::Frame::Screen);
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
                        say!("libra2-notes: the frontlight refused: {why}");
                    }
                    owed = owed.max(notesapp::Frame::InPage);
                    continue;
                }
                Act::Open(i) => {
                    a.notice.clear();
                    let whole = a.first(lh as f32) + i;
                    // A ROW OPENS THE NOTE TO BE READ (round 41c-2). The
                    // window's own input is seeded all the same, so the Edit
                    // toggle has the note in it the moment it is pressed.
                    if let Some(text) = a.open_note(whole) {
                        notesview::open_editor(&win, &text);
                        inhibit.arm(Instant::now());
                    }
                }
                Act::RowMenu(i) => {
                    a.notice.clear();
                    let whole = a.first(lh as f32) + i;
                    if a.notes.get(whole).is_some() {
                        a.menu = notesapp::Menu::Row(whole);
                    }
                }
                Act::Chip => {
                    a.notice.clear();
                    a.menu = notesapp::Menu::Sort;
                }
                Act::Overflow => {
                    a.notice.clear();
                    a.menu = notesapp::Menu::Overflow;
                }
                Act::MenuDismissed => a.menu = notesapp::Menu::None,
                Act::Paged(p) => {
                    let p = p.max(0) as usize;
                    if p < a.pages(lh as f32) {
                        a.page = p;
                    }
                }
                Act::Back => match a.screen {
                    // THE WAY OUT OF THE EDITOR IS A SAVE, and it comes out
                    // into READ (round 41c-2): the editor was one tap from the
                    // reading view and the way back out of it is the way it
                    // came in. The brief's own rule about the save is
                    // unchanged and it is the last thing that happens before
                    // the screen changes, so a reader who writes a line and
                    // leaves has written a line.
                    notesapp::Screen::Editor => {
                        let typed = notesview::typed(&win);
                        if a.save(&typed, now_secs()) {
                            a.rescan(notesview::card_is_mounted(), lh as f32);
                        }
                        if a.has_unsaved(&typed) {
                            win.set_save_status(format!("Not saved: {}", a.notice).into());
                            owed = owed.max(notesapp::Frame::InPage);
                            continue;
                        }
                        save_at = None;
                        dirty_since = None;
                        a.set_read_text(&typed);
                        a.screen = notesapp::Screen::Read;
                        a.menu = notesapp::Menu::None;
                        // THE BOARD GOES WITH THE SCREEN and nothing here has
                        // to hide it: the editor's input lives inside
                        // `if root.screen == "edit"`, so changing the screen
                        // destroys the element, the focus goes with it, and
                        // Slint's own `text-input-focused` takes the keyboard
                        // down. That is the same trigger the rename sheet has
                        // used since round 7.
                    }
                    // Out of Read is back to the list. Nothing is written
                    // here, because nothing on that screen changed the note
                    // that was not written the moment it was tapped.
                    notesapp::Screen::Read => {
                        a.screen = notesapp::Screen::List;
                        a.menu = notesapp::Menu::None;
                    }
                    // And out of the list is out of the app: an app that
                    // trapped the reader in its own root would be an app with
                    // no way out, which is the one thing the contract's
                    // lifecycle will not have.
                    notesapp::Screen::List => break 'writing,
                },
                Act::MenuChosen(i) => {
                    let i = i.max(0) as usize;
                    match a.menu {
                        notesapp::Menu::Row(row) => {
                            a.menu = notesapp::Menu::None;
                            a.row_action(row, i);
                            if matches!(a.sheet, notesapp::Sheet::Rename { .. }) {
                                if let Some(n) = a.notes.get(row) {
                                    win.set_sheet_text(n.name.clone().into());
                                }
                                inhibit.arm(Instant::now());
                            }
                        }
                        notesapp::Menu::Overflow => {
                            a.menu = notesapp::Menu::None;
                            // ONE ROW, AND SINCE ROUND 41c-3 IT IS THE ONE WAY
                            // TO A NEW NOTE: the row at the top of the list
                            // that used to be the other one is gone.
                            if i == 0 {
                                a.start_note();
                                notesview::open_editor(&win, "");
                                inhibit.arm(Instant::now());
                            }
                        }
                        // One order, already on. The chooser closes and
                        // nothing moves, which is what a tick a reader taps
                        // again means everywhere else in this UI.
                        notesapp::Menu::Sort => a.menu = notesapp::Menu::None,
                        notesapp::Menu::None => {}
                    }
                }
                Act::SheetCancelled => {
                    a.sheet = notesapp::Sheet::None;
                    a.sheet_notice.clear();
                    inhibit.clear();
                }
                Act::SheetCommitted => {
                    let done = match &a.sheet {
                        notesapp::Sheet::Title { text } => {
                            match notestore::with_title(text, &win.get_sheet_text()) {
                                Err(message) => { a.sheet_notice = message.into(); false }
                                Ok(text) => {
                                    a.save(&text, now_secs());
                                    if a.has_unsaved(&text) {
                                        a.sheet_notice = a.notice.clone();
                                        false
                                    } else {
                                        notesview::open_editor(&win, &text);
                                        a.set_read_text(&text);
                                        a.sheet = notesapp::Sheet::None;
                                        save_at = None;
                                        dirty_since = None;
                                        true
                                    }
                                }
                            }
                        }
                        notesapp::Sheet::Rename { .. } => {
                            a.commit_rename(&win.get_sheet_text().to_string())
                        }
                        notesapp::Sheet::Confirm { .. } => {
                            a.commit_delete();
                            true
                        }
                        notesapp::Sheet::None => true,
                    };
                    if done {
                        inhibit.clear();
                        a.rescan(notesview::card_is_mounted(), lh as f32);
                    }
                }
                Act::Key(i) => {
                    // ONE KEYSTROKE, ONE PANEL UPDATE. The cap goes down, the
                    // key's effect runs, and the pass below draws both in one
                    // damaged region: libra2-ui/src/press.rs carries the argument and
                    // the measurement.
                    //
                    // The keystroke goes to the WINDOW and not to a screen,
                    // which is the launcher's own arrangement: whatever
                    // TextInput has focus receives it, so the same key reaches
                    // the note in the editor and the name in the rename sheet
                    // with no second path.
                    let emit = kb.press(i.max(0) as usize);
                    down = if emit.relabelled { press::CLEAR } else { i };
                    notesview::press_keys(&win, &kb.caps(), down);
                    keyboard::dispatch(win.window(), &emit);
                    settle_at = Some(Instant::now() + press::IDLE);
                    // TextInput's edited callback schedules saves for every
                    // input source, including undo, paste and hardware keys.
                    owed = owed.max(notesapp::Frame::InPage);
                }
                // --- the toggle in the bar, and a task turned over ----------
                Act::ToEdit => {
                    if a.screen != notesapp::Screen::Editor {
                        notesview::open_editor(&win, &a.read.clone());
                        a.screen = notesapp::Screen::Editor;
                        inhibit.arm(Instant::now());
                    }
                }
                Act::ToRead => {
                    if a.screen == notesapp::Screen::Editor {
                        // THE SAME SAVE THE WAY OUT MAKES. Read draws what is
                        // in the note, so what is being typed has to reach the
                        // note before it is read.
                        let typed = notesview::typed(&win);
                        if a.save(&typed, now_secs()) {
                            a.rescan(notesview::card_is_mounted(), lh as f32);
                        }
                        if a.has_unsaved(&typed) {
                            win.set_save_status(format!("Not saved: {}", a.notice).into());
                            owed = owed.max(notesapp::Frame::InPage);
                            continue;
                        }
                        save_at = None;
                        dirty_since = None;
                        a.set_read_text(&typed);
                        a.screen = notesapp::Screen::Read;
                        inhibit.arm(Instant::now());
                    }
                }
                Act::Task(line) => {
                    if a.toggle_task(line, now_secs()) {
                        // The list under it has moved: the note has a new
                        // date, and its first line may have been the task.
                        a.rescan(notesview::card_is_mounted(), lh as f32);
                        // And the editor is seeded again, so a reader who
                        // taps Edit after ticking a box sees the tick.
                        notesview::open_editor(&win, &a.read.clone());
                    }
                }
            }
        }

        // --- the word on the commit key follows the screen ------------------
        let want = notesview::commit_word(&a.sheet);
        if want != commit {
            commit = want;
            let mut fresh = keyboard::Keyboard::new(commit);
            fresh.fit_editor(lw as i32, lh as i32);
            // The layer and the latches are the reader's, not the sheet's: a
            // board that dropped out of the symbol layer because a sheet went
            // up would be a board that loses a half-typed name.
            std::mem::swap(&mut fresh, &mut kb);
            down = press::CLEAR;
            notesview::press_keys(&win, &kb.caps(), down);
            owed = owed.max(notesapp::Frame::InPage);
        }

        // --- the cap goes back up, once, after the last press ---------------
        if let Some(at) = settle_at {
            if Instant::now() >= at {
                settle_at = None;
                down = press::CLEAR;
                notesview::press_keys(&win, &kb.caps(), down);
                owed = owed.max(notesapp::Frame::InPage);
            }
        }

        // --- and the note goes to the card, once, after the last key --------
        if let Some(at) = save_at {
            if Instant::now() >= at {
                save_at = None;
                dirty_since = None;
                let typed = notesview::typed(&win);
                if a.save(&typed, now_secs()) {
                    // The list under the editor has moved: a new note has a
                    // file now and an old one has a new date. It is read again
                    // here rather than on the way out, so the list the reader
                    // comes back to is the list the card holds.
                    a.rescan(notesview::card_is_mounted(), lh as f32);
                }
                if a.has_unsaved(&typed) {
                    win.set_save_status(format!("Not saved: {}", a.notice).into());
                } else {
                    dirty_since = None;
                    let words = notestore::body(&typed).split_whitespace().count();
                    win.set_save_status(format!("Saved · {words} {}", if words == 1 { "word" } else { "words" }).into());
                }
                owed = owed.max(notesapp::Frame::InPage);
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
                        panel.rotation = want;
                        let (nw, nh) = panel.logical_size();
                        libra2_ui::appsleep::resize_reused(&window, &mut frame, (lw, lh), (nw, nh));
                        lw = nw;
                        lh = nh;
                        // The panel's own copy goes with it: a surface of
                        // another shape has nothing in common with the one
                        // that was on the glass, and the turn is flashed
                        // whole, which fills it again.
                        last = vec![Rgb565Pixel(0xffff); lw * lh];
                        // A TURN IS A RELAYOUT. The board is arithmetic on a
                        // width and a height, and so is the list; the note in
                        // the editor is untouched, because a reader who turns
                        // the device has turned the device, not stopped
                        // writing.
                        kb.fit_editor(lw as i32, lh as i32);
                        win.set_board_top(kb.top() as f32);
                        notesview::press_keys(&win, &kb.caps(), down);
                        let pages = notesapp::pages(
                            a.notes.len(),
                            notesapp::slots(lh as f32),
                        );
                        if a.page >= pages {
                            a.page = pages - 1;
                        }
                        notesview::publish(&win, &mut a, lw as f32, lh as f32);
                        let zones = notesview::zones(&a, win.get_keyboard_top(), dither, lw, lh);
                        in_flight = notesview::draw(
                            &window,
                            &panel,
                            &mut frame,
                            &mut last,
                            lw,
                            lh,
                            &zones,
                            panel.take_refresh(Some(refresh::Reason::Orientation)).unwrap(),
                        )
                        .1;
                        shown = a.shown();
                        say!(
                            "libra2-notes: turned to {}, a {lw}x{lh} surface with {} note(s) \
                             to a page",
                            o.as_str(),
                            notesapp::slots(lh as f32)
                        );
                        continue;
                    }
                }
                Ok(None) => {}
                Err(e) => say!("libra2-notes: the orientation file says {e}"),
            }
        }

        // --- and what the pass owes the panel -------------------------------
        let after = a.shown();
        drive.owe(owed.max(notesapp::frame_between(&shown, &after)));
        shown = after;

        // --- and one update at a time reaches the panel ---------------------
        //
        // THE BENCH FAULT, ANSWERED. Everything above this line has already
        // happened: every press that arrived this pass is in the note, every
        // tap has acted, and none of it waited for the glass. What is left is
        // when to draw, and `Drive` answers it in three words - idle, wait, or
        // send - with at most one update outstanding at the driver and
        // everything owed while it is outstanding folded into the next one.
        match drive.step() {
            notesapp::Step::Idle => {}
            notesapp::Step::Wait => {
                if let Some(marker) = in_flight.take() {
                    if let Err(e) = panel.wait_for_update(marker) {
                        say!("libra2-notes: the panel would not be waited for: {e}");
                    }
                }
                // AND ROUND AGAIN RATHER THAN STRAIGHT ON, so the presses that
                // arrived while the panel was driving are read and applied
                // before the next update is drawn. That is the whole of "every
                // press is applied even while an update is in flight".
                continue 'writing;
            }
            notesapp::Step::Send(frame_owed) => {
                let Some(reason) = panel.take_refresh(notesview::reason_for(frame_owed)) else { continue 'writing };
                if frame_owed == notesapp::Frame::Screen {
                    say!("libra2-notes: the page changed, so the whole panel is cleaned");
                }
                notesview::publish(&win, &mut a, lw as f32, lh as f32);
                let zones = notesview::zones(&a, win.get_keyboard_top(), dither, lw, lh);
                let (sent, marker) = notesview::draw(
                    &window,
                    &panel,
                    &mut frame,
                    &mut last,
                    lw,
                    lh,
                    &zones,
                    reason,
                );
                in_flight = marker;
                if sent == 0 {
                    // Nothing on the glass differs from what is already there,
                    // so nothing was driven and nothing is outstanding.
                    in_flight = None;
                    drive.sent_nothing();
                }
                let took = began.elapsed().as_millis();
                if took > SLOW_PASS_MS {
                    say!(
                        "libra2-notes: that pass took {took} ms from the event to the \
                         update, which is over the {SLOW_PASS_MS} ms a tap is answered in."
                    );
                }
            }
        }

        // AND THEN SLEEP UNTIL SOMETHING HAPPENS. `poll` never blocks, so a
        // loop without this would spin a CPU on a battery-powered device for
        // as long as the app is open. None of the four waits is a poll
        // interval: a finger, a page key or a signal wakes it immediately.
        // Round 97: a save still to be written is work, and so is a
        // settling press; otherwise the device may sleep behind the page.
        let wait = next_wait(settle_at.is_some(), save_at.is_some(), following);
        if let Err(e) = panel.wait(&inputs, &[], wait, &window) {
            say!("libra2-notes: lost idle work ownership: {e}");
            break 'writing;
        }
    }

    // THE LAST SAVE, on the way out for good. A reader who presses the power
    // key or whose battery runs out mid-word has had every pause of two
    // seconds written already; this is the one for the word after the last of
    // them.
    if a.screen == notesapp::Screen::Editor {
        let typed = notesview::typed(&win);
        a.save(&typed, now_secs());
    }

    say!("libra2-notes: closing.");
    // Exit 0 is a reader who left, which is every way out of this app that is
    // not one of the refusals above.
    0
}

/// Move the caret by one line, which is what a page key means in the editor.
///
/// `keyboard::dispatch`'s own pair of events, for the same reason it exists:
/// the focused `TextInput` owns the caret, so an arrow key is handed to it as
/// the key it really is and the wrapping, the line height and the UTF-8
/// boundaries are all its.
pub fn editor_shortcut(action: i32) -> Option<libra2_ui::physical_keyboard::Stroke> {
    let text = *["z", "Z", "c", "v", "a"].get(usize::try_from(action).ok()?)?;
    Some(libra2_ui::physical_keyboard::Stroke {
        text: text.into(), control: true, shift: action == 1, alt: false, meta: false,
    })
}

fn caret_by_a_line(window: &slint::Window, key: slint::platform::Key) {
    let text: slint::SharedString = char::from(key).to_string().into();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
}

#[cfg(test)]
mod editor_workflow_tests {
    use super::*;

    #[test]
    fn typing_toolbar_undo_clipboard_and_external_selection_edit_the_real_input() {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
        slint::platform::set_platform(Box::new(NotesPlatform {
            window: window.clone(), start: Instant::now(), clipboard: RefCell::new(String::new()),
        })).unwrap();
        let win = notesui::NotesWindow::new().unwrap();
        window.set_size(slint::PhysicalSize::new(1264, 1680));
        win.set_screen("edit".into());
        win.set_board_top(920.0);
        let edits=Rc::new(std::cell::Cell::new(0));
        { let edits=edits.clone(); win.on_body_edited(move || edits.set(edits.get()+1)); }
        let weak=win.as_weak();
        win.on_edit_action(move |i| {
            let w=weak.unwrap();
            if let Some(stroke)=editor_shortcut(i) { stroke.dispatch(w.window()); }
            if i == 5 { w.set_keyboard_visible(!w.get_keyboard_visible()); }
        });
        win.show().unwrap();
        let mut pixels=vec![Rgb565Pixel(0xffff);1264*1680];
        let mut draw=|| {
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            window.draw_if_needed(|r| { r.render(&mut pixels,1264); });
        };
        draw();
        let type_text=|text: &str| keyboard::dispatch(win.window(),&keyboard::Emit {
            text:text.into(),ctrl:false,relabelled:false,
        });
        type_text("Hello café");
        assert_eq!(win.get_body(),"Hello café");
        assert!(edits.get()>0, "physical edits must schedule autosave too");
        let tap=|index: usize| {
            let position=slint::LogicalPosition::new(64.0+(index as f32+0.5)*1136.0/6.0,win.get_keyboard_top()-44.0);
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed { position,button:PointerEventButton::Left });
            window.dispatch_event(WindowEvent::PointerReleased { position,button:PointerEventButton::Left });
        };
        tap(0); assert_eq!(win.get_body(),"");
        tap(1); assert_eq!(win.get_body(),"Hello café");
        tap(4); tap(2); // Select all, Copy.
        type_text("Replacement");
        tap(4); tap(3); // Selection must not overwrite the explicit clipboard.
        assert_eq!(win.get_body(),"Hello café");
        let mut k=libra2_ui::physical_keyboard::Keyboard::default();
        for (code,value) in [(107,1),(107,0),(42,1),(105,1),(105,0),(42,0),(14,1),(14,0)] {
            if let Some(s)=k.feed(input::KeyboardEvent::Key { device:"folio".into(),code,value }) { s.dispatch(win.window()); }
        }
        assert_eq!(win.get_body(),"Hello caf", "Shift+Left and Backspace select and remove a Unicode character");
        tap(5); assert!(!win.get_keyboard_visible());
        assert_eq!(win.get_keyboard_top(),1680.0);
        tap(5); assert!(win.get_keyboard_visible());
        assert_eq!(win.get_keyboard_top(),920.0);
        draw();
        for (index, face) in [(0, notesread::Face::Body), (1, notesread::Face::Italic),
            (2, notesread::Face::Bold), (3, notesread::Face::Sub), (4, notesread::Face::Head)] {
            for text in ["the note of the 123", "Wider headings café 0123456789"] {
                win.set_probe(text.into());
                win.set_probe_face(index);
                let actual = win.get_probe_w();
                let measured = notesread::width(face, text);
                assert!((actual - measured).abs() <= 1.0, "face {index}: {text}: renderer {actual}, layout {measured}");
            }
        }
        win.set_sheet_text("A title".into());
        win.set_sheet("title".into());
        draw();
        type_text(" updated");
        assert!(win.get_sheet_text().contains("updated"), "title sheet receives keyboard input");
        assert_eq!(win.get_body(), "Hello caf", "title typing must not change the body");
        win.set_sheet("".into());
        draw();
        type_text("again");
        assert!(win.get_body().contains("again"), "closing title sheet restores editor focus");
    }
}

/// Which quarter turn each of the daemon's four words asks for.
///
/// `libra2-calculator/src/lib.rs::rotation_of`, and it carries the same doubt: which
/// of the two landscapes is `buttons-down` is the one fact nobody has
/// photographed, and if it is the wrong way round the fix is the same two lines
/// in every file that has this table.
fn rotation_of(o: orient::Orientation) -> fb::Rotation {
    o.app_rotation()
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
    panel.app_touch_to_logical(fx.min(pw - 1), fy.min(ph - 1))
}

/// Seconds since the epoch, which is what a note's stamped name is made of.
fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The next wait, and whether the device may sleep behind the page during it
/// (round 97). A save still to be written is work, and so is a press still
/// settling; following the rotation and waiting for the pen are quiet.
fn next_wait(settling: bool, saving: bool, following: bool) -> libra2_ui::appsleep::Wait {
    if saving && !settling {
        libra2_ui::appsleep::Wait::busy(SAVE_PAUSE.as_millis() as i32)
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
    fn a_save_still_to_write_keeps_the_device_awake_and_a_written_page_does_not() {
        assert_eq!(next_wait(false, true, false), Wait::busy(SAVE_PAUSE.as_millis() as i32));
        assert!(!next_wait(true, true, true).quiet, "a settling press is work too");
        assert_eq!(next_wait(false, false, true), Wait::quiet(AUTO_ROTATE_WAIT_MS));
        assert_eq!(next_wait(false, false, false), Wait::quiet(IDLE_WAIT_MS));
    }
}

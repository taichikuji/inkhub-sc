//! reMarkable development session using the launcher UI and real reader.
//! Books and reader data stay in the dedicated development directory.
//! Radio controls use stock NetworkManager; no stock notebooks or boot slots are changed.
#[path = "remarkable/network.rs"]
mod network;
#[path = "remarkable/booktree.rs"]
mod booktree;
#[path = "remarkable/bookwatch.rs"]
mod bookwatch;
#[path = "remarkable/books.rs"]
mod books;
#[path = "remarkable/pin.rs"]
mod pin;
#[path = "remarkable/sleep.rs"]
mod sleep;
#[path = "remarkable/sleep_lock.rs"]
mod sleep_lock;
#[path = "remarkable/wake_alarm.rs"]
mod wake_alarm;
#[path = "remarkable/power_deadline.rs"]
mod power_deadline;
#[path = "remarkable/session.rs"]
mod session;
#[path = "remarkable/applications.rs"]
mod applications;
#[path = "remarkable/terminal.rs"]
mod terminal;
#[path = "remarkable/packages.rs"]
mod packages;
#[path = "remarkable/ota.rs"]
mod ota;
#[path = "remarkable/preferences.rs"]
mod preferences;
#[path = "remarkable/clock_jobs.rs"]
mod clock_jobs;
#[path = "remarkable/keys.rs"]
mod keys;
#[path = "remarkable/device.rs"]
mod device;
#[path = "remarkable/settings.rs"]
mod settings;
#[path = "remarkable/stock_updates.rs"]
mod stock_updates;
#[path = "remarkable/timers.rs"]
mod timers;
#[path = "remarkable/sharing.rs"]
mod sharing;
#[path = "remarkable/usb_share.rs"]
mod usb_share;
#[path = "remarkable/sync.rs"]
mod sync;
#[path = "remarkable/cloud.rs"]
mod cloud;
#[path = "remarkable/weather.rs"]
mod weather;
#[path = "remarkable/catalogues.rs"]
mod catalogues;
#[path = "remarkable/downloads.rs"]
mod downloads;
#[path = "remarkable/power_requests.rs"]
mod power_requests;
#[path = "remarkable/setup.rs"]
mod setup;
#[path = "remarkable/search.rs"]
mod search;
#[path = "remarkable/dry_run.rs"]
mod dry_run;
#[path = "remarkable/touch.rs"]
mod touch;
#[path = "remarkable/home_turn.rs"]
mod home_turn;
#[path = "remarkable/pen_notice.rs"]
mod pen_notice;
#[path = "remarkable/boot_count.rs"]
mod boot_count;
#[path = "remarkable/stop.rs"]
mod stop;
use libra2_launcher::{MainWindow, library, recents};
use libra2_ui::press;
use libra2_ui::{fb::Framebuffer, input::{Event, Input, Watch}, mxcfb, refresh::{Refresh, Region}};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::ComponentHandle;
use std::{cell::{Cell, RefCell}, rc::Rc, time::{Duration, Instant}};

struct Host { window: Rc<MinimalSoftwareWindow>, start: Instant }
impl Platform for Host {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> Duration { self.start.elapsed() }
    fn cursor_flash_cycle(&self) -> Duration { Duration::ZERO }
}

/// Paint the whole buffer and drive it.
///
/// THE WHOLE-BUFFER BLIT IS THE ONLY THING THAT BOUNDS A STRAY CHILD
/// scribbling Home's pixels in a shared surface. Every session frame
/// renders the whole logical surface (`paint.frame`) and drives
/// `Region::WholePanel`, so whatever a child left in the memfd is
/// overwritten before it is driven. If any future session frame becomes
/// a partial blit, that bound is gone and a dying child's last write can
/// survive into Home's own frame.
///
/// The other loop that draws on this Framebuffer is `remarkable/pin.rs`,
/// which runs its own draw-and-poll loop and PUMPS NOTHING. That is
/// correct and it must stay that way: by the time `unlock` is called the
/// child has already parked (`libra2-ui/src/appsleep.rs` drops the panel
/// before it publishes the release file), so no claim is held and no
/// wait is outstanding. A pump inside `pin::gate` would make the PIN
/// screen a second painter on a surface this loop is already drawing
/// whole-panel frames into. Do not add one.
///
/// IT SAYS WHETHER IT DREW, and the caller that cares is the boot stamp:
/// `draw_if_needed` is a no-op when nothing is dirty, so "the loop reached the
/// draw" and "a frame went on the glass" are two different moments and the
/// bench needs the second one. Every other caller drops the answer.
fn draw(window: &MinimalSoftwareWindow, fb: &Framebuffer, pixels: &mut [Rgb565Pixel], width: usize, full: bool) -> std::io::Result<bool> {
    let mut result=Ok(());
    let drew=window.draw_if_needed(|renderer| {
        renderer.render(pixels,width);
        let refresh=Refresh {
            waveform: if full { mxcfb::WAVEFORM_MODE_GC16 } else { mxcfb::WAVEFORM_MODE_AUTO },
            mode: if full { mxcfb::UPDATE_MODE_FULL } else { mxcfb::UPDATE_MODE_PARTIAL },
            region: Region::WholePanel,
        };
        result=fb.paint(refresh,|paint|paint.frame(pixels,width))
            .ok_or_else(||std::io::Error::other("Display update failed"))
            .and_then(|marker|fb.wait_for_update(marker));
    });
    result.map(|()|drew)
}
/// Keyboard frames use the same focused-field zones as the Kobo launcher.
/// Compare the rendered pixels so the unchanged space between the field and
/// key does not turn a fast text update into a whole-page content refresh.
fn draw_keyboard(window: &MinimalSoftwareWindow, fb: &Framebuffer,
    pixels: &mut [Rgb565Pixel], width: usize, full: bool,
    ui: &libra2_launcher::MainWindow, scale: f32) -> std::io::Result<bool> {
    let mut old = Vec::new();
    let mut drew = false;
    window.draw_if_needed(|renderer| {
        old.extend_from_slice(pixels);
        renderer.render(pixels, width);
        drew = true;
    });
    if !drew { return Ok(false); }
    let logical = libra2_launcher::twotone::for_page(ui,
        libra2_ui::twotone::shipped(), (width as f32 / scale).round() as usize,
        (pixels.len() as f32 / width as f32 / scale).round() as usize);
    let zones = logical.scaled(scale);
    paint_typing_delta(fb, pixels, &old, width, full, &zones)?;
    Ok(true)
}

fn paint_typing_delta(fb: &Framebuffer, pixels: &[Rgb565Pixel], old: &[Rgb565Pixel],
    width: usize, full: bool, zones: &libra2_ui::twotone::Zones) -> std::io::Result<()> {
    let refresh = libra2_ui::refresh::for_reason(if full {
        libra2_ui::refresh::Reason::ScreenChange
    } else { libra2_ui::refresh::Reason::InPage });
    let marker = libra2_ui::typing::paint_delta(fb, pixels, old, width, refresh,
        zones, libra2_ui::twotone::Ink::Normal);
    if let Some(marker) = marker { fb.wait_for_update(marker)?; }
    Ok(())
}

/// One frame of the Terminal page: the scene, then the grid over it.
///
/// The grid is written into the SAME surface Slint renders into, after it has
/// rendered, which is `libra2-ui/src/termdraw.rs`'s own arrangement and its
/// reason: assigning a new buffer to a Slint Image marks the whole Image
/// dirty, so one echoed character would cost a whole-grid redraw.
///
/// Two things can make a frame here and either is enough: Slint wanted a
/// repaint, or the shell said something. When NEITHER did, nothing is driven
/// at all - a terminal sitting at a prompt costs this panel nothing. And when
/// Slint did repaint, it has painted over the grid area, so the grid is owed
/// in full before it is written back.
fn draw_terminal(
    window: &MinimalSoftwareWindow,
    fb: &Framebuffer,
    pixels: &mut [Rgb565Pixel],
    width: usize,
    full: bool,
    page: &mut terminal::Terminal,
    dark: bool,
    ui: &MainWindow,
    scale: f32,
) -> std::io::Result<()> {
    let mut old = Vec::new();
    let mut painted = false;
    window.draw_if_needed(|renderer| {
        old.extend_from_slice(pixels);
        renderer.render(pixels, width);
        painted = true;
    });
    if painted {
        page.owe_everything();
    }
    if !painted {
        if !page.has_damage() { return Ok(()); }
        old.extend_from_slice(pixels);
    }
    let grid = page.overlay(pixels, width, dark);
    if !painted && !grid {
        return Ok(());
    }
    let mut zones = libra2_launcher::twotone::for_page(ui,
        libra2_ui::twotone::shipped(), (width as f32 / scale).round() as usize,
        (pixels.len() as f32 / width as f32 / scale).round() as usize).scaled(scale);
    zones.add(page.fit().area());
    paint_typing_delta(fb, pixels, &old, width, full, &zones)
}

/// The InkHub splash, drawn as this session's very first frame.
///
/// # The fault this exists for
///
/// On the reMarkable 2 there is no controller until the session's software
/// TCON is up, about 9.8 s into the boot, and the first thing the session
/// drew was Home at 11.6 s (docs/ports/remarkable-2.md). So for the first
/// eleven and a half seconds the glass holds whatever the last owner left on
/// it and the tablet looks switched off. The reMarkable 1 has a kernel EPDC
/// and `remarkable-display-init` takes the panel before the session; this
/// board has neither, and the only program that can put anything on the glass
/// is the one that owns the timing.
///
/// So the session draws the splash itself, the moment the panel is open and
/// BEFORE the UI is built: one GC16 full frame over the whole panel, and Home
/// replaces it when Slint has a scene. The asset is the one the Kobo image
/// installs as `/usr/share/libra2-linux/splash.pgm`, rendered at this panel's
/// own size by `tools/gen-splash.py --panel` and carried in the payload.
///
/// # What a missing asset does
///
/// CALLED ON ONE BOARD AND OUTSIDE DRY RUNS ONLY; the call site says why.
///
/// One line and nothing else. A splash is the least important thing this
/// device does - `S21libra2-splash` says the same - and a session that
/// refused to start because a picture was not there would be a tablet that
/// would not boot over a picture. The line names the file, so the absence is
/// in the journal rather than merely invisible.
///
/// Where the boot capture writes what the touch node said.
///
/// Under /run rather than in the tree: it belongs to this boot and to no
/// other, and a tmpfs is where a thing that must not survive a reboot goes.
/// The directory is the one the display owner already binds its socket in,
/// so it exists by the time the session runs.
const TOUCH_BOOT_CAPTURE: &str = "/run/inkhub-startup/touch-boot.txt";

/// Start the boot capture of the touch node, before this session opens
/// anything.
///
/// WHY A SECOND PROGRAM AND NOT A LINE IN THIS ONE. The question the bench
/// asked - "initial 2 short taps on My Apps after your install did not
/// register" - is a question about what this session does with the node, and
/// this session cannot be the only witness to it: it opens the node at one
/// point, throws that client away and opens a second one
/// (`Input::open_watching` twice, either side of `ui.show()` and the PIN
/// gate), so a record kept inside it has the same holes the fault might live
/// in. `bin/remarkable-touch-capture` opens the node on its own account
/// before any of that and writes down every record with a CLOCK_MONOTONIC
/// stamp; this session stamps its own lines on the same clock, and
/// `tools/remarkable-touch-boot.py` reads the two together.
///
/// It takes no EVIOCGRAB and neither does this session, so the kernel gives
/// each opener its own copy of every event and the capture changes nothing
/// about what the session sees.
///
/// ONE BOARD AND OUTSIDE DRY RUNS ONLY, for the splash's own two reasons: the
/// reMarkable 1's payload carries no such binary, and a dry run is a
/// read-only preflight whose report must not be followed by a line saying a
/// file was written under /run.
fn start_touch_capture(root: &std::path::Path) -> Option<std::process::Child> {
    let binary = root.join("bin/remarkable-touch-capture");
    if !binary.is_file() {
        eprintln!(
            "remarkable-session: {} is not in this payload, so the boot capture of the \
             touch node was not taken",
            binary.display()
        );
        return None;
    }
    let Some(node) = libra2_ui::input::touch_node_path() else {
        eprintln!(
            "remarkable-session: no node under /dev/input advertises ABS_MT_POSITION_X, so \
             there is no touch node to capture"
        );
        return None;
    };
    match std::process::Command::new(&binary)
        .arg(&node)
        .arg(TOUCH_BOOT_CAPTURE)
        .stdin(std::process::Stdio::null())
        .spawn()
    {
        Ok(child) => {
            println!(
                "remarkable-session: the boot capture of {node} started at {} ms, writing {}",
                libra2_ui::input::monotonic_ms(),
                TOUCH_BOOT_CAPTURE
            );
            Some(child)
        }
        Err(error) => {
            eprintln!(
                "remarkable-session: {} would not start: {error}. The boot has no touch \
                 capture; everything else is unaffected.",
                binary.display()
            );
            None
        }
    }
}

/// Open the touch and power nodes, and say when.
///
/// THE STAMP IS THE WHOLE REASON THIS WRAPPER EXISTS. An evdev client sees
/// only what arrived after its own open, so every open is a seam where a
/// contact already in flight is lost, and this session makes several of them:
/// one before the UI is built, one after the PIN gate, and one after every
/// child that owned the panel. A journal that says when each of them happened
/// can be laid against `bin/remarkable-touch-capture`'s record of what the
/// node was saying at the time, and the two together answer where a tap went.
fn open_input(why: &str) -> std::io::Result<Input> {
    let input = Input::open_watching(Watch::WithPower)?;
    println!(
        "remarkable-session: touch: the node was opened at {} ms ({why})",
        libra2_ui::input::monotonic_ms()
    );
    Ok(input)
}

/// Returns whether anything was driven, which is what the test reads.
fn splash(
    fb: &Framebuffer,
    pixels: &mut [Rgb565Pixel],
    width: usize,
    height: usize,
    asset: &std::path::Path,
) -> bool {
    let bytes = match std::fs::read(asset) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("remarkable-session: no splash at {}: {error}. The glass stays as the \
                       last owner left it until Home arrives.", asset.display());
            return false;
        }
    };
    let grey = match libra2_ui::face::read_pgm(&bytes) {
        Ok(grey) => grey,
        Err(error) => {
            eprintln!("remarkable-session: {}: {error}. No splash is drawn.", asset.display());
            return false;
        }
    };
    if (grey.w, grey.h) != (width, height) {
        eprintln!("remarkable-session: {} is {}x{} and this panel is {width}x{height}, so no \
                   splash is drawn.", asset.display(), grey.w, grey.h);
        return false;
    }
    for (out, &p) in pixels.iter_mut().zip(grey.px.iter()) {
        *out = Rgb565Pixel(libra2_ui::grey::TABLE[p as usize]);
    }
    // GC16 FULL over the whole panel, which is what a first frame on a panel
    // whose state nobody knows has to be: this board's TCON has just opened
    // and its idea of what every cell is holding is a guess until one full
    // waveform has run.
    let refresh = Refresh {
        waveform: mxcfb::WAVEFORM_MODE_GC16,
        mode: mxcfb::UPDATE_MODE_FULL,
        region: Region::WholePanel,
    };
    let driven = fb
        .paint(refresh, |paint| paint.frame(pixels, width))
        .ok_or_else(|| std::io::Error::other("Display update failed"))
        .and_then(|marker| fb.wait_for_update(marker));
    match driven {
        Ok(()) => {
            println!("remarkable-session: the splash is on the glass");
            true
        }
        Err(error) => {
            eprintln!("remarkable-session: the splash would not go on the glass: {error}");
            false
        }
    }
}

/// The handover screen, and the one line the five-book bench reads.
///
/// `set_handover_line` is a Slint property: it is drawn on the GLASS and
/// it is not in the journal, so before this the bench parser had nothing
/// to split a journal on and every book collapsed into one row.
/// `tools/remarkable2-reader-bench.py` anchors on the line below, which
/// carries the PATH rather than the title because the path is what the
/// operator asked for and what the reader's own lines carry.
fn opening(ui: &MainWindow, window: &MinimalSoftwareWindow, fb: &Framebuffer, pixels: &mut [Rgb565Pixel], width: usize, title: &str, path: &std::path::Path) -> std::io::Result<()> {
    println!("remarkable-session: opening {}", path.display());
    ui.set_open_card("".into());
    ui.set_launch_notice("".into());
    ui.set_handover_line(format!("Opening {title}").into());
    ui.set_screen("handover".into());
    ui.window().request_redraw();
    draw(window,fb,pixels,width,true).map(|_drew|())
}

/// What the session exits with when the panel itself failed.
///
/// On the reMarkable 2 the timing controller is ours: when the deadline
/// detector charges a miss it parks the panel, blanks it and ends the
/// runtime, and every update after that is refused. There is nothing to
/// paint over and nothing to retry. The session ends with this code,
/// inkhub.service fails, and its OnFailure puts the tablet back on
/// stock. It is its own number so the journal says which fault it was.
const EXIT_PANEL_FAULT: i32 = 70;

/// Ask the running session for a screenshot of its own surface, and say
/// what came back.
///
/// It runs over ssh with none of the session's environment, so it uses
/// the FIXED socket path rather than `INKHUB_DISPLAY_SOCKET`. It opens
/// no panel, takes no governor and reads no input: the whole of this
/// path is a connect, one 28 byte request and one 32 byte reply.
fn shot(socket: &std::path::Path) -> Result<i32, Box<dyn std::error::Error>> {
    let reply = libra2_ui::display::shot(socket)?;
    match reply.kind() {
        Some(libra2_ui::display::ReplyKind::Shot) => {
            println!("remarkable-session: {} bytes written to {}",
                reply.value, libra2_ui::display::SHOT_PATH);
            if reply.torn() {
                println!("remarkable-session: taken outside the quiet window: a claim is held \
                    and this frame could be torn");
            }
            Ok(0)
        }
        Some(libra2_ui::display::ReplyKind::NotNow) => {
            eprintln!("remarkable-session: the panel is quiesced, so there is nothing on the \
                      glass to take a picture of. Wake the tablet and ask again.");
            Ok(1)
        }
        other => {
            eprintln!("remarkable-session: the display owner answered {other:?} rather than a \
                      shot");
            Ok(1)
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // THE ARGV CHECK IS THE VERY FIRST THING, before `run` and before
    // anything is opened.
    if std::env::args().nth(1).as_deref() == Some("--shot") {
        return match shot(std::path::Path::new(libra2_ui::display::SOCKET_PATH)) {
            Ok(0) => Ok(()),
            Ok(code) => std::process::exit(code),
            Err(error) => {
                eprintln!("remarkable-session: --shot: {error}");
                std::process::exit(1);
            }
        };
    }
    let outcome = run();
    if libra2_ui::fb::panel_fault_seen() {
        if let Err(error) = &outcome {
            eprintln!("remarkable-session: the panel failed: {error}");
        }
        eprintln!("remarkable-session: this board drives its own panel and the drive failed; \
                   ending the session so stock can come back (exit {EXIT_PANEL_FAULT})");
        std::process::exit(EXIT_PANEL_FAULT);
    }
    outcome
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    if !mxcfb::is_remarkable() { return Err("Expected a reMarkable".into()); }
    let profile = libra2_ui::platform::require_supported()?;
    let mut fb = Framebuffer::open("/dev/fb0")?;
    // DECLARED AFTER `fb`, and that is load-bearing: locals drop in
    // reverse declaration order, so the listener and any live claim go
    // before the Framebuffer that holds the other Rc to the software
    // TCON, which parks and blanks the panel on its own way out.
    let mut display = fb.take_display_server();
    // A panel that is ours with no server bound is a refusal with a
    // line, not a silent Home. KEYED ON THE BACKEND and not on
    // `drives_its_own_panel()`: in a dry run the Framebuffer is the
    // recording stand-in, so it drives no panel and takes no server, and
    // a refusal written the other way would never fire there. A tap on a
    // book during the installer's verify step would then spawn the real
    // reader with no socket named, and that reader would die with
    // Unsupported. Nothing is driven either way; what is missing is the
    // honest line.
    let no_display_owner = matches!(profile.display.backend,
        libra2_ui::platform::DisplayBackend::Remarkable2Swtcon
        | libra2_ui::platform::DisplayBackend::RemarkableVendorQt) && display.is_none();
    if no_display_owner {
        eprintln!("remarkable-session: this board's panel is ours and no display owner is \
                   bound, so books and apps cannot open in this session");
    }
    // A SESSION THAT OWNS THE PANEL HAS TO HEAR A STOP. On this board a
    // default SIGTERM leaves the rails up, the LCDIF scanning and both
    // cores at performance, with no destructor run and no failure for
    // OnFailure to catch. The handler sets a flag; the loops read it and
    // leave, and the ordinary end of the session quiesces the panel and
    // gives the clock back. See remarkable/stop.rs.
    stop::install()?;
    let (width, height) = fb.logical_size();
    if (width, height) != (1404, 1872) { return Err("Unexpected display orientation".into()); }
    // WHERE THIS INSTALLATION LIVES, read here rather than forty lines down
    // because the splash below is in it and the splash goes on the glass
    // before anything else does.
    let root = std::env::var_os("INKHUB_REMARKABLE_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "/home/root/inkhub-dev".into());
    // THE VERY FIRST ACT, AND IT IS BEFORE THE SPLASH. A boot capture of the
    // touch node, taken by a program that has not opened anything of ours, so
    // that the first taps of a boot have a witness that is not this session.
    // See `start_touch_capture`, and `tools/remarkable-touch-boot.py` for what
    // reads it. Gated exactly as the splash below is: this board only, and
    // never in a dry run.
    let mut touch_capture = if profile.id == libra2_ui::platform::DeviceId::Remarkable2
        && !libra2_ui::fb::display_dry_run()
    {
        start_touch_capture(&root)
    } else {
        None
    };
    // ONE CLIENT ON THE TOUCH NODE FOR THE WHOLE LIFE OF THE SESSION, read by
    // nobody. This board's driver drops the controller's power when the
    // node's last client closes (`pt_mt_close` is `pm_runtime_put`) and wakes
    // it at the next open, and a controller that wakes with a finger on the
    // glass takes that finger for its resting baseline and says nothing about
    // it. The session closes and reopens the node around the PIN gate and
    // around every child, so each of those was a sleep and a wake: that is
    // what lost the operator's first two taps on My Apps after a boot (17
    // September 2026), and it stopped the day the boot capture above began
    // holding the node for its two minutes, which was taken for coincidence
    // until the boot chooser met the same silence on 18 September. So the
    // hold is deliberate now and lasts as long as the session does. It is
    // never read: its queue overflows and the kernel drops that client's own
    // oldest records, which costs the readers beside it nothing. No grab.
    let _touch_keepalive = if profile.id == libra2_ui::platform::DeviceId::Remarkable2
        && !libra2_ui::fb::display_dry_run()
    {
        let held = libra2_ui::input::touch_node_path()
            .and_then(|node| std::fs::File::open(&node).ok().map(|file| (node, file)));
        match &held {
            Some((node, _)) => eprintln!(
                "remarkable-session: touch: {node} is held open for the life of the session, \
                 so the controller never sleeps between this session's own opens"),
            None => eprintln!(
                "remarkable-session: touch: no touch node could be held open, so the \
                 controller may sleep between opens and a tap that lands on a wake is lost"),
        }
        held
    } else {
        None
    };
    // THE FIRST DRIVE, and it is the splash. The panel is open, the TCON is
    // running and there is no scene yet: everything below this line - the
    // input nodes, the Slint platform, the window, the shelf, the apps -
    // happens while the reader is looking at the mark rather than at whatever
    // the last owner left on the glass. See `splash`.
    //
    // THE SESSION'S ONE SURFACE, allocated here rather than after `ui.show()`
    // because the splash is drawn into it: one 5.3 MB buffer for the life of
    // the session, as before, and no second one for one frame.
    let mut pixels = vec![Rgb565Pixel(0xffff); width * height];
    // ONLY THE BOARD WHOSE PAYLOAD CARRIES ONE, AND ONLY WHERE THE PANEL IS
    // REALLY BEING DRIVEN. Two boards run this same binary. The reMarkable
    // 1's payload ships no splash.pgm and its boot is unchanged by this
    // round, so a session there would write a missing-asset line into a
    // tight journal at every single start. And in a dry run the Framebuffer
    // is the recording stand-in: nothing reaches the glass, the installer's
    // own step says the panel was never touched, and a line underneath it
    // saying the splash is on the glass would be the one false thing at the
    // gate the operator reads.
    if matches!(profile.display.backend,
        libra2_ui::platform::DisplayBackend::Remarkable2Swtcon
        | libra2_ui::platform::DisplayBackend::RemarkableVendorQt)
        && !libra2_ui::fb::display_dry_run()
    {
        splash(&fb, &mut pixels, width, height, &root.join("splash.pgm"));
    }
    let mut input = open_input("before the UI is built")?;
    let (xmin, xmax, ymin, ymax) = (input.x_min, input.x_max, input.y_min, input.y_max);
    if xmax <= xmin || ymax <= ymin { return Err("Missing touch axis ranges".into()); }
    eprintln!("preview: create software window");
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    eprintln!("preview: set platform");
    let platform_start = Instant::now();
    eprintln!("preview: monotonic clock read");
    slint::platform::set_platform(Box::new(Host { window: window.clone(), start: platform_start }))?;
    eprintln!("preview: create launcher UI");
    let ui = MainWindow::new()?;
    libra2_launcher::developer::attach(&ui);
    eprintln!("preview: set scale and size");
    // Initial preview of the existing fixed-size Kobo layout. A later layout
    // pass will use the reMarkable's physical size and DPI throughout.
    let scale = width as f32 / 1264.0;
    ui.window().dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
    window.set_size(slint::PhysicalSize::new(width as u32, height as u32));
    let device = device::attach(&ui, &root);
    ui.set_has_frontlight(false);
    ui.set_has_bluetooth(false);
    ui.set_os_name("InkHub".into());
    // THE WHOLE STRIP, INCLUDING THE SOFTWARE UPDATE. This was the
    // literal "search" for as long as this tablet had no way to take an
    // update; the package worker gave it one, Settings has carried a
    // Software update page since, and the glyph that opens it was the
    // one control the bar still held off. Which word this board gets is
    // `strip::session_live`, so the rule is written once and tested per
    // board rather than typed here.
    ui.set_bar_live(libra2_ui::strip::session_live(Some(profile.id)).into());
    ui.set_screen("home".into());
    if libra2_ui::fb::display_dry_run() {
        let found = dry_run::Found::of(profile, &fb, &input, &root);
        print!("{}", dry_run::report(&found));
        // The installer's one gate before --select inkhub. A report that
        // ends INCOMPLETE used to exit 0, so the deploy script's own
        // "the dry run did not finish cleanly" branch was unreachable
        // and the operator found out on the first InkHub boot instead.
        if !found.ready() {
            return Err("dry run INCOMPLETE: the lines above say what is missing".into());
        }
        return Ok(());
    }
    let mut power_requests=power_requests::Requests::open(&root)?;
    libra2_ui::relocation::recover(&root.join("data"))?;
    let mut book_watch=bookwatch::BookWatch::open(&root.join("books")).ok();
    let mut home_turn=home_turn::HomeTurn::open(profile.capabilities.gyro,
        libra2_ui::platform::native_portrait());
    let mut pen_notice=pen_notice::PenNotice::open(
        std::path::Path::new("/sys/class/power_supply/nfc-marker-battery").exists(),
        Some(root.join("cache").join("marker-level")));
    let mut pen_bound=None::<Duration>;
    let mut watch_retry=Instant::now();
    let requested = Rc::new(Cell::new(-1));
    let shelf = books::attach(&ui, &root, requested.clone());
    let mut covers=libra2_launcher::artwork::Covers::new(root.join("cache/home-art"),root.join("bin/libra2-reader"))?;
    let mut cover_revision=None;
    std::fs::create_dir_all(root.join("sleep"))?;
    let mut sleep_art=libra2_launcher::sleepart::Worker::with_reader(root.join("bin/libra2-reader"));
    ui.set_sleep_images_folder("inkhub-dev/sleep".into());
    let app_requested=Rc::new(Cell::new(-1));
    let applications=applications::attach(&ui,&root,app_requested.clone());
    search::attach(&ui,shelf.clone(),applications.clone(),requested.clone(),app_requested.clone(),&root);
    // --- the Terminal page --------------------------------------------------
    //
    // A PAGE AND NOT AN APP, which is why it is here beside the callbacks
    // rather than in `session::app`: nothing is forked into the panel, the
    // shell runs beside this session and this session keeps drawing. See
    // remarkable/terminal.rs, which says why it was never wired here before.
    let term_page = Rc::new(RefCell::new(terminal::Terminal::new(width, scale, &root)));
    term_page.borrow().publish(&ui, scale);
    // A restart is a fork, and a fork must not happen inside Slint's event
    // dispatch: the callback runs in the middle of a frame. The tap sets this
    // and the loop does the work.
    let restart_terminal = Rc::new(Cell::new(false));
    { let t=term_page.clone(); ui.on_terminal_key(move |text,ctrl| t.borrow_mut().key(&text,ctrl)); }
    { let t=term_page.clone(); let w=ui.as_weak(); ui.on_terminal_scrolled_by(move |pages| {
        if let Some(ui)=w.upgrade() { t.borrow_mut().scroll(pages,&ui); }
    }); }
    { let t=term_page.clone(); let w=ui.as_weak(); ui.on_terminal_to_bottom(move || {
        if let Some(ui)=w.upgrade() { t.borrow_mut().to_bottom(&ui); }
    }); }
    { let r=restart_terminal.clone(); ui.on_terminal_restart(move || r.set(true)); }
    { let t=term_page.clone(); let w=ui.as_weak(); ui.on_terminal_back(move || {
        let Some(ui)=w.upgrade() else {return};
        let back=t.borrow().origin.clone();
        ui.set_open_card("".into());
        ui.set_screen(back.into());
    }); }
    let mut keys=keys::attach(&ui);
    let preferences = preferences::attach(&ui);
    settings::attach(&ui);
    let stock_updates = stock_updates::attach(&ui, &root);
    timers::attach(&ui,&root);
    let pin=pin::attach(&ui,&root);
    setup::attach(&ui,preferences.clone());
    let sharing=sharing::attach(&ui,&root);
    let usb_share=usb_share::attach(&ui,&root);
    let sync=sync::attach(&ui,&root);
    let cloud=cloud::attach(&ui,&root);
    let packages=packages::attach(&ui,&root);
    let weather=weather::attach(&ui,&root,preferences.clone());
    let catalogues=catalogues::attach(&ui,&root,preferences.clone());
    { let apps=applications.clone(); let request=app_requested.clone(); let weak=ui.as_weak(); ui.on_card_pressed(move |which| {
        if which == "weather" {
            if let Some(ui)=weak.upgrade() {ui.set_weather_settings_from("home".into());ui.set_screen(if ui.get_weather_located() {"weather"} else {"weather-setup"}.into());}
        } else if which == "stats" {
            if let Some(index)=apps.borrow().index_of("libra2-stats") { request.set(index); }
        }
    }); }
    let radio = network::attach(&ui);
    let powering_off = Rc::new(Cell::new(false));
    { let request=powering_off.clone(); ui.on_power_off(move || request.set(true)); }
    let restarting = Rc::new(Cell::new(false));
    { let request=restarting.clone(); ui.on_restart_now(move || request.set(true)); }
    // RESTART INTO reMARKABLE (18 September 2026): an option of Restart
    // itself, on this board only. InkHub is the default at all times, so it
    // asks the selector for ONE start of the stock software; the request is
    // written when the restart is actually taken, below.
    let restarting_into_stock = Rc::new(Cell::new(false));
    ui.set_power_restart_choices(true);
    {
        let into=restarting_into_stock.clone(); let restart=restarting.clone();
        ui.on_restart_into_stock(move || { into.set(true); restart.set(true); });
    }
    let sleeping = Rc::new(Cell::new(false));
    { let request=sleeping.clone(); ui.on_sleep_now(move || request.set(true)); }
    ui.show()?;
    // Showing a fixed-size scene may request its design size again. Restore
    // the native window extent so dark mode also covers the final panel rows.
    window.set_size(slint::PhysicalSize::new(width as u32, height as u32));
    drop(input);
    pin::gate(&pin,&ui,&window,&fb,&mut pixels,&root,&mut power_requests)?;
    input=open_input("after ui.show() and the PIN gate")?;
    // What this board reverses, and what it has instead of page keys.
    // Both are profile facts: the reMarkable 2 has one key on the whole
    // device and its touch node reports the panel's own frame.
    let mirrors = touch::mirrors();
    let has_page_keys = profile.page_buttons != libra2_ui::platform::PageButtons::None;
    // The selector raised this before it handed the tablet over; it is
    // cleared below, once there is a frame on the glass.
    let boot_count = boot_count::count(&root);
    let mut session_up = false;
    // THE SECOND MARK, ROUND 2: this session LIVED. The counter above is
    // cleared by the first touch, which is the right test for it; the mark
    // below is earned by staying up past `settle`, and the selector judges
    // the PREVIOUS selection by it. They are different questions and the
    // session answers both.
    let mut session_live = false;
    let settle = boot_count::settle();
    // THE FIVE STAMPS THE BENCH READS, and every one of them is said once.
    //
    // They are what `tools/remarkable-touch-boot.py` lays the boot capture
    // against: the node's opens (said by `open_input` above), the moment a
    // frame first reached the glass, the first raw record this session's own
    // Input read, the first Event its decoder made and the first press it
    // handed Slint. Between them they say, for every contact in the capture,
    // whether this session had the node open then and what it did with it.
    let mut first_frame_said = false;
    let mut first_raw_said = false;
    let mut first_event_said = false;
    let mut first_press_said = false;
    // A wait on the boot capture that would not be taken, said once.
    let mut capture_reap_said = false;
    let mut previous_screen = String::new();
    let mut drawn_shelf_revision=u64::MAX;
    let mut status_checked = None::<Instant>;
    let mut clock_minute = None::<i64>;
    // WAS THIS WAKE SOMEBODY? (23 September 2026) Under the Paper Pure's
    // autosleep the tablet also wakes for Wi-Fi and the charger. Measured
    // there, a Wi-Fi wake became a clock repaint, and each repaint holds the
    // tablet up about 4.6 s for the panel's power chip. So a sleep seen in the
    // clocks clears this, and only an input event sets it again: Home's
    // clock and the weather wait for the person, not for the radio. Awake on
    // the cable nothing sleeps, so nothing changes there.
    let mut used_since_sleep = true;
    let mut slept_gap = libra2_ui::hold::slept_since_boot_ms();
    let mut pointer_active = false;
    let mut swipe_start = None;
    println!("reMarkable preview: {width}x{height}, touch={xmin}..{xmax},{ymin}..{ymax}");
    loop {
        if stop::requested() {
            println!("remarkable-session: a stop was asked for; quiescing the panel and giving the clock back");
            if let Err(error)=sleep::quiesce_panel(&fb) {
                eprintln!("remarkable-session: the panel would not quiesce on the way out: {error}");
            }
            break;
        }
        // Leave without first trying to paint a panel that is parked and
        // blanked. `main` turns this into EXIT_PANEL_FAULT 70.
        //
        // AND IT QUIESCES ON THE WAY OUT, exactly as the pump's own Err
        // arm below does. The spec says both arms behave the same way;
        // they did not, and a fatal path with two different shapes is
        // one a later change will get wrong.
        if libra2_ui::fb::panel_fault_seen() {
            if let Err(error)=sleep::quiesce_panel(&fb) {
                eprintln!("remarkable-session: the panel would not quiesce on the way out: {error}");
            }
            return Err("the panel failed while Home was in front".into());
        }
        // THE PUMP, ONCE PER PASS, AND IT IS NOT OPTIONAL. A bounded
        // poll that nothing pumps does nothing at all: without this a
        // --shot during Home is accepted by nobody, a stray client never
        // gets the refusal it is owed, and a governor hold-over left
        // over from the Home repaint never relaxes. An Err from it is
        // the panel fault path and nothing else.
        if let Some(server) = display.as_mut() {
            if let Err(error) = server.pump() {
                eprintln!("remarkable-session: the display owner faulted: {error}");
                if let Err(error)=sleep::quiesce_panel(&fb) {
                    eprintln!("remarkable-session: the panel would not quiesce on the way out: {error}");
                }
                return Err("the panel failed while Home was in front".into());
            }
        }
        let external_action=power_requests.poll();
        slint::platform::update_timers_and_animations();
        device.poll(&ui);
        stock_updates.borrow_mut().poll(&ui);
        preferences.poll_clock(&ui);
        radio.borrow_mut().poll(&ui, pointer_active);
        sharing.borrow_mut().poll(&ui,pointer_active);
        usb_share.borrow_mut().poll(&ui,pointer_active);
        sync.borrow_mut().poll(&ui);
        // The Cloud folder's own scheduler, at the rate the page asks
        // for: ten seconds idle, one second with a transfer running.
        // `holding` is the session taking the panel away from this
        // loop, which is the one state a transfer must not start in.
        cloud::poll(&cloud,&ui,sleeping.get() || powering_off.get() || restarting.get());
        pin.borrow().poll(&ui);
        if packages.borrow_mut().poll(&ui,sharing.borrow().changing() || usb_share.borrow().changing() || sync.borrow().working() || catalogues.borrow().working() || preferences.clock_working()) {applications.borrow_mut().reload(&ui,&root);}
        if let Some(gap) = libra2_ui::hold::slept_since_boot_ms() {
            if slept_gap.is_some_and(|was| gap.saturating_sub(was) >= libra2_ui::hold::FOREIGN_SLEEP_MS) {
                used_since_sleep = false;
            }
            slept_gap = Some(gap);
        }
        weather.borrow_mut().poll(&ui,pointer_active || !used_since_sleep);
        if catalogues.borrow_mut().poll(&ui) {shelf.borrow_mut().refresh(&ui);}
        if weather.borrow_mut().take_changed() {
            shelf.borrow().publish_stats(&ui,&preferences.home.borrow(),preferences.offset(preferences::now()));
        }
        // THE CLOCK ON THE MINUTE, NOT ON THE TICK (23 September 2026). It
        // was republished on the fifteen second tick below, which is time
        // this session was awake: after a sleep the glass showed the old
        // minute for up to fifteen seconds of the next use. Now it is
        // republished on the first pass in a new wall-clock minute, which is
        // the first pass after any wake and never more than once a minute
        // while awake, so the panel repaints for the clock no more than
        // before and never shows a stale time.
        let minute = preferences::now().div_euclid(60);
        if clock_minute != Some(minute) && used_since_sleep {
            preferences.clock(&ui, preferences::now());
            clock_minute = Some(minute);
        }
        if status_checked.is_none_or(|last| last.elapsed() >= Duration::from_secs(15)) {
            device::storage(&ui,&root,shelf.borrow().total_bytes());
            timers::low_battery(&ui,&root);
            timers::refresh(&ui,&root);
            let battery = libra2_ui::sysfs::find_battery(std::path::Path::new(libra2_ui::sysfs::POWER_SUPPLY));
            ui.set_battery(battery.as_ref().and_then(|(_, b)| b.display_capacity()).unwrap_or(-1));
            // AND THE Estimated ROW ON Power and sleep, off the
            // same read. It was the literal "Not measured" until round 7,
            // written once by settings.rs, because this pack publishes
            // time_to_empty_now and sysfs asked only for the average; both
            // halves are fixed now, so the row is answered here the way the
            // Kobo answers it (src/lib.rs, publish_battery).
            ui.set_runtime(battery.as_ref()
                .map(|(_, b)| libra2_ui::sysfs::runtime_text(b))
                .unwrap_or_else(|| "no battery data".to_string()).into());
            ui.set_battery_status(battery.and_then(|(_, b)| b.status).unwrap_or_default().into());
            status_checked = Some(Instant::now());
            // AND THIS SESSION SAYS IT LIVED, once, on the first tick at or
            // after `settle`. The clock is the monotonic one the platform was
            // handed, so what is measured is time this session was awake and
            // running rather than wall time it existed; the value written is
            // the wall clock, because that is what the selector compares it
            // against. The mark therefore lands on a tick and not on the
            // second, up to about fifteen seconds late.
            if !session_live && platform_start.elapsed() >= settle {
                session_live = true;
                match boot_count::mark_session_live(&root) {
                    Ok(()) => println!(
                        "session live: up past {} s, so the selector has a session to judge the previous boot by",
                        settle.as_secs()
                    ),
                    Err(error) => eprintln!("could not mark the session live: {error}"),
                }
            }
            // AND THE BOOT CAPTURE IS REAPED WHERE IT ENDS. It bounds itself
            // at 120 seconds, so the only thing left to do is collect it
            // rather than leave a zombie under a session that runs for days.
            //
            // AN ERROR KEEPS THE HANDLE. Dropping it on an Err would drop the
            // one thing that can still reap the child, which is the zombie
            // this block exists to prevent; the next tick asks again. It is
            // said once, because a wait that cannot be taken will not start
            // working and a line every fifteen seconds for days is noise.
            if let Some(child) = touch_capture.as_mut() {
                match child.try_wait() {
                    Ok(Some(_)) => touch_capture = None,
                    Ok(None) => (),
                    Err(error) => {
                        if !capture_reap_said {
                            capture_reap_said = true;
                            eprintln!(
                                "remarkable-session: the boot capture could not be reaped \
                                 ({error}); the handle is kept and it will be asked again"
                            );
                        }
                    }
                }
            }
        }
        let events = input.poll();
        if !first_raw_said {
            if let Some((at, type_, code, value)) = input.first_raw() {
                first_raw_said = true;
                println!(
                    "remarkable-session: touch: the first raw record this session read was \
                     type {type_} code {code} value {value} at {at} ms"
                );
            }
        }
        for event in events {
            used_since_sleep = true;
            if !first_event_said {
                first_event_said = true;
                println!(
                    "remarkable-session: touch: the first event this session decoded was \
                     {event:?} at {} ms",
                    libra2_ui::input::monotonic_ms()
                );
            }
            // THE BOOT COUNTER CLEARS ON THE FIRST TOUCH THAT ARRIVES,
            // not on the first frame. A session can draw a correct Home
            // screen and still be unusable: this board's touch mirrors
            // and pen map are admitted guesses (the profile says so), so
            // a first InkHub boot can put a perfect page on the glass
            // whose taps land somewhere else. A count cleared by that
            // session protects nothing, and there is no key to hold on
            // this board. One event from the node is the proof that
            // input reaches the session at all.
            if !session_up && matches!(event,
                Event::TouchDown {..}|Event::TouchMove {..}|Event::TouchUp {..}) {
                session_up = true;
                match boot_count::mark_session_up(&root) {
                    Ok(()) if boot_count > 0 =>
                        println!("session up: a touch arrived, the boot counter was {boot_count} and is cleared"),
                    Ok(()) => {}
                    Err(error) => eprintln!("could not clear the boot counter: {error}"),
                }
            }
            if packages.borrow().installing() {continue;}
            sleep_art.input();
            if shelf.borrow().touch_blocked() && matches!(event,
                Event::TouchDown {..}|Event::TouchMove {..}|Event::TouchUp {..}) {
                pointer_active=false;
                continue;
            }
            let position = |x: i32, y: i32| {
                let (lx, ly) = touch::logical(x, y, (xmin, xmax, ymin, ymax), (width, height), mirrors);
                // And through Home's own rotation, so the finger follows
                // the pixels when Home is turned.
                let (lx, ly) = if fb.rotation == libra2_ui::fb::Rotation::None { (lx, ly) } else {
                    let (a, b) = fb.touch_to_logical(lx.max(0.0) as usize, ly.max(0.0) as usize);
                    (a as f32, b as f32)
                };
                slint::LogicalPosition::new(lx / scale, ly / scale)
            };
            match event {
                Event::Power => sleeping.set(true),
                Event::Home if ui.get_screen()=="lock" => {},
                Event::Home => {
                    setup::cancel(&ui);
                    ui.set_apps_menu("".into());ui.set_apps_details("".into());
                    shelf.borrow_mut().close_overlays(&ui);
                    ui.set_open_card("".into());
                    ui.set_wifi_password("".into());
                    ui.set_wifi_mask("".into());
                    ui.set_screen("home".into());
                },
                Event::TouchDown { x, y } => {
                    pointer_active = true;
                    let point=position(x,y);
                    swipe_start=if press::on_paging_bar(point.x as i32,press::RAIL_CX_PX) {None} else {Some(((point.x as i32,point.y as i32),ui.get_screen()))};
                    println!("touch down: {x},{y} -> {:?}", position(x,y));
                    if !first_press_said {
                        first_press_said = true;
                        println!(
                            "remarkable-session: touch: the first press this session dispatched \
                             was at {},{} on screen {} at {} ms",
                            point.x, point.y, ui.get_screen(), libra2_ui::input::monotonic_ms()
                        );
                    }
                    ui.window().dispatch_event(WindowEvent::PointerPressed { position: position(x,y), button: PointerEventButton::Left });
                }
                Event::TouchMove { x, y } => ui.window().dispatch_event(WindowEvent::PointerMoved { position: position(x,y) }),
                Event::TouchUp { x, y } => {
                    pointer_active = false;
                    let point=position(x,y);
                    let from=swipe_start.take().filter(|(_,screen)|*screen==ui.get_screen()).map(|(point,_)|point);
                    let to=(point.x as i32,point.y as i32);
                    let row=from.filter(|_|recents::takes_the_swipe(&ui)).and_then(|start|press::row_swipe(start,to));
                    let settings_page=matches!(ui.get_screen().as_str(),"power"|"device") && ui.get_open_card().is_empty() && !ui.get_keyboard_showing();
                    let collection_page=ui.get_screen()=="library" && !ui.get_library_add_to().is_empty() && ui.get_library_add_pages()>1 && ui.get_open_card().is_empty() && !ui.get_keyboard_showing();
                    let page=from.filter(|_|library::pages_by_swipe(&ui)||settings_page||collection_page).and_then(|start|press::page_swipe(start,to));
                    if let Some(by)=row.or(page) {
                        let away=slint::LogicalPosition::new(-1000.,-1000.);
                        ui.window().dispatch_event(WindowEvent::PointerMoved {position:away});
                        ui.window().dispatch_event(WindowEvent::PointerReleased {position:away,button:PointerEventButton::Left});
                        ui.window().dispatch_event(WindowEvent::PointerExited);
                        if row.is_some() {ui.invoke_carousel_stepped(by);}
                        else if collection_page {shelf.borrow_mut().collection_page_by(&ui,by);}
                        else if settings_page {settings::page_by(&ui,by);}
                        else {library::page_by_swipe(&ui,by);}
                    } else {
                        ui.window().dispatch_event(WindowEvent::PointerReleased { position: point, button: PointerEventButton::Left });
                    }
                },
                // A board with no page keys ignores them even if a
                // keyboard on the cable offers some: the reader hides
                // its bottom keys on the same profile fact.
                Event::PageDown { .. } | Event::PageUp { .. } if !has_page_keys => {},
                Event::PageDown { .. } if ui.get_screen() == "library" && shelf.borrow().can_page(&ui) => shelf.borrow_mut().page_by(&ui, 1),
                Event::PageUp { .. } if ui.get_screen() == "library" && shelf.borrow().can_page(&ui) => shelf.borrow_mut().page_by(&ui, -1),
                Event::PageDown { .. } if ui.get_screen() == "apps" => applications.borrow_mut().page_by(&ui,1),
                Event::PageUp { .. } if ui.get_screen() == "apps" => applications.borrow_mut().page_by(&ui,-1),
                Event::PageDown { .. } if ui.get_screen()=="get-books" => catalogues.borrow_mut().page_by(&ui,1),
                Event::PageUp { .. } if ui.get_screen()=="get-books" => catalogues.borrow_mut().page_by(&ui,-1),
                Event::PageDown { .. } => settings::page_by(&ui,1),
                Event::PageUp { .. } => settings::page_by(&ui,-1),
                _ => (),
            }
        }
        if preferences.changed.replace(false) {
            shelf.borrow_mut().view(&ui,&preferences.home.borrow().library_view);
            shelf.borrow().publish_stats(&ui, &preferences.home.borrow(), preferences.offset(preferences::now()));
            preferences.clock(&ui, preferences::now());
            previous_screen.clear();
        }
        if external_action.is_some() || powering_off.get() || restarting.get() || sleeping.get() || requested.get()>=0 || app_requested.get()>=0 {catalogues.borrow().cancel();packages.borrow().cancel();}
        // THE RESTART, in the power off's own shape and with its own gate: a
        // transfer or an install in flight finishes first, the face goes on
        // the glass, the panel is parked, and the kernel is asked to reboot.
        if !packages.borrow().working() && !catalogues.borrow().working() && !sharing.borrow().working() && !usb_share.borrow().working() && !sync.borrow().working() && !preferences.clock_working() && !weather.borrow().working() && restarting.replace(false) {
            covers.pause();sleep_art.input();cloud::pause(&cloud);
            // A RESTART INTO reMARKABLE writes its one-start request first,
            // and a request that could not be written is no restart at all:
            // the reader asked for stock, and an ordinary restart would bring
            // InkHub back as though nothing had been pressed.
            let into_stock = restarting_into_stock.replace(false);
            let asked = if into_stock { device::next_boot_stock(&root) } else { Ok(()) };
            match asked.and_then(|()| sleep::restart(&fb,&root)) {
                Ok(())=>{power_requests.finish(true);return Ok(())},
                Err(error)=>{
                    if into_stock { device::clear_next_boot(&root); }
                    power_requests.finish(false);settings::restart_failed(&ui,&error);previous_screen.clear();ui.window().request_redraw();
                }
            }
        }
        if !packages.borrow().working() && !catalogues.borrow().working() && !sharing.borrow().working() && !usb_share.borrow().working() && !sync.borrow().working() && !preferences.clock_working() && !weather.borrow().working() && (powering_off.replace(false) || external_action==Some(power_requests::Action::Off)) {
            covers.pause();sleep_art.input();cloud::pause(&cloud);
            match sleep::power_off(&fb,&root) {
                Ok(())=>{power_requests.finish(true);return Ok(())},
                Err(error)=>{power_requests.finish(false);settings::power_failed(&ui,&error);previous_screen.clear();ui.window().request_redraw();}
            }
        }
        if !packages.borrow().working() && !catalogues.borrow().working() && !sharing.borrow().working() && !usb_share.borrow().working() && !sync.borrow().working() && !preferences.clock_working() && !weather.borrow().working() && (sleeping.replace(false) || external_action==Some(power_requests::Action::Sleep)) {
            covers.pause();
            sleep_art.input();
            // A TRANSFER DOES NOT CROSS A SLEEP. rclone is a child of
            // this session and the radio goes with the suspend, so the
            // job is stopped here and the books that arrived are kept;
            // the Kobo's sleep path stops it for the same reason.
            cloud::pause(&cloud);
            ui.set_open_card("".into());
            pointer_active=false;
            ui.window().dispatch_event(WindowEvent::PointerExited);
            drop(input);
            let slept=sleep::suspend(&fb,&root,power_requests.wake_seconds(),power_requests.scheduled());
            // A WAKE RE-STAMPS THE ADAPTER'S HOLD, and the server hears
            // of a hold from exactly two places: a granted client Update
            // and this call. `Display::resume` raises the clock whether
            // or not a drive wants it, so without this the hold-over has
            // a stamp the poll bound knows nothing about.
            if let Some(server)=display.as_mut() { server.note_governor_hold(); }
            power_requests.finish(slept.is_ok());
            input=open_input("after a suspend")?;
            if slept.as_ref().is_ok_and(|hold|*hold) && power_requests.wait_for_off(&mut input) {continue;}
            if let Err(error)=slept {eprintln!("suspend failed: {error}");}
            drop(input);
            pin::gate(&pin,&ui,&window,&fb,&mut pixels,&root,&mut power_requests)?;
            input=open_input("after the PIN gate on a resume")?;
            // Opening fresh input after resume discards wake releases and
            // gestures accumulated while the application was suspended.
            previous_screen.clear();
            status_checked=None;
            ui.window().request_redraw();
        }
        let requested_book = if packages.borrow().working() || catalogues.borrow().working() || sharing.borrow().working() || usb_share.borrow().working() || sync.borrow().working() { -1 } else { requested.replace(-1) };
        let book = shelf.borrow().path(requested_book);
        if book.is_some() && no_display_owner {
            // NOTHING WAS HANDED OVER, SO NOTHING MOVES. The reader is
            // looking at the screen they tapped from and the band under it is
            // where this session says why a tap did nothing; sending them Home
            // would put the sentence on a screen nobody was looking at, which
            // is the Kobo's own round 22 argument about its refusals.
            //
            // ON THE BAND THAT SCREEN DRAWS, which is My Library's own on My
            // Library and Home's everywhere there is none: `session::
            // say_notice` is the whole of that rule and it is the same one
            // every other sentence below is said through.
            session::say_notice(&ui,&ui.get_screen().to_string(),"The display owner did not start, so books cannot open in this session.");
            previous_screen.clear();
            ui.window().request_redraw();
        } else if let Some(book) = book {
            // WHERE THIS ENDS, DECIDED AT THE LAUNCH. The screen is read here,
            // where the request is acted on, which is the idiom the built-in
            // Terminal has always used on this board (remarkable/terminal.rs).
            // `handover::origin` turns it into the two variables the child is
            // told and the screen this session comes back to, all three from
            // the one rule the Kobo reads.
            let from = ui.get_screen().to_string();
            let (_, _, back) = libra2_launcher::handover::origin(&from);
            setup::cancel(&ui);
            covers.pause();
            sleep_art.input();
            // Only the reader consumes input or draws while it owns the page.
            pointer_active=false;
            ui.window().dispatch_event(WindowEvent::PointerExited);
            drop(input);
            let title=shelf.borrow().title(requested_book).unwrap_or("book").to_owned();
            opening(&ui,&window,&fb,&mut pixels,width,&title,&book)?;
            let status = session::reader(&root,&book,&from,&fb,&mut power_requests,&mut |power| pin::gate(&pin,&ui,&window,&fb,&mut pixels,&root,power),display.as_mut(),profile.display.backend);
            if power_requests.poll()==Some(power_requests::Action::Off) {input=open_input("a power-off asked for while the reader was in front")?;continue;}
            eprintln!("reader closed: {status:?}");
            input = open_input("after the reader exited")?;
            preferences.reload(&ui);
            // AND BACK TO THE SCREEN THE BOOK WAS OPENED FROM. A book tapped
            // in My Library comes back to My Library, which is what the Kobo
            // does and what the reader's own "Back to My Books" promises.
            ui.set_screen(back.clone().into());
            // AND THE SENTENCE AFTER THE SCREEN, on the band that screen
            // draws. This is the one most likely to be read: a book tapped in
            // My Library that will not open used to set `launch-notice`, which
            // My Library does not draw at all, so the tap did nothing and said
            // nothing.
            session::say_notice(&ui,&back,
                if status.as_ref().is_ok_and(|s|s.success()) {""} else {"Could not open this book."});
            shelf.borrow_mut().focus(&book);
            shelf.borrow_mut().refresh(&ui);
            previous_screen.clear();
            ui.window().request_redraw();
        }
        let app=applications.borrow().binary(if packages.borrow().working() || catalogues.borrow().working() || sharing.borrow().working() || usb_share.borrow().working() || sync.borrow().working() { -1 } else { app_requested.replace(-1) });
        // THE BUILT-IN PAGE IS ABOVE THE REFUSAL AND ABOVE THE FORK, for the
        // Kobo launcher's own two reasons. It forks nothing into the panel,
        // so a session with no display owner bound does not refuse it; and
        // none of the launch machinery below applies to it, because nothing
        // else ever owns the screen while it is up. What it shares with a
        // launch is the route in - a row of My Apps, or the search - and that
        // is the whole reason it is in the catalogue rather than bolted onto
        // the navigation bar.
        if app.as_deref()==Some(terminal::BUILTIN) {
            term_page.borrow_mut().origin=ui.get_screen().to_string();
            ui.set_apps_menu("".into());ui.set_apps_details("".into());
            ui.set_open_card("".into());
            ui.set_launch_notice("".into());
            // The press is answered by the page arriving, so the inverted
            // plate must not be left waiting behind it.
            ui.set_apps_pressed_row(-1);
            ui.set_screen(terminal::SCREEN.into());
            println!("remarkable-session: opened the Terminal (built in)");
        } else if app.is_some() && no_display_owner {
            // The book branch's reason, and the same answer: nothing was
            // handed over, so the reader stays where the band is.
            session::say_notice(&ui,&ui.get_screen().to_string(),"The display owner did not start, so apps cannot open in this session.");
            previous_screen.clear();
            ui.window().request_redraw();
        } else if let Some(binary)=app {
            // The book branch's rule, at the app's own launch.
            let from = ui.get_screen().to_string();
            let (_, _, back) = libra2_launcher::handover::origin(&from);
            // Both bands, because the screen the launch leaves from may be the
            // one that draws the other one.
            session::say_notice(&ui,&from,"");
            setup::cancel(&ui);
            covers.pause();
            sleep_art.input();
            pointer_active=false;
            ui.window().dispatch_event(WindowEvent::PointerExited);
            drop(input);
            let status=session::app(&root,&binary,&from,&fb,&mut power_requests,&mut |power| pin::gate(&pin,&ui,&window,&fb,&mut pixels,&root,power),display.as_mut(),profile.display.backend);
            if power_requests.poll()==Some(power_requests::Action::Off) {input=open_input("a power-off asked for while an app was in front")?;continue;}
            eprintln!("app closed: {status:?}");
            let asked=libra2_ui::relocation::recover(&root.join("data")).and_then(|_|session::take_file_request(&root));
            input=open_input("after an app exited")?;
            preferences.reload(&ui);
            shelf.borrow_mut().refresh(&ui);
            // THE SCREEN FIRST AND THE FILE REQUEST SECOND, which is the
            // Kobo's own order and its reason: a file an app asked for is
            // opened from the screen this session has just come back to, so
            // the book that follows inherits the origin rather than starting
            // a chain at Home. Every way out of the child reaches this line -
            // a clean exit, a cancelled child, a Fault - because the branch
            // above returns into it; the power-off route left before it, and
            // that is still its own answer.
            ui.set_screen(back.clone().into());
            // AND THE SENTENCE AFTER THE SCREEN, for the book branch's reason:
            // the band belongs to the screen that is showing, and `say_notice`
            // answers which screen that turned out to be so the file request
            // below says its own sentence on the same one.
            let seen = session::say_notice(&ui,&back,session::app_notice(&status));
            if status.as_ref().is_ok_and(|s|s.may_open_file()) {
                match asked {
                    Ok(Some(path))=> {
                        if let Some(index)=shelf.borrow().index_of(&path) {requested.set(index);}
                        else {session::say_notice(&ui,&seen,"This book is not available in My Library.");}
                    },
                    Err(error)=>{eprintln!("app file request failed: {error}");session::say_notice(&ui,&seen,"That file is no longer available to open.");},
                    Ok(None)=>(),
                }
            }
            previous_screen.clear(); status_checked=None;
            ui.window().request_redraw();
            if requested.get()>=0 {continue;}
        }
        if ui.get_screen()!="library" { shelf.borrow_mut().close_overlays(&ui); }
        // Handle file changes only after pending taps have resolved against
        // the rows the user saw. Reordering earlier can open the wrong book.
        if !pointer_active {
            let mut refresh=false;
            if let Some(watch)=&mut book_watch {
                match watch.poll(Instant::now()) {
                    Ok(changed)=>refresh=changed,
                    Err(error)=>{
                        eprintln!("library watch stopped: {error}");
                        book_watch=None; watch_retry=Instant::now(); refresh=true;
                    }
                }
            } else if watch_retry.elapsed()>=Duration::from_secs(15) {
                book_watch=bookwatch::BookWatch::open(&root.join("books")).ok();
                watch_retry=Instant::now(); refresh=book_watch.is_some();
            }
            if refresh {
                shelf.borrow_mut().refresh(&ui);
                if matches!(ui.get_screen().as_str(),"home"|"library") {
                    previous_screen.clear(); ui.window().request_redraw();
                }
            }
        }
        if cover_revision!=Some(shelf.borrow().revision) {
            covers.want(&shelf.borrow().artwork_sources().into_iter().filter(|p|booktree::native(p)).collect::<Vec<_>>());
            cover_revision=Some(shelf.borrow().revision);
        }
        if !pointer_active && covers.step() {
            shelf.borrow_mut().publish(&ui);
            if matches!(ui.get_screen().as_str(),"home"|"library") {
                previous_screen.clear(); ui.window().request_redraw();
            }
        }
        sleep_art.tick(&root.join("sleep"),!pointer_active && preferences.home.borrow().sleep_my_images);
        // --- the Terminal page, in one place ------------------------------
        //
        // Driven by the SCREEN rather than by the callbacks that change it,
        // which is the Kobo launcher's own rule and its reason: every route
        // off this page - the back chevron, a book opened from the search, a
        // power button - takes the shell down exactly once and none of them
        // has to remember to.
        {
            let on_page = ui.get_screen()==terminal::SCREEN;
            let mut t=term_page.borrow_mut();
            if on_page && !t.running() && !ui.get_terminal_exited() { t.start(&ui); }
            else if !on_page && (t.running() || ui.get_terminal_exited()) { t.stop(&ui); }
            if on_page && restart_terminal.replace(false) { t.start(&ui); }
            if on_page { t.poll(&ui); }
        }
        // Resolve the action label after callbacks, before the first frame.
        keys.poll(&ui);
        let screen = ui.get_screen().to_string();
        if drawn_shelf_revision!=shelf.borrow().revision {
            if matches!(screen.as_str(),"home"|"library") { previous_screen.clear(); }
            drawn_shelf_revision=shelf.borrow().revision;
        }
        // THE MARKER'S CHARGE, five seconds after it snaps on (pen_notice.rs).
        {
            let (shown, bound) = pen_notice.poll(Instant::now());
            pen_bound = bound;
            if ui.get_pen_notice() != shown.is_some() { ui.set_pen_notice(shown.is_some()); }
            if let Some(reading) = shown {
                ui.set_pen_level(reading.level);
                ui.set_pen_charging(reading.charging);
            }
        }
        // HOME FOLLOWS THE TWO PORTRAITS (23 September 2026), on a board
        // with the sensor and Auto rotate on, as the Kobo's launcher does.
        // Only this session's own frames wear the rotation; a book or an
        // app turns itself through its own client of the display owner.
        if let Some(rotation)=home_turn.wanted(ui.get_auto_rotate()) {
            if rotation!=fb.rotation {
                println!("remarkable-session: orientation: Home turns from {:?} to {:?}",fb.rotation,rotation);
                fb.rotation=rotation;
                previous_screen.clear();
                ui.window().request_redraw();
            }
        }
        let changed = screen != previous_screen;
        // A STOP OR A FAULT ASKED FOR WHILE A CHILD WAS IN FRONT IS
        // ANSWERED BEFORE HOME REPAINTS, not one pass later. The reader
        // and app branches above return into this same pass, so a
        // `systemctl stop` with a book open used to cost a whole-panel
        // GC16 Home repaint and its wait_for_update, inside the five
        // second TimeoutStopSec, after the stop had already been heard;
        // and a child-loop fault painted one frame into a parked panel
        // before leaving. The two checks at the top of the loop do the
        // quiescing and the leaving, so this only has to get back there.
        if stop::requested() || libra2_ui::fb::panel_fault_seen() { continue; }
        if screen==terminal::SCREEN {
            draw_terminal(&window,&fb,&mut pixels,width,changed,&mut term_page.borrow_mut(),
                ui.global::<libra2_launcher::Appearance>().get_dark(), &ui, scale)?;
        } else if (if ui.get_keyboard_showing() {
            draw_keyboard(&window,&fb,&mut pixels,width,changed,&ui,scale)?
        } else { draw(&window,&fb,&mut pixels,width,changed)? }) && !first_frame_said {
            // AFTER THE WAIT, which is the whole point of stamping it here:
            // `draw` fences on `wait_for_update`, so this millisecond is the
            // one the panel finished the frame at rather than the one the
            // session asked for it at. On this board that is one to three
            // seconds of difference and it is the window the bench's first
            // taps fall in.
            first_frame_said = true;
            println!(
                "remarkable-session: the first frame was on the glass at {} ms ({screen})",
                libra2_ui::input::monotonic_ms()
            );
        }
        packages::ready(&root)?;
        if changed { println!("screen: {screen}"); previous_screen = screen; }
        let wait=libra2_launcher::idle::wait_ms(
            pointer_active || packages.borrow().working() || preferences.clock_working() || radio.borrow().working() || sharing.borrow().working() || usb_share.borrow().working() || sync.borrow().working() || weather.borrow().working() || covers.working() || book_watch.as_ref().is_some_and(|w|w.pending()),
            ui.window().has_active_animations(),
            slint::platform::duration_until_next_timer_update(),
        );
        // MARKED FOR THE PAPER PURE'S AUTOSLEEP (inkhub_platform_linux::
        // wakelock): a power request and a display client's frame keep the
        // tablet awake to carry them out; the book watch and the terminal's
        // output hold nothing. Everywhere else the marks change nothing.
        use inkhub_platform_linux::wakelock::Mark;
        let mut extra=book_watch.as_ref().map(|w|(w.fd(),Mark::Idle)).into_iter().collect::<Vec<_>>();
        extra.push((power_requests.fd(),Mark::Work));
        // A turn wakes the loop and keeps the tablet up to repaint Home.
        extra.extend(home_turn.fd().map(|fd|(fd,Mark::Work)));
        // The pen snapping on is somebody's hand: an input, which wakes.
        extra.extend(pen_notice.fd().map(|fd|(fd,Mark::Input)));
        // AND THE SHELL'S OWN. The terminal has no reader thread and no
        // channel - this session is unsafe-single-threaded Slint, exactly as
        // the Kobo launcher is - so the PTY master joins the poll array and a
        // line of output wakes the loop the way a finger does.
        extra.extend(term_page.borrow().fd().map(|fd|(fd,Mark::Idle)));
        // AND THE DISPLAY OWNER'S OWN DESCRIPTORS, rebuilt every pass as
        // clients connect and close. Only the bound was folded in
        // before, so a `--shot` at Home was accepted on the next quiet
        // expiry rather than on the connect, and Home's responsiveness
        // to the socket rested on an unrelated cap in idle.rs.
        if let Some(server)=display.as_ref() { extra.extend(server.fds().into_iter().map(|fd|(fd,Mark::Work))); }
        // A screenshot request, a stray client, an outstanding slice or
        // a governor hold-over during Home has to bound the poll rather
        // than wait for the next timer, and the pump above is what the
        // bound is for. -1 is read as infinite on the server's side.
        let wait = match display.as_ref() {
            Some(server) => session::poll_bound(wait, server.wait_ms()),
            None => wait,
        };
        // The pen notice's own deadline: waiting for the charger, or the end
        // of its five seconds on the glass.
        let wait = match pen_bound {
            Some(left) => { let ms = (left.as_millis().min(i32::MAX as u128) as i32).max(1); if wait < 0 { ms } else { wait.min(ms) } }
            None => wait,
        };
        input.wait_marked(&extra, wait);
    }
    // Only a stop reaches here. The Framebuffer, the software TCON and
    // the governor guard all drop on the way out of this function.
    Ok(())
}

// --------------------------------------------------------------------- tests
//
// THE FILE'S FIRST TESTS MODULE. Every other test of this example lives
// in a `remarkable/*.rs` module, because until this round nothing in the
// root file was separable from a panel and an input node. `draw` is, and
// the frame it sends is the bound on what a stray child can leave behind
// in a shared surface, so it is worth one.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tab_bar_takes_a_press_dispatched_before_the_first_frame_was_rendered() {
        // ROUND 6, AND IT IS A NEGATIVE RESULT WRITTEN DOWN. The bench said
        // "initial 2 short taps on My Apps after your install did not
        // register. The third did", and one of the things that could have
        // been was Slint: this session polls input at the TOP of a pass and
        // draws at the foot of it, so the very first press of a boot is
        // dispatched into a window that has been shown and never rendered.
        // If hit testing needed a render to have happened, every boot would
        // eat its first tap and this would be the whole story.
        //
        // It does not. The press below reaches the My Apps tab with nothing
        // ever drawn, and the screen changes. So the fault is elsewhere, and
        // this test is here to keep that answer true rather than to prove a
        // fix: a Slint that started needing a frame first would break it.
        //
        // THE COORDINATES ARE LOGICAL, in the shared UI's own 1264 by 1680,
        // which is exactly what the session dispatches: it divides the
        // panel's pixels by the scale before handing them over.
        let (width, height) = (1404usize, 1872usize);
        let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
        if slint::platform::set_platform(Box::new(Host {
            window: window.clone(),
            start: Instant::now(),
        }))
        .is_err()
        {
            // THIS IS A FAILURE AND NOT A SKIP. It used to return here with a
            // line on stderr, which meant a green run was not by itself proof
            // that the negative result still held: nothing failed if the test
            // quietly did nothing. The platform is a one-shot per THREAD, and
            // libtest gives every test its own thread unless it is run with
            // `--test-threads=1`, which no gate in this tree does. So if this
            // is reached, say what to do about it rather than pass.
            panic!(
                "the Slint platform was already set on this thread, so this test proved \
                 nothing. It needs a thread of its own: run the gate without \
                 --test-threads=1, or run this test by name."
            );
        }
        let ui = MainWindow::new().expect("the launcher UI");
        let scale = width as f32 / 1264.0;
        ui.window().dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
        window.set_size(slint::PhysicalSize::new(width as u32, height as u32));
        ui.set_screen("home".into());
        ui.show().expect("the scene is shown");
        window.set_size(slint::PhysicalSize::new(width as u32, height as u32));

        // NOTHING IS RENDERED. No draw, no draw_if_needed, no framebuffer at
        // all: this is the state the loop's first poll runs in.
        let at = slint::LogicalPosition::new(790.0, 1616.0);
        ui.window().dispatch_event(WindowEvent::PointerPressed {
            position: at,
            button: PointerEventButton::Left,
        });
        ui.window().dispatch_event(WindowEvent::PointerReleased {
            position: at,
            button: PointerEventButton::Left,
        });
        assert_eq!(
            ui.get_screen().to_string(),
            "apps",
            "the My Apps tab took a press with no frame ever rendered"
        );
    }

    #[test]
    fn the_first_frame_after_a_claim_is_released_is_a_whole_panel_full() {
        // The Home repaint after a reader or an app exits: GC16 full
        // over the whole panel, which is what overwrites whatever the
        // child left in the shared surface before any of it is driven.
        let (width, height) = (1404usize, 1872usize);
        let mut mem = vec![0u8; width * height * 2];
        // SAFETY: `mem` outlives the Framebuffer, which is over_slice's
        // whole contract.
        let fb = unsafe {
            Framebuffer::over_slice(width, height, 16, libra2_ui::fb::Rotation::None, &mut mem)
        };
        let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
        window.set_size(slint::PhysicalSize::new(width as u32, height as u32));
        window.request_redraw();
        let mut pixels = vec![Rgb565Pixel(0xffff); width * height];
        draw(&window, &fb, &mut pixels, width, true).expect("the repaint went out");
        let sent = fb.sent();
        assert_eq!(sent.len(), 1, "one update, and one only: {sent:?}");
        assert_eq!(sent[0].region, (0, 0, width, height),
            "the whole panel, which is the bound on a stray child's last write");
        assert_eq!(sent[0].waveform, mxcfb::WAVEFORM_MODE_GC16);
        assert_eq!(sent[0].mode, mxcfb::UPDATE_MODE_FULL);
    }

    #[test]
    fn the_first_frame_is_the_splash_and_the_second_is_home() {
        // THE BOOT ORDER, on the recording stand-in. Nothing is on this
        // board's glass until the session's TCON is up, so the session's
        // first drive is the splash and Home is its second. Both are GC16
        // full over the whole panel: the first because nobody knows what the
        // cells are holding, the second because it is a whole new screen.
        let (width, height) = (1404usize, 1872usize);
        let dir = std::env::temp_dir()
            .join(format!("inkhub-splash-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let asset = dir.join("splash.pgm");
        // A mark a test can find, and it is a MID GREY rather than ink: an
        // empty Slint window renders black, so a black mark would still be
        // black after Home had covered it and the check below would prove
        // nothing.
        const MARK: u8 = 0x80;
        let mut grey = libra2_ui::face::Grey::paper(width, height);
        let (mx, my) = (width / 2, height / 2);
        for y in my..my + 8 {
            for x in mx..mx + 8 {
                grey.px[y * width + x] = MARK;
            }
        }
        std::fs::write(&asset, grey.pgm()).expect("the splash is written");

        let mut mem = vec![0u8; width * height * 2];
        // SAFETY: `mem` outlives the Framebuffer, which is over_slice's whole
        // contract.
        let fb = unsafe {
            Framebuffer::over_slice(width, height, 16, libra2_ui::fb::Rotation::None, &mut mem)
        };
        let mut pixels = vec![Rgb565Pixel(0x0000); width * height];

        assert!(splash(&fb, &mut pixels, width, height, &asset), "the splash went out");
        let mark = Rgb565Pixel(libra2_ui::grey::TABLE[MARK as usize]);
        let paper = Rgb565Pixel(libra2_ui::grey::TABLE[255]);
        assert_eq!(pixels[my * width + mx], mark, "the mark is in the surface");
        assert_eq!(pixels[0], paper, "and the paper round it");
        let sent = fb.sent();
        assert_eq!(sent.len(), 1, "one drive, and it is the first: {sent:?}");
        assert_eq!(sent[0].region, (0, 0, width, height), "the whole panel");
        assert_eq!(sent[0].waveform, mxcfb::WAVEFORM_MODE_GC16);
        assert_eq!(sent[0].mode, mxcfb::UPDATE_MODE_FULL);

        // And then the UI is built and Home replaces it, through the one
        // function every session frame goes through. What this stand-in
        // records is the DRIVES, not the scene: the window here carries no
        // component, so the renderer writes nothing into the surface and the
        // splash is still in it afterwards. What is being proved is the
        // order - the splash first and Home second, two whole-panel GC16
        // fulls and no third drive between them.
        let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
        window.set_size(slint::PhysicalSize::new(width as u32, height as u32));
        window.request_redraw();
        draw(&window, &fb, &mut pixels, width, true).expect("Home went out");
        let sent = fb.sent();
        assert_eq!(sent.len(), 2, "two drives in the whole of a boot: {sent:?}");
        assert_eq!(sent[1].region, (0, 0, width, height));
        assert_eq!(sent[1].waveform, mxcfb::WAVEFORM_MODE_GC16);
        assert_eq!(sent[1].mode, mxcfb::UPDATE_MODE_FULL);

        let _ = std::fs::remove_file(&asset);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn a_missing_or_wrong_splash_is_one_line_and_not_a_refusal() {
        // A splash is the least important thing this device does. A session
        // that would not start because a picture was absent would be a tablet
        // that would not boot over a picture.
        let (width, height) = (1404usize, 1872usize);
        let mut mem = vec![0u8; width * height * 2];
        // SAFETY: as above.
        let fb = unsafe {
            Framebuffer::over_slice(width, height, 16, libra2_ui::fb::Rotation::None, &mut mem)
        };
        let mut pixels = vec![Rgb565Pixel(0xffff); width * height];
        let dir = std::env::temp_dir()
            .join(format!("inkhub-splash-absent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let missing = dir.join("splash.pgm");
        let _ = std::fs::remove_file(&missing);
        assert!(!splash(&fb, &mut pixels, width, height, &missing));
        assert!(fb.sent().is_empty(), "nothing was driven");

        // A picture of the wrong panel is refused for the same reason the
        // sleeping face refuses one: it would be drawn in the wrong place.
        let wrong = dir.join("wrong.pgm");
        std::fs::write(&wrong, libra2_ui::face::Grey::paper(1264, 1680).pgm())
            .expect("the wrong splash is written");
        assert!(!splash(&fb, &mut pixels, width, height, &wrong));
        assert!(fb.sent().is_empty(), "and still nothing was driven");

        // And so is a file that is not a greymap at all.
        let rubbish = dir.join("rubbish.pgm");
        std::fs::write(&rubbish, b"not a picture").expect("written");
        assert!(!splash(&fb, &mut pixels, width, height, &rubbish));
        assert!(fb.sent().is_empty());

        let _ = std::fs::remove_file(&wrong);
        let _ = std::fs::remove_file(&rubbish);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn the_shot_client_opens_no_panel() {
        // The argv path is taken before anything else in `main`, so with
        // no session up it fails to connect and says so. What is
        // asserted is that the failure is a CONNECT failure and that
        // nothing was opened on the way to it.
        // The flag is process-wide and sticky and this binary's tests
        // share one process, so the lock is taken here as it is
        // everywhere else that reads it.
        let _fault = libra2_ui::fb::panel_fault_lock();
        libra2_ui::fb::clear_panel_fault_for_test();
        let nowhere = std::env::temp_dir()
            .join(format!("inkhub-no-session-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&nowhere);
        let error = shot(&nowhere).expect_err("there is no session to ask");
        let io_error = error.downcast_ref::<std::io::Error>().expect("an io error");
        assert!(matches!(io_error.kind(),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused),
            "a connect failure and nothing else: {io_error:?}");
        assert!(!libra2_ui::fb::panel_fault_seen(), "and no panel was touched");
        assert!(!nowhere.exists(), "and nothing was created");
    }

    #[test]
    fn both_launches_put_the_screen_back_where_they_came_from() {
        // THE BENCH SYMPTOM ITSELF, PINNED: "exiting an app opened from My
        // Apps goes to Home always instead of My Apps where it was opened
        // from". The two variables a child is handed have three tests between
        // them, and the SCREEN had none: it is two lines inside `run`, which
        // needs a panel and an input node and which no test calls, so either
        // of them could go back to a literal and every gate would stay green.
        //
        // So the two blocks are read out of this file's own source. It is a
        // weak check and it is the one available; what it catches is exactly
        // the revert, which is what round 6 was for.
        let source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("examples/remarkable-session.rs"),
        )
        .expect("this file's own source");
        let block = |from: &str, to: &str| -> String {
            let rest = source.split_once(from).unwrap_or_else(|| panic!("no {from:?}")).1;
            rest.split_once(to).unwrap_or_else(|| panic!("no {to:?} after {from:?}")).0.to_string()
        };
        for (what, from, to) in [
            ("the reader", "let status = session::reader(", "shelf.borrow_mut().focus(&book);"),
            ("an app", "let status=session::app(", "previous_screen.clear(); status_checked=None;"),
        ] {
            let body = block(from, to);
            assert!(
                body.contains("ui.set_screen(back.clone().into());"),
                "{what} must come back to the screen it was launched from"
            );
            assert!(
                !body.contains("set_screen(\"home\""),
                "{what} must not send a reader Home by name again"
            );
            // And the sentence that explains a launch goes through the router,
            // never onto a property the destination may not draw.
            assert!(
                !body.contains("ui.set_launch_notice("),
                "{what} must say its sentence through session::say_notice"
            );
        }
    }

    #[test]
    fn the_home_polls_bound_folds_in_the_display_owners_own() {
        // -1 is "as long as you like" and loses to every other value.
        assert_eq!(session::poll_bound(2_000, -1), 2_000);
        assert_eq!(session::poll_bound(2_000, 20), 20);
        assert_eq!(session::poll_bound(16, 400), 16);
        assert_eq!(session::poll_bound(-1, -1), -1);
    }
}

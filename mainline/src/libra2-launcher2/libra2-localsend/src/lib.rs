mod identity;
pub mod network;
mod power;
mod platform;
mod storage;
use libra2_ui::{fb, input, orient, refresh, twotone};
use slint::{
    platform::{
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel},
        Platform, PointerEventButton, WindowAdapter, WindowEvent,
    },
    ComponentHandle,
};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
slint::include_modules!();
static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}
struct Display {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}
impl Platform for Display {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> Duration {
        self.start.elapsed()
    }
    fn cursor_flash_cycle(&self) -> Duration {
        Duration::ZERO
    }
}
struct App {
    worker: Option<network::Worker>,
    snapshot: network::Snapshot,
    root: PathBuf,
    folder: PathBuf,
    files: Vec<(PathBuf, bool)>,
    selected: Option<PathBuf>,
    page: i32,
    offset: usize,
    rows: usize,
}
impl App {
    fn new() -> Self {
        let root = platform::Paths::current().books;
        Self {
            worker: None,
            snapshot: Default::default(),
            folder: root.clone(),
            root,
            files: vec![],
            selected: None,
            page: 0,
            offset: 0,
            rows: 8,
        }
    }
    fn start(&mut self) {
        if let Some(mut w) = self.worker.take() {
            w.close();
        }
        let result = platform::Paths::current().config();
        match result {
            Ok(config) => {
                self.worker = Some(network::Worker::start(config));
                self.snapshot = self.worker.as_ref().unwrap().snapshot();
            }
            Err(e) => {
                self.snapshot = network::Snapshot {
                    message: "Connect to Wi-Fi".into(),
                    detail: format!("{e:#}"),
                    ..Default::default()
                };
            }
        }
    }
    fn list(&mut self) {
        self.files = std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                if e.file_name().to_string_lossy().starts_with('.') {
                    return None;
                }
                let kind = e.file_type().ok()?;
                if kind.is_dir() && e.path().extension().is_some_and(|ext| ext.eq_ignore_ascii_case("sdr")) {
                    return None;
                }
                if !kind.is_file() && !kind.is_dir() {
                    return None;
                }
                Some((e.path(), kind.is_dir()))
            })
            .collect();
        self.files.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.0.file_name().cmp(&b.0.file_name()))
        });
    }
    fn publish(&mut self, win: &TransferWindow, h: usize) {
        self.rows = ((h.saturating_sub(590)) / 126).max(1);
        if self.snapshot.pending || self.snapshot.busy {
            self.page = 0;
            self.offset = 0;
        }
        win.set_back_label(self.back_label().into());
        win.set_page(self.page);
        win.set_ready(self.snapshot.ready);
        win.set_busy(self.snapshot.busy);
        win.set_pending(self.snapshot.pending);
        win.set_message(self.snapshot.message.clone().into());
        win.set_detail(self.snapshot.detail.clone().into());
        win.set_progress(self.snapshot.progress as i32);
        win.set_heading(
            match self.page {
                1 => self
                    .folder
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                2 => "Send to…".into(),
                _ => "LocalSend".into(),
            }
            .into(),
        );
        win.set_subtitle(
            match self.page {
                1 => "Choose a file or open a folder.".into(),
                2 => self
                    .selected
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                _ => "Visible as InkHub on your Wi-Fi.".into(),
            }
            .into(),
        );
        let entries: Vec<TransferRow> = if self.page == 1 {
            self.files
                .iter()
                .map(|(path, dir)| TransferRow {
                    title: path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                        .into(),
                    detail: if *dir {
                        "Folder".into()
                    } else {
                        "Tap to choose a device".into()
                    },
                })
                .collect()
        } else {
            self.snapshot
                .peers
                .iter()
                .map(|p| TransferRow {
                    title: p.name.clone().into(),
                    detail: if p.secure {
                        "LocalSend · encrypted transfer".into()
                    } else {
                        "Enable encryption on this device".into()
                    },
                })
                .collect()
        };
        self.offset = self
            .offset
            .min(entries.len().saturating_sub(1) / self.rows * self.rows);
        win.set_previous(self.offset > 0);
        win.set_next(self.offset + self.rows < entries.len());
        win.set_count(
            format!(
                "{} {}",
                entries.len(),
                if self.page == 1 {
                    if entries.len() == 1 {
                        "item"
                    } else {
                        "items"
                    }
                } else if entries.len() == 1 {
                    "device"
                } else {
                    "devices"
                }
            )
            .into(),
        );
        win.set_rows(slint::ModelRc::new(slint::VecModel::from(
            entries
                .into_iter()
                .skip(self.offset)
                .take(self.rows)
                .collect::<Vec<_>>(),
        )));
    }
    fn back_label(&self) -> String {
        if self.page == 0 {
            std::env::var("LIBRA2_APP_BACK_LABEL")
                .ok().filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "My Apps".into())
        } else if self.page == 1 && self.folder != self.root {
            self.folder.parent().and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "LocalSend".into())
        } else {
            "LocalSend".into()
        }
    }
    fn action(&mut self, id: i32) -> bool {
        if id == 1 {
            if self.page == 1 && self.folder != self.root {
                self.folder.pop();
                self.offset = 0;
                self.list();
            } else if self.page != 0 {
                self.page = 0;
                self.offset = 0;
            } else {
                return true;
            }
            return false;
        }
        match id {
            2 if self.snapshot.ready && !self.snapshot.busy && !self.snapshot.pending => {
                self.page = 1;
                self.folder = self.root.clone();
                self.offset = 0;
                self.list();
            }
            3 => {
                if let Some(w) = &self.worker {
                    w.command(network::Command::Accept);
                }
            }
            4 => {
                if let Some(w) = &self.worker {
                    w.command(network::Command::Decline);
                }
            }
            5 => {
                if let Some(w) = &self.worker {
                    w.command(network::Command::Cancel);
                }
            }
            6 => {
                if self.snapshot.ready {
                    if let Some(w) = &self.worker {
                        w.command(network::Command::Refresh);
                    }
                } else {
                    self.start();
                }
            }
            7 => self.offset = self.offset.saturating_sub(self.rows),
            8 => self.offset += self.rows,
            i if i >= 100 && !self.snapshot.busy && !self.snapshot.pending => {
                let index = self.offset + (i - 100) as usize;
                if self.page == 1 {
                    if let Some((path, dir)) = self.files.get(index).cloned() {
                        if dir {
                            self.folder = path;
                            self.list();
                        } else {
                            self.selected = Some(path);
                            self.page = 2;
                        }
                        self.offset = 0;
                    }
                } else if self.page == 2 {
                    if let (Some(peer), Some(path), Some(w)) = (
                        self.snapshot.peers.get(index),
                        self.selected.clone(),
                        &self.worker,
                    ) {
                        w.command(network::Command::Send(path, peer.clone()));
                        self.page = 0;
                    }
                }
            }
            _ => {}
        }
        false
    }
}
fn rotation(o: orient::Orientation) -> fb::Rotation {
    o.app_rotation()
}
fn draw(
    window: &Rc<MinimalSoftwareWindow>,
    panel: &fb::Framebuffer,
    frame: &mut [Rgb565Pixel],
    w: usize,
    reason: refresh::Reason,
) {
    slint::platform::update_timers_and_animations();
    let refresh = refresh::for_reason(reason);
    panel.paint(refresh, |paint| {
        window.request_redraw();
        window.draw_if_needed(|renderer| {
            let region = renderer.render(frame, w);
            for (origin, size) in region.iter() {
                paint.rect_quantised(
                    frame,
                    w,
                    origin.x.max(0) as usize,
                    origin.y.max(0) as usize,
                    size.width as usize,
                    size.height as usize,
                    twotone::Quantise::Off,
                );
            }
        });
        if refresh.flashes() {
            paint.frame(frame, w);
        }
    });
}
pub fn run() {
    if let Err(e) = device() {
        eprintln!("LocalSend: {e}");
        std::process::exit(1);
    }
}
fn device() -> Result<(), Box<dyn std::error::Error>> {
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = stop as *const () as usize;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(libc::SIGTERM, &sa, std::ptr::null_mut());
        libc::sigaction(libc::SIGINT, &sa, std::ptr::null_mut());
    }
    let mut panel = libra2_ui::appsleep::Surface::open("/dev/fb0")?;
    let auto = orient::app_auto_rotate();
    if auto {
        if let Ok(Some(o)) = orient::read(Path::new(&orient::file_path())) {
            panel.rotation = rotation(o);
        }
    }
    let (mut w, mut h) = panel.logical_size();
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(Display {
        window: window.clone(),
        start: Instant::now(),
    }))?;
    window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
    let win = TransferWindow::new()?;
    let preferences = libra2_ui::prefs::Store::open(Path::new(libra2_ui::sysfs::BOOKS_MOUNT), Path::new(libra2_ui::prefs::MOUNTS)).load();
    win.global::<Appearance>().set_dark(preferences.dark_mode);

    win.show()?;
    win.set_surface_w(w as f32);
    win.set_surface_h(h as f32);
    let actions = Rc::new(RefCell::new(Vec::new()));
    let q = actions.clone();
    win.on_act(move |id| q.borrow_mut().push(id));
    let mut app = App::new();
    app.start();
    app.publish(&win, h);
    let mut hook = power::Hook::new();
    hook.take();
    let mut inputs = input::Input::open_watching(input::Watch::WithPower)?;
    let mut cover = power::Cover::open();
    let mut inhibit = input::Inhibit::new();
    inhibit.arm(Instant::now());
    let mut admitted = false;
    let mut swipe_start = None;
    let mut frame = vec![Rgb565Pixel(0xffff); w * h];
    let mut last_input = Instant::now();
    let mut sleep_after = false;
    let mut reconnect_until: Option<Instant> = None;
    let idle = std::fs::read_to_string(platform::Paths::current().power)
        .ok()
        .and_then(|s| {
            s.lines()
                .filter_map(|l| l.split_once('='))
                .find(|(k, _)| k.trim() == "idle_minutes")
                .and_then(|(_, v)| v.trim().parse::<u64>().ok())
        })
        .filter(|v| *v > 0);
    draw(&window, &panel, &mut frame, w, refresh::Reason::FirstFrame);
    while !STOP.load(Ordering::Relaxed) {
        let mut dirty = false;
        match panel.checkpoint(&STOP, &mut inputs, &mut inhibit, || {
            if let Some(mut worker) = app.worker.take() { worker.close(); }
            hook.release();
        })? {
            libra2_ui::appsleep::Wake::Idle => {},
            libra2_ui::appsleep::Wake::Stopped => break,
            libra2_ui::appsleep::Wake::Resumed => {
                admitted = false;
                swipe_start = None;
                actions.borrow_mut().clear();
                window.dispatch_event(WindowEvent::PointerExited);
                sleep_after = false;
                last_input = Instant::now();
                reconnect_until = Some(Instant::now() + Duration::from_secs(40));
                app.snapshot = network::Snapshot::default();
                app.snapshot.message = "Reconnecting after sleep…".into();
                dirty = true;
                eprintln!("LocalSend: resumed page; full wake refresh");
            }
        }
        if let Some(until) = reconnect_until {
            if app.worker.is_none() { app.start(); }
            if let Some(worker) = &app.worker { app.snapshot = worker.snapshot(); }
            if app.snapshot.ready || Instant::now() >= until {
                reconnect_until = None;
                hook.take();
            } else {
                if app.snapshot.message == "LocalSend is unavailable" {
                    if let Some(mut worker) = app.worker.take() { worker.close(); }
                }
                app.snapshot.message = "Reconnecting after sleep…".into();
            }
            dirty = true;
        }
        let mut reason = refresh::Reason::InPage;
        if let Some(worker) = &app.worker {
            let snapshot = worker.snapshot();
            if snapshot != app.snapshot {
                if snapshot.activity != app.snapshot.activity {
                    last_input = Instant::now();
                }
                app.snapshot = snapshot;
                dirty = true;
            }
        }
        if hook.ours() && cover.poll().into_iter().any(|closed| closed) {
            panel.request_sleep();
            continue;
        }
        for event in inputs.poll() {
            let event = orient::through(event, panel.rotation);
            match event {
                input::Event::Power if hook.ours() => {
                    sleep_after = true;
                }
                input::Event::PageUp { long } | input::Event::PageDown { long } => {
                    actions.borrow_mut().push(if long {
                        1
                    } else if matches!(event, input::Event::PageUp { .. }) {
                        7
                    } else {
                        8
                    });
                }
                input::Event::TouchDown { x, y }
                | input::Event::TouchMove { x, y }
                | input::Event::TouchUp { x, y } => {
                    let down = matches!(event, input::Event::TouchDown { .. });
                    if down {
                        admitted = inhibit.accepts(Instant::now());
                    }
                    if !admitted {
                        continue;
                    }
                    last_input = Instant::now();
                    let fx = ((x - inputs.x_min).max(0) as f32
                        / (inputs.x_max - inputs.x_min).max(1) as f32
                        * panel.xres as f32) as usize;
                    let fy = ((y - inputs.y_min).max(0) as f32
                        / (inputs.y_max - inputs.y_min).max(1) as f32
                        * panel.yres as f32) as usize;
                    let fx = if libra2_ui::platform::touch_mirror_x() {
                        panel.xres - 1 - fx.min(panel.xres - 1)
                    } else {
                        fx.min(panel.xres - 1)
                    };
                    let (lx, ly) = panel.app_touch_to_logical(fx, fy.min(panel.yres - 1));
                    let position = slint::LogicalPosition::new(lx as f32, ly as f32);
                    if down {
                        swipe_start = Some((app.page, lx as i32, ly as i32));
                        window.dispatch_event(WindowEvent::PointerMoved { position });
                        window.dispatch_event(WindowEvent::PointerPressed {
                            position,
                            button: PointerEventButton::Left,
                        });
                    } else if matches!(event, input::Event::TouchUp { .. }) {
                        let swipe = swipe_start.take().and_then(|from| picker_swipe(
                            from, (lx as i32, ly as i32), app.page,
                            app.snapshot.pending || app.snapshot.busy, w, h));
                        let position = if swipe.is_some() {
                            slint::LogicalPosition::new(-1000., -1000.)
                        } else { position };
                        if swipe.is_some() { window.dispatch_event(WindowEvent::PointerMoved { position }); }
                        window.dispatch_event(WindowEvent::PointerReleased {
                            position,
                            button: PointerEventButton::Left,
                        });
                        window.dispatch_event(WindowEvent::PointerExited);
                        if let Some(by) = swipe { actions.borrow_mut().push(if by > 0 {8} else {7}); }
                        dirty = true;
                    } else {
                        window.dispatch_event(WindowEvent::PointerMoved { position });
                    }
                }
                _ => {}
            }
        }
        if sleep_after {
            panel.request_sleep();
            continue;
        }
        let mut close = false;
        for id in actions.borrow_mut().drain(..) {
            close |= app.action(id);
            dirty = true;
            last_input = Instant::now();
            reason = refresh::Reason::ScreenChange;
        }
        if close {
            break;
        }
        if hook.ours()
            && idle
                .is_some_and(|m| last_input.elapsed() >= Duration::from_secs(m.saturating_mul(60)))
        {
            panel.request_sleep();
            continue;
        }
        if auto {
            if let Ok(Some(o)) = orient::read(Path::new(&orient::file_path())) {
                let want = rotation(o);
                if want != panel.rotation {
                    let before = (w, h);
                    panel.rotation = want;
                    (w, h) = panel.logical_size();
                    libra2_ui::appsleep::resize_reused(&window, &mut frame, before, (w, h));
                    win.set_surface_w(w as f32);
                    win.set_surface_h(h as f32);
                    dirty = true;
                    reason = refresh::Reason::Orientation;
                }
            }
        }
        if let Some(reason) = panel.take_refresh(dirty.then_some(reason)) {
            app.publish(&win, h);
            draw(&window, &panel, &mut frame, w, reason);
        }
        // Round 97: never quiet. LocalSend in front is a receiver waiting
        // on the network for a sender, and a sleep behind the screen would
        // take the radio down first and make it unreachable, so it keeps the
        // device awake for as long as it is in front, as a transfer does.
        if let Err(e) = panel.wait(
            &inputs,
            &cover.fds(),
            libra2_ui::appsleep::Wait::busy(if app.snapshot.busy || app.snapshot.pending {
                500
            } else {
                1000
            }),
            &window,
        ) {
            libra2_ui::say!("libra2-localsend: lost idle work ownership: {e}");
            break;
        }
    }
    drop(app);
    hook.release();
    drop(panel);
    Ok(())
}

#[cfg(feature = "harness")]
pub fn preview(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Display {
        window: window.clone(),
        start: Instant::now(),
    }))?;
    let win = TransferWindow::new()?;
    win.show()?;
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    win.on_act(move |id| s.borrow_mut().push(id));
    let tap = |x: f32, y: f32, expected: i32| {
        seen.borrow_mut().clear();
        let position = slint::LogicalPosition::new(x, y);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerExited);
        assert_eq!(*seen.borrow(), vec![expected], "tap {x},{y}");
    };
    // Labels must describe the existing navigation, including parent folders.
    let mut navigation = App::new();
    navigation.page = 1;
    navigation.folder = navigation.root.join("Books").join("Classics");
    assert_eq!(navigation.back_label(), "Books");
    assert!(!navigation.action(1));
    assert_eq!(navigation.folder, navigation.root.join("Books"));
    navigation.folder = navigation.root.clone();
    assert_eq!(navigation.back_label(), "LocalSend");
    assert!(!navigation.action(1));
    assert_eq!(navigation.page, 0);
    navigation.page = 2;
    assert_eq!(navigation.back_label(), "LocalSend");
    assert!(!navigation.action(1));
    assert_eq!(navigation.page, 0);
    for (w, h) in [(1264, 1680), (1680, 1264)] {
        window.set_size(slint::PhysicalSize::new(w, h));
        win.set_surface_w(w as f32);
        win.set_surface_h(h as f32);
        for name in [
            "ready", "pending", "transfer", "files", "devices", "offline",
        ] {
            let mut app = App::new();
            app.snapshot.ready = name != "offline";
            app.snapshot.message = "Ready to receive".into();
            app.snapshot.detail =
                "Open LocalSend on the other device, on the same Wi-Fi, and choose InkHub.".into();
            match name {
                "pending" => {
                    app.snapshot.pending = true;
                    app.snapshot.message = "Receive from Justin’s MacBook?".into();
                    app.snapshot.detail="2 files · 18 MB\nThe Wealth of Nations.epub\nA reading list.pdf\nSaved in Books / Inbox. Existing files are kept.".into();
                }
                "transfer" => {
                    app.snapshot.busy = true;
                    app.snapshot.message = "Receiving files…".into();
                    app.snapshot.detail = "The Wealth of Nations.epub".into();
                    app.snapshot.progress = 46;
                }
                "files" => {
                    app.page = 1;
                    app.files = (1..14)
                        .map(|i| (PathBuf::from(format!("/sample/Book {i}.epub")), false))
                        .collect();
                }
                "devices" => {
                    app.page = 2;
                    app.selected = Some(PathBuf::from("/sample/The Wealth of Nations.epub"));
                    app.snapshot.peers = vec![network::Peer {
                        name: "Justin’s MacBook".into(),
                        fingerprint: "sample".into(),
                        host: "127.0.0.1".into(),
                        port: 53317,
                        secure: true,
                    }];
                }
                "offline" => {
                    app.snapshot.message = "Connect to Wi-Fi".into();
                    app.snapshot.detail = "Connect in Settings, then reopen LocalSend.".into();
                }
                _ => {}
            }
            app.publish(&win, h as usize);
            slint::platform::update_timers_and_animations();
            let mut pixels = vec![Rgb565Pixel(0xffff); w as usize * h as usize];
            // Settle conditional layout before taking the test frame.
            for _ in 0..2 {
                window.request_redraw();
                window.draw_if_needed(|r| {
                    r.render(&mut pixels, w as usize);
                });
            }
            let grey = libra2_ui::png::from_frame(pixels.iter().map(|p| p.0), false);
            std::fs::write(
                dir.join(format!("{w}-{name}.png")),
                libra2_ui::png::grey(&grey, w as usize, h as usize)?,
            )?;
            tap(90., 70., 1);
            tap(300., 70., 1);
            tap(620., 70., 1);
            assert_eq!(win.get_back_label().as_str(), app.back_label());
            match name {
                "pending" => {
                    tap(w as f32 * 0.25, h as f32 - 130., 4);
                    tap(w as f32 * 0.75, h as f32 - 130., 3);
                }
                "ready" => {
                    tap(w as f32 * 0.25, h as f32 - 130., 6);
                    tap(w as f32 * 0.75, h as f32 - 130., 2);
                }
                "transfer" => tap(w as f32 * 0.5, h as f32 - 130., 5),
                "files" | "devices" => tap(250., 395., 100),
                _ => {}
            }
        }
    }
    Ok(())
}

/// Swipes belong to list content, never its header, footer or a new transfer offer.
fn picker_swipe(from: (i32, i32, i32), to: (i32, i32), page: i32,
    blocked: bool, width: usize, height: usize) -> Option<i32> {
    let (started_page, x, y) = from;
    if blocked || !matches!(page, 1 | 2) || started_page != page
        || x < 64 || x >= width as i32 - 64 || y < 340 || y >= height as i32 - 230 {
        return None;
    }
    libra2_ui::press::page_swipe((x, y), to)
}

#[cfg(test)]
mod picker_tests {
    use super::*;
    #[test]
    fn swipe_stays_with_its_list_and_does_not_act_on_transfer_controls() {
        assert_eq!(picker_swipe((1, 500, 900), (500, 500), 1, false, 1404, 1872), Some(1));
        assert_eq!(picker_swipe((2, 500, 500), (500, 900), 2, false, 1404, 1872), Some(-1));
        for (start, page, blocked) in [((1,500,900),2,false), ((1,500,900),1,true),
            ((0,500,900),0,false), ((1,500,200),1,false), ((1,500,1750),1,false),
            ((1,20,900),1,false)] {
            assert_eq!(picker_swipe(start,(500,500),page,blocked,1404,1872),None);
        }
        assert_eq!(picker_swipe((1,500,900),(503,905),1,false,1404,1872),None);
    }
    #[test]
    fn file_picker_hides_reader_state_but_keeps_books_and_ordinary_folders() {
        let root = std::env::temp_dir().join(format!("localsend-picker-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("Book.sdr")).unwrap();
        std::fs::create_dir(root.join("Other.SDR")).unwrap();
        std::fs::create_dir(root.join("Novels")).unwrap();
        for name in ["Book.epub", "report.sdr", ".partial"] { std::fs::write(root.join(name),b"test").unwrap(); }
        let mut app = App::new(); app.root = root.clone(); app.folder = root.clone(); app.list();
        let names: Vec<_> = app.files.iter().map(|(p,_)|p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names,vec!["Novels","Book.epub","report.sdr"]);
        std::fs::remove_dir_all(root).unwrap();
    }
}

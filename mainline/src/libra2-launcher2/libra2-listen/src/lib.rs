//! Listen is a standalone full-screen card app. Only this thread touches Slint.
#[macro_use]
extern crate libra2_ui;
pub mod audio;
pub mod library;
mod media;
pub mod podcasts;
pub mod power;
use libra2_ui::{fb, hold, input, keyboard, orient, refresh, twotone};
use slint::{
    platform::{
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel},
        Platform, PointerEventButton, WindowAdapter, WindowEvent,
    },
    ComponentHandle, Model,
};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
slint::include_modules!();
static STOP: AtomicBool = AtomicBool::new(false);
static PARK: AtomicBool = AtomicBool::new(false);
static RESUME: AtomicBool = AtomicBool::new(false);
extern "C" fn panel_signal(signal: libc::c_int) {
    if signal == libc::SIGUSR1 {
        PARK.store(true, Ordering::Relaxed);
    } else {
        RESUME.store(true, Ordering::Relaxed);
    }
}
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
#[derive(Clone, Copy)]
enum Action {
    Tap(i32),
    Seek(f32),
    Volume(f32),
    Key(usize),
}
#[derive(Clone, Copy, PartialEq)]
enum Choices {
    None,
    Speed,
    Timer,
    Output,
    More,
    AddAudio,
    Feeds,
    Volume,
    Search,
}
enum Job {
    Library(Vec<library::Book>, Vec<String>),
    Sinks(Result<Vec<audio::Sink>, String>),
    Feed(u64, Result<podcasts::Feed, String>),
    Discovery(u64, Result<podcasts::Discovery, String>),
    Downloaded(Result<(), String>),
    Volume(String, Result<(), String>),
    OutputStatus(String, u64, Result<audio::OutputStatus, String>),
}
struct App {
    root: PathBuf,
    state: PathBuf,
    tools: PathBuf,
    covers: HashMap<String, slint::Image>,
    books: Vec<library::Book>,
    selected: Option<usize>,
    position: library::Position,
    page: i32,
    offset: usize,
    choices: Choices,
    playing: bool,
    asleep: bool,
    timer: u32,
    outputs: Vec<audio::Sink>,
    output: Option<usize>,
    preferred_output: Option<String>,
    outputs_inflight: bool,
    pending_play: bool,
    volume: Option<u32>,
    accessory_battery: Option<u32>,
    output_check: Instant,
    status_inflight: bool,
    volume_inflight: bool,
    pending_volume: Option<u32>,
    volume_revision: u64,
    feeds: Vec<podcasts::Feed>,
    search_results: Vec<podcasts::Show>,
    podcast_request: u64,
    episodes: Vec<(usize, usize)>,
    all_episodes: bool,
    message: String,
    generation: u64,
    sleep_after: bool,
    worker: audio::Worker,
    tx: mpsc::Sender<Job>,
    rx: mpsc::Receiver<Job>,
    busy: bool,
    hook: power::Hook,
    light: Option<power::Light>,
    keyboard: keyboard::Keyboard,
    last_input: Instant,
    last_save: Instant,
    last_paint: Instant,
}
impl App {
    fn new(w: i32, h: i32) -> Self {
        let roots = libra2_ui::platform::storage::AppRoots::from_env();
        let root = roots.audio_library(Path::new("/mnt/onboard/audiobooks"));
        let state = roots.listen_state(Path::new("/mnt/onboard/libra2-linux/data/listen"));
        let tools = roots.listen_tools(Path::new("/apps-user/listen/audio"));
        let (tx, rx) = mpsc::channel();
        let worker = audio::Worker::new(tools.clone());
        let feeds = podcasts::load(&state);
        let preferred_output = std::fs::read_to_string(state.join("output")).ok();
        Self {
            root,
            state,
            tools,
            covers: HashMap::new(),
            books: vec![],
            selected: None,
            position: Default::default(),
            page: 0,
            offset: 0,
            choices: Choices::None,
            playing: false,
            asleep: false,
            timer: 0,
            outputs: vec![],
            output: None,
            preferred_output,
            outputs_inflight: false,
            pending_play: false,
            volume: None,
            accessory_battery: None,
            output_check: Instant::now(),
            status_inflight: false,
            volume_inflight: false,
            pending_volume: None,
            volume_revision: 0,
            feeds,
            search_results: vec![],
            podcast_request: 0,
            episodes: vec![],
            all_episodes: false,
            message: String::new(),
            generation: 0,
            sleep_after: false,
            worker,
            tx,
            rx,
            busy: false,
            hook: power::Hook::new(),
            light: None,
            keyboard: keyboard::Keyboard::on_surface("Search", w, h),
            last_input: Instant::now(),
            last_save: Instant::now(),
            last_paint: Instant::now(),
        }
    }
    fn book(&self) -> Option<&library::Book> {
        self.selected.and_then(|i| self.books.get(i))
    }
    fn save(&mut self) {
        if let Some(book) = self.book() {
            if let Err(e) = library::save(&self.state, book, &self.position) {
                self.message = format!("Cannot save your listening position: {e}");
            }
        }
        self.last_save = Instant::now();
    }
    fn scan(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.message = "Reading your audio library…".into();
        let (root, probe, cache, tx) = (
            self.root.clone(),
            self.tools.join("ffprobe"),
            self.state.join("covers"),
            self.tx.clone(),
        );
        std::thread::spawn(move || {
            let (b, e) = library::discover(&root, &probe, &cache);
            let _ = tx.send(Job::Library(b, e));
        });
    }
    fn find_outputs(&mut self) {
        if self.outputs_inflight {
            return;
        }
        self.outputs_inflight = true;
        self.busy = true;
        self.message = "Looking for connected Bluetooth audio…".into();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Job::Sinks(audio::sinks()));
        });
    }
    fn play(&mut self) {
        if self.book().is_none() {
            return;
        }
        if self.output.is_none() {
            self.pending_play = true;
            self.choices = Choices::Output;
            self.page = 5;
            self.offset = 0;
            self.find_outputs();
            return;
        }
        self.pending_play = false;
        let Some(book) = self.book().cloned() else {
            return;
        };
        if self.position.seconds >= book.duration {
            self.position.seconds = 0.;
        }
        self.hook.take();
        if !self.hook.ours() {
            self.message =
                "Another operation is holding the power controls. Try Play when it finishes."
                    .into();
            return;
        }
        let output = self.outputs[self.output.unwrap()].clone();
        self.generation += 1;
        let _ = self.worker.tx.send(audio::Request::Play(
            self.generation,
            book,
            self.position.clone(),
            output,
        ));
        self.playing = true;
        self.message.clear();
    }
    fn pause(&mut self) {
        self.pending_play = false;
        let _ = self.worker.tx.send(audio::Request::Pause);
        self.playing = false; /* release only after decoder has actually stopped */
    }
    fn choose(&mut self, index: usize) {
        self.pause();
        self.save();
        self.generation += 1;
        self.selected = Some(index);
        self.position = library::load(&self.state, &self.books[index]);
        self.page = 1;
        self.offset = 0;
        self.message.clear();
    }
    fn seek(&mut self, seconds: f64) {
        if let Some(book) = self.book() {
            self.position.seconds = seconds.clamp(0., book.duration);
            if self.playing {
                self.play()
            }
            self.save();
        }
    }
    fn sleep_screen(&mut self, asleep: bool) {
        if asleep == self.asleep {
            return;
        }
        self.asleep = asleep;
        if asleep {
            match power::Light::park() {
                Ok(light) => self.light = Some(light),
                Err(e) => {
                    self.asleep = false;
                    self.message = format!("Cannot turn off the frontlight: {e}");
                }
            }
            self.save();
        } else {
            self.light.take();
            self.last_input = Instant::now();
        }
    }
    fn rows(&mut self, count: usize) -> Vec<ListenRow> {
        let mut all = vec![];
        let row = |title: String, subtitle: String, detail: String, action: i32, active: bool| {
            ListenRow {
                title: title.into(),
                subtitle: subtitle.into(),
                detail: detail.into(),
                action,
                active,
                cover: Default::default(),
                has_cover: false,
            }
        };
        match self.page {
            0 | 3 if !self.all_episodes || self.page == 0 => {
                for (i, b) in self
                    .books
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.podcast == (self.page == 3))
                {
                    let p = if self.selected == Some(i) {
                        self.position.clone()
                    } else {
                        library::load(&self.state, b)
                    };
                    all.push(row(
                        b.title.clone(),
                        b.author.clone(),
                        if p.seconds > 0. {
                            format!(
                                "{}% listened  /  {}",
                                (p.seconds / b.duration * 100.) as u32,
                                library::time(b.duration)
                            )
                        } else {
                            format!("Not started  /  {}", library::time(b.duration))
                        },
                        1000 + i as i32,
                        false,
                    ));
                }
            }
            3 => {
                self.episodes.clear();
                for (fi, f) in self.feeds.iter().enumerate() {
                    for (ei, e) in f.episodes.iter().enumerate() {
                        let exists = podcasts::destination(&self.root, f, e).is_file();
                        let n = self.episodes.len();
                        self.episodes.push((fi, ei));
                        all.push(row(
                            e.title.clone(),
                            f.title.clone(),
                            if exists {
                                "Downloaded"
                            } else {
                                "Download episode"
                            }
                            .into(),
                            5000 + n as i32,
                            false,
                        ));
                    }
                }
            }
            2 => {
                if let Some(b) = self.book() {
                    let at = b
                        .chapters
                        .iter()
                        .rposition(|c| c.start <= self.position.seconds)
                        .unwrap_or(0);
                    for (i, c) in b.chapters.iter().enumerate() {
                        all.push(row(
                            format!("{}. {}", i + 1, c.title),
                            if i == at {
                                "Current chapter".into()
                            } else {
                                library::time(c.start)
                            },
                            String::new(),
                            2000 + i as i32,
                            i == at,
                        ));
                    }
                }
            }
            5 => match self.choices {
                Choices::Speed => {
                    for (i, s) in [0.75, 1., 1.25, 1.5, 1.75, 2.].iter().enumerate() {
                        all.push(row(
                            format!("{s:.2}×"),
                            String::new(),
                            String::new(),
                            3000 + i as i32,
                            *s == self.position.speed,
                        ));
                    }
                }
                Choices::Timer => {
                    for (i, m) in [0, 15, 30, 45, 60, 90].iter().enumerate() {
                        all.push(row(
                            if *m == 0 {
                                "Off".into()
                            } else {
                                format!("{m} minutes")
                            },
                            String::new(),
                            String::new(),
                            3100 + i as i32,
                            *m == self.timer,
                        ));
                    }
                }
                Choices::Output => {
                    for (i, s) in self.outputs.iter().enumerate() {
                        all.push(row(
                            s.name.clone(),
                            "Connected".into(),
                            String::new(),
                            3200 + i as i32,
                            self.output == Some(i),
                        ));
                    }
                    all.push(row(
                        "Refresh audio outputs".into(),
                        "Connect a speaker in InkHub’s Bluetooth settings".into(),
                        String::new(),
                        17,
                        false,
                    ));
                }
                Choices::More => {
                    for (label, sub, id) in [
                        ("Volume", "Change the connected speaker’s volume", 18),
                        (
                            "Turn screen off",
                            "Keep listening with the frontlight off",
                            19,
                        ),
                        ("Close Listen", "Save your position and stop playback", 20),
                    ] {
                        all.push(row(label.into(), sub.into(), String::new(), id, false));
                    }
                }
                Choices::Volume => {
                    for (i, v) in [0, 20, 40, 60, 80, 100].iter().enumerate() {
                        all.push(row(
                            format!("{v}%"),
                            String::new(),
                            String::new(),
                            3300 + i as i32,
                            false,
                        ));
                    }
                }
                Choices::AddAudio => {
                    all.push(row(
                        "Refresh library".into(),
                        "Copy audio to /mnt/onboard/audiobooks".into(),
                        "Use one folder per book with multiple files".into(),
                        21,
                        false,
                    ));
                }
                Choices::Feeds => {
                    all.push(row(
                        "Add podcast".into(),
                        "Search by name or paste a show link".into(),
                        String::new(),
                        22,
                        false,
                    ));
                    for (i, f) in self.feeds.iter().enumerate() {
                        all.push(row(
                            f.title.clone(),
                            "Refresh episodes".into(),
                            String::new(),
                            4000 + i as i32,
                            false,
                        ));
                    }
                }
                Choices::Search => {
                    for (i, show) in self.search_results.iter().enumerate() {
                        let subscribed = self.feeds.iter().any(|f| f.url == show.feed_url);
                        all.push(row(
                            show.title.clone(),
                            show.publisher.clone(),
                            if subscribed {
                                "Already added"
                            } else {
                                "Tap to add podcast"
                            }
                            .into(),
                            -6000 - i as i32,
                            subscribed,
                        ));
                    }
                }
                Choices::None => {}
            },
            _ => {}
        }
        for r in &mut all {
            if (1000..2000).contains(&r.action) {
                if let Some(b) = self.books.get((r.action - 1000) as usize) {
                    if let Some(image) = self.covers.get(&b.id) {
                        r.cover = image.clone();
                        r.has_cover = true;
                    }
                }
            }
        }
        self.offset = self.offset.min(all.len().saturating_sub(1) / count * count);
        all
    }
    fn page_capacity(&self, height: f32) -> usize {
        let top = if self.page == 3 {
            450.
        } else if self.page == 0 {
            350.
        } else {
            250.
        };
        let footer = if self.selected.is_some() { 260. } else { 100. };
        let notice = if self.message.is_empty() { 0. } else { 175. };
        (((height - top - footer - notice - 175.) / 220.).floor() as usize).clamp(1, 5)
    }
    fn publish(&mut self, win: &ListenWindow) {
        win.set_page(self.page);
        win.set_asleep(self.asleep);
        win.set_all_episodes(self.all_episodes);
        win.set_playing(self.playing);
        win.set_has_book(self.selected.is_some());
        win.set_message(self.message.clone().into());
        win.set_busy(self.busy);
        win.set_volume(self.volume.unwrap_or(0) as f32 / 100.);
        win.set_volume_known(self.volume.is_some());
        win.set_accessory_battery(
            self.accessory_battery
                .map(|n| format!("Battery {n}%"))
                .unwrap_or_else(|| "Battery unavailable".into())
                .into(),
        );
        let heading = match self.page {
            1 => "Now playing",
            2 => "Chapters",
            4 => "Add podcast",
            5 => match self.choices {
                Choices::Speed => "Playback speed",
                Choices::Timer => "Sleep timer",
                Choices::Output => "Audio output",
                Choices::More => "Listen",
                Choices::Volume => "Volume",
                Choices::AddAudio => "Add audio",
                Choices::Feeds => "Your podcasts",
                Choices::Search => "Search results",
                Choices::None => "Listen",
            },
            _ => "Listen",
        };
        win.set_heading(heading.into());
        let app_back = std::env::var("LIBRA2_APP_BACK_LABEL").unwrap_or_else(|_| "My Apps".into());
        win.set_back_label(
            if self.page == 0 || self.page == 3 {
                app_back.as_str()
            } else if self.page == 5 && self.choices == Choices::Search {
                "Search podcasts"
            } else if self.page == 2 {
                "Now playing"
            } else {
                "Listen"
            }
            .into(),
        );
        win.set_top_action(
            match self.page {
                0 => "Add audio",
                1 => "More",
                3 => "Add podcast",
                5 if self.choices == Choices::Search => "New search",
                _ => "",
            }
            .into(),
        );
        if let Some(b) = self.book() {
            let ci = b
                .chapters
                .iter()
                .rposition(|c| c.start <= self.position.seconds)
                .unwrap_or(0);
            let ch = &b.chapters[ci];
            let end = b
                .chapters
                .get(ci + 1)
                .map(|c| c.start)
                .unwrap_or(b.duration);
            win.set_cover(self.covers.get(&b.id).cloned().unwrap_or_default());
            win.set_has_cover(self.covers.contains_key(&b.id));
            win.set_book_title(b.title.clone().into());
            win.set_author(b.author.clone().into());
            win.set_chaptered(b.chaptered);
            win.set_chapter(if b.chaptered {
                ch.title.clone().into()
            } else {
                "".into()
            });
            win.set_chapter_count(if b.chaptered {
                format!("Chapter {} of {}", ci + 1, b.chapters.len()).into()
            } else {
                "".into()
            });
            win.set_elapsed(library::time(self.position.seconds - ch.start).into());
            win.set_duration(library::time(end - ch.start).into());
            win.set_progress(
                ((self.position.seconds - ch.start) / (end - ch.start).max(1.)) as f32,
            );
        }
        win.set_speed(format!("{:.2}×", self.position.speed).into());
        win.set_timer(if self.timer == 0 {
            "Off".into()
        } else {
            format!("{} min", self.timer).into()
        });
        win.set_output(
            self.output
                .and_then(|i| self.outputs.get(i))
                .map(|s| s.name.clone())
                .unwrap_or_else(|| "Choose Bluetooth output".into())
                .into(),
        );
        let count = self.page_capacity(win.get_surface_h());
        let rows = self.rows(count);
        let total = rows.len();
        win.set_previous(self.offset > 0);
        win.set_next(self.offset + count < total);
        win.set_list_caption(if total == 0 {
            match self.page {
                3 => "No downloaded episodes yet. Add a podcast or browse its episodes.",
                0 => "No audiobooks yet. Choose Add audio to get started.",
                _ => "",
            }
            .into()
        } else if total <= count {
            let noun = match self.page {
                0 => "audiobook",
                3 => "episode",
                2 => "chapter",
                5 if self.choices == Choices::Search => "result",
                _ => "item",
            };
            format!("{} {}{}", total, noun, if total == 1 { "" } else { "s" }).into()
        } else {
            format!(
                "{}–{} of {}",
                self.offset + 1,
                (self.offset + count).min(total),
                total
            )
            .into()
        });
        sync_rows(
            win,
            rows.into_iter().skip(self.offset).take(count).collect(),
        );
        if self.page == 4 {
            win.set_keyboard_top(self.keyboard.top() as f32);
            let caps = self
                .keyboard
                .caps()
                .into_iter()
                .map(|k| KeyCap {
                    x: k.x as f32,
                    y: k.y as f32,
                    w: k.w as f32,
                    h: k.h as f32,
                    hx: k.hx as f32,
                    hy: k.hy as f32,
                    hw: k.hw as f32,
                    hh: k.hh as f32,
                    label: k.label.into(),
                    glyph: k.glyph,
                    filled: k.filled,
                    locked: k.locked,
                    pressed: false,
                })
                .collect::<Vec<_>>();
            let old = win.get_keys();
            if old.row_count() != caps.len()
                || caps
                    .iter()
                    .enumerate()
                    .any(|(i, key)| old.row_data(i).as_ref() != Some(key))
            {
                win.set_keys(Rc::new(slint::VecModel::from(caps)).into());
            }
        }
        self.last_paint = Instant::now();
    }
    fn fetch(&mut self, url: String) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.message = "Loading podcast…".into();
        self.podcast_request += 1;
        let request = self.podcast_request;
        let (state, tx) = (self.state.clone(), self.tx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Job::Feed(request, podcasts::fetch(&url, &state)));
        });
    }
    fn discover(&mut self, input: String) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.message = "Finding podcast…".into();
        self.podcast_request += 1;
        let request = self.podcast_request;
        let (state, tx) = (self.state.clone(), self.tx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Job::Discovery(request, podcasts::discover(&input, &state)));
        });
    }
    fn subscribed(&mut self, feed: podcasts::Feed) {
        let title = feed.title.clone();
        let mut feeds = self.feeds.clone();
        if let Some(i) = feeds.iter().position(|f| f.url == feed.url) {
            feeds[i] = feed;
        } else {
            feeds.push(feed);
        }
        if podcasts::store(&self.state, &feeds).is_err() {
            self.message =
                "Could not save this podcast. Check that the card has free space and try again."
                    .into();
            return;
        }
        self.feeds = feeds;
        self.page = 3;
        self.all_episodes = true;
        self.offset = 0;
        self.message = format!("Added {title}. Choose an episode to download.");
    }
    fn refresh_output(&mut self) {
        if self.status_inflight || self.volume_inflight {
            return;
        }
        let Some(sink) = self.output.and_then(|i| self.outputs.get(i)).cloned() else {
            return;
        };
        self.status_inflight = true;
        let revision = self.volume_revision;
        self.output_check = Instant::now();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Job::OutputStatus(
                sink.path.clone(),
                revision,
                audio::status(&sink),
            ));
        });
    }
    fn remember_output(&mut self) {
        if let Some(sink) = self.output.and_then(|i| self.outputs.get(i)) {
            if self.preferred_output.as_deref() != Some(sink.path.as_str()) {
                self.preferred_output = Some(sink.path.clone());
                if let Err(e) = library::atomic(&self.state.join("output"), sink.path.as_bytes()) {
                    eprintln!("Listen: could not remember audio output: {e}");
                }
            }
        }
    }
    fn set_volume(&mut self, percent: u32) {
        let Some(sink) = self.output.and_then(|i| self.outputs.get(i)).cloned() else {
            self.message = "Choose a Bluetooth audio output first.".into();
            return;
        };
        let percent = percent.min(100);
        self.volume_revision += 1;
        self.volume = Some(percent);
        if self.volume_inflight {
            self.pending_volume = Some(percent);
            return;
        }
        self.volume_inflight = true;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Job::Volume(
                sink.path.clone(),
                audio::volume(&sink, percent),
            ));
        });
    }
    fn remote(&mut self, key: input::MediaKey) {
        use input::MediaKey;
        match key {
            MediaKey::Toggle => {
                if self.playing {
                    self.pause()
                } else {
                    self.play()
                }
            }
            MediaKey::Play => {
                if !self.playing {
                    self.play()
                }
            }
            MediaKey::Pause | MediaKey::Stop => {
                if self.playing || self.pending_play {
                    self.pause()
                }
            }
            MediaKey::Next | MediaKey::Previous => {
                if let Some(book) = self.book() {
                    let at = book
                        .chapters
                        .iter()
                        .rposition(|c| c.start <= self.position.seconds)
                        .unwrap_or(0);
                    let next = if key == MediaKey::Next {
                        (at + 1).min(book.chapters.len() - 1)
                    } else {
                        at.saturating_sub(1)
                    };
                    let position = book.chapters[next].start;
                    self.seek(position);
                }
            }
            MediaKey::VolumeUp => self.set_volume(self.volume.unwrap_or(50).saturating_add(5)),
            MediaKey::VolumeDown => self.set_volume(self.volume.unwrap_or(50).saturating_sub(5)),
            MediaKey::Mute => self.set_volume(0),
        }
        self.last_input = Instant::now();
    }
    fn act(&mut self, id: i32, win: &ListenWindow) -> bool {
        self.last_input = Instant::now();
        let count = self.page_capacity(win.get_surface_h());
        match id {
            1 => {
                self.pending_play = false;
                if self.page == 4 || (self.page == 5 && self.choices == Choices::Search) {
                    self.podcast_request += 1;
                    self.busy = false;
                }
                if self.page == 0 || self.page == 3 {
                    return true;
                }
                self.page = if self.page == 2 {
                    1
                } else if self.page == 5 && self.choices == Choices::Search {
                    4
                } else {
                    0
                };
                self.offset = 0;
                self.message.clear();
            }
            2 => {
                self.offset = 0;
                match self.page {
                    0 => {
                        self.choices = Choices::AddAudio;
                        self.page = 5
                    }
                    1 => {
                        self.choices = Choices::More;
                        self.page = 5
                    }
                    5 if self.choices == Choices::Search => {
                        self.page = 4;
                        self.message.clear();
                    }
                    3 => {
                        self.page = 4;
                        self.message.clear();
                    }
                    _ => {}
                }
            }
            3 => {
                self.page = 0;
                self.offset = 0;
            }
            4 => {
                self.page = 3;
                self.offset = 0;
            }
            5 => self.offset = self.offset.saturating_sub(count),
            6 => self.offset += count,
            7 => {
                if self.playing {
                    self.pause()
                } else {
                    self.play()
                }
            }
            8 => self.seek(self.position.seconds - 30.),
            9 => self.seek(self.position.seconds + 30.),
            10 => {
                self.page = 5;
                self.choices = Choices::Speed;
                self.offset = 0;
            }
            11 => {
                if self.book().is_some_and(|b| b.chaptered) {
                    self.page = 2;
                    self.offset = 0;
                }
            }
            12 => {
                self.page = 5;
                self.choices = Choices::Timer;
                self.offset = 0;
            }
            13 | 17 => {
                self.page = 5;
                self.choices = Choices::Output;
                self.offset = 0;
                self.find_outputs();
            }
            14 => self.page = 1,
            15 => self.discover(win.get_feed_url().trim().into()),
            16 => self.message.clear(),
            18 => {
                self.page = 5;
                self.choices = Choices::Volume;
                self.offset = 0;
            }
            19 => {
                if self.playing {
                    self.page = 1;
                    self.sleep_screen(true);
                } else {
                    self.message = "Start playback to listen with the screen off.".into()
                }
            }
            20 => return true,
            21 => {
                self.page = 0;
                self.scan()
            }
            22 => {
                self.page = 4;
                self.message.clear();
            }
            -6049..=-6000 => {
                if let Some(show) = self.search_results.get((-id - 6000) as usize) {
                    let url = show.feed_url.clone();
                    if self.feeds.iter().any(|f| f.url == url) {
                        self.message = "This podcast is already in your library.".into();
                    } else {
                        self.fetch(url);
                    }
                }
            }
            24 => {
                self.all_episodes = !self.all_episodes;
                self.offset = 0;
                self.message.clear();
            }
            23 => {
                self.page = 5;
                self.choices = Choices::Feeds;
                self.offset = 0;
            }
            1000..=1999 => {
                let i = (id - 1000) as usize;
                if i < self.books.len() {
                    self.choose(i);
                }
            }
            2000..=2999 => {
                let i = (id - 2000) as usize;
                if let Some(t) = self.book().and_then(|b| b.chapters.get(i)).map(|c| c.start) {
                    self.seek(t);
                    self.page = 1;
                }
            }
            3000..=3005 => {
                self.position.speed = [0.75, 1., 1.25, 1.5, 1.75, 2.][(id - 3000) as usize];
                if self.playing {
                    self.play()
                }
                self.save();
                self.page = 1;
            }
            3100..=3105 => {
                self.timer = [0, 15, 30, 45, 60, 90][(id - 3100) as usize];
                let _ = self.worker.tx.send(audio::Request::Timer(self.timer));
                self.page = 1;
            }
            3200..=3299 => {
                let i = (id - 3200) as usize;
                if i < self.outputs.len() {
                    self.output = Some(i);
                    self.remember_output();
                    self.pending_volume = None;
                    self.volume = None;
                    self.accessory_battery = None;
                    self.refresh_output();
                    self.page = 1;
                    if self.playing || self.pending_play {
                        self.play()
                    }
                }
            }
            3300..=3305 => {
                self.set_volume([0, 20, 40, 60, 80, 100][(id - 3300) as usize]);
                self.page = 1;
            }
            4000..=4999 => {
                if let Some(f) = self.feeds.get((id - 4000) as usize) {
                    self.fetch(f.url.clone());
                }
            }
            5000.. => {
                if !self.busy {
                    if let Some(&(fi, ei)) = self.episodes.get((id - 5000) as usize) {
                        let f = self.feeds[fi].clone();
                        let e = f.episodes[ei].clone();
                        let path = podcasts::destination(&self.root, &f, &e);
                        if path.is_file() {
                            if let Some(i) = self
                                .books
                                .iter()
                                .position(|b| b.tracks.iter().any(|t| t.path == path))
                            {
                                self.choose(i)
                            }
                        } else {
                            self.busy = true;
                            self.message = format!("Downloading {}…", e.title);
                            let (root, tx) = (self.root.clone(), self.tx.clone());
                            std::thread::spawn(move || {
                                let _ = tx.send(Job::Downloaded(podcasts::download(&root, &f, &e)));
                            });
                        }
                    }
                }
            }
            _ => {}
        }
        false
    }
    fn events(&mut self) -> bool {
        let mut changed = false;
        while let Ok((generation, event)) = self.worker.rx.try_recv() {
            if generation != self.generation {
                if matches!(event, audio::Event::Paused) && !self.playing {
                    self.hook.release();
                }
                continue;
            }
            match event {
                audio::Event::Playing => {
                    self.playing = true;
                    changed = true
                }
                audio::Event::Position(seconds) => {
                    self.position.seconds = seconds;
                    if self.last_save.elapsed() >= Duration::from_secs(10) {
                        self.save()
                    }
                    if self.last_paint.elapsed() >= Duration::from_secs(5) {
                        changed = true
                    }
                }
                audio::Event::Paused => {
                    self.playing = false;
                    self.save();
                    self.hook.release();
                    // Keep Listen available to a subsequent headset Play. Leaving
                    // screen-off mode restores ordinary system idle/power handling.
                    self.sleep_screen(false);
                    changed = true
                }
                audio::Event::Finished => {
                    self.playing = false;
                    self.save();
                    self.hook.release();
                    self.sleep_after = self.asleep;
                    changed = true
                }
                audio::Event::TimerEnded => {
                    self.playing = false;
                    self.timer = 0;
                    self.save();
                    self.hook.release();
                    self.sleep_after = self.asleep;
                    changed = true;
                }
                audio::Event::Error(e) => {
                    self.playing = false;
                    self.save();
                    self.hook.release();
                    self.sleep_screen(false);
                    self.message = e;
                    changed = true;
                }
            }
        }
        while let Ok(job) = self.rx.try_recv() {
            if matches!(&job, Job::Feed(request, _) | Job::Discovery(request, _) if *request != self.podcast_request)
            {
                continue;
            }
            if !matches!(&job, Job::Volume(_, _) | Job::OutputStatus(_, _, _)) {
                self.busy = false;
                self.message.clear();
                changed = true;
            }
            match job {
                Job::Library(books, errors) => {
                    let selected = self.book().map(|b| b.id.clone());
                    self.covers.clear();
                    for b in &books {
                        if let Some(path) = &b.cover {
                            if let Some(grey) = std::fs::read(path)
                                .ok()
                                .and_then(|v| libra2_ui::face::read_pgm(&v).ok())
                            {
                                self.covers
                                    .insert(b.id.clone(), libra2_ui::face::image(&grey));
                            }
                        }
                    }
                    self.books = books;
                    self.selected =
                        selected.and_then(|id| self.books.iter().position(|b| b.id == id));
                    if !errors.is_empty() {
                        self.message = format!(
                            "{} audio file(s) could not be read. {}",
                            errors.len(),
                            errors[0]
                        );
                    }
                    self.offset = 0;
                }
                Job::Sinks(result) => {
                    self.outputs_inflight = false;
                    match result {
                        Ok(sinks) => {
                            let selected = self
                                .output
                                .and_then(|i| self.outputs.get(i))
                                .map(|s| s.path.clone());
                            self.outputs = sinks;
                            self.output = audio::preferred_sink(
                                &self.outputs,
                                selected.as_deref().or(self.preferred_output.as_deref()),
                            );
                            if self.output.is_some() {
                                self.remember_output();
                                self.refresh_output();
                                if self.pending_play {
                                    self.page = 1;
                                    self.play();
                                }
                            }
                            if self.outputs.is_empty() {
                                self.pending_play = false;
                                self.message="No connected audio output. Connect a speaker or headphones in InkHub’s Bluetooth settings.".into();
                            }
                        }
                        Err(e) => {
                            self.pending_play = false;
                            self.message = e;
                        }
                    }
                }
                Job::Feed(_, result) => match result {
                    Ok(feed) => self.subscribed(feed),
                    Err(e) => self.message = e,
                },
                Job::Discovery(_, result) => match result {
                    Ok(podcasts::Discovery::Feed(feed)) => self.subscribed(feed),
                    Ok(podcasts::Discovery::Shows(shows)) => {
                        if shows.is_empty() {
                            self.message = "No public audio feed found. Try the show’s full name or paste its RSS link. Some shows are exclusive to their service.".into();
                        } else {
                            self.search_results = shows;
                            self.page = 5;
                            self.choices = Choices::Search;
                            self.offset = 0;
                        }
                    }
                    Err(e) => self.message = e,
                },
                Job::Downloaded(result) => match result {
                    Ok(()) => {
                        self.scan();
                        self.page = 3;
                        self.all_episodes = false;
                    }
                    Err(e) => self.message = e,
                },
                Job::Volume(path, result) => {
                    self.volume_inflight = false;
                    if self
                        .output
                        .and_then(|i| self.outputs.get(i))
                        .map(|s| s.path.as_str())
                        == Some(path.as_str())
                    {
                        if let Err(e) = result {
                            self.message = e;
                            changed = true;
                        }
                    }
                    // A user may choose a different output while a write is pending.
                    // The queued value belongs to the current selection, not the old job.
                    if let Some(percent) = self.pending_volume.take() {
                        self.set_volume(percent);
                    } else {
                        self.refresh_output();
                    }
                }
                Job::OutputStatus(path, revision, result) => {
                    self.status_inflight = false;
                    if revision != self.volume_revision {
                        self.refresh_output();
                        continue;
                    }
                    if !self.volume_inflight
                        && self
                            .output
                            .and_then(|i| self.outputs.get(i))
                            .map(|s| s.path.as_str())
                            == Some(path.as_str())
                    {
                        let status = result.unwrap_or(audio::OutputStatus {
                            volume: None,
                            battery: None,
                        });
                        changed |= self.volume != status.volume
                            || self.accessory_battery != status.battery;
                        self.volume = status.volume;
                        self.accessory_battery = status.battery;
                    }
                }
            }
        }
        changed
    }
}
fn sync_rows(win: &ListenWindow, rows: Vec<ListenRow>) {
    let shown = win.get_rows();
    if shown.row_count() != rows.len() {
        win.set_rows(Rc::new(slint::VecModel::from(rows)).into());
    } else {
        for (i, row) in rows.into_iter().enumerate() {
            if shown.row_data(i).as_ref() != Some(&row) {
                shown.set_row_data(i, row)
            }
        }
    }
}
fn draw(
    window: &Rc<MinimalSoftwareWindow>,
    panel: &fb::Framebuffer,
    frame: &mut [Rgb565Pixel],
    w: usize,
    reason: refresh::Reason,
) {
    let refresh = refresh::for_reason(reason);
    slint::platform::update_timers_and_animations();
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
        if refresh.flashes() && !paint.painted() {
            paint.frame(frame, w);
        }
    });
}
pub fn run() {
    if let Err(e) = device() {
        eprintln!("Listen: {e}");
        std::process::exit(1)
    }
}
// Keep Slint's reused pixels unless a geometry change invalidates the surface.
fn prepare_wake_surface(
    window: &MinimalSoftwareWindow, win: &ListenWindow,
    frame: &mut Vec<Rgb565Pixel>, before: (usize, usize), after: (usize, usize),
) {
    if before != after {
        window.set_size(slint::PhysicalSize::new(after.0 as u32, after.1 as u32));
        win.set_surface_w(after.0 as f32);
        win.set_surface_h(after.1 as f32);
        *frame = vec![Rgb565Pixel(0xffff); after.0 * after.1];
    }
}
fn device() -> Result<(), Box<dyn std::error::Error>> {
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = stop as *const () as usize;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(libc::SIGTERM, &sa, std::ptr::null_mut());
        libc::sigaction(libc::SIGINT, &sa, std::ptr::null_mut());
        sa.sa_sigaction = panel_signal as *const () as usize;
        libc::sigaction(libc::SIGUSR1, &sa, std::ptr::null_mut());
        libc::sigaction(libc::SIGUSR2, &sa, std::ptr::null_mut());
    }
    // ROUND 97: Listen takes part in the idle work lock as every other app
    // does through appsleep: held while it works, let go in a quiet wait and
    // while parked. Before the first frame, because drawing is work.
    let mut idle_work = libra2_ui::idlework::Work::from_env()
        .map_err(|e| format!("cannot take part in the idle work lock: {e}"))?;
    let mut panel =
        fb::Framebuffer::open(&std::env::var("LIBRA2_FB").unwrap_or_else(|_| "/dev/fb0".into()))?;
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
    let win = ListenWindow::new()?;
    win.set_surface_w(w as f32);
    win.set_surface_h(h as f32);
    let q: Rc<RefCell<VecDeque<Action>>> = Rc::new(RefCell::new(VecDeque::new()));
    let qq = q.clone();
    win.on_act(move |id| qq.borrow_mut().push_back(Action::Tap(id)));
    let qq = q.clone();
    win.on_seek(move |p| qq.borrow_mut().push_back(Action::Seek(p)));
    let qq = q.clone();
    win.on_volume_set(move |p| qq.borrow_mut().push_back(Action::Volume(p)));
    let qq = q.clone();
    win.on_key(move |i| qq.borrow_mut().push_back(Action::Key(i.max(0) as usize)));
    let mut app = App::new(w as i32, h as i32);
    app.scan();
    app.publish(&win);
    let mut frame = vec![Rgb565Pixel(0xffff); w * h];
    let mut inputs = input::Input::open_watching(input::Watch::WithMedia)?;
    let mut inhibit = input::Inhibit::new();
    inhibit.arm(Instant::now());
    let mut admitted = false;
    let mut cover = power::Cover::open();
    let mut volume_monitor = audio::VolumeMonitor::new();
    let mut media_player = media::MediaPlayer::new();
    draw(&window, &panel, &mut frame, w, refresh::Reason::FirstFrame);
    say!("Listen: open full screen on {w}x{h}");
    while !STOP.load(Ordering::Relaxed) {
        // A paused player owns no power hold: powerd may request sleep for a
        // button, cover or idle timer. Release the framebuffer before telling
        // the launcher it may draw, then keep all app painting parked until
        // the launcher explicitly returns ownership after wake.
        if PARK.swap(false, Ordering::Relaxed) || app.sleep_after {
            app.sleep_after = false;
            app.pause();
            app.save();
            app.sleep_screen(false);
            app.hook.release();
            media_player.update(false);
            RESUME.store(false, Ordering::Relaxed);
            let old_rotation = panel.rotation;
            drop(panel);
            let state = libra2_ui::platform::storage::AppRoots::from_env().app_state(&app.state);
            hold::release_panel(&hold::panel_file(&state), "sleep");
            // The launcher polls the release file; our direct parent is the wrapper.
            say!("Listen: panel released for sleep, playback paused");
            // Parked is doing nothing, so the lock goes until the resume.
            idle_work.wait(true, || {
                while !RESUME.load(Ordering::Relaxed) && !STOP.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(50));
                }
            })?;
            if STOP.load(Ordering::Relaxed) {
                app.worker.close();
                return Ok(());
            }
            PARK.store(false, Ordering::Relaxed);
            panel = fb::Framebuffer::open(
                &std::env::var("LIBRA2_FB").unwrap_or_else(|_| "/dev/fb0".into()),
            )?;
            panel.rotation = if auto {
                orient::read(Path::new(&orient::file_path()))
                    .ok().flatten().map(rotation).unwrap_or(old_rotation)
            } else {
                old_rotation
            };
            let wake_size = panel.logical_size();
            prepare_wake_surface(&window, &win, &mut frame, (w, h), wake_size);
            (w, h) = wake_size;
            app.keyboard.resize(w as i32, h as i32);
            // ReusedBuffer retains unchanged pixels. Keep that buffer when
            // the geometry is unchanged: a repaint request need not cause
            // Slint to rasterise any unchanged content into a fresh buffer.
            // Discard queued sleep/wake input before admitting a fresh touch.
            let _ = inputs.poll();
            let _ = cover.poll();
            inhibit.arm(Instant::now());
            admitted = false;
            app.last_input = Instant::now();
            app.output_check = Instant::now() - Duration::from_secs(15);
            app.publish(&win);
            draw(&window, &panel, &mut frame, w, refresh::Reason::FirstFrame);
            say!("Listen: resumed after sleep, full panel cleaned");
        }
        let selected = app
            .output
            .and_then(|i| app.outputs.get(i))
            .map(|s| s.path.as_str());
        if volume_monitor.poll(selected) {
            // Retain the refresh request if a slider write/status read is in flight.
            app.output_check = Instant::now() - Duration::from_secs(15);
        }
        if app.output_check.elapsed() >= Duration::from_secs(15) {
            app.refresh_output();
        }
        let was_asleep = app.asleep;
        let mut dirty = app.events();
        for key in media_player.keys.try_iter() {
            app.remote(key);
            dirty = true;
        }
        media_player.update(app.playing);
        let old_page = app.page;
        let mut reason = refresh::Reason::InPage;
        for closed in cover.poll() {
            if app.hook.ours() {
                app.sleep_screen(closed);
                dirty = true;
            }
        }
        for event in inputs.poll() {
            let event = orient::through(event, panel.rotation);
            match event {
                input::Event::Power => {
                    if app.hook.ours() {
                        app.sleep_screen(!app.asleep);
                        inhibit.arm(Instant::now());
                        dirty = true
                    }
                }
                input::Event::PageUp { long } | input::Event::PageDown { long } if !app.asleep => {
                    if long {
                        q.borrow_mut().push_back(Action::Tap(1));
                    } else {
                        q.borrow_mut().push_back(Action::Tap(
                            if matches!(event, input::Event::PageUp { .. }) {
                                if app.page == 1 {
                                    8
                                } else {
                                    5
                                }
                            } else if app.page == 1 {
                                9
                            } else {
                                6
                            },
                        ));
                    }
                }
                input::Event::TouchDown { x, y }
                | input::Event::TouchMove { x, y }
                | input::Event::TouchUp { x, y }
                    if !app.asleep =>
                {
                    let down = matches!(event, input::Event::TouchDown { .. });
                    if down {
                        admitted = inhibit.accepts(Instant::now());
                    }
                    if !admitted {
                        continue;
                    }
                    app.last_input = Instant::now();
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
                        window.dispatch_event(WindowEvent::PointerMoved { position });
                        window.dispatch_event(WindowEvent::PointerPressed {
                            position,
                            button: PointerEventButton::Left,
                        });
                    } else if matches!(event, input::Event::TouchUp { .. }) {
                        window.dispatch_event(WindowEvent::PointerReleased {
                            position,
                            button: PointerEventButton::Left,
                        });
                        window.dispatch_event(WindowEvent::PointerExited);
                        dirty = true;
                    } else {
                        window.dispatch_event(WindowEvent::PointerMoved { position });
                        dirty |= win.get_dragging() || win.get_volume_dragging();
                    }
                }
                _ => {}
            }
        }
        for key in inputs.take_media_keys() {
            app.remote(key);
            dirty = true;
        }
        let acts: Vec<_> = q.borrow_mut().drain(..).collect();
        let mut close = false;
        for act in acts {
            dirty = true;
            match act {
                Action::Tap(id) => close |= app.act(id, &win),
                Action::Volume(p) => app.set_volume((p.clamp(0., 1.) * 100.).round() as u32),
                Action::Seek(p) => {
                    if let Some(b) = app.book() {
                        let ci = b
                            .chapters
                            .iter()
                            .rposition(|c| c.start <= app.position.seconds)
                            .unwrap_or(0);
                        let start = b.chapters[ci].start;
                        let end = b
                            .chapters
                            .get(ci + 1)
                            .map(|c| c.start)
                            .unwrap_or(b.duration);
                        app.seek(start + p.clamp(0., 1.) as f64 * (end - start));
                    }
                }
                Action::Key(i) => {
                    let emit = app.keyboard.press(i);
                    keyboard::dispatch(win.window(), &emit);
                }
            }
        }
        if close {
            break;
        }
        if app.sleep_after {
            continue;
        }
        if auto && !app.asleep {
            if let Ok(Some(o)) = orient::read(Path::new(&orient::file_path())) {
                let want = rotation(o);
                if want != panel.rotation {
                    panel.rotation = want;
                    (w, h) = panel.logical_size();
                    window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
                    win.set_surface_w(w as f32);
                    win.set_surface_h(h as f32);
                    app.keyboard.resize(w as i32, h as i32);
                    frame = vec![Rgb565Pixel(0xffff); w * h];
                    dirty = true;
                    reason = refresh::Reason::Orientation;
                }
            }
        }
        if app.playing && !app.asleep && app.last_input.elapsed() >= Duration::from_secs(60) {
            // Read the user's configured idle time; development's "never" remains untouched.
            if let Some(minutes) = idle_minutes(
                &std::fs::read_to_string("/mnt/onboard/libra2-linux/power.conf")
                    .unwrap_or_default(),
            ) {
                if app.last_input.elapsed() >= Duration::from_secs(minutes * 60) {
                    app.sleep_screen(true);
                    dirty = true;
                }
            }
        }
        if old_page != app.page || was_asleep != app.asleep {
            reason = refresh::Reason::ScreenChange;
        }
        if dirty && (!app.asleep || !was_asleep) {
            app.publish(&win);
            if win.get_page() == 4 && win.get_message().is_empty() {
                let mut zones = twotone::Zones::new(twotone::shipped());
                let h = frame.len()/w;
                let top = (win.get_keyboard_top() as usize + 1).min(h);
                zones.add((0,top,w,h-top));
                zones.add((64,330,w.saturating_sub(128),100));
                libra2_ui::typing::draw(&window,&panel,&mut frame,w,
                    refresh::for_reason(reason),&zones,twotone::Ink::Normal);
            } else {
                draw(&window, &panel, &mut frame, w, reason);
            }
        }
        let mut wake_fds = cover.fds();
        wake_fds.extend(volume_monitor.fd());
        let dragging = win.get_dragging() || win.get_volume_dragging();
        let wait = next_wait(dragging, app.playing || app.busy, auto);
        // Round 97: playing, a job in hand or a finger dragging keeps the
        // device awake; otherwise Listen waits quietly and it may sleep
        // behind the screen. (Playing holds the nosuspend hook as well.)
        idle_work.wait(wait.quiet && libra2_ui::appsleep::slint_quiet(&window), || {
            inputs.wait(&wake_fds, wait.timeout_ms)
        })?;
    }
    app.pause();
    app.worker.close();
    app.events();
    app.save();
    app.hook.release();
    app.sleep_screen(false);
    drop(panel);
    say!("Listen: closed, position saved");
    Ok(())
}
fn idle_minutes(text: &str) -> Option<u64> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == "idle_minutes")
        .and_then(|(_, v)| v.trim().parse::<u64>().ok())
        .filter(|m| *m > 0)
}
fn rotation(o: orient::Orientation) -> fb::Rotation {
    o.app_rotation()
}
#[cfg(test)]
mod tests {
    #[test]
    fn wake_keeps_the_rendered_player_when_geometry_is_unchanged() {
        use super::*;
        let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
        slint::platform::set_platform(Box::new(Display {
            window: window.clone(), start: Instant::now(),
        })).unwrap();
        window.set_size(slint::PhysicalSize::new(1264, 1680));
        let win = ListenWindow::new().unwrap();
        win.set_surface_w(1264.);
        win.set_surface_h(1680.);
        win.show().unwrap();
        let mut frame = vec![Rgb565Pixel(0xffff); 1264 * 1680];
        window.draw_if_needed(|r| { r.render(&mut frame, 1264); });
        let before: Vec<_> = frame.iter().map(|p| p.0).collect();
        assert!(before.iter().any(|p| *p != 0xffff), "fixture must render real content");
        prepare_wake_surface(&window, &win, &mut frame, (1264, 1680), (1264, 1680));
        window.request_redraw();
        window.draw_if_needed(|r| { r.render(&mut frame, 1264); });
        assert_eq!(before, frame.iter().map(|p| p.0).collect::<Vec<_>>(),
            "a full wake blit must contain the player even when Slint has no dirty content");
        prepare_wake_surface(&window, &win, &mut frame, (1264, 1680), (1680, 1264));
        window.request_redraw();
        window.draw_if_needed(|r| { r.render(&mut frame, 1680); });
        assert!(frame.iter().any(|p| p.0 != 0xffff),
            "a wake in a different orientation must also render content");
    }

    use super::*;
    #[test]
    fn development_timers_stay_off() {
        assert_eq!(
            idle_minutes("idle_minutes = never\npower_off_minutes = never"),
            None
        );
        assert_eq!(idle_minutes("idle_minutes = 5"), Some(5));
        assert_eq!(idle_minutes("idle_minutes = 0"), None);
    }
}

/// Render the actual Slint component and hit its controls without a framebuffer.
#[cfg(feature = "harness")]
pub fn preview(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Display {
        window: window.clone(),
        start: Instant::now(),
    }))?;
    let win = ListenWindow::new()?;
    win.show()?;
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    win.on_act(move |i| s.borrow_mut().push(i));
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
    let seeks = Rc::new(RefCell::new(Vec::<f32>::new()));
    let volumes = Rc::new(RefCell::new(Vec::<f32>::new()));
    let queue = seeks.clone();
    win.on_seek(move |p| queue.borrow_mut().push(p));
    let queue = volumes.clone();
    win.on_volume_set(move |p| queue.borrow_mut().push(p));
    for (w, h) in [(1264, 1680), (1680, 1264)] {
        window.set_size(slint::PhysicalSize::new(w, h));
        win.set_surface_w(w as f32);
        win.set_surface_h(h as f32);
        let mut app = App::new(w as i32, h as i32);
        for (title, author) in [
            ("The Wealth of Nations", "Adam Smith"),
            ("Jane Eyre", "Charlotte Brontë"),
            ("Father Goriot", "Honoré de Balzac"),
        ] {
            let chapters:Vec<_>=(0..36).map(|i|serde_json::json!({"start_time":i*2500,"tags":{"title":format!("Chapter {}",i+1)}})).collect();
            app.books.push(library::from_metadata(vec![(PathBuf::from(format!("/sample/{title}.m4b")),serde_json::json!({"format":{"duration":"90000","tags":{"title":title,"artist":author}},"chapters":chapters}))],false).unwrap());
        }
        app.selected = Some(0);
        app.books.push(library::from_metadata(vec![(PathBuf::from("/sample/42be21060b9b849b.mp3"),
            serde_json::json!({"format":{"duration":"2245","tags":{"title":"The tech that made a 2-hour marathon possible","artist":"The Vergecast"}}}))], true).unwrap());
        app.position.seconds = 6122.;
        app.playing = true;
        app.outputs.push(audio::Sink {
            path: "/sample".into(),
            name: "UE Wonderboom 2".into(),
            rate: 48000,
            channels: 2,
        });
        app.output = Some(0);
        app.volume = Some(65);
        app.accessory_battery = Some(80);
        app.search_results = vec![podcasts::Show {
            title: "The Vergecast".into(),
            publisher: "The Verge".into(),
            feed_url: "https://feeds.megaphone.fm/vergecast".into(),
        }];
        for (page, choice, name) in [
            (0, Choices::None, "library"),
            (3, Choices::None, "podcasts"),
            (1, Choices::None, "player"),
            (1, Choices::None, "episode"),
            (2, Choices::None, "chapters"),
            (5, Choices::Speed, "speed"),
            (5, Choices::Timer, "timer"),
            (5, Choices::Output, "output"),
            (4, Choices::None, "feed"),
            (4, Choices::None, "feed-busy"),
            (4, Choices::None, "feed-error"),
            (5, Choices::Search, "search"),
        ] {
            app.page = page;
            app.selected = Some(if name == "episode" { 3 } else { 0 });
            app.position.seconds = if name == "episode" { 80. } else { 6122. };
            app.choices = choice;
            app.offset = 0;
            app.busy = name == "feed-busy";
            app.message = match name {
                "feed-busy" => "Finding podcast…",
                "feed-error" => "This is not a podcast feed. Search by show name, or paste an Apple Podcasts, Spotify show or RSS link.",
                _ => "",
            }.into();
            app.publish(&win);
            slint::platform::update_timers_and_animations();
            let mut pixels = vec![Rgb565Pixel(0xffff); w as usize * h as usize];
            window.request_redraw();
            window.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, w as usize);
            });
            let grey = libra2_ui::png::from_frame(pixels.iter().map(|p| p.0), false);
            std::fs::write(
                dir.join(format!("{w}-{name}.png")),
                libra2_ui::png::grey(&grey, w as usize, h as usize)?,
            )?;
            tap(90., 70., 1);
            if page == 0 {
                tap(120., 280., 3);
                tap(500., 280., 4);
                tap(450., 460., 1000);
            }
            if page == 3 {
                tap(250., 385., 24);
                tap(w as f32 - 250., 385., 23);
                tap(w as f32 - 150., 70., 2);
            }
            if page == 1 {
                let (ph, pw) = (h as f32 - 266., w as f32 - 128.);
                let landscape = w > h;
                let (cx, cy, cw, ch) = if landscape {
                    (64. + pw * 0.4, 242., pw * 0.6, ph)
                } else {
                    (64., 242. + ph * 0.45, pw, ph * 0.55)
                };
                tap(cx + cw / 2., cy + ch * 0.39 + 60., 7);
                tap(cx + cw * 0.14, cy + ch * 0.39 + 60., 8);
                tap(cx + cw * 0.86, cy + ch * 0.39 + 60., 9);
                tap(cx + cw * 0.15, cy + ch * 0.62 + 48., 10);
                if name == "episode" {
                    assert!(!win.get_chaptered());
                    assert!(win.get_chapter().is_empty() && win.get_chapter_count().is_empty());
                    let position = slint::LogicalPosition::new(cx + cw * 0.5, cy + ch * 0.62 + 48.);
                    seen.borrow_mut().clear();
                    window.dispatch_event(WindowEvent::PointerPressed {
                        position,
                        button: PointerEventButton::Left,
                    });
                    window.dispatch_event(WindowEvent::PointerReleased {
                        position,
                        button: PointerEventButton::Left,
                    });
                    assert!(
                        seen.borrow().is_empty(),
                        "chapterless episode has no chapter control"
                    );
                } else {
                    tap(cx + cw * 0.50, cy + ch * 0.62 + 48., 11);
                }
                tap(cx + cw * 0.85, cy + ch * 0.62 + 48., 12);
                tap(cx + 100., cy + ch - 40., 13);
                for (left, width, y, queue, is_volume) in [
                    (cx + 32., cw - 64., cy + ch * 0.22, seeks.clone(), false),
                    (cx + 230., cw - 350., cy + ch - 134., volumes.clone(), true),
                ] {
                    queue.borrow_mut().clear();
                    let start = slint::LogicalPosition::new(left + width * 0.2, y);
                    let end = slint::LogicalPosition::new(left + width * 0.8, y);
                    window.dispatch_event(WindowEvent::PointerPressed {
                        position: start,
                        button: PointerEventButton::Left,
                    });
                    window.dispatch_event(WindowEvent::PointerMoved { position: end });
                    assert!(
                        queue.borrow().is_empty(),
                        "drag should commit only on release"
                    );
                    assert!(
                        (if is_volume {
                            win.get_volume_preview()
                        } else {
                            win.get_drag_progress()
                        } - 0.8)
                            .abs()
                            < 0.01
                    );
                    window.dispatch_event(WindowEvent::PointerReleased {
                        position: end,
                        button: PointerEventButton::Left,
                    });
                    assert_eq!(queue.borrow().len(), 1);
                    assert!((queue.borrow()[0] - 0.8).abs() < 0.01);
                    assert!(!win.get_dragging() && !win.get_volume_dragging());
                }
            }
        }
    }
    println!("Listen: actual-screen previews and control taps passed");
    Ok(())
}

/// The next wait, and whether the device may sleep behind the player during it
/// (round 97). A finger dragging, a book playing or a job in hand is work. A
/// paused player waits quietly, polling the rotation if it follows it.
fn next_wait(dragging: bool, working: bool, auto: bool) -> libra2_ui::appsleep::Wait {
    use libra2_ui::appsleep::Wait;
    if dragging {
        Wait::busy(50)
    } else if working {
        Wait::busy(500)
    } else if auto {
        Wait::quiet(500)
    } else {
        Wait::quiet(2000)
    }
}

#[cfg(test)]
mod round97_tests {
    use super::*;
    use libra2_ui::appsleep::Wait;

    #[test]
    fn playing_keeps_the_device_awake_and_a_paused_player_does_not() {
        assert_eq!(next_wait(true, false, false), Wait::busy(50));
        assert_eq!(next_wait(false, true, true), Wait::busy(500));
        assert_eq!(next_wait(false, false, true), Wait::quiet(500));
        assert_eq!(next_wait(false, false, false), Wait::quiet(2000));
    }
}

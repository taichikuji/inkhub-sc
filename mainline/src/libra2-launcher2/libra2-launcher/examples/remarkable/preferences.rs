//! Shared durable preferences for the reMarkable session and its child apps.
use std::{cell::{Cell, RefCell}, path::Path, rc::Rc};
use libra2_launcher::{Appearance, MainWindow};
use libra2_ui::{clock, prefs::{self, HomePrefs, Store}};
use slint::ComponentHandle;

pub struct Preferences {
    store: Store,
    pub home: RefCell<HomePrefs>,
    pub changed: Cell<bool>,
    time: RefCell<clock::Page>,
    built: Option<i64>,
    jobs: RefCell<super::clock_jobs::Jobs>,
}
impl Preferences {
    pub fn clock_working(&self) -> bool { self.jobs.borrow().working() }
    pub fn poll_clock(&self, ui: &MainWindow) {
        let changed = self.jobs.borrow_mut().poll(&mut self.time.borrow_mut());
        if changed { self.clock(ui, now()); }
    }

    pub fn reload(&self, ui: &MainWindow) {
        *self.home.borrow_mut() = self.store.load();
        self.publish(ui);
        self.changed.set(true);
    }
    pub fn save(&self, ui: &MainWindow) {
        self.store.save(&self.home.borrow());
        self.publish(ui);
        self.changed.set(true);
    }
    fn publish(&self, ui: &MainWindow) {
        let home = self.home.borrow();
        ui.global::<Appearance>().set_dark(home.dark_mode);
        ui.set_show_battery_percentage(home.show_battery_percentage);
        ui.set_covers_full_screen(home.covers_full_screen);
        ui.set_sleep_without_text(home.sleep_without_text);
        ui.set_sleep_my_images(home.sleep_my_images);
        ui.set_app_tile_style(home.app_tiles.as_str().into());
        ui.set_app_tile_options(model(&prefs::TileStyle::titles()));
        ui.set_app_tile_current(home.app_tiles.index());
        ui.set_home_carousel(home.home_layout.is_carousel());
        ui.set_home_carousel_wide(home.home_layout == prefs::Layout::Wide);
        ui.set_home_layout_options(model(&prefs::Layout::titles()));
        ui.set_home_layout_current(home.home_layout.index());
        ui.set_stats_card_options(model(&prefs::StatsCard::titles()));
        ui.set_stats_card_current(home.stats_card.index());
    }
    pub fn offset(&self, now: i64) -> i64 {
        let mut page = clock::Page::new();
        page.chosen = self.home.borrow().zone.clone();
        page.offset(now) as i64
    }
    pub fn clock(&self, ui: &MainWindow, now: i64) {
        let mut page=self.time.borrow_mut();
        let home=self.home.borrow();
        page.chosen=home.zone.clone(); page.twenty_four=home.twenty_four;
        libra2_launcher::clock::publish(ui,&page,now,self.built);
        // Keep the complete year visible between the date stepper buttons.
        let date = clock::short_date_text(&page.set.civil());
        let compact = date.split_whitespace().enumerate().map(|(i, part)| {
            if i == 1 { part.chars().take(3).collect::<String>() } else { part.to_string() }
        }).collect::<Vec<_>>().join(" ");
        ui.set_set_date(compact.into());
    }
}
fn model(names: &[&str]) -> slint::ModelRc<slint::SharedString> {
    slint::ModelRc::new(slint::VecModel::from(names.iter().map(|s| (*s).into()).collect::<Vec<_>>()))
}
pub fn attach(ui: &MainWindow) -> Rc<Preferences> {
    let store = Store::open(Path::new("/mnt/onboard"), Path::new(prefs::MOUNTS));
    let state = Rc::new(Preferences { home: RefCell::new(store.load()), store, changed: Cell::new(true), time: RefCell::new(clock::Page::new()),
        jobs: RefCell::new(super::clock_jobs::Jobs::default()),
        built: std::env::var("LIBRA2_BUILD_EPOCH").ok().and_then(|s|s.parse().ok()) });
    { let s=state.clone(); let w=ui.as_weak();ui.on_covers_full_screen_toggled(move || {
        if let Some(ui)=w.upgrade() {s.home.borrow_mut().covers_full_screen=ui.get_covers_full_screen();s.save(&ui);}
    }); }
    { let s=state.clone(); let w=ui.as_weak();ui.on_sleep_without_text_toggled(move || {
        if let Some(ui)=w.upgrade() {s.home.borrow_mut().sleep_without_text=ui.get_sleep_without_text();s.save(&ui);}
    }); }
    { let s=state.clone(); let w=ui.as_weak();ui.on_sleep_my_images_toggled(move || {
        if let Some(ui)=w.upgrade() {s.home.borrow_mut().sleep_my_images=ui.get_sleep_my_images();s.save(&ui);}
    }); }
    { let s=state.clone(); let w=ui.as_weak();ui.on_library_view_picked(move |choice| {
        if let Some(ui)=w.upgrade() {s.home.borrow_mut().library_view=if choice==1 {"cover"} else {"list"}.into();s.save(&ui);}
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_dark_picked(move |on| {
        if let Some(ui)=w.upgrade() { s.home.borrow_mut().dark_mode=on; s.save(&ui); }
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_show_battery_percentage_toggled(move || {
        if let Some(ui)=w.upgrade() { s.home.borrow_mut().show_battery_percentage=ui.get_show_battery_percentage(); s.save(&ui); }
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_app_tile_picked(move |name| {
        if let (Some(ui),Some(value))=(w.upgrade(),prefs::TileStyle::of_title(&name)) {
            s.home.borrow_mut().app_tiles=value; s.save(&ui);
        }
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_home_layout_picked(move |name| {
        if let (Some(ui),Some(value))=(w.upgrade(),prefs::Layout::of_title(&name)) {
            s.home.borrow_mut().home_layout=value; s.save(&ui);
        }
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_stats_card_picked(move |name| {
        if let (Some(ui),Some(value))=(w.upgrade(),prefs::StatsCard::of_title(&name)) {
            s.home.borrow_mut().stats_card=value; s.save(&ui);
        }
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_home_card_picked(move |slot,choice| {
        let card=usize::try_from(choice).ok().and_then(|i|prefs::Card::ALL.get(i).copied());
        if let (Some(ui),Some(card),Ok(slot))=(w.upgrade(),card,usize::try_from(slot)) {
            if slot<2 { s.home.borrow_mut().cards[slot]=card; s.save(&ui); }
        }
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_time_open_zones(move || {
        if let Some(ui)=w.upgrade() { s.time.borrow_mut().open_zones(); s.clock(&ui,now()); ui.set_screen("time-zone".into()); }
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_zone_picked(move |index| {
        if let Some(ui)=w.upgrade() {
            let chosen={ let mut page=s.time.borrow_mut();
                if index >= 0 && page.picked(index as usize) { Some(page.chosen.clone()) } else { None }
            };
            if let Some(zone)=chosen { s.home.borrow_mut().zone=zone; s.save(&ui); ui.set_screen("time".into()); }
            s.clock(&ui,now());
        }
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_zone_turned(move |page| {
        if let Some(ui)=w.upgrade() { s.time.borrow_mut().go_to(page.max(0) as usize); s.clock(&ui,now()); }
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_zone_back(move || {
        if let Some(ui)=w.upgrade() { if !s.time.borrow_mut().back() { if ui.get_setup_step()>=0 {ui.invoke_setup_back();} else {ui.set_screen("time".into());} } s.clock(&ui,now()); }
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_time_24_toggled(move || {
        if let Some(ui)=w.upgrade() { s.home.borrow_mut().twenty_four=ui.get_time_24(); s.save(&ui); s.clock(&ui,now()); }
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_time_open_set(move || {
        if let Some(ui)=w.upgrade() {
            s.clock(&ui, now());
            { let mut page=s.time.borrow_mut();
              let stamp=if clock::trusted(now(),s.built) { now() } else { s.built.unwrap_or(now()) };
              page.set=clock::Set::from(page.local(stamp)); page.notice.clear(); }
            ui.set_screen("time-set".into()); s.clock(&ui,now());
        }
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_time_stepped(move |field,by| {
        if let Some(ui)=w.upgrade() {
            { let mut page=s.time.borrow_mut(); if page.setting() { return; }
              let by=i64::from(by.clamp(-1,1));
              match field.as_str() { "day"=>page.set.step_day(by), "hour"=>page.set.step_hour(by), "minute"=>page.set.step_minute(by), _=>return } }
            s.clock(&ui,now());
        }
    }); }
    { let s=state.clone(); let w=ui.as_weak(); ui.on_time_set_commit(move || {
        if let Some(ui)=w.upgrade() {
            { let mut page=s.time.borrow_mut(); if page.setting() { return; }
              let offset=page.offset(page.set.utc(page.offset(now())));
              let utc=page.set.utc(offset);
              s.jobs.borrow_mut().start(&mut page,clock::Job::SetTime(clock::date_argument(utc))); }
            s.clock(&ui,now());
        }
    }); }
    state.publish(ui);
    state.clock(ui,now());
    state
}
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64
}

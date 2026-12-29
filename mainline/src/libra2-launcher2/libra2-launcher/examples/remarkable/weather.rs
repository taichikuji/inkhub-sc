//! Weather uses private caches and bounded, awake-only helper requests.
use std::{cell::RefCell, path::{Path, PathBuf}, process::Command, rc::Rc,
    sync::mpsc::{self, Receiver}, time::{Duration, Instant}};
use libra2_launcher::{weather::{self, Hit, Place, Store}, MainWindow};
use slint::ComponentHandle;
use super::preferences::{self, Preferences};

#[derive(Clone, Copy)]
enum Job { Search, Forecast }
type Reply = (bool, String, String);

// A response for one town must never be labelled as another town after a
// failed fetch. Coordinates, not a display name, own the forecast cache.
fn forecast_dir(root: &Path, place: &Place) -> PathBuf {
    root.join("cache/weather").join(format!("{}_{}",weather::fmt_coord(place.lat),weather::fmt_coord(place.lon)))
}

pub struct Weather {
    root: PathBuf,
    preferences: Rc<Preferences>,
    hits: Vec<Hit>,
    notice: String,
    pending: Option<(Job, Receiver<Reply>)>,
    checked: Option<i64>,
    published: Instant,
    changed: bool,
}
impl Weather {
    pub fn take_changed(&mut self) -> bool { std::mem::take(&mut self.changed) }
    pub fn working(&self) -> bool { self.pending.is_some() }
    fn search_store(&self) -> Store { Store::at(self.root.join("cache/weather/search")) }
    fn ask(&mut self, job: Job, query: &str) {
        if self.working() { return; }
        let mut command=Command::new(self.root.join("bin/remarkable-weather"));
        let cache=match job {
            Job::Search=> { command.args(["geocode",query]); self.root.join("cache/weather/search") },
            Job::Forecast=> {
                let Some(place)=self.preferences.home.borrow().place.clone() else { return; };
                command.arg("fetch"); forecast_dir(&self.root,&place)
            }
        };
        command.env("LIBRA2_WEATHER_STATE",cache);
        let (tx,rx)=mpsc::channel();
        self.pending=Some((job,rx));
        std::thread::spawn(move || {
            let result=super::sharing::run_command(command,Duration::from_secs(25))
                .unwrap_or_else(|e|(false,String::new(),e.to_string()));
            let _=tx.send(result);
        });
        self.checked=Some(preferences::now());
    }
    fn publish(&mut self, ui: &MainWindow) {
        let now=preferences::now();
        let home=self.preferences.home.borrow();
        let state=match home.place.clone() {
            Some(place)=>Store::at(forecast_dir(&self.root,&place)).state(Some(place),now),
            None=>weather::State::NoLocation,
        };
        let built=std::env::var("LIBRA2_BUILD_EPOCH").ok().and_then(|v|v.parse().ok());
        weather::publish(ui,&state,home.units,&self.hits,&self.notice,now,built);
        self.changed=true;
        self.published=Instant::now();
    }
    pub fn poll(&mut self, ui: &MainWindow, touching: bool) {
        let reply=self.pending.as_ref().and_then(|(job,rx)|match rx.try_recv() {
            Ok(reply)=>Some((*job,reply)),
            Err(mpsc::TryRecvError::Disconnected)=>Some((*job,(false,String::new(),String::new()))),
            Err(mpsc::TryRecvError::Empty)=>None,
        });
        if let Some((job,(ok,_,err)))=reply {
            self.pending=None;
            if !ok { eprintln!("remarkable-weather: {err}"); }
            self.notice=match job {
                Job::Search=> {
                    self.hits=if ok {self.search_store().geocoding(preferences::now()).map(|(hits,_)|hits).unwrap_or_default()} else {Vec::new()};
                    if !ok {"Could not search. Check Wi-Fi and try again.".into()}
                    else if self.hits.is_empty() {"No places found. Try a nearby town.".into()}
                    else {String::new()}
                },
                Job::Forecast=>if ok {String::new()} else {"Could not update the forecast. Check Wi-Fi.".into()},
            };
            self.publish(ui);
        }
        // No background daemon or wake alarm. The helper checks the route and
        // never powers the radio on. At most one update per half hour awake.
        if !touching && !self.working() && self.preferences.home.borrow().place.is_some()
            && refresh_due(preferences::now(),self.checked) {
            self.ask(Job::Forecast,"");
        }
        if !touching && self.published.elapsed()>=Duration::from_secs(60) { self.publish(ui); }
    }
}

fn refresh_due(now: i64, checked: Option<i64>) -> bool {
    checked.is_none_or(|last|now < last || now.saturating_sub(last)>=1800)
}

pub fn attach(ui: &MainWindow, root: &Path, preferences: Rc<Preferences>) -> Rc<RefCell<Weather>> {
    let now=preferences::now();
    let checked=preferences.home.borrow().place.as_ref()
        .and_then(|p|Store::at(forecast_dir(root,p)).read(now))
        .and_then(|(_,age)|match age {weather::Age::Seconds(age)=>Some(now.saturating_sub(age)),_=>None});
    let state=Rc::new(RefCell::new(Weather {root:root.into(),preferences,hits:Vec::new(),notice:String::new(),
        pending:None,checked,published:Instant::now(),changed:true}));
    {let s=state.clone();let w=ui.as_weak();ui.on_weather_ask_place(move || {
        if let Some(ui)=w.upgrade() {
            if s.borrow().working() {return;}
            ui.set_place_text("".into());ui.set_place_open(true);
        }
    });}
    {let w=ui.as_weak();ui.on_place_cancelled(move || if let Some(ui)=w.upgrade() {ui.set_place_open(false);});}
    {let s=state.clone();let w=ui.as_weak();ui.on_place_committed(move || {
        let Some(ui)=w.upgrade() else {return};
        let mut s=s.borrow_mut();if s.working() {return;}
        ui.set_place_open(false);s.hits.clear();s.search_store().clear_geocoding();
        let query=ui.get_place_text().trim().to_string();
        if query.is_empty() {s.notice="Type the name of a town to search for it.".into();}
        else {s.notice=format!("Looking for {query}.");s.ask(Job::Search,&query);}
        s.publish(&ui);
    });}
    {let s=state.clone();let w=ui.as_weak();ui.on_weather_picked(move |index| {
        let Some(ui)=w.upgrade() else {return};let mut s=s.borrow_mut();
        if s.working() {return;}
        let Some(hit)=usize::try_from(index).ok().and_then(|i|s.hits.get(i)).cloned() else {return};
        s.preferences.home.borrow_mut().place=Some(hit.place());s.preferences.save(&ui);
        s.hits.clear();s.search_store().clear_geocoding();s.notice="Updating forecast.".into();
        s.ask(Job::Forecast,"");s.publish(&ui);ui.set_screen("weather".into());
    });}
    {let s=state.clone();let w=ui.as_weak();ui.on_weather_units_toggled(move || {
        let Some(ui)=w.upgrade() else {return};let mut s=s.borrow_mut();
        {let mut home=s.preferences.home.borrow_mut();home.units=home.units.other();}
        s.preferences.save(&ui);s.publish(&ui);
    });}
    state.borrow_mut().publish(ui);state
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refresh_timing_includes_sleep_and_clock_changes() {
        assert!(!refresh_due(2799,Some(1000)));
        assert!(refresh_due(2800,Some(1000)));
        assert!(refresh_due(999,Some(1000)));
        assert!(refresh_due(1000,None));
    }
    #[test]
    fn forecasts_cannot_cross_locations_or_escape_the_cache() {
        let root=Path::new("/private/inkhub");
        let a=Place{name:"../town".into(),lat:51.5,lon:-0.12};
        let b=Place{name:a.name.clone(),lat:-51.5,lon:0.12};
        assert_ne!(forecast_dir(root,&a),forecast_dir(root,&b));
        assert!(forecast_dir(root,&a).starts_with(root.join("cache/weather")));
        let renamed=Place{name:"renamed".into(),..a.clone()};
        assert_eq!(forecast_dir(root,&a),forecast_dir(root,&renamed));
    }
}

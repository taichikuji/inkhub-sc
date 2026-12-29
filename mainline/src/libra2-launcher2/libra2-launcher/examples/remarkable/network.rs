//! Stock NetworkManager adapter for the reMarkable development session.
use std::{cell::RefCell, collections::{BTreeMap, BTreeSet}, io::Write, process::{Command, Stdio}, rc::Rc,
    sync::mpsc::{self, Receiver}, time::{Duration, Instant}};
use slint::ComponentHandle;
use libra2_launcher::{MainWindow, NetEntry};

#[derive(Clone, Default)]
struct Network { name: String, signal: i32, secure: bool, connected: bool }
#[derive(Clone, Default)]
struct State { enabled: bool, networks: Vec<Network>, saved: Vec<(String, String)> }
enum Job { Poll, Scan, Saved, Forget(Vec<String>), Switch(bool), Disconnect, Join(String, Option<String>, bool) }
struct Reply { state: Result<State, String>, fault: Option<String>, joined: bool, login: Option<String>, resort: bool }
pub struct Radio { state: State, pending: Option<Receiver<Reply>>, queued: Option<Job>, checked: Instant, settle_until: Instant, selected: BTreeSet<String>, link: Option<String> }

/// What the kernel says about the radio, with no process and no D-Bus.
///
/// THE PASSIVE POLL ASKED NETWORKMANAGER EVERY FIFTEEN SECONDS (until 23
/// September 2026): three nmcli runs a tick, each a fork, a D-Bus round trip
/// through dbus-daemon and NetworkManager, and on the Paper Pure a CPU step
/// to 1.7 GHz that holds the SoC in its high power mode. Measured awake on
/// that tablet, dbus-daemon and NetworkManager were the top CPU users at idle,
/// mostly answering these. The status icon only needs to know when something
/// changed, and the kernel says that for free: wlan0's operstate and carrier,
/// and the wlan rfkill switches. NetworkManager is asked when this changes,
/// and on its old schedule while a Wi-Fi screen is open.
fn link_fingerprint(root: &std::path::Path) -> String {
    let read = |p: &std::path::Path| std::fs::read_to_string(p).map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "-".into());
    let net = root.join("sys/class/net/wlan0");
    let mut print = format!("{}/{}", read(&net.join("operstate")), read(&net.join("carrier")));
    let mut switches: Vec<String> = std::fs::read_dir(root.join("sys/class/rfkill")).into_iter().flatten()
        .flatten().map(|entry| entry.path())
        .filter(|path| read(&path.join("type")) == "wlan")
        .map(|path| format!("{}{}", read(&path.join("soft")), read(&path.join("hard"))))
        .collect();
    switches.sort();
    for switch in switches { print.push(' '); print.push_str(&switch); }
    print
}

/// Does this pass ask NetworkManager? Always while a Wi-Fi screen is open or
/// a request of ours is settling; otherwise only when the kernel's picture
/// of the link moved since the last answer.
fn ask_network_manager(watching: bool, link_now: &str, link_then: Option<&str>) -> bool {
    watching || link_then != Some(link_now)
}

fn fields(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()]; let mut escaped = false;
    for c in line.chars() {
        if escaped { fields.last_mut().unwrap().push(c); escaped = false; }
        else if c == '\\' { escaped = true; }
        else if c == ':' { fields.push(String::new()); }
        else { fields.last_mut().unwrap().push(c); }
    }
    if escaped { fields.last_mut().unwrap().push('\\'); }
    fields
}
fn networks(text: &str) -> Vec<Network> {
    let mut by_name = BTreeMap::<String, Network>::new();
    for line in text.lines() {
        let f = fields(line);
        if f.len() != 4 || f[1].is_empty() { continue; }
        let Ok(signal) = f[2].parse::<i32>() else { continue; };
        let n = Network { name: f[1].clone(), signal: signal.clamp(0, 100),
            secure: !f[3].is_empty() && f[3] != "--", connected: f[0] == "*" };
        match by_name.get_mut(&n.name) {
            Some(old) if n.connected || (!old.connected && n.signal > old.signal) => *old = n,
            None => { by_name.insert(n.name.clone(), n); },
            _ => (),
        }
    }
    let mut rows: Vec<_> = by_name.into_values().collect();
    rows.sort_by(|a,b| b.connected.cmp(&a.connected).then(b.signal.cmp(&a.signal)).then(a.name.cmp(&b.name)));
    rows
}
fn preserve_order(rows: &mut [Network], previous: &[Network]) {
    rows.sort_by_key(|n| previous.iter().position(|old| old.name==n.name).unwrap_or(usize::MAX));
}
/// The locale nmcli runs under, and it is two decisions rather than one.
///
/// LC_MESSAGES STAYS C, because this file parses nmcli's own words: the
/// radio switch reads "enabled" and the connection state reads "100 " at
/// the front of "100 (connected)". A translated nmcli would break both,
/// quietly, on whatever the tablet happened to be set to.
///
/// LC_CTYPE NAMES A UTF-8 LOCALE, and that is the fix for a saved network
/// called "Jus’s iPhone" rendering as "Jus?s iPhone" on the glass. nmcli
/// prints through glib, glib converts its UTF-8 to the locale's charset on
/// the way out, and under LC_ALL=C that charset is ANSI_X3.4-1968: every
/// character above 127 becomes a question mark. It is nmcli's output and
/// not our parsing, and not a missing glyph: the keyfile on the unit holds
/// `id=Jus\342\200\231s iPhone` and `nmcli -g connection.id` answered
/// `Jus?s iPhone` under LC_ALL=C and the real bytes under
/// LC_CTYPE=en_US.UTF-8 (measured on the reMarkable 2, 17 September 2026).
///
/// C.UTF-8 WOULD HAVE BEEN THE PORTABLE ANSWER AND IS NOT COMPILED IN on
/// this rootfs: it was measured answering exactly as C did. en_US.UTF-8 is
/// what /usr/lib/locale carries. A locale that is not there costs nothing
/// - glibc falls back to C and the row reads as it did before this change
/// - so this is a repair with no new way to fail.
const NMCLI_CTYPE: &str = "en_US.UTF-8";

/// nmcli, with that locale and nothing else about it decided here.
fn nmcli(args: &[&str]) -> Command {
    let mut command = Command::new("nmcli");
    // LC_ALL would beat every one of these, so it goes rather than being
    // set: one category cannot be lifted out from under it.
    command.env_remove("LC_ALL").env_remove("LANGUAGE")
        .env("LC_MESSAGES", "C").env("LC_NUMERIC", "C").env("LC_COLLATE", "C")
        .env("LC_CTYPE", NMCLI_CTYPE)
        .args(["--wait", "20", "--colors", "no"])
        .args(args);
    command
}

fn nm(args: &[&str], password: Option<&str>) -> Result<String, String> {
    let mut command = nmcli(&[]);
    if password.is_some() { command.arg("--ask"); }
    let mut child = command.args(args).stdin(if password.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
        .map_err(|_| "Wi-Fi service is unavailable.".to_string())?;
    if let Some(password) = password {
        if let Some(mut input) = child.stdin.take() { let _ = writeln!(input, "{password}"); }
    }
    let output = child.wait_with_output().map_err(|_| "Wi-Fi did not respond.".to_string())?;
    if !output.status.success() { return Err("Could not complete the Wi-Fi request. Check the network and password, then try again.".into()); }
    Ok(String::from_utf8_lossy(&output.stdout).trim().into())
}
fn read_state() -> Result<State, String> {
    let enabled = nm(&["-t", "-f", "WIFI", "general"], None)? == "enabled";
    let rows = if enabled { networks(&nm(&["-t", "--escape", "yes", "-f", "IN-USE,SSID,SIGNAL,SECURITY",
        "device", "wifi", "list", "ifname", "wlan0", "--rescan", "no"], None)?) } else { Vec::new() };
    let connected = enabled && nm(&["-g", "GENERAL.STATE", "device", "show", "wlan0"], None)?
        .starts_with("100 ");
    let rows = rows.into_iter().map(|mut n| { n.connected &= connected; n }).collect();
    Ok(State { enabled, networks: rows, saved: Vec::new() })
}
fn saved_networks() -> Result<Vec<(String, String)>, String> {
    let text=nm(&["-t", "--escape", "yes", "-f", "UUID,TYPE", "connection", "show"], None)?;
    let mut saved=Vec::new();
    for line in text.lines() {
        let f=fields(line);
        if f.len()!=2 || f[1]!="802-11-wireless" { continue; }
        let name=nm(&["-g", "802-11-wireless.ssid", "connection", "show", "uuid", &f[0]], None)?;
        saved.push((f[0].clone(), name));
    }
    saved.sort_by(|a,b| a.1.cmp(&b.1));
    Ok(saved)
}
impl Radio {
    pub fn working(&self) -> bool { self.pending.is_some() || self.queued.is_some() }
    fn ask(&mut self, ui: &MainWindow, job: Job) {
        if self.pending.is_some() {
            if !matches!(job, Job::Poll) { self.queued = Some(job); }
            return;
        }
        let passive = matches!(job, Job::Poll);
        if !passive { self.settle_until=Instant::now()+Duration::from_secs(25); }
        ui.set_wifi_busy(!passive);
        ui.set_wifi_disconnecting(matches!(job, Job::Disconnect));
        ui.set_wifi_connecting(matches!(job, Job::Join(..)));
        ui.set_wifi_joining(matches!(job, Job::Join(..)));
        ui.set_wifi_notice(match &job { Job::Scan => "Scanning…", Job::Disconnect => "Disconnecting…",
            Job::Join(..) => "Connecting…", Job::Switch(true) => "Turning Wi-Fi on…", Job::Switch(false) => "Turning Wi-Fi off…", _ => "" }.into());
        if let Job::Join(name, _, _) = &job { ui.set_wifi_joining_ssid(name.clone().into()); }
        let (send, receive) = mpsc::channel(); self.pending = Some(receive);
        let saved=self.state.saved.clone();
        std::thread::spawn(move || {
            let reload_saved=matches!(job, Job::Saved | Job::Forget(_) | Job::Scan | Job::Join(..));
            let joined = matches!(job, Job::Join(..));
            let resort=matches!(job, Job::Scan);
            let retry_login = match &job { Job::Join(name, None, _) => Some(name.clone()), _ => None };
            let action = match job {
                Job::Poll | Job::Saved => Ok(String::new()),
                Job::Forget(ids) => ids.iter().try_for_each(|id| nm(&["connection", "delete", "uuid", id],None).map(|_| ())).map(|_| String::new()),
                Job::Scan => nm(&["device", "wifi", "list", "ifname", "wlan0", "--rescan", "yes"], None),
                Job::Switch(on) => nm(&["radio", "wifi", if on { "on" } else { "off" }], None),
                Job::Disconnect => nm(&["device", "disconnect", "wlan0"], None),
                Job::Join(name, password, hidden) => nm(&["device", "wifi", "connect", &name, "ifname", "wlan0", "hidden", if hidden { "yes" } else { "no" }], password.as_deref()),
            };
            let fault = action.err();
            let login = if fault.is_some() { retry_login } else { None };
            let state=read_state().and_then(|mut state| {
                state.saved=if reload_saved { saved_networks()? } else { saved };
                Ok(state)
            });
            let _ = send.send(Reply { state, joined: joined && fault.is_none(), fault, login, resort });
        });
    }
    fn publish_saved(&mut self, ui: &MainWindow) {
        self.selected.retain(|id| self.state.saved.iter().any(|(uuid,_)| uuid==id));
        ui.set_wifi_known(slint::ModelRc::new(slint::VecModel::from(self.state.saved.iter().map(|(_,name)|name.clone().into()).collect::<Vec<_>>())));
        ui.set_wifi_ticked(slint::ModelRc::new(slint::VecModel::from(self.state.saved.iter().map(|(id,_)|self.selected.contains(id)).collect::<Vec<_>>())));
        let all=!self.state.saved.is_empty() && self.selected.len()==self.state.saved.len();
        ui.set_wifi_all_ticked(all);
        ui.set_wifi_select_all_label(if all { "Deselect all" } else { "Select all" }.into());
    }
    pub fn poll(&mut self, ui: &MainWindow, pointer_active: bool) {
        if pointer_active { return; }
        if let Some(reply) = self.pending.as_ref().and_then(|r| match r.try_recv() {
            Ok(reply) => Some(reply),
            Err(mpsc::TryRecvError::Disconnected) => Some(Reply { state: Err("Wi-Fi request stopped. Please try again.".into()), fault: None, joined: false, login: None, resort: false }),
            Err(mpsc::TryRecvError::Empty) => None,
        }) {
            self.pending = None; self.checked = Instant::now();
            let fault = match reply.state { Ok(mut state) => {
                if !reply.resort { preserve_order(&mut state.networks, &self.state.networks); }
                self.state = state; reply.fault
            }, Err(error) => Some(error) };
            ui.set_wifi_on(self.state.enabled);
            let active = self.state.networks.iter().find(|n| n.connected);
            ui.set_wifi_connected(active.is_some());
            ui.set_wifi_ssid(active.map(|n| n.name.as_str()).unwrap_or("").into());
            ui.set_wifi_name(ui.get_wifi_ssid());
            ui.set_wifi_bars(active.map(|n| bars(n.signal)).unwrap_or(-1));
            ui.set_networks(slint::ModelRc::new(slint::VecModel::from(self.state.networks.iter().map(|n| NetEntry {
                name: n.name.clone().into(), bars: bars(n.signal), secure: n.secure, connected: n.connected,
                known: n.connected || self.state.saved.iter().any(|(_,name)| name==&n.name),
            }).collect::<Vec<_>>())));
            self.publish_saved(ui);
            ui.set_wifi_busy(false); ui.set_wifi_connecting(false); ui.set_wifi_disconnecting(false);
            ui.set_wifi_joining(false); ui.set_wifi_joining_ssid("".into());
            let notice = fault.unwrap_or_default();
            ui.set_wifi_notice(notice.clone().into()); ui.set_wifi_fault(notice.clone().into());
            if let Some(name) = reply.login {
                if ui.get_screen().starts_with("wifi") || ui.get_open_card() == "wifi" {
                    login(ui, &name, false);
                }
            }
            if ui.get_screen() == "wifi-login" {
                ui.set_wifi_login_notice(notice.into());
                if reply.joined { ui.set_wifi_password("".into()); ui.set_screen("wifi".into()); }
            }
        }
        if self.pending.is_none() {
            if let Some(job)=self.queued.take() { self.ask(ui,job); }
            else if self.checked.elapsed() >= Duration::from_secs(if Instant::now()<self.settle_until { 2 } else { 15 }) {
                let watching = Instant::now() < self.settle_until || ui.get_screen().starts_with("wifi")
                    || ui.get_open_card() == "wifi";
                let link = link_fingerprint(std::path::Path::new("/"));
                if ask_network_manager(watching, &link, self.link.as_deref()) {
                    self.link = Some(link);
                    self.ask(ui, Job::Poll);
                } else {
                    self.checked = Instant::now();
                }
            }
        }
    }
}
fn bars(signal: i32) -> i32 { if signal >= 75 { 3 } else if signal >= 45 { 2 } else if signal >= 15 { 1 } else { 0 } }
fn login(ui: &MainWindow, name: &str, adding: bool) {
    ui.set_open_card("".into()); ui.set_wifi_login_ssid(name.into()); ui.set_wifi_password("".into());
    ui.set_wifi_mask("".into()); ui.set_wifi_adding(adding); ui.set_wifi_show_password(false);
    ui.set_wifi_login_notice("".into()); ui.set_screen("wifi-login".into());
}
pub fn attach(ui: &MainWindow) -> Rc<RefCell<Radio>> {
    let radio = Rc::new(RefCell::new(Radio { state: State::default(), pending: None, queued: None,
        checked: Instant::now() - Duration::from_secs(30), settle_until: Instant::now(), selected: BTreeSet::new(), link: None }));
    ui.set_wifi_idle_label("Never (development)".into());
    { let weak=ui.as_weak(); let r=radio.clone(); ui.on_wifi_changed(move || {
        if let Some(ui)=weak.upgrade() { r.borrow_mut().ask(&ui, Job::Switch(ui.get_wifi_on())); }
    }); }
    { let weak=ui.as_weak(); let r=radio.clone(); ui.on_wifi_join_networks(move || {
        if let Some(ui)=weak.upgrade() { ui.set_screen("wifi-join".into()); r.borrow_mut().ask(&ui, Job::Scan); }
    }); }
    { let weak=ui.as_weak(); let r=radio.clone(); ui.on_wifi_rescan(move || {
        if let Some(ui)=weak.upgrade() { r.borrow_mut().ask(&ui, Job::Scan); }
    }); }
    { let weak=ui.as_weak(); let r=radio.clone(); ui.on_wifi_picked(move |i| {
        let Some(ui)=weak.upgrade() else { return }; let mut r=r.borrow_mut();
        if ui.get_wifi_busy() { return; }
        let Some(n)=usize::try_from(i).ok().and_then(|i|r.state.networks.get(i)).cloned() else { return };
        if n.connected { r.ask(&ui, Job::Disconnect); }
        else { r.ask(&ui, Job::Join(n.name, None, false)); }
    }); }
    { let weak=ui.as_weak(); ui.on_wifi_add_network(move || { if let Some(ui)=weak.upgrade() { login(&ui,"",true); } }); }
    { let weak=ui.as_weak(); ui.on_wifi_login_cancelled(move || { if let Some(ui)=weak.upgrade() {
        ui.set_wifi_password("".into()); ui.set_screen("wifi-join".into());
    } }); }
    { let weak=ui.as_weak(); ui.on_wifi_password_edited(move || { if let Some(ui)=weak.upgrade() {
        ui.set_wifi_mask("•".repeat(ui.get_wifi_password().chars().count()).into());
    } }); }
    { let weak=ui.as_weak(); ui.on_wifi_show_toggled(move || { if let Some(ui)=weak.upgrade() {
        ui.set_wifi_show_password(!ui.get_wifi_show_password());
    } }); }
    { let weak=ui.as_weak(); let r=radio.clone(); ui.on_wifi_login_committed(move || { if let Some(ui)=weak.upgrade() {
        let ssid=ui.get_wifi_login_ssid().to_string(); let password=ui.get_wifi_password().to_string();
        if ssid.is_empty() || ssid.len()>32 || password.contains(['\n','\r']) {
            ui.set_wifi_login_notice("Check the network name and password.".into()); return;
        }
        r.borrow_mut().ask(&ui,Job::Join(ssid,Some(password),ui.get_wifi_adding()));
    } }); }
    { let weak=ui.as_weak(); let r=radio.clone(); ui.on_wifi_edit_networks(move || {
        if let Some(ui)=weak.upgrade() { ui.set_screen("wifi-edit".into()); let mut r=r.borrow_mut(); r.selected.clear(); r.ask(&ui,Job::Saved); }
    }); }
    { let weak=ui.as_weak(); let r=radio.clone(); ui.on_wifi_edit_toggled(move |i| {
        if let Some(ui)=weak.upgrade() { let mut r=r.borrow_mut();
            if let Some((id,_))=usize::try_from(i).ok().and_then(|i|r.state.saved.get(i)).cloned() {
                if !r.selected.remove(&id) { r.selected.insert(id); }
                r.publish_saved(&ui);
            }
        }
    }); }
    { let weak=ui.as_weak(); let r=radio.clone(); ui.on_wifi_edit_toggled_all(move || {
        if let Some(ui)=weak.upgrade() { let mut r=r.borrow_mut();
            if r.selected.len()==r.state.saved.len() { r.selected.clear(); }
            else { r.selected=r.state.saved.iter().map(|(id,_)|id.clone()).collect(); }
            r.publish_saved(&ui);
        }
    }); }
    { let weak=ui.as_weak(); let r=radio.clone(); ui.on_wifi_delete_ticked(move || {
        if let Some(ui)=weak.upgrade() { let mut r=r.borrow_mut();
            let ids=r.selected.iter().cloned().collect(); r.ask(&ui,Job::Forget(ids));
        }
    }); }
    radio.borrow_mut().ask(ui,Job::Saved);
    radio
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn escaped_names_and_duplicate_access_points_keep_the_connected_row() {
        let rows=networks(":Office\\: upstairs:90:WPA2\n*:Office\\: upstairs:40:WPA2\n:Cafe\\\\Room:75:--\n:Hidden:bad:WPA2\n");
        assert_eq!(rows.len(),2); assert_eq!(rows[0].name,"Office: upstairs");
        assert!(rows[0].connected); assert_eq!(rows[0].signal,40);
        assert_eq!(rows[1].name,"Cafe\\Room"); assert!(!rows[1].secure);
    }
    #[test] fn disconnect_does_not_move_another_network_under_the_connect_button() {
        let previous=networks("*:Home:40:WPA2\n:Other:90:WPA2\n");
        let mut next=networks(":Other:90:WPA2\n:Home:40:WPA2\n:New:99:WPA2\n");
        preserve_order(&mut next,&previous);
        assert_eq!(next.iter().map(|n|n.name.as_str()).collect::<Vec<_>>(),vec!["Home","Other","New"]);
    }
    #[test] fn signal_order_and_bars_are_bounded() {
        let rows=networks(":Weak:10:WPA2\n:Strong:90:WPA3\n:Mid:50:WPA2\n");
        assert_eq!(rows.iter().map(|n|n.name.as_str()).collect::<Vec<_>>(),vec!["Strong","Mid","Weak"]);
        assert_eq!([0,15,45,75,100].map(bars),[0,1,2,3,3]);
    }

    /// A NETWORK NAME WITH A CHARACTER ABOVE 127 SURVIVES THE WHOLE WAY.
    ///
    /// The fault was "Jus’s iPhone" on the Edit known networks page
    /// reading "Jus?s iPhone". The parser was never the problem - it
    /// splits on colons and backslashes and copies every other character
    /// through - so this holds that half true, including a name whose
    /// apostrophe sits next to an escape.
    #[test] fn a_network_name_above_ascii_travels_through_the_parser_whole() {
        let rows = networks("*:Jus\u{2019}s iPhone:66:WPA2\n:Caf\u{e9}\\\\Room:75:--\n:\u{4eac}\u{90fd}:40:WPA3\n");
        let names: Vec<&str> = rows.iter().map(|n| n.name.as_str()).collect();
        assert!(names.contains(&"Jus\u{2019}s iPhone"), "{names:?}");
        assert!(names.contains(&"Caf\u{e9}\\Room"), "{names:?}");
        assert!(names.contains(&"\u{4eac}\u{90fd}"), "{names:?}");
        assert!(!names.iter().any(|n| n.contains('?')), "{names:?}");
        // And the escaped colon still separates fields rather than being
        // eaten by the multi-byte character beside it.
        let rows = networks(":Caf\u{e9}\\: upstairs:90:WPA2\n");
        assert_eq!(rows[0].name, "Caf\u{e9}: upstairs");
    }

    /// AND THE LOCALE THAT LETS IT OUT OF nmcli AT ALL.
    ///
    /// The parser above was always right; what mangled the name was
    /// nmcli's own output conversion under LC_ALL=C. So the environment
    /// every call runs with is the thing to hold, and it has to hold both
    /// halves: a UTF-8 ctype, and the C messages this file parses.
    #[test] fn nmcli_runs_with_a_utf8_ctype_and_english_messages() {
        let command = nmcli(&["-t", "-f", "WIFI", "general"]);
        let env: std::collections::BTreeMap<_, _> = command.get_envs()
            .map(|(k, v)| (k.to_string_lossy().into_owned(),
                           v.map(|v| v.to_string_lossy().into_owned())))
            .collect();
        assert_eq!(env.get("LC_CTYPE"), Some(&Some(NMCLI_CTYPE.to_string())));
        assert!(NMCLI_CTYPE.ends_with(".UTF-8"), "the ctype has to be a UTF-8 one");
        assert_eq!(env.get("LC_MESSAGES"), Some(&Some("C".to_string())));
        // Removed, not set: LC_ALL beats every category above it, so a
        // tablet with LC_ALL=C in the environment would mangle the name
        // whatever LC_CTYPE said.
        assert_eq!(env.get("LC_ALL"), Some(&None), "LC_ALL must be removed, not set");
        assert_eq!(env.get("LANGUAGE"), Some(&None));
        let args: Vec<_> = command.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(args, ["--wait", "20", "--colors", "no", "-t", "-f", "WIFI", "general"]);
    }

    #[test]
    fn network_manager_is_asked_only_when_the_kernel_link_moves() {
        let root = std::env::temp_dir().join(format!("inkhub-link-{}", std::process::id()));
        let net = root.join("sys/class/net/wlan0");
        let rf = root.join("sys/class/rfkill/rfkill1");
        std::fs::create_dir_all(&net).unwrap();
        std::fs::create_dir_all(&rf).unwrap();
        std::fs::write(net.join("operstate"), "up\n").unwrap();
        std::fs::write(net.join("carrier"), "1\n").unwrap();
        std::fs::write(rf.join("type"), "wlan\n").unwrap();
        std::fs::write(rf.join("soft"), "0\n").unwrap();
        std::fs::write(rf.join("hard"), "0\n").unwrap();
        let up = link_fingerprint(&root);
        assert_eq!(up, "up/1 00");
        assert!(ask_network_manager(false, &up, None), "the first look always asks");
        assert!(!ask_network_manager(false, &up, Some(&up)), "an unchanged link asks nothing");
        assert!(ask_network_manager(true, &up, Some(&up)), "an open Wi-Fi screen still asks");
        std::fs::write(net.join("operstate"), "down\n").unwrap();
        std::fs::write(rf.join("soft"), "1\n").unwrap();
        let down = link_fingerprint(&root);
        assert_eq!(down, "down/1 10");
        assert!(ask_network_manager(false, &down, Some(&up)), "a link that moved asks");
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(link_fingerprint(&root), "-/-", "no radio at all is a steady answer too");
    }
}

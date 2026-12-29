//! Shared awake-idle radio policy.
mod wifi;
use std::{collections::BTreeSet, fs, process::Command, time::{Duration, Instant}};
use zbus::{blocking::{Connection, fdo::ObjectManagerProxy}, zvariant::OwnedValue};
const CONFIG: &str = "/mnt/onboard/libra2-linux/bluetooth/idle-minutes";
const BUSY: &str = "/run/libra2-bt-activity";

fn minutes(text: &str, default: u64) -> u64 {
    match text.trim().parse::<u64>() { Ok(n @ (0 | 5 | 10 | 15 | 30)) => n, _ => default }
}
#[derive(Debug, Default, PartialEq, Eq)]
struct Snapshot { powered: bool, protected: bool, connected: BTreeSet<String> }

fn icon_state(state: Option<&Snapshot>) -> &'static str {
    match state {
        None => "unknown\n",
        Some(s) if !s.powered => "off\n",
        Some(s) if s.connected.is_empty() => "idle\n",
        Some(_) => "connected\n",
    }
}

fn publish_icon(state: Option<&Snapshot>) {
    // Reuse the existing BlueZ observation. Only changed state is written,
    // atomically, in RAM; the launcher need not poll BlueZ or scan devices.
    let value = icon_state(state);
    let path = "/run/libra2-bt-state";
    if fs::read_to_string(path).ok().as_deref() == Some(value) { return; }
    if fs::write(format!("{path}.tmp"), value).is_ok() {
        let _ = fs::rename(format!("{path}.tmp"), path);
    }
}
#[derive(Default)]
struct Policy { since: Option<Instant>, previous: Option<Snapshot>, timeout: u64 }
impl Policy {
    fn observe(&mut self, state: Option<Snapshot>, timeout: u64, now: Instant) -> bool {
        let reset = timeout != self.timeout || state != self.previous;
        self.timeout = timeout;
        self.previous = state;
        let eligible = timeout > 0 && self.previous.as_ref().is_some_and(|s| s.powered && !s.protected);
        if !eligible { self.since = None; return false; }
        if reset || self.since.is_none() { self.since = Some(now); }
        now.duration_since(self.since.unwrap()) >= Duration::from_secs(timeout * 60)
    }
}
fn audio_only(uuids: &[String]) -> bool {
    let audio = uuids.iter().any(|u| u.eq_ignore_ascii_case("0000110b-0000-1000-8000-00805f9b34fb"));
    let hid = uuids.iter().any(|u| matches!(u.to_ascii_lowercase().as_str(),
        "00001124-0000-1000-8000-00805f9b34fb" | "00001812-0000-1000-8000-00805f9b34fb"));
    audio && !hid
}
fn flag(v: Option<&OwnedValue>) -> Option<bool> { v.and_then(|v| bool::try_from(v).ok()) }
fn snapshot(conn: &Connection) -> zbus::Result<Snapshot> {
    let proxy = ObjectManagerProxy::builder(conn).destination("org.bluez")?.path("/")?.build()?;
    let objects = proxy.get_managed_objects()?;
    let mut result = Snapshot::default();
    let mut adapters = 0;
    for (path, interfaces) in objects {
        for (name, props) in interfaces {
            match name.as_str() {
                "org.bluez.Adapter1" => {
                    adapters += 1;
                    result.powered |= flag(props.get("Powered")).unwrap_or(false);
                    result.protected |= flag(props.get("Discovering")).unwrap_or(true);
                }
                "org.bluez.Device1" => {
                    if flag(props.get("Connected")).unwrap_or(true) {
                        result.connected.insert(path.to_string());
                        let uuids = props.get("UUIDs").and_then(|v| v.try_clone().ok())
                            .and_then(|v| Vec::<String>::try_from(v).ok()).unwrap_or_default();
                        // Unknown accessories and HID remotes must never be timed out.
                        result.protected |= !audio_only(&uuids);
                    }
                }
                "org.bluez.MediaTransport1" => {
                    let state = props.get("State").and_then(|v| <&str>::try_from(v).ok());
                    result.protected |= state != Some("idle");
                }
                _ => {}
            }
        }
    }
    result.protected |= adapters != 1;
    Ok(result)
}
fn busy_at(path: &str) -> bool {
    // The helper refreshes this marker for every deliberate command, including
    // volume and connection requests. It also contains the owning process ID.
    let Ok(text) = fs::read_to_string(path) else { return false };
    let live = text.trim().parse::<u32>().ok().is_some_and(|pid| fs::metadata(format!("/proc/{pid}")).is_ok());
    let recent = fs::metadata(path).and_then(|m| m.modified()).ok()
        .and_then(|t| t.elapsed().ok()).is_some_and(|age| age < Duration::from_secs(30));
    live || recent
}
fn main() {
    let once = std::env::args().any(|a| a == "--status");
    if std::env::args().any(|a| a == "--wifi-can-idle") {
        std::process::exit(if wifi::snapshot().is_some_and(|s| s.powered && !s.protected) {0} else {1});
    }
    let mut wifi_policy = Policy::default();
    let mut policy = Policy::default();
    let mut connection: Option<Connection> = None;
    loop {
        let timeout = minutes(&fs::read_to_string(CONFIG).unwrap_or_default(), 10);
        // Never activate the bus/radio merely to ask if it can sleep.
        let state = if fs::metadata("/sys/class/bluetooth/hci0").is_err() {
            connection = None;
            Some(Snapshot::default())
        } else {
            if connection.is_none() {
                connection = zbus::blocking::connection::Builder::system().ok()
                    .and_then(|b| b.method_timeout(Duration::from_secs(3)).build().ok());
            }
            match connection.as_ref().map(snapshot) {
                Some(Ok(mut s)) => { s.protected |= busy_at(BUSY); Some(s) }
                _ => { connection = None; None }
            }
        };
        let wifi_timeout = minutes(&fs::read_to_string(wifi::CONFIG).unwrap_or_default(), 5);
        let wifi_state = wifi::snapshot();
        if once { println!("idle_minutes={timeout} state={state:?}\nwifi_idle_minutes={wifi_timeout} state={wifi_state:?}"); return; }
        publish_icon(state.as_ref());
        if wifi_policy.observe(wifi_state, wifi_timeout, Instant::now()) {
            if wifi::snapshot().is_some_and(|s| s.powered && !s.protected && Some(&s) == wifi_policy.previous.as_ref()) {
                eprintln!("radiod: Wi-Fi idle for {wifi_timeout} minutes; requesting power off");
                let result = Command::new("/usr/sbin/libra2-wifi").arg("idle-off").status();
                eprintln!("radiod: Wi-Fi idle shutdown result: {result:?}");
            }
            wifi_policy = Policy::default();
        }
        if policy.observe(state, timeout, Instant::now()) {
            // Recheck immediately before shutdown; failed/unknown observations
            // always keep the radio. The helper repeats the activity check.
            let safe = !busy_at(BUSY) && connection.as_ref().and_then(|c| snapshot(c).ok())
                .is_some_and(|s| s.powered && !s.protected && Some(&s) == policy.previous.as_ref());
            if safe {
                eprintln!("radiod: Bluetooth idle for {timeout} minutes; requesting power off");
                let result = Command::new("/usr/sbin/libra2-bt").arg("idle-off").status();
                eprintln!("radiod: idle shutdown result: {result:?}");
            }
            policy = Policy::default();
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn icon_distinguishes_off_idle_connected_and_unknown() {
        assert_eq!(icon_state(None), "unknown\n");
        let mut s = Snapshot::default();
        assert_eq!(icon_state(Some(&s)), "off\n");
        s.powered = true;
        assert_eq!(icon_state(Some(&s)), "idle\n");
        s.connected.insert("headphones".into());
        assert_eq!(icon_state(Some(&s)), "connected\n");
        s.powered = false;
        assert_eq!(icon_state(Some(&s)), "off\n");
    }
    fn idle() -> Option<Snapshot> { Some(Snapshot { powered: true, ..Snapshot::default() }) }
    #[test] fn waits_full_timeout() { let mut p=Policy::default(); let t=Instant::now();
        assert!(!p.observe(idle(),10,t)); assert!(!p.observe(idle(),10,t+Duration::from_secs(599)));
        assert!(p.observe(idle(),10,t+Duration::from_secs(600))); }
    #[test] fn activity_and_errors_restart_grace() { let mut p=Policy::default(); let t=Instant::now();
        p.observe(idle(),5,t); let mut active=idle().unwrap();active.protected=true;
        assert!(!p.observe(Some(active),5,t+Duration::from_secs(299)));
        assert!(!p.observe(idle(),5,t+Duration::from_secs(400)));
        assert!(!p.observe(None,5,t+Duration::from_secs(800)));
        assert!(!p.observe(idle(),5,t+Duration::from_secs(900))); }
    #[test] fn connection_and_config_changes_restart_grace() { let mut p=Policy::default();let t=Instant::now();
        p.observe(idle(),5,t);let mut s=idle().unwrap();s.connected.insert("headphones".into());
        assert!(!p.observe(Some(s),5,t+Duration::from_secs(301)));
        assert!(!p.observe(idle(),10,t+Duration::from_secs(900))); }
    #[test] fn disabled_and_unpowered_never_expire() { let mut p=Policy::default(); let t=Instant::now();
        p.observe(idle(),0,t);assert!(!p.observe(idle(),0,t+Duration::from_secs(99999)));
        assert!(!p.observe(Some(Snapshot::default()),5,t+Duration::from_secs(100000))); }
    #[test] fn protects_unknown_and_hid_accessories() {
        let audio = "0000110b-0000-1000-8000-00805f9b34fb".to_string();
        assert!(audio_only(&[audio.clone()]));
        assert!(!audio_only(&[]));
        assert!(!audio_only(&["00001124-0000-1000-8000-00805f9b34fb".into()]));
        assert!(!audio_only(&[audio, "00001812-0000-1000-8000-00805f9b34fb".into()]));
    }
    #[test] fn config_is_bounded() { assert_eq!(minutes("", 5), 5); assert_eq!(minutes("", 10), 10); assert_eq!(minutes("never", 10),10);assert_eq!(minutes("0", 10),0);
        assert_eq!(minutes("30\n", 10),30);assert_eq!(minutes("18446744073709551615", 10),10); }
}

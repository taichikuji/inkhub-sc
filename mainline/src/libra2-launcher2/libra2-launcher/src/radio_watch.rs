/// Observe external radio changes without scanning or starting a helper on
/// every housekeeping tick. No page visibility is involved: Home needs the
/// same state as Settings after radiod removes wlan0 or hci0. Busy helpers retain
/// their queued user action and the change is checked when they finish.
#[derive(Default)]
pub struct RadioWatch {
    checked: Option<std::time::Instant>,
    seen: Option<Vec<Option<String>>>,
}

impl RadioWatch {
    pub fn poll<const N: usize>(&mut self, root: &std::path::Path, names: [&str; N], now: std::time::Instant, busy: bool) -> bool {
        if busy || self.checked.is_some_and(|t| now.duration_since(t) < std::time::Duration::from_secs(2)) {
            return false;
        }
        self.checked = Some(now);
        let read = |name| match std::fs::read_to_string(root.join(name)) {
            Ok(value) => Ok(Some(value)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        };
        let Ok(next) = names.into_iter().map(read).collect::<Result<Vec<_>, _>>() else { return false };
        if self.seen.as_ref() == Some(&next) { return false; }
        self.seen = Some(next);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wifi_service_start_is_seen_even_if_the_interface_remains_disconnected() {
        use std::{fs, time::{Duration, Instant}};
        let root = std::env::temp_dir().join(format!("wifi-service-watch-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("ifindex"), "3\n").unwrap();
        fs::write(root.join("operstate"), "down\n").unwrap();
        let names = ["ifindex", "operstate", "wpa.pid"];
        let mut watch = RadioWatch::default();
        let mut now = Instant::now();
        assert!(watch.poll(&root, names, now, false));
        fs::write(root.join("wpa.pid"), "123\n").unwrap();
        now += Duration::from_secs(2);
        assert!(watch.poll(&root, names, now, false));
        fs::remove_file(root.join("wpa.pid")).unwrap();
        now += Duration::from_secs(2);
        assert!(watch.poll(&root, names, now, false));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn bluetooth_controller_power_cycle_is_observed_while_its_page_is_closed() {
        use std::{fs, time::{Duration, Instant}};
        let root = std::env::temp_dir().join(format!("bt-link-watch-{}", std::process::id()));
        fs::create_dir_all(root.join("sys/class/bluetooth/hci0")).unwrap();
        fs::create_dir_all(root.join("run")).unwrap();
        let names = ["sys/class/bluetooth/hci0/uevent", "run/libra2-bt-state"];
        let mut watch = RadioWatch::default();
        let mut now = Instant::now();
        assert!(watch.poll(&root, names, now, false));
        fs::write(root.join(names[0]), "").unwrap();
        fs::write(root.join(names[1]), "idle\n").unwrap();
        now += Duration::from_secs(2);
        assert!(watch.poll(&root, names, now, false));
        now += Duration::from_secs(2);
        assert!(!watch.poll(&root, names, now, false));
        fs::write(root.join(names[1]), "connected\n").unwrap();
        now += Duration::from_secs(2);
        assert!(watch.poll(&root, names, now, false));
        fs::write(root.join(names[1]), "idle\n").unwrap();
        now += Duration::from_secs(2);
        assert!(watch.poll(&root, names, now, false));
        fs::remove_dir_all(&root).unwrap();
        now += Duration::from_secs(2);
        assert!(watch.poll(&root, names, now, false));
    }
    #[test]
    fn external_link_changes_refresh_without_navigation_and_wait_for_user_jobs() {
        use std::{fs, time::{Duration, Instant}};
        let root = std::env::temp_dir().join(format!("wifi-link-watch-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("ifindex"), "3\n").unwrap();
        fs::write(root.join("operstate"), "up\n").unwrap();
        let mut watch = RadioWatch::default();
        let mut now = Instant::now();
        assert!(watch.poll(&root, ["ifindex", "operstate"], now, false));
        now += Duration::from_secs(2);
        assert!(!watch.poll(&root, ["ifindex", "operstate"], now, false)); // no helpers for unchanged state
        fs::remove_file(root.join("ifindex")).unwrap();
        fs::remove_file(root.join("operstate")).unwrap();
        now += Duration::from_secs(2);
        assert!(!watch.poll(&root, ["ifindex", "operstate"], now, true)); // never replace a queued tap
        assert!(watch.poll(&root, ["ifindex", "operstate"], now, false)); // idle shutoff, no page change
        now += Duration::from_secs(2);
        assert!(!watch.poll(&root, ["ifindex", "operstate"], now, false));
        fs::write(root.join("ifindex"), "4\n").unwrap();
        fs::write(root.join("operstate"), "down\n").unwrap();
        now += Duration::from_secs(2);
        assert!(watch.poll(&root, ["ifindex", "operstate"], now, false)); // external power-on
        fs::write(root.join("operstate"), "up\n").unwrap();
        assert!(!watch.poll(&root, ["ifindex", "operstate"], now, false)); // rate limit
        now += Duration::from_secs(2);
        assert!(watch.poll(&root, ["ifindex", "operstate"], now, false)); // association
        fs::remove_dir_all(root).unwrap();
    }

}

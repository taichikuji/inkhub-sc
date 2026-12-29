//! Storage and Wi-Fi discovery for each supported device.
use std::path::{Path, PathBuf};

pub struct Paths {
    pub books: PathBuf,
    pub state: PathBuf,
    pub power: PathBuf,
    remarkable: bool,
}
impl Paths {
    fn for_device(root: Option<&Path>) -> Self {
        match root {
            Some(root) => Self {
                books: root.join("books"),
                state: root.join("data/apps/libra2-localsend"),
                power: root.join("preferences/power.conf"),
                remarkable: true,
            },
            None => Self {
                books: "/mnt/onboard/books".into(),
                state: "/mnt/onboard/libra2-linux/localsend".into(),
                power: "/mnt/onboard/libra2-linux/power.conf".into(),
                remarkable: false,
            },
        }
    }
    pub fn current() -> Self {
        Self::for_device(libra2_ui::platform::storage::port_root().as_deref())
    }
    pub fn config(&self) -> anyhow::Result<crate::network::Config> {
        let bind = if self.remarkable {
            anyhow::ensure!(self.books.is_dir(), "The Books folder is not available.");
            (std::fs::read_to_string("/sys/class/net/wlan0/carrier").ok()
                .is_some_and(|carrier| carrier.trim() == "1"))
                .then(|| libra2_ui::sysfs::ipv4_addr("wlan0")).flatten()
                .and_then(|address| address.parse().ok())
        } else {
            let mounts = std::fs::read_to_string("/proc/mounts")?;
            anyhow::ensure!(mounts.lines().any(|l| l.split_whitespace().nth(1) == Some("/mnt/onboard")),
                "The memory card is not mounted.");
            let output = std::process::Command::new("/usr/sbin/libra2-share-wifi")
                .arg("status").output()?;
            String::from_utf8_lossy(&output.stdout).lines()
                .find_map(|l| l.strip_prefix("ip\t"))
                .and_then(|address| address.parse().ok())
        }.ok_or_else(|| anyhow::anyhow!("Connect to Wi-Fi in Settings, then reopen LocalSend."))?;
        Ok(crate::network::Config { bind, port: 53317, root: self.books.clone(), state: self.state.clone() })
    }
}
/// THE NAME THIS DEVICE ANNOUNCES ITSELF BY, on the multicast
/// announcement, in the handshake and on the other machine's screen.
///
/// It is the board's own profile name and never a literal here, so a
/// second reMarkable cannot inherit the first one's identity: the
/// reMarkable 2 says "reMarkable 2" because `inkhub-platform`'s
/// REMARKABLE2 profile says that is what it is. An unported board falls
/// back to the Kobo, which is every device this app ran on before the
/// profiles existed.
pub fn device_model() -> &'static str {
    model_of(libra2_ui::platform::current())
}
fn model_of(profile: Option<&'static libra2_ui::platform::DeviceProfile>) -> &'static str {
    profile.map_or("Kobo Libra 2", |profile| profile.name)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remarkable_storage_stays_inside_the_private_port_tree() {
        let root = Path::new("/home/root/isolated-port");
        let paths = Paths::for_device(Some(root));
        assert_eq!(paths.books, root.join("books"));
        assert_eq!(paths.state, root.join("data/apps/libra2-localsend"));
        assert_eq!(paths.power, root.join("preferences/power.conf"));
        assert!(paths.remarkable);
        assert!(paths.config().is_err());
    }
    #[test]
    fn each_board_announces_itself_by_its_own_name() {
        use libra2_ui::platform::{KOBO_LIBRA2, REMARKABLE1, REMARKABLE2};
        assert_eq!(model_of(Some(&REMARKABLE2)), "reMarkable 2");
        assert_eq!(model_of(Some(&REMARKABLE1)), "reMarkable 1");
        assert_eq!(model_of(Some(&KOBO_LIBRA2)), "Kobo Libra 2");
        assert_eq!(model_of(None), "Kobo Libra 2");
    }
    #[test]
    fn kobo_keeps_its_card_paths() {
        let paths = Paths::for_device(None);
        assert_eq!(paths.books, Path::new("/mnt/onboard/books"));
        assert_eq!(paths.state, Path::new("/mnt/onboard/libra2-linux/localsend"));
        assert_eq!(paths.power, Path::new("/mnt/onboard/libra2-linux/power.conf"));
        assert!(!paths.remarkable);
    }
}

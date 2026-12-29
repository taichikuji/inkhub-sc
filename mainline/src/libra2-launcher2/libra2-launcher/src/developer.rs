//! Shared SSH setup. Never change stock credentials or remove pre-existing keys.
use std::{fs, io::{self, Write}, path::{Path, PathBuf}};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use slint::ComponentHandle;
use crate::MainWindow;

#[derive(Clone)]
struct Paths { import: PathBuf, managed: PathBuf, authorized: PathBuf, stock: bool }
impl Paths {
    fn current() -> Result<Self, String> {
        let profile = libra2_ui::platform::current().ok_or("SSH setup needs a supported device.")?;
        let ssh = Path::new(profile.shell.home).join(".ssh");
        Ok(match libra2_ui::platform::storage::port_root() {
            Some(root) => Self { import: root.join("books/ssh-key.pub"), managed: root.join("preferences/ssh-managed-key"), authorized: ssh.join("authorized_keys"), stock: true },
            None => Self { import: "/mnt/onboard/ssh-key.pub".into(), managed: ssh.join("inkhub-managed-key"), authorized: ssh.join("authorized_keys"), stock: false },
        })
    }
}

// Accept one plain Ed25519 public key, never a private key or authorized_keys options.
fn key(text: &str) -> Result<String, String> {
    let lines: Vec<_> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() != 1 { return Err("Use a file containing one Ed25519 public key.".into()); }
    let fields: Vec<_> = lines[0].split_whitespace().collect();
    if fields.len() < 2 || fields[0] != "ssh-ed25519" { return Err("Use an Ed25519 public key (.pub), never a private key.".into()); }
    let b = fields[1].as_bytes();
    if b.len() != 68 { return Err("The public key is incomplete or invalid.".into()); }
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::new();
    for c in b.chunks_exact(4) {
        let mut n = 0u32;
        for v in c { n = (n << 6) | alphabet.iter().position(|a| a == v).ok_or("Invalid public-key encoding.")? as u32; }
        bytes.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8]);
    }
    if bytes.len() != 51 || &bytes[..19] != b"\0\0\0\x0bssh-ed25519\0\0\0\x20" { return Err("Invalid Ed25519 public key.".into()); }
    Ok(format!("ssh-ed25519 {}", fields[1]))
}
fn read(path: &Path) -> Result<String, String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(e.to_string()),
        Ok(m) if !m.is_file() || m.len() > 65536 => return Err("Key file must be a regular file smaller than 64 KiB.".into()),
        _ => (),
    }
    fs::read_to_string(path).map_err(|e| e.to_string())
}
fn atomic(path: &Path, value: &str) -> Result<(), String> {
    let dir = path.parent().ok_or("Missing key directory")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if fs::symlink_metadata(dir).map_err(|e| e.to_string())?.file_type().is_symlink() { return Err("Refusing a linked key directory.".into()); }
    read(path)?;
    let tmp = path.with_extension("inkhub-new");
    let result = (|| -> io::Result<()> {
        let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        f.write_all(value.as_bytes())?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        fs::File::open(dir)?.sync_all()
    })();
    result.map_err(|e| format!("Could not save keys: {e}"))
}
fn same(line: &str, wanted: &str) -> bool { key(line).is_ok_and(|k| k == wanted) }
fn import(p: &Paths) -> Result<String, String> {
    let source = read(&p.import)?;
    if source.trim().is_empty() { return Err("No public key found. Follow Set up SSH, then copy ssh-key.pub and try again.".into()); }
    let new = key(&source)?;
    let old = read(&p.authorized)?;
    if old.lines().any(|l| same(l, &new)) { return Ok("This key is already authorized. Existing access was not changed.".into()); }
    let managed = read(&p.managed)?;
    if !managed.trim().is_empty() && managed.trim() != new { return Err("Remove the previously imported key before importing another.".into()); }
    // Record ownership first. An interrupted import can be retried or removed safely.
    atomic(&p.managed, &new)?;
    atomic(&p.authorized, &format!("{}{}{}\n", old, if old.is_empty() || old.ends_with('\n') { "" } else { "\n" }, new))?;
    fs::set_permissions(p.authorized.parent().unwrap(), fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    Ok("Public key imported. Connect from the computer that owns its private key.".into())
}
fn remove(p: &Paths) -> Result<String, String> {
    let managed = key(&read(&p.managed)?)?;
    let old = read(&p.authorized)?;
    let remaining: Vec<_> = old.lines().filter(|l| !same(l, &managed)).collect();
    // Fail closed: comments, malformed lines and unfamiliar key formats do
    // not prove that a working alternative will remain after revocation.
    if !remaining.iter().any(|l| key(l).is_ok()) { return Err("Removal needs another valid Ed25519 key to remain. Existing access was not changed.".into()); }
    atomic(&p.authorized, &(remaining.join("\n") + "\n"))?;
    atomic(&p.managed, "")?;
    Ok("Imported key removed. Existing stock and installer keys were kept.".into())
}
fn listening(text: &str) -> bool {
    text.lines().any(|l| { let f: Vec<_> = l.split_whitespace().collect(); f.len() > 3 && f[1].ends_with(":0016") && f[3] == "0A" })
}
fn publish(ui: &MainWindow, p: &Paths, message: &str) {
    let on = ["/proc/net/tcp", "/proc/net/tcp6"].iter().any(|f| fs::read_to_string(f).is_ok_and(|s| listening(&s)));
    ui.set_developer_status(if on { "Listening on port 22" } else { "Not listening on port 22" }.into());
    let address = [libra2_ui::sysfs::usb_iface(), "wlan0"].into_iter()
        .filter(|n| fs::read_to_string(format!("/sys/class/net/{n}/carrier")).is_ok_and(|s| s.trim() == "1"))
        .filter_map(|n| libra2_ui::sysfs::ipv4_addr(n)).map(|ip| format!("ssh root@{ip}")).collect::<Vec<_>>().join("\n");
    ui.set_developer_address(if address.is_empty() { "Connect USB or Wi-Fi to see the address.".into() } else { address.into() });
    ui.set_developer_help(format!("SSH gives full administrator access. Only authorize a computer you trust.\n\nOn your computer, create an Ed25519 key with ssh-keygen -t ed25519. Copy only its .pub file to {} and name it ssh-key.pub. Then tap Import public key.\n\n{}", if p.stock { "InkHub's Books folder using LocalSend or file transfer" } else { "the top level of USB storage using Connect to computer" }, if p.stock { "The SSH service and password are managed by stock Developer Mode. InkHub does not change them." } else { "Password login is disabled. The SSH service starts with InkHub; use your private key to connect." }).into());
    let managed = read(&p.managed).unwrap_or_default();
    ui.set_developer_key(if let Ok(k) = key(&managed) { format!("Ed25519 key ending {}", &k[k.len()-12..]) } else { "No key imported through InkHub".into() }.into());
    ui.set_developer_can_remove(read(&p.managed).is_ok_and(|s| !s.trim().is_empty()));
    ui.set_developer_notice(message.into());
}
pub fn attach(ui: &MainWindow) {
    let weak = ui.as_weak();
    ui.on_developer_action(move |action| if let Some(ui) = weak.upgrade() {
        let p = match Paths::current() {
            Ok(p) => p,
            Err(e) => { ui.set_developer_notice(e.into()); ui.set_screen("developer".into()); return; }
        };
        let result = match action.as_str() {
            "import" => import(&p),
            "remove" => remove(&p),
            _ => Ok(String::new()),
        };
        publish(&ui, &p, &result.unwrap_or_else(|e| e));
        if action == "help" {
            ui.set_device_notice_title("Set up SSH".into());
            ui.set_device_notice_body(ui.get_developer_help());
            ui.set_device_notice_back("developer".into());
            ui.set_screen("device-notice".into());
        } else { ui.set_screen("developer".into()); }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAID/zfKOkX8Pt3qpv1/mGvmwt2RawdB8eUSrWbMAqZheD";
    const OTHER: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIKcWkFC6kVb3Pie9mPS8ADHqv/Lt/TgkmPq882+MnNOB";
    #[test] fn strict_public_keys() {
        assert_eq!(key(&format!("{KEY} laptop\n")).unwrap(), KEY);
        for bad in ["PRIVATE KEY", "ssh-rsa AAAA", "ssh-ed25519 AAAA", "command=evil ssh-ed25519 AAAA"] { assert!(key(bad).is_err()); }
        assert!(key(&format!("{KEY}\n{KEY}")).is_err());
    }
    #[test] fn listener_is_not_an_established_connection() {
        assert!(listening("0: 00000000:0016 00000000:0000 0A"));
        assert!(!listening("0: 00000000:0016 00000000:0000 01"));
    }
    #[test] fn imports_and_removes_only_its_own_key() {
        let root = std::env::temp_dir().join(format!("inkhub-ssh-test-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let p = Paths { import: root.join("key.pub"), managed: root.join("managed"), authorized: root.join("authorized"), stock: false };
        fs::write(&p.import, KEY).unwrap();
        let original = format!("# kept\n{OTHER}\n");
        fs::write(&p.authorized, &original).unwrap();
        fs::write(&p.import, "-----BEGIN OPENSSH PRIVATE KEY-----").unwrap();
        assert!(import(&p).is_err());
        assert_eq!(read(&p.authorized).unwrap(), original);
        fs::write(&p.import, KEY).unwrap();
        import(&p).unwrap();
        assert!(read(&p.authorized).unwrap().contains(KEY));
        assert_eq!(fs::metadata(&p.authorized).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(&root).unwrap().permissions().mode() & 0o777, 0o700);
        remove(&p).unwrap();
        assert_eq!(read(&p.authorized).unwrap(), original);
        // Existing keys never become ours to revoke, even if imported again.
        fs::write(&p.import, OTHER).unwrap(); import(&p).unwrap();
        assert!(read(&p.managed).unwrap().is_empty());
        fs::write(&p.import, KEY).unwrap();
        fs::write(&p.authorized, "").unwrap(); import(&p).unwrap();
        assert!(remove(&p).is_err());
        fs::write(&p.authorized, format!("{KEY}\nnot a key\n# comment\n")).unwrap();
        assert!(remove(&p).is_err());
        let link = root.join("linked");
        std::os::unix::fs::symlink(&p.authorized, &link).unwrap();
        assert!(read(&link).is_err());
        assert!(atomic(&link, "do not replace").is_err());
        fs::remove_dir_all(root).unwrap();
    }
}

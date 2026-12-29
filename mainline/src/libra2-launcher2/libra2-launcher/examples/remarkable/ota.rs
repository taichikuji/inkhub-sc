//! Optional network transport; the existing signed-package worker remains authoritative.
use std::{path::{Path, PathBuf}, process::Command, sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc}, time::Duration};
#[derive(Clone)]
pub struct Offer { pub url: String, pub size: u64, pub build: u64, pub version: String }
pub enum Event { Progress(u64), Checking, Done(Result<Outcome, String>) }
pub enum Outcome { Offer(Offer), Downloaded(PathBuf) }
pub struct Job { pub receive: mpsc::Receiver<Event>, pub size: u64, pub bytes: u64, pub checking: bool }

fn url_ok(url: &str, local: bool) -> bool {
    if url.len() > 2048 || url.bytes().any(|b| b <= 32 || b == 127) || url.contains('@') { return false; }
    if let Some(rest) = url.strip_prefix("https://") { return !rest.is_empty() && !rest.starts_with('/'); }
    if !local { return false; }
    let Some(rest) = url.strip_prefix("http://") else { return false };
    let host = rest.split('/').next().unwrap_or("").split(':').next().unwrap_or("");
    host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_private() || ip.is_loopback())
}
fn parse(raw: &[u8], platform: &str, local: bool) -> Result<Offer, String> {
    if raw.len() > 65536 { return Err("Update listing is too large.".into()); }
    let v: serde_json::Value = serde_json::from_slice(raw).map_err(|_| "Invalid update listing.")?;
    if v["schema"] != 1 || v["platform"] != platform { return Err("Update listing is for another device.".into()); }
    let url = v["url"].as_str().filter(|s| url_ok(s, local)).ok_or("Unsafe update address.")?.to_owned();
    let size = v["size"].as_u64().filter(|n| *n > 0 && *n <= 1024*1024*1024).ok_or("Invalid update size.")?;
    let build = v["build"].as_u64().filter(|n| *n > 0).ok_or("Invalid update build.")?;
    let version = v["version"].as_str().filter(|s| !s.is_empty() && s.len() <= 40 && !s.chars().any(char::is_control)).ok_or("Invalid update version.")?.into();
    Ok(Offer { url, size, build, version })
}
pub fn configured(root: &Path) -> bool { root.join("preferences/ota-url").is_file() }
pub fn start(root: &Path, offer: Option<Offer>, cancel: Arc<AtomicBool>) -> Job {
    let root = root.to_owned();
    let size = offer.as_ref().map_or(0, |o| o.size);
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let local = root.join("preferences/ota-local-test").is_file();
        let result = (|| -> Result<Outcome, String> {
            let url = match &offer { Some(o) => o.url.clone(), None => std::fs::read_to_string(root.join("preferences/ota-url")).map_err(|e| e.to_string())?.trim().into() };
            if !url_ok(&url, local) { return Err("An HTTPS update address is required.".into()); }
            if let Some(o)=&offer {
                let available=libra2_ui::sysfs::usage(root.to_str().ok_or("Invalid installation path.")?).map_err(|e|e.to_string())?.avail;
                if available < o.size.saturating_mul(5).saturating_add(64*1024*1024) { return Err("Not enough free space for the download and safe rollback.".into()); }
            }
            let dir = root.join("run").join(format!("ota-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos()));
            std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
            struct Cleanup(PathBuf);
            impl Drop for Cleanup { fn drop(&mut self) { let _ = std::fs::remove_file(self.0.join("download")); let _ = std::fs::remove_dir(&self.0); } }
            let _cleanup = Cleanup(dir.clone());
            let file = dir.join("download");
            let mut curl = Command::new(root.join("bin/curl"));
            // The static ARMv7 curl was built for another root filesystem.
            // Use the stock trust store, as the shared OPDS/weather helpers do.
            curl.args(["--cacert", "/etc/ssl/certs/ca-certificates.crt"]);
            // No redirects: an allowed private test endpoint cannot redirect onto another protocol or host.
            curl.args(["--fail", "--silent", "--show-error", "--connect-timeout", "10", "--max-time", "600", "--proto", if local { "=https,http" } else { "=https" }, "--max-filesize"])
                .arg(offer.as_ref().map_or(65536, |o|o.size).to_string()).arg("--output").arg(&file).arg("--url").arg(&url);
            let mut last_bytes=u64::MAX;
            let (ok, _, error) = super::sharing::run_observed(curl, Duration::from_secs(610), |_| {
                let bytes = std::fs::metadata(&file).map_or(0, |m| m.len());
                if bytes!=last_bytes { let _ = send.send(Event::Progress(bytes)); last_bytes=bytes; }
                bytes<=offer.as_ref().map_or(65536,|o|o.size) && !cancel.load(Ordering::Relaxed)
            }).map_err(|e| e.to_string())?;
            if !ok { return Err(error.chars().take(200).collect()); }
            if let Some(offer) = offer {
                if std::fs::metadata(&file).map_err(|e|e.to_string())?.len() != offer.size { return Err("Incomplete update download. Try again.".into()); }
                let _ = send.send(Event::Checking);
                let mut check = Command::new(root.join("startup/package-worker"));
                check.arg("check").arg(&file);
                let (ok, _, error) = super::sharing::run_observed(check, Duration::from_secs(300), |_| !cancel.load(Ordering::Relaxed)).map_err(|e|e.to_string())?;
                if !ok { return Err(error.chars().take(200).collect()); }
                let m = inkhub_packages::preview(&file).map_err(|e|e.to_string())?;
                if m.kind != "runtime" || m.id != "inkhub" || m.build != offer.build || m.version != offer.version { return Err("Signed package differs from the update listing.".into()); }
                std::fs::create_dir_all(root.join("books/Updates")).map_err(|e|e.to_string())?;
                let dest = root.join("books/Updates").join(format!("ota-{}.inkhub", m.key()));
                std::fs::rename(&file, &dest).map_err(|e|e.to_string())?;
                Ok(Outcome::Downloaded(dest))
            } else {
                let platform = libra2_ui::platform::current().and_then(|p| libra2_ui::platform::userspace_package_target(p.id)).ok_or("Unsupported device.")?;
                parse(&std::fs::read(file).map_err(|e|e.to_string())?, platform, local).map(Outcome::Offer)
            }
        })();
        let _ = send.send(Event::Done(result));
    });
    Job { receive, size, bytes: 0, checking: false }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn addresses_are_https_except_explicit_private_bench() {
        assert!(url_ok("https://einkhub.com/update", false));
        assert!(url_ok("http://192.168.1.10:3111/package", true));
        for address in ["file:///etc/passwd", "http://example.com/x", "https://user@host/x", "https:///x", "https://host/x\n", "--output=x"] { assert!(!url_ok(address, true), "{address}"); }
        assert!(!url_ok("http://192.168.1.10/x", false));
    }
    #[test] fn listings_are_bounded_and_board_specific() {
        let good = br#"{"schema":1,"platform":"remarkable-1","url":"https://example.com/a","size":10,"build":2,"version":"test"}"#;
        assert!(parse(good, "remarkable-1", false).is_ok());
        assert!(parse(good, "remarkable-paper-pure", false).is_err());
        assert!(parse(&vec![b' '; 65537], "remarkable-1", false).is_err());
        assert!(parse(b"{}", "remarkable-1", false).is_err());
    }
}

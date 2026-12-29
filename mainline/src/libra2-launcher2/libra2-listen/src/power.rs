//! A playback hold is owned by PID, so the wrapper can clean up after a crash.
use std::{
    fs,
    io,
    path::PathBuf,
};
pub struct Hook {
    inner: libra2_ui::platform::session::Inhibitor,
}
impl Hook {
    pub fn new() -> Self {
        Self { inner: libra2_ui::platform::session::Inhibitor::from_env() }
    }
    fn at(path: PathBuf) -> Self {
        Self { inner: libra2_ui::platform::session::Inhibitor::at(path) }
    }
    pub fn ours(&self) -> bool {
        self.inner.ours()
    }
    pub fn take(&mut self) {
        match self.inner.take() {
            Ok(_) => {}
            Err(e) => eprintln!("Listen: cannot take playback power hold: {e}"),
        }
    }
    pub fn release(&mut self) {
        if let Err(e) = self.inner.release() {
            eprintln!("Listen: cannot release playback power hold: {e}");
        }
    }
}
pub struct Light {
    levels: Vec<(PathBuf, String)>,
}
impl Light {
    pub fn park() -> io::Result<Self> {
        let mut levels = vec![];
        for e in fs::read_dir(libra2_ui::sysfs::BACKLIGHT)?.flatten() {
            let p = e.path().join("brightness");
            if let Ok(value) = fs::read_to_string(&p) {
                levels.push((p, value));
            }
        }
        let light = Self { levels };
        let mut record = format!("{}\n", std::process::id());
        for (p, v) in &light.levels {
            record.push_str(&format!("{} {}\n", p.display(), v.trim()));
        }
        crate::library::atomic(
            &libra2_ui::hold::run_dir().join("libra2-listen-light"),
            record.as_bytes(),
        )?;
        for (p, _) in &light.levels {
            fs::write(p, "0")?;
        }
        Ok(light)
    }
}
impl Drop for Light {
    fn drop(&mut self) {
        for (p, v) in &self.levels {
            if let Err(e) = fs::write(p, v) {
                eprintln!("Listen: cannot restore frontlight {}: {e}", p.display());
            }
        }
        let _ = fs::remove_file(libra2_ui::hold::run_dir().join("libra2-listen-light"));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn will_not_take_or_remove_another_hold() {
        let p = std::env::temp_dir().join(format!("listen-hold-{}", std::process::id()));
        fs::write(&p, "other").unwrap();
        let mut h = Hook::at(p.clone());
        h.take();
        assert!(!h.ours());
        h.release();
        assert_eq!(fs::read_to_string(&p).unwrap(), "other");
        fs::remove_file(&p).unwrap();
        h.take();
        assert!(h.ours());
        h.release();
        assert!(!p.exists());
    }
}

/// Only lid switches: page and power keys stay in the shared input implementation.
pub struct Cover {
    files: Vec<std::fs::File>,
}
impl Cover {
    pub fn open() -> Self {
        use std::os::unix::fs::OpenOptionsExt;
        let mut files = vec![];
        if let Ok(entries) = fs::read_dir("/sys/class/input") {
            for e in entries.flatten() {
                let name = e.file_name();
                let name = name.to_string_lossy();
                if !name.starts_with("event") {
                    continue;
                }
                let caps =
                    fs::read_to_string(e.path().join("device/capabilities/sw")).unwrap_or_default();
                if caps
                    .split_whitespace()
                    .last()
                    .and_then(|s| u64::from_str_radix(s, 16).ok())
                    .map(|v| v & 1 == 1)
                    .unwrap_or(false)
                {
                    if let Ok(f) = fs::OpenOptions::new()
                        .read(true)
                        .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
                        .open(format!("/dev/input/{name}"))
                    {
                        files.push(f);
                    }
                }
            }
        }
        Self { files }
    }
    pub fn fds(&self) -> Vec<std::os::fd::RawFd> {
        use std::os::fd::AsRawFd;
        self.files.iter().map(|f| f.as_raw_fd()).collect()
    }
    pub fn poll(&mut self) -> Vec<bool> {
        use std::io::Read;
        #[repr(C)]
        struct InputEvent {
            time: libc::timeval,
            kind: u16,
            code: u16,
            value: i32,
        }
        let mut states = vec![];
        let mut bytes = vec![0u8; std::mem::size_of::<InputEvent>()];
        for f in &mut self.files {
            while let Ok(n) = f.read(&mut bytes) {
                if n != bytes.len() {
                    break;
                }
                let ev = unsafe { std::ptr::read_unaligned(bytes.as_ptr() as *const InputEvent) };
                if ev.kind == 5 && ev.code == 0 {
                    states.push(ev.value != 0)
                }
            }
        }
        states
    }
}

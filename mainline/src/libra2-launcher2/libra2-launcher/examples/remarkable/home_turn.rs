//! Home follows the two portraits on a board with the sensor, as the Kobo's
//! launcher does (libra2-ui/src/orient.rs has the rule and its reason).
//!
//! 23 September 2026: on the Paper Pure the reader turned with the device but
//! Home never did, so a left-handed reader holding it upside down had Home
//! upside down. libra2-orientd publishes one word to the orientation file on
//! every turn; this watches that file's directory, so a turn wakes the loop at
//! once, and answers the rotation Home should wear.
use std::{fs::File, io::Read, os::{fd::{AsRawFd, FromRawFd, RawFd}, unix::ffi::OsStrExt}, path::PathBuf};
use libra2_ui::{fb::Rotation, orient};

pub struct HomeTurn { path: PathBuf, watch: Option<File>, sensor: bool, native_portrait: bool }

impl HomeTurn {
    pub fn open(sensor: bool, native_portrait: bool) -> Self {
        let path = PathBuf::from(orient::file_path());
        let watch = if sensor { watch_directory(&path) } else { None };
        HomeTurn { path, watch, sensor, native_portrait }
    }

    /// The descriptor that wakes the loop when the daemon writes, if any.
    pub fn fd(&self) -> Option<RawFd> { self.watch.as_ref().map(|f| f.as_raw_fd()) }

    /// The rotation Home should wear now, or None to leave it as it is. With
    /// Auto rotate off it is the upright panel, so turning the choice off
    /// puts Home back the right way up at once.
    pub fn wanted(&mut self, auto: bool) -> Option<Rotation> {
        if let Some(watch) = self.watch.as_mut() {
            let mut bytes = [0u8; 1024];
            while matches!(watch.read(&mut bytes), Ok(n) if n > 0) {}
        }
        if !self.sensor { return None; }
        if !auto { return Some(Rotation::None); }
        orient::read(&self.path).ok().flatten().and_then(|o| o.home_rotation(self.native_portrait))
    }
}

fn watch_directory(path: &std::path::Path) -> Option<File> {
    let dir = path.parent()?;
    let name = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if fd < 0 { return None; }
    let file = unsafe { File::from_raw_fd(fd) };
    let mask = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO;
    if unsafe { libc::inotify_add_watch(fd, name.as_ptr(), mask) } < 0 {
        eprintln!("remarkable-session: orientation: cannot watch {}: {}", dir.display(),
            std::io::Error::last_os_error());
        return None;
    }
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_reads_the_published_word_and_holds_the_landscapes() {
        let dir = std::env::temp_dir().join(format!("inkhub-home-turn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("orientation");
        let mut turn = HomeTurn { path: path.clone(), watch: watch_directory(&path), sensor: true, native_portrait: true };
        assert!(turn.fd().is_some(), "the directory is watched");
        assert_eq!(turn.wanted(true), None, "no word yet, so nothing moves");
        std::fs::write(&path, "portrait-left\n").unwrap();
        assert_eq!(turn.wanted(true), Some(Rotation::Cw180), "upside down is the half turn");
        std::fs::write(&path, "landscape-buttons-up\n").unwrap();
        assert_eq!(turn.wanted(true), None, "a landscape is held");
        std::fs::write(&path, "portrait-right\n").unwrap();
        assert_eq!(turn.wanted(true), Some(Rotation::None), "upright again");
        std::fs::write(&path, "portrait-left\n").unwrap();
        assert_eq!(turn.wanted(false), Some(Rotation::None), "Auto rotate off is upright");
        let mut none = HomeTurn { path: path.clone(), watch: None, sensor: false, native_portrait: true };
        assert_eq!(none.wanted(true), None, "a board without the sensor never turns");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

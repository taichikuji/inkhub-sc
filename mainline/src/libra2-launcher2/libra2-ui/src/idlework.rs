//! Cooperative work ownership for transparent suspend.
//! The supervisor enables this only for a complete set of participating apps.
//! A work lock covers rendering and background work. It is released only at
//! an explicitly quiet wait, then reacquired before processing any input.
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

pub struct Work {
    file: Option<File>,
}

fn lock(file: &File, operation: i32) -> io::Result<()> {
    loop {
        if unsafe { libc::flock(file.as_raw_fd(), operation) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted { return Err(error); }
    }
}

impl Work {
    pub fn from_env() -> io::Result<Self> {
        match std::env::var_os("INKHUB_IDLE_WORK_LOCK") {
            Some(path) => Self::open(Path::new(&path)),
            None => Ok(Self { file: None }),
        }
    }

    /// A participant on the lock at `path`, whatever the environment says.
    /// For tests, which must not race each other through one variable.
    pub fn at(path: &Path) -> io::Result<Self> {
        Self::open(path)
    }

    /// Does this process take part at all? False when the session exported
    /// no lock, which is a device that never suspends behind the screen.
    pub fn participating(&self) -> bool {
        self.file.is_some()
    }

    fn open(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).create(true)
            .truncate(false).mode(0o600).custom_flags(libc::O_NOFOLLOW)
            .open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() || meta.nlink() != 1 || meta.uid() != unsafe { libc::geteuid() } {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "invalid idle work lock"));
        }
        lock(&file, libc::LOCK_SH)?;
        Ok(Self { file: Some(file) })
    }

    /// `quiet` must include background jobs, pending rendering and real timers.
    /// Errors are fatal to the participant: continuing would allow unowned work.
    pub fn wait<T>(&mut self, quiet: bool, wait: impl FnOnce() -> T) -> io::Result<T> {
        let Some(file) = self.file.as_ref().filter(|_| quiet) else { return Ok(wait()); };
        lock(file, libc::LOCK_UN)?;
        let result = wait();
        lock(file, libc::LOCK_SH)?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn work_blocks_suspend_and_quiet_wait_releases_it() {
        let path = std::env::temp_dir().join(format!("inkhub-idle-work-{}",std::process::id()));
        let mut work = Work::open(&path).unwrap();
        let other = OpenOptions::new().read(true).write(true).open(&path).unwrap();
        assert!(lock(&other,libc::LOCK_EX | libc::LOCK_NB).is_err());
        work.wait(false, || assert!(lock(&other,libc::LOCK_EX | libc::LOCK_NB).is_err())).unwrap();
        work.wait(true, || {
            lock(&other,libc::LOCK_EX | libc::LOCK_NB).unwrap();
            lock(&other,libc::LOCK_UN).unwrap();
        }).unwrap();
        assert!(lock(&other,libc::LOCK_EX | libc::LOCK_NB).is_err());
        drop(work);
        lock(&other,libc::LOCK_EX | libc::LOCK_NB).unwrap();
        drop(other);
        std::fs::remove_file(path).unwrap();
    }
}

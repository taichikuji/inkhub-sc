//! Serialize sleep preparation and publish ownership to the shared power daemon.
use std::{fs::{File,OpenOptions},io::{self,Write},os::fd::AsRawFd,path::Path};

pub struct SleepLock(File);
impl SleepLock {
    pub fn acquire(root:&Path)->io::Result<Self> {
        let mut file=OpenOptions::new().read(true).write(true).create(true).truncate(false)
            .open(root.join("run/power-sleep.lock"))?;
        if unsafe {libc::flock(file.as_raw_fd(),libc::LOCK_EX|libc::LOCK_NB)}!=0 {
            return Err(io::Error::last_os_error());
        }
        // Keep the inode in place. Unlinking it would allow two independent locks.
        // A crashed owner releases flock automatically; its old record is replaced.
        file.set_len(0)?;
        writeln!(file,"{} 1 0",std::process::id())?;
        Ok(Self(file))
    }
}
impl Drop for SleepLock {
    fn drop(&mut self) {
        if let Err(error)=self.0.set_len(0) {eprintln!("sleep lock cleanup failed: {error}");}
        // A concurrent fork can retain this open description until exec. Release
        // ownership explicitly after clearing the record, even if a copy exists.
        if unsafe {libc::flock(self.0.as_raw_fd(),libc::LOCK_UN)}!=0 {
            eprintln!("sleep lock release failed: {}",io::Error::last_os_error());
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn serializes_sleep_and_recovers_stale_record() {
        let root=std::env::temp_dir().join(format!("inkhub-sleep-lock-{}",std::process::id()));
        std::fs::create_dir_all(root.join("run")).unwrap();
        let path=root.join("run/power-sleep.lock");
        std::fs::write(&path,"999999 1 0\n").unwrap();
        let first=SleepLock::acquire(&root).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(),format!("{} 1 0\n",std::process::id()));
        assert!(SleepLock::acquire(&root).is_err());
        let inherited=first.0.try_clone().unwrap();
        drop(first);
        assert_eq!(std::fs::read_to_string(&path).unwrap(),"");
        drop(SleepLock::acquire(&root).unwrap());
        drop(inherited);
        std::fs::remove_dir_all(root).unwrap();
    }
}

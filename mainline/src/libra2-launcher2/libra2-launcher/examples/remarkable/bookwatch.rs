//! Observe completed imports and removals without polling every EPUB.
use std::{fs::File, io::{self, Read}, os::{fd::{AsRawFd, FromRawFd, RawFd}, unix::ffi::OsStrExt}, path::{Path,PathBuf}, time::{Duration, Instant}};

pub struct BookWatch { root: PathBuf, file: File, changed: Option<Instant> }
impl BookWatch {
    pub fn open(path: &Path) -> io::Result<Self> {
        let name=std::ffi::CString::new(path.as_os_str().as_bytes())?;
        let fd=unsafe { libc::inotify_init1(libc::IN_NONBLOCK|libc::IN_CLOEXEC) };
        if fd<0 { return Err(io::Error::last_os_error()); }
        let file=unsafe { File::from_raw_fd(fd) };
        let mask=libc::IN_CREATE|libc::IN_CLOSE_WRITE|libc::IN_MOVED_TO|libc::IN_MOVED_FROM|libc::IN_DELETE|libc::IN_DELETE_SELF|libc::IN_MOVE_SELF;
        if unsafe { libc::inotify_add_watch(fd,name.as_ptr(),mask) }<0 { return Err(io::Error::last_os_error()); }
        for directory in super::booktree::scan(path)?.directories {
            if directory==path {continue;}
            let name=std::ffi::CString::new(directory.as_os_str().as_bytes())?;
            if unsafe {libc::inotify_add_watch(fd,name.as_ptr(),mask)}<0 {return Err(io::Error::last_os_error());}
        }
        Ok(Self { root:path.to_owned(),file,changed:None })
    }
    pub fn fd(&self) -> RawFd { self.file.as_raw_fd() }
    pub fn pending(&self) -> bool { self.changed.is_some() }
    pub fn poll(&mut self, now: Instant) -> io::Result<bool> {
        let mut bytes=[0u8;8192];
        loop {
            match self.file.read(&mut bytes) {
                Ok(0)=>break,
                Ok(n)=>{
                    let mut at=0;
                    while at+16<=n {
                        let mask=u32::from_ne_bytes(bytes[at+4..at+8].try_into().unwrap());
                        let len=u32::from_ne_bytes(bytes[at+12..at+16].try_into().unwrap()) as usize;
                        if mask & (libc::IN_IGNORED|libc::IN_DELETE_SELF|libc::IN_MOVE_SELF)!=0 {
                            return Err(io::Error::new(io::ErrorKind::NotFound,"Library directory moved or removed"));
                        }
                        if mask & libc::IN_CREATE==0 || mask & libc::IN_ISDIR!=0 {self.changed=Some(now);}
                        at+=16+len;
                    }
                },
                Err(e) if e.kind()==io::ErrorKind::WouldBlock=>break,
                Err(e) if e.kind()==io::ErrorKind::Interrupted=>continue,
                Err(e)=>return Err(e),
            }
        }
        if self.changed.is_some_and(|at|now.duration_since(at)>=Duration::from_millis(350)) {
            *self=Self::open(&self.root)?; return Ok(true);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new() -> Self {
            static N: std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
            let p=std::env::temp_dir().join(format!("rm-bookwatch-{}-{}",std::process::id(),N.fetch_add(1,std::sync::atomic::Ordering::Relaxed)));
            std::fs::create_dir_all(&p).unwrap(); Self(p)
        }
    }
    impl Drop for Scratch { fn drop(&mut self) { let _=std::fs::remove_dir_all(&self.0); } }
    #[test]
    fn existing_and_new_subfolders_are_watched() {
        let s=Scratch::new();std::fs::create_dir(s.0.join("old")).unwrap();
        let mut watch=BookWatch::open(&s.0).unwrap();let now=Instant::now();
        std::fs::write(s.0.join("old/one.epub"),b"book").unwrap();
        watch.poll(now).unwrap();assert!(watch.poll(now+Duration::from_secs(1)).unwrap());
        std::fs::create_dir(s.0.join("new")).unwrap();
        watch.poll(now+Duration::from_secs(2)).unwrap();assert!(watch.poll(now+Duration::from_secs(3)).unwrap());
        std::fs::write(s.0.join("new/two.epub"),b"book").unwrap();
        watch.poll(now+Duration::from_secs(4)).unwrap();assert!(watch.poll(now+Duration::from_secs(5)).unwrap());
    }
    #[test]
    fn imports_wait_until_the_writer_closes_and_then_settle() {
        let s=Scratch::new(); let mut watch=BookWatch::open(&s.0).unwrap(); let now=Instant::now();
        let mut book=File::create(s.0.join("book.epub")).unwrap(); book.write_all(b"book").unwrap();
        assert!(!watch.poll(now).unwrap()); assert!(!watch.pending());
        drop(book); assert!(!watch.poll(now).unwrap()); assert!(watch.pending());
        assert!(watch.poll(now+Duration::from_millis(400)).unwrap()); assert!(!watch.pending());
        assert!(!watch.poll(now+Duration::from_secs(1)).unwrap());
    }
    #[test]
    fn rename_and_removal_each_invalidate_the_library() {
        let s=Scratch::new(); std::fs::write(s.0.join("book.epub"),b"book").unwrap();
        let mut watch=BookWatch::open(&s.0).unwrap(); let now=Instant::now();
        std::fs::rename(s.0.join("book.epub"),s.0.join("renamed.epub")).unwrap();
        watch.poll(now).unwrap(); assert!(watch.poll(now+Duration::from_secs(1)).unwrap());
        std::fs::remove_file(s.0.join("renamed.epub")).unwrap();
        watch.poll(now+Duration::from_secs(2)).unwrap(); assert!(watch.poll(now+Duration::from_secs(3)).unwrap());
    }
    #[test]
    fn a_removed_directory_reports_that_the_watch_needs_reopening() {
        let s=Scratch::new(); let books=s.0.join("books"); std::fs::create_dir(&books).unwrap();
        let mut watch=BookWatch::open(&books).unwrap(); std::fs::remove_dir(&books).unwrap();
        assert_eq!(watch.poll(Instant::now()).unwrap_err().kind(),io::ErrorKind::NotFound);
        std::fs::create_dir(&books).unwrap(); assert!(BookWatch::open(&books).is_ok());
    }
    #[test]
    fn a_batch_waits_for_its_last_completed_write() {
        let s=Scratch::new(); let mut watch=BookWatch::open(&s.0).unwrap(); let now=Instant::now();
        std::fs::write(s.0.join("one.epub"),b"one").unwrap(); watch.poll(now).unwrap();
        std::fs::write(s.0.join("two.epub"),b"two").unwrap(); watch.poll(now+Duration::from_millis(300)).unwrap();
        assert!(!watch.poll(now+Duration::from_millis(400)).unwrap());
        assert!(watch.poll(now+Duration::from_millis(700)).unwrap());
    }
}

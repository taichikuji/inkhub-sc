//! Bounded, cancellable cover extraction for larger Home artwork.
use std::{collections::{HashSet,VecDeque}, path::{Path,PathBuf}, process::{Child,Command,Stdio}};
use std::os::unix::fs::MetadataExt;

pub const WIDTH: u32 = 768;
pub const HEIGHT: u32 = 1024;
const KEEP: usize = 24;

/// A changed or replaced source gets another cache key. Reading annotations
/// does not change the EPUB's metadata or invalidate its artwork.
pub fn path(dir: &Path, source: &Path) -> Option<PathBuf> {
    let m=source.metadata().ok()?;
    if !m.is_file() { return None; }
    // FAT inode numbers change on remount. File identity is the path plus
    // size and modification/change timestamps, so a reboot reuses artwork.
    Some(dir.join(format!("{}-{}-{}-{}-{}-{}.pgm",
        libra2_ui::store::digest_of(source),m.len(),
        m.mtime(),m.mtime_nsec(),m.ctime(),m.ctime_nsec())))
}
fn valid(path: &Path) -> bool {
    crate::recents::thumb_at(path).is_some_and(|g|g.w>0 && g.h>0 && g.w<=WIDTH as usize && g.h<=HEIGHT as usize)
}
#[derive(Clone)]
struct Job { source: PathBuf, output: PathBuf }
pub struct Covers {
    dir: PathBuf,
    reader: PathBuf,
    queue: VecDeque<Job>,
    running: Option<(Job,Child)>,
    wanted: HashSet<PathBuf>,
    settled: HashSet<PathBuf>,
    dirty: bool,
    prune_pending: bool,
    started: Option<std::time::Instant>,
}
impl Covers {
    pub fn new(dir: PathBuf, reader: PathBuf) -> std::io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        // A cancelled writer may have left its atomic-write staging file.
        for entry in std::fs::read_dir(&dir)?.filter_map(Result::ok) {
            if entry.path().extension().is_some_and(|e|e=="new") && entry.file_type()?.is_file() {
                std::fs::remove_file(entry.path())?;
            }
        }
        Ok(Self { dir,reader,queue:VecDeque::new(),running:None,wanted:HashSet::new(),settled:HashSet::new(),dirty:false,prune_pending:true,started:None })
    }
    pub fn want(&mut self, sources: &[PathBuf]) {
        let jobs: Vec<_>=sources.iter().filter_map(|source|path(&self.dir,source)
            .map(|output|Job {source:source.clone(),output})).collect();
        self.prune_pending=true;
        self.settled.retain(|p|jobs.iter().any(|j|&j.output==p));
        self.wanted=jobs.iter().map(|j|j.output.clone()).collect();
        self.queue.retain(|j|self.wanted.contains(&j.output));
        for job in jobs {
            if self.settled.contains(&job.output) || job.output.with_extension("none").is_file()
                || self.running.as_ref().is_some_and(|(j,_)|j.output==job.output)
                || self.queue.iter().any(|j|j.output==job.output) { continue; }
            if valid(&job.output) { continue; }
            let _=std::fs::remove_file(&job.output);
            self.queue.push_back(job);
        }
    }
    pub fn working(&self) -> bool { self.running.is_some() || !self.queue.is_empty() }
    /// Reap without waiting. Publish once at the end of a batch so each cover
    /// does not cause another full-screen refresh while Home is visible.
    pub fn step(&mut self) -> bool {
        if self.started.is_some_and(|at|at.elapsed()>=std::time::Duration::from_secs(120)) {
            if let Some((job,mut child))=self.running.take() {
                let _=child.kill(); let _=child.wait();
                let _=std::fs::remove_file(job.output.with_extension("new"));
                self.settled.insert(job.output);
                self.prune_pending=true;
                eprintln!("cover extraction exceeded two minutes and was stopped");
            }
            self.started=None;
        }
        let ended=self.running.as_mut().map(|(_,child)|child.try_wait());
        if let Some(result)=ended {
            match result {
                Ok(None) => return false,
                result => {
                    self.started=None;
                    let (job,mut child)=self.running.take().unwrap();
                    if result.is_err() { let _=child.kill(); let _=child.wait(); }
                    if matches!(result,Ok(Some(status)) if status.success()) {
                        if valid(&job.output) { self.dirty=true; }
                        else if !job.output.exists() { let _=std::fs::write(job.output.with_extension("none"),b""); }
                    }
                    if !matches!(result,Ok(Some(status)) if status.success()) {
                        eprintln!("cover extraction failed: {result:?}");
                    }
                    self.prune_pending=true;
                    let _=std::fs::remove_file(job.output.with_extension("new"));
                    self.settled.insert(job.output);
                }
            }
        }
        if let Some(job)=self.queue.pop_front() {
            match Command::new(&self.reader).arg("--thumb").arg(&job.source).arg(&job.output)
                .arg(WIDTH.to_string()).arg(HEIGHT.to_string())
                .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
                Ok(child) => {
                    unsafe { libc::setpriority(libc::PRIO_PROCESS,child.id(),19); }
                    self.started=Some(std::time::Instant::now());
                    self.running=Some((job,child));
                }
                Err(error) => { eprintln!("cover extraction could not start: {error}"); self.settled.insert(job.output); }
            }
        }
        if !self.working() {
            if std::mem::take(&mut self.prune_pending) { self.prune(); }
            return std::mem::take(&mut self.dirty);
        }
        false
    }
    pub fn pause(&mut self) {
        self.started=None;
        if let Some((job,mut child))=self.running.take() {
            let _=child.kill(); let _=child.wait();
            let _=std::fs::remove_file(job.output.with_extension("new"));
            if valid(&job.output) { self.dirty=true; }
            else if self.wanted.contains(&job.output) { self.queue.push_front(job); }
        }
    }
    fn prune(&self) {
        let mut files: Vec<_>=std::fs::read_dir(&self.dir).into_iter().flatten().filter_map(Result::ok)
            .filter(|e|e.path().extension().is_some_and(|x|x=="pgm" || x=="none"))
            .filter_map(|e|e.metadata().ok().filter(|m|m.is_file()).map(|m|(m.modified().ok(),e.path()))).collect();
        files.sort();
        let mut excess=files.len().saturating_sub(KEEP);
        for (_,file) in files {
            if excess==0 { break; }
            if self.wanted.contains(&file.with_extension("pgm")) { continue; }
            if std::fs::remove_file(file).is_ok() { excess-=1; }
        }
    }
}
impl Drop for Covers { fn drop(&mut self) { self.pause(); } }

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
            let p=std::env::temp_dir().join(format!("inkhub-art-{}-{}",std::process::id(),NEXT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)));
            std::fs::create_dir_all(&p).unwrap(); Self(p)
        }
        fn reader(&self, body: &str) -> PathBuf {
            let p=self.0.join("reader"); std::fs::write(&p,format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p,std::fs::Permissions::from_mode(0o755)).unwrap(); p
        }
    }
    impl Drop for Scratch { fn drop(&mut self) { let _=std::fs::remove_dir_all(&self.0); } }
    #[test]
    fn source_changes_invalidate_but_sidecars_do_not() {
        let s=Scratch::new(); let book=s.0.join("book.epub"); std::fs::write(&book,b"first").unwrap();
        let first=path(&s.0,&book).unwrap(); std::fs::write(s.0.join("book.notes"),b"annotation").unwrap();
        assert_eq!(path(&s.0,&book).unwrap(),first);
        std::fs::write(&book,b"different source").unwrap(); assert_ne!(path(&s.0,&book).unwrap(),first);
    }
    #[test]
    fn a_batch_makes_bounded_covers_once() {
        let s=Scratch::new(); let book=s.0.join("book.epub"); std::fs::write(&book,b"book").unwrap();
        let reader=s.reader("test \"$1\" = --thumb && test \"$4\" = 768 && test \"$5\" = 1024 || exit 1\nprintf 'P5\\n1 1\\n255\\n\\000' > \"$3\"");
        let mut c=Covers::new(s.0.join("cache"),reader).unwrap(); c.want(&[book.clone(),book.clone()]);
        assert_eq!(c.queue.len(),1);
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5); let mut changed=false;
        while c.working() && std::time::Instant::now()<deadline { changed|=c.step(); std::thread::sleep(std::time::Duration::from_millis(10)); }
        assert!(!c.working()); assert!(changed); assert!(valid(&path(&c.dir,&book).unwrap()));
        c.want(&[book]); assert!(!c.working());
    }
    #[test]
    fn pause_reaps_the_decoder_and_keeps_the_request() {
        let s=Scratch::new(); let book=s.0.join("book.epub"); std::fs::write(&book,b"book").unwrap();
        let reader=s.reader("exec sleep 30"); let mut c=Covers::new(s.0.join("cache"),reader).unwrap();
        c.want(&[book]); c.step(); let pid=c.running.as_ref().unwrap().1.id(); c.pause();
        assert!(c.running.is_none()); assert_eq!(c.queue.len(),1);
        assert_eq!(unsafe {libc::kill(pid as i32,0)},-1);
    }
    #[test]
    fn an_overdue_decoder_is_reaped_without_restarting() {
        let s=Scratch::new(); let book=s.0.join("book.epub"); std::fs::write(&book,b"book").unwrap();
        let reader=s.reader("exec sleep 30"); let mut c=Covers::new(s.0.join("cache"),reader).unwrap();
        c.want(&[book.clone()]); c.step();
        c.started=Some(std::time::Instant::now()-std::time::Duration::from_secs(121));
        c.step(); assert!(!c.working());
        c.want(&[book]); assert!(!c.working());
    }
    #[test]
    fn pruning_retains_visible_covers_and_bounds_old_files() {
        let s=Scratch::new(); let mut c=Covers::new(s.0.join("cache"),s.0.join("reader")).unwrap();
        for i in 0..40 { std::fs::write(c.dir.join(format!("{i:02}.pgm")),b"cached").unwrap(); }
        let keep=c.dir.join("00.pgm"); c.wanted.insert(keep.clone()); c.prune();
        assert!(keep.is_file()); assert_eq!(std::fs::read_dir(&c.dir).unwrap().count(),KEEP);
    }
}

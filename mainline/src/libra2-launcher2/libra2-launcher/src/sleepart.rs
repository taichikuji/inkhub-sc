//! One cancellable, low-priority sleep-image fitter. No work is started by sleep.
use std::{collections::HashSet, path::{Path, PathBuf}, process::{Child, Command, Stdio}, time::{Duration, Instant}};
use libra2_ui::sleepimages;

struct Job { child: Child, source: PathBuf, plate: PathBuf, temporary: PathBuf, id: String, began: Instant }
pub struct Worker { reader: PathBuf, job: Option<Job>, failed: HashSet<String>, input_at: Instant, looked: Option<Instant> }
impl Worker {
    pub fn new() -> Self { Self::with_reader("/apps/reader/libra2-reader".into()) }
    pub fn with_reader(reader: PathBuf) -> Self { Self { reader, job: None, failed: HashSet::new(), input_at: Instant::now(), looked: None } }
    pub fn input(&mut self) { self.input_at = Instant::now(); self.cancel(); }
    fn cancel(&mut self) {
        if let Some(mut job) = self.job.take() {
            let _ = job.child.kill(); let _ = job.child.wait();
            let _ = std::fs::remove_file(job.temporary);
        }
    }
    pub fn tick(&mut self, dir: &Path, allowed: bool) -> bool {
        if !allowed { self.cancel(); return false; }
        if let Some(job) = self.job.as_mut() {
            let result = job.child.try_wait();
            if matches!(result, Ok(None)) && job.began.elapsed() < Duration::from_secs(30) { return false; }
            let success = matches!(result, Ok(Some(s)) if s.success());
            let mut job = self.job.take().unwrap();
            let _ = job.child.kill(); let _ = job.child.wait();
            let published = success && sleepimages::finish(&job.source, &job.plate, &job.id, &job.temporary);
            if !published { self.failed.insert(job.id); }
            let _ = std::fs::remove_file(job.temporary);
            self.looked = None;
            return published;
        }
        if self.input_at.elapsed() < Duration::from_secs(10) { return false; }
        if self.looked.is_some_and(|at| at.elapsed() < Duration::from_secs(30)) { return false; }
        self.looked = Some(Instant::now());
        if let Some((source, plate, id)) = sleepimages::pending(dir, &mut self.failed) {
            let temporary = plate.with_extension("preparing");
            let mut command = Command::new(&self.reader);
            command.arg("--fit").arg(&source).arg(&temporary).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            match command.spawn() {
                Ok(child) => {
                    // SAFETY: only changes the priority of our own child.
                    unsafe { libc::setpriority(libc::PRIO_PROCESS, child.id(), 19); }
                    self.job = Some(Job { child, source, plate, temporary, id, began: Instant::now() });
                }
                Err(_) => { self.failed.insert(id); }
            }
        }
        false
    }
}
impl Drop for Worker { fn drop(&mut self) { self.cancel(); } }

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn interaction_cancels_and_reaps_our_worker() {
        let temporary=std::env::temp_dir().join(format!("sleep-worker-{}",std::process::id()));
        std::fs::write(&temporary,b"partial").unwrap();
        let child=Command::new("sleep").arg("30").spawn().unwrap();
        let pid=child.id();
        let mut worker=Worker::new();
        worker.job=Some(Job { child, source: temporary.clone(), plate: temporary.clone(), temporary: temporary.clone(), id: "test".into(), began: Instant::now() });
        worker.input();
        assert!(worker.job.is_none());
        assert!(!temporary.exists());
        assert!(worker.failed.is_empty(),"cancelled work must remain retryable");
        // SAFETY: probing the child pid, without sending a signal.
        assert_eq!(unsafe { libc::kill(pid as i32,0) },-1,"child was reaped");
    }
}

//! One cancellable annotation-export process group. The launcher owns the
//! result sheet; the reader owns decoding and atomic Markdown replacement.
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
pub struct Job(Child);
impl Job {
    pub fn start(data: &std::path::Path, cache: &std::path::Path) -> std::io::Result<Self> {
        Self::launch(Command::new("/apps/reader/libra2-reader").arg("--export-all-notes"), data, cache)
    }
    fn launch(command: &mut Command, data: &std::path::Path, cache: &std::path::Path) -> std::io::Result<Self> {
        command.env("LIBRA2_DATA_DIR", data).env("LIBRA2_STATE_DIR", cache)
            .process_group(0).stdout(Stdio::piped()).spawn().map(Self)
    }
    pub fn poll(&mut self) -> Option<String> {
        match self.0.try_wait() {
            Ok(None) => None,
            Ok(Some(status)) => {
                let mut message = String::new();
                if let Some(stdout) = self.0.stdout.take() {
                    let _ = stdout.take(4096).read_to_string(&mut message);
                }
                if message.trim().is_empty() {
                    message = if status.success() { "Export finished." } else {
                        "Export failed. Your previous notes files were kept."
                    }.into();
                }
                Some(message.trim().into())
            }
            Err(e) => Some(format!("Could not finish export: {e}")),
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            unsafe { libc::kill(-(self.0.id() as i32), libc::SIGTERM); }
            let _ = self.0.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    #[test]
    fn worker_gets_reader_paths_and_reports_result() {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg("printf '%s|%s' \"$LIBRA2_DATA_DIR\" \"$LIBRA2_STATE_DIR\"");
        let mut job = Job::launch(&mut command,Path::new("/card/reader data"),Path::new("/cache/reader")).unwrap();
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(3);
        loop {
            if let Some(result)=job.poll() { assert_eq!(result,"/card/reader data|/cache/reader"); break; }
            assert!(std::time::Instant::now()<deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    #[test]
    fn cancellation_reaps_the_worker() {
        let job=Job::launch(Command::new("/bin/sleep").arg("60"),Path::new("/card"),Path::new("/cache")).unwrap();
        let pid=job.0.id() as i32;
        drop(job);
        assert_eq!(unsafe {libc::kill(pid,0)},-1);
        assert_eq!(std::io::Error::last_os_error().raw_os_error(),Some(libc::ESRCH));
    }
}

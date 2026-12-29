//! Private browser sharing, with a bounded helper and central sleep shutdown.
use std::{cell::RefCell, io::{self, Read}, os::{fd::AsRawFd, unix::process::CommandExt}, path::{Path, PathBuf},
    process::{Command, Stdio}, rc::Rc, sync::mpsc::{self, Receiver}, time::{Duration, Instant}};
use libra2_launcher::{calibre, share::{self, Job, Page}, MainWindow};
use slint::ComponentHandle;

type Reply = (bool, String, String);

fn run(helper: &Path, job: Job, limit: Duration) -> io::Result<Reply> {
    let mut command=Command::new(helper);
    command.arg(job.word());
    run_command(command,limit)
}

pub(super) fn run_command(command: Command, limit: Duration) -> io::Result<Reply> {
    run_observed(command,limit,|_|true)
}

/// The observer sees accumulated stdout and may cancel the whole process group.
pub(super) fn run_observed(mut command: Command, limit: Duration,
    mut observe: impl FnMut(&[u8])->bool) -> io::Result<Reply> {
    // THE GADGET INTERFACE, HANDED TO EVERY HELPER FROM THE ONE PLACE
    // THAT KNOWS IT. The helpers under bin/ are shell and cannot read
    // inkhub-platform's profile, and the two that care about the cable
    // (remarkable-usb-share and remarkable-share --usb) said "usb0"
    // outright, which is the wrong interface on the reMarkable 2. Every
    // helper this session runs is spawned through here, so this is the
    // one place the profile has to reach; the scripts keep usb0 as their
    // default for a hand run with no session in front of them.
    command.env("INKHUB_USB_IFACE", libra2_ui::sysfs::usb_iface());
    let mut child=command.process_group(0)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let started=Instant::now();
    let result=(|| {
        let mut stdout=child.stdout.take().unwrap();
        let mut stderr=child.stderr.take().unwrap();
        nonblocking(&stdout)?; nonblocking(&stderr)?;
        let (mut out,mut err)=(Vec::new(),Vec::new());
        let (mut out_done,mut err_done)=(false,false);
        let mut status=None;
        loop {
            if !observe(&out) {
                return Err(io::Error::new(io::ErrorKind::Interrupted,"Transfer cancelled."));
            }
            if started.elapsed() >= limit {
                return Err(io::Error::new(io::ErrorKind::TimedOut,"The helper did not respond. Try again."));
            }
            if !out_done { out_done=drain(&mut stdout,&mut out)?; }
            if !err_done { err_done=drain(&mut stderr,&mut err)?; }
            if status.is_none() { status=child.try_wait()?; }
            if let Some(status)=status {
                // A child of the helper may still hold a pipe after its parent
                // exits. Keep the deadline active until both pipes reach EOF.
                if out_done && err_done {
                    return Ok((status.success(),String::from_utf8_lossy(&out).into_owned(),
                        String::from_utf8_lossy(&err).into_owned()));
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    })();
    if result.is_err() {
        // Include the lock wrapper and its children on every failure path.
        // Successful start helpers may deliberately leave a redirected server.
        unsafe { libc::kill(-(child.id() as i32),libc::SIGKILL); }
        // Also address the parent directly: group termination can race group
        // creation or fail if a helper changed its process group.
        let _=child.kill();
        let _=child.wait();
    }
    result
}

fn nonblocking(pipe: &impl AsRawFd) -> io::Result<()> {
    let fd=pipe.as_raw_fd();
    let flags=unsafe {libc::fcntl(fd,libc::F_GETFL)};
    if flags<0 || unsafe {libc::fcntl(fd,libc::F_SETFL,flags|libc::O_NONBLOCK)}<0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn drain(pipe: &mut impl Read, saved: &mut Vec<u8>) -> io::Result<bool> {
    let mut bytes=[0;8192];
    // Bound both stored output and work per pass so a continuously writing
    // helper cannot starve its stderr, exit check or deadline.
    for _ in 0..8 {
        match pipe.read(&mut bytes) {
            Ok(0)=>return Ok(true),
            Ok(n)=> {
                if saved.len()+n>256*1024 {
                    return Err(io::Error::other("The helper returned too much output."));
                }
                saved.extend_from_slice(&bytes[..n]);
            },
            Err(e) if e.kind()==io::ErrorKind::WouldBlock=>return Ok(false),
            Err(e) if e.kind()==io::ErrorKind::Interrupted=>continue,
            Err(e)=>return Err(e),
        }
    }
    Ok(false)
}

pub fn stop(root: &Path) -> io::Result<()> {
    let mut failure=None;
    for name in ["remarkable-share", "remarkable-calibre", "remarkable-usb-share"] {
        let helper=root.join("bin").join(name);
        if !helper.is_file() { continue; }
        let result=run(&helper,Job::Stop,Duration::from_secs(20)).and_then(|(ok,_,err)| {
            if ok { Ok(()) } else { Err(io::Error::other(err.trim().to_string())) }
        });
        if let Err(error)=result { if failure.is_none() { failure=Some(error); } }
    }
    match failure { Some(error)=>Err(error),None=>Ok(()) }
}

struct Calibre {
    helper: PathBuf,
    page: calibre::Page,
    pending: Option<Receiver<Reply>>,
    checked: Instant,
}
impl Calibre {
    fn ask(&mut self, job: calibre::Job) {
        if self.pending.is_some() { return; }
        self.page.began(job);
        let helper=self.helper.clone();let (tx,rx)=mpsc::channel();
        self.pending=Some(rx);
        std::thread::spawn(move || {
            let mut command=Command::new(helper);command.arg(job.word());
            let reply=run_command(command,Duration::from_secs(20))
                .unwrap_or_else(|error|(false,String::new(),format!("libra2-calibre: {error}")));
            let _=tx.send(reply);
        });
    }
    fn poll(&mut self, active: bool, touching: bool) -> bool {
        let reply=self.pending.as_ref().and_then(|rx|match rx.try_recv() {
            Ok(reply)=>Some(reply),
            Err(mpsc::TryRecvError::Disconnected)=>Some((false,String::new(),"libra2-calibre: The helper stopped responding.".into())),
            Err(mpsc::TryRecvError::Empty)=>None,
        });
        let changed=reply.is_some();
        if let Some((ok,out,err))=reply {
            self.pending=None;let job=self.page.running;
            self.page.finished(ok,&out,&err);self.checked=Instant::now();
            if job!=Some(calibre::Job::Status) { self.ask(calibre::Job::Status); }
        }
        if !touching && (active || self.page.connected()) && self.checked.elapsed()>=calibre::POLL {
            self.ask(calibre::Job::Status);
        }
        changed
    }
}

pub struct Sharing {
    calibre: Calibre,
    helper: PathBuf,
    page: Page,
    pending: Option<Receiver<Reply>>,
    checked: Instant,
}
impl Sharing {
    pub fn changing(&self)->bool {self.page.running.is_some_and(|j|j!=Job::Status) || self.calibre.page.running.is_some_and(|j|j!=calibre::Job::Status)}
    pub fn working(&self) -> bool { self.pending.is_some() || self.calibre.pending.is_some() }
    fn ask(&mut self, job: Job) {
        if self.working() { return; }
        self.page.began(job);
        let helper=self.helper.clone();
        let (tx,rx)=mpsc::channel();
        self.pending=Some(rx);
        std::thread::spawn(move || {
            let reply=run(&helper,job,Duration::from_secs(20))
                .unwrap_or_else(|err|(false,String::new(),err.to_string()));
            let _=tx.send(reply);
        });
    }
    fn publish(&self, ui: &MainWindow) {
        share::publish(ui,&self.page);
        ui.set_share_calibre_on(self.calibre.page.connected());
        let notice=self.calibre.page.notice();
        if !notice.is_empty() && self.page.notice.is_empty() { ui.set_share_notice(notice.into()); }
        if self.page.stage==share::Stage::Missing {
            ui.set_share_body(slint::ModelRc::new(slint::VecModel::from(vec![
                "Wi-Fi sharing is not installed in this build.".into()])));
        }
    }
    pub fn poll(&mut self, ui: &MainWindow, touching: bool) {
        if self.calibre.poll(ui.get_screen()=="share",touching) { self.publish(ui); }
        let reply=self.pending.as_ref().and_then(|rx|match rx.try_recv() {
            Ok(reply)=>Some(reply),
            Err(mpsc::TryRecvError::Disconnected)=>Some((false,String::new(),"Wi-Fi sharing stopped responding.".into())),
            Err(mpsc::TryRecvError::Empty)=>None,
        });
        if let Some((ok,out,err))=reply {
            self.pending=None;
            let job=self.page.running;
            self.page.finished(ok,&out,&err);
            self.checked=Instant::now();
            if job!=Some(Job::Status) { self.ask(Job::Status); }
            self.publish(ui);
        }
        if !touching && !self.working() && (ui.get_screen()=="share" || self.page.serving())
            && self.checked.elapsed()>=share::POLL {
            self.ask(Job::Status);
        }
    }
}

pub fn attach(ui: &MainWindow, root: &Path) -> Rc<RefCell<Sharing>> {
    let state=Rc::new(RefCell::new(Sharing { helper:root.join("bin/remarkable-share"),
        calibre:Calibre {helper:root.join("bin/remarkable-calibre"),page:calibre::Page::new(),pending:None,checked:Instant::now()},
        page:Page::new(),pending:None,checked:Instant::now() }));
    { let state=state.clone();let weak=ui.as_weak();ui.on_share_open(move || {
        let Some(ui)=weak.upgrade() else {return};
        let mut s=state.borrow_mut();
        s.ask(Job::Status);
        s.calibre.ask(calibre::Job::Status);
        ui.set_screen("share".into());s.publish(&ui);
    }); }
    { let state=state.clone();let weak=ui.as_weak();ui.on_share_toggled(move || {
        let Some(ui)=weak.upgrade() else {return};
        let mut s=state.borrow_mut();
        let job=if s.page.serving() {Job::Stop} else {Job::Start};
        if (job==Job::Start && s.page.can_start()) || (job==Job::Stop && s.page.can_stop()) { s.ask(job); }
        s.publish(&ui);
    }); }
    { let state=state.clone();let weak=ui.as_weak();ui.on_share_calibre_toggled(move || {
        if let Some(ui)=weak.upgrade() {
            let mut s=state.borrow_mut();
            let job=if s.calibre.page.connected() {calibre::Job::Stop} else {calibre::Job::Start};
            if (job==calibre::Job::Start && s.calibre.page.can_start()) ||
                (job==calibre::Job::Stop && s.calibre.page.can_stop()) { s.calibre.ask(job); }
            s.publish(&ui);
        }
    }); }
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    #[test]
    fn sleep_stops_all_helpers_even_if_first_fails() {
        let dir=std::env::temp_dir().join(format!("rm-transfer-stop-{}",std::process::id()));
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        for (name,status) in [("remarkable-share",1),("remarkable-calibre",0),("remarkable-usb-share",0)] {
            let path=dir.join("bin").join(name);
            std::fs::write(&path,format!("#!/bin/sh\ntest \"$1\" = stop || exit 9\ntouch '{}'/{}.stopped\nexit {status}\n",dir.display(),name)).unwrap();
            std::fs::set_permissions(path,std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        assert!(stop(&dir).is_err());
        assert!(dir.join("remarkable-share.stopped").exists());
        assert!(dir.join("remarkable-calibre.stopped").exists());
        assert!(dir.join("remarkable-usb-share.stopped").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn timed_out_helpers_cannot_start_late() {
        let dir=std::env::temp_dir().join(format!("rm-share-timeout-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script=dir.join("helper");
        let marker=dir.join("late");
        std::fs::write(&script,format!("#!/bin/sh\nsleep 1\ntouch '{}'\n",marker.display())).unwrap();
        std::fs::set_permissions(&script,std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(run(&script,Job::Start,Duration::from_millis(80)).unwrap_err().kind(),io::ErrorKind::TimedOut);
        std::thread::sleep(Duration::from_millis(1100));
        assert!(!marker.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn missing_helper_does_not_claim_success() {
        assert!(!matches!(run(Path::new("/no/inkhub/share"),Job::Start,Duration::from_secs(1)),Ok((true,_,_))));
    }
    #[test]
    fn output_larger_than_a_pipe_is_drained_before_exit() {
        let mut command=Command::new("sh");
        command.args(["-c","dd if=/dev/zero bs=1024 count=160 2>/dev/null; dd if=/dev/zero bs=1024 count=160 1>&2 2>/dev/null"]);
        let (ok,out,err)=run_command(command,Duration::from_secs(5)).unwrap();
        assert!(ok); assert_eq!(out.len(),160*1024); assert_eq!(err.len(),160*1024);
    }
    #[test]
    fn inherited_pipes_do_not_escape_the_deadline() {
        let mut command=Command::new("sh");
        command.args(["-c","sleep 3 & exit 0"]);
        let started=Instant::now();
        let error=run_command(command,Duration::from_millis(150)).unwrap_err();
        assert_eq!(error.kind(),io::ErrorKind::TimedOut);
        assert!(started.elapsed()<Duration::from_secs(2));
    }
    #[test]
    fn unlimited_output_is_rejected() {
        let mut command=Command::new("sh");
        command.args(["-c","exec cat /dev/zero"]);
        let error=run_command(command,Duration::from_secs(5)).unwrap_err();
        assert_eq!(error.to_string(),"The helper returned too much output.");
    }
    #[test]
    fn observer_cancellation_stops_the_helper() {
        let mut command=Command::new("sh");command.args(["-c","exec sleep 10"]);
        let start=Instant::now();
        let error=run_observed(command,Duration::from_secs(5),|_|false).unwrap_err();
        assert_eq!(error.kind(),io::ErrorKind::Interrupted);
        assert!(start.elapsed()<Duration::from_secs(2));
    }
}

//! Cable browser sharing over the stock USB network, with private book storage.
use std::{cell::RefCell, path::{Path, PathBuf}, process::Command, rc::Rc,
    sync::mpsc::{self, Receiver}, time::{Duration, Instant}};
use libra2_launcher::{share::{self, Job, Page, Radio, Server, Stage}, MainWindow};
use slint::ComponentHandle;

type Reply = (bool, String, String);
pub struct UsbShare {
    helper: PathBuf,
    page: Page,
    pending: Option<Receiver<Reply>>,
    checked: Instant,
}
impl UsbShare {
    pub fn changing(&self)->bool {self.page.running.is_some_and(|j|j!=Job::Status)}
    pub fn working(&self) -> bool { self.pending.is_some() }
    fn ask(&mut self, job: Job) {
        if self.working() { return; }
        self.page.began(job);
        let helper=self.helper.clone(); let (tx,rx)=mpsc::channel();
        self.pending=Some(rx);
        std::thread::spawn(move || {
            let mut command=Command::new(helper); command.arg(job.word());
            let reply=super::sharing::run_command(command,Duration::from_secs(20))
                .unwrap_or_else(|error|(false,String::new(),error.to_string()));
            let _=tx.send(reply);
        });
    }
    fn publish(&self, ui: &MainWindow) {
        ui.set_usb_share_on(self.page.serving());
        ui.set_usb_share_address(self.page.address().into());
        ui.set_usb_share_notice(self.page.notice().into());
        let lines=match self.page.stage {
            Stage::Opening=>vec!["Checking the USB connection."],
            Stage::Missing=>vec!["USB sharing is not installed in this build."],
            Stage::NoWifi=>vec!["Connect a USB data cable to your computer, then turn on Share books."],
            Stage::Ready=>vec!["Turn on Share books to transfer files through your computer's browser.",
                "Wi-Fi is not needed. Stock notebooks stay separate."],
            Stage::Serving=>vec!["Open this address in a browser on the computer connected by USB.",
                "Use Books to add or manage books. Notes lets you download your InkHub notes.",
                "Turn off Share books when finished. Sharing also stops when the device sleeps."],
        };
        ui.set_usb_share_body(slint::ModelRc::new(slint::VecModel::from(
            lines.into_iter().map(slint::SharedString::from).collect::<Vec<_>>())));
    }
    pub fn poll(&mut self, ui: &MainWindow, touching: bool) {
        let reply=self.pending.as_ref().and_then(|rx|match rx.try_recv() {
            Ok(reply)=>Some(reply),
            Err(mpsc::TryRecvError::Disconnected)=>Some((false,String::new(),"USB sharing stopped responding.".into())),
            Err(mpsc::TryRecvError::Empty)=>None,
        });
        if let Some((ok,out,err))=reply {
            self.pending=None; let job=self.page.running;
            self.page.finished(ok,&out,&err); self.checked=Instant::now();
            if job!=Some(Job::Status) { self.ask(Job::Status); }
            else if cable_lost(&self.page) { self.ask(Job::Stop); }
            self.publish(ui);
        }
        if !touching && !self.working() && (ui.get_screen()=="usb-share" || self.page.serving())
            && self.checked.elapsed()>=share::POLL { self.ask(Job::Status); }
    }
}
fn cable_lost(page: &Page) -> bool {
    page.status.server==Server::Running && page.status.radio==Radio::Down
}
pub fn attach(ui: &MainWindow, root: &Path) -> Rc<RefCell<UsbShare>> {
    let state=Rc::new(RefCell::new(UsbShare {helper:root.join("bin/remarkable-usb-share"),
        page:Page::new(),pending:None,checked:Instant::now()}));
    { let s=state.clone();let weak=ui.as_weak(); ui.on_usb_open(move || {
        if let Some(ui)=weak.upgrade() {
            let mut s=s.borrow_mut();s.ask(Job::Status);
            ui.set_screen("usb-share".into());s.publish(&ui);
        }
    }); }
    { let s=state.clone();let weak=ui.as_weak();ui.on_usb_share_toggled(move || {
        if let Some(ui)=weak.upgrade() {
            let mut s=s.borrow_mut();
            if s.page.serving() && s.page.can_stop() {s.ask(Job::Stop);}
            else if s.page.can_start() {s.ask(Job::Start);}
            s.publish(&ui);
        }
    }); }
    state
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn unplugged_running_server_is_stopped() {
        let mut p=Page::new();p.began(Job::Status);
        p.finished(true,"server\trunning\nwifi\tdown\n","");
        assert!(cable_lost(&p));
        p.began(Job::Status);p.finished(true,"server\tstopped\nwifi\tdown\n","");
        assert!(!cable_lost(&p));
        p.began(Job::Status);p.finished(true,"server\trunning\nwifi\tup\n","");
        assert!(!cable_lost(&p));
    }
}

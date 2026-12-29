//! Local signed packages, verified away from the display thread.
use std::{cell::RefCell,path::{Path,PathBuf},rc::Rc,sync::{Arc,atomic::{AtomicBool,Ordering},mpsc},time::Duration,process::Command};
use libra2_launcher::{MainWindow,AppOffer};
use slint::ComponentHandle;
use inkhub_packages::Manifest;
struct Offer {path:PathBuf,manifest:Manifest,verified:bool}
struct Job {receive:mpsc::Receiver<Result<(),String>>,index:usize,install:bool}
pub struct Packages {root:PathBuf,offers:Vec<Offer>,job:Option<Job>,network:Option<super::ota::Job>,remote:Option<super::ota::Offer>,cancel:Arc<AtomicBool>,page:i32,changed:bool,inhibited:bool}
impl Packages {
    fn installed(&self,offer:&Offer)->bool {
        std::fs::read(self.root.join(format!("packages/installed/{}-{}.json",offer.manifest.kind,offer.manifest.id))).ok()
            .and_then(|bytes|Manifest::parse(&bytes).ok()).is_some_and(|m|m.kind==offer.manifest.kind&&m.id==offer.manifest.id&&m.build>=offer.manifest.build)
    }
    pub fn installing(&self)->bool {self.job.as_ref().is_some_and(|j|j.install)}
    pub fn working(&self)->bool {self.job.is_some() || self.network.is_some()}
    pub fn cancel(&self) {if self.network.is_some() || self.job.as_ref().is_some_and(|j|!j.install) {self.cancel.store(true,Ordering::Relaxed);}}
    fn begin_network(&mut self, ui:&MainWindow, download:bool) {
        if self.working() {return;}
        if download && self.remote.is_none() {return;}
        self.cancel.store(false,Ordering::Relaxed);
        self.network=Some(super::ota::start(&self.root,if download {self.remote.clone()} else {None},self.cancel.clone()));
        ui.set_update_notice("".into());self.publish(ui);
    }
    fn scan(&mut self,ui:&MainWindow) {
        if self.working() {return;}
        self.offers.clear();
        if let Ok(entries)=std::fs::read_dir(self.root.join("books/Updates")) {
            for entry in entries.flatten().take(128) {
                let path=entry.path();
                if !entry.file_type().is_ok_and(|t|t.is_file()) || path.extension().is_none_or(|s|s!="inkhub") {continue;}
                if let Ok(manifest)=inkhub_packages::preview(&path) {self.offers.push(Offer {path,manifest,verified:false});}
            }
        }
        self.offers.sort_by(|a,b|b.manifest.build.cmp(&a.manifest.build).then(a.manifest.name.cmp(&b.manifest.name)));
        self.page=0;ui.set_addapps_page(0);
        ui.set_update_notice(std::fs::read_to_string(self.root.join("packages/result")).unwrap_or_default().chars().take(240).collect::<String>().into());self.publish(ui);
    }
    fn publish(&self,ui:&MainWindow) {
        let apps=self.offers.iter().filter(|o|o.manifest.kind=="app").collect::<Vec<_>>();
        ui.set_addapps_rows(slint::ModelRc::new(slint::VecModel::from(apps.iter().map(|o|AppOffer {
            title:o.manifest.name.clone().into(),caption:o.manifest.description.clone().into(),version:format!("{} · Build {}",o.manifest.version,o.manifest.build).into(),
            action:if self.working() {"Working"} else if self.installed(o) {"Installed"} else if o.verified {"Install"} else {"Verify"}.into(),
        }).collect::<Vec<_>>())));
        ui.set_addapps_headline(if apps.is_empty() {"No app packages found"} else {"App packages"}.into());
        ui.set_addapps_busy(self.working());ui.set_update_busy(self.working());
        let progress=if self.installing() {"Installing. Please wait."} else {"Checking the signature and package files."};
        ui.set_update_lines(slint::ModelRc::new(slint::VecModel::from(if self.working() {vec![progress.into()]} else {Vec::new()})));
        ui.set_addapps_lines(slint::ModelRc::new(slint::VecModel::from(vec![if self.working() {progress} else {"Copy signed app packages to Books/Updates using USB or Wi-Fi Share."}.into()])));
        ui.set_update_stage(if self.installing() {"INSTALLING INKHUB"} else {"UPDATE INKHUB"}.into());
        ui.set_update_progress(0.0);ui.set_update_percent("".into());
        ui.set_update_can_download(!self.working() && self.remote.is_some());
        let runtime=self.offers.iter().find(|o|o.manifest.kind=="runtime");
        ui.set_update_can_install(!self.working() && runtime.is_some_and(|o|o.verified && !self.installed(o)));
        ui.set_update_warning(if runtime.is_some_and(|o|o.verified) && ui.get_update_notice().is_empty() {"Installing restarts InkHub and closes active transfers. Your books and settings are kept."} else {""}.into());
        ui.set_update_headline(runtime.map(|o|format!("InkHub {}",o.manifest.version)).unwrap_or_else(||"No update package found".into()).into());
        ui.set_update_checked(runtime.map(|o|if self.installed(o) {"This build is already installed"} else if o.verified {"Signature and files verified"} else {"Check now to verify this package"}).unwrap_or("Copy a reMarkable package to Books/Updates").into());
        ui.set_update_notes(slint::ModelRc::new(slint::VecModel::from(runtime.map(|o|vec![o.manifest.description.clone().into()]).unwrap_or_default())));
        if let Some(remote)=&self.remote {
            if !ui.get_update_can_install() {
                ui.set_update_headline(format!("InkHub {} · Build {}",remote.version,remote.build).into());
                ui.set_update_checked(format!("{} MB download · signature checked before installation",remote.size.div_ceil(1024*1024)).into());
            }
        }
        if let Some(net)=&self.network {
            let (stage,event)=if net.checking {("CHECKING UPDATE","Verifying the signature and every package file.")} else if net.size>0 {("DOWNLOADING UPDATE","Downloading InkHub over your network.")} else {("CHECKING FOR UPDATES","Checking the update listing.")};
            ui.set_update_stage(stage.into());
            ui.set_update_lines(slint::ModelRc::new(slint::VecModel::from(vec![event.into()])));
            if net.size>0 && !net.checking {
                ui.set_update_progress((net.bytes as f32/net.size as f32).clamp(0.0,1.0));
                ui.set_update_percent(format!("{}%",(net.bytes.saturating_mul(100)/net.size).min(100)).into());
            }
        }
    }
    fn begin(&mut self,ui:&MainWindow,index:usize,install:bool) {
        if self.working() {return;}
        let Some(offer)=self.offers.get(index) else {return};
        if self.installed(offer) {ui.set_update_notice("This build is already installed.".into());ui.set_addapps_notice("This app is already installed.".into());return;}
        if install && !offer.verified {return;}
        if install && self.inhibited {ui.set_update_notice("Wait for the current operation to finish, then try again.".into());ui.set_addapps_notice("Wait for the current operation to finish, then try again.".into());return;}
        self.cancel.store(false,Ordering::Relaxed);
        let cancel=self.cancel.clone();let root=self.root.clone();let path=offer.path.clone();let key=offer.manifest.key();
        let (send,receive)=mpsc::channel();
        std::thread::spawn(move || {
            let result=(|| -> Result<(),String> {
                if install {
                    if key.starts_with("runtime-") {super::sharing::stop(&root).map_err(|e|e.to_string())?;}
                    let nonce=format!("{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos());
                    let result_file=root.join("run").join(format!("package-result-{nonce}"));
                    let mut reset=Command::new("systemctl");reset.args(["reset-failed","inkhub-package-apply.service"]);
                    let _=super::sharing::run_command(reset,Duration::from_secs(5));
                    let mut command=Command::new("systemd-run");
                    command.args(["--unit=inkhub-package-apply","--property=Type=oneshot","--property=TimeoutStartSec=600","--property=TimeoutStopSec=120"]);
                    if libra2_ui::platform::current().is_some_and(|p|p.id==libra2_ui::platform::DeviceId::RemarkablePaperPure) {
                        command.arg(format!("--property=ExecStopPost=/bin/sh {}",root.join("startup/package-finish.sh").display()));
                    }
                    command.arg("/bin/sh").arg(root.join("startup/package-apply.sh")).arg(key).arg(&nonce);
                    let (ok,_,error)=super::sharing::run_command(command,Duration::from_secs(15)).map_err(|e|e.to_string())?;
                    if !ok {return Err(error);}
                    let mut ticks=0u32;
                    loop {
                        std::thread::sleep(Duration::from_millis(200));
                        if let Ok(result)=std::fs::read_to_string(&result_file) {
                            let _=std::fs::remove_file(&result_file);
                            return if result.trim()=="success" {Ok(())} else {Err("Installation failed. Check Software update before trying again.".into())};
                        }
                        ticks+=1;
                        if ticks%25==0 {
                            let mut status=Command::new("systemctl");status.args(["show","inkhub-package-apply.service","--property=ActiveState"]);
                            let (_,state,_)=super::sharing::run_command(status,Duration::from_secs(5)).map_err(|e|e.to_string())?;
                            if !matches!(state.trim(),"ActiveState=active"|"ActiveState=activating"|"ActiveState=deactivating") {
                                return Err("Installation stopped. Restart the device if recovery is needed.".into());
                            }
                        }
                    }
                } else {
                    let mut command=Command::new(root.join("startup/package-worker"));command.arg("check").arg(path);
                    let (ok,_,error)=super::sharing::run_observed(command,Duration::from_secs(300),move |_|!cancel.load(Ordering::Relaxed)).map_err(|e|e.to_string())?;
                    if ok {Ok(())} else {Err(error)}
                }
            })();let _=send.send(result);
        });
        self.job=Some(Job {receive,index,install});ui.set_update_notice("".into());ui.set_addapps_notice("".into());self.publish(ui);
    }
    pub fn poll(&mut self,ui:&MainWindow,inhibited:bool)->bool {
        self.inhibited=inhibited;
        if !matches!(ui.get_screen().as_str(),"update"|"addapps") {self.cancel();}
        let mut network_result=None;let mut progress_changed=false;
        if let Some(net)=&mut self.network {
            loop {match net.receive.try_recv() {
                Ok(super::ota::Event::Progress(bytes))=>{progress_changed |= net.size>0 && bytes.saturating_mul(100)/net.size!=net.bytes.saturating_mul(100)/net.size;net.bytes=bytes;},
                Ok(super::ota::Event::Checking)=>{net.checking=true;progress_changed=true;},
                Ok(super::ota::Event::Done(result))=>{network_result=Some(result);break;},
                Err(mpsc::TryRecvError::Empty)=>break,
                Err(_)=>{network_result=Some(Err("Update connection stopped. Try again.".into()));break;},
            }}
        }
        if let Some(result)=network_result {
            self.network=None;
            match result {
                Ok(super::ota::Outcome::Offer(offer))=>{
                    let installed=std::fs::read(self.root.join("packages/installed/runtime-inkhub.json")).ok().and_then(|b|Manifest::parse(&b).ok());
                    if installed.is_some_and(|m|m.build>=offer.build) {self.remote=None;ui.set_update_notice("InkHub is up to date.".into());}
                    else {self.remote=Some(offer);}
                },
                Ok(super::ota::Outcome::Downloaded(path))=>{self.remote=None;self.scan(ui);if let Some(o)=self.offers.iter_mut().find(|o|o.path==path) {o.verified=true;}ui.set_update_notice("".into());},
                Err(error)=>ui.set_update_notice(error.chars().take(240).collect::<String>().into()),
            }
            self.publish(ui);
        } else if progress_changed {self.publish(ui);}
        if self.page!=ui.get_addapps_page() {self.page=ui.get_addapps_page();self.publish(ui);}
        let result=self.job.as_ref().and_then(|j|match j.receive.try_recv() {Ok(result)=>Some(result),Err(mpsc::TryRecvError::Empty)=>None,Err(mpsc::TryRecvError::Disconnected)=>Some(Err("The package operation stopped unexpectedly.".into()))});
        if let Some(result)=result {
            let job=self.job.take().unwrap();
            let message=match result {
                Ok(()) if job.install=>{self.changed=true;"App installed. Open it from My Apps.".to_owned()},
                Ok(())=>{if let Some(o)=self.offers.get_mut(job.index) {o.verified=true;}if self.offers.get(job.index).is_some_and(|o|o.manifest.kind=="runtime") {String::new()} else {"Verified. Choose Install when ready.".to_owned()}},
                Err(_) if self.cancel.load(Ordering::Relaxed)=>"Verification cancelled.".to_owned(),
                Err(error)=>error.chars().take(240).collect(),
            };
            ui.set_update_notice(message.clone().into());ui.set_addapps_notice(message.into());self.publish(ui);
        }
        std::mem::take(&mut self.changed)
    }
}
pub fn attach(ui:&MainWindow,root:&Path)->Rc<RefCell<Packages>> {
    let _=std::fs::create_dir_all(root.join("books/Updates"));
    let state=Rc::new(RefCell::new(Packages {root:root.to_owned(),offers:Vec::new(),job:None,network:None,remote:None,cancel:Arc::new(AtomicBool::new(false)),page:0,changed:false,inhibited:false}));
    let version=std::fs::read(root.join("packages/installed/runtime-inkhub.json")).ok().and_then(|b|Manifest::parse(&b).ok()).map(|m|format!("{} · Build {}",m.version,m.build));
    ui.set_update_version(version.map(Into::into).unwrap_or_else(||ui.get_version()));
    ui.set_update_warning("".into());
    ui.set_addapps_lines(slint::ModelRc::new(slint::VecModel::from(vec!["Copy signed reMarkable app packages to Books/Updates using USB or Wi-Fi Share.".into()])));
    {let s=state.clone();let w=ui.as_weak();ui.on_update_open(move ||if let Some(ui)=w.upgrade() {ui.set_screen("update".into());s.borrow_mut().scan(&ui);});}
    {let s=state.clone();let w=ui.as_weak();ui.on_addapps_open(move ||if let Some(ui)=w.upgrade() {ui.set_screen("addapps".into());s.borrow_mut().scan(&ui);});}
    // A copied update must remain verifiable offline even when an OTA feed is configured.
    // Scan reads previews only; begin(false) still verifies the signature and every file.
    {let s=state.clone();let w=ui.as_weak();ui.on_update_check(move ||if let Some(ui)=w.upgrade() {let mut s=s.borrow_mut();s.scan(&ui);if let Some(i)=s.offers.iter().position(|o|o.manifest.kind=="runtime" && !s.installed(o)) {s.begin(&ui,i,false);} else if super::ota::configured(&s.root) {s.begin_network(&ui,false);}});}
    {let s=state.clone();let w=ui.as_weak();ui.on_update_download(move ||if let Some(ui)=w.upgrade() {s.borrow_mut().begin_network(&ui,true);});}
    {let s=state.clone();let w=ui.as_weak();ui.on_update_install(move ||if let Some(ui)=w.upgrade() {let mut s=s.borrow_mut();if let Some(i)=s.offers.iter().position(|o|o.manifest.kind=="runtime") {s.begin(&ui,i,true);}});}
    {let s=state.clone();let w=ui.as_weak();ui.on_addapps_chosen(move |row|if let Some(ui)=w.upgrade() {let mut s=s.borrow_mut();let index=s.offers.iter().enumerate().filter(|(_,o)|o.manifest.kind=="app").nth(row.max(0) as usize).map(|(i,_)|i);if let Some(i)=index {let install=s.offers[i].verified;s.begin(&ui,i,install);}});}
    state
}

/// Called only after a real Home or PIN frame was drawn successfully.
pub fn ready(root:&Path)->std::io::Result<()> {
    let path=root.join("run/package-ready");
    if !path.exists() {std::fs::write(path,std::process::id().to_string())?;}Ok(())
}

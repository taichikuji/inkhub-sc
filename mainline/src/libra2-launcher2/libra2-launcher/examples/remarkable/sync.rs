//! Account controls for the shared Reader sync client, using private storage.
use std::{cell::RefCell, path::{Path, PathBuf}, process::Command, rc::Rc,
    sync::mpsc::{self, Receiver}, time::Duration};
use libra2_launcher::{MainWindow, wifi};
use libra2_ui::{kosync::{self, Account, Field, Job, LastSync}, md5};
use slint::ComponentHandle;
type Reply=(bool,String,String);

pub struct Sync {
    root: PathBuf, account: Account, pending_key: String, notice: String,
    editing: Option<Field>, pending: Option<Receiver<Reply>>, trying: Option<(Job,Account)>,
}
impl Sync {
    pub fn working(&self)->bool {self.pending.is_some()}
    fn path(&self)->PathBuf {self.root.join("preferences/sync/sync.conf")}
    fn save(&mut self, account: Account)->bool {
        match account.save_to(&self.path()) {
            Ok(())=>{self.account=account;true},
            Err(error)=>{self.notice=format!("Could not save the account. {error}");false},
        }
    }
    fn publish(&self, ui:&MainWindow) {
        let a=&self.account;
        ui.set_sync_server(a.server.as_str().into());
        ui.set_sync_username(if a.username.is_empty() {kosync::NOT_SET} else {&a.username}.into());
        ui.set_sync_password(if a.userkey.is_empty() && self.pending_key.is_empty() {
            kosync::NOT_SET.to_string()
        } else {wifi::mask("......")}.into());
        ui.set_sync_register_word(kosync::REGISTER_WORD.into());
        ui.set_sync_register_label(kosync::register_label(a.logged_in()).into());
        ui.set_sync_login_word(if a.logged_in() {kosync::LOGOUT_WORD} else {kosync::LOGIN_WORD}.into());
        ui.set_sync_login_label(kosync::login_label(a.logged_in()).into());
        ui.set_sync_on(a.on);
        ui.set_sync_last(LastSync::load_from(&self.root.join("preferences/sync/sync.state"))
            .line(super::preferences::now()).into());
        ui.set_sync_notice(if self.working() {"Connecting…"} else {&self.notice}.into());
        ui.set_share_sync_word(if !a.logged_in() {"Not set up"} else if a.on {"On"} else {"Off"}.into());
    }
    fn start(&mut self,job:Job) {
        if self.working() {return;}
        let mut candidate=self.account.clone();
        if !self.pending_key.is_empty() {candidate.userkey=self.pending_key.clone();}
        if candidate.username.is_empty() || candidate.userkey.is_empty() {
            self.notice=kosync::HALF_AN_ACCOUNT.into();return;
        }
        let Some(id)=kosync::new_device_id() else {self.notice="Could not prepare the connection. Try again.".into();return;};
        let scratch=self.root.join("run").join(format!("sync-login-{id}"));
        if let Err(error)=private_directory(&scratch) {self.notice=error.to_string();return;}
        let account=scratch.join("account.conf");
        if let Err(error)=candidate.save_to(&account) {self.notice=error;let _=std::fs::remove_dir_all(scratch);return;}
        let body=scratch.join("register.json");
        if job==Job::Register {
            if let Err(error)=std::fs::write(&body,kosync::register_body(&candidate.username,&candidate.userkey)) {
                self.notice=error.to_string();let _=std::fs::remove_dir_all(scratch);return;
            }
        }
        let helper=self.root.join("bin/remarkable-sync");let (tx,rx)=mpsc::channel();
        self.pending=Some(rx);self.trying=Some((job,candidate));self.notice.clear();
        std::thread::spawn(move || {
            let mut command=Command::new(helper);command.arg(job.word()).env(kosync::ACCOUNT_VAR,&account);
            if job==Job::Register {command.arg(body);}
            let reply=super::sharing::run_command(command,Duration::from_secs(15))
                .unwrap_or_else(|error|(false,String::new(),error.to_string()));
            let _=std::fs::remove_dir_all(scratch);
            let _=tx.send(reply);
        });
    }
    pub fn poll(&mut self,ui:&MainWindow) {
        if ui.get_screen()!="sync" && self.editing.take().is_some() {
            close(ui);self.pending_key.clear();
        }
        let reply=self.pending.as_ref().and_then(|rx|match rx.try_recv() {
            Ok(reply)=>Some(reply),
            Err(mpsc::TryRecvError::Disconnected)=>Some((false,String::new(),"The connection stopped responding.".into())),
            Err(mpsc::TryRecvError::Empty)=>None,
        });
        if let Some((ok,out,err))=reply {
            self.pending=None;
            let Some((job,mut candidate))=self.trying.take() else {return;};
            let answer=kosync::parse_answer(&out);
            let accepted=accepted(job,ok,answer.status);
            let message=kosync::parse_message(&answer.body);
            self.notice=if !message.is_empty() {message.chars().take(300).collect()}
                else if answer.status==0 {kosync::reason(&err,"Could not connect. Try again.")}
                else {kosync::status_sentence(job,answer.status)};
            if accepted {
                if candidate.device_id.is_empty() {
                    let Some(id)=kosync::new_device_id() else {self.notice="Could not save the device identity. Try again.".into();self.publish(ui);return;};
                    candidate.device_id=id;
                }
                candidate.on=true;
                if self.save(candidate) {self.pending_key.clear();}
            }
            self.publish(ui);
        }
    }
}
fn accepted(job:Job,ok:bool,status:u16)->bool {ok && match job {Job::Auth=>status==200,Job::Register=>status==201,_=>false}}
fn private_directory(path:&Path)->std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().mode(0o700).create(path)
}
fn close(ui:&MainWindow) {
    ui.set_sync_ask_open(false);ui.set_sync_ask_text("".into());
    ui.set_sync_ask_mask("".into());ui.set_sync_ask_secret(false);
}
fn edit(account:&Account,field:Field,typed:&str)->Result<Account,String> {
    if typed.chars().any(char::is_control) {return Err("Please enter a single line without control characters.".into());}
    let mut a=account.clone();
    match field {
        Field::Server=>{let value=kosync::tidy_server(typed);if a.server!=value {a.server=value;a.userkey.clear();a.on=false;}},
        Field::Username=>{let value=typed.trim();if a.username!=value {a.username=value.into();a.userkey.clear();a.on=false;}},
        Field::Password=>(),
    }
    Ok(a)
}
pub fn attach(ui:&MainWindow,root:&Path)->Rc<RefCell<Sync>> {
    let state=Rc::new(RefCell::new(Sync {root:root.into(),
        account:Account::load_from(&root.join("preferences/sync/sync.conf")),pending_key:String::new(),
        notice:String::new(),editing:None,pending:None,trying:None}));
    {let s=state.clone();let w=ui.as_weak();ui.on_sync_open(move || if let Some(ui)=w.upgrade() {
        let mut s=s.borrow_mut();if !s.working() {s.account=Account::load_from(&s.path());s.notice.clear();s.pending_key.clear();}
        s.editing=None;close(&ui);ui.set_screen("sync".into());s.publish(&ui);
    });}
    {let s=state.clone();let w=ui.as_weak();ui.on_sync_row(move |which| if let (Some(ui),Some(field))=(w.upgrade(),Field::parse(&which)) {
        let mut s=s.borrow_mut();if s.working() {return;}
        s.editing=Some(field);ui.set_sync_ask_title(field.title().into());
        ui.set_sync_ask_notice("".into());ui.set_sync_ask_text(field.opens_with(&s.account).into());
        ui.set_sync_ask_secret(field==Field::Password);ui.set_sync_ask_mask("".into());ui.set_sync_ask_open(true);
    });}
    {let w=ui.as_weak();ui.on_sync_ask_edited(move || if let Some(ui)=w.upgrade() {
        ui.set_sync_ask_mask(wifi::mask(&ui.get_sync_ask_text()).into());
    });}
    {let s=state.clone();let w=ui.as_weak();ui.on_sync_ask_cancelled(move || if let Some(ui)=w.upgrade() {
        s.borrow_mut().editing=None;close(&ui);
    });}
    {let s=state.clone();let w=ui.as_weak();ui.on_sync_ask_committed(move || if let Some(ui)=w.upgrade() {
        let mut s=s.borrow_mut();let Some(field)=s.editing else {return;};
        let typed=ui.get_sync_ask_text().to_string();
        if field==Field::Password {
            s.pending_key=if typed.is_empty() {String::new()} else {md5::hex(typed.as_bytes())};
            s.notice="Press Log in, or Register if this is a new account.".into();
        } else {
            let account=match edit(&s.account,field,&typed) {Ok(a)=>a,Err(e)=>{ui.set_sync_ask_notice(e.into());return;}};
            let changed=account.server!=s.account.server || account.username!=s.account.username;
            if !s.save(account) {ui.set_sync_ask_notice(s.notice.as_str().into());return;}
            if changed {s.pending_key.clear();}
        }
        s.editing=None;close(&ui);s.publish(&ui);
    });}
    {let s=state.clone();let w=ui.as_weak();ui.on_sync_login(move || if let Some(ui)=w.upgrade() {
        let mut s=s.borrow_mut();if s.working() {return;}
        if s.account.logged_in() {let mut a=s.account.clone();a.userkey.clear();a.on=false;
            if s.save(a) {s.pending_key.clear();s.notice=kosync::LOGGED_OUT.into();}}
        else {s.start(Job::Auth);}s.publish(&ui);
    });}
    {let s=state.clone();let w=ui.as_weak();ui.on_sync_register(move || if let Some(ui)=w.upgrade() {
        let mut s=s.borrow_mut();if !s.account.logged_in() {s.start(Job::Register);}s.publish(&ui);
    });}
    {let s=state.clone();let w=ui.as_weak();ui.on_sync_toggled(move || if let Some(ui)=w.upgrade() {
        let mut s=s.borrow_mut();if !s.working() && s.account.logged_in() {let mut a=s.account.clone();a.on=!a.on;s.save(a);}
        else if !s.account.logged_in() {s.notice="Log in before turning on reading progress sync.".into();}s.publish(&ui);
    });}
    state.borrow().publish(ui);state
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn only_expected_success_status_accepts_an_account() {
        assert!(accepted(Job::Auth,true,200));assert!(accepted(Job::Register,true,201));
        assert!(!accepted(Job::Auth,true,0));assert!(!accepted(Job::Auth,false,200));
        assert!(!accepted(Job::Register,true,200));assert!(!accepted(Job::Auth,true,401));
    }
    #[test] fn changing_server_or_username_invalidates_saved_key() {
        let mut a=Account::default();a.username="one".into();a.userkey="key".into();a.on=true;
        let b=edit(&a,Field::Server,"https://example.invalid").unwrap();assert!(!b.on);assert!(b.userkey.is_empty());
        let b=edit(&a,Field::Username,"two").unwrap();assert!(!b.on);assert!(b.userkey.is_empty());
        let b=edit(&a,Field::Username,"one").unwrap();assert!(b.on);assert_eq!(b.userkey,"key");
        assert!(edit(&a,Field::Username,"two\nsync=on").is_err());
    }
}

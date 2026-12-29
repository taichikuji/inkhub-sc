//! One PIN gate for startup and every foreground application's wake.
use std::{cell::RefCell, io::{self,Read,Write}, path::{Path,PathBuf}, rc::Rc,time::Instant};
use libra2_launcher::MainWindow;
use libra2_ui::{lock::{self,Lock,Attempts,Answer}, input::{Input,Watch,Event}, fb::Framebuffer};
use slint::{ComponentHandle,platform::{software_renderer::{MinimalSoftwareWindow,Rgb565Pixel},WindowEvent,PointerEventButton}};
#[derive(Clone,Copy,PartialEq,Eq)] enum Purpose { Choose,Confirm,Unlock,Disable }
pub struct Pin {path:PathBuf, lock:Lock, purpose:Purpose, typed:String, first:String,
    attempts:Attempts, since:Instant, line:String, done:bool}
impl Pin {
    pub fn poll(&self,ui:&MainWindow) {if ui.get_screen()=="lock" {self.publish(ui);}}
    fn now(&self)->i64 {self.since.elapsed().as_secs() as i64}
    fn publish(&self,ui:&MainWindow) {
        ui.set_lock_on(self.lock.armed());
        ui.set_lock_title(match self.purpose {Purpose::Choose=>"Choose a PIN",Purpose::Confirm=>"Enter it again",Purpose::Unlock=>"Enter your PIN",Purpose::Disable=>"Turn off PIN lock"}.into());
        ui.set_lock_dots(self.typed.len() as i32);
        let wait=self.attempts.waiting(self.now());
        ui.set_lock_line(if wait>0 {self.attempts.line(self.now(),false)} else if self.line.is_empty() && self.purpose==Purpose::Disable {"Enter your current PIN.".into()} else {self.line.clone()}.into());
        ui.set_lock_help(if self.purpose==Purpose::Unlock {"Forgotten your PIN? Use the recovery instructions in the InkHub documentation."} else {""}.into());
        ui.set_lock_can_cancel(self.purpose!=Purpose::Unlock);
    }
    fn begin(&mut self,purpose:Purpose,ui:&MainWindow) {
        self.purpose=purpose;self.typed.clear();self.first.clear();self.line.clear();self.done=false;
        ui.set_open_card("".into());ui.set_screen("lock".into());self.publish(ui);
    }
    fn save(&mut self,wanted:Lock)->io::Result<()> {save(&self.path,&wanted)?;self.lock=wanted;Ok(())}
    fn digit(&mut self,d:i32) {
        if !(0..=9).contains(&d) || self.done || self.attempts.waiting(self.now())>0 {return;}
        self.line.clear();self.typed.push(char::from(b'0'+d as u8));
        if self.typed.len()!=lock::DIGITS {return;}
        let typed=std::mem::take(&mut self.typed);
        let result=match self.purpose {
            Purpose::Choose=>{self.first=typed;self.purpose=Purpose::Confirm;Ok(())},
            Purpose::Confirm=>{
                if self.first!=typed {self.first.clear();self.purpose=Purpose::Choose;self.line="They did not match. Choose a PIN again.".into();return;}
                let mut bytes=[0;16];let mut wanted=Lock::default();
                let result=std::fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut bytes))
                    .and_then(|_|wanted.set(&typed,&lock::salt_from(&bytes)).map_err(io::Error::other))
                    .and_then(|_|self.save(wanted));
                if result.is_ok() {self.done=true;self.first.clear();} result
            },
            Purpose::Unlock|Purpose::Disable=>{
                let now=self.now();match self.attempts.answer(&self.lock,&typed,now) {
                    Answer::Opened=>{
                        let result=if self.purpose==Purpose::Disable {self.save(Lock::default())} else {Ok(())};
                        if result.is_ok() {self.done=true;} result
                    },
                    _=>{self.line=lock::TRY_AGAIN.into();Ok(())},
                }
            }
        };
        if let Err(error)=result {self.line=format!("Could not save the PIN. Try again. {error}");}
    }
}
fn load(path:&Path)->io::Result<Lock> {
    let text=match std::fs::read_to_string(path) {Ok(s)=>s,Err(e) if e.kind()==io::ErrorKind::NotFound=>return Ok(Lock::default()),Err(e)=>return Err(e)};
    let mut lock=Lock::default();
    for line in text.lines() {if let Some((k,v))=line.split_once('=') {lock.apply_key(k,v);}}
    if lock.on && !lock.armed() {return Err(io::Error::new(io::ErrorKind::InvalidData,"Invalid PIN settings; use the recovery file"));}
    Ok(lock)
}
fn save(path:&Path,lock:&Lock)->io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::create_dir_all(path.parent().ok_or_else(||io::Error::other("Missing PIN folder"))?)?;
    let id=libra2_ui::kosync::new_device_id().ok_or_else(||io::Error::other("Missing randomness"))?;
    let temp=path.with_extension(format!("new-{id}"));
    let result=(||{let mut f=std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temp)?;
        f.write_all(lock.render().as_bytes())?;f.sync_all()?;std::fs::rename(&temp,path)})();
    if result.is_err() {let _=std::fs::remove_file(temp);} result
}
pub fn attach(ui:&MainWindow,root:&Path)->Rc<RefCell<Pin>> {
    let path=root.join("preferences/pin.conf");
    let state=Rc::new(RefCell::new(Pin {lock:load(&path).unwrap_or_default(),path,purpose:Purpose::Choose,
        typed:String::new(),first:String::new(),attempts:Attempts::default(),since:Instant::now(),line:String::new(),done:false}));
    ui.set_lock_available(true);ui.set_lock_on(state.borrow().lock.armed());
    {let s=state.clone();let w=ui.as_weak();ui.on_lock_toggled(move ||if let Some(ui)=w.upgrade() {
        let mut s=s.borrow_mut();let purpose=if s.lock.armed() {Purpose::Disable} else {Purpose::Choose};s.begin(purpose,&ui);
    });}
    {let s=state.clone();let w=ui.as_weak();ui.on_lock_digit(move |d|if let Some(ui)=w.upgrade() {
        let mut s=s.borrow_mut();s.digit(d);s.publish(&ui);
        if s.done && s.purpose!=Purpose::Unlock {ui.set_screen("power".into());}
    });}
    {let s=state.clone();let w=ui.as_weak();ui.on_lock_erase(move ||if let Some(ui)=w.upgrade() {let mut s=s.borrow_mut();s.typed.pop();s.publish(&ui);});}
    {let s=state.clone();let w=ui.as_weak();ui.on_lock_cancel(move ||if let Some(ui)=w.upgrade() {
        let mut s=s.borrow_mut();if s.purpose!=Purpose::Unlock {s.first.clear();s.typed.clear();s.done=true;s.publish(&ui);ui.set_screen("power".into());}
    });}
    state
}
/// Where a finger lands on the keypad, in the window's own coordinates.
///
/// THE SAME MAPPING AS THE SESSION'S MAIN LOOP, and for the same reason:
/// the mirrors come from the profile through `touch::mirrors()`, which
/// keeps LIBRA2_TOUCH_MIRROR_X and LIBRA2_TOUCH_MIRROR_Y live. This
/// screen used to carry the reMarkable 1's double mirror as a literal,
/// which on the reMarkable 2 dispatched the top left key at the bottom
/// right: an unlock screen that cannot be tapped, on a board whose only
/// button is power and whose only no-cable way back is three failed
/// boots.
fn keypad_position(x: i32, y: i32, range: (i32, i32, i32, i32), size: (usize, usize),
    mirrors: (bool, bool), scale: f32) -> slint::LogicalPosition {
    let (lx, ly) = super::touch::logical(x, y, range, size, mirrors);
    slint::LogicalPosition::new(lx / scale, ly / scale)
}

/// Holds the panel while a Reader/app remains parked. No Home/page key or
/// launch callback is dispatched until the gate has opened.
pub fn gate(state:&Rc<RefCell<Pin>>,ui:&MainWindow,window:&MinimalSoftwareWindow,fb:&Framebuffer,
    pixels:&mut [Rgb565Pixel],root:&Path,power:&mut super::power_requests::Requests)->io::Result<()> {
    let after=ui.get_screen();let recovery=root.join("preferences/unlock");
    let loaded=load(&state.borrow().path);
    if recovery.is_file() {state.borrow_mut().save(Lock::default())?;std::fs::remove_file(&recovery)?;}
    else {state.borrow_mut().lock=loaded.unwrap_or_else(|_|Lock {on:true,salt:"invalid".into(),hash:"x".repeat(64)});}
    if !state.borrow().lock.armed() {state.borrow().publish(ui);return Ok(());}
    super::sharing::stop(root)?;
    state.borrow_mut().begin(Purpose::Unlock,ui);
    let (width,height)=fb.logical_size();let scale=width as f32/1264.;
    let mirrors=super::touch::mirrors();
    let mut input=Input::open_watching(Watch::WithPower)?;
    let mut full=true;
    loop {
        slint::platform::update_timers_and_animations();
        let action=power.poll();let mut sleep=action==Some(super::power_requests::Action::Sleep);
        if action==Some(super::power_requests::Action::Off) {
            let result=super::sleep::power_off(fb,root);power.finish(result.is_ok());
            if let Err(error)=result {state.borrow_mut().line=format!("Could not power off. {error}");}
        }
        state.borrow().publish(ui);
        if full {ui.window().request_redraw();}
        super::draw(window,fb,pixels,width,full)?;super::packages::ready(root)?;full=false;
        for event in input.poll() {
            let pos=|x:i32,y:i32|keypad_position(x,y,
                (input.x_min,input.x_max,input.y_min,input.y_max),(width,height),mirrors,scale);
            match event {
                Event::Power=>sleep=true,
                Event::TouchDown{x,y}=>ui.window().dispatch_event(WindowEvent::PointerPressed{position:pos(x,y),button:PointerEventButton::Left}),
                Event::TouchMove{x,y}=>ui.window().dispatch_event(WindowEvent::PointerMoved{position:pos(x,y)}),
                Event::TouchUp{x,y}=>ui.window().dispatch_event(WindowEvent::PointerReleased{position:pos(x,y),button:PointerEventButton::Left}),
                _=>(),
            }
        }
        if state.borrow().done {break;}
        // A stop asked for while the tablet is locked leaves here too:
        // the session's main loop reads the same flag on its next turn
        // and ends, which quiesces the panel and gives the clock back.
        if super::stop::requested() {break;}
        if recovery.is_file() {state.borrow_mut().save(Lock::default())?;std::fs::remove_file(&recovery)?;break;}
        if sleep {
            ui.window().dispatch_event(WindowEvent::PointerExited);drop(input);
            let slept=super::sleep::suspend(fb,root,power.wake_seconds(),power.scheduled());power.finish(slept.is_ok());
            input=Input::open_watching(Watch::WithPower)?;
            if slept.as_ref().is_ok_and(|hold|*hold) && power.wait_for_off(&mut input) {continue;}
            state.borrow_mut().typed.clear();full=true;
        }
        state.borrow().publish(ui);
        if full {ui.window().request_redraw();}
        super::draw(window,fb,pixels,width,full)?;super::packages::ready(root)?;full=false;
        input.wait(&[power.fd()],1000);
    }
    ui.window().dispatch_event(WindowEvent::PointerExited);
    ui.set_screen(if after=="lock" {"home".into()} else {after});
    ui.window().request_redraw();Ok(())
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn the_keypad_takes_its_mirrors_from_the_profile_and_not_from_a_literal() {
        const RM1:(i32,i32,i32,i32)=(0,767,0,1023);
        const RM2:(i32,i32,i32,i32)=(0,1403,0,1871);
        const PANEL:(usize,usize)=(1404,1872);
        // The reMarkable 2 reports the panel's own frame the right way
        // up, so the corners agree and the top left key is the top left
        // key.
        let p=keypad_position(0,0,RM2,PANEL,(false,false),1.0);
        assert_eq!((p.x,p.y),(0.0,0.0));
        let p=keypad_position(1403,1871,RM2,PANEL,(false,false),1.0);
        assert_eq!((p.x,p.y),(1403.0,1871.0));
        // The reMarkable 1 keeps the mapping it was shipped with, which
        // is what the literal used to do for both boards.
        let p=keypad_position(0,0,RM1,PANEL,(true,true),1.0);
        assert_eq!((p.x,p.y),(1403.0,1871.0));
        let p=keypad_position(767,1023,RM1,PANEL,(true,true),1.0);
        assert_eq!((p.x,p.y),(0.0,0.0));
        // One axis at a time, as a bench correction through
        // LIBRA2_TOUCH_MIRROR_X would give.
        let p=keypad_position(0,0,RM2,PANEL,(true,false),1.0);
        assert_eq!((p.x,p.y),(1403.0,0.0));
        // And the UI scale divides here exactly as it does in the
        // session's main loop.
        let p=keypad_position(1403,1871,RM2,PANEL,(false,false),1404.0/1264.0);
        assert!((p.x-1263.1).abs()<0.5,"{}",p.x);
    }
    #[test] fn pin_file_is_atomic_private_and_invalid_on_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let dir=std::env::temp_dir().join(format!("rm-pin-{}",std::process::id()));std::fs::create_dir_all(&dir).unwrap();
        let path=dir.join("pin.conf");let mut l=Lock::default();l.set("1234","salt").unwrap();save(&path,&l).unwrap();
        assert_eq!(load(&path).unwrap(),l);assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode()&0o777,0o600);
        std::fs::write(&path,"lock=on\n").unwrap();assert!(load(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn confirmation_mismatch_and_wrong_pin_cannot_unlock() {
        let dir=std::env::temp_dir().join(format!("rm-pin-flow-{}",std::process::id()));
        let mut p=Pin {path:dir.join("pin.conf"),lock:Lock::default(),purpose:Purpose::Choose,typed:String::new(),first:String::new(),attempts:Attempts::default(),since:Instant::now(),line:String::new(),done:false};
        for d in [1,2,3,4,4,3,2,1] {p.digit(d);}assert!(!p.done);assert!(!p.lock.armed());
        for d in [1,2,3,4,1,2,3,4] {p.digit(d);}assert!(p.done);assert!(p.lock.armed());
        p.done=false;p.purpose=Purpose::Unlock;for _ in 0..5 {for d in [0,0,0,0] {p.digit(d);}}
        for d in [1,2,3,4] {p.digit(d);}assert!(!p.done);assert!(p.attempts.waiting(p.now())>0);
        p.attempts=Attempts::default();p.purpose=Purpose::Disable;
        for d in [0,0,0,0] {p.digit(d);}assert!(!p.done);assert!(load(&p.path).unwrap().armed());
        for d in [1,2,3,4] {p.digit(d);}assert!(p.done);assert!(!load(&p.path).unwrap().armed());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

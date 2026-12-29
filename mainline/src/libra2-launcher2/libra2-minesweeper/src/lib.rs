//! Standalone InkHub Minesweeper. Rules/layout are independent of the device loop.
use slint::ComponentHandle;
use std::{cell::RefCell,rc::Rc,path::{Path,PathBuf},time::{Duration,Instant},sync::atomic::{AtomicBool,Ordering}};
use slint::Model;
use slint::platform::{Platform,WindowAdapter,WindowEvent,PointerEventButton};
use slint::platform::software_renderer::{MinimalSoftwareWindow,RepaintBufferType,Rgb565Pixel};
use libra2_ui::{fb,input,orient,refresh,strip,sysfs,twotone};
pub mod game; pub mod layout; pub mod paint;
use game::{Game,Level,State};use layout::Layout;
slint::include_modules!();
pub struct Host {pub window:Rc<MinimalSoftwareWindow>,pub start:Instant}
impl Platform for Host {
    fn create_window_adapter(&self)->Result<Rc<dyn WindowAdapter>,slint::PlatformError>{Ok(self.window.clone())}
    fn duration_since_start(&self)->Duration{self.start.elapsed()}
    fn cursor_flash_cycle(&self)->Duration{Duration::ZERO}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Action{Back,Light,CloseLight,DriveLight,Choose(i32),New,Flag,Confirm,Cancel}
pub type Queue=Rc<RefCell<std::collections::VecDeque<Action>>>;
pub fn wire(win:&MinesweeperWindow,q:&Queue){
    macro_rules! bind{($method:ident,$act:expr)=>{{let q=q.clone();win.$method(move||q.borrow_mut().push_back($act));}}}
    bind!(on_back,Action::Back);bind!(on_light_pressed,Action::Light);bind!(on_light_dismissed,Action::CloseLight);
    bind!(on_light_changed,Action::DriveLight);bind!(on_new_game,Action::New);bind!(on_flag_toggle,Action::Flag);
    bind!(on_confirm,Action::Confirm);bind!(on_cancel,Action::Cancel);
    let q=q.clone();win.on_choose(move|i|q.borrow_mut().push_back(Action::Choose(i)));
}
pub fn publish(win:&MinesweeperWindow,l:Layout,g:&Game){
    win.set_surface_w(l.w as f32);win.set_surface_h(l.h as f32);win.set_level(g.level.index());
    let state=g.state();let finished=matches!(state,State::Won|State::Lost);
    let cells:Vec<_>=g.cells.iter().enumerate().map(|(i,c)|MineCell{
        x:(l.x+i%l.cols*l.cell) as f32,y:(l.y+i/l.cols*l.cell) as f32,size:l.cell as f32,
        open:c.open,flag:c.flag,mine:c.mine&&finished,wrong:finished&&c.flag&&!c.mine,
        digit:if c.open&&!c.mine&&g.count(i)>0{g.count(i).to_string().into()}else{"".into()},
    }).collect();
    let model=win.get_cells();if model.row_count()!=cells.len(){win.set_cells(Rc::new(slint::VecModel::from(cells)).into())}
    else {for(i,c)in cells.into_iter().enumerate(){if model.row_data(i).as_ref()!=Some(&c){model.set_row_data(i,c)}}}
    let status=match state{State::Ready=>"Tap a square to begin",State::Playing=>"",State::Won=>"Board cleared",State::Lost=>"A mine — try again"};
    if win.get_status().as_str()!=status{win.set_status(status.into())}
    let elapsed=format!("{:02}:{:02}",g.seconds/60,g.seconds%60);if win.get_elapsed().as_str()!=elapsed{win.set_elapsed(elapsed.into())}
    let mines=format!("{} mines left",g.left());if win.get_mines().as_str()!=mines{win.set_mines(mines.into())}
}
/// A hold flags exactly once on release; a drag cannot accidentally reveal.
#[derive(Default)]pub struct Gesture{down:Option<(usize,usize,usize,Instant)>,dragged:bool}
impl Gesture{
    pub fn begin(&mut self,l:Layout,x:usize,y:usize,now:Instant)->bool{self.down=l.at(x,y).map(|i|(i,x,y,now));self.dragged=false;self.down.is_some()}
    pub fn moved(&mut self,l:Layout,x:usize,y:usize){if let Some((_,xx,yy,_))=self.down{if xx.abs_diff(x)>l.cell/3||yy.abs_diff(y)>l.cell/3{self.dragged=true}}}
    pub fn finish(&mut self,l:Layout,x:usize,y:usize,now:Instant)->Option<(usize,bool)>{let(i,_,_,at)=self.down.take()?;if self.dragged||l.at(x,y)!=Some(i){None}else{Some((i,now.duration_since(at)>=Duration::from_millis(600)))}}
}
static STOP:AtomicBool=AtomicBool::new(false);
extern "C" fn stop(_:libc::c_int){STOP.store(true,Ordering::SeqCst);}
fn signals(){unsafe{let mut sa:libc::sigaction=std::mem::zeroed();sa.sa_sigaction=stop as *const () as usize;libc::sigemptyset(&mut sa.sa_mask);libc::sigaction(libc::SIGTERM,&sa,std::ptr::null_mut());libc::sigaction(libc::SIGINT,&sa,std::ptr::null_mut());}}
fn seed()->u64{std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d|d.as_nanos() as u64).unwrap_or(1)}
fn save_path() -> PathBuf {
    libra2_ui::platform::session::AppStorage::from_env().save_file("minesweeper.save")
}
pub fn store(path:&Path,g:&Game)->std::io::Result<()>{use std::io::Write;if let Some(p)=path.parent(){if !p.as_os_str().is_empty(){std::fs::create_dir_all(p)?}}
    let tmp=path.with_extension("save.tmp");let mut f=std::fs::File::create(&tmp)?;f.write_all(g.save().as_bytes())?;f.sync_all()?;std::fs::rename(tmp,path)
}
fn save(path:&Path,g:&Game,win:&MinesweeperWindow){if let Err(e)=store(path,g){eprintln!("Minesweeper: save failed: {e}");win.set_status("Could not save this game".into())}}
fn rotation(o:orient::Orientation)->fb::Rotation{o.app_rotation()}
fn desired(level:Level,auto:bool,current:fb::Rotation)->fb::Rotation{
    let r=if auto{orient::read(Path::new(&orient::file_path())).ok().flatten().map(rotation).unwrap_or(current)}else{current};
    let native_portrait=libra2_ui::platform::native_portrait();
    let portrait=matches!(r,fb::Rotation::Cw90|fb::Rotation::Cw270)!=native_portrait;
    if level==Level::Large&&portrait{orient::Orientation::LandscapeButtonsDown.app_rotation()}else{r}
}
pub fn run()->Result<(),String>{
    signals();let path=save_path();let mut g=match std::fs::read_to_string(&path){Ok(s)=>match Game::load(&s){Ok(g)=>g,Err(e)=>{eprintln!("Minesweeper: saved board invalid: {e}");std::fs::copy(&path,path.with_extension("save.invalid")).map_err(|e|format!("preserve saved board: {e}"))?;Game::new(Level::Small,seed())}},Err(e)if e.kind()==std::io::ErrorKind::NotFound=>Game::new(Level::Small,seed()),Err(e)=>return Err(format!("read saved board: {e}"))};
    let mut panel=libra2_ui::appsleep::Surface::open(&std::env::var("LIBRA2_FB").unwrap_or("/dev/fb0".into())).map_err(|e|e.to_string())?;
    let auto=orient::app_auto_rotate();panel.rotation=desired(g.level,auto,panel.rotation);
    let(mut w,mut h)=panel.logical_size();let mut l=Layout::new(w,h,g.level);
    let window=MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);slint::platform::set_platform(Box::new(Host{window:window.clone(),start:Instant::now()})).map_err(|e|e.to_string())?;
    window.set_size(slint::PhysicalSize::new(w as u32,h as u32));let win=MinesweeperWindow::new().map_err(|e|e.to_string())?;
    let preferences = libra2_ui::prefs::Store::open(Path::new(sysfs::BOOKS_MOUNT), Path::new(libra2_ui::prefs::MOUNTS)).load();
    win.global::<Appearance>().set_dark(preferences.dark_mode);

    let q:Queue=Default::default();wire(&win,&q);if let Ok(label)=std::env::var("LIBRA2_APP_BACK_LABEL"){if !label.is_empty(){win.set_back_label(label.into())}}
    win.set_has_frontlight(libra2_ui::platform::capabilities().frontlight);
    let light=strip::Light::adopt(Path::new(sysfs::BACKLIGHT));win.set_brightness(light.brightness);win.set_warmth(light.warmth);win.set_warmth_available(light.available);
    let mut inputs=input::Input::open_watching(input::Watch::PagesAndTouch).map_err(|e|e.to_string())?;
    let bounds=(inputs.x_min,inputs.x_max,inputs.y_min,inputs.y_max);let mirror=libra2_ui::platform::touch_mirror_x();
    let mut inhibit=input::Inhibit::new();inhibit.arm(Instant::now());let mut admitted=false;let mut on_board=false;let mut gesture=Gesture::default();
    let mut frame=vec![Rgb565Pixel(0xffff);w*h];let mut reason=refresh::Reason::ScreenChange;let mut pending=g.level;
    let mut milliseconds=g.seconds.saturating_mul(1000);let mut last=Instant::now();let mut ticking=false;
    publish(&win,l,&g);
    'work:loop{
        if STOP.load(Ordering::SeqCst){break}
        match panel.checkpoint(&STOP, &mut inputs, &mut inhibit, || { if ticking { milliseconds=milliseconds.saturating_add(last.elapsed().as_millis() as u64); g.seconds=milliseconds/1000; } save(&path,&g,&win); }).map_err(|e|e.to_string())? {
            libra2_ui::appsleep::Wake::Idle => {},
            libra2_ui::appsleep::Wake::Stopped => break,
            libra2_ui::appsleep::Wake::Resumed => {
                admitted=false; gesture=Gesture::default(); on_board=false; last=Instant::now();
                q.borrow_mut().clear();
                window.dispatch_event(WindowEvent::PointerExited);
                eprintln!("minesweeper: resumed game; full wake refresh");
            }
        }
        let now=Instant::now();if ticking{milliseconds=milliseconds.saturating_add(now.duration_since(last).as_millis() as u64);g.seconds=milliseconds/1000;}last=now;
        let mut changed=false;
        for event in inputs.poll(){match orient::through(event,panel.rotation){
            input::Event::TouchDown{x,y}=>{admitted=inhibit.accepts(Instant::now());if !admitted{continue}let(x,y)=logical(&panel,x,y,bounds,mirror);on_board=!win.get_light_open()&&!win.get_new_open()&&gesture.begin(l,x,y,Instant::now());if !on_board{let position=slint::LogicalPosition::new(x as f32,y as f32);window.dispatch_event(WindowEvent::PointerMoved{position});window.dispatch_event(WindowEvent::PointerPressed{position,button:PointerEventButton::Left});}}
            input::Event::TouchMove{x,y}=>{if admitted{let(x,y)=logical(&panel,x,y,bounds,mirror);if on_board{gesture.moved(l,x,y)}else{window.dispatch_event(WindowEvent::PointerMoved{position:slint::LogicalPosition::new(x as f32,y as f32)})}}}
            input::Event::TouchUp{x,y}=>{if !admitted{continue}let(x,y)=logical(&panel,x,y,bounds,mirror);if on_board{if let Some((i,held))=gesture.finish(l,x,y,Instant::now()){changed|=if held||win.get_flag_mode(){g.flag(i)}else{g.reveal(i)};}}else{window.dispatch_event(WindowEvent::PointerReleased{position:slint::LogicalPosition::new(x as f32,y as f32),button:PointerEventButton::Left});window.dispatch_event(WindowEvent::PointerExited)}on_board=false;}
            _=>{}
        }}
        let acts:Vec<_>=q.borrow_mut().drain(..).collect();for a in acts{match a{
            Action::Back=>break 'work,
            Action::Light=>{if !win.get_new_open(){win.set_light_open(true);reason=refresh::Reason::ScreenChange;}},
            Action::CloseLight=>{win.set_light_open(false);reason=refresh::Reason::ScreenChange;},
            Action::DriveLight=>{for e in strip::Light::drive(Path::new(sysfs::BACKLIGHT),win.get_brightness(),win.get_warmth()){eprintln!("Minesweeper: light: {e}");}},
            Action::Flag=>{if !win.get_new_open()&&!win.get_light_open(){win.set_flag_mode(!win.get_flag_mode())}},
            Action::Choose(i)=>{if let Some(level)=Level::from_index(i){pending=level;win.set_new_open(true);reason=refresh::Reason::ScreenChange;}},
            Action::New=>{pending=g.level;win.set_new_open(true);reason=refresh::Reason::ScreenChange;},
            Action::Cancel=>{win.set_new_open(false);reason=refresh::Reason::ScreenChange;},
            Action::Confirm=>{if win.get_new_open(){g=Game::new(pending,seed());milliseconds=0;win.set_new_open(false);win.set_flag_mode(false);changed=true;reason=refresh::Reason::ScreenChange;}}
        }}
        let want=desired(g.level,auto,panel.rotation);if want!=panel.rotation{let before=(w,h);panel.rotation=want;(w,h)=panel.logical_size();libra2_ui::appsleep::resize_reused(&window,&mut frame,before,(w,h));gesture=Gesture::default();on_board=false;admitted=false;reason=refresh::Reason::Orientation;}
        l=Layout::new(w,h,g.level);publish(&win,l,&g);if changed{save(&path,&g,&win)}
        slint::platform::update_timers_and_animations();let mut zones=twotone::Zones::new(twotone::Quantise::Threshold);
        if !win.get_light_open()&&!win.get_new_open(){zones.add(l.rect());zones.add((w-364,344,300,48));zones.add((64,344,300,48));}
        let(_,marker)=paint::draw(&window,&panel,&mut frame,w,h,&zones,panel.take_refresh(Some(reason)).unwrap());if let Some(m)=marker{let _=panel.wait_for_update(m);}
        reason=refresh::Reason::InPage;let was_ticking=ticking;ticking=g.state()==State::Playing&&!win.get_light_open()&&!win.get_new_open();if was_ticking!=ticking{last=Instant::now();}
        // Round 97: the game clock ticking keeps the device awake; a game
        // not in play waits quietly and may sleep behind the screen.
        if let Err(e)=panel.wait(&inputs, &[],next_wait(ticking,milliseconds,auto),&window){
            libra2_ui::say!("libra2-minesweeper: lost idle work ownership: {e}");
            break 'work;
        }
    }
    if ticking{milliseconds=milliseconds.saturating_add(last.elapsed().as_millis() as u64);g.seconds=milliseconds/1000;}store(&path,&g).map_err(|e|format!("save: {e}"))?;Ok(())
}
fn logical(p:&fb::Framebuffer,x:i32,y:i32,(xmin,xmax,ymin,ymax):(i32,i32,i32,i32),mirror:bool)->(usize,usize){let fx=(((x-xmin).max(0) as f32/(xmax-xmin).max(1) as f32)*p.xres as f32) as usize;let fy=(((y-ymin).max(0) as f32/(ymax-ymin).max(1) as f32)*p.yres as f32) as usize;let fx=fx.min(p.xres-1);p.app_touch_to_logical(if mirror{p.xres-1-fx}else{fx},fy.min(p.yres-1))}
#[cfg(test)]mod tests{use super::*;#[test]fn tap_hold_and_drag_are_distinct(){let l=Layout::new(1264,1680,Level::Small);let now=Instant::now();let mut t=Gesture::default();t.begin(l,l.x+20,l.y+20,now);assert_eq!(t.finish(l,l.x+20,l.y+20,now+Duration::from_millis(599)),Some((0,false)));t.begin(l,l.x+20,l.y+20,now);assert_eq!(t.finish(l,l.x+20,l.y+20,now+Duration::from_millis(600)),Some((0,true)));assert_eq!(t.finish(l,l.x+20,l.y+20,now),None);t.begin(l,l.x+20,l.y+20,now);t.moved(l,l.x+l.cell,l.y);assert_eq!(t.finish(l,l.x+20,l.y+20,now+Duration::from_secs(1)),None);}}

/// The next wait, and whether the device may sleep behind the board during it
/// (round 97). A game in play has its clock ticking on the glass, so the wait
/// runs to the next second and keeps the device awake. Otherwise it waits
/// quietly for a finger, or polls the rotation if it is following it.
fn next_wait(ticking: bool, milliseconds: u64, auto: bool) -> libra2_ui::appsleep::Wait {
    if ticking {
        libra2_ui::appsleep::Wait::busy((1000 - milliseconds % 1000).min(500) as i32)
    } else {
        libra2_ui::appsleep::Wait::quiet(if auto { 500 } else { -1 })
    }
}

#[cfg(test)]
mod round97_tests {
    use super::*;
    use libra2_ui::appsleep::Wait;

    #[test]
    fn a_ticking_clock_keeps_the_device_awake_and_a_finished_game_does_not() {
        assert_eq!(next_wait(true, 1_700, false), Wait::busy(300));
        assert_eq!(next_wait(true, 1_200, true), Wait::busy(500));
        assert_eq!(next_wait(false, 1_700, true), Wait::quiet(500));
        assert_eq!(next_wait(false, 1_700, false), Wait::quiet(-1));
    }
}

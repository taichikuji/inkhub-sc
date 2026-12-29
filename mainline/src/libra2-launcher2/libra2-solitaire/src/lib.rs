//! Standalone InkHub Klondike, using the shared device input and painter.
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc, path::{Path,PathBuf}, time::Instant, sync::atomic::{AtomicBool,Ordering}};
use slint::{Model, platform::{Platform,WindowAdapter,WindowEvent,PointerEventButton}};
use slint::platform::software_renderer::{MinimalSoftwareWindow,RepaintBufferType,Rgb565Pixel};
use libra2_ui::{fb,input,orient,refresh,strip,sysfs,twotone};
pub mod game; pub mod layout; pub mod paint;
use game::{Game,Place,Card}; use layout::Layout;
slint::include_modules!();
pub struct Host {pub window:Rc<MinimalSoftwareWindow>,pub start:Instant}
impl Platform for Host {
    fn create_window_adapter(&self)->Result<Rc<dyn WindowAdapter>,slint::PlatformError>{Ok(self.window.clone())}
    fn duration_since_start(&self)->std::time::Duration{self.start.elapsed()}
    fn cursor_flash_cycle(&self)->std::time::Duration{std::time::Duration::ZERO}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Action {Back,Light,CloseLight,DriveLight,DrawSetting,New,Undo,Confirm,Cancel,Tap(Place)}
pub type Queue=Rc<RefCell<std::collections::VecDeque<Action>>>;
pub fn wire(win:&SolitaireWindow,q:&Queue) {
    macro_rules! bind {($method:ident,$act:expr)=>{{let q=q.clone();win.$method(move||q.borrow_mut().push_back($act));}}}
    bind!(on_back,Action::Back);bind!(on_light_pressed,Action::Light);bind!(on_light_dismissed,Action::CloseLight);
    bind!(on_light_changed,Action::DriveLight);bind!(on_new_game,Action::New);bind!(on_draw_setting,Action::DrawSetting);
    bind!(on_undo,Action::Undo);bind!(on_confirm,Action::Confirm);bind!(on_cancel,Action::Cancel);
}
#[derive(Default)]
pub struct View { pub selected:Option<Place>,pub scroll:usize,pub message:String }
impl View {
    pub fn tap(&mut self,g:&mut Game,p:Place)->bool {
        if p==Place::Stock {self.selected=None;self.message.clear();return g.draw_stock();}
        if let Some(from)=self.selected {
            if g.move_cards(from,p){self.selected=None;self.message.clear();return true;}
            if from==p {self.selected=None;self.message.clear();return false;}
            self.message="That move is not available.".into();
        } else if let Place::Foundation(s)=p {
            if g.auto_foundation(s){self.message.clear();return true;}
        }
        self.selected=if g.board.card(p).is_some(){Some(p)}else{None};
        false
    }
    pub fn scroll_by(&mut self,g:&Game,l:Layout,delta:isize) {self.scroll=self.scroll.saturating_add_signed(delta).min(l.max_scroll(&g.board));}
}
/// Board touches and button callbacks share one ordered queue. A fast Undo then
/// card tap must observe the undone board, even if both arrive in one input poll.
pub fn apply_game_action(a:Action,g:&mut Game,v:&mut View)->bool {
    match a {
        Action::Tap(p)=>v.tap(g,p),
        Action::Undo=>{v.selected=None;v.message.clear();g.undo()},
        _=>false,
    }
}
fn card(l:Layout,x:usize,y:isize,value:Option<Card>,back:bool,empty_label:&str,selected:bool)->PlayingCard {
    PlayingCard {x:x as f32,y:y as f32,w:l.cw as f32,h:l.ch as f32,
        rank:value.map(|c|c.label()).unwrap_or_else(||empty_label.into()).into(),
        suit:value.map(|c|c.glyph()).unwrap_or("").into(),back,empty:value.is_none(),selected}
}
fn update(model:slint::ModelRc<PlayingCard>,cells:Vec<PlayingCard>)->slint::ModelRc<PlayingCard> {
    if model.row_count()!=cells.len(){return Rc::new(slint::VecModel::from(cells)).into();}
    for(i,c)in cells.into_iter().enumerate(){if model.row_data(i).as_ref()!=Some(&c){model.set_row_data(i,c);}} model
}
pub fn publish(win:&SolitaireWindow,l:Layout,g:&Game,v:&View) {
    win.set_surface_w(l.w as f32);win.set_surface_h(l.h as f32);win.set_draw_count(g.draw as i32);win.set_can_undo(!g.history.is_empty());
    win.set_table_y(l.table as f32);win.set_table_height(l.viewport as f32);
    let mut top=vec![card(l,l.x(0),l.top as isize,None,!g.board.stock.is_empty(),if g.board.waste.is_empty(){"Stock"}else{"Again"},false),
        card(l,l.x(1),l.top as isize,g.board.waste.last().copied(),false,"Waste",v.selected==Some(Place::Waste))];
    for i in 0..4 {let mut c=card(l,l.x(i+3),l.top as isize,g.board.foundations[i].last().copied(),false,"A",v.selected==Some(Place::Foundation(i)));
        if c.empty {c.suit=Card(i as u8*13).glyph().into();}top.push(c);}
    let mut table=Vec::new();
    for i in 0..7 {
        if g.board.columns[i].is_empty(){table.push(card(l,l.x(i),-(v.scroll as isize),None,false,"K",false));}
        for(j,c)in g.board.columns[i].iter().enumerate(){let back=j<g.board.hidden[i];let selected=matches!(v.selected,Some(Place::Tableau(col,row)) if col==i&&j>=row);
            table.push(card(l,l.x(i),l.offset(&g.board,i,j) as isize-v.scroll as isize,(!back).then_some(*c),back,"",selected));}
    }
    win.set_top_cards(update(win.get_top_cards(),top));win.set_table_cards(update(win.get_table_cards(),table));
    let max=l.max_scroll(&g.board);let thumb=if max>0{l.viewport*l.viewport/(l.viewport+max)}else{0};
    win.set_scroll_height(thumb as f32);win.set_scroll_y(if max>0{(l.viewport-thumb)*v.scroll/max}else{0} as f32);
    let status=if g.board.won(){"Hand complete. Well played."}else if !v.message.is_empty(){&v.message}else if v.selected.is_some(){"Tap the destination. Tap again to deselect."}else{"Tap a card, then its destination. Tap an ace pile to move a card up."};
    if win.get_status().as_str()!=status{win.set_status(status.into());}
    let totals=format!("{} {} / {} {}{}",g.board.moves,if g.board.moves==1{"move"}else{"moves"},g.wins,if g.wins==1{"win"}else{"wins"},if max>0{" / Swipe or use page buttons for lower cards"}else{""});
    if win.get_totals().as_str()!=totals{win.set_totals(totals.into());}
}
static STOP:AtomicBool=AtomicBool::new(false);
extern "C" fn stop(_:libc::c_int){STOP.store(true,Ordering::SeqCst);}
fn signals(){unsafe{let mut sa:libc::sigaction=std::mem::zeroed();sa.sa_sigaction=stop as *const () as usize;libc::sigemptyset(&mut sa.sa_mask);libc::sigaction(libc::SIGTERM,&sa,std::ptr::null_mut());libc::sigaction(libc::SIGINT,&sa,std::ptr::null_mut());}}
fn seed()->u64{std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d|d.as_nanos() as u64).unwrap_or(1)}
fn save_path() -> PathBuf {
    libra2_ui::platform::session::AppStorage::from_env().save_file("solitaire.save")
}
fn read_save(path:&Path)->std::io::Result<String> {
    use std::io::Read;
    let mut text=String::new();
    std::fs::File::open(path)?.take(65537).read_to_string(&mut text)?;
    Ok(text)
}
pub fn store(path:&Path,g:&Game)->std::io::Result<()> {
    use std::io::Write;
    if let Some(p)=path.parent(){if !p.as_os_str().is_empty(){std::fs::create_dir_all(p)?;}}
    let tmp=path.with_extension("save.tmp");let mut f=std::fs::File::create(&tmp)?;f.write_all(g.save().as_bytes())?;f.sync_all()?;std::fs::rename(tmp,path)
}
fn rotation(o:orient::Orientation)->fb::Rotation {o.app_rotation()}
fn desired(auto:bool,current:fb::Rotation)->fb::Rotation {
    if auto {orient::read(Path::new(&orient::file_path())).ok().flatten().map(rotation).unwrap_or(current)}else{current}
}
pub fn run()->Result<(),String> {
    signals();let path=save_path();
    let mut g=match read_save(&path) {
        Ok(s)=>match Game::load(&s){Ok(g)=>g,Err(e)=>{eprintln!("Solitaire: invalid saved game: {e}");std::fs::copy(&path,path.with_extension("save.invalid")).map_err(|e|format!("preserve saved game: {e}"))?;Game::new(seed(),1,0)}},
        Err(e)if e.kind()==std::io::ErrorKind::NotFound=>Game::new(seed(),1,0),Err(e)=>return Err(format!("read saved game: {e}")),
    };
    let mut panel=libra2_ui::appsleep::Surface::open(&std::env::var("LIBRA2_FB").unwrap_or("/dev/fb0".into())).map_err(|e|e.to_string())?;
    let auto=orient::app_auto_rotate();panel.rotation=desired(auto,panel.rotation);
    let(mut w,mut h)=panel.logical_size();let mut l=Layout::new(w,h);let mut view=View::default();
    let window=MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(Host{window:window.clone(),start:Instant::now()})).map_err(|e|e.to_string())?;
    window.set_size(slint::PhysicalSize::new(w as u32,h as u32));let win=SolitaireWindow::new().map_err(|e|e.to_string())?;
    let preferences = libra2_ui::prefs::Store::open(Path::new(sysfs::BOOKS_MOUNT), Path::new(libra2_ui::prefs::MOUNTS)).load();
    win.global::<Appearance>().set_dark(preferences.dark_mode);

    let q:Queue=Default::default();wire(&win,&q);
    if let Ok(label)=std::env::var("LIBRA2_APP_BACK_LABEL"){if !label.is_empty(){win.set_back_label(label.into());}}
    win.set_has_frontlight(libra2_ui::platform::capabilities().frontlight);
    let light=strip::Light::adopt(Path::new(sysfs::BACKLIGHT));win.set_brightness(light.brightness);win.set_warmth(light.warmth);win.set_warmth_available(light.available);
    let mut inputs=input::Input::open_watching(input::Watch::PagesAndTouch).map_err(|e|e.to_string())?;
    let bounds=(inputs.x_min,inputs.x_max,inputs.y_min,inputs.y_max);let mirror=libra2_ui::platform::touch_mirror_x();
    let mut inhibit=input::Inhibit::new();inhibit.arm(Instant::now());let mut admitted=false;let mut down=None;
    let mut frame=vec![Rgb565Pixel(0xffff);w*h];let mut reason=refresh::Reason::ScreenChange;let mut pending=g.draw;let mut moves_since_clean=0;
    'work:loop {
        if STOP.load(Ordering::SeqCst){break;}
        match panel.checkpoint(&STOP, &mut inputs, &mut inhibit, || { if let Err(e)=store(&path,&g){eprintln!("Solitaire: save before sleep: {e}");} }).map_err(|e|e.to_string())? {
            libra2_ui::appsleep::Wake::Idle => {},
            libra2_ui::appsleep::Wake::Stopped => break,
            libra2_ui::appsleep::Wake::Resumed => {
                admitted=false; down=None;
                q.borrow_mut().clear();
                window.dispatch_event(WindowEvent::PointerExited);
                eprintln!("solitaire: resumed game; full wake refresh");
            }
        }
        let mut changed=false;
        for event in inputs.poll(){match orient::through(event,panel.rotation) {
            input::Event::TouchDown{x,y}=>{
                admitted=inhibit.accepts(Instant::now());if !admitted{continue;}
                let(x,y)=logical(&panel,x,y,bounds,mirror);
                if !win.get_light_open()&&!win.get_new_open()&&y>=l.top&&y<l.table+l.viewport {down=Some((x,y,false));}
                else {down=None;let position=slint::LogicalPosition::new(x as f32,y as f32);window.dispatch_event(WindowEvent::PointerMoved{position});window.dispatch_event(WindowEvent::PointerPressed{position,button:PointerEventButton::Left});}
            }
            input::Event::TouchMove{x,y}=>{if admitted {let(x,y)=logical(&panel,x,y,bounds,mirror);if let Some((xx,yy,drag))=&mut down { *drag|=xx.abs_diff(x)>32||yy.abs_diff(y)>32; }else{window.dispatch_event(WindowEvent::PointerMoved{position:slint::LogicalPosition::new(x as f32,y as f32)});}}}
            input::Event::TouchUp{x,y}=>{if !admitted{continue;}let(x,y)=logical(&panel,x,y,bounds,mirror);
                if let Some((xx,yy,drag))=down.take(){
                    if drag {if yy>=l.table&&yy.abs_diff(y)>xx.abs_diff(x){view.scroll_by(&g,l,yy as isize-y as isize);reason=refresh::Reason::ScreenChange;}}
                    else if l.hit(&g.board,view.scroll,xx,yy)==l.hit(&g.board,view.scroll,x,y){if let Some(p)=l.hit(&g.board,view.scroll,x,y){q.borrow_mut().push_back(Action::Tap(p));}}
                }else{window.dispatch_event(WindowEvent::PointerReleased{position:slint::LogicalPosition::new(x as f32,y as f32),button:PointerEventButton::Left});window.dispatch_event(WindowEvent::PointerExited);}
            }
            input::Event::PageDown{..}|input::Event::PageUp{..}=>{if !win.get_new_open()&&!win.get_light_open(){let direction=if matches!(orient::through(event,panel.rotation),input::Event::PageDown{..}){1}else{-1};view.scroll_by(&g,l,direction*(l.viewport as isize-100));reason=refresh::Reason::ScreenChange;}}
            _=>{}
        }}
        let actions:Vec<_>=q.borrow_mut().drain(..).collect();
        for a in actions {match a {
            Action::Back=>break 'work,
            Action::Light=>{win.set_light_open(true);reason=refresh::Reason::ScreenChange;},
            Action::CloseLight=>{win.set_light_open(false);reason=refresh::Reason::ScreenChange;},
            Action::DriveLight=>{for e in strip::Light::drive(Path::new(sysfs::BACKLIGHT),win.get_brightness(),win.get_warmth()){eprintln!("Solitaire light: {e}");}},
            Action::New|Action::DrawSetting=>{pending=if a==Action::DrawSetting{if g.draw==1{3}else{1}}else{g.draw};win.set_new_label(if a==Action::DrawSetting{format!("Start a draw-{} game?",pending).into()}else{"Start a new game?".into()});win.set_new_open(true);reason=refresh::Reason::ScreenChange;},
            Action::Cancel=>{win.set_new_open(false);reason=refresh::Reason::ScreenChange;},
            Action::Confirm=>{if win.get_new_open(){g=Game::new(seed(),pending,g.wins);view=View::default();changed=true;win.set_new_open(false);reason=refresh::Reason::ScreenChange;}},
            Action::Undo|Action::Tap(_)=>{changed|=apply_game_action(a,&mut g,&mut view);},
        }}
        let want=desired(auto,panel.rotation);
        if want!=panel.rotation {let before=(w,h);panel.rotation=want;(w,h)=panel.logical_size();libra2_ui::appsleep::resize_reused(&window,&mut frame,before,(w,h));down=None;admitted=false;view.scroll=0;reason=refresh::Reason::Orientation;}
        l=Layout::new(w,h);view.scroll=view.scroll.min(l.max_scroll(&g.board));
        if changed {
            moves_since_clean+=1;
            if moves_since_clean>=12 {reason=refresh::Reason::ScreenChange;moves_since_clean=0;}
            if let Err(e)=store(&path,&g){eprintln!("Solitaire save: {e}");view.message="Could not save this hand.".into();}
        }
        publish(&win,l,&g,&view);slint::platform::update_timers_and_animations();
        let mut zones=twotone::Zones::new(twotone::Quantise::Threshold);
        if !win.get_light_open()&&!win.get_new_open(){zones.add((64,l.top,w-128,l.table+l.viewport-l.top));}
        let(_,marker)=paint::draw(&window,&panel,&mut frame,w,h,&zones,panel.take_refresh(Some(reason)).unwrap());
        if let Some(m)=marker{let _=panel.wait_for_update(m);}
        reason=refresh::Reason::InPage;
        // Round 97: nothing of this game's own runs between moves, and a
        // rotation follow survives a sleep, so every wait is quiet.
        if let Err(e)=panel.wait(&inputs, &[],libra2_ui::appsleep::Wait::quiet(if auto{500}else{-1}),&window){
            libra2_ui::say!("libra2-solitaire: lost idle work ownership: {e}");
            break 'work;
        }
    }
    store(&path,&g).map_err(|e|format!("save: {e}"))?;Ok(())
}
fn logical(p:&fb::Framebuffer,x:i32,y:i32,(xmin,xmax,ymin,ymax):(i32,i32,i32,i32),mirror:bool)->(usize,usize) {
    let fx=(((x-xmin).max(0) as f32/(xmax-xmin).max(1) as f32)*p.xres as f32) as usize;
    let fy=(((y-ymin).max(0) as f32/(ymax-ymin).max(1) as f32)*p.yres as f32) as usize;let fx=fx.min(p.xres-1);
    p.app_touch_to_logical(if mirror{p.xres-1-fx}else{fx},fy.min(p.yres-1))
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn two_taps_move_a_run_and_repeated_tap_deselects() {
        let mut g=Game::new(1,1,0);let mut v=View::default();let p=Place::Tableau(0,0);
        assert!(!v.tap(&mut g,p));assert_eq!(v.selected,Some(p));assert!(!v.tap(&mut g,p));assert_eq!(v.selected,None);
        assert!(v.tap(&mut g,Place::Stock));assert_eq!(g.board.waste.len(),1);
    }
    #[test] fn a_legal_two_tap_move_changes_the_board_and_undo_restores_it() {
        for seed in 1..100 {
            let mut g=Game::new(seed,1,0);
            for i in 0..7 {for j in 0..7 {
                let from=Place::Tableau(i,g.board.columns[i].len()-1);let to=Place::Tableau(j,g.board.columns[j].len()-1);
                if g.board.can_move(from,to){let before=g.board.clone();let mut v=View::default();assert!(!v.tap(&mut g,from));assert!(v.tap(&mut g,to));assert_eq!(v.selected,None);g.board.validate().unwrap();assert!(g.undo());assert_eq!(g.board,before);return;}
            }}
        }
        panic!("fixture contains no legal move");
    }

    #[test] fn rapid_undo_then_foundation_tap_preserves_event_order() {
        let mut g=Game::new(1,1,0);g.board.columns=Default::default();g.board.hidden=[0;7];g.board.stock.clear();g.board.waste=vec![Card(51)];
        g.board.foundations=std::array::from_fn(|s|(0..if s==3{12}else{13}).map(|r|Card(s as u8*13+r)).collect());
        let mut v=View::default();
        for a in [Action::Tap(Place::Foundation(3)),Action::Undo,Action::Tap(Place::Foundation(3))] {assert!(apply_game_action(a,&mut g,&mut v));}
        assert!(g.board.won());assert_eq!(g.wins,1);assert_eq!(g.history.len(),1);g.board.validate().unwrap();
    }

}

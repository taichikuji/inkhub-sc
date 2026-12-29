//! Full-screen Pomodoro using InkHub's shared app lifecycle and panel policy.
use std::{cell::RefCell, path::{Path, PathBuf}, rc::Rc, sync::atomic::{AtomicBool, Ordering}, time::Instant};
use slint::{ComponentHandle, platform::{Platform, WindowAdapter, WindowEvent, PointerEventButton,
    software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel}}};
use libra2_ui::{appsleep, fb, input, orient, refresh};
pub mod timer;
pub mod ui { slint::include_modules!(); }
use timer::{Timer, Now, Phase, Status};

static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: libc::c_int) { STOP.store(true, Ordering::SeqCst); }
pub struct Host { pub window: Rc<MinimalSoftwareWindow>, pub start: Instant }
impl Platform for Host {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> { Ok(self.window.clone()) }
    fn duration_since_start(&self) -> std::time::Duration { self.start.elapsed() }
    fn cursor_flash_cycle(&self) -> std::time::Duration { std::time::Duration::ZERO }
}

fn now(boot_id: &str, offset: i64) -> Now {
    let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
    // CLOCK_BOOTTIME includes time suspended and ignores NTP clock corrections.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut ts); }
    Now { wall, boot: ts.tv_sec as i64, boot_id: boot_id.into(), offset }
}
fn save(path: &Path, timer: &Timer) -> std::io::Result<()> {
    use std::io::Write;
    let parent = path.parent().unwrap();
    std::fs::create_dir_all(parent)?;
    let temp = path.with_extension("tmp");
    let mut file = std::fs::File::create(&temp)?;
    file.write_all(timer.encode().as_bytes())?;
    file.sync_all()?;
    std::fs::rename(temp, path)?;
    std::fs::File::open(parent)?.sync_all()
}
fn rotation(o: orient::Orientation) -> fb::Rotation {
    o.app_rotation()
}
pub fn initialise(win: &ui::PomodoroWindow) {
    let segments: Vec<_> = (0..60).map(|i| {
        let a = (i as f64 * 6.0 - 89.0).to_radians();
        let b = (i as f64 * 6.0 - 85.0).to_radians();
        ui::TimerSegment { path: format!("M {:.3} {:.3} A 336 336 0 0 1 {:.3} {:.3}",
            360.0+336.0*a.cos(),360.0+336.0*a.sin(),360.0+336.0*b.cos(),360.0+336.0*b.sin()).into() }
    }).collect();
    win.set_segments(Rc::new(slint::VecModel::from(segments)).into());
}
pub fn publish(win: &ui::PomodoroWindow, t: &Timer, now: &Now) {
    let focus = t.phase == Phase::Focus;
    if win.get_focus_mode() != focus { win.set_focus_mode(focus); }
    win.set_phase(t.phase.label().into());
    win.set_countdown(t.clock(now).into());
    win.set_completed(t.today.to_string().into());
    let adjustable = t.status == Status::Ready;
    if win.get_adjustable() != adjustable { win.set_adjustable(adjustable); }
    let filled = ((u64::from(t.remaining(now))*60).div_ceil(u64::from(t.total))) as i32;
    if win.get_filled_segments() != filled { win.set_filled_segments(filled); }
    win.set_status(match t.status {
        Status::Ready => "Ready when you are", Status::Running => if t.phase == Phase::Focus {"Time for one thing"}else{"Time to rest"},
        Status::Paused => "Paused", Status::Done => if t.phase == Phase::Focus {"Focus complete"}else{"Break complete"},
    }.into());
    let primary = match t.status {
        Status::Ready=>"Start", Status::Running=>"Pause", Status::Paused=>"Resume",
        Status::Done=>if t.phase==Phase::Focus {"Start break"}else{"Start focus"},
    };
    win.set_primary(primary.into());
    let next = if t.phase != Phase::Focus { Phase::Focus }
        else if (t.completed.saturating_add(u32::from(t.status != Status::Done))) % 4 == 0 {Phase::Long} else {Phase::Short};
    let i = match next {Phase::Focus=>0,Phase::Short=>1,Phase::Long=>2};
    win.set_next_label(format!("Next: {} {} of {}",t.minutes[i], if t.minutes[i]==1 {"minute"}else{"minutes"}, if next==Phase::Focus {"focus"}else{"rest"}).into());
    win.set_durations(Rc::new(slint::VecModel::from(t.minutes.iter().map(|m| format!("{m} min").into()).collect::<Vec<_>>())).into());
}
fn paint(window: &MinimalSoftwareWindow, panel: &fb::Framebuffer, frame: &mut [Rgb565Pixel], w: usize,
    reason: refresh::Reason, dark: bool, settings_open: bool) {
    let policy = refresh::for_reason(reason);
    let policy = if dark { policy.inverted() } else { policy };
    let h = frame.len()/w;
    let mut zones = libra2_ui::twotone::Zones::new(libra2_ui::twotone::shipped());
    if settings_open {
        zones.add((64,280,w.saturating_sub(128),h.saturating_sub(330)));
    } else {
        zones.add((64,267,w.saturating_sub(128),100));
        let (x,y,size) = if w > h { (84,439,630) } else { ((w-720)/2,407,720) };
        zones.add((x+(size-400)/2,y+size*22/100,400,70));
        zones.add((x+(size-500)/2,y+size*34/100,500,190));
        zones.add((x+(size-400)/2,y+size*75/100,400,62));
        if w > h { zones.add((794,524,w.saturating_sub(878),400)); }
        else { zones.add((64,1159,w.saturating_sub(128),400)); }
    }
    libra2_ui::typing::draw(window,panel,frame,w,policy,&zones,libra2_ui::twotone::Ink::Normal);
}

pub fn run() -> Result<(), String> {
    unsafe {
        let mut sa:libc::sigaction=std::mem::zeroed();sa.sa_sigaction=stop as *const () as usize;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(libc::SIGTERM,&sa,std::ptr::null_mut());libc::sigaction(libc::SIGINT,&sa,std::ptr::null_mut());
    }
    let store=libra2_ui::prefs::Store::open(Path::new(libra2_ui::sysfs::BOOKS_MOUNT),Path::new(libra2_ui::prefs::MOUNTS));
    let prefs=store.load();
    let mut clock=libra2_ui::clock::Page::new();clock.chosen=prefs.zone;
    let boot_id=std::fs::read_to_string("/proc/sys/kernel/random/boot_id").map_err(|e|e.to_string())?;
    let offset=i64::from(clock.offset(now(&boot_id,0).wall));
    let data=PathBuf::from(std::env::var_os("LIBRA2_DATA_DIR").unwrap_or_else(||"/mnt/onboard/libra2-linux/pomodoro".into()));
    let path=data.join("timer.json");
    let mut notice=String::new();
    let mut timer=match std::fs::read_to_string(&path) {
        Ok(text)=>Timer::decode(&text,&now(&boot_id,offset)).unwrap_or_else(|| {
            notice="Saved timer could not be read. Starting fresh.".into();Timer::new(&now(&boot_id,offset)) }),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Timer::new(&now(&boot_id,offset)),
        Err(e)=>return Err(format!("cannot read saved timer: {e}")),
    };
    let fb_path=std::env::var("LIBRA2_FB").unwrap_or_else(|_|"/dev/fb0".into());
    let mut panel=appsleep::Surface::open(&fb_path).map_err(|e|e.to_string())?;
    let auto=orient::app_auto_rotate();
    if auto { if let Ok(Some(o))=orient::read(Path::new(&orient::file_path())) { panel.rotation=rotation(o); } }
    let (mut w,mut h)=panel.logical_size();
    // Partial software repainting accumulates antialiasing changes on the ring
    // paths. Compose afresh, then send only actual pixel changes to the panel.
    let window=MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host {window:window.clone(),start:Instant::now()})).map_err(|e|e.to_string())?;
    window.set_size(slint::PhysicalSize::new(w as u32,h as u32));
    let win=ui::PomodoroWindow::new().map_err(|e|e.to_string())?;
    win.global::<ui::Appearance>().set_dark(prefs.dark_mode);
    win.set_back_label(std::env::var("LIBRA2_APP_BACK_LABEL").unwrap_or_else(|_|"My Apps".into()).into());
    initialise(&win);
    win.show().map_err(|e|e.to_string())?;
    let queue=Rc::new(RefCell::new(Vec::<i32>::new()));
    { let q=queue.clone();win.on_act(move|a|q.borrow_mut().push(a)); }
    let mut frame=vec![Rgb565Pixel(0xffff);w*h];
    let mut inputs=input::Input::open_watching(input::Watch::PagesAndTouch).map_err(|e|e.to_string())?;
    let bounds=(inputs.x_min,inputs.x_max,inputs.y_min,inputs.y_max);
    let mirror=libra2_ui::platform::touch_mirror_x();
    let mut inhibit=input::Inhibit::new();inhibit.arm(Instant::now());
    let mut admitted=false;
    let mut pending:Option<Phase>=None;
    let mut dirty=true;let mut full=true;let mut last_left=u32::MAX;let mut last_clear=Instant::now();
    'app: loop {
        if STOP.load(Ordering::SeqCst) {break;}
        match panel.checkpoint(&STOP,&mut inputs,&mut inhibit,|| {
            if let Err(e)=save(&path,&timer) {eprintln!("libra2-pomodoro: save before sleep: {e}");}
        }).map_err(|e|e.to_string())? {
            appsleep::Wake::Idle=>{}, appsleep::Wake::Stopped=>break,
            appsleep::Wake::Resumed=>{
                admitted=false;queue.borrow_mut().clear();pending=None;win.set_confirmation("".into());
                window.dispatch_event(WindowEvent::PointerExited);dirty=true;full=true;
                eprintln!("libra2-pomodoro: resumed; deadline retained");
            }
        }
        let stamp=now(&boot_id,offset);
        let was_running = timer.status == Status::Running;
        let mut durable=timer.tick(&stamp);
        let just_finished = was_running && timer.status == Status::Done;
        if durable {dirty=true;full=true;eprintln!("libra2-pomodoro: state {:?}, completed {}",timer.status,timer.completed);}
        for event in inputs.poll() {
            let (x,y,kind)=match event {
                input::Event::TouchDown{x,y}=>{admitted=inhibit.accepts(Instant::now());(x,y,0)},
                input::Event::TouchMove{x,y}=>(x,y,1), input::Event::TouchUp{x,y}=>(x,y,2),
                _=>continue,
            };
            if !admitted {continue;}
            let fx=((x-bounds.0) as f64/(bounds.1-bounds.0).max(1) as f64 *panel.xres as f64).clamp(0.0,(panel.xres-1) as f64) as usize;
            let fy=((y-bounds.2) as f64/(bounds.3-bounds.2).max(1) as f64 *panel.yres as f64).clamp(0.0,(panel.yres-1) as f64) as usize;
            let (x,y)=panel.app_touch_to_logical(if mirror {panel.xres-1-fx}else{fx},fy);
            let position=slint::LogicalPosition::new(x as f32,y as f32);
            window.dispatch_event(WindowEvent::PointerMoved{position});
            if kind==0 {window.dispatch_event(WindowEvent::PointerPressed{position,button:PointerEventButton::Left});}
            if kind==2 {window.dispatch_event(WindowEvent::PointerReleased{position,button:PointerEventButton::Left});window.dispatch_event(WindowEvent::PointerExited);admitted=false;}
        }
        for action in queue.borrow_mut().drain(..) {
            dirty=true;
            match action {
                1=>if win.get_settings_open() {win.set_settings_open(false);full=true;}else{break 'app;},
                2=>{win.set_settings_open(true);full=true;},
                3|4|8=>{
                    let phase=if action==8 {timer.phase}else if action==3 {Phase::Focus}else if timer.completed>0 && timer.completed%4==0 {Phase::Long}else{Phase::Short};
                    if action!=8 && phase==timer.phase {continue;}
                    if matches!(timer.status,Status::Running|Status::Paused) {
                        pending=Some(phase);win.set_confirmation("Start over? Your current session will not count as completed.".into());full=true;
                    }else{timer.select(phase);durable=true;full=true;}
                }
                5=>{if !just_finished {timer.toggle(&stamp);durable=true;}},
                6|7=>{timer.adjust_current(if action==6 {-1}else{1} * if timer.phase==Phase::Focus {5}else{1});durable=true;},
                10=>{pending=None;win.set_confirmation("".into());full=true;},
                11=>{if let Some(p)=pending.take(){timer.select(p);durable=true;}win.set_confirmation("".into());full=true;},
                20..=25=>{let index=((action-20)/2) as usize;timer.adjust(index,if action%2==0 {-1}else{1});durable=true;},
                _=>{},
            }
        }
        if durable {if let Err(e)=save(&path,&timer){notice="Could not save timer. Check card storage.".into();eprintln!("libra2-pomodoro: save: {e}");}}
        let mut following=false;
        if auto {if let Ok(Some(o))=orient::read(Path::new(&orient::file_path())) {
            following=true;let want=rotation(o);
            if want!=panel.rotation {panel.rotation=want;let after=panel.logical_size();
                appsleep::resize_reused(&window,&mut frame,(w,h),after);(w,h)=after;
                window.dispatch_event(WindowEvent::PointerExited);admitted=false;inhibit.arm(Instant::now());dirty=true;full=true;}
        }}
        let left=timer.remaining(&stamp);
        if left!=last_left {dirty |= !win.get_settings_open();last_left=left;}
        if timer.status==Status::Running && !win.get_settings_open() && last_clear.elapsed().as_secs()>=60 {full=true;dirty=true;}
        let reason=panel.take_refresh(if dirty {Some(if full {refresh::Reason::ScreenChange}else{refresh::Reason::InPage})}else{None});
        if let Some(reason)=reason {
            if win.get_surface_w() != w as f32 { win.set_surface_w(w as f32); }
            if win.get_surface_h() != h as f32 { win.set_surface_h(h as f32); }
            if win.get_notice().as_str() != notice { win.set_notice(notice.clone().into()); }
            publish(&win,&timer,&stamp);
            slint::platform::update_timers_and_animations();
            paint(&window,&panel,&mut frame,w,reason,prefs.dark_mode,win.get_settings_open());
            if refresh::for_reason(reason).flashes(){last_clear=Instant::now();}
            dirty=false;full=false;
        }
        // Round 97: a running timer is the constant refresh Justin named,
        // and keeps the device awake. Ready, paused or done is quiet.
        let wait = next_wait(
            following,
            timer.status == Status::Running,
            ((86400 - (stamp.wall + stamp.offset).rem_euclid(86400)) * 1000) as i32,
        );
        if let Err(e) = panel.wait(&inputs, &[], wait, &window) {
            libra2_ui::say!("libra2-pomodoro: lost idle work ownership: {e}");
            break 'app;
        }
    }
    timer.tick(&now(&boot_id,offset));
    save(&path,&timer).map_err(|e|format!("save on exit: {e}"))?;
    Ok(())
}

/// The next wait, and whether the device may sleep behind the timer during it
/// (round 97). A running timer is the constant refresh Justin excepted on 23
/// September 2026: it counts down on the glass and must ring on time, so it
/// keeps the device awake. Ready, paused or done waits quietly, for the next
/// midnight or for the rotation poll.
fn next_wait(following: bool, running: bool, until_midnight_ms: i32) -> libra2_ui::appsleep::Wait {
    use libra2_ui::appsleep::Wait;
    let timeout = if following { 500 } else if running { 1000 } else { until_midnight_ms };
    if running { Wait::busy(timeout) } else { Wait::quiet(timeout) }
}

#[cfg(test)]
mod round97_tests {
    use super::*;
    use libra2_ui::appsleep::Wait;

    #[test]
    fn a_running_timer_keeps_the_device_awake_and_a_stopped_one_does_not() {
        assert_eq!(next_wait(false, true, 5_000), Wait::busy(1000));
        assert_eq!(next_wait(true, true, 5_000), Wait::busy(500), "following does not make it quiet");
        assert_eq!(next_wait(true, false, 5_000), Wait::quiet(500));
        assert_eq!(next_wait(false, false, 5_000), Wait::quiet(5_000));
    }
}

#[cfg(test)]
mod render_tests {
    use super::*;

    #[test]
    fn adjusting_ready_duration_keeps_the_ring_identical() {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Host {window:window.clone(),start:Instant::now()})).unwrap();
        window.set_size(slint::PhysicalSize::new(1404,1872));
        let win = ui::PomodoroWindow::new().unwrap();
        win.set_surface_w(1404.0); win.set_surface_h(1872.0);
        initialise(&win); win.show().unwrap();
        let now = Now {wall:0,boot:0,boot_id:"test".into(),offset:0};
        let mut timer = Timer::new(&now);
        let mut frame = vec![Rgb565Pixel(0xffff);1404*1872];
        publish(&win,&timer,&now);
        window.request_redraw();
        window.draw_if_needed(|renderer| { renderer.render(&mut frame,1404); });
        let before = frame.clone();
        timer.adjust_current(5);
        publish(&win,&timer,&now);
        window.request_redraw();
        window.draw_if_needed(|renderer| { renderer.render(&mut frame,1404); });
        let outside_countdown = frame.iter().zip(&before).enumerate().filter(|(i,(a,b))| {
            let (x,y) = (i%1404,i/1404);
            a.0 != b.0 && !(x>=372 && x<1032 && y>=651 && y<842)
        }).count();
        assert_eq!(outside_countdown,0,"only the countdown should change when a ready timer is adjusted");
        assert_ne!(frame,before);
    }
}

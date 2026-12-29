//! Render the production UI and exercise its actual touch targets on the host.
use std::{cell::Cell, path::Path, rc::Rc, time::Instant};
use slint::{ComponentHandle, platform::{WindowEvent, PointerEventButton,
    software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel}}};
use libra2_pomodoro::{Host, initialise, publish, timer::{Now, Timer}, ui::{PomodoroWindow, Appearance}};

fn main() -> Result<(),Box<dyn std::error::Error>> {
    let out=std::env::args().nth(1).expect("output directory");let out=Path::new(&out);
    std::fs::create_dir_all(out)?;
    let window=MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host {window:window.clone(),start:Instant::now()}))?;
    let win=PomodoroWindow::new()?;initialise(&win);win.show()?;
    let action=Rc::new(Cell::new(0));{let a=action.clone();win.on_act(move|n|a.set(n));}
    let stamp=Now {wall:864000,boot:0,boot_id:"preview".into(),offset:0};
    for (name,w,h) in [("portrait",1264usize,1680usize),("landscape",1680,1264)] {
        window.set_size(slint::PhysicalSize::new(w as u32,h as u32));win.set_surface_w(w as f32);win.set_surface_h(h as f32);
        let mut frame=vec![Rgb565Pixel(0xffff);w*h];
        let draw=|file:&str,frame:&mut Vec<Rgb565Pixel>| -> Result<(),Box<dyn std::error::Error>> {
            slint::platform::update_timers_and_animations();
            for _ in 0..2 {window.request_redraw();window.draw_if_needed(|r| {r.render(frame,w);});}
            let pixels=libra2_ui::png::from_frame(frame.iter().map(|p|p.0),false);
            let png=libra2_ui::png::grey(&pixels,w,h)?;
            std::fs::write(out.join(format!("{name}-{file}.png")),png)?;Ok(())
        };
        let tap=|x:f32,y:f32,expected:i32| {
            action.set(0);let position=slint::LogicalPosition::new(x,y);
            window.dispatch_event(WindowEvent::PointerMoved{position});
            window.dispatch_event(WindowEvent::PointerPressed{position,button:PointerEventButton::Left});
            window.dispatch_event(WindowEvent::PointerReleased{position,button:PointerEventButton::Left});
            window.dispatch_event(WindowEvent::PointerExited);
            assert_eq!(action.get(),expected,"{name} tap {x},{y}");
        };
        let mut timer=Timer::new(&stamp);publish(&win,&timer,&stamp);
        win.set_settings_open(false);win.global::<Appearance>().set_dark(false);
        draw("ready",&mut frame)?;
        tap(150.0,70.0,1);tap((w-140) as f32,70.0,2);
        tap(250.0,310.0,3);tap((w-250) as f32,310.0,4);
        let (base_x,base_y,control_w)=if w>h {(794.0,524.0,802.0)}else{(64.0,1159.0,1136.0)};
        tap(base_x+70.0,base_y+174.0,6);
        tap(base_x+control_w/2.0,base_y+174.0,5);
        tap(base_x+control_w-70.0,base_y+174.0,7);
        timer.toggle(&stamp);
        let later=Now{boot:450,wall:864450,..stamp.clone()};publish(&win,&timer,&later);
        draw("running",&mut frame)?;
        tap(base_x+control_w/2.0,base_y+326.0,8);
        timer.toggle(&later);publish(&win,&timer,&later);draw("paused",&mut frame)?;
        win.global::<Appearance>().set_dark(true);draw("dark",&mut frame)?;
        win.global::<Appearance>().set_dark(false);win.set_settings_open(true);draw("settings",&mut frame)?;
        for i in 0..3 {tap((w-504) as f32,(350+i*165) as f32,20+i*2);tap((w-124) as f32,(350+i*165) as f32,21+i*2);}
        win.set_confirmation("Start over? Your current session will not count as completed.".into());draw("confirm",&mut frame)?;
        tap(220.0,((h-430)/2+320) as f32,10);tap((w-220) as f32,((h-430)/2+320) as f32,11);
        win.set_confirmation("".into());win.set_settings_open(false);
        timer.toggle(&later);timer.tick(&Now{boot:3000,wall:867000,..stamp.clone()});publish(&win,&timer,&Now{boot:3000,wall:867000,..stamp.clone()});draw("complete",&mut frame)?;
        println!("{name}: production UI, focus/break, timer, adjustment, reset, settings and confirmation touch targets passed");
    }
    Ok(())
}

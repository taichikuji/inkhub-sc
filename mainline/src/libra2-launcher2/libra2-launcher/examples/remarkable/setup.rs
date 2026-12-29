//! Optional setup guide over the settings supported by this device.
use std::rc::Rc;
use libra2_launcher::MainWindow;
use slint::ComponentHandle;
use super::preferences::Preferences;

const STEPS: [&str;7]=["welcome","language","time-zone","wifi","setup-layout","weather-setup","transfer"];
#[derive(Clone,Copy)]
enum Action { Next, Skip, Back }
#[derive(Debug,PartialEq)]
enum Destination { Step(usize), Finish, Ignore }
fn destination(step: i32, action: Action) -> Destination {
    let Ok(step)=usize::try_from(step) else {return Destination::Ignore};
    if step>=STEPS.len() {return Destination::Ignore;}
    match action {
        Action::Back=>Destination::Step(step.saturating_sub(1)),
        Action::Skip if step==0=>Destination::Finish,
        _ if step+1==STEPS.len()=>Destination::Finish,
        _=>Destination::Step(step+1),
    }
}
fn show(ui: &MainWindow, step: usize) {
    ui.set_open_card("".into());ui.set_place_open(false);
    if STEPS[step]=="time-zone" {ui.invoke_time_open_zones();}
    ui.set_screen(STEPS[step].into());ui.set_setup_step(step as i32);
    ui.set_setup_left(if step==0 {"Skip setup"} else {"Skip"}.into());
    ui.set_setup_right(if step==0 {"Set up"} else if step+1==STEPS.len() {"Done"} else {"Next"}.into());
}
pub fn cancel(ui: &MainWindow) {
    ui.set_setup_step(-1);ui.set_place_open(false);
}
fn act(ui: &MainWindow, preferences: &Preferences, action: Action) {
    match destination(ui.get_setup_step(),action) {
        Destination::Step(step)=>show(ui,step),
        Destination::Finish=> {
            preferences.home.borrow_mut().setup_done=true;preferences.save(ui);
            cancel(ui);ui.set_screen("home".into());
        },
        Destination::Ignore=>(),
    }
}
pub fn attach(ui: &MainWindow, preferences: Rc<Preferences>) {
    let w=ui.as_weak();ui.on_setup_again(move || if let Some(ui)=w.upgrade() {show(&ui,0);});
    macro_rules! attach {
        ($callback:ident,$action:expr)=>{{
            let p=preferences.clone();let w=ui.as_weak();
            ui.$callback(move || if let Some(ui)=w.upgrade() {act(&ui,&p,$action);});
        }};
    }
    attach!(on_setup_left_pressed,Action::Skip);
    attach!(on_setup_right_pressed,Action::Next);
    attach!(on_setup_back,Action::Back);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guide_can_finish_skip_back_or_cancel_without_wrapping() {
        for action in [Action::Next,Action::Skip,Action::Back] {
            assert_eq!(destination(-1,action),Destination::Ignore);
            assert_eq!(destination(7,action),Destination::Ignore);
        }
        assert_eq!(destination(0,Action::Skip),Destination::Finish);
        assert_eq!(destination(0,Action::Back),Destination::Step(0));
        for step in 0..6 {assert_eq!(destination(step,Action::Next),Destination::Step(step as usize+1));}
        for step in 1..6 {assert_eq!(destination(step,Action::Skip),Destination::Step(step as usize+1));}
        for step in 1..7 {assert_eq!(destination(step,Action::Back),Destination::Step(step as usize-1));}
        assert_eq!(destination(6,Action::Next),Destination::Finish);
        assert_eq!(destination(6,Action::Skip),Destination::Finish);
    }
}

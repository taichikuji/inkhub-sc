//! Stock firmware policy is separate from signed InkHub package updates.
use std::{cell::RefCell, path::{Path, PathBuf}, process::Command, rc::Rc, sync::mpsc, time::Duration};
use libra2_launcher::MainWindow;
use slint::ComponentHandle;
const MARKER: &str = "/usr/lib/inkhub-stock-updates-blocked";

pub struct State {
    root: PathBuf,
    receive: Option<mpsc::Receiver<Result<String, String>>>,
}
impl State {
    pub fn poll(&mut self, ui: &MainWindow) {
        let result = self.receive.as_ref().and_then(|r| match r.try_recv() {
            Ok(v) => Some(v),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("Could not save the preference. Try again.".into())),
        });
        if let Some(result) = result {
            self.receive = None;
            ui.set_stock_updates_value(if Path::new(MARKER).is_file() { "On" } else { "Off" }.into());
            ui.set_stock_updates_notice(result.unwrap_or_else(|e| e).into());
        }
    }
}
pub fn attach(ui: &MainWindow, root: &Path) -> Rc<RefCell<State>> {
    let state = Rc::new(RefCell::new(State { root: root.into(), receive: None }));
    ui.set_stock_updates_available(root.join("startup/stock-updates.sh").is_file());
    ui.set_stock_updates_value(if Path::new(MARKER).is_file() { "On" } else { "Off" }.into());
    ui.set_stock_updates_notice("Applies after restart, including in reMarkable OS. InkHub updates stay available.".into());
    let weak = ui.as_weak();
    let shared = state.clone();
    ui.on_stock_updates_toggle(move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut state = shared.borrow_mut();
        if state.receive.is_some() { return; }
        let action = if Path::new(MARKER).is_file() { "allow" } else { "block" };
        let root = state.root.clone();
        let (send, receive) = mpsc::channel();
        state.receive = Some(receive);
        ui.set_stock_updates_value("Saving…".into());
        std::thread::spawn(move || {
            let mut cmd = Command::new("/bin/sh");
            cmd.arg(root.join("startup/stock-updates.sh")).arg(action).env("INKHUB_REMARKABLE_ROOT", &root);
            let result = super::sharing::run_command(cmd, Duration::from_secs(30))
                .map_err(|e| e.to_string()).and_then(|(ok, out, err)| if ok { Ok(out.trim().into()) } else { Err(err.chars().take(200).collect()) });
            let _ = send.send(result);
        });
    });
    state
}

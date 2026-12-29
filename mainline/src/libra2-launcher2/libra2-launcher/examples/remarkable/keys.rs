//! One keyboard owner for launcher fields, with a contextual action label.
use std::{cell::RefCell, rc::Rc};
use libra2_launcher::{MainWindow, board::Board, keyboard::{self, Keyboard}};
use slint::ComponentHandle;

pub struct Keys { board: Rc<Board>, keyboard: Rc<RefCell<Keyboard>>, context: String, strip: bool }
impl Keys {
    pub fn poll(&mut self, ui: &MainWindow) {
        // THE TERMINAL PAGE GETS THE STRIP, and it is the only page that
        // does. The board is otherwise stock's, which types into text fields
        // and has no Ctrl, Tab, Escape or arrows; the strip's extra row is
        // the keys a shell needs and a text field has no use for (round 7h,
        // DEVIATIONS 260 and 268). Asked of the SCREEN rather than of the
        // word, because a commit label is not an identity.
        let terminal=ui.get_screen()==super::terminal::SCREEN;
        let context=if terminal { libra2_launcher::TERM_COMMIT }
            else if ui.get_search_field_showing() { "Go" }
            else if ui.get_opds_ask_open() {
                if ui.get_opds_ask_title().starts_with("Search") {"Search"}
                else if ui.get_opds_ask_title().starts_with("Edit") {"Save"} else {"Add"}
            }
            else if ui.get_sync_ask_open() { "Save" }
            else if ui.get_cloud_ask_open() { "Save" }
            else if ui.get_place_open() { "Search" }
            else if ui.get_wifi_field_showing() { "Join" } else { "Done" };
        if self.context!=context || self.strip!=terminal {
            self.context=context.into();
            self.strip=terminal;
            *self.keyboard.borrow_mut()=if terminal { Keyboard::with_strip(context) }
                else { Keyboard::new(context) };
            ui.set_commit_label(context.into());
            self.board.publish(ui,&self.keyboard.borrow());
        }
    }
}
pub fn attach(ui: &MainWindow) -> Keys {
    let board=Rc::new(Board::new());ui.set_keys(board.model());
    let keyboard=Rc::new(RefCell::new(Keyboard::new("Done")));
    let weak=ui.as_weak();let b=board.clone();let k=keyboard.clone();
    ui.on_key_tapped(move |index| {
        if let (Some(ui),Ok(index))=(weak.upgrade(),usize::try_from(index)) {
            let emit=k.borrow_mut().press(index);
            if emit.relabelled {b.publish(&ui,&k.borrow());}
            keyboard::dispatch(ui.window(),&emit);
        }
    });
    let mut keys=Keys {board,keyboard,context:String::new(),strip:false};keys.poll(ui);keys
}

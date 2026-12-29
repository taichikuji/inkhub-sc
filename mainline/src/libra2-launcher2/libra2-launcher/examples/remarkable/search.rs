//! Search the installed books, apps and verified launcher settings in memory.
use std::{cell::{Cell,RefCell},rc::Rc};
use libra2_launcher::{MainWindow,search::{self,Page,Item,Kind,Target}};
use slint::ComponentHandle;
use super::{books::Shelf,applications::Applications};

fn index(books: &Shelf, apps: &Applications, cloud: bool) -> search::Index {
    let mut items=books.search_items();items.extend(apps.search_items());
    // THE CLOUD FOLDER IS SEARCHABLE ONLY WHERE IT IS INSTALLED, which
    // is the Kobo's own rule (libra2-launcher/src/search.rs): a result
    // that opens a page for a binary the payload never staged is a dead
    // row. Everything else here is a page this session always has.
    if cloud {
        items.push(Item {kind:Kind::Setting,label:"Cloud folder".into(),sub:"Settings".into(),
            hint:"rclone dropbox drive onedrive nextcloud webdav s3 sync books".into(),
            target:Target::Setting("cloud")});
    }
    for (label,screen,hint) in [
        ("Appearance","appearance","theme dark light home layout"),
        ("Date and time","time","clock timezone hour date"),
        ("Weather","weather-setup","forecast location town temperature celsius fahrenheit"),
        ("Wi-Fi","wifi","wireless network internet"),
        ("About","about","licence software"),
        ("Device information","device","version hardware storage folders address"),
    ] {
        items.push(Item {kind:Kind::Setting,label:label.into(),sub:"Settings".into(),hint:hint.into(),target:Target::Setting(screen)});
    }
    search::Index {items}
}

pub fn attach(ui: &MainWindow, books: Rc<RefCell<Shelf>>, apps: Rc<RefCell<Applications>>,
              book_request: Rc<Cell<i32>>, app_request: Rc<Cell<i32>>, root: &std::path::Path) {
    let page=Rc::new(RefCell::new(Page::new()));
    // Read once, as the row itself is: a payload does not gain a binary
    // while the session runs.
    let cloud=super::cloud::available(root);
    { let p=page.clone();let b=books.clone();let a=apps.clone();let w=ui.as_weak();ui.on_search_open(move || {
        let Some(ui)=w.upgrade() else {return};
        if ui.get_screen()=="search" {return;}
        super::setup::cancel(&ui);
        let mut p=p.borrow_mut();p.index=index(&b.borrow(),&a.borrow(),cloud);p.typed("");search::publish(&ui,&p);
        ui.set_search_query("".into());ui.set_search_from(ui.get_screen());
        ui.set_open_card("".into());ui.set_screen("search".into());
    }); }
    { let p=page.clone();let b=books.clone();let a=apps.clone();let w=ui.as_weak();ui.on_search_edited(move || {
        if let Some(ui)=w.upgrade() {
            let mut p=p.borrow_mut();p.index=index(&b.borrow(),&a.borrow(),cloud);
            p.typed(&ui.get_search_query());search::publish(&ui,&p);
        }
    }); }
    { let p=page.clone();let w=ui.as_weak();ui.on_search_committed(move || {
        if let Some(ui)=w.upgrade() {let mut p=p.borrow_mut();p.typed(&ui.get_search_query());search::publish(&ui,&p);}
    }); }
    { let p=page;let w=ui.as_weak();ui.on_search_picked(move |row| {
        let Some(ui)=w.upgrade() else {return};let Ok(row)=usize::try_from(row) else {return};
        let target=p.borrow().picked(row).cloned();
        let opened=match target {
            Some(Target::Book(path))=>books.borrow().index_of(&path).filter(|_|path.is_file()).map(|i|book_request.set(i)).is_some(),
            Some(Target::App(binary))=>apps.borrow().index_of(&binary).map(|i|app_request.set(i)).is_some(),
            Some(Target::Setting(screen))=>{search::open_setting(&ui,screen);true},
            _=>return,
        };
        if !opened {let mut p=p.borrow_mut();p.fault="This item is no longer available. Search again.".into();search::publish(&ui,&p);}
    }); }
}

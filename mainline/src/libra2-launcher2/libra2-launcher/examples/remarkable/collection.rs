//! Private collection edits are published only after their file is saved.
use super::*;
use libra2_launcher::collections::{Collections,Sort};

pub struct State {
    pub saved: Collections,
    pub error: Option<String>,
    edit: Option<String>,
    target: Option<String>,
    adding: Option<(String,Vec<PathBuf>,usize,Vec<PathBuf>)>,
    remove_after: Option<Instant>,
}
impl State {
    pub fn load(root: &Path) -> Self {
        let result=std::fs::read_to_string(root.join("data/collections.tab"));
        let (saved,error)=match result {
            Ok(text)=>(Collections::parse(&text),None),
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(Collections::default(),None),
            Err(e)=>(Collections::default(),Some(format!("Could not read collections: {e}"))),
        };
        Self {saved,error,edit:None,target:None,adding:None,remove_after:None}
    }
    pub fn reload(&mut self, root: &Path) {
        let current=Self::load(root);self.saved=current.saved;self.error=current.error;
    }
    pub fn groups(&self, catalog: &[library::Book]) -> Vec<library::Group> {
        self.saved.sorted(Sort::Name).iter().map(|c|library::Group {
            name:c.name.clone(),count:library::in_collection(catalog,&c.books).len(),read_at:0,
        }).collect()
    }
    pub fn books(&self, catalog: &[library::Book], name: &str) -> Vec<library::Book> {
        self.saved.get(name).map(|c|library::in_collection(catalog,&c.books)).unwrap_or_default()
    }
    pub fn blocks_paging(&self) -> bool {self.edit.is_some()}
}
impl Shelf {
    fn save_collections(&mut self, ui: &MainWindow, next: Collections) -> bool {
        if let Some(error)=&self.collections.error {ui.set_library_notice(error.clone().into());return false;}
        match next.save(&self.root.join("data")) {
            Ok(())=>{self.collections.saved=next;ui.set_library_notice("".into());true},
            Err(error)=>{eprintln!("Could not save collections: {error}");ui.set_library_notice("Could not save the collection. Please try again.".into());false},
        }
    }
    fn collection_edit(&mut self, ui: &MainWindow, name: &str) {
        if let Some(error)=&self.collections.error {ui.set_library_notice(error.clone().into());return;}
        self.collections.edit=Some(name.into());
        ui.set_rename_title(if name.is_empty() {"Create collection"} else {"Rename collection"}.into());
        ui.set_rename_text(name.into());ui.set_rename_caret(name.len() as i32);
        ui.set_rename_notice("".into());ui.set_rename_open(true);
    }
    fn collection_adding(&mut self, ui: &MainWindow, name: &str) {
        if let Some(c)=self.collections.saved.get(name) {
            self.collections.adding=Some((name.into(),c.books.clone(),0,Vec::new()));self.publish_adding(ui);
        }
    }
    fn publish_adding(&mut self, ui: &MainWindow) {
        let Some((name,want,page,shown))=&mut self.collections.adding else {ui.set_library_add_to("".into());return;};
        let all=library::arrange(&self.catalog,library::Filter::All,library::Sort::Title);
        let pages=library::pages(all.len(),library::ADD_ROWS);*page=(*page).min(pages-1);
        *shown=library::page_of(&all,*page,library::ADD_ROWS).iter().map(|b|b.path.clone()).collect();
        let rows=library::page_of(&all,*page,library::ADD_ROWS).iter().map(|b| {
            let mut row=library::name_row(&b.title,0);row.sub=b.author.clone().into();row.state="".into();
            row.is_book=true;row.ticked=want.contains(&b.path);row
        }).collect::<Vec<_>>();
        let held=self.collections.saved.get(name).map(|c|c.books.as_slice()).unwrap_or(&[]);
        ui.set_library_add_counts(library::adding_line(want.iter().filter(|p|!held.contains(p)).count(),held.iter().filter(|p|!want.contains(p)).count()).into());
        ui.set_library_add_to(name.clone().into());ui.set_library_add_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
        ui.set_library_add_page(*page as i32);ui.set_library_add_pages(pages as i32);
    }
    pub fn collection_page_by(&mut self, ui: &MainWindow, by: i32) -> bool {
        let Some((_,_,page,_))=&mut self.collections.adding else {return false};
        *page=page.saturating_add_signed(by as isize);self.publish_adding(ui);true
    }
    pub fn close_collection_edit(&mut self, ui: &MainWindow) {
        self.collections.edit=None;self.collections.adding=None;self.collections.remove_after=None;
        ui.set_rename_open(false);ui.set_library_add_to("".into());
    }
    pub fn collection_menu(&mut self, ui: &MainWindow, row: usize) {
        let Some(name)=self.visible_groups.get(row).cloned() else {return};
        self.collections.target=Some(name);self.menu="collection".into();
        let (x,y)=library::name_row_dots(row);
        let at=library::menu_at(x,y,3,library::MENU_W);
        ui.set_library_menu("collection".into());ui.set_library_menu_ticks(false);
        ui.set_library_menu_rows(slint::ModelRc::new(slint::VecModel::from(vec![
            library::menu_row("Choose books","",false),library::menu_row("Rename","",false),library::menu_row("Remove collection","",false)])));
        ui.set_library_menu_x(at.x);ui.set_library_menu_y(at.y);ui.set_library_menu_w(at.w);
        ui.set_library_menu_notch(at.notch);ui.set_library_menu_notch_at(at.notch_at);
    }
    pub fn collection_action(&mut self, ui: &MainWindow, action: usize) {
        let Some(name)=self.collections.target.clone() else {return};
        match action {
            0=>self.collection_adding(ui,&name),
            1=>self.collection_edit(ui,&name),
            2=>{
                self.collections.remove_after=Some(Instant::now()+Duration::from_millis(800));
                self.menu="collection-remove".into();ui.set_library_menu("collection-remove".into());
                ui.set_library_menu_rows(slint::ModelRc::new(slint::VecModel::from(vec![
                    library::menu_row("Keep collection","",false),library::menu_row("Remove collection","",false)])));
            },
            _=>(),
        }
    }
    pub fn collection_remove(&mut self, ui: &MainWindow, confirmed: bool) {
        if !confirmed || !self.collections.remove_after.is_some_and(|at|Instant::now()>=at) {return;}
        let Some(name)=self.collections.target.clone() else {return};
        let mut next=self.collections.saved.clone();next.remove(&name);
        if self.save_collections(ui,next) && self.group==name {self.group.clear();self.page=0;}
    }
    pub fn new_collection(&mut self, ui: &MainWindow) {self.collection_edit(ui,"");}
}
pub fn attach(ui: &MainWindow, shelf: &Rc<RefCell<Shelf>>) {
    {let s=shelf.clone();let w=ui.as_weak();ui.on_rename_cancelled(move || if let Some(ui)=w.upgrade() {s.borrow_mut().close_collection_edit(&ui);});}
    {let s=shelf.clone();let w=ui.as_weak();ui.on_rename_committed(move || if let Some(ui)=w.upgrade() {
        let mut s=s.borrow_mut();let Some(old)=s.collections.edit.clone() else {return};
        let name=ui.get_rename_text().trim().to_string();let mut next=s.collections.saved.clone();
        let result=if old.is_empty() {next.create(&name,super::super::preferences::now())} else {next.rename(&old,&name)};
        if let Err(error)=result {ui.set_rename_notice(error.sentence().into());return;}
        if s.save_collections(&ui,next) {
            s.collections.edit=None;ui.set_rename_open(false);s.tab=3;s.group=name.clone();s.page=0;
            s.publish(&ui);if old.is_empty() {s.collection_adding(&ui,&name);}
        } else {ui.set_rename_notice(ui.get_library_notice());}
    });}
    {let s=shelf.clone();let w=ui.as_weak();ui.on_library_add_books(move || if let Some(ui)=w.upgrade() {let mut s=s.borrow_mut();let name=s.group.clone();s.collection_adding(&ui,&name);});}
    {let s=shelf.clone();let w=ui.as_weak();ui.on_library_add_toggled(move |row| if let Some(ui)=w.upgrade() {
        let mut s=s.borrow_mut();
        let Some((_,want,_,shown))=&mut s.collections.adding else {return};
        let Some(path)=usize::try_from(row).ok().and_then(|i|shown.get(i)) else {return};
        if let Some(i)=want.iter().position(|p|p==path) {want.remove(i);} else {want.push(path.clone());}
        s.publish_adding(&ui);
    });}
    {let s=shelf.clone();let w=ui.as_weak();ui.on_library_add_paged(move |page| if let Some(ui)=w.upgrade() {
        let mut s=s.borrow_mut();if let Some((_,_,p,_))=&mut s.collections.adding {*p=page.max(0) as usize;}s.publish_adding(&ui);
    });}
    {let s=shelf.clone();let w=ui.as_weak();ui.on_library_add_cancelled(move || if let Some(ui)=w.upgrade() {s.borrow_mut().close_collection_edit(&ui);});}
    {let s=shelf.clone();let w=ui.as_weak();ui.on_library_add_saved(move || if let Some(ui)=w.upgrade() {
        let mut s=s.borrow_mut();let Some((name,want,_,_))=s.collections.adding.clone() else {return};
        let mut next=s.collections.saved.clone();let held=next.get(&name).map(|c|c.books.clone()).unwrap_or_default();
        for path in held {next.set(&name,&path,false);}
        for path in want {if s.catalog.iter().any(|b|b.path==path) {next.set(&name,&path,true);}}
        if s.save_collections(&ui,next) {s.close_collection_edit(&ui);s.publish(&ui);} else {ui.set_library_add_counts(ui.get_library_notice());}
    });}
}

#[cfg(test)] mod tests {
    use super::*;
    fn scratch() -> PathBuf {
        static NEXT:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
        let p=std::env::temp_dir().join(format!("rm-collections-{}-{}",std::process::id(),NEXT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&p).unwrap();p
    }
    #[test] fn unreadable_collection_storage_blocks_edits() {
        let root=scratch();std::fs::create_dir_all(root.join("data/collections.tab")).unwrap();
        let state=State::load(&root);assert!(state.error.is_some());assert!(state.saved.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test] fn collection_counts_ignore_missing_files_without_losing_saved_membership() {
        let root=scratch();let mut state=State::load(&root);
        state.saved.create("Test",1).unwrap();state.saved.set("Test",Path::new("missing"),true);
        assert_eq!(state.groups(&[])[0].count,0);assert!(state.books(&[],"Test").is_empty());
        assert_eq!(state.saved.get("Test").unwrap().books.len(),1);
        std::fs::remove_dir_all(root).unwrap();
    }
}

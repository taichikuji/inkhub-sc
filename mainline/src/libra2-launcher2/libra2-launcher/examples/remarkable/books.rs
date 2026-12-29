//! Development-library paging and the shared reader's cover/state records.
use std::{cell::{Cell, RefCell}, path::{Path, PathBuf}, rc::Rc};
use libra2_launcher::{MainWindow, recents, library, scan, imgcache, index};
use std::os::unix::fs::MetadataExt;
use slint::ComponentHandle;
use std::time::{Duration, Instant};

#[path = "collection.rs"]
mod collection;

const ACTIONS: &[(&str, library::BookAction)] = &[
    ("Read now", library::BookAction::Read),
    ("View details", library::BookAction::Details),
    ("Mark as unread", library::BookAction::MarkUnread),
    ("Mark as finished", library::BookAction::MarkFinished),
    ("Remove", library::BookAction::Remove),
];

#[derive(Clone)]
struct Target { path: PathBuf, identity: PathBuf, row: usize }
impl Target {
    fn capture(root: &Path, path: PathBuf, row: usize) -> Option<Self> {
        let identity=libra2_launcher::artwork::path(&root.join("cache"),&path)?;
        Some(Self {path,identity,row})
    }
    fn valid(&self, root: &Path) -> bool {
        libra2_launcher::artwork::path(&root.join("cache"),&self.path).as_ref()==Some(&self.identity)
    }
}

pub struct Shelf {
    root: PathBuf,
    books: Vec<recents::Recent>,
    page: usize,
    hero: usize,
    plates: recents::Plates,
    pub revision: u64,
    catalog: Vec<library::Book>,
    metadata: std::collections::HashMap<PathBuf,(PathBuf,index::Record)>,
    visible: Vec<PathBuf>,
    collections: collection::State,
    tab: i32,
    group: String,
    visible_groups: Vec<String>,
    filter: library::Filter,
    sort: library::Sort,
    view: library::View,
    menu: String,
    target: Option<Target>,
    remove_after: Option<Instant>,
}
impl Shelf {
    pub fn total_bytes(&self) -> u64 { self.catalog.iter().fold(0u64,|sum,b|sum.saturating_add(b.size)) }
    pub fn index_of(&self, path: &Path) -> Option<i32> {
        self.books.iter().position(|b|b.path==path).map(|i|i as i32)
    }
    pub fn search_items(&self) -> Vec<libra2_launcher::search::Item> {
        use libra2_launcher::search::{Item,Kind,Target};
        self.catalog.iter().map(|b|Item {kind:Kind::Book,label:b.title.clone(),sub:b.author.clone(),
            hint:format!("{} {}",b.author,b.series),target:Target::Book(b.path.clone())}).collect()
    }
    pub fn title(&self, index: i32) -> Option<&str> {
        usize::try_from(index).ok().and_then(|i|self.books.get(i)).map(|b|b.title.as_str())
    }
    pub fn path(&self, index: i32) -> Option<PathBuf> {
        usize::try_from(index).ok().and_then(|i| self.books.get(i)).map(|b| b.path.clone())
    }
    pub fn refresh(&mut self, ui: &MainWindow) {
        self.collections.reload(&self.root);
        let old = self.books.get(self.hero).map(|b| b.path.clone());
        let history = recents::list(&self.root.join("data"), &self.root.join("cache"), 0);
        let paths=match super::booktree::scan(&self.root.join("books")) {
            Ok(tree)=>tree.books,
            Err(e) if e.kind()==std::io::ErrorKind::NotFound && !self.root.join("books").is_dir()=>Vec::new(),
            Err(e)=>{eprintln!("library scan failed: {e}");return;},
        };
        let mut index=index::Index::default();
        self.metadata.retain(|path,_|paths.contains(path));
        for path in &paths {
            let Some(key)=libra2_launcher::artwork::path(&self.root.join("cache"),path) else { continue };
            if !self.metadata.get(path).is_some_and(|(old,_)|old==&key) {
                let Ok(m)=path.metadata() else { continue };
                let meta=scan::read_meta(path);
                self.metadata.insert(path.clone(),(key,index::Record {
                    path:path.clone(),size:m.len(),mtime:m.mtime(),thumb:index::Thumb::Wanted,
                    format:path.extension().unwrap_or_default().to_string_lossy().to_uppercase(),title:meta.title,author:meta.author,
                    series:meta.series,series_index:meta.series_index,
                }));
            }
            if let Some((_,record))=self.metadata.get(path) { index.put(record.clone()); }
        }
        self.catalog=library::build(&index,&history);
        // A book may be marked finished before it has a Home record.
        for book in &mut self.catalog {
            if recents::finished(&self.root.join("data"),&libra2_ui::store::digest_of(&book.path)) {
                book.state=library::State::Finished;
            }
        }
        self.books = self.catalog.iter().map(|record| {
            let mut recent=history.iter().find(|b|b.path==record.path).cloned().unwrap_or_else(||
                recents::Recent { new:true,stem:libra2_ui::store::digest_of(&record.path),path:record.path.clone(),
                    title:String::new(),author:String::new(),percent:0,finished:false,at:0,thumb:None });
            recent.title=record.title.clone(); recent.author=record.author.clone();
            recent.finished=record.state==library::State::Finished; recent
        }).collect();
        self.books.sort_by(|a,b| a.title.to_lowercase().cmp(&b.title.to_lowercase()).then(a.path.cmp(&b.path)));
        self.hero = old.and_then(|p| self.books.iter().position(|b| b.path == p))
            .unwrap_or_else(|| self.books.iter().enumerate().max_by_key(|(_,b)| b.at).map(|(i,_)|i).unwrap_or(0));
        if self.target.as_ref().is_some_and(|t|!t.valid(&self.root)) {
            self.close_overlays(ui);
            ui.set_library_notice("This book changed or was removed. Select it again.".into());
        }
        self.publish(ui);
    }
    pub fn publish(&mut self, ui: &MainWindow) {
        self.revision=self.revision.wrapping_add(1);
        let names=self.tab!=0 && self.group.is_empty();
        let selected=if self.tab==3 {self.collections.books(&self.catalog,&self.group)} else {group_books(&self.catalog,self.tab,&self.group)};
        let arranged=if self.tab==0 {library::arrange(&self.catalog,self.filter,self.sort)} else {selected};
        let groups=match self.tab {
            1=>library::authors(&self.catalog,library::NameSort::FirstName),
            2=>library::series(&self.catalog),
            3=>self.collections.groups(&self.catalog),
            _=>Vec::new(),
        };
        let pages = library::pages(if names {groups.len()} else {arranged.len()}, self.per_page());
        self.page = self.page.min(pages - 1);
        let page=library::page_of(&arranged,self.page,self.per_page());
        self.visible=if names {Vec::new()} else {page.iter().map(|b|b.path.clone()).collect()};
        self.visible_groups=if names {groups.iter().skip(self.page*self.per_page()).take(self.per_page()).map(|g|g.name.clone()).collect()} else {Vec::new()};
        let rows: Vec<_> = if names {groups.iter().skip(self.page*self.per_page()).take(self.per_page()).map(|g|library::name_row(&g.name,g.count)).collect()} else {page.iter().map(|b| {
            let cover=self.books.iter().find(|r|r.path==b.path).and_then(|r|self.plates.image(r));
            let mut row = library::book_row(b,cover,'·');
            let grid = self.tab == 0 && self.view == library::View::Cover;
            let (w,h) = library::cover_box(row.cover_w,grid);
            if let Some(image) = self.books.iter().find(|r|r.path==b.path)
                .and_then(|r|self.plates.sized_image(r,w,h,!grid)) { row.cover=image;row.has_cover=true; }
            row
        }).collect()};
        ui.set_library_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
        ui.set_library_pages(pages as i32); ui.set_library_page(self.page as i32);
        ui.set_library_add_button(self.tab==3 && !self.group.is_empty() && arranged.is_empty());
        ui.set_library_tab(self.tab);ui.set_library_heading(self.group.clone().into());
        ui.set_library_cover(self.tab==0 && self.view==library::View::Cover);
        ui.set_library_view_covers(self.view==library::View::Cover);
        ui.set_library_filter(if self.tab==0 {self.filter.label()} else {""}.into()); ui.set_library_sort(if self.tab==0 {self.sort.label()} else {""}.into());
        ui.set_library_empty_head(if arranged.is_empty() { "No books" } else { "" }.into());
        ui.set_library_empty_line(if self.books.is_empty() { "Add EPUB books to your library to start reading." }
            else if arranged.is_empty() && self.tab!=0 { "No books remain in this group. Go back to see the other groups." }
            else if arranged.is_empty() { "No books match this filter. Choose All to see your library." } else { "" }.into());
        if names {
            ui.set_library_empty_head(if groups.is_empty() {if self.tab==1 {"No authors"} else if self.tab==2 {"No series"} else {"No collections"}} else {""}.into());
            ui.set_library_empty_line(if groups.is_empty() {if self.tab==3 {"Use the menu to create a collection."} else {"Books without this information remain in Books."}} else {""}.into());
        }
        self.publish_menu(ui);
        recents::publish_books(ui, &self.books, self.books.len(), &self.plates);
        recents::publish_carousel(ui, &self.books, self.hero, &self.plates);
        let store=libra2_ui::prefs::Store::open(Path::new("/mnt/onboard"),Path::new(libra2_ui::prefs::MOUNTS));
        let prefs=store.load();
        let mut clock=libra2_ui::clock::Page::new(); clock.chosen=prefs.zone.clone();
        self.publish_stats(ui,&prefs,clock.offset(super::preferences::now()) as i64);
    }
    pub fn artwork_sources(&self) -> Vec<PathBuf> {
        let mut paths=Vec::new();
        for index in [0,-1,1,-2,2].into_iter().map(|by|recents::step(self.books.len(),self.hero,by)) {
            if let Some(book)=self.books.get(index) {
                if !paths.contains(&book.path) { paths.push(book.path.clone()); }
            }
        }
        for path in self.visible.iter().chain(self.books.iter().take(4).map(|b|&b.path)) {
            if !paths.contains(path) { paths.push(path.clone()); }
            if paths.len()==10 { break; }
        }
        paths
    }
    pub fn publish_stats(&self, ui: &MainWindow, prefs: &libra2_ui::prefs::HomePrefs, offset: i64) {
        let now=super::preferences::now();
        let mut facts=libra2_launcher::stats::Facts::read(&self.root.join("data"),&self.books,now,offset);
        facts.focus_on(&self.root.join("data"),self.hero);
        let card=libra2_launcher::stats::card(prefs.stats_card,&facts,now,offset);
        recents::publish_stats_card(ui,prefs.cards,&card,self.books.get(self.hero).and_then(|b|self.plates.stats_image(b)));
    }
    fn per_page(&self) -> usize { if self.tab!=0 {return if self.group.is_empty() {library::NAME_ROWS} else {library::LIST_ROWS};} if self.view==library::View::Cover { library::GRID_TILES } else { library::LIST_ROWS } }
    pub fn view(&mut self, ui: &MainWindow, value: &str) {
        let view=library::View::parse(value);
        if view!=self.view { self.view=view;self.page=0;self.menu.clear();self.publish(ui); }
    }
    fn row_index(&self, row: i32) -> Option<i32> {
        resolve_row(&self.books,&self.visible,row)
    }
    pub fn close_menu(&mut self, ui: &MainWindow) {
        if !self.menu.is_empty() {self.menu.clear();self.publish_menu(ui);}
    }
    pub fn close_overlays(&mut self, ui: &MainWindow) {
        self.close_collection_edit(ui);self.close_menu(ui);self.target=None;self.remove_after=None;
        ui.set_library_details("".into());ui.set_confirm_name("".into());
    }
    pub fn can_page(&self, ui: &MainWindow) -> bool {
        !self.collections.blocks_paging() && self.menu.is_empty() && ui.get_library_details().is_empty() && self.remove_after.is_none()
    }
    pub fn touch_blocked(&self) -> bool {
        self.remove_after.is_some_and(|at|Instant::now()<at)
    }
    fn details(&mut self, ui: &MainWindow, path: &Path) {
        let Some(book)=self.catalog.iter().find(|b|b.path==path) else {return};
        let cover=self.books.iter().find(|b|b.path==path).and_then(|b|self.plates.sized_image(b,285.0,377.0,true));
        ui.set_library_details(book.title.clone().into());
        ui.set_library_details_author(book.author.clone().into());
        ui.set_library_details_has_cover(cover.is_some());
        ui.set_library_details_cover(cover.unwrap_or_default());
        ui.set_library_details_pane("synopsis".into());
        ui.set_library_details_synopsis(library::synopsis(path).into());
        let rows=library::details_rows(book,&[]);
        ui.set_library_details_labels(slint::ModelRc::new(slint::VecModel::from(rows.iter().map(|(k,_)|k.clone().into()).collect::<Vec<_>>())));
        ui.set_library_details_values(slint::ModelRc::new(slint::VecModel::from(rows.into_iter().map(|(_,v)|v.into()).collect::<Vec<_>>())));
    }
    fn publish_menu(&self, ui: &MainWindow) {
        let chips=library::Chips::of(ui);
        let (rows,ticks,at)=match self.menu.as_str() {
            "filter"=>{
                let counts=library::counts(&self.catalog);
                (library::Filter::ALL.iter().enumerate().map(|(i,f)|library::menu_row(f.label(),&counts[i].to_string(),*f==self.filter)).collect::<Vec<_>>(),
                 true,library::drop_at(library::EDGE,chips.mid(false).0,library::MENU_W_COUNT,false))
            },
            "sort"=>(library::Sort::ALL.iter().map(|s|library::menu_row(s.label(),"",*s==self.sort)).collect(),
                      true,library::drop_at(chips.sort_x,chips.mid(true).0,library::MENU_W,false)),
            "over" if self.tab==3=>(vec![library::menu_row("Create collection","",false)],false,library::drop_at(library::EDGE,library::overflow_mid().0,library::MENU_W,true)),
            "collection"|"collection-remove"=>return,
            "over"=>(vec![library::menu_row(self.view.other_label(),"",false),library::menu_row("Refresh library","",false),library::menu_row("Create collection","",false),library::menu_row("Get books","",false)],
                      false,library::drop_at(library::EDGE,library::overflow_mid().0,library::MENU_W,true)),
            "book"=>{
                let Some(target)=&self.target else {ui.set_library_menu("".into());return};
                let (x,y)=if self.tab==0 && self.view==library::View::Cover {library::tile_dots(target.row)} else {library::list_row_dots(target.row)};
                (ACTIONS.iter().map(|(label,_)|library::menu_row(label,"",false)).collect(),
                 false,library::menu_at(x,y,ACTIONS.len(),library::MENU_W))
            },
            _=>{ ui.set_library_menu("".into());return; }
        };
        ui.set_library_menu(self.menu.clone().into());
        ui.set_library_menu_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
        ui.set_library_menu_ticks(ticks);ui.set_library_menu_x(at.x);ui.set_library_menu_y(at.y);
        ui.set_library_menu_w(at.w);ui.set_library_menu_notch(at.notch);ui.set_library_menu_notch_at(at.notch_at);
    }
    pub fn focus(&mut self, path: &Path) {
        if let Some(i)=self.books.iter().position(|b| b.path==path) { self.hero=i; }
    }
    pub fn page_by(&mut self, ui: &MainWindow, by: i32) {
        if self.collection_page_by(ui,by) {return;}
        self.page = self.page.saturating_add_signed(by as isize); self.publish(ui);
    }
}
pub fn attach(ui: &MainWindow, root: &Path, requested: Rc<Cell<i32>>) -> Rc<RefCell<Shelf>> {
    let shelf = Rc::new(RefCell::new(Shelf { root: root.into(), books: Vec::new(), page: 0, hero: 0, revision: 0,
        catalog:Vec::new(),metadata:Default::default(),visible:Vec::new(),collections:collection::State::load(root),tab:0,group:String::new(),visible_groups:Vec::new(),filter:library::Filter::All,sort:library::Sort::Title,
        view:library::View::List,menu:String::new(),target:None,remove_after:None,
        plates: recents::Plates::in_dir(root.join("cache"), Rc::new(RefCell::new(imgcache::Cache::new()))).with_artwork(root.join("cache/home-art")).with_cover_dither() }));
    ui.set_library_mounted(true); ui.set_library_heading("".into()); ui.set_library_sort("Title".into());
    ui.set_library_tabs(slint::ModelRc::new(slint::VecModel::from(vec!["Books".into(),"Authors".into(),"Series".into(),"Collections".into()])));
    ui.set_library_collection_tools(true);
    collection::attach(ui,&shelf);
    ui.set_home_carousel(true);
    { let w=ui.as_weak(); ui.on_open_books(move || {
        if let Some(ui)=w.upgrade() { ui.set_screen("library".into()); }
    }); }
    { let s=shelf.clone();let w=ui.as_weak(); ui.on_library_tab_picked(move |tab| {
        if !(0..=3).contains(&tab) {return;}
        if let Some(ui)=w.upgrade() {let mut s=s.borrow_mut();s.close_overlays(&ui);s.tab=tab;s.group.clear();s.page=0;s.publish(&ui);}
    }); }
    { let s=shelf.clone(); let r=requested.clone();let w=ui.as_weak(); ui.on_library_row_opened(move |i| {
        let mut s=s.borrow_mut();
        if s.tab!=0 && s.group.is_empty() {
            let Some(group)=usize::try_from(i).ok().and_then(|i|s.visible_groups.get(i)).cloned() else {return};
            if let Some(ui)=w.upgrade() {s.group=group;s.page=0;s.menu.clear();s.publish(&ui);}
        } else if let Some(index)=s.row_index(i) { r.set(index); }
    }); }
    { let s=shelf.clone(); let r=requested.clone(); ui.on_recent_pressed(move |i| {
        // Carousel taps provide their absolute model index.
        if s.borrow().path(i).is_some() { r.set(i); }
    }); }
    { let s=shelf.clone();let w=ui.as_weak();ui.on_library_row_menu(move |row| {
        if let Some(ui)=w.upgrade() {
            let mut s=s.borrow_mut();let Ok(row)=usize::try_from(row) else {return};
            if s.tab==3 && s.group.is_empty() {s.collection_menu(&ui,row);return;}
            let Some(path)=s.visible.get(row).cloned() else {return};
            s.target=Target::capture(&s.root,path,row);
            s.menu="book".into();ui.set_library_notice("".into());s.publish_menu(&ui);
        }
    }); }
    { let s=shelf.clone(); let w=ui.as_weak(); ui.on_library_paged(move |p| {
        if let Some(ui)=w.upgrade() { let mut s=s.borrow_mut(); s.page=p.max(0) as usize; s.publish(&ui); }
    }); }
    { let s=shelf.clone(); let w=ui.as_weak(); ui.on_carousel_stepped(move |by| {
        if let Some(ui)=w.upgrade() { let mut s=s.borrow_mut(); s.hero=recents::step(s.books.len(),s.hero,by); s.publish(&ui); }
    }); }
    { let s=shelf.clone();let w=ui.as_weak();ui.on_library_chip(move |which| {
        if let Some(ui)=w.upgrade() { let mut s=s.borrow_mut();s.menu=if s.menu==which.as_str() {String::new()} else {which.to_string()};s.publish_menu(&ui); }
    }); }
    { let s=shelf.clone();let w=ui.as_weak();ui.on_library_overflow(move || {
        if let Some(ui)=w.upgrade() { let mut s=s.borrow_mut();s.menu=if s.menu=="over" {String::new()} else {"over".into()};s.publish_menu(&ui); }
    }); }
    { let s=shelf.clone();let w=ui.as_weak();ui.on_library_menu_dismissed(move || {
        if let Some(ui)=w.upgrade() {let mut s=s.borrow_mut();s.menu.clear();s.publish_menu(&ui);}
    }); }
    { let s=shelf.clone();let w=ui.as_weak();let request=requested.clone();ui.on_library_menu_chosen(move |i| {
        if let Some(ui)=w.upgrade() {
            let mut s=s.borrow_mut();let Ok(i)=usize::try_from(i) else {return};
            match s.menu.as_str() {
                "filter"=>{if let Some(f)=library::Filter::ALL.get(i) {s.filter=*f;s.page=0;}},
                "sort"=>{if let Some(sort)=library::Sort::ALL.get(i) {s.sort=*sort;s.page=0;}},
                "over" if s.tab==3 && i==0=>{s.new_collection(&ui);},
                "over" if i==2=>{s.new_collection(&ui);},
                "collection"=>{s.collection_action(&ui,i);if s.menu=="collection-remove" {return;}},
                "collection-remove"=>{s.collection_remove(&ui,i==1);},
                "over" if i==0=>{let cover=s.view.other()==library::View::Cover;ui.invoke_library_view_picked(if cover {1} else {0});},
                "over" if i==1=>{s.refresh(&ui);},
                "over" if s.tab!=3 && i==3=>{
                    s.close_overlays(&ui);
                    drop(s);
                    ui.invoke_opds_open();
                    return;
                },
                "book"=>{
                    let Some(target)=s.target.clone().filter(|t|t.valid(&s.root)) else {
                        s.close_overlays(&ui);ui.set_library_notice("This book changed or was removed. Select it again.".into());return;
                    };
                    match ACTIONS.get(i).map(|(_,action)|*action) {
                        Some(library::BookAction::Read)=>{
                            if let Some(index)=s.books.iter().position(|b|b.path==target.path) {request.set(index as i32);}
                        },
                        Some(library::BookAction::Details)=>s.details(&ui,&target.path),
                        Some(library::BookAction::MarkUnread)|Some(library::BookAction::MarkFinished)=>{
                            let stem=libra2_ui::store::digest_of(&target.path);
                            let result=if ACTIONS[i].1==library::BookAction::MarkFinished {
                                recents::mark_finished(&s.root.join("data"),&stem)
                            } else {recents::mark_unread(&s.root.join("data"),&s.root.join("cache"),&stem)};
                            if let Err(error)=result {ui.set_library_notice(error.into());}
                            s.refresh(&ui);
                        },
                        Some(library::BookAction::Remove)=>{
                            s.remove_after=Some(Instant::now()+Duration::from_millis(800));
                            ui.set_confirm_is_dir(false);
                            ui.set_confirm_name(target.path.file_name().unwrap_or_default().to_string_lossy().into_owned().into());
                        },
                        _=>(),
                    }
                },
                _=>(),
            }
            s.menu.clear();s.publish(&ui);
        }
    }); }
    { let s=shelf.clone();let w=ui.as_weak();ui.on_library_details_closed(move || {
        if let Some(ui)=w.upgrade() {s.borrow_mut().close_overlays(&ui);}
    }); }
    { let w=ui.as_weak();ui.on_library_pane_picked(move |pane| {
        if let Some(ui)=w.upgrade() {ui.set_library_details_pane(pane);}
    }); }
    { let s=shelf.clone();let w=ui.as_weak();let request=requested;ui.on_library_details_read(move || {
        if let Some(ui)=w.upgrade() {
            let mut s=s.borrow_mut();
            if let Some(target)=s.target.as_ref().filter(|t|t.valid(&s.root)) {
                if let Some(index)=s.books.iter().position(|b|b.path==target.path) {request.set(index as i32);}
            } else {ui.set_library_notice("This book changed or was removed. Select it again.".into());}
            s.close_overlays(&ui);
        }
    }); }
    { let s=shelf.clone();let w=ui.as_weak();ui.on_manage_cancel_delete(move || {
        if let Some(ui)=w.upgrade() {s.borrow_mut().close_overlays(&ui);}
    }); }
    { let s=shelf.clone();let w=ui.as_weak();ui.on_manage_confirm_delete(move || {
        if let Some(ui)=w.upgrade() {
            let mut s=s.borrow_mut();
            let Some(at)=s.remove_after else {return};
            if Instant::now()<at {return;}
            let Some(target)=s.target.clone().filter(|t|t.valid(&s.root)) else {
                s.close_overlays(&ui);ui.set_library_notice("This book changed or was removed. Select it again.".into());return;
            };
            if let Err(error)=std::fs::remove_file(&target.path) {ui.set_library_notice(format!("Could not remove this book: {error}").into());}
            s.close_overlays(&ui);s.refresh(&ui);
        }
    }); }
    { let s=shelf.clone();let w=ui.as_weak(); ui.on_library_back(move || { if let Some(ui)=w.upgrade() {
        let mut s=s.borrow_mut();
        if !s.group.is_empty() {s.group.clear();s.page=0;s.close_overlays(&ui);s.publish(&ui);} else {ui.set_screen("home".into());}
    } }); }
    shelf.borrow_mut().refresh(ui);
    shelf
}


fn group_books(books: &[library::Book], tab: i32, name: &str) -> Vec<library::Book> {
    if name.is_empty() {return Vec::new();}
    match tab {1=>library::by_author(books,name),2=>library::in_series(books,name),_=>Vec::new()}
}

fn resolve_row(books: &[recents::Recent], visible: &[PathBuf], row: i32) -> Option<i32> {
    let path=visible.get(usize::try_from(row).ok()?)?;
    books.iter().position(|b|&b.path==path).map(|i|i as i32)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn scratch() -> PathBuf {
        static NEXT: std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
        let path=std::env::temp_dir().join(format!("inkhub-book-action-{}-{}",std::process::id(),NEXT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&path).unwrap();path
    }
    fn grouped_book(path: &str, author: &str, series: &str, number: u32) -> library::Book {
        library::Book {path:path.into(),title:path.into(),author:author.into(),series:series.into(),
            series_index:Some(number),size:1,mtime:0,format:"EPUB".into(),state:library::State::Unread,
            thumb:false,read_at:0}
    }
    #[test]
    fn group_selection_keeps_membership_and_series_order() {
        let books=vec![grouped_book("z"," A "," Saga ",2),grouped_book("a","B","Saga",1),grouped_book("b","A","Other",1)];
        assert_eq!(group_books(&books,1,"A").iter().map(|b|b.path.to_str().unwrap()).collect::<Vec<_>>(),vec!["b","z"]);
        assert_eq!(group_books(&books,2,"Saga").iter().map(|b|b.path.to_str().unwrap()).collect::<Vec<_>>(),vec!["a","z"]);
        assert!(group_books(&books,2,"Removed").is_empty());
        assert!(group_books(&books,1,"").is_empty());
    }
    #[test]
    fn group_book_row_resolves_its_absolute_reader_index() {
        let catalog=vec![grouped_book("a","A","One",1),grouped_book("b","B","Two",1)];
        let visible=group_books(&catalog,1,"B").into_iter().map(|b|b.path).collect::<Vec<_>>();
        assert_eq!(resolve_row(&[recent("a"),recent("b")],&visible,0),Some(1));
        assert_eq!(resolve_row(&[recent("a")],&visible,0),None);
    }
    #[test]
    fn reading_sidecars_do_not_invalidate_a_book_action() {
        let root=scratch();let path=root.join("book.epub");std::fs::write(&path,b"book").unwrap();
        let target=Target::capture(&root,path,4).unwrap();
        std::fs::write(root.join("book.notes"),b"an annotation").unwrap();
        assert!(target.valid(&root));assert_eq!(target.row,4);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn replacing_or_removing_a_file_invalidates_its_action() {
        let root=scratch();let path=root.join("book.epub");std::fs::write(&path,b"book").unwrap();
        let target=Target::capture(&root,path.clone(),0).unwrap();
        let replacement=root.join("replacement.epub");std::fs::write(&replacement,b"book").unwrap();
        std::fs::rename(replacement,&path).unwrap();assert!(!target.valid(&root));
        let fresh=Target::capture(&root,path.clone(),0).unwrap();
        std::fs::remove_file(path).unwrap();assert!(!fresh.valid(&root));
        std::fs::remove_dir_all(root).unwrap();
    }
    fn recent(name: &str) -> recents::Recent {
        recents::Recent { path:PathBuf::from(name),stem:String::new(),title:name.into(),author:String::new(),
            new:true,percent:0,finished:false,at:0,thumb:None }
    }
    #[test]
    fn filtered_and_sorted_rows_open_the_visible_book() {
        let books=vec![recent("a"),recent("b"),recent("c")];
        let visible=vec![PathBuf::from("c"),PathBuf::from("a")];
        assert_eq!(resolve_row(&books,&visible,0),Some(2));
        assert_eq!(resolve_row(&books,&visible,1),Some(0));
        assert_eq!(resolve_row(&books,&visible,2),None);
        assert_eq!(resolve_row(&books,&visible,-1),None);
    }
    #[test]
    fn a_cover_page_can_open_its_eighth_book() {
        let books=(0..10).map(|i|recent(&i.to_string())).collect::<Vec<_>>();
        let visible=books[..8].iter().map(|b|b.path.clone()).collect::<Vec<_>>();
        assert_eq!(resolve_row(&books,&visible,7),Some(7));
        assert_eq!(resolve_row(&books,&visible,8),None);
    }
    #[test]
    fn a_removed_book_cannot_resolve_to_another_row() {
        assert_eq!(resolve_row(&[recent("a")],&[PathBuf::from("gone")],0),None);
    }
}

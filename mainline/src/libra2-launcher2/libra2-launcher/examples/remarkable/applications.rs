//! Native apps available in this development installation.
use std::{cell::{Cell, RefCell}, path::Path, rc::Rc};
use libra2_launcher::{MainWindow, apps::{self, Category, Listing, Tab}, appsview, library, MenuRow};
use super::terminal;
use slint::ComponentHandle;
struct Entry { binary: String, listing: Listing }
pub struct Applications { entries: Vec<Entry>, shown: Vec<usize>, tab: Tab, page: usize }
impl Applications {
    pub fn reload(&mut self,ui:&MainWindow,root:&Path) {
        // Re-evaluate built-ins too: installing KOReader replaces its bundled
        // row, and removing that package makes the bundled row available again.
        self.entries.retain(|e|e.binary==terminal::BUILTIN);
        self.entries.extend(built_in(root));
        self.entries.extend(installed(root));self.entries.sort_by(|a,b|a.listing.name.cmp(&b.listing.name));
        // AND THE TERMINAL STAYS FIRST. This sort is by name, and the
        // Terminal is the one row that is always there: a tile that moved
        // when a package was installed is a tile a reader has to look for.
        // Both sorts are stable, so the names keep their order under it.
        self.entries.sort_by_key(|e|e.binary!=terminal::BUILTIN);
        self.publish(ui);
    }
    pub fn search_items(&self) -> Vec<libra2_launcher::search::Item> {
        use libra2_launcher::search::{Item,Kind,Target};
        self.entries.iter().map(|e|Item {kind:Kind::App,label:e.listing.name.clone(),sub:e.listing.blurb.clone(),
            hint:e.listing.blurb.clone(),target:Target::App(e.binary.clone())}).collect()
    }
    fn publish(&mut self, ui: &MainWindow) {
        let list=self.entries.iter().map(|e|e.listing.clone()).collect::<Vec<_>>();
        self.shown=appsview::publish(ui,&list,self.tab,self.page);
        self.page=ui.get_home_page().max(0) as usize;
    }
    pub fn index_of(&self, binary: &str) -> Option<i32> {
        self.entries.iter().position(|e| e.binary == binary).map(|i| i as i32)
    }
    pub fn binary(&self,index: i32) -> Option<String> {
        usize::try_from(index).ok().and_then(|i|self.entries.get(i)).map(|e|e.binary.clone())
    }
    pub fn page_by(&mut self,ui: &MainWindow,by: i32) {
        if !ui.get_apps_menu().is_empty() || !ui.get_apps_details().is_empty() || !ui.get_open_card().is_empty() {return;}
        self.page=self.page.saturating_add_signed(by as isize); self.publish(ui);
    }
}
/// THE FOURTEEN ROWS THIS SESSION SHIPS, before an installed package is
/// folded in beside them.
///
/// A row is drawn only when its binary is staged (`available` below), so
/// this list is a claim about what the payload should carry rather than
/// about what is there: an app the build forgot leaves no trace on the
/// glass at all. LocalSend was exactly that on the reMarkable 2 until
/// tools/remarkable-build.sh built it and the payload manifest carried
/// it, and it is in Tools because sending a file is a thing a reader
/// does rather than a thing they read.
const CATALOG: [(&str, &str, &str, Category); 14] = [
    ("2048","Slide and combine the tiles","libra2-2048",Category::Games),
    ("Blocks","Fit the falling shapes together","libra2-blocks",Category::Games),
    ("Calculator","Work out a calculation","libra2-calculator",Category::Tools),
    ("Chess","Play a game of chess","libra2-chess",Category::Games),
    ("Files","Manage your books and folders","libra2-files",Category::Tools),
    ("Five letters","Find today’s five-letter word","libra2-fiveletters",Category::Games),
    ("LocalSend","Send and receive files over Wi-Fi","libra2-localsend",Category::Tools),
    ("KOReader","PDFs, comics and more formats","libra2-koreader",Category::Reading),
    ("Minesweeper","Find the hidden mines","libra2-minesweeper",Category::Games),
    ("Notes","Write notes and read exported highlights","libra2-notes",Category::Tools),
    ("Pomodoro","Make time to focus and rest","libra2-pomodoro",Category::Tools),
    ("Reading stats","Your reading over time","libra2-stats",Category::Reading),
    ("Solitaire","Play a hand of cards","libra2-solitaire",Category::Games),
    ("Sudoku","Solve a number puzzle","libra2-sudoku",Category::Games),
];

/// THE TERMINAL, which is a PAGE of this session and not a binary at all.
///
/// It is the first row for the Kobo's own reason (`apps::builtin_terminal`):
/// it is the one entry that is always there, and a tile that moves when
/// something else is installed is a tile a reader has to look for. Its
/// listing is the shared crate's, so the name, the blurb, the icon and the
/// System band are the Kobo's and cannot drift from them; only the route in
/// is this session's, and `terminal::BUILTIN` is what the launch site
/// branches on instead of forking a binary.
///
/// It is offered on every board this port knows, because every one of them
/// carries a shell and the profile says which (`inkhub_platform::Shell`).
/// A board the profile does not know is not offered one: an unported device
/// has not had its shell read off it.
fn terminal_row(profile: Option<&libra2_ui::platform::DeviceProfile>) -> Option<Entry> {
    // A board whose shell nobody has read off it is not offered one.
    profile?;
    let t = apps::builtin_terminal();
    Some(Entry { binary: terminal::BUILTIN.into(), listing: Listing {
        name: t.name, blurb: t.blurb, category: t.category, icon: t.icon,
        meta: "Built in".into(),
    }})
}

/// The catalogue rows whose binary, and whose asset where one gates it,
/// are actually in the tree.
fn built_in(root: &Path) -> Vec<Entry> {
    CATALOG.into_iter().filter(|(_,_,binary,_)|available(root,binary))
        .map(|(name,blurb,binary,category)| Entry { binary:binary.into(), listing:Listing {
            name:name.into(),blurb:blurb.into(),category,icon:apps::icon_index(name,None),meta:"Built in".into()
        }}).collect()
}

pub fn attach(ui: &MainWindow, root: &Path, requested: Rc<Cell<i32>>) -> Rc<RefCell<Applications>> {
    let mut entries=terminal_row(libra2_ui::platform::current()).into_iter().collect::<Vec<_>>();
    entries.extend(built_in(root));
    entries.extend(installed(root));
    let apps=Rc::new(RefCell::new(Applications { entries,shown:Vec::new(),tab:Tab::All,page:0 }));
    { let a=apps.clone(); let requested=requested.clone(); ui.on_apps_row_opened(move |i| {
        if let Some(index)=usize::try_from(i).ok().and_then(|i|a.borrow().shown.get(i).copied()) { requested.set(index as i32); }
    }); }
    { let a=apps.clone(); let w=ui.as_weak(); ui.on_apps_paged(move |p| {
        if let Some(ui)=w.upgrade() { let mut a=a.borrow_mut(); a.page=p.max(0) as usize; a.publish(&ui); }
    }); }
    { let a=apps.clone(); let w=ui.as_weak(); ui.on_apps_tab_picked(move |i| {
        if let (Some(ui),Some(tab))=(w.upgrade(),usize::try_from(i).ok().and_then(Tab::of_slot)) {
            let mut a=a.borrow_mut(); a.tab=tab;a.page=0;a.publish(&ui);
        }
    }); }
    menus(ui,apps.clone(),requested.clone());
    apps.borrow_mut().publish(ui);
    apps
}

fn available(root: &Path, binary: &str) -> bool {
    root.join("bin").join(binary).is_file() && match binary {
        "libra2-chess"=>root.join("app-assets/libra2-chess/gnuchess").is_file(),
        "libra2-fiveletters"=>root.join("app-assets/libra2-fiveletters/words.txt").is_file(),
        "libra2-koreader"=>root.join("app-assets/libra2-koreader/koreader/reader.lua").is_file()
            && !installed(root).iter().any(|e|e.binary=="app:koreader"),
        _=>true,
    }
}


fn show_menu(ui: &MainWindow, kind: &str, rows: Vec<MenuRow>, ticks: bool, at: library::Placement) {
    ui.set_apps_menu(kind.into());
    ui.set_apps_menu_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
    ui.set_apps_menu_ticks(ticks);ui.set_apps_menu_x(at.x);ui.set_apps_menu_y(at.y);
    ui.set_apps_menu_w(at.w);ui.set_apps_menu_notch(at.notch);ui.set_apps_menu_notch_at(at.notch_at);
}
fn close_menu(ui: &MainWindow) {ui.set_apps_menu("".into());}
fn menus(ui: &MainWindow, apps: Rc<RefCell<Applications>>, requested: Rc<Cell<i32>>) {
    let selected=Rc::new(Cell::new(None::<usize>));
    {let w=ui.as_weak();ui.on_apps_chip(move || if let Some(ui)=w.upgrade() {
        show_menu(&ui,"sort",vec![library::menu_row(apps::SORT,"",true)],true,
            library::drop_at(library::EDGE,library::EDGE+ui.get_apps_chip_w()/2.,library::MENU_W,false));
    });}
    {let w=ui.as_weak();ui.on_apps_overflow(move || if let Some(ui)=w.upgrade() {
        show_menu(&ui,"over",apps::overflow().iter().map(|s|library::menu_row(s,"",false)).collect(),false,
            library::drop_at(library::EDGE_RIGHT-library::MENU_W_WIDE,library::OVER_X+library::DOTS_HALF,library::MENU_W_WIDE,true));
    });}
    {let w=ui.as_weak();let a=apps.clone();let selected=selected.clone();ui.on_apps_row_menu(move |row| {
        let Some(ui)=w.upgrade() else {return};
        let Some(index)=usize::try_from(row).ok().and_then(|row|a.borrow().shown.get(row).copied()) else {return};
        selected.set(Some(index));let (x,y)=library::list_row_dots(row as usize);
        show_menu(&ui,"row",apps::row_menu(false).iter().map(|s|library::menu_row(s,"",false)).collect(),false,
            library::menu_at(x,y,2,library::MENU_W));
    });}
    {let w=ui.as_weak();ui.on_apps_menu_dismissed(move || if let Some(ui)=w.upgrade() {close_menu(&ui);});}
    {let w=ui.as_weak();let a=apps.clone();let selected=selected.clone();let requested=requested.clone();ui.on_apps_menu_chosen(move |row| {
        let Some(ui)=w.upgrade() else {return};let kind=ui.get_apps_menu();close_menu(&ui);
        match kind.as_str() {
            "over" if row==0=>ui.invoke_addapps_open(),
            "over" if row==1=>show_menu(&ui,"style",libra2_ui::prefs::TileStyle::titles().iter().enumerate()
                .map(|(i,s)|library::menu_row(s,"",i as i32==ui.get_app_tile_current())).collect(),true,
                library::drop_at(library::EDGE_RIGHT-library::MENU_W_COUNT,library::OVER_X+library::DOTS_HALF,library::MENU_W_COUNT,true)),
            "style"=>{if let Some(style)=usize::try_from(row).ok().and_then(|i|libra2_ui::prefs::TileStyle::ALL.get(i)) {ui.invoke_app_tile_picked(style.title().into());}},
            "row"=>{let Some(index)=selected.get() else {return};let a=a.borrow();let Some(entry)=a.entries.get(index) else {return};
                if row==0 {requested.set(index as i32);} else if row==1 {
                    ui.set_apps_details(entry.listing.name.clone().into());ui.set_apps_details_blurb(entry.listing.blurb.clone().into());
                    ui.set_apps_details_synopsis(entry.listing.blurb.clone().into());ui.set_apps_details_icon(entry.listing.icon);
                    ui.set_apps_details_pane("synopsis".into());
                    ui.set_apps_details_labels(slint::ModelRc::new(slint::VecModel::from(vec!["Category".into(),"Installation".into()])));
                    ui.set_apps_details_values(slint::ModelRc::new(slint::VecModel::from(vec![entry.listing.category.band().into(),entry.listing.meta.clone().into()])));
                }
            },
            _=>(),
        }
    });}
    {let w=ui.as_weak();ui.on_apps_details_closed(move || if let Some(ui)=w.upgrade() {ui.set_apps_details("".into());});}
    {let w=ui.as_weak();ui.on_apps_details_pane_picked(move |pane| if let Some(ui)=w.upgrade() {ui.set_apps_details_pane(pane);});}
    {let w=ui.as_weak();ui.on_apps_details_open(move || if let Some(ui)=w.upgrade() {
        if let Some(index)=selected.get() {ui.set_apps_details("".into());requested.set(index as i32);}
    });}
}

fn installed(root:&Path)->Vec<Entry> {
    let Ok(entries)=std::fs::read_dir(root.join("packages/installed")) else {return Vec::new()};
    entries.flatten().take(256).filter_map(|entry| {
        if !entry.file_type().ok()?.is_file() {return None;}
        let bytes=std::fs::read(entry.path()).ok()?;
        let m=inkhub_packages::Manifest::parse(&bytes).ok()?;
        if m.kind!="app" || entry.file_name()!=format!("app-{}.json",m.id).as_str() || !root.join("apps").join(&m.id).join("bin/app").is_file() {return None;}
        let category=match m.category.as_str() {"Games"=>Category::Games,"Reading"=>Category::Reading,_=>Category::Tools};
        Some(Entry {binary:format!("app:{}",m.id),listing:Listing {icon:apps::icon_index(&m.name,None),name:m.name,blurb:m.description,category,meta:format!("{} · Build {}",m.version,m.build)}})
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch() -> PathBuf {
        static NEXT: std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
        let path=std::env::temp_dir().join(format!("inkhub-applications-{}-{}",std::process::id(),
            NEXT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(path.join("bin")).unwrap();path
    }
    fn stage(root: &Path, binary: &str) {
        std::fs::write(root.join("bin").join(binary),b"#!/bin/sh\n").unwrap();
    }
    fn row<'a>(entries: &'a [Entry], name: &str) -> Option<&'a Entry> {
        entries.iter().find(|e|e.listing.name==name)
    }

    #[test]
    fn localsend_is_a_tools_row_as_soon_as_its_binary_is_staged() {
        let root=scratch();
        assert!(row(&built_in(&root),"LocalSend").is_none(),
            "nothing is drawn for an app whose binary was never staged");
        stage(&root,"libra2-localsend");
        let entries=built_in(&root);
        let localsend=row(&entries,"LocalSend").expect("LocalSend is in My Apps once bin/libra2-localsend is there");
        assert_eq!(localsend.binary,"libra2-localsend");
        assert_eq!(localsend.listing.category,Category::Tools);
        assert_eq!(localsend.listing.meta,"Built in");
    }

    #[test]
    fn the_remarkable_2_profile_offers_the_terminal_tile() {
        use libra2_ui::platform::{KOBO_LIBRA2, REMARKABLE1, REMARKABLE2};
        // The board this round is about, and the two beside it: every board
        // this port knows carries a shell, the profile says which, and all
        // three are offered the tile.
        for profile in [&REMARKABLE2, &REMARKABLE1, &KOBO_LIBRA2] {
            let row = terminal_row(Some(profile))
                .unwrap_or_else(|| panic!("{} is offered no Terminal", profile.name));
            assert_eq!(row.listing.name, "Terminal");
            assert_eq!(row.binary, terminal::BUILTIN);
            // The listing is the shared crate's, so a rename in one place
            // cannot leave this board calling it something else.
            let shared = apps::builtin_terminal();
            assert_eq!(row.listing.blurb, shared.blurb);
            assert_eq!(row.listing.icon, shared.icon);
            assert_eq!(row.listing.category, shared.category);
            assert_eq!(row.listing.category, Category::System);
            // And its row is a page, not a file: nothing gates it on a
            // binary and nothing can launch it as one.
            assert!(!row.binary.starts_with("app:"));
            assert!(!available(Path::new("/nonexistent"), &row.binary));
        }
        // A board nobody has read is offered nothing.
        assert!(terminal_row(None).is_none());
    }

    #[test]
    fn the_terminal_is_the_first_row_and_stays_first_after_an_install() {
        // apps::builtin_terminal's own rule, kept here: it is the one entry
        // that is always there, so a tile that moved when a package was
        // installed would be a tile a reader has to look for.
        let root = scratch();
        stage(&root, "libra2-2048");
        let mut entries = terminal_row(Some(&libra2_ui::platform::REMARKABLE2))
            .into_iter().collect::<Vec<_>>();
        entries.extend(built_in(&root));
        assert_eq!(entries[0].listing.name, "Terminal");
        // What `reload` does after a package lands: sort by name, then hoist.
        entries.sort_by(|a, b| a.listing.name.cmp(&b.listing.name));
        entries.sort_by_key(|e| e.binary != terminal::BUILTIN);
        assert_eq!(entries[0].listing.name, "Terminal");
        assert_eq!(entries[1].listing.name, "2048", "and the rest keep their order");
    }

    #[test]
    fn the_catalogue_carries_fourteen_rows_and_every_binary_is_distinct() {
        assert_eq!(CATALOG.len(),14);
        let mut binaries: Vec<&str>=CATALOG.iter().map(|(_,_,binary,_)|*binary).collect();
        binaries.sort_unstable();
        let count=binaries.len();
        binaries.dedup();
        assert_eq!(binaries.len(),count,"two rows cannot name one binary");
    }

    #[test]
    fn a_binary_without_the_asset_that_gates_it_draws_no_row() {
        // Chess and Five letters are the two the session gates twice: a
        // binary with no asset reads as a build failure on the glass, so
        // it is better that the row is not there at all.
        let root=scratch();
        stage(&root,"libra2-chess");
        stage(&root,"libra2-fiveletters");
        stage(&root,"libra2-koreader");
        assert!(row(&built_in(&root),"Chess").is_none());
        assert!(row(&built_in(&root),"Five letters").is_none());
        assert!(row(&built_in(&root),"KOReader").is_none());
        std::fs::create_dir_all(root.join("app-assets/libra2-chess")).unwrap();
        std::fs::write(root.join("app-assets/libra2-chess/gnuchess"),b"engine").unwrap();
        std::fs::create_dir_all(root.join("app-assets/libra2-fiveletters")).unwrap();
        std::fs::write(root.join("app-assets/libra2-fiveletters/words.txt"),b"about\n").unwrap();
        std::fs::create_dir_all(root.join("app-assets/libra2-koreader/koreader")).unwrap();
        std::fs::write(root.join("app-assets/libra2-koreader/koreader/reader.lua"),b"reader").unwrap();
        let entries=built_in(&root);
        assert!(row(&entries,"Chess").is_some());
        assert!(row(&entries,"Five letters").is_some());
        assert!(row(&entries,"KOReader").is_some());
        // An interrupted/invalid package must not hide the working built-in.
        std::fs::create_dir_all(root.join("apps/koreader/bin")).unwrap();
        std::fs::write(root.join("apps/koreader/bin/app"),b"incomplete").unwrap();
        assert!(row(&built_in(&root),"KOReader").is_some());
        // And LocalSend is gated on its binary alone: it carries no asset.
        stage(&root,"libra2-localsend");
        assert!(row(&built_in(&root),"LocalSend").is_some());
    }
}

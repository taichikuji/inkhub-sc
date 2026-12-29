//! Private catalogue browsing and cancellable downloads, using the shared OPDS UI.
use std::{cell::RefCell, path::{Path,PathBuf}, process::Command, rc::Rc,
    sync::{Arc,Mutex,atomic::{AtomicBool,Ordering},mpsc::{self,Receiver}}, time::Duration};
use libra2_launcher::{opds,MainWindow};
use slint::{ComponentHandle,Model};
use super::preferences::Preferences;

type Reply=(bool,String,String);
enum Work { Validate {url:String,row:Option<usize>}, Feed(opds::Job), Book {title:String, stage:super::downloads::Stage, dest:PathBuf} }
struct Pending {work:Work, reply:Receiver<Reply>, cancel:Arc<AtomicBool>, progress:Arc<Mutex<Option<opds::Progress>>>}
impl Drop for Pending {fn drop(&mut self) {self.cancel.store(true,Ordering::Relaxed);}}
pub struct Catalogues {root:PathBuf, page:opds::Page, pending:Option<Pending>, landed:bool}
impl Catalogues {
    pub fn working(&self)->bool {self.pending.is_some()}
    pub fn cancel(&self) {if let Some(p)=&self.pending {p.cancel.store(true,Ordering::Relaxed);}}
    fn publish(&self,ui:&MainWindow) {
        opds::publish(ui,&self.page);
        for (i,row) in self.page.rows().iter().enumerate() {
            if matches!(row.kind,opds::RowKind::Format) && !self.page.epub3_only {
                let rows=ui.get_opds_rows();
                if let Some(mut row)=rows.row_data(i) {row.state="EPUB 2 or 3".into();rows.set_row_data(i,row);}
            }
        }
        if self.page.download.is_some() {ui.set_opds_note(format!("{} Leave this page to cancel.",self.page.band()).into());}
    }
    fn start(&mut self,work:Work,url:&str,dest:&Path,size:Option<u64>) {
        if self.working() {self.page.notice="Please wait for the current request to finish.".into();return;}
        let download=matches!(work,Work::Book{..});
        let mut command=Command::new(self.root.join("bin/remarkable-opds"));
        command.arg(if download {"download"} else {"fetch"}).arg(url).arg(dest);
        if download {command.arg(size.map(|n|n.to_string()).unwrap_or_else(||"-".into()));}
        let cancel=Arc::new(AtomicBool::new(false));let stop=cancel.clone();
        let progress=Arc::new(Mutex::new(None));let report=progress.clone();
        let (tx,reply)=mpsc::channel();
        std::thread::spawn(move || {
            let mut seen=0;
            let result=super::sharing::run_observed(command,Duration::from_secs(if download {3600} else {35}),|out| {
                if out.len()!=seen {
                    seen=out.len();
                    if let Some(p)=String::from_utf8_lossy(out).lines().rev().find_map(opds::parse_progress) {
                        *report.lock().unwrap()=Some(p);
                    }
                }
                !stop.load(Ordering::Relaxed)
            }).unwrap_or_else(|e|(false,String::new(),e.to_string()));
            let _=tx.send(result);
        });
        self.pending=Some(Pending {work,reply,cancel,progress});
    }
    fn fetch(&mut self,job:opds::Job) {
        if self.working() {return;}
        let url=job.url().to_owned();
        if let Err(e)=opds::check_url(&url) {self.page.notice=e;return;}
        self.page.notice=job.line();self.page.running=Some(job.clone());
        let dest=self.root.join("cache/opds/feed.xml");
        self.start(Work::Feed(job),&url,&dest,None);
    }
    fn download(&mut self,title:&str,author:&str,url:&str,size:Option<u64>) {
        if self.working() {return;}
        let books=self.root.join("books");
        let dir=opds::dir_for(&books,&self.page.open);
        let dest=dir.join(opds::book_name(title,author,"epub"));
        if dest.exists() {self.page.notice="This book is already in My Library.".into();return;}
        let stage=match super::downloads::Stage::create(&books) {
            Ok(stage)=>stage,Err(e)=>{self.page.notice=format!("Could not prepare the download: {e}");return;}
        };
        let file=stage.path.join("book.epub");
        self.page.download=Some(opds::Download {title:title.into(),dest:dest.clone(),progress:opds::Progress {so_far:0,total:size}});
        self.page.notice.clear();
        self.start(Work::Book {title:title.into(),stage,dest},url,&file,size);
    }
    fn accepted(&mut self,job:opds::Job,text:&str) -> Result<(),String> {
        match job {
            opds::Job::Describe(_,terms)=> {
                let template=opds::opensearch_template(text)?;
                let url=opds::expand(&template,&terms)?;self.page.template=Some(template);
                self.fetch(opds::Job::Search(url,terms));
            },
            opds::Job::Enter(url)=> {let feed=opds::parse(text,&url)?;self.page.enter(&url,feed);},
            opds::Job::Search(url,terms)=> {let feed=opds::parse(text,&url)?;self.page.enter(&url,feed);self.page.searched=terms;},
            opds::Job::More(url,join)=> {let feed=opds::parse(text,&url)?;merge_requested_page(&mut self.page,feed,join);},
        }
        Ok(())
    }
    pub fn poll(&mut self,ui:&MainWindow) -> bool {
        if ui.get_screen()!="get-books" {self.cancel();ui.set_opds_ask_open(false);self.page.asking=None;}
        let mut changed=false;
        if let Some(p)=&self.pending {
            if let Some(progress)=p.progress.lock().unwrap().take() {
                if let Some(d)=&mut self.page.download {d.progress=progress;changed=true;}
            }
        }
        let reply=self.pending.as_ref().and_then(|p|match p.reply.try_recv() {
            Ok(r)=>Some(r),Err(mpsc::TryRecvError::Empty)=>None,
            Err(mpsc::TryRecvError::Disconnected)=>Some((false,String::new(),"The catalogue helper stopped.".into())),
        });
        if let Some((ok,_,err))=reply {
            let pending=self.pending.take().unwrap();
            self.page.running=None;self.page.download=None;self.page.notice.clear();
            let cancelled=pending.cancel.load(Ordering::Relaxed);
            match &pending.work {
                Work::Validate {url,row}=> {
                    // A cancelled or edited request cannot save a stale address.
                    if validation_current(cancelled,self.page.asking,*row,&ui.get_opds_ask_text(),url) {
                        let result=if !ok {Err(opds::reason(&err))} else {
                            std::fs::read_to_string(self.root.join("cache/opds/feed.xml"))
                                .map_err(|e|e.to_string()).and_then(|text|opds::validated_shelf(&self.page.shelf,*row,url,&text))
                        };
                        match result {
                            Ok(shelf)=>if self.save(shelf) {self.page.asking=None;ui.set_opds_ask_open(false);} else {ui.set_opds_ask_notice(self.page.notice.clone().into());},
                            Err(error)=>ui.set_opds_ask_notice(error.into()),
                        }
                    } else if !cancelled && self.page.asking==Some(opds::Asking::Address(*row)) {
                        ui.set_opds_ask_notice("The address changed. Press the button to check it again.".into());
                    }
                },
                Work::Feed(job)=> {
                    if cancelled {self.page.notice="Request cancelled.".into();}
                    else if !ok {self.page.notice=opds::reason(&err);}
                    else {
                        let result=std::fs::read_to_string(self.root.join("cache/opds/feed.xml"))
                            .map_err(|e|e.to_string()).and_then(|text|self.accepted(job.clone(),&text));
                        if let Err(e)=result {self.page.notice=e;}
                    }
                },
                Work::Book {title,stage,dest}=> {
                    if !ok || cancelled {self.page.notice=if cancelled {"Download cancelled.".into()} else {opds::reason(&err)};}
                    else {
                        let file=stage.path.join("book.epub");
                        let result=libra2_launcher::epub::version(&file).map_err(|e|e.to_string()).and_then(|version| {
                            if self.page.epub3_only && version.starts_with('2') {return Err(opds::epub2_landed(title));}
                            publish_book(&self.root.join("books"),&file,dest).map_err(|e|format!("Could not save the book: {e}"))?;
                            Ok(version)
                        });
                        match result {
                            Ok(_)=>{self.page.notice=format!("{title} is in My Library.");self.landed=true;},
                            Err(e)=>self.page.notice=e,
                        }
                    }
                    if let Err(e)=std::fs::remove_dir_all(&stage.path) {eprintln!("catalogue cleanup: {e}");}
                },
            }
            changed=true;
        }
        if changed {self.publish(ui);}
        std::mem::take(&mut self.landed)
    }
    pub fn page_by(&mut self,ui:&MainWindow,by:i32) {self.paged(ui,(self.page.paging().0 as i32+by).max(0) as usize);}
    fn paged(&mut self,ui:&MainWindow,to:usize) {
        if self.working() {return;}
        match self.page.paged(to) {
            opds::Paged::Local(p)=>self.page.page=p,
            opds::Paged::Next=>if let Some(url)=self.page.feed.next.clone() {self.fetch(opds::Job::More(url,opds::Join::After));},
            opds::Paged::Previous=>if let Some(url)=self.page.feed.previous.clone() {self.fetch(opds::Job::More(url,opds::Join::Before));},
            opds::Paged::Nothing=>(),
        }
        self.publish(ui);
    }
    fn ask(&mut self,ui:&MainWindow,asking:opds::Asking,text:&str) {
        if self.working() {return;}
        self.page.asking=Some(asking);
        ui.set_opds_ask_title(if matches!(asking,opds::Asking::Address(Some(_))) {"Edit catalogue address"} else {asking.title()}.into());
        ui.set_opds_ask_text(text.into());ui.set_opds_ask_notice("".into());ui.set_opds_ask_open(true);
    }
    fn save(&mut self,shelf:Vec<opds::Catalogue>)->bool {
        match opds::save(&shelf,&self.root.join("data")) {
            Ok(())=>{self.page.shelf=shelf;true},
            Err(e)=>{self.page.notice=format!("Could not save catalogues: {e}");false},
        }
    }
}

fn validation_current(cancelled:bool, asking:Option<opds::Asking>, row:Option<usize>, typed:&str, checked:&str)->bool {
    !cancelled && asking==Some(opds::Asking::Address(row)) && typed.trim()==checked
}

fn merge_requested_page(page:&mut opds::Page,feed:opds::Feed,join:opds::Join) {
    match join {
        opds::Join::After=>{
            let first_new=page.feed.entries.len();
            page.append(feed);
            if page.feed.entries.len()>first_new {page.page=first_new/opds::ROWS;}
        },
        opds::Join::Before=>{page.prepend(feed);page.page=page.page.saturating_sub(1);},
    }
}

// Publish without replacing an existing book, including one added while the
// download was in progress. Staging stays on the Books filesystem.
fn publish_book(books:&Path,source:&Path,dest:&Path)->std::io::Result<()> {
    let root=books.canonicalize()?;
    let parent=dest.parent().ok_or_else(||std::io::Error::other("Missing destination folder"))?;
    let mut ancestor=parent;
    while !ancestor.exists() {ancestor=ancestor.parent().ok_or_else(||std::io::Error::other("Missing Books folder"))?;}
    if !ancestor.canonicalize()?.starts_with(&root) {return Err(std::io::Error::other("Destination leaves Books"));}
    std::fs::create_dir_all(parent)?;
    if !parent.canonicalize()?.starts_with(&root) {return Err(std::io::Error::other("Destination leaves Books"));}
    std::fs::File::open(source)?.sync_all()?;
    std::fs::hard_link(source,dest)?;
    std::fs::File::open(parent)?.sync_all()
}

pub fn attach(ui:&MainWindow,root:&Path,preferences:Rc<Preferences>)->Rc<RefCell<Catalogues>> {
    if let Err(e)=super::downloads::reclaim(&root.join("books")) {eprintln!("catalogue interrupted-download cleanup: {e}");}
    let mut page=opds::Page::new(opds::load(&root.join("data")));page.epub3_only=preferences.home.borrow().epub3_only;
    let state=Rc::new(RefCell::new(Catalogues {root:root.into(),page,pending:None,landed:false}));
    macro_rules! callback {($name:ident,|$s:ident,$u:ident $(,$arg:ident)?|$body:block)=>{{
        let s=state.clone();let w=ui.as_weak();ui.$name(move |$($arg)?| {
            let Some($u)=w.upgrade() else {return};let mut $s=s.borrow_mut();$body
        });
    }};}
    callback!(on_opds_open,|s,u| {if s.working(){return;}s.page.opened();u.set_opds_from(if u.get_screen()=="transfer" {"transfer"} else {"library"}.into());u.set_open_card("".into());u.set_screen("get-books".into());s.publish(&u);});
    callback!(on_opds_back,|s,u| {s.cancel();s.page.asking=None;u.set_opds_ask_open(false);
        if s.page.stage==opds::Stage::Shelf {u.set_screen(u.get_opds_from());}
        else if !s.page.back() {s.page.to_shelf();}s.publish(&u);
    });
    callback!(on_opds_paged,|s,u,to| {s.paged(&u,to.max(0) as usize);});
    callback!(on_opds_row_opened,|s,u,i| {
        if s.page.menu.take().is_some(){s.publish(&u);return;}if s.working(){return;}
        let i=i.max(0) as usize;let Some(row)=s.page.rows().get(i).cloned() else {return};
        match row.kind {
            opds::RowKind::Add=>s.ask(&u,opds::Asking::Address(None),""),
            opds::RowKind::Format=>{s.page.epub3_only=!s.page.epub3_only;preferences.home.borrow_mut().epub3_only=s.page.epub3_only;preferences.save(&u);},
            opds::RowKind::Catalogue=>if let Some(c)=s.page.catalogue(i).cloned(){s.page.open=c.name;s.fetch(opds::Job::Enter(c.url));},
            opds::RowKind::Deeper=>if let Some(url)=s.page.entry(i).and_then(|e|e.navigation()).map(|l|l.href.clone()){s.fetch(opds::Job::Enter(url));},
            opds::RowKind::Book=>if let Some(e)=s.page.entry(i).cloned(){
                let file=e.files().into_iter().find(|f|opds::ext_for(&f.kind)==Some("epub")).cloned();
                if let Some(file)=file {
                    if s.page.epub3_only && opds::marked_epub2(&file){s.page.notice=opds::epub2_refusal(&e.title);}
                    else {s.download(&e.title,&e.author,&file.href,file.length);}
                }else{s.page.notice="This entry does not offer an EPUB this reader can open.".into();}
            },
        }s.publish(&u);
    });
    callback!(on_opds_row_menu,|s,u,i| {let i=i.max(0) as usize;if s.page.catalogue(i).is_some() && !s.working(){s.page.menu=if s.page.menu==Some(i){None}else{Some(i)};}s.publish(&u);});
    callback!(on_opds_menu_dismissed,|s,u| {s.page.menu=None;s.publish(&u);});
    callback!(on_opds_menu_chosen,|s,u,i| {
        let Some(row)=s.page.menu.take() else{return};let Some(c)=s.page.catalogue(row).cloned() else{return};
        match opds::RowAction::of_row(i.max(0) as usize){
            Some(opds::RowAction::Edit)=>s.ask(&u,opds::Asking::Address(Some(row)),&c.url),
            Some(opds::RowAction::Remove)=>{let mut shelf=s.page.shelf.clone();shelf.remove(row);if s.save(shelf){s.page.notice=format!("{} removed.",c.name);}},_=>(),
        }s.publish(&u);
    });
    callback!(on_opds_searched,|s,u| {let seed=s.page.searched.clone();s.ask(&u,opds::Asking::Search,&seed);});
    callback!(on_opds_ask_cancelled,|s,u| {s.cancel();s.page.asking=None;u.set_opds_ask_open(false);s.publish(&u);});
    callback!(on_opds_ask_committed,|s,u| {
        let typed=u.get_opds_ask_text().trim().to_owned();let Some(asking)=s.page.asking else{return};
        if s.working(){u.set_opds_ask_notice("Please wait for the current check, or Cancel.".into());return;}
        match asking {
            opds::Asking::Address(row)=>{
                if opds::check_url(&typed).is_err(){u.set_opds_ask_notice("Enter a complete http:// or https:// address.".into());return;}
                let dest=s.root.join("cache/opds/feed.xml");
                u.set_opds_ask_notice("Checking the catalogue address…".into());
                s.start(Work::Validate {url:typed.clone(),row},&typed,&dest,None);
                return;
            },
            opds::Asking::Search=>{
                if typed.is_empty(){u.set_opds_ask_notice("Type something to search for.".into());return;}
                let template=s.page.template.clone().or_else(||match &s.page.search{Some(opds::Search::Template(t))=>Some(t.clone()),_=>None});
                if let Some(template)=template{match opds::expand(&template,&typed){Ok(url)=>s.fetch(opds::Job::Search(url,typed)),Err(e)=>{u.set_opds_ask_notice(e.into());return;}}}
                else if let Some(opds::Search::Describe(url))=s.page.search.clone(){s.fetch(opds::Job::Describe(url,typed));}
                else{s.page.notice="This catalogue does not offer search.".into();}
            },
        }s.page.asking=None;u.set_opds_ask_open(false);s.publish(&u);
    });
    state
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn cancelled_closed_or_edited_checks_cannot_save() {
        let a=Some(opds::Asking::Address(None));
        assert!(validation_current(false,a,None," http://server/opds ","http://server/opds"));
        assert!(!validation_current(true,a,None,"http://server/opds","http://server/opds"));
        assert!(!validation_current(false,None,None,"http://server/opds","http://server/opds"));
        assert!(!validation_current(false,a,None,"http://other/opds","http://server/opds"));
        assert!(!validation_current(false,a,Some(0),"http://server/opds","http://server/opds"));
    }
    #[test] fn fetched_pages_show_new_rows_without_skipping_partial_pages(){
        let feed=|n|opds::Feed {entries:vec![opds::Entry::default();n],..Default::default()};
        let mut page=opds::Page::default();page.enter("http://test",feed(16));page.page=1;
        merge_requested_page(&mut page,feed(8),opds::Join::After);assert_eq!(page.page,2);
        page.enter("http://test",feed(10));page.page=1;
        merge_requested_page(&mut page,feed(8),opds::Join::After);assert_eq!(page.page,1);
        page.enter("http://test",feed(8));page.page=0;
        merge_requested_page(&mut page,feed(16),opds::Join::Before);assert_eq!(page.page,1);
    }
    #[test] fn publication_preserves_existing_books_and_rejects_escaped_folders(){
        let dir=std::env::temp_dir().join(format!("rm-opds-publish-{}",std::process::id()));
        std::fs::create_dir_all(dir.join("books")).unwrap();std::fs::create_dir_all(dir.join("outside")).unwrap();
        let source=dir.join("new.epub");std::fs::write(&source,b"new").unwrap();
        let dest=dir.join("books/cat/test.epub");publish_book(&dir.join("books"),&source,&dest).unwrap();
        let other=dir.join("other.epub");std::fs::write(&other,b"replacement").unwrap();
        assert!(publish_book(&dir.join("books"),&other,&dest).is_err());assert_eq!(std::fs::read(&dest).unwrap(),b"new");
        std::os::unix::fs::symlink(dir.join("outside"),dir.join("books/link")).unwrap();
        assert!(publish_book(&dir.join("books"),&other,&dir.join("books/link/no.epub")).is_err());
        assert!(!dir.join("outside/no.epub").exists());std::fs::remove_dir_all(dir).unwrap();
    }
}

//! Recoverable book moves. Records are staged before the book is renamed.
//! A journal lets startup finish a move interrupted after the filesystem rename.
use std::{fs, io, path::{Path, PathBuf}};
use std::os::unix::{ffi::{OsStrExt, OsStringExt}, fs::MetadataExt};
use std::io::Write;
const PENDING: &str = ".files-relocation";
const PREPARING: &str = ".files-relocation-preparing";
const SUFFIXES: &[&str] = &["pos", "type", "notes", "read", "home"];
fn bad(message: &str) -> io::Error { io::Error::other(message) }
fn sync(path: &Path) -> io::Result<()> { fs::File::open(path)?.sync_all() }
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(bytes)?; f.sync_all()
}
fn identity(path: &Path) -> io::Result<(u64,u64)> {
    let m=fs::symlink_metadata(path)?;
    if m.file_type().is_symlink() { return Err(bad("Symbolic links cannot be moved with reading records")); }
    Ok((m.dev(),m.ino()))
}
fn same(path: &Path, id: (u64,u64)) -> bool { identity(path).is_ok_and(|v|v==id) }
fn files(path: &Path, output: &mut Vec<PathBuf>, depth: usize, visited: &mut usize) -> io::Result<()> {
    *visited+=1;
    if depth>64 || *visited>10000 { return Err(bad("That folder is too large to move safely")); }
    identity(path)?;
    if fs::symlink_metadata(path)?.is_dir() {
        for entry in fs::read_dir(path)? { files(&entry?.path(),output,depth+1,visited)?; }
    } else { output.push(path.to_owned()); }
    Ok(())
}
fn encode(paths: &[PathBuf]) -> Vec<u8> {
    let mut bytes=Vec::new();
    for path in paths { bytes.extend_from_slice(path.as_os_str().as_bytes()); bytes.push(0); }
    bytes
}
fn decode(bytes: &[u8]) -> io::Result<Vec<PathBuf>> {
    if bytes.last()!=Some(&0) {return Err(bad("Incomplete book-move journal"))}
    Ok(bytes[..bytes.len()-1].split(|b|*b==0)
        .map(|b|PathBuf::from(std::ffi::OsString::from_vec(b.to_vec()))).collect())
}
/// Only path lines are changed; collection names and comments remain intact.
fn collection_paths(bytes: &[u8], from: &Path, to: &Path, directory: bool) -> io::Result<Vec<u8>> {
    let text=std::str::from_utf8(bytes).map_err(|_|bad("Collections cannot be read"))?;
    let mut out=String::new();
    for line in text.split_inclusive('\n') {
        let body=line.trim_end_matches(['\r','\n']);
        let old=Path::new(body);
        let new=if old==from {Some(to.to_owned())}
            else if directory && old.is_absolute() {old.strip_prefix(from).ok().map(|p|to.join(p))}
            else {None};
        if let Some(new)=new {
            let name=new.to_str().filter(|p|!p.contains(['\n','\r'])).ok_or_else(||bad("That name cannot be stored in collections"))?;
            out.push_str(name);out.push_str(&line[body.len()..]);
        } else {out.push_str(line);}
    }
    Ok(out.into_bytes())
}
fn stage_collections(data: &Path, stage: &Path, from: &Path, to: &Path) -> io::Result<()> {
    let path=data.join("collections.tab");
    match fs::symlink_metadata(&path) {
        Ok(m) if m.is_file() && !m.file_type().is_symlink()=>(),
        Ok(_)=>return Err(bad("Collections is not a regular file")),
        Err(e) if e.kind()==io::ErrorKind::NotFound=>return Ok(()),
        Err(e)=>return Err(e),
    }
    let old=fs::read(path)?;let new=collection_paths(&old,from,to,from.is_dir())?;
    if old!=new {write(&stage.join("collections.old"),&old)?;write(&stage.join("collections.new"),&new)?;}
    Ok(())
}
fn publish_collections(data: &Path, journal: &Path) -> io::Result<()> {
    let payload=journal.join("collections.new");
    if !payload.exists() {return Ok(());}
    let path=data.join("collections.tab");let metadata=fs::symlink_metadata(&path)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {return Err(bad("Collections changed during the move"));}
    let current=fs::read(&path)?;let new=fs::read(&payload)?;
    if current==new {return Ok(());}
    if current!=fs::read(journal.join("collections.old"))? {return Err(bad("Collections changed during the move. Both versions are kept for recovery"));}
    // Keep the payload in the journal across an interruption after publication.
    let ready=journal.join("collections.publish");
    match fs::hard_link(&payload,&ready) {
        Ok(())=>(),
        Err(e) if e.kind()==io::ErrorKind::AlreadyExists && fs::read(&ready)?==new=>(),
        Err(e)=>return Err(e),
    }
    fs::rename(ready,path)?;sync(data)
}
/// Publish a complete journal before allowing any book mutation.
fn prepare(data: &Path, from: &Path, to: &Path) -> io::Result<()> {
    recover(data)?;
    if from==to {return Ok(())}
    if fs::symlink_metadata(to).is_ok() {return Err(bad("Something with that name is already there"))}
    let id=identity(from)?;
    let stage=data.join(PREPARING);
    if stage.exists() {fs::remove_dir_all(&stage)?;}
    fs::create_dir(&stage)?;
    let result=(|| {
        // EPUB companions can contain another reader's annotations. Move the
        // whole directory intact, never parse or replace its contents.
        if from.is_file() && from.extension().is_some_and(|e|e.eq_ignore_ascii_case("epub")) {
            let source=from.with_extension("sdr");let target=to.with_extension("sdr");
            if source!=target && source.exists() {
                if target.exists() {return Err(bad("Reading metadata already exists for that name"))}
                let companion_id=identity(&source)?;
                write(&stage.join("companion"),&encode(&[source,target]))?;
                write(&stage.join("companion-identity"),format!("{} {}",companion_id.0,companion_id.1).as_bytes())?;
            }
        }
        stage_collections(data,&stage,from,to)?;
        let mut books=Vec::new(); files(from,&mut books,0,&mut 0)?;
        let mut paths=vec![from.to_owned(),to.to_owned()];
        let mut count=0;
        for old in books {
            let new=if old==from {to.to_owned()} else {to.join(old.strip_prefix(from).map_err(|_|bad("Invalid book path"))?)};
            let old_digest=crate::store::digest_of(&old);
            let new_digest=crate::store::digest_of(&new);
            for ext in SUFFIXES {
                let source=data.join(format!("{old_digest}.{ext}"));
                let target=data.join(format!("{new_digest}.{ext}"));
                if fs::symlink_metadata(&target).is_ok() {return Err(bad("Reading records already exist for that name. Choose another name"))}
                let bytes=match fs::symlink_metadata(&source) {
                    Ok(m) if m.is_file() && !m.file_type().is_symlink()=>fs::read(&source)?,
                    Ok(_)=>return Err(bad("A reading record is not a regular file")),
                    Err(e) if e.kind()==io::ErrorKind::NotFound=>continue,
                    Err(e)=>return Err(e),
                };
                let updated=if *ext=="home" {
                    let text=std::str::from_utf8(&bytes).map_err(|_|bad("A reading record cannot be read"))?;
                    let path=new.to_str().filter(|p|!p.contains(['\n','\r'])).ok_or_else(||bad("That name cannot be stored in reading history"))?;
                    let mut out=String::new();
                    for line in text.lines() {
                        if line.starts_with("path=") {out.push_str(&format!("path={path}\n"));}
                        else if line.starts_with("digest=") {out.push_str(&format!("digest={new_digest}\n"));}
                        else {out.push_str(line);out.push('\n');}
                    }
                    out.into_bytes()
                } else {bytes.clone()};
                write(&stage.join(format!("{count}.old")),&bytes)?;
                write(&stage.join(format!("{count}.new")),&updated)?;
                paths.push(source); paths.push(target); count+=1;
            }
        }
        write(&stage.join("paths"),&encode(&paths))?;
        write(&stage.join("identity"),format!("{} {}",id.0,id.1).as_bytes())?;
        sync(&stage)?; fs::rename(&stage,data.join(PENDING))?; sync(data)
    })();
    if result.is_err() && stage.exists() {let _=fs::remove_dir_all(stage);}
    result
}
/// Finish only when the destination is the exact inode recorded before moving.
/// An unstarted operation is discarded. Ambiguous state remains for diagnosis.
fn discard(data: &Path, journal: &Path) -> io::Result<()> {
    let retired=data.join(PREPARING);
    if retired.exists() {fs::remove_dir_all(&retired)?;}
    fs::rename(journal,&retired)?;sync(data)?;fs::remove_dir_all(retired)?;sync(data)
}
pub fn recover(data: &Path) -> io::Result<()> {
    let journal=data.join(PENDING);
    if !journal.exists() {return Ok(())}
    let paths=decode(&fs::read(journal.join("paths"))?)?;
    if paths.len()<2 || paths.len()%2!=0 {return Err(bad("Invalid book-move journal"))}
    let numbers=fs::read_to_string(journal.join("identity"))?.split_whitespace()
        .map(str::parse::<u64>).collect::<Result<Vec<_>,_>>().map_err(|_|bad("Invalid move identity"))?;
    if numbers.len()!=2 {return Err(bad("Invalid move identity"))}
    let id=(numbers[0],numbers[1]);
    if same(&paths[0],id) && !same(&paths[1],id) {
        return discard(data,&journal)
    }
    if !same(&paths[1],id) {return Err(bad("The moved book changed. Reading records are kept for recovery"))}
    if journal.join("companion").exists() {
        let pair=decode(&fs::read(journal.join("companion"))?)?;
        if pair.len()!=2 || pair[0]!=paths[0].with_extension("sdr") || pair[1]!=paths[1].with_extension("sdr") {
            return Err(bad("Invalid book companion path"))
        }
        let nums=fs::read_to_string(journal.join("companion-identity"))?.split_whitespace()
            .map(str::parse::<u64>).collect::<Result<Vec<_>,_>>().map_err(|_|bad("Invalid companion identity"))?;
        if nums.len()!=2 {return Err(bad("Invalid companion identity"))}
        let companion_id=(nums[0],nums[1]);
        if !same(&pair[1],companion_id) {
            if !same(&pair[0],companion_id) || fs::symlink_metadata(&pair[1]).is_ok() {
                return Err(bad("Book metadata changed. It is kept for recovery"))
            }
            fs::rename(&pair[0],&pair[1])?;
            sync(pair[0].parent().ok_or_else(||bad("Invalid companion parent"))?)?;
            sync(pair[1].parent().ok_or_else(||bad("Invalid companion parent"))?)?;
        }
    }
    for (i,pair) in paths[2..].chunks_exact(2).enumerate() {
        // Record paths must stay in this data directory, even if a journal was edited.
        if pair.iter().any(|p|p.parent()!=Some(data)) {return Err(bad("Invalid reading-record destination"))}
        let payload=journal.join(format!("{i}.new"));
        match fs::hard_link(&payload,&pair[1]) {
            Ok(())=>(),
            Err(e) if e.kind()==io::ErrorKind::AlreadyExists=> {
                if fs::read(&pair[1])?!=fs::read(&payload)? {return Err(bad("The destination reading record changed"))}
            }
            Err(e)=>return Err(e),
        }
        sync(data)?;
        match fs::read(&pair[0]) {
            Ok(bytes) if bytes==fs::read(journal.join(format!("{i}.old")))?=>fs::remove_file(&pair[0])?,
            Ok(_)=>return Err(bad("The original reading record changed")),
            Err(e) if e.kind()==io::ErrorKind::NotFound=>(),
            Err(e)=>return Err(e),
        }
    }
    publish_collections(data,&journal)?;
    sync(data)?; discard(data,&journal)
}
/// The operation still owns name, boundary and stale-row validation.
pub fn run<T>(data: &Path, from: &Path, to: &Path, operation: impl FnOnce()->Result<T,String>) -> Result<T,String> {
    prepare(data,from,to).map_err(|e|format!("The book was not moved: {e}"))?;
    let result=operation();
    if result.is_ok() {
        if let Some(p)=from.parent() {sync(p).map_err(|e|e.to_string())?;}
        if let Some(p)=to.parent() {sync(p).map_err(|e|e.to_string())?;}
    }
    recover(data).map_err(|e|format!("Reading records need recovery before continuing: {e}"))?;
    result
}
#[cfg(test)] mod tests {
    use super::*;
    struct Scratch(PathBuf);
    impl Scratch { fn new(label: &str)->Self {let p=std::env::temp_dir().join(format!("relocation-{}-{label}",std::process::id()));fs::create_dir(&p).unwrap();Self(p)} }
    impl Drop for Scratch {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
    fn fixture(s: &Scratch)->(PathBuf,PathBuf,PathBuf) {
        let data=s.0.join("data");fs::create_dir(&data).unwrap();
        let from=s.0.join("old.epub");let to=s.0.join("new.epub");fs::write(&from,b"book").unwrap();
        fs::write(crate::store::notes_file_for_in(&data,&from),b"a personal note").unwrap();
        fs::write(crate::store::file_for_in(&data,&from),b"/body/p[8]").unwrap();
        (data,from,to)
    }
    #[test] fn completed_move_keeps_notes_position_and_removes_old_keys() {
        let s=Scratch::new("normal");let (data,from,to)=fixture(&s);
        run(&data,&from,&to,||fs::rename(&from,&to).map_err(|e|e.to_string())).unwrap();
        assert_eq!(fs::read(crate::store::notes_file_for_in(&data,&to)).unwrap(),b"a personal note");
        assert_eq!(fs::read(crate::store::file_for_in(&data,&to)).unwrap(),b"/body/p[8]");
        assert!(!crate::store::file_for_in(&data,&from).exists());assert!(!data.join(PENDING).exists());
    }
    #[test] fn interrupted_after_book_rename_recovers_and_is_idempotent() {
        let s=Scratch::new("interrupted");let (data,from,to)=fixture(&s);
        prepare(&data,&from,&to).unwrap();fs::rename(&from,&to).unwrap();
        recover(&data).unwrap();recover(&data).unwrap();
        assert_eq!(fs::read(crate::store::notes_file_for_in(&data,&to)).unwrap(),b"a personal note");
    }
    #[test] fn recovery_continues_after_some_records_were_already_published() {
        let s=Scratch::new("partial");let (data,from,to)=fixture(&s);
        prepare(&data,&from,&to).unwrap();fs::rename(&from,&to).unwrap();
        let journal=data.join(PENDING);let paths=decode(&fs::read(journal.join("paths")).unwrap()).unwrap();
        fs::hard_link(journal.join("0.new"),&paths[3]).unwrap();fs::remove_file(&paths[2]).unwrap();
        recover(&data).unwrap();
        assert_eq!(fs::read(crate::store::notes_file_for_in(&data,&to)).unwrap(),b"a personal note");
        assert!(!journal.exists());
    }
    #[test] fn failed_operation_preserves_records_and_discards_journal() {
        let s=Scratch::new("refused");let (data,from,to)=fixture(&s);
        assert!(run::<()>(&data,&from,&to,||Err("stale row".into())).is_err());
        assert!(from.exists());assert!(crate::store::file_for_in(&data,&from).exists());
        assert!(!crate::store::file_for_in(&data,&to).exists());assert!(!data.join(PENDING).exists());
    }
    #[test] fn existing_destination_records_are_never_overwritten() {
        let s=Scratch::new("collision");let (data,from,to)=fixture(&s);
        fs::write(crate::store::notes_file_for_in(&data,&to),b"different notes").unwrap();
        assert!(run::<()>(&data,&from,&to,||panic!("must not move")).is_err());assert!(from.exists());
        assert_eq!(fs::read(crate::store::notes_file_for_in(&data,&to)).unwrap(),b"different notes");
    }
    #[test] fn companion_annotations_move_intact_during_recovery() {
        let s=Scratch::new("companion");let (data,from,to)=fixture(&s);
        fs::create_dir(from.with_extension("sdr")).unwrap();
        fs::write(from.with_extension("sdr").join("metadata.epub.lua"),b"foreign notes and bookmarks").unwrap();
        prepare(&data,&from,&to).unwrap();fs::rename(&from,&to).unwrap();recover(&data).unwrap();
        assert!(!from.with_extension("sdr").exists());
        assert_eq!(fs::read(to.with_extension("sdr").join("metadata.epub.lua")).unwrap(),b"foreign notes and bookmarks");
    }
    #[test] fn folder_move_updates_descendant_history_paths() {
        let s=Scratch::new("folder");let (data,book,_)=fixture(&s);
        let from=s.0.join("folder");fs::create_dir(&from).unwrap();let nested=from.join("book.epub");
        run(&data,&book,&nested,||fs::rename(&book,&nested).map_err(|e|e.to_string())).unwrap();
        fs::write(crate::store::home_file_for_in(&data,&nested),format!("path={}\ndigest={}\npercent=42\n",nested.display(),crate::store::digest_of(&nested))).unwrap();
        let to=s.0.join("renamed");run(&data,&from,&to,||fs::rename(&from,&to).map_err(|e|e.to_string())).unwrap();
        let moved=to.join("book.epub");let home=fs::read_to_string(crate::store::home_file_for_in(&data,&moved)).unwrap();
        assert!(home.contains(&format!("path={}\n",moved.display())));assert!(home.contains("percent=42"));
        assert!(crate::store::notes_file_for_in(&data,&moved).exists());
    }
    #[test] fn file_move_updates_collection_membership() {
        let s=Scratch::new("collection-file");let (data,from,to)=fixture(&s);
        fs::write(data.join("collections.tab"),format!("[Shelf]\ncreated=1\n{}\n",from.display())).unwrap();
        run(&data,&from,&to,||fs::rename(&from,&to).map_err(|e|e.to_string())).unwrap();
        assert_eq!(fs::read_to_string(data.join("collections.tab")).unwrap(),format!("[Shelf]\ncreated=1\n{}\n",to.display()));
    }
    #[test] fn folder_collection_paths_respect_component_boundaries() {
        let before=b"[Shelf]\n/books/old/a.epub\n/books/older/b.epub\n";
        assert_eq!(collection_paths(before,Path::new("/books/old"),Path::new("/books/new"),true).unwrap(),b"[Shelf]\n/books/new/a.epub\n/books/older/b.epub\n");
    }
    #[test] fn interrupted_collection_publication_is_idempotent() {
        let s=Scratch::new("collection-recovery");let (data,from,to)=fixture(&s);
        fs::write(data.join("collections.tab"),format!("[Shelf]\n{}\n",from.display())).unwrap();
        prepare(&data,&from,&to).unwrap();fs::rename(&from,&to).unwrap();
        publish_collections(&data,&data.join(PENDING)).unwrap();
        recover(&data).unwrap();recover(&data).unwrap();
        assert!(fs::read_to_string(data.join("collections.tab")).unwrap().contains(to.to_str().unwrap()));
        assert_eq!(fs::read(crate::store::notes_file_for_in(&data,&to)).unwrap(),b"a personal note");
    }
    #[test] fn concurrent_collection_edit_is_kept_for_recovery() {
        let s=Scratch::new("collection-conflict");let (data,from,to)=fixture(&s);
        fs::write(data.join("collections.tab"),format!("[Shelf]\n{}\n",from.display())).unwrap();
        prepare(&data,&from,&to).unwrap();fs::rename(&from,&to).unwrap();
        fs::write(data.join("collections.tab"),b"[A later edit]\n").unwrap();
        assert!(recover(&data).is_err());
        assert_eq!(fs::read(data.join("collections.tab")).unwrap(),b"[A later edit]\n");
        assert!(data.join(PENDING).join("collections.new").exists());
    }

}

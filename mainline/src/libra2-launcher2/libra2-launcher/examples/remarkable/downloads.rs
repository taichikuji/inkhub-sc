//! Reclaim only marked, unlocked catalogue staging folders after interruption.
use std::{fs::{self,File,OpenOptions},io::{self,Read,Write},os::fd::AsRawFd,path::{Path,PathBuf},time::{SystemTime,UNIX_EPOCH}};
const OWNER:&[u8]=b"InkHub catalogue stage v1\n";
pub struct Stage {pub path:PathBuf,_lease:File}
fn lock(file:&File)->io::Result<()> {
    if unsafe {libc::flock(file.as_raw_fd(),libc::LOCK_EX|libc::LOCK_NB)}==0 {Ok(())} else {Err(io::Error::last_os_error())}
}
impl Stage {
    pub fn create(books:&Path)->io::Result<Self> {
        let nonce=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let path=books.join(format!(".opds-{}-{nonce}",std::process::id()));
        fs::create_dir(&path)?;
        let result=(|| {
            let mut lease=OpenOptions::new().read(true).write(true).create_new(true).open(path.join(".owner"))?;
            lock(&lease)?;
            lease.write_all(OWNER)?;lease.sync_all()?;
            Ok(Self {path:path.clone(),_lease:lease})
        })();
        if result.is_err() {let _=fs::remove_dir_all(&path);}
        result
    }
}
fn stage_name(name:&str)->bool {
    name.strip_prefix(".opds-").and_then(|s|s.split_once('-')).is_some_and(|(pid,nonce)|
        !pid.is_empty() && !nonce.is_empty() && pid.bytes().all(|b|b.is_ascii_digit()) && nonce.bytes().all(|b|b.is_ascii_digit()))
}
pub fn reclaim(books:&Path)->io::Result<usize> {
    let mut count=0;
    for entry in fs::read_dir(books)? {
        let entry=entry?;
        if !stage_name(&entry.file_name().to_string_lossy()) || !entry.file_type()?.is_dir() {continue;}
        let marker=entry.path().join(".owner");
        // Never follow a link supplied in a user-visible folder.
        use std::os::unix::fs::OpenOptionsExt;
        let mut lease=match OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOFOLLOW).open(marker) {
            Ok(file)=>file,Err(_)=>continue,
        };
        if !lease.metadata()?.is_file() || lock(&lease).is_err() {continue;}
        let mut owner=Vec::new();
        (&mut lease).take(OWNER.len() as u64+1).read_to_end(&mut owner)?;
        if owner!=OWNER {continue;}
        fs::remove_dir_all(entry.path())?;
        count+=1;
    }
    Ok(count)
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn interrupted_stages_are_reclaimed_but_live_and_unowned_data_survive() {
        let root=std::env::temp_dir().join(format!("rm-stage-{}-{}",std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let live=Stage::create(&root).unwrap();
        let stale=Stage::create(&root).unwrap();
        fs::write(stale.path.join("book.epub"),b"partial").unwrap();
        fs::hard_link(stale.path.join("book.epub"),root.join("published.epub")).unwrap();
        let stale_path=stale.path.clone();drop(stale);
        let unknown=root.join(".opds-1-2");fs::create_dir(&unknown).unwrap();
        fs::write(unknown.join("book.epub"),b"keep").unwrap();
        let outside=root.join("outside");fs::create_dir(&outside).unwrap();
        fs::write(outside.join("note"),b"keep").unwrap();
        std::os::unix::fs::symlink(&outside,root.join(".opds-1-3")).unwrap();
        assert_eq!(reclaim(&root).unwrap(),1);
        assert!(!stale_path.exists());assert!(live.path.exists());
        assert_eq!(fs::read(root.join("published.epub")).unwrap(),b"partial");
        assert_eq!(fs::read(unknown.join("book.epub")).unwrap(),b"keep");
        assert_eq!(fs::read(outside.join("note")).unwrap(),b"keep");
        drop(live);
        // Other tests spawn children concurrently. A fork can briefly inherit
        // the lease until exec closes it, so reclamation may need another pass.
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(2);
        loop {
            if reclaim(&root).unwrap()==1 {break;}
            assert!(std::time::Instant::now()<deadline,"released stage remained locked");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        fs::remove_dir_all(root).unwrap();
    }
    #[test] fn names_must_be_exact_stage_names() {
        for name in [".opds", ".opds-1-", ".opds--2", ".opds-1-2-extra", "opds-1-2"] {assert!(!stage_name(name));}
        assert!(stage_name(".opds-12-3456"));
    }
}

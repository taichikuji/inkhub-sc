//! Custom sleep artwork. Originals are never changed; fitted plates are cached
//! beside them. Only an actual sleep request advances the sorted rotation.
use std::path::{Path, PathBuf};
use crate::{face, store};
pub const DIR: &str = "/mnt/onboard/libra2-linux/sleep";
const CACHE: &str = ".inkhub-sleep";
/// Current artwork plus the next pictures in rotation. One in-flight temporary
/// may coexist with these plates; originals never count against this cache.
pub const MAX_PLATES: usize = 16;
fn plate_header() -> String { format!("P5\n{} {}\n255\n", face::PANEL_W, face::PANEL_H) }
fn valid_plate(path: &Path) -> bool {
    (|| -> Option<bool> {
        use std::io::Read;
        let header=plate_header();
        let mut file=std::fs::File::open(path).ok()?;
        if file.metadata().ok()?.len() != (header.len()+face::PANEL_W*face::PANEL_H) as u64 { return Some(false); }
        let mut actual=vec![0;header.len()];
        file.read_exact(&mut actual).ok()?;
        Some(actual==header.as_bytes())
    })().unwrap_or(false)
}
fn owned_plate(path: &Path) -> bool {
    path.extension().and_then(|s|s.to_str())==Some("pgm") &&
        path.file_stem().and_then(|s|s.to_str()).is_some_and(|s|
            s.len()==64 && s.bytes().all(|c|c.is_ascii_hexdigit()))
}
fn visit_files(dir: &Path, mut visit: impl FnMut(PathBuf,u64)->Option<()>) -> Option<()> {
    // Stream entries: a partial directory is not evidence that originals vanished.
    for entry in std::fs::read_dir(dir).ok()? {
        let path=entry.ok()?.path();
        let meta=std::fs::symlink_metadata(&path).ok()?;
        if meta.is_file() && path.extension().and_then(|s|s.to_str())
            .is_some_and(|e|matches!(e.to_ascii_lowercase().as_str(),"png"|"jpg"|"jpeg"|"pgm")) {
            visit(path,meta.len())?;
        }
    }
    Some(())
}
fn read_id(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut id=String::new();
    std::fs::File::open(path).ok()?.take(65).read_to_string(&mut id).ok()?;
    (id.len()==64 && id.bytes().all(|c|c.is_ascii_hexdigit())).then_some(id)
}
fn last_source(dir: &Path, cache: &Path) -> Option<Option<PathBuf>> {
    let Some(last)=read_id(&cache.join("last")) else { return Some(None) };
    let mut found=None;
    visit_files(dir,|path,_| {
        if store::digest_of(&path)==last { found=Some(path); }
        Some(())
    })?;
    Some(found)
}
fn rotation_cmp(a: &Path,b: &Path,after: Option<&Path>) -> std::cmp::Ordering {
    let wrapped=|p:&Path| after.is_some_and(|last|p<=last);
    wrapped(a).cmp(&wrapped(b)).then_with(||a.cmp(b))
}
fn retain_candidate(window: &mut Vec<(PathBuf,String)>, item: (PathBuf,String), after: Option<&Path>) {
    let at=window.partition_point(|(path,_)|rotation_cmp(path,&item.0,after).is_lt());
    if at>=MAX_PLATES { return; }
    if window.len()==MAX_PLATES { window.pop(); }
    window.insert(at,item);
}
pub fn key(path: &Path) -> Option<String> {
    let m=std::fs::metadata(path).ok()?;
    if m.len()>32*1024*1024 { return None; }
    let stamp=m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some(store::digest_of(Path::new(&format!("v2:{}:{}:{stamp}",path.display(),m.len()))))
}
fn put(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp=path.with_extension("new"); std::fs::write(&tmp,bytes)?; std::fs::rename(tmp,path)
}
/// The selected fitted plate and its cache identity. Never decodes an original.
pub fn selected(dir: &Path) -> Option<(String, PathBuf)> {
    let cache=dir.join(CACHE);
    if dir.is_symlink() || cache.is_symlink() { return None; }
    let id=read_id(&cache.join("current"))?;
    let path=cache.join(format!("{id}.pgm"));
    path.is_file().then_some((id,path))
}
/// Select prepared artwork without decoding originals or retaining a directory list.
pub fn prepare(dir: &Path, advance: bool) -> Option<PathBuf> {
    let cache=dir.join(CACHE);
    if dir.is_symlink() || cache.is_symlink() { return None; }
    let after=if advance { last_source(dir,&cache)? } else { None };
    let current=if advance { None } else { selected(dir).map(|(id,_)|id) };
    let mut best: Option<(PathBuf,String)>=None;
    let mut retained=None;
    visit_files(dir,|source,len| {
        if len>32*1024*1024 { return Some(()); }
        let id=key(&source)?;
        let is_current=current.as_ref()==Some(&id);
        let earlier=best.as_ref().is_none_or(|(path,_)|rotation_cmp(&source,path,after.as_deref()).is_lt());
        if (is_current || earlier) && valid_plate(&cache.join(format!("{id}.pgm"))) {
            if is_current { retained=Some((source,id)); }
            else { best=Some((source,id)); }
        }
        Some(())
    })?;
    let Some((source,id))=retained.or(best) else {
        let _=std::fs::remove_file(cache.join("current"));
        return None;
    };
    put(&cache.join("current"),id.as_bytes()).ok()?;
    if advance { put(&cache.join("last"),store::digest_of(&source).as_bytes()).ok()?; }
    Some(cache.join(format!("{id}.pgm")))
}
/// One missing fitted image; originals are never opened by the UI loop.
pub fn pending(dir: &Path, failed: &mut std::collections::HashSet<String>) -> Option<(PathBuf, PathBuf, String)> {
    let cache = dir.join(CACHE);
    if dir.is_symlink() || cache.is_symlink() { return None; }
    std::fs::create_dir_all(&cache).ok()?;
    let after=last_source(dir,&cache)?;
    let current=selected(dir).map(|(id,_)|id);
    let mut retained=None;
    let mut sources=Vec::with_capacity(MAX_PLATES);
    // The failure ledger is still collection-sized; don't also retain every
    // original's path and identity. Only matching failures need pruning state.
    let mut live_failed=std::collections::HashSet::new();
    visit_files(dir,|source,len| {
        if len>32*1024*1024 { return Some(()); }
        let id=key(&source)?;
        let is_failed=failed.contains(&id);
        if is_failed { live_failed.insert(id.clone()); }
        if current.as_ref()==Some(&id) { retained=Some((source,id)); }
        else if !is_failed { retain_candidate(&mut sources,(source,id),after.as_deref()); }
        Some(())
    })?;
    let previous=failed.len();
    failed.retain(|id|live_failed.contains(id));
    if failed.len()<previous { failed.shrink_to_fit(); }
    if let Some(current)=retained {
        if sources.len()==MAX_PLATES { sources.pop(); }
        sources.insert(0,current);
    }
    let keep: Vec<_>=sources.iter().map(|(_,id)|id.as_str()).collect();
    // Only our digest-named fitted plates. Do not touch originals, sidecars,
    // unknown files. pending is called without a job, so digest-named temporary
    // files here are abandoned work from an earlier worker and can be removed.
    // Validate a complete first pass before deleting anything, then stream the
    // cleanup too. An old unbounded cache must not create an unbounded snapshot.
    for entry in std::fs::read_dir(&cache).ok()? { entry.ok()?; }
    for entry in std::fs::read_dir(&cache).ok()? {
        let path=entry.ok()?.path();
        let orphan=matches!(path.extension().and_then(|s|s.to_str()),Some("preparing"|"tmp"))
            && owned_plate(&path.with_extension("pgm"));
        if orphan {
            if std::fs::remove_file(&path).is_err() { return None; }
        } else if owned_plate(&path) {
            let retained=path.file_stem().and_then(|s|s.to_str())
                .is_some_and(|id|keep.contains(&id));
            if (!retained || !valid_plate(&path)) && std::fs::remove_file(&path).is_err() {
                // A read-only/full card must not make us add to an over-budget cache.
                return None;
            }
        }
    }
    for (source,id) in sources {
        let plate=cache.join(format!("{id}.pgm"));
        if !valid_plate(&plate) && !failed.contains(&id) { return Some((source,plate,id)); }
    }
    None
}

/// Publish only a complete plate for the unchanged original.
pub fn finish(source: &Path, plate: &Path, id: &str, temporary: &Path) -> bool {
    if key(source).as_deref() != Some(id) { return false; }
    let valid = valid_plate(temporary);
    valid && std::fs::rename(temporary, plate).is_ok()
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn candidate_memory_is_bounded_across_ten_thousand_unsorted_names() {
        for after in ["/5000.png","/9998.png"] {
            let mut window=Vec::with_capacity(MAX_PLATES);
            for n in (0..10_000).rev() {
                retain_candidate(&mut window,(PathBuf::from(format!("/{n:04}.png")),n.to_string()),Some(Path::new(after)));
                assert!(window.len()<=MAX_PLATES);
                assert_eq!(window.capacity(),MAX_PLATES);
            }
            let start=if after=="/5000.png" {5001} else {9999};
            let expected: Vec<_>=(start..start+MAX_PLATES).map(|n|PathBuf::from(format!("/{:04}.png",n%10_000))).collect();
            assert_eq!(window.iter().map(|(path,_)|path.clone()).collect::<Vec<_>>(),expected);
        }
    }

    #[test] fn control_ids_reject_oversized_or_invalid_content() {
        let path=std::env::temp_dir().join(format!("sleep-id-{}",std::process::id()));
        std::fs::write(&path,"a".repeat(64)).unwrap();
        assert_eq!(read_id(&path),Some("a".repeat(64)));
        std::fs::write(&path,"a".repeat(100_000)).unwrap();
        assert!(read_id(&path).is_none());
        std::fs::write(&path,"z".repeat(64)).unwrap();
        assert!(read_id(&path).is_none());
        std::fs::remove_file(path).unwrap();
    }

    #[test] fn background_publish_checks_identity_and_sleep_never_fits() {
        let dir=std::env::temp_dir().join(format!("sleep-background-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.png"),b"original").unwrap();
        let (source,plate,id)=pending(&dir,&mut Default::default()).unwrap();
        let temporary=plate.with_extension("preparing");
        std::fs::write(&temporary,b"broken").unwrap();
        assert!(!finish(&source,&plate,&id,&temporary));
        std::fs::write(&temporary,face::Grey::paper(face::PANEL_W,face::PANEL_H).pgm()).unwrap();
        assert!(finish(&source,&plate,&id,&temporary));
        assert!(pending(&dir,&mut Default::default()).is_none());
        assert_eq!(prepare(&dir,true),Some(plate.clone()));
        std::fs::write(&source,b"replaced original").unwrap();
        std::fs::write(&temporary,face::Grey::paper(face::PANEL_W,face::PANEL_H).pgm()).unwrap();
        assert!(!finish(&source,&plate,&id,&temporary),"stale in-flight job cannot publish");
        assert!(pending(&dir,&mut Default::default()).is_some());
        assert!(prepare(&dir,true).is_none(),"uncached source falls back without decoding");
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test] fn failed_inventory_tracks_replaced_and_removed_originals() {
        let dir=std::env::temp_dir().join(format!("sleep-failed-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first=dir.join("a.png");
        let second=dir.join("z.png");
        std::fs::write(&first,b"broken first").unwrap();
        std::fs::write(&second,b"broken second").unwrap();
        let mut failed=std::collections::HashSet::from([key(&first).unwrap(),key(&second).unwrap()]);
        assert!(pending(&dir,&mut failed).is_none(),"unchanged failures must not retry");
        assert_eq!(failed.len(),2);
        // Same path, different size: the replacement is eligible immediately.
        std::fs::write(&first,b"replacement image").unwrap();
        std::fs::remove_file(&second).unwrap();
        assert_eq!(pending(&dir,&mut failed).unwrap().0,first);
        assert!(failed.is_empty(),"the entire inventory is pruned before returning its first job");
        assert_eq!(failed.capacity(),0,"removed identities release the hash table storage");
        // Repeated replacement cannot accumulate failure identities.
        for size in 1..200 {
            failed.insert(key(&first).unwrap());
            std::fs::write(&first,vec![0;size]).unwrap();
            assert!(pending(&dir,&mut failed).is_some());
            assert!(failed.is_empty());
        }
        failed.insert(key(&first).unwrap());
        std::fs::remove_file(&first).unwrap();
        assert!(pending(&dir,&mut failed).is_none());
        assert!(failed.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn bounded_cache_moves_with_rotation_without_idle_refitting() {
        let dir=std::env::temp_dir().join(format!("sleep-budget-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in 0..20 { std::fs::write(dir.join(format!("{n:02}.png")),b"original").unwrap(); }
        let pixels=face::Grey::paper(face::PANEL_W,face::PANEL_H).pgm();
        let mut failed=Default::default();
        let mut made=0;
        while let Some((source,plate,id))=pending(&dir,&mut failed) {
            let tmp=plate.with_extension("preparing");
            std::fs::write(&tmp,&pixels).unwrap();
            assert!(finish(&source,&plate,&id,&tmp));
            made+=1;
            assert!(made<=MAX_PLATES,"eviction must not cause an endless refill loop");
        }
        assert_eq!(made,MAX_PLATES);
        for _ in 0..3 { assert!(pending(&dir,&mut failed).is_none()); }
        // First sleep selects 00; the next selects 01. Current plus the next
        // fifteen plates then moves the window by one, evicting only 00.
        let first=prepare(&dir,true).unwrap();
        let second=prepare(&dir,true).unwrap();
        assert_ne!(first,second);
        let (source,plate,id)=pending(&dir,&mut failed).unwrap();
        assert!(source.ends_with("16.png"));
        assert!(!first.exists());
        assert!(second.exists(),"current plate must survive eviction");
        let tmp=plate.with_extension("preparing");
        std::fs::write(&tmp,&pixels).unwrap();
        assert!(finish(&source,&plate,&id,&tmp));
        assert!(pending(&dir,&mut failed).is_none());
        assert_eq!(std::fs::read_dir(dir.join(CACHE)).unwrap().flatten()
            .filter(|e|owned_plate(&e.path())).count(),MAX_PLATES);
        let mut originals=0;
        visit_files(&dir,|_,_|{originals+=1;Some(())}).unwrap();
        assert_eq!(originals,20,"all originals remain available for rotation");
        // Continue far enough to include every original and wrap around.
        for n in 2..22 {
            let selected=prepare(&dir,true).unwrap();
            assert_eq!(selected.file_stem().unwrap().to_str().unwrap(),key(&dir.join(format!("{:02}.png",n%20))).unwrap());
            while let Some((source,plate,id))=pending(&dir,&mut failed) {
                let tmp=plate.with_extension("preparing");
                std::fs::write(&tmp,&pixels).unwrap();
                assert!(finish(&source,&plate,&id,&tmp));
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test] fn idle_pruning_removes_owned_stale_and_oversized_plates_only() {
        let dir=std::env::temp_dir().join(format!("sleep-prune-{}",std::process::id()));
        let cache=dir.join(CACHE);
        std::fs::create_dir_all(&cache).unwrap();
        let source=dir.join("a.png"); std::fs::write(&source,b"original").unwrap();
        let id=key(&source).unwrap();
        let plate=cache.join(format!("{id}.pgm"));
        let huge=std::fs::File::create(&plate).unwrap(); huge.set_len(64*1024*1024).unwrap(); drop(huge);
        let stale=cache.join(format!("{}.pgm","0".repeat(64)));
        std::fs::write(&stale,b"stale").unwrap();
        let orphan=plate.with_extension("preparing");
        std::fs::write(&orphan,b"abandoned").unwrap();
        let unknown=cache.join(format!("{}.pgm","z".repeat(64)));
        std::fs::write(&unknown,b"keep me").unwrap();
        let job=pending(&dir,&mut Default::default()).unwrap();
        assert_eq!(job.0,source);
        assert!(!plate.exists()); assert!(!stale.exists()); assert!(!orphan.exists()); assert!(unknown.exists());
        assert_eq!(std::fs::read(&source).unwrap(),b"original");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn rotation_cache_bad_images_and_removal() {
        let dir=std::env::temp_dir().join(format!("sleep-images-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["a.png","b.JPG","c.pgm"] { std::fs::write(dir.join(n),n).unwrap(); }
        let cache=dir.join(CACHE); std::fs::create_dir_all(&cache).unwrap();
        for name in ["a.png","b.JPG"] {
            let id=key(&dir.join(name)).unwrap();
            std::fs::write(cache.join(format!("{id}.pgm")),face::Grey::paper(face::PANEL_W,face::PANEL_H).pgm()).unwrap();
        }
        let a=prepare(&dir,false).unwrap();
        assert_eq!(prepare(&dir,true).unwrap(),a,"first sleep uses first picture");
        assert_eq!(prepare(&dir,false).unwrap(),a,"refresh does not rotate");
        let b=prepare(&dir,true).unwrap(); assert_ne!(a,b);
        assert_eq!(prepare(&dir,true).unwrap(),a,"broken image skipped");
        std::fs::remove_file(dir.join("a.png")).unwrap();
        assert_eq!(prepare(&dir,false).unwrap(),b);
        std::fs::remove_file(dir.join("b.JPG")).unwrap();
        assert!(prepare(&dir,true).is_none()); assert!(selected(&dir).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

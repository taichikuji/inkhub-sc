//! Markdown annotation exports shared with the Notes app. Only our marked
//! section is replaced; surrounding owner text is preserved byte for byte.
use crate::notes::{Annotation, Kind};
use std::path::{Path, PathBuf};
use std::io::Write;

pub const DIR: &str = "/mnt/onboard/libra2-linux/notes";
/// Shared Notes and reader export destination. Ports can keep it in private storage.
pub fn folder() -> PathBuf {
    crate::platform::storage::SharedStorage::from_env().notes_dir(Path::new(DIR))
}
const PREFIX: &str = "<!-- libra2-annotations:";
const MAX_FILE: u64 = 16 * 1024 * 1024;

fn markers(id: &str) -> Result<(String, String), String> {
    if id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid book identifier".into());
    }
    Ok((format!("{PREFIX}{id}:begin -->"), format!("{PREFIX}{id}:end -->")))
}

fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' | '`' | '*' | '_' | '[' | ']' | '#' | '!' | '|' | '<' | '>' | '&' => { out.push('\\'); out.push(c); }
            '\r' => {},
            c if c.is_control() && c != '\n' && c != '\t' => {},
            c => out.push(c),
        }
    }
    out
}

fn line(text: &str) -> String { plain(&text.split_whitespace().collect::<Vec<_>>().join(" ")) }

/// Input is already in document order, independently of the sheet's filter.
pub fn markdown(title: &str, author: &str, notes: &[Annotation]) -> String {
    let mut out = format!("# {}\n\n{}\n\n", line(title), line(author));
    let mut chapter: Option<&str> = None;
    let mut count = 0;
    for a in notes.iter().filter(|a| a.kind != Kind::Bookmark) {
        count += 1;
        if chapter != Some(a.chapter.as_str()) {
            let name = if a.chapter.is_empty() { "Unspecified chapter" } else { &a.chapter };
            out.push_str(&format!("## {}\n\n", line(name)));
            chapter = Some(&a.chapter);
        }
        if a.page == 0 { out.push_str("Page unavailable\n\n"); }
        else { out.push_str(&format!("Page {}\n\n", a.page)); }
        if !a.passage.is_empty() {
            for part in plain(&a.passage).split('\n') { out.push_str("> "); out.push_str(part); out.push('\n'); }
            out.push('\n');
        }
        if !a.note.is_empty() { out.push_str(&plain(&a.note)); out.push_str("\n\n"); }
    }
    if count == 0 { out.push_str("No highlights or notes.\n\n"); }
    out
}

pub fn merge(existing: &str, id: &str, body: &str) -> Result<String, String> {
    let (begin, end) = markers(id)?;
    if !existing.contains(PREFIX) {
        // A new export has no owner text. Existing unmarked files are handled
        // as name collisions by write(), never silently adopted.
        if !existing.is_empty() { return Err("This file has no annotation export section".into()); }
        return Ok(format!("{begin}\n{body}{end}\n"));
    }
    if existing.matches(PREFIX).count() != 2 || existing.matches(&begin).count() != 1 || existing.matches(&end).count() != 1 {
        return Err("The annotation export markers are missing or damaged".into());
    }
    let start = existing.find(&begin).unwrap() + begin.len();
    let finish = existing.find(&end).unwrap();
    if finish < start { return Err("The annotation export markers are reversed".into()); }
    Ok(format!("{}\n{}{}", &existing[..start], body, &existing[finish..]))
}

pub fn filename(title: &str, author: &str) -> String {
    let name = format!("{} - {}", title.trim(), author.trim());
    let mut safe = String::new();
    for c in name.chars() {
        let c = if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c };
        if safe.len() + c.len_utf8() > 180 { break; }
        safe.push(c);
    }
    let safe = safe.trim().trim_matches('.').trim();
    format!("{}.md", if safe.is_empty() { "Annotations" } else { safe })
}

fn read_file(path: &Path) -> Result<Option<String>, String> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
        Ok(m) if !m.is_file() || m.file_type().is_symlink() => Err("Export destination is not a regular file".into()),
        Ok(m) if m.len() > MAX_FILE => Err("The existing notes file is too large to update safely".into()),
        Ok(_) => std::fs::read_to_string(path).map(Some).map_err(|e| e.to_string()),
    }
}

struct Remove(PathBuf);
impl Drop for Remove { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }

/// Same title and author use the usual name. A different book or an owner's
/// unmarked file gets a stable digest suffix, never an overwrite.
pub fn write(dir: &Path, id: &str, title: &str, author: &str, notes: &[Annotation]) -> Result<PathBuf, String> {
    markers(id)?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if std::fs::symlink_metadata(dir).map_err(|e| e.to_string())?.file_type().is_symlink() {
        return Err("The notes folder must not be a symbolic link".into());
    }
    let lock = dir.join(".annotation-export.lock");
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::fd::AsRawFd;
    let lock_file = std::fs::OpenOptions::new().write(true).create(true).truncate(false)
        .custom_flags(libc::O_NOFOLLOW).open(&lock).map_err(|e| e.to_string())?;
    // An advisory lock is released on exit, including interruption or crash.
    // Keep its inode: unlinking a held lock would let another writer bypass it.
    if unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Err("Another annotation export is running; please try again".into());
    }
    let name = filename(title, author);
    let preferred = dir.join(&name);
    let ownership = format!("{PREFIX}{id}:");
    let mut owned = None;
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().and_then(|x| x.to_str()) != Some("md") { continue; }
        if let Ok(Some(text)) = read_file(&path) {
            if text.contains(&ownership) {
                if owned.is_some() { return Err("More than one export belongs to this book; keep one before exporting again".into()); }
                owned = Some(path);
            }
        }
    }
    let path = if let Some(path) = owned { path } else {
        match read_file(&preferred)? {
            None => preferred,
            Some(_) => dir.join(format!("{} - {}.md", name.trim_end_matches(".md"), &id[..16])),
        }
    };
    let before = read_file(&path)?;
    let text = merge(before.as_deref().unwrap_or(""), id, &markdown(title, author, notes))?;
    if before.as_deref() == Some(&text) { return Ok(path); }
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let temporary = dir.join(format!(".annotation-export-{}-{nonce}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temporary).map_err(|e| e.to_string())?;
    let _temporary = Remove(temporary.clone());
    file.write_all(text.as_bytes()).and_then(|_| file.sync_all()).map_err(|e| e.to_string())?;
    if read_file(&path)? != before { return Err("The notes file changed during export; please try again".into()); }
    std::fs::rename(&temporary, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    fn note() -> Annotation { Annotation { kind: Kind::Note, start: "a".into(), end: "b".into(), created: 1,
        passage: "First line\nSecond <line>".into(), note: "My *words*".into(), page: 7, chapter: "Chapter One".into() } }
    #[test] fn strict_source_parse_refuses_partial_annotation_lists() {
        let good = crate::notes::render(&[note()]);
        assert_eq!(crate::notes::parse_strict(&good).unwrap().len(), 1);
        assert!(crate::notes::parse_strict(&(good + "broken\n")).is_err());
    }
    #[test] fn markdown_keeps_quotes_notes_chapters_and_input_order() {
        let mut second = note(); second.page = 8; second.chapter = "Chapter Two".into();
        let out = markdown("Title", "Author", &[note(), second]);
        assert!(out.starts_with("# Title\n\nAuthor\n\n## Chapter One\n\nPage 7"));
        assert!(out.contains("> First line\n> Second \\<line\\>\n\nMy \\*words\\*"));
        assert!(out.find("Page 7").unwrap() < out.find("Page 8").unwrap());
    }
    #[test] fn bookmarks_are_excluded_and_missing_locations_are_honest() {
        let mut a = note(); a.kind = Kind::Bookmark;
        assert!(markdown("T", "A", &[a.clone()]).contains("No highlights or notes."));
        a.kind = Kind::Note; a.page = 0; a.chapter.clear();
        assert!(markdown("T", "A", &[a]).contains("Unspecified chapter\n\nPage unavailable"));
    }
    #[test] fn repeat_export_preserves_owner_text_exactly() {
        let first = merge("", ID, "old\n").unwrap();
        let owned = format!("My heading\r\n\r\n{first}\nMy ending 😊\n");
        let next = merge(&owned, ID, "new\n").unwrap();
        assert_eq!(next, owned.replace("old\n", "new\n"));
        assert_eq!(merge(&next, ID, "new\n").unwrap(), next);
    }
    #[test] fn broken_or_duplicate_markers_never_replace_text() {
        let (begin, end) = markers(ID).unwrap();
        for bad in [begin.clone(), end.clone(), format!("{end}{begin}"), format!("{begin}{begin}{end}"), "owner text".into()] {
            assert!(merge(&bad, ID, "new").is_err());
        }
        assert!(merge("", "../bad", "new").is_err());
    }
    #[test] fn quoted_text_cannot_inject_markers() {
        let mut a = note(); a.note = format!("{PREFIX}{ID}:end -->");
        let text = merge("", ID, &markdown("T", "A", &[a])).unwrap();
        assert_eq!(text.matches(PREFIX).count(), 2);
        assert!(merge(&text, ID, "new\n").is_ok());
    }
    #[test] fn filenames_are_bounded_unicode_and_single_components() {
        let name = filename(&"📖".repeat(100), "../../author\n");
        assert!(name.len() <= 183); assert!(!name.contains('/')); assert!(!name.contains('\n'));
        assert_eq!(filename("Book", "Author"), "Book - Author.md");
    }
    fn scratch() -> PathBuf {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!("annotation-export-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&p).unwrap(); p
    }
    #[test] fn files_roundtrip_keep_owner_text_and_avoid_collisions() {
        let dir = scratch(); let path = write(&dir, ID, "T", "A", &[note()]).unwrap();
        let before = format!("before\n{}after\n", std::fs::read_to_string(&path).unwrap());
        std::fs::write(&path, &before).unwrap();
        let mut a = note(); a.note = "Revised".into();
        assert_eq!(write(&dir, ID, "T", "A", &[a]).unwrap(), path);
        let after = std::fs::read_to_string(&path).unwrap(); assert!(after.starts_with("before\n")); assert!(after.ends_with("after\n"));
        assert_eq!(write(&dir, ID, "A revised title", "A revised author", &[note()]).unwrap(), path);
        let after = std::fs::read_to_string(&path).unwrap();
        let other = ID.replace('a', "b"); let other_path = write(&dir, &other, "T", "A", &[note()]).unwrap();
        assert_ne!(path, other_path); assert_eq!(std::fs::read_to_string(&path).unwrap(), after);
        assert_eq!(write(&dir, &other, "T", "A", &[note()]).unwrap(), other_path);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn unmarked_owner_file_is_never_overwritten() {
        let dir = scratch(); let owner = dir.join("T - A.md"); std::fs::write(&owner, "My own note").unwrap();
        assert_ne!(write(&dir, ID, "T", "A", &[note()]).unwrap(), owner);
        assert_eq!(std::fs::read_to_string(owner).unwrap(), "My own note"); std::fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn damaged_export_and_lock_fail_without_changing_files() {
        let dir = scratch(); let path = write(&dir, ID, "T", "A", &[note()]).unwrap();
        let broken = std::fs::read_to_string(&path).unwrap().replace(":end -->", ":broken -->"); std::fs::write(&path, &broken).unwrap();
        assert!(write(&dir, ID, "T", "A", &[note()]).is_err()); assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        use std::os::fd::AsRawFd;
        let lock = std::fs::OpenOptions::new().write(true).open(dir.join(".annotation-export.lock")).unwrap();
        assert_eq!(unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) }, 0);
        assert!(write(&dir, ID, "Other", "A", &[note()]).is_err());
        drop(lock);
        assert!(write(&dir, &ID.replace('a', "c"), "Other", "A", &[note()]).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[cfg(unix)]
    #[test] fn symlinks_are_not_followed() {
        let dir = scratch(); let owner = dir.join("owner"); std::fs::write(&owner, "mine").unwrap();
        std::os::unix::fs::symlink(&owner, dir.join("T - A.md")).unwrap();
        assert!(write(&dir, ID, "T", "A", &[note()]).is_err()); assert_eq!(std::fs::read_to_string(owner).unwrap(), "mine");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

//! Reconcile the cached library after Home has painted, with bounded work per pass.
use std::path::{Path, PathBuf};
use crate::{files, index, share};

pub fn cached(index: &index::Index, root: &Path, skip: &str) -> Vec<files::BookFile> {
    index.records().iter()
        .filter(|r| files::indexes(root, skip, &r.path))
        .map(|r| files::BookFile { path: r.path.clone(), size: r.size, mtime: r.mtime })
        .collect()
}

/// A pending scan never runs ahead of a frame, a finger, sleep or USB handover.
pub fn ready(painted: bool, covered: bool, pressed: bool, sharing: bool) -> bool {
    painted && !covered && !pressed && !sharing
}

pub struct Walk {
    root: PathBuf,
    skip: String,
    todo: Vec<PathBuf>,
    entries: Option<std::fs::ReadDir>,
    pub books: Vec<files::BookFile>,
    pub stamp: share::Stamp,
    pub failed: bool,
}

impl Walk {
    /// Construction does no filesystem work. Start only after a frame was drawn.
    pub fn new(root: &Path, skip: &str) -> Self {
        Self { root: root.into(), skip: skip.into(), todo: vec![root.into()],
            entries: None, books: Vec::new(), stamp: share::Stamp::default(), failed: false }
    }

    /// At most `budget` entries/directory opens. A wide folder is split too.
    pub fn step(&mut self, budget: usize) -> bool {
        for _ in 0..budget {
            if let Some(entries) = self.entries.as_mut() {
                let entry = match entries.next() {
                    Some(Ok(e)) => e,
                    Some(Err(_)) => { self.failed = true; continue; }
                    None => { self.entries = None; continue; }
                };
                if entry.file_name() == self.skip.as_str() { continue; }
                let kind = match entry.file_type() {
                    Ok(k) => k,
                    Err(_) => { self.failed = true; continue; }
                };
                if kind.is_dir() {
                    // The stamp includes all non-machinery directories, like share::stamp.
                    self.todo.push(entry.path());
                } else if kind.is_file() && files::indexes(&self.root, &self.skip, &entry.path()) {
                    match entry.metadata() {
                        Ok(m) => {
                            let mtime = m.modified().ok().and_then(|t|
                                t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
                            self.books.push(files::BookFile { path: entry.path(), size: m.len(), mtime });
                        }
                        Err(_) => self.failed = true,
                    }
                }
            } else if let Some(dir) = self.todo.pop() {
                match std::fs::metadata(&dir).and_then(|m| {
                    let entries = std::fs::read_dir(&dir)?;
                    Ok((m, entries))
                }) {
                    Ok((m, entries)) => {
                        self.stamp.dirs += 1;
                        if let Some(t) = m.modified().ok().and_then(|t|
                            t.duration_since(std::time::UNIX_EPOCH).ok()) {
                            self.stamp.newest = self.stamp.newest.max(t.as_secs());
                        }
                        self.entries = Some(entries);
                    }
                    Err(_) => self.failed = true,
                }
            } else { return true; }
        }
        self.entries.is_none() && self.todo.is_empty()
    }

    /// A failed read is not evidence that a book was deleted.
    pub fn retain_unseen_on_error(&mut self, previous: &[files::BookFile]) {
        if self.failed {
            let seen: std::collections::HashSet<_> = self.books.iter().map(|b| b.path.clone()).collect();
            self.books.extend(previous.iter().filter(|b| !seen.contains(&b.path)).cloned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_frame_and_an_available_panel_are_required() {
        assert!(ready(true, false, false, false));
        assert!(!ready(false, false, false, false));
        assert!(!ready(true, true, false, false));
        assert!(!ready(true, false, true, false));
        assert!(!ready(true, false, false, true));
    }
    #[test]
    fn bounded_walk_matches_library_and_stamp_without_following_symlinks() {
        let root = std::env::temp_dir().join(format!("round73-walk-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Books/nested")).unwrap();
        std::fs::create_dir_all(root.join("machinery")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        for n in 0..130 { std::fs::write(root.join(format!("Books/{n}.epub")), b"book").unwrap(); }
        std::fs::write(root.join("Books/nested/new.pdf"), b"pdf").unwrap();
        std::fs::write(root.join("machinery/private.epub"), b"skip").unwrap();
        std::fs::write(root.join(".hidden/hidden.epub"), b"skip").unwrap();
        #[cfg(unix)] std::os::unix::fs::symlink(&root, root.join("Books/loop")).unwrap();
        let mut walk = Walk::new(&root, "machinery");
        assert!(walk.books.is_empty());
        assert!(!walk.step(0));
        assert!(!walk.step(8), "a wide directory must yield before finishing");
        let mut passes = 1;
        while !walk.step(8) { passes += 1; assert!(passes < 100); }
        assert!(passes > 16);
        assert!(!walk.failed);
        let mut expected = files::walk_books(&root, "machinery");
        expected.sort_by(|a,b| a.path.cmp(&b.path));
        walk.books.sort_by(|a,b| a.path.cmp(&b.path));
        assert_eq!(walk.books, expected);
        assert_eq!(walk.stamp, share::stamp(&root, "machinery"));
        std::fs::remove_file(root.join("Books/0.epub")).unwrap();
        std::fs::write(root.join("Books/added.epub"), b"new").unwrap();
        let mut again = Walk::new(&root, "machinery");
        while !again.step(16) {}
        assert!(!again.books.iter().any(|b| b.path.ends_with("0.epub")));
        assert!(again.books.iter().any(|b| b.path.ends_with("added.epub")));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn cached_books_need_no_card_walk_or_book_stat() {
        let root = Path::new("/absent-round73-card");
        let mut index = index::Index::default();
        for path in [root.join("novel.epub"), root.join("machinery/private.epub"), PathBuf::from("/elsewhere/book.epub")] {
            index.put(crate::scan::record_for(&crate::scan::Job {
                path, size: 12, mtime: 34, want: crate::scan::Want::Meta,
            }, &crate::bookmeta::Meta::default()));
        }
        let books = cached(&index, root, "machinery");
        assert_eq!(books, vec![files::BookFile { path: root.join("novel.epub"), size: 12, mtime: 34 }]);
    }
    #[test]
    fn unreadable_card_keeps_cached_books() {
        let root = std::env::temp_dir().join(format!("round73-absent-{}", std::process::id()));
        let previous = vec![files::BookFile { path: root.join("book.epub"), size: 4, mtime: 1 }];
        let mut walk = Walk::new(&root, "machinery");
        while !walk.step(4) {}
        assert!(walk.failed);
        walk.retain_unseen_on_error(&previous);
        assert_eq!(walk.books, previous);
    }
}

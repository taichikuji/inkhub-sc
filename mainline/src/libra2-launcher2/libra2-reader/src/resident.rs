//! Validate a resident document with metadata, without reading book payloads.
use std::os::unix::fs::MetadataExt;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    device: u64,
    inode: u64,
    bytes: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Source {
    pub fn read(path: &Path) -> Option<Self> {
        let m = path.metadata().ok()?;
        if !m.is_file() { return None; }
        Some(Self {
            device: m.dev(), inode: m.ino(), bytes: m.len(),
            modified: (m.mtime(), m.mtime_nsec()),
            changed: (m.ctime(), m.ctime_nsec()),
        })
    }
}

/// Missing or unreadable files cannot safely reuse an open document.
/// Annotation sidecars and reads do not change this identity. This is a
/// freshness check, not an integrity check or an on-disk cache key.
pub fn reusable(opened: &Path, source: Option<Source>, requested: &Path) -> bool {
    opened == requested && source.is_some() && Source::read(requested) == source
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn resident_reuse_tracks_the_book_not_annotations() {
        let dir = std::env::temp_dir().join(format!("reader-source-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let book = dir.join("book.epub");
        fs::write(&book, b"original").unwrap();
        let original = Source::read(&book);
        assert!(reusable(&book, original, &book));
        fs::read(&book).unwrap();
        fs::write(dir.join("book.notes"), b"highlight").unwrap();
        assert!(reusable(&book, original, &book));
        let replacement = dir.join("replacement.epub");
        fs::write(&replacement, b"new book").unwrap();
        assert!(!reusable(&book, original, &replacement));
        fs::rename(&replacement, &book).unwrap();
        assert!(!reusable(&book, original, &book), "same-size atomic replacement");
        let replaced = Source::read(&book);
        fs::write(&book, b"longer new book").unwrap();
        assert!(!reusable(&book, replaced, &book), "in-place update");
        fs::remove_file(&book).unwrap();
        assert!(!reusable(&book, replaced, &book));
        assert!(!reusable(&book, None, &book));
        fs::create_dir(&book).unwrap();
        assert_eq!(Source::read(&book), None);
        fs::remove_dir_all(dir).unwrap();
    }
}

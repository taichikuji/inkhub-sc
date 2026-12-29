//! The same bounded folder walk supplies the library and its directory watches.
use std::{io,path::{Path,PathBuf}};
pub struct Tree { pub directories: Vec<PathBuf>, pub books: Vec<PathBuf> }
const KOREADER_MANIFEST: &str = include_str!("../../../../../../tools/remarkable-koreader/app.conf");
pub fn native(path: &Path)->bool {path.extension().is_some_and(|e|e.eq_ignore_ascii_case("epub"))}
pub fn supported(path:&Path)->bool {
    native(path) || path.extension().and_then(|e|e.to_str()).is_some_and(|ext|
        KOREADER_MANIFEST.lines().find_map(|line|line.strip_prefix("opens=")).unwrap_or("")
            .split_whitespace().any(|format|format.eq_ignore_ascii_case(ext)))
}
pub fn scan(root: &Path) -> io::Result<Tree> {
    if !std::fs::symlink_metadata(root)?.is_dir() { return Err(io::Error::other("Books root is not a directory")); }
    let mut tree=Tree {directories:Vec::new(),books:Vec::new()};
    let mut pending=vec![(root.to_owned(),0usize)];
    while let Some((dir,depth))=pending.pop() {
        if depth>64 || tree.directories.len()>=4096 { return Err(io::Error::other("Books folder nesting exceeds the supported limit")); }
        for entry in std::fs::read_dir(&dir)? {
            let entry=entry?;
            if entry.file_name().to_string_lossy().starts_with('.') {continue;}
            let kind=entry.file_type()?;
            if kind.is_dir() {pending.push((entry.path(),depth+1));}
            else if kind.is_file() && supported(&entry.path()) {tree.books.push(entry.path());}
        }
        tree.directories.push(dir);
    }
    tree.books.sort();tree.directories.sort();Ok(tree)
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn formats_share_the_installed_manifest_and_epub_keeps_its_reader() {
        for ext in KOREADER_MANIFEST.lines().find_map(|l|l.strip_prefix("opens=")).unwrap().split_whitespace() {
            let p=PathBuf::from(format!("book.{}",ext.to_uppercase()));
            assert!(supported(&p));assert!(!native(&p));
        }
        assert!(native(Path::new("book.EPUB")));assert!(!supported(Path::new("file.zip")));
    }
    #[test] fn nested_books_are_included_but_hidden_folders_and_symlinks_are_not() {
        let root=std::env::temp_dir().join(format!("rm-booktree-{}",std::process::id()));
        std::fs::create_dir_all(root.join("nested/deeper")).unwrap();
        std::fs::create_dir(root.join(".hidden")).unwrap();
        for path in ["one.epub","nested/deeper/two.EPUB",".hidden/no.epub"] {std::fs::write(root.join(path),b"test").unwrap();}
        std::os::unix::fs::symlink(root.join("nested"),root.join("linked")).unwrap();
        std::os::unix::fs::symlink(root.join("one.epub"),root.join("alias.epub")).unwrap();
        let tree=scan(&root).unwrap();
        assert_eq!(tree.directories.len(),3);assert_eq!(tree.books.len(),2);
        assert!(tree.books.contains(&root.join("nested/deeper/two.EPUB")));
        std::fs::remove_dir_all(root).unwrap();
    }
}

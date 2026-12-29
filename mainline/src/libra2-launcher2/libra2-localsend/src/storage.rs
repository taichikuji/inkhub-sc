//! Transfers never overwrite another file or expose a partial document.
use std::{
    ffi::CString,
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('.')
        && !name.ends_with([' ', '.'])
        && !name
            .chars()
            .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
}
pub fn available_bytes(folder: &Path) -> io::Result<u64> {
    let path = CString::new(folder.as_os_str().as_bytes())?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
}
pub fn checked_file(root: &Path, path: &Path) -> io::Result<PathBuf> {
    let root = root.canonicalize()?;
    let path = path.canonicalize()?;
    if !path.starts_with(root) || !path.is_file() {
        return Err(io::Error::other("Choose a file on your InkHub."));
    }
    Ok(path)
}
/// A partial has no document extension and is removed on cancellation or unwind.
pub struct Partial(pub PathBuf);
impl Drop for Partial {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub fn publish(staging: &Path, folder: &Path, name: &str) -> io::Result<PathBuf> {
    if !valid_name(name) {
        return Err(io::Error::other(
            "Unsupported file name. Send individual files with ordinary names.",
        ));
    }
    let source = CString::new(staging.as_os_str().as_bytes())?;
    for n in 0..10000 {
        let name = if n == 0 {
            name.to_owned()
        } else {
            let p = Path::new(name);
            let stem = p.file_stem().unwrap_or_default().to_string_lossy();
            match p.extension() {
                Some(ext) => format!("{stem} ({n}).{}", ext.to_string_lossy()),
                None => format!("{stem} ({n})"),
            }
        };
        let target = folder.join(name);
        let dest = CString::new(target.as_os_str().as_bytes())?;
        // Linux/vfat supports RENAME_NOREPLACE: the collision check and publication
        // are one filesystem operation, including when another writer races us.
        let result = unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                source.as_ptr(),
                libc::AT_FDCWD,
                dest.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        if result == 0 {
            return Ok(target);
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::AlreadyExists {
            return Err(e);
        }
    }
    Err(io::Error::other("Too many files with this name."))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_stay_in_the_inbox() {
        for name in [
            "",
            "..",
            "../book.epub",
            "folder/book",
            ".part",
            "book\\x",
            "a\0b",
            "a:",
            "a.",
        ] {
            assert!(!valid_name(name), "{name:?}");
        }
        assert!(valid_name("Alice’s Adventures.epub"));
    }
    #[test]
    fn publication_keeps_both_and_partial_is_cleaned() {
        let root = std::env::temp_dir().join(format!("localsend-store-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        fs::write(root.join("Book.epub"), b"old").unwrap();
        let partial = Partial(root.join(".inkhub-upload-test"));
        fs::write(&partial.0, b"new").unwrap();
        let final_path = publish(&partial.0, &root, "Book.epub").unwrap();
        assert_eq!(final_path.file_name().unwrap(), "Book (1).epub");
        assert_eq!(fs::read(root.join("Book.epub")).unwrap(), b"old");
        assert_eq!(fs::read(final_path).unwrap(), b"new");
        fs::write(&partial.0, b"incomplete").unwrap();
        drop(partial);
        assert!(!root.join(".inkhub-upload-test").exists());
        fs::remove_dir_all(root).unwrap();
    }
}

//! A session-owned folder or the normal Kobo card, with no silent fallback.
use std::path::PathBuf;
use libra2_ui::sysfs;

pub struct Storage { pub root: PathBuf, pub private: bool }
impl Storage {
    pub fn open() -> Self {
        Self::from_override(libra2_ui::platform::storage::AppRoots::from_env().files_root)
    }
    fn from_override(path: Option<PathBuf>) -> Self {
        match path {
            Some(root)=>Self {root,private:true},
            None=>Self {root:sysfs::BOOKS_MOUNT.into(),private:false},
        }
    }
    pub fn filter(&self, browser: &mut libra2_ui::browse::Browser) {
        if self.private && !browser.hidden {
            browser.entries.retain(|e|!e.is_dir || !e.name.ends_with(".sdr"));
            browser.page=browser.page.min(browser.pages().saturating_sub(1));
        }
    }
    pub fn available(&self) -> bool {
        if self.private {
            self.root.is_absolute() && self.root.parent().is_some() &&
                std::fs::symlink_metadata(&self.root).is_ok_and(|m|m.is_dir() && !m.file_type().is_symlink())
        } else {
            let mounts=std::fs::read_to_string("/proc/mounts").unwrap_or_default();
            sysfs::is_mounted(&mounts,sysfs::BOOKS_MOUNT)
        }
    }
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn explicit_missing_relative_or_filesystem_root_never_falls_back_to_card() {
        for path in ["/inkhub-no-such-test-folder","relative","/"] {
            let storage=Storage::from_override(Some(path.into()));
            assert!(storage.private); assert!(!storage.available());
            assert_eq!(storage.root,PathBuf::from(path));
        }
    }
    #[test] fn metadata_folders_are_hidden_until_explicitly_requested() {
        let storage=Storage::from_override(Some("/books".into()));
        let mut browser=libra2_ui::browse::Browser::new("/books".into(),true);
        let entry=|name: &str,is_dir|libra2_ui::files::Entry {name:name.into(),is_dir,size:0,mtime:0};
        browser.entries=vec![entry("book.sdr",true),entry("Novels",true),entry("book.epub",false)];
        storage.filter(&mut browser);assert_eq!(browser.entries.len(),2);
        browser.entries.push(entry("book.sdr",true));browser.hidden=true;
        storage.filter(&mut browser);assert_eq!(browser.entries.len(),3);
    }
    #[test] fn private_folder_accepts_directory_and_rejects_symlink() {
        let root=std::env::temp_dir().join(format!("files-storage-{}",std::process::id()));
        let link=root.with_extension("link");
        std::fs::create_dir(&root).unwrap();
        std::os::unix::fs::symlink(&root,&link).unwrap();
        assert!(Storage::from_override(Some(root.clone())).available());
        assert!(!Storage::from_override(Some(link.clone())).available());
        std::fs::remove_file(link).unwrap();std::fs::remove_dir(root).unwrap();
    }
}

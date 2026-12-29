//! Shared storage locations supplied by the session. This resolves names only:
//! consumers retain their mount, ownership and writeability checks.
use std::{ffi::OsString, path::{Path, PathBuf}};

pub const DATA_DIR_VAR: &str = "LIBRA2_DATA_DIR";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SharedStorage {
    pub preferences: Option<PathBuf>,
    pub notes: Option<PathBuf>,
    pub sync: Option<PathBuf>,
    pub reader_state: Option<PathBuf>,
    pub reader_data: OsString,
}
impl SharedStorage {
    pub fn from_env() -> Self { Self::read(|key| std::env::var_os(key)) }
    fn read(mut lookup: impl FnMut(&str) -> Option<OsString>) -> Self {
        Self {
            // Keep invalid preference overrides visible: the preference store
            // must reject them rather than silently writing to another root.
            preferences: lookup("LIBRA2_PREFS_DIR").map(PathBuf::from),
            notes: lookup("LIBRA2_NOTES_DIR").filter(|p| !p.is_empty()).map(PathBuf::from),
            sync: lookup("LIBRA2_SYNC_DIR").map(PathBuf::from),
            reader_state: lookup("LIBRA2_READER_STATE_DIR").map(PathBuf::from),
            reader_data: lookup(DATA_DIR_VAR).unwrap_or_default(),
        }
    }
    pub fn notes_dir(&self, fallback: &Path) -> PathBuf {
        self.notes.clone().unwrap_or_else(|| fallback.to_path_buf())
    }
    pub fn sync_dir(&self, fallback: &Path) -> PathBuf {
        self.sync.clone().unwrap_or_else(|| fallback.to_path_buf())
    }
    pub fn reader_state_dir(&self, fallback: &Path) -> PathBuf {
        self.reader_state.clone().unwrap_or_else(|| fallback.to_path_buf())
    }
}

/// The roots one application is given and no other, resolved by name only.
///
/// Each value is the session's override exactly as supplied, present even
/// when empty, which is what every consumer read before this existed; the
/// fallback is each app's historical Kobo location and is chosen by the app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppRoots {
    /// Files: the folder browsed, or the card when absent.
    pub files_root: Option<PathBuf>,
    /// Files: where installed app manifests are read from.
    pub files_apps: Option<PathBuf>,
    /// Files: the reader's durable data, for move journals.
    pub files_reader_data: Option<PathBuf>,
    /// Stats: the reader's durable records and its cache.
    pub stats_reader_data: Option<PathBuf>,
    pub stats_reader_cache: Option<PathBuf>,
    /// Listen: the audiobook library, its own state and its tools.
    pub audio_library: Option<PathBuf>,
    pub listen_state: Option<PathBuf>,
    pub listen_tools: Option<PathBuf>,
    /// Listen: the CA bundle curl verifies with. Its presence is meaningful
    /// on its own: an override that names a missing file is an error, not a
    /// fallback.
    pub ca_bundle: Option<PathBuf>,
    /// The launcher's directory of card apps.
    pub card_apps: Option<PathBuf>,
    /// The general state directory an app was started with.
    pub app_state: Option<PathBuf>,
}
impl AppRoots {
    pub fn from_env() -> Self { Self::read(|key| std::env::var_os(key)) }
    fn read(mut lookup: impl FnMut(&str) -> Option<OsString>) -> Self {
        let mut path = |key: &str| lookup(key).map(PathBuf::from);
        Self {
            files_root: path("LIBRA2_FILES_ROOT"),
            files_apps: path("LIBRA2_FILES_APPS"),
            files_reader_data: path("LIBRA2_FILES_READER_DATA"),
            stats_reader_data: path("LIBRA2_STATS_READER_DATA"),
            stats_reader_cache: path("LIBRA2_STATS_READER_CACHE"),
            audio_library: path("LIBRA2_AUDIO_DIR"),
            listen_state: path(DATA_DIR_VAR),
            listen_tools: path("LIBRA2_LISTEN_TOOLS"),
            ca_bundle: path("LIBRA2_LISTEN_CA_BUNDLE"),
            card_apps: path("LIBRA2_APPS_DIR"),
            app_state: path("LIBRA2_STATE_DIR"),
        }
    }
    pub fn stats_reader_data(&self, fallback: impl FnOnce() -> PathBuf) -> PathBuf {
        self.stats_reader_data.clone().unwrap_or_else(fallback)
    }
    pub fn stats_reader_cache(&self, fallback: &Path) -> PathBuf {
        self.stats_reader_cache.clone().unwrap_or_else(|| fallback.to_path_buf())
    }
    pub fn audio_library(&self, fallback: &Path) -> PathBuf {
        self.audio_library.clone().unwrap_or_else(|| fallback.to_path_buf())
    }
    pub fn listen_state(&self, fallback: &Path) -> PathBuf {
        self.listen_state.clone().unwrap_or_else(|| fallback.to_path_buf())
    }
    pub fn listen_tools(&self, fallback: &Path) -> PathBuf {
        self.listen_tools.clone().unwrap_or_else(|| fallback.to_path_buf())
    }
    pub fn ca_bundle(&self, fallback: &Path) -> PathBuf {
        self.ca_bundle.clone().unwrap_or_else(|| fallback.to_path_buf())
    }
    pub fn card_apps(&self, fallback: &Path) -> PathBuf {
        self.card_apps.clone().unwrap_or_else(|| fallback.to_path_buf())
    }
    /// Where an app keeps its state while asleep: the session's state
    /// directory, or the directory the app itself chose.
    pub fn app_state(&self, own: &Path) -> PathBuf {
        self.app_state.clone().unwrap_or_else(|| own.to_path_buf())
    }
}

/// The private tree a port keeps all of InkHub's files in, or none on a board
/// that owns its storage. Only the board's policy decides; the override only
/// moves the tree.
pub fn port_root() -> Option<PathBuf> {
    port_root_for(crate::storage_policy().private_tree, std::env::var_os("INKHUB_REMARKABLE_ROOT"))
}
pub const PORT_ROOT_DEFAULT: &str = "/home/root/inkhub-dev";
fn port_root_for(private_tree: bool, over: Option<OsString>) -> Option<PathBuf> {
    private_tree.then(|| over.map(PathBuf::from).unwrap_or_else(|| PathBuf::from(PORT_ROOT_DEFAULT)))
}

/// Runtime coordination files are separate from persistent app storage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimePaths {
    pub run: PathBuf,
    pub sync: PathBuf,
    pub run_fallback_used: bool,
}
impl RuntimePaths {
    pub fn from_env() -> Self {
        Self::resolve(std::env::var("LIBRA2_RUN_DIR").ok().as_deref(),
            std::env::var("LIBRA2_SYNC_RUN_DIR").ok().as_deref(), Path::new("/run").is_dir())
    }
    fn resolve(run: Option<&str>, sync: Option<&str>, has_run: bool) -> Self {
        let base=Path::new(if has_run { "/run" } else { "/var/run" });
        Self {
            run: run.map(PathBuf::from).unwrap_or_else(|| base.to_path_buf()),
            // Sync historically has its own override, independent of RUN_DIR.
            sync: sync.filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| base.join("libra2-sync")),
            run_fallback_used: run.is_none() && !has_run,
        }
    }
}

#[cfg(test)] mod tests {
    use super::*;
    fn paths(values: &[(&str, &str)]) -> SharedStorage {
        SharedStorage::read(|key| values.iter().find(|(k,_)| *k==key).map(|(_,v)| (*v).into()))
    }
    #[test] fn runtime_roots_follow_existing_override_and_fallback_rules() {
        let p=RuntimePaths::resolve(None,None,true);
        assert_eq!(p.run,Path::new("/run"));
        assert_eq!(p.sync,Path::new("/run/libra2-sync"));
        assert!(!p.run_fallback_used);
        let p=RuntimePaths::resolve(None,None,false);
        assert_eq!(p.run,Path::new("/var/run"));
        assert_eq!(p.sync,Path::new("/var/run/libra2-sync"));
        assert!(p.run_fallback_used);
    }
    #[test] fn sync_override_does_not_follow_the_general_run_override() {
        let p=RuntimePaths::resolve(Some("/private/run"),None,true);
        assert_eq!(p.run,Path::new("/private/run"));
        assert_eq!(p.sync,Path::new("/run/libra2-sync"));
        let p=RuntimePaths::resolve(Some(""),Some(""),false);
        assert_eq!(p.run,PathBuf::new());
        assert!(!p.run_fallback_used);
        assert_eq!(p.sync,Path::new("/var/run/libra2-sync"));
        let p=RuntimePaths::resolve(None,Some("/sync-run"),true);
        assert_eq!(p.sync,Path::new("/sync-run"));
    }
    #[test] fn absent_overrides_keep_existing_card_and_cache_locations() {
        let p=SharedStorage::default();
        assert_eq!(p.notes_dir(Path::new("/mnt/onboard/libra2-linux/notes")), Path::new("/mnt/onboard/libra2-linux/notes"));
        assert_eq!(p.sync_dir(Path::new("/card/launcher")), Path::new("/card/launcher"));
        assert_eq!(p.reader_state_dir(Path::new("/var/lib/libra2/reader")), Path::new("/var/lib/libra2/reader"));
        assert!(p.preferences.is_none());
        assert!(p.reader_data.is_empty());
    }
    #[test] fn port_roots_do_not_get_rewritten_to_kobo_paths() {
        let p=paths(&[("LIBRA2_PREFS_DIR","/home/root/inkhub-dev/preferences"),
            ("LIBRA2_NOTES_DIR","/home/root/inkhub-dev/notes"),
            ("LIBRA2_SYNC_DIR","/home/root/inkhub-dev/sync"),
            ("LIBRA2_READER_STATE_DIR","/home/root/inkhub-dev/cache"),
            (DATA_DIR_VAR,"/home/root/inkhub-dev/data")]);
        let fallback=Path::new("/unused");
        assert_eq!(p.preferences.as_deref(),Some(Path::new("/home/root/inkhub-dev/preferences")));
        assert_eq!(p.notes_dir(fallback),Path::new("/home/root/inkhub-dev/notes"));
        assert_eq!(p.sync_dir(fallback),Path::new("/home/root/inkhub-dev/sync"));
        assert_eq!(p.reader_state_dir(fallback),Path::new("/home/root/inkhub-dev/cache"));
        assert_eq!(p.reader_data,OsString::from("/home/root/inkhub-dev/data"));
    }
    #[test] fn empty_values_preserve_each_existing_consumers_rule() {
        let p=paths(&[("LIBRA2_PREFS_DIR",""),("LIBRA2_NOTES_DIR",""),("LIBRA2_SYNC_DIR",""),("LIBRA2_READER_STATE_DIR",""),(DATA_DIR_VAR,"")]);
        assert_eq!(p.preferences,Some(PathBuf::new()));
        assert_eq!(p.notes,None);
        assert_eq!(p.sync,Some(PathBuf::new()));
        assert_eq!(p.reader_state,Some(PathBuf::new()));
        assert!(p.reader_data.is_empty());
    }
    #[test] fn invalid_preference_root_remains_visible_for_write_rejection() {
        let p=paths(&[("LIBRA2_PREFS_DIR","relative/preferences")]);
        assert_eq!(p.preferences.as_deref(),Some(Path::new("relative/preferences")));
        assert!(!p.preferences.unwrap().is_absolute());
    }
    #[test] fn data_and_cache_overrides_are_independent() {
        let p=paths(&[(DATA_DIR_VAR,"/durable"),("LIBRA2_READER_STATE_DIR","/cache")]);
        assert_eq!(p.reader_data,OsString::from("/durable"));
        assert_eq!(p.reader_state_dir(Path::new("/fallback")),Path::new("/cache"));
    }
    fn roots(values: &[(&str, &str)]) -> AppRoots {
        AppRoots::read(|key| values.iter().find(|(k,_)| *k==key).map(|(_,v)| (*v).into()))
    }
    #[test] fn app_roots_fall_back_to_each_apps_own_kobo_location() {
        let r=AppRoots::default();
        assert_eq!(r.files_root, None);
        assert_eq!(r.files_apps, None);
        assert_eq!(r.files_reader_data, None);
        assert_eq!(r.stats_reader_data(|| PathBuf::from("/mnt/onboard/libra2-linux/data/reader")), Path::new("/mnt/onboard/libra2-linux/data/reader"));
        assert_eq!(r.stats_reader_cache(Path::new("/var/lib/libra2/reader")), Path::new("/var/lib/libra2/reader"));
        assert_eq!(r.audio_library(Path::new("/mnt/onboard/audiobooks")), Path::new("/mnt/onboard/audiobooks"));
        assert_eq!(r.listen_state(Path::new("/mnt/onboard/libra2-linux/data/listen")), Path::new("/mnt/onboard/libra2-linux/data/listen"));
        assert_eq!(r.listen_tools(Path::new("/apps-user/listen/audio")), Path::new("/apps-user/listen/audio"));
        assert_eq!(r.ca_bundle(Path::new("/etc/ssl/certs/ca-certificates.crt")), Path::new("/etc/ssl/certs/ca-certificates.crt"));
        assert_eq!(r.card_apps(Path::new("/mnt/onboard/libra2-linux/apps")), Path::new("/mnt/onboard/libra2-linux/apps"));
        assert_eq!(r.app_state(Path::new("/mnt/onboard/libra2-linux/data/listen")), Path::new("/mnt/onboard/libra2-linux/data/listen"));
    }
    #[test] fn a_supervised_session_hands_each_app_its_own_roots() {
        let root=Path::new("/home/root/inkhub-dev");
        let r=roots(&[("LIBRA2_FILES_ROOT","/home/root/inkhub-dev/books"),("LIBRA2_FILES_APPS","/home/root/inkhub-dev/app-manifests"),
            ("LIBRA2_FILES_READER_DATA","/home/root/inkhub-dev/data"),("LIBRA2_STATS_READER_DATA","/home/root/inkhub-dev/data"),
            ("LIBRA2_STATS_READER_CACHE","/home/root/inkhub-dev/cache"),("LIBRA2_AUDIO_DIR","/home/root/inkhub-dev/audiobooks"),
            (DATA_DIR_VAR,"/home/root/inkhub-dev/data/apps/libra2-listen"),("LIBRA2_LISTEN_TOOLS","/home/root/inkhub-dev/apps/libra2-listen/tools"),
            ("LIBRA2_LISTEN_CA_BUNDLE","/home/root/inkhub-dev/ca.crt"),("LIBRA2_APPS_DIR","/home/root/inkhub-dev/apps"),("LIBRA2_STATE_DIR","/home/root/inkhub-dev/cache")]);
        assert_eq!(r.files_root.as_deref(), Some(root.join("books").as_path()));
        assert_eq!(r.files_apps.as_deref(), Some(root.join("app-manifests").as_path()));
        assert_eq!(r.files_reader_data.as_deref(), Some(root.join("data").as_path()));
        assert_eq!(r.stats_reader_data(|| unreachable!()), root.join("data"));
        assert_eq!(r.stats_reader_cache(Path::new("/x")), root.join("cache"));
        assert_eq!(r.audio_library(Path::new("/x")), root.join("audiobooks"));
        assert_eq!(r.listen_state(Path::new("/x")), root.join("data/apps/libra2-listen"));
        assert_eq!(r.listen_tools(Path::new("/x")), root.join("apps/libra2-listen/tools"));
        assert_eq!(r.ca_bundle(Path::new("/x")), root.join("ca.crt"));
        assert!(r.ca_bundle.is_some(), "a named bundle is an instruction, not a hint");
        assert_eq!(r.card_apps(Path::new("/x")), root.join("apps"));
        assert_eq!(r.app_state(Path::new("/x")), root.join("cache"));
    }
    #[test] fn an_empty_app_root_is_passed_through_as_it_always_was() {
        let r=roots(&[("LIBRA2_FILES_ROOT",""),("LIBRA2_AUDIO_DIR",""),("LIBRA2_STATE_DIR","")]);
        assert_eq!(r.files_root, Some(PathBuf::new()));
        assert_eq!(r.audio_library(Path::new("/fallback")), PathBuf::new());
        assert_eq!(r.app_state(Path::new("/own")), PathBuf::new());
    }
    #[test] fn only_a_private_tree_board_has_a_port_root() {
        assert_eq!(port_root_for(false, None), None);
        assert_eq!(port_root_for(false, Some("/home/root/elsewhere".into())), None, "an override cannot make Kobo a port");
        assert_eq!(port_root_for(true, None), Some(PathBuf::from(PORT_ROOT_DEFAULT)));
        assert_eq!(port_root_for(true, Some("/home/root/isolated-port".into())), Some(PathBuf::from("/home/root/isolated-port")));
    }
    #[cfg(unix)]
    #[test] fn non_utf8_storage_names_are_preserved() {
        use std::os::unix::ffi::OsStringExt;
        let raw=OsString::from_vec(b"/notes/\xff".to_vec());
        let p=SharedStorage::read(|_| Some(raw.clone()));
        assert_eq!(p.notes,Some(PathBuf::from(raw.clone())));
        assert_eq!(p.reader_data,raw);
    }
}

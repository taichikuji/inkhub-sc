//! Where the reader was, kept between two opens of the same book.
//!
//! One string per book: the engine's own xpointer, which is a path into the
//! document tree and therefore survives a reflow when a page number does not
//! (`docs/reader/round-2-binding.md` section 4). It is written on the way out
//! and read on the way in, and that is the whole of what round 3 persisted.
//!
//! # THE SECOND LINE, reader round 9
//!
//! Round 4 left the bars global - `bars=` in `reader.conf` is the LAST state
//! and not each book's own - and said what per book would cost: "a second key
//! in the position file, which is one bare xpointer today, and it is one small
//! change to store.rs when it is wanted" (`docs/reader/round-4-bars.md`
//! section 13). It is wanted, and this is that change.
//!
//! The shape is the one thing worth stating, because the argument against a
//! second key was that the file's whole value is that it cannot be misread.
//! **The FIRST LINE is the position and nothing else, exactly as it was.**
//! Every line after it is a flat `KEY=value` in this project's own idiom, and
//! a file with one line in it is byte for byte what round 3 wrote. So the
//! parser that reads the position reads one line and stops, and it cannot be
//! confused by a key it has never heard of.
//!
//! The half that is not free, stated rather than discovered: a `.pos` written
//! by this build and read by a build before it hands the WHOLE file to the
//! engine as an xpointer, which does not resolve, so that book opens at the
//! beginning. It costs a page position on a downgrade, on a file that a
//! `fastboot flash rootfs` destroys anyway (see below), and it is the price of
//! the brief naming this file rather than a fifth sidecar.
//! # Where the file goes, and the one thing to know about it
//!
//! **It is `LIBRA2_DATA_DIR` from reader round 11, and the paragraphs this one
//! replaces were wrong in a way nobody checked for eight rounds.** They said
//! this:
//!
//! > `/var/lib/libra2/reader/<sha256 of the book's path>.pos`, which is on p1
//! > and is therefore CACHE by the app contract's own rule ... Anything a
//! > reader would be upset to lose belongs on p3, and this round persists
//! > nothing of that kind: no bookmarks, no highlights, no settings.
//!
//! That was true of round 3, which kept one xpointer per book. It stopped
//! being true in round 5 (this book's typography), in round 6 and 7 (this
//! reader's own highlights and notes), in round 8 (the reading record) and in
//! round 9 (the per-book bars), and the sentence was never revisited. So every
//! `libra2-update install` - which writes a whole new p1 - threw a reader's
//! positions, highlights and notes away, and no part of the system considered
//! that an error, because by the contract's own rule it was not one. Build 368
//! is where it was noticed on the dev unit.
//!
//! **So the durable files live under `LIBRA2_DATA_DIR`**, which the launcher
//! sets to `/mnt/onboard/libra2-linux/reader` on p3 and sets ONLY when p3 is
//! mounted (`docs/apps.md` section 4). With no such variable this falls back to
//! `LIBRA2_STATE_DIR` and says so twice, loudly, which is exactly what
//! `mainline/apps/koreader/koreader-launch.sh` does with `KO_HOME`: a reader
//! whose notes are about to be thrown away by the next flash should be told,
//! and refusing to open a book because a partition is missing helps nobody.
//!
//! [`migrate`] carries what an earlier build left on p1 across, once.
//!
//! `LIBRA2_STATE_DIR` keeps exactly what it was written for: the two files of
//! the residency handshake (`libra2-ui/src/hold.rs`), which are about a running
//! process and mean nothing after a reboot, and `face-off.pgm`, which the
//! launcher pre-renders for a halt that reads it from p1 by an absolute path
//! (`mainline/rootfs/etc/init.d/S21libra2-splash`) and which is a re-render of
//! `cover.pgm` and therefore cache by nature.
//!
//! The p1 path is a constant here rather than `LIBRA2_STATE_DIR`, and the two
//! agree: the contract's variable is `/var/lib/libra2/<the app's directory
//! name>`, the app's directory is `reader`, so the launcher exports the very
//! path below. A constant is what makes a reader started by hand, by
//! tools/page-turn-probe.sh with no wrapper in front of it, keep its place in
//! the same file as one started from My Library, which is what a probe run
//! measuring the same book twice needs. `LIBRA2_READER_STATE_DIR` overrides it
//! for anyone who wants a run kept apart, and it moves the durable files with
//! it whenever there is no `LIBRA2_DATA_DIR` to answer first.
//!
//! # Why a failure here is never fatal
//!
//! A reader who cannot save their place should still be able to read the book
//! in front of them. Every path in this file says what went wrong on stderr,
//! which the launcher's log carries, and carries on. The one thing it does not
//! do is fail silently.

use std::path::{Path, PathBuf};

/// Where positions are kept. Overridable with `LIBRA2_READER_STATE_DIR`, which
/// is what lets a bench run keep its own.
pub const STATE_DIR: &str = "/var/lib/libra2/reader";

/// The longest position string this will read back.
///
/// An xpointer for a real book is a few dozen bytes
/// (`/body/DocFragment[2]/body/p[17]/text()[1].104`). This is not a limit on
/// anything a reader can reach: it is a bound on what a corrupted or foreign
/// file can make the engine try to resolve, and 4 KiB is two orders of
/// magnitude past the longest xpointer the test book produces.
const POSITION_MAX: usize = 4096;

/// The key the bars are kept under, on a line of their own after the position.
pub const BARS_KEY: &str = "bars";

/// The key this book's last relayout is kept under, in milliseconds, on a line
/// of its own after the position (round 58b item 3).
///
/// WHY IT IS IN THIS FILE. A quarter turn costs whatever the engine takes to
/// lay this book out again, and that is a fact about THIS BOOK and no other: a
/// novel is a fifth of a second and a four thousand page history is two and a
/// half seconds. The reader decides how many frames a turn is worth from it
/// (`turn::draws`), and it can only decide that if it remembers, so the number
/// goes where every other per book fact goes.
///
/// IT IS WRITTEN WITH THE POSITION AND NEVER ON ITS OWN. This file's own
/// modification time is what round 30 uses to answer "who moved last" between
/// two devices, so a write on every turn would make a reader who rotated their
/// device look like a reader who had read on.
///
/// It is a MEASUREMENT AND NOT A SETTING: nothing a reader can touch writes
/// it, a value that will not parse is ignored, and the worst a stale one can
/// do is cost one turn an answering frame it did not need or leave one turn
/// without the frame it did.
pub const RELAYOUT_KEY: &str = "relayout";

/// Where the engine keeps its own document cache, under the state directory
/// (round 38).
///
/// UNDER THE STATE DIRECTORY AND NOT ON THE CARD, and `docs/apps.md` section 4
/// settles it in one line: this is the definition of cache. Every byte in here
/// is a parsed DOM and a laid out page list that the engine can make again out
/// of a book that has not changed, so an update that rewrites p1 costs the
/// next open of each book its speed and costs nobody a note, a position or a
/// picture. It is also the only place it COULD go: a class 4 card is where the
/// slow read this exists to remove comes from, and p1 has room.
///
/// A DIRECTORY OF ITS OWN under the state directory rather than the state
/// directory itself, because the engine owns what is in here: it writes an
/// index (`cr3cache.inx`) and one `.cr3` a book, and
/// `ldomDocCacheImpl::removeExtraFiles` DELETES anything ending in `.cr3` that
/// its index does not name. Pointing it at the directory holding `cover.pgm`
/// and the plates would be handing it a directory it is entitled to tidy.
pub const DOC_CACHE_DIR: &str = "doccache";

/// The engine's document cache directory, given the state directory.
pub fn doc_cache_dir(state: &Path) -> PathBuf {
    state.join(DOC_CACHE_DIR)
}

/// The state directory in force.
pub fn state_dir() -> PathBuf {
    crate::platform::storage::SharedStorage::from_env().reader_state_dir(Path::new(STATE_DIR))
}

/// The contract's durable directory, handed over ONLY when p3 is mounted.
pub const DATA_DIR_VAR: &str = crate::platform::storage::DATA_DIR_VAR;

/// The marker that makes [`migrate`] happen exactly once.
///
/// `koreader-launch.sh`'s own name for its own marker, deliberately: two apps
/// carrying a p1 library across to the same partition should leave the same
/// kind of file behind, so somebody reading the card can tell what both are.
pub const MIGRATED: &str = ".libra2-migrated";

/// Is there a durable directory at all?
pub fn durable() -> bool {
    !env_data_dir().is_empty()
}

/// What the environment says, with no interpretation on top of it.
///
/// Split out from [`resolve`] so that the RULE can be walked by a test and the
/// environment read once at the edge: `std::env::set_var` is process-wide, and
/// a suite that set a variable to check a rule would be a suite whose tests
/// could not run beside each other.
fn env_data_dir() -> std::ffi::OsString {
    crate::platform::storage::SharedStorage::from_env().reader_data
}

/// The rule, on its own: the data directory when there is one, else p1.
///
/// An EMPTY value is read as no value: an app started by hand with the
/// variable exported blank should get the fallback and the two warnings, not a
/// notes file at the filesystem root.
pub fn resolve(data: &std::ffi::OsStr, state: &Path) -> PathBuf {
    if data.is_empty() {
        return state.to_path_buf();
    }
    PathBuf::from(data)
}

/// Where everything a reader would be upset to lose goes.
///
/// `LIBRA2_DATA_DIR` when the launcher set one, which it does only with p3
/// mounted, and the state directory otherwise.
pub fn data_dir() -> PathBuf {
    resolve(&env_data_dir(), &state_dir())
}

/// The two lines a fallback to p1 is worth, or none at all.
///
/// The pair `koreader-launch.sh` says when `/mnt/onboard` is not mounted, in
/// the same two shapes and in the same order, because it is the same loss for
/// the same reason and a reader reading a log should meet one dialect of it
/// rather than two. They are returned rather than printed so that the caller
/// decides where a warning goes and so that a test can read them.
pub fn fallback_warnings() -> Vec<String> {
    warnings_for(&env_data_dir(), &state_dir())
}

pub fn warnings_for(data: &std::ffi::OsStr, state: &Path) -> Vec<String> {
    if !data.is_empty() {
        return Vec::new();
    }
    vec![
        format!(
            "WARNING: {DATA_DIR_VAR} is not set, so this book's position, notes and \
             settings fall back to {} on p1",
            state.display()
        ),
        "WARNING: positions, highlights, notes and settings kept there are LOST on the \
         next p1 flash"
            .to_string(),
    ]
}

/// Is this the name of a file the reader must not lose?
///
/// AN ALLOWLIST AND NOT A DENYLIST, which is the whole safety of [`migrate`].
/// The state directory holds four other things - the two handshake files,
/// `face-off.pgm` and whatever a half-finished atomic write left behind - and
/// a rule that carried everything except a list of exceptions would carry the
/// next thing anybody puts there without being asked.
pub fn is_durable_name(name: &str) -> bool {
    // ROUND 21'S RECORD IS MATCHED ON THE WHOLE SUFFIX and not on the
    // extension, which is the rule `.thumb.pgm` was written for and which the
    // three pgm files in this pair of directories still need: the extension
    // after the last dot is `pgm` for a plate, for `cover.pgm` and for
    // `face-off.pgm`, and none of those three is durable.
    if name.ends_with(".home") {
        return true;
    }
    if let Some((_, ext)) = name.rsplit_once('.') {
        if matches!(ext, "pos" | "type" | "read" | "sync") || ext == crate::notes::EXT {
            return true;
        }
    }
    // ROUND 37 TOOK TWO NAMES OUT OF THIS LIST: `cover.pgm` and
    // `<sha>.thumb.pgm`. Both are pictures the engine can make again out of a
    // book that has not changed, which is the definition of cache in
    // `docs/apps.md` section 4, and both moved to p1 with `face-off.pgm`.
    // [`migrate_cache`] is the carry that takes an earlier build's copies off
    // the card, in the opposite direction to this one.
    name == crate::conf::FILE || name == crate::readerface::FACE_FILE
}

/// Carry an earlier build's files off p1 and onto the card, once.
///
/// COPIED RATHER THAN MOVED, AND THE ORIGINAL IS LEFT WHERE IT IS. This runs
/// on a device that already holds the only copy of somebody's notes, so the one
/// unacceptable outcome is a half-finished move - and `migrate_state` in
/// `mainline/apps/koreader/koreader-launch.sh`, which this is written to
/// match, says the same thing at the same length. p1 is rebuilt by the next
/// update in any case, so what is left behind costs a partition that is about
/// to be replaced and buys a copy that cannot be lost mid-carry.
///
/// NOTHING IS EVER OVERWRITTEN. A file already in the data directory is the
/// newer one by construction - this build writes only there - so a p1 file of
/// the same name is a leftover from before the move and must not win.
///
/// `face-off.pgm` is NOT carried: it stays on p1 because `S21libra2-splash`
/// reads it there at halt, and it is a re-render of `cover.pgm` in any case.
/// The two handshake files are not carried either; they are about a process
/// that is no longer running.
///
/// Returns what happened, one sentence at a time, for the caller to log.
pub fn migrate(old: &Path, new: &Path) -> Vec<String> {
    let mut said = Vec::new();
    if old == new {
        return said;
    }
    let marker = new.join(MIGRATED);
    if marker.exists() {
        return said;
    }
    if let Err(e) = std::fs::create_dir_all(new) {
        said.push(format!("cannot make {}: {e}, so nothing was carried across", new.display()));
        return said;
    }
    let entries = match std::fs::read_dir(old) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // Nothing to carry is a finished migration, and it is marked so
            // that the next open does not read the directory again.
            let _ = std::fs::write(&marker, MARKER_BODY);
            return said;
        }
        Err(e) => {
            said.push(format!("cannot read {}: {e}, so nothing was carried across", old.display()));
            return said;
        }
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !is_durable_name(&name) {
            continue;
        }
        if !entry.path().is_file() {
            continue;
        }
        names.push(name);
    }
    names.sort();
    let mut carried = 0usize;
    for name in &names {
        let to = new.join(name);
        if to.exists() {
            continue;
        }
        match std::fs::copy(old.join(name), &to) {
            Ok(_) => carried += 1,
            Err(e) => said.push(format!(
                "could not carry {name} across: {e}. It stays at {}",
                old.display()
            )),
        }
    }
    if let Err(e) = std::fs::write(&marker, MARKER_BODY) {
        said.push(format!(
            "carried {carried} file(s) but could not write {}: {e}. The next open will \
             look again, which costs a directory read and overwrites nothing.",
            marker.display()
        ));
    }
    if carried > 0 {
        said.push(format!(
            "carried {carried} file(s) of reading state from {} to {}",
            old.display(),
            new.display()
        ));
        said.push(format!(
            "the originals were left at {} on purpose; nothing was deleted",
            old.display()
        ));
    }
    said
}

/// What goes in the marker, because somebody will open it on a computer.
const MARKER_BODY: &str = "# libra2-linux reader: the reading state on p1 has been carried\n\
                           # across to this directory once. Delete this file to look again.\n";

/// The marker that makes [`migrate_cache`] happen exactly once, and it lives
/// in the DATA directory on the card.
///
/// On the card and not in the cache, deliberately: what it records is that the
/// card has been cleared of pictures, and a marker on p1 would be thrown away
/// by the flash that has just thrown the pictures away too - so the next open
/// would read the card again for files that are not there.
pub const CACHED: &str = ".libra2-cached";

const CACHED_BODY: &str = "# libra2-linux reader: the covers and thumbnails an earlier build\n\
                           # kept on this card have been moved to the cache on p1, where\n\
                           # pictures the engine can make again belong. Delete this file to\n\
                           # look again.\n";

/// Is this the name of a picture that belongs in the cache rather than on the
/// card (round 37)?
///
/// AN ALLOWLIST AND NOT A DENYLIST, for [`is_durable_name`]'s reason and with
/// the same consequence: exactly two names travel, and neither of them is
/// `face-off.pgm` - which is already on p1 and has never been anywhere else.
pub fn is_cache_name(name: &str) -> bool {
    name.ends_with(".thumb.pgm") || name == crate::readerface::COVER_FILE
}

/// Carry the pictures an earlier build left on the card into the cache, once.
///
/// The opposite direction to [`migrate`], and the same four rules: an
/// allowlist, never over a file that is already there, once, and loud.
///
/// **AND THE ORIGINAL IS REMOVED, which [`migrate`] does not do.** The reason
/// the other carry leaves its originals is that it is moving the only copy of
/// somebody's notes off a partition that is about to be replaced, so a
/// half-finished move is the one unacceptable outcome. Nothing of that holds
/// here. These are pictures the engine can make again out of a book that has
/// not changed, the partition they are being taken off is the DURABLE one, and
/// what "leave them behind" would mean is 1.5 MB plus 87 kB a book of dead
/// weight on a reader's card for ever, that nothing will ever read or clean
/// up. A copy that lands and then fails to delete costs one file; a copy that
/// fails outright leaves the picture where it was and the next open renders it
/// again. Both are cheap, and both say so in the log.
///
/// Returns what happened, one sentence at a time, for the caller to log.
pub fn migrate_cache(data: &Path, cache: &Path) -> Vec<String> {
    let mut said = Vec::new();
    if data == cache {
        return said;
    }
    let marker = data.join(CACHED);
    if marker.exists() {
        return said;
    }
    let entries = match std::fs::read_dir(data) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // No card, so nothing to carry and nothing to mark: the marker
            // belongs on the card and there is no card to put it on.
            return said;
        }
        Err(e) => {
            said.push(format!("cannot read {}: {e}, so no picture was moved to the cache", data.display()));
            return said;
        }
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !is_cache_name(&name) {
            continue;
        }
        if !entry.path().is_file() {
            continue;
        }
        names.push(name);
    }
    names.sort();
    if !names.is_empty() {
        if let Err(e) = std::fs::create_dir_all(cache) {
            said.push(format!("cannot make {}: {e}, so no picture was moved to the cache", cache.display()));
            return said;
        }
    }
    let mut moved = 0usize;
    for name in &names {
        let from = data.join(name);
        let to = cache.join(name);
        if !to.exists() {
            if let Err(e) = std::fs::copy(&from, &to) {
                said.push(format!(
                    "could not move {name} into the cache: {e}. It stays at {} and costs \
                     nothing but the space it is in",
                    data.display()
                ));
                continue;
            }
        }
        match std::fs::remove_file(&from) {
            Ok(()) => moved += 1,
            Err(e) => said.push(format!(
                "{name} is in the cache now but {} could not be removed: {e}",
                from.display()
            )),
        }
    }
    if let Err(e) = std::fs::write(&marker, CACHED_BODY) {
        said.push(format!(
            "moved {moved} picture(s) but could not write {}: {e}. The next open will \
             look again, which costs a directory read and moves nothing twice.",
            marker.display()
        ));
    }
    if moved > 0 {
        said.push(format!(
            "moved {moved} cover(s) and thumbnail(s) from {} into the cache at {}",
            data.display(),
            cache.display()
        ));
    }
    said
}

/// The digest a book's two files are named after.
///
/// The book's path is hashed rather than escaped: see `libra2-ui/src/sha256.rs`
/// for why. The bytes hashed are the path's own, not a lossy string, so two
/// paths that differ in a byte a `String` would have replaced still get two
/// files.
pub fn digest_of(book: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    crate::sha256::hex(book.as_os_str().as_bytes())
}

/// The file this book's position lives in.
pub fn file_for(book: &Path) -> PathBuf {
    file_for_in(&data_dir(), book)
}

pub fn file_for_in(dir: &Path, book: &Path) -> PathBuf {
    dir.join(format!("{}.pos", digest_of(book)))
}

/// THE SIDECAR, reader round 5: this book's own typography, beside its
/// position and named after the same digest.
///
/// A second file rather than a second line in the `.pos`, and the reason is
/// what that file is: one bare xpointer, written on every close and read on
/// every open, whose whole value is that it cannot be misread. Adding keys to
/// it would make an old build's reader see a position with a settings record
/// stuck on the end of it. A file per concern, both CACHE class, both removed
/// together when a book goes.
pub fn typography_file_for(book: &Path) -> PathBuf {
    typography_file_for_in(&data_dir(), book)
}

pub fn typography_file_for_in(dir: &Path, book: &Path) -> PathBuf {
    dir.join(format!("{}.type", digest_of(book)))
}

/// THE THIRD SIDECAR, reader round 6: this book's annotations, beside its
/// position and its typography and named after the same digest.
///
/// A file per concern, for `typography_file_for`'s reason, and this one is the
/// clearest case of it: the `.pos` is one line the reader writes on every
/// close, the `.type` is a handful of settings, and this is a reader's own
/// words. `libra2-ui/src/notes.rs` owns the format and the parser; this file owns
/// only where it goes.
pub fn notes_file_for(book: &Path) -> PathBuf {
    notes_file_for_in(&data_dir(), book)
}

pub fn notes_file_for_in(dir: &Path, book: &Path) -> PathBuf {
    dir.join(format!("{}.{}", digest_of(book), crate::notes::EXT))
}

/// THE FOURTH SIDECAR, reader round 8: this book's own reading-speed record.
///
/// A file per concern again, and this one earns it twice over: the record is
/// written on the way out of every session and the `.pos` is one bare xpointer
/// whose whole value is that it cannot be misread.
///
/// The record is what `Time remaining` divides and what the statistics sheet's
/// per-book block reads. Its device-wide sum is five keys in `reader.conf`,
/// beside the settings; `libra2-ui/src/speed.rs` owns what a second of reading is.
pub fn speed_file_for(book: &Path) -> PathBuf {
    speed_file_for_in(&data_dir(), book)
}

/// THE FIFTH AND SIXTH SIDECARS, round 21: what Home's row needs to draw this
/// book without opening it.
///
/// `<sha>.home` is `face::Facts` - path, title, author, percent - in exactly
/// the shape `face.conf` has, and `<sha>.thumb.pgm` is the 256 by 339 plate
/// stock's own Home draws. They are a PAIR and they are per book, which is
/// the difference from `face.conf` and `cover.pgm`: those two describe the
/// last book and are overwritten by the next one, and Home shows four.
///
/// The launcher lists them by modification time and never computes a digest
/// of its own: the stem of the file IS the key, so a `.home`, its `.thumb.pgm`
/// and its `.read` are found by string and the sha256 stays in one program.
pub fn home_file_for(book: &Path) -> PathBuf {
    home_file_for_in(&data_dir(), book)
}

pub fn home_file_for_in(dir: &Path, book: &Path) -> PathBuf {
    dir.join(format!("{}.home", digest_of(book)))
}

/// Where this book's plate lives, and it is the CACHE since round 37.
///
/// 87 kB a book, and it is a picture the engine can make again out of a book
/// that has not changed, which is exactly what `docs/apps.md` section 4 says
/// p1 is for. Its RECORD stays on the card, because a `.home` is the only
/// thing that says the reader ever opened that book. A flash therefore costs
/// Home's row its jackets and not its books, and each one comes back the next
/// time its book is opened.
pub fn thumb_file_for(book: &Path) -> PathBuf {
    thumb_file_for_in(&state_dir(), book)
}

pub fn thumb_file_for_in(dir: &Path, book: &Path) -> PathBuf {
    dir.join(format!("{}.thumb.pgm", digest_of(book)))
}

/// Write this book's two Home records: the facts on the card, the plate in the
/// cache.
///
/// The facts are written at exactly the two moments `face.conf` is written -
/// every open and every park, and the way out is a park that ends - so the row
/// and the sleeping face can never disagree about which book was last read.
/// The PLATE is written once per book, ever (round 37): `face::Cover::Kept` is
/// what the way out passes, and it leaves the picture where it is.
pub fn save_home(book: &Path, facts: &crate::readerface::Facts, cover: crate::readerface::Cover<'_>) {
    save_home_in(&data_dir(), &state_dir(), book, facts, cover);
}

pub fn save_home_in(
    dir: &Path,
    cache: &Path,
    book: &Path,
    facts: &crate::readerface::Facts,
    cover: crate::readerface::Cover<'_>,
) {
    for line in crate::readerface::write_home(
        &home_file_for_in(dir, book),
        &thumb_file_for_in(cache, book),
        facts,
        cover,
    ) {
        say!("libra2-reader: {line}");
    }
}

pub fn speed_file_for_in(dir: &Path, book: &Path) -> PathBuf {
    dir.join(format!("{}.read", digest_of(book)))
}

/// This book's own reading-speed record, or an empty one.
///
/// An absent file IS an empty record and is not a failure: it is what every
/// book that has never been read has, and an empty record falls through to the
/// device's (`speed::Speed::over`). Anything else that goes wrong says so and
/// gives the same answer, because a reader who cannot read a statistics file
/// should still get their book.
pub fn load_speed(book: &Path) -> crate::speed::Speed {
    load_speed_in(&data_dir(), book)
}

pub fn load_speed_in(dir: &Path, book: &Path) -> crate::speed::Speed {
    let path = speed_file_for_in(dir, book);
    let mut s = crate::speed::Speed::default();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return s,
        Err(e) => {
            say!(
                "libra2-reader: cannot read {}: {e}. This book opens with no reading record \
                 of its own.",
                path.display()
            );
            return s;
        }
    };
    for (k, v) in crate::conf::pairs(&text) {
        let n = v.trim().parse::<u64>().unwrap_or(0);
        match k.as_str() {
            "pages" => s.pages = n,
            "seconds" => s.seconds = n,
            "sessions" => s.sessions = n,
            "finished" => s.finished = v.trim() == "yes",
            other => say!(
                "libra2-reader: {}: {other}= is not a key this build knows - ignored",
                path.display()
            ),
        }
    }
    s
}

/// Keep this book's reading-speed record.
///
/// Written whole and renamed into place, exactly as the other three are. A
/// record with nothing in it writes NO FILE and removes a stale one, which is
/// `save_typography`'s own rule: a book that has been read for four seconds
/// should follow the device rather than carry a file that says nothing.
pub fn save_speed(book: &Path, s: &crate::speed::Speed) {
    save_speed_in(&data_dir(), book, s);
}

pub fn save_speed_in(dir: &Path, book: &Path, s: &crate::speed::Speed) {
    let path = speed_file_for_in(dir, book);
    if s.pages == 0 && s.seconds == 0 && !s.finished {
        let _ = std::fs::remove_file(&path);
        return;
    }
    if let Err(e) = std::fs::create_dir_all(dir) {
        say!(
            "libra2-reader: cannot make {}: {e}. This book's reading record will not be \
             remembered.",
            dir.display()
        );
        return;
    }
    let body = format!(
        "# libra2-linux reader: this book's own reading record.\n\
         # pages and seconds are what Time remaining divides; a gap between two\n\
         # turns longer than five minutes counts as five, because a book left\n\
         # open is not being read. Delete this file to start it again.\n\
         pages={}\n\
         seconds={}\n\
         sessions={}\n\
         finished={}\n",
        s.pages,
        s.seconds,
        s.sessions,
        if s.finished { "yes" } else { "no" }
    );
    let temp = path.with_extension("read.new");
    if let Err(e) = std::fs::write(&temp, body.as_bytes()) {
        say!("libra2-reader: cannot write {}: {e}", temp.display());
        return;
    }
    if let Err(e) = std::fs::rename(&temp, &path) {
        say!("libra2-reader: cannot put {} in place: {e}", path.display());
        let _ = std::fs::remove_file(&temp);
    }
}

// ------------------------------------------------------- the sitting record

/// Where the sittings are kept: one file for the device, beside `reader.conf`.
///
/// NOT per book, and that is the whole shape of it. Home's Reading Stats card
/// asks what this DEVICE has read this week, and a walk of every `<sha>.read`
/// on the card to answer it would be a readdir and a parse per book on the way
/// into a home screen. One append a sitting, one read a card.
pub fn sessions_path_in(dir: &Path) -> PathBuf {
    dir.join(crate::speed::SESSIONS_FILE)
}

/// Every sitting this device has recorded, oldest first.
///
/// An absent file IS an empty record: it is what a device that has never
/// finished a sitting has, and what a device that upgraded into this build
/// this morning has. Anything else that goes wrong says so and gives the same
/// answer, because a reader who cannot read a statistics file should still get
/// their home screen.
pub fn load_sessions_in(dir: &Path) -> Vec<crate::speed::Session> {
    let path = sessions_path_in(dir);
    match std::fs::read_to_string(&path) {
        Ok(text) => crate::speed::parse_sessions(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            say!(
                "libra2-reader: cannot read {}: {e}. This device's reading record is not \
                 lost, only unread here.",
                path.display()
            );
            Vec::new()
        }
    }
}

/// Add one sitting to the record.
///
/// APPENDED AND NEVER REWRITTEN, which is the one thing this file does
/// differently from every other file this reader keeps. The others are written
/// whole and renamed into place so that a power cut leaves the old file or the
/// new one; this one is a log, and rewriting a year of sittings to add a line
/// to the end would be a year of sittings to lose. An interrupted append costs
/// the line being written, which `speed::parse_sessions` steps over.
///
/// A sitting that read nothing is not recorded, which is `end_session`'s rule
/// and the same one: a reader who opened a book to look at the cover has not
/// read.
pub fn append_session(s: &crate::speed::Session) {
    append_session_in(&data_dir(), s);
}

/// How big `sessions.read` may get before the oldest sittings are let go.
///
/// 64 KB is years: a line is about twenty bytes and a sitting is a sitting, so
/// this is somewhere past three thousand of them. The bound is not here
/// because the file is big, it is here because it was the last reader-owned
/// file on the card with no bound at all, and "years" is a number where
/// "forever" was not.
pub const SESSIONS_MAX_BYTES: u64 = 65536;

/// Let the oldest sittings go, once the record has passed the bound.
///
/// THE NEWEST HALF SURVIVES, not the newest line, because pruning to the bound
/// itself would prune again on the very next sitting and rewrite the whole
/// file every time. Cutting to half means the rewrite happens once every few
/// thousand sittings, which on this card is once every few years.
///
/// A line is a line and nothing here parses one: the cut is moved forward to
/// the first newline so the file never opens mid-line, and `speed::parse_sessions`
/// steps over whatever it does not recognise anyway. The header comment goes
/// with the oldest lines, which is what it is: the oldest line in the file.
///
/// Written whole to a sibling and renamed, the same as every other file this
/// reader keeps and for the same reason: a power cut in the middle leaves
/// either the long record or the short one, never half of either.
fn prune_sessions(path: &Path) {
    let Ok(meta) = std::fs::metadata(path) else {
        // No file is not a file to prune. Everything else about it is the
        // append's business, not this function's.
        return;
    };
    if meta.len() <= SESSIONS_MAX_BYTES {
        return;
    }
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            say!(
                "libra2-reader: cannot read {} to shorten it: {e}. It keeps growing.",
                path.display()
            );
            return;
        }
    };
    let keep = (SESSIONS_MAX_BYTES / 2) as usize;
    let bytes = text.as_bytes();
    let mut start = bytes.len().saturating_sub(keep);
    if start > 0 {
        match bytes[start..].iter().position(|&b| b == b'\n') {
            // One past the newline, so the first line kept is a whole one.
            Some(i) => start += i + 1,
            // No newline in the whole tail: it is one enormous line, and half
            // of a line is worth nothing. Keep none of it.
            None => start = bytes.len(),
        }
    }
    let temp = path.with_extension("read.new");
    if let Err(e) = std::fs::write(&temp, text[start..].as_bytes()) {
        say!(
            "libra2-reader: cannot write {}: {e}. The reading record keeps growing.",
            temp.display()
        );
        return;
    }
    if let Err(e) = std::fs::rename(&temp, path) {
        say!(
            "libra2-reader: cannot put the shortened {} in place: {e}",
            path.display()
        );
        let _ = std::fs::remove_file(&temp);
        return;
    }
    say!(
        "libra2-reader: {} had passed {SESSIONS_MAX_BYTES} bytes, so the oldest sittings \
         in it were let go and the newest {} bytes kept.",
        path.display(),
        bytes.len() - start
    );
}

pub fn append_session_in(dir: &Path, s: &crate::speed::Session) {
    if s.pages == 0 && s.seconds == 0 {
        return;
    }
    let path = sessions_path_in(dir);
    if let Err(e) = std::fs::create_dir_all(dir) {
        say!(
            "libra2-reader: cannot make {}: {e}. This sitting will not be remembered.",
            dir.display()
        );
        return;
    }
    // Before the append rather than after it, so the sitting that has just
    // ended is on the end of the record whatever happened above it.
    prune_sessions(&path);
    let fresh = !path.exists();
    let mut body = String::new();
    if fresh {
        body.push_str(
            "# libra2-linux reader: one line a sitting, oldest first.\n\
             # session=STARTED PAGES SECONDS, where STARTED is UTC seconds. A line\n\
             # with two numbers and no start is one written before this record\n\
             # carried one. Delete this file to start the week again.\n",
        );
    }
    body.push_str(&crate::speed::session_line(s));
    body.push('\n');
    let opened = std::fs::OpenOptions::new().create(true).append(true).open(&path);
    match opened {
        Ok(mut f) => {
            use std::io::Write;
            if let Err(e) = f.write_all(body.as_bytes()) {
                say!("libra2-reader: cannot append to {}: {e}", path.display());
            }
        }
        Err(e) => say!("libra2-reader: cannot open {}: {e}", path.display()),
    }
}

/// This book's annotations, or none.
///
/// An absent file IS no annotations, which is what every book nobody has
/// marked up has, and it is not a failure. A file that is there and will not
/// read says so and then gives the same answer, because a reader who cannot
/// read their notes should still get their book. A line that will not parse is
/// reported by `notes::parse` itself, one line at a time, and the rest of the
/// file still loads.
pub fn load_notes(book: &Path) -> Vec<crate::notes::Annotation> {
    load_notes_in(&data_dir(), book)
}

pub fn load_notes_in(dir: &Path, book: &Path) -> Vec<crate::notes::Annotation> {
    let path = notes_file_for_in(dir, book);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            say!(
                "libra2-reader: cannot read {}: {e}. This book opens with no annotations.",
                path.display()
            );
            return Vec::new();
        }
    };
    crate::notes::parse(&text, &path.display().to_string())
}

/// Keep this book's annotations.
///
/// Written whole and renamed into place, exactly as the page position is and
/// for a stronger version of the same reason: a reader who pulls the power out
/// mid-write finds either every note they had or every note they had plus the
/// new one, and never half a file. `notes::render` writes the header and one
/// line per record; nothing here knows what a field is.
///
/// A failure says so on stderr and does not stop the reader. It is REPORTED
/// rather than swallowed because this is the first thing in this project that
/// a reader would be upset to lose, and a highlight that quietly did not
/// survive the book being closed is worse than one that says it did not.
///
/// Round 7 writes what round 6 read, through the same module.
pub fn save_notes(book: &Path, list: &[crate::notes::Annotation]) -> Result<(), String> {
    save_notes_in(&data_dir(), book, list)
}

pub fn save_notes_in(
    dir: &Path,
    book: &Path,
    list: &[crate::notes::Annotation],
) -> Result<(), String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    let final_path = notes_file_for_in(dir, book);
    let temp_path = final_path.with_extension("notes.new");
    let text = crate::notes::render(list);
    std::fs::write(&temp_path, text.as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", temp_path.display()))?;
    if let Err(e) = std::fs::rename(&temp_path, &final_path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(format!("cannot put {} in place: {e}", final_path.display()));
    }
    Ok(())
}

/// This book's own typography, or an untouched record.
///
/// An absent file IS an untouched record, which is the default and not a
/// failure: it is what every book that has never had a control moved in it
/// has. Anything else that goes wrong says so and then gives the same answer,
/// because a reader who cannot read a settings file should still get their
/// book.
pub fn load_typography(book: &Path) -> crate::typography::Typography {
    load_typography_in(&data_dir(), book)
}

pub fn load_typography_in(dir: &Path, book: &Path) -> crate::typography::Typography {
    let path = typography_file_for_in(dir, book);
    let mut t = crate::typography::Typography::default();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return t,
        Err(e) => {
            say!(
                "libra2-reader: cannot read {}: {e}. This book opens on the device's own \
                 typography.",
                path.display()
            );
            return t;
        }
    };
    let where_ = path.display().to_string();
    for (k, v) in crate::conf::pairs(&text) {
        t.take(&k, &v, &where_);
    }
    t
}

/// Keep this book's typography. Written whole and renamed into place, exactly
/// as the position is, and REMOVED when the record is untouched, so a book a
/// reader has reverted goes back to following the device.
pub fn save_typography(book: &Path, t: &crate::typography::Typography) {
    save_typography_in(&data_dir(), book, t);
}

pub fn save_typography_in(dir: &Path, book: &Path, t: &crate::typography::Typography) {
    let path = typography_file_for_in(dir, book);
    if !t.touched_any() {
        match std::fs::remove_file(&path) {
            Ok(()) | Err(_) => {}
        }
        return;
    }
    if let Err(e) = std::fs::create_dir_all(dir) {
        say!(
            "libra2-reader: cannot make {}: {e}. This book's typography will not be \
             remembered.",
            dir.display()
        );
        return;
    }
    let body = format!(
        "# libra2-linux reader: this book's own typography.\n\
         # One line per control the reader has moved in this book; a control\n\
         # with no line here follows reader.conf, and a control with no line\n\
         # there follows the book itself.\n\
         {}",
        t.render()
    );
    let temp = path.with_extension("type.new");
    if let Err(e) = std::fs::write(&temp, body.as_bytes()) {
        say!("libra2-reader: cannot write {}: {e}", temp.display());
        return;
    }
    if let Err(e) = std::fs::rename(&temp, &path) {
        say!("libra2-reader: cannot put {} in place: {e}", path.display());
        let _ = std::fs::remove_file(&temp);
    }
}

/// The whole `.pos` file as text, or nothing at all.
///
/// The shared half of [`load`] and [`load_bars`], so the two cannot come to
/// disagree about what an unreadable file means.
fn read_pos(path: &Path) -> Option<String> {
    let raw = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            say!(
                "libra2-reader: cannot read the saved position at {}: {e}. Opening at the \
                 beginning.",
                path.display()
            );
            return None;
        }
    };
    if raw.len() > POSITION_MAX {
        say!(
            "libra2-reader: the saved position at {} is {} bytes, which is not a position. \
             Opening at the beginning.",
            path.display(),
            raw.len()
        );
        return None;
    }
    match String::from_utf8(raw) {
        Ok(text) => Some(text),
        Err(_) => {
            say!(
                "libra2-reader: the saved position at {} is not UTF-8. Opening at the \
                 beginning.",
                path.display()
            );
            None
        }
    }
}

/// The position saved for this book, if there is one and it looks like one.
///
/// `None` covers every ordinary case: no file, an unreadable one, an empty
/// one. Only a file that is there and cannot be used says anything, because
/// that is the case where a reader would otherwise silently lose their page.
///
/// THE FIRST LINE AND NOTHING ELSE. Round 9 put the bars on a second line and
/// this is the parser that makes that safe: a key it has never heard of cannot
/// reach the engine, because it never reads past the newline.
pub fn load(book: &Path) -> Option<String> {
    load_in(&data_dir(), book)
}

pub fn load_in(dir: &Path, book: &Path) -> Option<String> {
    let text = read_pos(&file_for_in(dir, book))?;
    let first = text.lines().next().unwrap_or("").trim();
    if first.is_empty() {
        return None;
    }
    Some(first.to_string())
}

/// Were the bars up when this book was last closed?
///
/// `None` is a book that has never been closed by a build that writes the key,
/// and it is not a failure: the caller falls back to `reader.conf`'s own
/// `bars=`, which is the device-wide last state round 4 shipped. So the first
/// open of every book a reader already has behaves exactly as it did, and the
/// close after it gives that book a state of its own.
pub fn load_bars(book: &Path) -> Option<bool> {
    load_bars_in(&data_dir(), book)
}

pub fn load_bars_in(dir: &Path, book: &Path) -> Option<bool> {
    let path = file_for_in(dir, book);
    let text = read_pos(&path)?;
    // Past the position line, and only past it.
    let mut found = None;
    for (k, v) in crate::conf::pairs(text.lines().skip(1).collect::<Vec<_>>().join("\n").as_str()) {
        // Round 58b's own key is read by `load_relayout_in` below and is not
        // this function's business. It is named here so that a file carrying
        // it does not report itself as unreadable once a book has been turned.
        if k == RELAYOUT_KEY {
            continue;
        }
        if k != BARS_KEY {
            say!(
                "libra2-reader: {}: {k}= is not a key this build knows - ignored",
                path.display()
            );
            continue;
        }
        found = match v.trim() {
            "on" => Some(true),
            "off" => Some(false),
            other => {
                say!(
                    "libra2-reader: {}: bars={other:?} is not on or off, so this book opens \
                     with the bars where the device left them",
                    path.display()
                );
                None
            }
        };
    }
    found
}

/// What this book's last relayout cost, in milliseconds (round 58b item 3).
///
/// `None` for a book that has never been turned on this device, a file that
/// carries no such key, and a value that is not a number. All three are the
/// same answer to the reader: nothing is known, so the next turn is drawn
/// twice and measures it.
pub fn load_relayout(book: &Path) -> Option<u128> {
    load_relayout_in(&data_dir(), book)
}

pub fn load_relayout_in(dir: &Path, book: &Path) -> Option<u128> {
    let path = file_for_in(dir, book);
    let text = read_pos(&path)?;
    let body = text.lines().skip(1).collect::<Vec<_>>().join("\n");
    let mut found = None;
    for (k, v) in crate::conf::pairs(&body) {
        if k != RELAYOUT_KEY {
            continue;
        }
        found = match v.trim().parse::<u128>() {
            Ok(ms) => Some(ms),
            Err(_) => {
                say!(
                    "libra2-reader: {}: {RELAYOUT_KEY}={:?} is not a number of milliseconds, so \
                     the next turn of this book measures it again",
                    path.display(),
                    v.trim()
                );
                None
            }
        };
    }
    found
}

/// When this device last wrote a position for this book, in seconds since the
/// epoch, or 0 when it never has.
///
/// Round 30's answer to "who moved last". The `.pos` is written on every park
/// and every exit and nowhere else, so its modification time IS the moment
/// this reader last moved in this book - and it is a fact the filesystem
/// already keeps, where a timestamp inside the file would be a second thing to
/// write and to get right.
///
/// A file that cannot be dated reads as 0, which loses every comparison it is
/// in. That is the safe direction: a position with no time on it must not be
/// allowed to beat one that has.
pub fn modified(book: &Path) -> i64 {
    modified_in(&data_dir(), book)
}

pub fn modified_in(dir: &Path, book: &Path) -> i64 {
    let Ok(meta) = std::fs::metadata(file_for_in(dir, book)) else { return 0 };
    let Ok(time) = meta.modified() else { return 0 };
    match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(_) => 0,
    }
}

/// Keep this position, and this book's own bars state, for this book.
///
/// Written whole and then renamed into place, so a reader who pulls the power
/// out mid-write finds either the old position or the new one and never half
/// of either. The rename is on the same filesystem by construction, both files
/// being in the state directory.
pub fn save(book: &Path, position: &str, bars: bool, relayout_ms: Option<u128>) {
    save_in(&data_dir(), book, position, bars, relayout_ms)
}

pub fn save_in(
    dir: &Path,
    book: &Path,
    position: &str,
    bars: bool,
    relayout_ms: Option<u128>,
) {
    if let Err(e) = std::fs::create_dir_all(dir) {
        say!(
            "libra2-reader: cannot make {}: {e}. This page will not be remembered.",
            dir.display()
        );
        return;
    }
    let final_path = file_for_in(dir, book);
    let temp_path = final_path.with_extension("pos.new");
    // The position on the first line, whole, with no comment header in front
    // of it: this file is read by machine on every open and the first line has
    // to stay the one thing it has always been.
    // The relayout line is written only when there is one to write, so a book
    // nobody has turned keeps the file round 9 shipped, byte for byte.
    let relayout = match relayout_ms {
        Some(ms) => format!("{RELAYOUT_KEY}={ms}\n"),
        None => String::new(),
    };
    let body =
        format!("{position}\n{BARS_KEY}={}\n{relayout}", if bars { "on" } else { "off" });
    if let Err(e) = std::fs::write(&temp_path, body.as_bytes()) {
        say!(
            "libra2-reader: cannot write {}: {e}. This page will not be remembered.",
            temp_path.display()
        );
        return;
    }
    if let Err(e) = std::fs::rename(&temp_path, &final_path) {
        say!(
            "libra2-reader: cannot put {} in place: {e}. This page will not be remembered.",
            final_path.display()
        );
        let _ = std::fs::remove_file(&temp_path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typography::{Control, Face, Typography};

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("libra2-store-test-{}-{}", tag, std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).expect("scratch");
            Scratch(p)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Four files, one digest, and none can be mistaken for another.
    #[test]
    fn a_book_has_a_position_file_and_a_typography_file_beside_it() {
        let dir = Path::new("/var/lib/libra2/reader");
        let book = Path::new("/mnt/onboard/books/regime-change.epub");
        let pos = file_for_in(dir, book);
        let typ = typography_file_for_in(dir, book);
        let notes = notes_file_for_in(dir, book);
        let read = speed_file_for_in(dir, book);
        let all = [&pos, &typ, &notes, &read];
        for (i, a) in all.iter().enumerate() {
            for b in all.iter().skip(i + 1) {
                assert_ne!(a, b, "two of the four sidecars are one file");
            }
        }
        assert_eq!(pos.extension().unwrap(), "pos");
        assert_eq!(typ.extension().unwrap(), "type");
        assert_eq!(notes.extension().unwrap(), "notes");
        assert_eq!(read.extension().unwrap(), "read");
        for other in [&typ, &notes, &read] {
            assert_eq!(pos.file_stem(), other.file_stem(), "one digest names all four");
        }
        // A second book is a second set.
        let other = Path::new("/mnt/onboard/books/other.epub");
        assert_ne!(typography_file_for_in(dir, other), typ);
        assert_ne!(notes_file_for_in(dir, other), notes);
        assert_ne!(speed_file_for_in(dir, other), read);
    }

    /// Reader round 9: the bars are this BOOK's state now, on a second line
    /// of the file the position has always been the first line of.
    #[test]
    fn a_books_bars_state_rides_on_the_second_line_of_its_position_file() {
        let scratch = Scratch::new("bars");
        let dir = scratch.0.as_path();
        let book = Path::new("/mnt/onboard/books/regime-change.epub");
        let xp = "/body/DocFragment[2]/body/p[17]/text()[1].104";

        // A book nobody has closed has no file, no position and no bars state,
        // and the absence of the state is not the absence of bars: the caller
        // falls back to reader.conf.
        assert_eq!(load_in(dir, book), None);
        assert_eq!(load_bars_in(dir, book), None);

        save_in(dir, book, xp, true, None);
        assert_eq!(load_in(dir, book).as_deref(), Some(xp));
        assert_eq!(load_bars_in(dir, book), Some(true));

        save_in(dir, book, xp, false, None);
        assert_eq!(load_in(dir, book).as_deref(), Some(xp));
        assert_eq!(load_bars_in(dir, book), Some(false));

        // THE FIRST LINE IS THE POSITION AND NOTHING ELSE. This is the whole
        // of what makes a second key safe in a file whose value is that it
        // cannot be misread.
        let text = std::fs::read_to_string(file_for_in(dir, book)).unwrap();
        assert_eq!(text.lines().next().unwrap(), xp);
        assert_eq!(text.lines().nth(1).unwrap(), "bars=off");

        // A book each: two books do not share one state.
        let other = Path::new("/mnt/onboard/books/other.epub");
        save_in(dir, other, "/body/DocFragment[1]/body/p[2]/text()[1].0", true, None);
        assert_eq!(load_bars_in(dir, book), Some(false));
        assert_eq!(load_bars_in(dir, other), Some(true));

        // Nothing is left behind by the atomic write.
        assert!(!dir.join(format!("{}.pos.new", digest_of(book))).exists());
    }

    /// A file round 3 wrote, and a file a later build wrote, both still open
    /// the book at the right page.
    #[test]
    fn a_one_line_position_file_still_reads_and_an_unknown_key_costs_nothing() {
        let scratch = Scratch::new("posback");
        let dir = scratch.0.as_path();
        let book = Path::new("/mnt/onboard/books/x.epub");
        let xp = "/body/DocFragment[3]/body/div/p[4]/text()[1].12";

        // Round 3's own file: one bare xpointer, no newline, no keys.
        std::fs::write(file_for_in(dir, book), xp).unwrap();
        assert_eq!(load_in(dir, book).as_deref(), Some(xp));
        assert_eq!(load_bars_in(dir, book), None, "no key is not off");

        // A file from a build after this one: the position still reads, and
        // the key this build does not know is reported and dropped.
        std::fs::write(
            file_for_in(dir, book),
            format!("{xp}\nbars=on\nmargins=wide\n"),
        )
        .unwrap();
        assert_eq!(load_in(dir, book).as_deref(), Some(xp));
        assert_eq!(load_bars_in(dir, book), Some(true));

        // A value nobody can explain is reported and read as no answer, which
        // is prefs.rs's rule: it is not quietly rewritten and it does not
        // become a default that looks like a choice.
        std::fs::write(file_for_in(dir, book), format!("{xp}\nbars=sideways\n")).unwrap();
        assert_eq!(load_bars_in(dir, book), None);

        // An empty file is no position, exactly as it was.
        std::fs::write(file_for_in(dir, book), "\nbars=on\n").unwrap();
        assert_eq!(load_in(dir, book), None);
    }

    /// Reader round 8: a book's reading record round trips, and a book that
    /// was barely read carries no file at all.
    #[test]
    fn a_books_reading_record_round_trips_and_an_empty_one_writes_nothing() {
        use crate::speed::Speed;
        let scratch = Scratch::new("read");
        let dir = scratch.0.as_path();
        let book = Path::new("/mnt/onboard/books/regime-change.epub");

        // Nothing there is an empty record and is not a failure.
        assert!(!speed_file_for_in(dir, book).exists());
        assert_eq!(load_speed_in(dir, book), Speed::default());

        let want = Speed { pages: 343, seconds: 15_840, sessions: 26, finished: true };
        save_speed_in(dir, book, &want);
        assert!(speed_file_for_in(dir, book).exists());
        assert_eq!(load_speed_in(dir, book), want);

        // A record with nothing in it removes the file rather than writing one
        // that says nothing, which is `save_typography`'s own rule.
        save_speed_in(dir, book, &Speed::default());
        assert!(!speed_file_for_in(dir, book).exists());

        // A file from a later build still opens: the key it does not know is
        // reported and the rest of the record loads.
        std::fs::write(
            speed_file_for_in(dir, book),
            "pages=10\nseconds=600\nsessions=2\nfinished=no\nwords=4000\n",
        )
        .expect("write");
        let back = load_speed_in(dir, book);
        assert_eq!(back.pages, 10);
        assert_eq!(back.seconds, 600);
        assert_eq!(back.sessions, 2);
        assert!(!back.finished);
    }

    /// A book nobody has marked up has no file and no annotations, and a file
    /// with one bad line in it still gives up the rest.
    #[test]
    fn a_book_with_no_notes_file_has_no_annotations() {
        let scratch = Scratch::new("notes");
        let dir = scratch.0.as_path();
        let book = Path::new("/mnt/onboard/books/regime-change.epub");
        assert!(!notes_file_for_in(dir, book).exists());
        assert!(load_notes_in(dir, book).is_empty());

        let list = vec![crate::notes::Annotation {
            kind: crate::notes::Kind::Note,
            start: "/body/DocFragment[2]/body/p[17]/text()[1].104".to_string(),
            end: "/body/DocFragment[2]/body/p[17]/text()[1].110".to_string(),
            created: 1_756_900_000,
            passage: "allure".to_string(),
            note: "I love this".to_string(),
            page: 0,
            chapter: String::new(),
        }];
        let mut text = crate::notes::render(&list);
        text.push_str("this line is not a record\n");
        std::fs::write(notes_file_for_in(dir, book), text).unwrap();
        let back = load_notes_in(dir, book);
        assert_eq!(back.len(), 1, "the bad line cost only itself");
        assert_eq!(back[0].note, "I love this");
    }

    /// The round trip, and the removal that is the other half of it.
    #[test]
    fn a_touched_book_is_remembered_and_a_reverted_one_stops_being() {
        let scratch = Scratch::new("typography");
        let dir = scratch.0.as_path();
        let book = Path::new("/mnt/onboard/books/regime-change.epub");

        // A book nobody has touched has no file and an untouched record.
        assert!(!typography_file_for_in(dir, book).exists());
        assert_eq!(load_typography_in(dir, book), Typography::default());

        let mut t = Typography::default();
        t.set_step(Control::Size, 15);
        t.face = Some(Face::Named("Noto Sans".to_string()));
        save_typography_in(dir, book, &t);
        assert!(typography_file_for_in(dir, book).exists());
        assert_eq!(load_typography_in(dir, book), t);
        // The file says what it is, because somebody will open it.
        let text = std::fs::read_to_string(typography_file_for_in(dir, book)).unwrap();
        assert!(text.starts_with("# libra2-linux reader: this book's own typography."));
        assert!(text.contains("font-size=15"));

        // A revert takes the file away rather than writing an empty one, so a
        // reverted book follows the device again.
        t.clear_all();
        save_typography_in(dir, book, &t);
        assert!(!typography_file_for_in(dir, book).exists());
        assert_eq!(load_typography_in(dir, book), Typography::default());
        // And removing a file that is not there is not an error.
        save_typography_in(dir, book, &t);
    }

    /// Reader round 11: the durable files follow `LIBRA2_DATA_DIR`, and with
    /// no such variable they follow the state directory and say so twice.
    #[test]
    fn the_data_directory_wins_and_an_absent_one_falls_back_loudly() {
        use std::ffi::OsStr;
        let p1 = Path::new("/var/lib/libra2/reader");
        let p3 = Path::new("/mnt/onboard/libra2-linux/reader");

        assert_eq!(resolve(OsStr::new("/mnt/onboard/libra2-linux/reader"), p1), p3);
        // No variable and a variable set to nothing are the same answer, and
        // it is p1 rather than a file at the root of the filesystem.
        assert_eq!(resolve(OsStr::new(""), p1), p1);

        // The card is there: nothing is said, because nothing is wrong.
        assert!(warnings_for(OsStr::new("/mnt/onboard/libra2-linux/reader"), p1).is_empty());

        // It is not: two lines, both WARNING, both naming what is at stake.
        let said = warnings_for(OsStr::new(""), p1);
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].starts_with("WARNING: LIBRA2_DATA_DIR is not set"), "{}", said[0]);
        assert!(said[0].contains("/var/lib/libra2/reader"), "{}", said[0]);
        assert!(said[1].starts_with("WARNING: "), "{}", said[1]);
        assert!(said[1].contains("LOST on the next p1 flash"), "{}", said[1]);
    }

    /// Which files the reader would be upset to lose, and which it would not.
    #[test]
    fn the_carry_list_is_an_allowlist_and_the_halt_face_is_not_on_it() {
        let book = Path::new("/mnt/onboard/books/regime-change.epub");
        let d = digest_of(book);
        for name in [
            format!("{d}.pos"),
            format!("{d}.type"),
            format!("{d}.notes"),
            format!("{d}.read"),
            // Round 21's record, matched on its whole suffix rather than on
            // its extension.
            format!("{d}.home"),
            crate::conf::FILE.to_string(),
            crate::readerface::FACE_FILE.to_string(),
        ] {
            assert!(is_durable_name(&name), "{name} is a reader's own and must be carried");
        }
        for name in [
            // The halt reads this one from p1 by an absolute path, and it is a
            // re-render of cover.pgm in any case.
            crate::readerface::OFF_FILE,
            // ROUND 37'S TWO. Both are pictures the engine can make again, and
            // both moved to p1 with the halt face; `migrate_cache` is the
            // carry that goes the other way.
            crate::readerface::COVER_FILE,
            // The residency handshake: about a process, not about a reader.
            crate::hold::PANEL_FILE,
            crate::hold::OPEN_FILE,
            // And what a half-finished atomic write leaves behind.
            "cover.new",
            "face.new",
            "reader.conf.new",
            MIGRATED,
        ] {
            assert!(!is_durable_name(name), "{name} must stay on p1");
        }
        assert!(!is_durable_name(&format!("{d}.thumb.pgm")), "a plate is cache since round 37");
        assert!(!is_durable_name(&format!("{d}.pos.new")), "a temporary is not a position");

        // AND THE OTHER LIST, which is round 37's own and is exactly two
        // names wide.
        assert!(is_cache_name(&format!("{d}.thumb.pgm")));
        assert!(is_cache_name(crate::readerface::COVER_FILE));
        for name in [
            format!("{d}.home"),
            format!("{d}.pos"),
            crate::readerface::FACE_FILE.to_string(),
            // NOT the halt face, which has never been on the card and would
            // be carried by any rule that matched on `pgm`.
            crate::readerface::OFF_FILE.to_string(),
            crate::conf::FILE.to_string(),
        ] {
            assert!(!is_cache_name(&name), "{name} is not a picture to be moved");
        }
    }

    /// Round 21: the two files Home reads for a book, named off the same
    /// digest as everything else about it.
    #[test]
    fn a_books_home_record_and_its_plate_are_named_off_the_same_digest() {
        let scratch = Scratch::new("homefiles");
        let dir = scratch.0.as_path();
        let book = Path::new("/mnt/onboard/books/regime-change.epub");
        let d = digest_of(book);
        assert_eq!(home_file_for_in(dir, book), dir.join(format!("{d}.home")));
        let cache = scratch.0.join("p1");
        assert_eq!(thumb_file_for_in(&cache, book), cache.join(format!("{d}.thumb.pgm")));
        // ONE DIGEST, SIX FILES, one concern each: the launcher finds the
        // `.home`, its `.thumb.pgm` and its `.read` by string, and never
        // computes a digest of its own.
        for f in [
            file_for_in(dir, book),
            typography_file_for_in(dir, book),
            notes_file_for_in(dir, book),
            speed_file_for_in(dir, book),
            home_file_for_in(dir, book),
            thumb_file_for_in(&cache, book),
        ] {
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            assert!(name.starts_with(&d), "{name}");
        }
        // A book each: two books do not share one record.
        let other = Path::new("/mnt/onboard/books/other.epub");
        assert_ne!(home_file_for_in(dir, book), home_file_for_in(dir, other));

        // And the pair goes down together, whole, with the facts parsing back.
        let facts = crate::readerface::Facts {
            path: book.display().to_string(),
            title: "Regime Change".into(),
            author: "Nobody".into(),
            percent: 14,
            digest: d.clone(),
        };
        let px = vec![3u8; 226 * 339];
        save_home_in(dir, &cache, book, &facts, crate::readerface::Cover::Rendered(226, 339, &px));
        let text = std::fs::read_to_string(home_file_for_in(dir, book)).unwrap();
        assert!(text.contains(&format!("path={}\n", book.display())));
        assert!(text.contains("title=Regime Change\n"));
        assert!(text.contains("percent=14\n"));
        // THE RECORD IS ON THE CARD AND THE PLATE IS IN THE CACHE (round 37).
        let pic = std::fs::read(thumb_file_for_in(&cache, book)).unwrap();
        // The jacket at its own size, since round 39b.
        assert!(pic.starts_with(b"P5\n226 339\n255\n"));
        assert!(!dir.join(format!("{d}.thumb.pgm")).exists(), "the plate went to the card");
    }

    /// The carry happens once, overwrites nothing, and leaves p1 alone.
    #[test]
    fn the_p1_files_are_carried_across_once_and_never_over_a_newer_one() {
        let old = Scratch::new("migrate-old");
        let new = Scratch::new("migrate-new");
        let book = Path::new("/mnt/onboard/books/regime-change.epub");
        let d = digest_of(book);

        std::fs::write(old.0.join(format!("{d}.pos")), "/body/p[3].0\nbars=on\n").unwrap();
        std::fs::write(old.0.join(format!("{d}.notes")), "a note\n").unwrap();
        std::fs::write(old.0.join(format!("{d}.read")), "pages=10\n").unwrap();
        std::fs::write(old.0.join(format!("{d}.type")), "font-size=15\n").unwrap();
        std::fs::write(old.0.join(crate::conf::FILE), "bars=on\n").unwrap();
        std::fs::write(old.0.join(crate::readerface::FACE_FILE), "path=/books/x.epub\n").unwrap();
        std::fs::write(old.0.join(crate::readerface::COVER_FILE), b"P5\n1 1\n255\n\x00").unwrap();
        // And the three that must not travel.
        std::fs::write(old.0.join(crate::readerface::OFF_FILE), b"P5\n1 1\n255\n\x00").unwrap();
        std::fs::write(old.0.join(crate::hold::PANEL_FILE), "back\n").unwrap();
        std::fs::write(old.0.join(crate::hold::OPEN_FILE), "open=\n").unwrap();

        let said = migrate(&old.0, &new.0);
        assert!(said.iter().any(|s| s.contains("carried 6 file(s)")), "{said:?}");
        assert!(said.iter().any(|s| s.contains("nothing was deleted")), "{said:?}");
        for name in [
            format!("{d}.pos"),
            format!("{d}.notes"),
            format!("{d}.read"),
            format!("{d}.type"),
            crate::conf::FILE.to_string(),
            crate::readerface::FACE_FILE.to_string(),
        ] {
            assert!(new.0.join(&name).exists(), "{name} did not arrive");
            assert!(old.0.join(&name).exists(), "{name} was moved rather than copied");
        }
        assert!(
            !new.0.join(crate::readerface::COVER_FILE).exists(),
            "round 37's cover is cache and must not be carried to the card"
        );
        assert!(!new.0.join(crate::readerface::OFF_FILE).exists(), "the halt face left p1");
        assert!(!new.0.join(crate::hold::PANEL_FILE).exists());
        assert!(!new.0.join(crate::hold::OPEN_FILE).exists());
        assert!(new.0.join(MIGRATED).exists(), "nothing marks the carry as done");

        // ONCE. A file the reader has since deleted on the card does not come
        // back on the next open, which is the whole point of the marker.
        std::fs::remove_file(new.0.join(format!("{d}.notes"))).unwrap();
        assert!(migrate(&old.0, &new.0).is_empty(), "the carry ran twice");
        assert!(!new.0.join(format!("{d}.notes")).exists(), "a deleted note came back");

        // AND NEVER OVER A FILE THAT IS ALREADY THERE. With the marker gone -
        // a card taken to a computer, a marker deleted by hand - the carry
        // runs again and the card's own copy wins, because this build writes
        // only to the card and the p1 copy is the older one by construction.
        std::fs::remove_file(new.0.join(MIGRATED)).unwrap();
        std::fs::write(new.0.join(format!("{d}.pos")), "/body/p[99].0\n").unwrap();
        let said = migrate(&old.0, &new.0);
        assert!(said.iter().any(|s| s.contains("carried 1 file(s)")), "{said:?}");
        assert_eq!(
            std::fs::read_to_string(new.0.join(format!("{d}.pos"))).unwrap(),
            "/body/p[99].0\n",
            "the p1 copy overwrote the card's"
        );
    }

    /// A device with nothing on p1 is a finished migration, not a failure, and
    /// it is marked so the next open does not read the directory again.
    #[test]
    fn a_first_run_with_nothing_to_carry_is_marked_and_silent() {
        let new = Scratch::new("migrate-fresh");
        let old = new.0.join("not-here");
        assert!(migrate(&old, &new.0).is_empty());
        assert!(new.0.join(MIGRATED).exists());
        // And a data directory that IS the state directory carries nothing to
        // itself, which is the p3-absent case and must not write a marker into
        // the very directory it would then stop reading.
        let same = Scratch::new("migrate-same");
        assert!(migrate(&same.0, &same.0).is_empty());
        assert!(!same.0.join(MIGRATED).exists(), "p1 was marked as migrated to itself");
    }

    /// ROUND 38 ITEM 1: the engine's document cache is a directory of its own,
    /// under the state directory, and neither carry can see it.
    ///
    /// Three claims and each has been a bug in a neighbouring file:
    ///
    /// - it is under the STATE directory, which `docs/apps.md` section 4 calls
    ///   cache. A parsed DOM and a laid out page list are what the engine
    ///   makes from a book that has not changed, so a p1 rewrite costs the
    ///   next open of each book its speed and costs nobody a note;
    /// - it is its OWN directory and not the state directory itself, because
    ///   `ldomDocCacheImpl::removeExtraFiles` deletes any `.cr3` its index
    ///   does not name. Pointing the engine at the directory holding
    ///   `cover.pgm` and the plates would be handing it one it may tidy;
    /// - and neither of round 11's or round 37's carries can see it, because
    ///   both are allowlists of file NAMES and this is a directory.
    #[test]
    fn the_engines_document_cache_is_its_own_directory_under_the_state_directory() {
        let state = Path::new("/var/lib/libra2/reader");
        let dir = doc_cache_dir(state);
        assert_eq!(dir, state.join(DOC_CACHE_DIR));
        assert_ne!(dir, state, "the engine was given the directory it may tidy");
        assert!(dir.starts_with(state));
        // And it is on p1, which is the cache partition, rather than on the
        // card. `STATE_DIR` is the constant the whole file is built on.
        assert!(doc_cache_dir(&PathBuf::from(STATE_DIR)).starts_with(STATE_DIR));

        // Neither carry moves it. Both ask about file names; this is a
        // directory, and its name is not on either list either way.
        assert!(!is_durable_name(DOC_CACHE_DIR));
        assert!(!is_cache_name(DOC_CACHE_DIR));
        // Nor the files the engine puts in it, if one were ever loose in the
        // state directory.
        assert!(!is_durable_name("cr3cache.inx"));
        assert!(!is_cache_name("cr3cache.inx"));
        assert!(!is_durable_name("regime-change.epub.8c5d7633.0.cr3"));
        assert!(!is_cache_name("regime-change.epub.8c5d7633.0.cr3"));
    }

    /// ROUND 37: the pictures an earlier build put on the card are moved into
    /// the cache, once, and the card is left clean.
    #[test]
    fn the_cards_pictures_are_moved_into_the_cache_once_and_the_card_is_left_clean() {
        let card = Scratch::new("cache-card");
        let cache = Scratch::new("cache-p1");
        let book = Path::new("/mnt/onboard/books/regime-change.epub");
        let d = digest_of(book);

        std::fs::write(card.0.join(crate::readerface::COVER_FILE), b"P5\n1 1\n255\n\x00").unwrap();
        std::fs::write(card.0.join(format!("{d}.thumb.pgm")), b"P5\n1 1\n255\n\x01").unwrap();
        // And the durable records beside them, which must not move.
        std::fs::write(card.0.join(format!("{d}.home")), "path=/b.epub\n").unwrap();
        std::fs::write(card.0.join(format!("{d}.pos")), "/body/p[3].0\n").unwrap();
        std::fs::write(card.0.join(crate::readerface::FACE_FILE), "path=/b.epub\n").unwrap();

        let said = migrate_cache(&card.0, &cache.0);
        assert!(said.iter().any(|s| s.contains("moved 2 cover(s)")), "{said:?}");
        for name in [crate::readerface::COVER_FILE.to_string(), format!("{d}.thumb.pgm")] {
            assert!(cache.0.join(&name).exists(), "{name} did not arrive in the cache");
            assert!(!card.0.join(&name).exists(), "{name} is still on the card");
        }
        for name in [
            format!("{d}.home"),
            format!("{d}.pos"),
            crate::readerface::FACE_FILE.to_string(),
        ] {
            assert!(card.0.join(&name).exists(), "{name} was taken off the card");
            assert!(!cache.0.join(&name).exists(), "{name} was moved into the cache");
        }
        assert!(card.0.join(CACHED).exists(), "nothing marks the move as done");
        // THE MARKER IS ON THE CARD, because a flash throws p1 away and a
        // marker there would send the next open back to look for files that
        // are not on the card either.
        assert!(!cache.0.join(CACHED).exists());

        // ONCE. A picture the reader has since had rendered again is not
        // taken away by a second pass.
        std::fs::write(card.0.join(crate::readerface::COVER_FILE), b"newer").unwrap();
        assert!(migrate_cache(&card.0, &cache.0).is_empty(), "the move ran twice");
        assert!(card.0.join(crate::readerface::COVER_FILE).exists());

        // AND NEVER OVER A FILE THAT IS ALREADY THERE. With the marker gone,
        // the cache copy wins and the card copy still goes, because the cache
        // is the only place either of them is read from now.
        std::fs::remove_file(card.0.join(CACHED)).unwrap();
        let said = migrate_cache(&card.0, &cache.0);
        assert!(said.iter().any(|s| s.contains("moved 1 cover(s)")), "{said:?}");
        assert_eq!(
            std::fs::read(cache.0.join(crate::readerface::COVER_FILE)).unwrap(),
            b"P5\n1 1\n255\n\x00",
            "the card's copy overwrote the cache's"
        );
        assert!(!card.0.join(crate::readerface::COVER_FILE).exists());

        // A data directory that IS the cache moves nothing to itself, which is
        // the p3-absent case.
        let same = Scratch::new("cache-same");
        assert!(migrate_cache(&same.0, &same.0).is_empty());
        assert!(!same.0.join(CACHED).exists());

        // And a card that is not there is not an error and is not marked:
        // the marker belongs on the card and there is no card to put it on.
        let gone = card.0.join("not-here");
        assert!(migrate_cache(&gone, &cache.0).is_empty());
        assert!(!gone.exists());
    }

    /// ROUND 67: the sitting record is the last reader-owned file on the card
    /// with no bound, and this is the bound.
    ///
    /// Three claims, and the third is the one a careless prune breaks: the
    /// record is cut to its newest half, the newest sitting in it survives
    /// VERBATIM, and the sitting that caused the prune is on the end of what
    /// is left rather than lost with the oldest ones.
    #[test]
    fn a_sitting_record_past_the_bound_is_cut_to_its_newest_half_and_the_append_lands() {
        let scratch = Scratch::new("sessions-prune");
        let dir = scratch.0.as_path();
        let path = sessions_path_in(dir);

        // A record built the way the reader builds one: the header it writes
        // on the first sitting, then a line a sitting, oldest first.
        let mut body = String::from("# libra2-linux reader: one line a sitting, oldest first.\n");
        let mut newest = String::new();
        let mut n = 0u64;
        while body.len() as u64 <= SESSIONS_MAX_BYTES {
            n += 1;
            newest = crate::speed::session_line(&crate::speed::Session {
                started: Some(1_700_000_000 + n),
                pages: n,
                seconds: n * 60,
            });
            body.push_str(&newest);
            body.push('\n');
        }
        let oldest = "session=1700000001 1 60";
        assert!(body.contains(oldest), "the fixture never wrote an oldest line");
        std::fs::write(&path, &body).unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() > SESSIONS_MAX_BYTES);

        append_session_in(
            dir,
            &crate::speed::Session { started: Some(1_800_000_000), pages: 3, seconds: 300 },
        );

        let after = std::fs::read_to_string(&path).unwrap();
        // Cut to the newest half, and the appended line is what is over it.
        assert!(
            (after.len() as u64) < SESSIONS_MAX_BYTES,
            "the record was not shortened: {} bytes",
            after.len()
        );
        assert!(
            after.len() as u64 > SESSIONS_MAX_BYTES / 4,
            "far more than half was thrown away: {} bytes",
            after.len()
        );
        // The oldest went, the newest stayed, byte for byte.
        assert!(!after.contains(oldest), "the oldest sitting is still in the record");
        assert!(after.contains(&newest), "the newest sitting did not survive the prune");
        // WHOLE LINES ONLY. A cut in the middle of a line would leave the file
        // opening on half a reading.
        let first = after.lines().next().unwrap();
        assert!(first.starts_with("session="), "the record opens mid-line: {first}");
        // And the sitting that caused all this is the last line in the file.
        let last = after.lines().next_back().unwrap();
        assert_eq!(
            last,
            crate::speed::session_line(&crate::speed::Session {
                started: Some(1_800_000_000),
                pages: 3,
                seconds: 300,
            })
        );
        // It parses, which is the only thing Home asks of this file, and the
        // sittings are still in order.
        let sessions = load_sessions_in(dir);
        assert!(sessions.len() > 1);
        assert_eq!(sessions.last().unwrap().pages, 3);
        assert!(
            sessions[0].started < sessions[1].started,
            "the prune shuffled the record"
        );
        // No temporary file left behind.
        assert!(!dir.join("sessions.read.new").exists());
    }

    /// And a record under the bound is not rewritten at all: every byte that
    /// was in it is still in it, with the new sitting on the end.
    #[test]
    fn a_sitting_record_under_the_bound_is_only_appended_to() {
        let scratch = Scratch::new("sessions-small");
        let dir = scratch.0.as_path();
        let path = sessions_path_in(dir);
        let before = "# a header this build did not write\nsession=1700000001 5 600\n";
        std::fs::write(&path, before).unwrap();

        let s = crate::speed::Session { started: Some(1_700_000_002), pages: 9, seconds: 900 };
        append_session_in(dir, &s);

        let after = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            after,
            format!("{before}{}\n", crate::speed::session_line(&s)),
            "an under-bound record was rewritten"
        );
    }

    /// A hand-edited or foreign file is reported and then ignored, key by key,
    /// which is the launcher's own preferences rule.
    #[test]
    fn a_file_from_a_later_build_still_opens_and_a_bad_line_is_dropped() {
        let scratch = Scratch::new("foreign");
        let dir = scratch.0.as_path();
        let book = Path::new("/mnt/onboard/books/x.epub");
        std::fs::write(
            typography_file_for_in(dir, book),
            "# a comment\nfont-size=4\nhyphenation=off\njustification=sideways\nmargins=2\n",
        )
        .unwrap();
        let t = load_typography_in(dir, book);
        assert_eq!(t.size, Some(4));
        assert_eq!(t.margins, Some(2));
        assert!(t.untouched(Control::Justify), "sideways is not one of the three");
    }
}

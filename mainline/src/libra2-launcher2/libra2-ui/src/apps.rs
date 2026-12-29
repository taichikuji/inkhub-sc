//! The app model: what an installed app IS, and how the launcher finds one.
//!
//! This lives in its own module so that the PREVIEW HARNESS can run the
//! launcher's own scanner rather than a list of app names typed into the
//! harness by hand. That distinction is not cosmetic. libra2-preview/src/main.rs used
//! to draw four tiles - KOReader, Text Reader, Files and Terminal - of which
//! two never existed anywhere: not installed, not built, not in the image. So
//! every home screen this project has ever rendered showed apps the device
//! does not have, and those renders were shown to the owner as the device.
//!
//! It is the third fault of that shape. The harness masked the serial with a
//! character none of the shipped fonts can draw, so the masked half rendered
//! as a gap; the preview wrote to a path inside the build container, so stale
//! shots looked current. The rule all three broke is the same one:
//! REPRESENTATIVE content is fine, INVENTED content is not.
//!
//! Sharing the scanner is what makes that rule structural rather than a
//! promise. The harness cannot show an app that is not in mainline/apps,
//! because it has no way to name one, and it cannot disagree with the launcher
//! about an app's icon or its blurb because it runs the same parse.
//!
//! The contract these functions implement is docs/apps.md.

/// The one exit code the contract gives a meaning to: NOTHING TO OPEN.
///
/// docs/apps.md section 4. Every other non-zero code is a failure and belongs
/// in the log; this one is a message to the READER, so the launcher puts
/// [`NOTHING_TO_OPEN_NOTICE`] in the band under the grid instead of returning
/// to My Apps with nothing said.
///
/// It exists because a tile launch of an app with no browser of its own has
/// nowhere to go. Tapping Reader with no book named showed the hand-over card
/// and then the same screen again, which reads exactly like a crash, and the
/// only thing that said otherwise was a line in a log (reader round 11).
pub const NOTHING_TO_OPEN: i32 = 2;

/// What the band says when an app exits [`NOTHING_TO_OPEN`].
///
/// One sentence and then the way out of it, which is the shape every notice in
/// this launcher takes. It is the LAUNCHER's words and not the app's stderr,
/// for `usb::refusal`'s reason: what goes on the glass is written here, in one
/// voice, once. It lives in this module so that the launcher and the two
/// harnesses that draw it and tap it name one string rather than three.
pub const NOTHING_TO_OPEN_NOTICE: &str = "No book yet. Tap one in My Library.";

// --- an app asking the launcher to open a file (round 26) --------------------
//
// docs/apps.md section 4c. `LIBRA2_OPEN` is the launcher telling an app to open
// a file; this is the other direction, and round 26's Files app is the first
// thing that needed it. A file manager that opened books itself would be a
// second reader; what it does instead is write down which file the reader
// tapped and EXIT, and the launcher opens it through the same `opens=` routing
// My Library uses.
//
// The shape is section 4a's, said again because it is the same shape: a path
// in the launch environment, a flat KEY=value file under the app's own state
// directory, cleared by the launcher before every start so that a request left
// by a session that ended badly cannot be read as this one's.

/// The environment variable naming the file an app writes its request into.
pub const ASK_VAR: &str = "LIBRA2_ASK_FILE";

/// Its name inside `LIBRA2_STATE_DIR`, so an app started by hand finds it where
/// it would have looked anyway.
pub const ASK_FILE: &str = "ask";

/// The one key the file defines today: the whole path of the file to open.
pub const ASK_KEY: &str = "open=";

/// What the band says when an app asked for a file nothing can open.
pub const ASK_UNCLAIMED_NOTICE: &str = "Nothing installed can open that file.";

/// What the band says when an app asked for a file that is not there.
pub const ASK_GONE_NOTICE: &str = "That file is not there any more.";

// --- the Reading stats app (round 63) ----------------------------------------

/// The directory the Reading stats app is mounted at, which is what
/// `stats.img`'s own `PAYLOAD_IMAGE` stem makes it: `/apps-user/stats`.
///
/// SPELLED HERE AND IN mainline/apps/stats/payload.conf, and the launcher
/// looks the app up by it exactly as it looks the reader up by `face::DIR`'s
/// last component. It is a directory name rather than an app NAME because the
/// name is the reader's to see and this is the file system's.
pub const STATS_DIR: &str = "stats";

/// What the band under the cards says when the Reading stats card is tapped on
/// a device that has not installed the app.
///
/// The card itself keeps drawing - it is the launcher's own, composed out of
/// the same records - so what a device without the app loses is the two pages
/// a tap opens. A tap that quietly did nothing would be the worst outcome
/// available, which is what every other notice in this file exists to avoid.
pub const NO_STATS_APP_NOTICE: &str = "Reading stats is not installed. Get it from Add apps.";

/// Read an app's request out of `path`, and take the file away.
///
/// TAKEN AWAY WHETHER IT PARSES OR NOT, which is the whole reason this is one
/// function: a request that stayed on disk would be read again after the next
/// launch of the same app and open a book nobody asked for. The launcher also
/// clears it before every start, and the two together mean a stale request
/// cannot survive either end of a session.
///
/// A file with no `open=` line in it, or one naming a relative path, is
/// reported and ignored: the contract says a whole path, and a launcher that
/// resolved a relative one would be inventing a working directory.
pub fn take_ask(path: &std::path::Path) -> Option<std::path::PathBuf> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            say!("libra2-launcher2: cannot read {}: {e}", path.display());
            return None;
        }
    };
    if let Err(e) = std::fs::remove_file(path) {
        say!(
            "libra2-launcher2: cannot clear {}: {e}. A stale request would be read as the              next launch's.",
            path.display()
        );
    }
    parse_ask(&text)
}

/// The parsing half, so the rule can be tested without a filesystem.
pub fn parse_ask(text: &str) -> Option<std::path::PathBuf> {
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix(ASK_KEY) else { continue };
        if rest.is_empty() {
            say!("libra2-launcher2: an app asked to open nothing at all");
            return None;
        }
        if !rest.starts_with('/') {
            say!(
                "libra2-launcher2: an app asked to open {rest:?}, which is not a whole path.                  The contract says a whole path and this launcher has no working directory                  to resolve one against."
            );
            return None;
        }
        return Some(std::path::PathBuf::from(rest));
    }
    None
}

/// What kind of app this is, which is the TAB My Apps files it under.
///
/// Ruled on 6 September 2026, twice. First: "can we get them by categories" -
/// so a category is a manifest key rather than a guess from the name, because
/// the app knows what it is and the launcher must not invent it, which is the
/// same rule `blurb=` and `icon=` are here for. Then, on the shape of the
/// screen: "best to reuse the design language layout and tabs from My Library
/// instead for My Apps" - so round 40's rows of tiles became My Library's list
/// and a category became a TAB above it.
///
/// FOUR, AND THE ORDER IS THE STRIP'S ORDER. Reading first because this is a
/// reader, then the tools a reader reaches for, then games, then the device's
/// own things. A category with nothing in it is not a tab at all, so a device
/// whose apps are all tools draws All and Tools and nothing else.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Category {
    Reading,
    /// The default, and it is a deliberate choice rather than the first
    /// variant: an app that says nothing about itself is a thing a reader
    /// opens to do something, which is what this row is. Filing it under
    /// Reading would put an unknown app among the books; filing it under
    /// System would say the device owns it.
    #[default]
    Tools,
    Games,
    System,
}

impl Category {
    /// In the order the rows are stacked.
    pub const ALL: [Category; 4] =
        [Category::Reading, Category::Tools, Category::Games, Category::System];

    /// The manifest's own word for it, which is also what `docs/apps.md` says
    /// to write.
    pub fn as_str(self) -> &'static str {
        match self {
            Category::Reading => "Reading",
            Category::Tools => "Tools",
            Category::Games => "Games",
            Category::System => "System",
        }
    }

    /// The caps word a row carries where a book carries its state.
    ///
    /// HERE AND NOT IN THE .slint, which is this UI's rule: Rust hands a
    /// screen finished strings, and the launcher and both harnesses call one
    /// function rather than three copies of a fold.
    pub fn band(self) -> String {
        self.as_str().to_uppercase()
    }

    /// The way back from a manifest's word, case-insensitively: `app.conf` is
    /// hand written and `reading` is the same intention as `Reading`.
    pub fn of_word(word: &str) -> Option<Category> {
        Category::ALL.into_iter().find(|c| c.as_str().eq_ignore_ascii_case(word.trim()))
    }
}

/// One app the launcher can start.
#[derive(Clone)]
pub struct InstalledApp {
    pub name: String,
    pub blurb: String,
    /// Which tab of My Apps this app is filed under (round 40), from
    /// `category=` in the manifest. An app that names none is [`Category`]'s
    /// own default, which is Tools.
    pub category: Category,
    /// What the manifest's `version=` says, or empty for a manifest that says
    /// nothing (round 40d).
    ///
    /// It is the app's own claim and the launcher does not check it: there is
    /// no version anywhere else to check it against. A row draws it where a
    /// book draws its format, and an app that names none gets the size of its
    /// image on the card instead - see [`meta_of`].
    pub version: String,
    /// Which tile glyph to draw. The manifest may say so with `icon=`; if it
    /// does not, we guess from the name, because an app that predates the key
    /// should still get something better than a blank tile.
    pub icon: i32,
    /// Lower-case extensions this app says it can open, from `opens=` in the
    /// manifest. Empty means the app claims nothing, and My Library will not
    /// hand it a file.
    ///
    /// This key is what replaced the txt reader's job. Before, a .txt was
    /// "the text reader's file" because there was exactly one app that could
    /// have wanted it, and the knowledge lived nowhere. Now KOReader's own
    /// manifest lists txt among the rest, so the routing is a line in a file
    /// that ships with the app rather than a rule compiled into the launcher.
    pub opens: Vec<String>,
    pub exec: std::path::PathBuf,
    pub dir: std::path::PathBuf,
    /// Does this app stay alive after it hands the panel back?
    ///
    /// `resident=yes` in the manifest, and it is a CLAIM about the app rather
    /// than a request to the launcher: an app that says yes has implemented
    /// both halves of the residency handshake in docs/apps.md section 4a - it
    /// parks on SIGUSR1 and comes back on SIGUSR2 - and an app that says
    /// nothing is started and reaped exactly as every app was before round 9.
    ///
    /// The key exists because the launcher cannot find this out by looking. A
    /// process that has closed the framebuffer and a process that is about to
    /// exit are the same thing from the outside, and guessing wrong either way
    /// is a device with two programs on one panel or a reader waiting on a
    /// launcher that will never draw again.
    pub resident: bool,
    /// Is this the SYSTEM app for what it does, rather than a tile?
    ///
    /// `system=yes` in the manifest (round 21). A system app is registered
    /// exactly as every other app is - its `opens=` still claims files from My
    /// Library, it is still handed the panel, it can still be resident - and
    /// it is not shown in My Apps, not counted there, and not offered by
    /// search as an app. There is exactly one today, our own reader, and the
    /// ruling behind it is in `docs/plans/round-21-home-as-stock.md` section
    /// 1: My Apps is where a reader keeps KOReader and the Terminal, and the
    /// reader every book opens in is not one of those.
    ///
    /// It is a claim about the app's ROLE and not a permission: nothing here
    /// is trusted differently, and docs/apps.md section 3 still says there is
    /// no security posture at all.
    pub system: bool,
    /// True for an app the launcher IS rather than one it starts.
    ///
    /// There is exactly one, the Terminal, and it is a tile in My Apps like
    /// any other because that is what it is to a reader: a thing you open from
    /// the grid. What is different is invisible from the
    /// outside - no fork, no exec, no panel handover, because it never leaves
    /// this process - and the whole of that difference is one branch at the
    /// launch site. See [`builtin_terminal`].
    pub builtin: bool,
}

impl InstalledApp {
    /// Does this app claim a file with this extension? Case-insensitive,
    /// because p3 is vfat and `BOOK.EPUB` is the same file as `book.epub`.
    pub fn claims(&self, ext: &str) -> bool {
        let ext = ext.to_ascii_lowercase();
        self.opens.iter().any(|e| *e == ext)
    }
}

/// icon= names, in the order ui/list.slint's `AppPlate` draws them.
///
/// 0 is the book, which is what an app that says nothing gets, and the guess
/// under it is a last resort for a manifest with no `icon=` at all: it reads
/// the app's own NAME, which is the only other thing there is to go on.
/// "calculator" and 4 are round 41a's addition and the first glyph in this set
/// that is not about the card or the device; 5, 6 and 7 are round 41b's three
/// games and the first that are about neither the card, the device nor a piece
/// of stationery. 8 is round 41c's Notes, and it is the first mark in this set
/// for a thing the reader MAKES rather than a thing the device holds. 9 and 10
/// are round 41d's two more games. 11 is round 63's Reading stats, and it is
/// not a new drawing: it is the CARD'S OWN BARS, the mark the Reading stats
/// card at the foot of Home draws for its week form, because the app and that
/// card are the same records read the same way.
pub fn icon_index(name: &str, declared: Option<&str>) -> i32 {
    if let Some(d) = declared {
        return match d.trim() {
            "text" => 1,
            "folder" => 2,
            "terminal" => 3,
            "calculator" => 4,
            "chess" => 5,
            "sudoku" => 6,
            "tiles" => 7,
            "notes" => 8,
            "blocks" => 9,
            "fiveletters" => 10,
            "stats" => 11,
            "listen" => 12,
            "share" => 13,
            "minesweeper" => 14,
            "solitaire" => 15,
            "pomodoro" => 16,
            _ => 0,
        };
    }
    let n = name.to_ascii_lowercase();
    if n.contains("pomodoro") { return 16; }
    if n.contains("solitaire") { return 15; }
    if n.contains("minesweeper") { return 14; }
    if n.contains("stat") {
        return 11;
    }
    if n.contains("calc") {
        4
    } else if n.contains("chess") {
        5
    } else if n.contains("sudoku") {
        6
    } else if n.contains("2048") {
        7
    } else if n.contains("block") {
        9
    } else if n.contains("five letters") || n.contains("fiveletters") {
        10
    } else if n.contains("note") {
        8
    } else if n.contains("term") || n.contains("shell") {
        3
    } else if n.contains("file") {
        2
    } else if n.contains("text") || n.contains("txt") {
        1
    } else {
        0
    }
}

/// Parse one `app.conf`. Unknown keys are ignored, exactly as the contract
/// promises, so a manifest written for a later launcher still starts here.
pub fn read_manifest(dir: &std::path::Path) -> Option<InstalledApp> {
    let conf = dir.join("app.conf");
    let text = std::fs::read_to_string(&conf).ok()?;
    let mut name = None;
    let mut exec = None;
    let mut blurb = String::new();
    let mut icon: Option<String> = None;
    let mut opens: Vec<String> = Vec::new();
    let mut resident = false;
    let mut system = false;
    let mut category = Category::default();
    let mut version = String::new();

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim() {
            "name" => name = Some(v.trim().to_string()),
            "exec" => exec = Some(v.trim().to_string()),
            "blurb" => blurb = v.trim().to_string(),
            // ROUND 40d. The app's own version, drawn on its row where a book
            // draws its format. Taken as written: it is the app's claim about
            // itself and there is nothing on this device to check it against,
            // which is exactly what `blurb=` and `licence=` already are.
            "version" => version = v.trim().to_string(),
            "icon" => icon = Some(v.trim().to_string()),
            // Space or comma separated, with or without a leading dot, so a
            // manifest can be written the way its author expects.
            "opens" => {
                opens = v
                    .split(|c: char| c.is_whitespace() || c == ',')
                    .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
                    .filter(|e| !e.is_empty())
                    .collect()
            }
            // ROUND 9. `yes` and nothing else, and a value that is not `yes`
            // is REPORTED rather than quietly read as no: a manifest that
            // meant to ask for residency and spelt it `true` would otherwise
            // get the old behaviour with nothing to say why.
            "resident" => {
                let v = v.trim();
                resident = v.eq_ignore_ascii_case("yes");
                if !resident && !v.eq_ignore_ascii_case("no") {
                    say!(
                        "libra2-launcher2: {}: resident={v:?} is not yes or no, so this app \
                         is started and reaped like any other",
                        conf.display()
                    );
                }
            }
            // ROUND 21, and the same shape `resident` has for the same
            // reason: a manifest that meant to say `system` and spelt it
            // `true` would otherwise get the old behaviour with nothing to
            // say why.
            "system" => {
                let v = v.trim();
                system = v.eq_ignore_ascii_case("yes");
                if !system && !v.eq_ignore_ascii_case("no") {
                    say!(
                        "libra2-launcher2: {}: system={v:?} is not yes or no, so this app \
                         is a tile in My Apps like any other",
                        conf.display()
                    );
                }
            }
            // ROUND 40, and the same shape the two keys above have for the
            // same reason: a manifest that meant `Games` and spelt it
            // `Arcade` would otherwise be filed under Tools with nothing to
            // say why. The word is matched case-insensitively, because this
            // file is hand written.
            "category" => {
                let v = v.trim();
                match Category::of_word(v) {
                    Some(c) => category = c,
                    None => say!(
                        "libra2-launcher2: {}: category={v:?} is not a category this build \
                         knows, so this app is in {}",
                        conf.display(),
                        Category::default().as_str()
                    ),
                }
            }
            _ => {}
        }
    }

    let name = name?;
    let exec_path = dir.join(exec?);
    // The contract says the launcher skips - and logs - an app whose exec is
    // not executable, rather than offering a tile that cannot start.
    let runnable = std::fs::metadata(&exec_path)
        .map(|m| {
            use std::os::unix::fs::PermissionsExt;
            m.is_file() && m.permissions().mode() & 0o111 != 0
        })
        .unwrap_or(false);
    if !runnable {
        say!("libra2-launcher2: {} has no runnable exec, skipped", dir.display());
        return None;
    }

    let icon = icon_index(&name, icon.as_deref());
    Some(InstalledApp {
        name,
        blurb,
        category,
        version,
        icon,
        opens,
        exec: exec_path,
        dir: dir.to_path_buf(),
        resident,
        system,
        builtin: false,
    })
}

/// The Terminal.
///
/// It is an app in the grid and a page in the launcher, and both halves of
/// that are deliberate. docs/apps.md says an app is a directory with an
/// `app.conf`, and this one has neither, so it could have been shipped as
/// /apps/terminal with a two-line wrapper. It is not, for a reason the app
/// contract itself makes: an app gets the panel handed to it and the launcher
/// stops drawing while it runs. A terminal needs the on-screen keyboard, and
/// the keyboard is the launcher's - it dispatches Slint key events at this
/// window. An out-of-process terminal would need its own keyboard, its own
/// renderer and its own EPDC handling, which is three copies of what is
/// already here.
///
/// So it appears in the model beside the installed apps, sorts FIRST because
/// it is the one entry that is always there and a tile that moves when
/// something else is installed is a tile a reader has to look for, and the
/// launch site branches on `builtin` rather than forking.
pub fn builtin_terminal() -> InstalledApp {
    InstalledApp {
        name: "Terminal".into(),
        blurb: "A shell on this device".into(),
        // NO VERSION, because it has no manifest and no release of its own: it
        // is a page of this launcher, so its version is the launcher's and a
        // number here would be a second answer to that. Its row says
        // "Built in" instead, which is the true thing (see `meta_of`).
        version: String::new(),
        // THE SYSTEM ROW, and by the same argument that makes this app a tile
        // at all: a shell is not a thing a reader opens to read with and not a
        // tool for the books on the card, it is the way to the device itself.
        // It is a word about where the tile stands and not a permission, which
        // is `system=yes`'s job and a different key (docs/apps.md section 3).
        category: Category::System,
        // The terminal glyph, by number rather than by guessing from the name,
        // for the same reason a manifest's icon= key beats the guess.
        icon: 3,
        // It claims no file, which is right: a shell opens nothing from My
        // Library, so `claimant` never picks it for one.
        opens: Vec::new(),
        exec: std::path::PathBuf::new(),
        // A name rather than a path, because there is no directory. It is the
        // app's identity under the contract, and what `app_at` matches on when
        // the launcher asks which app a parked child is.
        dir: std::path::PathBuf::from("terminal"),
        // It never leaves this process, so there is nothing to keep alive and
        // nothing to park. Residency is about a CHILD that holds the panel.
        resident: false,
        // And it is a TILE. The ruling that made the reader a system app named
        // the Terminal as one of the two things My Apps is for.
        system: false,
        builtin: true,
    }
}

/// The app that claims `ext`, or none.
///
/// First match wins, and the scan order is stable (see scan_apps), so which
/// app opens a .epub cannot change between boots because a directory listing
/// came back in a different order.
pub fn claimant<'a>(apps: &'a [InstalledApp], ext: &str) -> Option<&'a InstalledApp> {
    apps.iter().find(|a| a.claims(ext))
}

/// Every app under the given roots, in the order the home grid shows them.
///
/// Roots are a parameter rather than the two constants, so the preview harness
/// can point the same scanner at the repository's own `mainline/apps` and get
/// the answer the device gets. A root that does not exist is skipped: on the
/// device `/apps-user` may legitimately be empty or absent.
pub fn scan_apps(roots: &[&std::path::Path]) -> Vec<InstalledApp> {
    let mut out = Vec::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else { continue };
        let mut dirs: Vec<_> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        dirs.sort();
        for d in dirs {
            if d.is_dir() {
                if let Some(a) = read_manifest(&d) {
                    out.push(a);
                }
            }
        }
    }
    out
}

/// Every app the launcher offers: the built-in Terminal, then the directories.
///
/// Separate from [`scan_apps`] rather than folded into it, because that
/// function answers a different question - what is INSTALLED under these roots
/// - and its tests are the ones that hold the shipped image to its manifest.
/// A scanner that quietly added an entry no directory contains would make
/// those tests lie.
pub fn offered(roots: &[&std::path::Path]) -> Vec<InstalledApp> {
    let mut out = vec![builtin_terminal()];
    out.extend(scan_apps(roots));
    out
}

/// Where the card keeps the app images (round 25, docs/apps.md section 2).
///
/// The same drop point `libra2-appsync` and `libra2-appmount` read and
/// `libra2-update` writes. It is here because My Apps' own menu has to answer
/// one question the app directory cannot: can this app be taken off.
pub const CARD_APPS: &str = "/mnt/onboard/libra2-linux/apps";

/// Overridable in the field without a rebuild, in the tradition of LIBRA2_WIFI,
/// and it is what lets the preview harness point this at a directory it made.
pub fn card_apps_dir() -> std::path::PathBuf {
    crate::platform::storage::AppRoots::from_env().card_apps(std::path::Path::new(CARD_APPS))
}

/// Can this app be taken off the device, and what is it called on the card?
///
/// AN APP IS REMOVABLE WHEN ITS IMAGE IS ON THE CARD, and that is the whole
/// test. Three things are not:
///
///   the built-in Terminal, which is a page of this launcher and no file at
///     all (there is nothing to delete and no tile to lose);
///   a system app on p1, which the build put there and only a build can take
///     away - a reader who deleted one would have a device the next update
///     put back, and a Remove that lied about what it had done;
///   an app unpacked from a `<name>.tar.gz`, whose artifact is the archive on
///     the card and not the directory. That case has an answer and it is not
///     this round's: this returns None and the menu does not offer Remove.
///
/// The name it returns is the image's stem, which is what `libra2-update
/// remove-app` takes and what the app mounts under, so the launcher passes the
/// helper a word the helper already knows.
pub fn removable(app: &InstalledApp, card: &std::path::Path) -> Option<String> {
    if app.builtin {
        return None;
    }
    let stem = app.dir.file_name()?.to_str()?.to_string();
    if card.join(format!("{stem}.img")).is_file() {
        return Some(stem);
    }
    None
}

/// Which of them My Apps shows, as indices into the list itself.
///
/// INDICES AND NOT A SECOND LIST, and that is the whole of the design. A
/// system app is still in `apps` - My Library routes a tapped book to it,
/// Home's row opens it, the launch site looks it up, the resident cell holds
/// its directory - so the launcher keeps one list and one index space, and
/// this says which of them a grid may draw. A filtered copy would have its own
/// numbering, and the tile a finger landed on would stop being the app the
/// loop starts the moment anything became invisible.
///
/// The order is the list's own order, so the grid, the pager and the focus
/// ring all move exactly as they did.
pub fn visible(apps: &[InstalledApp]) -> Vec<usize> {
    apps.iter().enumerate().filter(|(_, a)| !a.system).map(|(i, _)| i).collect()
}

// --- MY APPS, IN MY LIBRARY'S REGISTER (round 40d) ---------------------------
//
// Ruled on 6 September 2026: "best to reuse the design language layout and tabs
// from My Library instead for My Apps". So round 24's grid and round 40's rows
// of tiles are one LIST in stock's own My Books register: All and the
// categories as tabs, a Sort line under them, and one row per app.
//
// EVERY INDEX HERE IS AN INDEX INTO THE MODEL, which is the list of apps My
// Apps draws - `visible`'s answer, mapped through the launcher's own list.
// Round 21's rule is unchanged and this is why it is written down again: a
// screen that held its own copy of the apps would have its own numbering, and
// the row a finger landed on would stop being the app the loop starts.

/// A tab of My Apps: everything, or one category.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    All,
    Of(Category),
}

/// How many slots the strip has: All and the four categories.
///
/// THE STRIP IS ALWAYS FIVE SLOTS WIDE and a category with no app in it is an
/// EMPTY one. That is what lets `ui/app.slint` measure the five words once and
/// hand out five columns: the tabs a device shows depend on what is installed,
/// and a strip whose length changed would be a strip whose columns had to be
/// measured again for every arrangement.
pub const TAB_SLOTS: usize = 1 + Category::ALL.len();

impl Tab {
    /// The word on the strip.
    pub fn label(self) -> &'static str {
        match self {
            Tab::All => "All",
            Tab::Of(c) => c.as_str(),
        }
    }

    /// Which of the five slots this tab is drawn in. All is first and a
    /// category keeps its place in [`Category::ALL`], so a tab never moves
    /// under a finger when something is installed.
    pub fn slot(self) -> usize {
        match self {
            Tab::All => 0,
            Tab::Of(c) => 1 + Category::ALL.iter().position(|k| *k == c).unwrap_or(0),
        }
    }

    /// And the way back, which is what a tap on the strip carries.
    pub fn of_slot(slot: usize) -> Option<Tab> {
        match slot {
            0 => Some(Tab::All),
            n => Category::ALL.get(n - 1).copied().map(Tab::Of),
        }
    }

    /// Does this tab show an app in this category?
    pub fn holds(self, category: Category) -> bool {
        match self {
            Tab::All => true,
            Tab::Of(c) => c == category,
        }
    }
}

/// The tabs a device with these apps shows: All, then every category that has
/// an app in it, in [`Category::ALL`]'s order.
///
/// ALL IS ALWAYS THERE, even on a device with no apps at all: it is the tab the
/// screen opens on and the one the empty page is said under. A category with
/// nothing in it is not a tab, for the reason an empty category was not a row -
/// a word over nothing says the device has a kind of app it has none of.
pub fn tabs(cats: &[Category]) -> Vec<Tab> {
    let mut out = vec![Tab::All];
    out.extend(
        Category::ALL
            .into_iter()
            .filter(|c| cats.contains(c))
            .map(Tab::Of),
    );
    out
}

/// The five slots as the strip draws them, with an empty label for a category
/// no app is in.
pub fn tab_slots(cats: &[Category]) -> [&'static str; TAB_SLOTS] {
    let mut out = [""; TAB_SLOTS];
    for tab in tabs(cats) {
        out[tab.slot()] = tab.label();
    }
    out
}

/// The one sort there is, which is why the line under the strip is a label.
///
/// It is still a chip and still opens a chooser, with one row in it and the
/// tick on that row. A word set in the same register that could not be pressed
/// would be the only dead control on this screen; a chooser with one row is an
/// honest answer to "what else could this be sorted by", which is nothing yet.
pub const SORT: &str = "Name";

/// What a row says on the right when the app's image is not on the card.
///
/// The built-in Terminal, which is a page of this launcher and no file at all,
/// and an app the p1 build put there, which only a build can take away. Both
/// are the device's own, which is what the words say.
///
/// TWO WORDS AND NOT THE CATEGORY AGAIN (round 41a). It was `SYSTEM` until
/// this round, and round 40d recorded the result as a known wart: a system
/// app's row carried `SYSTEM` on the first line, as its category, and `SYSTEM`
/// again on the second, as its meta. A row that says one thing twice has told
/// the reader nothing with the second line, and the second line is the one
/// place on that row where a version or a size goes. `Built in` is the true
/// answer to the question that line asks - where did this app come from - and
/// it cannot collide with a category, because no category is a sentence.
pub const SYSTEM_META: &str = "Built in";

/// The heading and the sentence on a device with no apps at all.
///
/// It is a real state and not a defensive stub: the p1 build refuses to make an
/// image with no apps in it, but /apps-user is filled from the card at boot and
/// a reader can empty it.
pub const EMPTY_HEAD: &str = "No apps yet";
pub const EMPTY_LINE: &str =
    "Add apps is on the menu at the right of the row above.";

/// The glyph's box on a plate this wide.
///
/// ROUND 24'S PROPORTION, AT ANY SIZE. It chose 224 on a 264 px plate: 85 per
/// cent of the plate for the box, which puts the widest of the four marks at
/// about 62 per cent of the plate's width - a mark that holds the plate the way
/// a cover does rather than floating in it. `AppPlate` in ui/list.slint does
/// this same arithmetic, and this is it in Rust for the two harnesses, which
/// read the pen off the glyph a plate actually draws.
pub fn glyph_box(plate_w: f32) -> f32 {
    (plate_w * 224.0 / 264.0).round()
}

/// What a row says under the category: the version, the size, or "Built in".
///
/// THREE ANSWERS AND THEY ARE IN THIS ORDER FOR ONE REASON: the truest thing
/// first. A manifest that names its version has told us what this app IS, and
/// that is what a reader is looking for; an app that names none still has a
/// size, and the size on the CARD is the number that matters, because it is
/// what a Remove would give back. An app with neither is one the device owns.
///
/// It is not a fallback chain dressed up as one: none of the three is a guess
/// at what another would have said.
///
/// AND THE THIRD IS NEVER THE CATEGORY AGAIN, which is round 41a's one change
/// to this function's behaviour and none at all to its shape: see
/// [`SYSTEM_META`].
pub fn meta_of(version: &str, image: Option<u64>) -> String {
    let version = version.trim();
    if !version.is_empty() {
        return version.to_string();
    }
    match image {
        Some(bytes) => crate::files::fmt_size(bytes),
        None => SYSTEM_META.to_string(),
    }
}

/// How big this app's image on the card is, or none when there is not one.
///
/// [`removable`]'s own question asked for a number: an app is removable when
/// its image is on the card, and the size of that image is what a Remove would
/// give back. One function would have answered both, and there are two because
/// the menu wants a name and the row wants a size.
pub fn image_size(app: &InstalledApp, card: &std::path::Path) -> Option<u64> {
    let stem = removable(app, card)?;
    std::fs::metadata(card.join(format!("{stem}.img"))).ok().map(|m| m.len())
}

/// One app as My Apps' list draws it: everything finished.
///
/// The row draws four strings and a glyph and composes none of them, which is
/// this UI's rule. `category` is the caps word, `meta` is [`meta_of`]'s answer,
/// and `blurb` is the manifest's own sentence in the manifest's own case -
/// which is round 40d's one change to it, because the blurb sits where a book's
/// author sits now and not in a caps line under a plate.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Listing {
    pub name: String,
    pub blurb: String,
    pub category: Category,
    pub icon: i32,
    pub meta: String,
}

/// One installed app as a row.
pub fn listing(app: &InstalledApp, card: &std::path::Path) -> Listing {
    Listing {
        name: app.name.clone(),
        blurb: app.blurb.clone(),
        category: app.category,
        icon: app.icon,
        meta: meta_of(&app.version, image_size(app, card)),
    }
}

/// Which apps are on this tab, in the order the list shows them.
///
/// BY NAME, because the chip says Name and a chip that said one thing while the
/// list did another would be a lie a reader can see. Scan order breaks a tie,
/// so two apps with the same name come out in the order the device found them
/// rather than in whichever order the sort happened to leave them.
pub fn on_tab(list: &[Listing], tab: Tab) -> Vec<usize> {
    let mut out: Vec<usize> = list
        .iter()
        .enumerate()
        .filter(|(_, l)| tab.holds(l.category))
        .map(|(i, _)| i)
        .collect();
    out.sort_by(|a, b| {
        list[*a]
            .name
            .to_lowercase()
            .cmp(&list[*b].name.to_lowercase())
            .then_with(|| a.cmp(b))
    });
    out
}

/// The rows of a row's own menu, and what each of them does.
///
/// Open and Details always, Remove only where there is something to remove -
/// which is [`removable`]'s question and not a guess. All three act, which is
/// why all three are drawn: the house rule is that nothing appears on this
/// glass that cannot do anything, and a greyed Remove on the built-in Terminal
/// would be the one dead control on the screen.
pub fn row_menu(removable: bool) -> Vec<&'static str> {
    let mut out = vec!["Open", "Details"];
    if removable {
        out.push("Remove");
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowAction {
    Open,
    Details,
    Remove,
}

impl RowAction {
    /// What row `i` of [`row_menu`] does. Named rather than numbered at the
    /// call site, because the menu is drawn from that list and a second list of
    /// words would be a second thing to keep in step.
    pub fn of_row(i: usize, removable: bool) -> Option<RowAction> {
        match (i, removable) {
            (0, _) => Some(RowAction::Open),
            (1, _) => Some(RowAction::Details),
            (2, true) => Some(RowAction::Remove),
            _ => None,
        }
    }
}

/// The overflow at the right of the sort line.
///
/// Add apps is where it went when the tile menu stopped being a tile's: it is
/// about the SCREEN and not about one app, which is what an overflow is for and
/// is why a row's own menu never carried it comfortably. Tile style is round
/// 35's chooser, moved off the Device information page to the screen it is
/// about - a reader choosing how their apps look should be looking at them.
pub fn overflow() -> Vec<&'static str> {
    vec!["Add apps", "Tile style"]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OverflowAction {
    AddApps,
    TileStyle,
}

impl OverflowAction {
    pub fn of_row(i: usize) -> Option<OverflowAction> {
        match i {
            0 => Some(OverflowAction::AddApps),
            1 => Some(OverflowAction::TileStyle),
            _ => None,
        }
    }
}

/// What the details sheet says about an app, in the order it draws them.
///
/// Composed here rather than in the .slint for the reason every other formatted
/// value in this UI is: a size and a list of extensions are not words, and a
/// .slint that joined them would be a second opinion about what a size looks
/// like. It is `library::details_rows` said about an app.
///
/// WHAT IS NOT HERE: `resident=` and `system=`, which are claims an app makes
/// to the launcher about how it is started, and mean nothing to a reader. The
/// rows are what a reader could act on or would recognise.
pub fn details_rows(app: &InstalledApp, card: &std::path::Path) -> Vec<(String, String)> {
    let mut rows = vec![("Category".to_string(), app.category.as_str().to_string())];
    if !app.version.trim().is_empty() {
        rows.push(("Version".to_string(), app.version.trim().to_string()));
    }
    match image_size(app, card) {
        Some(bytes) => rows.push(("On the card".to_string(), crate::files::fmt_size(bytes))),
        None => rows.push(("Installed by".to_string(), "the system".to_string())),
    }
    if !app.opens.is_empty() {
        rows.push(("Opens".to_string(), app.opens.join(", ")));
    }
    if !app.builtin {
        rows.push(("Directory".to_string(), app.dir.display().to_string()));
    }
    rows
}

/// What the details sheet says when the manifest carries no `blurb=`.
///
/// The shipping case: mainline/apps/koreader/app.conf had none for two rounds.
/// A blank pane would read as a sheet that failed to load; this says the app
/// carries no line, which is the true thing.
pub const NO_BLURB: &str = "This app carries no description.";

#[cfg(test)]
mod ask_tests {
    use super::*;

    #[test]
    fn a_request_is_the_whole_path_on_an_open_line() {
        assert_eq!(
            parse_ask("open=/mnt/onboard/books/regime-change.epub\n"),
            Some(std::path::PathBuf::from("/mnt/onboard/books/regime-change.epub"))
        );
    }

    #[test]
    fn a_file_with_nothing_in_it_asks_for_nothing() {
        assert_eq!(parse_ask(""), None);
        assert_eq!(parse_ask("\n\n"), None);
        assert_eq!(parse_ask("open=\n"), None);
    }

    #[test]
    fn keys_this_launcher_does_not_know_are_stepped_over() {
        // An app written for a later contract still gets its file opened.
        assert_eq!(
            parse_ask("from=files\nopen=/mnt/onboard/a.epub\nwhen=1757000000\n"),
            Some(std::path::PathBuf::from("/mnt/onboard/a.epub"))
        );
    }

    #[test]
    fn a_relative_path_is_refused_rather_than_resolved() {
        // There is no working directory to resolve one against, and guessing
        // at one is how a launcher opens a file nobody named.
        assert_eq!(parse_ask("open=books/a.epub\n"), None);
        assert_eq!(parse_ask("open=../../etc/passwd\n"), None);
    }

    #[test]
    fn the_first_open_line_wins_and_the_rest_are_ignored() {
        assert_eq!(
            parse_ask("open=/a.epub\nopen=/b.epub\n"),
            Some(std::path::PathBuf::from("/a.epub"))
        );
    }

    #[test]
    fn a_request_that_is_read_is_taken_away() {
        let dir = std::env::temp_dir().join(format!("libra2-ask-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("ask");
        std::fs::write(&path, "open=/mnt/onboard/books/a.epub\n").unwrap();
        assert_eq!(
            take_ask(&path),
            Some(std::path::PathBuf::from("/mnt/onboard/books/a.epub"))
        );
        assert!(!path.exists(), "a request left behind would be read again next launch");
        assert_eq!(take_ask(&path), None, "and asking again finds nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    /// A scratch app directory. Built by hand rather than with a helper crate:
    /// this binary has three dependencies and none of them is tempfile.
    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("libra2-apps-test-{}-{}", tag, std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).expect("scratch root");
            Scratch(p)
        }

        /// One app directory with the given app.conf. `runnable` decides
        /// whether the exec gets its execute bit, which is the one thing the
        /// contract says makes an app real.
        fn app(&self, dir: &str, conf: &str, exec: &str, runnable: bool) -> std::path::PathBuf {
            let d = self.0.join(dir);
            std::fs::create_dir_all(&d).expect("app dir");
            std::fs::write(d.join("app.conf"), conf).expect("app.conf");
            let e = d.join(exec);
            let mut f = std::fs::File::create(&e).expect("exec");
            f.write_all(b"#!/bin/sh\nexit 0\n").expect("exec body");
            drop(f);
            let mode = if runnable { 0o755 } else { 0o644 };
            std::fs::set_permissions(&e, std::fs::Permissions::from_mode(mode))
                .expect("exec mode");
            d
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// One row of the list, for the checks that are about the list rather than
    /// about a manifest. The meta line is what a device the build made says.
    fn probe(name: &str, category: Category) -> Listing {
        Listing {
            name: name.to_string(),
            blurb: "a probe".to_string(),
            category,
            icon: 0,
            meta: SYSTEM_META.to_string(),
        }
    }

    fn fake(dir: &str, name: &str, icon: i32, opens: &[&str]) -> InstalledApp {
        InstalledApp {
            name: name.into(),
            blurb: String::new(),
            category: Category::default(),
            version: String::new(),
            icon,
            opens: opens.iter().map(|s| s.to_string()).collect(),
            exec: std::path::PathBuf::from(dir).join("go.sh"),
            dir: std::path::PathBuf::from(dir),
            resident: false,
            system: false,
            builtin: false,
        }
    }

    /// Round 9: the key that says an app implements the residency handshake,
    /// and what happens to a manifest that gets it wrong.
    #[test]
    fn residency_is_a_claim_the_manifest_makes_and_nothing_else() {
        let s = Scratch::new("resident");
        s.app("a-plain", "name=Plain\nexec=go.sh\n", "go.sh", true);
        s.app("b-yes", "name=Resident\nexec=go.sh\nresident=yes\n", "go.sh", true);
        s.app("c-no", "name=Not\nexec=go.sh\nresident=no\n", "go.sh", true);
        // A manifest from somewhere else, spelling it a way this build does
        // not take. It is read as no, and read_manifest says so.
        s.app("d-true", "name=Wrong\nexec=go.sh\nresident=true\n", "go.sh", true);
        // Case is not the manifest author's problem.
        s.app("e-caps", "name=Shouty\nexec=go.sh\nresident=YES\n", "go.sh", true);

        let found = scan_apps(&[s.0.as_path()]);
        let by: Vec<(&str, bool)> =
            found.iter().map(|a| (a.name.as_str(), a.resident)).collect();
        assert_eq!(
            by,
            vec![
                ("Plain", false),
                ("Resident", true),
                ("Not", false),
                ("Wrong", false),
                ("Shouty", true),
            ]
        );
        // And the one app that is not a process cannot be resident, whatever
        // anybody writes anywhere.
        assert!(!builtin_terminal().resident);
    }

    /// Round 21: the key that takes an app out of My Apps and leaves
    /// everything else about it exactly where it was.
    #[test]
    fn a_system_app_is_registered_and_is_not_a_tile() {
        let s = Scratch::new("system");
        s.app("a-plain", "name=Plain\nexec=go.sh\nopens=epub\n", "go.sh", true);
        s.app(
            "b-reader",
            "name=Reader\nexec=go.sh\nopens=epub fb2\nsystem=yes\n",
            "go.sh",
            true,
        );
        s.app("c-no", "name=Not\nexec=go.sh\nsystem=no\n", "go.sh", true);
        // Spelled a way this build does not take: read as no, and said so.
        s.app("d-true", "name=Wrong\nexec=go.sh\nsystem=true\n", "go.sh", true);
        s.app("e-caps", "name=Shouty\nexec=go.sh\nsystem=YES\n", "go.sh", true);

        let found = scan_apps(&[s.0.as_path()]);
        let by: Vec<(&str, bool)> = found.iter().map(|a| (a.name.as_str(), a.system)).collect();
        assert_eq!(
            by,
            vec![
                ("Plain", false),
                ("Reader", true),
                ("Not", false),
                ("Wrong", false),
                ("Shouty", true),
            ]
        );

        // WHAT THE KEY DOES AND WHAT IT DOES NOT. My Apps skips the two that
        // claim it, by index into the same list...
        let shown: Vec<&str> =
            visible(&found).iter().map(|i| found[*i].name.as_str()).collect();
        assert_eq!(shown, vec!["Plain", "Not", "Wrong"]);
        assert_eq!(visible(&found).len(), 3, "and the count is the count of tiles");

        // ...and the app is otherwise registered in full: it still claims the
        // files its manifest claims, and My Library still routes a tapped book
        // to whichever app claims it first in scan order.
        assert!(found[1].claims("fb2"));
        assert_eq!(claimant(&found, "fb2").map(|a| a.name.as_str()), Some("Reader"));
        // The one app that is not a process is a tile by construction.
        assert!(!builtin_terminal().system);
        // And with nothing hidden, the map is every app in its own order.
        let plain = vec![fake("a", "A", 0, &[]), fake("b", "B", 0, &[])];
        assert_eq!(visible(&plain), vec![0, 1]);
    }

    #[test]
    fn the_terminal_is_offered_first_and_is_always_offered() {
        // With nothing installed at all, which is a state /apps-user can
        // genuinely reach, and with an app installed beside it. Either way the
        // Terminal is entry zero, so its tile does not move under a finger
        // when something else appears.
        let nowhere = std::path::Path::new("/nonexistent-apps-root");
        let only = offered(&[nowhere]);
        assert_eq!(only.len(), 1);
        assert_eq!(only[0].name, "Terminal");
        assert!(only[0].builtin);

        let s = Scratch::new("offered");
        s.app("aaa-reader", "name=Another Reader\nexec=go.sh\nopens=epub\n", "go.sh", true);
        let both = offered(&[s.0.as_path()]);
        let names: Vec<&str> = both.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, vec!["Terminal", "Another Reader"]);
        assert!(!both[1].builtin, "an app under a root is not built in");
    }

    #[test]
    fn a_manifest_with_no_icon_key_guesses_from_the_name() {
        assert_eq!(icon_index("KOReader", None), 0);
        assert_eq!(icon_index("Terminal", None), 3);
        assert_eq!(icon_index("Busybox Shell", None), 3);
        assert_eq!(icon_index("Files", None), 2);
        assert_eq!(icon_index("Text Reader", None), 1);
        assert_eq!(icon_index("Calculator", None), 4);
        // Round 41b's three, guessed from the name the same way.
        assert_eq!(icon_index("Chess", None), 5);
        assert_eq!(icon_index("Sudoku", None), 6);
        assert_eq!(icon_index("2048", None), 7);
        // And round 41c's, which is the one glyph in this set for a thing the
        // reader makes.
        assert_eq!(icon_index("Notes", None), 8);
        // And round 41d's two.
        assert_eq!(icon_index("Blocks", None), 9);
        assert_eq!(icon_index("Five letters", None), 10);
    }

    #[test]
    fn a_declared_icon_beats_the_guess() {
        // The whole point of the key: an app whose NAME says nothing about
        // its glyph can still ask for one, and an app whose name misleads
        // can correct it.
        assert_eq!(icon_index("Notes", Some("text")), 1);
        assert_eq!(icon_index("Jottings", Some("notes")), 8);
        assert_eq!(icon_index("Terminal", Some("folder")), 2);
        assert_eq!(icon_index("Sums", Some("calculator")), 4);
        assert_eq!(icon_index("Anything", Some("chess")), 5);
        assert_eq!(icon_index("Anything", Some("sudoku")), 6);
        assert_eq!(icon_index("Anything", Some("tiles")), 7);
        assert_eq!(icon_index("Anything", Some("blocks")), 9);
        assert_eq!(icon_index("Anything", Some("fiveletters")), 10);
        // ROUND 63: the Reading stats app, on the card's own bars.
        assert_eq!(icon_index("Anything", Some("stats")), 11);
        assert_eq!(icon_index("Pomodoro", None), 16);
        assert_eq!(icon_index("Focus timer", Some("pomodoro")), 16);
        assert_eq!(icon_index("Reading stats", None), 11);
        // An unknown value is the book, not a blank tile.
        assert_eq!(icon_index("Whatever", Some("holographic")), 0);
        // And there are exactly eleven glyphs, which is what ui/list.slint's
        // AppPlate draws: a twelfth number here would be a blank plate.
        for i in [
            icon_index("a", Some("text")),
            icon_index("a", Some("folder")),
            icon_index("a", Some("terminal")),
            icon_index("a", Some("calculator")),
            icon_index("a", Some("chess")),
            icon_index("a", Some("sudoku")),
            icon_index("a", Some("tiles")),
            icon_index("a", Some("notes")),
            icon_index("a", Some("blocks")),
            icon_index("a", Some("fiveletters")),
            icon_index("a", None),
        ] {
            assert!((0..=11).contains(&i), "{i} is not a glyph AppPlate draws");
        }
    }

    #[test]
    fn the_shipped_manifest_is_the_one_the_launcher_reads() {
        // The regression this exists for is the preview harness drawing four
        // tiles when the image carries one. The repository's own app tree is
        // the authority, and this asserts what every home shot depends on:
        // which apps are there, and in which order the scan finds them.
        //
        // THE ORDER IS SCAN ORDER AND SCAN ORDER DECIDES A FORMAT. `claimant`
        // takes the FIRST app that claims an extension, and the directories
        // are sorted by name, so `files` sorting before `koreader` and
        // `reader` is exactly why the Files app claims nothing at all
        // (round 26, mainline/apps/files/app.conf). Round 41a put `calculator`
        // in front of all three and it claims nothing either, for the same
        // reason said the other way round: there is no file on this device a
        // calculator can open.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../apps")
            .canonicalize()
            .expect("mainline/apps must exist next to the launcher source");
        let found = scan_apps(&[dir.as_path()]);
        let names: Vec<&str> = found.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "2048",
                "Blocks",
                "Calculator",
                "Chess",
                "Cloud folder",
                "Files",
                "Five letters",
                "KOReader",
                "Listen",
                "LocalSend",
                "Minesweeper",
                "Notes",
                "Pomodoro",
                "Reader",
                "Solitaire",
                "Reading stats",
                "Sudoku",
            ],
            "mainline/apps must match the shipped manifest, including system helpers"
        );
        let cloud = found.iter().find(|app| app.name == "Cloud folder").unwrap();
        assert!(cloud.system, "the optional cloud helper must not become an app tile");
        // ROUND 41b PUT THREE MORE IN FRONT OF AND BEHIND THE EXISTING FOUR,
        // and not one of them claims a format: there is no file on this device
        // a chess board, a sudoku or a sliding-tile game can open, and an app
        // that claimed one would take it from the app that can read it.
        for a in &found {
            if matches!(
                a.name.as_str(),
                "2048"
                    | "Blocks"
                    | "Calculator"
                    | "Chess"
                    | "Files"
                    | "Five letters"
                    | "Listen"
                    | "LocalSend"
                    | "Minesweeper"
                    | "Solitaire"
                    | "Notes"
                    | "Pomodoro"
                    | "Reading stats"
                    | "Sudoku"
            ) {
                assert!(a.opens.is_empty(), "{} claims a format and must not", a.name);
            }
        }
        let icon_of = |name: &str| {
            found.iter().find(|a| a.name == name).unwrap_or_else(|| panic!("{name}")).icon
        };
        assert_eq!(icon_of("Calculator"), 4, "the Calculator's plate is the calculator glyph");
        assert_eq!(icon_of("Chess"), 5);
        assert_eq!(icon_of("Minesweeper"), 14);
        assert_eq!(icon_of("Solitaire"), 15);
        assert_eq!(icon_of("Sudoku"), 6);
        assert_eq!(icon_of("2048"), 7);
        assert_eq!(icon_of("Notes"), 8, "round 41c's own glyph");
        assert_eq!(icon_of("Blocks"), 9, "round 41d's first");
        assert_eq!(icon_of("Five letters"), 10, "and its second");
        // ROUND 63: the Reading stats app, on the Home card's own bars, and
        // filed under Reading because it is about books rather than a tool or
        // a game.
        assert_eq!(icon_of("Reading stats"), 11, "the card's own bars glyph");
        assert_eq!(
            found.iter().find(|a| a.name == "Reading stats").expect("stats").category,
            Category::Reading
        );
        assert_eq!(icon_of("KOReader"), 0, "KOReader's tile is the book glyph");
        // AND THE GAMES ARE FILED UNDER Games, which round 41b is the first
        // round to put anything in and round 41d takes to five.
        for name in ["Chess", "Sudoku", "2048", "Blocks", "Five letters"] {
            let a = found.iter().find(|a| a.name == name).expect(name);
            assert_eq!(a.category, Category::Games, "{name}");
        }
    }

    #[test]
    fn the_shipped_manifest_claims_plain_text_now_the_txt_reader_is_gone() {
        // The question the removal raises, answered by a file rather than by
        // a comment: with no text reader installed, what opens a .txt? This
        // asserts the answer is KOReader and that it is written in KOReader's
        // own manifest, so My Library routes a .txt somewhere real.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../apps")
            .canonicalize()
            .expect("mainline/apps");
        let found = scan_apps(&[dir.as_path()]);
        // Since 2026-09-03 (DEVIATIONS 400 and the routing ruling) the six
        // reflowable formats belong to this system's own reader and KOReader
        // keeps PDF, comics and the rest. Both halves are asserted so the
        // split cannot drift back in either manifest.
        //
        // THE PRODUCT'S NAME IS NOT WRITTEN HERE, and that is the rule rather
        // than a preference: it lives in usr/share/libra2-linux/os-name and
        // nowhere else that ships, so a rename cannot leave a stale copy in a
        // comment. tests/36-splash.sh greps the whole shipping tree for it,
        // and this line is the one that was failing it.
        let reader = claimant(&found, "txt").expect("something must claim .txt or a tap does nothing");
        assert_eq!(reader.name, "Reader");
        let ko = claimant(&found, "pdf").expect("something must claim .pdf");
        assert_eq!(ko.name, "KOReader");
        // The rest of what a reader actually puts on the card.
        for ext in ["epub", "pdf", "cbz", "mobi", "azw3", "djvu", "fb2"] {
            assert!(claimant(&found, ext).is_some(), "nothing claims .{ext}");
        }
        // Case-insensitive, because the card is vfat.
        assert!(reader.claims("TXT"));
        assert!(reader.claims("EPUB"));
        assert!(!ko.claims("epub"));
        assert!(ko.claims("CBZ"));
        // And neither claims what it cannot read.
        assert!(!ko.claims("mp3"));
        assert!(claimant(&found, "mp3").is_none());
    }

    #[test]
    fn the_opens_key_takes_dots_commas_and_spaces() {
        // Written three ways because three people will write it three ways,
        // and a manifest that silently claims nothing is a file tap that
        // silently does nothing.
        let s = Scratch::new("opens");
        let d = s.app(
            "a",
            "name=A\nexec=go.sh\nopens=.EPUB, pdf  cbz\n",
            "go.sh",
            true,
        );
        let a = read_manifest(&d).expect("a");
        assert_eq!(a.opens, vec!["epub", "pdf", "cbz"]);
        // No opens= at all is a legitimate app that simply claims nothing.
        let d2 = s.app("b", "name=B\nexec=go.sh\n", "go.sh", true);
        assert!(read_manifest(&d2).expect("b").opens.is_empty());
    }

    #[test]
    fn the_first_app_in_scan_order_wins_a_contested_extension() {
        // Two readers, both claiming epub. Which one opens the file must not
        // depend on what order the filesystem handed the directories back.
        let s = Scratch::new("contest");
        s.app("zeta", "name=Zeta\nexec=go.sh\nopens=epub\n", "go.sh", true);
        s.app("alpha", "name=Alpha\nexec=go.sh\nopens=epub\n", "go.sh", true);
        let found = scan_apps(&[s.0.as_path()]);
        assert_eq!(claimant(&found, "epub").expect("one of them").name, "Alpha");
    }

    #[test]
    fn the_text_reader_is_gone_and_stays_gone() {
        // Removal has to be asserted or it is only a deletion someone can
        // undo by copying a directory back in. The generic scan above would
        // pick it straight back up and put a second tile on home.
        // ONE MORE `..` SINCE ROUND 50: the manifest directory is this
        // crate's now, and this crate sits one level under the
        // workspace root.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../apps/txt-reader");
        assert!(
            !dir.exists(),
            "mainline/apps/txt-reader is back: the text reader was removed, \
             and nothing in the launcher would stop it appearing on home again"
        );
    }

    #[test]
    fn an_app_whose_exec_cannot_run_gets_no_tile() {
        // The contract's own rule. A tile that cannot start is worse than no
        // tile: it is a control that does nothing, which is the exact fault
        // the launcher rounds keep removing.
        let s = Scratch::new("unrunnable");
        s.app("broken", "name=Broken\nexec=go.sh\n", "go.sh", false);
        s.app("fine", "name=Fine\nexec=go.sh\n", "go.sh", true);
        let found = scan_apps(&[s.0.as_path()]);
        let names: Vec<&str> = found.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, vec!["Fine"]);
    }

    #[test]
    fn a_manifest_missing_name_or_exec_is_not_an_app() {
        let s = Scratch::new("incomplete");
        s.app("noname", "exec=go.sh\n", "go.sh", true);
        s.app("noexec", "name=No Exec\n", "go.sh", true);
        assert!(scan_apps(&[s.0.as_path()]).is_empty());
    }

    #[test]
    fn comments_and_unknown_keys_are_ignored_and_blurb_is_optional() {
        // Unknown keys must be ignored rather than fatal, or a manifest
        // written for a later launcher bricks this one. And a manifest with
        // no blurb= is the SHIPPING case: mainline/apps/koreader/app.conf has
        // none, so the tile on the device carries a name and no hint under
        // it. The preview must show that, not a hint someone invented.
        let s = Scratch::new("keys");
        let d = s.app(
            "app",
            "# a comment\nname=Thing\nexec=go.sh\nfuture-key=whatever\n",
            "go.sh",
            true,
        );
        let a = read_manifest(&d).expect("a name and an exec are all it takes");
        assert_eq!(a.name, "Thing");
        assert_eq!(a.blurb, "");
        let d2 = s.app("app2", "name=Thing 2\nexec=go.sh\nblurb=a hint\n", "go.sh", true);
        assert_eq!(read_manifest(&d2).expect("app2").blurb, "a hint");
    }

    #[test]
    fn apps_come_back_in_a_stable_order_across_roots() {
        // The home grid indexes into this list and the hit test taps by
        // index, so a scan whose order depends on the filesystem would move
        // apps under the reader's finger between boots.
        let sys = Scratch::new("sys");
        let user = Scratch::new("user");
        sys.app("zeta", "name=Zeta\nexec=go.sh\n", "go.sh", true);
        sys.app("alpha", "name=Alpha\nexec=go.sh\n", "go.sh", true);
        user.app("beta", "name=Beta\nexec=go.sh\n", "go.sh", true);
        let found = scan_apps(&[sys.0.as_path(), user.0.as_path()]);
        let names: Vec<&str> = found.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, vec!["Alpha", "Zeta", "Beta"]);
    }

    #[test]
    fn a_root_that_is_not_there_is_skipped_rather_than_fatal() {
        // /apps-user does not exist until appsync makes it, and a launcher
        // that refused to start over that would be a device with no UI.
        let s = Scratch::new("missing");
        s.app("one", "name=One\nexec=go.sh\n", "go.sh", true);
        let absent = s.0.join("nowhere");
        let found = scan_apps(&[s.0.as_path(), absent.as_path()]);
        assert_eq!(found.len(), 1);
    }

    // --- round 40d: the tabs, the rows, and what a row says ------------------

    /// The four are the ruling's four, in the ruling's order, and the caps word
    /// a row carries is the category's own word folded.
    #[test]
    fn the_four_categories_are_the_rulings_four_in_its_own_order() {
        let words: Vec<&str> = Category::ALL.iter().map(|c| c.as_str()).collect();
        assert_eq!(words, ["Reading", "Tools", "Games", "System"]);
        let bands: Vec<String> = Category::ALL.iter().map(|c| c.band()).collect();
        assert_eq!(bands, ["READING", "TOOLS", "GAMES", "SYSTEM"]);
        // The word is the word folded, and not a second list to keep in step.
        for c in Category::ALL {
            assert_eq!(c.band(), c.as_str().to_uppercase());
        }
    }

    /// A manifest's word comes back as its category, whatever case it is
    /// written in, and a word that is not one of the four comes back as none
    /// rather than as a guess.
    #[test]
    fn a_manifest_word_reads_back_case_insensitively_and_nothing_else_does() {
        for c in Category::ALL {
            assert_eq!(Category::of_word(c.as_str()), Some(c));
            assert_eq!(Category::of_word(&c.as_str().to_lowercase()), Some(c));
            assert_eq!(Category::of_word(&format!("  {}  ", c.as_str())), Some(c));
        }
        assert_eq!(Category::of_word("Arcade"), None);
        assert_eq!(Category::of_word(""), None);
        assert_eq!(Category::of_word("readingly"), None);
    }

    /// `category=` out of a real manifest, the default for a manifest that
    /// says nothing, and a word this build does not know read as the default
    /// rather than dropping the app.
    #[test]
    fn the_manifest_says_which_tab_an_app_is_under() {
        let s = Scratch::new("category");
        let named = s.app("a", "name=A\nexec=go.sh\ncategory=Games\n", "go.sh", true);
        let silent = s.app("b", "name=B\nexec=go.sh\n", "go.sh", true);
        let odd = s.app("c", "name=C\nexec=go.sh\ncategory=Arcade\n", "go.sh", true);
        let cased = s.app("d", "name=D\nexec=go.sh\ncategory=reading\n", "go.sh", true);
        assert_eq!(read_manifest(&named).expect("a").category, Category::Games);
        assert_eq!(read_manifest(&silent).expect("b").category, Category::Tools);
        assert_eq!(read_manifest(&odd).expect("c").category, Category::Tools);
        assert_eq!(read_manifest(&cased).expect("d").category, Category::Reading);
        // The default is a word this file states rather than the first
        // variant, and it is Tools.
        assert_eq!(Category::default(), Category::Tools);
        // And the Terminal, which has no manifest at all, is the device's own.
        assert_eq!(builtin_terminal().category, Category::System);
    }

    /// THE TAB SET: All, then every category that has an app in it, in
    /// `Category::ALL`'s order, with the empty ones absent.
    #[test]
    fn the_tabs_are_all_and_the_categories_that_have_an_app() {
        use Category::*;
        let two = tabs(&[System, Reading, Tools, Reading]);
        assert_eq!(two, vec![Tab::All, Tab::Of(Reading), Tab::Of(Tools), Tab::Of(System)]);
        let words: Vec<&str> = two.iter().map(|t| t.label()).collect();
        assert_eq!(words, ["All", "Reading", "Tools", "System"], "Games has nothing in it");

        // One category is All and that category, which is the shipping shape
        // of a device with two reading apps on it.
        assert_eq!(tabs(&[Reading, Reading]), vec![Tab::All, Tab::Of(Reading)]);
        // And no apps at all is still All: it is the tab the screen opens on
        // and the one the empty page is said under.
        assert_eq!(tabs(&[]), vec![Tab::All]);
    }

    /// The strip is five slots wide however many tabs there are, so the five
    /// words are measured once and a category never moves under a finger.
    #[test]
    fn a_category_with_no_app_is_an_empty_slot_and_the_rest_do_not_move() {
        use Category::*;
        assert_eq!(TAB_SLOTS, 5);
        assert_eq!(
            tab_slots(&[Games, Reading]),
            ["All", "Reading", "", "Games", ""],
            "Tools and System are empty slots and Games keeps its own"
        );
        assert_eq!(tab_slots(&[]), ["All", "", "", "", ""]);
        assert_eq!(
            tab_slots(&[Reading, Tools, Games, System]),
            ["All", "Reading", "Tools", "Games", "System"]
        );
        // A slot and the tab in it are the same thing read both ways round.
        for (i, tab) in [Tab::All, Tab::Of(Reading), Tab::Of(Tools), Tab::Of(Games), Tab::Of(System)]
            .into_iter()
            .enumerate()
        {
            assert_eq!(tab.slot(), i);
            assert_eq!(Tab::of_slot(i), Some(tab));
        }
        assert_eq!(Tab::of_slot(TAB_SLOTS), None, "there is no sixth tab");
    }

    /// All shows every app; a category tab shows its own, and both of them in
    /// the order the chip says.
    #[test]
    fn all_shows_every_app_and_a_category_tab_shows_its_own_by_name() {
        use Category::*;
        let list = vec![
            probe("Terminal", System),
            probe("koreader", Reading),
            probe("Files", Tools),
            probe("Almanac", Reading),
        ];
        let names = |tab: Tab| -> Vec<&str> {
            on_tab(&list, tab).into_iter().map(|i| list[i].name.as_str()).collect()
        };
        // BY NAME AND NOT BY SCAN ORDER, because the chip says Name; and the
        // fold is case-insensitive, so a lower-case manifest name does not
        // sort under every capital.
        assert_eq!(names(Tab::All), ["Almanac", "Files", "koreader", "Terminal"]);
        assert_eq!(names(Tab::Of(Reading)), ["Almanac", "koreader"]);
        assert_eq!(names(Tab::Of(Tools)), ["Files"]);
        assert_eq!(names(Tab::Of(System)), ["Terminal"]);
        // A tab with nothing in it is not on the strip, and asking it anyway
        // answers nothing rather than everything.
        assert!(names(Tab::Of(Games)).is_empty());
        // Two apps of one name come out in the order the device found them.
        let same = vec![probe("Files", Tools), probe("Files", Tools)];
        assert_eq!(on_tab(&same, Tab::All), vec![0, 1]);
    }

    /// What a row says under the caps category: the version, the size on the
    /// card, or "Built in" - and never the caps category over again, which is
    /// round 41a's one change to it.
    #[test]
    fn a_row_says_its_version_then_its_size_then_that_the_device_owns_it() {
        assert_eq!(meta_of("1.2.3", None), "1.2.3");
        // A version beats a size, because it says what the app IS.
        assert_eq!(meta_of("2026.09", Some(4_100_000)), "2026.09");
        // No version and an image on the card: the size that Remove gives back.
        assert_eq!(meta_of("", Some(4_100_000)), "4.1 MB");
        assert_eq!(meta_of("  ", Some(0)), "0 bytes");
        // Neither is an app the build put there, or the Terminal, which is a
        // page of this launcher.
        assert_eq!(meta_of("", None), "Built in");
        assert_eq!(meta_of("   ", None), SYSTEM_META);
        // AND IT IS NEVER THE CATEGORY OVER AGAIN (round 41a). Round 40d put
        // the category on the row's first line and this on its second, and a
        // system app said SYSTEM twice.
        for c in [Category::Reading, Category::Tools, Category::Games, Category::System] {
            assert_ne!(meta_of("", None), c.band(), "the meta is {}'s band", c.band());
        }
    }

    /// The `version=` key, and the manifest that says nothing.
    #[test]
    fn the_manifest_may_name_its_own_version_and_need_not() {
        let s = Scratch::new("version");
        let named = s.app("a", "name=A\nexec=go.sh\nversion=2.1.0\n", "go.sh", true);
        let silent = s.app("b", "name=B\nexec=go.sh\n", "go.sh", true);
        assert_eq!(read_manifest(&named).expect("a").version, "2.1.0");
        assert_eq!(read_manifest(&silent).expect("b").version, "");
        // The Terminal has no manifest and claims no version: its row says
        // "Built in", which is the true thing about it and is not the word
        // above it.
        let t = builtin_terminal();
        assert_eq!(t.version, "");
        assert_eq!(meta_of(&t.version, None), SYSTEM_META);
    }

    /// A row carries the app's own name and the manifest's own sentence, in
    /// the manifest's own case.
    #[test]
    fn a_row_is_the_app_with_its_blurb_in_its_own_case() {
        let mut a = fake("/apps/x", "Files", 2, &[]);
        a.blurb = "Folders on the card".into();
        a.category = Category::Tools;
        a.version = "1.0".into();
        // A card directory with nothing in it, so the version is what shows.
        let card = std::path::Path::new("/nonexistent-card-apps");
        let l = listing(&a, card);
        assert_eq!(l.name, "Files");
        assert_eq!(l.blurb, "Folders on the card", "and not folded into caps");
        assert_eq!(l.icon, 2);
        assert_eq!(l.category, Category::Tools);
        assert_eq!(l.meta, "1.0");
        assert_eq!(l.category.band(), "TOOLS", "which is what the row draws");
    }

    /// Every row of every menu on this screen does something, and no row does
    /// two things.
    #[test]
    fn every_menu_row_acts_and_remove_is_drawn_only_where_it_can() {
        assert_eq!(row_menu(true), vec!["Open", "Details", "Remove"]);
        assert_eq!(row_menu(false), vec!["Open", "Details"]);
        for removable in [true, false] {
            let words = row_menu(removable);
            for i in 0..words.len() {
                assert!(RowAction::of_row(i, removable).is_some(), "row {i} of {words:?}");
            }
            assert_eq!(RowAction::of_row(words.len(), removable), None);
        }
        assert_eq!(RowAction::of_row(0, false), Some(RowAction::Open));
        assert_eq!(RowAction::of_row(1, false), Some(RowAction::Details));
        assert_eq!(
            RowAction::of_row(2, false),
            None,
            "an app with nothing to remove has two rows"
        );
        assert_eq!(RowAction::of_row(2, true), Some(RowAction::Remove));

        assert_eq!(overflow(), vec!["Add apps", "Tile style"]);
        for i in 0..overflow().len() {
            assert!(OverflowAction::of_row(i).is_some(), "overflow row {i}");
        }
        assert_eq!(OverflowAction::of_row(0), Some(OverflowAction::AddApps));
        assert_eq!(OverflowAction::of_row(1), Some(OverflowAction::TileStyle));
        assert_eq!(OverflowAction::of_row(overflow().len()), None);
    }

    /// The glyph is round 24's proportion at whatever size the plate is.
    #[test]
    fn the_glyph_is_the_same_share_of_every_plate() {
        // The list row's plate, which is the book plate's measured box.
        assert_eq!(glyph_box(124.0), 105.0, "124 x 224 / 264");
        // The details sheet's, which is the same tile made bigger.
        assert_eq!(glyph_box(285.0), 242.0, "285 x 224 / 264");
        // And round 24's own plate, which is where the proportion came from.
        assert_eq!(glyph_box(264.0), 224.0);
        // A whole number of pixels at every width, because the box is centred
        // and a half pixel would put the mark half a row off.
        for w in 40..=400u32 {
            let got = glyph_box(w as f32);
            assert_eq!(got, got.round(), "a {w} px plate gives {got}");
        }
    }
}

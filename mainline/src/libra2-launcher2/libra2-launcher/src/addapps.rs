//! Add apps: the page's half of the round 25b contract.
//!
//! # One program does the work and does not draw
//!
//! `/usr/sbin/libra2-update` knows what a release offers, what is on the card,
//! how to fetch an image over the signed path and how to take one off again
//! (docs/apps.md sections 2 and 13). This module knows how to ask it, how to
//! read the `key<TAB>value` lines it answers with, and what those mean for what
//! is on the glass. It writes nothing to the card and it opens no socket.
//!
//! # Why it is not part of `libra2-launcher/src/update.rs`
//!
//! The two pages run the same program and share nothing else. A system update
//! writes four partitions and reboots; adding an app writes one file on the
//! card and the tile appears. The state file is the system update's protocol
//! and this touches none of it - a page that read `percent` while an app came
//! down would draw a system install that was not happening - so the narration
//! here is the helper's own stderr and nothing more.
//!
//! What IS shared, deliberately, is the vocabulary: `update::progress_line`,
//! `update::reason` and `update::fmt_size` are the same three functions, so a
//! size in a row here and the same size on the update page cannot disagree, and
//! the helper's sentences reach the reader unedited on both.
//!
//! # The rows are composed here
//!
//! `.slint` has no arithmetic and no string building. A row arrives at the
//! screen as three finished strings - the title, the one line under it, and the
//! word at the right that says what pressing it does - and the screen places
//! them.

use std::process::{Child, Command, Stdio};

/// What one row can be, in the helper's own four words.
///
/// `Unknown` is the honest fourth: the image is on the card and nothing on this
/// device can say which version it is, because `libra2-appmount` has not
/// mounted it. It is drawn as installed rather than as an update, because
/// offering an update this device cannot justify is worse than offering none.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Offered {
    #[default]
    Install,
    Installed,
    Update,
    Unknown,
}

impl Offered {
    pub fn from_word(word: &str) -> Option<Offered> {
        match word {
            "install" => Some(Offered::Install),
            "installed" => Some(Offered::Installed),
            "update" => Some(Offered::Update),
            "unknown" => Some(Offered::Unknown),
            _ => None,
        }
    }

    /// The word at the right of the row, which is a control and not a reading.
    ///
    /// Every one of the four is a word a reader can press, because on this page
    /// every row does something: an app that is already installed and current
    /// can still be put on again, which is what a reader with a damaged image
    /// reaches for. Nothing here is drawn in grey and nothing is inert
    /// (DEVIATIONS 242).
    pub fn word(self) -> &'static str {
        match self {
            Offered::Install => "Install",
            Offered::Update => "Update",
            Offered::Installed | Offered::Unknown => "Install again",
        }
    }
}

/// One app a release offers, as the page draws it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Offer {
    /// The name the helper knows it by, which is also the image's own stem and
    /// the directory it mounts at. Never drawn.
    pub stem: String,
    pub title: String,
    pub blurb: String,
    pub licence: String,
    /// The download, in bytes.
    pub size: u64,
    /// What it takes on the card once it is unpacked.
    pub plain_size: u64,
    /// The version this release carries.
    pub version: String,
    /// The version on this device, empty when it is not here or not mounted.
    pub installed: String,
    pub state: Offered,
}

impl Offer {
    /// The one line under the title.
    ///
    /// The blurb is the app's own, out of its manifest; the two sizes and the
    /// licence are the three facts a reader is owed before they choose to put
    /// 90 MB of somebody else's software on their device. The download and what
    /// it becomes are both said because they are not the same number and the
    /// second one is the one that fills a card.
    pub fn caption(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if !self.blurb.is_empty() {
            parts.push(self.blurb.clone());
        }
        parts.push(format!("{} to download", crate::update::fmt_size(self.size)));
        if self.plain_size > 0 {
            parts.push(format!("{} on the card", crate::update::fmt_size(self.plain_size)));
        }
        if !self.licence.is_empty() {
            parts.push(self.licence.clone());
        }
        parts.join(". ") + "."
    }

    /// The version line, and it says both numbers when they differ.
    ///
    /// An update is the one state where a reader wants to see what they have as
    /// well as what they would get, which is what the brief asks for in so many
    /// words. Everywhere else one version is the whole truth.
    pub fn versions(&self) -> String {
        match self.state {
            Offered::Update => format!("{}, and this device has {}", self.version, self.installed),
            Offered::Unknown => format!("{}, and this device has it but cannot say which version", self.version),
            _ => self.version.clone(),
        }
    }
}

/// Read the `key<TAB>value` lines `libra2-update apps` prints.
///
/// A key this build does not know is REPORTED and skipped rather than being an
/// error, for `update::merge_state`'s reason: a later helper may answer more
/// than this launcher asks about, and a page that refused to read the answer at
/// all would be a page that stopped working on an upgrade it is itself meant to
/// deliver.
///
/// The order is `apps_offered`'s order, which is the manifest's, so the rows do
/// not move about between checks.
pub fn parse_offers(out: &str) -> Vec<Offer> {
    let mut offers: Vec<Offer> = Vec::new();
    let mut order: Vec<String> = Vec::new();
    for line in out.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('\t') else {
            say!("libra2-launcher2: addapps: a line has no tab in it: {line:?}");
            continue;
        };
        if key == "apps_offered" {
            order = value.split_whitespace().map(str::to_string).collect();
            for stem in &order {
                if !offers.iter().any(|o| o.stem == *stem) {
                    offers.push(Offer { stem: stem.clone(), ..Offer::default() });
                }
            }
            continue;
        }
        let Some((stem, field)) = split_stem(key, &order) else {
            say!("libra2-launcher2: addapps: {key:?} is not a key this build knows");
            continue;
        };
        let Some(offer) = offers.iter_mut().find(|o| o.stem == stem) else {
            say!("libra2-launcher2: addapps: {key:?} names an app that was not offered");
            continue;
        };
        match field {
            "title" => offer.title = value.to_string(),
            "blurb" => offer.blurb = value.to_string(),
            "licence" => offer.licence = value.to_string(),
            "size" => offer.size = value.parse().unwrap_or(0),
            "plain_size" => offer.plain_size = value.parse().unwrap_or(0),
            "version" => offer.version = value.to_string(),
            "installed" => offer.installed = value.to_string(),
            "state" => match Offered::from_word(value) {
                Some(s) => offer.state = s,
                None => say!(
                    "libra2-launcher2: addapps: {value:?} is not a state this build knows, \
                     reading it as install"
                ),
            },
            other => say!("libra2-launcher2: addapps: {other:?} is not a field"),
        }
    }
    // A row with no title is a row with nothing to draw, which is a helper
    // that answered half an app. Said out loud and left out rather than drawn
    // as a blank line somebody would tap.
    offers.retain(|o| {
        if o.title.is_empty() {
            say!("libra2-launcher2: addapps: {:?} was offered with no title", o.stem);
            return false;
        }
        true
    });
    offers
}

/// `koreader_title` into `("koreader", "title")`, and only for a stem that was
/// actually offered.
///
/// SPLIT AGAINST THE LIST rather than at the first underscore, because a field
/// name has an underscore in it (`plain_size`) and so may a stem. The helper
/// prints `apps_offered` first, which is what makes this possible.
fn split_stem<'a>(key: &'a str, order: &[String]) -> Option<(String, &'a str)> {
    for stem in order {
        if let Some(rest) = key.strip_prefix(stem.as_str()) {
            if let Some(field) = rest.strip_prefix('_') {
                return Some((stem.clone(), field));
            }
        }
    }
    None
}

/// What one run of the helper was asked for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Job {
    /// `apps`: what does this release offer and what has this device got.
    List,
    /// `install-app NAME`, which is also the update.
    Install(String),
    /// `remove-app NAME`.
    Remove(String),
}

impl Job {
    pub fn args(&self) -> Vec<String> {
        match self {
            Job::List => vec!["apps".to_string()],
            Job::Install(name) => vec!["install-app".to_string(), name.clone()],
            Job::Remove(name) => vec!["remove-app".to_string(), name.clone()],
        }
    }
}

/// Start one run of the helper.
///
/// Stdin is null, for `update::spawn`'s reason: the helper reads none, and a
/// launcher started from a shell must not hand its terminal to a child.
pub fn spawn(helper: &str, job: &Job) -> std::io::Result<Child> {
    Command::new(helper)
        .args(job.args())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

/// How many of the helper's progress lines the page keeps. The update page's
/// number, for the same reason: this is a running commentary and not a log.
pub const LINES: usize = 8;

/// Everything the Add apps page is drawn from.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Page {
    pub offers: Vec<Offer>,
    /// Is there a helper on this device at all? The Live image has none.
    pub missing: bool,
    /// Has the helper ever answered? Until it has, the page says it is looking
    /// rather than saying there is nothing.
    pub asked: bool,
    pub running: Option<Job>,
    /// What to run when that one finishes. One slot: an install leads to a
    /// fresh list and nothing else does anything.
    pub next: Option<Job>,
    /// The helper's own progress, newest last.
    pub lines: Vec<String>,
    /// One line about what went wrong, in the helper's words.
    pub notice: String,
}

impl Page {
    pub fn new() -> Page {
        Page::default()
    }

    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// Note that a run has started.
    pub fn began(&mut self, job: Job) {
        self.notice.clear();
        self.lines.clear();
        self.running = Some(job);
    }

    /// One line of the helper's own narration, as it arrives.
    pub fn narrate(&mut self, raw: &str) {
        let line = crate::update::progress_line(raw);
        if line.is_empty() {
            return;
        }
        self.lines.push(line);
        while self.lines.len() > LINES {
            self.lines.remove(0);
        }
    }

    /// A run has ended. This is the whole state machine.
    pub fn finished(&mut self, ok: bool, stdout: &str, stderr: &str) {
        let Some(job) = self.running.take() else {
            say!("libra2-launcher2: addapps: a helper finished that nothing had started");
            return;
        };
        match job {
            Job::List => {
                self.asked = true;
                if ok {
                    self.offers = parse_offers(stdout);
                } else {
                    // The list is emptied on a refusal rather than left
                    // standing: rows a reader could press against a release
                    // this device could not read would be a page offering
                    // something it cannot do.
                    self.offers.clear();
                    self.notice = crate::update::reason(stderr);
                }
            }
            // Both of the acts ask for the list again, because the row's own
            // word has to change and only the helper can say what it is now.
            Job::Install(_) | Job::Remove(_) => {
                if !ok {
                    self.notice = crate::update::reason(stderr);
                }
                self.next = Some(Job::List);
            }
        }
    }

    /// The helper is not on this device. Not an error: the Live image ships
    /// without it, and this is what that page says.
    pub fn absent(&mut self) {
        self.missing = true;
        self.asked = true;
        self.running = None;
        self.next = None;
        self.offers.clear();
    }

    /// The one line that says where this page is, in words.
    ///
    /// Every state differs from every other only in its words, which is the
    /// rule the whole UI is built on: nothing here is drawn in grey and nothing
    /// is left out.
    pub fn headline(&self) -> String {
        if self.missing {
            return "This device cannot add apps over the air. Copy an app onto the card \
                    over the cable instead."
                .to_string();
        }
        if self.busy() {
            return "Working. This can take a few minutes over Wi-Fi.".to_string();
        }
        if !self.asked {
            return "Looking at what this release offers.".to_string();
        }
        if self.offers.is_empty() {
            return "There are no apps to add. This release offers none, or this device \
                    has not looked for a release yet."
                .to_string();
        }
        let updates = self.updates();
        if updates == 1 {
            return "One of these has a newer version than the one on this device.".to_string();
        }
        if updates > 1 {
            return format!("{updates} of these have a newer version than the one on this device.");
        }
        "Apps are downloaded over Wi-Fi and kept on the memory card. Removing one \
         leaves everything it saved where it is."
            .to_string()
    }

    /// How many of the offered apps this device has an older version of.
    pub fn updates(&self) -> usize {
        self.offers.iter().filter(|o| o.state == Offered::Update).count()
    }
}

// --------------------------------------------------- the menu on a tile

/// The rows of the long-press menu on a tile in My Apps.
///
/// ROUND 21'S MENU, SAID ABOUT AN APP. Home's long press on a book opens
/// stock's box with five of stock's own rows; this is the same box with one or
/// two, because there are one or two things a reader can do to an app they are
/// holding down. `Add apps` is always there and is how this page is reached
/// from the grid; `Remove` is there only for an app that can actually be
/// removed, which is one whose image is on the card (`apps::removable`).
///
/// A ROW THAT IS THERE DOES SOMETHING. The alternative was a greyed Remove on
/// the Terminal's tile, and the house rule has said since DEVIATIONS 242 that
/// nothing in this UI is drawn and inert: a menu with one row is the honest
/// shape for a tile with one thing you can do to it.
pub const MENU_ADD: &str = "Add apps";
pub const MENU_REMOVE: &str = "Remove";

/// What each row does, as the launcher's own vocabulary. `home::Row`'s twin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TileRow {
    /// Open the Add apps page.
    Add,
    /// Take this app off the card.
    Remove,
}

/// The words, in order, for a tile that can or cannot be removed.
pub fn tile_menu(removable: bool) -> Vec<&'static str> {
    if removable {
        vec![MENU_ADD, MENU_REMOVE]
    } else {
        vec![MENU_ADD]
    }
}

/// And what the row at that index does. An index and not a string at the call
/// site, because the menu is drawn from [`tile_menu`] and a second list of
/// words would be a second thing to keep in step.
pub fn tile_row(i: usize, removable: bool) -> Option<TileRow> {
    match (i, removable) {
        (0, _) => Some(TileRow::Add),
        (1, true) => Some(TileRow::Remove),
        _ => None,
    }
}

/// Push the whole of the Add apps state at the UI.
///
/// HERE rather than in main.rs, for the reason `update::publish` is here: the
/// preview harness and the hit test call this same function, so what the owner
/// is shown is composed by the code the device runs.
pub fn publish(ui: &crate::MainWindow, page: &Page) {
    ui.set_addapps_headline(page.headline().into());
    ui.set_addapps_notice(page.notice.as_str().into());
    ui.set_addapps_busy(page.busy());

    let rows: Vec<crate::AppOffer> = page
        .offers
        .iter()
        .map(|o| crate::AppOffer {
            title: o.title.as_str().into(),
            caption: o.caption().into(),
            version: o.versions().into(),
            action: o.state.word().into(),
        })
        .collect();
    ui.set_addapps_rows(slint::ModelRc::new(slint::VecModel::from(rows)));

    let lines: Vec<slint::SharedString> = page.lines.iter().map(|l| l.as_str().into()).collect();
    ui.set_addapps_lines(slint::ModelRc::new(slint::VecModel::from(lines)));
}

/// The word the Software update page's own row carries, which is where a
/// reader meets this page.
///
/// It counts app updates beside the system's, which is the brief's own
/// sentence: a device with a system update waiting and an app update waiting
/// should say both on one page rather than hiding one behind a row nobody
/// opened.
pub fn row_value(page: &Page) -> String {
    if page.missing {
        return "Add".to_string();
    }
    match page.updates() {
        0 => "Add".to_string(),
        1 => "1 update".to_string(),
        n => format!("{n} updates"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "apps_offered\tkoreader\n\
        koreader_title\tKOReader\n\
        koreader_blurb\tBooks, PDFs and comics\n\
        koreader_licence\tAGPL-3.0\n\
        koreader_size\t31457280\n\
        koreader_plain_size\t105019392\n\
        koreader_version\tv2026.07.1 (build 425)\n\
        koreader_installed\t\n\
        koreader_state\tinstall\n";

    #[test]
    fn one_offer_is_read_whole() {
        let offers = parse_offers(LIST);
        assert_eq!(offers.len(), 1);
        let o = &offers[0];
        assert_eq!(o.stem, "koreader");
        assert_eq!(o.title, "KOReader");
        assert_eq!(o.licence, "AGPL-3.0");
        assert_eq!(o.size, 31_457_280);
        assert_eq!(o.plain_size, 105_019_392);
        assert_eq!(o.state, Offered::Install);
        assert_eq!(o.version, "v2026.07.1 (build 425)");
    }

    /// A field name with an underscore in it is why the split is against the
    /// offered list and not at the first underscore.
    #[test]
    fn plain_size_is_a_field_and_not_an_app_called_plain() {
        let offers = parse_offers(LIST);
        assert_eq!(offers[0].plain_size, 105_019_392);
        assert_eq!(offers.len(), 1, "and no second app was invented from the key");
    }

    #[test]
    fn the_caption_carries_the_blurb_both_sizes_and_the_licence() {
        let offers = parse_offers(LIST);
        assert_eq!(
            offers[0].caption(),
            "Books, PDFs and comics. 30.0 MB to download. 100.2 MB on the card. AGPL-3.0."
        );
    }

    /// The four states and the word each one puts at the right of the row.
    /// Every one of them is a word that does something: nothing on this page
    /// is drawn and inert.
    #[test]
    fn every_state_has_a_word_and_every_word_does_something() {
        assert_eq!(Offered::Install.word(), "Install");
        assert_eq!(Offered::Update.word(), "Update");
        assert_eq!(Offered::Installed.word(), "Install again");
        assert_eq!(Offered::Unknown.word(), "Install again");
        for w in ["install", "installed", "update", "unknown"] {
            assert!(Offered::from_word(w).is_some(), "{w}");
        }
        assert_eq!(Offered::from_word("nonsense"), None);
    }

    #[test]
    fn an_update_says_both_versions_and_everything_else_says_one() {
        let mut o = Offer {
            version: "b3".into(),
            installed: "b2".into(),
            state: Offered::Update,
            ..Offer::default()
        };
        assert_eq!(o.versions(), "b3, and this device has b2");
        o.state = Offered::Installed;
        assert_eq!(o.versions(), "b3");
        o.state = Offered::Unknown;
        assert_eq!(o.versions(), "b3, and this device has it but cannot say which version");
    }

    /// The whole state machine, in the order a reader drives it.
    #[test]
    fn an_install_asks_for_the_list_again() {
        let mut p = Page::new();
        assert_eq!(p.headline(), "Looking at what this release offers.");
        p.began(Job::List);
        assert!(p.busy());
        p.finished(true, LIST, "");
        assert_eq!(p.offers.len(), 1);
        assert!(!p.busy());

        p.began(Job::Install("koreader".into()));
        p.narrate("libra2-update: Getting KOReader, 30.0 MB.");
        assert_eq!(p.lines, vec!["Getting KOReader, 30.0 MB."]);
        p.finished(true, "", "");
        assert_eq!(p.next, Some(Job::List), "the row's word has to change");
        assert!(p.notice.is_empty());
    }

    /// A refusal is the helper's own last sentence and the list goes with it.
    #[test]
    fn a_refusal_is_the_helpers_words() {
        let mut p = Page::new();
        p.began(Job::List);
        p.finished(true, LIST, "");
        p.began(Job::Install("koreader".into()));
        p.finished(
            false,
            "",
            "libra2-update: Getting KOReader.\n\
             libra2-update: There is not enough room on the card. Take a few books off it and try again.\n",
        );
        assert_eq!(
            p.notice,
            "There is not enough room on the card. Take a few books off it and try again."
        );
        assert_eq!(p.next, Some(Job::List));
    }

    #[test]
    fn a_list_that_was_refused_leaves_no_rows_to_press() {
        let mut p = Page::new();
        p.began(Job::List);
        p.finished(true, LIST, "");
        p.began(Job::List);
        p.finished(false, "", "libra2-update: There is no release on this device yet. Check for updates first.\n");
        assert!(p.offers.is_empty());
        assert_eq!(
            p.notice,
            "There is no release on this device yet. Check for updates first."
        );
    }

    /// The Live image has no helper, and the page says so rather than offering
    /// a row that would refuse.
    #[test]
    fn a_device_with_no_helper_says_so() {
        let mut p = Page::new();
        p.absent();
        assert!(p.headline().starts_with("This device cannot add apps over the air."));
        assert!(p.offers.is_empty());
        assert_eq!(row_value(&p), "Add");
    }

    /// The count on the Software update page's own row, which is the brief's
    /// "counts app updates beside the system's".
    #[test]
    fn the_update_pages_row_counts_what_is_stale() {
        let mut p = Page::new();
        p.began(Job::List);
        p.finished(true, LIST, "");
        assert_eq!(row_value(&p), "Add");
        assert_eq!(p.updates(), 0);

        p.offers[0].state = Offered::Update;
        p.offers[0].installed = "v2026.07.1 (build 413)".into();
        assert_eq!(row_value(&p), "1 update");
        assert_eq!(p.headline(), "One of these has a newer version than the one on this device.");

        p.offers.push(Offer {
            stem: "other".into(),
            title: "Other".into(),
            state: Offered::Update,
            ..Offer::default()
        });
        assert_eq!(row_value(&p), "2 updates");
        assert_eq!(
            p.headline(),
            "2 of these have a newer version than the one on this device."
        );
    }

    /// An app offered with no title has nothing to draw, so it is not drawn.
    #[test]
    fn half_an_app_is_left_out_rather_than_drawn_blank() {
        let offers = parse_offers("apps_offered\tkoreader ghost\nkoreader_title\tKOReader\n");
        assert_eq!(offers.len(), 1);
        assert_eq!(offers[0].stem, "koreader");
    }

    /// A release that offers none is an ordinary release.
    #[test]
    fn no_apps_at_all_is_a_sentence_and_not_an_empty_page() {
        let mut p = Page::new();
        p.began(Job::List);
        p.finished(true, "apps_offered\t\n", "");
        assert!(p.offers.is_empty());
        assert!(p.headline().starts_with("There are no apps to add."));
    }

    /// The words drawn and the acts performed are one list, row for row, and
    /// no row is drawn that does nothing.
    #[test]
    fn every_row_of_the_tile_menu_does_something() {
        assert_eq!(tile_menu(true), vec!["Add apps", "Remove"]);
        assert_eq!(tile_menu(false), vec!["Add apps"]);
        assert_eq!(tile_row(0, false), Some(TileRow::Add));
        assert_eq!(tile_row(0, true), Some(TileRow::Add));
        assert_eq!(tile_row(1, true), Some(TileRow::Remove));
        assert_eq!(tile_row(1, false), None, "a tile with nothing to remove has one row");
        assert_eq!(tile_row(2, true), None, "there is no third row");
        for removable in [true, false] {
            let words = tile_menu(removable);
            for i in 0..words.len() {
                assert!(tile_row(i, removable).is_some(), "row {i} of {words:?}");
            }
            assert_eq!(tile_row(words.len(), removable), None);
        }
    }

    #[test]
    fn the_verbs_are_the_helpers_own() {
        assert_eq!(Job::List.args(), vec!["apps"]);
        assert_eq!(
            Job::Install("koreader".into()).args(),
            vec!["install-app", "koreader"]
        );
        assert_eq!(
            Job::Remove("koreader".into()).args(),
            vec!["remove-app", "koreader"]
        );
    }
}

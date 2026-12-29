// Compile ui/app.slint, embed the fonts with it, and build the table Search
// looks through.
//
// Embedding is not a preference: the p1 rootfs is a static musl Buildroot
// image with no fontconfig and no font tree, so anything the UI does not carry
// itself does not exist at runtime.
//
// ONE ROOT, AND IT IS THIS CRATE'S. Until round 50 one build script compiled
// every root in the tree and `slint::include_modules!()` expanded to the LAST
// of them, which is how every app binary and the reader ended up carrying the
// whole launcher UI. Each crate now compiles the one root it draws.

use std::io::Write;

// --- the settings table Search looks through ---------------------------------
//
// Round 9b. Search covers three things: the books on the card, the apps that
// are installed, and THE SETTINGS - every settings page by its title and every
// row on it by its label. The first two are read at run time; the third is a
// table, and a table typed out by hand is a table that goes stale the first
// time somebody renames a row.
//
// So it is generated from the .slint sources, here, at build time. The walker
// is libra2-launcher/src/slintlit.rs, which is the one round 7e's guard test uses to keep a
// developer's words off the glass: build.rs cannot use the crate it is
// building, so the file is included rather than imported, and there is still
// only one loop in the project that knows how a .slint literal starts.
//
// WHAT IT READS, and it is deliberately three narrow things rather than a
// parser:
//
//   ui/app.slint     `if root.screen == "wifi": WifiScreen {`
//                    which component draws which screen name
//   ui/screens.slint `export component WifiScreen inherits Rectangle {`
//                    and inside it, PageHead's `title:` and every ListRow's or
//                    CheckRow's `label:`
//   SettingsScreen   `root.open("wifi")`, which is what makes a page a
//                    SETTINGS page rather than just a screen
//
// It FAILS THE BUILD rather than emitting a short table: a settings root with
// no rows in it, or a page whose title it could not find, means one of those
// three shapes has changed, and a Search that quietly stopped finding half the
// settings would be the exact drift this exists to prevent.

include!("src/slintlit.rs");

/// The elements whose label is a thing a reader can search for. ActionButton
/// is deliberately not among them: "Delete" is a verb on one page, not a
/// setting somebody is looking for.
///
/// DropRow joined them in round 9f. A chooser row is a setting like any other
/// - "Screen orientation", "Language", "Automatically sleep after" - and
/// leaving the idiom out meant a setting was findable or not depending on
/// which control it happened to be drawn with. It matters more now that the
/// screen orientation lives inside Device information rather than on a root
/// row of its own (DEVIATIONS 341): Search is how a reader who does not know
/// that gets there.
const ROW_ELEMENTS: [&str; 3] = ["ListRow", "CheckRow", "DropRow"];

/// Which .slint element a line opens, if it opens one: `Foo {` or `Foo {` at
/// the end of a longer line. Capitalised, because every component in this UI
/// is and no property is.
fn element_on(line: &str) -> Option<String> {
    let line = line.trim();
    // Capability-gated rows are still settings. Without unwrapping the
    // condition, a preceding Band hid PIN lock and orientation from Search.
    let line = if line.starts_with("if ") {
        line.split_once(": ")?.1.trim_start()
    } else {
        line
    };
    let name: String = line
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if name.is_empty() || !name.starts_with(|c: char| c.is_ascii_uppercase()) {
        return None;
    }
    let rest = line[name.len()..].trim_start();
    if rest.starts_with('{') {
        Some(name)
    } else {
        None
    }
}

/// The value of `key: "..."` on a line, if it is there.
fn string_property(line: &str, key: &str) -> Option<String> {
    let at = line.find(&format!("{key}:"))?;
    let after = &line[at..];
    let lits = literals(after);
    lits.into_iter().next().map(|(_, v)| v)
}

struct Page {
    screen: String,
    title: String,
    rows: Vec<(String, usize)>,
}

fn build_settings_table(out: &std::path::Path) {
    let app = std::fs::read_to_string("ui/app.slint").expect("ui/app.slint");
    let mut sources = String::new();
    for f in ["ui/screens.slint", "ui/keyboard.slint"] {
        sources.push_str(&std::fs::read_to_string(f).unwrap_or_else(|e| panic!("{f}: {e}")));
        sources.push('\n');
    }

    // Which component draws which screen name.
    let mut screen_of: Vec<(String, String)> = Vec::new();
    for line in app.lines() {
        let Some(at) = line.find("root.screen == \"") else { continue };
        let Some((_, name)) = literals(&line[at..]).into_iter().next() else { continue };
        let Some(colon) = line.find("\": ") else { continue };
        let component: String = line[colon + 3..]
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !component.is_empty() {
            screen_of.push((component, name));
        }
    }
    assert!(
        screen_of.len() > 10,
        "ui/app.slint routes {} screens, which cannot be right",
        screen_of.len()
    );

    // Every component, its PageHead title and its rows.
    let mut pages: Vec<Page> = Vec::new();
    let mut opens: Vec<String> = Vec::new();
    let mut current: Option<Page> = None;
    let mut element = String::new();
    let mut in_settings_root = false;
    let mut page_number = 0;
    for raw in sources.lines() {
        let line = match raw.find("//") {
            Some(i) if raw[..i].matches('"').count() % 2 == 0 => &raw[..i],
            _ => raw,
        };
        if let Some(rest) = line.strip_prefix("export component ") {
            let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            if let Some(p) = current.take() {
                pages.push(p);
            }
            in_settings_root = name == "SettingsScreen";
            let screen = screen_of
                .iter()
                .find(|(c, _)| *c == name)
                .map(|(_, s)| s.clone())
                .unwrap_or_default();
            current = Some(Page { screen, title: String::new(), rows: Vec::new() });
            element.clear();
            page_number = 0;
            continue;
        }
        let Some(page) = current.as_mut() else { continue };
        // These fixed page sections contain settings rows; dynamic list paging
        // is deliberately not a settings destination.
        if let Some(rest) = line.trim().strip_prefix("if root.page == ") {
            if let Some(number) = rest.split(':').next().and_then(|n| n.parse::<usize>().ok()) {
                page_number = number;
            }
        }
        if let Some(name) = element_on(line) {
            element = name;
        }
        if element == "PageHead" {
            if let Some(t) = string_property(line, "title") {
                if page.title.is_empty() {
                    page.title = t;
                }
            }
        }
        if ROW_ELEMENTS.contains(&element.as_str()) {
            if let Some(l) = string_property(line, "label") {
                if !l.is_empty() && !page.rows.iter().any(|(label, _)| label == &l) {
                    page.rows.push((l, page_number));
                }
            }
        }
        if in_settings_root {
            if let Some(at) = line.find("root.open(") {
                if let Some((_, target)) = literals(&line[at..]).into_iter().next() {
                    opens.push(target);
                }
            }
        }
    }
    if let Some(p) = current.take() {
        pages.push(p);
    }

    let root = pages
        .iter()
        .find(|p| p.screen == "settings")
        .expect("ui/screens.slint has a SettingsScreen and ui/app.slint routes it");
    assert!(
        root.rows.len() >= 8,
        "the settings root has {} rows, which cannot be right",
        root.rows.len()
    );
    assert_eq!(
        root.rows.len(),
        opens.len(),
        "every row of the settings root opens exactly one page"
    );

    // The table itself: the root's own rows first, then every page it opens.
    let mut entries: Vec<(String, String, String)> = Vec::new();
    for ((label, _), target) in root.rows.iter().zip(opens.iter()) {
        entries.push((target.clone(), label.clone(), label.clone()));
    }
    // Weather moved under Home and appearance; keep its search entries.
    let mut searchable = opens.clone();
    searchable.push("weather-setup".to_string());
    searchable.push("sleep-appearance".to_string());
    searchable.extend(["developer", "usb", "share", "sync", "natural", "wifi-join",
        "wifi-edit", "wifi-login", "time-set", "addapps", "return"].map(str::to_string));
    let mut named = 0;
    for target in &searchable {
        let Some(page) = pages.iter().find(|p| p.screen == *target) else {
            panic!("the settings root opens {target:?} and ui/app.slint routes no such screen");
        };
        assert!(
            !page.title.is_empty(),
            "{target:?} has no PageHead title, so Search would have nothing to call it"
        );
        named += 1;
        // Index titles even when the page contains only a dynamic list.
        if !entries.iter().any(|(s, _, _)| s == target) {
            if let Some(entry) = entries.iter_mut().find(|(_, _, label)|
                label.trim_end_matches(':') == page.title.trim_end_matches(':')) {
                // A nested-page door and that page's title are one result.
                entry.0 = target.clone();
            } else {
                entries.push((target.clone(), page.title.clone(), page.title.clone()));
            }
        }
        for (row, number) in &page.rows {
            let destination = if *number == 0 { target.clone() } else { format!("{target}#{number}") };
            // Compared WITHOUT the colon a settings row is drawn with, because
            // libra2-launcher/src/search.rs strips it before the reader ever sees the word. A
            // page called Language whose one row is "Language:" is one setting
            // and must be one result; keeping both put the same word, on the
            // same page, opening the same screen, in the list twice.
            let same = |a: &str, b: &str| a.trim_end_matches(':') == b.trim_end_matches(':');
            if entries.iter().any(|(s, _, l)| s == &destination && same(l, row)) {
                continue;
            }
            entries.push((destination, page.title.clone(), row.clone()));
        }
    }
    assert_eq!(named, searchable.len());
    let zone_label = pages.iter().find(|p| p.screen == "time").unwrap().rows.iter()
        .find(|(label, _)| label == "Time zone:").expect("Time zone entry").0.trim_end_matches(':');
    let zone = entries.iter_mut().find(|(_, _, label)| label.trim_end_matches(':') == zone_label)
        .expect("indexed Time zone row");
    zone.0 = "time-zone".into();

    let path = out.join("settings_table.rs");
    let mut f = std::io::BufWriter::new(std::fs::File::create(&path).expect("settings table"));
    writeln!(
        f,
        "// Generated by build.rs from ui/app.slint, ui/screens.slint and\n\
         // ui/keyboard.slint. Do not edit: edit the pages.\n\
         /// One thing Search can find under SETTINGS: the screen to open, the\n\
         /// page it is on, and the words that were on the glass.\n\
         pub struct Setting {{\n\
         \x20   pub screen: &'static str,\n\
         \x20   pub page: &'static str,\n\
         \x20   pub label: &'static str,\n\
         }}\n\
         pub static SETTINGS: &[Setting] = &["
    )
    .unwrap();
    for (screen, page, label) in &entries {
        writeln!(
            f,
            "    Setting {{ screen: {screen:?}, page: {page:?}, label: {label:?} }},"
        )
        .unwrap();
    }
    writeln!(f, "];").unwrap();
    f.flush().unwrap();

    println!(
        "cargo:warning=settings table: {} rows over {} pages, from the .slint sources",
        entries.len(),
        opens.len()
    );
    for f in ["ui/app.slint", "ui/screens.slint", "ui/keyboard.slint", "src/slintlit.rs"] {
        println!("cargo:rerun-if-changed={f}");
    }
}

fn main() {
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    build_settings_table(&out);

    let config = slint_build::CompilerConfiguration::new()
        // The software renderer wants glyphs rendered ahead of time; this is
        // the mode that bakes them in rather than needing a font backend.
        .embed_resources(slint_build::EmbedResourcesKind::EmbedForSoftwareRenderer);

    slint_build::compile_with_config("ui/app.slint", config)
        .expect("failed to compile ui/app.slint");
}

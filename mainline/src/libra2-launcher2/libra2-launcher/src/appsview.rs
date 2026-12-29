//! My Apps on the glass: the one publisher for the launcher and both
//! harnesses.
//!
//! It is a file of its own and not part of `apps.rs` because `apps.rs` is
//! shared with the Files app, which has no `MainWindow`, no `AppRow` and no
//! `library`: the contract half of apps (the manifest, the ask, the claimant)
//! is what that binary needs, and this half is what only the launcher's own
//! root can compile. Round 40d put the page cut through `library`, and from
//! then on `mainline/build-files.sh` failed on this function (6 September
//! 2026); splitting the file is the fix that keeps one publisher.

use crate::apps::{on_tab, tab_slots, Category, Listing, Tab, EMPTY_HEAD, EMPTY_LINE, SORT};

/// Push My Apps at the screen: the strip, the sort line, and the page of rows
/// that is on the glass.
///
/// ONE PUBLISHER for the launcher and both harnesses, which is round 24's
/// lesson written into a function. The preview harness used to map the app list
/// itself and drew a tile for an app the device does not put there for three
/// rounds; there is nothing here for a harness to get differently now.
///
/// It answers the MODEL INDICES of the rows it put on the glass, in the order
/// it put them there, so that the caller can turn the row a finger landed on
/// back into an app without doing the cut a second time.
pub fn publish(
    ui: &crate::MainWindow,
    list: &[Listing],
    tab: Tab,
    page: usize,
) -> Vec<usize> {
    let cats: Vec<Category> = list.iter().map(|l| l.category).collect();
    let slots: Vec<slint::SharedString> =
        tab_slots(&cats).iter().map(|w| (*w).into()).collect();
    ui.set_apps_tabs(slint::ModelRc::new(slint::VecModel::from(slots)));
    ui.set_apps_tab(tab.slot() as i32);
    ui.set_apps_sort(SORT.into());

    let shown = on_tab(list, tab);
    let pages = crate::library::pages(shown.len(), crate::library::LIST_ROWS);
    let page = page.min(pages - 1);
    let on_page: Vec<usize> =
        crate::library::page_of(&shown, page, crate::library::LIST_ROWS).to_vec();
    let rows: Vec<crate::AppRow> = on_page
        .iter()
        .filter_map(|i| list.get(*i))
        .map(|l| crate::AppRow {
            name: l.name.clone().into(),
            blurb: l.blurb.clone().into(),
            category: l.category.band().into(),
            meta: l.meta.clone().into(),
            icon: l.icon,
        })
        .collect();
    ui.set_app_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
    ui.set_apps_pages(pages as i32);
    ui.set_home_page(page as i32);
    // THE EMPTY PAGE IS THE WHOLE LIST'S AND NOT A TAB'S: a category with no
    // app is not a tab, so the only way to a page with no rows on it is a
    // device with no apps at all.
    let empty = list.is_empty();
    ui.set_apps_empty_head(if empty { EMPTY_HEAD.into() } else { "".into() });
    ui.set_apps_empty_line(if empty { EMPTY_LINE.into() } else { "".into() });
    on_page
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::SYSTEM_META;

    /// One row of the list, the same probe `apps.rs`'s own tests use.
    fn probe(name: &str, category: Category) -> Listing {
        Listing {
            name: name.to_string(),
            blurb: "a probe".to_string(),
            category,
            icon: 0,
            meta: SYSTEM_META.to_string(),
        }
    }

    /// NINE APPS ARE TWO PAGES, on My Library's own five rows.
    #[test]
    fn a_tab_pages_on_my_librarys_own_five_rows() {
        use Category::*;
        let nine: Vec<Listing> =
            (1..=9).map(|i| probe(&format!("App {i}"), if i % 2 == 0 { Tools } else { Reading })).collect();
        let all = on_tab(&nine, Tab::All);
        assert_eq!(all.len(), 9);
        assert_eq!(crate::library::pages(all.len(), crate::library::LIST_ROWS), 2);
        assert_eq!(crate::library::page_of(&all, 0, crate::library::LIST_ROWS).len(), 5);
        assert_eq!(crate::library::page_of(&all, 1, crate::library::LIST_ROWS).len(), 4);
        // And a tab with five or fewer is one page, which is every device this
        // repository ships.
        assert_eq!(on_tab(&nine, Tab::Of(Tools)).len(), 4);
        assert_eq!(
            crate::library::pages(on_tab(&nine, Tab::Of(Tools)).len(), crate::library::LIST_ROWS),
            1
        );
    }
}

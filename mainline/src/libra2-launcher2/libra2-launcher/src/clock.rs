//! The clock, and the launcher window it is published into.
//!
//! # Why this crate has a module of this name at all
//!
//! `libra2_ui::clock` is the whole of it except the part below, and the part
//! below is here because it is typed against THIS crate's generated Slint
//! module: `ui/app.slint` is compiled by this crate's build script, so
//! `MainWindow` and every struct on it exist here and nowhere else. The glob
//! re-export is what keeps `crate::clock::` naming the same things it named
//! when the launcher, the reader and every app were one crate.

pub use libra2_ui::clock::*;

// --------------------------------------------------------------- the drawing

/// Push the whole of the clock state at the UI.
///
/// HERE rather than in main.rs, for the reason `wifi::publish` is here: the
/// preview harness and the hit test call this same function, so what the owner
/// is shown is composed by the code the device runs.
///
/// `now` is passed in rather than read, so a harness can shoot a page at a
/// stated moment and a test can assert the words.
pub fn publish(ui: &crate::MainWindow, page: &Page, now: i64, built: Option<i64>) {
    let offset = page.offset(now);
    let local = civil(now + i64::from(offset));
    ui.set_clock(bar_text(now, built, offset, page.twenty_four, page.named()).into());

    // The page's own three readings. Empty date and time when the clock cannot
    // be trusted, because a page that said "Thursday, 1 January 1970" would be
    // reporting a measurement rather than the absence of one.
    if trusted(now, built) {
        ui.set_time_date(date_text(&local).into());
        ui.set_time_now(time_text(&local, page.twenty_four).into());
    } else {
        ui.set_time_date("Not set yet".into());
        ui.set_time_now("Not set yet".into());
    }
    ui.set_time_zone_label(zone_text(offset).into());
    ui.set_time_zone_name(
        if page.chosen.is_empty() { "UTC".to_string() } else { page.chosen.replace('_', " ") }
            .into(),
    );
    ui.set_time_24(page.twenty_four);
    ui.set_time_notice(page.notice.as_str().into());
    ui.set_time_setting(page.setting());

    // The zone list.
    let rows: Vec<crate::ZoneRow> = page
        .visible_at(now)
        .into_iter()
        .map(|(label, value, ticked)| crate::ZoneRow {
            label: label.into(),
            value: value.into(),
            ticked,
        })
        .collect();
    ui.set_zone_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
    ui.set_zone_title(
        if page.region.is_empty() { "Time zone".to_string() } else { page.region.clone() }.into(),
    );
    // Composed in Rust because .slint cannot put a number in a string, which is
    // the same reason the Wi-Fi page's "Select All (1)" is composed there.
    ui.set_zone_page_label(format!("{} of {}", page.page + 1, page.pages()).into());
    ui.set_zone_pages(page.pages() as i32);
    ui.set_zone_page(page.page as i32);

    // The Set the time page.
    let s = page.set.civil();
    ui.set_set_date(short_date_text(&s).into());
    ui.set_set_hour(format!("{:02}", s.hour).into());
    ui.set_set_minute(format!("{:02}", s.minute).into());
}

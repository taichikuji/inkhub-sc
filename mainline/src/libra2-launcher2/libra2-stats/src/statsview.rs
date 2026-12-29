//! The Stats app's window, published.
//!
//! The half of `libra2-stats/src/lib.rs` that turns a
//! [`crate::statsmodel::Model`] into the properties `ui/stats.slint` draws.
//!
//! Nothing here decides anything. `statsmodel.rs` owns every word and every
//! fraction; this hands the window a finished page. It is a module of its own
//! rather than part of the binary for `libra2-calculator/src/calcview.rs`'s
//! reason: a harness that built its own screen would prove a chain the app
//! does not use.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, Rgb565Pixel};

use libra2_ui::{face, fb, recents, refresh, twotone};

use crate::statsmodel::{self as model, Model};
use crate::statsui;

/// The plates the Books band draws, decoded once each.
///
/// The launcher's own `recents::Plates` in the small: a `.thumb.pgm` is 86,784
/// bytes on p1 and widening it into a `slint::Image` costs a quarter of a
/// megabyte, so a page turn back and forth must not do it twice. It is keyed
/// by the book's stem, which is what names the file.
///
/// A BOOK WITH NO PLATE IS REMEMBERED AS HAVING NONE, which is why the value
/// is an `Option` rather than the entry being absent: a device whose cache was
/// wiped by a flash would otherwise stat the same missing file on every pass.
#[derive(Default)]
pub struct Plates {
    cache: PathBuf,
    seen: HashMap<String, Option<slint::Image>>,
}

impl Plates {
    pub fn in_dir(cache: &Path) -> Plates {
        Plates { cache: cache.to_path_buf(), seen: HashMap::new() }
    }

    pub fn image(&mut self, stem: &str) -> Option<slint::Image> {
        if let Some(found) = self.seen.get(stem) {
            return found.clone();
        }
        let made = recents::thumb(&self.cache, stem).map(|g| face::image(&g));
        self.seen.insert(stem.to_string(), made.clone());
        made
    }
}

/// The rows THIS page draws, as the scene's own struct.
fn rows(m: &Model, page: usize, plates: &mut Plates) -> Vec<statsui::StatBook> {
    let flow = model::flow(m.books.len());
    model::page_of(m.books.len(), flow, page)
        .filter_map(|i| m.books.get(i))
        .map(|b| {
            let cover = plates.image(&b.stem);
            statsui::StatBook {
                title: b.title.clone().into(),
                author: b.author.clone().into(),
                caps: b.caps.clone().into(),
                hours: b.hours.clone().into(),
                left: b.left.clone().into(),
                sittings: b.sittings.clone().into(),
                bar: b.bar,
                has_cover: cover.is_some(),
                cover: cover.unwrap_or_default(),
            }
        })
        .collect()
}

fn strings(v: &[&str]) -> slint::ModelRc<slint::SharedString> {
    slint::ModelRc::new(slint::VecModel::from(
        v.iter().map(|s| slint::SharedString::from(*s)).collect::<Vec<_>>(),
    ))
}

/// Put the whole of both pages on the window.
///
/// EVERY WORD IS COMPOSED IN `statsmodel.rs` and every one of them arrives
/// here finished, which is the division `recents::publish_books` keeps for
/// Home and the reason this function formats nothing.
pub fn publish(win: &statsui::StatsWindow, m: &Model, page: usize, plates: &mut Plates) {
    let flow = model::flow(m.books.len());
    let page = page.min(flow.pages.saturating_sub(1));

    win.set_history_months(strings(&m.history.months.iter().map(String::as_str).collect::<Vec<_>>()));
    win.set_history_days(slint::ModelRc::new(slint::VecModel::from(m.history.days.clone())));
    win.set_history_month(m.history.month.clone().into());
    win.set_history_longest(m.history.longest.clone().into());
    win.set_history_range(m.history.range.clone().into());
    win.set_head_title(model::TITLE.into());
    win.set_band_all(model::BAND_ALL.into());
    win.set_band_week(model::BAND_WEEK.into());
    win.set_band_books(model::BAND_BOOKS.into());
    win.set_empty_line(model::NO_BOOKS.into());

    win.set_figures(strings(&[&m.hours, &m.session, &m.rate]));
    win.set_figure_labels(strings(&[
        model::LABEL_HOURS,
        model::LABEL_SESSION,
        model::LABEL_RATE,
    ]));

    win.set_donut(m.donut as f32 / 100.0);
    win.set_donut_figure(format!("{}%", m.donut).into());
    win.set_donut_label(model::LABEL_DONUT.into());
    win.set_donut_cells(strings(&[&m.finished, &m.total_hours]));
    win.set_donut_cell_labels(strings(&[model::LABEL_FINISHED, model::LABEL_TOTAL]));

    let week: Vec<statsui::StatDay> = m
        .week
        .iter()
        .map(|d| statsui::StatDay {
            bar: d.bar,
            initial: d.initial.clone().into(),
            today: d.today,
        })
        .collect();
    win.set_week(slint::ModelRc::new(slint::VecModel::from(week)));
    win.set_week_cells(strings(&[&m.today_hours, &m.streak, &m.week_hours]));
    win.set_week_cell_labels(strings(&[
        model::LABEL_TODAY,
        model::LABEL_STREAK,
        model::LABEL_WEEK,
    ]));

    win.set_books(slint::ModelRc::new(slint::VecModel::from(rows(m, page, plates))));
    win.set_page(page as i32);
    win.set_pages(flow.pages as i32);
}

/// Render the scene and put what changed on the glass, in ONE update.
///
/// `libra2-calculator/src/calcview.rs::draw`, word for word and deliberately:
/// this is what a Slint app on this panel does, and a second copy that
/// differed would be a second answer to how this device paints.
pub fn draw(
    window: &Rc<MinimalSoftwareWindow>,
    panel: &fb::Framebuffer,
    frame: &mut [Rgb565Pixel],
    lw: usize,
    reason: refresh::Reason,
) {
    let refresh = refresh::for_reason(reason);
    panel.paint(refresh, |paint| {
        window.request_redraw();
        window.draw_if_needed(|renderer| {
            let region = renderer.render(frame, lw);
            for (origin, size) in region.iter() {
                let x0 = origin.x.max(0) as usize;
                let y0 = origin.y.max(0) as usize;
                paint.rect_quantised(
                    frame,
                    lw,
                    x0,
                    y0,
                    size.width as usize,
                    size.height as usize,
                    // THE PLATES ARE PHOTOGRAPHS, so the dither round 64 put
                    // behind every picture on this device is on here too: a
                    // cover quantised to the panel's sixteen levels by
                    // rounding bands where a dithered one does not.
                    twotone::Quantise::Off,
                );
            }
        });
        // Wake replaces sleep artwork even if Slint reports partial damage.
        if refresh.flashes() {
            paint.frame(frame, lw);
        }
    });
}

//! The weather, and the launcher window it is published into.
//!
//! # Why this crate has a module of this name at all
//!
//! `libra2_ui::weather` is the whole of it except the part below, and the part
//! below is here because it is typed against THIS crate's generated Slint
//! module: `ui/app.slint` is compiled by this crate's build script, so
//! `MainWindow` and every struct on it exist here and nowhere else. The glob
//! re-export is what keeps `crate::weather::` naming the same things it named
//! when the launcher, the reader and every app were one crate.

pub use libra2_ui::weather::*;

// ---------------------------------------------------------------- publish

/// Push the whole of the weather at the UI: the home cell, the forecast page
/// and the settings page.
///
/// It is HERE rather than in main.rs for one reason: libra2-preview/src/main.rs pulls
/// this module in by path and calls this function, so every weather shot the
/// owner is shown was composed by the code the device runs. A harness with its
/// own publisher would be showing a screen nobody ships, which is the fault
/// that harness's own header records committing three times.
///
/// Nothing is formatted by the caller and nothing is formatted in a .slint
/// literal. Every string on the glass is composed above this line.
pub fn publish(
    ui: &crate::MainWindow,
    state: &State,
    units: Units,
    hits: &[Hit],
    notice: &str,
    now: i64,
    built: Option<i64>,
) {
    let c = cell(state, units, now, built);
    ui.set_weather_glyph(c.glyph);
    ui.set_weather_title(c.title.clone().into());
    ui.set_weather_hint(c.hint.into());
    ui.set_weather_note(c.note.clone().into());
    // AND HOME'S CARD, which is where the four lines above are actually drawn
    // since round 21. The four are kept because the forecast page's own
    // heading is composed from them and because `cell` is where the states are
    // decided; the card is those states, joined up.
    let card = card(state, units, now, built);
    ui.set_weather_headline(card.headline.into());
    ui.set_weather_sub(card.sub.into());
    // AND THE THREE THE FOCUSED FORM ADDS (round 42; the range was a fourth
    // until round 48 put it in the caps line, which `weather_sub` above is).
    // The glyph is what chooses between the two forms, so it is published
    // beside them rather than worked out again in the scene.
    ui.set_weather_card_glyph(card.glyph);
    ui.set_weather_card_temperature(card.temperature.into());
    ui.set_weather_card_condition(card.condition.into());
    // AND THE DAY AS A LINE (round 62): the two ends, the marker's word and
    // where on the track it stands. `recents::publish_stats_card` reads all
    // four back off the window into whichever of the two slots the reader put
    // this card in, exactly as it reads the three above.
    ui.set_weather_card_low(card.low.into());
    ui.set_weather_card_high(card.high.into());
    ui.set_weather_card_mark(card.mark.into());
    ui.set_weather_card_at(card.at);
    // Which page a tap on the cell opens. With no place there is nothing to
    // show, so it goes where a place is chosen.
    ui.set_weather_located(state.place().is_some());

    ui.set_weather_place(state.place().map(|p| p.name.clone()).unwrap_or_default().into());
    ui.set_weather_units(units.label().into());

    match state.forecast() {
        Some(f) => {
            let t = today(f, units);
            ui.set_weather_temperature(t.temperature.into());
            ui.set_weather_condition(t.condition.into());
            ui.set_weather_feels(t.feels.into());
            ui.set_weather_high_low(t.high_low.into());
            ui.set_weather_wind(t.wind.into());
            ui.set_weather_humidity(t.humidity.into());
            let list: Vec<crate::WeatherDay> = rows(f, units)
                .into_iter()
                .map(|r| crate::WeatherDay {
                    day: r.day.into(),
                    condition: r.condition.into(),
                    high: r.high.into(),
                    low: r.low.into(),
                    rain: r.rain.into(),
                    glyph: r.glyph,
                })
                .collect();
            ui.set_weather_days(slint::ModelRc::new(slint::VecModel::from(list)));
        }
        None => {
            // Emptied rather than left holding the last place's numbers. A
            // page that kept yesterday's forecast under a new town's name
            // would be the most convincing wrong thing this cell could do.
            ui.set_weather_temperature("".into());
            ui.set_weather_condition("".into());
            ui.set_weather_feels("".into());
            ui.set_weather_high_low("".into());
            ui.set_weather_wind("".into());
            ui.set_weather_humidity("".into());
            ui.set_weather_days(slint::ModelRc::new(
                slint::VecModel::<crate::WeatherDay>::from(Vec::new()),
            ));
        }
    }

    // The page's "as of" line is the cell's own note, published once, so the
    // two surfaces cannot disagree about the age of one reading.
    ui.set_weather_as_of(
        match state {
            State::Reading { .. } => c.note,
            _ => String::new(),
        }
        .into(),
    );

    let list: Vec<crate::PlaceHit> = hits
        .iter()
        .map(|h| crate::PlaceHit {
            name: h.name.clone().into(),
            region: h.where_.clone().into(),
        })
        .collect();
    ui.set_weather_hits(slint::ModelRc::new(slint::VecModel::from(list)));
    ui.set_weather_notice(notice.into());
}

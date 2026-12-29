//! The weather: what Open-Meteo said, how old it is, and what the cell says.
//!
//! NOTHING HERE TALKS TO THE NETWORK. The launcher does not open a socket and
//! does not link a TLS library; `/usr/sbin/libra2-weather` does the fetching
//! with curl, writes the raw JSON and a stamp under STATE_DIR, and sends
//! SIGUSR1. This module is the other end: it reads those two files, parses
//! them, works out how old the reading is, and composes every string the
//! weather cell and the weather page put on the glass.
//!
//! Two consequences worth stating, because both are deliberate.
//!
//! The RAW response is what is stored, not a digest of it. A parser that ran
//! at fetch time would put the shape of this file into a shell script, and the
//! next field Open-Meteo adds would need a change on both sides. The fetcher
//! knows the URL and nothing else about the payload.
//!
//! Every user-visible string is composed HERE rather than in a .slint literal.
//! That is the same rule ui/screens.slint keeps for the battery cell: the UI
//! renders what Rust hands it and invents nothing, so a state the device
//! cannot be in cannot be drawn.
//!
//! ## Credit
//!
//! The data model, the WMO code to icon table and the forecast selection are
//! transcribed from github.com/juicecultus/joan-dashboard (MIT, Copyright (c)
//! 2026 Justinian), which drives a Visionect e-ink dashboard from the same
//! Open-Meteo endpoints and made its choices for e-ink. Specifically:
//! `joan_dashboard.py`'s WMO_CODES table and its `fetch_weather` parameter
//! set, and `screens/weather_glance.py`'s `_draw_weather_icon`, which is where
//! the eight code CLASSES below come from - it groups the codes exactly this
//! way, because at icon size a light drizzle and a heavy one are one picture.
//! None of that code runs here or on the device; it is a design reference and
//! the transcription is ours. See DEVIATIONS.
//!
//! Open-Meteo itself is CC BY 4.0 and needs no key. The attribution is on the
//! Weather page.
//!
//! ## The fixtures
//!
//! `fixtures/open-meteo-forecast.json` and `fixtures/open-meteo-geocoding*.json`
//! are REAL responses, fetched on 2026-09-02 and checked in verbatim (one
//! trailing newline added so they are ordinary text files). A hand-written
//! fixture would only ever prove that the parser agrees with the person who
//! wrote it; these are what the service actually sends, including the fields
//! we do not read and the ones whose types are easy to guess wrong -
//! `weather_code` is an integer, every temperature is a float, and
//! `precipitation_probability_max` can be missing entirely.

use std::path::PathBuf;

/// Where the fetcher leaves what it fetched.
///
/// p1, under the app contract's own state root (docs/apps.md section 4), and
/// therefore CACHE-CLASS: a `fastboot flash rootfs` takes it, and losing it
/// costs one refresh. That is the right class for a weather reading and the
/// wrong one for the reader's chosen place, which is why the place lives in
/// home.conf on the card instead (libra2-ui/src/prefs.rs).
pub const STATE_DIR: &str = "/var/lib/libra2/launcher";
pub const FORECAST_FILE: &str = "weather.json";
pub const FORECAST_STAMP: &str = "weather.stamp";
pub const GEOCODE_FILE: &str = "geocode.json";
pub const GEOCODE_STAMP: &str = "geocode.stamp";

/// The fetcher, which is also the geocoder. One script, two subcommands, so
/// there is exactly one place that knows the endpoints and one place that
/// knows how to reach the network from this system.
pub const FETCHER: &str = "/usr/sbin/libra2-weather";

/// How old a reading may be and still be called fresh.
///
/// Two hours, against a fetcher the crontab runs every thirty minutes: four
/// missed runs. Below that a reading is shown plainly; above it the cell says
/// how old it is instead of pretending it is now.
pub const FRESH_FOR: i64 = 2 * 3600;

// ------------------------------------------------------------------- units

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Units {
    Metric,
    Imperial,
}

impl Units {
    pub fn as_str(self) -> &'static str {
        match self {
            Units::Metric => "metric",
            Units::Imperial => "imperial",
        }
    }

    /// What the settings row shows. The word, not the letter: this row is a
    /// sentence a reader chooses between, not an axis label.
    pub fn label(self) -> &'static str {
        match self {
            Units::Metric => "Celsius",
            Units::Imperial => "Fahrenheit",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Units::Metric => Units::Imperial,
            Units::Imperial => Units::Metric,
        }
    }

    /// Parse a `weather-units=` value. An unrecognised one is REPORTED and
    /// then treated as the default, the same way prefs::Widget::parse handles
    /// its own: a typo in a hand-edited file on the card should be findable in
    /// the log rather than silently becoming a setting.
    pub fn parse(v: &str) -> Self {
        match v.trim() {
            "metric" => Units::Metric,
            "imperial" => Units::Imperial,
            other => {
                say!(
                    "libra2-launcher2: home.conf: weather-units=\"{other}\" is not one of \
                     metric, imperial - using metric"
                );
                Units::Metric
            }
        }
    }

    /// Celsius in, the reader's own scale out.
    pub fn from_celsius(self, c: f64) -> f64 {
        match self {
            Units::Metric => c,
            Units::Imperial => c * 9.0 / 5.0 + 32.0,
        }
    }
}

/// A temperature as the glass shows it: a whole number and a degree sign.
///
/// No decimal, and no C or F after it. Open-Meteo reports tenths and no e-ink
/// weather cell has ever needed them, and the scale is a setting the reader
/// chose rather than something to repeat on every number.
///
/// U+00B0 DEGREE SIGN is declared in ui/app.slint's accent layer, so the
/// software renderer has a glyph for it. See the test at the foot of this
/// file, and main.rs's note on the middle dot for what happens otherwise.
pub fn degrees(celsius: f64, units: Units) -> String {
    let v = units.from_celsius(celsius).round();
    // -0.0 rounds to -0.0 and casts to 0, so "-0" cannot reach the glass.
    format!("{}\u{b0}", v as i64)
}

// -------------------------------------------------------- the WMO codes

/// The eight classes the glyphs are drawn for.
///
/// joan-dashboard's `_draw_weather_icon` groups the codes exactly this way and
/// the grouping is the useful part: at 210 px on a two-level panel there is no
/// picture that distinguishes light drizzle from heavy drizzle, so drawing one
/// would be a difference nobody can see. The WORDS keep the detail; the glyph
/// keeps the class.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sky {
    Clear,
    PartlyCloudy,
    Overcast,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Thunder,
    /// A code Open-Meteo has and this table does not. Drawn as the generic
    /// weather mark rather than as nothing, and never as an error.
    Unknown,
}

impl Sky {
    /// Which sky glyph draws it. 4 is the generic weather mark that was
    /// on this cell before there was a backend behind it; 10 upwards are the
    /// eight conditions. See ui/screens.slint and ui/icons.slint.
    pub fn glyph(self) -> i32 {
        match self {
            Sky::Clear => 10,
            Sky::PartlyCloudy => 11,
            Sky::Overcast => 12,
            Sky::Fog => 13,
            Sky::Drizzle => 14,
            Sky::Rain => 15,
            Sky::Snow => 16,
            Sky::Thunder => 17,
            Sky::Unknown => 4,
        }
    }
}

/// The generic weather mark, for a cell with no reading behind it.
pub const GLYPH_WEATHER: i32 = 4;

/// WMO code to class. joan-dashboard's grouping, extended to the codes it did
/// not draw: freezing drizzle joins drizzle, freezing rain joins rain, and
/// snow grains and both snow showers join snow.
pub fn sky(code: i64) -> Sky {
    match code {
        0 | 1 => Sky::Clear,
        2 => Sky::PartlyCloudy,
        3 => Sky::Overcast,
        45 | 48 => Sky::Fog,
        51 | 53 | 55 | 56 | 57 => Sky::Drizzle,
        61 | 63 | 65 | 66 | 67 | 80 | 81 | 82 => Sky::Rain,
        71 | 73 | 75 | 77 | 85 | 86 => Sky::Snow,
        95 | 96 | 99 => Sky::Thunder,
        _ => Sky::Unknown,
    }
}

/// WMO code to words.
///
/// The first eighteen entries are joan-dashboard's WMO_CODES verbatim, in its
/// own wording. The seven Open-Meteo documents and it does not carry - 56, 57,
/// 66, 67, 77, 85 and 86 - are written in the same register.
///
/// An unknown code returns None rather than "Unknown", so the caller decides
/// what to say. A cell that printed "Unknown" under a picture of a cloud would
/// be reporting a fault in this table as though it were the weather.
pub fn condition(code: i64) -> Option<&'static str> {
    Some(match code {
        0 => "Clear",
        1 => "Mainly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 => "Fog",
        48 => "Rime fog",
        51 => "Light drizzle",
        53 => "Drizzle",
        55 => "Heavy drizzle",
        56 => "Freezing drizzle",
        57 => "Heavy freezing drizzle",
        61 => "Light rain",
        63 => "Rain",
        65 => "Heavy rain",
        66 => "Freezing rain",
        67 => "Heavy freezing rain",
        71 => "Light snow",
        73 => "Snow",
        75 => "Heavy snow",
        77 => "Snow grains",
        80 => "Light showers",
        81 => "Showers",
        82 => "Heavy showers",
        85 => "Light snow showers",
        86 => "Snow showers",
        95 => "Thunderstorm",
        96 => "Thunderstorm and hail",
        99 => "Thunderstorm and heavy hail",
        _ => return None,
    })
}

/// Every code Open-Meteo documents, in one list, so the tests can walk it and
/// so a code added to `condition` without a class shows up as a failure rather
/// than as a blank picture in the field.
// Not read by the running launcher, and that is the point: it is the list the
// tests and the preview harness walk, so a code with no class or no words
// fails a build rather than drawing a blank picture in somebody's hand.
#[allow(dead_code)]
pub const WMO_CODES: &[i64] = &[
    0, 1, 2, 3, 45, 48, 51, 53, 55, 56, 57, 61, 63, 65, 66, 67, 71, 73, 75, 77, 80, 81, 82,
    85, 86, 95, 96, 99,
];

// ------------------------------------------------------------------- place

/// The reader's place: what to call it, and where to ask about.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

/// Coordinates are written and read at four decimals, which is about eleven
/// metres. More would be a false claim about a place name, and fewer would
/// move a village.
pub const COORD_DP: usize = 4;

pub fn fmt_coord(v: f64) -> String {
    format!("{v:.*}", COORD_DP)
}

/// A hit from the geocoding endpoint, as the pick list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub name: String,
    /// Region and country, joined for the row's second line. Either half can
    /// be missing: Open-Meteo omits `admin1` for a country-level result.
    pub where_: String,
    pub lat: f64,
    pub lon: f64,
}

impl Hit {
    pub fn place(&self) -> Place {
        Place { name: self.name.clone(), lat: self.lat, lon: self.lon }
    }
}

// ---------------------------------------------------------------- forecast

#[derive(Clone, Debug, PartialEq)]
pub struct Current {
    pub code: i64,
    pub temp_c: f64,
    pub feels_c: Option<f64>,
    pub humidity: Option<i64>,
    pub wind_kmh: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    /// ISO 8601 date, as Open-Meteo sends it: "2026-09-02".
    pub date: String,
    pub code: i64,
    pub high_c: f64,
    pub low_c: f64,
    /// Missing when the response did not carry the field, which is a legal
    /// response rather than a fault.
    pub rain_chance: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Forecast {
    pub current: Current,
    pub days: Vec<Day>,
}

/// Parse a forecast response.
///
/// LOUD on anything it cannot read, and specific about which field. A parser
/// that returned a default on bad input would put a plausible temperature on
/// the glass with nothing behind it, which is the exact failure this UI keeps
/// designing out.
pub fn parse(json: &str) -> Result<Forecast, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("not JSON: {e}"))?;

    // Open-Meteo reports its own refusals in the body with a 200 in front of
    // them, so this is not defensive: it is the documented error shape.
    if v.get("error").and_then(|e| e.as_bool()) == Some(true) {
        let why = v.get("reason").and_then(|r| r.as_str()).unwrap_or("no reason given");
        return Err(format!("the service refused the request: {why}"));
    }

    let cur = v.get("current").ok_or("no \"current\" in the response")?;
    let current = Current {
        code: num(cur, "weather_code")?.round() as i64,
        temp_c: num(cur, "temperature_2m")?,
        feels_c: opt_num(cur, "apparent_temperature"),
        humidity: opt_num(cur, "relative_humidity_2m").map(|h| h.round() as i64),
        wind_kmh: opt_num(cur, "wind_speed_10m"),
    };

    let daily = v.get("daily").ok_or("no \"daily\" in the response")?;
    let dates = arr(daily, "time")?;
    let codes = arr(daily, "weather_code")?;
    let highs = arr(daily, "temperature_2m_max")?;
    let lows = arr(daily, "temperature_2m_min")?;
    let rain = daily.get("precipitation_probability_max").and_then(|r| r.as_array());

    // The four arrays are parallel by contract. A response where they are not
    // is a response this cannot read, and saying so beats indexing past the
    // end of the shortest one.
    if codes.len() != dates.len() || highs.len() != dates.len() || lows.len() != dates.len() {
        return Err(format!(
            "the daily arrays disagree: {} dates, {} codes, {} highs, {} lows",
            dates.len(),
            codes.len(),
            highs.len(),
            lows.len()
        ));
    }

    let mut days = Vec::with_capacity(dates.len());
    for i in 0..dates.len() {
        let date = dates[i]
            .as_str()
            .ok_or_else(|| format!("daily.time[{i}] is not a date"))?
            .to_string();
        days.push(Day {
            code: codes[i]
                .as_f64()
                .ok_or_else(|| format!("daily.weather_code[{i}] is not a number"))?
                .round() as i64,
            high_c: highs[i]
                .as_f64()
                .ok_or_else(|| format!("daily.temperature_2m_max[{i}] is not a number"))?,
            low_c: lows[i]
                .as_f64()
                .ok_or_else(|| format!("daily.temperature_2m_min[{i}] is not a number"))?,
            rain_chance: rain
                .and_then(|r| r.get(i))
                .and_then(|x| x.as_f64())
                .map(|x| x.round() as i64),
            date,
        });
    }
    if days.is_empty() {
        return Err("the response carries no days at all".into());
    }

    Ok(Forecast { current, days })
}

/// Parse a geocoding response into the pick list.
///
/// An empty list is a RESULT, not an error: Open-Meteo omits `results`
/// entirely when nothing matched, which is what the caller has to tell the
/// reader about.
pub fn parse_geocoding(json: &str) -> Result<Vec<Hit>, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("not JSON: {e}"))?;
    let Some(results) = v.get("results") else { return Ok(Vec::new()) };
    let results = results.as_array().ok_or("\"results\" is not a list")?;

    let mut out = Vec::with_capacity(results.len());
    for (i, r) in results.iter().enumerate() {
        let name = r
            .get("name")
            .and_then(|n| n.as_str())
            .ok_or_else(|| format!("results[{i}] has no name"))?
            .to_string();
        let lat = num(r, "latitude").map_err(|e| format!("results[{i}]: {e}"))?;
        let lon = num(r, "longitude").map_err(|e| format!("results[{i}]: {e}"))?;
        // Region then country, and either can be absent.
        let mut parts: Vec<&str> = Vec::new();
        for key in ["admin1", "country"] {
            if let Some(s) = r.get(key).and_then(|x| x.as_str()) {
                if !s.is_empty() && !parts.contains(&s) {
                    parts.push(s);
                }
            }
        }
        out.push(Hit { name, where_: parts.join(", "), lat, lon });
    }
    Ok(out)
}

fn num(v: &serde_json::Value, key: &str) -> Result<f64, String> {
    v.get(key)
        .and_then(|x| x.as_f64())
        .ok_or_else(|| format!("no numeric \"{key}\""))
}

fn opt_num(v: &serde_json::Value, key: &str) -> Option<f64> {
    v.get(key).and_then(|x| x.as_f64())
}

fn arr<'a>(v: &'a serde_json::Value, key: &str) -> Result<&'a Vec<serde_json::Value>, String> {
    v.get(key)
        .and_then(|x| x.as_array())
        .ok_or_else(|| format!("no list \"daily.{key}\""))
}

// --------------------------------------------------------------------- age

/// How old a reading is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Age {
    /// The stamp is in the future, so the clock has moved since it was
    /// written and the difference means nothing. Never called fresh.
    Unknown,
    Seconds(i64),
}

pub fn age(now: i64, stamp: i64) -> Age {
    if stamp > now {
        Age::Unknown
    } else {
        Age::Seconds(now - stamp)
    }
}

pub fn is_fresh(age: Age) -> bool {
    matches!(age, Age::Seconds(s) if s <= FRESH_FOR)
}

/// An age in words. Whole units only, and never a false precision: a reading
/// taken ninety minutes ago is "an hour ago", not "1.5 hours ago".
///
/// This is the one thing that stays true when the clock is not set, because it
/// is a DIFFERENCE between two readings of the same clock rather than a claim
/// about what the time is. It stops being true if somebody sets the clock
/// between the fetch and the draw, which is what Age::Unknown covers in one
/// direction and what nothing can cover in the other.
pub fn age_text(age: Age) -> String {
    let Age::Seconds(s) = age else { return String::new() };
    if s < 120 {
        return "just now".into();
    }
    if s < 3600 {
        return format!("{} minutes ago", s / 60);
    }
    if s < 7200 {
        return "an hour ago".into();
    }
    if s < 86_400 {
        return format!("{} hours ago", s / 3600);
    }
    if s < 172_800 {
        return "a day ago".into();
    }
    format!("{} days ago", s / 86_400)
}

// ------------------------------------------------------------------- state

/// Everything the launcher knows about the weather right now.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Nobody has chosen a place. The cell says so and a tap goes to the
    /// Weather settings page.
    NoLocation,
    /// A place is set and no reading has ever landed for it.
    NoReading { place: Place },
    /// A place and a reading, however old.
    Reading { place: Place, forecast: Forecast, age: Age },
}

impl State {
    pub fn place(&self) -> Option<&Place> {
        match self {
            State::NoLocation => None,
            State::NoReading { place } | State::Reading { place, .. } => Some(place),
        }
    }

    pub fn forecast(&self) -> Option<&Forecast> {
        match self {
            State::Reading { forecast, .. } => Some(forecast),
            _ => None,
        }
    }
}

/// The four strings the home cell draws, in the order they are stacked.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub glyph: i32,
    /// The big slot: a temperature, or a word when there is no temperature.
    pub title: String,
    /// Under it: the place, or what to do about not having one.
    pub hint: String,
    /// The quiet line: when the reading was taken, or how old it is.
    pub note: String,
}

/// Compose the cell.
///
/// `built` is the image's own build date in epoch seconds, and it is the same
/// gate the status bar clock uses (sysfs::clock_text): a device whose clock
/// has never been set reads earlier than the day its own system was made, and
/// an absolute time from that clock would be a lie with a colon in it. When
/// the clock cannot be trusted the note falls back to the relative age, which
/// is true either way.
pub fn cell(state: &State, units: Units, now: i64, built: Option<i64>) -> Cell {
    match state {
        State::NoLocation => Cell {
            glyph: GLYPH_WEATHER,
            title: "Weather".into(),
            hint: "Set your location".into(),
            note: String::new(),
        },
        State::NoReading { place } => Cell {
            glyph: GLYPH_WEATHER,
            title: "No network".into(),
            hint: place.name.clone(),
            note: String::new(),
        },
        State::Reading { place, forecast, age } => {
            let stamp = match age {
                Age::Seconds(s) => Some(now - s),
                Age::Unknown => None,
            };
            let clock = stamp.and_then(|s| crate::sysfs::clock_text(s, built));
            let note = match (is_fresh(*age), clock) {
                (true, Some(t)) => format!("as of {t}"),
                _ => age_text(*age),
            };
            Cell {
                glyph: sky(forecast.current.code).glyph(),
                title: degrees(forecast.current.temp_c, units),
                hint: place.name.clone(),
                note,
            }
        }
    }
}

/// Home's weather CARD, in the form the ruling of 6 September 2026 asks for.
///
/// "weather widget on home needs to be more focused", with a phone's widget as
/// the reference: a sky glyph, the temperature large, the condition in words,
/// then the day's high and low. So the card that said `18° in Waddesdon, as of
/// 11:24 UTC` over `WEATHER` now says
///
/// ```text
///     [glyph] 20°
///     Partly cloudy
///     H 21° L 11°
/// ```
///
/// on stock's own three rows: the card's headline takes two of them and the
/// caps sub-line the third, which is where round 21 measured them off
/// screen_012 and where they stay.
///
/// THE DAY'S RANGE IS THE CAPS LINE (round 48), ruled on 6 September 2026:
/// "move H/L in Weather widget to bottom row instead of showing the location
/// (keep location row font)". So the row that read `WADDESDON` reads the day
/// in that row's own register - the sans at `home-caps` in `grey-mid`, which
/// is the face the ruling asks to keep - THE PLACE IS NOT ON THE CARD AT ALL,
/// and line one is the sky and the temperature alone.
///
/// AND ROUND 62 DRAWS THAT ROW RATHER THAN SETTING IT (mockup W3): a track at
/// the sliders' grey the width of the card's text block, ink from the left end
/// to where the reading stands, a marker there, and the three labels under it
/// - `L 11°` at the left end, `H 26°` at the right, `NOW` under the marker.
/// The card is
///
/// ```text
///     [glyph] 15°
///     Overcast
///     |=========o------------------|
///     L 14°        NOW        H 19°
/// ```
///
/// and the letters on that row are the same letters round 48 put there. What
/// this composes is [`Card::low`], [`Card::high`], [`Card::mark`] and
/// [`Card::at`]; where each label goes is the one thing about this card the
/// scene decides, because it is a position and not a word.
///
/// Rounds 42b to 42d had the range at the end of line one, first right-aligned
/// and then as the tail of one left-aligned run after a middle dot. That dot
/// went with it: there is nothing left on line one for a separator to stand
/// between. Round 48's own dot, between the range and [`CARD_EARLIER`], went
/// with the range - there is no sentence on the caps row to hang a word off
/// any more, so this card draws NO middle dot in any state.
///
/// THE TIME IS OFF THE CARD ENTIRELY. It is on the Weather page a tap opens,
/// where `weather_as_of` has published it since round 21, and the marker's own
/// word reads `EARLIER` instead of `NOW` when the reading is older than
/// [`CARD_STALE_AFTER`] - which is the fact a glance needs (this is not now)
/// without the precision a glance cannot use.
///
/// THE SUB-LINE IS NO LONGER THE CARD'S NAME in the state that has a reading,
/// and round 21's argument for the name is answered rather than ignored: a
/// name is what a card carries when it has nothing else to say, and this one
/// has the day. The two states with no reading still say `WEATHER`, which is
/// what stock's own sub-lines are; the state with a reading leaves
/// [`Card::sub`] empty, because that row is the day's line.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// The sky glyph, or 0 for a card drawn in the plain headline form. Zero
    /// rather than an option because it crosses into the .slint, where it is
    /// also what chooses between the two forms.
    pub glyph: i32,
    /// The big line: `20°`.
    pub temperature: String,
    /// THE DAY'S TWO ENDS, `L 11°` and `H 26°`, one at each end of the line
    /// the day is drawn as since round 62. Empty in the two states with no
    /// reading, which is also the two states that draw the plain form and no
    /// line one at all - and an empty `low` is what tells the scene there is
    /// no day to draw.
    ///
    /// They were one string, `range`, from round 42b: at the end of line one
    /// until round 48 and then as the caps line itself. The letters are the
    /// same letters; what changed is that they are now the labels at the two
    /// ends of a track rather than a sentence in the middle of a row.
    pub low: String,
    pub high: String,
    /// The caps word under the marker: [`CARD_NOW`], or [`CARD_EARLIER`]
    /// where the reading is older than [`CARD_STALE_AFTER`].
    pub mark: String,
    /// Where the marker sits on the track: 0 at the day's low, 1 at its high.
    /// [`day_at`] is the arithmetic and the two edges it holds.
    pub at: f32,
    /// Under it: `Partly cloudy`.
    pub condition: String,
    /// The one line a card with no reading behind it carries instead of the
    /// three above: `Set your location`, or the place.
    pub headline: String,
    pub sub: String,
}

/// The sub-line a card with no reading carries: this card is the weather.
pub const CARD_SUB: &str = "WEATHER";

/// How old a reading may be before the card says so.
///
/// THREE HOURS, and it is the brief's own figure rather than [`FRESH_FOR`]'s
/// two. The two are about different questions and both are answered honestly:
/// two hours is when the Weather page stops printing a clock time and starts
/// printing an age, because a clock time is a claim about now; three is when
/// the CARD, which prints no time at all, says the reading is not this
/// afternoon's. The fetcher runs every thirty minutes, so three hours is six
/// missed runs.
pub const CARD_STALE_AFTER: i64 = 3 * 3600;

/// The word the sub-line ends with when the reading is old.
pub const CARD_EARLIER: &str = "EARLIER";

/// The word under the marker on the day's line: this is where the reading
/// stands between the day's low and its high.
///
/// IT IS THE SLOT [`CARD_EARLIER`] TAKES when the reading is old (round 62).
/// Round 48 hung that word off the end of the caps line after a middle dot;
/// the caps line is three labels now and there is no sentence to hang it on,
/// so the word that names the marker says which of the two things the marker
/// is - where it is NOW, or where it was EARLIER. The fact reaches the glass
/// either way and the row keeps three labels.
pub const CARD_NOW: &str = "NOW";

/// Where the reading stands between the day's low and its high: 0 at the low,
/// 1 at the high, and never outside them.
///
/// THE CLAMP IS NOT TIDINESS. The current temperature and the day's two
/// extremes come from two different arrays of the same response, and a reading
/// taken at half past three can be above a high the service is still
/// forecasting for the whole day, or below the night's low. A marker off the
/// end of its own track would be a drawing of arithmetic rather than of a day,
/// so the ends of the track are the ends of the day.
///
/// A DAY WHOSE HIGH IS ITS LOW PUTS THE MARKER IN THE MIDDLE. There is no
/// fraction to take - the divisor is nought - and the honest drawing of a day
/// with no spread is a reading standing in the middle of one. The same answer
/// covers a range the service sends the wrong way round, because `high > low`
/// is false for it too.
///
/// AND SO DOES A FRACTION THAT IS NOT A NUMBER, which is the second guard and
/// is NOT the first one wearing a different hat: `high > low` is false for a
/// low the parser could not order, and true for a perfectly ordered day with a
/// current temperature that is not a number. `clamp` returns NaN for a NaN
/// rather than an end of the track, so the answer is checked and not assumed.
///
/// IT IS TAKEN ON CELSIUS, WHICH IS WHAT THE SERVICE SENDS, and never on the
/// rounded degrees the labels show: the reader's scale is a straight line
/// through both ends, so the fraction is the same in either of them, and the
/// unrounded figures are the ones the reading was actually taken at.
pub fn day_at(temp_c: f64, low_c: f64, high_c: f64) -> f32 {
    if !(high_c > low_c) {
        return 0.5;
    }
    let at = ((temp_c - low_c) / (high_c - low_c)) as f32;
    if !at.is_finite() {
        return 0.5;
    }
    at.clamp(0.0, 1.0)
}

/// The middle dot this device joins the two halves of a caps line with.
///
/// U+00B7 is declared in ui/app.slint's accent layer, which is what makes it
/// reach the glass rather than a blank gap of its own width. See the test at
/// the foot of this file.
///
/// IT IS NOT ON THIS CARD ANY MORE (round 62), and it is declared here anyway.
/// It was line one's separator from round 42d, in front of the day's range;
/// round 48 moved it to the caps line, between the range and [`CARD_EARLIER`];
/// round 62 draws that row as the day's own line, whose three labels are set
/// at three positions rather than joined into a sentence, and the word that
/// needed the dot is the marker's word now. So the whole of this device's
/// middle dots are the Reading stats card's, which `crate::stats::joined` sets
/// between the two halves of its caps line - and the one spelling of the mark
/// stays here, where every caps line on this screen has always taken it from.
pub const CARD_DOT: &str = " \u{b7} ";

pub fn card(state: &State, units: Units, now: i64, built: Option<i64>) -> Card {
    let c = cell(state, units, now, built);
    match state {
        // Both of these are the plain form: one serif line over the card's own
        // name, which is what stock's two cards are and what this card was
        // before there was a reading behind it.
        State::NoLocation => Card {
            glyph: 0,
            temperature: String::new(),
            low: String::new(),
            high: String::new(),
            mark: String::new(),
            at: 0.0,
            condition: String::new(),
            headline: c.hint.clone(),
            sub: CARD_SUB.to_string(),
        },
        State::NoReading { place } => Card {
            glyph: 0,
            temperature: String::new(),
            low: String::new(),
            high: String::new(),
            mark: String::new(),
            at: 0.0,
            condition: String::new(),
            headline: place.name.clone(),
            sub: CARD_SUB.to_string(),
        },
        // THE PLACE IS NOT ON THE CARD ANY MORE (round 48), so the state's own
        // `place` is not read here: it is on the Weather page a tap opens, and
        // the caps line it used to fill now carries the day's range.
        State::Reading { forecast, age, .. } => {
            let today = &forecast.days[0];
            // THE CAPS LINE (round 48), where the place used to be. Ruled on 6
            // September 2026: "move H/L in Weather widget to bottom row
            // instead of showing the location (keep location row font)". The H
            // and the L are kept as letters rather than as an arrow or a slash
            // because they are what a reader at arm's length reads without a
            // key, and they are NOT upper-cased on the way down here: they are
            // already capitals, and a degree sign has no case at all.
            let low = format!("L {}", degrees(today.low_c, units));
            let high = format!("H {}", degrees(today.high_c, units));
            // An age the clock cannot vouch for is treated as old, which is
            // what `is_fresh` does with Age::Unknown and for the same reason:
            // the one thing that must not happen is an old reading passing for
            // this afternoon's.
            let stale = match age {
                Age::Seconds(s) => *s > CARD_STALE_AFTER,
                Age::Unknown => true,
            };
            Card {
                glyph: c.glyph,
                temperature: c.title.clone(),
                low,
                high,
                mark: if stale { CARD_EARLIER } else { CARD_NOW }.to_string(),
                at: day_at(forecast.current.temp_c, today.low_c, today.high_c),
                condition: condition(forecast.current.code).unwrap_or("").to_string(),
                headline: String::new(),
                // NOTHING, AND THE THREE LABELS ARE WHY (round 62). The caps
                // row this string used to fill is the day's own line now: the
                // low at one end, the high at the other and the marker's word
                // between them, each drawn where it belongs on the track. A
                // sub-line under that row would be a fourth thing on a row
                // that has three, so the card's name is left to the two states
                // that have nothing else to say.
                sub: String::new(),
            }
        }
    }
}

// -------------------------------------------------------------- the page

/// One row of the Weather page's five-day list.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// "Today", then "Thu 4".
    pub day: String,
    pub condition: String,
    pub high: String,
    pub low: String,
    /// "" when the response did not carry a probability.
    pub rain: String,
    pub glyph: i32,
}

/// Today in full, for the head of the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Today {
    pub temperature: String,
    pub condition: String,
    pub feels: String,
    pub high_low: String,
    pub wind: String,
    pub humidity: String,
}

pub fn today(f: &Forecast, units: Units) -> Today {
    let d = &f.days[0];
    Today {
        temperature: degrees(f.current.temp_c, units),
        condition: condition(f.current.code).unwrap_or("").to_string(),
        feels: f
            .current
            .feels_c
            .map(|c| format!("Feels like {}", degrees(c, units)))
            .unwrap_or_default(),
        high_low: format!(
            "High {}  Low {}",
            degrees(d.high_c, units),
            degrees(d.low_c, units)
        ),
        // km/h in both scales would be wrong for a reader who chose
        // Fahrenheit, and the endpoint reports km/h whatever we ask about
        // temperature, so the conversion is here.
        wind: f
            .current
            .wind_kmh
            .map(|k| match units {
                Units::Metric => format!("Wind {} km/h", k.round() as i64),
                Units::Imperial => format!("Wind {} mph", (k * 0.621_371).round() as i64),
            })
            .unwrap_or_default(),
        humidity: f
            .current
            .humidity
            .map(|h| format!("Humidity {h}%"))
            .unwrap_or_default(),
    }
}

/// The next five days, one row each. Today is row zero and is included, so the
/// list reads as a week the reader is standing in rather than starting
/// tomorrow with no anchor.
pub const PAGE_DAYS: usize = 6;

pub fn rows(f: &Forecast, units: Units) -> Vec<Row> {
    f.days
        .iter()
        .take(PAGE_DAYS)
        .enumerate()
        .map(|(i, d)| Row {
            day: if i == 0 { "Today".into() } else { day_label(&d.date) },
            condition: condition(d.code).unwrap_or("").to_string(),
            high: degrees(d.high_c, units),
            low: degrees(d.low_c, units),
            rain: d.rain_chance.map(|p| format!("{p}%")).unwrap_or_default(),
            glyph: sky(d.code).glyph(),
        })
        .collect()
}

/// "2026-09-04" to "Fri 4".
///
/// The date arithmetic is Howard Hinnant's days_from_civil, which is exact for
/// every date in the proleptic Gregorian calendar and is four lines. A date
/// this cannot read gives back the date itself rather than a wrong weekday.
pub fn day_label(iso: &str) -> String {
    let Some((y, m, d)) = split_date(iso) else { return iso.to_string() };
    const NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    // 1970-01-01 is day 0 and was a Thursday, so +4 puts Sunday at 0.
    let idx = (days_from_civil(y, m, d) + 4).rem_euclid(7) as usize;
    format!("{} {}", NAMES[idx], d)
}

fn split_date(iso: &str) -> Option<(i64, i64, i64)> {
    let mut it = iso.split('-');
    let y = it.next()?.parse().ok()?;
    let m = it.next()?.parse().ok()?;
    let d = it.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    if it.next().is_some() {
        return None;
    }
    Some((y, m, d))
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

// ------------------------------------------------------------------- store

/// The two files the fetcher writes, read back.
///
/// Pointed at a directory rather than at STATE_DIR directly so the tests own
/// the directory they hand it, which is how prefs::Store is arranged and for
/// the same reason.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Store { dir: dir.into() }
    }

    /// The reading, if there is one. A missing file is not an error: it is a
    /// device that has not been near a network yet.
    ///
    /// A file that is THERE and will not parse IS an error, and it is reported
    /// and then treated as no reading at all. Half a forecast is worse than
    /// none.
    pub fn read(&self, now: i64) -> Option<(Forecast, Age)> {
        let path = self.dir.join(FORECAST_FILE);
        let raw = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) => {
                say!("libra2-launcher2: weather: cannot read {}: {e}", path.display());
                return None;
            }
        };
        let forecast = match parse(&raw) {
            Ok(f) => f,
            Err(e) => {
                say!(
                    "libra2-launcher2: weather: {} is not a forecast this can read: {e}",
                    path.display()
                );
                return None;
            }
        };
        // No stamp beside a forecast is a fetcher that was interrupted between
        // the two writes. The reading is real; its age is not knowable.
        let stamp = self.stamp(FORECAST_STAMP);
        Some((forecast, stamp.map(|s| age(now, s)).unwrap_or(Age::Unknown)))
    }

    /// The pick list the geocoder left, and how old it is.
    pub fn geocoding(&self, now: i64) -> Option<(Vec<Hit>, Age)> {
        let path = self.dir.join(GEOCODE_FILE);
        let raw = std::fs::read_to_string(&path).ok()?;
        match parse_geocoding(&raw) {
            Ok(hits) => {
                let stamp = self.stamp(GEOCODE_STAMP);
                Some((hits, stamp.map(|s| age(now, s)).unwrap_or(Age::Unknown)))
            }
            Err(e) => {
                say!(
                    "libra2-launcher2: weather: {} is not a place list this can read: {e}",
                    path.display()
                );
                None
            }
        }
    }

    /// Remove the pick list, so a search that is over cannot be mistaken for
    /// one that has just answered.
    pub fn clear_geocoding(&self) {
        for name in [GEOCODE_FILE, GEOCODE_STAMP] {
            let p = self.dir.join(name);
            match std::fs::remove_file(&p) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    say!("libra2-launcher2: weather: cannot remove {}: {e}", p.display())
                }
            }
        }
    }

    fn stamp(&self, name: &str) -> Option<i64> {
        let path = self.dir.join(name);
        let raw = std::fs::read_to_string(&path).ok()?;
        match raw.trim().parse::<i64>() {
            Ok(v) => Some(v),
            Err(e) => {
                say!(
                    "libra2-launcher2: weather: {} does not hold a number: {e}",
                    path.display()
                );
                None
            }
        }
    }

    /// The whole state, place and reading together.
    pub fn state(&self, place: Option<Place>, now: i64) -> State {
        let Some(place) = place else { return State::NoLocation };
        match self.read(now) {
            Some((forecast, age)) => State::Reading { place, forecast, age },
            None => State::NoReading { place },
        }
    }
}

// ------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    const FORECAST: &str = include_str!("../fixtures/open-meteo-forecast.json");
    const GEOCODING: &str = include_str!("../fixtures/open-meteo-geocoding.json");
    const GEOCODING_EMPTY: &str =
        include_str!("../fixtures/open-meteo-geocoding-empty.json");

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("libra2-weather-test-{}-{}", tag, std::process::id()));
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

    fn waddesdon() -> Place {
        Place { name: "Waddesdon".into(), lat: 51.845, lon: -0.943 }
    }

    /// The whole of the checked-in response, read the way the device reads it.
    ///
    /// Every number below was in the file the service sent on 2026-09-02, and
    /// they are asserted rather than described: a parser that silently picked
    /// the wrong array would still produce a Forecast, and only the values say
    /// which one it read.
    #[test]
    fn the_real_response_parses_into_the_numbers_it_carries() {
        let f = parse(FORECAST).expect("the fixture is a forecast");
        assert_eq!(f.current.code, 3);
        assert_eq!(f.current.temp_c, 14.9);
        assert_eq!(f.current.feels_c, Some(14.0));
        assert_eq!(f.current.humidity, Some(79));
        assert_eq!(f.current.wind_kmh, Some(8.3));

        assert_eq!(f.days.len(), 6, "today and the next five");
        assert_eq!(f.days[0].date, "2026-09-02");
        assert_eq!(f.days[0].code, 53);
        assert_eq!(f.days[0].high_c, 19.0);
        assert_eq!(f.days[0].low_c, 13.7);
        assert_eq!(f.days[0].rain_chance, Some(64));
        assert_eq!(f.days[5].date, "2026-09-07");
        assert_eq!(f.days[5].high_c, 19.9);
    }

    #[test]
    fn a_response_that_cannot_be_read_says_which_field() {
        // Not JSON at all. This is what a captive portal's login page looks
        // like coming back through curl, and it must not be a forecast.
        let e = parse("<html>Sign in to continue</html>").expect_err("refused");
        assert!(e.starts_with("not JSON"), "{e}");

        // JSON, and not this shape.
        let e = parse("{\"hello\":1}").expect_err("refused");
        assert_eq!(e, "no \"current\" in the response");

        // The service's own refusal, which arrives with a 200 in front of it.
        let e = parse("{\"error\":true,\"reason\":\"Latitude must be in range\"}")
            .expect_err("refused");
        assert!(e.contains("Latitude must be in range"), "{e}");

        // Parallel arrays that are not parallel. Indexing past the shortest
        // one would panic, and this crate is panic = abort on the device.
        let e = parse(
            "{\"current\":{\"weather_code\":0,\"temperature_2m\":1},\
              \"daily\":{\"time\":[\"2026-09-02\",\"2026-09-03\"],\
              \"weather_code\":[0],\"temperature_2m_max\":[1,2],\
              \"temperature_2m_min\":[0,1]}}",
        )
        .expect_err("refused");
        assert!(e.contains("2 dates, 1 codes"), "{e}");
    }

    /// precipitation_probability_max is optional in the response and optional
    /// here. The row simply has no rain column, rather than showing 0%, which
    /// would be a forecast of a dry day that nobody made.
    #[test]
    fn a_day_with_no_rain_probability_shows_no_rain_probability() {
        let f = parse(
            "{\"current\":{\"weather_code\":0,\"temperature_2m\":10},\
              \"daily\":{\"time\":[\"2026-09-02\"],\"weather_code\":[0],\
              \"temperature_2m_max\":[14],\"temperature_2m_min\":[7]}}",
        )
        .expect("a forecast with no probabilities");
        assert_eq!(f.days[0].rain_chance, None);
        assert_eq!(rows(&f, Units::Metric)[0].rain, "");
    }

    /// The brief's requirement, held against the list Open-Meteo documents.
    #[test]
    fn every_documented_wmo_code_has_a_class_and_words() {
        for &c in WMO_CODES {
            assert_ne!(sky(c), Sky::Unknown, "code {c} falls through to Unknown");
            assert!(condition(c).is_some(), "code {c} has no words");
            assert_ne!(sky(c).glyph(), GLYPH_WEATHER, "code {c} draws the generic mark");
        }
        // And a code that is not in the list is handled rather than mapped.
        assert_eq!(sky(4), Sky::Unknown);
        assert_eq!(condition(4), None);
        assert_eq!(sky(4).glyph(), GLYPH_WEATHER);
    }

    /// Eight classes, eight glyphs, all different. A copy-paste that gave two
    /// classes the same glyph would draw rain over a clear sky and nothing
    /// else in the build would notice.
    #[test]
    fn the_eight_classes_draw_eight_different_glyphs() {
        let all = [
            Sky::Clear,
            Sky::PartlyCloudy,
            Sky::Overcast,
            Sky::Fog,
            Sky::Drizzle,
            Sky::Rain,
            Sky::Snow,
            Sky::Thunder,
        ];
        let mut seen: Vec<i32> = all.iter().map(|s| s.glyph()).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), all.len(), "two classes share a glyph");
    }

    #[test]
    fn temperatures_are_whole_numbers_in_the_readers_own_scale() {
        assert_eq!(degrees(14.9, Units::Metric), "15\u{b0}");
        assert_eq!(degrees(14.9, Units::Imperial), "59\u{b0}");
        assert_eq!(degrees(0.0, Units::Metric), "0\u{b0}");
        assert_eq!(degrees(-3.4, Units::Metric), "-3\u{b0}");
        // The one that would otherwise print a minus sign in front of zero.
        assert_eq!(degrees(-0.4, Units::Metric), "0\u{b0}");
    }

    #[test]
    fn the_staleness_threshold_is_the_one_the_crontab_is_written_against() {
        assert!(is_fresh(age(1_000_000, 1_000_000)));
        assert!(is_fresh(age(1_000_000, 1_000_000 - FRESH_FOR)));
        assert!(!is_fresh(age(1_000_000, 1_000_000 - FRESH_FOR - 1)));
        // A stamp from the future is not fresh, and is not negative either.
        assert_eq!(age(1_000_000, 1_000_001), Age::Unknown);
        assert!(!is_fresh(Age::Unknown));
    }

    #[test]
    fn an_age_reads_as_a_person_would_say_it() {
        assert_eq!(age_text(Age::Seconds(0)), "just now");
        assert_eq!(age_text(Age::Seconds(119)), "just now");
        assert_eq!(age_text(Age::Seconds(120)), "2 minutes ago");
        assert_eq!(age_text(Age::Seconds(3_599)), "59 minutes ago");
        assert_eq!(age_text(Age::Seconds(3_600)), "an hour ago");
        assert_eq!(age_text(Age::Seconds(7_199)), "an hour ago");
        assert_eq!(age_text(Age::Seconds(7_200)), "2 hours ago");
        assert_eq!(age_text(Age::Seconds(86_399)), "23 hours ago");
        assert_eq!(age_text(Age::Seconds(86_400)), "a day ago");
        assert_eq!(age_text(Age::Seconds(172_800)), "2 days ago");
        assert_eq!(age_text(Age::Unknown), "");
    }

    /// The four states the brief names, each composed once and checked as a
    /// whole. NOTHING here is grey: the difference between them is entirely in
    /// the words, which is the rule ui/screens.slint states for this cell.
    #[test]
    fn the_four_cell_states_say_four_different_true_things() {
        // 2026-09-01T00:00:00Z, the day this system was made, and a reading
        // taken at 14:20 UTC the next day.
        let built = 1_788_220_800;
        let taken = built + 86_400 + 14 * 3600 + 20 * 60;
        let f = parse(FORECAST).expect("a forecast");

        let c = cell(&State::NoLocation, Units::Metric, taken, Some(built));
        assert_eq!(c.glyph, GLYPH_WEATHER);
        assert_eq!((c.title.as_str(), c.hint.as_str(), c.note.as_str()),
                   ("Weather", "Set your location", ""));

        let c = cell(
            &State::NoReading { place: waddesdon() },
            Units::Metric,
            taken,
            Some(built),
        );
        assert_eq!((c.title.as_str(), c.hint.as_str()), ("No network", "Waddesdon"));

        // Fresh: the reading was taken now, and the clock is past the build
        // date, so the note is an absolute time.
        let fresh = State::Reading {
            place: waddesdon(),
            forecast: f.clone(),
            age: Age::Seconds(0),
        };
        let c = cell(&fresh, Units::Metric, taken, Some(built));
        assert_eq!(c.title, "15\u{b0}");
        assert_eq!(c.hint, "Waddesdon");
        assert_eq!(c.note, "as of 14:20 UTC");
        assert_eq!(c.glyph, Sky::Overcast.glyph(), "the fixture's code is 3");

        // Cached: three hours old, so past FRESH_FOR, and the note carries the
        // age rather than a time that reads as current.
        let stale = State::Reading {
            place: waddesdon(),
            forecast: f,
            age: Age::Seconds(3 * 3600),
        };
        let c = cell(&stale, Units::Metric, taken, Some(built));
        assert_eq!(c.title, "15\u{b0}");
        assert_eq!(c.note, "3 hours ago");
    }

    /// Round 42: the card in each of its four states, composed to the letter,
    /// and round 42b's two lines: the tail of line one and the sub-line.
    #[test]
    fn the_card_says_the_sky_the_temperature_the_words_and_the_days_range() {
        let built = 1_788_220_800;
        let taken = built + 86_400 + 14 * 3600 + 20 * 60;
        let f = parse(FORECAST).expect("a forecast");

        // No location: the plain form, and stock's own sub-line under it.
        let k = card(&State::NoLocation, Units::Metric, taken, Some(built));
        assert_eq!(k.glyph, 0, "no glyph is what says `draw the plain form`");
        assert_eq!(k.headline, "Set your location");
        assert_eq!(k.sub, "WEATHER");
        assert_eq!((k.temperature.as_str(), k.condition.as_str()), ("", ""));
        assert_eq!(k.low, "", "no reading, so no day to draw and no line for it");
        assert_eq!((k.high.as_str(), k.mark.as_str()), ("", ""));

        // A place and nothing back yet: the place over WEATHER.
        let k = card(
            &State::NoReading { place: waddesdon() },
            Units::Metric,
            taken,
            Some(built),
        );
        assert_eq!((k.glyph, k.headline.as_str(), k.sub.as_str()), (0, "Waddesdon", "WEATHER"));
        assert_eq!((k.low.as_str(), k.high.as_str(), k.mark.as_str()), ("", "", ""));

        // A fresh reading: the focused form. The fixture's current code is 3,
        // which is overcast, its current temperature is 14.9 and its first day
        // runs 19.0 to 13.7.
        let fresh = State::Reading {
            place: waddesdon(),
            forecast: f.clone(),
            age: Age::Seconds(11 * 60),
        };
        let k = card(&fresh, Units::Metric, taken, Some(built));
        assert_eq!(k.glyph, Sky::Overcast.glyph());
        assert_eq!(k.temperature, "15\u{b0}");
        assert_eq!(k.condition, "Overcast");
        // ROUND 48 PUT THE DAY WHERE THE PLACE WAS and round 62 draws it: the
        // low at one end of the track, the high at the other, and the word for
        // the marker between them. The letters are round 48's own.
        assert_eq!(k.low, "L 14\u{b0}");
        assert_eq!(k.high, "H 19\u{b0}");
        assert_eq!(k.mark, "NOW", "a fresh reading is where the day stands now");
        assert_eq!(k.sub, "", "that row is the day's line, so it has no sub-line");
        assert!(!k.low.contains("WADDESDON"), "the place is off the card");
        assert_eq!(k.headline, "", "the plain form's line is not drawn beside the other one");
        // AND THE MARKER IS ON THE DAY: 14.9 between 13.7 and 19.0.
        assert!((k.at - 1.2 / 5.3).abs() < 0.0001, "{}", k.at);
        // NO TIME ON THE CARD, in any state. It is on the page the tap opens.
        assert!(!k.temperature.contains(':') && !k.low.contains(':'));
        assert!(!k.high.contains(':') && !k.mark.contains("UTC"));

        // The reader's own scale, in the temperature and in the day's two ends
        // with it - and the marker does NOT move, because a fraction of a day
        // is the same fraction in either scale.
        let k = card(&fresh, Units::Imperial, taken, Some(built));
        assert_eq!(k.temperature, "59\u{b0}");
        assert_eq!((k.low.as_str(), k.high.as_str()), ("L 57\u{b0}", "H 66\u{b0}"));
        assert!((k.at - 1.2 / 5.3).abs() < 0.0001, "{}", k.at);

        // Three hours is still today's reading; a minute past it is not, and
        // the word under the marker is the whole of the difference.
        let mark = |s: i64| {
            card(
                &State::Reading { place: waddesdon(), forecast: f.clone(), age: Age::Seconds(s) },
                Units::Metric,
                taken,
                Some(built),
            )
            .mark
        };
        assert_eq!(mark(CARD_STALE_AFTER), "NOW");
        assert_eq!(mark(CARD_STALE_AFTER + 60), "EARLIER");
        assert_eq!(CARD_STALE_AFTER, 3 * 3600, "the brief's own three hours");

        // AND THE DAY DOES NOT MOVE WHEN THE READING GOES STALE. A high and a
        // low a reader can no longer date are still the day's, and the marker
        // still stands where the reading was taken.
        let old = card(
            &State::Reading {
                place: waddesdon(),
                forecast: f.clone(),
                age: Age::Seconds(CARD_STALE_AFTER + 60),
            },
            Units::Metric,
            taken,
            Some(built),
        );
        assert_eq!((old.low.as_str(), old.high.as_str()), ("L 14\u{b0}", "H 19\u{b0}"));
        assert_eq!(old.mark, "EARLIER");
        assert!((old.at - 1.2 / 5.3).abs() < 0.0001, "{}", old.at);
        assert_eq!(old.temperature, "15\u{b0}");

        // And an age the clock cannot vouch for is treated as old rather than
        // as current, which is the only safe direction to be wrong in.
        let k = card(
            &State::Reading { place: waddesdon(), forecast: f, age: Age::Unknown },
            Units::Metric,
            taken,
            Some(built),
        );
        assert_eq!(k.mark, "EARLIER");
    }

    /// ROUND 62: where the marker sits, and the two days that have no fraction
    /// to take.
    #[test]
    fn the_marker_stands_between_the_days_two_ends_and_never_outside_them() {
        // The middle of a day, and its two ends.
        assert!((day_at(15.0, 10.0, 20.0) - 0.5).abs() < 0.0001);
        assert_eq!(day_at(10.0, 10.0, 20.0), 0.0);
        assert_eq!(day_at(20.0, 10.0, 20.0), 1.0);
        // A quarter of the way up it, which is the arithmetic written out.
        assert!((day_at(12.5, 10.0, 20.0) - 0.25).abs() < 0.0001);

        // THE CLAMP. A reading above the day's forecast high or below its low
        // is a reading the service really sent, and the ends of the track are
        // the ends of the day.
        assert_eq!(day_at(31.4, 10.0, 20.0), 1.0);
        assert_eq!(day_at(-8.0, 10.0, 20.0), 0.0);

        // A DAY WITH NO SPREAD PUTS THE MARKER IN THE MIDDLE, wherever the
        // reading is: there is no fraction to take of nothing.
        assert_eq!(day_at(11.0, 11.0, 11.0), 0.5);
        assert_eq!(day_at(30.0, 11.0, 11.0), 0.5);
        // And so does a range that arrives the wrong way round.
        assert_eq!(day_at(15.0, 20.0, 10.0), 0.5);
        // A value the parser could not order is the same answer and not a
        // marker drawn nowhere. The two guards are both needed: the ends fail
        // `high > low`, and a reading that is not a number passes it and comes
        // back out of the division as a fraction that is not one either.
        assert_eq!(day_at(f64::NAN, 10.0, 20.0), 0.5);
        assert_eq!(day_at(15.0, f64::NAN, 20.0), 0.5);
        assert_eq!(day_at(15.0, 10.0, f64::NAN), 0.5);
        // An unbounded reading is not a measurement either, so it is the same
        // answer rather than an end of the track.
        assert_eq!(day_at(f64::INFINITY, 10.0, 20.0), 0.5);

        // Every answer is on the track.
        for t in [-40.0, -0.5, 0.0, 7.7, 19.0, 55.0] {
            let v = day_at(t, 13.7, 19.0);
            assert!((0.0..=1.0).contains(&v), "{t} gave {v}");
        }
    }

    /// A device whose clock has never been set must not print a time.
    ///
    /// This is the same gate the status bar keeps, and it is why the note
    /// falls back to the age: an unset clock still measures elapsed seconds
    /// correctly, so "just now" is true where "as of 0:19 UTC" would not be.
    #[test]
    fn an_unset_clock_gives_an_age_and_never_a_time() {
        let built = 1_788_220_800;
        let f = parse(FORECAST).expect("a forecast");
        let state =
            State::Reading { place: waddesdon(), forecast: f, age: Age::Seconds(0) };
        // now is well before the build date, which is what an unset RTC looks
        // like: the system cannot be older than the software on it.
        let c = cell(&state, Units::Metric, 1_200, Some(built));
        assert_eq!(c.note, "just now");
        assert!(!c.note.contains("UTC"));
    }

    #[test]
    fn the_page_reads_today_first_and_then_five_named_days() {
        let f = parse(FORECAST).expect("a forecast");
        let r = rows(&f, Units::Metric);
        assert_eq!(r.len(), 6);
        assert_eq!(r[0].day, "Today");
        // 2026-09-03 is a Thursday, 2026-09-07 a Monday. Checked against the
        // calendar, not against this code.
        assert_eq!(r[1].day, "Thu 3");
        assert_eq!(r[5].day, "Mon 7");
        assert_eq!(r[0].condition, "Drizzle");
        assert_eq!((r[0].high.as_str(), r[0].low.as_str()), ("19\u{b0}", "14\u{b0}"));
        assert_eq!(r[0].rain, "64%");
        assert_eq!(r[0].glyph, Sky::Drizzle.glyph());

        let t = today(&f, Units::Metric);
        assert_eq!(t.temperature, "15\u{b0}");
        assert_eq!(t.condition, "Overcast");
        assert_eq!(t.feels, "Feels like 14\u{b0}");
        assert_eq!(t.high_low, "High 19\u{b0}  Low 14\u{b0}");
        assert_eq!(t.wind, "Wind 8 km/h");
        assert_eq!(t.humidity, "Humidity 79%");

        // And the same page in the other scale, because the wind unit has to
        // travel with the temperature scale rather than staying metric.
        let t = today(&f, Units::Imperial);
        assert_eq!(t.temperature, "59\u{b0}");
        assert_eq!(t.wind, "Wind 5 mph");
    }

    /// A date this cannot read gives the date back rather than a wrong day.
    #[test]
    fn a_weekday_is_the_calendars_and_a_bad_date_is_not_guessed() {
        assert_eq!(day_label("1970-01-01"), "Thu 1");
        assert_eq!(day_label("2000-02-29"), "Tue 29");
        assert_eq!(day_label("2026-09-02"), "Wed 2");
        assert_eq!(day_label("not-a-date"), "not-a-date");
        assert_eq!(day_label("2026-13-40"), "2026-13-40");
        assert_eq!(day_label("2026-09"), "2026-09");
    }

    #[test]
    fn the_pick_list_is_what_the_geocoder_actually_returned() {
        let hits = parse_geocoding(GEOCODING).expect("a place list");
        assert_eq!(hits.len(), 6);
        assert_eq!(hits[0].name, "Cambridge");
        assert_eq!(hits[0].where_, "England, United Kingdom");
        assert_eq!(hits[0].lat, 52.2);
        assert_eq!(hits[1].where_, "Massachusetts, United States");
        assert_eq!(
            hits[0].place(),
            Place { name: "Cambridge".into(), lat: 52.2, lon: 0.11667 }
        );
    }

    /// Nothing matched is a RESULT. Open-Meteo omits "results" entirely, and a
    /// parser that called that an error would put a fault message where "no
    /// places found" belongs.
    #[test]
    fn a_name_that_matches_nothing_is_an_empty_list_and_not_a_fault() {
        assert_eq!(parse_geocoding(GEOCODING_EMPTY).expect("empty"), Vec::new());
        assert!(parse_geocoding("not json").is_err());
    }

    #[test]
    fn a_device_that_has_never_fetched_has_no_reading_and_no_error() {
        let s = Scratch::new("empty");
        let store = Store::at(s.0.clone());
        assert_eq!(store.read(1_000_000), None);
        assert_eq!(store.state(None, 1_000_000), State::NoLocation);
        assert_eq!(
            store.state(Some(waddesdon()), 1_000_000),
            State::NoReading { place: waddesdon() }
        );
    }

    #[test]
    fn what_the_fetcher_writes_is_what_the_store_reads() {
        let s = Scratch::new("roundtrip");
        std::fs::write(s.0.join(FORECAST_FILE), FORECAST).expect("forecast");
        std::fs::write(s.0.join(FORECAST_STAMP), "1000000\n").expect("stamp");
        let store = Store::at(s.0.clone());
        let (f, a) = store.read(1_000_060).expect("a reading");
        assert_eq!(f.current.temp_c, 14.9);
        assert_eq!(a, Age::Seconds(60));

        // A forecast with no stamp beside it: a fetcher interrupted between
        // its two writes. The reading is real and its age is not knowable.
        std::fs::remove_file(s.0.join(FORECAST_STAMP)).expect("remove");
        let (_, a) = store.read(1_000_060).expect("still a reading");
        assert_eq!(a, Age::Unknown);
    }

    /// Half a forecast is worse than none.
    #[test]
    fn a_file_that_will_not_parse_is_no_reading_at_all() {
        let s = Scratch::new("truncated");
        // Exactly what an interrupted download leaves: the first half of a
        // real response.
        std::fs::write(s.0.join(FORECAST_FILE), &FORECAST[..600]).expect("half");
        std::fs::write(s.0.join(FORECAST_STAMP), "1000000\n").expect("stamp");
        let store = Store::at(s.0.clone());
        assert_eq!(store.read(1_000_060), None);
        assert_eq!(
            store.state(Some(waddesdon()), 1_000_060),
            State::NoReading { place: waddesdon() }
        );
    }

    #[test]
    fn a_search_that_is_over_leaves_nothing_behind_to_be_mistaken_for_a_new_one() {
        let s = Scratch::new("geocode");
        std::fs::write(s.0.join(GEOCODE_FILE), GEOCODING).expect("hits");
        std::fs::write(s.0.join(GEOCODE_STAMP), "1000000\n").expect("stamp");
        let store = Store::at(s.0.clone());
        let (hits, a) = store.geocoding(1_000_005).expect("a pick list");
        assert_eq!(hits.len(), 6);
        assert_eq!(a, Age::Seconds(5));
        store.clear_geocoding();
        assert!(store.geocoding(1_000_005).is_none());
        // And clearing twice is not an error.
        store.clear_geocoding();
    }

    #[test]
    fn units_survive_being_written_down_and_a_bad_one_does_not_take_the_ui_with_it() {
        for u in [Units::Metric, Units::Imperial] {
            assert_eq!(Units::parse(u.as_str()), u);
            assert_eq!(u.other().other(), u);
        }
        assert_eq!(Units::parse("kelvin"), Units::Metric);
        assert_eq!(Units::Metric.label(), "Celsius");
        assert_eq!(Units::Imperial.label(), "Fahrenheit");
    }

    /// Coordinates are stored at four decimals, so a place written to the card
    /// and read back is the same place.
    #[test]
    fn a_coordinate_survives_the_card() {
        assert_eq!(fmt_coord(51.845), "51.8450");
        assert_eq!(fmt_coord(-0.943), "-0.9430");
        assert_eq!(fmt_coord(0.11667), "0.1167");
        for v in [51.845_f64, -0.943, 0.1167, -71.1056] {
            assert_eq!(fmt_coord(v).parse::<f64>().expect("a number"), v);
        }
    }

    /// Every non-ASCII character this module can put on the glass has to be
    /// one the software renderer baked a glyph for, which means one that
    /// appears in a .slint literal. The degree sign is the only one, and it
    /// rides in on the keyboard's accent layer - so this test is what stops a
    /// tidy-up of that literal from silently blanking every temperature.
    ///
    /// The same rule and the same failure as main.rs's build-label sweep.
    #[test]
    fn every_character_the_weather_shows_is_one_the_ui_can_draw() {
        const UI: &str = include_str!("../ui/app.slint");
        let code: String = UI
            .lines()
            .map(|l| match l.find("//") {
                Some(i) => &l[..i],
                None => l,
            })
            .collect::<Vec<_>>()
            .join("\n");

        let f = parse(FORECAST).expect("a forecast");
        let mut shown = String::new();
        for units in [Units::Metric, Units::Imperial] {
            let t = today(&f, units);
            shown.push_str(&t.temperature);
            shown.push_str(&t.condition);
            shown.push_str(&t.feels);
            shown.push_str(&t.high_low);
            shown.push_str(&t.wind);
            shown.push_str(&t.humidity);
            for r in rows(&f, units) {
                shown.push_str(&r.day);
                shown.push_str(&r.condition);
                shown.push_str(&r.high);
                shown.push_str(&r.low);
                shown.push_str(&r.rain);
            }
            for state in [
                State::NoLocation,
                State::NoReading { place: waddesdon() },
                State::Reading {
                    place: waddesdon(),
                    forecast: f.clone(),
                    age: Age::Seconds(0),
                },
                // AND A STALE ONE, whose marker carries a word of its own
                // since round 62.
                State::Reading {
                    place: waddesdon(),
                    forecast: f.clone(),
                    age: Age::Seconds(CARD_STALE_AFTER + 60),
                },
            ] {
                let c = cell(&state, units, 1_788_300_000, Some(1_788_220_800));
                shown.push_str(&c.title);
                shown.push_str(&c.hint);
                shown.push_str(&c.note);
                // AND HOME'S CARD, which carries two more degree signs than
                // the cell does: the day's two ends, which are the labels at
                // the two ends of the line the day is drawn as.
                let k = card(&state, units, 1_788_300_000, Some(1_788_220_800));
                shown.push_str(&k.temperature);
                shown.push_str(&k.low);
                shown.push_str(&k.high);
                shown.push_str(&k.mark);
                shown.push_str(&k.condition);
                shown.push_str(&k.headline);
                shown.push_str(&k.sub);
            }
            shown.push_str(units.label());
        }
        // Every word in the table too, not only the ones the fixture happens
        // to reach.
        for &c in WMO_CODES {
            shown.push_str(condition(c).expect("words"));
        }

        assert!(shown.len() > 400, "the sweep looked at too little to prove anything");
        for c in shown.chars() {
            if c.is_ascii() {
                continue;
            }
            assert!(
                code.contains(c),
                "the weather shows {c:?}, and no literal in ui/app.slint declares it, so \
                 the software renderer has no glyph for it and it will draw as a gap"
            );
        }
    }

    /// THE DAY IS DRAWN IN INK OVER THE SLIDERS' OWN GREY, and this reads
    /// ui/screens.slint to say so: a track at `Theme.grey-rule`, which is the
    /// level every slider on this device draws its track at, the ink over it
    /// to where the reading stands, the marker there, and the three labels
    /// under it in the caps row's own register.
    ///
    /// The scene decides the POSITIONS and this file composes the WORDS, which
    /// is the same division every card on this screen is built on. So what is
    /// held here is that each of the three labels is one of this module's own
    /// strings and none of them is a literal in the scene.
    #[test]
    fn the_days_line_is_ink_over_the_sliders_grey() {
        const SCENE: &str = include_str!("../ui/screens.slint");
        let card = SCENE
            .split("component HomeCard inherits Rectangle {")
            .nth(1)
            .expect("the card is drawn")
            .split("export component")
            .next()
            .expect("the component ends");
        // The track, the ink, the marker and the labels: four blocks, each
        // drawn only where there is a day to draw.
        assert_eq!(
            card.matches("if root.low != \"\":").count(),
            4,
            "the track, the ink over it, the marker and the three labels"
        );
        assert!(card.contains("background: Theme.grey-rule;"), "the track is the sliders' grey");
        // Approved two-column weather layout, 9 September 2026.
        assert!(card.contains("width: root.weather-text-w * Math.clamp(root.at, 0.0, 1.0);"));
        assert!(card.contains("width: root.weather-text-w;"), "track and labels share the condition column");
        assert!(card.contains("height: Theme.home-card-day-h / 2;"), "half-thickness track");
        assert!(card.contains("width: Theme.home-card-day-mark;"), "the marker is on the track");
        // Every word on that row is composed here.
        for slot in ["text: root.low;", "text: root.high;", "text: root.mark;"] {
            assert!(card.contains(slot), "the scene draws {slot} rather than words of its own");
        }
        assert!(!card.contains("\"NOW\""), "the marker's word is this module's");
    }

    /// ROUND 62 TOOK THE LAST MIDDLE DOT OFF THIS CARD with the sentence it
    /// joined. Round 42d had one on line one, in front of the day's range;
    /// round 48 moved it to the caps line, between the range and
    /// [`CARD_EARLIER`]; the caps row is the day's own line now, whose three
    /// labels are set at three positions rather than joined into a run, and
    /// the word that needed a dot in front of it is the marker's own.
    ///
    /// [`CARD_DOT`] is still declared here, still spelled with a space either
    /// side of U+00B7, and still the one spelling of the mark on this device:
    /// `crate::stats::joined` takes it for the Reading stats card's caps line.
    /// The spacing is held to the character because the bench read the mark
    /// with the air all on one side off the glass in round 47, when it was a
    /// Text of its own in the .slint and a Text's width did not count the
    /// space it ended with.
    #[test]
    fn the_middle_dot_is_declared_here_and_this_card_no_longer_draws_one() {
        assert_eq!(CARD_DOT, " \u{b7} ", "a space either side of U+00B7");
        let f = parse(FORECAST).expect("the fixture is a forecast");
        for age in [Age::Seconds(11 * 60), Age::Seconds(CARD_STALE_AFTER + 60), Age::Unknown] {
            let k = card(
                &State::Reading { place: waddesdon(), forecast: f.clone(), age },
                Units::Metric,
                1_788_300_000,
                None,
            );
            for part in [&k.low, &k.high, &k.mark, &k.sub, &k.temperature, &k.condition] {
                assert!(!part.contains('\u{b7}'), "{part:?} carries a separator");
            }
        }
        // AND NOTHING IN THE SCENE DRAWS A DOT OF ITS OWN any more, which is
        // what makes the line above the whole claim rather than half of it.
        const SCENE: &str = include_str!("../ui/screens.slint");
        const THEME: &str = include_str!("../ui/theme.slint");
        assert!(!SCENE.contains("text: Theme.home-card-dot;"), "the scene draws its own dot");
        assert!(
            !THEME.contains("out property <string> home-card-dot"),
            "ui/theme.slint still declares a second copy of the separator"
        );
    }
}

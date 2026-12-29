//! Natural light: the warm channel follows the day (round 53, item 1).
//!
//! Warmth rises from the owner's morning value at wake time to full at
//! bedtime, then stays full through the night. The local clock drives the
//! curve, independently of weather location or sunset.
//!
//! EVERYTHING HERE IS ARITHMETIC ON MINUTES, and both programs run it. The
//! launcher moves the channel once a minute while it is in front, and the
//! reader does the same while a book is open, each reading the same four
//! keys out of home.conf. Nothing is published between them: a value on the
//! card that both can read is one fewer file for the two to disagree about.
//! Every function is pure and tested on the edges.

/// The four keys in home.conf. `natural-light` is on or off; the two times
/// are HH:MM on the 24 hour clock; the daytime warmth is 0 to 1, the warm
/// channel's share, which is what the slider says.
pub const KEY_ON: &str = "natural-light";
pub const KEY_BEDTIME: &str = "natural-bedtime";
pub const KEY_WAKE: &str = "natural-wake";
pub const KEY_DAY: &str = "natural-day-warmth";

/// Sunrise and sunset for a device that has no location, in minutes from
/// midnight. Six and six: the brief's own fixed sunset, and its mirror.
pub const DEFAULT_SUNRISE: u16 = 6 * 60;
pub const DEFAULT_SUNSET: u16 = 18 * 60;

/// How far one press of a Bedtime or Wake stepper moves the time.
pub const STEP_MINUTES: i32 = 30;

const DAY: i32 = 24 * 60;

/// The schedule as the owner set it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Schedule {
    pub on: bool,
    /// Minutes from midnight, local time.
    pub bedtime: u16,
    pub wake: u16,
    /// The morning baseline, set with the slider while Auto runs.
    pub day: f32,
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule { on: false, bedtime: 22 * 60, wake: 7 * 60, day: 0.0 }
    }
}

impl Schedule {
    /// Take one `KEY=value` line if it is one of the four. Says whether it
    /// was, so a caller walking a file can fall through for the rest.
    pub fn apply_key(&mut self, key: &str, value: &str) -> bool {
        let value = value.trim();
        match key.trim() {
            KEY_ON => self.on = value == "on",
            KEY_BEDTIME => {
                if let Some(m) = parse_hm(value) {
                    self.bedtime = m;
                }
            }
            KEY_WAKE => {
                if let Some(m) = parse_hm(value) {
                    self.wake = m;
                }
            }
            KEY_DAY => {
                if let Ok(v) = value.parse::<f32>() {
                    if v.is_finite() {
                        self.day = v.clamp(0.0, 1.0);
                    }
                }
            }
            _ => return false,
        }
        true
    }

    /// The schedule out of a whole home.conf, for a program that reads the
    /// file without the launcher's own parser (the reader).
    pub fn parse(text: &str) -> Schedule {
        let mut s = Schedule::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                s.apply_key(k, v);
            }
        }
        s
    }

    /// The four lines, with their own comment, for home.conf.
    pub fn render(&self) -> String {
        format!(
            "#\n\
             # natural-light warms gradually from wake time to full at bedtime,\n\
             # staying full overnight: on or off. natural-bedtime and natural-wake are\n\
             # HH:MM on the 24 hour clock; natural-day-warmth is the warmth the day\n\
             # starts at, 0 to 1, which the warmth slider sets while this is on.\n\
             {KEY_ON}={}\n\
             {KEY_BEDTIME}={}\n\
             {KEY_WAKE}={}\n\
             {KEY_DAY}={:.2}\n",
            if self.on { "on" } else { "off" },
            hm(self.bedtime),
            hm(self.wake),
            self.day
        )
    }

    pub fn step_bedtime(&mut self, by: i32) {
        self.bedtime = step_time(self.bedtime, by);
    }

    pub fn step_wake(&mut self, by: i32) {
        self.wake = step_time(self.wake, by);
    }
}

fn step_time(minutes: u16, by: i32) -> u16 {
    (i32::from(minutes) + by.clamp(-1, 1) * STEP_MINUTES).rem_euclid(DAY) as u16
}

/// `22:00` for a count of minutes from midnight.
pub fn hm(minutes: u16) -> String {
    let m = i32::from(minutes).rem_euclid(DAY);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// The same time the way the clock preference says to write it: `22:00`, or
/// `10:00 PM` on a twelve hour device.
pub fn hm_clock(minutes: u16, twenty_four: bool) -> String {
    if twenty_four {
        return hm(minutes);
    }
    let m = i32::from(minutes).rem_euclid(DAY);
    let (h, mm) = (m / 60, m % 60);
    let h12 = match h % 12 {
        0 => 12,
        x => x,
    };
    format!("{h12}:{mm:02} {}", if h < 12 { "AM" } else { "PM" })
}

/// `HH:MM` to minutes from midnight, or nothing for anything else.
pub fn parse_hm(text: &str) -> Option<u16> {
    let (h, m) = text.trim().split_once(':')?;
    let h: u16 = h.trim().parse().ok()?;
    let m: u16 = m.trim().parse().ok()?;
    if h > 23 || m > 59 {
        return None;
    }
    Some(h * 60 + m)
}

/// The weather location out of a whole home.conf, as (lat, lon), for the
/// program that reads the file without the launcher's own parser.
pub fn place(text: &str) -> Option<(f64, f64)> {
    let mut lat = None;
    let mut lon = None;
    for line in text.lines() {
        let line = line.trim();
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim() {
            "weather-lat" => lat = v.trim().parse::<f64>().ok(),
            "weather-lon" => lon = v.trim().parse::<f64>().ok(),
            _ => {}
        }
    }
    match (lat, lon) {
        (Some(lat), Some(lon)) if lat.abs() <= 90.0 && lon.abs() <= 180.0 => Some((lat, lon)),
        _ => None,
    }
}

/// Days since 1970-01-01 to a civil date, Howard Hinnant's algorithm.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 1 for the first of January.
pub fn day_of_year(year: i64, month: u32, day: u32) -> u32 {
    const BEFORE: [u32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let m = month.clamp(1, 12) as usize;
    BEFORE[m - 1] + day + u32::from(leap && m > 2)
}

/// Sunrise and sunset, local minutes from midnight, for a place and a date,
/// or nothing where the sun does not rise or set that day.
///
/// The NOAA solar calculator's own approximation (the equation of time and
/// the declination as Fourier series in the day angle, the hour angle at a
/// zenith of 90.833 degrees for refraction and the sun's own radius), which
/// is good to a couple of minutes: a light that starts warming two minutes
/// early is not a fault anybody can see. `lon` is east positive.
pub fn sun(lat: f64, lon: f64, year: i64, month: u32, day: u32, offset_secs: i64) -> Option<(u16, u16)> {
    let n = f64::from(day_of_year(year, month, day));
    let gamma = 2.0 * std::f64::consts::PI / 365.0 * (n - 1.0);
    let eqtime = 229.18
        * (0.000075 + 0.001868 * gamma.cos() - 0.032077 * gamma.sin()
            - 0.014615 * (2.0 * gamma).cos()
            - 0.040849 * (2.0 * gamma).sin());
    let decl = 0.006918 - 0.399912 * gamma.cos() + 0.070257 * gamma.sin()
        - 0.006758 * (2.0 * gamma).cos()
        + 0.000907 * (2.0 * gamma).sin()
        - 0.002697 * (3.0 * gamma).cos()
        + 0.00148 * (3.0 * gamma).sin();
    let phi = lat.to_radians();
    let cos_ha = 90.833f64.to_radians().cos() / (phi.cos() * decl.cos()) - phi.tan() * decl.tan();
    if !cos_ha.is_finite() || cos_ha.abs() > 1.0 {
        return None;
    }
    let ha = cos_ha.acos().to_degrees();
    let rise_utc = 720.0 - 4.0 * (lon + ha) - eqtime;
    let set_utc = 720.0 - 4.0 * (lon - ha) - eqtime;
    let local = |utc: f64| -> u16 {
        let m = (utc + offset_secs as f64 / 60.0).round() as i32;
        m.rem_euclid(DAY) as u16
    };
    Some((local(rise_utc), local(set_utc)))
}

/// Minutes forward round the clock from `from` to `to`.
fn forward(from: u16, to: u16) -> i32 {
    (i32::from(to) - i32::from(from)).rem_euclid(DAY)
}

/// Linear waking-day ramp, including schedules that cross midnight.
/// Solar arguments remain for callers using the earlier public contract.
pub fn warmth_at(s: &Schedule, local_minutes: u16, _sunrise: u16, _sunset: u16) -> f32 {
    if !s.on {
        return s.day;
    }
    let waking = forward(s.wake, s.bedtime);
    let elapsed = forward(s.wake, local_minutes);
    // Equal times specify no waking interval: full warmth, never division by zero.
    if waking == 0 || elapsed >= waking {
        return 1.0;
    }
    s.day + (1.0 - s.day) * elapsed as f32 / waking as f32
}

/// The warmth now from UTC and the selected local timezone. The place
/// parameter is retained for callers of the earlier solar-based API.
pub fn warmth_now(s: &Schedule, _place: Option<(f64, f64)>, now_utc: i64, offset_secs: i64) -> f32 {
    let local = now_utc + offset_secs;
    let minutes = (local.rem_euclid(86_400) / 60) as u16;
    warmth_at(s, minutes, DEFAULT_SUNRISE, DEFAULT_SUNSET)
}

/// The warmth as a whole percent, which is the step the channel moves by:
/// a minute that lands on the same percent writes nothing.
pub fn step(warmth: f32) -> u8 {
    (warmth.clamp(0.0, 1.0) * 100.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_from_zero_warms_throughout_the_waking_day() {
        let schedule = Schedule { on: true, day: 0.0, ..Schedule::default() };
        let (rise, set) = sun(51.8468, -0.9211, 2026, 9, 20, 3600).unwrap();
        assert!(warmth_at(&schedule, set - 1, rise, set) > 0.0);
        assert!(warmth_at(&schedule, set + 30, rise, set) > 0.0);
        assert_eq!(warmth_at(&schedule, schedule.bedtime, rise, set), 1.0);
    }

    fn london() -> (f64, f64) {
        (51.5074, -0.1278)
    }

    #[test]
    fn the_sun_over_london_on_the_two_solstices() {
        // NOAA, London, BST: 21 June 2026 rises 04:43 and sets 21:21.
        let (rise, set) = sun(london().0, london().1, 2026, 6, 21, 3600).unwrap();
        assert!((i32::from(rise) - (4 * 60 + 43)).abs() <= 6, "rise {}", hm(rise));
        assert!((i32::from(set) - (21 * 60 + 21)).abs() <= 6, "set {}", hm(set));
        // GMT: 21 December 2026 rises 08:04 and sets 15:53.
        let (rise, set) = sun(london().0, london().1, 2026, 12, 21, 0).unwrap();
        assert!((i32::from(rise) - (8 * 60 + 4)).abs() <= 6, "rise {}", hm(rise));
        assert!((i32::from(set) - (15 * 60 + 53)).abs() <= 6, "set {}", hm(set));
        // Longyearbyen in June: the sun does not set, and that is None
        // rather than a time.
        assert_eq!(sun(78.22, 15.63, 2026, 6, 21, 7200), None);
    }

    #[test]
    fn the_calendar_arithmetic() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_625), (2026, 6, 21));
        assert_eq!(civil_from_days(20_808), (2026, 12, 21));
        assert_eq!(day_of_year(2026, 1, 1), 1);
        assert_eq!(day_of_year(2026, 12, 31), 365);
        assert_eq!(day_of_year(2024, 12, 31), 366);
        assert_eq!(day_of_year(2024, 3, 1), 61);
    }

    #[test]
    fn the_curve_at_its_edges() {
        let s = Schedule { on: true, bedtime: 22 * 60, wake: 7 * 60, day: 0.2 };
        let (rise, set) = (6 * 60, 18 * 60);
        let at = |h: u16, m: u16| warmth_at(&s, h * 60 + m, rise, set);
        assert!((at(14, 30) - 0.6).abs() < 1e-5);
        assert!(at(18, 0) > at(12, 0));
        assert!(at(20, 0) > at(18, 0));
        // Bedtime is full, and so is the whole night.
        assert_eq!(at(22, 0), 1.0);
        assert_eq!(at(3, 0), 1.0);
        assert_eq!(at(6, 59), 1.0);
        // Wake resets to the morning baseline.
        assert_eq!(at(7, 0), 0.2);
        // Off: the day's value whatever the hour.
        let off = Schedule { on: false, ..s };
        assert_eq!(warmth_at(&off, 23 * 60, rise, set), 0.2);
    }

    #[test]
    fn the_ramp_is_monotonic_and_independent_of_solar_times() {
        let s = Schedule { on: true, bedtime: 22 * 60, wake: 7 * 60, day: 0.0 };
        let (rise, set) = (8 * 60 + 4, 15 * 60 + 53);
        let at = |h: u16, m: u16| warmth_at(&s, h * 60 + m, rise, set);
        assert_eq!(at(7, 0), 0.0);
        assert!((at(19, 0) - 0.8).abs() < 1e-5);
        for minute in s.wake..s.bedtime {
            let value = warmth_at(&s, minute, rise, set);
            assert!(warmth_at(&s, minute + 1, rise, set) >= value);
            assert_eq!(value, warmth_at(&s, minute, 0, 0));
        }
    }

    #[test]
    fn a_bedtime_before_sunset_still_reaches_full_warmth() {
        let s = Schedule { on: true, bedtime: 21 * 60, wake: 7 * 60, day: 0.1 };
        let (rise, set) = (4 * 60 + 43, 21 * 60 + 21);
        assert!(warmth_at(&s, 20 * 60 + 59, rise, set) > 0.99);
        assert_eq!(warmth_at(&s, 21 * 60, rise, set), 1.0);
    }

    #[test]
    fn local_time_not_location_drives_the_schedule() {
        let s = Schedule { on: true, bedtime: 22 * 60, wake: 7 * 60, day: 0.0 };
        // 7 September 2026, 20:00 UTC, 13 hours into a 15-hour waking day.
        let now = 1_788_811_200;
        assert!((warmth_now(&s, None, now, 0) - 13.0/15.0).abs() < 1e-5);
        // The same moment in London is 21:00 local, further up the slope.
        let w = warmth_now(&s, Some(london()), now, 3600);
        assert!((w - 14.0/15.0).abs() < 1e-5);
        assert_eq!(w, warmth_now(&s, None, now, 3600));
    }

    #[test]
    fn midnight_and_equal_times_are_defined() {
        let s = Schedule { on: true, wake: 20 * 60, bedtime: 4 * 60, day: 0.0 };
        assert_eq!(warmth_at(&s, 0, 0, 0), 0.5);
        assert_eq!(warmth_at(&s, 4 * 60, 0, 0), 1.0);
        let equal = Schedule { bedtime: s.wake, ..s };
        assert_eq!(warmth_at(&equal, s.wake, 0, 0), 1.0);
    }

    #[test]
    fn keys_round_trip_and_bad_values_are_left_alone() {
        let mut s = Schedule { on: true, bedtime: 23 * 60 + 30, wake: 6 * 60, day: 0.35 };
        let text = s.render();
        assert_eq!(Schedule::parse(&text), s);
        assert!(text.contains("natural-bedtime=23:30"));
        assert!(!s.apply_key("weather-lat", "51.5"), "not one of ours");
        assert!(s.apply_key(KEY_BEDTIME, "25:00"));
        assert_eq!(s.bedtime, 23 * 60 + 30, "a bad time changes nothing");
        assert!(s.apply_key(KEY_DAY, "nan"));
        assert_eq!(s.day, 0.35);
        s.step_bedtime(1);
        assert_eq!(hm(s.bedtime), "00:00", "the stepper wraps");
        s.step_wake(-1);
        assert_eq!(hm(s.wake), "05:30");
        assert_eq!(hm_clock(22 * 60, false), "10:00 PM");
        assert_eq!(hm_clock(0, false), "12:00 AM");
        assert_eq!(hm_clock(7 * 60 + 5, true), "07:05");
        assert_eq!(parse_hm("7:05"), Some(425));
        assert_eq!(place("weather-lat=51.5\nweather-lon=-0.1\n"), Some((51.5, -0.1)));
        assert_eq!(place("weather-lat=51.5\n"), None);
        assert_eq!(step(0.504), 50);
    }
}

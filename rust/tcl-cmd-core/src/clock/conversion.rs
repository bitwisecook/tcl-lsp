// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The `%` conversions of `clock format`, and the calendars they count in.
//!
//! 8.4 hands the format to the C library's `strftime`; 8.5 and 8.6 build a
//! procedure from it in `clock.tcl`; 9.x tokenises it in `tclClockFmt.c`.

use tcl_dialect::TclVersion;

use super::zone::{Reading, format_offset};
use super::{
    HEBREW_MONTHS, HEBREW_SHORT_MONTHS, HEBREW_SHORT_WEEKDAYS, HEBREW_WEEKDAYS, MONTHS, WEEKDAYS,
    civil_from_days, days_from_civil, hour12, is_leap,
};
use crate::error::CmdError;

pub(super) const DAY: i64 = 86_400;
/// The Julian Day Number of 1970-01-01.
pub(super) const EPOCH_JDN: i64 = 2_440_588;
/// The year stardates count from.
pub(super) const RODDENBERRY: i64 = 1946;

/// The locale of a call, as far as the message catalogues are built in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Locale {
    Root,
    English,
    Hebrew,
}

impl Locale {
    pub fn named(name: Option<&str>) -> Self {
        let language = name.and_then(|name| name.split('_').next()).unwrap_or("");
        if language.eq_ignore_ascii_case("he") {
            Self::Hebrew
        } else if language.eq_ignore_ascii_case("en") {
            Self::English
        } else {
            Self::Root
        }
    }

    pub fn weekdays(self) -> [(&'static str, &'static str); 7] {
        std::array::from_fn(|i| match self {
            Self::Hebrew => (HEBREW_WEEKDAYS[i], HEBREW_SHORT_WEEKDAYS[i]),
            _ => (WEEKDAYS[i], &WEEKDAYS[i][..3]),
        })
    }

    pub fn months(self) -> [(&'static str, &'static str); 12] {
        std::array::from_fn(|i| match self {
            Self::Hebrew => (HEBREW_MONTHS[i], HEBREW_SHORT_MONTHS[i]),
            _ => (MONTHS[i], &MONTHS[i][..3]),
        })
    }

    /// The words before and in the common era.
    pub fn eras(self) -> [&'static str; 2] {
        match self {
            Self::Hebrew => ["לפסה\"נ", "לסה\"נ"],
            _ => ["B.C.E.", "C.E."],
        }
    }
}

/// Which calendar dates are read in: the Julian Day on which the Gregorian one
/// starts. C's `strftime` never leaves it, 9.x always changes in 1752.
pub(super) fn changeover(locale: Locale, release: TclVersion) -> i64 {
    match (release, locale) {
        (TclVersion::V8_4, _) => i64::MIN,
        (TclVersion::V8_5 | TclVersion::V8_6, Locale::Root | Locale::Hebrew) => 2_299_161,
        _ => 2_361_222,
    }
}

/// The Julian Day of a date whose year counts through zero. The month may lie
/// outside the year.
pub(super) fn julian_day(year: i64, month: i64, day: i64, changeover: i64) -> i64 {
    let year = year + (month - 1).div_euclid(12);
    let month = (month - 1).rem_euclid(12) + 1;
    let gregorian = days_from_civil(year, month as u32, 1) + day - 1 + EPOCH_JDN;
    if gregorian >= changeover {
        return gregorian;
    }
    let shift = i64::from(month <= 2);
    let year = year + 4800 - shift;
    let month = month + 12 * shift - 3;
    day + (153 * month + 2).div_euclid(5) + 365 * year + year.div_euclid(4) - 32_083
}

pub(super) fn julian_day_of_year(year: i64, day: i64, changeover: i64) -> i64 {
    let gregorian = days_from_civil(year, 1, 1) + day - 1 + EPOCH_JDN;
    if gregorian >= changeover {
        return gregorian;
    }
    let year = year - 1;
    1_721_423 + day + 365 * year + year.div_euclid(4)
}

/// The Julian Day of a day (Monday 1) in an ISO 8601 week.
pub(super) fn julian_day_of_week(year: i64, week: i64, weekday: i64, changeover: i64) -> i64 {
    let fourth = julian_day(year, 1, 4, changeover);
    fourth - fourth.rem_euclid(7) + 7 * (week - 1) + weekday - 1
}

/// The fields of one local instant.
#[derive(Debug, Clone, Copy)]
pub(super) struct Instant {
    pub julian_day: i64,
    pub second_of_day: i64,
    pub bce: bool,
    /// The year of the era.
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub year_day: i64,
    pub leap: bool,
    pub iso_year: i64,
    pub iso_week: i64,
    /// Monday 1 to Sunday 7.
    pub weekday: i64,
}

impl Instant {
    pub fn at(local: i64, changeover: i64) -> Self {
        let julian_day = local.div_euclid(DAY) + EPOCH_JDN;
        let (year, month, day, year_day, leap) = calendar(julian_day, changeover);
        let mut iso_year = calendar(julian_day - 3, changeover).0 + 1;
        let mut start = julian_day_of_week(iso_year, 1, 1, changeover);
        if julian_day < start {
            iso_year -= 1;
            start = julian_day_of_week(iso_year, 1, 1, changeover);
        }
        // `strftime` counts years through zero.
        let bce = year <= 0 && changeover != i64::MIN;
        Self {
            julian_day,
            second_of_day: local.rem_euclid(DAY),
            bce,
            year: if bce { 1 - year } else { year },
            month,
            day,
            year_day,
            leap,
            iso_year: if bce { 1 - iso_year } else { iso_year },
            iso_week: (julian_day - start) / 7 + 1,
            weekday: julian_day.rem_euclid(7) + 1,
        }
    }

    fn hour(&self) -> i64 {
        self.second_of_day / 3600
    }

    /// The week of the year, where weeks start on Sunday (0) or Monday (1).
    fn week(&self, first: i64) -> i64 {
        (self.year_day + 6 - (self.weekday - first).rem_euclid(7)) / 7
    }
}

/// Year through zero, month, day, day of the year and whether it is a leap year.
pub(super) fn calendar(julian_day: i64, changeover: i64) -> (i64, i64, i64, i64, bool) {
    if julian_day >= changeover {
        let days = julian_day - EPOCH_JDN;
        let (year, month, day) = civil_from_days(days);
        let year_day = days - days_from_civil(year, 1, 1) + 1;
        return (year, month.into(), day.into(), year_day, is_leap(year));
    }
    let c = julian_day + 32_082;
    let d = (4 * c + 3).div_euclid(1461);
    let e = c - (1461 * d).div_euclid(4);
    let m = (5 * e + 2) / 153;
    let day = e - (153 * m + 2) / 5 + 1;
    let month = m + 3 - 12 * (m / 10);
    let year = d - 4800 + m / 10;
    let year_day = julian_day - julian_day_of_year(year, 1, i64::MAX) + 1;
    (year, month, day, year_day, year.rem_euclid(4) == 0)
}

/// Whether a conversion exists in `clock format` under `release`.
pub(super) fn is_rendered(modifier: Option<char>, letter: char, release: TclVersion) -> bool {
    let (plain, era, other) = match release {
        TclVersion::V8_4 => (
            "abcdeghjklmnprstuwxyzABCDFGHIMPRSTUVWXYZ%",
            "cnprstuxyzCPRTXYZ%",
            "bdeghjklmnprstuwyzBCGHIMPRSTUVWZ%",
        ),
        TclVersion::V8_5 | TclVersion::V8_6 => (
            "abcdeghjklmnprstuwxyzABCDGHIJMNPQRSTUVWXYZ%+",
            "cxyCEXY",
            "deklmuwyHIMS",
        ),
        _ => (
            "abcdeghjklmnprstuwxyzABCDGHIJMNPQRSTUVWXYZ%+",
            "cjsxyCEJXY",
            "deklmuwyHIMS",
        ),
    };
    match modifier {
        None => plain,
        Some('E') => era,
        Some(_) => other,
    }
    .contains(letter)
}

/// Whether some release knows the conversion.
pub(super) fn is_known(modifier: Option<char>, letter: char) -> bool {
    [TclVersion::V8_4, TclVersion::V8_6, TclVersion::V9_0]
        .into_iter()
        .any(|release| is_rendered(modifier, letter, release))
}

/// The conversions a locale-dependent group stands for.
pub(super) fn group(
    modifier: Option<char>,
    letter: char,
    locale: Locale,
    release: TclVersion,
) -> Option<&'static str> {
    let old = release == TclVersion::V8_4;
    let hebrew = locale == Locale::Hebrew;
    Some(match (modifier, letter) {
        (None, 'c') if hebrew => "%d/%m/%Y %H:%M:%S %z",
        (None, 'x') if hebrew => "%d/%m/%Y",
        (None | Some('E'), 'c') => "%a %b %e %H:%M:%S %Y",
        (None | Some('E'), 'x') | (_, 'D') if old => "%m/%d/%y",
        (None | Some('E'), 'x') | (None, 'D') => "%m/%d/%Y",
        (_, 'F') if old => "%Y-%m-%d",
        (None | Some('E'), 'X') | (_, 'T') => "%H:%M:%S",
        (_, 'R') => "%H:%M",
        (_, 'r') if old => "%I:%M:%S %p",
        (_, 'r') => "%I:%M:%S %P",
        (None, '+') => "%a %b %e %H:%M:%S %Z %Y",
        _ => return None,
    })
}

/// What a call renders besides the date itself.
pub(super) struct Rendering<'a> {
    pub zone: &'a Reading,
    /// The clock value.
    pub seconds: i64,
    pub locale: Locale,
    pub release: TclVersion,
}

/// Render `instant` through a format. An unknown conversion stands as written.
pub(super) fn render(
    instant: &Instant,
    format: &str,
    rendering: &Rendering<'_>,
) -> Result<String, CmdError> {
    let mut out = String::with_capacity(format.len() + 16);
    render_into(&mut out, instant, format, rendering)?;
    Ok(out)
}

fn render_into(
    out: &mut String,
    instant: &Instant,
    format: &str,
    rendering: &Rendering<'_>,
) -> Result<(), CmdError> {
    let release = rendering.release;
    let script = matches!(release, TclVersion::V8_5 | TclVersion::V8_6);
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let Some(mut letter) = chars.next() else {
            out.push('%');
            break;
        };
        let mut modifier = None;
        if matches!(letter, 'E' | 'O') {
            modifier = Some(letter);
            letter = match chars.next() {
                Some(letter) => letter,
                // The procedure 8.5 and 8.6 build drops an unfinished group.
                None if script => break,
                None => {
                    out.push('%');
                    out.push(letter);
                    break;
                }
            };
        }
        if !is_rendered(modifier, letter, release) {
            // `clock.tcl` leaves this sign bare in the format it builds.
            if script && letter == '%' {
                return Err(CmdError::with_error_code(
                    "not enough arguments for all format specifiers",
                    if release == TclVersion::V8_5 {
                        "NONE"
                    } else {
                        "TCL FORMAT FIELDVARMISMATCH"
                    },
                ));
            }
            out.push('%');
            out.extend(modifier);
            out.push(letter);
        } else if let Some(expanded) = group(modifier, letter, rendering.locale, release) {
            render_into(out, instant, expanded, rendering)?;
        } else {
            out.push_str(&field(instant, modifier, letter, rendering));
        }
    }
    Ok(())
}

fn field(t: &Instant, modifier: Option<char>, letter: char, rendering: &Rendering<'_>) -> String {
    let release = rendering.release;
    let old = release == TclVersion::V8_4;
    // Every numeral of the locale has two digits.
    let numerals = modifier == Some('O') && !old;
    let (weekday, short_weekday) = rendering.locale.weekdays()[(t.weekday % 7) as usize];
    let (month, short_month) = rendering.locale.months()[(t.month - 1) as usize];
    let afternoon = t.hour() >= 12;
    let two = |value: i64| format!("{value:02}");
    let year_of = |year: i64| match release {
        TclVersion::V8_4 => year.to_string(),
        _ => format!("{year:04}"),
    };
    match (modifier, letter) {
        (Some('E'), 'E') => rendering.locale.eras()[usize::from(!t.bce)].to_owned(),
        (Some('E'), 'j') => julian_date(t, DAY / 2),
        (Some('E'), 'J') => julian_date(t, 0),
        (Some('E'), 's') if !old => {
            ((t.julian_day - EPOCH_JDN) * DAY + t.second_of_day).to_string()
        }
        (Some('E'), 'Y') if !old => format!("{:02}{:02}", t.year / 100, t.year % 100),
        (_, 'a') => short_weekday.to_owned(),
        (_, 'A') => weekday.to_owned(),
        (_, 'b' | 'h') => short_month.to_owned(),
        (_, 'B') => month.to_owned(),
        (_, 'C') => two(t.year.div_euclid(100)),
        (_, 'd') => two(t.day),
        (_, 'e') if numerals => two(t.day),
        (_, 'e') => format!("{:2}", t.day),
        (_, 'g') => two(t.iso_year.rem_euclid(100)),
        (_, 'G') if release >= TclVersion::V9_0 => format!("{:04}", t.iso_year),
        (_, 'G') if !old => two(t.iso_year),
        (_, 'G') => t.iso_year.to_string(),
        (_, 'H') => two(t.hour()),
        (_, 'k') if numerals => two(t.hour()),
        (_, 'k') => format!("{:2}", t.hour()),
        (_, 'I') => two(hour12(t.hour())),
        (_, 'l') if numerals => two(hour12(t.hour())),
        (_, 'l') => format!("{:2}", hour12(t.hour())),
        (_, 'j') => format!("{:03}", t.year_day),
        (_, 'J') => format!("{:07}", t.julian_day),
        (_, 'm') => two(t.month),
        (_, 'N') => format!("{:2}", t.month),
        (_, 'M') => two(t.second_of_day / 60 % 60),
        (_, 'n') => "\n".to_owned(),
        (_, 'p') => if afternoon { "PM" } else { "AM" }.to_owned(),
        (_, 'P') => if afternoon { "pm" } else { "am" }.to_owned(),
        (_, 'Q') => format!(
            "Stardate {:02}{:03}.{}",
            t.year - RODDENBERRY,
            1000 * (t.year_day - 1) / if t.leap { 366 } else { 365 },
            t.second_of_day / (DAY / 10)
        ),
        (_, 's') => rendering.seconds.to_string(),
        (_, 'S') => two(t.second_of_day % 60),
        (_, 't') => "\t".to_owned(),
        (_, 'u') if numerals => two(t.weekday),
        (_, 'u') => t.weekday.to_string(),
        (_, 'w') if numerals => two(t.weekday % 7),
        (_, 'w') => (t.weekday % 7).to_string(),
        (_, 'U') => two(t.week(0)),
        (_, 'W') => two(t.week(1)),
        (_, 'V') => two(t.iso_week),
        (_, 'y') => two(t.year.rem_euclid(100)),
        (_, 'Y') => year_of(t.year),
        (_, 'z') => format_offset(rendering.zone.offset),
        (_, 'Z') => rendering.zone.abbreviation.clone(),
        _ => "%".to_owned(),
    }
}

/// The Julian Day with its fraction, in days that start `noon` seconds late.
fn julian_date(t: &Instant, noon: i64) -> String {
    let mut day = t.julian_day;
    let mut fraction = t.second_of_day - noon;
    if fraction < 0 {
        day -= 1;
        fraction += DAY;
    }
    let mut sign = "";
    if fraction != 0 && day < 0 {
        day += 1;
        sign = if day == 0 { "-" } else { "" };
        fraction = DAY - fraction;
    }
    let digits = format!("{:08}", (fraction * 100_000_000 + DAY / 2) / DAY);
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    format!("{sign}{day}.{digits}")
}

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

//! `clock format` as Tcl 9.0's C engine renders it in the root locale:
//! `ClockGetDateFields` (`tclClock.c`), then `LocalizeFormat` (`clock.tcl`)
//! and `TclClockFormat` with its token maps (`tclClockFmt.c`).

use super::date_fields::c86_date_from_jday;
use super::zone::{Zone, format_offset};
use super::{MONTHS, WEEKDAYS, overflow};
use crate::error::CmdError;

const SECONDS_PER_DAY: i64 = 86_400;
const JULIAN_DAY_POSIX_EPOCH: i64 = 2_440_588;
/// `tclDate.h`'s `GREGORIAN_CHANGE_DATE` (14 September 1752), which 9.0's C
/// engine uses whatever the locale (`clock.tcl`'s root locale says 2299161).
const GREGORIAN_CHANGE_DATE: i32 = 2_361_222;
const RODDENBERRY: i64 = 1946;

/// The root locale's format groups, in `LocalizeFormat`'s `string map` order.
const LOCALIZED: [(&str, &str); 13] = [
    ("%%", "%%"),
    ("%D", "%m/%d/%Y"),
    ("%+", "%a %b %e %H:%M:%S %Z %Y"),
    ("%EY", "%EC%Ey"),
    ("%T", "%H:%M:%S"),
    ("%R", "%H:%M"),
    ("%r", "%I:%M:%S %P"),
    ("%X", "%H:%M:%S"),
    ("%EX", "%H:%M:%S"),
    ("%x", "%m/%d/%Y"),
    ("%Ex", "%m/%d/%Y"),
    ("%c", "%a %b %e %H:%M:%S %Y"),
    ("%Ec", "%a %b %e %H:%M:%S %Y"),
];

/// Render UTC second `seconds` in `zone` through `fmt`.
pub(super) fn format(zone: &Zone, seconds: i64, fmt: &str) -> Result<String, CmdError> {
    let fields = Fields::new(zone, seconds)?;
    let fmt = localize(fmt);
    let mut out = String::with_capacity(fmt.len() + 16);
    let mut rest = fmt.as_str();
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some((modifier, letter)) = conversion(rest.as_bytes()) {
            fields.render(modifier, letter, &mut out);
            rest = &rest[2 + usize::from(modifier.is_some())..];
        } else {
            out.push('%');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    Ok(out)
}

/// `string map` of [`LOCALIZED`] over `fmt`.
fn localize(fmt: &str) -> String {
    let mut out = String::with_capacity(fmt.len());
    let mut rest = fmt;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some((key, value)) = LOCALIZED.iter().find(|(key, _)| rest.starts_with(key)) {
            out.push_str(value);
            rest = &rest[key.len()..];
        } else {
            out.push('%');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

/// The conversion `%…` at the head of `bytes` names, with its alias resolved
/// (`FmtSTokenMap`, `FmtETokenMap`, `FmtOTokenMap`); `None` renders the `%`
/// literally. `%%` is the conversion `(None, b'%')`.
fn conversion(bytes: &[u8]) -> Option<(Option<u8>, u8)> {
    let (modifier, letter) = match *bytes.get(1)? {
        modifier @ (b'E' | b'O') => (Some(modifier), *bytes.get(2)?),
        letter => (None, letter),
    };
    let mapped = match (modifier, letter) {
        (None, b'h') => b'b',
        (None, b'P') => b'p',
        (None, b'W') => b'U',
        (None, b'Z') => b'z',
        (Some(b'E'), b'C') => b'y',
        (Some(b'O'), b'e') => b'd',
        (Some(b'O'), b'k') => b'H',
        (Some(b'O'), b'l') => b'I',
        (_, letter) => letter,
    };
    let table: &[u8] = match modifier {
        None => b"%demNbByYCHMSIklpaAuwUVzgGjJsntQ",
        Some(b'E') => b"EJjys",
        _ => b"dmyHIMSuw",
    };
    table.contains(&mapped).then_some((modifier, letter))
}

/// `TclDateFields` after `ClockGetDateFields`.
struct Fields {
    seconds: i64,
    local_seconds: i64,
    offset: i32,
    abbreviation: String,
    julian_day: i64,
    second_of_day: i64,
    bce: bool,
    gregorian: bool,
    year: i64,
    day_of_year: i64,
    month: i64,
    day_of_month: i64,
    iso_year: i64,
    iso_week: i64,
    /// Monday 1 to Sunday 7.
    day_of_week: i64,
}

impl Fields {
    fn new(zone: &Zone, seconds: i64) -> Result<Self, CmdError> {
        let reading = zone.at(seconds);
        let local_seconds = seconds
            .checked_add(i64::from(reading.offset))
            .ok_or_else(overflow)?;
        let julian_day = local_seconds.div_euclid(SECONDS_PER_DAY) + JULIAN_DAY_POSIX_EPOCH;
        let (date, years) = calendar(julian_day)?;
        Ok(Self {
            seconds,
            local_seconds,
            offset: reading.offset,
            abbreviation: reading.abbreviation,
            julian_day,
            second_of_day: local_seconds.rem_euclid(SECONDS_PER_DAY),
            bce: date.bce,
            gregorian: date.gregorian,
            year: i64::from(date.year) + years,
            day_of_year: i64::from(date.day),
            month: i64::from(date.month),
            day_of_month: i64::from(date.month_day),
            iso_year: i64::from(date.iso_year) + years,
            iso_week: i64::from(date.iso_week),
            day_of_week: i64::from(date.weekday),
        })
    }

    fn hour(&self) -> i64 {
        self.second_of_day / 3600 % 24
    }

    /// `ClockFmtToken_HourAMPM_Proc`.
    fn hour12(&self) -> i64 {
        (self.second_of_day + SECONDS_PER_DAY - 3600) / 3600 % 12 + 1
    }

    /// `TclIsGregorianLeapYear`.
    fn leap(&self) -> bool {
        let year = if self.bce { 1 - self.year } else { self.year };
        year % 4 == 0 && (!self.gregorian || year % 400 == 0 || year % 100 != 0)
    }

    fn render(&self, modifier: Option<u8>, letter: u8, out: &mut String) {
        let numeral = |out: &mut String, value: i64| itoaw(out, value, '0', 2);
        match (modifier, letter) {
            (None, b'%') => out.push('%'),
            (None, b'd') | (Some(b'O'), b'd' | b'e') => numeral(out, self.day_of_month),
            (None, b'e') => itoaw(out, self.day_of_month, ' ', 2),
            (None | Some(b'O'), b'm') => numeral(out, self.month),
            (None, b'N') => itoaw(out, self.month, ' ', 2),
            (None, b'b' | b'h') => out.push_str(&self.month_name()[..3]),
            (None, b'B') => out.push_str(self.month_name()),
            (_, b'y') => numeral(out, self.year % 100),
            (None, b'Y') => itoaw(out, self.year, '0', 4),
            (_, b'C') => numeral(out, self.year / 100),
            (None, b'H') | (Some(b'O'), b'H' | b'k') => numeral(out, self.hour()),
            (None, b'k') => itoaw(out, self.hour(), ' ', 2),
            (None, b'I') | (Some(b'O'), b'I' | b'l') => numeral(out, self.hour12()),
            (None, b'l') => itoaw(out, self.hour12(), ' ', 2),
            (_, b'M') => numeral(out, self.second_of_day / 60 % 60),
            (_, b'S') => numeral(out, self.second_of_day % 60),
            (None, b'p' | b'P') => {
                let am = self.second_of_day < SECONDS_PER_DAY / 2;
                out.push_str(match (am, letter == b'p') {
                    (true, true) => "AM",
                    (false, true) => "PM",
                    (true, false) => "am",
                    (false, false) => "pm",
                });
            }
            (None, b'a') => out.push_str(&self.weekday_name()[..3]),
            (None, b'A') => out.push_str(self.weekday_name()),
            (None, b'u') => itoaw(out, self.day_of_week, ' ', 1),
            (Some(b'O'), b'u') => numeral(out, self.day_of_week),
            (None, b'w') => itoaw(out, self.day_of_week % 7, ' ', 1),
            (Some(b'O'), b'w') => numeral(out, self.day_of_week % 7),
            (None, b'U' | b'W') => {
                let mut dow = self.day_of_week;
                if letter == b'U' {
                    dow = dow % 7 + 1;
                }
                itoaw(out, (self.day_of_year - dow + 7) / 7, '0', 2);
            }
            (None, b'V') => itoaw(out, self.iso_week, '0', 2),
            (None, b'z') => out.push_str(&format_offset(self.offset)),
            (None, b'Z') => out.push_str(&self.abbreviation),
            (None, b'g') => itoaw(out, self.iso_year % 100, '0', 2),
            (None, b'G') => itoaw(out, self.iso_year, '0', 4),
            (None, b'j') => itoaw(out, self.day_of_year, '0', 3),
            (None, b'J') => itoaw(out, self.julian_day, '0', 7),
            (None, b's') => itoaw(out, self.seconds, '0', 1),
            (None, b'n') => out.push('\n'),
            (None, b't') => out.push('\t'),
            (None, b'Q') => self.stardate(out),
            (_, b'E') => out.push_str(if self.bce { "B.C.E." } else { "C.E." }),
            (_, b'J') => self.julian(out, 0),
            (_, b'j') => self.julian(out, SECONDS_PER_DAY / 2),
            (_, b's') => itoaw(out, self.local_seconds, '0', 1),
            _ => unreachable!("conversion() admits only mapped tokens"),
        }
    }

    fn month_name(&self) -> &'static str {
        MONTHS[index((self.month - 1) % 12)]
    }

    fn weekday_name(&self) -> &'static str {
        WEEKDAYS[index(self.day_of_week % 7)]
    }

    /// `ClockFmtToken_StarDate_Proc`.
    fn stardate(&self, out: &mut String) {
        let day = self.day_of_year - 1;
        let fraction = 1000 * day / if self.leap() { 366 } else { 365 };
        out.push_str("Stardate ");
        itoaw(out, self.year - RODDENBERRY, '0', 2);
        itoaw(out, fraction, '0', 3);
        out.push('.');
        itoaw(out, self.second_of_day / (SECONDS_PER_DAY / 10), '0', 1);
    }

    /// `ClockFmtToken_JDN_Proc`: the calendar (`start` 0) or astronomical
    /// (`start` noon) Julian date.
    fn julian(&self, out: &mut String, start: i64) {
        let mut day = self.julian_day;
        let mut fraction = self.second_of_day - start;
        if fraction < 0 {
            day -= 1;
            fraction += SECONDS_PER_DAY;
        }
        if fraction != 0 && day < 0 {
            day += 1;
            if day == 0 {
                out.push('-');
            }
            fraction = SECONDS_PER_DAY - fraction;
        }
        itoaw(out, day, '0', 1);
        out.push('.');
        if fraction == 0 || fraction == SECONDS_PER_DAY / 2 {
            out.push(if fraction == 0 { '0' } else { '5' });
            return;
        }
        // C's `(int)(fraction * 1e8 / 86400 + 0.5)`, exact in integers.
        let digits = (fraction * 200_000_000 + SECONDS_PER_DAY) / (2 * SECONDS_PER_DAY);
        let digits = format!("{digits:08}");
        out.push_str(digits.trim_end_matches('0'));
    }
}

/// A table index from a field the calendar keeps in range.
fn index(field: i64) -> usize {
    usize::try_from(field).unwrap_or_default()
}

/// `GetGregorianEraYearDay`, `GetMonthDay` and `GetYearWeekDay` at Julian day
/// `jday`, and the years to add to the result's `year` and `iso_year`. The C86
/// calendar counts days in `i32`; 9.0 widens them, so a day far outside that
/// range moves by whole cycles that keep the weekday (400 Gregorian or 28
/// Julian years) into it, and the cycles' years are added back.
fn calendar(jday: i64) -> Result<(super::date_fields::C86Date, i64), CmdError> {
    const NEAR: i64 = 500_000_000;
    let (cycle_days, cycle_years, anchor) = if (-NEAR..=NEAR).contains(&jday) {
        (1, 0, jday)
    } else if jday >= i64::from(GREGORIAN_CHANGE_DATE) {
        (146_097, 400, 2_451_545)
    } else {
        // BCE years count backwards, so later cycles have smaller years.
        (10_227, -28, -1_000_000)
    };
    let cycles = (jday - anchor).div_euclid(cycle_days);
    let shifted = i32::try_from(jday - cycles * cycle_days).map_err(|_| overflow())?;
    let date = c86_date_from_jday(shifted, GREGORIAN_CHANGE_DATE)?;
    Ok((date, cycles * cycle_years))
}

/// `Clock_itoaw`/`Clock_witoaw`: `value` padded with `pad` to `width`
/// characters, the sign included. A magnitude of ten digits or more pads its
/// digits beyond the tenth to `width` and then adds ten (`%J` of a Julian day
/// past 10^10 is seventeen characters).
fn itoaw(out: &mut String, value: i64, pad: char, width: usize) {
    const TEN_DIGITS: u64 = 10_000_000_000;
    let negative = value < 0;
    let magnitude = value.unsigned_abs();
    let digits_of = |n: u64| n.to_string().len();
    let width = if negative { width.max(1) - 1 } else { width };
    let body = if magnitude >= TEN_DIGITS {
        width.max(digits_of(magnitude / TEN_DIGITS)) + 10
    } else {
        width.max(digits_of(magnitude))
    };
    let text = magnitude.to_string();
    let fill = body - text.len();
    if !negative {
        out.extend(std::iter::repeat_n(pad, fill));
    } else if pad == '0' {
        out.push('-');
        out.extend(std::iter::repeat_n('0', fill));
    } else {
        out.extend(std::iter::repeat_n(pad, fill));
        out.push('-');
    }
    out.push_str(&text);
}

#[cfg(test)]
#[path = "format9_tests.rs"]
mod tests;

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

//! POSIX time zones (`EST5EDT,M3.2.0,M11.1.0`) as Tcl's `clock.tcl` reads
//! them: names of any length, rules of its own where the string has none, and
//! daylight time from 1916 to 2099 only.

use std::rc::Rc;

use tcl_dialect::TclVersion;

use super::Row;
use crate::clock::days_from_civil;

const YEARS: std::ops::Range<i64> = 1916..2100;

/// When daylight time starts or ends in a year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Bound {
    day: Day,
    /// Seconds after midnight, local time.
    time: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Day {
    /// `Jn`, which doesn't count 29 February.
    Julian(i64),
    /// `n`, which Tcl counts from 1 like `Jn`.
    OfYear(i64),
    /// `Mm.w.d`; week 5 is the last one.
    OfMonth { month: i64, week: i64, weekday: i64 },
}

#[derive(Debug, PartialEq, Eq)]
struct Daylight {
    name: String,
    offset: Option<i64>,
    bounds: Option<(Bound, Bound)>,
}

/// Why a string is no POSIX zone.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// The string has another form, and may be a name.
    Syntax,
    /// 8.5 and 8.6 fail on `Jn`.
    JulianDay,
}

/// The rows of the zone that `spec` describes.
pub(super) fn rows(spec: &str, release: TclVersion) -> Result<Vec<Row>, Refusal> {
    let mut reader = Reader {
        rest: spec,
        signed_times: release >= TclVersion::V9_0,
    };
    let (name, sign, hours, offset, daylight) = reader.zone().ok_or(Refusal::Syntax)?;
    let standard: Rc<str> = name.into();
    let mut rows = vec![Row {
        from: i64::MIN,
        offset,
        name: Rc::clone(&standard),
    }];
    let Some(daylight) = daylight else {
        return Ok(rows);
    };
    let (start, end) = daylight
        .bounds
        .unwrap_or_else(|| default_bounds(sign, hours));
    let julian = |bound: Bound| matches!(bound.day, Day::Julian(_));
    if release < TclVersion::V9_0 && (julian(start) || julian(end)) {
        return Err(Refusal::JulianDay);
    }
    let summer: Rc<str> = daylight.name.into();
    let summer_offset = daylight.offset.unwrap_or(offset + 3600);
    for year in YEARS {
        let start = Row {
            from: start.in_year(year) - offset,
            offset: summer_offset,
            name: Rc::clone(&summer),
        };
        let end = Row {
            from: end.in_year(year) - summer_offset,
            offset,
            name: Rc::clone(&standard),
        };
        rows.extend(if start.from < end.from {
            [start, end]
        } else {
            [end, start]
        });
    }
    Ok(rows)
}

/// European rules from 0 to 12 hours east of Greenwich, else those of the US.
fn default_bounds(sign: i64, hours: i64) -> (Bound, Bound) {
    let sunday = |month, week, hour| Bound {
        day: Day::OfMonth {
            month,
            week,
            weekday: 0,
        },
        time: hour * 3600,
    };
    if (0..=12).contains(&(sign * hours)) {
        let hour = if hours > 2 { 2 } else { hours + 1 };
        (sunday(3, 5, hour), sunday(10, 5, hour + 1))
    } else {
        (sunday(3, 2, 2), sunday(11, 1, 2))
    }
}

impl Bound {
    /// The seconds since the epoch, were the local time UTC.
    fn in_year(self, year: i64) -> i64 {
        let day = match self.day {
            Day::Julian(day) => {
                let skips = crate::clock::is_leap(year) && day > 59;
                days_from_civil(year, 1, 1) + day - 1 + i64::from(skips)
            }
            Day::OfYear(day) => days_from_civil(year, 1, 1) + day - 1,
            Day::OfMonth {
                month,
                week,
                weekday,
            } => {
                // The day before the month, or the seventh after it.
                let (month, day, weeks) = if week >= 5 {
                    (month + 1, 6, -1)
                } else {
                    (month, -1, week)
                };
                let (year, month) = (
                    year + (month - 1).div_euclid(12),
                    (month - 1).rem_euclid(12),
                );
                let month = u32::try_from(month + 1).expect("a remainder of 12 is small");
                let near = days_from_civil(year, month, 1) + day;
                // The epoch was a Thursday.
                near - (near + 4 - weekday).rem_euclid(7) + 7 * weeks
            }
        };
        day * 86_400 + self.time
    }
}

struct Reader<'a> {
    rest: &'a str,
    /// Tcl 9 takes a sign and three digits in the hour of a rule.
    signed_times: bool,
}

/// The standard name, the sign and the hours of its offset, the whole offset,
/// and what is said about daylight time.
type Parts = (String, i64, i64, i64, Option<Daylight>);

impl Reader<'_> {
    /// The whole string, or `None` if it has another form.
    fn zone(&mut self) -> Option<Parts> {
        let name = self.name()?;
        let (sign, hours, offset) = self.offset()?;
        if self.rest.is_empty() {
            return Some((name, sign, hours, offset, None));
        }
        let mut daylight = Daylight {
            name: self.name()?,
            offset: None,
            bounds: None,
        };
        if !self.rest.is_empty() && !self.rest.starts_with(',') {
            daylight.offset = Some(self.offset()?.2);
        }
        if self.skip(',') {
            let start = self.bound()?;
            self.skip(',').then_some(())?;
            daylight.bounds = Some((start, self.bound()?));
        }
        self.rest
            .is_empty()
            .then_some((name, sign, hours, offset, Some(daylight)))
    }

    fn skip(&mut self, wanted: char) -> bool {
        match self.rest.strip_prefix(wanted) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn take_while(&mut self, matches: impl Fn(char) -> bool) -> &str {
        let end = self.rest.find(|c| !matches(c)).unwrap_or(self.rest.len());
        let (taken, rest) = self.rest.split_at(end);
        self.rest = rest;
        taken
    }

    fn name(&mut self) -> Option<String> {
        let quoted = self.skip('<');
        let name = self
            .take_while(|c| c.is_alphabetic() || (quoted && (c.is_numeric() || "+-".contains(c))))
            .to_owned();
        if name.is_empty() || (quoted && !self.skip('>')) {
            return None;
        }
        Some(name)
    }

    fn digits(&mut self, most: usize) -> Option<i64> {
        let digits = self.take_while(|c| c.is_ascii_digit());
        (digits.len() <= most).then(|| digits.parse().ok())?
    }

    /// `:mm:ss` after an hour, in seconds.
    fn minutes(&mut self) -> Option<i64> {
        let mut seconds = 0;
        if self.skip(':') {
            seconds = self.digits(2)? * 60;
            if self.skip(':') {
                seconds += self.digits(2)?;
            }
        }
        Some(seconds)
    }

    /// The sign, the hours and all of an offset, which POSIX counts westward.
    fn offset(&mut self) -> Option<(i64, i64, i64)> {
        let sign = if self.skip('-') {
            1
        } else {
            self.skip('+');
            -1
        };
        let hours = self.digits(2)?;
        Some((sign, hours, sign * (hours * 3600 + self.minutes()?)))
    }

    fn bound(&mut self) -> Option<Bound> {
        // No calendar needs more, and the sums stay in range.
        const DIGITS: usize = 9;
        let day = if self.skip('M') || self.skip('m') {
            let month = self.digits(DIGITS)?;
            self.skip('.').then_some(())?;
            let week = self.digits(DIGITS)?;
            self.skip('.').then_some(())?;
            Day::OfMonth {
                month,
                week,
                weekday: self.digits(DIGITS)?,
            }
        } else if self.skip('J') || self.skip('j') {
            Day::Julian(self.digits(DIGITS)?)
        } else {
            Day::OfYear(self.digits(DIGITS)?)
        };
        let mut time = 2 * 3600;
        if self.skip('/') {
            let minus = self.signed_times && self.skip('-');
            if self.signed_times && !minus {
                self.skip('+');
            }
            let hours = self.digits(if self.signed_times { 3 } else { 2 })?;
            time = hours * 3600 + self.minutes()?;
            if minus {
                time = -time;
            }
        }
        Some(Bound { day, time })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V9: TclVersion = TclVersion::V9_0;

    fn transitions(spec: &str, year: i64) -> Vec<(i64, i64, String)> {
        let rows = rows(spec, V9).expect("a POSIX zone");
        let first = days_from_civil(year, 1, 1) * 86_400;
        rows.into_iter()
            .filter(|row| (first..first + 365 * 86_400).contains(&row.from))
            .map(|row| (row.from, row.offset, row.name.to_string()))
            .collect()
    }

    /// Seconds of a local date and hour at a UTC offset.
    fn at(date: (i64, u32, u32), hour: i64, offset: i64) -> i64 {
        days_from_civil(date.0, date.1, date.2) * 86_400 + hour * 3600 - offset
    }

    #[test]
    fn zone_without_daylight_time_has_one_row() {
        let rows = rows("Foo5:30:10", V9).expect("a POSIX zone");
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].offset, &*rows[0].name), (-19_810, "Foo"));
    }

    #[test]
    fn missing_rules_are_american_west_and_european_east_of_greenwich() {
        assert_eq!(
            transitions("FOO5BAR", 2006),
            [
                (at((2006, 3, 12), 2, -18_000), -14_400, "BAR".to_owned()),
                (at((2006, 11, 5), 2, -14_400), -18_000, "FOO".to_owned()),
            ]
        );
        assert_eq!(
            transitions("CET-1CEST", 2006),
            [
                (at((2006, 3, 26), 2, 3600), 7200, "CEST".to_owned()),
                (at((2006, 10, 29), 3, 7200), 3600, "CET".to_owned()),
            ]
        );
    }

    #[test]
    fn julian_day_60_is_the_first_of_march_in_every_year() {
        for year in [2023, 2024] {
            assert_eq!(
                transitions("EST5EDT,J60/0,J300", year)[0].0,
                at((year, 3, 1), 0, -18_000)
            );
        }
        assert_eq!(
            transitions("EST5EDT,60/0,J300", 2024)[0].0,
            at((2024, 2, 29), 0, -18_000)
        );
    }

    #[test]
    fn sign_of_a_rule_covers_its_minutes_too() {
        assert_eq!(
            transitions("FOO0BAR,J60/-0:30,J300/+100:30", 2024)[0].0,
            at((2024, 3, 1), 0, 0) - 1800
        );
        assert_eq!(
            rows("FOO0BAR,M3.2.0/-1,M11.1.0", TclVersion::V8_6),
            Err(Refusal::Syntax)
        );
    }

    #[test]
    fn daylight_time_ends_with_the_year_2099() {
        let rows = rows("EST5EDT", V9).expect("a POSIX zone");
        assert_eq!(rows.len(), 1 + 2 * 184);
        assert_eq!(rows[1].from, at((1916, 3, 12), 2, -18_000));
        assert_eq!(rows[368].from, at((2099, 11, 1), 2, -14_400));
    }

    #[test]
    fn julian_rule_before_9_0_is_refused() {
        assert_eq!(
            rows("EST5EDT,J60,J300", TclVersion::V8_6),
            Err(Refusal::JulianDay)
        );
    }

    #[test]
    fn other_strings_are_no_posix_zones() {
        for spec in [
            "",
            "EST",
            "5",
            "EST5EDT,",
            "EST5EDT,M3.2.0",
            "EST555",
            "<EST5",
            "<>5",
            "EST5EDT,M3.2,M11.1.0",
            "Europe/Paris",
            "EST5 ",
        ] {
            assert_eq!(rows(spec, V9), Err(Refusal::Syntax), "{spec}");
        }
    }
}

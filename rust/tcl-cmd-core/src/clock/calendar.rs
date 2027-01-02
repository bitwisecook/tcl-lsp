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

//! Steps through a zone's calendar, as `clock add` of Tcl 8.5 and 8.6 takes
//! them (`AddMonths` and `AddDays` of `clock.tcl`).

use tcl_dialect::TclVersion;

use super::conversion::{DAY, EPOCH_JDN, Instant, julian_day};
use super::native::low_word;
use super::zone::Zone;
use super::{Unit, is_leap, overflow};
use crate::error::CmdError;

/// A zone's days, and the Julian Day on which its Gregorian calendar starts.
#[derive(Debug, Clone, Copy)]
pub(super) struct Calendar<'a> {
    pub zone: &'a Zone,
    pub changeover: i64,
    /// 8.5 or 8.6.
    pub release: TclVersion,
}

/// The Julian Days that 8.6 takes, C's `JDAY_MIN` and `JDAY_MAX`.
const JULIAN_DAYS: std::ops::RangeInclusive<i64> = -0x7F00_0000..=0x7F00_0000;

impl Calendar<'_> {
    /// A Julian Day as the release keeps it: 8.5 in an `int`, which wraps.
    pub fn kept(&self, julian_day: i64) -> i64 {
        if self.release < TclVersion::V8_6 {
            low_word(julian_day)
        } else {
            julian_day
        }
    }

    /// The local date and time of an instant.
    ///
    /// # Errors
    /// The local time is out of range, as for the other methods.
    pub fn at(&self, utc: i64) -> Result<Instant, CmdError> {
        let local = utc
            .checked_add(self.zone.offset_at(utc))
            .ok_or_else(overflow)?;
        Ok(Instant::at(local, self.changeover))
    }

    /// The instant of a local time.
    ///
    /// # Errors
    /// The time is out of the release's range.
    pub fn instant(&self, julian_day: i64, second_of_day: i64) -> Result<i64, CmdError> {
        let local = (julian_day - EPOCH_JDN)
            .checked_mul(DAY)
            .and_then(|local| local.checked_add(second_of_day))
            .ok_or_else(overflow)?;
        let day = local.div_euclid(DAY) + EPOCH_JDN;
        if self.release >= TclVersion::V8_6 && !JULIAN_DAYS.contains(&day) {
            return Err(overflow());
        }
        Ok(self.zone.to_utc(local)?.utc)
    }

    /// `utc` moved by `count` of `unit`. `count` has 32 bits and a sign.
    pub fn add(&self, utc: i64, count: i64, unit: Unit) -> Result<i64, CmdError> {
        let seconds = match unit {
            Unit::Years => return self.add_months(utc, 12 * count),
            Unit::Months => return self.add_months(utc, count),
            Unit::Weeks => return self.add_days(utc, 7 * count),
            Unit::Days | Unit::Weekdays => return self.add_days(utc, count),
            Unit::Hours => 3600,
            Unit::Minutes => 60,
            Unit::Seconds => 1,
        };
        utc.checked_add(count * seconds).ok_or_else(overflow)
    }

    fn add_days(&self, utc: i64, days: i64) -> Result<i64, CmdError> {
        let from = self.at(utc)?;
        self.instant(from.julian_day + days, from.second_of_day)
    }

    /// In 8.5 years count up in their era, so those before the first go back.
    fn add_months(&self, utc: i64, months: i64) -> Result<i64, CmdError> {
        let from = self.at(utc)?;
        let months = from.month - 1 + months;
        let month = months.rem_euclid(12) + 1;
        let years = months.div_euclid(12);
        let year = match (from.bce, self.release < TclVersion::V8_6) {
            (false, _) => from.year + years,
            (true, true) => 1 - (from.year + years),
            (true, false) => 1 - from.year + years,
        };
        // October 1582 has 31 days here, and a year from the old calendar
        // keeps that one's leap days.
        let old_leap = from.julian_day < self.changeover && year.rem_euclid(4) == 0;
        let days = match month {
            2 if old_leap || is_leap(year) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        let day = from.day.min(days);
        let julian_day = self.kept(julian_day(year, month, day, self.changeover));
        self.instant(julian_day, from.second_of_day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::conversion::ROMAN_CHANGE;

    /// tclsh 8.5.19 and 8.6.19: `clock add <seconds> <count> <unit> -gmt 1`
    #[test]
    fn steps_match_tclsh_across_short_months_calendars_and_eras() {
        let zone = Zone::gmt();
        let [old, new] = [TclVersion::V8_5, TclVersion::V8_6].map(|release| Calendar {
            zone: &zone,
            changeover: ROMAN_CHANGE,
            release,
        });
        for (utc, count, unit, expected) in [
            (1_700_000_000, 2, Unit::Days, 1_700_172_800),
            (1_700_000_000, 3, Unit::Months, 1_707_948_800),
            // 31 January to 29 February.
            (1_706_659_200, 1, Unit::Months, 1_709_164_800),
            (1_000_000_000, -5000, Unit::Months, -12_148_697_600),
            (4_190_083_911, -2313, Unit::Years, -68_801_413_689),
            (-12_219_292_800, -1, Unit::Days, -12_219_379_200),
            // Late in October 1582.
            (-12_218_256_000, 0, Unit::Months, -12_218_256_000),
        ] {
            for calendar in [old, new] {
                let moved = calendar.add(utc, count, unit).expect("in range");
                assert_eq!(moved, expected, "{utc} {count} {unit:?}");
            }
        }
        // In the years before the first.
        for (utc, count, v85, v86) in [
            (-70_000_000_000, 1, -70_031_536_000, -69_968_377_600),
            (-62_167_219_200, 1, -62_198_755_200, -62_135_596_800),
        ] {
            let moved = |calendar: Calendar| calendar.add(utc, count, Unit::Years).ok();
            assert_eq!(moved(old), Some(v85), "{utc}");
            assert_eq!(moved(new), Some(v86), "{utc}");
        }
    }

    /// tclsh: `clock add 0 <days> days -gmt 1`
    #[test]
    fn days_out_of_range_are_refused_from_8_6() {
        let zone = Zone::gmt();
        let moved = |release, days| {
            let changeover = ROMAN_CHANGE;
            let calendar = Calendar {
                zone: &zone,
                changeover,
                release,
            };
            calendar.add(0, days, Unit::Days).ok()
        };
        assert_eq!(
            moved(TclVersion::V8_5, 4_294_967_295),
            Some(371_085_174_288_000)
        );
        assert_eq!(moved(TclVersion::V8_6, 4_294_967_295), None);
        let last = 0x7F00_0000 - EPOCH_JDN;
        assert_eq!(moved(TclVersion::V8_6, last), Some(last * DAY));
        assert_eq!(moved(TclVersion::V8_6, last + 1), None);
    }

    #[test]
    fn step_out_of_range_is_an_error() {
        let zone = Zone::gmt();
        let calendar = Calendar {
            zone: &zone,
            changeover: ROMAN_CHANGE,
            release: TclVersion::V8_6,
        };
        for unit in [Unit::Days, Unit::Seconds] {
            let error = calendar.add(i64::MAX, 1, unit).expect_err("too late");
            assert_eq!(error.message(), "integer value too large to represent");
        }
    }
}

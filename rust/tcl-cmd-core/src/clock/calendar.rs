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
}

impl Calendar<'_> {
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
    pub fn instant(&self, julian_day: i64, second_of_day: i64) -> Result<i64, CmdError> {
        let local = (julian_day - EPOCH_JDN)
            .checked_mul(DAY)
            .and_then(|local| local.checked_add(second_of_day))
            .ok_or_else(overflow)?;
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

    /// Years count up in their era, so those before the first go back.
    fn add_months(&self, utc: i64, months: i64) -> Result<i64, CmdError> {
        let from = self.at(utc)?;
        let months = from.month - 1 + months;
        let month = months.rem_euclid(12) + 1;
        let year = from.year + months.div_euclid(12);
        let year = if from.bce { 1 - year } else { year };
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
        // C keeps an `int`.
        let julian_day = low_word(julian_day(year, month, day, self.changeover));
        self.instant(julian_day, from.second_of_day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::conversion::ROMAN_CHANGE;

    /// tclsh 8.6.18: `clock add <seconds> <count> <unit> -gmt 1`
    #[test]
    fn steps_match_tclsh_across_short_months_calendars_and_eras() {
        let zone = Zone::gmt();
        let calendar = Calendar {
            zone: &zone,
            changeover: ROMAN_CHANGE,
        };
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
            // In the years before the first.
            (-70_000_000_000, 1, Unit::Years, -70_031_536_000),
        ] {
            let moved = calendar.add(utc, count, unit).expect("in range");
            assert_eq!(moved, expected, "{utc} {count} {unit:?}");
        }
    }

    #[test]
    fn step_out_of_range_is_an_error() {
        let zone = Zone::gmt();
        let calendar = Calendar {
            zone: &zone,
            changeover: ROMAN_CHANGE,
        };
        for unit in [Unit::Days, Unit::Seconds] {
            let error = calendar.add(i64::MAX, 1, unit).expect_err("too late");
            assert_eq!(error.message(), "integer value too large to represent");
        }
    }
}

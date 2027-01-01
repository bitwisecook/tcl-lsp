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

//! What Tcl 8.4's `TclGetDate` makes of a free-form `clock scan`. It knows the
//! years 1902 to 2037 and asks C's `localtime` for the rest, even with `-gmt`.

use tcl_dialect::TclVersion;

use super::grammar::{self, Items, ZoneItem};
use crate::clock::conversion::{DAY, Instant};
use crate::clock::days_from_civil;
use crate::clock::days_in_month;
use crate::clock::zone::Zone;
use crate::error::CmdError;

/// How 8.4 corrects for summer time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Summer {
    On,
    Off,
    /// Where the system's zone has it.
    Asked,
}

struct Calendar<'a> {
    /// The system's zone.
    local: &'a Zone,
    /// Minutes west of Greenwich, summer time left out.
    west: i64,
    summer: Summer,
}

/// A date and the seconds since its midnight.
#[derive(Debug, Clone, Copy)]
struct Civil {
    year: i64,
    month: i64,
    day: i64,
    second_of_day: i64,
}

/// `TclGetDate`. `local` is the system's zone, `gmt` says whether `-gmt` is on.
///
/// # Errors
/// The string can't be read, or a date is out of 8.4's range. 8.4 names no
/// reason.
pub(in crate::clock) fn scan(
    input: &str,
    base: i64,
    local: &Zone,
    gmt: bool,
) -> Result<i64, CmdError> {
    let refused = || CmdError::new(format!("unable to convert date-time string \"{input}\""));
    let mut calendar = Calendar {
        local,
        west: if gmt { 0 } else { standard_west(local, base) },
        summer: if gmt { Summer::Off } else { Summer::Asked },
    };
    let now = if gmt {
        Instant::at(base, i64::MIN)
    } else {
        calendar.at(base)
    };
    let items = Items::new(now.year, now.month, now.day);
    let items = grammar::parse(input, items, TclVersion::V8_4).map_err(|_| refused())?;
    if let Some(ZoneItem { west, summer }) = items.zone {
        calendar.west = west;
        calendar.summer = if summer { Summer::On } else { Summer::Off };
    }
    calendar.resolve(&items, base, &now).ok_or_else(refused)
}

/// C's `TclpGetTimeZone`.
fn standard_west(zone: &Zone, utc: i64) -> i64 {
    -(zone.offset_at(utc) / 60) + 60 * i64::from(zone.is_summer(utc))
}

impl Calendar<'_> {
    fn at(&self, utc: i64) -> Instant {
        Instant::at(utc.saturating_add(self.local.offset_at(utc)), i64::MIN)
    }

    fn resolve(&self, items: &Items, base: i64, now: &Instant) -> Option<i64> {
        let mut utc = if items.has_date() || items.has_time() || items.names_weekday() {
            let year = match items.year.checked_abs()? {
                year @ 69..100 => year + 1900,
                year if year < 69 => year + 2000,
                year => year,
            };
            let date = Civil {
                year,
                month: items.month,
                day: items.day,
                second_of_day: items.second_of_day(TclVersion::V8_4)?,
            };
            self.convert(date, self.summer)?
        } else if items.has_relative() {
            base
        } else {
            base.checked_sub(now.second_of_day)?
        };
        utc = utc.checked_add(items.seconds)?;
        utc = self.add_months(utc, items.months)?;
        utc = self.corrected(utc, utc.checked_add(items.days.checked_mul(DAY)?)?);
        if items.has_weekday() {
            let weekday = self.at(utc).weekday;
            let weeks = items.day_ordinal - i64::from(items.day_ordinal > 0);
            let days = (items.weekday - weekday).rem_euclid(7) + 7 * weeks;
            utc = self.corrected(utc, utc + days * DAY);
        }
        if items.has_ordinal_month() {
            let from = self.at(utc);
            let first = Civil {
                year: from.year + items.month_ordinal - i64::from(from.month < items.month),
                month: items.month,
                day: 1,
                second_of_day: 0,
            };
            if let Some(future) = self.convert(first, Summer::Asked) {
                utc = self.corrected(utc, future);
            }
        }
        Some(utc)
    }

    /// C's `Convert`.
    fn convert(&self, date: Civil, summer: Summer) -> Option<i64> {
        let month = u32::try_from(date.month).ok()?;
        if !(1902..=2037).contains(&date.year)
            || !(1..=12).contains(&month)
            || !(1..=i64::from(days_in_month(date.year, month))).contains(&date.day)
        {
            return None;
        }
        let days = days_from_civil(date.year, month, 1) + date.day - 1;
        let utc = days * DAY + self.west * 60 + date.second_of_day;
        let earlier = match summer {
            Summer::On => true,
            Summer::Off => false,
            Summer::Asked => self.local.is_summer(utc),
        };
        Some(if earlier { utc - 3600 } else { utc })
    }

    /// C's `DSTcorrect`: `future` at the hour of the day that `start` has.
    fn corrected(&self, start: i64, future: i64) -> i64 {
        let hour = |utc| (self.at(utc).second_of_day / 3600 + 1) % 24;
        future.wrapping_add((hour(start) - hour(future)) * 3600)
    }

    /// C's `RelativeMonth`. A day that the month hasn't is its last one.
    fn add_months(&self, utc: i64, months: i64) -> Option<i64> {
        if months == 0 {
            return Some(utc);
        }
        let from = self.at(utc);
        let months = (12 * from.year + from.month - 1).checked_add(months)?;
        let mut date = Civil {
            year: months / 12,
            month: months % 12 + 1,
            day: from.day,
            second_of_day: from.second_of_day,
        };
        let mut converted = self.convert(date, Summer::Asked);
        if self.west == 0 {
            // C's repair for `-gmt`, lost where the day is too late.
            let west = standard_west(self.local, utc);
            converted = converted.map(|future| future + west * 60);
        }
        while converted.is_none() && date.day > 28 {
            date.day -= 1;
            converted = self.convert(date, Summer::Asked);
        }
        converted.map(|future| self.corrected(utc, future))
    }
}

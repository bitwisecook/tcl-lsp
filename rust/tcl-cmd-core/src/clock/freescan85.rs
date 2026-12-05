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

//! Free-form `clock scan` for Tcl 8.5 and 8.6: `clock.tcl`'s `FreeScan`, which
//! hands the string to `Oldscan` and assembles the result itself.

use tcl_dialect::ClockFreeScan;
use tcl_platform::Clock;

use super::date_fields::{
    C86CalendarFields, C86Date, c86_calendar_fields, c86_leap, c86_month_day_to_jday,
};
use super::oldscan::scan_fields;
use super::overflow;
use super::zone::Zone;
use crate::error::CmdError;

/// `clock.tcl`'s default `GREGORIAN_CHANGE_DATE`.
const CHANGEOVER: i32 = 2_361_222;

/// Local seconds at Julian day 0.
const JULIAN_EPOCH: i64 = -210_866_803_200;

const DAYS_IN_MONTH: [[i32; 12]; 2] = [
    [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31],
    [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31],
];

/// `::tcl::clock::FreeScan string base timezone locale`.
pub(super) fn scan(
    input: &[u8],
    base: i64,
    zone: Zone,
    clock: &dyn Clock,
    grammar: ClockFreeScan,
) -> Result<i64, CmdError> {
    let date = fields(base, &zone)?;
    let scanned = scan_fields(input, [date.year, date.month, date.day_of_month], grammar).map_err(
        |error| {
            let mut message = b"unable to convert date-time string \"".to_vec();
            message.extend_from_slice(input);
            message.extend_from_slice(b"\": ");
            message.extend_from_slice(error.message_bytes());
            CmdError::new_bytes(message)
        },
    )?;
    let mut civil = C86Date {
        bce: date.bce,
        year: date.year,
        month: date.month,
        month_day: date.day_of_month,
        ..C86Date::default()
    };
    let mut time = scanned.time;
    if let Some([year, month, day]) = scanned.date {
        let year = match year {
            39..100 => year + 1900,
            ..39 => year + 2000,
            _ => year,
        };
        civil.bce = false;
        civil.year = c_int(year)?;
        civil.month = c_int(month)?;
        civil.month_day = c_int(day)?;
        time.get_or_insert(0);
    }
    let zone = match scanned.zone {
        Some([minutes_east, dst]) => {
            Zone::parse(&numeric_zone(60 * minutes_east + 3600 * dst), clock)?
        }
        None => zone,
    };
    let month = i64::from(civil.month);
    c86_month_day_to_jday(&mut civil, CHANGEOVER)?;
    let second_of_day = match time {
        Some(time) => time,
        None if scanned.weekday.is_some()
            || scanned.ordinal_month.is_some()
            || scanned
                .relative
                .is_some_and(|[months, days, _]| months != 0 || days != 0) =>
        {
            0
        }
        None => date.local_seconds.rem_euclid(86_400),
    };
    let mut seconds = local_to_utc(&zone, local_seconds(civil.jday.into(), second_of_day)?)?;
    if let Some([months, days, relative_seconds]) = scanned.relative {
        seconds = add_months(seconds, months, &zone)?;
        seconds = add_days(seconds, days, &zone)?;
        seconds = seconds.checked_add(relative_seconds).ok_or_else(overflow)?;
    }
    if let Some([ordinal, weekday]) = scanned.weekday {
        let julian_day = i64::from(fields(seconds, &zone)?.julian_day);
        let mut julian_day = weekday_on_or_before(weekday, julian_day + 6) + 7 * ordinal;
        if ordinal > 0 {
            julian_day -= 7;
        }
        seconds = local_to_utc(&zone, local_seconds(julian_day, second_of_day)?)?;
    }
    if let Some([mut ordinal, month_number]) = scanned.ordinal_month {
        let diff = if ordinal > 0 {
            ordinal -= 1;
            let diff = month_number - month;
            if diff <= 0 { diff + 12 } else { diff }
        } else {
            ordinal += 1;
            let diff = month - month_number;
            if diff >= 0 { diff - 12 } else { diff }
        };
        seconds = add_months(
            seconds,
            ordinal.checked_mul(12).ok_or_else(overflow)?,
            &zone,
        )?;
        seconds = add_months(seconds, diff, &zone)?;
    }
    Ok(seconds)
}

/// `GetDateFields` with the default changeover.
fn fields(seconds: i64, zone: &Zone) -> Result<C86CalendarFields, CmdError> {
    Ok(c86_calendar_fields(
        seconds,
        zone.offset_at(seconds),
        CHANGEOVER,
    )?)
}

fn c_int(value: i64) -> Result<i32, CmdError> {
    i32::try_from(value).map_err(|_| overflow())
}

fn local_seconds(julian_day: i64, second_of_day: i64) -> Result<i64, CmdError> {
    julian_day
        .checked_mul(86_400)
        .and_then(|day| day.checked_add(JULIAN_EPOCH))
        .and_then(|day| day.checked_add(second_of_day))
        .ok_or_else(overflow)
}

/// `ConvertLocalToUTCUsingTable`: iterate the offset until one repeats.
fn local_to_utc(zone: &Zone, local: i64) -> Result<i64, CmdError> {
    let mut seen = Vec::with_capacity(8);
    let mut seconds = local;
    loop {
        let offset = zone.offset_at(seconds);
        seconds = local.checked_sub(i64::from(offset)).ok_or_else(overflow)?;
        if seen.contains(&offset) || seen.len() == 8 {
            return Ok(seconds);
        }
        seen.push(offset);
    }
}

/// `FormatNumericTimeZone`: `±hhmm`, with `ss` when the seconds are not zero.
fn numeric_zone(offset: i64) -> String {
    let sign = if offset < 0 { '-' } else { '+' };
    let z = offset.unsigned_abs();
    let mut zone = format!("{sign}{:02}{:02}", z / 3600, z % 3600 / 60);
    if !z.is_multiple_of(60) {
        zone.push_str(&format!("{:02}", z % 60));
    }
    zone
}

/// `WeekdayOnOrBefore`.
fn weekday_on_or_before(weekday: i64, julian_day: i64) -> i64 {
    let k = (weekday + 6).rem_euclid(7);
    julian_day - (julian_day - k).rem_euclid(7)
}

/// `clock.tcl`'s `AddMonths`: move the local date, clamping the day to the
/// target month's length.
fn add_months(seconds: i64, months: i64, zone: &Zone) -> Result<i64, CmdError> {
    let date = fields(seconds, zone)?;
    let m = i64::from(date.month) + months - 1;
    let mm = m.rem_euclid(12);
    let mut civil = C86Date {
        bce: date.bce,
        gregorian: date.gregorian != 0,
        year: c_int(i64::from(date.year) + m.div_euclid(12))?,
        month: c_int(mm + 1)?,
        month_day: date.day_of_month,
        ..C86Date::default()
    };
    let hath = DAYS_IN_MONTH[usize::from(c86_leap(&civil)?)][mm as usize];
    civil.month_day = civil.month_day.min(hath);
    c86_month_day_to_jday(&mut civil, CHANGEOVER)?;
    let local = local_seconds(civil.jday.into(), date.local_seconds.rem_euclid(86_400))?;
    local_to_utc(zone, local)
}

/// `clock.tcl`'s `AddDays`: move the local Julian day.
fn add_days(seconds: i64, days: i64, zone: &Zone) -> Result<i64, CmdError> {
    let date = fields(seconds, zone)?;
    let julian_day = i64::from(date.julian_day) + days;
    local_to_utc(
        zone,
        local_seconds(julian_day, date.local_seconds.rem_euclid(86_400))?,
    )
}

#[cfg(test)]
#[path = "freescan85_tests.rs"]
mod tests;

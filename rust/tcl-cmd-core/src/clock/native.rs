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

//! Tcl 9's `clock scan` and `clock add`, after `tclClock.c`.
//!
//! Both fill a [`DateInfo`] from the base time, change it, and turn it back into
//! seconds. The steps and their order are C's, because the errors and the
//! results outside the usual range depend on them. 9.0.5 checks ranges that
//! 9.1.0 lets wrap, as [`Rules::checked`] says.

mod format_scan;
pub(super) mod grammar;

use std::convert::identity;

use tcl_dialect::TclVersion;

use super::catalog::Catalog;
use super::configure::Limits;
use super::conversion::{DAY, EPOCH_JDN, Instant, julian_day};
use super::zone::{Zone, format_offset};
use super::{MAX_SECONDS, Unit, days_in_month, weekdays_offs};
use crate::error::CmdError;

pub(super) use format_scan::scan as scan_format;

/// 9.x always changes to the Gregorian calendar in 1752.
const CHANGEOVER: i64 = 2_361_222;
/// 9.0.5 keeps relative counts within this, so that no sum can wrap.
const MAX_RELATIVE: i64 = 1 << 60;

/// What a scan has read, C's `CLF_*`.
mod seen {
    pub const SECONDS: u32 = 1;
    pub const LOCAL_SECONDS: u32 = 1 << 1;
    pub const JULIAN_DAY: u32 = 1 << 2;
    pub const TIME: u32 = 1 << 3;
    pub const ZONE: u32 = 1 << 4;
    pub const CENTURY: u32 = 1 << 5;
    pub const DAY: u32 = 1 << 6;
    pub const YEAR_DAY: u32 = 1 << 7;
    pub const MONTH: u32 = 1 << 8;
    pub const YEAR: u32 = 1 << 9;
    pub const WEEKDAY: u32 = 1 << 10;
    pub const ISO_YEAR: u32 = 1 << 11;
    pub const ISO_WEEK: u32 = 1 << 12;
    pub const ISO_CENTURY: u32 = 1 << 13;
    pub const ORDINAL_MONTH: u32 = 1 << 14;
    pub const STARDATE: u32 = 1 << 15;
    pub const RELATIVE: u32 = 1 << 16;
    pub const FULL_DATE: u32 = DAY | MONTH | YEAR;
    pub const ANY_DATE: u32 = JULIAN_DAY | FULL_DATE | YEAR_DAY | ISO_YEAR | WEEKDAY | ISO_WEEK;
}

/// Parts that are out of step with the others.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Stale {
    /// The year, month and day, behind the Julian Day.
    date: bool,
    /// The Julian Day, behind the year, month and day.
    julian_day: bool,
    /// The seconds, behind all of them.
    seconds: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HalfDay {
    None,
    Morning,
    Afternoon,
}

/// The checks still to be made.
#[derive(Debug, Clone, Copy)]
struct Checks {
    /// Of the ranges of the fields.
    fields: bool,
    /// Of the time in its zone, and of the weekday.
    result: bool,
}

/// The limits a call works under.
#[derive(Debug, Clone)]
struct Rules {
    release: TclVersion,
    limits: Limits,
}

impl Rules {
    /// The year that two digits stand for.
    fn full_year(&self, year: i64) -> i64 {
        let last = year >= self.limits.century_switch.into();
        year + i64::from(self.limits.century) - if last { 100 } else { 0 }
    }

    fn allow_year(&self, year: i64) -> bool {
        (self.limits.min_year.into()..=self.limits.max_year.into()).contains(&year)
    }

    /// 9.0.5 checks what 9.1.0 lets wrap.
    fn checked(&self) -> bool {
        self.release < TclVersion::V9_1
    }

    /// A parsed number as the C `int` it is stored in.
    fn int(&self, number: i64) -> i64 {
        if self.checked() {
            number.clamp(-i64::from(i32::MAX), i64::from(i32::MAX))
        } else {
            low_word(number)
        }
    }

    fn relative(&self, sum: i128) -> i64 {
        let limit = i128::from(MAX_RELATIVE);
        if self.checked() {
            sum.clamp(-limit, limit) as i64
        } else {
            sum as i64
        }
    }
}

/// The value C keeps when it cuts a wide integer to an `int`.
pub(super) fn low_word(number: i64) -> i64 {
    i64::from(number as i32)
}

/// The calendar fields of a date, C's `TclDateFields`.
#[derive(Debug, Clone, Copy)]
struct Date {
    julian_day: i64,
    /// Before the change to the Gregorian calendar.
    julian: bool,
    bce: bool,
    /// The year of the era.
    year: i64,
    month: i64,
    day: i64,
    year_day: i64,
    iso_year: i64,
    iso_week: i64,
    /// Monday 1 to Sunday 7.
    weekday: i64,
}

impl Date {
    fn of(julian_day: i64) -> Self {
        let at = Instant::on(julian_day, 0, CHANGEOVER);
        Self {
            julian_day,
            julian: julian_day < CHANGEOVER,
            bce: at.bce,
            year: at.year,
            month: at.month,
            day: at.day,
            year_day: at.year_day,
            iso_year: at.iso_year,
            iso_week: at.iso_week,
            weekday: at.weekday,
        }
    }

    fn through_zero(&self, year: i64) -> i64 {
        if self.bce { 1 - year } else { year }
    }

    fn is_leap(&self) -> bool {
        let year = self.through_zero(self.year);
        year % 4 == 0 && (self.julian || year % 100 != 0 || year % 400 == 0)
    }

    fn month_length(&self) -> i64 {
        // 2000 and 2001 stand for the two kinds of year.
        let year = if self.is_leap() { 2000 } else { 2001 };
        let month = u32::try_from(self.month.clamp(1, 12)).unwrap_or(1);
        i64::from(days_in_month(year, month))
    }

    /// Set the Julian Day from the year, month and day. The month may lie
    /// outside the year, which then moves.
    fn join(&mut self) {
        let year = self.through_zero(self.year);
        let (day, julian) = month_day(year, self.month, self.day);
        self.julian_day = day;
        self.julian = julian;
        let year = year + (self.month - 1).div_euclid(12);
        self.bce = year < 1;
        self.year = self.through_zero(year).min(i64::from(i32::MAX));
    }

    fn join_year_day(&mut self) {
        // C divides towards zero here, unlike above.
        let years = self.through_zero(self.year) - 1;
        let common = self.year_day + 365 * years + years / 4;
        let gregorian = 1_721_425 + common - years / 100 + years / 400;
        self.julian = gregorian < CHANGEOVER;
        self.julian_day = if self.julian {
            1_721_423 + common
        } else {
            gregorian
        };
    }

    fn join_week(&mut self) {
        let (fourth, _) = month_day(self.through_zero(self.iso_year), 1, 4);
        self.julian_day =
            weekday_on_or_before(1, fourth) + 7 * (self.iso_week - 1) + self.weekday - 1;
        self.julian = self.julian_day < CHANGEOVER;
    }
}

/// The Julian Day of a date, and whether it is one of the Julian calendar.
fn month_day(year: i64, month: i64, day: i64) -> (i64, bool) {
    let gregorian = julian_day(year, month, day, i64::MIN);
    if gregorian < CHANGEOVER {
        (julian_day(year, month, day, i64::MAX), true)
    } else {
        (gregorian, false)
    }
}

/// C's `WeekdayOnOrBefore`, which is after the day for negative ones.
fn weekday_on_or_before(weekday: i64, julian_day: i64) -> i64 {
    julian_day - (julian_day - (weekday + 6) % 7) % 7
}

fn second_of_day(hour: i64, minute: i64, second: i64, half: HalfDay) -> i64 {
    let hour = match half {
        HalfDay::None => hour,
        HalfDay::Morning => hour / 24 * 24 + hour % 12,
        HalfDay::Afternoon => hour / 24 * 24 + hour % 12 + 12,
    };
    (hour * 60 + minute) * 60 + second
}

/// `unable to convert input string: <what>`.
fn invalid(what: &str, code: &str) -> CmdError {
    CmdError::with_error_code(
        format!("unable to convert input string: {what}"),
        tcl_syntax::list::join_list(["CLOCK", "invInpStr", code]),
    )
}

/// A field that is out of its range.
pub(super) fn invalid_field(field: &str) -> CmdError {
    invalid(&format!("invalid {field}"), field)
}

/// Finds a zone that the input names.
pub(super) type FindZone<'a> = &'a mut dyn FnMut(&str) -> Result<Zone, CmdError>;

/// A date on its way from text or a base time to seconds.
#[derive(Debug)]
pub(super) struct DateInfo {
    rules: Rules,
    zone: Zone,
    checks: Checks,
    adding: bool,

    seen: u32,
    stale: Stale,
    date: Date,
    century: i64,
    hour: i64,
    minute: i64,
    second: i64,
    half_day: HalfDay,
    second_of_day: i64,
    /// Nothing for a time that the zone skips.
    local: Option<i64>,
    seconds: i64,

    /// Minutes west of Greenwich, without an hour of summer time.
    west: i64,
    summer: bool,
    months: i64,
    days: i64,
    relative_seconds: i64,
    month_ordinal: i64,
    month_steps: i64,
    day_ordinal: i64,
}

impl DateInfo {
    /// The fields of `base`, with no time of day.
    pub fn new(base: i64, zone: Zone, limits: Limits, release: TclVersion) -> Self {
        let local = base + zone.offset_at(base);
        Self {
            rules: Rules { release, limits },
            zone,
            checks: Checks {
                fields: limits.validate,
                result: limits.validate,
            },
            adding: false,
            seen: 0,
            stale: Stale::default(),
            date: Date::of(local.div_euclid(DAY) + EPOCH_JDN),
            century: 0,
            hour: 0,
            minute: 0,
            second: 0,
            half_day: HalfDay::None,
            second_of_day: 0,
            local: Some(local),
            seconds: base,
            west: 0,
            summer: false,
            months: 0,
            days: 0,
            relative_seconds: 0,
            month_ordinal: 0,
            month_steps: 0,
            day_ordinal: 0,
        }
    }

    fn has(&self, fields: u32) -> bool {
        self.seen & fields != 0
    }

    fn has_all(&self, fields: u32) -> bool {
        self.seen & fields == fields
    }

    fn local_time(&self) -> i64 {
        self.local.unwrap_or_default().rem_euclid(DAY)
    }

    /// C's `ClockFreeScan`, and the end of `ClockScanObjCmd`.
    pub fn scan_free(mut self, input: &str, find_zone: FindZone<'_>) -> Result<i64, CmdError> {
        let year = grammar::parse(input, &mut self)?;
        if self.rules.checked() && i32::try_from(year).is_err() {
            return Err(invalid_field("year"));
        }
        self.date.year = low_word(year);
        if self.has(seen::YEAR) {
            if self.date.year < 100 {
                self.date.year = self.rules.full_year(self.date.year);
            }
            self.date.bce = false;
            self.stale.julian_day = true;
            self.stale.seconds = true;
        }
        if self.has(seen::ZONE) {
            self.zone = if self.west != 0 || self.summer {
                let east = low_word(-60 * self.west + if self.summer { 3600 } else { 0 });
                find_zone(&format_offset(east))?
            } else {
                find_zone(":GMT")?
            };
            self.stale.seconds = true;
        }
        self.validate_fields()?;
        let moves_date = self.months != 0 || self.days != 0;
        if self.has(seen::TIME) {
            self.second_of_day = self.time();
            self.stale.seconds = true;
        } else if self.has(seen::FULL_DATE | seen::WEEKDAY | seen::ORDINAL_MONTH) || moves_date {
            self.stale.seconds = true;
        } else {
            self.second_of_day = self.local_time();
        }
        if self.has(seen::RELATIVE) {
            self.move_by_counts()?;
        }
        self.finish()
    }

    fn finish(mut self) -> Result<i64, CmdError> {
        self.commit()?;
        self.validate_fields()?;
        self.validate_result()?;
        Ok(self.seconds)
    }

    fn time(&self) -> i64 {
        let second = second_of_day(self.hour, self.minute, self.second, self.half_day);
        if self.rules.checked() {
            second
        } else {
            low_word(second)
        }
    }

    /// C's `ClockAssembleJulianDay`.
    fn join_date(&mut self) {
        if self.has(seen::ISO_WEEK) {
            self.date.join_week();
        } else if !self.has(seen::YEAR_DAY) || self.has_all(seen::DAY | seen::MONTH) {
            self.date.join();
        } else {
            self.date.join_year_day();
        }
        self.stale.seconds = true;
        self.stale.julian_day = false;
    }

    fn split_date(&mut self) -> Result<(), CmdError> {
        if self.stale.date {
            // 9.1.0 has no limit here and gives a date that means nothing.
            if self.date.julian_day.abs() > i64::MAX / DAY / 2 {
                return Err(super::overflow());
            }
            self.date = Date::of(self.date.julian_day);
            self.stale.date = false;
        }
        Ok(())
    }

    /// The Julian Day with its fraction, which counts from noon.
    #[expect(
        clippy::cast_precision_loss,
        reason = "C compares doubles, and the limit is far below 2^53"
    )]
    fn julian_time(&self) -> f64 {
        self.date.julian_day as f64 + (self.second_of_day - DAY / 2) as f64 / DAY as f64
    }

    /// C's `ClockScanCommit`.
    fn commit(&mut self) -> Result<(), CmdError> {
        if self.stale.seconds || self.has(seen::LOCAL_SECONDS) {
            self.validate_fields()?;
        }
        if self.stale.julian_day {
            self.join_date();
        }
        if self.has(seen::JULIAN_DAY) && self.julian_time() > self.rules.limits.max_julian_day {
            return Err(CmdError::with_error_code(
                "requested date too large to represent",
                "CLOCK dateTooLarge",
            ));
        }
        if self.second_of_day >= DAY {
            self.date.julian_day += self.second_of_day / DAY;
            self.second_of_day %= DAY;
        }
        if self.stale.seconds {
            self.local = Some(
                self.date
                    .julian_day
                    .wrapping_sub(EPOCH_JDN)
                    .wrapping_mul(DAY)
                    .wrapping_add(self.second_of_day),
            );
        }
        if self.stale.seconds || self.has(seen::LOCAL_SECONDS) {
            let resolved = self.zone.to_utc(self.local.unwrap_or_default())?;
            self.seconds = resolved.utc;
            if resolved.in_gap {
                self.local = None;
            }
        }
        self.seconds = self.seconds.wrapping_add(self.relative_seconds);
        Ok(())
    }

    /// The first stage of C's `ClockValidDate`, once for a call.
    fn validate_fields(&mut self) -> Result<(), CmdError> {
        if !self.checks.fields {
            return Ok(());
        }
        self.checks.fields = false;
        if self.has(seen::ISO_YEAR) && !self.rules.allow_year(self.date.iso_year) {
            return Err(invalid_field("iso year"));
        }
        if self.has(seen::YEAR) && !self.rules.allow_year(self.date.year) {
            return Err(invalid_field("year"));
        }
        if self.has(seen::ISO_YEAR) {
            if !self.has(seen::YEAR) {
                self.date.year = self.date.iso_year;
            } else if self.date.year != self.date.iso_year {
                return Err(invalid("ambiguous year", "year"));
            }
        }
        if self.has(seen::MONTH) && !(1..=12).contains(&self.date.month) {
            return Err(invalid_field("month"));
        }
        // Which years leap depends on the calendar of the day.
        if self.stale.julian_day {
            self.join_date();
        }
        if self.has(seen::DAY | seen::WEEKDAY) {
            let length = if self.has(seen::MONTH) {
                self.date.month_length()
            } else {
                31
            };
            if !(1..=length).contains(&self.date.day) {
                return Err(invalid_field("day"));
            }
        }
        if self.has(seen::YEAR_DAY) {
            let length = 365 + i64::from(self.date.is_leap());
            if !(1..=length).contains(&self.date.year_day) {
                return Err(invalid_field("day of year"));
            }
            if self.has_all(seen::DAY | seen::MONTH) {
                let mut other = self.date;
                other.join_year_day();
                if other.julian_day != self.date.julian_day {
                    return Err(invalid("ambiguous day", "day"));
                }
            }
        }
        if self.has(seen::TIME) {
            self.validate_time()?;
        }
        Ok(())
    }

    fn validate_time(&mut self) -> Result<(), CmdError> {
        if self.half_day == HalfDay::None && self.hour == 24 {
            if self.minute != 0 || self.second != 0 {
                return Err(invalid("invalid time", "time"));
            }
            // The time is midnight of the next day, so the weekday must be too.
            if self.has(seen::WEEKDAY) {
                self.date.weekday = self.date.weekday % 7 + 1;
            }
        } else {
            let last = if self.half_day == HalfDay::None {
                23
            } else {
                12
            };
            if !(0..=last).contains(&self.hour) {
                return Err(invalid("invalid time (hour)", "hour"));
            }
        }
        if !(0..60).contains(&self.minute) {
            return Err(invalid("invalid time (minutes)", "minutes"));
        }
        if !(0..60).contains(&self.second) || self.second_of_day < 0 {
            return Err(invalid("invalid time", "seconds"));
        }
        Ok(())
    }

    /// The second stage, which needs the seconds.
    fn validate_result(&mut self) -> Result<(), CmdError> {
        if !self.checks.result {
            return Ok(());
        }
        self.checks.result = false;
        if self.has(seen::TIME) && self.local.is_none() {
            return Err(invalid(
                "invalid time (does not exist in this time-zone)",
                "out-of-time",
            ));
        }
        if self.has(seen::WEEKDAY) && self.date.julian_day.rem_euclid(7) + 1 != self.date.weekday {
            return Err(invalid_field("day of week"));
        }
        Ok(())
    }

    fn out_of_range(&self) -> CmdError {
        if self.adding {
            super::overflow()
        } else {
            invalid_field("year")
        }
    }

    fn check_day(&self) -> Result<(), CmdError> {
        let days = self.date.julian_day.saturating_sub(EPOCH_JDN);
        if self.rules.checked() && !(-MAX_SECONDS / DAY..=MAX_SECONDS / DAY).contains(&days) {
            return Err(self.out_of_range());
        }
        Ok(())
    }

    fn move_years(&mut self, years: i64) -> Result<(), CmdError> {
        if !self.rules.checked() {
            // 9.1.0 counts away from the year 1 in both eras.
            self.date.year = low_word(self.date.year.wrapping_add(years));
            return Ok(());
        }
        let year = self.date.through_zero(self.date.year) + years;
        let last = i64::from(i32::MAX);
        if !(1 - last..=last).contains(&year) {
            return Err(self.out_of_range());
        }
        self.date.bce = year < 1;
        self.date.year = self.date.through_zero(year);
        Ok(())
    }

    fn add_months(&mut self) -> Result<(), CmdError> {
        self.split_date()?;
        let (years, month) = if self.rules.checked() {
            let month = self.date.month - 1 + self.months % 12;
            (
                self.months / 12 + month.div_euclid(12),
                month.rem_euclid(12),
            )
        } else {
            let month = low_word(self.date.month + low_word(self.months) - 1);
            (month.div_euclid(12), month.rem_euclid(12))
        };
        self.move_years(years)?;
        self.date.month = month + 1;
        self.date.day = self.date.day.min(self.date.month_length());
        self.stale.julian_day = true;
        self.stale.seconds = true;
        self.months = 0;
        Ok(())
    }

    /// The Julian Day from the month and day, whatever else was scanned.
    fn refresh_julian_day(&mut self) {
        if self.stale.julian_day {
            self.date.join();
            self.stale.julian_day = false;
        }
    }

    /// C's `ClockCalcRelTime`: months, days, the ordinal month, the weekday and
    /// then the seconds.
    fn move_by_counts(&mut self) -> Result<(), CmdError> {
        let weekday = self.date.weekday;
        loop {
            if self.months != 0 {
                self.add_months()?;
            }
            if self.days != 0 {
                self.refresh_julian_day();
                self.date.julian_day = self.date.julian_day.wrapping_add(self.days);
                self.check_day()?;
                self.stale.date = true;
                self.stale.seconds = true;
                self.days = 0;
            }
            if self.has(seen::ORDINAL_MONTH) {
                self.split_date()?;
                let mut months = self.month_ordinal - self.date.month;
                if self.month_steps > 0 {
                    months += if months <= 0 { 12 } else { 0 };
                    self.month_steps -= 1;
                } else {
                    months = -months - if months <= 0 { 12 } else { 0 };
                    self.month_steps += 1;
                }
                self.move_years(self.month_steps)?;
                self.months = self.months.wrapping_add(months);
                self.seen &= !seen::ORDINAL_MONTH;
                self.stale.julian_day = true;
                self.stale.seconds = true;
                continue;
            }
            if self.has(seen::WEEKDAY) && !self.has(seen::FULL_DATE) {
                self.date.weekday = weekday;
                self.refresh_julian_day();
                self.date.bce = false;
                let weeks = self.day_ordinal - i64::from(self.day_ordinal > 0);
                self.date.julian_day =
                    weekday_on_or_before(weekday, self.date.julian_day.wrapping_add(6))
                        .wrapping_add(weeks.wrapping_mul(7));
                self.check_day()?;
                self.stale.date = true;
                self.stale.seconds = true;
            }
            if self.relative_seconds != 0 && !self.add_seconds(weekday)? {
                continue;
            }
            self.seen &= !seen::RELATIVE;
            return Ok(());
        }
    }

    /// Add the relative seconds, or the days in them, which then are left to
    /// add.
    fn add_seconds(&mut self, weekday: i64) -> Result<bool, CmdError> {
        if !self.zone.is_gmt() {
            // The zone may change its offset on the way.
            self.commit()?;
            self.relative_seconds = 0;
            let local = self
                .seconds
                .checked_add(self.zone.offset_at(self.seconds))
                .ok_or_else(super::overflow)?;
            self.date = Date::of(local.div_euclid(DAY) + EPOCH_JDN);
            self.local = Some(local);
            self.second_of_day = local.rem_euclid(DAY);
            self.date.weekday = weekday;
            return Ok(true);
        }
        let seconds = self.second_of_day.wrapping_add(self.relative_seconds);
        if seconds / DAY == self.second_of_day / DAY {
            return Ok(true);
        }
        self.days = self.days.wrapping_add(seconds.div_euclid(DAY));
        self.second_of_day = 0;
        self.relative_seconds = seconds.rem_euclid(DAY);
        Ok(false)
    }

    /// Start `clock add` from the time of day of the base.
    pub fn for_add(mut self) -> Self {
        self.adding = true;
        self.second_of_day = self.local_time();
        self.second = self.second_of_day;
        self
    }

    pub fn add(&mut self, count: i64, unit: Unit) -> Result<(), CmdError> {
        let is_date = !matches!(unit, Unit::Hours | Unit::Minutes | Unit::Seconds);
        let most = match unit {
            Unit::Hours if self.rules.checked() => MAX_SECONDS / 3600,
            Unit::Minutes if self.rules.checked() => MAX_SECONDS / 60,
            _ if is_date => i64::from(i32::MAX),
            _ => MAX_SECONDS,
        };
        if !(-most..=most).contains(&count) {
            return Err(super::overflow());
        }
        if count == 0 {
            return Ok(());
        }
        // A time that already moved can have moved the date as well.
        if self.has(seen::RELATIVE) || (is_date && self.relative_seconds != 0) {
            self.move_by_counts()?;
        }
        let (counter, scale) = match unit {
            Unit::Years => (&mut self.months, 12),
            Unit::Months => (&mut self.months, 1),
            Unit::Weeks => (&mut self.days, 7),
            Unit::Days | Unit::Weekdays => (&mut self.days, 1),
            Unit::Hours => (&mut self.relative_seconds, 3600),
            Unit::Minutes => (&mut self.relative_seconds, 60),
            Unit::Seconds => (&mut self.relative_seconds, 1),
        };
        let count = if unit == Unit::Weekdays {
            let stored = if self.rules.checked() {
                identity
            } else {
                low_word
            };
            weekdays_offs(self.date.weekday, count, stored)
        } else {
            count
        };
        *counter = self
            .rules
            .relative(i128::from(*counter) + i128::from(count) * scale);
        if is_date {
            self.seen |= seen::RELATIVE;
        }
        Ok(())
    }

    /// The seconds after all that was added.
    pub fn added(mut self) -> Result<i64, CmdError> {
        if self.has(seen::RELATIVE) {
            self.move_by_counts()?;
        }
        self.commit()?;
        if self.rules.checked() && !(-MAX_SECONDS..=MAX_SECONDS).contains(&self.seconds) {
            return Err(super::overflow());
        }
        Ok(self.seconds)
    }
}

#[cfg(test)]
mod tests {
    use TclVersion::{V9_0, V9_1};
    use tcl_platform::{Clock, TimeZone};

    use super::super::zoneinfo::Zoneinfo;
    use super::*;

    /// 2001-09-09 01:46:40, a Sunday.
    const BASE: i64 = 1_000_000_000;

    /// A host without a zone database.
    struct Host;

    impl Clock for Host {
        fn now_secs(&self) -> i64 {
            0
        }

        fn now_millis(&self) -> i128 {
            0
        }

        fn time_zone(&self, _name: &str) -> Option<TimeZone> {
            None
        }
    }

    fn find_zone(name: &str) -> Result<Zone, CmdError> {
        match name {
            ":GMT" => Ok(Zone::gmt()),
            _ => Zone::named(name, &Zoneinfo::of(&Host), V9_0),
        }
    }

    fn info(release: TclVersion) -> DateInfo {
        DateInfo::new(BASE, Zone::gmt(), Limits::default(), release)
    }

    fn free(input: &str, release: TclVersion) -> Result<i64, CmdError> {
        info(release).scan_free(input, &mut find_zone)
    }

    fn formatted(input: &str, format: &str) -> Result<i64, CmdError> {
        scan_format(info(V9_0), input, format, &Catalog::root(), &mut find_zone)
    }

    fn refusal(result: Result<i64, CmdError>) -> (String, String) {
        let (message, code) = result.expect_err("a refused input").into_parts();
        (message, code.unwrap_or_default())
    }

    /// tclsh 9.0.5 and 9.1.0: clock scan <input> -base 1000000000 -gmt 1
    #[test]
    fn free_scan_reads_dates_times_and_relative_counts() {
        for (input, expected) in [
            ("", BASE),
            ("2001-02-03", 981_158_400),
            ("3 Feb 2001 4:05:06", 981_173_106),
            ("Feb 3, 2001 4 pm", 981_216_000),
            ("20010203T040506", 981_173_106),
            ("2/3/99", 918_000_000),
            ("2/3/37", 2_117_232_000),
            ("next 3 months", 1_007_856_000),
            ("last week", 999_388_800),
            ("2 days ago", 999_820_800),
            ("monday", 1_000_080_000),
            ("next monday", 1_000_684_800),
            ("next 2 february", 1_044_748_800),
            ("12:00 EST", 1_000_054_800),
            ("12:00 est dst", 1_000_051_200),
            ("12:00 +0530", 1_000_017_000),
            ("epoch 1 hour", 3600),
            ("1 month 2 days ago", 997_142_400),
            ("stardate 54321.0", 956_793_600),
            ("12:00 (a (nested) one)", 1_000_036_800),
        ] {
            for release in [V9_0, V9_1] {
                let seconds = free(input, release).expect(input);
                assert_eq!(seconds, expected, "{input} in {release:?}");
            }
        }
    }

    #[test]
    fn free_scan_refuses_as_c_does() {
        for (input, message, code) in [
            (
                "02/30/2001",
                "unable to convert input string: invalid day",
                "CLOCK invInpStr day",
            ),
            (
                "25:00",
                "unable to convert input string: invalid time (hour)",
                "CLOCK invInpStr hour",
            ),
            (
                "mon 2001-02-03",
                "unable to convert input string: invalid day of week",
                "CLOCK invInpStr {day of week}",
            ),
            (
                "12:00 13:00",
                "unable to convert date-time string \"12:00 13:00\": \
                 more than one time of day in string",
                "TCL VALUE DATE MULTIPLE",
            ),
            (
                "2001-02-03 x-",
                "unable to convert date-time string \"2001-02-03 x-\": \
                 syntax error (characters 13-13)",
                "TCL VALUE DATE PARSE",
            ),
        ] {
            assert_eq!(
                refusal(free(input, V9_0)),
                (message.to_owned(), code.to_owned()),
                "{input}"
            );
        }
    }

    /// 9.0.5 refuses a number that no C `int` holds; 9.1.0 keeps its low bits.
    #[test]
    fn free_scan_of_a_huge_number_depends_on_the_release() {
        for (input, code, in_9_1) in [
            ("4294967308:00:00", "CLOCK invInpStr hour", 1_000_036_800),
            (
                "9223372036854775807 years",
                "CLOCK invInpStr year",
                968_457_600,
            ),
        ] {
            assert_eq!(refusal(free(input, V9_0)).1, code, "{input}");
            assert_eq!(free(input, V9_1).expect(input), in_9_1, "{input}");
        }
    }

    /// 9.1.0 cuts half an hour off in its table of names.
    #[test]
    fn half_hour_zone_names_lose_the_half_in_9_1() {
        assert_eq!(free("12:00 IST", V9_0).expect("IST"), 1_000_017_000);
        assert_eq!(free("12:00 IST", V9_1).expect("IST"), 1_000_018_800);
    }

    /// tclsh 9.0.5: clock scan <input> -format <format> -base 1000000000 -gmt 1
    #[test]
    fn format_scan_reads_every_kind_of_field() {
        for (input, format, expected) in [
            ("3 Feb 1", "%d %b %y", 981_158_400),
            ("20010203040506", "%Y%m%d%H%M%S", 981_173_106),
            // With too few digits the first number gives way.
            ("123", "%H%M%S", 999_997_323),
            ("2001034", "%Y%j", 981_158_400),
            ("2001-W05-6", "%G-W%V-%u", 981_158_400),
            ("2451944", "%J", 981_158_400),
            ("2451943.5", "%EJ", 981_115_200),
            ("2451943.5", "%Ej", 981_158_400),
            ("12 am", "%I %p", 999_993_600),
            ("4 PM", "%l %p", 1_000_051_200),
            ("981173106", "%s", 981_173_106),
            ("2001-02-03 +0100", "%Y-%m-%d %z", 981_154_800),
            ("2001-02-03 est", "%Y-%m-%d %Z", 981_176_400),
            ("ap", "%b", 986_774_400),
            ("stardate 54321.0", "%Q", 956_793_600),
            ("100 B.C.E.", "%C%y %EE", -93_671_683_200),
        ] {
            assert_eq!(
                formatted(input, format).expect(input),
                expected,
                "{input} as {format}"
            );
        }
    }

    #[test]
    fn format_scan_refuses_as_c_does() {
        for (input, format, code) in [
            ("2001-02-03x", "%Y-%m-%d", "CLOCK badInputString"),
            // March and May both begin so.
            ("ma", "%b", "CLOCK badInputString"),
            ("2001 1999", "%Y %G", "CLOCK invInpStr year"),
            ("24:30", "%H:%M", "CLOCK invInpStr time"),
            ("99999999999999999999", "%s", "CLOCK dateTooLarge"),
        ] {
            assert_eq!(refusal(formatted(input, format)).1, code, "{input}");
        }
    }

    /// C looks past the end of the input where a number has nothing left.
    #[test]
    fn format_scan_of_a_short_input_is_refused() {
        for input in ["", "1", "1 ", "1 2", " 1 2 3"] {
            let code = refusal(formatted(input, "%Y %m %d %H:%M:%S")).1;
            assert_eq!(code, "CLOCK badInputString", "{input:?}");
        }
    }

    /// tclsh 9.0.5: clock add 980812800 <counts> -gmt 1, from Tuesday
    /// 2001-01-30.
    #[test]
    fn weekdays_beyond_an_int_wrap_on_9_1() {
        // tclsh9.1: clock add 951782400 <count> weekdays -gmt 1
        for (count, expected) in [
            (2_147_483_647, -111_324_600_547_200),
            (2_147_483_646, -111_324_600_633_600),
        ] {
            let mut info =
                DateInfo::new(951_782_400, Zone::gmt(), Limits::default(), V9_1).for_add();
            info.add(count, Unit::Weekdays).expect("an int");
            assert_eq!(info.added().expect("in range"), expected, "{count}");
        }
    }

    #[test]
    fn added_months_stop_at_the_end_of_a_month() {
        let added = |counts: &[(i64, Unit)]| {
            let mut info =
                DateInfo::new(980_812_800, Zone::gmt(), Limits::default(), V9_0).for_add();
            for (count, unit) in counts {
                info.add(*count, *unit)?;
            }
            info.added()
        };
        for (counts, expected) in [
            (&[(1, Unit::Months)][..], 983_318_400),
            (&[(1, Unit::Weekdays)], 980_899_200),
            (&[(-6, Unit::Weekdays)], 980_121_600),
            (&[(1, Unit::Months), (1, Unit::Days)], 983_404_800),
            (&[(12, Unit::Months), (-1, Unit::Days)], 1_012_262_400),
        ] {
            assert_eq!(added(counts).expect("a date"), expected, "{counts:?}");
        }
        assert_eq!(
            refusal(added(&[(5_000_000_000, Unit::Days)])).0,
            "integer value too large to represent"
        );
    }
}

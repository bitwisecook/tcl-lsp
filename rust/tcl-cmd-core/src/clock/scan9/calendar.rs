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

//! Tcl 9's `TclDateFields` calendar (`tclClock.c`): a wide Julian day, the
//! Julian calendar before the changeover, and C's `int` year arithmetic.
//!
//! The 8.6 worker calendar in `date_fields` keeps an `int` Julian day and
//! refuses what overflows it; Tcl 9 widened the day so that every `-base`
//! within `TCL_MIN_SECONDS..=TCL_MAX_SECONDS` has fields, and its day-of-year
//! conversion truncates where the month-day one floors.

pub(super) const GREGORIAN_CHANGE_DATE: i64 = 2_361_222;
pub(super) const SECONDS_PER_DAY: i64 = 86_400;
/// `-JULIAN_SEC_POSIX_EPOCH`: local seconds at Julian day 0.
pub(super) const JULIAN_DAY_ZERO_SECONDS: i64 = -210_866_803_200;

const JDAY_1_JAN_1_CE_GREGORIAN: i64 = 1_721_426;
const JDAY_1_JAN_1_CE_JULIAN: i64 = 1_721_424;
const FOUR_CENTURIES: i64 = 146_097;
const ONE_CENTURY_GREGORIAN: i64 = 36_524;
const FOUR_YEARS: i64 = 1_461;
const ONE_YEAR: i64 = 365;

pub(super) const DAYS_IN_MONTH: [[i32; 12]; 2] = [
    [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31],
    [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31],
];
pub(super) const DAYS_IN_PRIOR_MONTHS: [[i32; 13]; 2] = [
    [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365],
    [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335, 366],
];

/// C's `TclDateFields`, less the zone name.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct DateFields {
    pub seconds: i64,
    pub local_seconds: i64,
    pub julian_day: i64,
    pub year: i32,
    pub day_of_year: i32,
    pub month: i32,
    pub day_of_month: i32,
    pub iso8601_year: i32,
    pub iso8601_week: i32,
    /// Monday 1 to Sunday 7.
    pub day_of_week: i32,
    pub hour: i32,
    pub minutes: i32,
    pub second_of_min: i64,
    pub second_of_day: i64,
    /// `CLF_BCE`.
    pub bce: bool,
    /// `CLF_BGREG`: the Julian day falls before the changeover.
    pub before_gregorian: bool,
}

impl DateFields {
    /// `ClockGetDateFields` after the zone conversion: the calendar fields of
    /// `local_seconds`.
    pub fn from_local(seconds: i64, local_seconds: i64) -> Self {
        let (julian_day, second_of_day) = julian_day_and_second(local_seconds);
        let mut fields = Self {
            seconds,
            local_seconds,
            julian_day,
            second_of_day,
            ..Self::default()
        };
        fields.era_year_day(GREGORIAN_CHANGE_DATE);
        fields.month_day();
        fields.year_week_day(GREGORIAN_CHANGE_DATE);
        fields
    }

    /// The civil year as an astronomical year number (1 BCE is 0).
    fn absolute_year(&self) -> i32 {
        if self.bce {
            1_i32.wrapping_sub(self.year)
        } else {
            self.year
        }
    }

    /// `TclIsGregorianLeapYear`.
    pub fn is_leap(&self) -> bool {
        let year = i64::from(self.absolute_year());
        if year % 4 != 0 {
            false
        } else if self.before_gregorian {
            true
        } else {
            year % 400 == 0 || year % 100 != 0
        }
    }

    /// `GetGregorianEraYearDay`.
    pub fn era_year_day(&mut self, changeover: i64) {
        let jday = self.julian_day;
        let mut year: i32 = 1;
        let mut day;
        if jday >= changeover {
            self.before_gregorian = false;
            day = jday.wrapping_sub(JDAY_1_JAN_1_CE_GREGORIAN);
            let mut n = (day / FOUR_CENTURIES) as i32;
            day %= FOUR_CENTURIES;
            if day < 0 {
                day += FOUR_CENTURIES;
                n = n.wrapping_sub(1);
            }
            year = year.wrapping_add(n.wrapping_mul(400));
            let mut n = (day / ONE_CENTURY_GREGORIAN) as i32;
            day %= ONE_CENTURY_GREGORIAN;
            if n > 3 {
                n = 3;
                day += ONE_CENTURY_GREGORIAN;
            }
            year = year.wrapping_add(n * 100);
        } else {
            self.before_gregorian = true;
            day = jday.wrapping_sub(JDAY_1_JAN_1_CE_JULIAN);
        }
        let mut n = (day / FOUR_YEARS) as i32;
        day %= FOUR_YEARS;
        if day < 0 {
            day += FOUR_YEARS;
            n = n.wrapping_sub(1);
        }
        year = year.wrapping_add(n.wrapping_mul(4));
        let mut n = (day / ONE_YEAR) as i32;
        day %= ONE_YEAR;
        if n > 3 {
            n = 3;
            day += 365;
        }
        year = year.wrapping_add(n);
        if year <= 0 {
            self.bce = true;
            self.year = 1_i32.wrapping_sub(year);
        } else {
            self.bce = false;
            self.year = year;
        }
        self.day_of_year = day as i32 + 1;
    }

    /// `GetMonthDay`.
    pub fn month_day(&mut self) {
        let day = self.day_of_year;
        let prior = &DAYS_IN_PRIOR_MONTHS[usize::from(self.is_leap())];
        let mut month = (day.wrapping_mul(12) / prior[12]).clamp(0, 12);
        let prior_to = |month: i32| prior[month as usize];
        loop {
            if day > prior_to(month) {
                if month >= 11 || day <= prior_to(month + 1) {
                    break;
                }
                month += 1;
            } else {
                if month == 0 {
                    break;
                }
                month -= 1;
            }
        }
        self.month = month + 1;
        self.day_of_month = day - prior_to(month);
    }

    /// `GetYearWeekDay`.
    pub fn year_week_day(&mut self, changeover: i64) {
        let mut temp = Self {
            julian_day: self.julian_day.wrapping_sub(3),
            ..Self::default()
        };
        temp.era_year_day(changeover);
        temp.iso8601_year = if temp.bce {
            temp.year.wrapping_sub(1)
        } else {
            temp.year.wrapping_add(1)
        };
        temp.iso8601_week = 1;
        temp.day_of_week = 1;
        temp.julian_day_from_year_week_day(changeover);
        if self.julian_day < temp.julian_day {
            temp.iso8601_year = if temp.bce {
                temp.iso8601_year.wrapping_add(1)
            } else {
                temp.iso8601_year.wrapping_sub(1)
            };
            temp.julian_day_from_year_week_day(changeover);
        }
        self.iso8601_year = temp.iso8601_year;
        let day_of_fiscal_year = self.julian_day.wrapping_sub(temp.julian_day) as i32;
        self.iso8601_week = day_of_fiscal_year / 7 + 1;
        self.day_of_week = day_of_fiscal_year.wrapping_add(1) % 7;
        if self.day_of_week < 1 {
            self.day_of_week += 7;
        }
    }

    /// `GetJulianDayFromEraYearWeekDay`.
    pub fn julian_day_from_year_week_day(&mut self, changeover: i64) {
        let mut first_week = Self {
            bce: self.bce,
            year: self.iso8601_year,
            month: 1,
            day_of_month: 4,
            ..Self::default()
        };
        first_week.julian_day_from_year_month_day(changeover);
        let first_monday = weekday_on_or_before(1, first_week.julian_day);
        self.julian_day = first_monday
            .wrapping_add(i64::from(self.iso8601_week.wrapping_sub(1).wrapping_mul(7)))
            .wrapping_add(i64::from(self.day_of_week))
            .wrapping_sub(1);
        self.before_gregorian = self.julian_day < changeover;
    }

    /// `GetJulianDayFromEraYearMonthDay`.
    pub fn julian_day_from_year_month_day(&mut self, changeover: i64) {
        let mut year = self.absolute_year();
        let mm1 = self.month.wrapping_sub(1);
        let mut q = mm1 / 12;
        let mut r = mm1 % 12;
        if r < 0 {
            r += 12;
            q -= 1;
        }
        year = year.wrapping_add(q);
        let month = (r + 1) as usize;
        let ym1 = i64::from(year.wrapping_sub(1));
        self.before_gregorian = false;
        if year < 1 {
            self.bce = true;
            self.year = 1_i32.wrapping_sub(year);
        } else {
            self.bce = false;
            self.year = year;
        }
        // C truncates the negative quarter through `unsigned int` (Tcl bug
        // da340d4f32) before flooring it.
        let mut ym1o4 = if ym1 >= 0 {
            ym1 / 4
        } else {
            -i64::from(((ym1.wrapping_neg() as u32) / 4).cast_signed())
        };
        if ym1 % 4 < 0 {
            ym1o4 -= 1;
        }
        let mut ym1o100 = ym1 / 100;
        if ym1 % 100 < 0 {
            ym1o100 -= 1;
        }
        let mut ym1o400 = ym1 / 400;
        if ym1 % 400 < 0 {
            ym1o400 -= 1;
        }
        let day = i64::from(self.day_of_month);
        self.julian_day = JDAY_1_JAN_1_CE_GREGORIAN - 1
            + day
            + i64::from(DAYS_IN_PRIOR_MONTHS[usize::from(self.is_leap())][month - 1])
            + ONE_YEAR * ym1
            + ym1o4
            - ym1o100
            + ym1o400;
        if self.julian_day < changeover {
            self.before_gregorian = true;
            self.julian_day = JDAY_1_JAN_1_CE_JULIAN - 1
                + day
                + i64::from(DAYS_IN_PRIOR_MONTHS[usize::from(year % 4 == 0)][month - 1])
                + ONE_YEAR * ym1
                + ym1o4;
        }
    }

    /// `TclGetJulianDayFromEraYearDay`, whose quotients truncate.
    pub fn julian_day_from_year_day(&mut self, changeover: i64) {
        let ym1 = i64::from(self.absolute_year()) - 1;
        let day = i64::from(self.day_of_year);
        self.before_gregorian = false;
        self.julian_day =
            JDAY_1_JAN_1_CE_GREGORIAN - 1 + day + ONE_YEAR * ym1 + ym1 / 4 - ym1 / 100 + ym1 / 400;
        if self.julian_day < changeover {
            self.before_gregorian = true;
            self.julian_day = JDAY_1_JAN_1_CE_JULIAN - 1 + day + ONE_YEAR * ym1 + ym1 / 4;
        }
    }
}

/// `WeekdayOnOrBefore`.
fn weekday_on_or_before(day_of_week: i32, julian_day: i64) -> i64 {
    let mut k = (day_of_week + 6) % 7;
    if k < 0 {
        k += 7;
    }
    julian_day.wrapping_sub(julian_day.wrapping_sub(i64::from(k)) % 7)
}

/// `ClockExtractJDAndSODFromSeconds`.
pub(super) fn julian_day_and_second(local_seconds: i64) -> (i64, i64) {
    let mut jd = local_seconds.wrapping_sub(JULIAN_DAY_ZERO_SECONDS);
    let mut sod;
    if jd >= SECONDS_PER_DAY || jd <= -SECONDS_PER_DAY {
        jd /= SECONDS_PER_DAY;
        sod = local_seconds % SECONDS_PER_DAY;
    } else {
        sod = jd;
        jd = 0;
    }
    if sod < 0 {
        sod += SECONDS_PER_DAY;
        if jd <= 0 {
            jd -= 1;
        }
    }
    (jd, sod)
}

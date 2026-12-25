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

//! Tcl 9.x free-form `clock scan`: C's `ClockFreeScan` (`tclClock.c`) over
//! the bison parser generated from `tclGetDate.y` (`tclDate.c`).
//!
//! The LALR tables are bison's, so a syntax error reports the same token
//! span C does. C's `int` fields wrap as C does on this platform, and the
//! calendar is the 9.x one: wide Julian days with the 1582 changeover, which
//! the 8.6 helpers in `date_fields` cannot hold.

use tcl_syntax::value::ValueOps;

use super::{OPTIONS, Zone};
use crate::error::CmdError;

const LOCALSEC: u32 = 1 << 2;
const TIME: u32 = 1 << 4;
const ZONE: u32 = 1 << 5;
const DAYOFMONTH: u32 = 1 << 7;
const MONTH: u32 = 1 << 9;
const YEAR: u32 = 1 << 10;
const DAYOFWEEK: u32 = 1 << 11;
const HAVEDATE: u32 = DAYOFMONTH | MONTH | YEAR;
const RELCONV: u32 = 1 << 17;
const ORDINALMONTH: u32 = 1 << 18;
const TREK: u32 = 1 << 19;
const ASSEMBLE_DATE: u32 = 1 << 28;
const ASSEMBLE_JULIANDAY: u32 = 1 << 29;
const ASSEMBLE_SECONDS: u32 = 1 << 30;

const SECONDS_PER_DAY: i64 = 86_400;
const JULIAN_SEC_POSIX_EPOCH: i64 = 2_440_588 * SECONDS_PER_DAY;
const GREGORIAN_CHANGE_DATE: i64 = 2_361_222;
const JDAY_1_JAN_1_CE_JULIAN: i64 = 1_721_424;
const JDAY_1_JAN_1_CE_GREGORIAN: i64 = 1_721_426;
const TCL_INV_SECONDS: i64 = -0x00F0_0000_0000_0000 - 1;
const YEAR_OF_CENTURY_SWITCH: i32 = 38;
const CURRENT_YEAR_CENTURY: i32 = 2000;

/// The bound on a relative count where the release checks ranges.
const REL_MAX: i64 = 1 << 60;
/// The days whose seconds a `clock` value can hold.
const JULIAN_DAYS: std::ops::RangeInclusive<i64> = 2_440_588 - super::MAX_SECONDS / SECONDS_PER_DAY
    ..=2_440_588 + super::MAX_SECONDS / SECONDS_PER_DAY;

const HATH: [[i32; 12]; 2] = [
    [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31],
    [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31],
];
const DAYS_IN_PRIOR_MONTHS: [[i32; 13]; 2] = [
    [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365],
    [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335, 366],
];

/// The options `ClockParseFmtScnArgs` resolved for a free-form scan.
pub(super) struct FreeScanOptions<'a> {
    pub base: i64,
    pub zone: &'a Zone,
    /// The zone is C's shared `GMT` literal (`-gmt 1` or `-timezone GMT`).
    pub gmt: bool,
    pub validate: bool,
    /// The release keeps numbers too large for a field out of range and knows
    /// the half-hour zones (9.0.5).
    pub exact: bool,
}

/// Whether `rest` (the `clock scan` words after the input) names `-locale`,
/// which the legacy grammar refuses.
pub(super) fn names_locale<O: ValueOps>(ops: &mut O, rest: &[O::Value]) -> Result<bool, CmdError> {
    for word in rest.iter().skip(1).step_by(2) {
        if matches!(
            OPTIONS.index_of_cmd(ops.try_as_str(word)?.as_bytes()),
            Ok(3)
        ) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `clock scan input` without `-format`: C's `ClockScanObjCmd` free branch,
/// `ClockScanCommit` and the closing `ClockValidDate`.
pub(super) fn scan(input: &str, opts: &FreeScanOptions<'_>, locale: bool) -> Result<i64, CmdError> {
    if locale {
        return Err(CmdError::with_error_code(
            "legacy [clock scan] does not support -locale",
            "CLOCK flagWithLegacyFormat",
        ));
    }
    let tz = if opts.gmt {
        Tz::Gmt
    } else {
        Tz::Named(opts.zone)
    };
    let mut date = Date {
        seconds: opts.base,
        ..Date::default()
    };
    date.fill_from_seconds(tz);
    date.hour = 0;
    date.minutes = 0;
    date.second_of_min = 0;
    date.second_of_day = 0;
    let mut scan = Scan {
        info: Info::new(input.as_bytes(), date, opts.exact),
        tz,
        validate_s1: opts.validate,
        validate_s2: opts.validate,
    };
    if let Err(failure) = scan.info.parse() {
        let (message, code) = failure.report(&scan.info);
        return Err(CmdError::with_error_code(
            format!("unable to convert date-time string \"{input}\": {message}"),
            code,
        ));
    }
    scan.free_scan()?;
    scan.commit()?;
    if scan.validate_s2 {
        scan.valid_date(false)?;
    }
    Ok(scan.info.date.seconds)
}

/// A zone as the scan uses it: C's `GMT` literal short-circuits conversion.
#[derive(Clone, Copy)]
enum Tz<'a> {
    Gmt,
    Fixed(i32),
    Named(&'a Zone),
}

impl Tz<'_> {
    fn offset_at(self, utc: i64) -> i32 {
        match self {
            Tz::Gmt => 0,
            Tz::Fixed(offset) => offset,
            Tz::Named(zone) => zone.offset_at(utc),
        }
    }
}

/// C's `TclDateFields`, with `CLF_BCE` and `CLF_BGREG` as booleans.
#[derive(Clone, Copy, Default)]
struct Date {
    seconds: i64,
    local_seconds: i64,
    julian_day: i64,
    year: i32,
    day_of_year: i32,
    month: i32,
    day_of_month: i32,
    iso_year: i32,
    iso_week: i32,
    day_of_week: i32,
    hour: i32,
    minutes: i32,
    second_of_min: i64,
    second_of_day: i64,
    bce: bool,
    bgreg: bool,
}

impl Date {
    /// `TclIsGregorianLeapYear`.
    fn is_leap(&self) -> bool {
        let mut year = i64::from(self.year);
        if self.bce {
            year = 1 - year;
        }
        year % 4 == 0 && (self.bgreg || year % 400 == 0 || year % 100 != 0)
    }

    /// `ClockGetDateFields`: local time and calendar fields of `seconds`.
    fn fill_from_seconds(&mut self, tz: Tz<'_>) {
        let offset = tz.offset_at(self.seconds);
        self.local_seconds = self.seconds.wrapping_add(i64::from(offset));
        let (julian_day, second_of_day) = julian_day_and_second(self.local_seconds);
        self.julian_day = julian_day;
        self.second_of_day = second_of_day;
        self.era_year_day();
        self.month_day();
        self.year_week_day();
    }

    /// `GetGregorianEraYearDay`.
    fn era_year_day(&mut self) {
        let jday = self.julian_day;
        let mut year: i32 = 1;
        let mut day;
        if jday >= GREGORIAN_CHANGE_DATE {
            self.bgreg = false;
            day = jday.wrapping_sub(JDAY_1_JAN_1_CE_GREGORIAN);
            let mut n = (day / 146_097) as i32;
            day %= 146_097;
            if day < 0 {
                day += 146_097;
                n = n.wrapping_sub(1);
            }
            year = year.wrapping_add(n.wrapping_mul(400));
            let mut n = (day / 36_524) as i32;
            day %= 36_524;
            if n > 3 {
                n = 3;
                day += 36_524;
            }
            year = year.wrapping_add(100 * n);
        } else {
            self.bgreg = true;
            day = jday.wrapping_sub(JDAY_1_JAN_1_CE_JULIAN);
        }
        let mut n = (day / 1461) as i32;
        day %= 1461;
        if day < 0 {
            day += 1461;
            n = n.wrapping_sub(1);
        }
        year = year.wrapping_add(n.wrapping_mul(4));
        let mut n = (day / 365) as i32;
        day %= 365;
        if n > 3 {
            n = 3;
            day += 365;
        }
        year = year.wrapping_add(n);
        self.bce = year <= 0;
        self.year = if self.bce {
            1_i32.wrapping_sub(year)
        } else {
            year
        };
        self.day_of_year = day as i32 + 1;
    }

    /// `GetMonthDay`.
    fn month_day(&mut self) {
        let day = self.day_of_year;
        let dipm = &DAYS_IN_PRIOR_MONTHS[usize::from(self.is_leap())];
        let mut month = (day.wrapping_mul(12) / dipm[12]).clamp(0, 11) as usize;
        loop {
            if day > dipm[month] {
                if month >= 11 || day <= dipm[month + 1] {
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
        self.month = i32::try_from(month).map_or(0, |month| month + 1);
        self.day_of_month = day - dipm[month];
    }

    /// `GetJulianDayFromEraYearMonthDay`.
    fn julian_day_from_month_day(&mut self) {
        let mut year = if self.bce {
            1_i32.wrapping_sub(self.year)
        } else {
            self.year
        };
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
        self.bgreg = false;
        self.bce = year < 1;
        self.year = if self.bce {
            1_i32.wrapping_sub(year)
        } else {
            year
        };
        let mut ym1o4 = if ym1 >= 0 {
            ym1 / 4
        } else {
            -i64::from(((-ym1) as u32 / 4).cast_signed())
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
            + 365 * ym1
            + ym1o4
            - ym1o100
            + ym1o400;
        if self.julian_day < GREGORIAN_CHANGE_DATE {
            self.bgreg = true;
            self.julian_day = JDAY_1_JAN_1_CE_JULIAN - 1
                + day
                + i64::from(DAYS_IN_PRIOR_MONTHS[usize::from(year % 4 == 0)][month - 1])
                + 365 * ym1
                + ym1o4;
        }
    }

    /// Add to the astronomical year (1 BCE is 0), as `SetAstroYear` does.
    fn add_years(&mut self, years: i64) -> Result<(), CmdError> {
        let year = i64::from(self.year);
        let year = if self.bce { 1 - year } else { year } + years;
        self.bce = year < 1;
        self.year =
            i32::try_from(if self.bce { 1 - year } else { year }).map_err(|_| invalid_year())?;
        Ok(())
    }

    /// `GetJulianDayFromEraYearWeekDay`.
    fn julian_day_from_week_day(&mut self) {
        let mut first_week = Date {
            bce: self.bce,
            year: self.iso_year,
            month: 1,
            day_of_month: 4,
            ..Date::default()
        };
        first_week.julian_day_from_month_day();
        let first_monday = weekday_on_or_before(1, first_week.julian_day);
        let offset = 7_i32
            .wrapping_mul(self.iso_week.wrapping_sub(1))
            .wrapping_add(self.day_of_week)
            .wrapping_sub(1);
        self.julian_day = first_monday.wrapping_add(i64::from(offset));
        self.bgreg = self.julian_day < GREGORIAN_CHANGE_DATE;
    }

    /// `GetYearWeekDay`.
    fn year_week_day(&mut self) {
        let mut temp = Date {
            julian_day: self.julian_day.wrapping_sub(3),
            ..Date::default()
        };
        temp.era_year_day();
        temp.iso_year = if temp.bce {
            temp.year.wrapping_sub(1)
        } else {
            temp.year.wrapping_add(1)
        };
        temp.iso_week = 1;
        temp.day_of_week = 1;
        temp.julian_day_from_week_day();
        if self.julian_day < temp.julian_day {
            temp.iso_year = if temp.bce {
                temp.iso_year.wrapping_add(1)
            } else {
                temp.iso_year.wrapping_sub(1)
            };
            temp.julian_day_from_week_day();
        }
        self.iso_year = temp.iso_year;
        let day_of_fiscal_year = self.julian_day.wrapping_sub(temp.julian_day) as i32;
        self.iso_week = day_of_fiscal_year / 7 + 1;
        self.day_of_week = day_of_fiscal_year.wrapping_add(1) % 7;
        if self.day_of_week < 1 {
            self.day_of_week += 7;
        }
    }

    /// `ConvertLocalToUTC` (and `ConvertLocalToUTCUsingTable`): iterate the
    /// offset until one repeats; a local time the result does not read back
    /// lies in a gap and is marked invalid.
    fn local_to_utc(&mut self, tz: Tz<'_>) {
        if let Tz::Gmt = tz {
            self.seconds = self.local_seconds;
            return;
        }
        let mut have: Vec<i32> = Vec::with_capacity(8);
        let mut seconds = self.local_seconds;
        let offset = loop {
            let offset = tz.offset_at(seconds);
            if have.contains(&offset) {
                break offset;
            }
            have.push(offset);
            seconds = self.local_seconds.wrapping_sub(i64::from(offset));
        };
        self.seconds = self.local_seconds.wrapping_sub(i64::from(offset));
        if tz.offset_at(self.seconds) != offset {
            self.local_seconds = TCL_INV_SECONDS;
        }
    }
}

/// `ClockExtractJDAndSODFromSeconds`.
fn julian_day_and_second(local: i64) -> (i64, i64) {
    let mut jd = local.wrapping_add(JULIAN_SEC_POSIX_EPOCH);
    let mut sod;
    if jd >= SECONDS_PER_DAY || jd <= -SECONDS_PER_DAY {
        jd /= SECONDS_PER_DAY;
        sod = local % SECONDS_PER_DAY;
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

/// `WeekdayOnOrBefore`.
fn weekday_on_or_before(day_of_week: i32, julian_day: i64) -> i64 {
    let mut k = day_of_week.wrapping_add(6) % 7;
    if k < 0 {
        k += 7;
    }
    julian_day.wrapping_sub(julian_day.wrapping_sub(i64::from(k)) % 7)
}

/// `TclToSeconds`.
fn to_seconds(hours: i32, minutes: i32, seconds: i64, meridian: i64) -> i64 {
    let hours = i64::from(hours);
    let hours = match meridian {
        MER_AM => hours / 24 * 24 + hours % 12,
        MER_PM => hours / 24 * 24 + hours % 12 + 12,
        _ => hours,
    };
    (hours * 60 + i64::from(minutes)) * 60 + i64::from(seconds as i32)
}

/// The fixed offset C's `TclClockSetupTimeZone` reads back from
/// `ClockFormatNumericTimeZone`'s `±hhmm[ss]`, whose hour field keeps only
/// its first two digits when it has more.
fn numeric_zone_offset(z: i32) -> i32 {
    let sign = if z < 0 { -1 } else { 1 };
    let z = i64::from(z).abs();
    let hours = format!("{:02}", z / 3600);
    let hh: i64 = hours[..2].parse().unwrap_or(0);
    let mm = (z % 3600) / 60;
    let ss = z % 60;
    (sign * ((hh * 60 + mm) * 60 + ss)) as i32
}

struct Scan<'a> {
    info: Info<'a>,
    tz: Tz<'a>,
    validate_s1: bool,
    validate_s2: bool,
}

impl Scan<'_> {
    /// `ClockFreeScan` after the parse.
    fn free_scan(&mut self) -> Result<(), CmdError> {
        let info = &mut self.info;
        if info.exact && i32::try_from(info.year).is_err() {
            return Err(invalid_year());
        }
        if info.flags & YEAR != 0 {
            if info.date.year < 100 {
                if info.date.year >= YEAR_OF_CENTURY_SWITCH {
                    info.date.year -= 100;
                }
                info.date.year = info.date.year.wrapping_add(CURRENT_YEAR_CENTURY);
            }
            info.date.bce = false;
            info.flags |= ASSEMBLE_JULIANDAY | ASSEMBLE_SECONDS;
        }
        if info.flags & ZONE != 0 {
            self.tz = if info.timezone != 0 || info.dst_mode == DST_ON {
                let min_east = info.timezone.wrapping_neg();
                let dst = 1 - info.dst_mode;
                let z = min_east
                    .wrapping_mul(60)
                    .wrapping_add(dst.wrapping_mul(3600));
                Tz::Fixed(numeric_zone_offset(z))
            } else {
                Tz::Gmt
            };
            info.flags |= ASSEMBLE_SECONDS;
        }
        if self.validate_s1 || self.validate_s2 {
            self.valid_date(true)?;
        }
        let info = &mut self.info;
        let date = &mut info.date;
        if info.flags & (TIME | HAVEDATE) == HAVEDATE {
            date.second_of_day = 0;
            info.flags |= ASSEMBLE_SECONDS;
        } else if info.flags & TIME != 0 {
            let seconds = to_seconds(date.hour, date.minutes, date.second_of_min, info.meridian);
            date.second_of_day = if info.exact {
                seconds
            } else {
                i64::from(seconds as i32)
            };
            info.flags |= ASSEMBLE_SECONDS;
        } else if info.flags & (DAYOFWEEK | HAVEDATE) == DAYOFWEEK
            || info.flags & ORDINALMONTH != 0
            || (info.flags & RELCONV != 0 && (info.rel_month != 0 || info.rel_day != 0))
        {
            date.second_of_day = 0;
            info.flags |= ASSEMBLE_SECONDS;
        } else {
            date.second_of_day = date.local_seconds.rem_euclid(SECONDS_PER_DAY);
        }
        if info.flags & RELCONV != 0 {
            self.relative_time()?;
        }
        Ok(())
    }

    /// `ClockAssembleJulianDay`.
    fn assemble_julian_day(&mut self) {
        self.info.date.julian_day_from_month_day();
        self.info.flags |= ASSEMBLE_SECONDS;
    }

    /// `ClockScanCommit`.
    fn commit(&mut self) -> Result<(), CmdError> {
        if self.validate_s1 && self.info.flags & (ASSEMBLE_SECONDS | LOCALSEC) != 0 {
            self.valid_date(true)?;
        }
        if self.info.flags & ASSEMBLE_JULIANDAY != 0 {
            self.assemble_julian_day();
            self.info.flags &= !ASSEMBLE_JULIANDAY;
        }
        let flags = self.info.flags;
        let date = &mut self.info.date;
        if date.second_of_day >= SECONDS_PER_DAY {
            date.julian_day = date
                .julian_day
                .wrapping_add(date.second_of_day / SECONDS_PER_DAY);
            date.second_of_day %= SECONDS_PER_DAY;
        }
        if flags & ASSEMBLE_SECONDS != 0 {
            date.local_seconds = (-210_866_803_200_i64)
                .wrapping_add(SECONDS_PER_DAY.wrapping_mul(date.julian_day))
                .wrapping_add(date.second_of_day);
        }
        if flags & (ASSEMBLE_SECONDS | LOCALSEC) != 0 {
            date.local_to_utc(self.tz);
        }
        date.seconds = date.seconds.wrapping_add(self.info.rel_seconds);
        Ok(())
    }

    /// `ClockValidDate`: stage 1 (the scanned fields) when `first`, else
    /// stage 2 (the converted time and the day of the week).
    fn valid_date(&mut self, first: bool) -> Result<(), CmdError> {
        if first {
            if !self.validate_s1 {
                return Ok(());
            }
            self.validate_s1 = false;
            return self.valid_fields();
        }
        self.validate_s2 = false;
        let info = &self.info;
        if info.flags & TIME != 0 && info.date.local_seconds == TCL_INV_SECONDS {
            return Err(invalid(
                "invalid time (does not exist in this time-zone)",
                "out-of-time",
            ));
        }
        if info.flags & DAYOFWEEK != 0 {
            let mut temp = info.date;
            temp.year_week_day();
            if temp.day_of_week != info.date.day_of_week {
                return Err(invalid("invalid day of week", "day of week"));
            }
        }
        Ok(())
    }

    fn valid_fields(&mut self) -> Result<(), CmdError> {
        let flags = self.info.flags;
        if flags & MONTH != 0 && !(1..=12).contains(&self.info.date.month) {
            return Err(invalid("invalid month", "month"));
        }
        if flags & ASSEMBLE_JULIANDAY != 0 {
            self.assemble_julian_day();
            self.info.flags &= !ASSEMBLE_JULIANDAY;
        }
        let info = &mut self.info;
        let date = &mut info.date;
        if flags & (DAYOFMONTH | DAYOFWEEK) != 0 {
            if !(1..=31).contains(&date.day_of_month) {
                return Err(invalid("invalid day", "day"));
            }
            if flags & MONTH != 0 {
                let lengths = &HATH[usize::from(date.is_leap())];
                if date.day_of_month > lengths[(date.month - 1) as usize] {
                    return Err(invalid("invalid day", "day"));
                }
            }
        }
        if flags & TIME != 0 {
            let max = if info.meridian == MER_24 { 23 } else { 12 };
            if date.hour < 0 || date.hour > max {
                if info.meridian == MER_24 && date.hour == 24 {
                    if date.minutes != 0 || date.second_of_min != 0 {
                        return Err(invalid("invalid time", "time"));
                    }
                    if flags & DAYOFWEEK != 0 {
                        date.day_of_week = date.day_of_week.wrapping_add(1);
                        if date.day_of_week > 7 {
                            date.day_of_week = 1;
                        }
                    }
                } else {
                    return Err(invalid("invalid time (hour)", "hour"));
                }
            }
            if !(0..=59).contains(&date.minutes) {
                return Err(invalid("invalid time (minutes)", "minutes"));
            }
            if !(0..=59).contains(&date.second_of_min) || date.second_of_day <= -1 {
                return Err(invalid("invalid time", "seconds"));
            }
        }
        Ok(())
    }

    /// Re-derive the calendar fields after the Julian day moved.
    fn assemble_date(&mut self) {
        if self.info.flags & ASSEMBLE_DATE != 0 {
            let date = &mut self.info.date;
            date.era_year_day();
            date.month_day();
            date.year_week_day();
            self.info.flags &= !ASSEMBLE_DATE;
        }
    }

    /// The month an ordinal (`next june`) names, as relative months.
    fn ordinal_month(&mut self) -> Result<(), CmdError> {
        self.assemble_date();
        let info = &mut self.info;
        let month_diff;
        if info.month_ordinal_incr > 0 {
            let diff = info.month_ordinal.wrapping_sub(info.date.month);
            month_diff = if diff <= 0 { diff + 12 } else { diff };
            info.month_ordinal_incr -= 1;
        } else {
            let diff = info.date.month.wrapping_sub(info.month_ordinal);
            month_diff = if diff >= 0 { diff - 12 } else { diff };
            info.month_ordinal_incr = info.month_ordinal_incr.wrapping_add(1);
        }
        if info.exact {
            info.date.add_years(i64::from(info.month_ordinal_incr))?;
        } else {
            info.date.year = info.date.year.wrapping_add(info.month_ordinal_incr);
        }
        info.rel_month = info.rel_month.wrapping_add(i64::from(month_diff));
        info.flags &= !ORDINALMONTH;
        info.flags |= ASSEMBLE_JULIANDAY | ASSEMBLE_SECONDS;
        Ok(())
    }

    /// `ClockCalcRelTime`.
    fn relative_time(&mut self) -> Result<(), CmdError> {
        let prev_day_of_week = self.info.date.day_of_week;
        loop {
            if self.info.rel_month != 0 {
                self.assemble_date();
                if self.info.exact {
                    let months = i64::from(self.info.date.month) - 1 + self.info.rel_month % 12;
                    let years = self.info.rel_month / 12 + months.div_euclid(12);
                    self.info.date.add_years(years)?;
                    self.info.date.month = months.rem_euclid(12) as i32 + 1;
                } else {
                    self.info.add_months_truncated();
                }
                let info = &mut self.info;
                let date = &mut info.date;
                let h = HATH[usize::from(date.is_leap())][date.month as usize - 1];
                if date.day_of_month > h {
                    date.day_of_month = h;
                }
                info.flags |= ASSEMBLE_JULIANDAY | ASSEMBLE_SECONDS;
                info.rel_month = 0;
            }
            if self.info.rel_day != 0 {
                if self.info.flags & ASSEMBLE_JULIANDAY != 0 {
                    self.info.date.julian_day_from_month_day();
                    self.info.flags &= !ASSEMBLE_JULIANDAY;
                }
                let info = &mut self.info;
                info.date.julian_day = info.date.julian_day.wrapping_add(info.rel_day);
                info.check_julian_day()?;
                info.flags |= ASSEMBLE_DATE | ASSEMBLE_SECONDS;
                info.rel_day = 0;
            }
            if self.info.flags & ORDINALMONTH != 0 {
                self.ordinal_month()?;
                continue;
            }
            if self.info.flags & (DAYOFWEEK | HAVEDATE) == DAYOFWEEK {
                self.info.date.day_of_week = prev_day_of_week;
                if self.info.flags & ASSEMBLE_JULIANDAY != 0 {
                    self.info.date.julian_day_from_month_day();
                    self.info.flags &= !ASSEMBLE_JULIANDAY;
                }
                let info = &mut self.info;
                let date = &mut info.date;
                date.bce = false;
                date.julian_day =
                    weekday_on_or_before(date.day_of_week, date.julian_day.wrapping_add(6))
                        .wrapping_add(if info.exact {
                            7_i64.wrapping_mul(info.day_ordinal)
                        } else {
                            i64::from(7_i32.wrapping_mul(info.day_ordinal as i32))
                        });
                if info.day_ordinal > 0 {
                    date.julian_day = date.julian_day.wrapping_sub(7);
                }
                info.check_julian_day()?;
                info.flags |= ASSEMBLE_DATE | ASSEMBLE_SECONDS;
            }
            if self.info.rel_seconds != 0 {
                if let Tz::Gmt = self.tz {
                    let date = &mut self.info.date;
                    let new_secs = date.second_of_day.wrapping_add(self.info.rel_seconds);
                    if new_secs / SECONDS_PER_DAY != date.second_of_day / SECONDS_PER_DAY {
                        self.info.rel_day =
                            self.info.rel_day.wrapping_add(new_secs / SECONDS_PER_DAY);
                        date.second_of_day = 0;
                        self.info.rel_seconds = new_secs % SECONDS_PER_DAY;
                        if self.info.rel_seconds < 0 {
                            self.info.rel_seconds += SECONDS_PER_DAY;
                            self.info.rel_day = self.info.rel_day.wrapping_sub(1);
                        }
                        continue;
                    }
                } else {
                    self.commit()?;
                    self.info.rel_seconds = 0;
                    let date = &mut self.info.date;
                    date.fill_from_seconds(self.tz);
                    date.second_of_day = date.local_seconds.rem_euclid(SECONDS_PER_DAY);
                    date.day_of_week = prev_day_of_week;
                }
            }
            self.info.flags &= !RELCONV;
            return Ok(());
        }
    }
}

fn invalid_year() -> CmdError {
    invalid("invalid year", "year")
}

/// `unable to convert input string: …` (`CLOCK invInpStr <code>`).
fn invalid(message: &str, code: &str) -> CmdError {
    CmdError::with_error_code(
        format!("unable to convert input string: {message}"),
        tcl_syntax::list::join_list(["CLOCK", "invInpStr", code]),
    )
}

// The parser: bison's symbol kinds, tables and the state carried in
// `DateInfo`.

const T_EOF: i32 = 0;
const T_UNDEF: i32 = 2;
const T_AGO: i32 = 3;
const T_DAY: i32 = 4;
const T_DAYZONE: i32 = 5;
const T_ID: i32 = 6;
const T_MERIDIAN: i32 = 7;
const T_MONTH: i32 = 8;
const T_RMONTH_UNIT: i32 = 9;
const T_STARDATE: i32 = 10;
const T_SEC_UNIT: i32 = 11;
const T_RSEC_UNIT: i32 = 12;
const T_UNUMBER: i32 = 13;
const T_ZONE: i32 = 14;
const T_ZONE_WO4: i32 = 15;
const T_ZONE_WO2: i32 = 16;
const T_EPOCH: i32 = 17;
const T_DST: i32 = 18;
const T_ISOBAS8: i32 = 19;
const T_ISOBAS6: i32 = 20;
const T_ISOBASL: i32 = 21;
const T_DAY_UNIT: i32 = 22;
const T_RDAY_UNIT: i32 = 23;
const T_NEXT: i32 = 24;
const T_SP: i32 = 25;

const MER_AM: i64 = 0;
const MER_PM: i64 = 1;
const MER_24: i64 = 2;

const DST_ON: i32 = 0;
const DST_OFF: i32 = 1;
const DST_MAYBE: i32 = 2;

const YYFINAL: i32 = 2;
const YYLAST: i32 = 105;
const YYNTOKENS: i32 = 33;
const YYPACT_NINF: i8 = -35;

#[rustfmt::skip]
const YYPACT: [i8; 107] = [
    -35, 53, -35, -24, -35, 2, 36, -35, -3, 6, -14, -14, -35, -2, 10, 28, -35, 31, -35, -35, -35,
    25, -35, -35, -35, -35, -35, -35, -35, -13, -35, -35, -35, 49, 17, -35, 22, -35, 35, -35, -24,
    -35, -35, -35, 57, -35, -35, 67, 77, 71, 78, -35, 36, 36, -35, -35, -35, -35, -35, -35, 54,
    -35, -35, 22, -35, -35, -35, -35, 58, -35, 4, 63, 22, -35, -35, 79, 80, -35, 68, 61, 69, 66,
    -35, -35, -35, -35, 70, -35, -35, -35, -35, -35, 94, 22, -35, -35, -35, 86, 87, 88, 89, -35,
    -35, -35, -35, -35, -35,
];
#[rustfmt::skip]
const YYDEFACT: [i8; 107] = [
    2, 0, 1, 27, 20, 0, 0, 69, 74, 19, 0, 0, 41, 47, 48, 0, 70, 0, 64, 65, 3, 75, 4, 5, 10, 8, 49,
    6, 7, 36, 11, 12, 9, 57, 0, 63, 0, 13, 25, 28, 38, 71, 73, 72, 0, 29, 16, 40, 0, 0, 0, 18, 0,
    0, 54, 53, 32, 43, 68, 66, 71, 67, 61, 0, 76, 17, 46, 45, 0, 56, 23, 0, 0, 60, 26, 0, 0, 42,
    15, 0, 0, 34, 21, 22, 44, 62, 0, 50, 51, 52, 31, 24, 71, 0, 59, 39, 55, 0, 0, 0, 0, 30, 58,
    14, 37, 33, 35,
];
#[rustfmt::skip]
const YYPGOTO: [i8; 26] = [
    -35, -35, -35, 37, -35, -35, -35, -35, 64, -35, -35, -35, -35, -35, -35, -35, -35, -35, -35,
    -35, 76, -34, -35, -6, -35, -35,
];
#[rustfmt::skip]
const YYDEFGOTO: [i8; 26] = [
    0, 1, 20, 21, 22, 23, 24, 91, 39, 25, 26, 27, 28, 68, 29, 89, 30, 31, 32, 33, 34, 62, 35, 36,
    37, 65,
];
#[rustfmt::skip]
const YYTABLE: [i8; 106] = [
    44, 45, 73, 38, 46, 47, -71, -73, 90, -71, -73, 63, 66, -71, 18, 40, -71, 67, 19, -72, -71,
    -73, -72, 48, 51, 49, 50, -71, 72, 85, 70, 58, 64, -72, 59, 56, 42, 43, 94, 57, 58, 54, 71,
    59, 60, 61, 82, 83, 55, 41, 42, 43, 69, 2, 61, 42, 43, 3, 4, 102, 74, 5, 84, 6, 7, 93, 8, 9,
    10, 11, 12, 86, 13, 14, 15, 16, 92, 17, 87, 79, 77, 18, 42, 43, 80, 19, 52, 53, 76, 98, 78,
    81, 95, 96, 97, 100, 48, 99, 101, 103, 104, 105, 106, 0, 75, 88,
];
#[rustfmt::skip]
const YYCHECK: [i8; 106] = [
    6, 4, 36, 27, 7, 8, 9, 9, 4, 12, 12, 17, 25, 9, 28, 13, 12, 30, 32, 9, 23, 23, 12, 26, 18, 28,
    29, 23, 34, 63, 13, 9, 7, 23, 12, 4, 19, 20, 72, 8, 9, 13, 25, 12, 13, 23, 52, 53, 20, 13, 19,
    20, 3, 0, 23, 19, 20, 4, 5, 93, 25, 8, 8, 10, 11, 71, 13, 14, 15, 16, 17, 13, 19, 20, 21, 22,
    13, 24, 20, 8, 13, 28, 19, 20, 13, 32, 10, 11, 31, 28, 13, 13, 13, 13, 26, 29, 26, 28, 4, 13,
    13, 13, 13, -1, 40, 68,
];
#[rustfmt::skip]
const YYR1: [i8; 77] = [
    0, 33, 34, 34, 35, 35, 35, 35, 35, 35, 35, 35, 35, 35, 36, 36, 37, 37, 38, 38, 38, 38, 38, 40,
    39, 41, 41, 42, 42, 42, 42, 42, 42, 43, 44, 44, 44, 44, 44, 44, 44, 44, 44, 45, 45, 46, 46, 47,
    47, 47, 48, 48, 49, 49, 49, 50, 51, 51, 52, 52, 52, 52, 52, 52, 53, 53, 54, 54, 54, 55, 55, 56,
    56, 56, 57, 58, 58,
];
#[rustfmt::skip]
const YYR2: [i8; 77] = [
    0, 2, 0, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 5, 3, 2, 2, 2, 1, 1, 3, 3, 0, 3, 1, 2, 1, 2, 2, 4, 3,
    2, 5, 3, 5, 1, 5, 2, 4, 2, 1, 3, 2, 3, 1, 1, 1, 1, 1, 1, 1, 3, 2, 2, 4, 2, 1, 4, 3, 2, 2, 3, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1,
];

/// Where `yyRelPointer` points.
#[derive(Clone, Copy)]
enum RelTarget {
    Unset,
    Seconds,
    Day,
    Month,
}

/// Why `yyparse` gave up.
enum ParseFailure {
    /// `yyerror` was called with the lookahead's span.
    Syntax(i32, i32),
    /// `YYABORT`/`YYERROR` without a message.
    Abort,
}

impl ParseFailure {
    /// `TclClockFreeScan`'s result for a failed parse.
    fn report(&self, info: &Info<'_>) -> (String, &'static str) {
        let multiple = if info.err_flags & HAVEDATE != 0 {
            Some("more than one date in string")
        } else if info.err_flags & TIME != 0 {
            Some("more than one time of day in string")
        } else if info.err_flags & ZONE != 0 {
            Some("more than one time zone in string")
        } else if info.err_flags & DAYOFWEEK != 0 {
            Some("more than one weekday in string")
        } else if info.err_flags & ORDINALMONTH != 0 {
            Some("more than one ordinal month in string")
        } else {
            None
        };
        if let Some(message) = multiple {
            return (message.to_string(), "TCL VALUE DATE MULTIPLE");
        }
        let message = match self {
            ParseFailure::Syntax(first, last) => {
                format!("syntax error (characters {first}-{last})")
            }
            ParseFailure::Abort => String::new(),
        };
        (message, "TCL VALUE DATE PARSE")
    }
}

/// C's `DateInfo`: the input cursor, the scanned fields and the parser's
/// side state.
struct Info<'a> {
    input: &'a [u8],
    pos: usize,
    date: Date,
    flags: u32,
    err_flags: u32,
    meridian: i64,
    timezone: i32,
    dst_mode: i32,
    rel_month: i64,
    rel_day: i64,
    rel_seconds: i64,
    month_ordinal_incr: i32,
    month_ordinal: i32,
    day_ordinal: i64,
    /// The year as written, which may not fit `date.year`.
    year: i64,
    exact: bool,
    rel_target: RelTarget,
    digit_count: i32,
    first_column: i32,
    last_column: i32,
}

impl<'a> Info<'a> {
    fn new(input: &'a [u8], date: Date, exact: bool) -> Self {
        Self {
            input,
            pos: 0,
            date,
            flags: 0,
            err_flags: 0,
            meridian: MER_24,
            timezone: 0,
            dst_mode: DST_MAYBE,
            rel_month: 0,
            rel_day: 0,
            rel_seconds: 0,
            month_ordinal_incr: 0,
            month_ordinal: 0,
            day_ordinal: 0,
            year: i64::from(date.year),
            exact,
            rel_target: RelTarget::Unset,
            digit_count: 0,
            first_column: 1,
            last_column: 1,
        }
    }

    /// The byte `ahead` past the cursor; the C string's terminator past the end.
    fn at(&self, ahead: usize) -> u8 {
        self.input.get(self.pos + ahead).copied().unwrap_or(0)
    }

    /// Add the relative months in C's `int` arithmetic.
    fn add_months_truncated(&mut self) {
        let date = &mut self.date;
        date.month = date
            .month
            .wrapping_add(self.rel_month as i32)
            .wrapping_sub(1);
        date.year = date.year.wrapping_add(date.month / 12);
        let mut month = date.month % 12;
        if month < 0 {
            month += 12;
            date.year = date.year.wrapping_sub(1);
        }
        date.month = month + 1;
    }

    /// Refuse a day whose year could not fit once the release checks ranges.
    fn check_julian_day(&self) -> Result<(), CmdError> {
        if self.exact && !JULIAN_DAYS.contains(&self.date.julian_day) {
            return Err(invalid_year());
        }
        Ok(())
    }

    fn column(&self) -> i32 {
        i32::try_from(self.pos).unwrap_or(i32::MAX)
    }

    fn skip_spaces(&mut self) {
        while is_space(self.at(0)) {
            self.pos += 1;
        }
    }

    /// `TclDatelex`: the next symbol kind and its value.
    fn lex(&mut self) -> (i32, i64) {
        self.first_column = self.column();
        loop {
            if is_space(self.at(0)) {
                self.skip_spaces();
                let c = self.at(0);
                if c != 0 && !c.is_ascii_alphabetic() {
                    return (T_SP, 0);
                }
            }
            let token_start = self.pos;
            let c = self.at(0);
            if c.is_ascii_digit() {
                return self.lex_number();
            }
            if c.is_ascii_alphabetic() {
                let mut word = Vec::new();
                loop {
                    let c = self.at(0);
                    self.pos += 1;
                    if !(c.is_ascii_alphabetic() || c == b'.') {
                        break;
                    }
                    if word.len() < 19 {
                        word.push(c.to_ascii_lowercase());
                    }
                }
                self.pos -= 1;
                self.last_column = self.column() - 1;
                let (kind, value) = lookup_word(&mut word, self.exact);
                if kind == T_ZONE || kind == T_DAYZONE {
                    let c = self.at(0);
                    if c.is_ascii_digit() {
                        self.pos = token_start + 1;
                        return (char_kind(self.input[token_start]), value);
                    }
                    if (c == b'+' || c == b'-') && self.at(1).is_ascii_digit() {
                        if !self.at(2).is_ascii_digit() || !self.at(3).is_ascii_digit() {
                            return (T_ZONE_WO2, value);
                        }
                        if self.at(4).is_ascii_digit() && !self.at(5).is_ascii_digit() {
                            return (T_ZONE_WO4, value);
                        }
                    }
                }
                self.skip_spaces();
                return (kind, value);
            }
            if c != b'(' {
                self.last_column = self.column();
                self.pos += 1;
                return (char_kind(c), 0);
            }
            let mut depth = 0;
            loop {
                let c = self.at(0);
                self.pos += 1;
                if c == 0 {
                    self.last_column = self.column() - 1;
                    return (T_EOF, 0);
                }
                if c == b'(' {
                    depth += 1;
                } else if c == b')' {
                    depth -= 1;
                }
                if depth <= 0 {
                    break;
                }
            }
        }
    }

    fn lex_number(&mut self) -> (i32, i64) {
        let start = self.pos;
        let mut end = start + 1;
        while self.input.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        let count = end - start;
        self.digit_count = i32::try_from(count).unwrap_or(i32::MAX);
        if count == 14 || count == 12 {
            let value = parse_digits(&self.input[start..start + 8]).unwrap_or(0);
            self.digit_count = 8;
            self.pos = start + 8;
            self.last_column = self.column() - 1;
            return (T_ISOBASL, value);
        }
        let Some(value) = parse_digits(&self.input[start..end]) else {
            return (T_ID, 0);
        };
        self.pos = end;
        self.last_column = self.column() - 1;
        match count {
            8 => (T_ISOBAS8, value),
            6 => (T_ISOBAS6, value),
            _ => {
                self.skip_spaces();
                (T_UNUMBER, value)
            }
        }
    }

    /// `yyIncrFlags`: a part seen twice aborts the parse.
    fn incr_flags(&mut self, flags: u32) -> Result<(), ParseFailure> {
        self.err_flags |= self.flags & flags;
        if self.err_flags != 0 {
            return Err(ParseFailure::Abort);
        }
        self.flags |= flags;
        Ok(())
    }

    /// A number as the `int` field that takes it: clamped, so that range checks
    /// refuse it, or truncated by the releases before.
    fn field(&self, number: i64) -> i32 {
        if self.exact {
            number.clamp(-i64::from(i32::MAX), i64::from(i32::MAX)) as i32
        } else {
            number as i32
        }
    }

    fn set_year(&mut self, year: i64) {
        self.year = year;
        self.date.year = year as i32;
    }

    fn relative(&self, count: i64) -> i64 {
        if self.exact {
            count.clamp(-REL_MAX, REL_MAX)
        } else {
            count
        }
    }

    fn ordinal(&self, count: i64) -> i64 {
        if self.exact {
            self.relative(count)
        } else {
            i64::from(count as i32)
        }
    }

    /// `RelAdd`: add `count` times `unit` to the last named unit.
    fn add_relative_units(&mut self, count: i64, unit: i64) {
        self.add_relative(if self.exact {
            count.saturating_mul(unit)
        } else {
            count.wrapping_mul(unit)
        });
    }

    fn add_relative(&mut self, amount: i64) {
        let slot = match self.rel_target {
            RelTarget::Unset => return,
            RelTarget::Seconds => &mut self.rel_seconds,
            RelTarget::Day => &mut self.rel_day,
            RelTarget::Month => &mut self.rel_month,
        };
        *slot = if self.exact {
            slot.saturating_add(amount.clamp(-REL_MAX, REL_MAX))
                .clamp(-REL_MAX, REL_MAX)
        } else {
            slot.wrapping_add(amount)
        };
    }

    fn set_iso_date(&mut self, number: i64) {
        self.set_year(number / 10_000);
        self.date.month = ((number % 10_000) / 100) as i32;
        self.date.day_of_month = (number % 100) as i32;
    }

    /// `TclDateparse`: bison's LALR driver. The grammar has no `error`
    /// productions, so any error aborts.
    fn parse(&mut self) -> Result<(), ParseFailure> {
        self.dst_mode = DST_MAYBE;
        self.skip_spaces();
        let mut states: Vec<i32> = vec![0];
        let mut values: Vec<i64> = vec![0];
        let mut lookahead: Option<(i32, i64)> = None;
        loop {
            let state = *states.last().unwrap_or(&0);
            if state == YYFINAL {
                return Ok(());
            }
            let pact = YYPACT[state as usize];
            let mut rule = None;
            if pact != YYPACT_NINF {
                let (token, value) = *lookahead.get_or_insert_with(|| self.lex());
                let index = i32::from(pact) + token;
                if (0..=YYLAST).contains(&index) && i32::from(YYCHECK[index as usize]) == token {
                    let action = i32::from(YYTABLE[index as usize]);
                    if action > 0 {
                        states.push(action);
                        values.push(value);
                        lookahead = None;
                        continue;
                    }
                    rule = Some(-action);
                }
            }
            let rule = match rule {
                Some(rule) => rule,
                None => i32::from(YYDEFACT[state as usize]),
            };
            if rule == 0 {
                return Err(ParseFailure::Syntax(self.first_column, self.last_column));
            }
            let len = YYR2[rule as usize] as usize;
            let base = values.len() - len;
            let mut result = if len > 0 { values[base] } else { 0 };
            self.reduce(rule, &values[base..], &mut result)?;
            states.truncate(states.len() - len);
            values.truncate(base);
            values.push(result);
            let lhs = (i32::from(YYR1[rule as usize]) - YYNTOKENS) as usize;
            let top = *states.last().unwrap_or(&0);
            let index = i32::from(YYPGOTO[lhs]) + top;
            let next = if (0..=YYLAST).contains(&index) && i32::from(YYCHECK[index as usize]) == top
            {
                i32::from(YYTABLE[index as usize])
            } else {
                i32::from(YYDEFGOTO[lhs])
            };
            states.push(next);
        }
    }

    /// The semantic actions of `tclDate.c`, by rule number.
    fn reduce(&mut self, rule: i32, rhs: &[i64], result: &mut i64) -> Result<(), ParseFailure> {
        match rule {
            4..=12 => self.reduce_item(rule),
            14..=24 => self.reduce_time_zone(rule, rhs),
            27..=44 => {
                self.reduce_date(rule, rhs);
                Ok(())
            }
            _ => self.reduce_relative(rule, rhs, result),
        }
    }

    fn reduce_item(&mut self, rule: i32) -> Result<(), ParseFailure> {
        match rule {
            4 => self.incr_flags(TIME)?,
            5 | 10 => self.incr_flags(ZONE)?,
            6 => self.incr_flags(HAVEDATE)?,
            7 => {
                self.incr_flags(ORDINALMONTH)?;
                self.flags |= RELCONV;
            }
            8 => {
                self.incr_flags(DAYOFWEEK)?;
                self.flags |= RELCONV;
            }
            9 => self.flags |= RELCONV,
            11 => self.incr_flags(TIME | HAVEDATE)?,
            12 => {
                self.incr_flags(TIME | HAVEDATE)?;
                self.flags |= TREK;
            }
            _ => {}
        }
        Ok(())
    }

    fn reduce_time_zone(&mut self, rule: i32, rhs: &[i64]) -> Result<(), ParseFailure> {
        let arg = |n: usize| rhs[n - 1];
        match rule {
            14 | 15 => {
                self.date.hour = self.field(arg(1));
                self.date.minutes = self.field(arg(3));
                self.date.second_of_min = match (rule, self.exact) {
                    (14, true) => i64::from(self.field(arg(5))),
                    (14, false) => arg(5),
                    _ => 0,
                };
            }
            16 => {
                self.date.hour = self.field(arg(1));
                self.date.minutes = 0;
                self.date.second_of_min = 0;
                self.meridian = arg(2);
            }
            17 => self.meridian = arg(2),
            18 | 20 => {
                self.timezone = arg(1) as i32;
                self.dst_mode = DST_ON;
            }
            19 => {
                self.timezone = arg(1) as i32;
                self.dst_mode = DST_OFF;
            }
            21 => {
                let n = arg(3);
                let minutes = (n % 100).wrapping_add((n / 100).wrapping_mul(60));
                self.timezone = arg(1).wrapping_sub(arg(2).wrapping_mul(minutes)) as i32;
                self.dst_mode = DST_OFF;
            }
            22 => {
                self.timezone =
                    arg(1).wrapping_sub(arg(2).wrapping_mul(arg(3).wrapping_mul(60))) as i32;
                self.dst_mode = DST_OFF;
            }
            23 => {
                if !(self.digit_count == 4 || self.digit_count <= 2) {
                    return Err(ParseFailure::Abort);
                }
            }
            24 => {
                let n = arg(2);
                let minutes = if self.digit_count == 4 {
                    (n % 100).wrapping_add((n / 100).wrapping_mul(60))
                } else {
                    n.wrapping_mul(60)
                };
                self.timezone = arg(1).wrapping_neg().wrapping_mul(minutes) as i32;
                self.dst_mode = DST_OFF;
            }
            _ => {}
        }
        Ok(())
    }

    fn reduce_date(&mut self, rule: i32, rhs: &[i64]) {
        let arg = |n: usize| rhs[n - 1];
        match rule {
            27 | 28 => {
                self.day_ordinal = 1;
                self.date.day_of_week = arg(1) as i32;
            }
            29 => {
                self.day_ordinal = self.ordinal(arg(1));
                self.date.day_of_week = arg(2) as i32;
            }
            30 => {
                self.day_ordinal = self.ordinal(arg(1).wrapping_mul(arg(3)));
                self.date.day_of_week = arg(4) as i32;
            }
            31 => {
                self.day_ordinal = self.ordinal(arg(1).wrapping_mul(arg(2)));
                self.date.day_of_week = arg(3) as i32;
            }
            32 => {
                self.day_ordinal = 2;
                self.date.day_of_week = arg(2) as i32;
            }
            33 => self.set_date(arg(1), arg(3), arg(5)),
            34 | 38 => {
                self.date.month = self.field(arg(1));
                self.date.day_of_month = self.field(arg(if rule == 34 { 3 } else { 2 }));
            }
            35 => self.set_date(arg(5), arg(1), arg(3)),
            37 => self.set_date(arg(5), arg(3), arg(1)),
            39 => self.set_date(arg(4), arg(1), arg(2)),
            40 => {
                self.date.month = self.field(arg(2));
                self.date.day_of_month = self.field(arg(1));
            }
            41 => self.set_date(1970, 1, 1),
            42 => self.set_date(arg(3), arg(2), arg(1)),
            43 => {
                self.month_ordinal_incr = 1;
                self.month_ordinal = arg(2) as i32;
            }
            44 => {
                self.month_ordinal_incr = self.field(arg(2));
                self.month_ordinal = arg(3) as i32;
            }
            _ => {}
        }
    }

    fn reduce_relative(
        &mut self,
        rule: i32,
        rhs: &[i64],
        result: &mut i64,
    ) -> Result<(), ParseFailure> {
        let arg = |n: usize| rhs[n - 1];
        match rule {
            47 | 48 => self.set_iso_date(arg(1)),
            50 => self.set_iso_time(arg(1)),
            53 => {
                self.set_iso_date(arg(1));
                self.set_iso_time(arg(2));
            }
            54 => {
                if self.digit_count != 4 {
                    return Err(ParseFailure::Abort);
                }
                self.set_iso_date(arg(1));
                self.date.hour = (arg(2) / 100) as i32;
                self.date.minutes = (arg(2) % 100) as i32;
                self.date.second_of_min = 0;
            }
            55 => self.stardate(arg(2), arg(4)),
            56 => {
                self.rel_seconds = self.rel_seconds.wrapping_neg();
                self.rel_month = self.rel_month.wrapping_neg();
                self.rel_day = self.rel_day.wrapping_neg();
            }
            58 => self.add_relative_units(arg(1).wrapping_mul(arg(3)), arg(4)),
            59 => self.add_relative_units(arg(1).wrapping_mul(arg(2)), arg(3)),
            60 => self.add_relative_units(arg(1), arg(2)),
            61 => self.add_relative(arg(2)),
            62 => self.add_relative_units(arg(2), arg(3)),
            63 => self.add_relative(arg(1)),
            64 => *result = -1,
            65 => *result = 1,
            66 | 69 => self.rel_target = RelTarget::Seconds,
            67 | 70 => {
                self.rel_target = RelTarget::Day;
                self.flags |= RELCONV;
            }
            68 => {
                self.rel_target = RelTarget::Month;
                self.flags |= RELCONV;
            }
            74 => self.number_item(arg(1))?,
            75 => *result = MER_24,
            _ => {}
        }
        Ok(())
    }

    /// `trek: tSTARDATE INTNUM '.' tUNUMBER`.
    fn stardate(&mut self, number: i64, tenths: i64) {
        self.set_year((number / 1000).wrapping_add(2323 - 377));
        let year = self.date.year;
        self.date.day_of_month = 1;
        self.date.month = 1;
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = (number % 1000).wrapping_mul(365 + i64::from(leap)) / 1000;
        self.rel_day = self.rel_day.wrapping_add(days);
        let seconds = if self.exact {
            tenths.saturating_mul(144 * 60)
        } else {
            tenths.wrapping_mul(144 * 60)
        };
        self.rel_seconds = self.relative(self.rel_seconds.wrapping_add(self.relative(seconds)));
        self.flags |= RELCONV;
    }

    fn set_date(&mut self, year: i64, month: i64, day: i64) {
        self.set_year(year);
        self.date.month = self.field(month);
        self.date.day_of_month = self.field(day);
    }

    fn set_iso_time(&mut self, number: i64) {
        self.date.hour = (number / 10_000) as i32;
        self.date.minutes = ((number % 10_000) / 100) as i32;
        self.date.second_of_min = number % 100;
    }

    /// `numitem: tUNUMBER`: a year after a date and time, else a time.
    fn number_item(&mut self, number: i64) -> Result<(), ParseFailure> {
        if self.flags & (TIME | HAVEDATE | TREK) == TIME | HAVEDATE {
            self.set_year(number);
            return Ok(());
        }
        self.incr_flags(TIME)?;
        if self.digit_count <= 2 {
            self.date.hour = self.field(number);
            self.date.minutes = 0;
        } else {
            self.date.hour = self.field(number / 100);
            self.date.minutes = (number % 100) as i32;
        }
        self.date.second_of_min = 0;
        self.meridian = MER_24;
        Ok(())
    }
}

/// C's `isspace` in the "C" locale (and `TclIsSpaceProc`).
fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

/// `TclAtoWIe`: decimal digits as a wide integer, or `None` on overflow.
fn parse_digits(digits: &[u8]) -> Option<i64> {
    digits.iter().try_fold(0_i64, |value, digit| {
        value.checked_mul(10)?.checked_add(i64::from(digit - b'0'))
    })
}

/// The symbol kind `yytranslate` gives a character token. A byte above
/// 0x7f is a negative `char`, which bison reads as the end of input.
fn char_kind(c: u8) -> i32 {
    match c {
        0 | 0x80..=0xff => T_EOF,
        b':' => 26,
        b',' => 27,
        b'-' => 28,
        b'/' => 29,
        b'T' => 30,
        b'.' => 31,
        b'+' => 32,
        _ => T_UNDEF,
    }
}

const MONTH_DAY_TABLE: &[(&[u8], i32, i64)] = &[
    (b"january", T_MONTH, 1),
    (b"february", T_MONTH, 2),
    (b"march", T_MONTH, 3),
    (b"april", T_MONTH, 4),
    (b"may", T_MONTH, 5),
    (b"june", T_MONTH, 6),
    (b"july", T_MONTH, 7),
    (b"august", T_MONTH, 8),
    (b"september", T_MONTH, 9),
    (b"sept", T_MONTH, 9),
    (b"october", T_MONTH, 10),
    (b"november", T_MONTH, 11),
    (b"december", T_MONTH, 12),
    (b"sunday", T_DAY, 7),
    (b"monday", T_DAY, 1),
    (b"tuesday", T_DAY, 2),
    (b"tues", T_DAY, 2),
    (b"wednesday", T_DAY, 3),
    (b"wednes", T_DAY, 3),
    (b"thursday", T_DAY, 4),
    (b"thur", T_DAY, 4),
    (b"thurs", T_DAY, 4),
    (b"friday", T_DAY, 5),
    (b"saturday", T_DAY, 6),
];

const UNITS_TABLE: &[(&[u8], i32, i64)] = &[
    (b"year", T_RMONTH_UNIT, 12),
    (b"month", T_RMONTH_UNIT, 1),
    (b"fortnight", T_RDAY_UNIT, 14),
    (b"week", T_RDAY_UNIT, 7),
    (b"day", T_RDAY_UNIT, 1),
    (b"hour", T_RSEC_UNIT, 3600),
    (b"minute", T_RSEC_UNIT, 60),
    (b"min", T_RSEC_UNIT, 60),
    (b"second", T_RSEC_UNIT, 1),
    (b"sec", T_RSEC_UNIT, 1),
];

const OTHER_TABLE: &[(&[u8], i32, i64)] = &[
    (b"tomorrow", T_DAY_UNIT, 1),
    (b"yesterday", T_DAY_UNIT, -1),
    (b"today", T_DAY_UNIT, 0),
    (b"now", T_SEC_UNIT, 0),
    (b"last", T_UNUMBER, -1),
    (b"this", T_SEC_UNIT, 0),
    (b"next", T_NEXT, 1),
    (b"ago", T_AGO, 1),
    (b"epoch", T_EPOCH, 0),
    (b"stardate", T_STARDATE, 0),
];

/// `HOUR(x)`: minutes west of Greenwich.
const fn hour(x: i64) -> i64 {
    60 * x
}

const TIMEZONE_TABLE: &[(&[u8], i32, i64)] = &[
    (b"gmt", T_ZONE, hour(0)),
    (b"ut", T_ZONE, hour(0)),
    (b"utc", T_ZONE, hour(0)),
    (b"uct", T_ZONE, hour(0)),
    (b"wet", T_ZONE, hour(0)),
    (b"bst", T_DAYZONE, hour(0)),
    (b"wat", T_ZONE, hour(1)),
    (b"at", T_ZONE, hour(2)),
    (b"nft", T_ZONE, hour(7 / 2)),
    (b"nst", T_ZONE, hour(7 / 2)),
    (b"ndt", T_DAYZONE, hour(7 / 2)),
    (b"ast", T_ZONE, hour(4)),
    (b"adt", T_DAYZONE, hour(4)),
    (b"est", T_ZONE, hour(5)),
    (b"edt", T_DAYZONE, hour(5)),
    (b"cst", T_ZONE, hour(6)),
    (b"cdt", T_DAYZONE, hour(6)),
    (b"mst", T_ZONE, hour(7)),
    (b"mdt", T_DAYZONE, hour(7)),
    (b"pst", T_ZONE, hour(8)),
    (b"pdt", T_DAYZONE, hour(8)),
    (b"yst", T_ZONE, hour(9)),
    (b"ydt", T_DAYZONE, hour(9)),
    (b"akst", T_ZONE, hour(9)),
    (b"akdt", T_DAYZONE, hour(9)),
    (b"hst", T_ZONE, hour(10)),
    (b"hdt", T_DAYZONE, hour(10)),
    (b"cat", T_ZONE, hour(10)),
    (b"ahst", T_ZONE, hour(10)),
    (b"nt", T_ZONE, hour(11)),
    (b"idlw", T_ZONE, hour(12)),
    (b"cet", T_ZONE, -hour(1)),
    (b"cest", T_DAYZONE, -hour(1)),
    (b"met", T_ZONE, -hour(1)),
    (b"mewt", T_ZONE, -hour(1)),
    (b"mest", T_DAYZONE, -hour(1)),
    (b"swt", T_ZONE, -hour(1)),
    (b"sst", T_DAYZONE, -hour(1)),
    (b"fwt", T_ZONE, -hour(1)),
    (b"fst", T_DAYZONE, -hour(1)),
    (b"eet", T_ZONE, -hour(2)),
    (b"bt", T_ZONE, -hour(3)),
    (b"it", T_ZONE, -hour(7 / 2)),
    (b"zp4", T_ZONE, -hour(4)),
    (b"zp5", T_ZONE, -hour(5)),
    (b"ist", T_ZONE, -hour(11 / 2)),
    (b"zp6", T_ZONE, -hour(6)),
    (b"wast", T_ZONE, -hour(7)),
    (b"wadt", T_DAYZONE, -hour(7)),
    (b"jt", T_ZONE, -hour(15 / 2)),
    (b"cct", T_ZONE, -hour(8)),
    (b"jst", T_ZONE, -hour(9)),
    (b"jdt", T_DAYZONE, -hour(9)),
    (b"kst", T_ZONE, -hour(9)),
    (b"kdt", T_DAYZONE, -hour(9)),
    (b"cast", T_ZONE, -hour(19 / 2)),
    (b"cadt", T_DAYZONE, -hour(19 / 2)),
    (b"east", T_ZONE, -hour(10)),
    (b"eadt", T_DAYZONE, -hour(10)),
    (b"gst", T_ZONE, -hour(10)),
    (b"nzt", T_ZONE, -hour(12)),
    (b"nzst", T_ZONE, -hour(12)),
    (b"nzdt", T_DAYZONE, -hour(12)),
    (b"idle", T_ZONE, -hour(12)),
    (b"dst", T_DST, hour(0)),
];

/// The entries of [`TIMEZONE_TABLE`] that lose their half hour before 9.0.5.
const HALF_HOUR_ZONES: &[(&[u8], i32, i64)] = &[
    (b"nft", T_ZONE, 210),
    (b"nst", T_ZONE, 210),
    (b"ndt", T_DAYZONE, 210),
    (b"it", T_ZONE, -210),
    (b"ist", T_ZONE, -330),
    (b"jt", T_ZONE, -450),
    (b"cast", T_ZONE, -570),
    (b"cadt", T_DAYZONE, -570),
];

/// The military zones `a`..`z` (no `j`): minutes west of Greenwich.
fn military(letter: u8) -> Option<i64> {
    match letter {
        b'a'..=b'i' => Some(-hour(i64::from(letter - b'a') + 1)),
        b'k'..=b'm' => Some(-hour(i64::from(letter - b'k') + 10)),
        b'n'..=b'y' => Some(hour(i64::from(letter - b'n') + 1)),
        b'z' => Some(0),
        _ => None,
    }
}

fn find(table: &[(&[u8], i32, i64)], word: &[u8]) -> Option<(i32, i64)> {
    table
        .iter()
        .find(|(name, _, _)| *name == word)
        .map(|&(_, kind, value)| (kind, value))
}

/// `LookupWord` over the lower-cased `word`, which it edits as C does.
fn lookup_word(word: &mut Vec<u8>, half_hour_zones: bool) -> (i32, i64) {
    match word.as_slice() {
        b"am" | b"a.m." => return (T_MERIDIAN, MER_AM),
        b"pm" | b"p.m." => return (T_MERIDIAN, MER_PM),
        _ => {}
    }
    let abbrev = word.len() == 3 || (word.len() == 4 && word[3] == b'.');
    if abbrev {
        word.truncate(3);
        if let Some(&(_, kind, value)) = MONTH_DAY_TABLE
            .iter()
            .find(|(name, _, _)| name[..3] == word[..])
        {
            return (kind, value);
        }
    } else if let Some(found) = find(MONTH_DAY_TABLE, word) {
        return found;
    }
    let zone = |word: &[u8]| {
        half_hour_zones
            .then(|| find(HALF_HOUR_ZONES, word))
            .flatten()
            .or_else(|| find(TIMEZONE_TABLE, word))
    };
    if let Some(found) = zone(word).or_else(|| find(UNITS_TABLE, word)) {
        return found;
    }
    if word.len() > 1 && word.last() == Some(&b's') {
        word.pop();
        if let Some(found) = find(UNITS_TABLE, word) {
            return found;
        }
    }
    if let Some(found) = find(OTHER_TABLE, word) {
        return found;
    }
    if let [letter] = word[..]
        && let Some(minutes) = military(letter)
    {
        return (T_ZONE, minutes);
    }
    let before = word.len();
    word.retain(|&c| c != b'.');
    if word.len() != before
        && let Some(found) = zone(word)
    {
        return found;
    }
    (T_ID, 0)
}

#[cfg(test)]
#[path = "freescan9_tests.rs"]
pub(super) mod tests;

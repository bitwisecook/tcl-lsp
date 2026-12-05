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

//! Tcl 8.4's free-form `clock scan`: C's `TclGetDate` (`tclGetDate.y`, built
//! as `tclDate.c` at 8.4.20).
//!
//! The parser runs the AT&T yacc tables `tclDate.c` was generated with, so it
//! accepts, rejects and reduces in exactly C's order (the `number` production
//! reads the counters earlier reductions left). The host's `localtime` is the
//! local [`Zone`]; like C, the DST corrections read it even under `-gmt`.

use super::{Civil, Zone};

const T_AGO: i32 = 257;
const T_DAY: i32 = 258;
const T_DAYZONE: i32 = 259;
const T_ID: i32 = 260;
const T_MERIDIAN: i32 = 261;
const T_MONTH: i32 = 263;
const T_MONTH_UNIT: i32 = 264;
const T_STARDATE: i32 = 265;
const T_SEC_UNIT: i32 = 266;
const T_UNUMBER: i32 = 268;
const T_ZONE: i32 = 269;
const T_EPOCH: i32 = 270;
const T_DST: i32 = 271;
const T_ISOBASE: i32 = 272;
const T_DAY_UNIT: i32 = 273;
const T_NEXT: i32 = 274;

const MER_AM: i64 = 0;
const MER_PM: i64 = 1;
const MER_24: i64 = 2;

const EPOCH: i64 = 1970;
const START_OF_TIME: i64 = 1902;
const END_OF_TIME: i64 = 2037;
const SECS_PER_DAY: i64 = 86_400;

/// `HOUR(x)`: minutes west.
const fn hour(x: i64) -> i64 {
    60 * x
}

/// `HOUR(n/2)`, which the unparenthesised macro expands to `60 * n / 2`.
const fn half_hours(n: i64) -> i64 {
    60 * n / 2
}

const MONTH_DAY_TABLE: &[(&str, i32, i64)] = &[
    ("january", T_MONTH, 1),
    ("february", T_MONTH, 2),
    ("march", T_MONTH, 3),
    ("april", T_MONTH, 4),
    ("may", T_MONTH, 5),
    ("june", T_MONTH, 6),
    ("july", T_MONTH, 7),
    ("august", T_MONTH, 8),
    ("september", T_MONTH, 9),
    ("sept", T_MONTH, 9),
    ("october", T_MONTH, 10),
    ("november", T_MONTH, 11),
    ("december", T_MONTH, 12),
    ("sunday", T_DAY, 0),
    ("monday", T_DAY, 1),
    ("tuesday", T_DAY, 2),
    ("tues", T_DAY, 2),
    ("wednesday", T_DAY, 3),
    ("wednes", T_DAY, 3),
    ("thursday", T_DAY, 4),
    ("thur", T_DAY, 4),
    ("thurs", T_DAY, 4),
    ("friday", T_DAY, 5),
    ("saturday", T_DAY, 6),
];

const UNITS_TABLE: &[(&str, i32, i64)] = &[
    ("year", T_MONTH_UNIT, 12),
    ("month", T_MONTH_UNIT, 1),
    ("fortnight", T_DAY_UNIT, 14),
    ("week", T_DAY_UNIT, 7),
    ("day", T_DAY_UNIT, 1),
    ("hour", T_SEC_UNIT, 60 * 60),
    ("minute", T_SEC_UNIT, 60),
    ("min", T_SEC_UNIT, 60),
    ("second", T_SEC_UNIT, 1),
    ("sec", T_SEC_UNIT, 1),
];

const OTHER_TABLE: &[(&str, i32, i64)] = &[
    ("tomorrow", T_DAY_UNIT, 1),
    ("yesterday", T_DAY_UNIT, -1),
    ("today", T_DAY_UNIT, 0),
    ("now", T_SEC_UNIT, 0),
    ("last", T_UNUMBER, -1),
    ("this", T_SEC_UNIT, 0),
    ("next", T_NEXT, 1),
    ("ago", T_AGO, 1),
    ("epoch", T_EPOCH, 0),
    ("stardate", T_STARDATE, 0),
];

const TIMEZONE_TABLE: &[(&str, i32, i64)] = &[
    ("gmt", T_ZONE, hour(0)),
    ("ut", T_ZONE, hour(0)),
    ("utc", T_ZONE, hour(0)),
    ("uct", T_ZONE, hour(0)),
    ("wet", T_ZONE, hour(0)),
    ("bst", T_DAYZONE, hour(0)),
    ("wat", T_ZONE, hour(1)),
    ("at", T_ZONE, hour(2)),
    ("nft", T_ZONE, half_hours(7)),
    ("nst", T_ZONE, half_hours(7)),
    ("ndt", T_DAYZONE, half_hours(7)),
    ("ast", T_ZONE, hour(4)),
    ("adt", T_DAYZONE, hour(4)),
    ("est", T_ZONE, hour(5)),
    ("edt", T_DAYZONE, hour(5)),
    ("cst", T_ZONE, hour(6)),
    ("cdt", T_DAYZONE, hour(6)),
    ("mst", T_ZONE, hour(7)),
    ("mdt", T_DAYZONE, hour(7)),
    ("pst", T_ZONE, hour(8)),
    ("pdt", T_DAYZONE, hour(8)),
    ("yst", T_ZONE, hour(9)),
    ("ydt", T_DAYZONE, hour(9)),
    ("hst", T_ZONE, hour(10)),
    ("hdt", T_DAYZONE, hour(10)),
    ("cat", T_ZONE, hour(10)),
    ("ahst", T_ZONE, hour(10)),
    ("nt", T_ZONE, hour(11)),
    ("idlw", T_ZONE, hour(12)),
    ("cet", T_ZONE, -hour(1)),
    ("cest", T_DAYZONE, -hour(1)),
    ("met", T_ZONE, -hour(1)),
    ("mewt", T_ZONE, -hour(1)),
    ("mest", T_DAYZONE, -hour(1)),
    ("swt", T_ZONE, -hour(1)),
    ("sst", T_DAYZONE, -hour(1)),
    ("fwt", T_ZONE, -hour(1)),
    ("fst", T_DAYZONE, -hour(1)),
    ("eet", T_ZONE, -hour(2)),
    ("bt", T_ZONE, -hour(3)),
    ("it", T_ZONE, -half_hours(7)),
    ("zp4", T_ZONE, -hour(4)),
    ("zp5", T_ZONE, -hour(5)),
    ("ist", T_ZONE, -half_hours(11)),
    ("zp6", T_ZONE, -hour(6)),
    ("wast", T_ZONE, -hour(7)),
    ("wadt", T_DAYZONE, -hour(7)),
    ("jt", T_ZONE, -half_hours(15)),
    ("cct", T_ZONE, -hour(8)),
    ("jst", T_ZONE, -hour(9)),
    ("jdt", T_DAYZONE, -hour(9)),
    ("kst", T_ZONE, -hour(9)),
    ("kdt", T_DAYZONE, -hour(9)),
    ("cast", T_ZONE, -half_hours(19)),
    ("cadt", T_DAYZONE, -half_hours(19)),
    ("east", T_ZONE, -hour(10)),
    ("eadt", T_DAYZONE, -hour(10)),
    ("gst", T_ZONE, -hour(10)),
    ("nzt", T_ZONE, -hour(12)),
    ("nzst", T_ZONE, -hour(12)),
    ("nzdt", T_DAYZONE, -hour(12)),
    ("idle", T_ZONE, -hour(12)),
    ("dst", T_DST, hour(0)),
];

/// The military zones, indexed by letter; `j` is not one.
const MILITARY: [Option<i64>; 26] = [
    Some(hour(1)),
    Some(hour(2)),
    Some(hour(3)),
    Some(hour(4)),
    Some(hour(5)),
    Some(hour(6)),
    Some(hour(7)),
    Some(hour(8)),
    Some(hour(9)),
    None,
    Some(hour(10)),
    Some(hour(11)),
    Some(hour(12)),
    Some(hour(-1)),
    Some(hour(-2)),
    Some(hour(-3)),
    Some(hour(-4)),
    Some(hour(-5)),
    Some(hour(-6)),
    Some(hour(-7)),
    Some(hour(-8)),
    Some(hour(-9)),
    Some(hour(-10)),
    Some(hour(-11)),
    Some(hour(-12)),
    Some(hour(0)),
];

// The yacc tables of `tclDate.c`, as generated.
const YYFLAG: i32 = -10_000_000;
const YYLAST: i32 = 261;
#[rustfmt::skip]
const ACT: [i32; 261] = [
    24, 40, 23, 36, 54, 81, 41, 28, 53, 26, 37, 42, 58, 38, 56, 28, 27, 26, 28, 33,
    26, 32, 61, 50, 27, 80, 76, 27, 51, 75, 74, 73, 30, 72, 71, 70, 69, 52, 49, 48,
    47, 45, 39, 62, 78, 46, 79, 68, 25, 65, 60, 67, 66, 55, 44, 21, 63, 11, 10, 9,
    8, 35, 7, 6, 5, 4, 3, 43, 2, 1, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 57, 0, 0, 59, 77, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 19, 14, 0, 0, 0,
    16, 28, 22, 26, 0, 12, 13, 17, 0, 15, 27, 18, 31, 0, 0, 29, 0, 34, 28, 0,
    26, 0, 0, 0, 0, 0, 0, 27, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 64,
    64,
];
#[rustfmt::skip]
const PACT: [i32; 82] = [
    YYFLAG, -43, YYFLAG, YYFLAG, YYFLAG, YYFLAG, YYFLAG, YYFLAG, YYFLAG, YYFLAG,
    YYFLAG, YYFLAG, -26, -268, YYFLAG, -259, -226, YYFLAG, -257, 10,
    -227, -212, -228, YYFLAG, YYFLAG, YYFLAG, YYFLAG, YYFLAG, YYFLAG, YYFLAG,
    -229, YYFLAG, -230, -240, -231, YYFLAG, YYFLAG, -264, YYFLAG, 9,
    YYFLAG, YYFLAG, -249, YYFLAG, YYFLAG, -246, YYFLAG, 4, -2, 2,
    7, 6, YYFLAG, YYFLAG, -11, -232, YYFLAG, YYFLAG, YYFLAG, YYFLAG,
    -233, YYFLAG, -234, -235, YYFLAG, -237, -238, -239, -242, YYFLAG,
    YYFLAG, YYFLAG, -1, YYFLAG, YYFLAG, YYFLAG, -12, YYFLAG, -243, -263,
    YYFLAG, YYFLAG,
];
const PGO: [i32; 16] = [
    0, 48, 70, 22, 69, 68, 66, 65, 64, 63, 62, 60, 59, 58, 57, 55,
];
#[rustfmt::skip]
const R1: [i32; 56] = [
    0, 4, 4, 5, 5, 5, 5, 5, 5, 5, 5, 5, 6, 6, 6, 6, 6, 7, 7, 7,
    10, 10, 10, 10, 10, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 9, 9, 12, 12, 12,
    13, 11, 11, 15, 15, 15, 15, 15, 2, 2, 1, 1, 1, 14, 3, 3,
];
#[rustfmt::skip]
const R2: [i32; 56] = [
    0, 0, 4, 3, 3, 3, 3, 3, 3, 3, 3, 2, 5, 9, 11, 13, 15, 5, 3, 3,
    3, 5, 5, 7, 5, 7, 11, 3, 11, 11, 5, 9, 5, 3, 7, 5, 7, 7, 15, 5,
    9, 5, 2, 7, 5, 5, 7, 3, 3, 3, 3, 3, 3, 3, 1, 3,
];
#[rustfmt::skip]
const CHK: [i32; 82] = [
    YYFLAG, -4, -5, -6, -7, -8, -9, -10, -11, -12, -13, -14, 268, 269, 259, 272, 263, 270, 274, 258,
    -2, -15, 265, 45, 43, -1, 266, 273, 264, 261, 58, 258, 47, 45, 263, -1, 271, 269, 272, 268,
    258, 263, 268, -1, 44, 268, 257, 268, 268, 268, 263, 268, 268, 272, 268, 44, 263, -1, 258, -1,
    46, -3, 45, 58, 261, 47, 45, 45, 58, 268, 268, 268, 268, 268, 268, 268, 268, -3, 45, 58,
    268, 268,
];
#[rustfmt::skip]
const DEF: [i32; 82] = [
    1, -2, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 53, 18, 19, 27, 0, 33, 0, 20,
    0, 42, 0, 48, 49, 47, 50, 51, 52, 12, 0, 22, 0, 0, 32, 44, 17, 0, 39, 30,
    24, 35, 0, 45, 21, 0, 41, 0, 54, 25, 0, 0, 34, 37, 0, 0, 36, 46, 23, 43,
    0, 13, 0, 0, 55, 0, 0, 0, 0, 31, 40, 14, 54, 26, 28, 29, 0, 15, 0, 0,
    16, 38,
];

/// A table index: every index the driver forms is non-negative.
fn ix(n: i32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DstMode {
    On,
    Off,
    Maybe,
}

#[derive(Clone, Copy)]
enum Rel {
    Seconds,
    Day,
    Month,
}

/// The `struct tm` fields `TclGetDate` reads.
struct Tm {
    year: i64,
    /// 0 to 11.
    mon: i64,
    mday: i64,
    hour: i64,
    min: i64,
    sec: i64,
    wday: i64,
}

fn broken_down(secs: i64, offset: i32) -> Tm {
    let c = Civil::from_secs(secs.saturating_add(i64::from(offset)));
    Tm {
        year: c.year,
        mon: i64::from(c.month) - 1,
        mday: i64::from(c.day),
        hour: c.hour,
        min: c.min,
        sec: c.sec,
        wday: c.weekday,
    }
}

fn is_leap_year(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// `Convert`'s date and time arguments.
#[derive(Clone, Copy)]
struct Fields {
    month: i64,
    day: i64,
    year: i64,
    hours: i64,
    minutes: i64,
    seconds: i64,
    meridian: i64,
}

/// The parser's globals (`yyYear`, `yyHaveDate`, ...), plus the host zone.
struct GetDate<'a> {
    input: &'a [u8],
    at: usize,
    lval: i64,
    local: &'a Zone,
    dst_mode: DstMode,
    day_ordinal: i64,
    day_number: i64,
    month_ordinal: i64,
    have_date: i64,
    have_day: i64,
    have_ordinal_month: i64,
    have_rel: i64,
    have_time: i64,
    have_zone: i64,
    timezone: i64,
    day: i64,
    hour: i64,
    minutes: i64,
    month: i64,
    seconds: i64,
    year: i64,
    meridian: i64,
    rel_month: i64,
    rel_day: i64,
    rel_seconds: i64,
    rel_pointer: Option<Rel>,
}

/// `TclGetDate`: `input` scanned against base time `now`. `gmt` is `-gmt 1`
/// (C's zone `-50000`); `local` is the process's local zone. `None` is C's
/// `-1`, which `clock scan` reports as `unable to convert date-time string`.
pub(super) fn get_date(input: &[u8], now: i64, gmt: bool, local: &Zone) -> Option<i64> {
    let tm = if gmt {
        broken_down(now, 0)
    } else {
        localtime(local, now)
    };
    let mut p = GetDate {
        input,
        at: 0,
        lval: 0,
        local,
        dst_mode: if gmt { DstMode::Off } else { DstMode::Maybe },
        day_ordinal: 0,
        day_number: 0,
        month_ordinal: 0,
        have_date: 0,
        have_day: 0,
        have_ordinal_month: 0,
        have_rel: 0,
        have_time: 0,
        have_zone: 0,
        timezone: if gmt { 0 } else { timezone_west(local, now) },
        day: tm.mday,
        hour: 0,
        minutes: 0,
        month: tm.mon + 1,
        seconds: 0,
        year: tm.year,
        meridian: MER_24,
        rel_month: 0,
        rel_day: 0,
        rel_seconds: 0,
        rel_pointer: None,
    };
    if !p.parse()
        || p.have_time > 1
        || p.have_zone > 1
        || p.have_date > 1
        || p.have_day > 1
        || p.have_ordinal_month > 1
    {
        return None;
    }
    let mut start;
    if p.have_date != 0 || p.have_time != 0 || p.have_day != 0 {
        if p.year < 0 {
            p.year = p.year.wrapping_neg();
        }
        if p.year < 100 {
            p.year += if p.year >= 69 { 1900 } else { 2000 };
        }
        let fields = Fields {
            month: p.month,
            day: p.day,
            year: p.year,
            hours: p.hour,
            minutes: p.minutes,
            seconds: p.seconds,
            meridian: p.meridian,
        };
        start = p.convert(&fields, p.dst_mode)?;
    } else {
        start = now;
        if p.have_rel == 0 {
            start = start.wrapping_sub(tm.hour * 3600 + tm.min * 60 + tm.sec);
        }
    }
    start = start.wrapping_add(p.rel_seconds);
    start = start.wrapping_add(p.relative_month(start, p.rel_month)?);
    start = start.wrapping_add(p.relative_day(start, p.rel_day));
    if p.have_day != 0 && p.have_date == 0 {
        start = start.wrapping_add(p.named_day(start, p.day_ordinal, p.day_number));
    }
    if p.have_ordinal_month != 0 {
        start = start.wrapping_add(p.named_month(start, p.month_ordinal, p.month));
    }
    Some(start)
}

/// `localtime`.
fn localtime(local: &Zone, secs: i64) -> Tm {
    broken_down(secs, local.offset_at(secs))
}

/// `TclpGetTimeZone` with `tm_gmtoff`: minutes west of UTC, DST removed.
fn timezone_west(local: &Zone, secs: i64) -> i64 {
    let west = -i64::from(local.offset_at(secs) / 60);
    if local.is_dst(secs) { west + 60 } else { west }
}

/// `ToSeconds`.
fn to_seconds(hours: i64, minutes: i64, seconds: i64, meridian: i64) -> Option<i64> {
    if !(0..=59).contains(&minutes) || !(0..=59).contains(&seconds) {
        return None;
    }
    let hours = match meridian {
        MER_24 if (0..=23).contains(&hours) => hours,
        MER_AM if (1..=12).contains(&hours) => hours % 12,
        MER_PM if (1..=12).contains(&hours) => hours % 12 + 12,
        _ => return None,
    };
    Some((hours * 60 + minutes) * 60 + seconds)
}

impl GetDate<'_> {
    fn peek(&self) -> u8 {
        self.input.get(self.at).copied().unwrap_or(0)
    }

    /// `yylex`. A byte at or above 0x80 is a negative `char`, which the
    /// driver reads as end of input; so is a NUL.
    fn lex(&mut self) -> i32 {
        loop {
            while matches!(self.peek(), b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
                self.at += 1;
            }
            let c = self.peek();
            if c.is_ascii_digit() {
                let mut count = 0;
                let mut number: i64 = 0;
                while self.peek().is_ascii_digit() {
                    number = number
                        .wrapping_mul(10)
                        .wrapping_add(i64::from(self.peek() - b'0'));
                    self.at += 1;
                    count += 1;
                }
                self.lval = number;
                return if count >= 6 { T_ISOBASE } else { T_UNUMBER };
            }
            if c.is_ascii_alphabetic() {
                let mut word = Vec::with_capacity(19);
                while self.peek().is_ascii_alphabetic() || self.peek() == b'.' {
                    if word.len() < 19 {
                        word.push(self.peek().to_ascii_lowercase());
                    }
                    self.at += 1;
                }
                return self.lookup_word(word);
            }
            self.at += 1;
            if c != b'(' {
                return i32::from(i8::from_ne_bytes([c]));
            }
            let mut depth = 1;
            while depth > 0 {
                let c = self.peek();
                self.at += 1;
                match c {
                    0 => return 0,
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    _ => {}
                }
            }
        }
    }

    fn found(&mut self, token: i32, value: i64) -> i32 {
        self.lval = value;
        token
    }

    /// `LookupWord`: `word` is lower-cased; each step trims it as C does.
    fn lookup_word(&mut self, mut word: Vec<u8>) -> i32 {
        let exact = |table: &[(&str, i32, i64)], word: &[u8]| {
            table
                .iter()
                .find(|(name, _, _)| name.as_bytes() == word)
                .map(|&(_, token, value)| (token, value))
        };
        match word.as_slice() {
            b"am" | b"a.m." => return self.found(T_MERIDIAN, MER_AM),
            b"pm" | b"p.m." => return self.found(T_MERIDIAN, MER_PM),
            _ => {}
        }
        let abbrev = match word.len() {
            3 => true,
            4 if word[3] == b'.' => {
                word.truncate(3);
                true
            }
            _ => false,
        };
        let month_day = if abbrev {
            MONTH_DAY_TABLE
                .iter()
                .find(|(name, _, _)| &name.as_bytes()[..3] == word.as_slice())
                .map(|&(_, token, value)| (token, value))
        } else {
            exact(MONTH_DAY_TABLE, &word)
        };
        if let Some((token, value)) = month_day
            .or_else(|| exact(TIMEZONE_TABLE, &word))
            .or_else(|| exact(UNITS_TABLE, &word))
        {
            return self.found(token, value);
        }
        if word.last() == Some(&b's') {
            word.pop();
            if let Some((token, value)) = exact(UNITS_TABLE, &word) {
                return self.found(token, value);
            }
        }
        if let Some((token, value)) = exact(OTHER_TABLE, &word) {
            return self.found(token, value);
        }
        if let [letter] = word.as_slice()
            && letter.is_ascii_alphabetic()
            && let Some(value) = MILITARY[usize::from(letter - b'a')]
        {
            return self.found(T_ZONE, value);
        }
        let before = word.len();
        word.retain(|&b| b != b'.');
        if word.len() != before
            && let Some((token, value)) = exact(TIMEZONE_TABLE, &word)
        {
            return self.found(token, value);
        }
        T_ID
    }

    /// The AT&T yacc driver of `tclDate.c`. The grammar has no `error`
    /// token, so a syntax error aborts.
    fn parse(&mut self) -> bool {
        let mut states: Vec<i32> = Vec::new();
        let mut values: Vec<i64> = Vec::new();
        let mut state = 0;
        let mut yyval = 0;
        let mut token = -1;
        loop {
            states.push(state);
            values.push(yyval);
            let mut n = PACT[ix(state)];
            if n > YYFLAG {
                if token < 0 {
                    token = self.lex().max(0);
                }
                n += token;
                if (0..YYLAST).contains(&n) && CHK[ix(ACT[ix(n)])] == token {
                    token = -1;
                    yyval = self.lval;
                    state = ACT[ix(n)];
                    continue;
                }
            }
            n = DEF[ix(state)];
            if n == -2 {
                if token < 0 {
                    token = self.lex().max(0);
                }
                // `yyexca`: state 1 accepts at end of input.
                if token == 0 {
                    return true;
                }
                n = 0;
            }
            if n == 0 {
                return false;
            }
            let rule = ix(n);
            let len = ix(R2[rule] >> 1);
            let top = values.len() - 1;
            yyval = values.get(top + 1 - len).copied().unwrap_or(0);
            match self.action(rule, &values, top) {
                Ok(Some(value)) => yyval = value,
                Ok(None) => {}
                Err(()) => return false,
            }
            states.truncate(states.len() - len);
            values.truncate(values.len() - len);
            let lhs = R1[rule];
            let below = states.last().copied().unwrap_or(0);
            let goto = PGO[ix(lhs)] + below + 1;
            state = if goto >= YYLAST || CHK[ix(ACT[ix(goto)])] != -lhs {
                ACT[ix(PGO[ix(lhs)])]
            } else {
                ACT[ix(goto)]
            };
        }
    }

    fn add_rel(&mut self, amount: i64) {
        let slot = match self.rel_pointer {
            Some(Rel::Seconds) => &mut self.rel_seconds,
            Some(Rel::Day) => &mut self.rel_day,
            Some(Rel::Month) | None => &mut self.rel_month,
        };
        *slot = slot.wrapping_add(amount);
    }

    fn set_iso_date(&mut self, base: i64) {
        self.year = base / 10_000;
        self.month = (base % 10_000) / 100;
        self.day = base % 100;
    }

    /// The semantic action of `rule`, with `$k` of an `n`-symbol rule at
    /// `values[top - (n - k)]`. `Ok(Some(v))` sets `$$`; `Err` is `YYABORT`.
    fn action(&mut self, rule: usize, values: &[i64], top: usize) -> Result<Option<i64>, ()> {
        let v = |back: usize| values[top - back];
        match rule {
            3..=10 => self.item(rule),
            12..=24 => self.time_zone_day(rule, &v),
            25..=36 => self.date(rule, &v),
            37..=40 => self.iso_trek(rule, &v)?,
            41..=53 => return Ok(self.relative_number(rule, &v)),
            54 => return Ok(Some(MER_24)),
            55 => return Ok(Some(v(0))),
            _ => {}
        }
        Ok(None)
    }

    /// `item`: count what the string named.
    fn item(&mut self, rule: usize) {
        match rule {
            3 => self.have_time += 1,
            4 => self.have_zone += 1,
            5 => self.have_date += 1,
            6 => self.have_ordinal_month += 1,
            7 => self.have_day += 1,
            8 => self.have_rel += 1,
            9 => {
                self.have_time += 1;
                self.have_date += 1;
            }
            10 => {
                self.have_time += 1;
                self.have_date += 1;
                self.have_rel += 1;
            }
            _ => {}
        }
    }

    /// `time`, `zone` and `day`.
    fn time_zone_day(&mut self, rule: usize, v: &dyn Fn(usize) -> i64) {
        match rule {
            12 => self.set_time(v(1), 0, 0, v(0)),
            13 => self.set_time(v(3), v(1), 0, v(0)),
            14 => {
                self.hour = v(4);
                self.minutes = v(2);
                self.meridian = MER_24;
                self.dst_mode = DstMode::Off;
                self.timezone = v(0) % 100 + (v(0) / 100) * 60;
            }
            15 => self.set_time(v(5), v(3), v(1), v(0)),
            16 => {
                self.set_time(v(6), v(4), v(2), MER_24);
                self.dst_mode = DstMode::Off;
                self.timezone = v(0) % 100 + (v(0) / 100) * 60;
            }
            17 => (self.timezone, self.dst_mode) = (v(1), DstMode::On),
            18 => (self.timezone, self.dst_mode) = (v(0), DstMode::Off),
            19 => (self.timezone, self.dst_mode) = (v(0), DstMode::On),
            20 => (self.day_ordinal, self.day_number) = (1, v(0)),
            21 => (self.day_ordinal, self.day_number) = (1, v(1)),
            22 => (self.day_ordinal, self.day_number) = (v(1), v(0)),
            23 => (self.day_ordinal, self.day_number) = (v(2).wrapping_mul(v(1)), v(0)),
            24 => (self.day_ordinal, self.day_number) = (2, v(0)),
            _ => {}
        }
    }

    fn set_time(&mut self, hour: i64, minutes: i64, seconds: i64, meridian: i64) {
        self.hour = hour;
        self.minutes = minutes;
        self.seconds = seconds;
        self.meridian = meridian;
    }

    /// `date` and `ordMonth`.
    fn date(&mut self, rule: usize, v: &dyn Fn(usize) -> i64) {
        match rule {
            25 => (self.month, self.day) = (v(2), v(0)),
            26 => (self.month, self.day, self.year) = (v(4), v(2), v(0)),
            27 => self.set_iso_date(v(0)),
            28 => (self.day, self.month, self.year) = (v(4), v(2), v(0)),
            29 => (self.month, self.day, self.year) = (v(2), v(0), v(4)),
            30 => (self.month, self.day) = (v(1), v(0)),
            31 => (self.month, self.day, self.year) = (v(3), v(2), v(0)),
            32 => (self.month, self.day) = (v(0), v(1)),
            33 => (self.month, self.day, self.year) = (1, 1, EPOCH),
            34 => (self.month, self.day, self.year) = (v(1), v(2), v(0)),
            35 => (self.month_ordinal, self.month) = (1, v(0)),
            36 => (self.month_ordinal, self.month) = (v(1), v(0)),
            _ => {}
        }
    }

    /// `iso` and `trek`; an ISO zone other than `T` aborts the parse.
    fn iso_trek(&mut self, rule: usize, v: &dyn Fn(usize) -> i64) -> Result<(), ()> {
        match rule {
            37 => {
                if v(1) != hour(-7) {
                    return Err(());
                }
                self.set_iso_date(v(2));
                self.set_iso_time(v(0));
            }
            38 => {
                if v(5) != hour(-7) {
                    return Err(());
                }
                self.set_iso_date(v(6));
                (self.hour, self.minutes, self.seconds) = (v(4), v(2), v(0));
            }
            39 => {
                self.set_iso_date(v(1));
                self.set_iso_time(v(0));
            }
            _ => {
                self.year = v(2) / 1000 + 2323 - 377;
                self.day = 1;
                self.month = 1;
                let days = 365 + i64::from(is_leap_year(self.year));
                self.rel_day = self
                    .rel_day
                    .wrapping_add((v(2) % 1000).wrapping_mul(days) / 1000);
                self.rel_seconds = self.rel_seconds.wrapping_add(v(0).wrapping_mul(144 * 60));
            }
        }
        Ok(())
    }

    fn set_iso_time(&mut self, base: i64) {
        self.hour = base / 10_000;
        self.minutes = (base % 10_000) / 100;
        self.seconds = base % 100;
    }

    /// `relspec`, `relunits`, `sign`, `unit` and `number`; returns `$$`.
    fn relative_number(&mut self, rule: usize, v: &dyn Fn(usize) -> i64) -> Option<i64> {
        match rule {
            41 => {
                self.rel_seconds = self.rel_seconds.wrapping_neg();
                self.rel_month = self.rel_month.wrapping_neg();
                self.rel_day = self.rel_day.wrapping_neg();
            }
            43 => self.add_rel(v(2).wrapping_mul(v(1)).wrapping_mul(v(0))),
            44 | 46 => self.add_rel(v(1).wrapping_mul(v(0))),
            45 | 47 => self.add_rel(v(0)),
            48 => return Some(-1),
            49 => return Some(1),
            50..=52 => {
                self.rel_pointer = Some(match rule {
                    50 => Rel::Seconds,
                    51 => Rel::Day,
                    _ => Rel::Month,
                });
                return Some(v(0));
            }
            53 => {
                if self.have_time != 0 && self.have_date != 0 && self.have_rel == 0 {
                    self.year = v(0);
                } else {
                    self.have_time += 1;
                    let (hour, minutes) = if v(0) < 100 {
                        (v(0), 0)
                    } else {
                        (v(0) / 100, v(0) % 100)
                    };
                    self.set_time(hour, minutes, 0, MER_24);
                }
            }
            _ => {}
        }
        None
    }

    /// `Convert`: a date and time in the parsed zone to clock seconds.
    fn convert(&self, f: &Fields, dst_mode: DstMode) -> Option<i64> {
        let Fields {
            month,
            day,
            year,
            hours,
            minutes,
            seconds,
            meridian,
        } = *f;
        let mut days_in_month = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        if is_leap_year(year) {
            days_in_month[1] = 29;
        }
        if !(1..=12).contains(&month) || !(START_OF_TIME..=END_OF_TIME).contains(&year) || day < 1 {
            return None;
        }
        let months = ix(i32::try_from(month - 1).unwrap_or(0));
        if day > days_in_month[months] {
            return None;
        }
        let mut julian = day - 1 + days_in_month[..months].iter().sum::<i64>();
        if year >= EPOCH {
            julian += (EPOCH..year)
                .map(|y| 365 + i64::from(is_leap_year(y)))
                .sum::<i64>();
        } else {
            julian -= (year..EPOCH)
                .map(|y| 365 + i64::from(is_leap_year(y)))
                .sum::<i64>();
        }
        julian *= SECS_PER_DAY;
        julian = julian.wrapping_add(self.timezone.wrapping_mul(60));
        julian = julian.wrapping_add(to_seconds(hours, minutes, seconds, meridian)?);
        if dst_mode == DstMode::On || (dst_mode == DstMode::Maybe && self.local.is_dst(julian)) {
            julian -= 60 * 60;
        }
        Some(julian)
    }

    /// `DSTcorrect`.
    fn dst_correct(&self, start: i64, future: i64) -> i64 {
        let start_day = (localtime(self.local, start).hour + 1) % 24;
        let future_day = (localtime(self.local, future).hour + 1) % 24;
        future
            .wrapping_sub(start)
            .wrapping_add((start_day - future_day) * 60 * 60)
    }

    /// `NamedDay`.
    fn named_day(&self, start: i64, ordinal: i64, number: i64) -> i64 {
        let tm = localtime(self.local, start);
        let weeks = if ordinal <= 0 { ordinal } else { ordinal - 1 };
        let now = start
            .wrapping_add(SECS_PER_DAY.wrapping_mul((number.wrapping_sub(tm.wday) + 7) % 7))
            .wrapping_add((7 * SECS_PER_DAY).wrapping_mul(weeks));
        self.dst_correct(start, now)
    }

    /// `NamedMonth`.
    fn named_month(&self, start: i64, ordinal: i64, number: i64) -> i64 {
        let tm = localtime(self.local, start);
        let mut year = tm.year.wrapping_add(ordinal);
        if tm.mon < number - 1 {
            year -= 1;
        }
        let first = Fields {
            month: number,
            day: 1,
            year,
            hours: 0,
            minutes: 0,
            seconds: 0,
            meridian: MER_24,
        };
        match self.convert(&first, DstMode::Maybe) {
            Some(now) => self.dst_correct(start, now),
            None => 0,
        }
    }

    /// `RelativeMonth`.
    fn relative_month(&self, start: i64, rel_month: i64) -> Option<i64> {
        if rel_month == 0 {
            return Some(0);
        }
        let tm = localtime(self.local, start);
        let months = (12 * tm.year + tm.mon).wrapping_add(rel_month);
        let year = months / 12;
        let month = months % 12 + 1;
        let mut mday = tm.mday;
        let attempt = |day| {
            let fields = Fields {
                month,
                day,
                year,
                hours: tm.hour,
                minutes: tm.min,
                seconds: tm.sec,
                meridian: MER_24,
            };
            self.convert(&fields, DstMode::Maybe)
        };
        let mut julian = attempt(mday);
        if self.timezone == 0 {
            julian = julian.map(|j| j.wrapping_add(timezone_west(self.local, start) * 60));
        }
        while julian.is_none() && mday > 28 {
            mday -= 1;
            julian = attempt(mday);
        }
        Some(self.dst_correct(start, julian?))
    }

    /// `RelativeDay`.
    fn relative_day(&self, start: i64, rel_day: i64) -> i64 {
        let new = start.wrapping_add(rel_day.wrapping_mul(SECS_PER_DAY));
        self.dst_correct(start, new)
    }
}

#[cfg(test)]
mod tests;

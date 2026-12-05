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

//! Tcl 8.4's `clock`, the C `Tcl_ClockObjCmd` (`tclClock.c` at 8.4.20): four
//! subcommands, glibc `strftime` formatting, and `clock scan` without
//! `-format` ([`super::getdate84`]).

use super::{Civil, CmdError, DEFAULT_FORMAT, MONTHS, Now, OptionTable, ValueOps, WEEKDAYS, Zone};
use tcl_platform::Clock;

const SUBCOMMANDS: OptionTable =
    OptionTable::abbreviating("option", &["clicks", "format", "scan", "seconds"]);
const FORMAT_SWITCHES: OptionTable = OptionTable::abbreviating("switch", &["-format", "-gmt"]);
const SCAN_SWITCHES: OptionTable = OptionTable::abbreviating("switch", &["-base", "-gmt"]);
const FORMAT_USAGE: &str = "clock format clockval ?-format string? ?-gmt boolean?";
const SCAN_USAGE: &str = "clock scan dateString ?-base clockValue? ?-gmt boolean?";

/// `Tcl_GetIndexFromObj`'s message; 8.4 stores no error code with it.
fn lookup(table: &OptionTable, word: &str) -> Result<usize, CmdError> {
    table.index_of(word.as_bytes()).map_err(CmdError::new_bytes)
}

pub(super) fn dispatch<O, V>(
    ops: &mut O,
    args: &[V],
    now: &Now,
    clock: &dyn Clock,
) -> Result<V, CmdError>
where
    O: ValueOps<Value = V>,
{
    let Some((sub, rest)) = args.split_first() else {
        return Err(CmdError::wrong_args("clock option ?arg ...?"));
    };
    let word = ops.try_as_str(sub)?.to_string();
    match lookup(&SUBCOMMANDS, &word)? {
        0 => clicks(ops, rest, now),
        1 => format(ops, rest, clock),
        2 => scan(ops, rest, now, clock),
        _ if rest.is_empty() => Ok(ops.new_int(now.secs)),
        _ => Err(CmdError::wrong_args("clock seconds")),
    }
}

/// `clock clicks ?-milliseconds?`: any prefix of two or more bytes.
fn clicks<O, V>(ops: &mut O, rest: &[V], now: &Now) -> Result<V, CmdError>
where
    O: ValueOps<Value = V>,
{
    match rest {
        [] => Ok(ops.new_int(now.micros)),
        [switch] => {
            let word = ops.try_as_str(switch)?.to_string();
            if word.len() >= 2 && "-milliseconds".starts_with(word.as_str()) {
                Ok(ops.new_int(now.millis))
            } else {
                Err(CmdError::new(format!(
                    "bad switch \"{word}\": must be -milliseconds"
                )))
            }
        }
        _ => Err(CmdError::wrong_args("clock clicks ?-milliseconds?")),
    }
}

/// The switch pairs after the first word, read as C reads them: each
/// switch is looked up before the count is checked.
fn switches<O, V>(
    ops: &mut O,
    rest: &[V],
    table: &OptionTable,
    usage: &str,
) -> Result<Vec<(usize, usize)>, CmdError>
where
    O: ValueOps<Value = V>,
{
    if rest.is_empty() || rest.len() > 5 {
        return Err(CmdError::wrong_args(usage));
    }
    let mut pairs = Vec::new();
    let mut at = 1;
    while rest.len() - at > 1 {
        let word = ops.try_as_str(&rest[at])?.to_string();
        pairs.push((lookup(table, &word)?, at + 1));
        at += 2;
    }
    if at != rest.len() {
        return Err(CmdError::wrong_args(usage));
    }
    Ok(pairs)
}

fn format<O, V>(ops: &mut O, rest: &[V], clock: &dyn Clock) -> Result<V, CmdError>
where
    O: ValueOps<Value = V>,
{
    if rest.is_empty() || rest.len() > 5 {
        return Err(CmdError::wrong_args(FORMAT_USAGE));
    }
    let clockval = ops.as_int(&rest[0])?;
    let mut fmt = DEFAULT_FORMAT.to_string();
    let mut gmt = false;
    for (switch, value) in switches(ops, rest, &FORMAT_SWITCHES, FORMAT_USAGE)? {
        if switch == 0 {
            fmt = ops.try_as_str(&rest[value])?.to_string();
        } else {
            gmt = ops.as_bool(&rest[value])?;
        }
    }
    Ok(ops.new_str(&format_clock(clockval, &fmt, gmt, &Zone::local(clock))?))
}

/// `clock scan dateString ?-base clockValue? ?-gmt boolean?`: C reads
/// `-gmt` as it meets it, then the switch count, then `-base`.
fn scan<O, V>(ops: &mut O, rest: &[V], now: &Now, clock: &dyn Clock) -> Result<V, CmdError>
where
    O: ValueOps<Value = V>,
{
    if rest.is_empty() || rest.len() > 5 {
        return Err(CmdError::wrong_args(SCAN_USAGE));
    }
    let mut base = None;
    let mut gmt = false;
    let mut at = 1;
    while rest.len() - at > 1 {
        let word = ops.try_as_str(&rest[at])?.to_string();
        if lookup(&SCAN_SWITCHES, &word)? == 0 {
            base = Some(at + 1);
        } else {
            gmt = ops.as_bool(&rest[at + 1])?;
        }
        at += 2;
    }
    if at != rest.len() {
        return Err(CmdError::wrong_args(SCAN_USAGE));
    }
    let base = match base {
        Some(index) => ops.as_int(&rest[index])?,
        None => now.secs,
    };
    let input = ops.try_as_str(&rest[0])?.to_string();
    Ok(ops.new_int(scan_free(&input, base, gmt, &Zone::local(clock))?))
}

/// `TclGetDate`, failing with `clock scan`'s message.
fn scan_free(input: &str, base: i64, gmt: bool, local: &Zone) -> Result<i64, CmdError> {
    super::getdate84::get_date(input.as_bytes(), base, gmt, local)
        .ok_or_else(|| CmdError::new(format!("unable to convert date-time string \"{input}\"")))
}

/// The `struct tm` glibc's `strftime` reads.
struct Tm {
    /// `tm_year + 1900`, as C's `int`.
    year: i32,
    /// 0 to 11.
    mon: i32,
    mday: i32,
    hour: i32,
    min: i32,
    sec: i32,
    /// 0 (Sunday) to 6.
    wday: i32,
    /// 0 to 365.
    yday: i32,
    gmtoff: i32,
    zone: String,
    /// `mktime` of these fields in the process zone (`%s`).
    mktime: i64,
}

fn int(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

impl Tm {
    /// `TclpGetDate`: `gmtime` under `-gmt`, else `localtime`.
    fn new(clockval: i64, gmt: bool, local: &Zone) -> Self {
        let reading = if gmt { Zone::gmt() } else { local.clone() }.at(clockval);
        let c = Civil::from_secs(clockval.saturating_add(i64::from(reading.offset)));
        Self {
            year: int(c.year),
            mon: int(i64::from(c.month) - 1),
            mday: int(i64::from(c.day)),
            hour: int(c.hour),
            min: int(c.min),
            sec: int(c.sec),
            wday: int(c.weekday),
            yday: int(c.yearday - 1),
            gmtoff: reading.offset,
            zone: reading.abbreviation,
            mktime: if gmt {
                mktime_standard(local, clockval)
            } else {
                clockval
            },
        }
    }
}

/// glibc's `mktime` in the local zone of `gmtime` fields, whose `tm_isdst`
/// is 0: a result in DST takes the offset of the nearest standard-time probe.
fn mktime_standard(local: &Zone, fields: i64) -> i64 {
    const STRIDE: i64 = 601_200;
    const DELTA_BOUND: i64 = 457_243_209 / 2 + STRIDE;
    let t = local.to_utc(fields).map_or(fields, |r| r.utc);
    if !local.is_dst(t) {
        return t;
    }
    let mut delta = STRIDE;
    while delta < DELTA_BOUND {
        for probe in [t.saturating_sub(delta), t.saturating_add(delta)] {
            if !local.is_dst(probe) {
                return fields.saturating_sub(i64::from(local.offset_at(probe)));
            }
        }
        delta += STRIDE;
    }
    t.saturating_add(3600)
}

/// `clock format`: C's `FormatClock` over `TclpStrftime`.
fn format_clock(clockval: i64, fmt: &str, gmt: bool, local: &Zone) -> Result<String, CmdError> {
    if fmt.is_empty() {
        return Ok(String::new());
    }
    let tm = Tm::new(clockval, gmt, local);
    if fmt.starts_with("%Q") {
        return Ok(stardate(&tm));
    }
    // The C string glibc reads ends at a NUL.
    let c_format = fmt.split('\0').next().unwrap_or_default();
    match strftime(c_format.as_bytes(), &tm, buffer_size(fmt)) {
        Some(out) if !out.is_empty() => Ok(String::from_utf8_lossy(&out).into_owned()),
        _ => Err(CmdError::new(format!("bad format string \"{fmt}\""))),
    }
}

/// `FormatClock`'s guess at the result size; glibc fails a longer result.
fn buffer_size(fmt: &str) -> usize {
    let bytes = fmt.as_bytes();
    1 + bytes
        .iter()
        .enumerate()
        .map(|(i, &b)| match (b, bytes.get(i + 1)) {
            (b'%', Some(b'c')) => 266,
            (b'%', _) => 40,
            _ => 1,
        })
        .sum::<usize>()
}

/// `TclpStrftime`'s `%Q` at the start of the format, which replaces it all.
fn stardate(tm: &Tm) -> String {
    let year = i64::from(tm.year);
    let days = 365 + i64::from(year % 4 == 0 && (year % 100 != 0 || year % 400 == 0));
    format!(
        "Stardate {:2}{:03}.{:01}",
        year + 377 - 2323,
        (i64::from(tm.yday) + 1) * 1000 / days,
        (i64::from(tm.hour) * 60 + i64::from(tm.min)) / 144
    )
}

/// One conversion's flags and width.
#[derive(Clone, Copy)]
struct Spec {
    pad: u8,
    width: i64,
    upper: bool,
    lower: bool,
}

/// The output buffer, failing (glibc's 0) once it would reach `max` bytes.
struct Out {
    bytes: Vec<u8>,
    max: usize,
}

impl Out {
    fn room(&self, incr: i64) -> Option<()> {
        let left = self.max.saturating_sub(self.bytes.len());
        (usize::try_from(incr).unwrap_or(usize::MAX) < left).then_some(())
    }

    fn fill(&mut self, byte: u8, count: i64) {
        let count = usize::try_from(count).unwrap_or(0);
        self.bytes.resize(self.bytes.len() + count, byte);
    }

    /// glibc's `cpy`: `text` right-aligned in the field width.
    fn cpy(&mut self, spec: Spec, text: &[u8]) -> Option<bool> {
        let n = i64::try_from(text.len()).unwrap_or(i64::MAX);
        let delta = spec.width - n;
        self.room(n + delta.max(0))?;
        if delta > 0 {
            self.fill(if spec.pad == b'0' { b'0' } else { b' ' }, delta);
        }
        self.bytes.extend(text.iter().map(|&b| {
            if spec.lower {
                b.to_ascii_lowercase()
            } else if spec.upper {
                b.to_ascii_uppercase()
            } else {
                b
            }
        }));
        Some(true)
    }

    /// `DO_NUMBER`, or `DO_NUMBER_SPACEPAD` when `space`: `value` in at
    /// least `digits` places.
    fn number(&mut self, mut spec: Spec, digits: i64, value: i32, space: bool) -> Option<bool> {
        let digits = digits.max(spec.width);
        if space && spec.pad != b'0' && spec.pad != b'-' {
            spec.pad = b'_';
        }
        let magnitude = value.unsigned_abs().to_string();
        self.signed(spec, digits, value < 0, magnitude.as_bytes())
    }

    /// `do_number_sign_and_padding`.
    fn signed(
        &mut self,
        mut spec: Spec,
        digits: i64,
        negative: bool,
        magnitude: &[u8],
    ) -> Option<bool> {
        let mut body = Vec::with_capacity(magnitude.len() + 1);
        if negative {
            body.push(b'-');
        }
        body.extend_from_slice(magnitude);
        let mut text = body.as_slice();
        let padding = digits - i64::try_from(body.len()).unwrap_or(i64::MAX);
        if spec.pad != b'-' && padding > 0 {
            if spec.pad == b'_' {
                self.room(padding)?;
                self.fill(b' ', padding);
                spec.width = if spec.width > padding {
                    spec.width - padding
                } else {
                    0
                };
            } else {
                self.room(digits)?;
                if negative {
                    text = &text[1..];
                    self.bytes.push(b'-');
                }
                self.fill(b'0', padding);
                spec.width = 0;
            }
        }
        self.cpy(spec, text)
    }
}

/// glibc 2.39's `strftime` in the C locale, bounded to `max` bytes as
/// `FormatClock`'s buffer bounds it; `None` is glibc's 0.
fn strftime(fmt: &[u8], tm: &Tm, max: usize) -> Option<Vec<u8>> {
    let mut out = Out {
        bytes: Vec::new(),
        max,
    };
    let at = |i: usize| fmt.get(i).copied().unwrap_or(0);
    let mut f = 0;
    while f < fmt.len() {
        if fmt[f] != b'%' {
            out.room(1)?;
            out.bytes.push(fmt[f]);
            f += 1;
            continue;
        }
        let mut spec = Spec {
            pad: 0,
            width: -1,
            upper: false,
            lower: false,
        };
        let mut change_case = false;
        loop {
            f += 1;
            match at(f) {
                c @ (b'_' | b'-' | b'0') => spec.pad = c,
                b'^' => spec.upper = true,
                b'#' => change_case = true,
                _ => break,
            }
        }
        if at(f).is_ascii_digit() {
            spec.width = 0;
            while at(f).is_ascii_digit() {
                spec.width = (spec.width * 10 + i64::from(at(f) - b'0')).min(i64::from(i32::MAX));
                f += 1;
            }
        }
        let modifier = match at(f) {
            m @ (b'E' | b'O') => {
                f += 1;
                m
            }
            _ => 0,
        };
        let letter = at(f);
        // `b` reads `#` before rejecting `E`, so `%#Eb` prints `%#EB`.
        if change_case && matches!(letter, b'b' | b'h') {
            spec.upper = true;
        }
        let converted = conversion(&mut out, tm, spec, change_case, modifier, letter)?;
        // glibc prints a rejected conversion from the nearest `%` through the
        // letter; a `%` at the end of the format has no letter.
        let last = if letter == 0 { f - 1 } else { f };
        if !converted {
            let first = fmt[..=last].iter().rposition(|&b| b == b'%').unwrap_or(0);
            out.cpy(spec, &fmt[first..=last])?;
        }
        f = last + 1;
    }
    Some(out.bytes)
}

/// A sub-format (`%c`, `%D`, ...) padded as one field; of the case flags
/// only `^` reaches it.
fn subformat(out: &mut Out, tm: &Tm, spec: Spec, sub: &str) -> Option<bool> {
    let text = strftime(sub.as_bytes(), tm, usize::MAX)?;
    out.cpy(
        Spec {
            lower: false,
            ..spec
        },
        &text,
    )
}

/// `iso_week_days`.
fn iso_week_days(yday: i32, wday: i32) -> i32 {
    let big_enough_multiple_of_7 = (366 / 7 + 2) * 7;
    yday - (yday - wday + 4 + big_enough_multiple_of_7) % 7 + 4 - 1
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// The ISO 8601 week-based year, and the days since its week 1 began.
fn iso_year_days(tm: &Tm) -> (i32, i32) {
    let mut year = tm.year;
    let mut days = iso_week_days(tm.yday, tm.wday);
    if days < 0 {
        year = year.wrapping_sub(1);
        days = iso_week_days(tm.yday + 365 + i32::from(is_leap(year)), tm.wday);
    } else {
        let next = iso_week_days(tm.yday - (365 + i32::from(is_leap(year))), tm.wday);
        if next >= 0 {
            year = year.wrapping_add(1);
            days = next;
        }
    }
    (year, days)
}

/// Whether glibc's `bad_format` rejects `modifier` before `letter`.
fn rejects(modifier: u8, letter: u8) -> bool {
    match modifier {
        b'E' => matches!(
            letter,
            b'%' | b'a'
                | b'A'
                | b'b'
                | b'h'
                | b'B'
                | b'D'
                | b'd'
                | b'e'
                | b'F'
                | b'H'
                | b'I'
                | b'k'
                | b'l'
                | b'j'
                | b'M'
                | b'm'
                | b'S'
                | b'U'
                | b'V'
                | b'g'
                | b'G'
                | b'W'
                | b'w'
        ),
        b'O' => matches!(
            letter,
            b'%' | b'a' | b'A' | b'c' | b'x' | b'D' | b'F' | b'X' | b'Y'
        ),
        _ => false,
    }
}

/// One conversion; `Some(false)` sends it to glibc's `bad_format`.
fn conversion(
    out: &mut Out,
    tm: &Tm,
    mut spec: Spec,
    change_case: bool,
    modifier: u8,
    letter: u8,
) -> Option<bool> {
    if rejects(modifier, letter) {
        return Some(false);
    }
    if change_case && matches!(letter, b'a' | b'A' | b'b' | b'h' | b'B') {
        spec.upper = true;
        spec.lower = false;
    }
    let hour12 = match tm.hour {
        h if h > 12 => h - 12,
        0 => 12,
        h => h,
    };
    let weekday = WEEKDAYS[usize::try_from(tm.wday).unwrap_or(0) % 7];
    let month = MONTHS[usize::try_from(tm.mon).unwrap_or(0) % 12];
    match letter {
        b'%' => out.cpy(spec, b"%"),
        b'a' => out.cpy(spec, &weekday.as_bytes()[..3]),
        b'A' => out.cpy(spec, weekday.as_bytes()),
        b'b' | b'h' => out.cpy(spec, &month.as_bytes()[..3]),
        b'B' => out.cpy(spec, month.as_bytes()),
        b'c' => subformat(out, tm, spec, "%a %b %e %H:%M:%S %Y"),
        b'C' => out.number(spec, 1, tm.year / 100 - i32::from(tm.year % 100 < 0), false),
        b'x' | b'D' => subformat(out, tm, spec, "%m/%d/%y"),
        b'd' => out.number(spec, 2, tm.mday, false),
        b'e' => out.number(spec, 2, tm.mday, true),
        b'F' => subformat(out, tm, spec, "%Y-%m-%d"),
        b'H' => out.number(spec, 2, tm.hour, false),
        b'I' => out.number(spec, 2, hour12, false),
        b'k' => out.number(spec, 2, tm.hour, true),
        b'l' => out.number(spec, 2, hour12, true),
        b'j' => out.number(spec, 3, tm.yday + 1, false),
        b'M' => out.number(spec, 2, tm.min, false),
        b'm' => out.number(spec, 2, tm.mon + 1, false),
        b'n' => out.cpy(spec, b"\n"),
        b't' => out.cpy(spec, b"\t"),
        b'P' | b'p' => {
            if letter == b'P' || change_case {
                spec.lower = true;
            }
            if change_case {
                spec.upper = false;
            }
            out.cpy(spec, if tm.hour > 11 { b"PM" } else { b"AM" })
        }
        b'R' => subformat(out, tm, spec, "%H:%M"),
        b'r' => subformat(out, tm, spec, "%I:%M:%S %p"),
        b'S' => out.number(spec, 2, tm.sec, false),
        b's' => {
            let magnitude = tm.mktime.unsigned_abs().to_string();
            out.signed(spec, 1, tm.mktime < 0, magnitude.as_bytes())
        }
        b'X' | b'T' => subformat(out, tm, spec, "%H:%M:%S"),
        b'u' => out.number(spec, 1, (tm.wday - 1 + 7) % 7 + 1, false),
        b'U' => out.number(spec, 2, (tm.yday - tm.wday + 7) / 7, false),
        b'V' => out.number(spec, 2, iso_year_days(tm).1 / 7 + 1, false),
        b'g' => out.number(spec, 2, (iso_year_days(tm).0 % 100 + 100) % 100, false),
        b'G' => out.number(spec, 1, iso_year_days(tm).0, false),
        b'W' => out.number(spec, 2, (tm.yday - (tm.wday - 1 + 7) % 7 + 7) / 7, false),
        b'w' => out.number(spec, 1, tm.wday, false),
        b'Y' => out.number(spec, 1, tm.year, false),
        b'y' => out.number(
            spec,
            2,
            (tm.year.wrapping_sub(1900) % 100 + 100) % 100,
            false,
        ),
        b'Z' => {
            if change_case {
                spec.upper = false;
                spec.lower = true;
            }
            out.cpy(spec, tm.zone.as_bytes())
        }
        b'z' => {
            let mut diff = tm.gmtoff;
            if diff < 0 {
                out.cpy(spec, b"-")?;
                diff = -diff;
            } else {
                out.cpy(spec, b"+")?;
            }
            diff /= 60;
            out.number(spec, 4, (diff / 60) * 100 + diff % 60, false)
        }
        _ => Some(false),
    }
}

#[cfg(test)]
mod tests;

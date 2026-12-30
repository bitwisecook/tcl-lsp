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

use super::format_scan::invalid_field;
use super::{Civil, ClockArgs, Unit, Zone, add_units, days_from_civil, days_in_month, overflow};
use crate::error::CmdError;
use tcl_dialect::TclVersion;

#[derive(Clone, Copy)]
enum Kind<'a> {
    Number(i64),
    Word(&'a str),
    Punctuation(u8),
}

#[derive(Clone, Copy)]
struct Token<'a> {
    kind: Kind<'a>,
    /// Where an error at this token starts.
    blamed_from: usize,
    start: usize,
    end: usize,
}

#[derive(Clone, Copy, Default)]
struct Date {
    year: Option<i64>,
    month: Option<i64>,
    day: Option<i64>,
}

impl Date {
    fn new(year: Option<i64>, month: Option<i64>, day: i64) -> Self {
        Self {
            year,
            month,
            day: Some(day),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Time {
    hour: i64,
    minute: i64,
    second: i64,
    pm: Option<bool>,
}

#[derive(Default)]
struct Fields {
    weekday: Option<(i64, i64)>,
    ordinal_month: Option<(i64, i64)>,
    date: Option<Date>,
    time: Option<Time>,
    offset: Option<i64>,
    relative: [i128; 3],
}

fn parse_error(input: &str, start: usize, end: usize) -> CmdError {
    CmdError::with_error_code(
        format!(
            "unable to convert date-time string \"{input}\": syntax error (characters {start}-{end})"
        ),
        "TCL VALUE DATE PARSE",
    )
}

fn duplicate(input: &str, field: &str) -> CmdError {
    CmdError::with_error_code(
        format!("unable to convert date-time string \"{input}\": more than one {field} in string"),
        "TCL VALUE DATE MULTIPLE",
    )
}

fn tokenize(input: &str, release: TclVersion) -> Result<Vec<Token<'_>>, CmdError> {
    // Before 9.0 an error's range starts with the blanks before its token.
    let counts_blanks = release < TclVersion::V9_0;
    let mut blamed_from = 0;
    let mut tokens = Vec::new();
    let mut at = 0;
    let bytes = input.as_bytes();
    while let Some(&byte) = bytes.get(at) {
        let start = at;
        at += 1;
        let kind = match byte {
            b if b.is_ascii_whitespace() => continue,
            b if b.is_ascii_digit() => {
                while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                    at += 1;
                }
                Kind::Number(
                    input[start..at]
                        .parse()
                        .map_err(|_| parse_error(input, start, start + 1))?,
                )
            }
            b if b.is_ascii_alphabetic() => {
                while bytes
                    .get(at)
                    .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'.')
                {
                    at += 1;
                }
                Kind::Word(&input[start..at])
            }
            b'(' => {
                let mut depth = 1;
                while depth > 0 {
                    match bytes.get(at) {
                        Some(b'(') => depth += 1,
                        Some(b')') => depth -= 1,
                        Some(_) => {}
                        None => return Err(parse_error(input, start, at)),
                    }
                    at += 1;
                }
                continue;
            }
            b => Kind::Punctuation(b),
        };
        tokens.push(Token {
            kind,
            blamed_from: if counts_blanks { blamed_from } else { start },
            start,
            end: at - 1,
        });
        blamed_from = at;
    }
    Ok(tokens)
}

fn month(word: &str) -> Option<i64> {
    super::MONTHS.iter().zip(1..).find_map(|(name, number)| {
        let word = word.strip_suffix('.').unwrap_or(word);
        (word.eq_ignore_ascii_case(name)
            || word.eq_ignore_ascii_case(&name[..3])
            || (number == 9 && word.eq_ignore_ascii_case("sept")))
        .then_some(number)
    })
}

fn weekday(word: &str) -> Option<i64> {
    let word = word.strip_suffix('.').unwrap_or(word);
    match word.to_ascii_lowercase().as_str() {
        "tues" => Some(2),
        "wednes" => Some(3),
        "thur" | "thurs" => Some(4),
        _ => super::WEEKDAYS.iter().zip(0..).find_map(|(name, number)| {
            (word.eq_ignore_ascii_case(name) || word.eq_ignore_ascii_case(&name[..3]))
                .then_some(number)
        }),
    }
}

fn meridian(word: &str) -> Option<bool> {
    match word.to_ascii_lowercase().as_str() {
        "am" | "a.m." => Some(false),
        "pm" | "p.m." => Some(true),
        _ => None,
    }
}

fn relative_unit(word: &str) -> Option<(usize, i128)> {
    let word = word.strip_suffix('s').unwrap_or(word);
    Some(match word {
        "year" => (0, 12),
        "month" => (0, 1),
        "fortnight" => (1, 14),
        "week" => (1, 7),
        "day" => (1, 1),
        "hour" => (2, 3600),
        "minute" | "min" => (2, 60),
        "second" | "sec" => (2, 1),
        _ => return None,
    })
}

pub(super) fn offset(word: &str, release: TclVersion) -> Option<i64> {
    let modern = !matches!(release, TclVersion::V8_4 | TclVersion::V8_5);
    // 8.6 and 9.1 cut the half hours off in their table.
    let half = if matches!(release, TclVersion::V8_6 | TclVersion::V9_1) {
        0
    } else {
        30
    };
    let minutes = match word {
        "akst" | "akdt" if !modern => return None,
        "gmt" | "ut" | "utc" | "uct" | "wet" => 0,
        "wat" => -60,
        "at" => -120,
        "nft" | "nst" => -180 - half,
        "ndt" => -120 - half,
        "ast" | "edt" => -240,
        "adt" => -180,
        "est" | "cdt" => -300,
        "cst" | "mdt" => -360,
        "mst" | "pdt" => -420,
        "pst" | "ydt" | "akdt" => -480,
        "yst" | "akst" | "hdt" => -540,
        "hst" | "cat" | "ahst" => -600,
        "nt" => -660,
        "idlw" => -720,
        "bst" | "cet" | "met" | "mewt" | "swt" | "fwt" => 60,
        "cest" | "mest" | "sst" | "fst" | "eet" => 120,
        "bt" => 180,
        "it" => 180 + half,
        "zp4" => 240,
        "ist" => 300 + half,
        "zp5" => 300,
        "zp6" => 360,
        "wast" => 420,
        "jt" => 420 + half,
        "wadt" | "cct" => 480,
        "jst" | "kst" => 540,
        "cast" => 540 + half,
        "jdt" | "kdt" | "east" | "gst" => 600,
        "cadt" => 600 + half,
        "eadt" => 660,
        "nzt" | "nzst" | "idle" => 720,
        "nzdt" => 780,
        _ => {
            let east = match word.as_bytes() {
                [letter @ b'a'..=b'i'] => i64::from(letter - b'a' + 1) * 60,
                [letter @ b'k'..=b'm'] => i64::from(letter - b'a') * 60,
                [letter @ b'n'..=b'y'] => -i64::from(letter - b'n' + 1) * 60,
                [b'z'] => 0,
                _ => return None,
            };
            // 8.4 has the military letters the other way round.
            if release == TclVersion::V8_4 {
                -east
            } else {
                east
            }
        }
    };
    Some(minutes * 60)
}

/// Whether a zone's name already says summer time, which `dst` cannot repeat.
fn is_daylight(zone: &str) -> bool {
    matches!(
        zone,
        "bst"
            | "ndt"
            | "adt"
            | "edt"
            | "cdt"
            | "mdt"
            | "pdt"
            | "ydt"
            | "akdt"
            | "hdt"
            | "cest"
            | "mest"
            | "sst"
            | "fst"
            | "wadt"
            | "jdt"
            | "kdt"
            | "cadt"
            | "eadt"
            | "nzdt"
    )
}

impl Fields {
    fn date(&mut self, input: &str, date: Date) -> Result<(), CmdError> {
        if self.date.replace(date).is_some() {
            return Err(duplicate(input, "date"));
        }
        Ok(())
    }

    fn time(&mut self, input: &str, time: Time) -> Result<(), CmdError> {
        if self.time.replace(time).is_some() {
            return Err(duplicate(input, "time of day"));
        }
        Ok(())
    }

    fn zone(&mut self, input: &str, offset: i64) -> Result<(), CmdError> {
        if self.offset.replace(offset).is_some() {
            return Err(duplicate(input, "time zone"));
        }
        Ok(())
    }

    fn relative(&mut self, unit: (usize, i128), count: i64, ago: bool) {
        let (index, scale) = unit;
        let limit = 1i128 << 60;
        let delta = (i128::from(count) * scale).clamp(-limit, limit);
        self.relative[index] = (self.relative[index] + delta).clamp(-limit, limit);
        if ago {
            self.relative = self.relative.map(|count| -count);
        }
    }
}

fn parse_absolute(
    input: &str,
    remaining: &[Kind<'_>],
    fields: &mut Fields,
) -> Result<usize, CmdError> {
    use Kind::{Number as N, Punctuation as P, Word as W};

    Ok(match remaining {
        [N(year), P(b'-'), N(month), P(b'-'), N(day), ..] => {
            fields.date(input, Date::new(Some(*year), Some(*month), *day))?;
            5
        }
        [N(day), P(b'-'), W(name), P(b'-'), N(year), ..] if month(name).is_some() => {
            fields.date(input, Date::new(Some(*year), month(name), *day))?;
            5
        }
        [N(month), P(b'/'), N(day), ..] => {
            let year = match remaining.get(3..5) {
                Some([P(b'/'), N(year)]) => Some(*year),
                _ => None,
            };
            fields.date(input, Date::new(year, Some(*month), *day))?;
            if year.is_some() { 5 } else { 3 }
        }
        [N(hour), P(b':'), N(minute), ..] => {
            let (second, length) = match remaining.get(3..5) {
                Some([P(b':'), N(second)]) => (*second, 5),
                _ => (0, 3),
            };
            let pm = match remaining.get(length) {
                Some(W(word)) => meridian(word),
                _ => None,
            };
            fields.time(
                input,
                Time {
                    hour: *hour,
                    minute: *minute,
                    second,
                    pm,
                },
            )?;
            length + usize::from(pm.is_some())
        }
        [N(hour), W(word), ..] if meridian(word).is_some() => {
            fields.time(
                input,
                Time {
                    hour: *hour,
                    pm: meridian(word),
                    ..Time::default()
                },
            )?;
            2
        }
        [W(name), N(day), ..] if month(name).is_some() => {
            let year = match remaining.get(2..4) {
                Some([P(b','), N(year)]) => Some(*year),
                _ => None,
            };
            fields.date(input, Date::new(year, month(name), *day))?;
            if year.is_some() { 4 } else { 2 }
        }
        [N(day), W(name), rest @ ..] if month(name).is_some() => {
            let year = match rest {
                [N(year), ..] => Some(*year),
                _ => None,
            };
            fields.date(input, Date::new(year, month(name), *day))?;
            2 + usize::from(year.is_some())
        }
        [W(word), ..] if word.eq_ignore_ascii_case("epoch") => {
            fields.date(input, Date::new(Some(1970), Some(1), 1))?;
            1
        }
        [W(word), N(_), ..] if fields.date.is_some() && word.eq_ignore_ascii_case("t") => 1,
        _ => 0,
    })
}

fn parse_relative(remaining: &[Kind<'_>], fields: &mut Fields) -> Option<usize> {
    use Kind::{Number as N, Punctuation as P, Word as W};

    let (length, count, word) = match remaining {
        [P(sign @ (b'+' | b'-')), N(count), W(unit), ..] => {
            (3, if *sign == b'-' { -*count } else { *count }, *unit)
        }
        [N(count), W(unit), ..] => (2, *count, *unit),
        [W(next), N(count), W(unit), ..] if next.eq_ignore_ascii_case("next") => (3, *count, *unit),
        [W(next), W(unit), ..] if next.eq_ignore_ascii_case("next") => (2, 1, *unit),
        [W(last), W(unit), ..] if last.eq_ignore_ascii_case("last") => (2, -1, *unit),
        [W(word), ..] => (1, 1, *word),
        _ => return None,
    };
    let unit = match word.to_ascii_lowercase().as_str() {
        "tomorrow" if length == 1 => (1, 1),
        "yesterday" if length == 1 => (1, -1),
        "today" | "now" | "this" if length == 1 => (2, 0),
        unit => relative_unit(unit)?,
    };
    let ago = matches!(remaining.get(length), Some(W(word)) if word.eq_ignore_ascii_case("ago"));
    fields.relative(unit, count, ago);
    Some(length + usize::from(ago))
}

fn parse_other(
    input: &str,
    remaining: &[Kind<'_>],
    fields: &mut Fields,
    token: Token<'_>,
    release: TclVersion,
) -> Result<usize, CmdError> {
    use Kind::{Number as N, Punctuation as P, Word as W};

    Ok(match remaining {
        [P(sign @ (b'+' | b'-')), N(offset), ..] if fields.time.is_some() => {
            let ahead = if *sign == b'-' { -1 } else { 1 };
            if *offset > 9999 {
                return Err(parse_error(input, token.blamed_from, token.end));
            }
            let offset = if *offset < 100 {
                *offset * 100
            } else {
                *offset
            };
            fields.zone(input, ahead * (offset / 100 * 3600 + offset % 100 * 60))?;
            2
        }
        [W(word), rest @ ..]
            if offset(&word.to_ascii_lowercase().replace('.', ""), release).is_some() =>
        {
            let mut value =
                offset(&word.to_ascii_lowercase().replace('.', ""), release).unwrap_or_default();
            let dst = !is_daylight(&word.to_ascii_lowercase())
                && matches!(rest, [W(word), ..] if word.eq_ignore_ascii_case("dst"));
            if dst {
                value += 3600;
            }
            fields.zone(input, value)?;
            1 + usize::from(dst)
        }
        [N(year), ..]
            if fields.time.is_some()
                && fields.date.as_ref().is_some_and(|date| date.year.is_none()) =>
        {
            if let Some(date) = fields.date.as_mut() {
                date.year = Some(*year);
            }
            1
        }
        [N(number), ..]
            if matches!(token.end - token.start + 1, 6 | 8) && fields.date.is_none() =>
        {
            fields.date(
                input,
                Date::new(
                    Some(*number / 10_000),
                    Some(*number / 100 % 100),
                    *number % 100,
                ),
            )?;
            1
        }
        [N(number), ..]
            if token.end - token.start == 5 && fields.date.is_some() && fields.time.is_none() =>
        {
            fields.time(
                input,
                Time {
                    hour: *number / 10_000,
                    minute: *number / 100 % 100,
                    second: *number % 100,
                    pm: None,
                },
            )?;
            1
        }
        [N(number), ..] if fields.time.is_none() => {
            let (hour, minute) = if token.end - token.start < 2 {
                (*number, 0)
            } else {
                (*number / 100, *number % 100)
            };
            fields.time(
                input,
                Time {
                    hour,
                    minute,
                    ..Time::default()
                },
            )?;
            1
        }
        _ => {
            return Err(parse_error(input, token.blamed_from, token.end));
        }
    })
}

fn parse_ordinal(
    input: &str,
    remaining: &[Kind<'_>],
    fields: &mut Fields,
) -> Result<usize, CmdError> {
    use Kind::{Number as N, Punctuation as P, Word as W};

    let (length, count, word) = match remaining {
        [W(next), N(count), W(word), ..] if next.eq_ignore_ascii_case("next") => (3, *count, *word),
        [W(next), W(word), ..] if next.eq_ignore_ascii_case("next") => (2, 2, *word),
        [W(last), W(word), ..] if last.eq_ignore_ascii_case("last") => (2, -1, *word),
        [P(sign @ (b'+' | b'-')), N(count), W(word), ..] => {
            (3, if *sign == b'-' { -*count } else { *count }, *word)
        }
        [N(count), W(word), ..] => (2, *count, *word),
        [W(word), P(b','), ..] => (2, 1, *word),
        [W(word), ..] => (1, 1, *word),
        _ => return Ok(0),
    };
    if let Some(day) = weekday(word) {
        if fields.weekday.replace((day, count)).is_some() {
            return Err(duplicate(input, "day of week"));
        }
        return Ok(length);
    }
    if let [W(next), ..] = remaining
        && next.eq_ignore_ascii_case("next")
        && let Some(month) = month(word)
    {
        if fields
            .ordinal_month
            .replace((month, if length == 2 { 1 } else { count }))
            .is_some()
        {
            return Err(duplicate(input, "ordinal month"));
        }
        return Ok(length);
    }
    Ok(0)
}

fn parse(input: &str, release: TclVersion) -> Result<Fields, CmdError> {
    let tokens = tokenize(input, release)?;
    let kinds: Vec<_> = tokens.iter().map(|token| token.kind).collect();
    let mut fields = Fields::default();
    let mut at = 0;
    while at < kinds.len() {
        let remaining = &kinds[at..];
        let absolute = parse_absolute(input, remaining, &mut fields)?;
        if absolute != 0 {
            at += absolute;
            continue;
        }
        if let Some(relative) = parse_relative(remaining, &mut fields) {
            at += relative;
            continue;
        }
        let ordinal = parse_ordinal(input, remaining, &mut fields)?;
        at += if ordinal == 0 {
            parse_other(input, remaining, &mut fields, tokens[at], release)?
        } else {
            ordinal
        };
    }
    Ok(fields)
}

fn clock_int(value: i64, release: TclVersion) -> i32 {
    if release == TclVersion::V9_0 {
        return i32::try_from(value).unwrap_or(i32::MAX);
    }
    // The older parser and the 9.1.0 reference retain only the low 32 bits.
    let [a, b, c, d, ..] = value.to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

fn time_error(field: &str, description: &str) -> CmdError {
    CmdError::with_error_code(
        format!("unable to convert input string: invalid time{description}"),
        format!("CLOCK invInpStr {field}"),
    )
}

impl Time {
    fn seconds(self, validate: bool, release: TclVersion) -> Result<i64, CmdError> {
        let hour = i64::from(clock_int(self.hour, release));
        let minute = i64::from(clock_int(self.minute, release));
        let second = i64::from(clock_int(self.second, release));
        if validate {
            let valid_hour = if self.pm.is_some() {
                (1..=12).contains(&hour)
            } else {
                (0..=24).contains(&hour)
            };
            if !valid_hour {
                return Err(time_error("hour", " (hour)"));
            }
            if !(0..60).contains(&minute) {
                return Err(time_error("minutes", " (minutes)"));
            }
            if hour == 24 && (minute != 0 || second != 0) {
                return Err(time_error("time", ""));
            }
            if !(0..60).contains(&second) {
                return Err(time_error("seconds", ""));
            }
        }
        let hour = match self.pm {
            Some(pm) => (if hour == 12 { 0 } else { hour }) + i64::from(pm) * 12,
            None => hour,
        };
        Ok(hour * 3600 + minute * 60 + second)
    }
}

pub(super) fn scan(
    input: &str,
    args: &ClockArgs,
    zone: &Zone,
    release: TclVersion,
) -> Result<i64, CmdError> {
    let fields = parse(input, release)?;
    let base_local = args
        .base
        .checked_add(i64::from(zone.offset_at(args.base)))
        .ok_or_else(overflow)?;
    let base = Civil::from_secs(base_local);
    let date_supplied = fields.date.is_some();
    let [months, days, seconds] = fields.relative;
    if !date_supplied
        && fields.time.is_none()
        && fields.offset.is_none()
        && fields.weekday.is_none()
        && fields.ordinal_month.is_none()
        && fields.relative == [0; 3]
    {
        // An empty string is midnight in 8.4, as a date without a time is.
        return if release == TclVersion::V8_4 {
            Ok(zone.to_utc(base_local - base_local.rem_euclid(86_400))?.utc)
        } else {
            Ok(args.base)
        };
    }
    let fixed = fields.offset.map(Zone::scan_offset).transpose()?;
    let zone = fixed.as_ref().unwrap_or(zone);
    let local = absolute_local(&fields, &base, args, release)?;
    let resolved = zone.to_utc(local)?;
    if resolved.in_gap && args.validate && release >= TclVersion::V9_0 {
        return Err(time_error(
            "out-of-time",
            " (does not exist in this time-zone)",
        ));
    }
    let mut utc = relative_add(resolved.utc, months, Unit::Months, zone)?;
    utc = relative_add(utc, days, Unit::Days, zone)?;
    if let Some((target, count)) = fields.ordinal_month {
        let current = local_civil(utc, zone)?;
        let difference = i128::from((target - i64::from(current.month) - 1).rem_euclid(12) + 1);
        utc = relative_add(
            utc,
            difference + 12 * (i128::from(count) - 1),
            Unit::Months,
            zone,
        )?;
    }
    if let Some((target, ordinal)) = fields.weekday {
        let current = local_civil(utc, zone)?.weekday;
        if date_supplied {
            if args.validate && target != current {
                return Err(invalid_field("day of week"));
            }
        } else {
            let weeks = i128::from(ordinal) - i128::from(ordinal > 0);
            let days = i128::from((target - current).rem_euclid(7)) + weeks * 7;
            utc = relative_add(utc, days, Unit::Days, zone)?;
        }
    }
    utc = relative_add(utc, seconds, Unit::Seconds, zone)?;
    if Civil::from_secs(utc).year.unsigned_abs() > u64::from(i32::MAX.unsigned_abs()) {
        return Err(invalid_field("year"));
    }
    Ok(utc)
}

fn absolute_local(
    fields: &Fields,
    base: &Civil,
    args: &ClockArgs,
    release: TclVersion,
) -> Result<i64, CmdError> {
    let date_supplied = fields.date.is_some();
    let date = fields.date.unwrap_or_default();
    let mut year = match date.year {
        Some(year) => i64::from(i32::try_from(year).map_err(|_| invalid_field("year"))?),
        None => base.year,
    };
    if date.year.is_some() && year < 100 {
        let cutoff = if release >= TclVersion::V9_0 { 38 } else { 69 };
        year += if year >= cutoff { 1900 } else { 2000 };
    }
    let month = date
        .month
        .map(|value| clock_int(value, release))
        .map_or(i64::from(base.month), i64::from);
    let day = date
        .day
        .map(|value| clock_int(value, release))
        .map_or(i64::from(base.day), i64::from);
    let [months, days, _] = fields.relative;
    if args.validate && !(1..=12).contains(&month) {
        return Err(invalid_field("month"));
    }
    year += (month - 1).div_euclid(12);
    let month = u32::try_from((month - 1).rem_euclid(12) + 1).map_err(|_| overflow())?;
    if args.validate && !(1..=i64::from(days_in_month(year, month))).contains(&day) {
        return Err(invalid_field("day"));
    }
    let tod = match fields.time {
        Some(time) => time.seconds(args.validate, release)?,
        None if date_supplied
            || months != 0
            || days != 0
            || fields.weekday.is_some()
            || fields.ordinal_month.is_some() =>
        {
            0
        }
        None => base.tod,
    };
    let local = (i128::from(days_from_civil(year, month, 1)) + i128::from(day) - 1) * 86_400
        + i128::from(tod);
    i64::try_from(local).map_err(|_| overflow())
}

fn local_civil(utc: i64, zone: &Zone) -> Result<Civil, CmdError> {
    utc.checked_add(i64::from(zone.offset_at(utc)))
        .map(Civil::from_secs)
        .ok_or_else(overflow)
}

fn relative_add(utc: i64, count: i128, unit: Unit, zone: &Zone) -> Result<i64, CmdError> {
    if count == 0 {
        return Ok(utc);
    }
    let count = i64::try_from(count).map_err(|_| invalid_field("year"))?;
    add_units(utc, count, unit, zone).map_err(|_| invalid_field("year"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan_at_epoch(input: &str, release: TclVersion) -> Result<i64, CmdError> {
        let args = ClockArgs {
            base: 0,
            format: None,
            gmt: true,
            locale: None,
            timezone: None,
            validate: true,
        };
        scan(input, &args, &Zone::gmt(), release)
    }

    #[test]
    fn half_hour_zones_follow_the_reference_release() {
        for (name, tcl90, tcl91) in [
            ("nft", 55_800, 54_000),
            ("nst", 55_800, 54_000),
            ("ndt", 52_200, 50_400),
            ("it", 30_600, 32_400),
            ("ist", 23_400, 25_200),
            ("jt", 16_200, 18_000),
            ("cast", 9_000, 10_800),
            ("cadt", 5_400, 7_200),
        ] {
            let input = format!("12:00 {name}");
            assert_eq!(scan_at_epoch(&input, TclVersion::V9_0).unwrap(), tcl90);
            assert_eq!(scan_at_epoch(&input, TclVersion::V9_1).unwrap(), tcl91);
        }
    }

    #[test]
    fn oversized_fields_cannot_wrap_into_valid_dates_in_tcl90() {
        for (input, error) in [
            ("4294967308:00:00", "hour"),
            ("12:4294967301:00", "minutes"),
            ("12:00:4294967301", "seconds"),
            ("4294967297/02/2026", "month"),
            ("02/4294967297/2026", "day"),
            ("2026-4294967297-03", "month"),
            ("Jan 4294967297 2026", "day"),
            ("02/03/4294969322", "year"),
            ("4294969322-02-03", "year"),
            ("3-Feb-4294969322", "year"),
            ("Feb 3, 4294969322", "year"),
            ("3 Feb 4294969322", "year"),
            ("Feb 3 12:00 4294969322", "year"),
            ("9223372036854775807 years", "year"),
            ("9223372036854775807 seconds", "year"),
        ] {
            let error_code = format!("CLOCK invInpStr {error}");
            assert_eq!(
                scan_at_epoch(input, TclVersion::V9_0)
                    .unwrap_err()
                    .error_code(),
                Some(error_code.as_str()),
                "{input}",
            );
        }
        assert_eq!(
            scan_at_epoch("4294967308:00:00", TclVersion::V9_1).unwrap(),
            43_200
        );
        assert_eq!(
            scan_at_epoch("9223372036854775808 seconds", TclVersion::V9_0)
                .unwrap_err()
                .error_code(),
            Some("TCL VALUE DATE PARSE"),
        );
        assert_eq!(
            scan_at_epoch("4294967297 minutes", TclVersion::V9_0).unwrap(),
            257_698_037_820
        );
    }
}

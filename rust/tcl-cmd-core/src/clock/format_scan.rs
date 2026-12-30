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

//! `clock scan -format`: matching the input and settling the fields it gave.

use tcl_dialect::TclVersion;

use super::conversion::{
    DAY, EPOCH_JDN, Instant, Locale, RODDENBERRY, calendar, changeover, group, is_rendered,
    julian_day, julian_day_of_week, julian_day_of_year,
};
use super::is_leap;
use crate::error::CmdError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Seconds,
    LocalSeconds,
    JulianDay,
    Era,
    Century,
    YearOfCentury,
    Month,
    DayOfMonth,
    DayOfYear,
    IsoCentury,
    IsoYearOfCentury,
    IsoWeek,
    DayOfWeek,
    Hour,
    Hour12,
    Minute,
    Second,
    Afternoon,
}

const FIELDS: usize = Field::Afternoon as usize + 1;

/// The fields a `-format` scan read, each with its place in the format.
#[derive(Debug, Default)]
pub(super) struct Scanned {
    fields: [Option<(i64, usize)>; FIELDS],
    /// The zone's own words, which name it in place of the call's.
    pub zone: Option<String>,
}

impl Scanned {
    fn get(&self, field: Field) -> Option<i64> {
        self.fields[field as usize].map(|(value, _)| value)
    }

    fn has(&self, field: Field) -> bool {
        self.get(field).is_some()
    }
}

/// `input string does not match supplied format`.
pub(super) fn no_match() -> CmdError {
    CmdError::with_error_code(
        "input string does not match supplied format",
        "CLOCK badInputString",
    )
}

fn too_large(message: &'static str) -> CmdError {
    CmdError::with_error_code(message, "CLOCK dateTooLarge")
}

/// `unable to convert input string: <what>`, C's `ClockValidDate` refusal.
pub(super) fn invalid(what: &str, code: &str) -> CmdError {
    CmdError::with_error_code(
        format!("unable to convert input string: {what}"),
        tcl_syntax::list::join_list(["CLOCK", "invInpStr", code]),
    )
}

/// A field that is out of its range.
pub(super) fn invalid_field(field: &str) -> CmdError {
    invalid(&format!("invalid {field}"), field)
}

/// One element of a scanned format.
#[derive(Debug, Clone, PartialEq)]
enum Item {
    Char(char),
    /// Blanks, at least this many.
    Blanks(usize),
    /// Digits, between these counts, after optional blanks.
    Digits(Vec<(Field, usize)>, usize, usize),
    /// Exactly two digits, with no blanks before them.
    Numeral(Option<Field>),
    Signed(Field),
    /// Digits that no field takes.
    Skipped,
    Word(Field, Vec<(String, i64)>),
    JulianDate(i64),
    Stardate,
    Zone,
}

impl Item {
    fn is_optional(&self) -> bool {
        matches!(self, Self::Zone | Self::Skipped)
    }
}

fn word(field: Field, words: impl IntoIterator<Item = (String, i64)>) -> Item {
    let mut table: Vec<(String, i64)> = Vec::new();
    for (word, value) in words {
        let word = word.to_lowercase();
        if !table.iter().any(|(known, _)| *known == word) {
            table.push((word, value));
        }
    }
    Item::Word(field, table)
}

/// The elements of `format` under `release`.
#[expect(clippy::too_many_lines, reason = "one arm per conversion")]
fn items(format: &str, locale: Locale, release: TclVersion) -> Vec<Item> {
    let modern = release >= TclVersion::V9_0;
    let mut out = Vec::new();
    let mut chars = format.chars().peekable();
    let digits = |field, max| Item::Digits(vec![(field, max)], 1, max);
    while let Some(c) = chars.next() {
        if c.is_ascii_whitespace() {
            while chars.next_if(char::is_ascii_whitespace).is_some() {}
            out.push(Item::Blanks(1));
            continue;
        }
        if c != '%' {
            out.push(Item::Char(c));
            continue;
        }
        let Some(mut letter) = chars.next() else {
            out.push(Item::Char('%'));
            break;
        };
        let mut modifier = None;
        if matches!(letter, 'E' | 'O') {
            modifier = Some(letter);
            let Some(next) = chars.next() else {
                out.push(Item::Char('%'));
                out.push(Item::Char(letter));
                break;
            };
            letter = next;
        }
        if !(modern && modifier == Some('O') && letter == 'D')
            && let Some(expanded) = (is_rendered(modifier, letter, release))
                .then(|| group(modifier, letter, locale, release))
                .flatten()
        {
            out.extend(items(expanded, locale, release));
            continue;
        }
        let item = match (modifier, letter) {
            (None, '%') => Item::Char('%'),
            (None, ' ') if !modern => Item::Blanks(0),
            (None, 'a' | 'A') => word(
                Field::DayOfWeek,
                (0..7).flat_map(|i| {
                    let (full, short) = locale.weekdays()[i as usize];
                    let day = if i == 0 { 7 } else { i };
                    [(short.to_owned(), day), (full.to_owned(), day)]
                }),
            ),
            (None, 'b' | 'B' | 'h') => word(
                Field::Month,
                (0..12).flat_map(|i| {
                    let (full, short) = locale.months()[i as usize];
                    [(short.to_owned(), i + 1), (full.to_owned(), i + 1)]
                }),
            ),
            (None, 'C') => digits(Field::Century, 2),
            (None, 'd' | 'e') => digits(Field::DayOfMonth, 2),
            (None, 'g') => Item::Digits(vec![(Field::IsoYearOfCentury, 2)], 2, 2),
            (None, 'G') => Item::Digits(
                vec![(Field::IsoCentury, 2), (Field::IsoYearOfCentury, 2)],
                4,
                4,
            ),
            // 9.x reads the half-day apart from the hour.
            (None, 'H' | 'k') => digits(Field::Hour, 2),
            (None, 'I' | 'l') => digits(if modern { Field::Hour } else { Field::Hour12 }, 2),
            (None, 'j') => digits(Field::DayOfYear, 3),
            (None, 'J') if modern => Item::Signed(Field::JulianDay),
            (None, 'J') => digits(Field::JulianDay, usize::MAX),
            (None, 'm' | 'N') => digits(Field::Month, 2),
            (None, 'M') => digits(Field::Minute, 2),
            (None, 'n') => Item::Char('\n'),
            (None, 'p' | 'P') => word(
                Field::Afternoon,
                [("am".to_owned(), 0), ("pm".to_owned(), 1)],
            ),
            (None, 'Q') => Item::Stardate,
            (None, 's') => Item::Signed(Field::Seconds),
            (None, 'S') => digits(Field::Second, 2),
            (None, 't') => Item::Char('\t'),
            (None, 'u' | 'w') => digits(Field::DayOfWeek, 1),
            (None, 'U' | 'W') => Item::Skipped,
            (None, 'V') => digits(Field::IsoWeek, 2),
            (None, 'y') => digits(Field::YearOfCentury, 2),
            (None, 'Y') => Item::Digits(vec![(Field::Century, 2), (Field::YearOfCentury, 2)], 4, 4),
            (None, 'z' | 'Z') => Item::Zone,
            (Some('E'), 'E') => {
                let [before, common] = locale.eras();
                word(
                    Field::Era,
                    [
                        (before, 0),
                        (common, 1),
                        ("b.c.e.", 0),
                        ("c.e.", 1),
                        ("b.c.", 0),
                        ("a.d.", 1),
                    ]
                    .map(|(word, era)| (word.to_owned(), era)),
                )
            }
            (Some('E'), 'j') if modern => Item::JulianDate(DAY / 2),
            (Some('E'), 'J') if modern => Item::JulianDate(0),
            (Some('E'), 's') if modern => Item::Signed(Field::LocalSeconds),
            (Some('E'), 'y') => Item::Numeral(None),
            // The root catalogue has no eras, so the century matches nothing.
            (Some('E'), 'Y') if !modern => Item::Numeral(None),
            (Some('E'), 'C') if !modern => continue,
            (Some('O'), 'd' | 'e') => Item::Numeral(Some(Field::DayOfMonth)),
            (Some('O'), 'H' | 'k') => Item::Numeral(Some(Field::Hour)),
            (Some('O'), 'I' | 'l') => {
                Item::Numeral(Some(if modern { Field::Hour } else { Field::Hour12 }))
            }
            (Some('O'), 'm') => Item::Numeral(Some(Field::Month)),
            (Some('O'), 'M') => Item::Numeral(Some(Field::Minute)),
            (Some('O'), 'S') => Item::Numeral(Some(Field::Second)),
            (Some('O'), 'u' | 'w') => Item::Numeral(Some(Field::DayOfWeek)),
            (Some('O'), 'y') => Item::Numeral(Some(Field::YearOfCentury)),
            _ => {
                out.push(Item::Char('%'));
                out.extend(modifier.map(Item::Char));
                Item::Char(letter)
            }
        };
        out.push(item);
    }
    out
}

/// A match in progress: the pieces of input each item took.
struct Matcher<'a> {
    input: &'a str,
    items: &'a [Item],
    taken: Vec<&'a str>,
    modern: bool,
}

impl Matcher<'_> {
    fn rest_blank(&self, at: usize) -> bool {
        self.input[at..].bytes().all(|b| b.is_ascii_whitespace())
    }

    fn blanks(&self, at: usize) -> usize {
        self.input[at..]
            .bytes()
            .take_while(u8::is_ascii_whitespace)
            .count()
    }

    fn digits(&self, at: usize) -> usize {
        self.input[at..]
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count()
    }

    /// Take `length` bytes from `at` for the current item and match the others.
    fn take(&mut self, at: usize, length: usize) -> bool {
        let input = self.input;
        self.taken.push(&input[at..at + length]);
        let matched = self.run(at + length);
        if !matched {
            self.taken.pop();
        }
        matched
    }

    /// Match the items that are left at `at`, each as long as it can be.
    fn run(&mut self, at: usize) -> bool {
        let items = self.items;
        let Some(item) = items.get(self.taken.len()) else {
            return self.rest_blank(at);
        };
        if self.modern && item.is_optional() && self.rest_blank(at) {
            return self.take(at, 0);
        }
        // Blanks are never in the way of a value; only 9.x says so for words.
        let start = match item {
            Item::Digits(..) | Item::Skipped | Item::Signed(_) => at + self.blanks(at),
            Item::Char(_) | Item::Blanks(_) => at,
            _ if self.modern => at + self.blanks(at),
            _ => at,
        };
        let input = &self.input[start..];
        match item {
            Item::Char(c) => {
                input
                    .chars()
                    .next()
                    .is_some_and(|given| given.to_lowercase().eq(c.to_lowercase()))
                    && self.take(start, input.chars().next().map_or(0, char::len_utf8))
            }
            Item::Blanks(least) => {
                let most = self.blanks(start);
                (*least..=most).rev().any(|n| self.take(start, n))
            }
            Item::Digits(_, least, most) => {
                let most = self.digits(start).min(*most);
                (*least..=most).rev().any(|n| self.take(start, n))
            }
            // 9.x checks the digits and leaves them for the next item.
            Item::Skipped if self.modern => self.take(start, 0),
            Item::Skipped => {
                let most = self.digits(start).min(2);
                (1..=most).rev().any(|n| self.take(start, n))
            }
            Item::Numeral(_) => self.digits(start) >= 2 && self.take(start, 2),
            Item::Signed(_) => {
                let sign = usize::from(input.starts_with(['+', '-']));
                let most = self.digits(start + sign);
                (1..=most).rev().any(|n| self.take(start, sign + n))
            }
            Item::Word(_, table) => {
                let mut lengths: Vec<usize> = input
                    .char_indices()
                    .map(|(at, c)| at + c.len_utf8())
                    .take(24)
                    .filter(|n| look_up(table, &input[..*n], self.modern).is_some())
                    .collect();
                lengths.reverse();
                lengths.into_iter().any(|n| self.take(start, n))
            }
            Item::JulianDate(_) => {
                let sign = usize::from(input.starts_with(['+', '-']));
                let whole = sign + self.digits(start + sign);
                if whole == sign {
                    return false;
                }
                let fraction = if input[whole..].starts_with('.') {
                    1 + self.digits(start + whole + 1)
                } else {
                    0
                };
                (fraction > 1 && self.take(start, whole + fraction)) || self.take(start, whole)
            }
            Item::Stardate => stardate_length(input).is_some_and(|length| self.take(start, length)),
            Item::Zone => {
                let lengths = zone_lengths(input);
                lengths.into_iter().any(|n| self.take(start, n))
                    || (self.modern && self.take(start, 0))
            }
        }
    }
}

/// The value of a word of `table`, or of a part that starts one of them only.
fn look_up(table: &[(String, i64)], given: &str, modern: bool) -> Option<i64> {
    let given = given.to_lowercase();
    if let Some((_, value)) = table.iter().find(|(word, _)| *word == given) {
        return Some(*value);
    }
    let mut starting = table.iter().filter(|(word, _)| word.starts_with(&given));
    let (_, value) = starting.next()?;
    let alone = starting.all(|(_, other)| modern && other == value);
    alone.then_some(*value)
}

/// The length of `Stardate 26737.0` at the start of `input`.
fn stardate_length(input: &str) -> Option<usize> {
    let head = input.get(..8)?;
    let mut at = 8;
    let blanks = |at: usize| {
        input[at..]
            .bytes()
            .take_while(u8::is_ascii_whitespace)
            .count()
    };
    if !head.eq_ignore_ascii_case("stardate") || blanks(at) == 0 {
        return None;
    }
    at += blanks(at);
    at += usize::from(input[at..].starts_with(['+', '-']));
    let digits = input[at..].bytes().take_while(u8::is_ascii_digit).count();
    let end = at + digits;
    let tenths = input[end..].strip_prefix('.')?;
    (digits >= 4 && tenths.starts_with(|c: char| c.is_ascii_digit())).then_some(end + 2)
}

/// The lengths a zone at the start of `input` may have, the longest first.
fn zone_lengths(input: &str) -> Vec<usize> {
    let bytes = input.as_bytes();
    let pair = |at: usize| {
        bytes
            .get(at..at + 2)
            .is_some_and(|pair| pair.iter().all(u8::is_ascii_digit))
    };
    let mut lengths = Vec::new();
    if input.starts_with(['+', '-']) {
        let mut at = 1;
        for _ in 0..3 {
            let colon = usize::from(at > 1 && bytes.get(at) == Some(&b':'));
            if !pair(at + colon) {
                break;
            }
            at += colon + 2;
            lengths.push(at);
        }
    } else {
        let most = bytes
            .iter()
            .take(4)
            .take_while(|b| b.is_ascii_alphanumeric())
            .count();
        lengths.extend(1..=most);
    }
    lengths.reverse();
    lengths
}

/// Match `input` against `format` and read its fields.
pub(super) fn scan(
    input: &str,
    format: &str,
    locale: Locale,
    release: TclVersion,
) -> Result<Scanned, CmdError> {
    let items = items(format, locale, release);
    let modern = release >= TclVersion::V9_0;
    let mut matcher = Matcher {
        input,
        items: &items,
        taken: Vec::with_capacity(items.len()),
        modern,
    };
    let start = matcher.blanks(0);
    if !matcher.run(start) {
        return Err(no_match());
    }
    let mut scanned = Scanned::default();
    let mut place = 0;
    for (item, text) in items.iter().zip(matcher.taken) {
        let mut set = |field: Field, value: i64| {
            place += 1;
            scanned.fields[field as usize] = Some((value, place));
        };
        match item {
            Item::Digits(fields, ..) => {
                let mut rest = text;
                for (field, width) in fields {
                    let (part, after) = rest.split_at((*width).min(rest.len()));
                    rest = after;
                    set(*field, integer(part)?);
                }
            }
            Item::Numeral(Some(field)) => set(*field, integer(text)?),
            Item::Signed(field) => set(
                *field,
                integer(text).map_err(|error| {
                    if modern {
                        error
                    } else {
                        CmdError::with_error_code(error.message(), "CLOCK integervalueTooLarge")
                    }
                })?,
            ),
            Item::Word(field, table) => {
                set(*field, look_up(table, text, modern).unwrap_or_default());
            }
            Item::JulianDate(noon) => set(Field::Seconds, julian_seconds(text, *noon)?),
            Item::Stardate => {
                let seconds = stardate_seconds(text, release)?;
                set(
                    if modern {
                        Field::LocalSeconds
                    } else {
                        Field::Seconds
                    },
                    seconds,
                );
            }
            Item::Zone if !text.is_empty() => scanned.zone = Some(text.to_owned()),
            _ => {}
        }
        if let Some(day) = scanned.get(Field::DayOfWeek) {
            if day > 7 {
                return Err(CmdError::with_error_code(
                    "day of week is greater than 7",
                    "CLOCK badDayOfWeek",
                ));
            }
            if day == 0 {
                let place = scanned.fields[Field::DayOfWeek as usize].map_or(0, |(_, place)| place);
                scanned.fields[Field::DayOfWeek as usize] = Some((7, place));
            }
        }
    }
    Ok(scanned)
}

fn integer(text: &str) -> Result<i64, CmdError> {
    text.parse()
        .map_err(|_| too_large("integer value too large to represent"))
}

fn julian_seconds(text: &str, noon: i64) -> Result<i64, CmdError> {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let day = integer(whole)?;
    let part = if fraction.is_empty() {
        0
    } else {
        let scale = 10_i128.pow(fraction.len().min(30) as u32);
        let digits = fraction[..fraction.len().min(30)]
            .parse::<i128>()
            .unwrap_or_default();
        i64::try_from(i128::from(DAY) * digits / scale).unwrap_or_default()
    };
    day.checked_sub(EPOCH_JDN)
        .and_then(|days| days.checked_mul(DAY))
        .and_then(|seconds| seconds.checked_add(noon + part))
        .ok_or_else(super::overflow)
}

fn stardate_seconds(text: &str, release: TclVersion) -> Result<i64, CmdError> {
    let number = text[8..].trim_start();
    let (whole, tenth) = number.split_once('.').unwrap_or((number, "0"));
    let (years, thousandths) = whole.split_at(whole.len() - 3);
    let year = integer(years)? + RODDENBERRY;
    let days = integer(thousandths)? * if is_leap(year) { 366 } else { 365 };
    let day = days / 1000 + 1 + i64::from(days % 1000 >= 500);
    let changeover = changeover(Locale::Root, release);
    let days = julian_day_of_year(year, day, changeover) - EPOCH_JDN;
    days.checked_mul(DAY)
        .and_then(|seconds| seconds.checked_add(DAY * integer(tenth).ok()? / 10))
        .ok_or_else(super::overflow)
}

/// A scanned time, before the zone of the call is applied.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Moment {
    Absolute(i64),
    Local(i64),
}

/// The date fields that settle a date together, in the order `clock.tcl` tries
/// them, with their rank.
const DATES: &[(&[Field], u8)] = {
    use Field::{
        Century, DayOfMonth, DayOfWeek, DayOfYear, Era, IsoCentury, IsoWeek, IsoYearOfCentury,
        JulianDay, Month, YearOfCentury,
    };
    &[
        (&[JulianDay], 1),
        (&[Era, Century, YearOfCentury, Month, DayOfMonth], 2),
        (&[Era, Century, YearOfCentury, DayOfYear], 2),
        (&[Century, YearOfCentury, Month, DayOfMonth], 3),
        (&[Century, YearOfCentury, DayOfYear], 3),
        (&[IsoCentury, IsoYearOfCentury, IsoWeek, DayOfWeek], 3),
        (&[YearOfCentury, Month, DayOfMonth], 4),
        (&[YearOfCentury, DayOfYear], 4),
        (&[IsoYearOfCentury, IsoWeek, DayOfWeek], 4),
        (&[Month, DayOfMonth], 5),
        (&[DayOfYear], 5),
        (&[IsoWeek, DayOfWeek], 5),
        (&[DayOfMonth], 6),
        (&[DayOfWeek], 7),
    ]
};

fn two_digit_year(year: i64) -> i64 {
    year + if year <= 37 { 2000 } else { 1900 }
}

fn hour_of_day(hour: i64, afternoon: i64) -> i64 {
    let hour = if hour == 12 { 0 } else { hour };
    hour + 12 * afternoon
}

impl Scanned {
    /// The fields as a time, those that are missing taken from `base`.
    pub fn moment(
        &self,
        base: &Instant,
        locale: Locale,
        validate: bool,
        release: TclVersion,
    ) -> Result<Moment, CmdError> {
        if let Some(seconds) = self.get(Field::Seconds) {
            return Ok(Moment::Absolute(seconds));
        }
        let changeover = changeover(locale, release);
        if release < TclVersion::V9_0 {
            let day = self.ranked_date(base, changeover);
            return local(day, self.ranked_time());
        }
        if let Some(seconds) = self.get(Field::LocalSeconds) {
            return Ok(Moment::Local(seconds));
        }
        self.modern(base, changeover, validate)
    }

    /// The date of the best complete set of fields; of equals, the one that
    /// ends last in the format.
    fn ranked_date(&self, base: &Instant, changeover: i64) -> i64 {
        let mut best: Option<(u8, Vec<usize>, &[Field])> = None;
        for (fields, rank) in DATES {
            let places: Option<Vec<usize>> = fields
                .iter()
                .map(|field| self.fields[*field as usize].map(|(_, place)| place))
                .collect();
            let Some(mut places) = places else { continue };
            places.sort_unstable_by(|a, b| b.cmp(a));
            if best
                .as_ref()
                .is_none_or(|(known, held, _)| known == rank && places > *held)
            {
                best = Some((*rank, places, fields));
            }
        }
        let Some((_, _, fields)) = best else {
            return base.julian_day;
        };
        let value = |field| {
            fields
                .contains(&field)
                .then(|| self.get(field).unwrap_or_default())
        };
        if let Some(day) = value(Field::JulianDay) {
            return day;
        }
        let through_zero = |year: i64, bce: bool| if bce { 1 - year } else { year };
        let year = match (value(Field::Century), value(Field::YearOfCentury)) {
            (Some(century), Some(year)) => {
                through_zero(100 * century + year, value(Field::Era) == Some(0))
            }
            (_, Some(year)) => two_digit_year(year),
            _ => through_zero(base.year, base.bce),
        };
        if let Some(weekday) = value(Field::DayOfWeek) {
            let year = match (value(Field::IsoCentury), value(Field::IsoYearOfCentury)) {
                (Some(century), Some(year)) => 100 * century + year,
                (_, Some(year)) => two_digit_year(year),
                _ => base.iso_year,
            };
            let week = value(Field::IsoWeek).unwrap_or(base.iso_week);
            return julian_day_of_week(year, week, weekday, changeover);
        }
        if let Some(day) = value(Field::DayOfYear) {
            return julian_day_of_year(year, day, changeover);
        }
        let month = value(Field::Month).unwrap_or(base.month);
        julian_day(
            year,
            month,
            value(Field::DayOfMonth).unwrap_or(base.day),
            changeover,
        )
    }

    fn ranked_time(&self) -> i64 {
        let half_day = self.get(Field::Hour12).zip(self.get(Field::Afternoon));
        let minute = self.get(Field::Minute);
        let second = self.get(Field::Second).filter(|_| minute.is_some());
        let hour = half_day
            .map(|(hour, afternoon)| hour_of_day(hour, afternoon))
            .or(self.get(Field::Hour));
        hour.map_or(0, |hour| {
            (hour * 60 + minute.unwrap_or(0)) * 60 + second.unwrap_or(0)
        })
    }

    /// C's `ClockScan` and `ClockValidDate`.
    fn modern(&self, base: &Instant, changeover: i64, validate: bool) -> Result<Moment, CmdError> {
        use Field::{
            Century, DayOfMonth, DayOfWeek, DayOfYear, Era, IsoCentury, IsoWeek, IsoYearOfCentury,
            JulianDay, Month, YearOfCentury,
        };
        let has = |field| self.has(field);
        let year_given = has(YearOfCentury);
        let iso_given = has(IsoYearOfCentury);
        let by_month = has(Month) && has(DayOfMonth);
        let mut by_week = has(IsoWeek);
        if has(DayOfYear) || has(DayOfMonth) {
            by_week &= iso_given;
        } else if !has(Month) {
            by_week |= has(DayOfWeek);
        }
        if by_week
            && year_given
            && (has(DayOfYear) || by_month)
            && (!iso_given || (has(Century) && !has(IsoCentury)))
        {
            by_week = false;
        }
        let full = |century: Option<i64>, year: i64| match century {
            Some(century) => 100 * century + year,
            None => two_digit_year(year),
        };
        let year_field = self
            .get(YearOfCentury)
            .map(|year| full(self.get(Century), year));
        let iso_field = self
            .get(IsoYearOfCentury)
            .map(|year| full(self.get(IsoCentury).or(self.get(Century)), year));
        let bce = self.get(Era).map_or(base.bce, |era| era == 0);
        let through_zero = |year: i64| if bce { 1 - year } else { year };
        let year = through_zero(year_field.or(iso_field).unwrap_or(base.year));
        let iso_year = through_zero(iso_field.or(year_field).unwrap_or(base.iso_year));
        let month = self.get(Month).unwrap_or(base.month);
        let day = self.get(DayOfMonth).unwrap_or(base.day);
        if validate && year_given && iso_given && year_field != iso_field {
            return Err(invalid("ambiguous year", "year"));
        }
        if validate && has(Month) && !(1..=12).contains(&month) {
            return Err(invalid_field("month"));
        }
        let dated = [Month, DayOfMonth, DayOfYear, IsoWeek, DayOfWeek]
            .into_iter()
            .any(has)
            || year_given
            || iso_given;
        let julian = if let Some(day) = self.get(JulianDay) {
            day
        } else if !dated {
            base.julian_day
        } else if by_week {
            julian_day_of_week(
                iso_year,
                self.get(IsoWeek).unwrap_or(base.iso_week),
                self.get(DayOfWeek).unwrap_or(base.weekday),
                changeover,
            )
        } else if let Some(day) = self.get(DayOfYear).filter(|_| !by_month) {
            julian_day_of_year(year, day, changeover)
        } else {
            julian_day(year, month, day, changeover)
        };
        if validate {
            let leap = calendar(julian_day(year, 12, 31, changeover), changeover).4;
            if has(DayOfMonth) {
                let most = match month {
                    2 if leap => 29,
                    2 => 28,
                    4 | 6 | 9 | 11 => 30,
                    _ => 31,
                };
                if !(1..=if has(Month) { most } else { 31 }).contains(&day) {
                    return Err(invalid_field("day"));
                }
            }
            if let Some(day) = self.get(DayOfYear) {
                if !(1..=365 + i64::from(leap)).contains(&day) {
                    return Err(invalid_field("day of year"));
                }
                if by_month && julian_day_of_year(year, day, changeover) != julian {
                    return Err(invalid("ambiguous day", "day"));
                }
            }
        }
        local(julian, self.modern_time(julian, validate)?)
    }

    /// The second of the day of `julian`, and with `validate` whether that day
    /// is the weekday the input names.
    fn modern_time(&self, julian: i64, validate: bool) -> Result<i64, CmdError> {
        use Field::{Afternoon, DayOfWeek, Hour, Minute, Second};
        let has = |field| self.has(field);
        let hour = self.get(Hour).unwrap_or(0);
        let minute = self.get(Minute).unwrap_or(0);
        let second = self.get(Second).unwrap_or(0);
        if validate {
            let midnight = hour == 24 && !has(Afternoon);
            if midnight && (minute != 0 || second != 0) {
                return Err(invalid_field("time"));
            }
            if !midnight && hour > if has(Afternoon) { 12 } else { 23 } {
                return Err(invalid("invalid time (hour)", "hour"));
            }
            if minute > 59 {
                return Err(invalid("invalid time (minutes)", "minutes"));
            }
            if second > 59 {
                return Err(invalid("invalid time", "seconds"));
            }
            if let Some(weekday) = self.get(DayOfWeek)
                && weekday != julian.rem_euclid(7) + 1
            {
                return Err(invalid_field("day of week"));
            }
        }
        let hour = match self.get(Afternoon) {
            Some(afternoon) => hour_of_day(hour, afternoon),
            None => hour,
        };
        Ok((hour * 60 + minute) * 60 + second)
    }
}

fn local(julian_day: i64, second_of_day: i64) -> Result<Moment, CmdError> {
    if julian_day > 5_373_484 {
        return Err(too_large("requested date too large to represent"));
    }
    (julian_day - EPOCH_JDN)
        .checked_mul(DAY)
        .and_then(|seconds| seconds.checked_add(second_of_day))
        .map(Moment::Local)
        .ok_or_else(super::overflow)
}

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

//! `clock scan -format` of 8.5 and 8.6: matching the input as the regular
//! expressions of `clock.tcl` do, and settling the fields it gave.

use std::cell::LazyCell;
use std::rc::Rc;

use tcl_dialect::TclVersion;

use super::catalog::Catalog;
use super::conversion::{
    DAY, EPOCH_JDN, Instant, RODDENBERRY, changeover, julian_day, julian_day_of_week,
    julian_day_of_year,
};
use super::is_leap;
use crate::error::CmdError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Seconds,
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

/// One element of a scanned format.
#[derive(Debug, Clone, PartialEq)]
enum Item {
    Char(char),
    /// Blanks, at least this many.
    Blanks(usize),
    /// Digits, between these counts, after optional blanks.
    Digits(Vec<(Field, usize)>, usize, usize),
    /// One of the locale's numerals, with its value.
    Numeral(Option<Field>, Rc<[String]>),
    Signed(Field),
    /// Digits that no field takes.
    Skipped,
    /// A word of the table, or a part that starts only one of them.
    Word(Option<Field>, Vec<(String, i64)>),
    Stardate,
    Zone,
}

fn word(field: impl Into<Option<Field>>, words: impl IntoIterator<Item = (String, i64)>) -> Item {
    let mut table: Vec<(String, i64)> = Vec::new();
    for (word, value) in words {
        let word = word.to_lowercase();
        if !table.iter().any(|(known, _)| *known == word) {
            table.push((word, value));
        }
    }
    Item::Word(field.into(), table)
}

/// The elements of `format`.
#[expect(clippy::too_many_lines, reason = "one arm per conversion")]
fn items(format: &str, catalog: &Catalog) -> Vec<Item> {
    let text = |key| catalog.text(key).to_owned();
    let names = |keys: [&str; 2], values: &[i64]| {
        let names = keys.map(|key| catalog.list(key));
        let pairs = values.iter().enumerate();
        pairs
            .flat_map(|(i, value)| {
                names
                    .each_ref()
                    .map(|names| names.get(i).cloned().zip(Some(*value)))
            })
            .flatten()
            .collect::<Vec<_>>()
    };
    let numerals: LazyCell<Rc<[String]>, _> =
        LazyCell::new(|| catalog.list("LOCALE_NUMERALS").into());
    let numeral = |field| Item::Numeral(field, Rc::clone(&numerals));
    let format = catalog.localize(format);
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
        let item = match (modifier, letter) {
            (None, '%') => Item::Char('%'),
            (None, ' ') => Item::Blanks(0),
            (None, 'a' | 'A') => word(
                Field::DayOfWeek,
                names(
                    ["DAYS_OF_WEEK_ABBREV", "DAYS_OF_WEEK_FULL"],
                    &[7, 1, 2, 3, 4, 5, 6],
                ),
            ),
            (None, 'b' | 'B' | 'h') => word(
                Field::Month,
                names(
                    ["MONTHS_ABBREV", "MONTHS_FULL"],
                    &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12],
                ),
            ),
            (None, 'C') => digits(Field::Century, 2),
            (None, 'd' | 'e') => digits(Field::DayOfMonth, 2),
            (None, 'g') => Item::Digits(vec![(Field::IsoYearOfCentury, 2)], 2, 2),
            (None, 'G') => Item::Digits(
                vec![(Field::IsoCentury, 2), (Field::IsoYearOfCentury, 2)],
                4,
                4,
            ),
            (None, 'H' | 'k') => digits(Field::Hour, 2),
            (None, 'I' | 'l') => digits(Field::Hour12, 2),
            (None, 'j') => digits(Field::DayOfYear, 3),
            (None, 'J') => digits(Field::JulianDay, usize::MAX),
            (None, 'm' | 'N') => digits(Field::Month, 2),
            (None, 'M') => digits(Field::Minute, 2),
            (None, 'n') => Item::Char('\n'),
            (None, 'p' | 'P') => word(Field::Afternoon, [(text("AM"), 0), (text("PM"), 1)]),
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
            (Some('E'), 'E') => word(
                Field::Era,
                [
                    (text("BCE"), 0),
                    (text("CE"), 1),
                    ("b.c.e.".to_owned(), 0),
                    ("c.e.".to_owned(), 1),
                    ("b.c.".to_owned(), 0),
                    ("a.d.".to_owned(), 1),
                ],
            ),
            (Some('E'), 'y') => numeral(None),
            (Some('E'), 'C') => match catalog.era_names() {
                names if names.is_empty() => continue,
                names => word(None, names.into_iter().zip(0..)),
            },
            (Some('O'), 'd' | 'e') => numeral(Some(Field::DayOfMonth)),
            (Some('O'), 'H' | 'k') => numeral(Some(Field::Hour)),
            (Some('O'), 'I' | 'l') => numeral(Some(Field::Hour12)),
            (Some('O'), 'm') => numeral(Some(Field::Month)),
            (Some('O'), 'M') => numeral(Some(Field::Minute)),
            (Some('O'), 'S') => numeral(Some(Field::Second)),
            (Some('O'), 'u' | 'w') => numeral(Some(Field::DayOfWeek)),
            (Some('O'), 'y') => numeral(Some(Field::YearOfCentury)),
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
        // Blanks are never in the way of a number.
        let start = match item {
            Item::Digits(..) | Item::Skipped | Item::Signed(_) => at + self.blanks(at),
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
            Item::Skipped => {
                let most = self.digits(start).min(2);
                (1..=most).rev().any(|n| self.take(start, n))
            }
            Item::Numeral(_, numerals) => {
                let mut lengths: Vec<usize> = numerals
                    .iter()
                    .filter(|numeral| input.starts_with(numeral.as_str()))
                    .map(String::len)
                    .collect();
                lengths.sort_unstable_by(|a, b| b.cmp(a));
                lengths.into_iter().any(|n| self.take(start, n))
            }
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
                    .filter(|n| look_up(table, &input[..*n]).is_some())
                    .collect();
                lengths.reverse();
                lengths.into_iter().any(|n| self.take(start, n))
            }
            Item::Stardate => stardate_length(input).is_some_and(|length| self.take(start, length)),
            Item::Zone => {
                let lengths = zone_lengths(input);
                lengths.into_iter().any(|n| self.take(start, n))
            }
        }
    }
}

/// The value of a word of `table`, or of a part that starts one of them only.
fn look_up(table: &[(String, i64)], given: &str) -> Option<i64> {
    let given = given.to_lowercase();
    if let Some((_, value)) = table.iter().find(|(word, _)| *word == given) {
        return Some(*value);
    }
    let mut starting = table.iter().filter(|(word, _)| word.starts_with(&given));
    let (_, value) = starting.next()?;
    starting.next().is_none().then_some(*value)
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
    catalog: &Catalog,
    release: TclVersion,
) -> Result<Scanned, CmdError> {
    let items = items(format, catalog);
    let mut matcher = Matcher {
        input,
        items: &items,
        taken: Vec::with_capacity(items.len()),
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
            Item::Numeral(Some(field), numerals) => set(
                *field,
                numerals
                    .iter()
                    .zip(0..)
                    .find(|(numeral, _)| *numeral == text)
                    .map_or(0, |(_, value)| value),
            ),
            Item::Signed(field) => set(
                *field,
                integer(text).map_err(|error| {
                    CmdError::with_error_code(error.message(), "CLOCK integervalueTooLarge")
                })?,
            ),
            Item::Word(Some(field), table) => {
                set(*field, look_up(table, text).unwrap_or_default());
            }
            Item::Stardate => set(Field::Seconds, stardate_seconds(text, release)?),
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

fn stardate_seconds(text: &str, release: TclVersion) -> Result<i64, CmdError> {
    let number = text[8..].trim_start();
    let (whole, tenth) = number.split_once('.').unwrap_or((number, "0"));
    let (years, thousandths) = whole.split_at(whole.len() - 3);
    let year = integer(years)? + RODDENBERRY;
    let days = integer(thousandths)? * if is_leap(year) { 366 } else { 365 };
    let day = days / 1000 + 1 + i64::from(days % 1000 >= 500);
    let changeover = changeover(&Catalog::root(), release);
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
        catalog: &Catalog,
        release: TclVersion,
    ) -> Result<Moment, CmdError> {
        if let Some(seconds) = self.get(Field::Seconds) {
            return Ok(Moment::Absolute(seconds));
        }
        let changeover = changeover(catalog, release);
        let day = self.ranked_date(base, changeover);
        local(day, self.ranked_time())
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

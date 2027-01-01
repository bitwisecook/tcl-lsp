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

//! The grammar of a `clock scan` without `-format` in Tcl 8.x, after its
//! `tclGetDate.y`.
//!
//! The parser looks one token ahead, as the one Bison makes does. That shows in
//! the results: a number's count of digits is read after the next token, and an
//! error names the characters of the token that didn't fit. Unlike Tcl 9 it
//! reads a string to its end before it complains about two items of one kind.

use tcl_dialect::TclVersion;

use crate::clock::conversion::RODDENBERRY;
use crate::clock::is_leap;
use crate::clock::native::HalfDay;
use crate::clock::native::grammar::{Counter, Token, is_blank, look_up};
use crate::error::CmdError;

/// C's `dateTimezone` and the daylight mode beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ZoneItem {
    /// Minutes west of Greenwich.
    pub west: i64,
    pub summer: bool,
}

/// How many items of a kind the string has.
#[derive(Debug, Clone, Copy, Default)]
struct Counts {
    dates: u32,
    times: u32,
    zones: u32,
    weekdays: u32,
    months: u32,
    relatives: u32,
}

/// What a string says, C's `DateInfo`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Items {
    counts: Counts,
    /// The base's, where the string has no date.
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    pub half_day: HalfDay,
    pub zone: Option<ZoneItem>,
    /// The relative counts.
    pub months: i64,
    pub days: i64,
    pub seconds: i64,
    /// Sunday 0 to Saturday 6.
    pub weekday: i64,
    pub day_ordinal: i64,
    pub month_ordinal: i64,
}

impl Items {
    /// Nothing but the date that a string without one means.
    pub fn new(year: i64, month: i64, day: i64) -> Self {
        Self {
            counts: Counts::default(),
            year,
            month,
            day,
            hour: 0,
            minute: 0,
            second: 0,
            half_day: HalfDay::None,
            zone: None,
            months: 0,
            days: 0,
            seconds: 0,
            weekday: 0,
            day_ordinal: 0,
            month_ordinal: 0,
        }
    }

    pub fn has_date(&self) -> bool {
        self.counts.dates != 0
    }

    pub fn has_time(&self) -> bool {
        self.counts.times != 0
    }

    /// A weekday beside a date says nothing.
    pub fn has_weekday(&self) -> bool {
        self.counts.weekdays != 0 && !self.has_date()
    }

    /// A weekday, with or without a date.
    pub fn names_weekday(&self) -> bool {
        self.counts.weekdays != 0
    }

    pub fn has_ordinal_month(&self) -> bool {
        self.counts.months != 0
    }

    pub fn has_relative(&self) -> bool {
        self.counts.relatives != 0
    }

    /// The kind that the string has more than once, if any.
    fn repeated(&self) -> Option<&'static str> {
        let Counts {
            dates,
            times,
            zones,
            weekdays,
            months,
            relatives: _,
        } = self.counts;
        [
            (dates, "date"),
            (times, "time of day"),
            (zones, "time zone"),
            (weekdays, "weekday"),
            (months, "ordinal month"),
        ]
        .into_iter()
        .find_map(|(count, kind)| (count > 1).then_some(kind))
    }

    /// C's `ToSeconds`. `None` is a time that 8.4 and 8.5 refuse.
    pub fn second_of_day(&self, release: TclVersion) -> Option<i64> {
        let hours = match self.half_day {
            HalfDay::None => 0..=23,
            HalfDay::Morning | HalfDay::Afternoon => 1..=12,
        };
        let valid = (0..60).contains(&self.minute)
            && (0..60).contains(&self.second)
            && hours.contains(&self.hour);
        if release < TclVersion::V8_6 && !valid {
            return None;
        }
        let hour = match self.half_day {
            HalfDay::None => self.hour,
            HalfDay::Morning => self.hour % 12,
            HalfDay::Afternoon => self.hour % 12 + 12,
        };
        let minutes = hour.wrapping_mul(60).wrapping_add(self.minute);
        Some(minutes.wrapping_mul(60).wrapping_add(self.second))
    }
}

/// Why a parse ended.
enum Stop {
    Syntax,
    /// C's parser gives up here with no message.
    Silent,
}

struct Parser<'a> {
    input: &'a [u8],
    at: usize,
    ahead: Option<Token>,
    /// The digits of the last number, which may be the one after the current.
    digits: usize,
    /// The last word is one letter long.
    letter: bool,
    /// The characters of the last token, blanks before it included.
    first: usize,
    last: usize,
    release: TclVersion,
    items: Items,
}

/// Read `input` over `base`, which has the date of the scan's `-base`.
///
/// # Errors
/// The string fits no rule, or has two items of one kind.
pub(super) fn parse(input: &str, base: Items, release: TclVersion) -> Result<Items, CmdError> {
    let mut parser = Parser {
        input: input.as_bytes(),
        at: 0,
        ahead: None,
        digits: 0,
        letter: false,
        first: 0,
        last: 0,
        release,
        items: base,
    };
    let reason = loop {
        if parser.peek() == Token::End {
            match parser.items.repeated() {
                None => return Ok(parser.items),
                Some(kind) => break format!("more than one {kind} in string"),
            }
        }
        match parser.item() {
            Ok(()) => {}
            Err(Stop::Syntax) => {
                break format!("syntax error (characters {}-{})", parser.first, parser.last);
            }
            Err(Stop::Silent) => break String::new(),
        }
    };
    Err(CmdError::new(format!(
        "unable to convert date-time string \"{input}\": {reason}"
    )))
}

impl Parser<'_> {
    fn byte(&self, at: usize) -> u8 {
        self.input.get(at).copied().unwrap_or(0)
    }

    fn peek(&mut self) -> Token {
        if let Some(token) = self.ahead {
            return token;
        }
        let token = self.lex();
        self.ahead = Some(token);
        token
    }

    fn next(&mut self) -> Token {
        let token = self.peek();
        self.ahead = None;
        token
    }

    /// C's `TclDatelex`.
    fn lex(&mut self) -> Token {
        self.first = self.at;
        loop {
            while is_blank(self.byte(self.at)) {
                self.at += 1;
            }
            match self.byte(self.at) {
                b'0'..=b'9' => return self.number(),
                byte if byte.is_ascii_alphabetic() => return self.word(),
                b'(' => {
                    if !self.skip_comment() {
                        return Token::End;
                    }
                }
                byte => {
                    self.last = self.at;
                    self.at += 1;
                    // C's lexer returns a signed character, and what isn't
                    // positive ends the input.
                    return if byte == 0 || !byte.is_ascii() {
                        Token::End
                    } else {
                        Token::Char(byte)
                    };
                }
            }
        }
    }

    fn skip_comment(&mut self) -> bool {
        let mut depth = 0;
        loop {
            let byte = self.byte(self.at);
            self.at += 1;
            match byte {
                0 => {
                    self.last = self.at - 1;
                    return false;
                }
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return true;
            }
        }
    }

    fn number(&mut self) -> Token {
        let mut value = 0_i64;
        self.digits = 0;
        while let byte @ b'0'..=b'9' = self.byte(self.at) {
            value = value.wrapping_mul(10).wrapping_add(i64::from(byte - b'0'));
            self.digits += 1;
            self.at += 1;
        }
        self.last = self.at - 1;
        if self.digits >= 6 {
            Token::Digits8(value)
        } else {
            Token::Number(value)
        }
    }

    fn word(&mut self) -> Token {
        /// What fits into C's buffer.
        const LONGEST: usize = 19;
        let start = self.at;
        while self.byte(self.at).is_ascii_alphabetic() || self.byte(self.at) == b'.' {
            self.at += 1;
        }
        self.last = self.at - 1;
        self.letter = self.at == start + 1;
        let word: String = self.input[start..self.at]
            .iter()
            .take(LONGEST)
            .map(|byte| char::from(*byte))
            .collect();
        look_up(&word, self.release)
    }

    fn take_char(&mut self, byte: u8) -> bool {
        let found = self.peek() == Token::Char(byte);
        if found {
            self.next();
        }
        found
    }

    fn expect_char(&mut self, byte: u8) -> Result<(), Stop> {
        if self.take_char(byte) {
            Ok(())
        } else {
            Err(Stop::Syntax)
        }
    }

    fn expect_number(&mut self) -> Result<i64, Stop> {
        match self.next() {
            Token::Number(number) => Ok(number),
            _ => Err(Stop::Syntax),
        }
    }

    fn set_date(&mut self, month: i64, day: i64) {
        self.items.month = month;
        self.items.day = day;
        self.items.counts.dates += 1;
    }

    fn set_digits_date(&mut self, date: i64) {
        self.items.year = date / 10_000;
        self.set_date(date % 10_000 / 100, date % 100);
    }

    fn set_time(&mut self, hour: i64, minute: i64, second: i64, half_day: HalfDay) {
        self.items.hour = hour;
        self.items.minute = minute;
        self.items.second = second;
        self.items.half_day = half_day;
        self.items.counts.times += 1;
    }

    fn set_digits_time(&mut self, time: i64) {
        self.set_time(
            time / 10_000,
            time % 10_000 / 100,
            time % 100,
            self.items.half_day,
        );
    }

    fn set_zone(&mut self, west: i64, summer: bool) {
        self.items.zone = Some(ZoneItem { west, summer });
        self.items.counts.zones += 1;
    }

    fn set_weekday(&mut self, weekday: i64, ordinal: i64) {
        self.items.weekday = weekday % 7;
        self.items.day_ordinal = ordinal;
        self.items.counts.weekdays += 1;
    }

    fn set_ordinal_month(&mut self, month: i64, ordinal: i64) {
        self.items.month = month;
        self.items.month_ordinal = ordinal;
        self.items.counts.months += 1;
    }

    /// Add to a relative count, and take the `ago` that may follow. That turns
    /// all counts so far.
    fn add(&mut self, count: i64, counter: Counter, scale: i64) {
        let items = &mut self.items;
        let total = match counter {
            Counter::Months => &mut items.months,
            Counter::Days => &mut items.days,
            Counter::Seconds => &mut items.seconds,
        };
        *total = total.wrapping_add(count.wrapping_mul(scale));
        items.counts.relatives += 1;
        if self.peek() == Token::Ago {
            self.next();
            let items = &mut self.items;
            for total in [&mut items.months, &mut items.days, &mut items.seconds] {
                *total = total.wrapping_neg();
            }
        }
    }

    fn item(&mut self) -> Result<(), Stop> {
        match self.next() {
            Token::Number(number) => return self.after_number(number),
            Token::Digits8(digits) => return self.after_digits(digits),
            Token::Month(month) => {
                let day = self.expect_number()?;
                if self.take_char(b',') {
                    self.items.year = self.expect_number()?;
                }
                self.set_date(month, day);
            }
            Token::Weekday(weekday) => {
                self.take_char(b',');
                self.set_weekday(weekday, 1);
            }
            Token::Zone(west) => {
                let summer = self.peek() == Token::Dst;
                if summer {
                    self.next();
                }
                self.set_zone(west, summer);
            }
            Token::SummerZone(west) => self.set_zone(west, true),
            Token::Epoch => {
                self.items.year = 1970;
                self.set_date(1, 1);
            }
            Token::Stardate => return self.stardate(),
            Token::Unit(counter, scale) | Token::Shift(counter, scale) => {
                self.add(1, counter, scale);
            }
            Token::Next => return self.after_next(),
            Token::Char(b'+') => return self.after_sign(1),
            Token::Char(b'-') => return self.after_sign(-1),
            Token::End
            | Token::Digits6(_)
            | Token::LongDate(_)
            | Token::Blank
            | Token::Char(_)
            | Token::ZoneHours(_)
            | Token::ZoneHoursMinutes(_)
            | Token::Dst
            | Token::HalfDay(_)
            | Token::Ago
            | Token::Unknown => return Err(Stop::Syntax),
        }
        Ok(())
    }

    fn after_number(&mut self, number: i64) -> Result<(), Stop> {
        match self.peek() {
            Token::HalfDay(half_day) => {
                self.next();
                self.set_time(number, 0, 0, half_day);
            }
            Token::Char(b':') => {
                self.next();
                return self.time(number);
            }
            Token::Char(b'/') => {
                self.next();
                let day = self.expect_number()?;
                if self.take_char(b'/') {
                    self.items.year = self.expect_number()?;
                }
                self.set_date(number, day);
            }
            Token::Char(b'-') => {
                self.next();
                return self.after_dash(number);
            }
            Token::Month(month) => {
                self.next();
                if let Token::Number(year) = self.peek() {
                    self.next();
                    self.items.year = year;
                }
                self.set_date(month, number);
            }
            Token::Weekday(weekday) => {
                self.next();
                self.set_weekday(weekday, number);
            }
            Token::Unit(counter, scale) | Token::Shift(counter, scale) => {
                self.next();
                self.add(number, counter, scale);
            }
            _ => self.lone_number(number),
        }
        Ok(())
    }

    /// A time by itself, or the year of a date whose time came first.
    fn lone_number(&mut self, number: i64) {
        let Counts {
            dates,
            times,
            relatives,
            ..
        } = self.items.counts;
        if times != 0 && dates != 0 && relatives == 0 {
            self.items.year = number;
            return;
        }
        let hour_only = if self.release == TclVersion::V8_4 {
            number < 100
        } else {
            self.digits <= 2
        };
        if hour_only {
            self.set_time(number, 0, 0, HalfDay::None);
        } else {
            self.set_time(number / 100, number % 100, 0, HalfDay::None);
        }
    }

    /// The minutes after `hour:`, and what may follow them.
    fn time(&mut self, hour: i64) -> Result<(), Stop> {
        let minute = self.expect_number()?;
        let second = if self.take_char(b':') {
            self.expect_number()?
        } else {
            0
        };
        let mut half_day = HalfDay::None;
        if let Token::HalfDay(named) = self.peek() {
            self.next();
            half_day = named;
        } else if self.release < TclVersion::V8_6 && self.take_char(b'-') {
            let offset = self.expect_number()?;
            self.set_zone(offset % 100 + offset / 100 * 60, false);
        }
        self.set_time(hour, minute, second, half_day);
        Ok(())
    }

    fn after_dash(&mut self, number: i64) -> Result<(), Stop> {
        match self.next() {
            Token::Month(month) => {
                self.expect_char(b'-')?;
                self.items.year = self.expect_number()?;
                self.set_date(month, number);
            }
            Token::Number(month) => {
                self.expect_char(b'-')?;
                let day = self.expect_number()?;
                self.items.year = number;
                self.set_date(month, day);
                if self.release >= TclVersion::V8_6
                    && let Token::Zone(west) = self.peek()
                {
                    self.next();
                    let marks = self.marks_time(west);
                    let hour = self.expect_number()?;
                    self.clock_time(hour)?;
                    return marks;
                }
            }
            _ => return Err(Stop::Syntax),
        }
        Ok(())
    }

    /// `:mm:ss` after the hour of an ISO 8601 time.
    fn clock_time(&mut self, hour: i64) -> Result<(), Stop> {
        self.expect_char(b':')?;
        let minute = self.expect_number()?;
        self.expect_char(b':')?;
        let second = self.expect_number()?;
        self.set_time(hour, minute, second, self.items.half_day);
        Ok(())
    }

    /// Whether the zone just read is the `T` between a date and its time. C
    /// looks once the whole item is there.
    fn marks_time(&self, west: i64) -> Result<(), Stop> {
        let marks = match self.release {
            TclVersion::V8_4 => west == -420,
            TclVersion::V8_5 => west == 420,
            _ => west == 420 && self.letter,
        };
        if marks { Ok(()) } else { Err(Stop::Silent) }
    }

    /// After six digits or more, which are a date.
    fn after_digits(&mut self, date: i64) -> Result<(), Stop> {
        self.set_digits_date(date);
        let marks = match self.peek() {
            Token::Digits8(time) => {
                self.next();
                self.set_digits_time(time);
                return Ok(());
            }
            Token::Zone(west) => {
                self.next();
                self.marks_time(west)
            }
            _ => return Ok(()),
        };
        match self.next() {
            Token::Digits8(time) => self.set_digits_time(time),
            Token::Number(hour) => self.clock_time(hour)?,
            _ => return Err(Stop::Syntax),
        }
        marks
    }

    fn after_next(&mut self) -> Result<(), Stop> {
        match self.next() {
            Token::Weekday(weekday) => self.set_weekday(weekday, 2),
            Token::Month(month) => self.set_ordinal_month(month, 1),
            Token::Unit(counter, scale) | Token::Shift(counter, scale) => {
                self.add(1, counter, scale);
            }
            Token::Number(number) => match self.next() {
                Token::Month(month) => self.set_ordinal_month(month, number),
                Token::Unit(counter, scale) | Token::Shift(counter, scale) => {
                    self.add(number, counter, scale);
                }
                _ => return Err(Stop::Syntax),
            },
            _ => return Err(Stop::Syntax),
        }
        Ok(())
    }

    fn after_sign(&mut self, sign: i64) -> Result<(), Stop> {
        let number = self.expect_number()?;
        match self.peek() {
            Token::Weekday(weekday) => {
                self.next();
                self.set_weekday(weekday, sign * number);
            }
            Token::Unit(counter, scale) | Token::Shift(counter, scale) => {
                self.next();
                self.add(sign * number, counter, scale);
            }
            _ if self.release >= TclVersion::V8_6 => {
                self.set_zone(-sign * (number % 100 + number / 100 * 60), false);
            }
            _ => return Err(Stop::Syntax),
        }
        Ok(())
    }

    /// `stardate YYDDD.T`, which is a date, a time and relative counts.
    fn stardate(&mut self) -> Result<(), Stop> {
        let date = self.expect_number()?;
        self.expect_char(b'.')?;
        let tenths = self.expect_number()?;
        self.items.year = date / 1000 + RODDENBERRY;
        self.set_date(1, 1);
        self.items.counts.times += 1;
        self.items.counts.relatives += 1;
        let year_days = 365 + i64::from(is_leap(self.items.year));
        let days = date % 1000 * year_days / 1000;
        self.items.days = self.items.days.wrapping_add(days);
        self.items.seconds = self.items.seconds.wrapping_add(tenths * 144 * 60);
        Ok(())
    }
}

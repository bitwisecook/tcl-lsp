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

//! The grammar of a `clock scan` without `-format`, after `tclGetDate.y`.
//!
//! The parser looks one token ahead, as the one Bison makes does. That shows in
//! the results: a number's count of digits is read after the next token, and an
//! error names the characters of the token that didn't fit.

use super::{DateInfo, HalfDay, seen};
use crate::error::CmdError;
use tcl_dialect::TclVersion;

/// Which of the relative counts a unit belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::clock) enum Counter {
    Months,
    Days,
    Seconds,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::clock) enum Token {
    End,
    Number(i64),
    /// Eight digits, `YYYYMMDD`, and in 8.x any number of six digits or more.
    Digits8(i64),
    /// Six digits, `YYMMDD` or `hhmmss`.
    Digits6(i64),
    /// The date of twelve or fourteen digits, whose time follows.
    LongDate(i64),
    Blank,
    Char(u8),
    Month(i64),
    Weekday(i64),
    /// Minutes west.
    Zone(i64),
    SummerZone(i64),
    /// A zone that a sign and hours follow.
    ZoneHours(i64),
    /// A zone that a sign and `hhmm` follow.
    ZoneHoursMinutes(i64),
    Dst,
    HalfDay(HalfDay),
    Unit(Counter, i64),
    /// A word that moves the time by itself, like `tomorrow`.
    Shift(Counter, i64),
    Next,
    Ago,
    Epoch,
    Stardate,
    Unknown,
}

const MONTHS_AND_DAYS: [(&str, Token); 24] = [
    ("january", Token::Month(1)),
    ("february", Token::Month(2)),
    ("march", Token::Month(3)),
    ("april", Token::Month(4)),
    ("may", Token::Month(5)),
    ("june", Token::Month(6)),
    ("july", Token::Month(7)),
    ("august", Token::Month(8)),
    ("september", Token::Month(9)),
    ("sept", Token::Month(9)),
    ("october", Token::Month(10)),
    ("november", Token::Month(11)),
    ("december", Token::Month(12)),
    ("sunday", Token::Weekday(7)),
    ("monday", Token::Weekday(1)),
    ("tuesday", Token::Weekday(2)),
    ("tues", Token::Weekday(2)),
    ("wednesday", Token::Weekday(3)),
    ("wednes", Token::Weekday(3)),
    ("thursday", Token::Weekday(4)),
    ("thur", Token::Weekday(4)),
    ("thurs", Token::Weekday(4)),
    ("friday", Token::Weekday(5)),
    ("saturday", Token::Weekday(6)),
];

fn unit(word: &str) -> Option<Token> {
    use Counter::{Days, Months, Seconds};
    let (counter, scale) = match word {
        "year" => (Months, 12),
        "month" => (Months, 1),
        "fortnight" => (Days, 14),
        "week" => (Days, 7),
        "day" => (Days, 1),
        "hour" => (Seconds, 3600),
        "minute" | "min" => (Seconds, 60),
        "second" | "sec" => (Seconds, 1),
        _ => return None,
    };
    Some(Token::Unit(counter, scale))
}

/// A zone's name as [`Token::Zone`] or [`Token::SummerZone`].
pub(in crate::clock) fn zone(word: &str, release: TclVersion) -> Option<Token> {
    // 8.6 and 9.1.0 cut the half hours off in their tables.
    let cuts = matches!(release, TclVersion::V8_6 | TclVersion::V9_1);
    let half = if cuts { 0 } else { 30 };
    let hours = |hours: i64| Token::Zone(hours * 60);
    let summer = |hours: i64| Token::SummerZone(hours * 60);
    Some(match word {
        "akst" | "akdt" if release < TclVersion::V8_6 => return None,
        "gmt" | "ut" | "utc" | "uct" | "wet" => hours(0),
        "bst" => summer(0),
        "wat" => hours(1),
        "at" => hours(2),
        "nft" | "nst" => Token::Zone(180 + half),
        "ndt" => Token::SummerZone(180 + half),
        "ast" => hours(4),
        "adt" => summer(4),
        "est" => hours(5),
        "edt" => summer(5),
        "cst" => hours(6),
        "cdt" => summer(6),
        "mst" => hours(7),
        "mdt" => summer(7),
        "pst" => hours(8),
        "pdt" => summer(8),
        "yst" | "akst" => hours(9),
        "ydt" | "akdt" => summer(9),
        "hst" | "cat" | "ahst" => hours(10),
        "hdt" => summer(10),
        "nt" => hours(11),
        "idlw" => hours(12),
        "cet" | "met" | "mewt" | "swt" | "fwt" => hours(-1),
        "cest" | "mest" | "sst" | "fst" => summer(-1),
        "eet" => hours(-2),
        "bt" => hours(-3),
        "it" => Token::Zone(-180 - half),
        "zp4" => hours(-4),
        "zp5" => hours(-5),
        "ist" => Token::Zone(-300 - half),
        "zp6" => hours(-6),
        "wast" => hours(-7),
        "wadt" => summer(-7),
        "jt" => Token::Zone(-420 - half),
        "cct" => hours(-8),
        "jst" | "kst" => hours(-9),
        "jdt" | "kdt" => summer(-9),
        "cast" => Token::Zone(-540 - half),
        "cadt" => Token::SummerZone(-540 - half),
        "east" | "gst" => hours(-10),
        "eadt" => summer(-10),
        "nzt" | "nzst" | "idle" => hours(-12),
        "nzdt" => summer(-12),
        "dst" => Token::Dst,
        _ => return None,
    })
}

pub(in crate::clock) fn military_zone(letter: u8, release: TclVersion) -> Option<Token> {
    let west = match letter {
        b'a'..=b'i' => i64::from(b'a') - i64::from(letter) - 1,
        b'k'..=b'm' => i64::from(b'a') - i64::from(letter),
        b'n'..=b'y' => i64::from(letter) - i64::from(b'n') + 1,
        b'z' => 0,
        _ => return None,
    };
    // 8.4 has them the other way round.
    let sign = if release == TclVersion::V8_4 { -1 } else { 1 };
    Some(Token::Zone(sign * west * 60))
}

/// C's `LookupWord`, with what it leaves in its buffer on the way.
pub(in crate::clock) fn look_up(word: &str, release: TclVersion) -> Token {
    let mut word = word.to_ascii_lowercase();
    match word.as_str() {
        "am" | "a.m." => return Token::HalfDay(HalfDay::Morning),
        "pm" | "p.m." => return Token::HalfDay(HalfDay::Afternoon),
        _ => {}
    }
    if word.len() == 4 && word.ends_with('.') {
        word.truncate(3);
    }
    let named = MONTHS_AND_DAYS.iter().find(|(name, _)| {
        if word.len() == 3 {
            name.starts_with(&word)
        } else {
            *name == word
        }
    });
    if let Some((_, token)) = named {
        return *token;
    }
    if let Some(token) = zone(&word, release).or_else(|| unit(&word)) {
        return token;
    }
    // In 8.4 that leaves nothing of a lone `s`.
    if word.ends_with('s') && (word.len() > 1 || release == TclVersion::V8_4) {
        word.pop();
        if let Some(token) = unit(&word) {
            return token;
        }
    }
    match word.as_str() {
        "tomorrow" => return Token::Shift(Counter::Days, 1),
        "yesterday" => return Token::Shift(Counter::Days, -1),
        "today" => return Token::Shift(Counter::Days, 0),
        "now" | "this" => return Token::Shift(Counter::Seconds, 0),
        "last" => return Token::Number(-1),
        "next" => return Token::Next,
        "ago" => return Token::Ago,
        "epoch" => return Token::Epoch,
        "stardate" => return Token::Stardate,
        _ => {}
    }
    if let [letter] = word.as_bytes()
        && let Some(token) = military_zone(*letter, release)
    {
        return token;
    }
    if word.contains('.')
        && let Some(token) = zone(&word.replace('.', ""), release)
    {
        return token;
    }
    Token::Unknown
}

pub(in crate::clock) fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t'..=b'\r')
}

/// Why a parse ended.
enum Stop {
    Syntax,
    /// Two items of the same kind.
    Repeated(u32),
    /// C's parser gives up here with no message.
    Silent,
}

struct Parser<'a> {
    input: &'a [u8],
    at: usize,
    ahead: Option<Token>,
    /// The digits of the last number, which may be the one after the current.
    digits: usize,
    /// The characters of the last token, blanks before it included.
    first: usize,
    last: usize,
    year: i64,
    info: &'a mut DateInfo,
}

/// Read `input` into `info`, and return its year, or the one `info` had.
pub(super) fn parse(input: &str, info: &mut DateInfo) -> Result<i64, CmdError> {
    let mut parser = Parser {
        input: input.as_bytes(),
        at: 0,
        ahead: None,
        digits: 0,
        first: 1,
        last: 1,
        year: info.date.year,
        info,
    };
    parser.skip_blanks();
    let stop = loop {
        if parser.peek() == Token::End {
            return Ok(parser.year);
        }
        if let Err(stop) = parser.item() {
            break stop;
        }
    };
    let (reason, code) = match stop {
        Stop::Syntax => (
            format!("syntax error (characters {}-{})", parser.first, parser.last),
            "PARSE",
        ),
        Stop::Silent => (String::new(), "PARSE"),
        Stop::Repeated(items) => {
            let what = if items & seen::FULL_DATE != 0 {
                "date"
            } else if items & seen::TIME != 0 {
                "time of day"
            } else if items & seen::ZONE != 0 {
                "time zone"
            } else if items & seen::WEEKDAY != 0 {
                "weekday"
            } else {
                "ordinal month"
            };
            (format!("more than one {what} in string"), "MULTIPLE")
        }
    };
    Err(CmdError::with_error_code(
        format!("unable to convert date-time string \"{input}\": {reason}"),
        format!("TCL VALUE DATE {code}"),
    ))
}

impl Parser<'_> {
    fn byte(&self, at: usize) -> u8 {
        self.input.get(at).copied().unwrap_or(0)
    }

    fn is_digit(&self, at: usize) -> bool {
        self.byte(at).is_ascii_digit()
    }

    fn skip_blanks(&mut self) {
        while is_blank(self.byte(self.at)) {
            self.at += 1;
        }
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
            if is_blank(self.byte(self.at)) {
                self.skip_blanks();
                let byte = self.byte(self.at);
                if byte != 0 && !byte.is_ascii_alphabetic() {
                    return Token::Blank;
                }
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
        let start = self.at;
        let digits = self.input[start..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        // Twelve and fourteen digits are a date and the time after it.
        let taken = if matches!(digits, 12 | 14) { 8 } else { digits };
        self.digits = digits;
        let value = self.input[start..start + taken]
            .iter()
            .try_fold(0_i64, |value, byte| {
                value.checked_mul(10)?.checked_add(i64::from(byte - b'0'))
            });
        let Some(value) = value else {
            return Token::Unknown;
        };
        self.digits = taken;
        self.at += taken;
        self.last = self.at - 1;
        match digits {
            12 | 14 => Token::LongDate(value),
            8 => Token::Digits8(value),
            6 => Token::Digits6(value),
            _ => {
                self.skip_blanks();
                Token::Number(value)
            }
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
        let word: String = self.input[start..self.at]
            .iter()
            .take(LONGEST)
            .map(|byte| char::from(*byte))
            .collect();
        let token = look_up(&word, self.info.rules.release);
        if let Token::Zone(west) | Token::SummerZone(west) = token {
            if self.is_digit(self.at) {
                // The `T` between a date and a time, not a zone.
                self.at = start + 1;
                return Token::Char(self.byte(start));
            }
            if matches!(self.byte(self.at), b'+' | b'-') && self.is_digit(self.at + 1) {
                if !self.is_digit(self.at + 2) || !self.is_digit(self.at + 3) {
                    return Token::ZoneHours(west);
                }
                if self.is_digit(self.at + 4) && !self.is_digit(self.at + 5) {
                    return Token::ZoneHoursMinutes(west);
                }
            }
        }
        self.skip_blanks();
        token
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

    /// A number of any length.
    fn expect_count(&mut self) -> Result<i64, Stop> {
        match self.next() {
            Token::Number(number) | Token::Digits6(number) | Token::Digits8(number) => Ok(number),
            _ => Err(Stop::Syntax),
        }
    }

    fn expect_unit(&mut self) -> Result<(Counter, i64), Stop> {
        match self.next() {
            Token::Unit(counter, scale) => Ok((counter, scale)),
            _ => Err(Stop::Syntax),
        }
    }

    fn take_sign(&mut self) -> Option<i64> {
        let sign = match self.peek() {
            Token::Char(b'+') => 1,
            Token::Char(b'-') => -1,
            _ => return None,
        };
        self.next();
        Some(sign)
    }

    /// C's `yyIncrFlags`.
    fn found(&mut self, items: u32) -> Result<(), Stop> {
        let repeated = self.info.seen & items;
        if repeated != 0 {
            return Err(Stop::Repeated(repeated));
        }
        self.info.seen |= items;
        Ok(())
    }

    fn int(&self, number: i64) -> i64 {
        self.info.rules.int(number)
    }

    fn set_date(&mut self, month: i64, day: i64) -> Result<(), Stop> {
        self.info.date.month = self.int(month);
        self.info.date.day = self.int(day);
        self.found(seen::FULL_DATE)
    }

    fn set_time(&mut self, hour: i64, minute: i64, second: i64, half: HalfDay) {
        self.info.hour = self.int(hour);
        self.info.minute = self.int(minute);
        self.info.second = self.int(second);
        self.info.half_day = half;
    }

    fn set_zone(&mut self, west: i64, summer: bool) -> Result<(), Stop> {
        self.info.west = super::low_word(west);
        self.info.summer = summer;
        self.found(seen::ZONE)
    }

    fn set_weekday(&mut self, weekday: i64, ordinal: i64) -> Result<(), Stop> {
        let limit = super::MAX_RELATIVE;
        self.info.day_ordinal = if self.info.rules.checked() {
            ordinal.clamp(-limit, limit)
        } else {
            super::low_word(ordinal)
        };
        self.info.date.weekday = weekday;
        self.found(seen::WEEKDAY)?;
        self.info.seen |= seen::RELATIVE;
        Ok(())
    }

    fn counter(&mut self, counter: Counter) -> &mut i64 {
        match counter {
            Counter::Months => &mut self.info.months,
            Counter::Days => &mut self.info.days,
            Counter::Seconds => &mut self.info.relative_seconds,
        }
    }

    /// Add to a relative count, and take the `ago` that may follow.
    fn add(&mut self, count: i64, (counter, scale): (Counter, i64)) {
        let more = i128::from(count) * i128::from(scale);
        let sum = i128::from(*self.counter(counter)) + more;
        *self.counter(counter) = self.info.rules.relative(sum);
        self.info.seen |= seen::RELATIVE;
        if self.peek() == Token::Ago {
            self.next();
            for counter in [Counter::Months, Counter::Days, Counter::Seconds] {
                let count = self.counter(counter);
                *count = count.wrapping_neg();
            }
        }
    }

    fn item(&mut self) -> Result<(), Stop> {
        match self.next() {
            Token::Number(number) => self.after_number(number),
            Token::Digits8(number) | Token::Digits6(number) => {
                if let Token::Unit(..) = self.peek() {
                    let unit = self.expect_unit()?;
                    self.add(number, unit);
                    return Ok(());
                }
                self.year = number / 10_000;
                self.iso_date(number / 100 % 100, number % 100)
            }
            Token::LongDate(date) => self.long_date(date),
            Token::Month(month) => self.after_month(month),
            Token::Weekday(weekday) => {
                self.take_comma();
                self.set_weekday(weekday, 1)
            }
            Token::Zone(west) => {
                let summer = self.peek() == Token::Dst;
                if summer {
                    self.next();
                }
                self.set_zone(west, summer)
            }
            Token::SummerZone(west) => self.set_zone(west, true),
            Token::ZoneHours(west) => {
                let sign = self.take_sign().ok_or(Stop::Syntax)?;
                let hours = self.expect_count()?;
                self.set_zone(
                    west.wrapping_sub(sign.wrapping_mul(hours.wrapping_mul(60))),
                    false,
                )
            }
            Token::ZoneHoursMinutes(west) => {
                let sign = self.take_sign().ok_or(Stop::Syntax)?;
                let offset = self.expect_count()?;
                self.set_zone(west - sign * (offset % 100 + offset / 100 * 60), false)
            }
            Token::Epoch => {
                self.year = 1970;
                self.set_date(1, 1)
            }
            Token::Stardate => self.stardate(),
            Token::Shift(counter, count) => {
                self.add(count, (counter, 1));
                Ok(())
            }
            Token::Next => self.after_next(),
            Token::Char(b'+') => self.after_sign(1),
            Token::Char(b'-') => self.after_sign(-1),
            Token::End
            | Token::Blank
            | Token::Char(_)
            | Token::Dst
            | Token::HalfDay(_)
            | Token::Unit(..)
            | Token::Ago
            | Token::Unknown => Err(Stop::Syntax),
        }
    }

    fn take_comma(&mut self) -> bool {
        let found = self.take_char(b',');
        if found && self.peek() == Token::Blank {
            self.next();
        }
        found
    }

    fn after_number(&mut self, number: i64) -> Result<(), Stop> {
        match self.peek() {
            Token::Weekday(weekday) => {
                self.next();
                self.set_weekday(weekday, number)
            }
            Token::HalfDay(half) => {
                self.next();
                self.set_time(number, 0, 0, half);
                self.found(seen::TIME)
            }
            Token::Month(month) => {
                self.next();
                if let Token::Number(year) = self.peek() {
                    self.next();
                    self.year = year;
                }
                self.set_date(month, number)
            }
            Token::Char(b':') => {
                self.time(number)?;
                if let Token::HalfDay(half) = self.peek() {
                    self.next();
                    self.info.half_day = half;
                }
                self.found(seen::TIME)
            }
            Token::Char(b'-') => {
                self.next();
                self.after_dash(number)
            }
            Token::Char(b'/') => {
                self.next();
                let day = self.expect_number()?;
                if self.take_char(b'/') {
                    self.year = self.expect_number()?;
                }
                self.set_date(number, day)
            }
            Token::Unit(..) => {
                let unit = self.expect_unit()?;
                self.add(number, unit);
                Ok(())
            }
            _ => self.lone_number(number),
        }
    }

    /// A time by itself, or the year of a date whose time came first.
    fn lone_number(&mut self, number: i64) -> Result<(), Stop> {
        let all = seen::TIME | seen::FULL_DATE;
        if self.info.has_all(all) && !self.info.has(seen::STARDATE) {
            self.year = number;
            return Ok(());
        }
        self.found(seen::TIME)?;
        if self.digits <= 2 {
            self.set_time(number, 0, 0, HalfDay::None);
        } else {
            self.set_time(number / 100, number % 100, 0, HalfDay::None);
        }
        Ok(())
    }

    /// `:mm` and perhaps `:ss` after an hour.
    fn time(&mut self, hour: i64) -> Result<(), Stop> {
        self.expect_char(b':')?;
        let minute = self.expect_number()?;
        let second = if self.take_char(b':') {
            self.expect_number()?
        } else {
            0
        };
        self.set_time(hour, minute, second, HalfDay::None);
        Ok(())
    }

    fn after_dash(&mut self, number: i64) -> Result<(), Stop> {
        match self.next() {
            Token::Month(month) => {
                self.expect_char(b'-')?;
                self.year = self.expect_number()?;
                self.set_date(month, number)
            }
            Token::Number(month) => {
                self.expect_char(b'-')?;
                let day = self.expect_number()?;
                self.year = number;
                self.iso_date(month, day)
            }
            _ => Err(Stop::Syntax),
        }
    }

    /// The time that may follow an ISO 8601 date.
    fn iso_date(&mut self, month: i64, day: i64) -> Result<(), Stop> {
        if !matches!(self.peek(), Token::Blank | Token::Char(b'T')) {
            return self.set_date(month, day);
        }
        self.next();
        match self.next() {
            Token::Digits6(time) => {
                self.set_time(
                    time / 10_000,
                    time / 100 % 100,
                    time % 100,
                    self.info.half_day,
                );
            }
            Token::Number(hour) => self.time(hour)?,
            _ => return Err(Stop::Syntax),
        }
        self.found_both(month, day)
    }

    fn found_both(&mut self, month: i64, day: i64) -> Result<(), Stop> {
        self.info.date.month = self.int(month);
        self.info.date.day = self.int(day);
        self.found(seen::TIME | seen::FULL_DATE)
    }

    fn long_date(&mut self, date: i64) -> Result<(), Stop> {
        let (hour, minute, second) = match self.next() {
            Token::Digits6(time) => (time / 10_000, time / 100 % 100, time % 100),
            Token::Number(time) => (time / 100, time % 100, 0),
            _ => return Err(Stop::Syntax),
        };
        self.year = date / 10_000;
        self.set_time(hour, minute, second, self.info.half_day);
        self.found_both(date / 100 % 100, date % 100)
    }

    fn after_month(&mut self, month: i64) -> Result<(), Stop> {
        let day = self.expect_number()?;
        if self.take_comma() {
            self.year = self.expect_number()?;
        }
        self.set_date(month, day)
    }

    fn stardate(&mut self) -> Result<(), Stop> {
        let date = self.expect_count()?;
        self.expect_char(b'.')?;
        let tenths = self.expect_number()?;
        self.year = date / 1000 + super::super::conversion::RODDENBERRY;
        let length = 365 + i64::from(super::super::is_leap(self.year));
        let days = date % 1000 * length / 1000;
        self.info.days = self.info.days.wrapping_add(days);
        let sum = i128::from(self.info.relative_seconds) + i128::from(tenths) * 8640;
        self.info.relative_seconds = self.info.rules.relative(sum);
        self.info.seen |= seen::RELATIVE;
        self.found_both(1, 1)?;
        self.info.seen |= seen::STARDATE;
        Ok(())
    }

    fn after_next(&mut self) -> Result<(), Stop> {
        match self.next() {
            Token::Weekday(weekday) => self.set_weekday(weekday, 2),
            Token::Month(month) => self.set_ordinal_month(month, 1),
            Token::Unit(counter, scale) => {
                self.add(1, (counter, scale));
                Ok(())
            }
            Token::Number(count) => {
                if let Token::Month(month) = self.peek() {
                    self.next();
                    return self.set_ordinal_month(month, count);
                }
                let unit = self.expect_unit()?;
                self.add(count, unit);
                Ok(())
            }
            Token::Digits6(count) | Token::Digits8(count) => {
                let unit = self.expect_unit()?;
                self.add(count, unit);
                Ok(())
            }
            _ => Err(Stop::Syntax),
        }
    }

    fn set_ordinal_month(&mut self, month: i64, count: i64) -> Result<(), Stop> {
        self.info.month_steps = self.int(count);
        self.info.month_ordinal = month;
        self.found(seen::ORDINAL_MONTH)?;
        self.info.seen |= seen::RELATIVE;
        Ok(())
    }

    fn after_sign(&mut self, sign: i64) -> Result<(), Stop> {
        let spaced = self.peek() == Token::Blank;
        if spaced {
            self.next();
        }
        let token = self.peek();
        let count = self.expect_count()?;
        let signed = sign.wrapping_mul(count);
        if let Token::Number(_) = token {
            match self.peek() {
                Token::Weekday(weekday) => {
                    self.next();
                    return self.set_weekday(weekday, signed);
                }
                Token::Unit(..) => {}
                _ if !spaced => return self.numeric_zone(sign, count),
                _ => {}
            }
        }
        let unit = self.expect_unit()?;
        self.add(signed, unit);
        Ok(())
    }

    fn numeric_zone(&mut self, sign: i64, offset: i64) -> Result<(), Stop> {
        let minutes = match self.digits {
            4 => offset % 100 + offset / 100 * 60,
            0..=2 => offset.wrapping_mul(60),
            _ => return Err(Stop::Silent),
        };
        self.set_zone(minutes.wrapping_mul(-sign), false)
    }
}

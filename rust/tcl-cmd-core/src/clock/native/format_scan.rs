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

//! `clock scan -format` of Tcl 9, after `tclClockFmt.c`.
//!
//! C doesn't try again when a later token fails. It gives each token as much of
//! the input as the tokens after it seem to leave, which [`Scanner::limits`]
//! works out, and then takes what matches.

use super::super::conversion::{DAY, EPOCH_JDN, RODDENBERRY};
use super::super::format_scan::no_match;
use super::{Catalog, Date, DateInfo, FindZone, HalfDay, second_of_day, seen};
use crate::error::CmdError;

/// More than any input has.
const UNLIMITED: isize = 0xffff;

/// Where a scanned number goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Day,
    Month,
    Year,
    Hour,
    Minute,
    Second,
    JulianDay,
    YearDay,
    Century,
    IsoYear,
    IsoWeek,
    Seconds,
    LocalSeconds,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Digits for a field, or to be looked at and left.
    Int(Option<Field>),
    Wide(Field),
    Words(Words),
    Blank,
    Text,
    Char(u8),
}

/// What only its own rules can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Words {
    Month,
    Weekday,
    WeekdayDigit,
    WeekdayNumeral,
    HalfDay,
    Zone,
    Stardate,
    Era,
    /// A Julian Date that starts this many seconds into the day.
    JulianDate(i64),
    Numeral(Option<Field>),
}

impl Kind {
    fn is_digits(self) -> bool {
        matches!(self, Self::Int(_) | Self::Wide(_))
    }

    /// Whether C groups the two as tokens of one type.
    fn is_like(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }
}

#[derive(Debug, Clone)]
struct Token<'a> {
    kind: Kind,
    text: &'a str,
    seen: u32,
    optional: bool,
    signed: bool,
    least: isize,
    most: isize,
    /// The least the tokens after this one take.
    after: isize,
    /// How many of the next tokens are of the same type, and their lengths.
    alike: usize,
    alike_least: isize,
    alike_most: isize,
}

impl<'a> Token<'a> {
    fn new(kind: Kind, text: &'a str, seen: u32, least: isize, most: isize) -> Self {
        Self {
            kind,
            text,
            seen,
            optional: false,
            signed: false,
            least,
            most,
            after: 0,
            alike: 0,
            alike_least: 0,
            alike_most: 0,
        }
    }

    fn length(&self) -> isize {
        match self.kind {
            Kind::Text => self.text.len().cast_signed(),
            _ => self.least,
        }
    }
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t'..=b'\r')
}

fn conversion(modifier: Option<u8>, letter: u8) -> Option<Token<'static>> {
    use seen::{
        CENTURY, DAY as MONTH_DAY, ISO_CENTURY, ISO_WEEK, ISO_YEAR, JULIAN_DAY, LOCAL_SECONDS,
        MONTH, SECONDS, TIME, WEEKDAY, YEAR, YEAR_DAY,
    };
    let int =
        |field, seen, least, most| Some(Token::new(Kind::Int(Some(field)), "", seen, least, most));
    let words = |words, seen| Some(Token::new(Kind::Words(words), "", seen, 0, UNLIMITED));
    let wide = |field, seen| {
        Some(Token {
            signed: true,
            ..Token::new(Kind::Wide(field), "", seen, 1, UNLIMITED)
        })
    };
    let optional = |token: Option<Token<'static>>| {
        token.map(|token| Token {
            optional: true,
            ..token
        })
    };
    let numeral = |field, seen| words(Words::Numeral(Some(field)), seen);
    let julian_date = |start| {
        Some(Token::new(
            Kind::Words(Words::JulianDate(start)),
            "",
            JULIAN_DAY,
            1,
            UNLIMITED,
        ))
    };
    match (modifier, letter) {
        (None, b'd' | b'e') => int(Field::Day, MONTH_DAY, 1, 2),
        (None, b'm' | b'N') => int(Field::Month, MONTH, 1, 2),
        (None, b'b' | b'B' | b'h') => words(Words::Month, MONTH),
        (None, b'y') => int(Field::Year, YEAR, 1, 2),
        (None, b'Y') => int(Field::Year, YEAR | CENTURY, 4, 4),
        (None, b'H' | b'k' | b'I' | b'l') => int(Field::Hour, TIME, 1, 2),
        (None, b'M') => int(Field::Minute, TIME, 1, 2),
        (None, b'S') => int(Field::Second, TIME, 1, 2),
        (None, b'p' | b'P') => words(Words::HalfDay, 0),
        (None, b'J') => wide(Field::JulianDay, JULIAN_DAY),
        (None, b'j') => int(Field::YearDay, YEAR_DAY, 1, 3),
        (None, b'C') => int(Field::Century, CENTURY | ISO_CENTURY, 1, 2),
        (None, b'g') => int(Field::IsoYear, ISO_YEAR, 2, 2),
        (None, b'G') => int(Field::IsoYear, ISO_YEAR | ISO_CENTURY, 4, 4),
        (None, b'V') => int(Field::IsoWeek, ISO_WEEK, 1, 2),
        (None, b'a' | b'A') => words(Words::Weekday, WEEKDAY),
        (None, b'u' | b'w') => words(Words::WeekdayDigit, WEEKDAY),
        (None, b'z' | b'Z') => optional(words(Words::Zone, 0)),
        (None, b'U' | b'W') => optional(Some(Token::new(Kind::Int(None), "", 0, 1, 2))),
        (None, b's') => wide(Field::Seconds, SECONDS),
        (None, b'n') => Some(Token::new(Kind::Char(b'\n'), "", 0, 1, 1)),
        (None, b't') => Some(Token::new(Kind::Char(b'\t'), "", 0, 1, 1)),
        (None, b'Q') => Some(Token::new(
            Kind::Words(Words::Stardate),
            "",
            LOCAL_SECONDS,
            16,
            30,
        )),
        (Some(b'E'), b'E') => words(Words::Era, 0),
        (Some(b'E'), b'J') => julian_date(0),
        (Some(b'E'), b'j') => julian_date(DAY / 2),
        (Some(b'E'), b'y') => words(Words::Numeral(None), 0),
        (Some(b'E'), b's') => wide(Field::LocalSeconds, LOCAL_SECONDS),
        (Some(b'O'), b'd' | b'e') => numeral(Field::Day, MONTH_DAY),
        (Some(b'O'), b'm') => numeral(Field::Month, MONTH),
        (Some(b'O'), b'y') => numeral(Field::Year, YEAR),
        (Some(b'O'), b'H' | b'k' | b'I' | b'l') => numeral(Field::Hour, TIME),
        (Some(b'O'), b'M') => numeral(Field::Minute, TIME),
        (Some(b'O'), b'S') => numeral(Field::Second, TIME),
        (Some(b'O'), b'u' | b'w') => words(Words::WeekdayNumeral, WEEKDAY),
        _ => None,
    }
}

/// The tokens of a format, and how many blanks it asks for.
fn tokens(format: &str) -> (Vec<Token<'_>>, isize) {
    let bytes = format.as_bytes();
    let mut out: Vec<Token<'_>> = Vec::new();
    let mut blanks = 0;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if byte == b'%' && bytes.get(at + 1) == Some(&b'%') {
            // Never part of the text before it, which would have both signs.
            out.push(Token::new(Kind::Text, &format[at + 1..at + 2], 0, 1, 1));
            at += 2;
            continue;
        }
        if byte == b'%' {
            let modifier = bytes
                .get(at + 1)
                .copied()
                .filter(|byte| matches!(byte, b'E' | b'O'));
            let end = at + 1 + usize::from(modifier.is_some());
            if let Some(token) = bytes
                .get(end)
                .and_then(|letter| conversion(modifier, *letter))
            {
                for before in out.iter_mut().rev() {
                    if !before.kind.is_like(token.kind) {
                        break;
                    }
                    before.alike += 1;
                    before.alike_least += token.least;
                    before.alike_most += token.most;
                }
                blanks += isize::from(matches!(token.kind, Kind::Char(_)));
                out.push(token);
                at = end + 1;
                continue;
            }
        } else if is_space(byte) {
            let end = at
                + bytes[at..]
                    .iter()
                    .take_while(|byte| is_space(**byte))
                    .count();
            out.push(Token::new(Kind::Blank, &format[at..end], 0, 1, 1));
            blanks += 1;
            at = end;
            continue;
        }
        // Text goes on to the next group, blanks and all.
        let end = format[at..]
            .char_indices()
            .skip(1)
            .find(|(_, c)| *c == '%')
            .map_or(format.len(), |(next, _)| at + next);
        blanks += bytes[at..end]
            .iter()
            .filter(|byte| is_space(**byte))
            .count()
            .cast_signed();
        match out.last_mut() {
            Some(last) if last.kind == Kind::Text => {
                let start = at - last.text.len();
                last.text = &format[start..end];
            }
            _ => out.push(Token::new(Kind::Text, &format[at..end], 0, 1, 1)),
        }
        at = end;
    }
    let mut after = 0;
    for token in out.iter_mut().rev() {
        token.after = after;
        after += token.length();
    }
    (out, blanks)
}

/// The words of a list by their beginnings, C's `TclStrIdxTree`.
#[derive(Debug)]
struct Node {
    /// The characters after those of the parent.
    key: Vec<char>,
    /// Nothing where words of different values begin alike.
    value: Option<i64>,
    children: Vec<Node>,
}

#[derive(Debug, Default)]
struct WordTree(Vec<Node>);

impl WordTree {
    /// A tree of lists whose elements count from 0 in each.
    fn new<const N: usize>(lists: [Vec<String>; N]) -> Self {
        let mut tree = Self::default();
        for list in lists {
            for (word, value) in list.iter().zip(0..) {
                let word: Vec<char> = word.to_lowercase().chars().collect();
                insert(&mut tree.0, &word, value);
            }
        }
        tree
    }

    /// The value and byte length of the longest beginning of `input` that says
    /// which word is meant.
    fn find(&self, input: &str, most: usize) -> Option<(i64, usize)> {
        let mut nodes = &self.0;
        let mut at = 0;
        let mut sure = None;
        loop {
            let Some((node, chars, bytes)) = nodes.iter().find_map(|node| {
                let (chars, bytes) = common(&node.key, &input[at..], most.saturating_sub(at));
                (chars > 0).then_some((node, chars, bytes))
            }) else {
                return sure;
            };
            at += bytes;
            let found = node.value.map(|value| (value, at));
            if at >= most || chars < node.key.len() || node.children.is_empty() {
                return found;
            }
            sure = found.or(sure);
            nodes = &node.children;
        }
    }
}

/// How many characters, and bytes of `input`, `key` and `input` share.
fn common(key: &[char], input: &str, most: usize) -> (usize, usize) {
    let mut bytes = 0;
    let mut chars = 0;
    for (wanted, given) in key.iter().zip(input.chars()) {
        if bytes >= most || !(given == *wanted || given.to_lowercase().eq([*wanted])) {
            break;
        }
        bytes += given.len_utf8();
        chars += 1;
    }
    (chars, bytes)
}

fn insert(nodes: &mut Vec<Node>, word: &[char], value: i64) {
    let leaf = |key: &[char]| Node {
        key: key.to_vec(),
        value: Some(value),
        children: Vec::new(),
    };
    let shared = |node: &Node| {
        node.key
            .iter()
            .zip(word)
            .take_while(|(a, b)| a == b)
            .count()
    };
    let found = nodes
        .iter_mut()
        .map(|node| (shared(node), node))
        .find(|(shared, _)| *shared > 0);
    let Some((shared, node)) = found else {
        if !word.is_empty() {
            nodes.push(leaf(word));
        }
        return;
    };
    // A word that begins a known one is left out.
    if shared == word.len() {
        return;
    }
    let rest = &word[shared..];
    if shared < node.key.len() {
        let tail = node.key.split_off(shared);
        let old = Node {
            key: tail,
            value: node.value,
            children: std::mem::take(&mut node.children),
        };
        node.value = node.value.filter(|known| *known == value);
        node.children = vec![old, leaf(rest)];
    } else if !node.children.is_empty() {
        insert(&mut node.children, rest, value);
    } else if node.value == Some(value) {
        node.key.extend_from_slice(rest);
    } else {
        node.children.push(leaf(rest));
    }
}

/// How a token failed.
enum Stop {
    NoMatch,
    Error(CmdError),
}

impl From<CmdError> for Stop {
    fn from(error: CmdError) -> Self {
        Self::Error(error)
    }
}

struct Scanner<'a> {
    input: &'a str,
    /// The end without the blanks there, but for one.
    end: usize,
    at: usize,
    /// Blanks that the format doesn't ask for.
    blanks: isize,
    catalog: &'a Catalog,
    info: &'a mut DateInfo,
    find_zone: FindZone<'a>,
}

/// `input` as `format` describes it, in seconds.
pub(in crate::clock) fn scan(
    mut info: DateInfo,
    input: &str,
    format: &str,
    catalog: &Catalog,
    find_zone: FindZone<'_>,
) -> Result<i64, CmdError> {
    let format = catalog.localize(format);
    let (tokens, asked) = tokens(&format);
    let text = input.trim_end_matches(|c: char| u8::try_from(c).is_ok_and(is_space));
    let end = input.len().min(text.len() + 1);
    let end = if text.len() == input.len() {
        input.len()
    } else {
        end
    };
    let given = input.as_bytes()[..end]
        .iter()
        .filter(|byte| is_space(**byte))
        .count()
        .cast_signed();
    let mut scanner = Scanner {
        input,
        end,
        at: 0,
        blanks: (given - asked).max(0),
        catalog,
        info: &mut info,
        find_zone,
    };
    let seen = match scanner.run(&tokens) {
        Ok(seen) => seen,
        Err(Stop::Error(error)) => return Err(error),
        Err(Stop::NoMatch) => return Err(no_match()),
    };
    info.settle(seen);
    info.finish()
}

impl Scanner<'_> {
    fn byte(&self, at: usize) -> u8 {
        self.input.as_bytes().get(at).copied().unwrap_or(0)
    }

    /// How many bytes from a place match, up to another that may be past the end.
    fn count(&self, from: usize, to: usize, matches: impl Fn(u8) -> bool) -> usize {
        let to = to.min(self.input.len());
        self.input.as_bytes()[from.min(to)..to]
            .iter()
            .take_while(|byte| matches(**byte))
            .count()
    }

    /// C's `FindTokenBegin`: where between two places a token can begin.
    fn beginning(&self, from: usize, to: usize, token: &Token<'_>) -> usize {
        let matches = |byte: u8| match token.kind {
            Kind::Int(_) | Kind::Wide(_) => byte.is_ascii_digit() || is_space(byte),
            Kind::Text => is_space(byte) || token.text.as_bytes().first() == Some(&byte),
            Kind::Blank => is_space(byte),
            Kind::Char(wanted) => byte == wanted || is_space(byte),
            Kind::Words(_) => true,
        };
        if from >= to {
            return from;
        }
        from + self.count(from, to, |byte| !matches(byte))
    }

    /// C's `DetermineGreedySearchLen`: the least and the most a token may take.
    fn limits(&self, tokens: &[Token<'_>], index: usize) -> (usize, usize) {
        let token = &tokens[index];
        let at = self.at.cast_signed();
        let place = |at: isize| usize::try_from(at).unwrap_or(0);
        let mut least = token.least;
        let mut end = self.end.cast_signed();
        if let Some(next) = tokens.get(index + 1) {
            end -= token.after + self.blanks;
            let from = at + least;
            let begins = self.beginning(place(from), place(end), next).cast_signed();
            if from < end && begins < end {
                least = begins - at;
            }
        }
        least = least.max(token.least);
        let mut most = (end - at).min(token.most).max(least);
        most = most.min((self.end - self.at).cast_signed());
        if token.kind.is_digits() {
            most = self
                .count(self.at, self.at + place(most), |byte| byte.is_ascii_digit())
                .cast_signed();
        }
        if least < most && token.alike > 0 {
            let mut from = at + most;
            let mut to = (from + token.alike_most + self.blanks + 1).min(self.end.cast_signed());
            from += token.alike_least;
            if let Some(next) = tokens.get(index + token.alike + 1).filter(|_| from < to) {
                while least < most {
                    if (self.beginning(place(from), place(to), next).cast_signed()) < to {
                        break;
                    }
                    most -= 1;
                    from -= 1;
                    to -= 1;
                }
            } else if from > to {
                most = (most - (from - to)).max(least);
            }
        }
        (place(least), place(most))
    }

    fn run(&mut self, tokens: &[Token<'_>]) -> Result<u32, Stop> {
        let mut seen = 0;
        let mut index = 0;
        while let Some(token) = tokens.get(index) {
            if matches!(token.kind, Kind::Int(_) | Kind::Wide(_) | Kind::Words(_)) {
                let blanks = self.count(self.at, self.end, is_space);
                self.at += blanks;
                self.blanks -= blanks.cast_signed();
            }
            if self.at >= self.end {
                break;
            }
            self.take(tokens, index, &mut seen)?;
            index += 1;
        }
        if self.at < self.end {
            self.at += self.count(self.at, self.end, is_space);
            if self.at < self.end {
                return Err(Stop::NoMatch);
            }
        }
        // Only what is optional may be left, after a blank each.
        while let Some(mut token) = tokens.get(index) {
            if token.kind == Kind::Blank {
                index += 1;
                token = tokens.get(index).ok_or(Stop::NoMatch)?;
            }
            if !token.optional {
                return Err(Stop::NoMatch);
            }
            index += 1;
        }
        Ok(seen)
    }

    fn take(&mut self, tokens: &[Token<'_>], index: usize, seen: &mut u32) -> Result<(), Stop> {
        let token = &tokens[index];
        match token.kind {
            Kind::Int(_) | Kind::Wide(_) => {
                let mut sign = 1;
                let start = self.at;
                if token.signed && matches!(self.byte(self.at), b'+' | b'-') {
                    sign = if self.byte(self.at) == b'-' { -1 } else { 1 };
                    self.at += 1;
                }
                let (_, most) = self.limits(tokens, index);
                if most.cast_signed() < token.least {
                    self.at = start;
                    return if token.optional {
                        Ok(())
                    } else {
                        Err(Stop::NoMatch)
                    };
                }
                let digits = &self.input[self.at..self.at + most];
                let value = Some(digits)
                    // C counts the digits, zeros and all.
                    .filter(|digits| digits.len() <= 19)
                    .and_then(|digits| digits.parse::<i128>().ok())
                    .and_then(|value| i64::try_from(value * sign).ok())
                    .filter(|value| {
                        matches!(token.kind, Kind::Wide(_)) || i32::try_from(*value).is_ok()
                    })
                    .ok_or_else(|| {
                        CmdError::with_error_code(
                            "integer value too large to represent",
                            "CLOCK dateTooLarge",
                        )
                    })?;
                if let Kind::Int(Some(field)) | Kind::Wide(field) = token.kind {
                    self.set(field, value);
                    self.at += most;
                    *seen |= token.seen;
                }
            }
            Kind::Words(words) => {
                let start = self.at;
                let (least, most) = self.limits(tokens, index);
                match self.words(words, least, most) {
                    Ok(()) => {
                        let taken = &self.input.as_bytes()[start..self.at.min(self.input.len())];
                        self.blanks -= taken
                            .iter()
                            .filter(|byte| is_space(**byte))
                            .count()
                            .cast_signed();
                        *seen |= token.seen;
                    }
                    Err(Stop::NoMatch) if token.optional => self.at = start,
                    Err(stop) => return Err(stop),
                }
            }
            Kind::Blank => {
                let blanks = self.count(self.at, self.end, is_space);
                if blanks == 0 {
                    return Err(Stop::NoMatch);
                }
                self.at += blanks;
                self.blanks -= blanks.cast_signed() - 1;
            }
            Kind::Text => {
                let wanted: Vec<char> = token.text.to_lowercase().chars().collect();
                let (chars, bytes) = common(&wanted, &self.input[self.at..], self.end - self.at);
                if chars < wanted.len() {
                    return Err(Stop::NoMatch);
                }
                self.at += bytes;
            }
            Kind::Char(wanted) => {
                if self.byte(self.at) != wanted {
                    return Err(Stop::NoMatch);
                }
                self.at += 1;
                self.blanks -= 1;
            }
        }
        Ok(())
    }

    fn set(&mut self, field: Field, value: i64) {
        let info = &mut *self.info;
        match field {
            Field::Day => info.date.day = value,
            Field::Month => info.date.month = value,
            Field::Year => info.date.year = value,
            Field::Hour => info.hour = value,
            Field::Minute => info.minute = value,
            Field::Second => info.second = value,
            Field::JulianDay => info.date.julian_day = value,
            Field::YearDay => info.date.year_day = value,
            Field::Century => info.century = value,
            Field::IsoYear => info.date.iso_year = value,
            Field::IsoWeek => info.date.iso_week = value,
            Field::Seconds => info.seconds = value,
            Field::LocalSeconds => info.local = Some(value),
        }
    }

    /// The value of the longest word of a list that the input begins with.
    fn look_up<const N: usize>(
        &mut self,
        keys: [&str; N],
        least: usize,
        most: usize,
    ) -> Result<i64, Stop> {
        let tree = WordTree::new(keys.map(|key| self.catalog.list(key)));
        let (value, length) = tree
            .find(&self.input[self.at..], most)
            .filter(|(_, length)| *length >= least)
            .ok_or(Stop::NoMatch)?;
        self.at += length;
        Ok(value)
    }

    /// C's `ObjListSearch`, which takes the longest beginning of a word and
    /// the first word of several.
    fn choose(&mut self, words: &[&str], mut least: usize, most: usize) -> Result<usize, Stop> {
        let input = &self.input[self.at..];
        let mut best = None;
        for (index, word) in words.iter().enumerate() {
            let wanted: Vec<char> = word.to_lowercase().chars().collect();
            let (_, length) = common(&wanted, input, most);
            if word.len() >= least && length > 0 && length >= least {
                best = Some((index, length));
                if length >= most {
                    break;
                }
                least = length + 1;
            }
        }
        let (index, length) = best.ok_or(Stop::NoMatch)?;
        self.at += length;
        Ok(index)
    }

    fn words(&mut self, words: Words, least: usize, most: usize) -> Result<(), Stop> {
        match words {
            Words::Month => {
                let month = self.look_up(["MONTHS_FULL", "MONTHS_ABBREV"], least, most)?;
                self.info.date.month = month + 1;
            }
            Words::WeekdayDigit if least <= 1 && most >= 1 => {
                let digit = self.byte(self.at);
                if !digit.is_ascii_digit() {
                    return Err(Stop::NoMatch);
                }
                self.set_weekday(i64::from(digit - b'0'))?;
                self.at += 1;
            }
            Words::WeekdayNumeral => {
                let day = self.look_up(["LOCALE_NUMERALS"], least, most)?;
                self.set_weekday(day)?;
                // C takes one more, whatever it is.
                self.at += self.input[self.at..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
            }
            Words::Weekday | Words::WeekdayDigit => {
                let keys = ["DAYS_OF_WEEK_ABBREV", "DAYS_OF_WEEK_FULL"];
                let day = self.look_up(keys, least, most)?;
                self.info.date.weekday = if day == 0 { 7 } else { day };
            }
            Words::HalfDay => {
                let catalog = self.catalog;
                let words = [catalog.text("AM"), catalog.text("PM")];
                self.info.half_day = match self.choose(&words, least, most)? {
                    0 => HalfDay::Morning,
                    _ => HalfDay::Afternoon,
                };
            }
            Words::Era => {
                let catalog = self.catalog;
                let words = [
                    catalog.text("BCE"),
                    catalog.text("CE"),
                    "b.c.e.",
                    "c.e.",
                    "b.c.",
                    "a.d.",
                ];
                self.info.date.bce = self.choose(&words, least, most)? % 2 == 0;
            }
            Words::Numeral(field) => {
                let value = self.look_up(["LOCALE_NUMERALS"], least, most)?;
                if let Some(field) = field {
                    self.set(field, value);
                }
            }
            Words::Zone => self.zone(least, most)?,
            Words::Stardate => self.stardate(most)?,
            Words::JulianDate(start) => self.julian_date(start, most)?,
        }
        Ok(())
    }

    fn set_weekday(&mut self, day: i64) -> Result<(), Stop> {
        if day > 7 {
            return Err(Stop::Error(CmdError::with_error_code(
                "day of week is greater than 7",
                "CLOCK badDayOfWeek",
            )));
        }
        self.info.date.weekday = if day == 0 { 7 } else { day };
        Ok(())
    }

    fn zone(&mut self, least: usize, most: usize) -> Result<(), Stop> {
        let mut at = self.at;
        let name = if matches!(self.byte(at), b'+' | b'-') {
            // `+00:00:00` is the longest.
            let most = most.min(9);
            let mut name = String::from(char::from(self.byte(at)));
            at += 1;
            while at - self.at + 1 < most {
                if !self.byte(at).is_ascii_digit() {
                    break;
                }
                name.push(char::from(self.byte(at)));
                at += 1;
                if !self.byte(at).is_ascii_digit() {
                    break;
                }
                name.push(char::from(self.byte(at)));
                at += 1;
                if at - self.at + 2 < most && self.byte(at) == b':' {
                    at += 1;
                }
            }
            name
        } else {
            at += self.count(at, self.end.min(at + most.min(4)), |byte| {
                byte.is_ascii_alphanumeric()
            });
            self.input[self.at..at].to_owned()
        };
        if at - self.at < least {
            return Err(Stop::NoMatch);
        }
        self.info.zone = (self.find_zone)(&name)?;
        self.at = at;
        Ok(())
    }

    /// The digits at a place as a number, which is 0 when there are none.
    fn digits(&self, from: usize, to: usize) -> Result<(i64, usize), Stop> {
        let digits = self.count(from, to, |byte| byte.is_ascii_digit());
        if digits == 0 {
            return Ok((0, from));
        }
        let end = from + digits;
        let value = self.input[from..end].parse().map_err(|_| Stop::NoMatch)?;
        Ok((value, end))
    }

    /// Digits after a point, as seconds of a day.
    fn part_of_day(&self, from: usize, to: usize) -> Result<(i64, usize), Stop> {
        let (value, end) = self.digits(from, to)?;
        let scale = u32::try_from(end - from)
            .ok()
            .filter(|digits| *digits <= 10 && i32::try_from(value).is_ok())
            .map(|digits| 10_i64.pow(digits))
            .ok_or(Stop::NoMatch)?;
        Ok((DAY * value / scale, end))
    }

    fn julian_date(&mut self, start: i64, most: usize) -> Result<(), Stop> {
        let to = self.end.min(self.at + most);
        let negative = self.byte(self.at) == b'-';
        let from = self.at + usize::from(matches!(self.byte(self.at), b'+' | b'-'));
        let (day, mut end) = self.digits(from, to)?;
        let day = if negative { -day } else { day };
        let mut part = 0;
        let has_part = end < to && self.byte(end) == b'.';
        if has_part {
            (part, end) = self.part_of_day(end + 1, to)?;
        }
        self.at = end;
        if !has_part && start == 0 {
            self.info.date.julian_day = day;
            return Ok(());
        }
        let second = start + part;
        let day = day.wrapping_add(second / DAY);
        self.info.second_of_day = second % DAY;
        self.info.date.julian_day = day;
        self.info.seconds = day
            .wrapping_sub(EPOCH_JDN)
            .wrapping_mul(DAY)
            .wrapping_add(second % DAY);
        self.info.seen |= seen::SECONDS;
        Ok(())
    }

    fn stardate(&mut self, most: usize) -> Result<(), Stop> {
        const WORD: &str = "stardate ";
        let to = self.end.min(self.at + most);
        let input = &self.input[self.at..];
        if !input
            .get(..WORD.len())
            .is_some_and(|word| word.eq_ignore_ascii_case(WORD))
        {
            return Err(Stop::NoMatch);
        }
        let mut at = self.at + WORD.len();
        at += self.count(at, to, is_space);
        at += usize::from(at < to && self.byte(at) == b'+');
        let digits = self.count(at, to, |byte| byte.is_ascii_digit());
        let point = at + digits;
        if point >= to || digits < 4 || self.byte(point) != b'.' {
            return Err(Stop::NoMatch);
        }
        let (years, _) = self.digits(at, point - 3)?;
        let (thousandths, _) = self.digits(point - 3, point)?;
        if i32::try_from(years).is_err() {
            return Err(Stop::NoMatch);
        }
        let (second, end) = self.part_of_day(point + 1, to)?;
        self.at = end;
        let date: &mut Date = &mut self.info.date;
        date.year = years + RODDENBERRY;
        date.bce = false;
        date.julian = false;
        let days = thousandths * (365 + i64::from(date.is_leap()));
        date.year_day = days / 1000 + 1 + i64::from(days % 1000 >= 500);
        date.join_year_day();
        self.info.local = Some((date.julian_day - EPOCH_JDN) * DAY + second);
        Ok(())
    }
}

impl DateInfo {
    /// The end of C's `TclClockScan`: which of the scanned parts make the date.
    fn settle(&mut self, scanned: u32) {
        self.seen |= scanned;
        if self.has(seen::SECONDS) {
            return;
        }
        if self.has(seen::ANY_DATE) && !self.has(seen::JULIAN_DAY) {
            self.stale.seconds = true;
            self.stale.julian_day = true;
            self.choose_week();
            self.complete_years();
        }
        if self.has(seen::TIME) {
            self.stale.seconds = true;
            self.second_of_day = second_of_day(self.hour, self.minute, self.second, self.half_day);
        } else if !self.has(seen::LOCAL_SECONDS) {
            self.stale.seconds = true;
            self.second_of_day = 0;
        }
    }

    /// Whether the date is one of a week, or of a month or year.
    fn choose_week(&mut self) {
        let month_day = self.has_all(seen::MONTH | seen::DAY);
        if self.has_all(seen::YEAR_DAY | seen::DAY) && !self.has(seen::MONTH) {
            self.seen &= !seen::DAY;
        }
        if self.has(seen::YEAR_DAY | seen::DAY) {
            let only_year_day_and_month = !self.has(seen::DAY) && self.has(seen::MONTH);
            if !self.has(seen::ISO_YEAR) && !only_year_day_and_month {
                self.seen &= !seen::ISO_WEEK;
            }
        } else if !self.has(seen::MONTH) && self.has(seen::WEEKDAY) {
            self.seen |= seen::ISO_WEEK;
        }
        if self.has(seen::ISO_WEEK)
            && self.has(seen::YEAR)
            && (self.has(seen::YEAR_DAY) || month_day)
            && (!self.has(seen::ISO_YEAR)
                || (self.has(seen::CENTURY) && !self.has(seen::ISO_CENTURY)))
        {
            self.seen &= !seen::ISO_WEEK;
        }
    }

    fn complete_years(&mut self) {
        let year = self.has(seen::YEAR);
        let iso_year = self.has(seen::ISO_YEAR);
        let century = 100 * self.century;
        if year && self.date.year < 100 {
            self.date.year = if self.has(seen::CENTURY) {
                self.date.year + century
            } else {
                self.rules.full_year(self.date.year)
            };
        }
        if !self.has(seen::ISO_WEEK | seen::ISO_YEAR) {
            return;
        }
        if year && !iso_year {
            self.date.iso_year = self.date.year;
        } else if self.date.iso_year < 100 {
            self.date.iso_year = if self.has(seen::ISO_CENTURY) {
                self.date.iso_year + century
            } else {
                self.rules.full_year(self.date.iso_year)
            };
        }
        if iso_year && !year {
            self.date.year = self.date.iso_year;
        }
    }
}

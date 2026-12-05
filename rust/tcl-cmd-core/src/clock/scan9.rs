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

//! `clock scan STRING -format FMT` as Tcl 9's C engine reads it
//! (`tclClockFmt.c` `TclClockScan` and its token tables, `tclClock.c`
//! `ClockScanCommit` and `ClockValidDate`), in the root (`C`) locale.
//!
//! Positions are byte offsets into the input and may stray outside it as C's
//! pointers do; a read outside the input sees the NUL terminator.

use std::sync::LazyLock;

use tcl_platform::Clock;

use super::zone::Zone;
use crate::error::CmdError;

mod calendar;
use calendar::{
    DAYS_IN_MONTH, DAYS_IN_PRIOR_MONTHS, DateFields, GREGORIAN_CHANGE_DATE,
    JULIAN_DAY_ZERO_SECONDS, SECONDS_PER_DAY,
};

const OPTIONAL: u32 = 1 << 0;
const POSIXSEC: u32 = 1 << 1;
const LOCALSEC: u32 = 1 << 2;
const JULIANDAY: u32 = 1 << 3;
const TIME: u32 = 1 << 4;
const CENTURY: u32 = 1 << 6;
const DAYOFMONTH: u32 = 1 << 7;
const DAYOFYEAR: u32 = 1 << 8;
const MONTH: u32 = 1 << 9;
const YEAR: u32 = 1 << 10;
const DAYOFWEEK: u32 = 1 << 11;
const ISO8601YEAR: u32 = 1 << 12;
const ISO8601WEEK: u32 = 1 << 13;
const ISO8601CENTURY: u32 = 1 << 14;
const SIGNED: u32 = 1 << 15;
const DATE: u32 =
    JULIANDAY | DAYOFMONTH | DAYOFYEAR | MONTH | YEAR | ISO8601YEAR | DAYOFWEEK | ISO8601WEEK;
const ASSEMBLE_JULIANDAY: u32 = 1 << 29;
const ASSEMBLE_SECONDS: u32 = 1 << 30;

/// C's `maxJDN` (5373484.499999994, sqlite's 9999-12-31 23:59:59) as the
/// first noon-based second past it: `julianDay + (secondOfDay - 43200) /
/// 86400 > maxJDN` exactly when the seconds reach this.
const MAX_JDN_SECONDS: i128 = 5_373_485 * 86_400;
/// `TCL_INV_SECONDS`, the local time a DST gap leaves behind.
const INV_SECONDS: i64 = -0x00F0_0000_0000_0000 - 1;
const YEAR_OF_CENTURY_SWITCH: i32 = 38;
const CURRENT_YEAR_CENTURY: i32 = 2000;
const RODDENBERRY: i32 = 1946;

const MONTHS_FULL: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const MONTHS_ABBREV: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const DAYS_OF_WEEK_ABBREV: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const DAYS_OF_WEEK_FULL: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MERIDIANS: [&str; 2] = ["am", "pm"];
/// `BCE`, `CE` and the fixed `b.c.e.`, `c.e.`, `b.c.`, `a.d.` spellings; odd
/// entries are the common era.
const ERAS: [&str; 6] = ["B.C.E.", "C.E.", "b.c.e.", "c.e.", "b.c.", "a.d."];

/// `LocalizeFormat`'s map for the root locale, tried in order at each position.
const LOCALE_FORMATS: [(&str, &str); 13] = [
    ("%%", "%%"),
    ("%D", "%m/%d/%Y"),
    ("%+", "%a %b %e %H:%M:%S %Z %Y"),
    ("%EY", "%EC%Ey"),
    ("%T", "%H:%M:%S"),
    ("%R", "%H:%M"),
    ("%r", "%I:%M:%S %P"),
    ("%X", "%H:%M:%S"),
    ("%EX", "%H:%M:%S"),
    ("%x", "%m/%d/%Y"),
    ("%Ex", "%m/%d/%Y"),
    ("%c", "%a %b %e %H:%M:%S %Y"),
    ("%Ec", "%a %b %e %H:%M:%S %Y"),
];

static MONTH_NAMES: LazyLock<IndexTree> =
    LazyLock::new(|| IndexTree::from_lists(&[&MONTHS_FULL, &MONTHS_ABBREV]));
static DAY_NAMES: LazyLock<IndexTree> =
    LazyLock::new(|| IndexTree::from_lists(&[&DAYS_OF_WEEK_ABBREV, &DAYS_OF_WEEK_FULL]));
static NUMERALS: LazyLock<IndexTree> = LazyLock::new(|| {
    let numerals: Vec<String> = (0..100).map(|n| format!("{n:02}")).collect();
    let words: Vec<&str> = numerals.iter().map(String::as_str).collect();
    IndexTree::from_lists(&[&words])
});

/// What a scan request carries besides the input and format.
pub(super) struct ScanRequest<'a> {
    pub base: i64,
    pub validate: bool,
    pub zone: Zone,
    /// Refuse a validated time inside a DST gap (Tcl 9; 8.5 and 8.6 move it
    /// past the gap).
    pub refuse_gap: bool,
    pub clock: &'a dyn Clock,
}

/// Scan `input` against `format`, returning UTC seconds.
pub(super) fn scan_format(
    input: &str,
    format: &str,
    request: ScanRequest<'_>,
) -> Result<i64, CmdError> {
    let format = localise(format);
    let (tokens, format_spaces) = tokenise(format.as_bytes());
    let base_local = request
        .base
        .saturating_add(i64::from(request.zone.offset_at(request.base)));
    let mut scanner = Scanner {
        input: input.as_bytes(),
        format: format.as_bytes(),
        tokens: &tokens,
        date: DateFields::from_local(request.base, base_local),
        flags: 0,
        meridian: Meridian::Hours24,
        space_count: 0,
        date_end: 0,
        cursor: 0,
        century: 0,
        zone: request.zone,
        clock: request.clock,
    };
    scanner.date.hour = 0;
    scanner.date.minutes = 0;
    scanner.date.second_of_min = 0;
    scanner.date.second_of_day = 0;
    scanner.scan(format_spaces)?;
    let mut stages = if request.validate {
        Stages {
            first: true,
            second: true,
        }
    } else {
        Stages::default()
    };
    scanner.commit(&mut stages, request.refuse_gap)?;
    if stages.first || stages.second {
        let pending = stages;
        scanner.validate(&mut stages, pending)?;
    }
    Ok(scanner.date.seconds)
}

/// `ClockLocalizeFormat` through `::tcl::clock::LocalizeFormat`'s `string map`.
fn localise(format: &str) -> String {
    let mut out = String::with_capacity(format.len());
    let mut rest = format;
    'outer: while let Some(c) = rest.chars().next() {
        for (key, value) in LOCALE_FORMATS {
            if let Some(after) = rest.strip_prefix(key) {
                out.push_str(value);
                rest = after;
                continue 'outer;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Int,
    Wide,
    Parser,
    Space,
    Word,
    Char,
}

/// The `DateInfo` field a numeric token stores into.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Field {
    None,
    DayOfMonth,
    Month,
    Year,
    Hour,
    Minutes,
    SecondOfMin,
    JulianDay,
    DayOfYear,
    Century,
    Iso8601Year,
    Iso8601Week,
    Seconds,
    LocalSeconds,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Parser {
    None,
    Month,
    DayOfWeek,
    LocaleDayOfWeek,
    AmPm,
    Era,
    Numerals,
    CalendarJdn,
    AstronomicalJdn,
    TimeZone,
    StarDate,
}

/// `ClockScanTokenMap`.
#[derive(Debug)]
struct Map {
    kind: Kind,
    flags: u32,
    min: isize,
    max: isize,
    field: Field,
    parser: Parser,
    ch: u8,
}

const UNBOUNDED: isize = 0xffff;

const fn number(kind: Kind, flags: u32, min: isize, max: isize, field: Field) -> Map {
    Map {
        kind,
        flags,
        min,
        max,
        field,
        parser: Parser::None,
        ch: 0,
    }
}

const fn parser(flags: u32, min: isize, max: isize, field: Field, parser: Parser) -> Map {
    Map {
        kind: Kind::Parser,
        flags,
        min,
        max,
        field,
        parser,
        ch: 0,
    }
}

const fn character(ch: u8) -> Map {
    Map {
        kind: Kind::Char,
        flags: 0,
        min: 1,
        max: 1,
        field: Field::None,
        parser: Parser::None,
        ch,
    }
}

const STANDARD_INDEX: &[u8] = b"dmbyYHMSpJjCgGVazUsntQ";
static STANDARD: [Map; 22] = [
    number(Kind::Int, DAYOFMONTH, 1, 2, Field::DayOfMonth),
    number(Kind::Int, MONTH, 1, 2, Field::Month),
    parser(MONTH, 0, UNBOUNDED, Field::None, Parser::Month),
    number(Kind::Int, YEAR, 1, 2, Field::Year),
    number(Kind::Int, YEAR | CENTURY, 4, 4, Field::Year),
    number(Kind::Int, TIME, 1, 2, Field::Hour),
    number(Kind::Int, TIME, 1, 2, Field::Minutes),
    number(Kind::Int, TIME, 1, 2, Field::SecondOfMin),
    parser(0, 0, UNBOUNDED, Field::None, Parser::AmPm),
    number(
        Kind::Wide,
        JULIANDAY | SIGNED,
        1,
        UNBOUNDED,
        Field::JulianDay,
    ),
    number(Kind::Int, DAYOFYEAR, 1, 3, Field::DayOfYear),
    number(Kind::Int, CENTURY | ISO8601CENTURY, 1, 2, Field::Century),
    number(Kind::Int, ISO8601YEAR, 2, 2, Field::Iso8601Year),
    number(
        Kind::Int,
        ISO8601YEAR | ISO8601CENTURY,
        4,
        4,
        Field::Iso8601Year,
    ),
    number(Kind::Int, ISO8601WEEK, 1, 2, Field::Iso8601Week),
    parser(DAYOFWEEK, 0, UNBOUNDED, Field::None, Parser::DayOfWeek),
    parser(OPTIONAL, 0, UNBOUNDED, Field::None, Parser::TimeZone),
    number(Kind::Int, OPTIONAL, 1, 2, Field::None),
    number(Kind::Wide, POSIXSEC | SIGNED, 1, UNBOUNDED, Field::Seconds),
    character(b'\n'),
    character(b'\t'),
    parser(LOCALSEC, 16, 30, Field::None, Parser::StarDate),
];
const STANDARD_ALIASES: (&[u8], &[u8]) = (b"eNBhkIlPAuwZW", b"dmbbHHHpaaazU");

const ERA_INDEX: &[u8] = b"EJjys";
static ERA: [Map; 5] = [
    parser(0, 0, UNBOUNDED, Field::None, Parser::Era),
    parser(
        JULIANDAY | SIGNED,
        1,
        UNBOUNDED,
        Field::None,
        Parser::CalendarJdn,
    ),
    parser(
        JULIANDAY | SIGNED,
        1,
        UNBOUNDED,
        Field::None,
        Parser::AstronomicalJdn,
    ),
    parser(0, 0, UNBOUNDED, Field::None, Parser::Numerals),
    number(
        Kind::Wide,
        LOCALSEC | SIGNED,
        1,
        UNBOUNDED,
        Field::LocalSeconds,
    ),
];

const ALTERNATIVE_INDEX: &[u8] = b"dmyHMSu";
static ALTERNATIVE: [Map; 7] = [
    parser(
        DAYOFMONTH,
        0,
        UNBOUNDED,
        Field::DayOfMonth,
        Parser::Numerals,
    ),
    parser(MONTH, 0, UNBOUNDED, Field::Month, Parser::Numerals),
    parser(YEAR, 0, UNBOUNDED, Field::Year, Parser::Numerals),
    parser(TIME, 0, UNBOUNDED, Field::Hour, Parser::Numerals),
    parser(TIME, 0, UNBOUNDED, Field::Minutes, Parser::Numerals),
    parser(TIME, 0, UNBOUNDED, Field::SecondOfMin, Parser::Numerals),
    parser(
        DAYOFWEEK,
        0,
        UNBOUNDED,
        Field::None,
        Parser::LocaleDayOfWeek,
    ),
];
const ALTERNATIVE_ALIASES: (&[u8], &[u8]) = (b"ekIlw", b"dHHHu");

static SPACE: Map = Map {
    kind: Kind::Space,
    flags: 0,
    min: 1,
    max: 1,
    field: Field::None,
    parser: Parser::None,
    ch: 0,
};
static WORD: Map = Map {
    kind: Kind::Word,
    flags: 0,
    min: 1,
    max: 1,
    field: Field::None,
    parser: Parser::None,
    ch: 0,
};

/// `ClockScanToken`.
#[derive(Debug)]
struct Token {
    map: &'static Map,
    /// The specifier letter, or the first byte of a word.
    letter: u8,
    word: (usize, usize),
    look_min: isize,
    look_max: isize,
    look_tokens: usize,
    end_distance: isize,
}

impl Token {
    fn new(map: &'static Map, letter: u8, word: (usize, usize)) -> Self {
        Self {
            map,
            letter,
            word,
            look_min: 0,
            look_max: 0,
            look_tokens: 0,
            end_distance: 0,
        }
    }
}

/// C's `isspace` in the `C` locale.
fn is_space(byte: u8) -> bool {
    byte == b' ' || (b'\t'..=b'\r').contains(&byte)
}

/// The byte length of the UTF-8 sequence `lead` starts (`Tcl_UtfNext`).
fn utf_len(lead: u8) -> isize {
    match lead {
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1,
    }
}

fn byte_at(bytes: &[u8], at: isize) -> u8 {
    usize::try_from(at)
        .ok()
        .and_then(|at| bytes.get(at).copied())
        .unwrap_or(0)
}

/// `TclUtfToUniChar` at `at`, reading NUL outside `bytes`.
fn char_at(bytes: &[u8], at: isize) -> (u32, isize) {
    let lead = byte_at(bytes, at);
    if lead < 0x80 {
        return (u32::from(lead), 1);
    }
    let width = utf_len(lead);
    let start = at as usize;
    bytes
        .get(start..start + width as usize)
        .and_then(|sequence| core::str::from_utf8(sequence).ok())
        .and_then(|text| text.chars().next())
        .map_or((u32::from(lead), 1), |c| (u32::from(c), width))
}

/// `Tcl_UniCharToLower`.
fn to_lower(c: u32) -> u32 {
    char::from_u32(c).map_or(c, |ch| {
        let mut lower = ch.to_lowercase();
        match (lower.next(), lower.next()) {
            (Some(one), None) => u32::from(one),
            _ => c,
        }
    })
}

/// `TclUtfFindEqualNC` (`lower_both`) or `TclUtfFindEqualNCInLwr`: how far
/// `a[cs..cse]` agrees with `b[cin..cine]`, ignoring case, as the position in
/// `a` after the last equal character and the matching position in `b`.
fn find_equal(
    a: &[u8],
    (mut cs, cse): (isize, isize),
    b: &[u8],
    (mut cin, cine): (isize, isize),
    lower_both: bool,
) -> (isize, isize) {
    let mut ret = cs;
    let mut found = cin;
    loop {
        let (c1, l1) = char_at(a, cs);
        cs += l1;
        let (c2, l2) = char_at(b, cin);
        cin += l2;
        if c1 != c2 {
            let c2 = if lower_both { to_lower(c2) } else { c2 };
            if to_lower(c1) != c2 {
                break;
            }
        }
        found = cin;
        ret = cs;
        if ret >= cse || cin >= cine {
            break;
        }
    }
    (ret, found)
}

/// `Clock_str2int`: the decimal digits `bytes[p..e]`, `None` on overflow.
fn str2int(bytes: &[u8], p: isize, e: isize, negative: bool) -> Option<i32> {
    let digit = |at: isize| i32::from(byte_at(bytes, at).wrapping_sub(b'0'));
    if e - p > 10 {
        return None;
    }
    if e - p <= 9 || byte_at(bytes, p) <= b'1' {
        let value = (p..e).fold(0_i32, |v, at| v.wrapping_mul(10).wrapping_add(digit(at)));
        return Some(if negative {
            value.wrapping_neg()
        } else {
            value
        });
    }
    let value = (p..e - 1).fold(0_i32, |v, at| v * 10 + digit(at));
    let last = digit(e - 1);
    if negative {
        value.checked_neg()?.checked_mul(10)?.checked_sub(last)
    } else {
        value.checked_mul(10)?.checked_add(last)
    }
}

/// `Clock_str2wideInt`.
fn str2wide(bytes: &[u8], p: isize, e: isize, negative: bool) -> Option<i64> {
    let digit = |at: isize| i64::from(byte_at(bytes, at).wrapping_sub(b'0'));
    if e - p > 19 {
        return None;
    }
    if e - p <= 18 || byte_at(bytes, p) <= b'8' {
        let value = (p..e).fold(0_i64, |v, at| v.wrapping_mul(10).wrapping_add(digit(at)));
        return Some(if negative {
            value.wrapping_neg()
        } else {
            value
        });
    }
    let value = (p..e - 1).fold(0_i64, |v, at| v * 10 + digit(at));
    let last = digit(e - 1);
    if negative {
        value.checked_neg()?.checked_mul(10)?.checked_sub(last)
    } else {
        value.checked_mul(10)?.checked_add(last)
    }
}

/// A `TclStrIdxTree`: a case-insensitive prefix tree whose search takes the
/// longest unambiguous match.
struct IndexTree {
    nodes: Vec<IndexNode>,
    root: Vec<usize>,
}

struct IndexNode {
    /// The lowercased word; a group node shares its first child's word.
    key: Vec<u8>,
    /// How much of `key` this node stands for.
    length: usize,
    /// One-based list index; `None` for an ambiguous group.
    value: Option<i32>,
    children: Vec<usize>,
}

impl IndexTree {
    /// `TclStrIdxTreeBuildFromList` over each list in turn.
    fn from_lists(lists: &[&[&str]]) -> Self {
        let mut tree = Self {
            nodes: Vec::new(),
            root: Vec::new(),
        };
        for list in lists {
            for (value, word) in (1..).zip(list.iter()) {
                tree.insert(word.to_lowercase().into_bytes(), value);
            }
        }
        tree
    }

    fn insert(&mut self, word: Vec<u8>, value: i32) {
        if word.is_empty() {
            return;
        }
        let end = word.len().cast_signed();
        let mut parent = None;
        if !self.root.is_empty() {
            let (found_end, found, found_parent) = self.search(&word, 0, end);
            parent = found_parent;
            if let (true, Some(found)) = (found_end > 0, found) {
                if found_end == end {
                    return;
                }
                let node = &self.nodes[found];
                let matched = found_end as usize;
                if node.value == Some(value)
                    && node.length <= word.len()
                    && node.length <= matched
                    && node.children.is_empty()
                {
                    let node = &mut self.nodes[found];
                    node.length = word.len();
                    node.key = word;
                    return;
                }
                if node.length == matched {
                    parent = Some(found);
                } else {
                    let group = IndexNode {
                        key: node.key.clone(),
                        length: matched,
                        value: (node.value == Some(value)).then_some(value),
                        children: vec![found],
                    };
                    let group_index = self.nodes.len();
                    self.nodes.push(group);
                    let siblings = self.children_mut(parent);
                    if let Some(slot) = siblings.iter_mut().find(|slot| **slot == found) {
                        *slot = group_index;
                    }
                    parent = Some(group_index);
                }
            }
        }
        let index = self.nodes.len();
        self.nodes.push(IndexNode {
            length: word.len(),
            key: word,
            value: Some(value),
            children: Vec::new(),
        });
        self.children_mut(parent).push(index);
    }

    fn children_mut(&mut self, parent: Option<usize>) -> &mut Vec<usize> {
        match parent {
            Some(parent) => &mut self.nodes[parent].children,
            None => &mut self.root,
        }
    }

    /// `TclStrIdxTreeSearch`: the end of the match in `text`, the matched
    /// node and its parent (`None` for the root).
    fn search(
        &self,
        text: &[u8],
        start: isize,
        end: isize,
    ) -> (isize, Option<usize>, Option<usize>) {
        let mut parent = None;
        let mut siblings = &self.root;
        let mut at = 0;
        let mut s = start;
        let mut offset = 0_usize;
        let mut fallback = None;
        if siblings.is_empty() {
            return (start, None, parent);
        }
        loop {
            let item = siblings[at];
            let node = &self.nodes[item];
            let (f, key_end) = find_equal(
                text,
                (s, end),
                &node.key,
                (offset.cast_signed(), node.length.cast_signed()),
                false,
            );
            if f > s {
                if f >= end {
                    return (f, Some(item), parent);
                }
                offset = key_end as usize;
                s = f;
                if offset >= node.length && !node.children.is_empty() {
                    if node.value.is_some() {
                        fallback = Some((f, item, parent));
                    }
                    parent = Some(item);
                    siblings = &node.children;
                    at = 0;
                    continue;
                }
                return (f, Some(item), parent);
            }
            at += 1;
            if at >= siblings.len() {
                break;
            }
        }
        match fallback {
            Some((f, item, fallback_parent)) => (f, Some(item), fallback_parent),
            None => (start, None, parent),
        }
    }
}

/// A token table, its letter index and its alias letters.
type Table = (
    &'static [Map],
    &'static [u8],
    (&'static [u8], &'static [u8]),
);

/// `ClockGetOrParseScanFormat`: the token chain and the count of spaces the
/// format itself requires.
fn tokenise(fmt: &[u8]) -> (Vec<Token>, isize) {
    let end = fmt.len();
    let at = |i: usize| fmt.get(i).copied().unwrap_or(0);
    let mut tokens: Vec<Token> = Vec::new();
    let mut spaces = 0;
    let mut p = 0;
    while p < end {
        if fmt[p] == b'%' && p + 1 < end {
            let mut letter_at = p + 1;
            let (maps, index, aliases): Table = match fmt[letter_at] {
                b'%' => {
                    tokens.push(Token::new(&WORD, b'%', (letter_at, letter_at + 1)));
                    p = letter_at + 1;
                    continue;
                }
                b'E' => {
                    letter_at += 1;
                    (&ERA, ERA_INDEX, (b"", b""))
                }
                b'O' => {
                    letter_at += 1;
                    (&ALTERNATIVE, ALTERNATIVE_INDEX, ALTERNATIVE_ALIASES)
                }
                _ => (&STANDARD, STANDARD_INDEX, STANDARD_ALIASES),
            };
            let letter = at(letter_at);
            if let Some(map) = lookup(index, aliases, letter).map(|i| &maps[i]) {
                for prev in tokens.iter_mut().rev() {
                    if prev.map.kind != map.kind {
                        break;
                    }
                    prev.look_min += map.min;
                    prev.look_max += map.max;
                    prev.look_tokens += 1;
                }
                if map.kind == Kind::Char && is_space(map.ch) {
                    spaces += 1;
                }
                tokens.push(Token::new(map, letter, (letter_at, letter_at + 1)));
                p = letter_at + 1;
                continue;
            }
        } else if is_space(fmt[p]) {
            let start = p;
            while p < end && is_space(fmt[p]) {
                p += 1;
            }
            tokens.push(Token::new(&SPACE, fmt[start], (start, p)));
            spaces += 1;
            continue;
        }
        let start = p;
        loop {
            if is_space(fmt[p]) {
                spaces += 1;
            }
            p += utf_len(fmt[p]) as usize;
            if p >= end || fmt[p] == b'%' {
                break;
            }
        }
        let p_end = p.min(end);
        p = p_end;
        match tokens.last_mut() {
            Some(word) if word.map.kind == Kind::Word => word.word.1 = p_end,
            _ => tokens.push(Token::new(&WORD, fmt[start], (start, p_end))),
        }
    }
    let mut distance = 0;
    for token in tokens.iter_mut().rev() {
        token.end_distance = distance;
        distance += if token.map.kind == Kind::Word {
            (token.word.1 - token.word.0).cast_signed()
        } else {
            token.map.min
        };
    }
    (tokens, spaces)
}

/// A specifier letter's slot in a token table, directly or through its
/// alias.
fn lookup(index: &[u8], aliases: (&[u8], &[u8]), letter: u8) -> Option<usize> {
    if letter == 0 {
        return None;
    }
    index.iter().position(|&c| c == letter).or_else(|| {
        let alias = aliases.0.iter().position(|&c| c == letter)?;
        index.iter().position(|&c| c == aliases.1[alias])
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Meridian {
    Am,
    Pm,
    Hours24,
}

/// The validation stages still to run (`CLF_VALIDATE_S1`, `CLF_VALIDATE_S2`).
#[derive(Clone, Copy, Default, Debug)]
struct Stages {
    first: bool,
    second: bool,
}

/// `TclToSeconds`.
fn to_seconds(hours: i32, minutes: i32, seconds: i32, meridian: Meridian) -> i32 {
    let hours = match meridian {
        Meridian::Hours24 => hours,
        Meridian::Am => (hours / 24) * 24 + hours % 12,
        Meridian::Pm => (hours / 24) * 24 + hours % 12 + 12,
    };
    hours
        .wrapping_mul(60)
        .wrapping_add(minutes)
        .wrapping_mul(60)
        .wrapping_add(seconds)
}

fn no_match() -> CmdError {
    CmdError::with_error_code(
        "input string does not match supplied format",
        "CLOCK badInputString",
    )
}

fn too_large() -> CmdError {
    CmdError::with_error_code("integer value too large to represent", "CLOCK dateTooLarge")
}

fn invalid(message: &str, code: &str) -> CmdError {
    CmdError::with_error_code(
        format!("unable to convert input string: {message}"),
        tcl_syntax::list::join_list(["CLOCK", "invInpStr", code]),
    )
}

/// C's `DateInfo` with the command's zone.
struct Scanner<'a> {
    input: &'a [u8],
    format: &'a [u8],
    tokens: &'a [Token],
    date: DateFields,
    flags: u32,
    meridian: Meridian,
    space_count: isize,
    date_end: isize,
    cursor: isize,
    century: i32,
    zone: Zone,
    clock: &'a dyn Clock,
}

impl Scanner<'_> {
    fn at(&self, p: isize) -> u8 {
        byte_at(self.input, p)
    }

    fn next(&self, p: isize) -> isize {
        p + utf_len(self.at(p))
    }

    fn set_int(&mut self, field: Field, value: i32) {
        let date = &mut self.date;
        match field {
            Field::DayOfMonth => date.day_of_month = value,
            Field::Month => date.month = value,
            Field::Year => date.year = value,
            Field::Hour => date.hour = value,
            Field::Minutes => date.minutes = value,
            Field::SecondOfMin => date.second_of_min = i64::from(value),
            Field::DayOfYear => date.day_of_year = value,
            Field::Century => self.century = value,
            Field::Iso8601Year => date.iso8601_year = value,
            Field::Iso8601Week => date.iso8601_week = value,
            Field::JulianDay | Field::Seconds | Field::LocalSeconds => {
                self.set_wide(field, i64::from(value));
            }
            Field::None => {}
        }
    }

    fn set_wide(&mut self, field: Field, value: i64) {
        match field {
            Field::JulianDay => self.date.julian_day = value,
            Field::Seconds => self.date.seconds = value,
            Field::LocalSeconds => self.date.local_seconds = value,
            _ => self.set_int(field, value as i32),
        }
    }

    /// `FindTokenBegin` (non-strict).
    fn find_token_begin(&self, mut p: isize, end: isize, token: &Token) -> isize {
        if p >= end {
            return p;
        }
        let stop = |byte: u8| match token.map.kind {
            Kind::Int | Kind::Wide => byte.is_ascii_digit() || is_space(byte),
            Kind::Space => is_space(byte),
            Kind::Word => byte == token.letter || is_space(byte),
            Kind::Char => byte == token.map.ch || is_space(byte),
            Kind::Parser => true,
        };
        while !stop(self.at(p)) {
            p = self.next(p);
            if p >= end {
                break;
            }
        }
        p
    }

    /// `DetermineGreedySearchLen`: the least and most input token `index`
    /// may take.
    fn greedy(&self, index: usize) -> (isize, isize) {
        let token = &self.tokens[index];
        let map = token.map;
        let mut min = map.min;
        let mut end = self.date_end;
        if let Some(next) = self.tokens.get(index + 1) {
            end -= token.end_distance + self.space_count;
            let p = self.find_token_begin(self.cursor + min, end, next);
            if p < end {
                min = p - self.cursor;
            }
        }
        let mut max = (end - self.cursor).min(map.max);
        min = min.max(map.min);
        max = max.max(min);
        max = max.min(self.date_end - self.cursor);
        if matches!(map.kind, Kind::Int | Kind::Wide) {
            let stop = (self.cursor + max).min(self.date_end);
            let mut p = self.cursor;
            while self.at(p).is_ascii_digit() && p < stop {
                p += 1;
            }
            max = p - self.cursor;
        }
        if min < max && token.look_tokens > 0 {
            let ahead = self.tokens.get(index + token.look_tokens + 1);
            let mut p = self.cursor + max;
            let mut end = (p + token.look_max + self.space_count + 1).min(self.date_end);
            p += token.look_min;
            match ahead {
                Some(ahead) if p < end => {
                    while min < max {
                        if self.find_token_begin(p, end, ahead) < end {
                            break;
                        }
                        max -= 1;
                        p -= 1;
                        end -= 1;
                    }
                }
                _ if p > end => max = (max - (p - end)).max(min),
                _ => {}
            }
        }
        (min, max)
    }

    /// `FindWordEnd`.
    fn find_word_end(&self, token: &Token, p: isize, end: isize) -> Option<isize> {
        let (start, stop) = (token.word.0.cast_signed(), token.word.1.cast_signed());
        if stop - start == 1 && byte_at(self.format, start) == self.at(p) {
            return Some(p + 1);
        }
        let (word_end, found) = find_equal(self.format, (start, stop), self.input, (p, end), true);
        (word_end >= stop).then_some(found)
    }

    /// `ClockStrIdxTreeSearch`.
    fn index_search(&mut self, tree: &IndexTree, min: isize, max: isize) -> Option<i32> {
        let (f, item, _) = tree.search(self.input, self.cursor, self.cursor + max);
        if f <= self.cursor || f - self.cursor < min {
            return None;
        }
        let value = tree.nodes[item?].value?;
        self.cursor = f;
        Some(value)
    }

    /// `ObjListSearch`.
    fn list_search(&mut self, list: &[&str], mut min: isize, max: isize) -> Option<usize> {
        let mut longest = None;
        for (index, word) in list.iter().enumerate() {
            let length = word.len().cast_signed();
            if length < min {
                continue;
            }
            let (f, _) = find_equal(
                self.input,
                (self.cursor, self.cursor + max),
                word.as_bytes(),
                (0, length),
                true,
            );
            if f <= self.cursor {
                continue;
            }
            let length = f - self.cursor;
            if length < min {
                continue;
            }
            if length < max && min != max {
                longest = Some(index);
                min = length + 1;
                continue;
            }
            self.cursor += length;
            return Some(index);
        }
        let index = longest?;
        self.cursor += min - 1;
        Some(index)
    }

    /// `TclClockScan`: match the input against the tokens, then resolve which
    /// fields the result is built from.
    fn scan(&mut self, format_spaces: isize) -> Result<(), CmdError> {
        let tokens = self.tokens;
        let mut flags = 0;
        let end = self.count_spaces(format_spaces);
        let mut p = 0;
        let mut index = 0;
        while let Some(token) = tokens.get(index) {
            let map = token.map;
            if !matches!(map.kind, Kind::Space | Kind::Word | Kind::Char) {
                while p < end && is_space(self.at(p)) {
                    self.space_count -= 1;
                    p += 1;
                }
            }
            self.cursor = p;
            if p >= end {
                break;
            }
            match map.kind {
                Kind::Int | Kind::Wide => {
                    let mut negative = false;
                    if map.flags & SIGNED != 0 {
                        if self.at(p) == b'+' {
                            p += 1;
                            self.cursor = p;
                        } else if self.at(p) == b'-' {
                            p += 1;
                            self.cursor = p;
                            negative = true;
                        }
                    }
                    let (_, size) = self.greedy(index);
                    if size < map.min {
                        if map.flags & OPTIONAL != 0 {
                            index += 1;
                            continue;
                        }
                        return Err(no_match());
                    }
                    if map.field != Field::None {
                        let stop = self.cursor + size;
                        if map.kind == Kind::Int {
                            let value = str2int(self.input, self.cursor, stop, negative)
                                .ok_or_else(too_large)?;
                            self.set_int(map.field, value);
                        } else {
                            let value = str2wide(self.input, self.cursor, stop, negative)
                                .ok_or_else(too_large)?;
                            self.set_wide(map.field, value);
                        }
                        p = stop;
                        flags |= map.flags;
                    }
                }
                Kind::Parser => {
                    if self.parse(index)? {
                        while p < self.cursor {
                            if is_space(self.at(p)) {
                                self.space_count -= 1;
                            }
                            p += 1;
                        }
                        p = self.cursor;
                        flags |= map.flags;
                    } else if map.flags & OPTIONAL != 0 {
                        self.cursor = p;
                        index += 1;
                        continue;
                    } else {
                        return Err(no_match());
                    }
                }
                Kind::Space => {
                    if !is_space(self.at(p)) {
                        return Err(no_match());
                    }
                    p += 1;
                    while p < end && is_space(self.at(p)) {
                        self.space_count -= 1;
                        p += 1;
                    }
                }
                Kind::Word => p = self.find_word_end(token, p, end).ok_or_else(no_match)?,
                Kind::Char => {
                    if map.ch != self.at(p) {
                        return Err(no_match());
                    }
                    if is_space(map.ch) {
                        self.space_count -= 1;
                    }
                    p += 1;
                }
            }
            index += 1;
        }
        self.check_end(p, index)?;
        self.resolve(flags | self.flags);
        Ok(())
    }

    /// The space look-ahead before matching: count the input's spaces,
    /// less those the format requires, and drop all but one trailing space.
    /// Returns the end of the input to match.
    fn count_spaces(&mut self, format_spaces: isize) -> isize {
        let end = self.input.len().cast_signed();
        let mut p = 0;
        let mut last_space_end = end;
        while p < end {
            if is_space(self.at(p)) {
                p += 1;
                last_space_end = p;
                self.space_count += 1;
                while p < end && is_space(self.at(p)) {
                    p += 1;
                    self.space_count += 1;
                }
                continue;
            }
            last_space_end = end;
            p += 1;
        }
        self.space_count -= end - last_space_end;
        self.space_count = (self.space_count - format_spaces).max(0);
        self.date_end = last_space_end;
        last_space_end
    }

    /// After matching: only spaces may remain of the input, and only
    /// optional tokens (past a space, which must not end the format) of the
    /// format.
    fn check_end(&self, mut p: isize, mut index: usize) -> Result<(), CmdError> {
        let (end, tokens) = (self.date_end, self.tokens);
        if p < end && is_space(self.at(p)) {
            p += 1;
            while p < end && is_space(self.at(p)) {
                p += 1;
            }
        }
        if p < end {
            return Err(no_match());
        }
        while index < tokens.len() {
            if tokens[index].map.kind == Kind::Space {
                index += 1;
                if index == tokens.len() {
                    return Err(no_match());
                }
            }
            if tokens[index].map.flags & OPTIONAL == 0 {
                return Err(no_match());
            }
            index += 1;
        }
        Ok(())
    }

    /// The field precedence at the end of `TclClockScan`.
    fn resolve(&mut self, mut flags: u32) {
        if flags & POSIXSEC == 0 {
            if flags & DATE != 0 && flags & JULIANDAY == 0 {
                self.flags |= ASSEMBLE_SECONDS | ASSEMBLE_JULIANDAY;
                let drop_naked_week = |flags: &mut u32| {
                    if *flags & ISO8601YEAR == 0 {
                        *flags &= !ISO8601WEEK;
                    }
                };
                match flags & (MONTH | DAYOFYEAR | DAYOFMONTH) {
                    m if m == DAYOFYEAR | DAYOFMONTH => {
                        flags &= !DAYOFMONTH;
                        drop_naked_week(&mut flags);
                    }
                    m if m == DAYOFYEAR
                        || m == MONTH | DAYOFYEAR | DAYOFMONTH
                        || m == MONTH | DAYOFMONTH
                        || m == DAYOFMONTH =>
                    {
                        drop_naked_week(&mut flags);
                    }
                    0 if flags & DAYOFWEEK != 0 => flags |= ISO8601WEEK,
                    _ => {}
                }
                if flags & ISO8601WEEK != 0
                    && (flags & (YEAR | DAYOFYEAR) == YEAR | DAYOFYEAR
                        || flags & (YEAR | DAYOFMONTH | MONTH) == YEAR | DAYOFMONTH | MONTH)
                    && ((flags & ISO8601CENTURY == 0 && flags & CENTURY != 0)
                        || flags & ISO8601YEAR == 0)
                {
                    flags &= !ISO8601WEEK;
                }
                let widen = |year: i32, century_given: bool, century: i32| {
                    if century_given {
                        year.wrapping_add(century.wrapping_mul(100))
                    } else if year >= YEAR_OF_CENTURY_SWITCH {
                        year - 100 + CURRENT_YEAR_CENTURY
                    } else {
                        year + CURRENT_YEAR_CENTURY
                    }
                };
                if flags & YEAR != 0 && self.date.year < 100 {
                    self.date.year = widen(self.date.year, flags & CENTURY != 0, self.century);
                }
                if flags & (ISO8601WEEK | ISO8601YEAR) != 0 {
                    if flags & (ISO8601YEAR | YEAR) == YEAR {
                        self.date.iso8601_year = self.date.year;
                    } else if self.date.iso8601_year < 100 {
                        self.date.iso8601_year = widen(
                            self.date.iso8601_year,
                            flags & ISO8601CENTURY != 0,
                            self.century,
                        );
                    }
                    if flags & (ISO8601YEAR | YEAR) == ISO8601YEAR {
                        self.date.year = self.date.iso8601_year;
                    }
                }
            }
            if flags & (TIME | LOCALSEC | POSIXSEC) == 0 {
                self.flags |= ASSEMBLE_SECONDS;
                self.date.local_seconds = 0;
            }
            if flags & TIME != 0 {
                self.flags |= ASSEMBLE_SECONDS;
                self.date.second_of_day = i64::from(to_seconds(
                    self.date.hour,
                    self.date.minutes,
                    self.date.second_of_min as i32,
                    self.meridian,
                ));
            } else if flags & (LOCALSEC | POSIXSEC) == 0 {
                self.flags |= ASSEMBLE_SECONDS;
                self.date.second_of_day = self.date.local_seconds % SECONDS_PER_DAY;
            }
        }
        self.flags |= flags;
    }

    fn parse(&mut self, index: usize) -> Result<bool, CmdError> {
        let tokens = self.tokens;
        let token = &tokens[index];
        let map = token.map;
        let (min, max) = self.greedy(index);
        Ok(match map.parser {
            Parser::Month => self
                .index_search(&MONTH_NAMES, min, max)
                .map(|month| self.date.month = month)
                .is_some(),
            Parser::DayOfWeek | Parser::LocaleDayOfWeek => {
                return self.day_of_week(token.letter, map.parser, min, max);
            }
            Parser::AmPm => self
                .list_search(&MERIDIANS, min, max)
                .map(|at| {
                    self.meridian = if at == 0 { Meridian::Am } else { Meridian::Pm };
                })
                .is_some(),
            Parser::Era => self
                .list_search(&ERAS, min, max)
                .map(|at| self.date.bce = at & 1 == 0)
                .is_some(),
            Parser::Numerals => self
                .index_search(&NUMERALS, min, max)
                .map(|value| self.set_int(map.field, value - 1))
                .is_some(),
            Parser::CalendarJdn | Parser::AstronomicalJdn => {
                self.julian_day(max, map.parser == Parser::AstronomicalJdn)
            }
            Parser::TimeZone => return self.time_zone(min, max),
            Parser::StarDate => self.star_date(max),
            Parser::None => false,
        })
    }

    /// `ClockScnToken_DayOfWeek_Proc`.
    fn day_of_week(
        &mut self,
        letter: u8,
        parser: Parser,
        min: isize,
        max: isize,
    ) -> Result<bool, CmdError> {
        let numerals = parser == Parser::LocaleDayOfWeek;
        if letter != b'a' && letter != b'A' && ((min <= 1 && max >= 1) || numerals) {
            let value = if numerals {
                match self.index_search(&NUMERALS, min, max) {
                    Some(value) => value - 1,
                    None => return Ok(false),
                }
            } else {
                match self.at(self.cursor) {
                    digit @ b'0'..=b'9' => i32::from(digit - b'0'),
                    _ => return Ok(false),
                }
            };
            if value == -1 {
                return Ok(false);
            }
            let value = if value == 0 { 7 } else { value };
            if value > 7 {
                return Err(CmdError::with_error_code(
                    "day of week is greater than 7",
                    "CLOCK badDayOfWeek",
                ));
            }
            self.date.day_of_week = value;
            self.cursor += 1;
            return Ok(true);
        }
        Ok(match self.index_search(&DAY_NAMES, min, max) {
            Some(value) => {
                self.date.day_of_week = if value == 1 { 7 } else { value - 1 };
                true
            }
            None => false,
        })
    }

    /// `ClockScnToken_JDN_Proc`: `%EJ` (calendar, from midnight) and `%Ej`
    /// (astronomical, from noon), each with an optional fraction.
    fn julian_day(&mut self, max: isize, astronomical: bool) -> bool {
        let end = self.cursor + max;
        let mut p = self.cursor;
        if matches!(self.at(p), b'+' | b'-') {
            p += 1;
        }
        let digits = p;
        while p < end && self.at(p).is_ascii_digit() {
            p += 1;
        }
        let negative = self.at(self.cursor) == b'-';
        let Some(mut day) = str2wide(self.input, digits, p, negative) else {
            return false;
        };
        self.cursor = p;
        let fraction = p < end && self.at(p) == b'.';
        p += 1;
        let (mut fract, mut divisor) = (0_i32, 1_i32);
        if fraction {
            let digits = p;
            while p < end && self.at(p).is_ascii_digit() {
                divisor = divisor.wrapping_mul(10);
                p += 1;
            }
            let Some(value) = str2int(self.input, digits, p, false) else {
                return false;
            };
            fract = value;
            self.cursor = p;
        } else if !astronomical {
            self.date.julian_day = day;
            return true;
        }
        let noon = if astronomical { SECONDS_PER_DAY / 2 } else { 0 };
        let mut second = noon + SECONDS_PER_DAY * i64::from(fract) / i64::from(divisor);
        if second >= SECONDS_PER_DAY {
            second %= SECONDS_PER_DAY;
            day = day.wrapping_add(1);
        }
        self.date.second_of_day = second;
        self.date.julian_day = day;
        self.date.seconds = JULIAN_DAY_ZERO_SECONDS
            .wrapping_add(SECONDS_PER_DAY.wrapping_mul(day))
            .wrapping_add(second);
        self.flags |= POSIXSEC;
        true
    }

    /// `ClockScnToken_TimeZone_Proc`: a numeric offset or up to four
    /// letters and digits, which replace the zone the result is read in.
    fn time_zone(&mut self, min: isize, mut max: isize) -> Result<bool, CmdError> {
        let start = self.cursor;
        let mut p = start;
        let mut length = 0;
        let spec = if matches!(self.at(p), b'+' | b'-') {
            let mut spec = String::from(char::from(self.at(p)));
            p += 1;
            length += 1;
            max = max.min(9);
            while length + 1 < max {
                if !self.at(p).is_ascii_digit() {
                    break;
                }
                spec.push(char::from(self.at(p)));
                p += 1;
                length += 1;
                if !self.at(p).is_ascii_digit() {
                    break;
                }
                spec.push(char::from(self.at(p)));
                p += 1;
                length += 1;
                if length + 2 < max && self.at(p) == b':' {
                    p += 1;
                    length += 1;
                }
            }
            spec
        } else {
            max = max.min(4);
            while length < max && self.at(p).is_ascii_alphanumeric() {
                p += 1;
                length += 1;
            }
            String::from_utf8_lossy(&self.input[start as usize..p as usize]).into_owned()
        };
        if length < min {
            return Ok(false);
        }
        self.zone = Zone::parse(&spec, self.clock)?;
        self.cursor += length;
        Ok(true)
    }

    /// `ClockScnToken_StarDate_Proc`: `stardate YYYYF.D`, years since 1946
    /// with the fraction of the year in thousandths.
    fn star_date(&mut self, max: isize) -> bool {
        const PREFIX: &[u8] = b"stardate ";
        let start = self.cursor;
        let end = start + max;
        let (mut p, _) = find_equal(
            self.input,
            (start, end),
            PREFIX,
            (0, PREFIX.len().cast_signed()),
            false,
        );
        if p >= end || p - start < PREFIX.len().cast_signed() {
            return false;
        }
        while p < end && is_space(self.at(p)) {
            p += 1;
        }
        if p >= end {
            return false;
        }
        if self.at(p) == b'+' {
            p += 1;
        }
        let digits = p;
        while p < end && self.at(p).is_ascii_digit() {
            p += 1;
        }
        if p >= end || p - digits < 4 {
            return false;
        }
        let (Some(year), Some(fract_year)) = (
            str2int(self.input, digits, p - 3, false),
            str2int(self.input, p - 3, p, false),
        ) else {
            return false;
        };
        let dot = self.at(p);
        p += 1;
        if dot != b'.' {
            return false;
        }
        let digits = p;
        let mut divisor = 1_i32;
        while p < end && self.at(p).is_ascii_digit() {
            divisor = divisor.wrapping_mul(10);
            p += 1;
        }
        let Some(fract_day) = str2int(self.input, digits, p, false) else {
            return false;
        };
        self.cursor = p;
        let date = &mut self.date;
        date.year = year.wrapping_add(RODDENBERRY);
        date.bce = false;
        date.before_gregorian = false;
        let fract_year = fract_year * if date.is_leap() { 366 } else { 365 };
        date.day_of_year = fract_year / 1000 + 1 + i32::from(fract_year % 1000 >= 500);
        date.julian_day_from_year_day(GREGORIAN_CHANGE_DATE);
        date.local_seconds = JULIAN_DAY_ZERO_SECONDS
            .wrapping_add(SECONDS_PER_DAY.wrapping_mul(date.julian_day))
            .wrapping_add(SECONDS_PER_DAY * i64::from(fract_day) / i64::from(divisor));
        true
    }

    /// `ClockAssembleJulianDay`.
    fn assemble_julian_day(&mut self) {
        if self.flags & ISO8601WEEK != 0 {
            self.date
                .julian_day_from_year_week_day(GREGORIAN_CHANGE_DATE);
        } else if self.flags & DAYOFYEAR == 0
            || self.flags & (DAYOFMONTH | MONTH) == DAYOFMONTH | MONTH
        {
            self.date
                .julian_day_from_year_month_day(GREGORIAN_CHANGE_DATE);
        } else {
            self.date.julian_day_from_year_day(GREGORIAN_CHANGE_DATE);
        }
        self.flags |= ASSEMBLE_SECONDS;
    }

    /// `ClockScanCommit`: local fields to UTC seconds.
    fn commit(&mut self, stages: &mut Stages, refuse_gap: bool) -> Result<(), CmdError> {
        if stages.first && self.flags & (ASSEMBLE_SECONDS | LOCALSEC) != 0 {
            self.validate(
                stages,
                Stages {
                    first: true,
                    second: false,
                },
            )?;
        }
        if self.flags & ASSEMBLE_JULIANDAY != 0 {
            self.assemble_julian_day();
            self.flags &= !ASSEMBLE_JULIANDAY;
        }
        let date = &mut self.date;
        if self.flags & JULIANDAY != 0 {
            let seconds = i128::from(date.julian_day) * i128::from(SECONDS_PER_DAY)
                + i128::from(date.second_of_day);
            if seconds >= MAX_JDN_SECONDS {
                return Err(CmdError::with_error_code(
                    "requested date too large to represent",
                    "CLOCK dateTooLarge",
                ));
            }
        }
        if date.second_of_day >= SECONDS_PER_DAY {
            date.julian_day = date
                .julian_day
                .wrapping_add(date.second_of_day / SECONDS_PER_DAY);
            date.second_of_day %= SECONDS_PER_DAY;
        }
        if self.flags & ASSEMBLE_SECONDS != 0 {
            date.local_seconds = JULIAN_DAY_ZERO_SECONDS
                .wrapping_add(SECONDS_PER_DAY.wrapping_mul(date.julian_day))
                .wrapping_add(date.second_of_day);
        }
        if self.flags & (ASSEMBLE_SECONDS | LOCALSEC) != 0 {
            let resolved = self.zone.to_utc(date.local_seconds)?;
            date.seconds = resolved.utc;
            if resolved.in_gap && refuse_gap {
                date.local_seconds = INV_SECONDS;
            }
        }
        Ok(())
    }

    /// `ClockValidDate`: stage one checks the fields' ranges, stage two the
    /// converted result.
    fn validate(&mut self, pending: &mut Stages, stage: Stages) -> Result<(), CmdError> {
        if stage.first && pending.first {
            pending.first = false;
            self.validate_fields()?;
            if !(stage.second && pending.second) {
                return Ok(());
            }
        }
        pending.second = false;
        let flags = self.flags;
        if flags & TIME != 0 && self.date.local_seconds == INV_SECONDS {
            return Err(invalid(
                "invalid time (does not exist in this time-zone)",
                "out-of-time",
            ));
        }
        if flags & DAYOFWEEK != 0 {
            let mut temp = self.date;
            temp.year_week_day(GREGORIAN_CHANGE_DATE);
            if temp.day_of_week != self.date.day_of_week {
                return Err(invalid("invalid day of week", "day of week"));
            }
        }
        Ok(())
    }

    fn validate_fields(&mut self) -> Result<(), CmdError> {
        let flags = self.flags;
        let date = &mut self.date;
        if flags & YEAR == 0 && flags & ISO8601YEAR != 0 {
            date.year = date.iso8601_year;
        }
        if flags & (ISO8601YEAR | YEAR) == ISO8601YEAR | YEAR && date.year != date.iso8601_year {
            return Err(invalid("ambiguous year", "year"));
        }
        if flags & MONTH != 0 && !(1..=12).contains(&date.month) {
            return Err(invalid("invalid month", "month"));
        }
        if self.flags & ASSEMBLE_JULIANDAY != 0 {
            self.assemble_julian_day();
            self.flags &= !ASSEMBLE_JULIANDAY;
        }
        let date = &mut self.date;
        let leap = usize::from(date.is_leap());
        if flags & (DAYOFMONTH | DAYOFWEEK) != 0
            && (!(1..=31).contains(&date.day_of_month)
                || (flags & MONTH != 0
                    && date.day_of_month > DAYS_IN_MONTH[leap][date.month as usize - 1]))
        {
            return Err(invalid("invalid day", "day"));
        }
        if flags & DAYOFYEAR != 0
            && (date.day_of_year < 1 || date.day_of_year > DAYS_IN_PRIOR_MONTHS[leap][12])
        {
            return Err(invalid("invalid day of year", "day of year"));
        }
        if flags & (DAYOFYEAR | DAYOFMONTH | MONTH) == DAYOFYEAR | DAYOFMONTH | MONTH {
            let mut temp = *date;
            temp.julian_day_from_year_day(GREGORIAN_CHANGE_DATE);
            if temp.julian_day != date.julian_day {
                return Err(invalid("ambiguous day", "day"));
            }
        }
        if flags & TIME != 0 {
            let hours24 = self.meridian == Meridian::Hours24;
            let last_hour = if hours24 { 23 } else { 12 };
            if date.hour < 0 || date.hour > last_hour {
                if !(hours24 && date.hour == 24) {
                    return Err(invalid("invalid time (hour)", "hour"));
                }
                if date.minutes != 0 || date.second_of_min != 0 {
                    return Err(invalid("invalid time", "time"));
                }
                if flags & DAYOFWEEK != 0 {
                    date.day_of_week += 1;
                    if date.day_of_week > 7 {
                        date.day_of_week = 1;
                    }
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
}

#[cfg(test)]
#[path = "scan9/tests.rs"]
mod tests;

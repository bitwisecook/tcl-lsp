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

//! `scan` — parse a string under a format (the `sscanf` analogue), per
//! `tmp/tcl9.0.4/generic/tclScan.c` (`Tcl_ScanObjCmd`).
//!
//! This is the **pure matching engine**: [`scan_match`] takes the input and
//! format as code-point slices and returns the scanned values *typed*
//! (int/double/string), one place for each the format asks for, the conversion
//! count, and whether the input ended before a conversion. It names no value model and no interp, so each runtime keeps a
//! thin `scan` adapter that reads argv, calls [`scan_match`], then either
//! assigns the values to `varName`s (returning the count, `-1` on EOF before
//! any conversion) or, with no vars, collects them into a list (*inline* mode).
//!
//! An integer field is read and bounded as the release does it: 8.4 collects
//! the text and calls `strtol`, 8.5 and later parse it with `TclParseNumber`
//! and bound it to a `long` (8.5, 8.6) or an `int` (9.0) without a size
//! modifier, to a wide with one, and not at all with `ll`.
//!
//! Conversions: `%d`/`%i`/`%u`/`%o`/`%x`/`%X`/`%b`/`%c`/`%s`/`%e`/`%E`/`%f`/
//! `%g`/`%G`/`%[...]`/`%n`/`%%`, with `*` (suppress), a field width, and
//! a size modifier. The uppercase spellings are real
//! and case-equivalent to their lowercase twins, not dead arms — tclsh8.6.18
//! and tclsh9.0.4 both answer `scan 42 %X v` with `1` and `v` `66`, and
//! `scan 42 %E v` / `scan 42 %G v` with `42.0` (#2077). Uppercase is not a
//! blanket rule in either command, though: neither `scan` nor `format`
//! accepts `%F` (`format %F 1.5` → `bad field specifier "F"`). Operates on Unicode code points (so `%c` and widths count
//! characters). The specifier *grammar* is shared
//! ([`tcl_syntax::scan::parse_conversion`]); this module is the matcher and the
//! cross-specifier validator that build on it.

use tcl_dialect::{CharacterClass, StringCharacterModel, TclVersion};
use tcl_syntax::backslash::runtime_characters;
use tcl_syntax::number::Radix;
use tcl_syntax::number::reads::integer_magnitude;
use tcl_syntax::scan::{
    CharSet, ScanConversion, ScanSpecError, ScanTarget, SizeModifier, parse_conversion_for,
    parse_target,
};
use tcl_syntax::text::TclText;

use crate::error::CmdError;

/// One scanned value, typed so each runtime builds its natural object
/// (`%d`/`%x`/…→int, `%e`/`%f`/`%g`→double, `%s`/`%[`→string, `%c`→the code
/// point as an int, `%n`→the count consumed).
#[derive(Debug, Clone, PartialEq)]
pub enum Scanned {
    /// An integer conversion (`%d`/`%i`/`%u`/`%o`/`%x`/`%b`/`%c`/`%n`).
    Int(i64),
    /// An integer past `i64`: the `digits` of its magnitude in `radix`.
    Big {
        /// Whether the value is below zero.
        negative: bool,
        /// The base of `digits`.
        radix: Radix,
        /// The magnitude, without a prefix.
        digits: String,
    },
    /// A floating-point conversion (`%e`/`%f`/`%g`).
    Double(f64),
    /// A string conversion (`%s`/`%[...]`).
    Str(TclText),
}

/// The result of matching a format against an input.
pub struct ScanOutcome {
    /// One place for each value the format asks for, in the order of the
    /// variables: `None` where no conversion stored one.
    pub values: Vec<Option<Scanned>>,
    /// Whether the input ended before any conversion succeeded, a suppressed
    /// one and `%n` included. `scan` then answers `-1`, or an empty list.
    pub underflow: bool,
}

/// Validate a scan `fmt` the way C's `ValidateFormat` (`tclScan.c`) does, before
/// any matching: `num_vars` is the count of `varName` arguments (`0` for the
/// inline form). On success returns the number of variables the format requires;
/// on failure the command's error.
///
/// # Errors
/// The malformed-format cases (scan-3.x / scan-8.x): mixing `%` and
/// `%n$`, an out-of-range / duplicated `%n$` index, a width on `%c`, an
/// unterminated `%[`, a bad conversion character, and a variable/specifier count
/// mismatch.
pub fn validate_format(
    fmt: &[char],
    num_vars: usize,
    release: TclVersion,
) -> Result<usize, CmdError> {
    let error = |message: &str, code: &str| {
        CmdError::with_error_code(message, format!("TCL FORMAT {code}"))
    };
    let mut nassign: Vec<u32> = vec![0; num_vars];
    let mut got_xpg = false;
    let mut got_sequential = false;
    let mut obj_index: usize = 0;
    let mut xpg_size: usize = 0;

    let mixed = || {
        error(
            "cannot mix \"%\" and \"%n$\" conversion specifiers",
            "MIXEDSPECTYPES",
        )
    };
    // `got_xpg` distinguishes the XPG index error from the plain count mismatch.
    let bad_index = |xpg: bool| {
        if xpg {
            error("\"%n$\" argument index out of range", "INDEXRANGE")
        } else {
            error(
                "different numbers of variable names and field specifiers",
                "FIELDVARMISMATCH",
            )
        }
    };

    let mut fi = 0;
    while fi < fmt.len() {
        if fmt[fi] != '%' {
            fi += 1;
            continue;
        }
        fi += 1;
        if fmt.get(fi) == Some(&'%') {
            fi += 1;
            continue;
        }

        // Cross-specifier rules: `%` and `%n$` cannot be mixed, and an XPG index
        // is bounded by the variable count (or grows the inline total). C
        // applies them before it reads the rest of the specifier.
        let target = parse_target(fmt, &mut fi.clone());
        if let ScanTarget::Position(idx) = target {
            got_xpg = true;
            if got_sequential {
                return Err(mixed());
            }
            // 0 and >= INT_MAX (9.0 supports < INT_MAX args) are out of range.
            if idx == 0 || idx >= 2_147_483_647 {
                return Err(bad_index(true));
            }
            obj_index = idx as usize - 1;
            if num_vars != 0 && obj_index >= num_vars {
                return Err(bad_index(true));
            }
            if num_vars == 0 {
                xpg_size = xpg_size.max(idx as usize);
            }
        } else if target == ScanTarget::Next {
            got_sequential = true;
            if got_xpg {
                return Err(mixed());
            }
        }

        let conversion = parse_conversion_for(fmt, &mut fi, release);
        if !matches!(conversion, Err(ScanSpecError::WidthLimit(_)))
            && target != ScanTarget::Suppressed
            && num_vars != 0
            && obj_index >= num_vars
        {
            return Err(bad_index(got_xpg));
        }
        conversion.map_err(|e| error(&e.message(), e.error_code()))?;

        if target != ScanTarget::Suppressed {
            if obj_index >= nassign.len() {
                nassign.resize(obj_index + 1, 0);
            }
            nassign[obj_index] += 1;
            obj_index += 1;
        }
    }

    let total = if num_vars != 0 {
        num_vars
    } else if xpg_size != 0 {
        xpg_size
    } else {
        obj_index
    };
    for k in 0..total {
        let cnt = nassign.get(k).copied().unwrap_or(0);
        if cnt > 1 {
            return Err(error(
                "variable is assigned by multiple \"%n$\" conversion specifiers",
                "POLYASSIGNED",
            ));
        } else if xpg_size == 0 && cnt == 0 {
            return Err(error(
                "variable is not assigned by any conversion specifiers",
                "UNASSIGNED",
            ));
        }
    }
    Ok(total)
}

/// Match a [validated](validate_format) `fmt` against `input` (both code-point
/// slices), producing the `fields` values it asks for. Pure: no value model, no
/// interp.
///
/// # Errors
/// A negative `%llu` field.
pub fn scan_match(
    input: &[char],
    fmt: &[char],
    fields: usize,
    release: TclVersion,
) -> Result<ScanOutcome, CmdError> {
    Matcher {
        input,
        exact: None,
        release,
        at: 0,
    }
    .run(fmt, fields)
}

/// `scan string format ?varName ...?` up to its assignments: validate `fmt` for
/// `num_vars` variables, and match it without losing isolated surrogate code
/// points.
///
/// # Errors
/// As [`validate_format`] and [`scan_match`].
pub fn scan_text(
    text: &TclText,
    fmt: &[char],
    num_vars: usize,
    release: TclVersion,
) -> Result<ScanOutcome, CmdError> {
    let fields = validate_format(fmt, num_vars, release)?;
    let model = release.string_character_model();
    let points: Vec<u32> = if model == StringCharacterModel::BmpCharsElseUtf8Bytes {
        text.index_units(model)
    } else {
        text.codepoints().collect()
    };
    let chars: Vec<char> = points
        .iter()
        .map(|&point| char::from_u32(point).unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect();
    let mut offsets = Vec::with_capacity(points.len() + 1);
    offsets.push(0);
    let mut offset = 0;
    for &point in &points {
        offset += TclText::tcl_byte_width(point, model);
        offsets.push(offset);
    }
    Matcher {
        input: &chars,
        exact: Some((&points, &offsets)),
        release,
        at: 0,
    }
    .run(fmt, fields)
}

/// Why a field stopped the scan.
enum Stop {
    /// The input did not match; `true` when it ended inside the field.
    Unmatched(bool),
    /// The command fails.
    Error(CmdError),
}

struct Matcher<'a> {
    input: &'a [char],
    /// The code points behind `input`, and each one's string offset.
    exact: Option<(&'a [u32], &'a [usize])>,
    release: TclVersion,
    at: usize,
}

impl Matcher<'_> {
    fn run(mut self, fmt: &[char], fields: usize) -> Result<ScanOutcome, CmdError> {
        let mut values: Vec<Option<Scanned>> = vec![None; fields];
        let mut index = 0;
        let mut converted = false;
        let mut underflow = false;
        let mut fi = 0;

        while let Some(&fc) = fmt.get(fi) {
            fi += 1;
            if is_space(fc) {
                self.skip_space();
                continue;
            }
            if fc != '%' || fmt.get(fi) == Some(&'%') {
                fi += usize::from(fc == '%');
                if self.at >= self.input.len() {
                    underflow = true;
                    break;
                }
                if self.point(self.at) != u32::from(fc) {
                    break;
                }
                self.at += 1;
                continue;
            }
            let Ok(conv) = parse_conversion_for(fmt, &mut fi, self.release) else {
                break;
            };
            if let Some(position) = conv.xpg_index {
                index = (position as usize).saturating_sub(1);
            }
            let value = match self.field(&conv) {
                Ok(value) => value,
                Err(Stop::Unmatched(ended)) => {
                    underflow = ended;
                    break;
                }
                Err(Stop::Error(error)) => return Err(error),
            };
            converted = true;
            if !conv.suppress {
                if let Some(place) = values.get_mut(index) {
                    *place = Some(value);
                }
                index += 1;
            }
        }

        Ok(ScanOutcome {
            values,
            underflow: underflow && !converted,
        })
    }

    fn point(&self, at: usize) -> u32 {
        self.exact
            .map_or_else(|| u32::from(self.input[at]), |(points, _)| points[at])
    }

    fn skip_space(&mut self) {
        while self.input.get(self.at).is_some_and(|&c| is_space(c)) {
            self.at += 1;
        }
    }

    /// Scan one field, advancing past it.
    fn field(&mut self, conv: &ScanConversion) -> Result<Scanned, Stop> {
        // `%n` reports the string bytes consumed so far, even at the end.
        if conv.verb == 'n' {
            let offset = self.exact.map_or(self.at, |(_, offsets)| offsets[self.at]);
            return Ok(Scanned::Int(i64::try_from(offset).unwrap_or(i64::MAX)));
        }
        // Most conversions skip leading whitespace; `%c` and `%[` do not.
        if !matches!(conv.verb, 'c' | '[') {
            self.skip_space();
        }
        if self.at >= self.input.len() {
            return Err(Stop::Unmatched(true));
        }
        // A width of 0 means "no limit" (`%0s` reads the whole word).
        let width = conv.width.filter(|&w| w != 0);
        let limit = width.unwrap_or(usize::MAX);
        let release = self.release;
        match conv.verb {
            'c' => {
                self.at += 1;
                Ok(Scanned::Int(i64::from(self.point(self.at - 1))))
            }
            's' => Ok(self.run_of(limit, |matcher, at| !is_space(matcher.input[at]))),
            '[' => {
                let set = conv.charset.as_ref();
                let start = self.at;
                let run = self.run_of(limit, |matcher, at| {
                    set.is_some_and(|set: &CharSet| set.matches_codepoint(matcher.point(at)))
                });
                if self.at == start {
                    return Err(Stop::Unmatched(false));
                }
                Ok(run)
            }
            'e' | 'E' | 'f' | 'g' | 'G' => self
                .number(width, |text| read_double(text, release))
                .map(Scanned::Double),
            _ => {
                let integer = self.number(width, |text| {
                    if release >= TclVersion::V8_5 {
                        read_integer(text, conv.verb, release)
                    } else {
                        read_integer_8_4(text, conv.verb)
                    }
                })?;
                if release >= TclVersion::V8_5 {
                    integer.bounded(conv, release).map_err(Stop::Error)
                } else {
                    Ok(integer.bounded_8_4(conv))
                }
            }
        }
    }

    /// The characters from here that `keep` accepts, at most `limit`.
    fn run_of(&mut self, limit: usize, keep: impl Fn(&Self, usize) -> bool) -> Scanned {
        let start = self.at;
        while self.at < self.input.len() && self.at - start < limit && keep(self, self.at) {
            self.at += 1;
        }
        let range = start..self.at;
        Scanned::Str(match self.exact {
            Some((points, _)) => TclText::from_codepoints(points[range].iter().copied()),
            None => TclText::utf8(self.input[range].iter().collect::<String>()),
        })
    }

    /// A numeric field of at most `width` characters. `read` answers the value
    /// and its length, or where it gave up.
    fn number<T>(
        &mut self,
        width: Option<usize>,
        read: impl Fn(&[char]) -> Result<(T, usize), usize>,
    ) -> Result<T, Stop> {
        let rest = &self.input[self.at..];
        let old = self.release < TclVersion::V8_5;
        let limit = match width {
            // 8.4 collects a number in a buffer of 513 bytes.
            _ if old => width.unwrap_or(usize::MAX).min(512),
            Some(width) => width,
            None => usize::MAX,
        };
        match read(&rest[..rest.len().min(limit)]) {
            Ok((value, used)) => {
                self.at += used;
                Ok(value)
            }
            Err(stopped) => Err(Stop::Unmatched(match width {
                Some(width) if !old => stopped == width,
                _ => stopped == rest.len(),
            })),
        }
    }
}

/// An integer field as read: its sign and the digits of its magnitude.
struct Integer {
    negative: bool,
    radix: Radix,
    digits: String,
}

impl Integer {
    fn new(negative: bool, radix: Radix, digits: &[char]) -> Self {
        Self {
            negative,
            radix,
            digits: digits.iter().collect(),
        }
    }

    /// The magnitude, saturated.
    fn magnitude(&self) -> u128 {
        integer_magnitude(self.radix, &self.digits).unwrap_or(u128::MAX)
    }

    /// The value an integer conversion of 8.5 and later stores.
    fn bounded(self, conv: &ScanConversion, release: TclVersion) -> Result<Scanned, CmdError> {
        let magnitude = self.magnitude();
        let unsigned = conv.verb == 'u';
        if conv.size == Some(SizeModifier::Big) {
            if unsigned && self.negative && magnitude != 0 {
                return Err(CmdError::with_error_code(
                    "unsigned bignum scans are invalid",
                    "TCL FORMAT BADUNSIGNED",
                ));
            }
            return Ok(self.whole(magnitude));
        }
        let longer = conv.size == Some(SizeModifier::Long);
        let clamped = if self.negative { i64::MIN } else { i64::MAX };
        // The 64-bit reads wrap a magnitude of up to 64 bits, except 9.0's of a
        // negative number and of a wide.
        let bits = u64::try_from(magnitude).ok().filter(|&bits| {
            release < TclVersion::V9_0
                || if self.negative {
                    bits <= 1 << 63
                } else {
                    !longer || bits < 1 << 63
                }
        });
        let wide = bits.map_or(clamped, |bits| {
            if self.negative {
                bits.wrapping_neg().cast_signed()
            } else {
                bits.cast_signed()
            }
        });
        let value = if longer || release < TclVersion::V9_0 {
            wide
        } else {
            // 9.0 reads a C `int`, which wraps up to `UINT_MAX`.
            match bits.map(|_| wide) {
                Some(wide) if (i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(&wide) => {
                    tcl_syntax::number::reads::wrap_c_int(wide)
                }
                _ if self.negative => i64::from(i32::MIN),
                _ => i64::from(i32::MAX),
            }
        };
        Ok(if unsigned {
            unsigned_value(value)
        } else {
            Scanned::Int(value)
        })
    }

    /// The value an integer conversion of 8.4 stores: `strtol` of a signed
    /// conversion and `strtoul` of the others, both of which saturate.
    fn bounded_8_4(&self, conv: &ScanConversion) -> Scanned {
        let magnitude = u64::try_from(self.magnitude());
        let value = if matches!(conv.verb, 'd' | 'i') {
            match magnitude.map(i64::try_from) {
                Ok(Ok(value)) if self.negative => -value,
                Ok(Ok(value)) => value,
                _ if self.negative => i64::MIN,
                _ => i64::MAX,
            }
        } else {
            match magnitude {
                Ok(bits) if self.negative => bits.wrapping_neg().cast_signed(),
                Ok(bits) => bits.cast_signed(),
                Err(_) => -1,
            }
        };
        if conv.verb == 'u' && value < 0 {
            unsigned_value(value)
        } else if conv.size == Some(SizeModifier::Long) || u32::try_from(value).is_err() {
            Scanned::Int(value)
        } else {
            Scanned::Int(tcl_syntax::number::reads::wrap_c_int(value))
        }
    }

    fn whole(self, magnitude: u128) -> Scanned {
        match i128::try_from(magnitude)
            .map(|value| if self.negative { -value } else { value })
            .map(i64::try_from)
        {
            Ok(Ok(value)) => Scanned::Int(value),
            _ => Scanned::Big {
                negative: self.negative,
                radix: self.radix,
                digits: self.digits,
            },
        }
    }
}

/// The bits of `value` as an unsigned 64-bit integer.
fn unsigned_value(value: i64) -> Scanned {
    if value >= 0 {
        return Scanned::Int(value);
    }
    Scanned::Big {
        negative: false,
        radix: Radix::Dec,
        digits: value.cast_unsigned().to_string(),
    }
}

/// How many characters of `text` are digits of `radix`.
fn digit_run(text: &[char], radix: Radix) -> usize {
    text.iter().take_while(|c| c.is_digit(radix as u32)).count()
}

/// Read a leading sign: whether it is `-`, and its length.
fn read_sign(text: &[char]) -> (bool, usize) {
    match text.first() {
        Some('-') => (true, 1),
        Some('+') => (false, 1),
        _ => (false, 0),
    }
}

/// `TclParseNumber` as an integer conversion calls it.
fn read_integer(text: &[char], verb: char, release: TclVersion) -> Result<(Integer, usize), usize> {
    let (negative, start) = read_sign(text);
    let prefix = match (text.get(start), text.get(start + 1)) {
        (Some('0'), Some(&c)) => c.to_ascii_lowercase(),
        _ => '\0',
    };
    // 8.5 checks `%o` for no prefix but its own.
    let takes_hex_prefix =
        matches!(verb, 'x' | 'X' | 'i') || (verb == 'o' && release < TclVersion::V8_6);
    let (radix, digits) = match verb {
        _ if prefix == 'x' && takes_hex_prefix => (Radix::Hex, start + 2),
        'b' if prefix == 'b' => (Radix::Bin, start + 2),
        'x' | 'X' => (Radix::Hex, start),
        'b' => (Radix::Bin, start),
        'o' => (Radix::Oct, start),
        'i' if text.get(start) == Some(&'0') => (Radix::Oct, start),
        _ => (Radix::Dec, start),
    };
    let end = digits + digit_run(&text[digits..], radix);
    if end > digits {
        return Ok((Integer::new(negative, radix, &text[digits..end]), end));
    }
    // A prefix without a digit is the zero before it.
    if digits > start {
        return Ok((Integer::new(negative, radix, &['0']), start + 1));
    }
    Err(start)
}

/// 8.4's own collection of an integer field. A `0x` counts only without a sign
/// before it.
fn read_integer_8_4(text: &[char], verb: char) -> Result<(Integer, usize), usize> {
    let (negative, start) = read_sign(text);
    let zero = text.get(start) == Some(&'0');
    let hex_prefix = start == 0 && zero && matches!(text.get(1), Some('x' | 'X'));
    let (radix, digits) = match verb {
        'x' | 'i' if hex_prefix => (Radix::Hex, 2),
        'x' => (Radix::Hex, start),
        'o' => (Radix::Oct, start),
        'i' if zero => (Radix::Oct, start),
        _ => (Radix::Dec, start),
    };
    let end = digits + digit_run(&text[digits..], radix);
    if end > digits {
        return Ok((Integer::new(negative, radix, &text[digits..end]), end));
    }
    if digits > start {
        return Ok((Integer::new(negative, radix, &['0']), 1));
    }
    Err(start)
}

/// A floating-point field: decimal digits with an optional point and exponent,
/// and from 8.5 an infinity. A NaN is no value here.
fn read_double(text: &[char], release: TclVersion) -> Result<(f64, usize), usize> {
    let (negative, start) = read_sign(text);
    let mut at = start + digit_run(&text[start..], Radix::Dec);
    let mut digits = at - start;
    if text.get(at) == Some(&'.') {
        let fraction = digit_run(&text[at + 1..], Radix::Dec);
        digits += fraction;
        at += 1 + fraction;
    }
    if digits == 0 {
        if at > start || release < TclVersion::V8_5 {
            return Err(at);
        }
        return read_infinity(&text[start..])
            .map(|length| {
                let value = if negative {
                    f64::NEG_INFINITY
                } else {
                    f64::INFINITY
                };
                (value, start + length)
            })
            .map_err(|stopped| start + stopped);
    }
    let mut integer = at == start + digits;
    if matches!(text.get(at), Some('e' | 'E')) {
        let (_, sign) = read_sign(&text[at + 1..]);
        let exponent = digit_run(&text[at + 1 + sign..], Radix::Dec);
        if exponent > 0 {
            at += 1 + sign + exponent;
            integer = false;
        }
    }
    let spelling: String = text[..at].iter().collect();
    let value: f64 = spelling.parse().map_err(|_| at)?;
    // From 8.5 a field without a point or an exponent is an integer first, and
    // an integer zero has no sign.
    let unsigned_zero = integer && value == 0.0 && release >= TclVersion::V8_5;
    Ok((if unsigned_zero { 0.0 } else { value }, at))
}

/// The length of a leading `inf` or `infinity`, or where the word differs.
fn read_infinity(text: &[char]) -> Result<usize, usize> {
    let matched = |word: &str| {
        text.iter()
            .zip(word.chars())
            .take_while(|(c, expected)| c.eq_ignore_ascii_case(expected))
            .count()
    };
    match matched("infinity") {
        8 => Ok(8),
        3.. => Ok(3),
        0 => match matched("nan") {
            // C reads the NaN, and then refuses it without an underflow.
            3 => Err(usize::MAX / 2),
            stopped => Err(stopped),
        },
        stopped => Err(stopped),
    }
}

/// `Tcl_UniCharIsSpace` of the running release.
fn is_space(c: char) -> bool {
    runtime_characters().is(CharacterClass::Space, u32::from(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(input: &str, fmt: &str, release: TclVersion) -> ScanOutcome {
        scan_text(&input.into(), &fmt.chars().collect::<Vec<_>>(), 0, release).unwrap()
    }

    fn values(input: &str, fmt: &str) -> Vec<Option<Scanned>> {
        scan(input, fmt, TclVersion::V9_0).values
    }

    #[expect(clippy::unnecessary_wraps, reason = "the shape of a field's place")]
    fn int(value: i64) -> Option<Scanned> {
        Some(Scanned::Int(value))
    }

    #[expect(clippy::unnecessary_wraps, reason = "the shape of a field's place")]
    fn string(value: &str) -> Option<Scanned> {
        Some(Scanned::Str(value.into()))
    }

    #[test]
    fn basic_int_string() {
        assert_eq!(values("42 abc", "%d %s"), [int(42), string("abc")]);
    }

    #[test]
    fn hex_and_char_and_set() {
        assert_eq!(values("0xff", "%x"), [int(255)]);
        assert_eq!(values("Z", "%c"), [int(90)]);
        assert_eq!(values("hello123", "%[a-z]"), [string("hello")]);
    }

    #[test]
    fn float_suppress_and_width() {
        assert_eq!(values("3.5 99", "%f %*d"), [Some(Scanned::Double(3.5))]);
        assert_eq!(values("12345", "%2d"), [int(12)]);
    }

    #[test]
    fn positions_choose_the_place_of_a_value() {
        assert_eq!(
            values("abc def", "%2$s %1$s"),
            [string("def"), string("abc")]
        );
        assert_eq!(values("abc", "bogus%1$c%4$c"), vec![None; 4]);
    }

    #[test]
    fn underflow_needs_the_input_to_end_before_any_conversion() {
        for (input, fmt, underflow) in [
            ("", "%d", true),
            ("-", "%d", true),
            ("-", "%5d", false),
            ("0x", "%x", false),
            ("x", "%d", false),
            ("in", "%f", true),
            ("nan", "%f", false),
            // tclsh 8.4 to 9.1: `scan {} %n%d n a` is 1 with `n` 0; `scan {}
            // %*n%d a` and `scan 5 %*d%d a` are 0; `scan {} %*d%d a` is -1.
            ("", "%n%d", false),
            ("", "%*n%d", false),
            ("5", "%*d%d", false),
            ("", "%*d%d", true),
        ] {
            assert_eq!(
                scan(input, fmt, TclVersion::V9_0).underflow,
                underflow,
                "{input:?} {fmt:?}"
            );
        }
    }

    #[test]
    fn integers_are_bounded_as_each_release_bounds_them() {
        let read = |input, fmt, release| scan(input, fmt, release).values.remove(0).unwrap();
        for (input, fmt, long, c_int) in [
            ("4294967295", "%d", 4_294_967_295, -1),
            ("4294967296", "%d", 4_294_967_296, 2_147_483_647),
            ("-2147483649", "%d", -2_147_483_649, -2_147_483_648),
            ("ffffffffffffffff", "%x", -1, -1),
        ] {
            assert_eq!(read(input, fmt, TclVersion::V8_6), Scanned::Int(long));
            assert_eq!(read(input, fmt, TclVersion::V9_0), Scanned::Int(c_int));
        }
        assert_eq!(read("ffffffff", "%x", TclVersion::V8_4), Scanned::Int(-1));
        assert_eq!(
            read("-0x5", "%i", TclVersion::V8_4),
            Scanned::Int(0),
            "8.4 takes no prefix after a sign"
        );
        assert_eq!(
            read("20769880913690901194", "%lld", TclVersion::V8_5),
            Scanned::Big {
                negative: false,
                radix: Radix::Dec,
                digits: "20769880913690901194".to_owned()
            }
        );
    }

    #[test]
    fn percent_n_reports_consumed() {
        assert_eq!(values("abcde", "%3s%n"), [string("abc"), int(3)]);
    }

    #[test]
    fn a_huge_field_width_is_an_error_from_9_0() {
        let fmt: Vec<char> = "%999999999999999999999s".chars().collect();
        let input = "hello".into();
        assert!(scan_text(&input, &fmt, 0, TclVersion::V9_0).is_err());
        assert_eq!(
            scan_text(&input, &fmt, 0, TclVersion::V8_6).unwrap().values,
            [string("hello")]
        );
    }
}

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

//! `binary` byte transforms — pure codecs (`encode`/`decode` hex/base64/
//! uuencode) and the `format` pack grammar, shared by both runtimes' `binary`
//! adapters.
//!
//! The two runtimes carry binary data differently (the standalone runtime as
//! the object's raw bytes; the bytecode VM as a byte-array string, one
//! `U+00xx` scalar per byte), so each adapter says which values hold bytes and
//! makes a byte array of a result, and everything in between is shared.

use std::borrow::Cow;
use std::rc::Rc;

use tcl_dialect::{ByteStringEncoding, TclVersion};
use tcl_syntax::list::split_list;
use tcl_syntax::number::Number;
use tcl_syntax::number::reads::NumberRead;
use tcl_syntax::value::{ValueError, ValueOps};

use crate::encoding::text_bytes;
use crate::error::CmdError;
use crate::index;
use crate::prefix::OptionTable;
use crate::string::utf8_char_at;

/// Why a decoder refused its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// The character at this byte of the text is out of place.
    Invalid(usize),
    /// A uuencoded line ends before its count of bytes.
    Short,
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[inline]
fn hex_digit(n: u8) -> u8 {
    if n < 10 { b'0' + n } else { b'a' + (n - 10) }
}

#[inline]
fn hex_nib(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

#[inline]
fn b64_val(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

// encode

const ENCODE_OPTIONS: OptionTable<'static> =
    OptionTable::exact_only("option", &["-maxlen", "-wrapchar"]);
const DECODE_OPTIONS: OptionTable<'static> = OptionTable::exact_only("option", &["-strict"]);

/// Read the words of `binary encode base64|uuencode ?-maxlen len? ?-wrapchar
/// char? data` or `binary encode hex data`, and encode the data.
///
/// `held` gives the bytes of a value that is a byte array; any other value is
/// read as text.
///
/// # Errors
/// The argument-count error, a word that is no option, an option value the
/// format refuses, or data that holds a character past U+00FF in Tcl 9.
pub fn encode<O: ValueOps>(
    ops: &mut O,
    format: &str,
    words: &[O::Value],
    held: impl Fn(&O::Value) -> Option<Vec<u8>>,
    release: TclVersion,
) -> Result<String, CmdError> {
    let Some((data, options)) = words
        .split_last()
        .filter(|(_, options)| options.len() % 2 == 0 && (format != "hex" || options.is_empty()))
    else {
        let options = if format == "hex" {
            ""
        } else {
            "?-maxlen len? ?-wrapchar char? "
        };
        return Err(CmdError::wrong_args(&format!(
            "binary encode {format} {options}data"
        )));
    };
    let uu = format == "uuencode";
    let mut maxlen = if uu { 61 } else { 0 };
    let mut wrap = Rc::from("\n");
    for pair in options.chunks_exact(2) {
        let option = ops.as_str(&pair[0]);
        if ENCODE_OPTIONS.index_of_cmd(option.as_bytes())? == 0 {
            maxlen = if uu || release < TclVersion::V9_0 {
                i64::from(index::read_c_int(ops, &pair[1], release)?)
            } else {
                ops.as_int(&pair[1])?
            };
            if if uu {
                !(5..=85).contains(&maxlen)
            } else {
                maxlen < 0
            } {
                return Err(CmdError::with_error_code(
                    "line length out of range",
                    "TCL BINARY ENCODE LINE_LENGTH",
                ));
            }
        } else {
            wrap = ops.as_str(&pair[1]);
            if uu && !uu_accepts_wrap(&wrap, release) {
                return Err(CmdError::with_error_code(
                    "invalid wrapchar; will defeat decoding",
                    "TCL BINARY ENCODE WRAPCHAR",
                ));
            }
        }
    }
    let data = match held(data) {
        Some(bytes) => bytes,
        None => {
            // 9.0's uuencoder still reads `Tcl_GetByteArrayFromObj`.
            let policy = if uu && release == TclVersion::V9_0 {
                ByteStringEncoding::LegacyTruncate
            } else {
                release.byte_string_encoding()
            };
            text_bytes(&ops.as_str(data), policy)?
        }
    };
    let maxlen = usize::try_from(maxlen).unwrap_or(usize::MAX);
    Ok(match format {
        "hex" => hex_encode(&data),
        "base64" => base64_encode(&data, maxlen, &wrap),
        _ => uu_encode(&data, maxlen, &wrap),
    })
}

/// Whether `binary encode uuencode` takes `wrap`: white space up to a first
/// newline, which 9.0 alone requires to be the last character.
fn uu_accepts_wrap(wrap: &str, release: TclVersion) -> bool {
    let (space, rest) = wrap.split_once('\n').unwrap_or((wrap, ""));
    space
        .bytes()
        .all(|c| matches!(c, b'\t' | 0x0b | 0x0c | b'\r'))
        && (rest.is_empty() || release != TclVersion::V9_0)
}

/// `binary encode hex` — each byte as two lowercase hex digits.
#[must_use]
pub fn hex_encode(data: &[u8]) -> String {
    data.iter()
        .flat_map(|&b| [hex_digit(b >> 4), hex_digit(b & 0xf)])
        .map(char::from)
        .collect()
}

/// `binary encode base64` — RFC 4648 with `=` padding; `maxlen > 0` wraps each
/// line at `maxlen` output characters with `wrap`.
#[must_use]
pub fn base64_encode(data: &[u8], maxlen: usize, wrap: &str) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    let mut line = 0usize;
    for chunk in data.chunks(3) {
        for at in 0..4 {
            if maxlen > 0 && line >= maxlen {
                out.push_str(wrap);
                line = 0;
            }
            line += 1;
            out.push(if at > chunk.len() {
                '='
            } else {
                char::from(B64[usize::from(sextet(chunk, at))])
            });
        }
    }
    out
}

/// The `at`th six-bit group of up to three bytes, zero past their end.
fn sextet(chunk: &[u8], at: usize) -> u8 {
    let byte = |at: usize| chunk.get(at).copied().unwrap_or(0);
    match at {
        0 => byte(0) >> 2,
        1 => (byte(0) & 0x03) << 4 | byte(1) >> 4,
        2 => (byte(1) & 0x0F) << 2 | byte(2) >> 6,
        _ => byte(2) & 0x3F,
    }
}

/// `binary encode uuencode` — each line is a digit for its count of data
/// bytes, then a digit for every six bits, `` ` `` standing for 0. `maxlen` is
/// the longest line, from 5 to 85.
#[must_use]
pub fn uu_encode(data: &[u8], maxlen: usize, wrap: &str) -> String {
    let digit = |v: u8| char::from(if v == 0 { b'`' } else { 0x20 + v });
    let mut out = String::new();
    for line in data.chunks((maxlen - 1) / 4 * 3) {
        out.push(digit(u8::try_from(line.len()).unwrap_or(u8::MAX)));
        for chunk in line.chunks(3) {
            out.extend((0..=chunk.len()).map(|at| digit(sextet(chunk, at))));
        }
        out.push_str(wrap);
    }
    out
}

// decode

/// Read the words of `binary decode hex|base64|uuencode ?-strict? data` and
/// decode the data. `held` is as for [`encode`]; Tcl 8.6 reads the UTF-8 text
/// of any value that is not a byte array alone, and Tcl 9 only where the
/// text has characters past U+00FF.
///
/// # Errors
/// The argument-count error, a first word that is not the option, or a
/// character the format refuses.
pub fn decode<O: ValueOps>(
    ops: &mut O,
    format: &str,
    words: &[O::Value],
    held: impl Fn(&O::Value) -> Option<Vec<u8>>,
    release: TclVersion,
) -> Result<Vec<u8>, CmdError> {
    let (data, strict) = match words {
        [data] => (data, false),
        [option, data] => {
            DECODE_OPTIONS.index_of_cmd(ops.as_str(option).as_bytes())?;
            (data, true)
        }
        _ => {
            return Err(CmdError::wrong_args(&format!(
                "binary decode {format} ?options? data"
            )));
        }
    };
    let (input, bytes) = if let Some(bytes) = held(data) {
        (bytes, true)
    } else {
        let text = ops.as_str(data);
        match text_bytes(&text, ByteStringEncoding::CheckedLatin1) {
            Ok(bytes) if release >= TclVersion::V9_0 => (bytes, true),
            _ => (text.as_bytes().to_vec(), false),
        }
    };
    let (decoded, what) = match format {
        "hex" => (hex_decode(&input, strict), "hexadecimal digit"),
        "base64" => (base64_decode(&input, strict), "base64 character"),
        _ => (uu_decode(&input, strict), "uuencode character"),
    };
    decoded.map_err(|error| match error {
        DecodeError::Short => {
            CmdError::with_error_code("short uuencode data", "TCL BINARY DECODE SHORT")
        }
        DecodeError::Invalid(at) => {
            let character = if bytes {
                Some(char::from(input[at]))
            } else {
                utf8_char_at(&input, at).map(|(c, _)| c)
            }
            .unwrap_or_default();
            let point = if release >= TclVersion::V9_0 {
                format!(" (U+{:06X})", u32::from(character))
            } else {
                String::new()
            };
            CmdError::with_error_code(
                format!("invalid {what} \"{character}\"{point} at position {at}"),
                "TCL BINARY DECODE INVALID",
            )
        }
    })
}

/// `TclIsSpaceProc`.
const fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t'..=b'\r')
}

/// `binary decode hex` — pairs of hex digits to bytes, an odd last digit
/// dropped. White space is skipped unless `strict`.
///
/// # Errors
/// Any other character.
pub fn hex_decode(s: &[u8], strict: bool) -> Result<Vec<u8>, DecodeError> {
    let mut out = Vec::with_capacity(s.len() / 2);
    let mut high = None;
    for (at, &c) in s.iter().enumerate() {
        let digit = match hex_nib(c) {
            Some(digit) => digit,
            None if !strict && is_space(c) => continue,
            None => return Err(DecodeError::Invalid(at)),
        };
        match high.take() {
            None => high = Some(digit),
            Some(high) => out.push(high << 4 | digit),
        }
    }
    Ok(out)
}

/// `binary decode base64` (`BinaryDecode64`): blocks of four digits to three
/// bytes, the end of the text standing for up to two `=`. Any character that
/// is no digit is skipped, as is anything after an `=`, unless `strict`.
///
/// # Errors
/// Under `strict`, any character that is out of place, or a last block of one
/// digit.
pub fn base64_decode(s: &[u8], strict: bool) -> Result<Vec<u8>, DecodeError> {
    let mut out = Vec::with_capacity(s.len().div_ceil(4) * 3);
    let mut at = 0;
    // How many of the bytes written stand for padding.
    let mut cut = 0;
    while at < s.len() {
        let mut value = 0_u32;
        let mut digits = 0;
        while digits < 4 {
            let c = match s.get(at) {
                Some(&c) => {
                    at += 1;
                    c
                }
                None if digits > 1 => b'=',
                None if strict => return Err(DecodeError::Invalid(at - 1)),
                None => {
                    cut += 3;
                    break;
                }
            };
            let digit = match b64_val(c) {
                _ if cut > 0 && !(c == b'=' && digits > 1) => None,
                None if c == b'=' && (!strict || digits > 1) => {
                    cut += usize::from(digits > 0);
                    Some(0)
                }
                digit => digit,
            };
            match digit {
                Some(digit) => {
                    value = value << 6 | u32::from(digit);
                    digits += 1;
                }
                None if strict => return Err(DecodeError::Invalid(at - 1)),
                None => {}
            }
        }
        let [_, block @ ..] = value.to_be_bytes();
        out.extend_from_slice(&block);
        if strict && cut > 0 && at < s.len() {
            return Err(DecodeError::Invalid(at - 1));
        }
    }
    out.truncate(out.len().saturating_sub(cut));
    Ok(out)
}

/// `binary decode uuencode` (`BinaryDecodeUu`): each line's first character
/// gives its count of bytes, which groups of four characters supply three at
/// a time. White space between lines is skipped, and so is anything in a
/// group that is no digit, unless `strict`.
///
/// # Errors
/// A character that is out of place, or under `strict` a line that ends
/// before its count of bytes.
pub fn uu_decode(s: &[u8], strict: bool) -> Result<Vec<u8>, DecodeError> {
    let digit = |c: u8| matches!(c, 0x20..=0x60);
    let mut out = Vec::with_capacity(s.len().div_ceil(4) * 3);
    let mut at = 0;
    let mut line: Option<usize> = None;
    while at < s.len() {
        let mut left = if let Some(left) = line {
            left
        } else {
            let c = s[at];
            at += 1;
            if !digit(c) {
                if strict || !is_space(c) {
                    return Err(DecodeError::Invalid(at - 1));
                }
                continue;
            }
            usize::from((c - 0x20) & 0x3F)
        };
        // `BinaryDecodeUu` takes the text to end in NULs, which it subtracts
        // the space from like any digit.
        let mut group = [0x20_u8; 4];
        let mut filled = 0;
        while filled < 4 && at < s.len() {
            let c = s[at];
            at += 1;
            // A character that is no digit still counts at the end of the text.
            group[filled] = c.wrapping_sub(0x20) & 0x3F;
            if digit(c) {
                filled += 1;
            } else if strict && !is_space(c) {
                return Err(DecodeError::Invalid(at - 1));
            } else if strict && c == b'\n' {
                return Err(DecodeError::Short);
            }
        }
        let bytes = [
            group[0] << 2 | group[1] >> 4,
            group[1] << 4 | group[2] >> 2,
            group[2] << 6 | group[3],
        ];
        let taken = left.min(3);
        out.extend_from_slice(&bytes[..taken]);
        left -= taken;
        line = Some(left);
        if left == 0 && at < s.len() {
            line = None;
            while at < s.len() && !digit(s[at]) {
                at += 1;
                if s[at - 1] == b'\n' {
                    break;
                } else if strict || !is_space(s[at - 1]) {
                    return Err(DecodeError::Invalid(at - 1));
                }
            }
        }
    }
    if strict && line.is_some_and(|left| left > 0) {
        return Err(DecodeError::Short);
    }
    Ok(out)
}

// format (the pack grammar)

/// Endianness of a multi-byte numeric field.
#[derive(Clone, Copy)]
pub enum End {
    /// Least-significant byte first.
    Little,
    /// Most-significant byte first.
    Big,
}

/// The count after a type code: an explicit number, `*` (all), or absent.
enum Count {
    Num(usize),
    Star,
    None,
}

/// One recognised `binary format`/`scan` field.  This is the shared grammar
/// view used by editor consumers; the runtime pack/unpack paths below keep
/// their value handling, but must recognise the same field letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Specifier {
    /// Byte offset of the field letter within the format string.
    pub letter_start: usize,
    /// Byte offset immediately after the field (including modifier/count).
    pub end: usize,
    /// Field letter (`a`, `i`, `q`, …).
    pub letter: u8,
    /// The unsigned suffix (`u`) when the field carries one.  Tcl's
    /// `GetFormatSpec` consumes a `u` after *any* field letter, so this is
    /// not restricted to the integer types; on the non-integer ones the
    /// flag is simply never read.
    pub modifier: Option<u8>,
    /// Whether the field uses `*` rather than a numeric count.
    pub star: bool,
    /// Parsed count, when present and representable.
    pub count: Option<usize>,
}

/// Return whether `letter` is a real binary field type in the shared runtime
/// grammar.  In particular, `q` and `Q` are the little-/big-endian 64-bit
/// floating-point fields; editor tables must not omit them.
#[must_use]
pub fn is_specifier(letter: u8) -> bool {
    matches!(
        letter,
        b'a' | b'A'
            | b'b'
            | b'B'
            | b'h'
            | b'H'
            | b'c'
            | b's'
            | b'S'
            | b't'
            | b'i'
            | b'I'
            | b'n'
            | b'w'
            | b'W'
            | b'm'
            | b'r'
            | b'R'
            | b'f'
            | b'd'
            | b'q'
            | b'Q'
            | b'x'
            | b'X'
            | b'@'
    )
}

use tcl_dialect::model::{SpecSurface, surface_admits};

/// The lowest Tcl release that accepts `letter` as a binary field, or
/// `None` when every modelled release accepts it.
///
/// `t n m r R q Q` arrive in Tcl 8.5 and are `bad field specifier` on
/// 8.4 — checked against tclsh 8.4.20 and 8.5.19 for both `binary
/// format` and `binary scan`, which share `GetFormatSpec`. Keep the
/// floor with the binary owner so no consumer re-derives it; this is
/// the field-letter sibling of [`signedness_available`], which gates
/// the `u` suffix.
#[must_use]
pub fn specifier_min_version(letter: u8) -> Option<tcl_dialect::TclVersion> {
    matches!(letter, b't' | b'n' | b'm' | b'r' | b'R' | b'q' | b'Q')
        .then_some(tcl_dialect::TclVersion::V8_5)
}

/// Whether Tcl's unsigned suffix (`u`) is part of the resolved
/// binary-field grammar.  Keep this decision with the binary owner so LSP
/// surfaces cannot drift or re-derive a release comparison independently.
#[must_use]
pub fn signedness_available(profile: &tcl_dialect::DialectProfile) -> bool {
    profile.runtime_base.is_some()
        && surface_admits(SpecSurface::TCL85_PLUS, Some(&profile.surface_query()))
}

/// Parse all recognised binary fields, retaining source positions for editor
/// consumers.  `allow_modifier` is the resolved dialect decision for Tcl's
/// 8.5+ unsigned suffix; when false the `u` remains ordinary text.
///
/// TIP 275 added exactly one suffix, `u`.  `s` is the short-integer field
/// letter, never a signedness modifier — `ss` is two 2-byte fields on every
/// release (checked against tclsh 8.4.20, 8.5.19, 8.6.18 and 9.0.4).  The
/// suffix follows *any* field letter, matching `GetFormatSpec` in
/// `tclBinary.c`, which consumes a `u` straight after the command character
/// without consulting the type.
#[must_use]
pub fn specifiers(fmt: &[u8], allow_modifier: bool) -> Vec<Specifier> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < fmt.len() {
        if fmt[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let letter_start = i;
        let letter = fmt[i];
        if !is_specifier(letter) {
            i += 1;
            continue;
        }
        i += 1;
        let modifier = if allow_modifier && fmt.get(i) == Some(&b'u') {
            i += 1;
            Some(b'u')
        } else {
            None
        };
        let star = fmt.get(i) == Some(&b'*');
        let count = if star {
            i += 1;
            None
        } else {
            let start = i;
            let mut count = 0usize;
            while fmt.get(i).is_some_and(u8::is_ascii_digit) {
                count = count
                    .saturating_mul(10)
                    .saturating_add(usize::from(fmt[i] - b'0'));
                i += 1;
            }
            (i > start).then_some(count)
        };
        out.push(Specifier {
            letter_start,
            end: i,
            letter,
            modifier,
            star,
            count,
        });
    }
    out
}

/// One field of a format string: its letter, whether a `u` followed it, and
/// its count.
struct Field {
    letter: u8,
    unsigned: bool,
    count: Count,
}

/// Read the field at `i` and advance past it (`GetFormatSpec` in
/// `tclBinary.c`): only spaces separate fields, and from 8.5 a `u` may follow
/// any letter. `None` ends the format.
fn next_field(fmt: &[u8], i: &mut usize, scanning: bool) -> Option<Result<Field, CmdError>> {
    while fmt.get(*i) == Some(&b' ') {
        *i += 1;
    }
    let start = *i;
    let letter = *fmt.get(start)?;
    *i += 1;
    let release = tcl_syntax::number::runtime_release();
    let before = |since| release.is_some_and(|release| release < since);
    // From 9.0 `binary scan` also reads `C`, a string up to its first NUL.
    let c_string = scanning && letter == b'C' && !before(tcl_dialect::TclVersion::V9_0);
    if !(is_specifier(letter) || c_string) || specifier_min_version(letter).is_some_and(before) {
        let rest = String::from_utf8_lossy(&fmt[start..]);
        let shown: String = rest.chars().take(1).collect();
        return Some(Err(CmdError::new(format!(
            "bad field specifier \"{shown}\""
        ))));
    }
    let unsigned = !before(tcl_dialect::TclVersion::V8_5) && fmt.get(*i) == Some(&b'u');
    if unsigned {
        *i += 1;
    }
    let count = parse_count(fmt, i);
    if letter == b'@' && matches!(count, Count::None) {
        return Some(Err(CmdError::new(
            "missing count for \"@\" field specifier",
        )));
    }
    Some(Ok(Field {
        letter,
        unsigned,
        count,
    }))
}

/// C's first pass over a `binary format`: every field and argument count is
/// checked before a value is read.
fn check_format(fmt: &[u8], args: &[FormatArg<'_>]) -> Result<(), CmdError> {
    let mut ai = 0usize;
    let mut i = 0usize;
    while let Some(field) = next_field(fmt, &mut i, false) {
        let Field { letter, count, .. } = field?;
        match letter {
            b'x' if matches!(count, Count::Star) => {
                return Err(CmdError::new(
                    "cannot use \"*\" in format string with \"x\"",
                ));
            }
            b'x' | b'X' | b'@' => {}
            b'a' | b'A' | b'b' | b'B' | b'h' | b'H' => {
                next_arg(args, &mut ai)?;
            }
            _ => {
                let arg = next_arg(args, &mut ai)?.text();
                if !matches!(count, Count::None) {
                    field_count(&count, split_field(&arg)?.len())?;
                }
            }
        }
    }
    Ok(())
}

/// Parse the optional count following a type char (advancing `i`).
fn parse_count(fmt: &[u8], i: &mut usize) -> Count {
    if fmt.get(*i) == Some(&b'*') {
        *i += 1;
        return Count::Star;
    }
    let start = *i;
    let mut n: usize = 0;
    while let Some(&c) = fmt.get(*i) {
        if c.is_ascii_digit() {
            n = n.saturating_mul(10).saturating_add(usize::from(c - b'0'));
            *i += 1;
        } else {
            break;
        }
    }
    if *i > start {
        Count::Num(n)
    } else {
        Count::None
    }
}

/// Write `bytes` at the cursor `cur`, overwriting then extending `out`.
fn put(out: &mut Vec<u8>, cur: &mut usize, bytes: &[u8]) {
    for &b in bytes {
        if *cur < out.len() {
            out[*cur] = b;
        } else {
            out.push(b);
        }
        *cur += 1;
    }
}

/// `(byte size, endianness)` for an integer type code.
#[allow(clippy::match_same_arms)] // each Tcl code is listed explicitly for clarity
fn int_kind(ty: u8) -> (usize, End) {
    match ty {
        b'c' => (1, End::Little),
        b's' => (2, End::Little),
        b'S' => (2, End::Big),
        b't' => (2, End::Little), // native = little
        b'i' => (4, End::Little),
        b'I' => (4, End::Big),
        b'n' => (4, End::Little),
        b'w' => (8, End::Little),
        b'W' => (8, End::Big),
        _ => (8, End::Little), // m, native
    }
}

/// `(byte size, endianness)` for a float type code.
fn float_kind(ty: u8) -> (usize, End) {
    match ty {
        b'f' | b'r' => (4, End::Little),
        b'R' => (4, End::Big),
        b'd' | b'q' => (8, End::Little),
        _ => (8, End::Big), // Q
    }
}

/// `v`'s low `size` bytes in `end` order.
#[allow(clippy::cast_sign_loss)] // the bit pattern is what gets packed
fn int_bytes(v: i64, size: usize, end: End) -> Vec<u8> {
    let le = (v as u64).to_le_bytes();
    let mut b = le[..size].to_vec();
    if matches!(end, End::Big) {
        b.reverse();
    }
    b
}

/// `v` as an IEEE-754 float of `size` bytes in `end` order.
fn float_bytes(v: f64, size: usize, end: End) -> Vec<u8> {
    let mut b = if size == 4 {
        NumberRead::for_runtime()
            .single_field(v)
            .to_le_bytes()
            .to_vec()
    } else {
        v.to_le_bytes().to_vec()
    };
    if matches!(end, End::Big) {
        b.reverse();
    }
    b
}

/// Pack `n` binary digits of `s` into ceil(n/8) bytes. `high_first` (`B`) fills
/// each byte MSB→LSB; `b` fills LSB→MSB. The consumed digits must all be `0`/`1`
/// (C errors `expected binary string but got "…" instead`); missing trailing
/// digits (when `n` exceeds the string) are zero-padded, not an error.
fn pack_bits(s: &str, n: usize, high_first: bool) -> Result<Vec<u8>, CmdError> {
    let mut out = vec![0u8; n.div_ceil(8)];
    for k in 0..n.min(s.len()) {
        match s.as_bytes()[k] {
            b'0' => {}
            b'1' => {
                out[k / 8] |= if high_first {
                    0x80 >> (k % 8)
                } else {
                    1 << (k % 8)
                }
            }
            _ => return Err(expected_string("binary", s)),
        }
    }
    Ok(out)
}

/// Pack `n` hex digits of `s` into ceil(n/2) bytes. `high_first` (`H`) places
/// the first digit in the high nibble; `h` in the low nibble. The consumed
/// digits must all be hex (else C's `expected hexadecimal string but got "…"`).
fn pack_hex(s: &str, n: usize, high_first: bool) -> Result<Vec<u8>, CmdError> {
    let mut out = vec![0u8; n.div_ceil(2)];
    for k in 0..n.min(s.len()) {
        let Some(nib) = hex_nib(s.as_bytes()[k]) else {
            return Err(expected_string("hexadecimal", s));
        };
        let high = (k % 2 == 0) == high_first;
        out[k / 2] |= if high { nib << 4 } else { nib };
    }
    Ok(out)
}

/// An integer field's value read from its spelling: past 64 bits Tcl 9 packs
/// the low bits, and earlier releases refuse it.
fn int_field_value(e: &str) -> Result<i64, CmdError> {
    let read = NumberRead::for_runtime();
    match read.whole_integer(e) {
        Some(Number::Int(value)) => Ok(value),
        Some(
            ref number @ Number::Big {
                negative,
                radix,
                ref digits,
            },
        ) => {
            if !tcl_syntax::number::runtime_syntax().is_tcl9_or_later() && !read.fits_wide(number) {
                return Err(ValueError::IntegerOverflow.into());
            }
            let base = radix as u32;
            let low = digits
                .chars()
                .filter_map(|digit| digit.to_digit(base))
                .fold(0u64, |low, digit| {
                    low.wrapping_mul(u64::from(base))
                        .wrapping_add(u64::from(digit))
                })
                .cast_signed();
            Ok(if negative { low.wrapping_neg() } else { low })
        }
        _ => Err(ValueError::NotInteger(e.to_owned()).into()),
    }
}

/// C's `expected <kind> string but got "<arg>" instead` for an invalid `b`/`B`/
/// `h`/`H` `binary format` field value.
fn expected_string(kind: &str, arg: &str) -> CmdError {
    CmdError::new(format!("expected {kind} string but got \"{arg}\" instead"))
}

/// An argument of `binary format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatArg<'a> {
    /// A byte array's bytes.
    Bytes(&'a [u8]),
    /// Any other value's text.
    Text(&'a str),
}

impl<'a> FormatArg<'a> {
    /// The bytes a string field packs: every release keeps the low byte of
    /// each character (`TclNarrowToBytes`).
    fn narrow(self) -> Cow<'a, [u8]> {
        match self {
            Self::Bytes(bytes) => Cow::Borrowed(bytes),
            Self::Text(text) if text.is_ascii() => Cow::Borrowed(text.as_bytes()),
            Self::Text(text) => text
                .chars()
                .map(|c| u32::from(c).to_le_bytes()[0])
                .collect(),
        }
    }

    /// The text every other field reads.
    fn text(self) -> Cow<'a, str> {
        match self {
            Self::Text(text) => Cow::Borrowed(text),
            Self::Bytes(bytes) => match core::str::from_utf8(bytes) {
                Ok(text) if text.is_ascii() => Cow::Borrowed(text),
                _ => bytes.iter().copied().map(char::from).collect(),
            },
        }
    }

    /// The length of the text in UTF-8: at least as many as the bytes,
    /// digits or elements a field reads.
    fn len(self) -> usize {
        match self {
            Self::Bytes(bytes) => bytes.len() + bytes.iter().filter(|b| !b.is_ascii()).count(),
            Self::Text(text) => text.len(),
        }
    }
}

/// Take the next argument, erroring when the format string demands more than
/// were supplied.
fn next_arg<'a>(args: &[FormatArg<'a>], ai: &mut usize) -> Result<FormatArg<'a>, CmdError> {
    let arg = args.get(*ai).copied().ok_or_else(|| {
        CmdError::new("not enough arguments for all format specifiers".to_string())
    })?;
    *ai += 1;
    Ok(arg)
}

/// A float field's value read from its spelling: 8.4 refuses one `strtod`
/// reads only with `ERANGE`.
fn float_field_value(e: &str) -> Result<f64, CmdError> {
    NumberRead::for_runtime().double_word(e).map_err(Into::into)
}

/// Allocate `n` bytes filled with `fill`, returning a catchable [`CmdError`]
/// instead of panicking on a capacity overflow. A `binary format` count may be
/// a saturated out-of-range value (`usize::MAX`); `vec![fill; n]` would abort
/// the process with "capacity overflow".
fn alloc_field(n: usize, fill: u8) -> Result<Vec<u8>, CmdError> {
    let mut v: Vec<u8> = Vec::new();
    v.try_reserve_exact(n)
        .map_err(|_| CmdError::new(format!("binary format: field size {n} is too large")))?;
    v.resize(n, fill);
    Ok(v)
}

/// `binary format formatString ?arg ...?` — pack the arguments per the format
/// string, returning the packed bytes. The cursor model (`@`/`x`/`X`) and
/// every type code are handled here.
pub fn format(fmt: &[u8], args: &[FormatArg<'_>]) -> Result<Vec<u8>, CmdError> {
    format_with(fmt, args, &mut |_, _| Held::default())
}

/// What a `binary format` argument already holds, read before its spelling:
/// the double a float field's `Tcl_GetDoubleFromObj` takes from it, and the
/// integer an integer field's `Tcl_GetLongFromObj`/`Tcl_GetWideIntFromObj`
/// takes.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Held {
    /// The double a float field reads.
    pub double: Option<f64>,
    /// The integer an integer field reads.
    pub wide: Option<i64>,
}

/// [`format`], each numeric field reading first the number its argument
/// already holds ([`Held`]), as C's typed reads do before any spelling:
/// `held(arg, None)` for an uncounted field's whole argument, `held(arg,
/// Some(i))` for the `i`th element of a counted one. 8.4 refuses the spelling
/// of a double it would hold (`1e-320`) and prints it in twelve digits, and
/// 8.4 and 8.5 spell a held `INT64_MIN` `-8`, so the spelling alone does not
/// give the value.
#[allow(clippy::too_many_lines)] // one match arm per Tcl field type — a flat dispatch reads best
pub fn format_with(
    fmt: &[u8],
    args: &[FormatArg<'_>],
    held: &mut dyn FnMut(usize, Option<usize>) -> Held,
) -> Result<Vec<u8>, CmdError> {
    let mut ai = 0usize;
    let mut out: Vec<u8> = Vec::new();
    let mut cur = 0usize;
    let mut i = 0usize;

    check_format(fmt, args)?;
    while let Some(field) = next_field(fmt, &mut i, false) {
        let Field {
            letter: ty, count, ..
        } = field?;
        match ty {
            b'a' | b'A' => {
                let s = next_arg(args, &mut ai)?.narrow();
                let n = match count {
                    Count::Star => s.len(),
                    Count::Num(n) => n,
                    Count::None => 1,
                };
                let pad = if ty == b'A' { b' ' } else { 0 };
                let mut field = alloc_field(n, pad)?;
                let take = s.len().min(n);
                field[..take].copy_from_slice(&s[..take]);
                put(&mut out, &mut cur, &field);
            }
            b'b' | b'B' => {
                let s = next_arg(args, &mut ai)?.text();
                let n = match count {
                    Count::Star => s.len(),
                    Count::Num(n) => n,
                    Count::None => 1,
                };
                put(&mut out, &mut cur, &pack_bits(&s, n, ty == b'B')?);
            }
            b'h' | b'H' => {
                let s = next_arg(args, &mut ai)?.text();
                let n = match count {
                    Count::Star => s.len(),
                    Count::Num(n) => n,
                    Count::None => 1,
                };
                put(&mut out, &mut cur, &pack_hex(&s, n, ty == b'H')?);
            }
            b'c' | b's' | b'S' | b't' | b'i' | b'I' | b'n' | b'w' | b'W' | b'm' => {
                let (size, end) = int_kind(ty);
                let arg = next_arg(args, &mut ai)?.text();
                if matches!(count, Count::None) {
                    // No count: the value is a *single* integer, not a list whose
                    // first element is taken (C: `binary format c {1 2}` errors).
                    let v = match held(ai - 1, None).wide {
                        Some(v) => v,
                        None => int_field_value(&arg)?,
                    };
                    put(&mut out, &mut cur, &int_bytes(v, size, end));
                } else {
                    let elems = split_field(&arg)?;
                    let n = field_count(&count, elems.len())?;
                    for (index, e) in elems[..n].iter().enumerate() {
                        let v = match held(ai - 1, Some(index)).wide {
                            Some(v) => v,
                            None => int_field_value(e)?,
                        };
                        put(&mut out, &mut cur, &int_bytes(v, size, end));
                    }
                }
            }
            b'f' | b'r' | b'R' | b'd' | b'q' | b'Q' => {
                let (size, end) = float_kind(ty);
                let arg = next_arg(args, &mut ai)?.text();
                if matches!(count, Count::None) {
                    // As for an integer field, the argument is one number.
                    let v = match held(ai - 1, None).double {
                        Some(v) => v,
                        None => float_field_value(&arg)?,
                    };
                    put(&mut out, &mut cur, &float_bytes(v, size, end));
                } else {
                    let elems = split_field(&arg)?;
                    let n = field_count(&count, elems.len())?;
                    for (index, e) in elems[..n].iter().enumerate() {
                        let v = match held(ai - 1, Some(index)).double {
                            Some(v) => v,
                            None => float_field_value(e)?,
                        };
                        put(&mut out, &mut cur, &float_bytes(v, size, end));
                    }
                }
            }
            b'x' => {
                let n = match count {
                    Count::Num(n) => n,
                    Count::Star | Count::None => 1,
                };
                put(&mut out, &mut cur, &alloc_field(n, 0)?);
            }
            b'X' => {
                let n = match count {
                    Count::Star => cur,
                    Count::Num(n) => n,
                    Count::None => 1,
                };
                cur = cur.saturating_sub(n);
            }
            b'@' => {
                let n = match count {
                    Count::Star => out.len(),
                    Count::Num(n) => n,
                    Count::None => 0,
                };
                if n > out.len() {
                    out.resize(n, 0);
                }
                cur = n;
            }
            _ => unreachable!("next_field refuses an unknown letter"),
        }
    }
    Ok(out)
}

/// An upper bound on the bytes [`format`] packs for `fmt` and `args`,
/// computed without packing anything: the widest write every field can make
/// plus the furthest absolute `@` position, saturating. A caller charges it
/// before [`format`] runs, so a count such as `x99999999999` is refused by a
/// budget rather than allocated. A counted numeric field's list has at most
/// one element per byte of its argument plus one.
#[must_use]
pub fn format_size_bound(fmt: &[u8], args: &[FormatArg<'_>]) -> u64 {
    let wide = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
    let mut next = args.iter().map(|arg| wide(arg.len()));
    let mut writes = 0u64;
    let mut furthest = 0u64;
    let mut i = 0usize;
    while i < fmt.len() {
        let ty = fmt[i];
        i += 1;
        if ty.is_ascii_whitespace() {
            continue;
        }
        let count = parse_count(fmt, &mut i);
        let span = |all: u64| match count {
            Count::Num(n) => wide(n),
            Count::Star => all,
            Count::None => 1,
        };
        let field = match ty {
            b'a' | b'A' => span(next.next().unwrap_or(0)),
            b'b' | b'B' => span(next.next().unwrap_or(0)).div_ceil(8),
            b'h' | b'H' => span(next.next().unwrap_or(0)).div_ceil(2),
            b'c' | b's' | b'S' | b't' | b'i' | b'I' | b'n' | b'w' | b'W' | b'm' => {
                span(next.next().unwrap_or(0).saturating_add(1))
                    .saturating_mul(wide(int_kind(ty).0))
            }
            b'f' | b'r' | b'R' | b'd' | b'q' | b'Q' => {
                span(next.next().unwrap_or(0).saturating_add(1))
                    .saturating_mul(wide(float_kind(ty).0))
            }
            b'x' => span(1),
            b'@' => {
                if let Count::Num(n) = count {
                    furthest = furthest.max(wide(n));
                }
                0
            }
            _ => 0,
        };
        writes = writes.saturating_add(field);
    }
    writes.saturating_add(furthest)
}

/// Split a numeric-field argument into list elements (the canonical Tcl list
/// message on a malformed value).
fn split_field(arg: &str) -> Result<Vec<Cow<'_, str>>, CmdError> {
    split_list(arg).map_err(|e| CmdError::new(e.message().to_string()))
}

/// Resolve a field's element count against the list length (erroring when the
/// list is too short for an explicit count).
fn field_count(count: &Count, available: usize) -> Result<usize, CmdError> {
    let n = match count {
        Count::Star => available,
        Count::Num(n) => *n,
        Count::None => 1,
    };
    if available < n {
        return Err(CmdError::new(
            "number of elements in list does not match count".to_string(),
        ));
    }
    Ok(n)
}

// scan (the unpack grammar)

/// Read `size` bytes as a sign-extended integer in `end` order.
#[allow(clippy::cast_possible_wrap)] // the unpacked bit pattern is the signed value
fn read_int(b: &[u8], size: usize, end: End) -> i64 {
    let mut buf = [0u8; 8];
    if matches!(end, End::Big) {
        for k in 0..size {
            buf[k] = b[size - 1 - k];
        }
    } else {
        buf[..size].copy_from_slice(&b[..size]);
    }
    let u = u64::from_le_bytes(buf);
    let bits = size * 8;
    if bits < 64 && (u >> (bits - 1)) & 1 == 1 {
        (u | (!0u64 << bits)) as i64
    } else {
        u as i64
    }
}

/// Read `size` bytes as an IEEE-754 float in `end` order.
fn read_float(b: &[u8], size: usize, end: End) -> f64 {
    let mut buf = [0u8; 8];
    if matches!(end, End::Big) {
        for k in 0..size {
            buf[k] = b[size - 1 - k];
        }
    } else {
        buf[..size].copy_from_slice(&b[..size]);
    }
    if size == 4 {
        f64::from(f32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]))
    } else {
        f64::from_le_bytes(buf)
    }
}

/// Unpack `n` bits from `data` into a binary-digit string.
fn unpack_bits(data: &[u8], n: usize, high_first: bool) -> Vec<u8> {
    let mut s = Vec::with_capacity(n);
    for k in 0..n {
        let byte = data.get(k / 8).copied().unwrap_or(0);
        let pos = k % 8;
        let bit = if high_first {
            (byte >> (7 - pos)) & 1
        } else {
            (byte >> pos) & 1
        };
        s.push(b'0' + bit);
    }
    s
}

/// Unpack `n` hex digits from `data`.
fn unpack_hex(data: &[u8], n: usize, high_first: bool) -> Vec<u8> {
    let mut s = Vec::with_capacity(n);
    for k in 0..n {
        let byte = data.get(k / 2).copied().unwrap_or(0);
        let nib = if (k % 2 == 0) == high_first {
            byte >> 4
        } else {
            byte & 0x0f
        };
        s.push(b"0123456789abcdef"[nib as usize]);
    }
    s
}

/// Join scanned values into a Tcl list (each is a number/string with no special
/// chars, so a space-join is a valid list).
fn join_list(vals: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for (k, v) in vals.iter().enumerate() {
        if k > 0 {
            out.push(b' ');
        }
        out.extend_from_slice(v);
    }
    out
}

/// `binary scan string formatString` — unpack `data` per the format string,
/// into at most `vars` values. Scanning stops when `data` is exhausted.
#[must_use]
pub fn scan(data: &[u8], fmt: &[u8], vars: usize) -> Scanned {
    let mut values = Vec::new();
    let error = scan_into(data, fmt, vars, &mut values).err();
    Scanned { values, error }
}

/// What [`scan`] read before it ended.
#[derive(Debug)]
pub struct Scanned {
    /// The values (each a byte string) for the successive `varName`s.
    pub values: Vec<Vec<u8>>,
    /// The failure that ended the scan. C has already set the variables the
    /// fields before it name.
    pub error: Option<CmdError>,
}

#[allow(clippy::cast_sign_loss)] // the unsigned-mask path reinterprets the value's bits
#[allow(clippy::too_many_lines)] // one match arm per Tcl field type — a flat dispatch reads best
fn scan_into(data: &[u8], fmt: &[u8], vars: usize, out: &mut Vec<Vec<u8>>) -> Result<(), CmdError> {
    let mut cur = 0usize;
    let mut i = 0usize;
    while let Some(field) = next_field(fmt, &mut i, true) {
        let Field {
            letter: ty,
            unsigned,
            count,
        } = field?;
        if !matches!(ty, b'x' | b'X' | b'@') && out.len() == vars {
            return Err(CmdError::new(
                "not enough arguments for all format specifiers",
            ));
        }
        match ty {
            b'a' | b'A' | b'C' => {
                let n = match count {
                    Count::Star => data.len().saturating_sub(cur),
                    Count::Num(n) => n,
                    Count::None => 1,
                };
                // `n` may be `usize::MAX` (a saturated out-of-range count), so
                // `cur + n` must be checked — an unchecked add panics in debug
                // and wraps in release (`1 + usize::MAX → 0`), turning the
                // bounds check into `0 > len` (false) and slicing `data[1..0]`.
                // Not enough bytes → stop, like any short read.
                let Some(end) = cur.checked_add(n).filter(|&e| e <= data.len()) else {
                    break;
                };
                let mut s = data[cur..end].to_vec();
                if ty == b'A' {
                    while matches!(s.last(), Some(b' ' | 0)) {
                        s.pop();
                    }
                }
                if ty == b'C' {
                    s.truncate(s.iter().position(|&b| b == 0).unwrap_or(s.len()));
                }
                cur = end;
                out.push(s);
            }
            b'b' | b'B' => {
                let n = match count {
                    Count::Star => data.len().saturating_sub(cur).saturating_mul(8),
                    Count::Num(n) => n,
                    Count::None => 1,
                };
                if cur + n.div_ceil(8) > data.len() {
                    break;
                }
                out.push(unpack_bits(&data[cur..], n, ty == b'B'));
                cur += n.div_ceil(8);
            }
            b'h' | b'H' => {
                let n = match count {
                    Count::Star => data.len().saturating_sub(cur).saturating_mul(2),
                    Count::Num(n) => n,
                    Count::None => 1,
                };
                if cur + n.div_ceil(2) > data.len() {
                    break;
                }
                out.push(unpack_hex(&data[cur..], n, ty == b'H'));
                cur += n.div_ceil(2);
            }
            b'c' | b's' | b'S' | b't' | b'i' | b'I' | b'n' | b'w' | b'W' | b'm' => {
                let (size, end) = int_kind(ty);
                let n = match count {
                    Count::Star => data.len().saturating_sub(cur) / size,
                    Count::Num(n) => n,
                    Count::None => 1,
                };
                // `n` comes from the format string and `parse_count` saturates it
                // to `usize::MAX`, so `n * size` (and the cursor add) can overflow
                // usize and wrap *below* the bounds check, sneaking past it (and
                // then `Vec::with_capacity(n)` would try to allocate `usize::MAX`).
                // Compute the field end with checked arithmetic; an overflow means
                // the field cannot fit in `data`, so stop scanning like the normal
                // out-of-data path does.
                let fits = n
                    .checked_mul(size)
                    .and_then(|bytes| cur.checked_add(bytes))
                    .is_some_and(|field_end| field_end <= data.len());
                if !fits {
                    break;
                }
                let mut numbers: Vec<Vec<u8>> = Vec::with_capacity(n);
                for k in 0..n {
                    let off = cur + k * size;
                    let v = read_int(&data[off..off + size], size, end);
                    if unsigned {
                        let mask: u64 = if size >= 8 {
                            u64::MAX
                        } else {
                            (1u64 << (size * 8)) - 1
                        };
                        numbers.push(((v as u64) & mask).to_string().into_bytes());
                    } else {
                        numbers.push(v.to_string().into_bytes());
                    }
                }
                cur += n * size;
                out.push(scan_field_result(&count, numbers));
            }
            b'f' | b'r' | b'R' | b'd' | b'q' | b'Q' => {
                let (size, end) = float_kind(ty);
                let n = match count {
                    Count::Star => data.len().saturating_sub(cur) / size,
                    Count::Num(n) => n,
                    Count::None => 1,
                };
                // As for the integer field above: a saturated `n` from the format
                // string makes `n * size` overflow usize and wrap past the bounds
                // check, so test "does the field fit" with checked arithmetic.
                let fits = n
                    .checked_mul(size)
                    .and_then(|bytes| cur.checked_add(bytes))
                    .is_some_and(|field_end| field_end <= data.len());
                if !fits {
                    break;
                }
                let mut numbers: Vec<Vec<u8>> = Vec::with_capacity(n);
                for k in 0..n {
                    let off = cur + k * size;
                    let v = read_float(&data[off..off + size], size, end);
                    numbers.push(tcl_syntax::number::print_double(v).into_bytes());
                }
                cur += n * size;
                out.push(scan_field_result(&count, numbers));
            }
            b'x' => {
                let n = match count {
                    Count::Star => data.len(),
                    Count::Num(n) => n,
                    Count::None => 1,
                };
                cur = cur.saturating_add(n).min(data.len());
            }
            b'X' => {
                let n = match count {
                    Count::Star => cur,
                    Count::Num(n) => n,
                    Count::None => 1,
                };
                cur = cur.saturating_sub(n);
            }
            b'@' => {
                let n = match count {
                    Count::Star => data.len(),
                    Count::Num(n) => n,
                    Count::None => 0,
                };
                cur = n.min(data.len());
            }
            _ => unreachable!("next_field refuses an unknown letter"),
        }
    }
    Ok(())
}

/// A scanned numeric field's stored value: the bare value for a countless field,
/// else the values as a Tcl list.
fn scan_field_result(count: &Count, vals: Vec<Vec<u8>>) -> Vec<u8> {
    if matches!(count, Count::None) {
        vals.into_iter().next().unwrap_or_default()
    } else {
        join_list(&vals)
    }
}

#[cfg(test)]
mod tests {

    // Measured on tclsh 8.4.20 and 8.5.19: these seven are `bad field
    // specifier` on 8.4 and accepted from 8.5, for both `binary format` and
    // `binary scan`. Every other field letter exists on both.
    #[test]
    fn specifier_min_version_matches_measured_releases() {
        for letter in b"tnmrRqQ" {
            assert_eq!(
                specifier_min_version(*letter),
                Some(tcl_dialect::TclVersion::V8_5),
                "{} should be 8.5+",
                char::from(*letter)
            );
        }
        for letter in b"aAbBhHcsSiIwWfdxX@" {
            assert_eq!(
                specifier_min_version(*letter),
                None,
                "{} exists on every release",
                char::from(*letter)
            );
        }
        // Every gated letter is a real field letter in the shared grammar.
        for letter in b"tnmrRqQ" {
            assert!(is_specifier(*letter), "{}", char::from(*letter));
        }
    }
    use super::*;

    fn bytes<'a>(args: &[&'a [u8]]) -> Vec<FormatArg<'a>> {
        args.iter().copied().map(FormatArg::Bytes).collect()
    }

    fn format(fmt: &[u8], args: &[&[u8]]) -> Result<Vec<u8>, CmdError> {
        super::format(fmt, &bytes(args))
    }

    fn format_size_bound(fmt: &[u8], args: &[&[u8]]) -> u64 {
        super::format_size_bound(fmt, &bytes(args))
    }

    /// Scan with enough variables for every field.
    fn read(data: &[u8], fmt: &[u8]) -> Vec<Vec<u8>> {
        let scanned = scan(data, fmt, usize::MAX);
        assert_eq!(scanned.error, None);
        scanned.values
    }

    #[test]
    fn shared_specifier_table_covers_q_and_q_and_release_gate() {
        let modern = specifiers(
            b"q Q su",
            signedness_available(
                tcl_dialect::DialectProfile::find("tcl8.6").expect("catalogue profile"),
            ),
        );
        assert_eq!(
            modern.iter().map(|s| s.letter).collect::<Vec<_>>(),
            vec![b'q', b'Q', b's']
        );
        assert_eq!(modern[2].modifier, Some(b'u'));

        let old = specifiers(
            b"su",
            signedness_available(
                tcl_dialect::DialectProfile::find("tcl8.4").expect("catalogue profile"),
            ),
        );
        assert_eq!(old[0].modifier, None);
    }

    // TIP 275 added only `u`. `s` is the short-integer field letter, so `ss`
    // is two 2-byte fields on every release — verified against tclsh 8.4.20,
    // 8.5.19, 8.6.18 and 9.0.4, all of which pack four bytes and scan back
    // two values.
    #[test]
    fn short_specifier_is_a_field_not_a_modifier() {
        let fields = specifiers(b"ss", true);
        assert_eq!(
            fields.iter().map(|f| f.letter).collect::<Vec<_>>(),
            vec![b's', b's']
        );
        assert!(fields.iter().all(|f| f.modifier.is_none()));
        assert_eq!(fields[1].end, 2);
        // Two 2-byte fields — the runtime packer agrees with the grammar view.
        let packed = format(b"ss", &[b"1".as_slice(), b"2".as_slice()]).expect("ss packs");
        assert_eq!(packed.len(), 4);
    }

    // `GetFormatSpec` in tclBinary.c consumes a `u` after the command
    // character without consulting the type, so `au` is one field on 8.5+ —
    // and `binary format au 1` is a `bad field specifier "u"` error on 8.4.
    #[test]
    fn unsigned_suffix_follows_any_field_letter() {
        let fields = specifiers(b"au", true);
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].letter, b'a');
        assert_eq!(fields[0].modifier, Some(b'u'));
        assert_eq!(fields[0].end, 2);
        // Gated off, the `u` is ordinary text and the field ends at the letter.
        let old = specifiers(b"au", false);
        assert_eq!(old.len(), 1);
        assert_eq!(old[0].modifier, None);
        assert_eq!(old[0].end, 1);
    }

    #[test]
    fn scan_a_field_with_huge_count_does_not_panic() {
        // An out-of-range count saturates to usize::MAX; the
        // `a`/`A` bounds check must not overflow `cur + n` (debug panic / release
        // wrap → OOB slice). `@1` advances cur to 1 first to exercise the add.
        let r = read(b"xy", b"@1 a99999999999999999999999");
        // Not enough bytes for the huge field → the variable is unset (no
        // element scanned).
        assert!(r.is_empty(), "huge field should scan nothing: {r:?}");
        // A normal `a` field still works.
        assert_eq!(read(b"xy", b"a2"), vec![b"xy".to_vec()]);
    }

    #[test]
    fn format_a_field_with_huge_count_errors_not_panics() {
        // A huge field width must be a catchable CmdError, not a
        // process-aborting "capacity overflow".
        let err = format(b"a99999999999999999999999", &[b"x"]).unwrap_err();
        assert!(err.to_string().contains("too large"), "{err}");
        // The `x` (null pad) path is guarded too.
        assert!(format(b"x99999999999999999999999", &[]).is_err());
        // A normal field still formats.
        assert_eq!(format(b"a3", &[b"hi"]).unwrap(), b"hi\0");
    }

    /// The size bound covers every packed output and saturates on a count
    /// no allocation could hold.
    #[test]
    fn format_size_bound_covers_the_packed_output() {
        let cases: &[(&[u8], &[&[u8]])] = &[
            (b"H*", &[b"414243444546"]),
            (b"a3 c", &[b"foo", b"65"]),
            (b"A5", &[b"ab"]),
            (b"b*", &[b"10100000101"]),
            (b"h3", &[b"abc"]),
            (b"s*", &[b"1 2 3"]),
            (b"c2 d*", &[b"1 2 3", b"1.5 2"]),
            (b"x3 X c @10 c", &[b"1", b"2"]),
            (b"c @* c", &[b"1", b"2"]),
            (b"w", &[b"-1"]),
            (b"", &[]),
        ];
        for (fmt, args) in cases {
            let packed = format(fmt, args).expect("a valid format");
            let bound = format_size_bound(fmt, args);
            assert!(
                u64::try_from(packed.len()).unwrap() <= bound,
                "{}: {} packed past the bound {bound}",
                String::from_utf8_lossy(fmt),
                packed.len()
            );
        }
        assert_eq!(
            format_size_bound(b"x99999999999999999999999", &[]),
            u64::MAX
        );
        assert_eq!(format_size_bound(b"a2 a*", &[b"xyz", b"hello"]), 7);
    }

    #[test]
    fn hex_round_trips() {
        assert_eq!(hex_encode(b"\x00\xff\x10"), "00ff10");
        assert_eq!(hex_decode(b"00ff10", true).unwrap(), b"\x00\xff\x10");
        assert_eq!(hex_decode(b"00 ff\n10", false).unwrap(), b"\x00\xff\x10");
        assert_eq!(hex_decode(b"00 ff", true), Err(DecodeError::Invalid(2)));
        assert_eq!(hex_decode(b"00g0", false), Err(DecodeError::Invalid(2)));
    }

    #[test]
    fn base64_round_trips() {
        for (bytes, text) in [(&b"Man"[..], "TWFu"), (b"Ma", "TWE="), (b"M", "TQ==")] {
            assert_eq!(base64_encode(bytes, 0, "\n"), text);
            assert_eq!(base64_decode(text.as_bytes(), true).unwrap(), bytes);
        }
        assert_eq!(base64_encode(b"Manny", 4, "\n"), "TWFu\nbnk=");
    }

    #[test]
    fn base64_reads_the_end_as_padding() {
        assert_eq!(base64_decode(b"TWE", true).unwrap(), b"Ma");
        assert_eq!(base64_decode(b"T", false).unwrap(), b"");
        assert_eq!(base64_decode(b"T", true), Err(DecodeError::Invalid(0)));
        assert_eq!(base64_decode(b"TW!Fu", false).unwrap(), b"Man");
        assert_eq!(base64_decode(b"TW!u", true), Err(DecodeError::Invalid(2)));
        assert_eq!(base64_decode(b"TQ==\n", true), Err(DecodeError::Invalid(3)));
    }

    #[test]
    fn uu_round_trips() {
        for bytes in [&b"Cat"[..], b"", b"\0", b"\0\0", b"four", &[0xA5; 100]] {
            let text = uu_encode(bytes, 61, "\n");
            assert_eq!(uu_decode(text.as_bytes(), false).unwrap(), bytes);
        }
        assert_eq!(uu_encode(b"\0", 61, ""), "!``");
        assert_eq!(uu_decode(b"#0V%T", true).unwrap(), b"Cat");
        assert_eq!(uu_decode(b"#0V\n", true), Err(DecodeError::Short));
        assert_eq!(uu_decode(b"#0V%Tz", false), Err(DecodeError::Invalid(5)));
    }

    #[test]
    fn format_scan_round_trip() {
        // `a3 c`: pack "foo" + a one-byte int 65 → "fooA"; scan reverses it.
        let packed = format(b"a3 c", &[b"foo", b"65"]).unwrap();
        assert_eq!(packed, b"fooA");
        assert_eq!(
            read(b"fooA", b"a3 c"),
            vec![b"foo".to_vec(), b"65".to_vec()]
        );
        // hex field round-trips.
        assert_eq!(format(b"H2", &[b"4d"]).unwrap(), vec![0x4d]);
        assert_eq!(read(&[0x4d], b"H2"), vec![b"4d".to_vec()]);
        // big-endian 16-bit (258 = 0x0102) and a `*` list count.
        assert_eq!(format(b"S", &[b"258"]).unwrap(), vec![0x01, 0x02]);
        assert_eq!(format(b"s*", &[b"1 2 3"]).unwrap(), vec![1, 0, 2, 0, 3, 0]);
        // errors: too few arguments, and a bad field specifier.
        assert!(format(b"c", &[]).is_err());
        assert!(format(b"Z", &[]).is_err());
        // scan stops when data runs out (returns the values it managed).
        assert_eq!(read(b"ab", b"c c c").len(), 2);
    }

    #[test]
    fn scan_huge_field_count_does_not_overflow() {
        // A field count from the format string is saturated to `usize::MAX`
        // by `parse_count`, so `n * size` must not overflow usize and wrap
        // *under* the bounds check (which would sneak past it, then try to
        // allocate `usize::MAX`). It must instead stop scanning, exactly
        // like the normal out-of-data path.
        // Both an integer field (`w`, size 8) and a float field (`d`, size 8):
        let huge = b"w99999999999999999999"; // count saturates to usize::MAX
        assert!(read(b"only-eight-bytes", huge).is_empty());
        let huge_f = b"d99999999999999999999";
        assert!(read(b"only-eight-bytes", huge_f).is_empty());
        // A field that *does* fit still scans (regression guard).
        assert_eq!(read(&[0x01, 0x02], b"s1"), vec![b"513".to_vec()]);
    }
}

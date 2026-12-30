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

//! Tcl `scan` conversion-specifier grammar — the shared spec parser.
//!
//! The companion to [`crate::format`]: where that parses a `format` (printf)
//! conversion, this parses one `scan` (scanf) conversion
//! (`%[*][n$][width][size]verb`) into a structured [`ScanConversion`] — the
//! parsed item every consumer builds on, rather than each re-scanning the
//! string: the runtime matcher (`tcl_cmd_core::scan`), its up-front validator,
//! and the LSP/compiler's inline-`scan` const-folder (`tcl-registry`). Matching
//! and folding are value-/dialect-specific and stay with each consumer; this is
//! the one place the *grammar* lives (reference Tcl 9.0 `Tcl_ScanObjCmd` /
//! `ValidateFormat`, `tmp/tcl9.0.4/generic/tclScan.c`).
//!
//! [`parse_conversion`] both parses and validates a single specifier (rejecting
//! a width on `%c`, a size modifier on `%c`/`%n`/`%s`/`%[`, an unterminated
//! `%[`, and an unknown verb); the cross-specifier rules (mixing `%`/`%n$`,
//! the `%n$` index range, and the variable/specifier count) depend on the call
//! and stay with the runtime.

use tcl_dialect::TclVersion;

/// A C size modifier on a scan conversion. It bounds the
/// value an integer conversion returns, and a "longer"/"big" modifier on
/// `%c`/`%n`/`%s`/`%[` is an *error*.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeModifier {
    /// `h` — short. (No effect, and never an error.)
    Short,
    /// `l` / `j` / `q` / `z` / `t` — "longer".
    Long,
    /// `ll` / `L` — "big" (bignum).
    Big,
}

impl SizeModifier {
    /// Whether this modifier is a "longer"/"big" form — the kind that is invalid
    /// on `%c`/`%n`/`%s`/`%[` (C's `SCAN_LONGER | SCAN_BIG`).
    #[must_use]
    pub fn is_wide(self) -> bool {
        matches!(self, SizeModifier::Long | SizeModifier::Big)
    }
}

/// A `%[...]` character set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharSet {
    /// `^` — match characters *not* in the set.
    pub negated: bool,
    /// Literal members (a leading `]`, after the optional `^`, is one of these).
    pub members: Vec<char>,
    /// Inclusive ranges `a-z`.
    pub ranges: Vec<(char, char)>,
}

impl CharSet {
    /// Whether `c` is a member (before applying [`negated`](Self::negated)).
    #[must_use]
    pub fn contains(&self, c: char) -> bool {
        self.contains_codepoint(u32::from(c))
    }

    /// Whether a Tcl code point, including a lone surrogate, is a member.
    fn contains_codepoint(&self, point: u32) -> bool {
        self.members.iter().any(|&c| u32::from(c) == point)
            || self
                .ranges
                .iter()
                .any(|&(a, b)| (u32::from(a.min(b))..=u32::from(a.max(b))).contains(&point))
    }

    /// Whether `c` matches the set, accounting for `^` negation.
    #[must_use]
    pub fn matches(&self, c: char) -> bool {
        self.matches_codepoint(u32::from(c))
    }

    /// Match a Tcl code point, accounting for `^` negation.
    #[must_use]
    pub fn matches_codepoint(&self, point: u32) -> bool {
        self.contains_codepoint(point) != self.negated
    }
}

/// One parsed `scan` conversion specifier (`%[*][n$][width][size]verb`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanConversion {
    /// `*` — match but suppress assignment.
    pub suppress: bool,
    /// `n$` — the 1-based XPG positional argument index (as written).
    pub xpg_index: Option<u32>,
    /// Field width, if present (`0` is kept as written).
    pub width: Option<usize>,
    /// Size modifier.
    pub size: Option<SizeModifier>,
    /// The conversion verb (`d`/`s`/`x`/`c`/`[`/`n`/`%`/…). `%` denotes the `%%`
    /// literal-percent conversion.
    pub verb: char,
    /// For `%[...]`, the parsed character set.
    pub charset: Option<CharSet>,
}

/// Why a single scan conversion specifier is invalid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanSpecError {
    /// A `%[...]` set was not terminated by `]`.
    UnmatchedBracket,
    /// `%c` was given a field width.
    WidthOnChar,
    /// A "longer"/"big" size modifier on `%c`/`%n`/`%s`/`%[` (carries the verb).
    SizeModifier(char),
    /// The 8.4 spelling of [`Self::SizeModifier`].
    LongModifier(char),
    /// `%llu` in 8.5 and 8.6.
    UnsignedBig,
    /// A field width past what 9.0 and later hold (carries it).
    WidthLimit(u64),
    /// An unrecognised conversion character (carries it; `'\0'` at end of input).
    BadConversion(char),
}

impl ScanSpecError {
    /// The Tcl diagnostic message for this error (matching `tclScan.c`), shared
    /// by every consumer so the runtime and the LSP agree verbatim.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            ScanSpecError::UnmatchedBracket => "unmatched [ in format string".to_string(),
            ScanSpecError::WidthOnChar => {
                "field width may not be specified in %c conversion".to_string()
            }
            ScanSpecError::SizeModifier(v) => {
                format!("field size modifier may not be specified in %{v} conversion")
            }
            ScanSpecError::LongModifier(v) => {
                format!("'l' modifier may not be specified in %{v} conversion")
            }
            ScanSpecError::UnsignedBig => "unsigned bignum scans are invalid".to_string(),
            ScanSpecError::WidthLimit(width) => format!(
                "specified field width {width} exceeds limit {}.",
                MAX_WIDTH - 1
            ),
            ScanSpecError::BadConversion(c) => {
                format!("bad scan conversion character \"{c}\"")
            }
        }
    }

    /// The last word of the `TCL FORMAT` error code this error leaves.
    #[must_use]
    pub const fn error_code(&self) -> &'static str {
        match self {
            Self::UnmatchedBracket => "BRACKET",
            Self::WidthOnChar => "BADWIDTH",
            Self::SizeModifier(_) | Self::LongModifier(_) => "BADSIZE",
            Self::UnsignedBig => "BADUNSIGNED",
            Self::WidthLimit(_) => "WIDTHLIMIT",
            Self::BadConversion(_) => "BADTYPE",
        }
    }
}

/// `TCL_SIZE_MAX` of a 64-bit build.
const MAX_WIDTH: u64 = i64::MAX as u64;

/// What a conversion assigns to: the part of a specifier before its width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanTarget {
    /// `*` — nothing.
    Suppressed,
    /// `n$` — the 1-based position written, saturated.
    Position(u32),
    /// The next one in order.
    Next,
}

/// Read the `*` or `n$` of a specifier, starting just past the `%`.
pub fn parse_target(fmt: &[char], i: &mut usize) -> ScanTarget {
    if fmt.get(*i) == Some(&'*') {
        *i += 1;
        return ScanTarget::Suppressed;
    }
    // A digit run is a position only when a `$` follows; otherwise it is the
    // width, left in place.
    let (value, end) = decimal(fmt, *i);
    if end > *i && fmt.get(end) == Some(&'$') {
        *i = end + 1;
        return ScanTarget::Position(u32::try_from(value).unwrap_or(u32::MAX));
    }
    ScanTarget::Next
}

/// [`parse_conversion_for`] under the newest release's grammar.
///
/// # Errors
/// As [`parse_conversion_for`].
pub fn parse_conversion(fmt: &[char], i: &mut usize) -> Result<ScanConversion, ScanSpecError> {
    parse_conversion_for(fmt, i, TclVersion::V9_1)
}

/// Read a size modifier. `hh` is not one: a second `h` falls to the verb.
fn parse_size(fmt: &[char], i: &mut usize, release: TclVersion) -> Option<SizeModifier> {
    let peek = |k: usize| fmt.get(k).copied().unwrap_or('\0');
    match peek(*i) {
        'z' | 't' | 'j' | 'q' if release >= TclVersion::V9_0 => {
            *i += 1;
            Some(SizeModifier::Long)
        }
        'L' => {
            *i += 1;
            Some(if release >= TclVersion::V9_0 {
                SizeModifier::Big
            } else {
                SizeModifier::Long
            })
        }
        'l' => {
            *i += 1;
            if peek(*i) == 'l' && release >= TclVersion::V8_5 {
                *i += 1;
                Some(SizeModifier::Big)
            } else {
                Some(SizeModifier::Long)
            }
        }
        'h' => {
            *i += 1;
            Some(SizeModifier::Short)
        }
        _ => None,
    }
}

/// Parse one conversion specifier as `release` reads it, starting just past
/// the `%` and advancing `i` past the whole specifier (verb and, for `%[`, the
/// closing `]`). The `%%` literal-percent conversion parses to `verb == '%'`.
///
/// # Errors
/// Returns a [`ScanSpecError`] for a width on `%c`, a wide size modifier on
/// `%c`/`%n`/`%s`/`%[`, an unterminated `%[`, or an unknown verb.
pub fn parse_conversion_for(
    fmt: &[char],
    i: &mut usize,
    release: TclVersion,
) -> Result<ScanConversion, ScanSpecError> {
    let flen = fmt.len();
    let peek = |k: usize| if k < flen { fmt[k] } else { '\0' };

    // `%%` — a literal percent (no flags/width/size).
    if peek(*i) == '%' {
        *i += 1;
        return Ok(ScanConversion {
            suppress: false,
            xpg_index: None,
            width: None,
            size: None,
            verb: '%',
            charset: None,
        });
    }

    let target = parse_target(fmt, i);

    // Width.
    let width = if peek(*i).is_ascii_digit() {
        let (val, end) = decimal(fmt, *i);
        *i = end;
        if release >= TclVersion::V9_0 && val >= MAX_WIDTH {
            return Err(ScanSpecError::WidthLimit(val));
        }
        Some(usize::try_from(val).unwrap_or(usize::MAX))
    } else {
        None
    };

    let size = parse_size(fmt, i, release);
    let wide = size.is_some_and(SizeModifier::is_wide);

    let verb = peek(*i);
    let conv = |charset| ScanConversion {
        suppress: target == ScanTarget::Suppressed,
        xpg_index: match target {
            ScanTarget::Position(position) => Some(position),
            ScanTarget::Suppressed | ScanTarget::Next => None,
        },
        width,
        size,
        verb,
        charset,
    };
    let sized = |verb| {
        if release >= TclVersion::V8_5 {
            ScanSpecError::SizeModifier(verb)
        } else {
            ScanSpecError::LongModifier(verb)
        }
    };
    match verb {
        'E' | 'G' | 'X' if release < TclVersion::V8_5 => Err(ScanSpecError::BadConversion(verb)),
        'b' if release < TclVersion::V8_6 => Err(ScanSpecError::BadConversion(verb)),
        'u' if release < TclVersion::V9_0 && size == Some(SizeModifier::Big) => {
            Err(ScanSpecError::UnsignedBig)
        }
        'c' => {
            if width.is_some() {
                return Err(ScanSpecError::WidthOnChar);
            }
            if wide {
                return Err(sized('c'));
            }
            *i += 1;
            Ok(conv(None))
        }
        'n' | 's' => {
            if wide {
                return Err(sized(verb));
            }
            *i += 1;
            Ok(conv(None))
        }
        'd' | 'e' | 'E' | 'f' | 'g' | 'G' | 'i' | 'o' | 'x' | 'X' | 'b' | 'u' => {
            *i += 1;
            Ok(conv(None))
        }
        '[' => {
            if wide {
                return Err(sized('['));
            }
            *i += 1; // past `[`
            let charset = parse_charset(fmt, i)?;
            Ok(conv(Some(charset)))
        }
        other => Err(ScanSpecError::BadConversion(other)),
    }
}

/// Parse a `%[...]` set body, with `i` just past the `[`, advancing past the
/// closing `]`. A `]` immediately after `[` (or `[^`) is a literal member.
fn parse_charset(fmt: &[char], i: &mut usize) -> Result<CharSet, ScanSpecError> {
    let flen = fmt.len();
    let mut negated = false;
    if *i < flen && fmt[*i] == '^' {
        negated = true;
        *i += 1;
    }
    let mut members = Vec::new();
    let mut ranges = Vec::new();
    let mut first = true;
    loop {
        if *i >= flen {
            return Err(ScanSpecError::UnmatchedBracket);
        }
        let c = fmt[*i];
        if c == ']' && !first {
            *i += 1;
            return Ok(CharSet {
                negated,
                members,
                ranges,
            });
        }
        first = false;
        // A range `a-z`, but not a trailing `-` or a `-]`.
        if *i + 2 < flen && fmt[*i + 1] == '-' && fmt[*i + 2] != ']' {
            ranges.push((c, fmt[*i + 2]));
            *i += 3;
        } else {
            members.push(c);
            *i += 1;
        }
    }
}

/// Parse a run of decimal digits starting at `start`, returning `(value,
/// end_index)`. Saturates rather than overflowing (a field this large is
/// rejected elsewhere).
fn decimal(fmt: &[char], start: usize) -> (u64, usize) {
    let mut j = start;
    let mut val: u64 = 0;
    while j < fmt.len() && fmt[j].is_ascii_digit() {
        val = val
            .saturating_mul(10)
            .saturating_add(u64::from(fmt[j].to_digit(10).unwrap()));
        j += 1;
    }
    (val, j)
}
/// Scan a `scan` %-string for version-gated conversions — the §6
/// argument-DSL rung. Modelled (evidence-bounded): `%b` (binary), added
/// in Tcl 8.6. Returns `(char_offset, feature, min)` per use; the caller
/// compares against the dialect's effective Tcl version. Unparseable
/// conversions contribute nothing.
#[must_use]
pub fn version_gated_uses(fmt: &str) -> Vec<(usize, &'static str, TclVersion)> {
    let chars: Vec<char> = fmt.chars().collect();
    let mut uses = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '%' {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        if chars.get(i) == Some(&'%') {
            i += 1;
            continue;
        }
        let Ok(conv) = parse_conversion(&chars, &mut i) else {
            i = start + 1;
            continue;
        };
        if conv.verb == 'b' {
            uses.push((start, "%b binary conversion", TclVersion::V8_6));
        }
    }
    uses
}

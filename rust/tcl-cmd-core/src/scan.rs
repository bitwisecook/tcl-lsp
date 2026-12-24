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
//! (int/double/string), the conversion count, and whether EOF preceded any
//! conversion. It names no value model and no interp, so each runtime keeps a
//! thin `scan` adapter that reads argv, calls [`scan_match`], then either
//! assigns the values to `varName`s (returning the count, `-1` on EOF before
//! any conversion) or, with no vars, collects them into a list (*inline* mode).
//!
//! Conversions: `%d`/`%i`/`%u`/`%o`/`%x`/`%X`/`%b`/`%c`/`%s`/`%e`/`%E`/`%f`/
//! `%g`/`%G`/`%[...]`/`%n`/`%%`, with `*` (suppress), a field width, and
//! ignored size modifiers (`h`/`l`/`L`/…). The uppercase spellings are real
//! and case-equivalent to their lowercase twins, not dead arms — tclsh8.6.18
//! and tclsh9.0.4 both answer `scan 42 %X v` with `1` and `v` `66`, and
//! `scan 42 %E v` / `scan 42 %G v` with `42.0` (#2077). Uppercase is not a
//! blanket rule in either command, though: neither `scan` nor `format`
//! accepts `%F` (`format %F 1.5` → `bad field specifier "F"`). Operates on Unicode code points (so `%c` and widths count
//! characters). The specifier *grammar* is shared
//! ([`tcl_syntax::scan::parse_conversion`]); this module is the matcher and the
//! cross-specifier validator that build on it.

use tcl_dialect::CharacterClass;
use tcl_syntax::backslash::runtime_characters;
use tcl_syntax::scan::{CharSet, ScanConversion, parse_conversion};
use tcl_syntax::text::TclText;

/// One scanned value, typed so each runtime builds its natural object
/// (`%d`/`%x`/…→int, `%e`/`%f`/`%g`→double, `%s`/`%[`→string, `%c`→the code
/// point as an int, `%n`→the count consumed).
#[derive(Debug, Clone, PartialEq)]
pub enum Scanned {
    /// An integer conversion (`%d`/`%i`/`%u`/`%o`/`%x`/`%b`/`%c`/`%n`).
    Int(i64),
    /// A floating-point conversion (`%e`/`%f`/`%g`).
    Double(f64),
    /// A string conversion (`%s`/`%[...]`).
    Str(TclText),
}

/// The result of matching a format against an input.
pub struct ScanOutcome {
    /// Per non-suppressed conversion, in order: the value, or `None` if the
    /// conversion failed (inline callers pad a failure with an empty string).
    pub values: Vec<Option<Scanned>>,
    /// Successful conversions, a suppressed one and every `%n` included —
    /// C's `nconversions` (`tclScan.c`), which decides the underflow: only
    /// an input that ran out before any of them returns `-1`. The
    /// variable-mode count is the conversions assigned, the leading
    /// non-`None` [`Self::values`].
    pub nconv: usize,
    /// Whether the input reached EOF before any conversion matched (variable
    /// mode then returns `-1`).
    pub eof_before_conv: bool,
}

/// Validate a scan `fmt` the way C's `ValidateFormat` (`tclScan.c`) does, before
/// any matching: `num_vars` is the count of `varName` arguments (`0` for the
/// inline form). On success returns the number of variables the format requires;
/// on failure the diagnostic message (the runtime turns it into an error).
///
/// This catches the malformed-format cases (scan-3.x / scan-8.x): mixing `%` and
/// `%n$`, an out-of-range / duplicated `%n$` index, a width on `%c`, an
/// unterminated `%[`, a bad conversion character, and a variable/specifier count
/// mismatch.
pub fn validate_format(fmt: &[char], num_vars: usize) -> Result<usize, String> {
    let mut nassign: Vec<u32> = vec![0; num_vars];
    let mut got_xpg = false;
    let mut got_sequential = false;
    let mut obj_index: usize = 0;
    let mut xpg_size: usize = 0;

    let mixed = || "cannot mix \"%\" and \"%n$\" conversion specifiers".to_string();
    // `got_xpg` distinguishes the XPG index error from the plain count mismatch.
    let bad_index = |xpg: bool| {
        if xpg {
            "\"%n$\" argument index out of range".to_string()
        } else {
            "different numbers of variable names and field specifiers".to_string()
        }
    };

    let mut fi = 0;
    while fi < fmt.len() {
        if fmt[fi] != '%' {
            fi += 1;
            continue;
        }
        fi += 1;
        // Per-specifier grammar + validation (width on `%c`, bad verb, an
        // unterminated `%[`, …) is the shared parser's job.
        let conv = parse_conversion(fmt, &mut fi).map_err(|e| e.message())?;
        if conv.verb == '%' {
            continue;
        }

        // Cross-specifier rules: `%` and `%n$` cannot be mixed, and an XPG index
        // is bounded by the variable count (or grows the inline total).
        if let Some(idx) = conv.xpg_index {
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
        } else {
            got_sequential = true;
            if got_xpg {
                return Err(mixed());
            }
        }

        if !conv.suppress {
            if num_vars != 0 && obj_index >= num_vars {
                return Err(bad_index(got_xpg));
            }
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
            return Err(
                "variable is assigned by multiple \"%n$\" conversion specifiers".to_string(),
            );
        } else if xpg_size == 0 && cnt == 0 {
            return Err("variable is not assigned by any conversion specifiers".to_string());
        }
    }
    Ok(total)
}

/// Match `fmt` against `input` (both code-point slices), producing the scanned
/// values. Pure: no value model, no interp.
#[must_use]
pub fn scan_match(input: &[char], fmt: &[char]) -> ScanOutcome {
    match_input(input, None, fmt)
}

/// Match a runtime string without losing isolated surrogate code points.
#[must_use]
pub fn scan_text(
    text: &TclText,
    fmt: &[char],
    model: tcl_dialect::StringCharacterModel,
) -> ScanOutcome {
    let points: Vec<u32> = if model == tcl_dialect::StringCharacterModel::BmpCharsElseUtf8Bytes {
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
    match_input(&chars, Some((&points, &offsets)), fmt)
}

fn match_input(input: &[char], exact: Option<(&[u32], &[usize])>, fmt: &[char]) -> ScanOutcome {
    let points = exact.map(|(points, _)| points);
    let mut ii = 0; // input cursor (chars)
    let mut fi = 0; // format cursor (chars)
    let mut values: Vec<Option<Scanned>> = Vec::new();
    let mut nconv = 0; // C's `nconversions`: every success, `%n` included
    let mut eof_before_conv = false;

    while fi < fmt.len() {
        let fc = fmt[fi];
        if is_space(fc) {
            while ii < input.len() && is_space(input[ii]) {
                ii += 1;
            }
            fi += 1;
            continue;
        }
        if fc != '%' {
            if ii < input.len() && points.map_or(u32::from(input[ii]), |p| p[ii]) == u32::from(fc) {
                ii += 1;
                fi += 1;
                continue;
            }
            // Running out of input (rather than a wrong char) before any
            // conversion is an underflow → -1 (scan-4.15).
            if ii >= input.len() && nconv == 0 {
                eof_before_conv = true;
            }
            break; // literal mismatch
        }
        // A conversion specifier — parsed through the shared grammar (the
        // runtime rejects malformed formats before matching, so a parse error
        // here just stops the scan).
        fi += 1;
        let mut ci = fi;
        let Ok(conv) = parse_conversion(fmt, &mut ci) else {
            break;
        };
        fi = ci;

        // `%%` matches a literal `%`.
        if conv.verb == '%' {
            if ii < input.len() && input[ii] == '%' {
                ii += 1;
                continue;
            }
            break;
        }
        // `%n` reports the runtime string bytes consumed so far. It consumes no input,
        // and counts as a conversion whether or not it is suppressed, as C's
        // `nconversions++` does: `scan {} %n%d n a` is 1 and `scan {} %*n%d
        // a` is 0, never the underflow's -1 (tclsh 8.4 to 9.1).
        if conv.verb == 'n' {
            if !conv.suppress {
                values.push(Some(Scanned::Int(
                    i64::try_from(exact.map_or(ii, |(_, offsets)| offsets[ii])).unwrap_or(i64::MAX),
                )));
            }
            nconv += 1;
            continue;
        }

        // Most conversions skip leading whitespace; `%c` and `%[` do not.
        if !matches!(conv.verb, 'c' | '[') {
            while ii < input.len() && is_space(input[ii]) {
                ii += 1;
            }
        }
        if ii >= input.len() && nconv == 0 {
            eof_before_conv = true;
        }

        if let Some(v) = scan_one(input, points, &mut ii, &conv) {
            // A suppressed success counts too: `scan 5 %*d%d a` is 0, not -1.
            if !conv.suppress {
                values.push(Some(v));
            }
            nconv += 1;
        } else {
            // Conversion failed: stop. A numeric conversion that consumed only a
            // leading sign / `0x` before EOF is an underflow (-1), unlike a stop
            // on a non-matching character (scan-4.44/4.55).
            if nconv == 0 && numeric_underflow(input, ii, conv.verb) {
                eof_before_conv = true;
            }
            // Inline mode keeps a hole.
            if !conv.suppress {
                values.push(None);
            }
            break;
        }
    }

    ScanOutcome {
        values,
        nconv,
        eof_before_conv,
    }
}

/// Scan one field for the parsed `conv`, advancing `ii`. Returns the typed
/// value, or `None` if nothing valid was read.
fn scan_one(
    input: &[char],
    points: Option<&[u32]>,
    ii: &mut usize,
    conv: &ScanConversion,
) -> Option<Scanned> {
    // A width of 0 means "no limit" (`%0s` reads the whole word, scan-4.21/4.25).
    let width = conv.width.filter(|&w| w != 0).unwrap_or(usize::MAX);
    match conv.verb {
        'c' => {
            // One character → its code point. (No width, no whitespace skip.)
            if *ii >= input.len() {
                return None;
            }
            let cp = i64::from(points.map_or(u32::from(input[*ii]), |p| p[*ii]));
            *ii += 1;
            Some(Scanned::Int(cp))
        }
        'd' | 'u' => scan_int(input, ii, width, 10),
        'i' => scan_int_auto(input, ii, width),
        'o' => scan_int(input, ii, width, 8),
        'x' | 'X' => scan_int(input, ii, width, 16),
        'b' => scan_int(input, ii, width, 2),
        's' => {
            let start = *ii;
            let mut n = 0;
            while *ii < input.len() && !is_space(input[*ii]) && n < width {
                *ii += 1;
                n += 1;
            }
            if *ii == start {
                return None;
            }
            Some(scanned_text(input, points, start..*ii))
        }
        'e' | 'E' | 'f' | 'g' | 'G' => scan_float(input, ii, width),
        '[' => scan_set(input, points, ii, width, conv.charset.as_ref()?),
        _ => None, // unknown conversion
    }
}

/// Whether a *failed* numeric conversion at `start` ran out of input — it
/// consumed only a leading sign (and, for `%x`/`%i`, a `0x` prefix) before EOF.
/// This is C's underflow (which yields -1), as opposed to stopping on a present
/// non-matching character (which yields the conversion count).
fn numeric_underflow(input: &[char], start: usize, verb: char) -> bool {
    if !matches!(
        verb,
        'd' | 'i' | 'o' | 'x' | 'X' | 'b' | 'u' | 'e' | 'E' | 'f' | 'g' | 'G'
    ) {
        return false;
    }
    let mut k = start;
    if matches!(input.get(k), Some('+' | '-')) {
        k += 1;
    }
    if matches!(verb, 'x' | 'X' | 'i')
        && input.get(k) == Some(&'0')
        && matches!(input.get(k + 1), Some('x' | 'X'))
    {
        k += 2;
    }
    k >= input.len()
}

/// `%d`/`%o`/`%x`/`%b`/`%u`: an optionally-signed integer in `radix`. Every
/// conversion reads a leading sign (C's `scanf` does, even for `%x`/`%o`/`%u`).
fn scan_int(input: &[char], ii: &mut usize, width: usize, radix: u32) -> Option<Scanned> {
    let start = *ii;
    let mut s = String::new();
    let mut n = 0;
    if *ii < input.len() && (input[*ii] == '+' || input[*ii] == '-') {
        s.push(input[*ii]);
        *ii += 1;
        n += 1;
    }
    // Allow a `0x`/`0b` prefix for hex/binary.
    if (radix == 16 || radix == 2) && *ii + 1 < input.len() && input[*ii] == '0' {
        let p = input[*ii + 1].to_ascii_lowercase();
        if (radix == 16 && p == 'x') || (radix == 2 && p == 'b') {
            *ii += 2;
            n += 2;
        }
    }
    let digits_start = *ii;
    while *ii < input.len() && n < width && input[*ii].is_digit(radix) {
        s.push(input[*ii]);
        *ii += 1;
        n += 1;
    }
    if *ii == digits_start {
        *ii = start;
        return None;
    }
    let val = i64::from_str_radix(&s, radix).ok()?;
    Some(Scanned::Int(val))
}

/// `%i`: an integer with C base-0 detection — `0x`/`0X` (when a hex digit
/// follows) is hex, a leading `0` is octal, else decimal. `0b` is *not*
/// recognised by scan's `%i` (scan-4.41), and a `0x` with no hex digit folds
/// back to the `0` (scan-4.45).
fn scan_int_auto(input: &[char], ii: &mut usize, width: usize) -> Option<Scanned> {
    let save = *ii;
    let mut sign = 1i64;
    let mut n = 0;
    if *ii < input.len() && (input[*ii] == '+' || input[*ii] == '-') {
        if input[*ii] == '-' {
            sign = -1;
        }
        *ii += 1;
        n += 1;
    }
    let radix = if input.get(*ii) == Some(&'0')
        && matches!(input.get(*ii + 1), Some('x' | 'X'))
        && input.get(*ii + 2).is_some_and(char::is_ascii_hexdigit)
    {
        *ii += 2; // consume the `0x` prefix
        n += 2;
        16u32
    } else if input.get(*ii) == Some(&'0') {
        8u32 // a leading `0` (the `0` itself is the first octal digit)
    } else {
        10u32
    };
    let ds = *ii;
    let mut s = String::new();
    while *ii < input.len() && n < width && input[*ii].is_digit(radix) {
        s.push(input[*ii]);
        *ii += 1;
        n += 1;
    }
    if *ii == ds {
        *ii = save;
        return None;
    }
    let val = i64::from_str_radix(&s, radix).ok()? * sign;
    Some(Scanned::Int(val))
}

/// `%e`/`%f`/`%g`: a floating-point number.
fn scan_float(input: &[char], ii: &mut usize, width: usize) -> Option<Scanned> {
    let start = *ii;
    let mut s = String::new();
    let mut n = 0;
    let take = |c: char, ii: &mut usize, s: &mut String, n: &mut usize| {
        s.push(c);
        *ii += 1;
        *n += 1;
    };
    if *ii < input.len() && (input[*ii] == '+' || input[*ii] == '-') {
        take(input[*ii], ii, &mut s, &mut n);
    }
    let mut digits = 0;
    while *ii < input.len() && n < width && input[*ii].is_ascii_digit() {
        digits += 1;
        take(input[*ii], ii, &mut s, &mut n);
    }
    if *ii < input.len() && n < width && input[*ii] == '.' {
        take('.', ii, &mut s, &mut n);
        while *ii < input.len() && n < width && input[*ii].is_ascii_digit() {
            digits += 1;
            take(input[*ii], ii, &mut s, &mut n);
        }
    }
    if digits == 0 {
        *ii = start;
        return None;
    }
    if *ii < input.len() && n < width && matches!(input[*ii], 'e' | 'E') {
        let mut probe = *ii + 1;
        if probe < input.len() && (input[probe] == '+' || input[probe] == '-') {
            probe += 1;
        }
        if probe < input.len() && input[probe].is_ascii_digit() {
            take(input[*ii], ii, &mut s, &mut n); // 'e'
            if *ii < input.len() && (input[*ii] == '+' || input[*ii] == '-') {
                take(input[*ii], ii, &mut s, &mut n);
            }
            while *ii < input.len() && n < width && input[*ii].is_ascii_digit() {
                take(input[*ii], ii, &mut s, &mut n);
            }
        }
    }
    let val: f64 = s.parse().ok()?;
    Some(Scanned::Double(val))
}

/// `%[...]`: a run of characters matching the already-parsed `set` (its `^`
/// negation handled by [`CharSet::matches`]).
fn scan_set(
    input: &[char],
    points: Option<&[u32]>,
    ii: &mut usize,
    width: usize,
    set: &CharSet,
) -> Option<Scanned> {
    let start = *ii;
    let mut n = 0;
    while *ii < input.len() && n < width {
        if !set.matches_codepoint(points.map_or(u32::from(input[*ii]), |p| p[*ii])) {
            break;
        }
        *ii += 1;
        n += 1;
    }
    if *ii == start {
        return None;
    }
    Some(scanned_text(input, points, start..*ii))
}

fn scanned_text(input: &[char], points: Option<&[u32]>, range: std::ops::Range<usize>) -> Scanned {
    Scanned::Str(match points {
        Some(points) => TclText::from_codepoints(points[range].iter().copied()),
        None => TclText::utf8(input[range].iter().collect::<String>()),
    })
}

/// `Tcl_UniCharIsSpace` of the running release.
fn is_space(c: char) -> bool {
    runtime_characters().is(CharacterClass::Space, u32::from(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn basic_int_string() {
        let o = scan_match(&chars("42 abc"), &chars("%d %s"));
        assert_eq!(o.nconv, 2);
        assert_eq!(
            o.values,
            vec![Some(Scanned::Int(42)), Some(Scanned::Str("abc".into()))]
        );
        assert!(!o.eof_before_conv);
    }

    #[test]
    fn hex_and_char_and_set() {
        assert_eq!(
            scan_match(&chars("0xff"), &chars("%x")).values,
            vec![Some(Scanned::Int(255))]
        );
        // `%c` is the code point of the first character.
        assert_eq!(
            scan_match(&chars("Z"), &chars("%c")).values,
            vec![Some(Scanned::Int(90))]
        );
        // Scanset runs while in the set.
        assert_eq!(
            scan_match(&chars("hello123"), &chars("%[a-z]")).values,
            vec![Some(Scanned::Str("hello".into()))]
        );
    }

    #[test]
    fn float_suppress_and_width() {
        // Suppressed conversion is not collected, but counts as C's
        // `nconversions` does; width caps the field.
        let o = scan_match(&chars("3.5 99"), &chars("%f %*d"));
        assert_eq!(o.values, vec![Some(Scanned::Double(3.5))]);
        assert_eq!(o.nconv, 2);
        assert_eq!(
            scan_match(&chars("12345"), &chars("%2d")).values,
            vec![Some(Scanned::Int(12))]
        );
    }

    #[test]
    fn eof_before_any_conversion() {
        let o = scan_match(&chars(""), &chars("%d"));
        assert!(o.eof_before_conv);
        assert_eq!(o.nconv, 0);
    }

    #[test]
    fn percent_n_reports_consumed() {
        let o = scan_match(&chars("abcde"), &chars("%3s%n"));
        assert_eq!(
            o.values,
            vec![Some(Scanned::Str("abc".into())), Some(Scanned::Int(3))]
        );
        // `%n` counts as a conversion, as C's `nconversions` does.
        assert_eq!(o.nconv, 2);
    }

    #[test]
    fn percent_n_and_a_suppressed_success_prevent_the_underflow() {
        // tclsh 8.4 to 9.1: `scan {} %n%d n a` is 1 with `n` 0; `scan {}
        // %*n%d a` and `scan 5 %*d%d a` are 0; `scan {} %*d%d a` is -1.
        let o = scan_match(&chars(""), &chars("%n%d"));
        assert_eq!(o.values, vec![Some(Scanned::Int(0)), None]);
        assert!(o.nconv > 0 || !o.eof_before_conv);
        let o = scan_match(&chars(""), &chars("%*n%d"));
        assert_eq!(o.values, vec![None]);
        assert!(o.nconv > 0 || !o.eof_before_conv);
        let o = scan_match(&chars("5"), &chars("%*d%d"));
        assert_eq!(o.values, vec![None]);
        assert!(o.nconv > 0 || !o.eof_before_conv);
        let o = scan_match(&chars(""), &chars("%*d%d"));
        assert!(o.nconv == 0 && o.eof_before_conv);
    }

    #[test]
    fn huge_field_width_saturates_without_overflow() {
        // A giant width in the format string must not overflow the usize
        // accumulator; it saturates and behaves as an unbounded field (the input
        // length is the real cap), so the whole string scans as one `%s`.
        let o = scan_match(&chars("hello"), &chars("%999999999999999999999s"));
        assert_eq!(o.values, vec![Some(Scanned::Str("hello".into()))]);
        assert_eq!(o.nconv, 1);
    }
}

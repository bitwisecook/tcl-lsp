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

//! Release-specific numeric reads used by Tcl commands and constant folds.

use tcl_dialect::TclVersion;

use crate::value::ValueError;

use super::{
    Number, NumberSyntax, ParseFlags, Parsed, Radix, digit_val, is_ws, parse, parse_decimal_float,
    parse_inf_nan, scan_c_long_prefix,
};

/// The result of classifying a non-empty string as a Tcl double.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoubleClass {
    /// The complete string represents a double.
    Member,
    /// The first byte the read cannot accept, or zero when no number begins.
    InvalidAt(usize),
    /// The release refuses the magnitude, with fail index −1.
    RangeError,
}

/// How a parsed word fits the pre-9.0 C-int read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CIntRead {
    /// The low 32 bits of an accepted integer, sign-extended.
    Value(i64),
    /// A value Tcl accepts only with a 64-bit C `long`.
    WideHost(i64),
    /// A value accepted under Tcl 8.5 on a wide host and refused in Tcl 8.6.
    Ambiguous,
    /// An integer outside the release's C-int range, or a non-integer.
    Refused,
}

impl CIntRead {
    /// The integer an interpreter on this host reads.
    #[must_use]
    pub fn on_this_host(self) -> Option<i32> {
        match self {
            Self::Value(value) => i32::try_from(value).ok(),
            Self::WideHost(value) if crate::value::host_long_is_wide() => i32::try_from(value).ok(),
            _ => None,
        }
    }
}

/// Selects the numeric reader for a command's grammar.
#[derive(Debug, Clone, Copy)]
pub struct NumberRead {
    syntax: NumberSyntax,
    release: Option<TclVersion>,
}

impl NumberRead {
    /// Use the selected Tcl or Jim numeric grammar.
    #[must_use]
    pub const fn new(syntax: NumberSyntax) -> Self {
        Self {
            syntax,
            release: None,
        }
    }

    /// Use a named release, including width rules where releases share a grammar.
    #[must_use]
    pub const fn for_release(release: TclVersion) -> Self {
        Self {
            syntax: release.number_syntax(),
            release: Some(release),
        }
    }

    /// Use the current interpreter's release and numeric grammar.
    #[must_use]
    pub fn for_runtime() -> Self {
        super::runtime_release()
            .map_or_else(|| Self::new(super::runtime_syntax()), Self::for_release)
    }

    /// Read a leading integer without a width limit, stopping at trailing text.
    #[must_use]
    pub fn integer_prefix(self, text: &str) -> Option<Parsed> {
        let flags = ParseFlags {
            integer_only: true,
            ..ParseFlags::for_syntax(self.syntax)
        };
        parse(text, flags)
            .filter(|parsed| matches!(parsed.number, Number::Int(_) | Number::Big { .. }))
    }

    /// Read a complete integer word without a width limit.
    #[must_use]
    pub fn whole_integer(self, text: &str) -> Option<Number> {
        let parsed = self.integer_prefix(text)?;
        text.as_bytes()[parsed.end..]
            .iter()
            .all(|&byte| is_ws(byte))
            .then_some(parsed.number)
    }

    /// Whether a parsed integer fits a wide read. Older Tcl accepts the unsigned
    /// wide magnitude on either sign; Tcl 9 requires a signed wide.
    #[must_use]
    pub fn fits_wide(self, number: &Number) -> bool {
        match number {
            Number::Int(_) => true,
            Number::Big { radix, digits, .. }
                if matches!(self.syntax, NumberSyntax::Tcl84 | NumberSyntax::Tcl85) =>
            {
                integer_magnitude(*radix, digits)
                    .and_then(|value| u64::try_from(value).ok())
                    .is_some()
            }
            _ => false,
        }
    }

    /// Read a parsed integer in the C-int window. Tcl 8.4 and 8.5 can also
    /// reach that window by wrapping an unsigned host-long magnitude first.
    #[must_use]
    pub fn c_int(self, number: &Number) -> CIntRead {
        const UINT_MAX: u64 = 0xffff_ffff;
        match number {
            Number::Int(value) if value.unsigned_abs() <= UINT_MAX => {
                CIntRead::Value(wrap_c_int(*value))
            }
            Number::Big {
                negative,
                radix,
                digits,
            } => {
                let Some(unsigned) =
                    integer_magnitude(*radix, digits).and_then(|value| u64::try_from(value).ok())
                else {
                    return CIntRead::Refused;
                };
                let long = if *negative {
                    unsigned.cast_signed().wrapping_neg()
                } else {
                    unsigned.cast_signed()
                };
                if long.unsigned_abs() > UINT_MAX {
                    return CIntRead::Refused;
                }
                match (self.syntax, self.release) {
                    (NumberSyntax::Tcl84, _) | (_, Some(TclVersion::V8_5)) => {
                        CIntRead::WideHost(wrap_c_int(long))
                    }
                    (NumberSyntax::Tcl85, None) => CIntRead::Ambiguous,
                    _ => CIntRead::Refused,
                }
            }
            _ => CIntRead::Refused,
        }
    }

    /// Read `string is double`'s non-empty operand. Tcl 8.4 first tests a
    /// complete unsigned C integer, then tries C `strtod`. Later Tcl uses
    /// `TclParseNumber`, including its release's octal and radix rules.
    #[must_use]
    pub fn double_class(self, text: &str) -> DoubleClass {
        if self.syntax == NumberSyntax::Tcl84 {
            return legacy_double_class(text);
        }
        let Some(parsed) = parse(text, ParseFlags::for_syntax(self.syntax)) else {
            return DoubleClass::InvalidAt(0);
        };
        if parsed.is_range_error(self.syntax) {
            return DoubleClass::RangeError;
        }
        finish_class(text, parsed.end, |c| u8::try_from(c).is_ok_and(is_ws))
    }

    /// Read an untyped number for a command's double argument.
    ///
    /// # Errors
    /// Returns the release's refusal for invalid text, an out-of-range
    /// Tcl 8.4 spelling or a NaN that the release rejects.
    pub fn command_double(self, text: &str) -> Result<f64, ValueError> {
        self.double_word(text)
            .and_then(|value| self.held_double(value))
    }

    /// Read the IEEE value, including NaN, when packing a binary field.
    ///
    /// # Errors
    /// Returns the release's refusal for invalid text or a Tcl 8.4 range error.
    pub fn double_word(self, text: &str) -> Result<f64, ValueError> {
        let parsed = if self.syntax == NumberSyntax::Tcl84 {
            legacy_double_prefix(text)
        } else {
            parse(text, ParseFlags::for_syntax(self.syntax))
        };
        let parsed = parsed.ok_or_else(|| ValueError::NotDouble(text.to_owned()))?;
        if self.syntax == NumberSyntax::Tcl84
            && parsed.out_of_range
            && let Number::Double(value) = parsed.number
        {
            return Err(ValueError::float_range(value));
        }
        if !text.as_bytes()[parsed.end..]
            .iter()
            .all(|&byte| is_ws(byte))
        {
            return Err(if parsed.bad_octal {
                ValueError::InvalidOctalDouble(text.to_owned())
            } else {
                ValueError::NotDouble(text.to_owned())
            });
        }
        match parsed.number {
            Number::Double(value) => Ok(value),
            Number::Int(value) => {
                let magnitude = BinaryMagnitude::from_wide(value.unsigned_abs()).round(0);
                Ok(if value.is_negative() {
                    -magnitude
                } else {
                    magnitude
                })
            }
            Number::Big {
                negative,
                radix,
                digits,
            } => {
                let magnitude = integer_double(radix, &digits);
                Ok(if negative { -magnitude } else { magnitude })
            }
            Number::Nan { negative, payload } => {
                Ok(nan_from_tag(negative, payload.unwrap_or_default()))
            }
        }
    }

    /// Narrow a double to a binary field's single precision (`FormatNumber`
    /// in `tclBinary.c`). A value past `FLT_MAX` stays there up to 8.6; Tcl 9
    /// keeps it only up to the tie with the next power of two.
    #[must_use]
    pub fn single_field(self, value: f64) -> f32 {
        let limit = f64::from(f32::MAX);
        let tie = limit + 2f64.powi(103);
        let past = value.abs() > limit;
        if past && (!self.syntax.is_tcl9_or_later() || value.abs() <= tie) {
            return f32::MAX.copysign(narrow(value));
        }
        narrow(value)
    }

    /// A held double needs only the release's NaN check.
    ///
    /// # Errors
    /// Returns the release's NaN refusal if that value is rejected.
    pub fn held_double(self, value: f64) -> Result<f64, ValueError> {
        if value.is_nan() && self.syntax != NumberSyntax::Tcl84 {
            Err(ValueError::DoubleNaN(self.release.is_none_or(|release| {
                release.has_tcl_error_code("VALUE", Some("DOUBLE"))
            })))
        } else {
            Ok(value)
        }
    }
}

/// Cast to C's 32-bit `int`, retaining the low bits and sign-extending them.
#[must_use]
pub const fn wrap_c_int(value: i64) -> i64 {
    (value << 32) >> 32
}

/// Accumulate an integer's magnitude, declining values outside `u128`.
#[must_use]
pub fn integer_magnitude(radix: Radix, digits: &str) -> Option<u128> {
    let base = radix as u32;
    digits.chars().try_fold(0, |value: u128, digit| {
        value
            .checked_mul(u128::from(base))?
            .checked_add(u128::from(digit.to_digit(base)?))
    })
}

fn finish_class(text: &str, end: usize, space: impl Fn(char) -> bool) -> DoubleClass {
    let rest = &text[end..];
    match rest.find(|c| !space(c)) {
        Some(index) => DoubleClass::InvalidAt(end + index),
        None => DoubleClass::Member,
    }
}

fn legacy_double_class(text: &str) -> DoubleClass {
    let integer = scan_c_long_prefix(text);
    if let Some(value) = integer.value
        && integer.stop == text.len()
    {
        return if u64::try_from(value.unsigned_abs()).is_ok() {
            DoubleClass::Member
        } else {
            DoubleClass::RangeError
        };
    }

    match legacy_double_prefix(text) {
        None => DoubleClass::InvalidAt(0),
        Some(parsed) if parsed.out_of_range => DoubleClass::RangeError,
        Some(parsed) => finish_class(text, parsed.end, legacy_trailing_space),
    }
}

fn legacy_double_prefix(text: &str) -> Option<Parsed> {
    let bytes = text.as_bytes();
    let start = bytes
        .iter()
        .position(|&byte| !is_ws(byte))
        .unwrap_or(bytes.len());
    let unsigned = start + usize::from(matches!(bytes.get(start), Some(b'+' | b'-')));
    let negative = bytes.get(start) == Some(&b'-');
    let tail = bytes.get(unsigned..)?;
    let (magnitude, end, out_of_range) =
        if tail.get(..2).is_some_and(|p| p.eq_ignore_ascii_case(b"0x")) {
            legacy_hex_float(bytes, unsigned + 2).unwrap_or((0.0, unsigned + 1, false))
        } else if tail
            .get(..3)
            .is_some_and(|p| p.eq_ignore_ascii_case(b"nan"))
        {
            let (end, tag) = legacy_nan(bytes, unsigned + 3);
            (nan_from_tag(false, tag), end, false)
        } else {
            return parse_inf_nan(bytes, unsigned, negative, NumberSyntax::Tcl84).or_else(|| {
                parse_decimal_float(
                    bytes,
                    unsigned,
                    negative,
                    ParseFlags::for_syntax(NumberSyntax::Tcl84),
                )
            });
        };
    Some(Parsed {
        number: Number::Double(if negative { -magnitude } else { magnitude }),
        end,
        out_of_range,
        bad_octal: false,
    })
}

fn integer_double(radix: Radix, digits: &str) -> f64 {
    let digit_bits = match radix {
        Radix::Dec => return digits.parse().unwrap_or(f64::INFINITY),
        Radix::Bin => 1,
        Radix::Oct => 3,
        Radix::Hex => 4,
    };
    let mut magnitude = BinaryMagnitude::default();
    for digit in digits
        .bytes()
        .filter_map(|byte| digit_val(byte, radix as u32))
    {
        magnitude.push(digit, digit_bits);
    }
    magnitude.round(0)
}

/// The significant prefix and locations of the discarded low bits. These
/// suffice to round a hexadecimal float or a power-of-two integer to f64.
#[derive(Default)]
struct BinaryMagnitude {
    leading: u64,
    discarded: i64,
    trailing_zeroes: i64,
}

impl BinaryMagnitude {
    fn from_wide(magnitude: u64) -> Self {
        Self {
            leading: magnitude,
            trailing_zeroes: i64::from(magnitude.trailing_zeros()),
            ..Self::default()
        }
    }

    fn push(&mut self, digit: u32, bits: u32) {
        if self.leading.bit_width() < 56 {
            self.leading = (self.leading << bits) | u64::from(digit);
        } else {
            self.discarded = self.discarded.saturating_add(i64::from(bits));
        }
        self.trailing_zeroes = if digit == 0 {
            self.trailing_zeroes.saturating_add(i64::from(bits))
        } else {
            i64::from(digit.trailing_zeros())
        };
    }

    fn high_bit(&self, exponent: i64) -> i64 {
        exponent.saturating_add(
            self.discarded
                .saturating_add(i64::from(self.leading.bit_width()) - 1),
        )
    }

    fn round(&self, exponent: i64) -> f64 {
        let high = self.high_bit(exponent);
        if self.leading == 0 || high < -1075 {
            return 0.0;
        }
        if high > 1023 {
            return f64::INFINITY;
        }
        let low = (high - 52).max(-1074);
        let kept = high - low + 1;
        let removed = i64::from(self.leading.bit_width()) - kept;
        let significant = if removed > 0 {
            let truncated = self.leading >> removed;
            let guard = (self.leading >> (removed - 1)) & 1;
            let sticky = exponent.saturating_add(self.trailing_zeroes) < low - 1;
            truncated + u64::from(guard != 0 && (sticky || truncated & 1 != 0))
        } else {
            self.leading << -removed
        };
        let bits = if high < -1022 {
            significant
        } else {
            // Addition also carries a rounded all-ones significand across
            // the next exponent boundary, including into infinity.
            (u64::try_from(high + 1022).unwrap_or(0) << 52) + significant
        };
        f64::from_bits(bits)
    }
}

/// The single nearest to `value`, a tie going to the even one.
fn narrow(value: f64) -> f32 {
    /// How far the exponent biases of the two formats are apart.
    const REBIAS: u64 = 1023 - 127;
    const INFINITY: u32 = f32::INFINITY.to_bits();

    let bits = value.to_bits();
    let sign = u32::from(value.is_sign_negative()) << 31;
    let (exponent, fraction) = (bits >> 52 & 0x7ff, bits & ((1 << 52) - 1));
    if value.is_nan() {
        let payload = u32::try_from(fraction >> 29).unwrap_or(0);
        return f32::from_bits(sign | f32::NAN.to_bits() | payload);
    }
    let (significant, dropped) = if exponent > REBIAS {
        ((exponent - REBIAS) << 52 | fraction, 29)
    } else {
        (1 << 52 | fraction, (30 + REBIAS - exponent).min(63))
    };
    let kept = significant >> dropped;
    let rest = significant & ((1 << dropped) - 1);
    let half = 1 << (dropped - 1);
    let up = rest > half || rest == half && kept & 1 == 1;
    // A carry out of the fraction gives the next exponent, up to infinity.
    let magnitude = u32::try_from(kept + u64::from(up)).map_or(INFINITY, |bits| bits.min(INFINITY));
    f32::from_bits(sign | magnitude)
}

fn nan_from_tag(negative: bool, payload: u64) -> f64 {
    let quiet_nan = 0x7ff8_0000_0000_0000;
    let tag = payload & 0x0007_ffff_ffff_ffff;
    let sign = u64::from(negative) << 63;
    f64::from_bits(sign | quiet_nan | tag)
}

fn legacy_nan(bytes: &[u8], end: usize) -> (usize, u64) {
    let Some(payload) = bytes[end..].strip_prefix(b"(") else {
        return (end, 0);
    };
    let (radix, prefix_len) = if payload
        .get(..2)
        .is_some_and(|p| p.eq_ignore_ascii_case(b"0x"))
    {
        (16, 2)
    } else if payload.first() == Some(&b'0') {
        (8, 0)
    } else {
        (10, 0)
    };
    let mut tag = Some(0u64);
    for (index, &byte) in payload.iter().enumerate() {
        if byte == b')' {
            return (end + index + 2, tag.unwrap_or_default());
        }
        if !byte.is_ascii_alphanumeric() && byte != b'_' {
            break;
        }
        if index >= prefix_len {
            tag = tag.zip(digit_val(byte, radix)).map(|(tag, digit)| {
                tag.saturating_mul(u64::from(radix))
                    .saturating_add(u64::from(digit))
            });
        }
    }
    (end, 0)
}

fn legacy_trailing_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{180e}' | '\u{2000}'..='\u{200a}'
            | '\u{2028}'..='\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

/// Read a C hexadecimal float and track the range error independently of
/// the rounded magnitude. An exactly representable subnormal is accepted.
fn legacy_hex_float(bytes: &[u8], mut end: usize) -> Option<(f64, usize, bool)> {
    let mut fraction = false;
    let mut any_digits = false;
    let mut fractional_digits = 0i64;
    let mut magnitude = BinaryMagnitude::default();
    while let Some(&byte) = bytes.get(end) {
        if byte == b'.' && !fraction {
            fraction = true;
        } else if let Some(digit) = char::from(byte).to_digit(16) {
            any_digits = true;
            fractional_digits += i64::from(fraction);
            magnitude.push(digit, 4);
        } else {
            break;
        }
        end += 1;
    }
    if !any_digits {
        return None;
    }
    let (end, exponent) = binary_exponent(bytes, end);
    let radix_exponent = exponent.saturating_sub(fractional_digits.saturating_mul(4));
    let rounded = magnitude.round(radix_exponent);
    let high_bit = magnitude.high_bit(radix_exponent);
    let bit_count = magnitude.leading.bit_width();
    // The C reader tests tininess at normal precision, even for some
    // inputs that ultimately round up to the smallest normal double.
    let normal_at_full_precision = high_bit == -1023
        && bit_count >= 54
        && magnitude.leading >> (bit_count - 54) == (1 << 54) - 1;
    let tiny_and_inexact = magnitude.leading != 0
        && high_bit < -1022
        && radix_exponent.saturating_add(magnitude.trailing_zeroes) < -1074
        && !normal_at_full_precision;
    Some((rounded, end, rounded.is_infinite() || tiny_and_inexact))
}

fn binary_exponent(bytes: &[u8], at: usize) -> (usize, i64) {
    if !matches!(bytes.get(at), Some(b'p' | b'P')) {
        return (at, 0);
    }
    let mut end = at + 1;
    let negative = bytes.get(end) == Some(&b'-');
    end += usize::from(matches!(bytes.get(end), Some(b'+' | b'-')));
    let digits = end;
    let mut value = 0i64;
    while let Some(&digit @ b'0'..=b'9') = bytes.get(end) {
        value = value
            .saturating_mul(10)
            .saturating_add(i64::from(digit - b'0'));
        end += 1;
    }
    if end == digits {
        (at, 0)
    } else {
        (end, if negative { -value } else { value })
    }
}

#[cfg(test)]
mod tests {
    use super::narrow;

    #[test]
    fn narrow_rounds_to_the_nearest_single() {
        // Every exponent, with fractions at both ends and in the middle.
        for exponent in 0..=0xff_u32 {
            for fraction in [0, 1, 2, 0x2a_aaaa, 0x7f_fffe, 0x7f_ffff] {
                let bits = exponent << 23 | fraction;
                let single = f32::from_bits(bits);
                let next = f32::from_bits(bits + 1);
                if !single.is_finite() || !next.is_finite() {
                    continue;
                }
                assert_eq!(narrow(f64::from(single)).to_bits(), bits);
                assert_eq!(narrow(-f64::from(single)).to_bits(), 1 << 31 | bits);
                let tie = f64::midpoint(f64::from(single), f64::from(next));
                assert_eq!(narrow(tie).to_bits(), bits + (bits & 1), "{tie:e}");
                assert_eq!(narrow(tie.next_down()).to_bits(), bits);
                assert_eq!(narrow(tie.next_up()).to_bits(), bits + 1);
            }
        }
        let tie = f64::from(f32::MAX) + 2f64.powi(103);
        for (value, bits) in [
            (tie.next_down(), 0x7f7f_ffff),
            (tie, 0x7f80_0000),
            (f64::MAX, 0x7f80_0000),
            (f64::NEG_INFINITY, 0xff80_0000),
            (f64::from_bits(1), 0),
            (2f64.powi(-150), 0),
            (f64::NAN, 0x7fc0_0000),
            (f64::from_bits(0xfff8_0000_2000_0000), 0xffc0_0001),
        ] {
            assert_eq!(narrow(value).to_bits(), bits, "{value:e}");
        }
    }
}

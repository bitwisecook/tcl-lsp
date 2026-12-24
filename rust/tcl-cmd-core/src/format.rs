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

//! Portable `format` command logic, generic over [`ValueOps`].
//!
//! The conversion-specifier grammar is already shared
//! ([`tcl_syntax::format::parse_spec`]); this is the rendering half — applying a
//! parsed [`Spec`] to a value via [`ValueOps`] coercion. The numeric/padding
//! helpers are pure (no value model), so only [`render_spec`] takes `ops`.
//!
//! [`ValueOps`]: tcl_syntax::value::ValueOps

use std::fmt::Write as _;

use tcl_syntax::format::{
    FmtFlags, ParseSpecError, SizeModifier, Spec, parse_spec_with_limit_diagnostic,
};
use tcl_syntax::number::Radix;
use tcl_syntax::text::TclText;
use tcl_syntax::value::{IntegerMagnitude, ValueError, ValueOps};

use crate::error::CmdError;
use crate::value_size;

/// Whether `verb` belongs to the format conversion grammar consumed by the
/// shared renderer.  This forwards the parser owner rather than maintaining a
/// second editor-only verb table.
#[must_use]
pub fn is_verb(verb: u8) -> bool {
    tcl_syntax::format::is_verb(verb)
}

/// Whether a parsed conversion is available under one resolved profile.
/// Version/dialect policy remains in the profile-aware syntax owner.
#[must_use]
pub fn is_available(spec: &Spec, profile: &tcl_dialect::DialectProfile) -> bool {
    tcl_syntax::format::is_available(spec, profile)
}

/// `format formatString ?arg ...?` as `release` renders it: its character
/// model and numeral grammar, and 8.5's spelling of `INT64_MIN`
/// ([`tcl_dialect::TclVersion::format_garbles_wide_min`]).
pub fn format_cmd_for_release<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    release: tcl_dialect::TclVersion,
) -> Result<O::Value, CmdError> {
    format_cmd_rendering(
        ops,
        args,
        (
            release.number_syntax(),
            release.string_character_model(),
            release.format_garbles_wide_min(),
        ),
    )
}

/// The numeral grammar, the character model, and whether `%d` spells
/// `INT64_MIN` as the release's integer updater does.
type Rendering = (
    tcl_dialect::NumberSyntax,
    tcl_dialect::StringCharacterModel,
    bool,
);

fn format_cmd_rendering<O: ValueOps>(
    ops: &mut O,
    args: &[O::Value],
    rendering: Rendering,
) -> Result<O::Value, CmdError> {
    let Some((fmt, rest)) = args.split_first() else {
        return Err(CmdError::wrong_args("format formatString ?arg ...?"));
    };
    let fmt = ops.as_text(fmt);
    let rendered = render(ops, fmt.as_bytes(), rest, rendering)?;
    Ok(ops.new_text(TclText::from_bytes(rendered)))
}

const MAX_RUNTIME_FIELD: usize = i32::MAX as usize;
const TCL84_MAX_FIELD_WIDTH: usize = 100_000;

/// C's `overflow` failure (`TCL FORMAT OVERFLOW`): a field the result could
/// not hold.
fn value_too_large() -> CmdError {
    CmdError::with_error_code("max size for a Tcl value exceeded", "TCL FORMAT OVERFLOW")
}

/// Render `fmt` against `args`, consuming arguments left-to-right.
fn render<O: ValueOps>(
    ops: &mut O,
    bytes: &[u8],
    args: &[O::Value],
    rendering: Rendering,
) -> Result<Vec<u8>, CmdError> {
    let (syntax, _, _) = rendering;
    let mut out = Vec::new();
    let mut i = 0;
    let mut arg_state = FormatArgState::default();
    while i < bytes.len() {
        if bytes[i] != b'%' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        if bytes.get(i + 1) == Some(&b'%') {
            out.push(b'%');
            i += 2;
            continue;
        }
        let mut j = i + 1;
        let mut spec = match parse_spec_with_limit_diagnostic(bytes, &mut j, usize::MAX) {
            Ok(Some(spec)) => spec,
            Ok(None) => {
                return Err(CmdError::new(if arg_state.next < args.len() {
                    "format string ended in middle of field specifier"
                } else {
                    "not enough arguments for all format specifiers"
                }));
            }
            Err(ParseSpecError::MissingVerb(partial)) => {
                // A release that predates the modifier reads its first byte as
                // the verb and rejects it before it can report the missing
                // verb (`format %z 1` on 8.6 is `bad field specifier "z"`);
                // one that knows it reports the conversion as incomplete.
                // The parser retains this source fact, so the renderer does
                // not need to re-scan the raw format.
                let mut fields = ConversionFields::from(partial);
                let _ = consume_conversion_args(ops, &mut fields, args, &mut arg_state, syntax)?;
                if let Some(size) = partial.size {
                    reject_unknown_modifier(size, syntax)?;
                }
                return Err(CmdError::new(
                    "format string ended in middle of field specifier",
                ));
            }
        };
        // A `%s` precision only truncates, so C takes any that parses.
        if spec.width.is_some_and(|width| width > MAX_RUNTIME_FIELD)
            || (spec.verb != b's'
                && spec
                    .precision
                    .is_some_and(|precision| precision > MAX_RUNTIME_FIELD))
        {
            return Err(value_too_large());
        }
        // A positional `%n$` spec consumes consecutively starting at `n-1`
        // (the `*` width, then the `.*` precision, then the value), leaving
        // the sequential cursor untouched; an ordinary spec consumes from the
        // running cursor `ai`. So `%2$*d` takes its width from arg 2 and its
        // value from arg 3, matching tclsh. The literal `%%` shortcut above
        // is the only percent form that bypasses argument consumption;
        // modified `%…%` forms must reach render_spec and report bad `%`.
        let mut fields = ConversionFields::from(&spec);
        let (arg, negative_precision) =
            consume_conversion_args(ops, &mut fields, args, &mut arg_state, syntax)?;
        fields.apply_to(&mut spec);
        let legacy_precision =
            negative_precision.filter(|_| syntax == tcl_dialect::NumberSyntax::Tcl84);
        if let Some(precision) = legacy_precision.filter(|_| spec.verb == b's') {
            let padding = usize::try_from(precision.unsigned_abs()).unwrap_or(usize::MAX);
            let width = spec
                .width
                .unwrap_or(0)
                .min(TCL84_MAX_FIELD_WIDTH)
                .saturating_add(padding);
            if width > MAX_RUNTIME_FIELD {
                return Err(value_too_large());
            }
            spec.width = Some(width);
        }
        // A field is at least its width and its argument, and a numeric
        // conversion at least its precision (`%.9d` pads with zeros; a `%s`
        // precision only truncates): all charged before the field is rendered.
        value_size::charge(ops, |ops, cap| {
            let precision = if spec.verb == b's' {
                0
            } else {
                spec.precision.unwrap_or(0)
            };
            let field = ops
                .measure_value(arg, cap)
                .max(spec.width.unwrap_or(0) as u64)
                .max(precision as u64);
            (out.len() as u64).saturating_add(field)
        })?;
        render_field(ops, &spec, arg, rendering, legacy_precision, &mut out)?;
        i = j;
    }
    Ok(out)
}

/// The argument-consuming fields shared by complete and incomplete specs.
/// Keeping these in one value avoids a second, subtly different implementation
/// of `*`/`.*` and positional argument handling for parser error paths.
#[derive(Debug, Clone, Copy)]
struct ConversionFields {
    flags: FmtFlags,
    width: Option<usize>,
    precision: Option<usize>,
    width_star: bool,
    precision_star: bool,
    arg_index: Option<usize>,
}

impl From<&Spec> for ConversionFields {
    fn from(spec: &Spec) -> Self {
        Self {
            flags: spec.flags,
            width: spec.width,
            precision: spec.precision,
            width_star: spec.width_star,
            precision_star: spec.precision_star,
            arg_index: spec.arg_index,
        }
    }
}

impl From<tcl_syntax::format::PartialSpec> for ConversionFields {
    fn from(spec: tcl_syntax::format::PartialSpec) -> Self {
        Self {
            flags: spec.flags,
            width: spec.width,
            precision: spec.precision,
            width_star: spec.width_star,
            precision_star: spec.precision_star,
            arg_index: spec.arg_index,
        }
    }
}

impl ConversionFields {
    fn apply_to(self, spec: &mut Spec) {
        spec.flags = self.flags;
        spec.width = self.width;
        spec.precision = self.precision;
    }
}

/// The cursor and mode committed by prior conversions in one format string.
#[derive(Debug, Default)]
struct FormatArgState {
    next: usize,
    saw_positional: bool,
    saw_sequential: bool,
}

/// Take the argument at `*cur` and advance the cursor. Shared by the `*`/`.*`
/// width and the value consumption, in both the sequential and the positional
/// (`%n$`) paths — the two differ only in the out-of-range message tclsh uses.
fn take_arg<'a, V>(args: &'a [V], cur: &mut usize, positional: bool) -> Result<&'a V, CmdError> {
    let arg = args.get(*cur).ok_or_else(|| {
        CmdError::new(if positional {
            "\"%n$\" argument index out of range"
        } else {
            "not enough arguments for all format specifiers"
        })
    })?;
    *cur += 1;
    Ok(arg)
}

/// Select and consume a conversion's dynamic fields and value. Complete and
/// incomplete conversions use this same owner so sequential cursors and
/// positional/sequential mixing cannot drift between their error paths.
fn consume_conversion_args<'a, O: ValueOps>(
    ops: &mut O,
    fields: &mut ConversionFields,
    args: &'a [O::Value],
    state: &mut FormatArgState,
    syntax: tcl_dialect::NumberSyntax,
) -> Result<(&'a O::Value, Option<i64>), CmdError> {
    let positional = fields.arg_index.is_some();
    if positional {
        if state.saw_sequential {
            return Err(CmdError::new(
                "cannot mix \"%\" and \"%n$\" conversion specifiers",
            ));
        }
        state.saw_positional = true;
    } else {
        if state.saw_positional {
            return Err(CmdError::new(
                "cannot mix \"%\" and \"%n$\" conversion specifiers",
            ));
        }
        state.saw_sequential = true;
    }
    let mut cur = match fields.arg_index {
        Some(n) => n
            .checked_sub(1)
            .ok_or_else(|| CmdError::new("\"%n$\" argument index out of range"))?,
        None => state.next,
    };
    // `*` width / `.*` precision take their values before the conversion
    // argument. A negative `*` width left-justifies.
    if fields.width_star {
        let w = ops
            .as_int(take_arg(args, &mut cur, positional)?)
            .map_err(ValueError::of_int_read)?;
        if w < 0 {
            fields.flags |= FmtFlags::MINUS;
        }
        let magnitude = usize::try_from(w.unsigned_abs()).unwrap_or(usize::MAX);
        if magnitude > MAX_RUNTIME_FIELD {
            return Err(value_too_large());
        }
        fields.width = Some(magnitude);
    }
    let negative_precision = if fields.precision_star {
        let word = take_arg(args, &mut cur, positional)?;
        let p = if syntax == tcl_dialect::NumberSyntax::Tcl84 {
            i64::from(ops.as_c_int(word)?)
        } else {
            ops.as_int(word).map_err(ValueError::of_int_read)?
        };
        fields.precision = Some(usize::try_from(p).unwrap_or(0).min(MAX_RUNTIME_FIELD));
        (p < 0).then_some(p)
    } else {
        None
    };
    let arg = take_arg(args, &mut cur, positional)?;
    if !positional {
        state.next = cur;
    }
    Ok((arg, negative_precision))
}

/// Coerce a fixed-width integer conversion through Tcl 8.5+/9's bignum
/// magnitude seam. Tcl's `TclFormatInt` family first reduces arbitrary integer
/// objects modulo 2^64, then applies the conversion's selected width. Tcl 8.4
/// and Jim have no corresponding bignum format path, so they retain the legacy
/// wide-integer coercion and overflow error.
fn fixed_integer_value<O: ValueOps>(
    ops: &mut O,
    value: &O::Value,
    syntax: tcl_dialect::NumberSyntax,
) -> Result<i64, CmdError> {
    if !matches!(
        syntax,
        tcl_dialect::NumberSyntax::Tcl85 | tcl_dialect::NumberSyntax::Tcl90
    ) {
        return Ok(ops.as_int(value)?);
    }
    let IntegerMagnitude { negative, digits } = ops.integer_magnitude(value, Radix::Dec, syntax)?;
    let magnitude = digits.bytes().fold(0_u64, |bits, digit| {
        debug_assert!(digit.is_ascii_digit());
        bits.wrapping_mul(10).wrapping_add(u64::from(digit - b'0'))
    });
    let bits = if negative {
        magnitude.wrapping_neg()
    } else {
        magnitude
    };
    Ok(i64::from_ne_bytes(bits.to_ne_bytes()))
}

/// Reject a size modifier the release predates, naming the byte it reads as
/// the verb (`format %zd 1` on Tcl 8.6 is `bad field specifier "z"`).
fn reject_unknown_modifier(
    size: SizeModifier,
    syntax: tcl_dialect::NumberSyntax,
) -> Result<(), CmdError> {
    if size.accepted_under(syntax) {
        Ok(())
    } else {
        Err(CmdError::new(format!(
            "bad field specifier \"{}\"",
            char::from(size.lead_byte())
        )))
    }
}

/// Render one conversion against `arg`.
fn render_spec<O: ValueOps>(
    ops: &mut O,
    spec: &Spec,
    arg: &O::Value,
    syntax: tcl_dialect::NumberSyntax,
    garbles_wide_min: bool,
) -> Result<String, CmdError> {
    let verb = spec.verb;
    if matches!(verb, b'a' | b'A' | b'p') && syntax != tcl_dialect::NumberSyntax::Tcl90 {
        return Err(CmdError::new(format!(
            "bad field specifier \"{}\"",
            char::from(verb)
        )));
    }
    if spec.size.is_some_and(SizeModifier::is_big)
        && verb == b'u'
        && syntax != tcl_dialect::NumberSyntax::Tcl90
    {
        return Err(CmdError::with_error_code(
            "unsigned bignum format is invalid",
            "TCL FORMAT BADUNSIGNED",
        ));
    }
    if spec.size.is_some_and(SizeModifier::is_big)
        && matches!(verb, b'd' | b'i' | b'u' | b'x' | b'X' | b'o' | b'b')
    {
        return render_bignum_spec(ops, spec, arg, syntax, garbles_wide_min);
    }
    match verb {
        b'd' | b'i' => {
            // The size modifier and the release pick the width; the low bits
            // are then read signed. See `tcl_syntax::format::integer_width`.
            let n = tcl_syntax::format::integer_width(spec.size, syntax)
                .signed(fixed_integer_value(ops, arg, syntax)?);
            // 8.5 takes the digits from a new integer's string rep.
            let mut digits = if garbles_wide_min && n == i64::MIN {
                apply_precision("8".to_owned(), spec, syntax)
            } else {
                int_digits(n, spec, syntax)
            };
            // Tcl 9 `%#d` / `%#i` alternate form: a `0d` radix prefix on a
            // non-zero value (dropped for zero, like `%#x 0` → `0`). `%u` takes
            // no prefix. The sign and width are applied around it by
            // `pad_number`, so `%#d -42` → `-0d42`.
            if syntax.has_decimal_prefix() && spec.flags.contains(FmtFlags::HASH) && n != 0 {
                digits.insert_str(0, "0d");
            }
            Ok(pad_number(&digits, n < 0, spec))
        }
        b'u' => {
            // `%u` reads the same low bits *unsigned*: `format %u -1` is
            // 18446744073709551615 on 8.x and 4294967295 on 9.x, and
            // `format %hu 5000000000` is 61952 on every release.
            let u = tcl_syntax::format::integer_width(spec.size, syntax)
                .unsigned(fixed_integer_value(ops, arg, syntax)?);
            Ok(pad_unsigned_number(&uint_digits(u, spec, syntax), spec))
        }
        b'p' => {
            // `%p` is Tcl's pointer-style hexadecimal conversion, always with
            // a lowercase `0x` prefix. Its width is LP64's pointer width on
            // every target, wasm32 included; see `pointer_bits`.
            let u =
                tcl_syntax::format::pointer_bits(spec.size, fixed_integer_value(ops, arg, syntax)?);
            Ok(pad_unsigned_number(&pointer_digits(u, spec), spec))
        }
        b'x' | b'X' | b'o' | b'b' => {
            let u = tcl_syntax::format::integer_width(spec.size, syntax)
                .unsigned(fixed_integer_value(ops, arg, syntax)?);
            Ok(pad_unsigned_number(&based_digits(u, spec, syntax), spec))
        }
        b'a' | b'A' | b'f' | b'e' | b'E' | b'g' | b'G' => {
            let x = ops.as_double(arg)?;
            // C renders through `snprintf`, whose `int` count cannot reach a
            // precision of `INT_MAX` digits.
            if spec.precision.is_some_and(|p| p >= MAX_RUNTIME_FIELD) {
                return Err(value_too_large());
            }
            Ok(pad_number(
                &float_digits(x, spec),
                x.is_sign_negative(),
                spec,
            ))
        }
        other => Err(CmdError::new(format!(
            "bad field specifier \"{}\"",
            char::from(other)
        ))),
    }
}

/// Render Tcl's `ll`/`L` bignum conversion without narrowing through `i64`.
fn render_bignum_spec<O: ValueOps>(
    ops: &mut O,
    spec: &Spec,
    arg: &O::Value,
    syntax: tcl_dialect::NumberSyntax,
    garbles_wide_min: bool,
) -> Result<String, CmdError> {
    let radix = match spec.verb {
        b'd' | b'i' | b'u' => Radix::Dec,
        b'o' => Radix::Oct,
        b'x' | b'X' => Radix::Hex,
        b'b' => Radix::Bin,
        _ => unreachable!("caller filters integer bignum conversions"),
    };
    let IntegerMagnitude {
        negative,
        mut digits,
    } = ops.integer_magnitude(arg, radix, syntax)?;
    if spec.verb == b'u' && negative {
        return Err(CmdError::with_error_code(
            "unsigned bignum format is invalid",
            "TCL FORMAT BADUNSIGNED",
        ));
    }
    if spec.verb == b'X' {
        digits.make_ascii_uppercase();
    }
    // `Tcl_NewBignumObj` demotes -2^63 to a wide, which the release spells.
    if garbles_wide_min
        && negative
        && radix == Radix::Dec
        && digits == i64::MIN.unsigned_abs().to_string()
    {
        "8".clone_into(&mut digits);
    }
    let nonzero = digits.bytes().any(|b| b != b'0');
    let prefix = alternate_prefix(spec, nonzero, syntax);
    digits = apply_radix_precision(digits, prefix, spec, syntax);
    Ok(pad_number(&digits, negative && spec.verb != b'u', spec))
}

/// Decimal digits (no sign) for an integer, honouring `.precision`.
fn int_digits(n: i64, spec: &Spec, syntax: tcl_dialect::NumberSyntax) -> String {
    apply_precision(n.unsigned_abs().to_string(), spec, syntax)
}

/// Decimal digits for an already-unsigned value, honouring `.precision`.
fn uint_digits(u: u64, spec: &Spec, syntax: tcl_dialect::NumberSyntax) -> String {
    apply_precision(u.to_string(), spec, syntax)
}

/// Digits for `x`/`X`/`o`/`b`, with the `#` alternate-form prefix.
fn based_digits(u: u64, spec: &Spec, syntax: tcl_dialect::NumberSyntax) -> String {
    // `u` already carries the conversion's width: the caller read the value's
    // low bits unsigned, which is why `%x` of a negative int prints its
    // two's-complement pattern, matching C's `format`.
    let body = match spec.verb {
        b'x' => format!("{u:x}"),
        b'X' => format!("{u:X}"),
        b'o' => format!("{u:o}"),
        _ => format!("{u:b}"),
    };
    let prefix = alternate_prefix(spec, u != 0, syntax);
    apply_radix_precision(body, prefix, spec, syntax)
}

/// Apply precision around a radix marker as Tcl's release grammar requires.
///
/// Tcl 8.x's legacy octal marker is a single leading `0`, which counts
/// toward integer precision. Tcl 9's two-byte `0o` marker, and the other
/// radix markers, remain outside the digit precision.
fn apply_radix_precision(
    digits: String,
    prefix: &str,
    spec: &Spec,
    syntax: tcl_dialect::NumberSyntax,
) -> String {
    if prefix == "0" {
        // The legacy marker is the zero digit itself for an octal zero. Do not
        // duplicate it, and retain it at `.0` where plain `%o` is empty on
        // Tcl 8.4.
        let marked = if digits == "0" {
            digits
        } else {
            format!("{prefix}{digits}")
        };
        let marked = apply_precision(marked, spec, syntax);
        if marked.is_empty() {
            "0".to_owned()
        } else {
            marked
        }
    } else {
        format!("{prefix}{}", apply_precision(digits, spec, syntax))
    }
}

/// Return the alternate-form radix marker for a conversion and release.
///
/// Tcl 8.5/8.6 retain the `0x`/`0X`/`0b` marker for zero. Tcl 8.4 and Jim
/// suppress it, as does Tcl 9, so this rule must be shared by the fixed-width
/// and bignum renderers.
fn alternate_prefix(spec: &Spec, nonzero: bool, syntax: tcl_dialect::NumberSyntax) -> &'static str {
    if !spec.flags.contains(FmtFlags::HASH) {
        return "";
    }
    let tcl9 = syntax.has_decimal_prefix();
    let tcl85 = matches!(syntax, tcl_dialect::NumberSyntax::Tcl85);
    let legacy_tcl = matches!(
        syntax,
        tcl_dialect::NumberSyntax::Tcl84 | tcl_dialect::NumberSyntax::Tcl85
    );
    match spec.verb {
        b'd' | b'i' if tcl9 && nonzero => "0d",
        b'x' if nonzero || tcl85 => "0x",
        b'X' if nonzero || tcl85 => {
            if tcl9 {
                "0x"
            } else {
                "0X"
            }
        }
        b'o' if nonzero || legacy_tcl => {
            if tcl9 {
                "0o"
            } else {
                "0"
            }
        }
        b'b' if nonzero || tcl85 => "0b",
        _ => "",
    }
}

/// Hexadecimal `%p` digits. Tcl preserves one zero digit even for an explicit
/// zero precision (`%.0p 0` → `0x0`), unlike the integer conversions.
fn pointer_digits(u: u64, spec: &Spec) -> String {
    let digits = format!("{u:x}");
    let digits = match spec.precision {
        Some(precision) if digits.len() < precision => {
            format!("{}{digits}", "0".repeat(precision - digits.len()))
        }
        _ => digits,
    };
    format!("0x{digits}")
}

/// Whether `verb` is a floating-point conversion.
///
/// `F` is **not** one, despite C: tclsh8.6.18 and tclsh9.0.4 both answer
/// `format %F 1.5` with `bad field specifier "F"`, and
/// [`tcl_syntax::format::is_verb`] agrees. It used to be listed here anyway,
/// which classified a `%F` as float for argument coercion and then dropped it
/// through `render_spec`'s float arm — unreachable only because the grammar
/// stopped it one layer earlier (#2077). This set and the renderer's arm are
/// now the same six-letter answer minus `F`.
fn is_float_verb(verb: u8) -> bool {
    matches!(verb, b'a' | b'A' | b'e' | b'E' | b'f' | b'g' | b'G')
}

/// Re-render a Rust exponent (`1.5e4` / `1.5e-4`) in C/Tcl style with an
/// explicit sign and at least two exponent digits (`1.5e+04` / `1.5e-04`).
fn c_style_exp(rust_e: &str) -> String {
    let Some(pos) = rust_e.find(['e', 'E']) else {
        return rust_e.to_string();
    };
    let e_char = &rust_e[pos..=pos];
    let mantissa = &rust_e[..pos];
    let exp: i32 = rust_e[pos + 1..].parse().unwrap_or(0);
    let sign = if exp < 0 { '-' } else { '+' };
    format!("{mantissa}{e_char}{sign}{:02}", exp.abs())
}

/// Magnitude digits for a float verb (sign handled by `pad_number`).
/// C's `%g` at its default precision, with the sign: what `snprintf` writes
/// for a finite or infinite double (`1.23457e+08`, `-0`, `inf`).
pub(crate) fn c_default_g(x: f64) -> String {
    let spec = Spec {
        flags: FmtFlags::empty(),
        width: None,
        precision: None,
        verb: b'g',
        width_star: false,
        precision_star: false,
        arg_index: None,
        size: None,
    };
    let digits = float_digits(x, &spec);
    if x.is_sign_negative() {
        format!("-{digits}")
    } else {
        digits
    }
}

fn float_digits(x: f64, spec: &Spec) -> String {
    let prec = spec.precision.unwrap_or(6);
    let m = x.abs();
    if !x.is_finite() {
        let uppercase = spec.verb.is_ascii_uppercase();
        return match (x.is_nan(), uppercase) {
            (true, true) => "NAN",
            (true, false) => "nan",
            (false, true) => "INF",
            (false, false) => "inf",
        }
        .to_owned();
    }
    match spec.verb {
        b'a' | b'A' => hex_float_digits(m, spec),
        b'f' | b'F' => {
            let mut out = format!("{m:.prec$}");
            if x.is_finite() && spec.flags.contains(FmtFlags::HASH) && !out.contains('.') {
                out.push('.');
            }
            out
        }
        b'e' => {
            let mut out = c_style_exp(&format!("{m:.prec$e}"));
            if x.is_finite()
                && spec.flags.contains(FmtFlags::HASH)
                && !out[..out.find('e').unwrap_or(out.len())].contains('.')
            {
                out.insert(out.find('e').unwrap_or(out.len()), '.');
            }
            out
        }
        b'E' => {
            let mut out = c_style_exp(&format!("{m:.prec$E}"));
            if x.is_finite()
                && spec.flags.contains(FmtFlags::HASH)
                && !out[..out.find('E').unwrap_or(out.len())].contains('.')
            {
                out.insert(out.find('E').unwrap_or(out.len()), '.');
            }
            out
        }
        // g/G (C semantics): precision P (0 → 1) is the number of significant
        // digits. Using the decimal exponent X (from an %e render at P-1
        // fractional digits), pick %e when X < -4 or X >= P, else %f with
        // P-1-X fractional digits; then strip trailing zeros / a bare `.`
        // (unless the `#` alternate form keeps them).
        _ => {
            let p = prec.max(1);
            let upper = spec.verb == b'G';
            let probe = format!("{m:.*e}", p - 1);
            let exp: i32 = probe
                .find('e')
                .and_then(|i| probe[i + 1..].parse().ok())
                .unwrap_or(0);
            let keep_zeros = spec.flags.contains(FmtFlags::HASH);
            if exp < -4 || exp >= i32::try_from(p).unwrap_or(i32::MAX) {
                let body = c_style_exp(&format!("{m:.*e}", p - 1));
                let mut out = if keep_zeros { body } else { trim_g_exp(&body) };
                if x.is_finite() && keep_zeros {
                    let exponent = out.find(['e', 'E']).unwrap_or(out.len());
                    if !out[..exponent].contains('.') {
                        out.insert(exponent, '.');
                    }
                }
                if upper { out.replace('e', "E") } else { out }
            } else {
                let fprec = usize::try_from(i32::try_from(p).unwrap_or(0) - 1 - exp).unwrap_or(0);
                let body = format!("{m:.fprec$}");
                if keep_zeros {
                    if body.contains('.') {
                        body
                    } else {
                        format!("{body}.")
                    }
                } else if !body.contains('.') {
                    body
                } else {
                    body.trim_end_matches('0').trim_end_matches('.').to_string()
                }
            }
        }
    }
}

/// C's hexadecimal float spelling uses the binary exponent and exact
/// fraction bits. Round a shorter requested fraction to nearest, ties to
/// even, retaining a leading 2 if rounding carries out of the fraction.
fn hex_float_digits(magnitude: f64, spec: &Spec) -> String {
    const FRACTION_BITS: usize = 52;
    const FRACTION_DIGITS: usize = FRACTION_BITS / 4;
    let bits = magnitude.to_bits();
    let biased = i32::try_from(bits >> FRACTION_BITS).expect("nonnegative binary64 exponent");
    let mut significand = bits & ((1 << FRACTION_BITS) - 1);
    let exponent = if biased != 0 {
        significand |= 1 << FRACTION_BITS;
        biased - 1023
    } else if significand == 0 {
        0
    } else {
        -1022
    };
    let precision = spec.precision.unwrap_or(FRACTION_DIGITS);
    let fraction_digits = precision.min(FRACTION_DIGITS);
    let discarded_bits = 4 * (FRACTION_DIGITS - fraction_digits);
    if discarded_bits != 0 {
        let halfway = 1 << (discarded_bits - 1);
        let discarded = significand & ((halfway << 1) - 1);
        significand >>= discarded_bits;
        if discarded > halfway || (discarded == halfway && significand & 1 == 1) {
            significand += 1;
        }
    }
    let width = fraction_digits + 1;
    let digits = if spec.verb == b'A' {
        format!("{significand:0width$X}")
    } else {
        format!("{significand:0width$x}")
    };
    let (lead, fraction) = digits.split_at(1);
    let fraction = if spec.precision.is_none() {
        fraction.trim_end_matches('0')
    } else {
        fraction
    };
    let extra_zeros = precision - fraction_digits;
    let mut result = format!("0x{lead}");
    if !fraction.is_empty() || extra_zeros != 0 || spec.flags.contains(FmtFlags::HASH) {
        result.push('.');
        result.push_str(fraction);
        result.extend(std::iter::repeat_n('0', extra_zeros));
    }
    write!(result, "p{exponent:+}").expect("writing to a String cannot fail");
    result
}

/// Trim trailing mantissa zeros (and a bare `.`) from a C-style `%e` body
/// without disturbing the exponent: `1.20000e+06` → `1.2e+06`,
/// `1.00000e+06` → `1e+06`.
fn trim_g_exp(body: &str) -> String {
    let Some(epos) = body.find(['e', 'E']) else {
        return body.to_string();
    };
    let (mantissa, exp) = body.split_at(epos);
    let trimmed = if mantissa.contains('.') {
        mantissa.trim_end_matches('0').trim_end_matches('.')
    } else {
        mantissa
    };
    format!("{trimmed}{exp}")
}

/// Left-pad `mag` with `0` up to `.precision` digits. Tcl 8.5+ and Tcl 9
/// integer conversions keep one zero digit when precision is zero, including
/// dynamic `.*` precision; Tcl 8.4 and Jim render that legacy case as empty.
fn apply_precision(mag: String, spec: &Spec, syntax: tcl_dialect::NumberSyntax) -> String {
    match spec.precision {
        Some(p) if mag.len() < p => format!("{}{mag}", "0".repeat(p - mag.len())),
        Some(0)
            if mag == "0"
                && matches!(
                    syntax,
                    tcl_dialect::NumberSyntax::Tcl85 | tcl_dialect::NumberSyntax::Tcl90
                ) =>
        {
            mag
        }
        Some(0) if mag == "0" => String::new(),
        _ => mag,
    }
}

/// Apply the sign prefix (`-`/`+`/space) and width to a numeric body.
fn pad_number(body: &str, negative: bool, spec: &Spec) -> String {
    let sign = if negative {
        "-"
    } else if spec.flags.contains(FmtFlags::PLUS) {
        "+"
    } else if spec.flags.contains(FmtFlags::SPACE) {
        " "
    } else {
        ""
    };
    let Some(width) = spec.width else {
        return format!("{sign}{body}");
    };
    let len = sign.len() + body.len();
    if len >= width {
        return format!("{sign}{body}");
    }
    let pad = width - len;
    let float = is_float_verb(spec.verb);
    // C's `printf` family always uses spaces for infinities and NaNs, even
    // when the `0` flag is present. The float renderer supplies these compact
    // spellings as the complete magnitude body.
    let nonfinite = float && matches!(body, "inf" | "INF" | "nan" | "NAN");
    let zero = spec.flags.contains(FmtFlags::ZERO) && !nonfinite;
    if zero && !float && spec.precision.is_none() {
        let (prefix, rest) = numeric_prefix(body);
        format!("{sign}{prefix}{}{rest}", "0".repeat(pad))
    } else if spec.flags.contains(FmtFlags::MINUS) {
        format!("{sign}{body}{}", " ".repeat(pad))
    } else if zero && (spec.precision.is_none() || float) {
        // C ignores the `0` flag with an explicit precision for *integer*
        // conversions, but a float's precision is its fraction width, so `0`
        // still pads (`%08.2f 3.14` → `00003.14`).
        let (prefix, rest) = numeric_prefix(body);
        format!("{sign}{prefix}{}{rest}", "0".repeat(pad))
    } else {
        format!("{}{sign}{body}", " ".repeat(pad))
    }
}

/// Apply width to a fixed-width unsigned conversion.
///
/// C Tcl accepts `+` and space on fixed-width unsigned conversions, but does
/// not render either sign. Unbounded `ll`/`L` conversions use `pad_number`
/// directly because they retain those signs.
fn pad_unsigned_number(body: &str, spec: &Spec) -> String {
    let mut unsigned_spec = *spec;
    unsigned_spec.flags.remove(FmtFlags::PLUS | FmtFlags::SPACE);
    pad_number(body, false, &unsigned_spec)
}

/// Apply width / left-justify to a string conversion.
fn render_field<O: ValueOps>(
    ops: &mut O,
    spec: &Spec,
    arg: &O::Value,
    (syntax, model, garbles_wide_min): Rendering,
    legacy_precision: Option<i64>,
    out: &mut Vec<u8>,
) -> Result<(), CmdError> {
    if let Some(size) = spec.size {
        reject_unknown_modifier(size, syntax)?;
    }
    if let Some(precision) = legacy_precision {
        let modifier = match spec.verb {
            b'd' | b'i' | b'u' | b'o' | b'x' | b'X' => {
                fixed_integer_value(ops, arg, syntax)?;
                Some(if spec.size == Some(SizeModifier::Short) {
                    "h"
                } else {
                    "l"
                })
            }
            b'f' | b'e' | b'E' | b'g' | b'G' => {
                ops.as_double(arg)?;
                Some(if spec.size == Some(SizeModifier::Short) {
                    "h"
                } else {
                    ""
                })
            }
            _ => None,
        };
        if let Some(modifier) = modifier {
            let rendered = legacy_precision_format(spec, modifier, precision);
            out.extend_from_slice(rendered.as_bytes());
            return Ok(());
        }
    }
    match spec.verb {
        b's' => render_text(&ops.as_text(arg), spec, model, out),
        b'c' => {
            let n = u32::try_from(ops.as_c_int(arg)?).unwrap_or(0xfffd);
            let n = match model {
                tcl_dialect::StringCharacterModel::Utf16CodeUnits if n <= 0xffff => n,
                tcl_dialect::StringCharacterModel::Utf16CodeUnits
                | tcl_dialect::StringCharacterModel::BmpCharsElseUtf8Bytes
                    if n > 0xffff =>
                {
                    0xfffd
                }
                _ => u32::from(char::from_u32(n).unwrap_or(char::REPLACEMENT_CHARACTER)),
            };
            render_text(&TclText::from_codepoints([n]), spec, model, out);
        }
        _ => {
            out.extend_from_slice(
                render_spec(ops, spec, arg, syntax, garbles_wide_min)?.as_bytes(),
            );
        }
    }
    Ok(())
}

/// Tcl 8.4 passes a literal negative precision to the C formatter. The
/// reference renders that malformed numeric conversion as a format string.
fn legacy_precision_format(spec: &Spec, modifier: &str, precision: i64) -> String {
    let flags = spec.flags;
    let mut out = String::from("%");
    if flags.contains(FmtFlags::HASH) {
        out.push('#');
    }
    if flags.contains(FmtFlags::PLUS) {
        out.push('+');
    } else if flags.contains(FmtFlags::SPACE) {
        out.push(' ');
    }
    if flags.contains(FmtFlags::MINUS) {
        out.push('-');
    } else if flags.contains(FmtFlags::ZERO) {
        out.push('0');
    }
    if let Some(width) = spec.width.filter(|&width| width != 0) {
        write!(out, "{}", width.min(TCL84_MAX_FIELD_WIDTH))
            .expect("writing to a String cannot fail");
    }
    let verb = if spec.verb == b'i' {
        'd'
    } else {
        char::from(spec.verb)
    };
    write!(out, ".0{precision}{modifier}{verb}").expect("writing to a String cannot fail");
    out
}

fn render_text(
    text: &TclText,
    spec: &Spec,
    model: tcl_dialect::StringCharacterModel,
    out: &mut Vec<u8>,
) {
    let len = text.char_len(model);
    let count = if spec.verb == b's' {
        spec.precision.unwrap_or(len).min(len)
    } else {
        len
    };
    let pad = spec.width.unwrap_or(0).saturating_sub(count);
    let pad_byte = if spec.flags.contains(FmtFlags::ZERO) {
        b'0'
    } else {
        b' '
    };
    if !spec.flags.contains(FmtFlags::MINUS) {
        out.extend(std::iter::repeat_n(pad_byte, pad));
    }
    if count == len {
        out.extend_from_slice(text.as_bytes());
    } else {
        let truncated = TclText::from_codepoints(text.index_units(model).into_iter().take(count));
        out.extend_from_slice(truncated.as_bytes());
    }
    if spec.flags.contains(FmtFlags::MINUS) {
        out.extend(std::iter::repeat_n(pad_byte, pad));
    }
}

/// Split a numeric body's radix prefix from its digits so zero padding lands
/// after the sign and prefix, as in C Tcl (`%#08x` → `0x0000002a`).
fn numeric_prefix(body: &str) -> (&str, &str) {
    if body.len() >= 2
        && body.as_bytes()[0] == b'0'
        && matches!(body.as_bytes()[1], b'b' | b'd' | b'o' | b'x' | b'X')
    {
        body.split_at(2)
    } else {
        ("", body)
    }
}

#[cfg(test)]
mod tests {
    use tcl_dialect::TclVersion;
    use tcl_syntax::value::{ValueError, ValueOps};

    /// Strings as values, with `i64` integers: enough for fixed-width
    /// conversions, and free of any host-width type.
    struct StrOps;

    impl ValueOps for StrOps {
        type Value = String;
        fn new_str(&mut self, s: &str) -> String {
            s.to_owned()
        }
        fn new_int(&mut self, n: i64) -> String {
            n.to_string()
        }
        fn new_double(&mut self, f: f64) -> String {
            tcl_syntax::number::format_double(f)
        }
        fn new_bool(&mut self, b: bool) -> String {
            (if b { "1" } else { "0" }).to_owned()
        }
        fn new_list(&mut self, items: Vec<String>) -> String {
            items.join(" ")
        }
        fn as_str(&mut self, v: &String) -> std::rc::Rc<str> {
            std::rc::Rc::from(v.as_str())
        }
        fn as_int(&mut self, v: &String) -> Result<i64, ValueError> {
            v.parse().map_err(|_| ValueError::NotInteger(v.clone()))
        }
        fn as_double(&mut self, v: &String) -> Result<f64, ValueError> {
            v.parse().map_err(|_| ValueError::NotInteger(v.clone()))
        }
        fn as_bool(&mut self, _v: &String) -> Result<bool, ValueError> {
            Ok(false)
        }
        fn list_elements(&mut self, v: &String) -> Result<Vec<String>, ValueError> {
            Ok(v.split_whitespace().map(str::to_owned).collect())
        }
    }

    fn render(release: TclVersion, words: &[&str]) -> String {
        let args: Vec<String> = words.iter().map(|&w| w.to_owned()).collect();
        super::format_cmd_for_release(&mut StrOps, &args, release)
            .unwrap_or_else(|err| panic!("{words:?}: {err:?}"))
    }

    /// 8.5 takes `%d`'s digits for `INT64_MIN` from its garbled integer
    /// spelling; 8.4 and 8.6 print them (#2485, tclsh 8.4.20/8.5.19/8.6.18).
    #[test]
    fn only_8_5_formats_int64_min_through_its_integer_spelling() {
        let min = "-9223372036854775808";
        for (release, template, expected) in [
            (
                TclVersion::V8_4,
                "%d %05d %x",
                format!("{min} {min} 8000000000000000"),
            ),
            (
                TclVersion::V8_5,
                "%d %05d %.3d %+d %x %lld %llx",
                "-8 -0008 -008 -8 8000000000000000 -8 -8000000000000000".to_owned(),
            ),
            (
                TclVersion::V8_6,
                "%d %05d %lld %llx",
                format!("{min} {min} {min} -8000000000000000"),
            ),
        ] {
            let mut args = vec![template.to_owned()];
            args.resize(template.matches('%').count() + 1, min.to_owned());
            let rendered = super::format_cmd_for_release(&mut StrOps, &args, release)
                .unwrap_or_else(|err| panic!("{release:?}: {err:?}"));
            assert_eq!(rendered, expected, "{release:?}");
        }
    }

    /// #2163: the renderer's ABI-dependent widths are LP64's whatever it is
    /// compiled for, so these hold on a wasm32 build as on the LP64 tclsh
    /// (8.6.18 / 9.0.4) the vectors come from.
    #[test]
    fn abi_dependent_widths_do_not_follow_the_compile_target_issue_2163() {
        for (words, expected) in [
            (&["%p", "4294967296"][..], "0x100000000"),
            (&["%Ip", "-1"], "0xffffffffffffffff"),
            (&["%hp", "65537"], "0x0"),
            (&["%zd", "4294967296"], "4294967296"),
            (&["%td", "-4294967297"], "-4294967297"),
            (&["%zx", "-1"], "ffffffffffffffff"),
            (&["%tu", "-1"], "18446744073709551615"),
            (&["%d", "4294967296"], "0"),
        ] {
            assert_eq!(render(TclVersion::V9_0, words), expected, "{words:?}");
        }
        for (words, expected) in [
            (&["%d", "4294967296"][..], "4294967296"),
            (&["%u", "-1"], "18446744073709551615"),
            (&["%x", "-1"], "ffffffffffffffff"),
        ] {
            for release in [TclVersion::V8_4, TclVersion::V8_5, TclVersion::V8_6] {
                assert_eq!(render(release, words), expected, "{release:?} {words:?}");
            }
        }
    }
}

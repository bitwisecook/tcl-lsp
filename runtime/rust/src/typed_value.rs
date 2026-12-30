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

//! **The typed-scalar read seam** — one owner for "read this `TclObj` as an
//! integer / double / boolean", with C Tcl's exact message and error code.
//!
//! This is the runtime half of the `Tcl_Get{Int,Long,WideInt,Double,Boolean}FromObj`
//! family. Three properties define it, and every consumer gets all three by
//! coming through here rather than re-deriving one:
//!
//! 1. **Write-back.** A successful read caches the parsed internal rep onto the
//!    object ([`crate::obj::may_cache_parsed_rep`] owns the policy, which is C's:
//!    convert in place, keep the string rep). A loop reading the same variable
//!    parses its spelling once, not once per iteration.
//! 2. **The boolean words come from one table.** Boolean acceptance is
//!    [`tcl_syntax::boolean`]'s — the shared owner named in the semantic owner
//!    map — so `tru`, `ye`, `of` and the ambiguous `o` behave identically
//!    everywhere in the runtime instead of in as many private `match` arms as
//!    there are call sites.
//! 3. **The failure text is C's**, including the `a list` rendering
//!    ([`tcl_syntax::list::describe_bad_value`], `tclStrToD.c`'s `formaterr`)
//!    and the `-errorcode` the same site sets.
//!
//! `boolean` implements the **boolean-context** acceptor
//! ([`tcl_syntax::boolean::truthiness`]): a boolean word, else any number
//! compared against zero. That is `Tcl_GetBooleanFromObj`, the acceptor behind
//! `if`, `while`, and `expr`'s `?:`/`&&`/`||`/`!` — not the stricter
//! `string is boolean` one.

use crate::obj::{self, TclObj};

/// A failed typed read: C's interpreter result and its `-errorcode` list text.
pub(crate) struct TypedError {
    /// The message C leaves as the interpreter result.
    pub message: Vec<u8>,
    /// The `-errorcode` list C sets alongside it.
    pub code: &'static [u8],
}

impl TypedError {
    /// C's integer overflow: `integer value too large to represent`, with the
    /// message as the third word of `ARITH IOVERFLOW {…}`.
    pub(crate) fn overflow() -> Self {
        Self {
            message: tcl_syntax::expr::errors::IOVERFLOW_MESSAGE
                .as_bytes()
                .to_vec(),
            code: tcl_syntax::expr::errors::IOVERFLOW_CODE.as_bytes(),
        }
    }

    pub(crate) fn is_overflow(&self) -> bool {
        self.code == tcl_syntax::expr::errors::IOVERFLOW_CODE.as_bytes()
    }

    /// `expected <what> but got <value>` + `TCL VALUE NUMBER` — the error
    /// `TclParseNumber`'s `formaterr` raises for every unparsable spelling.
    fn expected(what: &str, obj: *mut TclObj) -> Self {
        let bytes = obj::bytes_of(obj);
        let text = String::from_utf8_lossy(&bytes);
        let mut message = format!("expected {what} but got ").into_bytes();
        let described = if what == "integer" {
            tcl_syntax::list::describe_bad_integer(&text)
        } else {
            tcl_syntax::list::describe_bad_number(&text, tcl_syntax::number::runtime_release())
        };
        message.extend_from_slice(described.as_bytes());
        TypedError {
            message,
            code: b"TCL VALUE NUMBER",
        }
    }
}

/// The code `tclObj.c` sets when an integer read meets an object holding a
/// double.
pub(crate) const HELD_DOUBLE_CODE: &[u8] = b"TCL VALUE INTEGER";

/// Read `obj` as a Tcl wide integer — `Tcl_GetWideIntFromObj`.
///
/// A double-typed object is refused under C's own wording and `TCL VALUE
/// INTEGER` code (`tclObj.c`); an integer past the wide range is C's
/// [`TypedError::overflow`]; anything else unparsable is `TclParseNumber`'s
/// `TCL VALUE NUMBER`.
pub(crate) fn wide_int(obj: *mut TclObj) -> Result<i64, TypedError> {
    if let Some(error) = held_double(obj) {
        return Err(error);
    }
    read_wide_int(obj)
}

/// The wide integer `obj` already holds, read without its spelling, which
/// 8.4 and 8.5 garble at `INT64_MIN` (`-8`).
pub(crate) fn held_wide(obj: *mut TclObj) -> Option<i64> {
    (obj::obj_type_ptr(obj) == &obj::TCL_INT_TYPE).then(|| obj::wide_of(obj))
}

/// The double a double read (`Tcl_GetDoubleFromObj`) takes from the number
/// `obj` already holds, with no string read: a held double, or a held wide
/// integer where the release widens it
/// ([`tcl_syntax::number::double_read_widens_held_int`]).
pub(crate) fn held_number_double(obj: *mut TclObj) -> Option<f64> {
    let type_ptr = obj::obj_type_ptr(obj);
    if type_ptr == &obj::TCL_INT_TYPE {
        tcl_syntax::number::double_read_widens_held_int().then(|| obj::wide_of(obj) as f64)
    } else if type_ptr == &obj::TCL_DOUBLE_TYPE {
        Some(obj::double_of(obj))
    } else {
        None
    }
}

/// The refusal every integer read makes of an object already holding a
/// double, before any reparse of its spelling (`tclObj.c`).
pub(crate) fn held_double(obj: *mut TclObj) -> Option<TypedError> {
    if obj::obj_type_ptr(obj) != &obj::TCL_DOUBLE_TYPE {
        return None;
    }
    Some(no_integer(obj))
}

/// `expected integer but got "<value>"`, the value whole.
fn no_integer(obj: *mut TclObj) -> TypedError {
    let mut message = b"expected integer but got \"".to_vec();
    message.extend_from_slice(&obj::bytes_of(obj));
    message.push(b'"');
    TypedError {
        message,
        code: HELD_DOUBLE_CODE,
    }
}

/// Read `obj` as C Tcl reads a 64-bit `long` (`Tcl_GetLongFromObj` on an LP64
/// host): a wide integer, or an integer past the wide range that is not
/// negative and fits 64 bits unsigned, taken modulo 2^64 as C's `(long)` of an
/// `unsigned long` takes it, so `18446744073709551615` reads -1. Past 64 bits,
/// or below the wide range, it is the overflow [`wide_int`] reports.
pub(crate) fn wide_int_modulo_unsigned(obj: *mut TclObj) -> Result<i64, TypedError> {
    match wide_int(obj) {
        Err(error) if error.is_overflow() => unsigned_past_wide(obj).ok_or(error),
        read => read,
    }
}

/// Read `obj` as C Tcl reads a `long` (`Tcl_GetLongFromObj`) on this target,
/// as a wide integer for the caller to narrow. Where `long` is 32 bits
/// (`wasm32`), an integer from `LONG_MIN` to `ULONG_MAX`, which the caller
/// truncates; where it is 64 bits, [`wide_int_modulo_unsigned`]. Anything else
/// is the overflow.
pub(crate) fn long(obj: *mut TclObj) -> Result<i64, TypedError> {
    if core::mem::size_of::<core::ffi::c_long>() == 4 {
        let wide = wide_int(obj)?;
        if (i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(&wide) {
            Ok(wide)
        } else {
            Err(TypedError::overflow())
        }
    } else {
        wide_int_modulo_unsigned(obj)
    }
}

/// Read `obj` as a C `int` — `Tcl_GetIntFromObj`, the read behind every
/// `int`-typed count, level and option value: a [`long`] narrowed as C narrows
/// it ([`tcl_syntax::value::narrow_to_c_int`]), so `4294967295` reads -1 and
/// `4294967296` is the overflow.
pub(crate) fn int(obj: *mut TclObj) -> Result<i32, TypedError> {
    tcl_syntax::value::narrow_to_c_int(long(obj)?).map_err(|_| TypedError::overflow())
}

/// Check `obj` is an integer of any size — `Tcl_GetBignumFromObj`'s acceptance,
/// with [`wide_int`]'s refusal for anything else.
pub(crate) fn integer(obj: *mut TclObj) -> Result<(), TypedError> {
    match wide_int(obj) {
        Err(error) if !error.is_overflow() => Err(error),
        _ => Ok(()),
    }
}

/// Check `incr`'s stored value and `increment` as `TclIncrObj` checks them: a
/// non-number is refused before a non-integer, the stored value before the
/// increment at each step. 8.4 reads a wide integer, the increment first
/// (`Tcl_IncrObjCmd`). The refusal says whether it is of the increment.
pub(crate) fn incr_operands(
    current: Option<*mut TclObj>,
    increment: Option<*mut TclObj>,
) -> Result<(), (TypedError, bool)> {
    let operands = || {
        let current = current.map(|obj| (obj, false));
        current.into_iter().chain(increment.map(|obj| (obj, true)))
    };
    if tcl_syntax::number::runtime_release() == Some(tcl_dialect::TclVersion::V8_4) {
        return operands().rev().try_for_each(|(obj, is_increment)| {
            wide_int(obj)
                .map(drop)
                .map_err(|error| (error, is_increment))
        });
    }
    let is_number = |obj| integer(obj).is_ok() || double(obj).is_ok();
    let refused = operands()
        .find(|&(obj, _)| !is_number(obj))
        .or_else(|| operands().find(|&(obj, _)| integer(obj).is_err()));
    refused.map_or(Ok(()), |(obj, is_increment)| {
        Err((incr_refusal(obj), is_increment))
    })
}

/// Why `TclIncrObj` refuses the operand `obj`: a number that is no integer is
/// refused as the double it then holds (`TCL VALUE INTEGER`) and anything
/// else as unparsable. 8.6 rereads either with `Tcl_GetIntFromObj`.
fn incr_refusal(obj: *mut TclObj) -> TypedError {
    if tcl_syntax::number::runtime_release() == Some(tcl_dialect::TclVersion::V8_6) {
        return no_integer(obj);
    }
    integer(obj).expect_err("a refused operand is no integer")
}

impl From<TypedError> for tcl_cmd_core::CmdError {
    fn from(error: TypedError) -> Self {
        let code = String::from_utf8_lossy(error.code).into_owned();
        Self::with_error_code(String::from_utf8_lossy(&error.message).into_owned(), code)
    }
}

/// The bits of `obj`'s integer spelling as an `i64`, when the value is past the
/// wide range, not negative, and fits 64 bits unsigned.
fn unsigned_past_wide(obj: *mut TclObj) -> Option<i64> {
    let bytes = obj::bytes_of(obj);
    let text = core::str::from_utf8(&bytes).ok()?;
    match tcl_syntax::number::parse_whole(text)? {
        tcl_syntax::number::Number::Big {
            negative: false,
            radix,
            digits,
        } => u64::from_str_radix(&digits, radix as u32)
            .ok()
            // C's `(long)` of an `unsigned long`: the same 64 bits.
            .map(|value| value as i64),
        _ => None,
    }
}

/// Read `obj` as a Tcl double — `Tcl_GetDoubleFromObj`. An integer or bignum
/// widens; `NaN` is a value here (the boolean context is where it is an error).
pub(crate) fn double(obj: *mut TclObj) -> Result<f64, TypedError> {
    read_double(obj).ok_or_else(|| TypedError::expected("floating-point number", obj))
}

/// Read `obj` as a Tcl boolean in **boolean context** —
/// `Tcl_GetBooleanFromObj`, the acceptor `if`/`while`/`expr`'s logical
/// operators use.
///
/// A boolean word (or unique prefix: `tru`, `ye`, `of`; the ambiguous `o` is
/// refused) resolves to its value; otherwise any number is compared against
/// zero, with the numeric read taking the typed rep when the object already has
/// one and caching one when it does not. `NaN` is C's domain error, not a
/// truthy value.
pub(crate) fn boolean(obj: *mut TclObj) -> Result<bool, TypedError> {
    let bytes = obj::bytes_of(obj);
    let text = String::from_utf8_lossy(&bytes);
    // The words first: they are release-invariant and never numeric, so this
    // never disturbs an object's rep. C's `ParseBoolean` matches them
    // untrimmed; only the numeric fallback skips whitespace.
    if let Some(value) = tcl_syntax::boolean::parse_boolean_word(&text) {
        return Ok(value);
    }
    match read_double(obj) {
        Some(value) if value.is_nan() && !computes_with_nan() => Err(TypedError {
            message: b"floating point value is Not a Number".to_vec(),
            code: b"TCL VALUE DOUBLE NAN",
        }),
        // Comparing the double widening against zero is exact for every value
        // the tower produces: a bignum is non-zero by construction, and no
        // integer rounds to zero under widening.
        Some(value) => Ok(value != 0.0),
        // 8.4 refuses a range spelling as a number but its boolean read
        // takes the double `strtod` rounded it to, or reads a bad octal in
        // decimal.
        None => {
            let syntax = tcl_syntax::number::runtime_syntax();
            tcl_syntax::number::refused_range_double(&text, syntax)
                .or_else(|| {
                    let release = tcl_syntax::number::runtime_release();
                    (release == Some(tcl_dialect::TclVersion::V8_4))
                        .then(tcl_syntax::number::reads::NumberRead::for_runtime)
                        .and_then(|reader| reader.double_word(&text).ok())
                })
                .map(|value| value != 0.0)
                .ok_or_else(|| TypedError::expected("boolean value", obj))
        }
    }
}

/// Whether a NaN is a double like any other to the runtime: in 8.4.
pub(crate) fn computes_with_nan() -> bool {
    tcl_syntax::number::runtime_release() == Some(tcl_dialect::TclVersion::V8_4)
}

/// [`boolean`] over a raw spelling, for a caller that holds bytes rather than an
/// object — the same shared acceptor
/// ([`tcl_syntax::boolean::truthiness`]: a boolean word, else any number
/// against zero), minus the write-back there is no object to perform.
pub(crate) fn boolean_bytes(bytes: &[u8]) -> Result<bool, TypedError> {
    let text = String::from_utf8_lossy(bytes);
    tcl_syntax::boolean::truthiness(&text).ok_or_else(|| {
        let mut message = b"expected boolean value but got ".to_vec();
        message.extend_from_slice(
            tcl_syntax::list::describe_bad_number(&text, tcl_syntax::number::runtime_release())
                .as_bytes(),
        );
        TypedError {
            message,
            code: b"TCL VALUE NUMBER",
        }
    })
}

/// The wide-integer classification over the numeric tower.
#[cfg(have_tommath)]
fn read_wide_int(obj: *mut TclObj) -> Result<i64, TypedError> {
    use crate::bignum::WideRead;
    match crate::bignum::read_wide(obj) {
        WideRead::Wide(value) => Ok(value),
        WideRead::Overflow => Err(TypedError::overflow()),
        WideRead::NotInteger | WideRead::NotNumeric => Err(TypedError::expected("integer", obj)),
    }
}

/// The double read over the numeric tower.
#[cfg(have_tommath)]
fn read_double(obj: *mut TclObj) -> Option<f64> {
    crate::bignum::read_double(obj)
}

/// Without the tower (a wasm build whose libtommath cross-compile was
/// unavailable) the same classification runs over the shared number grammar
/// alone: the typed reps still short-circuit, a beyond-wide integer is the same
/// overflow, and the write-back still happens for the two reps this build has.
#[cfg(not(have_tommath))]
fn read_wide_int(obj: *mut TclObj) -> Result<i64, TypedError> {
    use tcl_syntax::number::Number;
    if obj::obj_type_ptr(obj) == &obj::TCL_INT_TYPE {
        return Ok(obj::wide_of(obj));
    }
    match parse_string_rep(obj) {
        Some(Number::Int(value)) => {
            obj::cache_wide_rep(obj, value);
            Ok(value)
        }
        Some(Number::Big { .. }) => Err(TypedError::overflow()),
        _ => Err(TypedError::expected("integer", obj)),
    }
}

/// [`read_double`] without the numeric tower — see [`read_wide_int`]'s note.
#[cfg(not(have_tommath))]
fn read_double(obj: *mut TclObj) -> Option<f64> {
    use tcl_syntax::number::Number;
    let type_ptr = obj::obj_type_ptr(obj);
    if type_ptr == &obj::TCL_INT_TYPE {
        return Some(obj::wide_of(obj) as f64);
    }
    if type_ptr == &obj::TCL_DOUBLE_TYPE {
        return Some(obj::double_of(obj));
    }
    match parse_string_rep(obj)? {
        Number::Int(value) => {
            obj::cache_wide_rep(obj, value);
            Some(value as f64)
        }
        Number::Double(value) => {
            obj::cache_double_rep(obj, value);
            Some(value)
        }
        // A parsed `Big` is beyond `i64`, but it still has a real double
        // widening: C answers `1e23` for `99999999999999999999999`, not an
        // infinity, and only overflows past `f64`'s range. Reporting ±Inf
        // for every `Big` would be correct for the boolean read above, which
        // only wants sign and non-zeroness, but wrong here: this is what
        // `tcl_codegen_value_get_double` returns.
        Number::Big {
            negative,
            radix,
            digits,
        } => {
            let magnitude = big_magnitude_as_double(radix, &digits);
            Some(if negative { -magnitude } else { magnitude })
        }
        Number::Nan { .. } => Some(f64::NAN),
    }
}

/// Widen a beyond-wide magnitude to `f64` without a bignum — the tower-less
/// stand-in for `mp_get_double`.
///
/// A decimal magnitude goes through Rust's own parser, which is correctly
/// rounded and answers infinity exactly where the value really is past
/// `f64::MAX`. A power-of-two radix folds digit by digit: every scaling step
/// is an exact binary shift, so only the digit additions round, and each of
/// those is below the running value's ULP once the magnitude passes `2^53`.
#[cfg(not(have_tommath))]
fn big_magnitude_as_double(radix: tcl_syntax::number::Radix, digits: &str) -> f64 {
    let base = radix as u32;
    if base == 10 {
        return digits.parse::<f64>().unwrap_or(f64::INFINITY);
    }
    let scale = f64::from(base);
    digits.chars().fold(0.0_f64, |acc, digit| {
        acc * scale + f64::from(digit.to_digit(base).unwrap_or(0))
    })
}

/// The shared number grammar over an object's string rep (tower-less build).
#[cfg(not(have_tommath))]
fn parse_string_rep(obj: *mut TclObj) -> Option<tcl_syntax::number::Number> {
    let bytes = obj::bytes_of(obj);
    let text = core::str::from_utf8(&bytes).ok()?;
    if tcl_syntax::number::refused_range_double(text, tcl_syntax::number::runtime_syntax())
        .is_some()
    {
        return None;
    }
    tcl_syntax::number::parse_whole(text)
}

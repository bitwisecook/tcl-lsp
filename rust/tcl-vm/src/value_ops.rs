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

//! `ValueOps` for the VM — binds the portable `tcl-cmd-core` command logic to
//! the VM's `Rc<Obj>` value model.
//!
//! Value construction needs no interpreter state, so the seam is implemented
//! directly on [`Vm`] (the natural `ops` object a builtin already holds). The
//! copy-on-write asymmetry is explicit: the `Rc`-handle model cannot grow a
//! buffer in place, so [`ValueOps::try_append_bytes_in_place`] /
//! [`ValueOps::try_list_append_in_place`] keep their default (`false`) and
//! callers build a fresh value — the contrast with the WASM runtime's amortised
//! in-place growth that the contract is designed around. The VM's value is a
//! UTF-8 `Rc<str>`, so `as_bytes`/`new_bytes` use their (string-rep) defaults.

use std::rc::Rc;

use tcl_syntax::number::{self, Number, Radix};
use tcl_syntax::value::{IntegerMagnitude, ValueError, ValueOps};

use crate::interp::Vm;
use crate::value::Value;

/// `incr` / `dict incr` addition over the same integer tower `expr` uses: a
/// sum past `i64` promotes to `i128` (e.g. `incr` at `i64::MAX` yields
/// `9223372036854775808`), and one past `i128` promotes to an
/// **arbitrary-precision bignum** rather than erroring — matching tclsh.
/// A free function so the
/// `dict incr` paths (command and `DICT_INCR_IMM` opcode) share it without
/// needing the [`ValueOps`] receiver.
pub(crate) fn int_add(a: Option<&Value>, b: &Value) -> Result<Value, ValueError> {
    // 8.4's integers are 64 bits and wrap.
    if tcl_syntax::number::runtime_syntax().wraps_wide_integers() {
        let read = |v: &Value| v.as_int().map_err(|error| int_refusal(v, &error));
        let x = a.map_or(Ok(0), read)?;
        return Ok(Value::int(x.wrapping_add(read(b)?)));
    }
    // Fast `i128` tier: both operands fit and the sum doesn't overflow.
    let x_small = a.map_or(Some(0), Value::as_i128);
    if let (Some(x), Some(y)) = (x_small, b.as_i128())
        && let Some(sum) = x.checked_add(y)
    {
        return Ok(crate::expr::int_value(sum));
    }
    // Bignum tier: an operand (or the sum) exceeds `i128`. A non-integer
    // operand is the `TclIncrObj` refusal — the stored value's error
    // surfacing before the increment's, as in C.
    let to_big = |v: &Value| crate::expr::value_as_bigint(v).ok_or_else(|| incr_refusal(v));
    let xb = match a {
        Some(v) => to_big(v)?,
        None => num_bigint::BigInt::from(0),
    };
    let yb = to_big(b)?;
    Ok(crate::expr::big_value(&(xb + yb)))
}

/// The operand `TclIncrObj` refuses of the stored value `current` (`None`,
/// an absent variable, reads as zero) and `amount`, if either, with whether
/// it is the increment: a non-number before a non-integer, the stored value
/// before the increment at each step.
pub(crate) fn incr_refused_operand<'v>(
    current: Option<&'v Value>,
    amount: &'v Value,
) -> Option<(&'v Value, bool)> {
    let integer = |v: &Value| crate::expr::value_as_bigint(v).is_some();
    let number =
        |v: &Value| integer(v) || tcl_syntax::number::parse_whole(v.to_str().trim()).is_some();
    let operands = || {
        current
            .map(|v| (v, false))
            .into_iter()
            .chain(std::iter::once((amount, true)))
    };
    operands()
        .find(|(v, _)| !number(v))
        .or_else(|| operands().find(|(v, _)| !integer(v)))
}

/// Why `TclIncrObj` refuses a non-integer operand: it reads the value as a
/// number first, so a number that is no integer is refused as the double it
/// then holds (`TCL VALUE INTEGER`), and anything else as unparsable. 8.6
/// rereads either with `Tcl_GetIntFromObj`.
pub(crate) fn incr_refusal(v: &Value) -> ValueError {
    let text = v.to_str().to_string();
    if tcl_syntax::number::runtime_release() == Some(tcl_dialect::TclVersion::V8_6) {
        ValueError::NotLong(text)
    } else if v.as_double().is_ok() {
        ValueError::DoubleNotInteger(text)
    } else {
        ValueError::NotInteger(text)
    }
}

/// The error a failed integer read reports through the shared seam.
fn int_refusal(v: &Value, error: &crate::error::TclError) -> ValueError {
    match error.error_code.as_deref() {
        Some(tcl_syntax::expr::errors::IOVERFLOW_CODE) => ValueError::IntegerOverflow,
        Some("TCL VALUE INTEGER") => ValueError::DoubleNotInteger(v.to_str().to_string()),
        _ => ValueError::NotInteger(v.to_str().to_string()),
    }
}

impl ValueOps for Vm {
    type Value = Value;

    fn value_size_limit(&self) -> Option<u64> {
        self.value_size_limit_value()
    }

    fn measure_value(&mut self, v: &Value, cap: u64) -> u64 {
        v.measured_bytes(cap)
    }

    fn admit_value_bytes(&mut self, bytes: u64) -> bool {
        self.charge_allocation(bytes).is_none()
    }

    fn new_str(&mut self, s: &str) -> Value {
        Value::string(s)
    }

    fn new_string(&mut self, s: String) -> Value {
        Value::string(s)
    }

    fn new_text(&mut self, text: tcl_syntax::text::TclText) -> Value {
        Value::text(text)
    }

    fn as_text(&mut self, value: &Value) -> tcl_syntax::text::TclText {
        value.to_text()
    }

    fn string_character_model(&self) -> tcl_dialect::StringCharacterModel {
        self.runtime_version().string_character_model()
    }

    fn as_character_text(&mut self, value: &Value) -> tcl_syntax::text::TclText {
        value.to_char_text()
    }

    fn pure_bytes(&mut self, value: &Value) -> Option<Rc<[u8]>> {
        value.pure_bytes()
    }

    fn as_counted_text(&mut self, value: &Value) -> tcl_syntax::text::TclText {
        value.to_counted_text()
    }

    fn new_byte_array(&mut self, bytes: &[u8]) -> Value {
        Value::byte_array(bytes)
    }

    fn new_characters(&mut self, text: tcl_syntax::text::TclText) -> Value {
        Value::characters(text)
    }

    fn new_bytes(&mut self, bytes: &[u8]) -> Value {
        if tcl_syntax::text::TclText::is_text(bytes) {
            Value::text(tcl_syntax::text::TclText::from_bytes(bytes.to_vec()))
        } else {
            Value::string(String::from_utf8_lossy(bytes))
        }
    }

    fn as_bytes(&mut self, value: &Value) -> Rc<[u8]> {
        Rc::from(value.to_text().as_bytes())
    }

    fn new_int(&mut self, n: i64) -> Value {
        Value::int(n)
    }

    fn new_double(&mut self, f: f64) -> Value {
        Value::double(f)
    }

    fn new_bool(&mut self, b: bool) -> Value {
        Value::bool(b)
    }

    fn new_list(&mut self, items: Vec<Value>) -> Value {
        Value::list(items)
    }

    fn as_str(&mut self, v: &Value) -> Rc<str> {
        v.to_str()
    }

    fn as_chars(&mut self, v: &Value) -> Rc<str> {
        v.to_char_str()
    }

    fn is_untyped_or_string(&mut self, v: &Value) -> bool {
        v.is_untyped_or_string()
    }

    fn char_len(&mut self, v: &Value) -> usize {
        v.to_counted_text()
            .char_len(self.runtime_version().string_character_model())
    }

    fn as_int(&mut self, v: &Value) -> Result<i64, ValueError> {
        v.as_int().map_err(|error| int_refusal(v, &error))
    }

    fn integer_magnitude(
        &mut self,
        v: &Value,
        radix: Radix,
        syntax: tcl_dialect::NumberSyntax,
    ) -> Result<IntegerMagnitude, ValueError> {
        // C reads a held integer rep (`TclGetLongFromObj`) before the string.
        // `parse_whole_with` owns Tcl's ASCII numeric-whitespace rule. Rust's
        // `str::trim` would also accept Unicode whitespace that Tcl rejects.
        if v.double_rep().is_some() {
            return Err(ValueError::DoubleNotInteger(v.to_str().to_string()));
        }
        let parsed = match v.held_int() {
            Some(value) => Some(Number::Int(value)),
            None => number::parse_whole_with(&v.to_str(), number::ParseFlags::for_syntax(syntax)),
        };
        let value = match parsed {
            Some(Number::Int(value)) => num_bigint::BigInt::from(value),
            Some(Number::Big {
                negative,
                radix,
                digits,
            }) => {
                let value = num_bigint::BigInt::parse_bytes(digits.as_bytes(), radix as u32)
                    .ok_or_else(|| ValueError::NotInteger(v.to_str().to_string()))?;
                if negative { -value } else { value }
            }
            Some(Number::Double(_) | Number::Nan { .. }) | None => {
                return Err(ValueError::NotInteger(v.to_str().to_string()));
            }
        };
        Ok(IntegerMagnitude {
            negative: value.sign() == num_bigint::Sign::Minus,
            digits: value.magnitude().to_str_radix(radix as u32),
        })
    }

    /// The tower addition shared with `dict incr` — see the free
    /// [`int_add`], which this merely re-exposes at the `ValueOps` seam.
    fn int_add(&mut self, a: Option<&Value>, b: &Value) -> Result<Value, ValueError> {
        int_add(a, b)
    }

    fn as_double(&mut self, v: &Value) -> Result<f64, ValueError> {
        v.command_double()
    }

    fn as_bool(&mut self, v: &Value) -> Result<bool, ValueError> {
        v.as_bool()
            .map_err(|_| ValueError::NotBoolean(v.to_str().to_string()))
    }

    fn list_elements(&mut self, v: &Value) -> Result<Vec<Value>, ValueError> {
        v.as_list()
            .map(|items| items.as_ref().clone())
            .map_err(|e| ValueError::BadList(e.message))
    }

    fn list_len(&mut self, v: &Value) -> Result<usize, ValueError> {
        v.as_list()
            .map(|items| items.len())
            .map_err(|e| ValueError::BadList(e.message))
    }

    fn list_index(&mut self, v: &Value, i: usize) -> Result<Option<Value>, ValueError> {
        v.as_list()
            .map(|items| items.get(i).cloned())
            .map_err(|e| ValueError::BadList(e.message))
    }

    fn set_list_element(&mut self, list: &mut Value, path: &[usize], value: Value) {
        list.set_list_element(path, value);
    }

    fn dict_pairs(&mut self, v: &Value) -> Result<Vec<(Value, Value)>, ValueError> {
        v.dict_pairs().map_err(|e| ValueError::BadList(e.message))
    }

    fn dict_lookup(&mut self, v: &Value, key: &Value) -> Result<Option<Value>, ValueError> {
        v.dict_lookup(&key.to_text())
            .map_err(|e| ValueError::BadList(e.message))
    }

    fn dict_len(&mut self, v: &Value) -> Result<usize, ValueError> {
        v.dict_len().map_err(|e| ValueError::BadList(e.message))
    }

    fn dict_hash_bucket_count(&mut self, v: &Value) -> Result<Option<usize>, ValueError> {
        v.dict_hash_bucket_count()
            .map(Some)
            .map_err(|e| ValueError::BadList(e.message))
    }

    fn new_dict(&mut self, pairs: Vec<(Value, Value)>) -> Value {
        Value::dict(pairs)
    }

    fn new_dict_with_hash_bucket_count(
        &mut self,
        pairs: Vec<(Value, Value)>,
        bucket_count: usize,
    ) -> Value {
        Value::dict_with_hash_bucket_count(pairs, Some(bucket_count))
    }
}

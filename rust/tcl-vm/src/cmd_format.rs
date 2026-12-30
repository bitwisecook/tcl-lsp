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

//! The `scan` + `format` adapters.
//!
//! Both rendering directions now live in the shared `tcl_cmd_core`: `format`'s
//! output logic in `tcl_cmd_core::format` (over `ValueOps`) and `scan`'s
//! matching engine in `tcl_cmd_core::scan` (a pure code-point parser). This
//! module is the VM's thin adapter onto each.

use std::fmt::Write as _;

use num_bigint::BigInt;
use tcl_cmd_core::scan::{Scanned, scan_text};
use tcl_dialect::TclVersion;
use tcl_runtime_api::Completion;

use crate::interp::{Vm, err, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register("format", cmd_format);
    vm.register("scan", cmd_scan);
}

/// `scan string format ?varName ...?` — parse `string` per the conversion
/// `format`. With `varName`s, assign each conversion and return the count (`-1`
/// on EOF before any conversion); with none ("inline" form), return the
/// conversions as a list, an unmatched one empty. The matching engine is shared (`tcl_cmd_core::scan`),
/// so the VM and `runtime/rust` accept the same conversions.
fn cmd_scan(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let (input, fmt, vars) = match args {
        [s, f, vars @ ..] => (s.to_text(), f.to_str(), vars),
        _ => return err("wrong # args: should be \"scan string format ?varName ...?\""),
    };
    let fch: Vec<char> = fmt.chars().collect();
    let release = vm.runtime_version();
    let outcome = match scan_text(&input, &fch, vars.len(), release) {
        Ok(outcome) => outcome,
        Err(error) => return vm.cmd_error(error),
    };
    if vars.is_empty() {
        if outcome.underflow {
            return ok(Value::empty());
        }
        return ok(Value::list(
            outcome
                .values
                .iter()
                .map(|v| v.as_ref().map_or_else(Value::empty, scanned_value))
                .collect(),
        ));
    }
    if outcome.underflow {
        return ok(Value::int(-1));
    }
    // Every value is stored, whatever becomes of the ones before it. 8.4 and
    // 8.5 name each variable that refused, and 8.6 keeps the first error.
    let mut count = 0;
    let mut refused = String::new();
    let mut failure = None;
    for (v, var) in outcome.values.iter().zip(vars) {
        let Some(value) = v else { continue };
        let name = var.to_str();
        if let Err(c) = vm.set_var(&name, scanned_value(value)) {
            let _ = write!(refused, "couldn't set variable \"{name}\"");
            failure.get_or_insert(c);
        }
        count += 1;
    }
    match failure {
        None => ok(Value::int(count)),
        Some(_) if release < TclVersion::V8_6 => err(refused),
        Some(failure) => failure,
    }
}

/// Build the VM value for a scanned conversion (`%d`/`%x`/`%c`→int,
/// `%e`/`%f`/`%g`→double, `%s`/`%[`→string).
fn scanned_value(v: &Scanned) -> Value {
    match v {
        Scanned::Int(n) => Value::int(*n),
        Scanned::Big {
            negative,
            radix,
            digits,
        } => {
            let magnitude =
                BigInt::parse_bytes(digits.as_bytes(), *radix as u32).unwrap_or_default();
            crate::expr::big_value(&if *negative { -magnitude } else { magnitude })
        }
        Scanned::Double(d) => Value::double(*d),
        Scanned::Str(s) => Value::text(s.clone()),
    }
}

fn cmd_format(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let release = vm.runtime_version();
    match tcl_cmd_core::format::format_cmd_for_release(vm, args, release) {
        Ok(v) => ok(v),
        Err(e) => vm.cmd_error(e),
    }
}

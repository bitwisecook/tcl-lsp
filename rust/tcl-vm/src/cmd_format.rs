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

use tcl_cmd_core::scan::{ScanText, Scanned, scan_match_in};
use tcl_runtime_api::Completion;

use crate::interp::{Vm, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register_stock_builtin("format", cmd_format);
    vm.register_stock_builtin("scan", cmd_scan);
}

/// `scan string format ?varName ...?` — parse `string` per the conversion
/// `format`. With `varName`s, assign each conversion and return the count (`-1`
/// on EOF before any conversion); with none ("inline" form), return the
/// conversions as a list. The matching engine is shared (`tcl_cmd_core::scan`),
/// so the VM and `runtime/rust` accept the same conversions.
fn cmd_scan(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let [input, fmt, vars @ ..] = args else {
        return crate::command::native_wrong_arguments_message(
            vm,
            "wrong # args: should be \"scan string format ?varName ...?\"",
        );
    };
    let version = vm.runtime_version();
    let fch = ScanText::native(&fmt.string_bytes(), version);
    let grammar = vm
        .kernel_release_policy()
        .map_or_else(tcl_dialect::ScanGrammar::default, |policy| policy.scan);
    // Reject malformed format strings up front, as C's `ValidateFormat` does.
    if let Err(error) = tcl_cmd_core::scan::validate_format_in(&fch, vars.len(), grammar) {
        return vm.cmd_error(error);
    }
    let inp = ScanText::native(&input.string_bytes(), version);
    let outcome = scan_match_in(&inp, &fch, grammar);
    if let Some(error) = outcome.error {
        return vm.cmd_error(error);
    }
    let dialect = vm.native_invocation_dialect();
    if vars.is_empty() {
        // Inline form: the conversions as a list (a failed field is an empty
        // string); an outright EOF-before-anything is the empty string (the
        // analogue of variable mode's -1, scan-3.4).
        if outcome.values.is_empty() || (outcome.nconv == 0 && outcome.eof_before_conv) {
            return ok(Value::empty());
        }
        return ok(Value::list(
            outcome
                .values
                .iter()
                .map(|v| {
                    v.as_ref()
                        .map_or_else(Value::empty, |value| scanned_value(value, dialect))
                })
                .collect(),
        ));
    }
    // Variable form: -1 if EOF preceded any conversion; else assign and count.
    if outcome.nconv == 0 && outcome.eof_before_conv {
        return ok(Value::int(-1));
    }
    // A store that fails does not stop the later ones.
    let mut count = 0;
    let mut first = None;
    let mut failed = Vec::new();
    for (v, var) in outcome.values.iter().zip(vars.iter()) {
        let Some(value) = v else { break };
        let name = var.string_bytes();
        if let Err(error) = vm.set_var_bytes(&name, scanned_value(value, dialect)) {
            if let Some(refused) = vm.refused_completion() {
                return refused;
            }
            first.get_or_insert(error);
            failed.push(name.to_vec());
        }
        count += 1;
    }
    match first {
        Some(_) if version < tcl_dialect::TclVersion::V8_6 => {
            vm.cmd_error(tcl_cmd_core::scan::failed_stores_error(&failed))
        }
        Some(error) => error,
        None => ok(Value::int(count)),
    }
}

/// Build the VM value for a scanned conversion (`%d`/`%x`/`%c`→int,
/// `%e`/`%f`/`%g`→double, `%s`/`%[`→string).
fn scanned_value(v: &Scanned, dialect: tcl_native_model::InvocationDialect) -> Value {
    match v {
        Scanned::Int(n) => Value::int(*n),
        Scanned::Unsigned(_) | Scanned::Big { .. } => Value::string(
            v.integer_decimal()
                .expect("an integer scan has a decimal spelling")
                .as_str(),
        ),
        Scanned::Double(d) => Value::native_double(*d, dialect),
        Scanned::Str(s) => Value::from_native_string_bytes(s.clone()),
    }
}

fn cmd_format(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let release = vm.runtime_version();
    match tcl_cmd_core::format::format_cmd_for_release(vm, args, release) {
        // `%c` of zero renders a host NUL character.
        Ok(v) => match v.try_to_str() {
            Ok(text) if text.contains('\0') => ok(vm.new_host_text(&text)),
            _ => ok(v),
        },
        Err(e) => vm.cmd_error(e),
    }
}

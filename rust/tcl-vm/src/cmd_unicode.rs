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

//! Tcl 9.1 Unicode command adapters.

use tcl_cmd_core::ensemble::select_subcommand;
use tcl_cmd_core::unicode::{self, GraphemeCall};
use tcl_runtime_api::Completion;

use crate::command::{completion_from_cmd_error, invoked_usage_name};
use crate::interp::{Vm, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register_stock_builtin("unicode", cmd_unicode);
    vm.register_stock_builtin("::tcl::unsupported::grapheme", cmd_grapheme);
}

fn cmd_unicode(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let command = invoked_usage_name(vm, "unicode");
    let word = args.first().map(Value::to_str);
    let sub = match select_subcommand(
        &command,
        unicode::NORMALISATION_SUBCOMMANDS,
        word.as_deref(),
    ) {
        Ok(sub) => sub,
        Err(error) => return completion_from_cmd_error(vm, error),
    };
    let command = format!("{command} {sub}");
    match unicode::normalise(vm, &command, sub, &args[1..]) {
        Ok(value) => ok(value),
        Err(error) => completion_from_cmd_error(vm, error),
    }
}

fn cmd_grapheme(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let command = invoked_usage_name(vm, "::tcl::unsupported::grapheme");
    let word = args.first().map(Value::to_str);
    let sub = match select_subcommand(&command, unicode::GRAPHEME_SUBCOMMANDS, word.as_deref()) {
        Ok(sub) => sub,
        Err(error) => return completion_from_cmd_error(vm, error),
    };
    let command = format!("{command} {sub}");
    match unicode::grapheme(vm, &command, sub, &args[1..]) {
        Ok(GraphemeCall::Value(value)) => ok(value),
        Ok(GraphemeCall::Cursor {
            text,
            variable,
            forwards,
        }) => {
            let name = variable.to_str();
            let cursor = vm
                .read_var_traced(&name)
                .ok()
                .flatten()
                .as_ref()
                .map(Value::to_str);
            match unicode::step(vm, &text, cursor.as_deref(), forwards) {
                Ok((value, index)) => {
                    // Tcl deliberately ignores failures to read or write the cursor.
                    let _ = vm.set_var(&name, Value::int(index));
                    ok(value)
                }
                Err(error) => completion_from_cmd_error(vm, error),
            }
        }
        Err(error) => completion_from_cmd_error(vm, error),
    }
}

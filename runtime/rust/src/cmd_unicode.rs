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
use tcl_syntax::value::ValueOps;

use crate::interp::{obj_bytes, Code, Interp};
use crate::obj::{self, TclObj};

pub(crate) fn install(interp: &mut Interp) {
    interp.register_stock_builtin(b"unicode", cmd_unicode);
    interp.register_stock_builtin(b"::tcl::unsupported::grapheme", cmd_grapheme);
}

fn text(value: *mut TclObj) -> String {
    String::from_utf8_lossy(&obj_bytes(value)).into_owned()
}

/// The name a usage message gives the command: the alias or rename it was
/// called by.
fn called(interp: &mut Interp, argv: &[*mut TclObj]) -> Result<String, Code> {
    let name = interp.argument_usage_prefix(argv, 1)?;
    Ok(String::from_utf8_lossy(&name).into_owned())
}

fn cmd_unicode(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let name = match called(interp, argv) {
        Ok(name) => name,
        Err(code) => return code,
    };
    let word = argv.get(1).map(|&word| text(word));
    let sub = match select_subcommand(&name, unicode::NORMALISATION_SUBCOMMANDS, word.as_deref()) {
        Ok(sub) => sub,
        Err(error) => return interp.report_cmd_error(error),
    };
    let command = format!("{name} {sub}");
    match unicode::normalise(interp, &command, sub, &argv[2..]) {
        Ok(value) => {
            interp.set_result(value);
            Code::Ok
        }
        Err(error) => interp.report_cmd_error(error),
    }
}

fn cmd_grapheme(interp: &mut Interp, argv: &[*mut TclObj]) -> Code {
    let name = match called(interp, argv) {
        Ok(name) => name,
        Err(code) => return code,
    };
    let word = argv.get(1).map(|&word| text(word));
    let sub = match select_subcommand(&name, unicode::GRAPHEME_SUBCOMMANDS, word.as_deref()) {
        Ok(sub) => sub,
        Err(error) => return interp.report_cmd_error(error),
    };
    let command = format!("{name} {sub}");
    let value = match unicode::grapheme(interp, &command, sub, &argv[2..]) {
        Ok(GraphemeCall::Value(value)) => value,
        Ok(GraphemeCall::Cursor {
            text,
            variable,
            forwards,
        }) => {
            let name = obj_bytes(variable);
            let (base, key) = crate::frame::split_array_ref(&name);
            let cursor = match interp.read_for_update(&base, key.as_deref()) {
                Ok(value) => value.map(self::text),
                Err(first) => return interp.refuse_native_execution(first),
            };
            match unicode::step(interp, &text, cursor.as_deref(), forwards) {
                Ok((value, index)) => {
                    let index = interp.new_int(index);
                    // SAFETY: Keep the fresh index alive through variable traces.
                    unsafe { obj::incr_ref_count(index) };
                    // Tcl returns the grapheme even when the cursor store fails.
                    let _ = match key {
                        Some(key) => interp.var_set_elem(&base, &key, index),
                        None => interp.var_set(&base, index),
                    };
                    // SAFETY: Release our reference. A successful store took its own.
                    unsafe { obj::decr_ref_count(index) };
                    value
                }
                Err(error) => return interp.report_cmd_error(error),
            }
        }
        Err(error) => return interp.report_cmd_error(error),
    };
    interp.set_result(value);
    Code::Ok
}

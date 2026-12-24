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

//! `binary format` / `binary scan` — the common subset.
//!
//! Bytes are carried in a string with the Tcl byte-array convention: byte `b`
//! is the scalar `U+00b`, so `string length` of the result is the byte count.
//! Supported specifiers: `a`/`A` (char strings), `c`/`s`/`S`/`i`/`I`/`w`/`W`
//! (8/16/32/64-bit integers, little/big-endian), `H`/`h` (hex, high/low nibble
//! first) and `x` (null padding).

use tcl_cmd_core::CmdError;
use tcl_cmd_core::binary::FormatArg;
use tcl_dialect::TclVersion;
use tcl_runtime_api::Completion;

use crate::command::completion_from_cmd_error;
use crate::interp::{Vm, err, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register("binary", cmd_binary);
}

/// The bytes a value stands for as binary data: a byte array's own, or its
/// characters' as the release converts them.
fn value_to_bytes(vm: &mut Vm, v: &Value) -> Result<Vec<u8>, Completion<Value>> {
    if let Some(bytes) = v.held_bytes() {
        return Ok(bytes.to_vec());
    }
    let policy = vm.runtime_version().byte_string_encoding();
    tcl_cmd_core::encoding::text_bytes(&v.to_str(), policy)
        .map_err(|error| vm.cmd_error(error.into()))
}

/// `binary`'s subcommand set, alphabetical as `TclMakeEnsemble` sorts it.
const BINARY_SUBS: &[&str] = &["decode", "encode", "format", "scan"];

/// `binary encode`/`binary decode`'s format set. These two are ensembles with
/// **`-prefixes` off** (`TclMakeEnsemble` with `TCL_ENSEMBLE_PREFIX` cleared),
/// so nothing abbreviates and the miss is worded `unknown subcommand`, never
/// `unknown or ambiguous` (tclsh: `binary encode h a` → `unknown subcommand
/// "h": must be base64, hex, or uuencode`).
const BINARY_FORMATS: &[&str] = &["base64", "hex", "uuencode"];

/// Resolve the word of `binary encode` or `binary decode`.
fn resolve_format(word: &str, ns: &[u8]) -> Result<&'static str, CmdError> {
    use tcl_cmd_core::ensemble::{resolve_subcommand, subcommand_error};
    resolve_subcommand(BINARY_FORMATS, word.as_bytes(), false)
        .map(|index| BINARY_FORMATS[index])
        .ok_or_else(|| subcommand_error(BINARY_FORMATS, word.as_bytes(), false, ns))
}

fn cmd_binary(vm: &mut Vm, args: &[Value]) -> Completion<Value> {
    let Some((sub, rest)) = args.split_first() else {
        return err("wrong # args: should be \"binary subcommand ?arg ...?\"");
    };
    // `encode`/`decode` (TIP 317) arrive in 8.6: under an earlier pin `binary
    // d` must not resolve to `decode`.
    let subs = crate::environment::release_subcommands(
        vm.command_surface_profile(),
        vm.runtime_version(),
        "binary",
        BINARY_SUBS,
    );
    let word = sub.to_str();
    let Some(index) = tcl_cmd_core::ensemble::resolve_subcommand(subs, word.as_bytes(), true)
    else {
        return completion_from_cmd_error(tcl_cmd_core::ensemble::shipped_subcommand_error(
            "binary",
            subs,
            word.as_bytes(),
            vm.runtime_version(),
        ));
    };
    let canon = subs[index];
    match canon {
        "format" => binary_format(rest),
        "scan" => binary_scan(vm, rest),
        // `BINARY_SUBS` has the four arms here.
        _ => binary_codec(vm, canon, rest),
    }
}

/// `binary encode hex|base64|uuencode ?options? data` and `binary decode`, both
/// in the shared `tcl_cmd_core::binary`.
fn binary_codec(vm: &mut Vm, op: &str, rest: &[Value]) -> Completion<Value> {
    let Some((format, args)) = rest.split_first() else {
        return err(format!(
            "wrong # args: should be \"binary {op} subcommand ?arg ...?\""
        ));
    };
    let namespace = format!("::tcl::binary::{op}");
    let format = match resolve_format(&format.to_str(), namespace.as_bytes()) {
        Ok(name) => name,
        Err(error) => return completion_from_cmd_error(error),
    };
    let release = vm.runtime_version();
    let held = |v: &Value| {
        if release >= TclVersion::V9_0 {
            v.held_bytes()
        } else {
            v.pure_bytes()
        }
        .map(|bytes| bytes.to_vec())
    };
    let result = if op == "encode" {
        tcl_cmd_core::binary::encode(
            vm,
            format,
            args,
            |v| v.held_bytes().map(|b| b.to_vec()),
            release,
        )
        .map(Value::string)
    } else {
        tcl_cmd_core::binary::decode(vm, format, args, held, release)
            .map(|bytes| Value::byte_array(&bytes))
    };
    match result {
        Ok(value) => ok(value),
        Err(error) => vm.cmd_error(error),
    }
}

fn binary_format(rest: &[Value]) -> Completion<Value> {
    let Some((fmt, args)) = rest.split_first() else {
        return err("wrong # args: should be \"binary format formatString ?arg ...?\"");
    };
    let fmt = fmt.to_str();
    let texts: Vec<_> = args
        .iter()
        .map(|arg| arg.held_bytes().ok_or_else(|| arg.to_str()))
        .collect();
    let refs: Vec<_> = texts
        .iter()
        .map(|arg| match arg {
            Ok(bytes) => FormatArg::Bytes(bytes),
            Err(text) => FormatArg::Text(text),
        })
        .collect();
    let held_of = |v: &Value| tcl_cmd_core::binary::Held {
        double: v.held_number_double(),
        wide: v.held_int(),
    };
    let mut held = |arg: usize, element: Option<usize>| match element {
        None => held_of(&args[arg]),
        Some(index) => args[arg]
            .list_items_rep()
            .and_then(|items| items.get(index).map(held_of))
            .unwrap_or_default(),
    };
    match tcl_cmd_core::binary::format_with(fmt.as_bytes(), &refs, &mut held) {
        Ok(out) => ok(Value::byte_array(&out)),
        Err(e) => crate::command::completion_from_cmd_error(e),
    }
}

fn binary_scan(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    let [data_v, fmt_v, vars @ ..] = rest else {
        return err("wrong # args: should be \"binary scan value formatString ?varName ...?\"");
    };
    let data = match value_to_bytes(vm, data_v) {
        Ok(data) => data,
        Err(error) => return error,
    };
    let fmt = fmt_v.to_str();
    // The unpack grammar is shared; the variable assignment stays here.
    let scanned = tcl_cmd_core::binary::scan(&data, fmt.as_bytes(), vars.len());
    for (val, var) in scanned.values.iter().zip(vars) {
        let name = var.to_str();
        if let Err(c) = vm.var_set(&name, Value::byte_array(val)) {
            return c;
        }
    }
    if let Some(e) = scanned.error {
        return vm.cmd_error(e);
    }
    ok(Value::int(
        i64::try_from(scanned.values.len()).unwrap_or(i64::MAX),
    ))
}

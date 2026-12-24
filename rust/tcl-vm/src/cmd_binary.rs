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
use tcl_runtime_api::Completion;

use crate::command::completion_from_cmd_error;
use crate::interp::{Vm, err, ok};
use crate::value::Value;

pub(crate) fn register(vm: &mut Vm) {
    vm.register("binary", cmd_binary);
}

/// Encode a byte slice as a Tcl byte-array string (one scalar per byte).
fn bytes_to_value(bytes: &[u8]) -> Value {
    Value::string(bytes.iter().map(|&b| char::from(b)).collect::<String>())
}

/// Decode a string back to bytes, taking the low 8 bits of each scalar.
#[allow(clippy::cast_possible_truncation)] // Keeping the low 8 bits (`as u8`) is the intended byte decode.
fn value_to_bytes(v: &Value) -> Vec<u8> {
    v.to_str().chars().map(|c| c as u32 as u8).collect()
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
        "encode" => binary_encode(rest),
        // Unreachable: `BINARY_SUBS` has exactly the four arms here.
        _ => binary_decode(rest),
    }
}

/// `binary encode hex|base64|uuencode ?options? data`. The byte codecs live in
/// the shared `tcl_cmd_core::binary`; bytes cross the VM's value boundary via the
/// byte-array convention (`value_to_bytes`/`bytes_to_value`).
fn binary_encode(rest: &[Value]) -> Completion<Value> {
    let Some((fmt, args)) = rest.split_first() else {
        return err("wrong # args: should be \"binary encode subcommand ?arg ...?\"");
    };
    let canon = match resolve_format(&fmt.to_str(), b"::tcl::binary::encode") {
        Ok(name) => name,
        Err(error) => return completion_from_cmd_error(error),
    };
    match canon {
        "hex" => {
            let [data] = args else {
                return err("wrong # args: should be \"binary encode hex data\"");
            };
            let out = tcl_cmd_core::binary::hex_encode(&value_to_bytes(data));
            ok(bytes_to_value(&out))
        }
        "base64" => binary_encode_wrapped(args, false),
        // Unreachable: `BINARY_FORMATS` has exactly the three arms here.
        _ => binary_encode_wrapped(args, true),
    }
}

/// `binary encode base64|uuencode ?-maxlen n? ?-wrapchar c? data`.
fn binary_encode_wrapped(args: &[Value], uu: bool) -> Completion<Value> {
    let mut maxlen: usize = if uu { 61 } else { 0 };
    let mut wrapchar: Vec<u8> = b"\n".to_vec();
    let words: Vec<_> = args.iter().map(Value::to_str).collect();
    let words: Vec<&str> = words.iter().map(AsRef::as_ref).collect();
    let format = if uu { "uuencode" } else { "base64" };
    if let Err(error) = tcl_cmd_core::binary::check_encode_words(format, &words) {
        return completion_from_cmd_error(error);
    }
    let mut i = 0;
    while i + 1 < args.len() {
        match words[i] {
            "-maxlen" => match args[i + 1].as_int() {
                Ok(n) if n >= 0 => {
                    maxlen = usize::try_from(n).unwrap_or(usize::MAX);
                    i += 2;
                }
                _ => return err("line length out of range"),
            },
            _ => {
                wrapchar = value_to_bytes(&args[i + 1]);
                i += 2;
            }
        }
    }
    let bytes = value_to_bytes(&args[i]);
    let out = if uu {
        tcl_cmd_core::binary::uu_encode(&bytes, maxlen, &wrapchar)
    } else {
        tcl_cmd_core::binary::base64_encode(&bytes, maxlen, &wrapchar)
    };
    ok(bytes_to_value(&out))
}

/// `binary decode hex|base64|uuencode ?-strict? data`.
fn binary_decode(rest: &[Value]) -> Completion<Value> {
    let Some((fmt, args)) = rest.split_first() else {
        return err("wrong # args: should be \"binary decode subcommand ?arg ...?\"");
    };
    let canon = match resolve_format(&fmt.to_str(), b"::tcl::binary::decode") {
        Ok(name) => name,
        Err(error) => return completion_from_cmd_error(error),
    };
    match canon {
        "hex" => {
            let bytes = match decode_args("hex", args) {
                Ok((_strict, bytes)) => bytes,
                Err(c) => return c,
            };
            match tcl_cmd_core::binary::hex_decode(&bytes) {
                Ok(out) => ok(bytes_to_value(&out)),
                Err(e) => decode_invalid("hexadecimal digit", e),
            }
        }
        "base64" => match decode_args("base64", args) {
            Ok((strict, bytes)) => match tcl_cmd_core::binary::base64_decode(&bytes, strict) {
                Ok(out) => ok(bytes_to_value(&out)),
                Err(e) => decode_invalid("base64 character", e),
            },
            Err(c) => c,
        },
        // Unreachable: `BINARY_FORMATS` has exactly the three arms here.
        _ => match decode_args("uuencode", args) {
            Ok((_strict, bytes)) => ok(bytes_to_value(&tcl_cmd_core::binary::uu_decode(&bytes))),
            Err(c) => c,
        },
    }
}

/// Parse a decode subcommand's `?-strict? data` → `(strict, bytes)`.
fn decode_args(format: &str, args: &[Value]) -> Result<(bool, Vec<u8>), Completion<Value>> {
    let words: Vec<_> = args.iter().map(Value::to_str).collect();
    let words: Vec<&str> = words.iter().map(AsRef::as_ref).collect();
    let strict =
        tcl_cmd_core::binary::decode_strict(format, &words).map_err(completion_from_cmd_error)?;
    Ok((strict, value_to_bytes(&args[args.len() - 1])))
}

/// `invalid <what> "<byte>" (U+XXXXXX) at position N`, code `TCL BINARY DECODE
/// INVALID` — the shared decode-failure form for hex and base64.
fn decode_invalid(what: &str, e: tcl_cmd_core::binary::DecodeError) -> Completion<Value> {
    let msg = format!(
        "invalid {what} \"{}\" (U+{:06X}) at position {}",
        e.byte as char,
        u32::from(e.byte),
        e.pos
    );
    crate::command::err_with_code(msg, "TCL BINARY DECODE INVALID")
}

/// Width in bytes for an integer specifier.
fn binary_format(rest: &[Value]) -> Completion<Value> {
    let Some((fmt, args)) = rest.split_first() else {
        return err("wrong # args: should be \"binary format formatString ?arg ...?\"");
    };
    let fmt_bytes = value_to_bytes(fmt);
    let arg_bytes: Vec<Vec<u8>> = args.iter().map(value_to_bytes).collect();
    let refs: Vec<&[u8]> = arg_bytes.iter().map(Vec::as_slice).collect();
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
    match tcl_cmd_core::binary::format_with(&fmt_bytes, &refs, &mut held) {
        Ok(out) => ok(bytes_to_value(&out)),
        Err(e) => crate::command::completion_from_cmd_error(e),
    }
}

fn binary_scan(vm: &mut Vm, rest: &[Value]) -> Completion<Value> {
    let [data_v, fmt_v, vars @ ..] = rest else {
        return err("wrong # args: should be \"binary scan value formatString ?varName ...?\"");
    };
    let data = value_to_bytes(data_v);
    let fmt = value_to_bytes(fmt_v);
    // The unpack grammar is shared; the variable assignment stays here.
    let values = match tcl_cmd_core::binary::scan(&data, &fmt) {
        Ok(v) => v,
        Err(e) => return vm.cmd_error(e),
    };
    for (k, val) in values.iter().enumerate() {
        let Some(var) = vars.get(k) else {
            return err("not enough arguments for all format specifiers");
        };
        let name = var.to_str();
        if let Err(c) = vm.var_set(&name, bytes_to_value(val)) {
            return c;
        }
    }
    ok(Value::int(i64::try_from(values.len()).unwrap_or(i64::MAX)))
}

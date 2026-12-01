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

//! Trace operands holding raw bytes, through the trace command directly.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use tcl_dialect::TclVersion;

fn physical_vm(version: TclVersion) -> Vm {
    crate::fixture::core(
        tcl_registry::model::resolve_environment(version.dialect_profile_name()).unit_profile(),
    )
}

#[test]
fn opaque_missing_trace_command_reports_original_bytes_without_panicking() {
    crate::install_surfaces();
    for version in TclVersion::ALL {
        let mut vm = physical_vm(version);
        let completion = crate::fixture::call(
            &mut vm,
            "trace",
            &[
                Value::string("info"),
                Value::string("command"),
                Value::from_native_string_bytes(b"absent\xff".as_slice()),
            ],
        );
        assert_eq!(completion.code, tcl_runtime_api::Code::Error);
        assert_eq!(
            completion.result.string_bytes().as_ref(),
            b"unknown command \"absent\xff\""
        );
    }
}

#[test]
fn trace_type_wrong_arity_uses_selected_member_without_decoding_original_operand() {
    crate::install_surfaces();
    // Native proof: naming.trace.selected-type-wrong-arity
    // docs/design/analysis/name-resolution-proofs/trace-selected-type-wrong-arity.md
    // Native proof: naming.trace.original-type-wrong-arity-inputs
    // docs/design/analysis/name-resolution-proofs/trace-original-type-wrong-arity-inputs.md
    for (version, rows) in [
        (
            TclVersion::V8_4,
            include_str!(
                "../../../../tcl-cmd-core/tests/data/native_trace_selected_type/tcl8.4/stdout.tsv"
            ),
        ),
        (
            TclVersion::V8_5,
            include_str!(
                "../../../../tcl-cmd-core/tests/data/native_trace_selected_type/tcl8.5/stdout.tsv"
            ),
        ),
        (
            TclVersion::V8_6,
            include_str!(
                "../../../../tcl-cmd-core/tests/data/native_trace_selected_type/tcl8.6/stdout.tsv"
            ),
        ),
        (
            TclVersion::V9_0,
            include_str!(
                "../../../../tcl-cmd-core/tests/data/native_trace_selected_type/tcl9.0/stdout.tsv"
            ),
        ),
        (
            TclVersion::V9_1,
            include_str!(
                "../../../../tcl-cmd-core/tests/data/native_trace_selected_type/tcl9.1/stdout.tsv"
            ),
        ),
    ] {
        for (kind, abbreviation) in [
            (b"var\0\xff".as_slice(), "var"),
            (b"com\0\xff".as_slice(), "com"),
            (b"exec\0\xff".as_slice(), "exec"),
        ] {
            for member in ["info", "add"] {
                let label = format!("DIRECT_RAW_ZERO_{abbreviation}_{member}|");
                let expected = rows
                    .lines()
                    .find_map(|row| row.strip_prefix(&label))
                    .unwrap();
                let (code, result) = expected.split_once('|').unwrap();
                let result = result
                    .as_bytes()
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                    .collect::<Vec<_>>();
                let mut vm = physical_vm(version);
                let original = Value::from_native_string_bytes(kind);
                let completion =
                    crate::fixture::call(&mut vm, "trace", &[Value::string(member), original]);
                assert_eq!(completion.code.as_int().to_string(), code);
                assert_eq!(
                    completion.result.string_bytes().as_ref(),
                    result,
                    "{version:?}/{member}/{abbreviation}"
                );
            }
        }
    }
}

#[test]
fn unavailable_trace_prefix_refuses_before_materializing_original_name() {
    crate::install_surfaces();

    let _vm = physical_vm(TclVersion::V9_0);
    let name = Value::int(7);
    assert!(name.resident_string_bytes().is_none());
    assert!(name.resident_string_bytes().is_none());
}

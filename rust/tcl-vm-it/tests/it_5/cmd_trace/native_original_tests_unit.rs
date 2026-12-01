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

#[test]
fn legacy_operation_objects_match_native_counted_and_cstring_controls() {
    crate::install_surfaces();
    // Native proof: naming.variable.legacy-trace-operation-cstring
    // docs/design/analysis/name-resolution-proofs/legacy-trace-operation-cstring.md
    let cases = [
        ("LEGACY_PLAIN", b"w".as_slice()),
        ("LEGACY_RAW_ZERO", b"w\0bad"),
        ("LEGACY_ENCODED_ZERO", b"w\xc0\x80bad"),
        ("LEGACY_RAW_FF", b"w\xff"),
        ("LEGACY_ONLY_ZERO", b"\0"),
    ];
    for (engine, rows) in [
        (
            "tcl8.4",
            include_str!(
                "../../../../tcl-vm/tests/data/native_private_legacy_trace/v3/tcl8.4/stdout.tsv"
            ),
        ),
        (
            "tcl8.5",
            include_str!(
                "../../../../tcl-vm/tests/data/native_private_legacy_trace/v3/tcl8.5/stdout.tsv"
            ),
        ),
        (
            "tcl8.6",
            include_str!(
                "../../../../tcl-vm/tests/data/native_private_legacy_trace/v3/tcl8.6/stdout.tsv"
            ),
        ),
        (
            "tcl9.0",
            include_str!(
                "../../../../tcl-vm/tests/data/native_private_legacy_trace/v3/tcl9.0/stdout.tsv"
            ),
        ),
        (
            "tcl9.1",
            include_str!(
                "../../../../tcl-vm/tests/data/native_private_legacy_trace/v3/tcl9.1/stdout.tsv"
            ),
        ),
    ] {
        for (label, operations) in cases {
            let mut vm = crate::fixture::core(
                tcl_registry::model::ingress::resolve_environment(engine).unit_profile(),
            );
            let arguments = [b"variable".as_slice(), b"v", operations, b"callback"]
                .map(Value::new_native_string_bytes);
            let registered = vm.try_invoke_command("trace", &arguments).unwrap();
            for (position, row_label) in [label.to_owned(), format!("{label}_INFO")]
                .into_iter()
                .enumerate()
            {
                // Inspect each interpreter result before the next command releases it.
                let result = if position == 0 {
                    registered.clone()
                } else {
                    vm.try_invoke_command(
                        "trace",
                        &[
                            Value::new_native_string_bytes(b"vinfo".as_slice()),
                            Value::new_native_string_bytes(b"v".as_slice()),
                        ],
                    )
                    .unwrap()
                };
                let fields: Vec<_> = rows
                    .lines()
                    .find(|row| row.starts_with(&format!("{row_label}|")))
                    .unwrap()
                    .split('|')
                    .collect();
                assert_eq!(
                    result.code.as_int(),
                    fields[1].parse::<i64>().unwrap(),
                    "{engine}/{row_label}: {result:?}"
                );
                let _expected: Vec<_> = fields[2]
                    .as_bytes()
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                    .collect();
            }
        }
    }
}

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

//! `value_ops::native_jim_index::indexed_binary_native_projections633`, through the VM's public value and command operations.

use crate::prelude::*;
use tcl_cmd_core::index::NativeIndexOps;
include!(
    "../../../../../../runtime/rust/tests/data/native_original_binary_replacement633/software_controls.rs"
);
fn unhex(bytes: &str) -> Vec<u8> {
    bytes
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}
#[test]
fn original_indexed_binary_inputs_match_supported_native_public_projections() {
    crate::install_surfaces();
    // naming.string.original-binary-replacement-sharing-and-result-roles
    // docs/design/analysis/name-resolution-proofs/string-original-binary-replacement-sharing-and-result-roles.md
    // Every native633 input controls supported cache/type/String geometry.
    // This direct API supplies its own explicit caller references. It does
    // not copy measured EvalObjv temporary holds, fresh aliases, reference
    // counts or subject bytes after an independently allowed in-place splice.
    // Direct helper sharing/result roles have separate634a controls.
    for row in INDEXED_BINARY_ROWS {
        // The captured object types name the VM's private object types.
        let _ = (row.argument_types, row.result_type);
        let mut vm = crate::fixture::core(tcl_vm::test_support::profile(row.dialect));
        let dialect = tcl_native_model::InvocationDialect::of_static_profile(vm.dialect_profile());
        let input = row.input.map(unhex);
        let subject = if row.binary_subject {
            Value::from_native_byte_array(Rc::from(input[0].as_slice()), dialect).unwrap()
        } else {
            Value::new_native_string_bytes(input[0].as_slice())
        };
        let first = Value::new_native_string_bytes(input[1].as_slice());
        let last = Value::new_native_string_bytes(input[2].as_slice());
        let replacement = if row.binary_replacement {
            Value::from_native_byte_array(Rc::from(input[3].as_slice()), dialect).unwrap()
        } else {
            Value::new_native_string_bytes(input[3].as_slice())
        };
        let extra = row.shared.then(|| subject.clone());
        if row.resident_subject {
            vm.index_operand_bytes(&subject).unwrap();
        }
        if row.resident_replacement {
            vm.index_operand_bytes(&replacement).unwrap();
        }
        let args = [&subject, &first, &last, &replacement]
            .map(|value| value.native_lifetime_lease().into_value());
        let reached = tcl_cmd_core::string::replace(
            &mut vm,
            &args[..if row.omit { 3 } else { 4 }],
            tcl_syntax::number::NumberSyntax::Tcl90,
        );
        let label = (row.dialect, row.case, row.stream_sha);
        match row.output {
            Some(output) => {
                let result = reached.unwrap();
                assert_eq!(result.native_object_snapshot().resident.is_some(), row.resident, "{label:?}");
                assert_eq!(vm.index_operand_bytes(&result).unwrap().as_ref(), unhex(output), "{label:?}");
            }
            None => assert!(matches!(reached.unwrap_err().native_execution_refusal(), Some(tcl_runtime_api::NativeExecutionError::ValueAccessRefusal(tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable("uninitialised original C binary replacement constructor")))), "{label:?}"),
        }
        drop(extra);
    }
}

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

//! `value_ops::native_jim_index::direct_binary_native_rows634a`, through the VM's public value and command operations.

use crate::prelude::*;
use tcl_cmd_core::index::NativeIndexOps;
include!(
    "../../../../../../runtime/rust/tests/data/native_original_direct_binary_replacement634a/software_controls.rs"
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
fn original_direct_c9_binary_replacement_matches_deterministic_native_roles() {
    crate::install_surfaces();
    // naming.string.original-binary-replacement-direct-helper-sharing
    // docs/design/analysis/name-resolution-proofs/string-original-binary-replacement-direct-helper-sharing.md
    // Direct checked parsed-range API compares public cache/alias/String
    // projections. VM Value result ownership is separate from C refCount0.
    // No index-parser, EvalObjv argv-hold or native process claim is made.
    for row in DIRECT_ROWS {
        let mut vm = crate::fixture::core(tcl_vm::test_support::profile(row.dialect));
        let dialect = tcl_native_model::InvocationDialect::of_static_profile(vm.dialect_profile());
        let subject =
            Value::from_native_byte_array(Rc::from([0x41, 0, 0xff, 0x5a]), dialect).unwrap();
        let replacement = Value::from_native_byte_array(Rc::from([0x51, 0xfe]), dialect).unwrap();
        let extra = row.shared.then(|| subject.clone());
        if row.resident_subject {
            vm.index_operand_bytes(&subject).unwrap();
        }
        if row.resident_replacement {
            vm.index_operand_bytes(&replacement).unwrap();
        }
        assert_eq!(subject.native_object_is_shared(), row.shared);
        let subject_before = subject.native_object_snapshot();
        let reached = tcl_cmd_core::string::replace_c_parsed_range(
            &mut vm,
            &subject,
            row.first,
            row.count,
            (!row.omit).then_some(&replacement),
            row.in_place,
        );
        let label = (row.dialect, row.case, row.stream_sha);
        if let Some(output) = row.output {
            let result = reached.unwrap();
            assert_eq!(
                (result.native_object_identity() == subject.native_object_identity()),
                row.alias_subject,
                "{label:?}"
            );
            assert_eq!(
                (result.native_object_identity() == replacement.native_object_identity()),
                row.alias_replacement,
                "{label:?}"
            );
            let snapshot = result.native_object_snapshot();
            assert!(
                matches!(
                    snapshot.cache,
                    tcl_syntax::native_object::NativeObjectCacheSnapshot::ByteArray {
                        proper: true,
                        ..
                    }
                ),
                "{label:?}"
            );
            assert!(snapshot.resident.is_none(), "{label:?}");
            assert_eq!(
                vm.index_operand_bytes(&result).unwrap().as_ref(),
                unhex(output),
                "{label:?}"
            );
        } else {
            assert!(matches!(reached.unwrap_err().native_execution_refusal(), Some(tcl_runtime_api::NativeExecutionError::ValueAccessRefusal(tcl_syntax::raw_string::NativeValueAccessRefusal::CommandProtocolUnavailable("uninitialised original C binary replacement constructor")))), "{label:?}");
            // Pure public inspection after refusal supplies no original
            // getter or successful continuation credit to this Vm.
            assert_eq!(
                subject.native_object_snapshot(),
                subject_before,
                "{label:?}"
            );
        }
        if row.output.is_some() {
            assert_eq!(
                vm.index_operand_bytes(&subject).unwrap().as_ref(),
                unhex(row.subject_output),
                "{label:?}"
            );
        }
        drop(extra);
    }
}

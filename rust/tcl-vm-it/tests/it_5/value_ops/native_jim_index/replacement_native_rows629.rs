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

//! `value_ops::native_jim_index::replacement_native_rows629`, through the VM's public value and command operations.

use crate::prelude::*;
use tcl_cmd_core::index::NativeIndexOps;
include!(
    "../../../../../../runtime/rust/tests/data/native_original_string_replacement629/software_controls.rs"
);

#[test]
fn original_replacement_matches_every_native_observed_projection() {
    crate::install_surfaces();
    // naming.string.original-counted-replacement-and-index-stages
    // docs/design/analysis/name-resolution-proofs/string-original-counted-replacement-and-index-stages.md
    // Direct software API controls compare only public cache/alias/string
    // projections. Allocation-only argv transports do not pretend to reproduce
    // native EvalObjv stack/reference holds or private cache/callback chronology.
    assert_eq!(
        tcl_runtime_api::native_c_string_abi::supported_backend_plain_char(),
        tcl_syntax::native_tcl_utf::NativeCPlainChar::Signed
    );
    for row in ROWS {
        // The captured object types name the VM's private object types.
        let _ = (row.argument_types, row.result_type);
        let mut vm = crate::fixture::core(tcl_vm::test_support::profile(row.dialect));
        let inputs = row.input.map(unhex);
        let subject = Value::new_native_string_bytes(inputs[0].as_slice());
        let first =
            (!row.alias_first).then(|| Value::new_native_string_bytes(inputs[1].as_slice()));
        let first = first.as_ref().unwrap_or(&subject);
        let last = (!row.alias_last).then(|| Value::new_native_string_bytes(inputs[2].as_slice()));
        let last = last.as_ref().unwrap_or(first);
        let replacement =
            (!row.alias_replacement).then(|| Value::new_native_string_bytes(inputs[3].as_slice()));
        let replacement = replacement.as_ref().unwrap_or(&subject);
        let args =
            [&subject, first, last, replacement].map(|v| v.native_lifetime_lease().into_value());
        let reached = tcl_cmd_core::string::replace(
            &mut vm,
            &args[..if row.omit { 3 } else { 4 }],
            tcl_syntax::number::NumberSyntax::Tcl90,
        );
        let label = (row.dialect, row.case, row.stream_sha);
        match reached {
            Ok(result) => {
                assert_eq!(row.code, 0, "{label:?}");
                let snapshot = result.native_object_snapshot();
                assert_eq!(snapshot.resident.is_some(), row.resident, "{label:?}");
                assert_eq!(
                    result.native_object_identity() == subject.native_object_identity(),
                    row.alias_subject,
                    "{label:?}"
                );
                if let tcl_syntax::native_object::NativeObjectCacheSnapshot::JimString {
                    num_chars,
                } = snapshot.cache
                {
                    assert_eq!(num_chars, row.count, "{label:?}");
                }
                assert_eq!(
                    vm.index_operand_bytes(&result).unwrap().as_ref(),
                    super::held_bytes(row.dialect, unhex(row.output)),
                    "{label:?}"
                );
            }
            Err(error) => {
                assert_eq!(row.code, 1, "{label:?}");
                assert!(error.native_execution_refusal().is_none(), "{label:?}");
                assert_eq!(error.message_bytes(), unhex(row.output), "{label:?}");
            }
        }
        assert_eq!(
            vm.index_operand_bytes(&subject).unwrap().as_ref(),
            unhex(row.subject_output),
            "{label:?}"
        );
    }
}

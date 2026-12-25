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

//! `value_ops::native_jim_index::original_index_range_native_rows635`, through the VM's public value and command operations.

use crate::prelude::*;
use tcl_cmd_core::index::NativeIndexOps;
include!(
    "../../../../../../runtime/rust/tests/data/native_original_index_range635/software_controls.rs"
);
#[test]
fn original_index_and_range_project_exact_measured_public_predicates() {
    crate::install_surfaces();
    // naming.string.original-counted-index-range-storage-and-results
    // docs/design/analysis/name-resolution-proofs/string-original-counted-index-range-storage-and-results.md
    // Direct API provides its own original owners. We compare public type,
    // residency, deterministic byte and alias predicates, not EvalObjv
    // temporary refcounts or unobserved native private Unicode caches.
    assert_eq!(ROWS.len(), 116);
    for row in ROWS {
        // The captured object types name the VM's private object types.
        let _ = (row.argument_types, row.result_type);
        let mut ops = crate::fixture::core(tcl_vm::test_support::profile(row.dialect));
        let dialect = tcl_native_model::InvocationDialect::of_static_profile(ops.dialect_profile());
        let inputs = row.input.map(unhex);
        let subject = match row.producer {
            0 => Value::new_native_string_bytes(inputs[0].as_slice()),
            1 => Value::from_native_byte_array(Rc::from(inputs[0].as_slice()), dialect).unwrap(),
            2 => Value::from_native_unicode_units(Rc::from([0x41, 0xd83d, 0xde00, 0x5a]), dialect)
                .unwrap(),
            _ => unreachable!(),
        };
        let first =
            (!row.alias_first).then(|| Value::new_native_string_bytes(inputs[1].as_slice()));
        let first = first.as_ref().unwrap_or(&subject);
        let last = (!row.alias_last).then(|| Value::new_native_string_bytes(inputs[2].as_slice()));
        let last = last.as_ref().unwrap_or(first);
        let extra = row.shared.then(|| subject.clone());
        if row.materialise {
            ops.index_operand_bytes(&subject).unwrap();
        }
        let args = [&subject, first, last].map(|value| value.native_lifetime_lease().into_value());
        let reached = if row.range {
            tcl_cmd_core::string::range(
                &mut ops,
                &args[0],
                &args[1],
                &args[2],
                tcl_syntax::number::NumberSyntax::Tcl90,
            )
        } else {
            tcl_cmd_core::string::index(
                &mut ops,
                &args[0],
                &args[1],
                tcl_syntax::number::NumberSyntax::Tcl90,
            )
        };
        let label = (row.dialect, row.case, row.stream_sha);
        if row.code == 0 {
            let result = reached.unwrap();
            assert_eq!(
                result.native_object_snapshot().resident.is_some(),
                row.resident,
                "{label:?}"
            );
            assert_eq!(
                (result.native_object_identity() == subject.native_object_identity()),
                row.alias_subject,
                "{label:?}"
            );
            assert_eq!(
                ops.index_operand_bytes(&result).unwrap().as_ref(),
                super::held_bytes(row.dialect, unhex(row.output)),
                "{label:?}"
            );
        } else {
            let error = reached.unwrap_err();
            assert!(error.native_execution_refusal().is_none(), "{label:?}");
            assert_eq!(error.message_bytes(), unhex(row.output), "{label:?}");
        }
        // Only a subject built from units is spelled here; text keeps its bytes.
        let subject_output = match row.producer {
            2 => super::held_bytes(row.dialect, unhex(row.subject_output)),
            _ => unhex(row.subject_output),
        };
        assert_eq!(
            ops.index_operand_bytes(&subject).unwrap().as_ref(),
            subject_output,
            "{label:?}"
        );
        drop(extra);
    }
}

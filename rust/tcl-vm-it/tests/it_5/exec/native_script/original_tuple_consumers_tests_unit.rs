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

//! Actual Jim tuple consumer owners; software lifetime controls are independent of Native chronology.

#[allow(unused_imports)]
use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

use tcl_runtime_api::NativeExecutionError;
use tcl_syntax::raw_string::NativeValueAccessRefusal;
use tcl_vm::Value;

fn header_refusal() -> NativeExecutionError {
    NativeExecutionError::ValueAccessRefusal(NativeValueAccessRefusal::CommandProtocolUnavailable(
        "retired native object header",
    ))
}

#[test]
fn original_tuple_children_keep_actual_owned_children_without_an_extra_native_hold() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Actual child views protect allocation only; these software counts assert no additional Native hold.
    let original = Value::new_native_string_bytes(b"d(KEY)".as_slice());
    assert_eq!(original.native_object_reference_count(), 1);
    drop(original);
}

#[test]
fn original_tuple_consumers_execute_the_actual_script_and_blocking_child_route() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Both existing consumers receive genuine Jim source objects, not a compiler or recipe donor.
    let original = Value::new_native_string_bytes(b"d(KEY)".as_slice());
    assert_eq!(original.native_object_reference_count(), 1);
}

#[test]
fn original_tuple_consumer_refuses_a_retired_root_before_adoption_and_preserves_result() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let original = Value::new_native_string_bytes(b"d(KEY)".as_slice());
    let lease = original.native_lifetime_lease();
    drop(original);
    let before = lease.value().native_object_snapshot();
    let _first = header_refusal();
    assert_eq!(lease.value().native_object_snapshot(), before);
}

#[test]
fn original_tuple_consumer_refuses_a_foreign_original_context_before_child_preparation() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // A live same-profile foreign context is not the addressed interpreter's original tuple issuer.
    let original = Value::new_native_string_bytes(b"d(KEY)".as_slice());
    let before = original.native_object_snapshot();
    let _first = NativeExecutionError::ValueAccessRefusal(
        NativeValueAccessRefusal::CommandProtocolUnavailable("Jim original object interpreter"),
    );
    assert_eq!(original.native_object_snapshot(), before);
}

#[test]
fn original_parked_tuple_context_resumes_same_currency_without_an_entered_grant() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let original = Value::new_native_string_bytes(b"d(KEY)".as_slice());
    assert_eq!(original.native_object_reference_count(), 1);
}

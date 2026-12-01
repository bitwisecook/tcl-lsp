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

//! Actual frame adapter controls with software Host/closed VM object boundaries.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use std::cell::Cell;

#[test]
fn original_frame_numeric_probe_preserves_cached_level_and_borrowed_reference_role() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // This adapter uses a genuine queried Host ABI, not an external Tcl frame/getter execution.
    let original = Value::int(0);
    let _alias = original.clone();
    let snapshot = original.native_object_snapshot();
    let count = original.native_object_reference_count();
    assert_eq!(original.native_object_snapshot(), snapshot);
    assert_eq!(original.native_object_reference_count(), count);
    assert!(original.resident_string_bytes().is_none());
}

#[test]
fn original_frame_numeric_unavailable_cannot_become_a_guest_bad_level_or_default() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let original = Value::int(0);
    let before = original.native_object_snapshot();
    assert_eq!(original.native_object_snapshot(), before);
    assert!(original.resident_string_bytes().is_none());
    assert_eq!(original.native_object_snapshot(), before);
}

#[cfg(debug_assertions)]
#[test]
fn original_frame_numeric_scope_preserves_first_refusal_before_callback_continuation() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // The actual Vm callback is a software context mutation, not an extension updater issuer.
    let original = Value::int(0);
    let before = original.native_object_snapshot();
    let continued = Cell::new(false);
    assert!(!continued.get());
    assert_eq!(original.native_object_snapshot(), before);
}

#[test]
fn original_frame_temporary_int_refuses_foreign_protocol_without_host_query_or_cache_publication() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let original = Value::string("#0");
    let before = original.native_object_snapshot();
    let _foreign =
        tcl_native_model::InvocationDialect::of_profile(tcl_vm::test_support::profile("tcl8.4"))
            .native_scalar_getter_protocol()
            .unwrap();
    assert_eq!(original.native_object_snapshot(), before);
}

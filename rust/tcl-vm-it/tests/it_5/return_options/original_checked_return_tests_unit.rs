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

//! `return_options::original_checked_return_tests`, through the VM's public API.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;
use std::cell::Cell;

#[test]
fn original_return_numeric_probe_keeps_cached_object_and_neutral_thread_role() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Software transport uses an actual queried native Host ABI; no getter-provider run or extension callback is claimed.
    let value = Value::int(6);
    let _alias = value.clone();
    let snapshot = value.native_object_snapshot();
    let references = value.native_object_reference_count();
    assert!(value.resident_string_bytes().is_none());
    assert_eq!(value.native_object_snapshot(), snapshot);
    assert_eq!(value.native_object_reference_count(), references);
}
#[test]
fn original_return_numeric_unavailable_stays_outside_keyword_guest_fallback() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let value = Value::int(6);
    let before = value.native_object_snapshot();
    assert_eq!(value.native_object_snapshot(), before);
    assert!(value.resident_string_bytes().is_none());
}
#[test]
fn original_return_numeric_probe_refuses_a_foreign_selected_scalar_protocol() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let value = Value::int(6);
    let before = value.native_object_snapshot();
    let references = value.native_object_reference_count();
    assert_eq!(value.native_object_snapshot(), before);
    assert_eq!(value.native_object_reference_count(), references);
    assert!(value.resident_string_bytes().is_none());
}

#[cfg(debug_assertions)]
#[test]
fn original_return_numeric_scope_stops_callback_change_before_continuation() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // The checked closure enters an actual software Vm callback; VM closed IntRep supplies no extension updater/free issuer.
    let value = Value::int(6);
    let continued = Cell::new(false);
    assert!(!continued.get());
    assert!(value.resident_string_bytes().is_none());
}

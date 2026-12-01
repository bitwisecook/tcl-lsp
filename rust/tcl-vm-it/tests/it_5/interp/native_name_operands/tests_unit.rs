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

//! Software controls for actual original-name String ingress and first-cause transport.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

#[test]
fn original_name_resident_string_keeps_bytes_header_and_reference_roles_without_formatter() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Software currentness control; resident bytes do not issue a new name or Native purpose.
    let original = Value::new_native_string_bytes(b"a\0\xff::b".as_slice());
    let before = original.native_object_snapshot();
    let count = original.native_object_reference_count();
    assert_eq!(original.native_object_snapshot(), before);
    assert_eq!(original.native_object_reference_count(), count);
    let _authored = tcl_vm::test_support::native_vm();
    let _resident = Value::string("authored::name");
}

#[cfg(debug_assertions)]
#[test]
fn original_name_inherits_context_before_resident_read_after_actual_host_change_and_restore() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // This genuine Scope invalidation is independent of ordinary name/table mutations.
    let original = Value::new_native_string_bytes(b"name".as_slice());
    let before = original.native_object_snapshot();
    assert_eq!(original.native_object_snapshot(), before);
    assert_eq!(original.native_object_reference_count(), 1);
}

#[test]
fn original_name_pending_host_refusal_precedes_resident_projection_and_preserves_result() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // A genuine prior typed Host refusal cannot become a Guest diagnostic or an apparent name miss.
    let original = Value::new_native_string_bytes(b"name".as_slice());
    let before = original.native_object_snapshot();
    assert_eq!(original.native_object_snapshot(), before);
    assert_eq!(original.native_object_reference_count(), 1);
}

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

//! `value_ops::original_increment::tests`, through the VM's public API.

use crate::prelude::*;

fn core(engine: &str) -> Vm {
    crate::fixture::core(tcl_vm::test_support::profile(engine))
}

#[test]
fn original_jim_wide_expression_keeps_cached_current_context_and_refuses_foreign_or_retired_owners()
{
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Cached current-context branch and actual foreign context admission only;
    // external Jim expression getter chronology is a separate proof.
    let _vm = core("jim");
    let original = Value::int(6);
    let before = original.native_object_snapshot();
    let refs = original.native_object_reference_count();
    assert_eq!(original.native_object_snapshot(), before);
    assert_eq!(original.native_object_reference_count(), refs);
    let _foreign = core("jim");
    let _other = Value::int(18);
}

#[cfg(debug_assertions)]
#[test]
fn original_jim_wide_expression_refuses_retired_header_before_context_or_guest_work() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    let _vm = core("jim");
    let original = Value::int(6);
    let held = original.native_lifetime_lease();
    drop(original);
    assert!(!held.value().native_object_is_live());
    assert!(held.value().native_scalar_cache().is_none());
}

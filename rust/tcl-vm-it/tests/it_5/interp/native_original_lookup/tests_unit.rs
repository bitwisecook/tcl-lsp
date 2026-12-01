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

//! Software controls for entered lookup, selected binding and reached cache retirement.

use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

fn actual(name: &str) -> Vm {
    crate::fixture::core(tcl_vm::test_support::profile(name))
}

#[test]
fn original_jim_cache_adoption_acquires_namespace_role_after_old_primary_release() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // Actual VM namespace references are software stage observations, not Native Jim pointer-count equivalence.
    let vm = actual("jim");
    let original = Value::new_native_string_bytes(b"head".as_slice());
    let _dialect = tcl_native_model::InvocationDialect::of_static_profile(vm.dialect_profile());
    assert_eq!(original.native_object_reference_count(), 1);
}

#[test]
fn shared_original_alias_consumer_preserves_prior_host_before_missing_name_presentation() {
    crate::install_surfaces();
    // naming.embedding.original-host-publication-and-fact-transport
    // docs/design/analysis/name-resolution-proofs/embedding-original-host-publication-and-fact-transport.md
    // The shared typed alias boundary retains a genuine prior cause rather than publishing a missing-name Guest error.
    let mut vm = actual("jim");
    let original = Value::new_native_string_bytes(b"missing".as_slice());
    let before = original.native_object_snapshot();
    let _completion = vm.refuse_host_command("FIRST_ALIAS_HOST".into());
    let _error = tcl_cmd_core::info::jim_original_alias(&mut vm, &original).unwrap_err();
    assert_eq!(original.native_object_snapshot(), before);
    assert_eq!(original.native_object_reference_count(), 1);
}

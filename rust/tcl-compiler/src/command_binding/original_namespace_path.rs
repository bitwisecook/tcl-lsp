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

//! Whole original list operands select only existing namespace identities.

use super::ModuleCommandBindings;
use crate::signature_scan::scope::SignatureSourceNameInput;
use tcl_names::namespace::SourceNamespaceKey;

/// All list elements must resolve before the caller installs a path.
/// This allocates no namespace and supplies no runtime token or storage.
pub(super) fn select(
    state: &ModuleCommandBindings,
    current: &SourceNamespaceKey,
    input: &SignatureSourceNameInput,
) -> Option<Vec<SourceNamespaceKey>> {
    // naming.namespace.original-counted-path-transfer
    // docs/design/analysis/name-resolution-proofs/namespace-original-counted-path-transfer.md
    let policy = state.baseline.execution_name_policy?.native_recipe()?;
    let tcl_syntax::naming::NativeNameProtocol::C(version) = policy.recipe() else {
        return None;
    };
    let word = input.original_word_key()?;
    if version < tcl_dialect::TclVersion::V8_5
        || input.policy() != policy
        || state.has_opaque_domain()
        || state.baseline.unknown_entry
        || !state.namespaces.contains(current)
        || state.unknown_lookup_namespaces.contains(current)
        || !input.is_current(&state.source_variables)
        || state.current_source_origin.as_ref()?.source_image() != word.source_image()
    {
        return None;
    }
    let scope = state.original_namespace_geometry(current, policy)?;
    let elements =
        tcl_syntax::list::split_native_list_bytes(input.bytes(), policy.string_protocol()).ok()?;
    elements
        .iter()
        .map(|element| {
            let path = policy
                .recipe()
                .namespace_address_path(scope.context()?, element)
                .ok()?;
            state
                .original_namespace_key_for_path(&path, policy)
                .into_proven()
                .filter(|key| !state.unknown_lookup_namespaces.contains(key))
        })
        .collect()
}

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

//! Independently captured namespace table allocation facts, without values.

use crate::var_resolve::ResolveContext;
use tcl_names::namespace::SourceNamespaceKey;
use tcl_names::variable::VariableCellKey;
use tcl_runtime_api::NativeCompilationEntry;

pub(super) fn install(variables: &mut ResolveContext, entry: &NativeCompilationEntry) {
    let Some(protocol) = entry.command_name_policy() else {
        return;
    };
    if protocol.authority() != tcl_syntax::naming::NamePolicyAuthority::Native
        || entry
            .execution_point
            .and_then(tcl_syntax::naming::NamePolicyProtocol::for_native_point)
            != Some(protocol)
    {
        return;
    }
    let Some(tables) = &entry.namespace_variable_tables else {
        return;
    };
    for table in tables {
        // Reject conflicting, foreign, retired or unrepresented incarnations.
        // Neither a reporting path nor command-table closure supplies a table.
        if table.namespace.interpreter != entry.interpreter
            || tables
                .iter()
                .filter(|other| other.namespace.token == table.namespace.token)
                .count()
                != 1
            || !entry
                .namespaces
                .iter()
                .any(|row| row.token == table.namespace.token && row.visible)
            || entry
                .retained_namespace_context(table.namespace.token)
                .ok()
                .as_ref()
                != Some(&table.namespace)
        {
            continue;
        }
        if protocol.recipe().is_jim084() && !jim_global_table(entry, &table.namespace) {
            continue;
        }
        // The table inventory retains every counted native key, including opaque units.
        let roots = table.roots.iter().cloned();
        let identity = SourceNamespaceKey::Native(table.namespace.clone());
        variables
            .namespace_cells
            .present
            .extend(roots.into_iter().map(|simple| VariableCellKey::Namespace {
                identity: identity.clone(),
                simple,
            }));
        variables.namespace_cells.closed_namespaces.insert(identity);
    }
}

// Jim namespace-object names address one flat table at the actual root.
// A named namespace's C-style geometry cannot issue a second Jim table.
fn jim_global_table(
    entry: &NativeCompilationEntry,
    namespace: &tcl_runtime_api::native_compilation::NativeNamespaceContext,
) -> bool {
    if !namespace.path.is_root() {
        return false;
    }
    let mut roots = entry.namespaces.iter().filter(|row| {
        row.visible
            && row.path.is_root()
            && row
                .jim_namespace_object
                .as_ref()
                .is_some_and(|object| object.as_bytes() == b"")
    });
    roots
        .next()
        .is_some_and(|root| root.token == namespace.token)
        && roots.next().is_none()
}

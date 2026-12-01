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
use tcl_compiler::command_binding::*;

#[test]
// Implementation contract: naming.variable.hosted-storage-context
// docs/design/analysis/name-resolution-proofs/variable-hosted-storage-context.md
fn hosted_storage_entry_is_independent_of_registry_and_source_name_policy() {
    crate::install_surfaces();
    use tcl_registry::f5::BigIpExecutionContext;
    let entry = SourceAnalysisEntry {
        hosted_execution_context: Some(BigIpExecutionContext::TmmIRule),
        ..Default::default()
    };
    assert_eq!(
        entry.options().hosted_execution_context,
        entry.hosted_execution_context
    );
    let different = SourceAnalysisEntry {
        hosted_execution_context: Some(BigIpExecutionContext::IAppImplementation),
        ..entry.clone()
    };
    assert_ne!(entry, different);
    assert_ne!(
        entry.options().hosted_execution_context,
        different.options().hosted_execution_context
    );
}

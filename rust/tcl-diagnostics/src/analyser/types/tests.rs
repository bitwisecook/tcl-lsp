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

use super::*;
use tcl_model::scope::ScopeKind;

#[test]
fn scope_default_is_global() {
    let s = Scope::default();
    assert_eq!(s.kind, ScopeKind::Global);
    assert_eq!(s.name, "::");
    assert_eq!(s.variables.len(), 0);
    assert_eq!(s.procs.len(), 0);
    assert_eq!(s.classes.len(), 0);
    assert_eq!(s.children, [] as [crate::analyser::types::Scope; 0]);
}

#[test]
fn analysis_result_default_is_empty() {
    let r = AnalysisResult::default();
    assert_eq!(r.global_scope.kind, ScopeKind::Global);
    assert_eq!(r.all_procs.len(), 0);
    assert_eq!(r.all_classes.len(), 0);
    assert_eq!(r.all_variables.len(), 0);
    assert_eq!(r.diagnostics, [] as [crate::analyser::types::Diagnostic; 0]);
    assert_eq!(
        r.command_invocations,
        [] as [tcl_binding::signature_scan::types::SignatureCommandInvocation; 0]
    );
    assert_eq!(
        r.package_requires,
        [] as [tcl_binding::signature_scan::types::SignaturePackageRequire; 0]
    );
    assert_eq!(
        r.source_targets,
        [] as [tcl_binding::signature_scan::types::SignatureSource; 0]
    );
    assert_eq!(r.command_aliases.len(), 0);
    assert_eq!(
        r.namespace_imports,
        [] as [tcl_model::declaration_records::SignatureNamespaceImport; 0]
    );
    assert!(r.unknown_proc_info.is_none());
}

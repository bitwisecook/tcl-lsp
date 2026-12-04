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

//! The module mutation summary: frame opacity, trust snapshots and procedure-binding trust.

use super::*;

/// The snapshot is the per-procedure lattice memo's trust fact, so every
/// field of the summary must survive the round trip and take part in the
/// key: a memo taken under one binding state must never answer for
/// another. The literal names every field, so a field added to the
/// summary fails to compile here until it is carried.
#[test]
fn opaque_namespace_imports_preserve_empty_command_tails() {
    // naming.analysis.constructed-key-consumer-projections
    // docs/design/analysis/name-resolution-proofs/constructed-key-consumer-projections.md
    let mutations = ModuleCommandMutations {
        opaque_namespaces: ["::ns".to_owned()].into_iter().collect(),
        ..ModuleCommandMutations::default()
    };
    for name in ["ns::", "::ns::", "::ns::::", "::ns::ordinary"] {
        assert!(!mutations.trusts_proc_binding(name), "{name}");
    }
    assert!(mutations.trusts_proc_binding("::ns"));
    assert!(mutations.trusts_proc_binding("::other::"));
}

#[test]
fn rebound_candidates_include_relative_qualified_names() {
    // naming.analysis.constructed-key-consumer-projections
    // docs/design/analysis/name-resolution-proofs/constructed-key-consumer-projections.md
    let namespace = crate::command_binding::ir::ExecutionNamespace::exact("::ns");
    for (written, expected) in [
        ("inner::p", vec!["::inner::p", "::ns::inner::p"]),
        ("p", vec!["::ns::p", "::p"]),
        ("::inner::p", vec!["::inner::p"]),
    ] {
        let mut bindings = ModuleCommandBindings::default();
        bindings.record_proc_rebound_candidates(written, &namespace);
        assert_eq!(
            bindings.proc_rebound_names,
            expected.into_iter().map(String::from).collect()
        );
        assert!(bindings.bindings.is_empty());
    }
}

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

//! Moved from `tcl-compiler/src/command_binding/original_namespace_deletion.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

fn analyse(
    source: &str,
    version: tcl_dialect::TclVersion,
) -> tcl_compiler::command_binding::SourceCommandBindings {
    let owner = tcl_registry::model::ingress::static_context_for(version.dialect_profile_name());
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        owner.commands().facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    )
}

#[test]
// Implementation contract: naming.namespace.original-fresh-namespace-deletion
// docs/design/analysis/name-resolution-proofs/namespace-original-fresh-deletion.md
fn original_fresh_namespace_delete_closes_only_empty_cells_and_intrinsic_procedures() {
    crate::install_surfaces();
    // naming.namespace.original-fresh-namespace-deletion
    // docs/design/analysis/name-resolution-proofs/namespace-original-fresh-deletion.md
    for version in tcl_dialect::TclVersion::ALL {
        for source in [
            "namespace eval N {proc p {} {}}; namespace delete N; namespace eval N {}",
            r"namespace eval N\uD800 {proc p\uD801 {} {}}; namespace delete N\uD800; namespace eval N\uD800 {}",
            "namespace eval A {proc p {} {}}; namespace eval B {proc q {} {}}; namespace delete A B",
        ] {
            let bindings = analyse(source, version);
            let world = bindings
                .original_completed_command_world()
                .unwrap_or_else(|| panic!("{}: {source}", version.dialect_profile_name()));
            assert_eq!(
                world.declarations().count(),
                0,
                "{}: {source}",
                version.dialect_profile_name()
            );
        }
    }
}

#[test]
// Implementation contract: naming.namespace.original-fresh-namespace-deletion
// docs/design/analysis/name-resolution-proofs/namespace-original-fresh-deletion.md
fn original_namespace_delete_refuses_missing_unknown_and_overlapping_targets() {
    crate::install_surfaces();
    // naming.namespace.original-fresh-namespace-deletion
    // docs/design/analysis/name-resolution-proofs/namespace-original-fresh-deletion.md
    for version in tcl_dialect::TclVersion::ALL {
        for source in [
            "namespace eval N {proc p {} {}}; namespace delete M",
            "namespace eval N {proc p {} {}}; namespace delete $unknown",
            "namespace eval N {proc p {} {}}; namespace delete N N",
            "namespace eval N {namespace eval child {proc p {} {}}}; namespace delete N ::N::child",
            "namespace eval N {set value DATA}; namespace delete N",
        ] {
            assert!(
                analyse(source, version)
                    .original_completed_command_world()
                    .is_none(),
                "{}: {source}",
                version.dialect_profile_name()
            );
        }
    }
}

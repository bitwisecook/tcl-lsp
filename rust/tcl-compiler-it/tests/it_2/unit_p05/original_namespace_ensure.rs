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

//! Moved from `tcl-compiler/src/command_binding/original_namespace_ensure.rs` (item 264a): these tests read the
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
fn original_namespace_ensure_does_not_close_unknown_operands_or_body_observers() {
    crate::install_surfaces();
    // naming.namespace.original-counted-namespace-allocation
    // docs/design/analysis/name-resolution-proofs/namespace-original-counted-allocation.md
    for version in tcl_dialect::TclVersion::ALL {
        for source in [
            "namespace eval $unknown {proc p {} {}}",
            r"namespace eval N\uD800 {unknown_callback}",
            r"namespace eval N\uD800 $unknown_body",
        ] {
            assert!(
                analyse(source, version)
                    .original_completed_command_world()
                    .is_none(),
                "{version:?}: {source}"
            );
        }
    }
}

#[test]
fn original_namespace_ensure_completes_the_nested_declaration_world() {
    crate::install_surfaces();
    // naming.namespace.original-counted-namespace-allocation
    // docs/design/analysis/name-resolution-proofs/namespace-original-counted-allocation.md
    for version in tcl_dialect::TclVersion::ALL {
        let source = r"namespace eval N\uD800 {namespace eval child {proc p\uD801 {} {}}}";
        let bindings = analyse(source, version);
        assert_eq!(
            bindings
                .original_completed_command_world()
                .unwrap()
                .declarations()
                .count(),
            1
        );
    }
}

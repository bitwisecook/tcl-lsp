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

//! Moved from `tcl-compiler/src/command_binding/original_namespace_body.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

fn analyse(
    source: &str,
    version: tcl_dialect::TclVersion,
) -> tcl_compiler::command_binding::SourceCommandBindings {
    let registry =
        tcl_registry::model::ingress::static_context_for(version.dialect_profile_name()).commands();
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

#[test]
fn original_namespace_activation_retains_selected_source_identity_before_child_words() {
    crate::install_surfaces();
    // Implementation contract: naming.namespace.original-entered-body-completion
    // docs/design/analysis/name-resolution-proofs/namespace-original-entered-body-completion.md
    for version in tcl_dialect::TclVersion::ALL {
        let source = "namespace eval A {proc p {} {}}; set checkpoint READY";
        let bindings = analyse(source, version);
        let child = bindings
            .invocation_at_source("proc", u32::try_from(source.find("proc").unwrap()).unwrap());
        assert_eq!(
            child.variable_context.namespace_identity,
            Some(tcl_names::namespace::SourceNamespaceKey::authored("::A")),
            "{version:?}"
        );
        assert!(matches!(
            child.variable_frame.layout(),
            tcl_names::variable::VariableExecutionFrame::NamespaceActivation { .. }
        ));
        let parent = bindings.invocation_at_source(
            "set",
            u32::try_from(source.find("set checkpoint").unwrap()).unwrap(),
        );
        assert_ne!(
            parent.variable_context.namespace_identity,
            child.variable_context.namespace_identity
        );
    }
}

#[test]
fn original_namespace_body_keeps_completed_child_and_restores_parent() {
    crate::install_surfaces();
    // Implementation contract: naming.namespace.original-entered-body-completion
    // docs/design/analysis/name-resolution-proofs/namespace-original-entered-body-completion.md
    for version in tcl_dialect::TclVersion::ALL {
        let source = "namespace eval A {proc p {} {}}; set checkpoint READY";
        let bindings = analyse(source, version);
        let world = bindings
            .original_completed_command_world()
            .unwrap_or_else(|| panic!("{}", version.dialect_profile_name()));
        let entries = world.declarations().collect::<Vec<_>>();
        let [entry] = entries.as_slice() else {
            panic!("one nested declaration")
        };
        assert_eq!(entry.slot().simple.as_bytes(), b"p");
        let point = bindings.invocation_at_source(
            "set",
            u32::try_from(source.find("set checkpoint").unwrap()).unwrap(),
        );
        assert_eq!(point.lookup_namespace, "::");
        assert!(matches!(
            point.variable_frame.layout(),
            tcl_names::variable::VariableExecutionFrame::Global
        ));
    }
}

#[test]
fn original_namespace_body_refuses_unrepresented_and_abrupt_children() {
    crate::install_surfaces();
    // Implementation contract: naming.namespace.original-entered-body-completion
    // docs/design/analysis/name-resolution-proofs/namespace-original-entered-body-completion.md
    for version in tcl_dialect::TclVersion::ALL {
        for source in [
            "namespace eval A {unknownChild}",
            "namespace eval A {error BOOM}",
            "namespace eval A {return EARLY}",
            "namespace eval A $unknownBody",
        ] {
            assert!(
                analyse(source, version)
                    .original_completed_command_world()
                    .is_none(),
                "{version:?}: {source}"
            );
        }
        let source = "proc namespace args {}; namespace eval A {}; set checkpoint READY";
        let bindings = analyse(source, version);
        assert!(
            bindings.original_completed_command_world().is_some(),
            "{version:?}: complete replacement body"
        );
        let point = bindings.invocation_at_source(
            "set",
            u32::try_from(source.find("set checkpoint").unwrap()).unwrap(),
        );
        assert!(
            !point
                .known_namespaces
                .iter()
                .any(|namespace| namespace == "::A"),
            "replacement procedure cannot donate namespace creation"
        );
    }
}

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

//! Moved from `tcl-compiler/src/command_binding/registered_class_factory.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use

fn analyse(
    source: &str,
    version: tcl_dialect::TclVersion,
) -> tcl_compiler::command_binding::SourceCommandBindings {
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    let registry =
        tcl_registry::model::ingress::static_context_for(version.dialect_profile_name()).commands();
    tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            ..Default::default()
        },
    )
}

#[test]
fn original_configurable_class_manufactures_a_named_receiver() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-configurable-factory-support
    // docs/design/analysis/name-resolution-proofs/tcloo-original-configurable-factory-support.md
    for version in [tcl_dialect::TclVersion::V9_0, tcl_dialect::TclVersion::V9_1] {
        let source = "oo::configurable create C {property readable -kind readable writable -kind writable}; C create object; object configure";
        let bindings = analyse(source, version);
        let point = bindings.invocation_at_source(
            "object",
            u32::try_from(source.rfind("object configure").unwrap()).unwrap(),
        );
        let receiver = point
            .named_object_instance_at_dispatch()
            .expect("actual source manufacture receipt");
        assert!(receiver.class_target().identity.is_some());
    }
}

#[test]
fn original_configurable_existing_classes_keep_their_receiver_after_the_support_moves() {
    crate::install_surfaces();
    // Implementation contract: naming.tcloo.original-configurable-factory-support
    // docs/design/analysis/name-resolution-proofs/tcloo-original-configurable-factory-support.md
    for version in [tcl_dialect::TclVersion::V9_0, tcl_dialect::TclVersion::V9_1] {
        let source = "oo::configurable create C {}; rename ::oo::configuresupport::configurable ::HeldSupport; C create object; object configure; oo::configurable create Later {}";
        let bindings = analyse(source, version);
        let point = bindings.invocation_at_source(
            "object",
            u32::try_from(source.find("object configure").unwrap()).unwrap(),
        );
        let receiver = point
            .named_object_instance_at_dispatch()
            .expect("retained support allocation survives its name move");
        assert!(receiver.class_target().identity.is_some());
    }
}

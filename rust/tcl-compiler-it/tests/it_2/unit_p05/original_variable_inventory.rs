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

//! Moved from `tcl-compiler/src/command_binding/original_variable_inventory.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p05-parent-use
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
// p05-parent-use
// p05-parent-use
// p05-parent-use
// p05-parent-use

#[test]
// Implementation contract: naming.variable.original-ssa-definition-operand
// docs/design/analysis/name-resolution-proofs/original-ssa-definition-operand.md
fn original_operand_inventory_keeps_one_written_definition_place() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
    let source = r"set v\uD800 42; set v\uD801 OTHER";
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let segments = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
    let tokens = |index: usize| {
        let segment = &segments[index];
        let mut tokens = tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
            &tcl_lexer::SourceMap::new(source),
            config,
            segment,
        );
        tokens.facts.source_binding =
            Some(bindings.invocation_at_source("set", segment.span.start()));
        tokens
    };
    let first = tokens(0);
    let left = first.source_binding().unwrap();
    let normal = tcl_compiler::registry_invocation::normal_transfer_invocation(
        registry.facts(),
        None,
        &first,
    )
    .unwrap();
    let definitions = normal.written_definition_places(&left.variable_context, registry.facts());
    assert_eq!(definitions.len(), 1);
    assert_eq!(definitions[0].0, 0);
    assert!(tcl_compiler::var_resolve::canonical_binding_value_key(&definitions[0].1).is_some());
}

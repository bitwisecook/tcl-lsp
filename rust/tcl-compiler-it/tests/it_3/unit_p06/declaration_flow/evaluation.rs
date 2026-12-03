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

//! Evaluated reports: retained inventory, missing reads, overwrites and zero-trip paths.

use tcl_compiler::command_binding::ir::CommandTokens;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;

#[test]
fn unentered_declaration_suffix_does_not_grant_original_dispatch() {
    crate::install_surfaces();
    let source = "proc f {p} {set b [set {$p}]; set a 1; set a 2; return $a}";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let dialect = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::of_dialect_name(Some("tcl8.6")).unwrap(),
    );
    let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
    let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..tcl_compiler::command_binding::SourceAnalysisOptions::default()
        },
    );
    let original = "set a 1";
    let offset = u32::try_from(source.find(original).unwrap()).unwrap();
    let segment =
        tcl_source::segment::segment_commands_with_offset_and_config(original, offset, config)
            .remove(0);
    let mut tokens = CommandTokens::from_segmented(
        &tcl_lexer::SourceImage::document(source).source_map(),
        config,
        &segment,
    );
    bindings.stamp_original_tokens(&mut tokens);
    let binding = tokens.source_binding().unwrap();
    assert!(!binding.unobserved_native_dispatch());
    assert!(!binding.original_arguments_complete_normally(&tokens));
}

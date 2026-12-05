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

//! Moved from `tcl-compiler/src/value_shapes.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_analysis::value_shapes::*;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::word_subst::parse_command_substitution_with_spans_and_config;

#[test]
fn original_bracket_projection_keeps_body_bom_and_original_child_coordinates() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Genuine original parent/child word geometry; no evaluated child result/admission.
    let mut prepared = tcl_diagnostics::analyser::Analyser::new();
    let input = prepared.prepare_analysis_input("tcl9.1").unwrap();
    let source = "puts [\u{feff}unknown argument]";
    let identities =
        tcl_binding::realm::document_realm_bindings_with_resolved_input(source, &input, None);
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        input.lexer_config(),
    )
    .pop()
    .unwrap();
    let mut parent = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        input.lexer_config(),
        &command,
    );
    identities
        .source_bindings_ref()
        .stamp_original_tokens(&mut parent);
    let child =
        command_substitution_tokens(&parent.words()[1], Some(&parent), input.lexer_config())
            .unwrap();
    assert_eq!(child.len(), 1);
    assert_eq!(child[0].argv_texts, ["\u{feff}unknown", "argument"]);
    assert_eq!(child[0].argv[0].start(), 6);
    assert_eq!(
        source.get(child[0].argv[0].as_range()),
        Some("\u{feff}unknown")
    );
    assert_eq!(child[0].facts.nested_bindings, parent.facts.nested_bindings);
    let site = child[0]
        .source_binding()
        .unwrap()
        .invocation_site()
        .unwrap();
    assert_eq!(site.offset, 6);
    assert_eq!(site.source.source_image().bytes(), source.as_bytes());
    let (head, arguments) = parse_command_substitution_with_spans_and_config(
        "[\u{feff}unknown argument]",
        input.lexer_config(),
    )
    .unwrap();
    assert_eq!(head, "\u{feff}unknown");
    assert_eq!(arguments[0].0, "argument");
    assert_eq!(arguments[0].1.start(), 12);
}

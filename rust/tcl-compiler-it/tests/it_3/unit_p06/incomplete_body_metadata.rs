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

//! Moved from `tcl-compiler/src/command_binding/incomplete_body_metadata.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_binding::command_binding::SourceCommandBindings;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_lexer::LexerConfig;
use tcl_lexer::SourceImage;
use tcl_lexer::Span;
//
//
//
//

#[test]
fn incomplete_original_braced_body_owns_geometry_without_a_complete_word() {
    crate::install_surfaces();
    // Implementation contract: naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
    let source = "proc p {} {\n    puts [set x]\n    if {$flag} {puts x}\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl8.6");
    let config = analysis.body_lexer_config.unwrap();
    let image = SourceImage::document(source);
    let registry = analysis.resolved_registry().unwrap();
    let realm = analysis.retained_command_realm().unwrap();
    let end = u32::try_from(source.len()).unwrap();
    let start = u32::try_from(source.find("{\n").unwrap() + 1).unwrap();
    assert_eq!(
        realm.original_incomplete_body_region_at(&image, config, end, registry),
        Some(Span::new(start, end))
    );
    assert!(
        realm
            .original_incomplete_body_region_at(
                &SourceImage::native(source.as_bytes()),
                config,
                end,
                registry,
            )
            .is_none()
    );
    let shadowed = "proc proc args {}; proc p {} {\n    puts x\n";
    let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(shadowed, "tcl8.6");
    assert!(
        analysis
            .retained_command_realm()
            .unwrap()
            .original_incomplete_body_region_at(
                &SourceImage::document(shadowed),
                analysis.body_lexer_config.unwrap(),
                u32::try_from(shadowed.len()).unwrap(),
                analysis.resolved_registry().unwrap(),
            )
            .is_none()
    );
}

fn inspect(
    source: &str,
    child: &str,
    unknown_entry: bool,
) -> (
    SourceCommandBindings,
    tcl_binding::command_binding::ir::CommandTokens,
) {
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let dialect = tcl_native_model::InvocationDialect::of_profile(registry.profile().unwrap());
    let config = LexerConfig::from_grammar(dialect.lexer_grammar);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        tcl_binding::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(dialect),
            unknown_entry,
            ..Default::default()
        },
    );
    let offset = u32::try_from(source.find(child).unwrap()).unwrap();
    let segments =
        tcl_source::segment::segment_commands_with_offset_and_config(child, offset, config);
    let mut tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        &segments[0],
    );
    bindings.stamp_original_tokens(&mut tokens);
    (bindings, tokens)
}

#[test]
fn incomplete_original_body_prefix_has_grammar_without_a_complete_body() {
    crate::install_surfaces();
    // Implementation contract: naming.source.incomplete-body-header-metadata
    // docs/design/analysis/name-resolution-proofs/incomplete-body-header-metadata.md
    let source = "proc p {} \"puts ";
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let config = LexerConfig::from_grammar(registry.profile().unwrap().grammar);
    let image = SourceImage::document(source);
    let region = Span::new(0, u32::try_from(image.len()).unwrap());
    let fatal = tcl_lexer::native_script_words_in(image.clone(), region, config)
        .unwrap()
        .fatal_tail
        .unwrap();
    assert_eq!(fatal.cut.message, tcl_lexer::MISSING_QUOTE);
    let segments =
        tcl_source::segment::segment_commands_image_with_offset_and_config(&image, 0, config)
            .unwrap();
    // Editor recovery flags do not supply the original parser's cut.
    assert!(!segments[0].is_partial);
    let (_bindings, tokens) = inspect(source, "puts ", false);
    let binding = tokens.source_binding().unwrap();
    assert!(binding.original_normal_result(&tokens).is_none());
    assert!(!binding.original_invocation_completes_normally(&tokens));
    let mut changed = tokens.clone();
    let tcl_source::words::WordExpr::Literal { text, .. } = &mut changed.word_exprs[0] else {
        panic!("literal original head");
    };
    *text = "foreign".into();
    let (_unknown, _tokens) = inspect(source, "puts ", true);
    let mut foreign_registry = tcl_registry::CommandRegistry::build_default()
        .project_for_profile(registry.profile().unwrap());
    foreign_registry.insert(tcl_registry::CommandSpec {
        name: "extra",
        ..tcl_registry::CommandSpec::DEFAULT
    });
}

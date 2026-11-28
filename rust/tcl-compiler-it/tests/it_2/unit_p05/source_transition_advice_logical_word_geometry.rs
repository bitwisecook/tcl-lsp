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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/logical_word_geometry.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

fn analyse(source: &str) -> tcl_compiler::analyser::AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name)
}
#[test]
fn logical_body_word_geometry_keeps_dynamic_heads_without_selected_schema() {
    crate::install_surfaces();
    for source in [
        "proc f {} {set ns mypkg; ${ns}::dowork arg}",
        "proc f {} {if 1 {${ns}::dowork arg}}",
        "oo::class create C {method run {} {${ns}::dowork arg}}",
    ] {
        let analysis = analyse(source);
        let input = analysis.resolved_input.as_ref().unwrap();
        let realm = analysis.retained_command_realm().unwrap();
        let image = tcl_lexer::SourceImage::document(source);
        let start = u32::try_from(source.find("${ns}::dowork").unwrap()).unwrap();
        let span =
            tcl_lexer::Span::new(start, start + u32::try_from("${ns}::dowork".len()).unwrap());
        let (word, head) = realm
            .original_written_word_at_span_in_source(&image, span, input.lexer_config())
            .expect("original body syntax does not require selected dynamic head");
        assert_eq!(head, start);
        assert_eq!(word.try_text().unwrap(), "${ns}::dowork");
        assert!(!word.group().expand);
        assert!(
            tcl_compiler::registry_invocation::source_structure::source_registry_words_at(
                source, &analysis, start
            )
            .is_none()
        );
    }
}
#[test]
fn logical_body_word_geometry_refuses_changed_source_and_inert_script_data() {
    crate::install_surfaces();
    let source = "proc f {} {${ns}::dowork arg}; set inert {${ns}::dowork arg}";
    let analysis = analyse(source);
    let input = analysis.resolved_input.as_ref().unwrap();
    let realm = analysis.retained_command_realm().unwrap();
    let start = u32::try_from(source.find("${ns}::dowork").unwrap()).unwrap();
    let span = tcl_lexer::Span::new(start, start + u32::try_from("${ns}::dowork".len()).unwrap());
    let image = tcl_lexer::SourceImage::document(source);
    assert!(
        realm
            .original_written_word_at_span_in_source(&image, span, input.lexer_config())
            .is_some()
    );
    let changed = tcl_lexer::SourceImage::document(&source.replace("dowork", "changed"));
    assert!(
        realm
            .original_written_word_at_span_in_source(&changed, span, input.lexer_config())
            .is_none()
    );
    let mut config = input.lexer_config();
    config.strict_quoting ^= true;
    assert!(
        realm
            .original_written_word_at_span_in_source(&image, span, config)
            .is_none()
    );
    let inert = u32::try_from(source.rfind("${ns}::dowork").unwrap()).unwrap();
    let inert_span =
        tcl_lexer::Span::new(inert, inert + u32::try_from("${ns}::dowork".len()).unwrap());
    assert!(
        realm
            .original_written_word_at_span_in_source(&image, inert_span, input.lexer_config())
            .is_none()
    );
}

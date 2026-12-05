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

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};

fn editors_withhold(source: &str, analysis: &AnalysisResult) {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    assert_eq!(
        tcl_ide_assist::completion::completions(source, 0, 14, analysis, None, None, profile),
        [] as [tcl_ide_assist::completion::CompletionItem; 0]
    );
    assert_eq!(
        tcl_ide_nav::definition::definition(source, 0, 13, analysis),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    assert!(tcl_ide_assist::hover::hover(source, 0, 13, analysis, None).is_none());
    assert_eq!(
        tcl_ide_nav::type_definition::type_definition(source, 0, 13, analysis),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    assert_eq!(
        tcl_ide_nav::call_hierarchy::prepare(source, 0, 13, analysis),
        [] as [tcl_ide_nav::call_hierarchy::CallHierarchyItem; 0]
    );
}

#[test]
fn supplied_editor_entries_do_not_use_logical_purpose_as_source_currency() {
    super::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    let source = "proc p {} {}; p";
    let mut analysis = Analyser::new().analyse(source, "tcl");
    assert_ne!(
        tcl_ide_nav::definition::definition(source, 0, 13, &analysis),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    assert!(tcl_ide_assist::hover::hover(source, 0, 13, &analysis, None).is_some());
    assert_ne!(
        tcl_ide_nav::call_hierarchy::prepare(source, 0, 13, &analysis),
        [] as [tcl_ide_nav::call_hierarchy::CallHierarchyItem; 0]
    );
    assert_ne!(
        tcl_ide_assist::completion::completions(
            source,
            0,
            14,
            &analysis,
            None,
            None,
            tcl_dialect::DialectProfile::plain_tcl()
        ),
        [] as [tcl_ide_assist::completion::CompletionItem; 0]
    );
    editors_withhold("proc q {} {}; q", &analysis);
    let config = analysis.body_lexer_config.unwrap();
    analysis.body_lexer_config.as_mut().unwrap().strict_quoting = !config.strict_quoting;
    editors_withhold(source, &analysis);
    analysis.body_lexer_config = Some(config);
    analysis.resolved_input = None;
    editors_withhold(source, &analysis);
}

#[test]
fn original_logical_type_advice_keeps_current_class_source_and_withdraws_stale_owner() {
    super::install_surfaces();
    // naming.core.original-dispatch-region-context
    // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
    let source = "oo::class create C {method m {} {}; method again {} {my m}}";
    let mut analysis = Analyser::new().analyse(source, "tcl");
    let cursor = u32::try_from(source.rfind('m').unwrap()).unwrap();
    assert!(analysis.allows_lexical_declaration_advice());
    assert_eq!(
        tcl_ide_nav::type_definition::type_definition(source, 0, cursor, &analysis).len(),
        1
    );
    assert_eq!(
        tcl_ide_nav::type_definition::type_definition(
            &source.replace("my m", "my x"),
            0,
            cursor,
            &analysis
        ),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    analysis.resolved_input = None;
    assert_eq!(
        tcl_ide_nav::type_definition::type_definition(source, 0, cursor, &analysis),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
}

fn analyse_variable(source: &str) -> AnalysisResult {
    let mut preparer = Analyser::new();
    let input = preparer.prepare_analysis_input("tcl8.6").unwrap();
    Analyser::new()
        .with_resolved_input(input)
        .analyse(source, "tcl8.6")
}
fn position(source: &str, offset: usize) -> (u32, u32) {
    let pos = tcl_lexer::LineIndex::new_lsp(source)
        .position_at_utf16(u32::try_from(offset).unwrap(), source);
    (pos.line, pos.character.get())
}
fn assert_end_answer(source: &str, read: &str) {
    let analysis = analyse_variable(source);
    let end = source.rfind(read).unwrap() + read.len();
    let (line, character) = position(source, end);
    let (inside_line, inside_character) = position(source, end - 1);
    let inside =
        tcl_ide_nav::definition::definition(source, inside_line, inside_character, &analysis);
    assert!(!inside.is_empty(), "{source}");
    assert_eq!(
        tcl_ide_nav::definition::definition(source, line, character, &analysis),
        inside
    );
    let inside =
        tcl_ide_assist::hover::hover(source, inside_line, inside_character, &analysis, None)
            .unwrap();
    assert!(inside.value.contains("Variable"));
    assert_eq!(
        tcl_ide_assist::hover::hover(source, line, character, &analysis, None)
            .unwrap()
            .value,
        inside.value
    );
    assert!(matches!(
        tcl_ide_names::variable_symbol::select(source, &analysis, line, character),
        std::ops::ControlFlow::Break(Some(_))
    ));
}
#[test]
fn original_variable_word_end_keeps_native_scalar_qualified_array_and_unicode_owners() {
    super::install_surfaces();
    for (source, read) in [
        ("set x 42\nputs $x", "$x"),
        ("set x 42\nputs $x\n", "$x"),
        ("set x 42\r\nputs $x\r\n", "$x"),
        ("set ::x 42\nputs $::x\n", "$::x"),
        ("set data(key) 42\nputs $data(key)\n", "$data(key)"),
        ("set {café🧪} 42\nputs ${café🧪}\n", "${café🧪}"),
    ] {
        assert_end_answer(source, read);
    }
}
#[test]
fn original_variable_word_end_preserves_adjacent_roots_and_rejects_literal_tails() {
    super::install_surfaces();
    let source = "set x 42\nset y 7\nputs $x$y\n";
    let analysis = analyse_variable(source);
    let (line, character) = position(source, source.rfind("$x").unwrap() + 2);
    let definitions = tcl_ide_nav::definition::definition(source, line, character, &analysis);
    assert_eq!(definitions.len(), 1);
    assert_eq!(definitions[0].start_line, 1);
    for source in ["set x 42\nputs $x-tail\n", "set x 42\nputs $x\"tail\"\n"] {
        let analysis = analyse_variable(source);
        let (line, character) = position(source, source.rfind("$x").unwrap() + 2);
        assert_eq!(
            tcl_ide_nav::definition::definition(source, line, character, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
    }
    let source = "set x 42\nputs $x\n";
    let analysis = analyse_variable(source);
    assert_eq!(
        tcl_ide_nav::definition::definition(source, 2, 0, &analysis),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    assert!(tcl_ide_assist::hover::hover(source, 2, 0, &analysis, None).is_none());
}
#[test]
fn original_variable_word_end_refuses_surrogate_interiors_and_invalid_positions() {
    super::install_surfaces();
    let source = "set {café🧪} 42\nputs ${café🧪}\n";
    assert_end_answer(source, "${café🧪}");
    let analysis = analyse_variable(source);
    let (line, character) = position(source, source.rfind('🧪').unwrap());
    for (line, character) in [(line, character + 1), (line, u32::MAX), (u32::MAX, 0)] {
        assert_eq!(
            tcl_ide_nav::definition::definition(source, line, character, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
        assert!(tcl_ide_assist::hover::hover(source, line, character, &analysis, None).is_none());
    }
    let changed = source.replace("42", "43");
    let (line, character) = position(
        source,
        source.rfind("${café🧪}").unwrap() + "${café🧪}".len(),
    );
    assert_eq!(
        tcl_ide_nav::definition::definition(&changed, line, character, &analysis),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
    assert!(tcl_ide_assist::hover::hover(&changed, line, character, &analysis, None).is_none());
}
#[test]
fn original_variable_word_end_keeps_unknown_names_and_incomplete_words_unavailable() {
    super::install_surfaces();
    for (source, read) in [
        ("puts $puts\n", "$puts"),
        ("set x 42\nputs \"$x", "$x"),
        ("set x 42\nputs {*}$x\n", "$x"),
        ("set x 42\nputs {$x}\n", "{$x}"),
    ] {
        let analysis = analyse_variable(source);
        let (line, character) = position(source, source.rfind(read).unwrap() + read.len());
        assert_eq!(
            tcl_ide_nav::definition::definition(source, line, character, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
    }
}

mod tests {
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_model::source_structure::SourceSyntaxCoverage;
    use tcl_model::input::ResolvedAnalysisInput;

    #[test]
    fn current_source_currency_is_independent_of_advice_and_execution_purpose() {
        crate::install_surfaces();
        // naming.core.original-dispatch-region-context
        // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
        let source = "proc p {} {}; p";
        for dialect in ["tcl", "tcl8.6"] {
            let mut analysis = Analyser::new().analyse(source, dialect);
            assert!(SourceSyntaxCoverage::capture(source, &analysis).is_some());
            let lexical = analysis.allows_lexical_declaration_advice();
            analysis.dialect = "a reporting label".into();
            assert!(SourceSyntaxCoverage::capture(source, &analysis).is_some());
            assert_eq!(analysis.allows_lexical_declaration_advice(), lexical);
        }
    }

    #[test]
    fn current_source_currency_withdraws_changed_grammar_foreign_input_and_missing_owner() {
        crate::install_surfaces();
        // naming.core.original-dispatch-region-context
        // docs/design/analysis/name-resolution-proofs/core-original-dispatch-region-context.md
        let source = "proc p {} {}; p";
        let mut analysis = Analyser::new().analyse(source, "tcl");
        assert!(analysis.allows_lexical_declaration_advice());
        assert!(SourceSyntaxCoverage::capture(source, &analysis).is_some());
        assert!(SourceSyntaxCoverage::capture("proc q {} {}; q", &analysis).is_none());
        let config = analysis.body_lexer_config.unwrap();
        analysis.body_lexer_config.as_mut().unwrap().strict_quoting = !config.strict_quoting;
        assert!(SourceSyntaxCoverage::capture(source, &analysis).is_none());
        analysis.body_lexer_config = Some(config);
        let input = analysis.resolved_input.take().unwrap();
        analysis.resolved_input = Some(ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            tcl_registry::model::resolve_environment("tcl8.4").default_context_registry(),
            config,
        ));
        assert!(SourceSyntaxCoverage::capture(source, &analysis).is_none());
        analysis.resolved_input = None;
        assert!(SourceSyntaxCoverage::capture(source, &analysis).is_none());
    }
}

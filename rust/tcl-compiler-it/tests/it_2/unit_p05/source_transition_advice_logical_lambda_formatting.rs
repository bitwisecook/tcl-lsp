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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/logical_lambda_formatting.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;

use tcl_compiler::command_binding::*;
fn phase(
    source: &str,
) -> (
    tcl_compiler::analyser::ResolvedAnalysisInput,
    Option<Arc<OriginalConditionalLambdaFormattingBody>>,
) {
    let mut analyser = tcl_compiler::analyser::Analyser::new();
    let input = analyser.prepare_analysis_input("tcl").unwrap();
    let analysis = analyser
        .with_resolved_input(input.clone())
        .analyse(source, "tcl");
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(
        source,
        0,
        input.lexer_config(),
    );
    let command = commands.last().unwrap();
    let words = tcl_compiler::registry_invocation::source_structure::source_registry_words(
        source, &analysis, command,
    )
    .unwrap();
    let word = words.original_argument_word(0).unwrap();
    let result = OriginalConditionalLambdaFormattingBody::capture(
        analysis.retained_command_realm().unwrap(),
        &input,
        word,
    );
    (input, result)
}
#[test]
fn logical_field_phase_does_not_recover_a_shadowed_registry_command() {
    crate::install_surfaces();
    let (input, phase) = phase(r"proc if args {}; apply {{} if\ 1\ \{puts\ hi\}}");
    let phase = phase.expect("the lambda field remains authentic");
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        phase.image().try_text().unwrap(),
        0,
        input.lexer_config(),
    )
    .remove(0);
    assert!(phase.words(&command, &input).is_none());
    assert!(self::phase("apply {$body}").1.is_none());
}
#[test]
fn decoded_logical_unicode_and_nested_bom_keep_the_field_grammar() {
    crate::install_surfaces();
    let (input, unicode) = phase(r"apply {{} if\ 1\ \{puts\ \u00e9\}}");
    let unicode = unicode.unwrap();
    assert_eq!(unicode.image().try_text().unwrap(), "if 1 {puts é}");
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        unicode.image().try_text().unwrap(),
        0,
        input.lexer_config(),
    )
    .remove(0);
    assert!(unicode.words(&command, &input).is_some());
    let (input, bom) = phase("apply {{} \u{feff}if\\ 1\\ \\{puts\\ hi\\}}");
    let bom = bom.unwrap();
    assert!(bom.image().try_text().unwrap().starts_with('\u{feff}'));
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        bom.image().try_text().unwrap(),
        0,
        input.lexer_config().nested(),
    )
    .remove(0);
    assert_eq!(command.argv[0].span.start(), 0);
    assert_eq!(command.texts[0], "\u{feff}if");
    assert!(bom.words(&command, &input).is_none());
    assert!(phase("apply {{} body ::N extra}").1.is_none());
}
#[test]
fn logical_decoded_phase_keeps_original_parent_and_conditional_role_debt() {
    crate::install_surfaces();
    let source = r"apply {{} if\ 1\ \{puts\ hi\} ::}";
    let (input, phase) = phase(source);
    let phase = phase.expect("actual configured Logical lambda field");
    assert_eq!(phase.image().try_text().unwrap(), "if 1 {puts hi}");
    let command = tcl_source::segment::segment_commands_with_offset_and_config(
        phase.image().try_text().unwrap(),
        0,
        input.lexer_config(),
    )
    .remove(0);
    let words = phase
        .words(&command, &input)
        .expect("actual conditional child roles");
    assert!(
        words
            .roles()
            .unwrap()
            .iter()
            .any(|(_, role)| *role == tcl_registry::ArgRole::Body)
    );
    assert!(!words.operands_preserve_source_lookup());
    let tcl_compiler::registry_invocation::source_structure::OriginalRegistrySource::SourceTransitions(
        advice,
    ) = words.source()
    else {
        panic!("source phase only");
    };
    assert!(advice.original_head().native_input().is_none());
    assert!(
        advice
            .obligations()
            .contains(&SourceCommandTransitionObligation::DeferredLogicalBodyApplicability)
    );
    assert_eq!(
        advice.original_words().first().unwrap().image(),
        phase.image()
    );
    let foreign = tcl_source::segment::segment_commands_with_offset_and_config(
        "if 1 {puts no}",
        0,
        input.lexer_config(),
    )
    .remove(0);
    assert!(phase.words(&foreign, &input).is_none());
    let mut analyser = tcl_compiler::analyser::Analyser::new();
    let foreign_input = analyser.prepare_analysis_input("tcl8.4").unwrap();
    assert!(phase.words(&command, &foreign_input).is_none());
    let literal_config = tcl_lexer::LexerConfig {
        brace_backslash_newline: if input.lexer_config().brace_backslash_newline.folds() {
            tcl_dialect::BraceBackslashNewline::Literal
        } else {
            tcl_dialect::BraceBackslashNewline::Folds
        },
        ..input.lexer_config()
    };
    let configured = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        input.context_registry(),
        literal_config,
    );
    assert!(phase.words(&command, &configured).is_none());
}

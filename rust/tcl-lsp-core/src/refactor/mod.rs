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

//! Compatibility entry points for Tcl refactorings.

#[cfg(test)]
mod brace_expr;
pub use tcl_ide_edit::refactor::equality_source;
pub use tcl_ide_edit::refactor::source_subject::{
    OriginalExactCaseSource, OriginalExactSwitchSource, OriginalScalarVariableSubject,
    ScalarVariableSourceSyntax, original_exact_case_source_at_analysis,
    original_exact_switch_source_at_analysis, scalar_variable_source_syntax,
};
pub use tcl_ide_edit::refactor::{
    DataGroupDefinition, RefactorEdit, Refactoring, brace_expr, data_group_tcl, extract_proc,
    extract_to_datagroup, extract_to_datagroup_from_if, extract_to_datagroup_from_switch,
    extract_to_datagroup_with_analysis, extract_variable, if_to_switch, inline_proc,
    inline_proc_in_program, inline_variable, line_indent, parenthesise_expression, reindent_body,
    remove_redundant_parens, switch_to_dict,
};
pub use tcl_ide_model::source_command::{find_command_at, find_original_command_at, walk_commands};
#[cfg(test)]
use tcl_lexer::LexerConfig;

/// Source-bound rename continuation for a generated procedure.
#[must_use]
pub fn extract_proc_rename_command_for_analysis(
    refactoring: &Refactoring,
    source: &str,
    analysis: &tcl_compiler::analyser::AnalysisResult,
) -> Option<tcl_ide_edit::ActionCommand> {
    tcl_ide_edit::refactor::extract_proc_rename_command_for_analysis(
        refactoring,
        source,
        analysis,
        |after, input| {
            tcl_compiler::analyser::Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(after, "tcl")
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_uses_original_ranges_and_refuses_stale_geometry() {
        let mut r = Refactoring {
            title: "t".into(),
            edits: vec![
                RefactorEdit {
                    start: 6,
                    end: 8,
                    new_text: "99".into(),
                },
                RefactorEdit {
                    start: 0,
                    end: 3,
                    new_text: "let".into(),
                },
            ],
            kind: crate::code_actions::ActionKind::RefactorRewrite,
            data_group: None,
            disabled: None,
        };
        assert_eq!(r.try_apply("set x 42").unwrap(), "let x 99");
        assert!(r.try_apply("set x 4").is_err());
        r.edits[0].start = 2;
        assert!(r.try_apply("set x 42").is_err());
    }

    #[test]
    fn reindent_uses_original_braced_word_content_and_normalises() {
        let source = "{\n        puts hi\n    }";
        let config = LexerConfig::default();
        let words = tcl_lexer::native_script_words_in(
            tcl_lexer::SourceImage::document(source),
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            config,
        )
        .unwrap();
        let content = words.commands[0].words[0].content_span().unwrap();
        let out = reindent_body(&source[content.as_range()], "    ");
        assert_eq!(out, "    puts hi");
    }
}

#[cfg(test)]
mod standalone_original_command_extent_tests {
    use super::*;
    use tcl_ide_model::source_command::configured_command_span_offsets;
    use tcl_source::segment::segment_commands_with_offset_and_config;

    #[test]
    fn standalone_command_extents_keep_complete_original_words_and_selected_config() {
        for (source, expected) in [
            ("puts ${held}; puts later", "puts ${held}"),
            ("puts pre-${held}-post; puts later", "puts pre-${held}-post"),
            ("puts \"${held}\"; puts later", "puts \"${held}\""),
            ("puts {}; puts later", "puts {}"),
            ("puts ${held}; puts {", "puts ${held}"),
        ] {
            let config = LexerConfig::default();
            let command = segment_commands_with_offset_and_config(source, 0, config).remove(0);
            let (start, end) = configured_command_span_offsets(source, &command, config).unwrap();
            assert_eq!(&source[start as usize..end as usize], expected);
        }
        let source = "puts ${a{b}c}";
        for style in [
            tcl_dialect::BracedVarStyle::FirstClose,
            tcl_dialect::BracedVarStyle::Tcl9Nesting,
        ] {
            let config = LexerConfig {
                braced_var: style,
                ..LexerConfig::default()
            };
            let command = segment_commands_with_offset_and_config(source, 0, config).remove(0);
            assert_eq!(
                configured_command_span_offsets(source, &command, config),
                Some((0, u32::try_from(source.len()).unwrap()))
            );
            assert!(configured_command_span_offsets("puts ${changed}", &command, config).is_none());
        }
    }
}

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

//! Mechanical refactoring transforms.
//!
//! Each transform accepts source text plus a cursor (or selection)
//! and returns a [`Refactoring`] describing a titled set of text
//! edits, or `None` when the transform does not apply.  The
//! [`code_actions`](crate::code_actions) provider lifts each
//! [`Refactoring`] into a `CodeAction`.
//!
//! Transforms:
//!
//! * [`extract_proc`] — move a run of commands into a new proc and call
//!   it, carrying caller-frame writes through with `upvar`.
//! * [`extract_variable`] — replace a selected expression with a named
//!   `set` assignment.
//! * [`inline_variable`] — inline a single-use `set` variable.
//! * [`inline_proc`] — replace a call with the proc's body, with its
//!   parameters bound to the call's argument *values*.
//! * [`if_to_switch`] — convert an `if`/`elseif` equality chain to a
//!   `switch`.
//! * [`switch_to_dict`] — convert a constant-mapping `switch` to a
//!   `dict` lookup.
//! * [`extract_to_datagroup`] — convert inline if/switch membership /
//!   mapping patterns to iRules `class match` / `class lookup` against
//!   a generated data-group.
//!
//! ## Coordinate convention
//!
//! Cursors and edit ranges use LSP `(line, character)` coordinates with
//! UTF-16 character columns, matching the existing `extract_proc` /
//! `inline_proc` transforms in [`crate::code_actions`].  Internally a
//! transform works in **byte offsets** (so it can slice `&str` directly)
//! and converts to UTF-16 [`tcl_ide_model::positions::LspRange`] only when building the final
//! edits, via the document's [`LineIndex`](tcl_lexer::LineIndex).

#[cfg(test)]
mod brace_expr;
mod datagroup;
pub use tcl_ide_edit::refactor::equality_source;
mod extract_proc;
mod extract_variable;
mod if_to_switch;
mod inline_proc;
mod inline_variable;
mod switch_to_dict;

pub use datagroup::{
    DataGroupDefinition, OriginalExactCaseSource, OriginalExactSwitchSource,
    OriginalScalarVariableSubject, ScalarVariableSourceSyntax, data_group_tcl,
    extract_to_datagroup, extract_to_datagroup_from_if, extract_to_datagroup_from_switch,
    extract_to_datagroup_with_analysis, original_exact_case_source_at_analysis,
    original_exact_switch_source_at_analysis, scalar_variable_source_syntax,
};
pub use extract_proc::{extract_proc, extract_proc_rename_command_for_analysis};
pub use extract_variable::extract_variable;
pub use if_to_switch::if_to_switch;
pub use inline_proc::{inline_proc, inline_proc_in_program};
pub use inline_variable::inline_variable;
pub use switch_to_dict::switch_to_dict;
pub use tcl_ide_edit::refactor::brace_expr;
pub use tcl_ide_edit::refactor::{parenthesise_expression, remove_redundant_parens};

use crate::source_walk::{FrameWalk, VariableReference};
pub use tcl_ide_model::source_command::{find_command_at, find_original_command_at, walk_commands};
#[cfg(test)]
use tcl_lexer::LexerConfig;

pub use tcl_ide_names::refactor_edit::RefactorEdit;

pub use tcl_ide_edit::refactor::Refactoring;

/// Leading-whitespace indent of `line`.
#[must_use]
pub fn line_indent(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

pub use tcl_ide_edit::refactor::reindent_body;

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

#[cfg(test)]
fn syntax_variable_references(
    text: &str,
    config: LexerConfig,
) -> Option<Vec<(String, tcl_lexer::Span)>> {
    use tcl_lexer::{ExecutablePart, ExecutablePartArena, SourceImage, Span, SubstFlags};

    let arena = ExecutablePartArena::decompose(
        SourceImage::document(text),
        Span::new(0, u32::try_from(text.len()).ok()?),
        SubstFlags::default(),
        config,
    )
    .ok()?;
    let mut references = Vec::new();
    for part in arena.all_parts() {
        match part.part {
            ExecutablePart::Variable { .. } => {
                let bytes = arena.bytes(part.span)?;
                let root =
                    tcl_syntax::naming::variable_reference_root_bytes(bytes, config).ok()??;
                let name = std::str::from_utf8(root).ok()?;
                references.push((name.to_owned(), part.span));
            }
            ExecutablePart::ParseError(_) | ExecutablePart::Expression { .. } => return None,
            ExecutablePart::Command { .. } | ExecutablePart::Text(_) => {}
        }
    }
    references.sort_by_key(|(_, span)| (span.start(), span.end()));
    references.dedup();
    Some(references)
}

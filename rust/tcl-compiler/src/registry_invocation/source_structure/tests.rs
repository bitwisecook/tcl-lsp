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

#[test]
fn first_tail_command_matches_the_whole_tail_segmentation() {
    let long = "x".repeat(300);
    let sources = [
        format!("set a 1\nset b 2; set c 3\n# note\nputs $a\n{long}\n"),
        format!("proc p {{}} {{\n    set x 1\n    set y {{{long}}}\n}}\np\nset z 2\n"),
        format!("namespace eval :: {{source child.tcl}}; set q {{{long}\n}}\nset r 1\n"),
        format!("set s \"café {long}\"\nset t [list a \\\n b]\nset u 1\n"),
        format!("set v {{unclosed {long}\nset w 1\n"),
    ];
    let config = tcl_lexer::LexerConfig::for_dialect("tcl8.6").nested();
    for source in &sources {
        for (offset, _) in source.char_indices() {
            let tail = &source[offset..];
            let offset = u32::try_from(offset).unwrap();
            assert_eq!(
                super::first_tail_command(tail, offset, config),
                tcl_source::segment::segment_commands_with_offset_and_config(tail, offset, config)
                    .into_iter()
                    .next(),
                "{offset}"
            );
        }
    }
}

use super::*;

#[test]
fn original_single_source_child_keeps_whole_operand_and_refuses_literal_brackets() {
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    for (source, expected) in [
        ("set x [list cb]", true),
        ("set x {[list cb]}", false),
        ("set x \"[list cb]suffix\"", false),
        ("set x [list cb; list other]", false),
    ] {
        let image = tcl_lexer::SourceImage::document(source);
        let plan = tcl_lexer::native_script_words_in(
            image.clone(),
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            tcl_lexer::LexerConfig::default(),
        )
        .unwrap();
        assert!(plan.fatal_tail.is_none());
        let operand = &plan.commands[0].words[2];
        let child = original_single_source_command_substitution(operand);
        assert_eq!(child.is_some(), expected, "{source}");
        if let Some(child) = child {
            assert_eq!(child.original_operand(), operand);
            assert_eq!(child.command().words.len(), 2);
            assert!(
                child
                    .command()
                    .words
                    .iter()
                    .all(|word| word.image() == &image)
            );
            assert!(child.command().span.start() > operand.span().start());
            assert!(child.command().span.end() < operand.span().end());
        }
    }
}

#[test]
fn jim_source_trace_filter_selects_only_member_stages() {
    for stage in [
        "constructor.image",
        "jim.alias.receipt",
        "jim.own_member.recipe",
        "jim.own_member.debt.UnknownEarlierMutation",
        "jim.own_member.supported",
        "jim.own_members.recipe",
    ] {
        assert!(jim_source_trace_stage_selected(stage, None));
        assert_eq!(
            jim_source_trace_stage_selected(stage, Some(std::ffi::OsStr::new("member-only-v1"))),
            stage.starts_with("jim.own_member.")
        );
    }
}

#[test]
fn jim_source_trace_filter_preserves_unset_mode_and_selects_only_alias_stages() {
    for stage in [
        "constructor.image",
        "constructor.input",
        "jim.alias.receipt",
        "analyser.proc.shape",
        "jim.alias.publication",
    ] {
        assert!(jim_source_trace_stage_selected(stage, None));
        assert_eq!(
            jim_source_trace_stage_selected(stage, Some(std::ffi::OsStr::new("alias-only-v1"))),
            stage.starts_with("jim.alias.")
        );
        for unknown in ["", "all", "alias-only-v2", "ALIAS-ONLY-V1"] {
            assert!(!jim_source_trace_stage_selected(
                stage,
                Some(std::ffi::OsStr::new(unknown))
            ));
        }
    }
}

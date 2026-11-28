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

use super::*;

#[test]
fn context_action_deduplication_keeps_distinct_operations() {
    let edit = crate::rename::TextEdit {
        range: LspRange {
            start_line: 1,
            start_character: 0,
            end_line: 1,
            end_character: 5,
        },
        new_text: " -nocommands".to_owned(),
    };
    let first = context_action("Harden subst".to_owned(), vec![edit.clone()]);
    let mut second = first.clone();
    second.edits[0].range.start_line = 2;
    second.edits[0].range.end_line = 2;
    let mut actions = vec![first.clone(), second.clone()];
    deduplicate_context_actions(&mut actions);
    assert_eq!(actions, [first.clone(), second.clone()]);

    let mut relabelled = first.clone();
    relabelled.title = "Updated presentation".to_owned();
    let mut actions = vec![first.clone(), relabelled];
    deduplicate_context_actions(&mut actions);
    assert_eq!(actions, std::slice::from_ref(&first));

    let mut different_kind = first.clone();
    different_kind.kind = ActionKind::RefactorRewrite;
    let mut different_command = first.clone();
    different_command.command = Some(ActionCommand {
        command: "tclLsp.renameSymbolAtPosition".to_owned(),
        args: vec![1, 0, 5],
        string_args: Vec::new(),
    });
    let mut different_data = first.clone();
    different_data.data_group_definition = Some("definition".to_owned());
    let mut actions = vec![
        first.clone(),
        different_kind.clone(),
        different_command.clone(),
        different_data.clone(),
    ];
    deduplicate_context_actions(&mut actions);
    assert_eq!(
        actions,
        [first, different_kind, different_command, different_data]
    );

    let mut unavailable = context_action("Unavailable".to_owned(), Vec::new());
    unavailable.disabled = Some("source authority unavailable".to_owned());
    let mut actions = vec![unavailable.clone(), unavailable.clone()];
    deduplicate_context_actions(&mut actions);
    assert_eq!(actions, [unavailable.clone(), unavailable]);
}

#[test]
fn empty_actions_when_analysis_is_none() {
    assert_eq!(
        code_actions(
            "set x 1\n",
            LspRange {
                start_line: 0,
                start_character: 0,
                end_line: 0,
                end_character: 7
            },
            None,
            &Report::default()
        ),
        [] as [crate::code_actions::CodeAction; 0]
    );
}

#[test]
fn package_named_by_namespace_matches_exactly() {
    let catalogue = vec!["http".to_string(), "json".to_string()];
    assert_eq!(
        package_named_by_namespace("http::get", &catalogue),
        Some("http".to_string())
    );
    assert_eq!(
        package_named_by_namespace("::http::get", &catalogue),
        Some("http".to_string()),
        "a leading `::` must not swallow the namespace component"
    );
    // A near-miss is not evidence: `httpd::start` names the `httpd`
    // namespace, which is not the `http` package.
    assert_eq!(package_named_by_namespace("httpd::start", &catalogue), None);
    // Nor is a bare name, which has no namespace at all.
    assert_eq!(package_named_by_namespace("httpget", &catalogue), None);
}

#[test]
fn logical_package_hint_keeps_shared_written_colon_geometry() {
    // naming.core.original-package-source-action-context
    // docs/design/analysis/name-resolution-proofs/core-original-package-source-action-context.md
    // Authored catalogue hints only; no package loader or callable identity.
    let catalogue = vec!["http".to_owned(), ":http".to_owned()];
    for written in [
        "http::get",
        "http:::get",
        "::http::get",
        ":::http::get",
        ":::::http:::get",
        "http::",
    ] {
        assert_eq!(
            package_named_by_namespace(written, &catalogue),
            Some("http".to_owned()),
            "{written}"
        );
    }
    assert_eq!(
        package_named_by_namespace(":http::get", &catalogue),
        Some(":http".to_owned())
    );
    for written in ["http", "::http", ":::http", ":::", "http:get", "httpd::get"] {
        assert_eq!(
            package_named_by_namespace(written, &catalogue),
            None,
            "{written}"
        );
    }
}

#[test]
fn retarget_newlines_is_a_no_op_for_lf() {
    let mut actions = vec![CodeAction::new(
        "t".to_owned(),
        vec![crate::rename::TextEdit {
            range: LspRange {
                start_line: 0,
                start_character: 0,
                end_line: 0,
                end_character: 0,
            },
            new_text: "a\nb\n".to_owned(),
        }],
        ActionKind::QuickFix,
        None,
    )];
    retarget_newlines(&mut actions, "\n");
    assert_eq!(actions[0].edits[0].new_text, "a\nb\n");
    // …and folds a mixed insertion onto a single terminator.
    retarget_newlines(&mut actions, "\r");
    assert_eq!(actions[0].edits[0].new_text, "a\rb\r");
}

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
fn checked_proc_extraction_refuses_an_invocation_of_a_different_name() {
    let config = LexerConfig::default();
    let source = "puts 123";
    let mut proposal = Refactoring {
        title: String::new(),
        edits: vec![
            RefactorEdit {
                start: 0,
                end: 0,
                new_text: "proc extracted {} {puts 123}\n".to_owned(),
            },
            RefactorEdit {
                start: 0,
                end: 8,
                new_text: "extracted".to_owned(),
            },
        ],
        kind: ActionKind::RefactorExtract,
        data_group: None,
        disabled: None,
    };
    assert!(check_proc_extraction(source, &proposal, "extracted", config).is_some());
    proposal.edits[1].new_text = "unrelated".to_owned();
    assert!(check_proc_extraction(source, &proposal, "extracted", config).is_none());
}

#[test]
fn variable_references_read_braced_names_by_the_documents_release() {
    let text = "puts ${a{b}c}";
    // 9.x: brace depth, so the whole `a{b}c` is the name.
    let nine = variable_references(text, BracedVarStyle::Tcl9Nesting);
    assert_eq!(
        nine.iter().map(String::as_str).collect::<Vec<_>>(),
        vec!["a{b}c"]
    );
    // 8.x: the name ends at the first `}`.
    let eight = variable_references(text, BracedVarStyle::FirstClose);
    assert_eq!(
        eight.iter().map(String::as_str).collect::<Vec<_>>(),
        vec!["a{b"]
    );
}

/// An unterminated `${` names nothing — inventing a name for it would
/// put that name into the generated proc's parameter list.
#[test]
fn variable_references_reject_an_unterminated_braced_name() {
    assert!(variable_references("puts ${abc", BracedVarStyle::Tcl9Nesting).is_empty());
    assert!(variable_references("puts ${abc", BracedVarStyle::FirstClose).is_empty());
}

/// The **plumb**: the style must come from the document's own dialect,
/// not a constant. The reference sits inside a braced body so the whole
/// command's span is balanced and the segmenter hands over the complete
/// `${a{b}c}`.
///
/// Oracle: `puts ${a{b}c}` reads the variable `a{b}c` on tclsh 9.0.4 and
/// `a{b` on 8.6.16, so the two releases capture different names — and
/// the generated proc's parameter list differs accordingly.
#[test]
fn render_call_braces_a_non_bare_captured_name() {
    // A bare-writable name keeps the bare form…
    assert_eq!(
        render_call("p", &["plain".to_string()], &[]),
        "p $plain",
        "a bare name needs no braces"
    );
    // …and one that cannot be written bare gets the `${…}` spelling.
    // `$a{b}c` would parse as `$a` followed by the literal `{b}c` on both
    // 8.6.16 and 9.0.4, so passing it bare passes the wrong value.
    assert_eq!(
        render_call("p", &["a{b}c".to_string()], &[]),
        "p ${a{b}c}",
        "a brace-bearing name must be passed braced"
    );
    // A by-name argument is a word, not a reference, so it is list-quoted
    // rather than braced.
    assert_eq!(
        render_call("p", &[], &["a{b".to_string()]),
        r"p a\{b",
        "an unbalanced-brace name must reach the call as one word"
    );
    assert_eq!(
        render_call("p", &[], &["plain".to_string()]),
        "p plain",
        "a bare by-name argument stays raw"
    );
}

#[test]
fn variable_references_collects_bare_and_braced_names() {
    let found = variable_references("puts $a ${b} $c_1", BracedVarStyle::Tcl9Nesting);
    assert_eq!(
        found.into_iter().collect::<Vec<_>>(),
        vec!["a".to_string(), "b".to_string(), "c_1".to_string()]
    );
}

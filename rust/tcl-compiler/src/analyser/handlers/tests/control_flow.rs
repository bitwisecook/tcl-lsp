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

//! `foreach`, `for`, `switch`, `catch`, `try` and `uplevel`.

use super::*;

#[test]
fn literal_foreach_binding_parses_single_variable_as_tcl_list() {
    assert_eq!(
        Analyser::literal_foreach_binding(
            r"{one name}",
            "alpha beta",
            true,
            tcl_syntax::word_rules::WordValueRules::TCL
        ),
        Some((
            "one name".to_string(),
            vec!["alpha".to_string(), "beta".to_string()]
        ))
    );
    assert!(
        Analyser::literal_foreach_binding(
            "{unterminated",
            "alpha",
            true,
            tcl_syntax::word_rules::WordValueRules::TCL
        )
        .is_none()
    );
    assert!(
        Analyser::literal_foreach_binding(
            "one two",
            "alpha",
            true,
            tcl_syntax::word_rules::WordValueRules::TCL
        )
        .is_none()
    );
}

#[test]
fn handle_foreach_too_few_args_returns_false() {
    let mut a = Analyser::new();
    let handled = a.handle_foreach_command(
        "foreach",
        &["i".to_string(), "{1 2}".to_string()],
        &[esc_tok(span(0, 1)), str_tok(span(2, 7))],
        &[],
    );
    assert!(!handled);
}

// handle_catch_command

#[test]
fn handle_catch_canonical_returns_true() {
    let mut a = Analyser::new();
    let handled = a.handle_catch_command(&["body".to_string()], &[esc_tok(span(0, 4))], &[]);
    assert!(handled);
}

#[test]
fn handle_catch_no_args_returns_false() {
    let mut a = Analyser::new();
    let handled = a.handle_catch_command(&[], &[], &[]);
    assert!(!handled);
}

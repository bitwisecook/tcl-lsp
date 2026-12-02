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
use tcl_compiler::tcl_expr_eval::*;

#[test]
fn string_ordering_uses_selected_native_units_and_jim_equality_uses_bytes() {
    crate::install_surfaces();
    for (profile, ordered) in [
        ("tcl8.4", Some(0)),
        ("tcl8.5", Some(0)),
        ("tcl8.6", Some(0)),
        ("tcl9.0", Some(1)),
        ("tcl9.1", Some(1)),
        ("jim", None),
    ] {
        let supplied = tcl_registry::model::ingress::static_context_for(profile);
        let registry = supplied.commands();
        let selected = registry.profile().unwrap();
        let policy = FoldPolicy::for_retained_entry(
            registry.facts(),
            Some(tcl_native_model::InvocationDialect::of_profile(selected)),
            &tcl_lexer::LexerConfig::from_grammar(selected.grammar),
        );
        for (expression, expected) in [
            ("\"\u{10000}\" > \"\u{e000}\"", ordered),
            ("\"\u{10000}\" eq \"\u{10000}\"", Some(1)),
            ("\"\u{10000}\" eq \"\u{e000}\"", Some(0)),
        ] {
            let tree = tcl_syntax::expr::parser::parse_expr_with_syntax_context(
                expression,
                &policy.preparation_context().unwrap(),
            );
            assert_eq!(
                eval_tcl_expr_with_policy(&tree, &Env::new(), policy),
                expected.map(TclValue::Int),
                "{profile}: {expression}"
            );
        }
    }
}

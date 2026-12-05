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
fn expression_atoms_use_the_original_complete_reference_grammar() {
    for (dialect, unicode, nested) in [
        ("tcl8.6", false, false),
        ("tcl9.1", false, true),
        ("jim", true, false),
    ] {
        let config = tcl_lexer::LexerConfig::for_profile(Some(
            tcl_registry::model::ingress::resolve_known_environment(dialect)
                .expect("selected original reference grammar environment")
                .unit_profile(),
        ));
        for reference in [
            "${ with space }",
            "${$literal}",
            "${[literal]}",
            "${}",
            "$::N::value",
        ] {
            assert!(is_expr_atom(reference, config), "{dialect} {reference}");
        }
        assert_eq!(is_expr_atom("$café", config), unicode, "{dialect}");
        assert_eq!(is_expr_atom("${a{b}c}", config), nested, "{dialect}");
        for reference in [
            "$array(key)",
            "${array(key)}",
            "${value}tail",
            "$value+1",
            "$",
            "${missing",
            "${value}}",
        ] {
            assert!(!is_expr_atom(reference, config), "{dialect} {reference}");
        }
        for literal in ["42", "3.14", "0x1f", "true"] {
            assert!(is_expr_atom(literal, config));
        }
    }
}

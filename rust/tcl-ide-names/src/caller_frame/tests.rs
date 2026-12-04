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

use tcl_lexer::{Lexer, SourceMap, TokenType};

#[test]
fn dollar_escape_parity_matches_c_tcl() {
    // tclsh 9.0.4 and 8.6.14 both substitute after an even backslash run.
    for (source, substitutes) in [
        (r#""$n""#, true),
        (r#""\$n""#, false),
        (r#""\\$n""#, true),
        (r#""\\\$n""#, false),
        (r#""\\\\$n""#, true),
        (r#""\${n}""#, false),
        (r#""\\${n}""#, true),
    ] {
        let tokens = Lexer::new(source)
            .tokenise_all()
            .expect("valid quoted word");
        let map = SourceMap::new(source);
        let variables: Vec<_> = tokens
            .iter()
            .filter(|token| token.kind == TokenType::Var)
            .map(|&token| map.token_text(token))
            .collect();
        let expected: &[_] = if substitutes { &["n"] } else { &[] };
        assert_eq!(variables.as_slice(), expected, "{source:?}");
    }
}

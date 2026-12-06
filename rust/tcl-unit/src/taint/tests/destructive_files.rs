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

//! W313: destructive `file` subcommands on variable paths, normalisation and guards.

use super::*;

#[test]
fn w313_helpers_parse_vars_and_guards() {
    assert!(arg_var_names("$p", tcl_dialect::BracedVarStyle::default()).contains("p"));
    assert!(arg_var_names("${dir}/$file", tcl_dialect::BracedVarStyle::default()).contains("dir"));
    assert!(arg_var_names("${dir}/$file", tcl_dialect::BracedVarStyle::default()).contains("file"));
    assert_eq!(
        extract_var_name("$p", tcl_lexer::LexerConfig::default()).as_deref(),
        Some("p")
    );
    assert_eq!(
        extract_var_name("${p}", tcl_lexer::LexerConfig::default()).as_deref(),
        Some("p")
    );
    assert_eq!(
        guard_var_from_string_command(
            "[string match \"$base/*\" $p]",
            tcl_lexer::LexerConfig::default()
        )
        .as_deref(),
        Some("p")
    );
    assert_eq!(
        guard_var_from_string_command(
            "[string equal -length 4 $a $p]",
            tcl_lexer::LexerConfig::default()
        )
        .as_deref(),
        Some("a")
    );
}

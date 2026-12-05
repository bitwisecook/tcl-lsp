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

//! Callers inside nested scripts: `namespace eval`, `catch` and `uplevel` bodies, command substitutions and script values.

use super::*;

#[test]
fn whole_substitution_recognises_only_a_single_reference() {
    assert!(word_is_whole_substitution(
        "$script",
        tcl_lexer::LexerConfig::default()
    ));
    assert!(word_is_whole_substitution(
        "${script}",
        tcl_lexer::LexerConfig::default()
    ));
    assert!(word_is_whole_substitution(
        "[build]",
        tcl_lexer::LexerConfig::default()
    ));
    assert!(
        !word_is_whole_substitution("puts $v", tcl_lexer::LexerConfig::default()),
        "a braced body that merely mentions a variable is literal script text",
    );
    assert!(!word_is_whole_substitution(
        "helper dev",
        tcl_lexer::LexerConfig::default()
    ));
}

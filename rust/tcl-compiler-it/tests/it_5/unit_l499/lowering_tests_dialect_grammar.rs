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

//! Moved from `tcl-compiler/src/lowering/tests/dialect_grammar.rs` (item 499): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_syntax::word_rules::WordValueRules;

const FOLD_RULES: WordValueRules = WordValueRules::TCL;
const LITERAL_RULES: WordValueRules = WordValueRules::JIM;

/// Both axes reach the helpers from the dialect, so `list_parse` is not
/// silently left at its `Strict` default for a Jim document.
#[test]
fn list_word_rules_come_from_the_dialect() {
    use tcl_dialect::model::{Family, grammar};
    crate::install_surfaces();
    for &release in Family::Jim.releases() {
        let config = tcl_lexer::LexerConfig::from_grammar(grammar(Family::Jim, release));
        assert_eq!(
            WordValueRules::from_config(&config),
            LITERAL_RULES,
            "{release}"
        );
    }
    for &release in Family::Tcl.releases() {
        let config = tcl_lexer::LexerConfig::from_grammar(grammar(Family::Tcl, release));
        assert_eq!(
            WordValueRules::from_config(&config),
            FOLD_RULES,
            "{release}"
        );
    }
}

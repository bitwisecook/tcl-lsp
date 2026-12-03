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

//! Source-word validation cases for expression bracing.

#[cfg(test)]
mod tests {
    use tcl_syntax::word_rules::lexical_unicode_source_word_matches;

    #[test]
    fn bracing_recheck_refuses_a_different_value_or_interpolation() {
        let config = tcl_lexer::LexerConfig::default();
        assert!(lexical_unicode_source_word_matches(
            "{1 + 2}", "1 + 2", config
        ));
        assert!(!lexical_unicode_source_word_matches(
            "{1 + 3}", "1 + 2", config
        ));
        assert!(!lexical_unicode_source_word_matches("\"$x\"", "$x", config));
    }
}

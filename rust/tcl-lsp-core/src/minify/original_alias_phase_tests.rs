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
fn alias_source_constructor_preserves_literal_data_and_scalar_read() {
    let config = LexerConfig::for_profile(Some(tcl_dialect::DialectProfile::plain_tcl()));
    let value = "literal;set victim [danger] $read\\tail";
    let spelling = authored_alias_spelling("a", value, config).unwrap();
    let image = tcl_lexer::SourceImage::document(&spelling.assignment);
    let plan = tcl_lexer::native_script_words_in(
        image,
        Span::new(0, u32::try_from(spelling.assignment.len()).unwrap()),
        config,
    )
    .unwrap();
    assert!(plan.fatal_tail.is_none());
    assert_eq!(plan.commands.len(), 1);
    assert_eq!(plan.commands[0].words.len(), 3);
    assert_eq!(
        tcl_syntax::word_rules::original_static_word_unicode_value(&plan.commands[0].words[2])
            .as_deref(),
        Some(value.as_bytes())
    );
    let reference = tcl_lexer::scan_var_ref(spelling.reference.as_bytes(), 0, config)
        .unwrap()
        .unwrap();
    assert_eq!(reference.next, spelling.reference.len());
    assert_eq!(reference.name, b"a");
    assert!(reference.index.is_none());
    assert!(authored_alias_spelling("bad(name)", value, config).is_none());
}

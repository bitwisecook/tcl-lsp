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
fn upvar_hash_level_recognised() {
    assert!(is_upvar_level("#0"));
    assert!(is_upvar_level("1"));
    assert!(is_upvar_level("12"));
    assert!(!is_upvar_level("foo"));
    assert!(!is_upvar_level("#"));
    assert!(!is_upvar_level("$n"));
}

#[test]
fn link_local_operand_uses_typed_literal_data_without_reference_prefixes() {
    use tcl_syntax::native_variable_words::NativeVariableWordOperand;
    for name in ["$literal", "${literal}", "[literal]", ""] {
        let operand = NativeVariableWordOperand::Literal {
            name: name.as_bytes().to_vec(),
            name_span: tcl_lexer::Span::new(0, 0),
            index: None,
        };
        assert_eq!(
            literal_link_local_name(operand).as_deref(),
            Some(name.as_bytes())
        );
    }
    assert!(
        literal_link_local_name(NativeVariableWordOperand::Literal {
            name: b"array".to_vec(),
            name_span: tcl_lexer::Span::new(0, 0),
            index: Some(b"key".to_vec()),
        })
        .is_none()
    );
    assert!(
        literal_link_local_name(NativeVariableWordOperand::Literal {
            name: b"::qualified".to_vec(),
            name_span: tcl_lexer::Span::new(0, 0),
            index: None,
        })
        .is_none()
    );
    assert!(literal_link_local_name(NativeVariableWordOperand::DynamicWord).is_none());
}

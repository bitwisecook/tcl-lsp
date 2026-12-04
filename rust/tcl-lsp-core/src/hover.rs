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

//! Compatibility paths for hover consumers during the IDE crate migration.

pub use tcl_ide_assist::hover::{
    Hover, HoverKind, conditional_foreign_factory_hover, cross_document_method_hover,
    declared_member_hover, find_var_at_position, find_var_at_position_with_config,
    find_word_span_at_position, hover, hover_in_program, hover_with_profile,
    may_have_foreign_factory_hover, namespace_hover, qualified_symbol_hover,
    qualified_variable_hover, registry_pattern_format_hover,
    registry_pattern_format_hover_in_workspace, source_documentation_hover,
};
pub(crate) use tcl_ide_assist::hover::{
    original_source_procedure_hover, source_documentation_region_owns_cursor,
};

#[cfg(test)]
pub(crate) fn word_char_bounds(chars: &[char], col: usize) -> Option<(usize, usize)> {
    use tcl_ide_model::positions::{utf16_col_to_char_col, utf16_len};

    let prefix: String = chars[..col.min(chars.len())].iter().collect();
    let mut line: String = chars.iter().collect();
    // The standalone method test accepts a caret at the end of the word.
    line.push(' ');
    let (_, start, end) = find_word_span_at_position(&line, 0, utf16_len(&prefix))?;
    let mut start = utf16_col_to_char_col(&line, start);
    // Recover the raw word when the rename-oriented query trims a computed tail.
    if start >= 3 && matches!(chars[start - 3], '}' | ']') && chars[start - 2..start] == [':', ':']
    {
        start -= 2;
    }
    Some((start, utf16_col_to_char_col(&line, end)))
}

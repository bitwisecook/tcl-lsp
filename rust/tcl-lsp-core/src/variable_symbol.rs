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

//! Legacy variable navigation and rename entry points.

mod rename;

pub use rename::{
    ConditionalVariableRenameEdits, conditional_variable_rename_edits,
    original_variable_rename_edits,
};
pub(crate) use tcl_ide_names::variable_symbol::{
    NavigationVariable, alias_declaration_at_position, select_navigation,
};
pub use tcl_ide_names::variable_symbol::{
    declaration_spans, hover_text, navigation_reference_spans, occurrences, reference_spans, select,
};
pub(crate) use tcl_ide_names::variable_symbols::VariableSymbolMap;

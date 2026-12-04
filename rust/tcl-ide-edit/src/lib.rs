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

//! Tcl source edit contracts and current-source actions.

mod action;
mod spec_pack_fixes;

pub use action::{ActionCommand, ActionKind, CodeAction, retarget_newlines};
pub use spec_pack_fixes::spec_pack_quick_fixes;
pub mod code_actions;
pub mod file_ops;
pub mod refactor;
pub mod variable_rename;

/// Reason a proposed rename was refused, with an optional editor range.
pub type RenameRefusal = tcl_core_types::Refusal<tcl_ide_model::positions::LspRange>;

/// `true` when `name` matches the safe-symbol shape
/// `^[A-Za-z_][A-Za-z0-9_]*$`.
///
/// Rename and extract-variable proposals use this shape for newly
/// authored simple identifiers.
#[must_use]
pub fn is_safe_symbol_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

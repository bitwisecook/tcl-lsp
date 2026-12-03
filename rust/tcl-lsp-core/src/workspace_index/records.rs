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

//! Command lifecycle facts used by the workspace index.

/// One straight-line command-name retirement recorded in the index.
///
/// `rename OLD NEW` preserves the command object (and therefore any import
/// aliases which hold it), but it stops `OLD` being a callable name.  A
/// destruction has the same consequence for the name as well as ending the
/// command object.  Keeping that narrower name-liveness fact apart from
/// [`tcl_ide_names::workspace_records::WorkspaceCommandDeletion`] lets the import lifecycle retain Tcl's
/// object-identity rule while all direct command lookups consistently hide a
/// definition after its name has been moved or destroyed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct WorkspaceCommandRetirement {
    /// Document containing the lifecycle event.
    pub uri: String,
    /// The `::`-normalised qualified name which stopped being callable.
    pub qualified_name: String,
    /// Byte offset of the lifecycle statement within [`Self::uri`].
    pub at: u32,
}

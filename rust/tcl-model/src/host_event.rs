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

//! The host event whose handler encloses a command.

/// The enclosing host event of a command site: the event a `when` handler
/// (or a dialect's equivalent) registers its body for, as the registry's
/// event descriptors name it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HostEventContext {
    event: String,
}

impl HostEventContext {
    /// The context of a handler for `event`.
    #[must_use]
    pub fn new(event: impl Into<String>) -> Self {
        Self {
            event: event.into(),
        }
    }

    /// The event name.
    #[must_use]
    pub fn event(&self) -> &str {
        &self.event
    }
}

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

//! Capability negotiation and protocol requests.

mod capabilities;
mod requests;

#[cfg(test)]
pub(super) use capabilities::rename_file_operation_options;
#[cfg(test)]
pub(super) use capabilities::semantic_tokens_capability;
pub(super) use capabilities::{
    build_server_capabilities, client_lacks_utf16_support, client_supports_message_action_items,
    client_supports_pull_diagnostics, client_supports_relative_watch_patterns,
    client_supports_show_document, negotiate_position_encoding,
};

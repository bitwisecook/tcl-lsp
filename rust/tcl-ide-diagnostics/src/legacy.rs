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

//! Mechanical modernisation hints for legacy diagnostics.

/// The mechanical modernisation available for a diagnostic code.
#[must_use]
pub fn conversion_for(code: &str) -> Option<&'static str> {
    match code {
        "W100" => Some("Unbraced expr -> braced expr"),
        "W104" => Some("String concat for lists -> lappend"),
        "W110" => Some("== / != for strings -> eq / ne"),
        "W304" => Some("Missing -- option terminator -> add --"),
        "IRULE2001" => Some("Deprecated matchclass -> class match"),
        "IRULE5001" => Some("Ungated log in hot event -> add debug gating"),
        _ => None,
    }
}

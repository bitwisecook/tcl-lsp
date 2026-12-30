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

//! The commands of the namespaces that a `TclOO` definition runs in.

use tcl_dialect::TclVersion;

/// Whether `release` has the command `name` of the namespaces that `TclOO`
/// makes for definitions.
#[must_use]
pub fn command_exists(name: &str, release: TclVersion) -> bool {
    let name = name.strip_prefix("::").unwrap_or(name);
    let Some(member) = name.strip_prefix("oo::") else {
        return true;
    };
    let since_9 = match member {
        "Slot" | "UnknownDefinition" => false,
        "DelegateName" => true,
        _ if member.starts_with("configuresupport::") => true,
        _ => match member.split_once("::") {
            Some(("define", word)) => matches!(
                word,
                "classmethod" | "definitionnamespace" | "initialise" | "initialize" | "private"
            ),
            Some(("objdefine", word)) => matches!(word, "private" | "self"),
            _ => return true,
        },
    };
    release >= TclVersion::V9_0 || (!since_9 && release >= TclVersion::V8_6)
}

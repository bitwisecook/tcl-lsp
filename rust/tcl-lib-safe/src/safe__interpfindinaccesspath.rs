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

//! `safe::interpFindInAccessPath` command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "safe::interpFindInAccessPath",
        surface: Some(SpecSurface::ALL_TCL),
        arity: Arity::exact(2),
        hover: Some(HoverSnippet {
            summary: "Return the token for a directory in a safe interpreter's access path.",
            synopsis: &["safe::interpFindInAccessPath child directory"],
            snippet: "",
            source: "Tcl stdlib Safe Base",
            examples: "",
            return_value: "",
        }),
        // Autoloaded from `tclIndex` like `parray`: tclsh 8.4.20-9.1.0 run
        // `safe::interpCreate` with no `package require` (`interps/i09`).
        ..CommandSpec::DEFAULT
    }
}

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

//! `msgcat::mcexists` command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "msgcat::mcexists",
        surface: Some(SpecSurface::ALL_TCL),
        lifecycle: Lifecycle::introduced_in("1.6"),
        arity: Arity::at_least(1),
        hover: Some(HoverSnippet {
            summary: "Check whether a translation exists for the given source string.",
            synopsis: &["msgcat::mcexists ?-exactnamespace? ?-exactlocale? src-string"],
            snippet: "",
            source: "Tcl stdlib msgcat package",
            examples: "",
            return_value: "",
        }),
        required_package: Some("msgcat"),
        is_namespace_exported: true,
        ..CommandSpec::DEFAULT
    }
}

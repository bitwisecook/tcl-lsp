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

//! `testcmdobj2` command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "testcmdobj2",
        surface: Some(
            const {
                &[SpecSurface::package_in(
                    "tcltest-executable",
                    &[("9.0", None)],
                )]
            },
        ),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Test the Tcl_CreateObjCommand2 dispatch path (Tcl 9.0+).",
            synopsis: &["testcmdobj2 ?arg ...?"],
            snippet: "Registered via ``Tcl_CreateObjCommand2``; returns the argument count and the final argument.  Present only in a test build of Tcl 9.0 and later.",
            source: "Tcl test binary (tclTest.c)",
            examples: "",
            return_value: "",
        }),
        ..CommandSpec::DEFAULT
    }
}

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

//! `testgetopenfile` command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "testgetopenfile",
        surface: Some(
            const {
                &[SpecSurface::package_in(
                    "tcltest-executable",
                    &[("8.4", Some("8.7"))],
                )]
            },
        ),
        arity: Arity::any(),
        hover: Some(HoverSnippet {
            summary: "Retrieve the FILE* behind a channel (Tcl 8.4-8.6).",
            synopsis: &["testgetopenfile channelId forWriting"],
            snippet: "Fetches the ``FILE *`` for ``channelId`` via ``Tcl_GetOpenFile`` (``forWriting`` selects the write side).  Removed in Tcl 9.0.",
            source: "Tcl test binary (tclUnixTest.c)",
            examples: "",
            return_value: "",
        }),
        ..CommandSpec::DEFAULT
    }
}

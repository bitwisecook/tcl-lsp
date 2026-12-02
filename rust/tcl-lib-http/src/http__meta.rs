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

//! `http::meta` command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "http::meta",
        surface: Some(SpecSurface::ALL_TCL),
        arity: Arity::exact(1),
        arity_windows: const {
            &[tcl_registry::arity::ArityWindow {
                lifecycle: tcl_registry::lifecycle::Lifecycle::introduced_in("2.10"),
                arity: Arity::new(1, 2),
            }]
        },
        hover: Some(HoverSnippet {
            summary: "Return the HTTP response headers as a dict-like list.",
            synopsis: &["http::meta token"],
            snippet: "",
            source: "Tcl stdlib http package",
            examples: "",
            return_value: "",
        }),
        forms: const {
            &[FormSpec {
                synopsis: "http::meta token ?headerName?",
                lifecycle: tcl_registry::lifecycle::Lifecycle::introduced_in("2.10"),
                ..FormSpec::DEFAULT
            }]
        },
        required_package: Some("http"),
        deprecated_replacement: Some("http::responseHeaders"),
        ..CommandSpec::DEFAULT
    }
}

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

//! `http::register` command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "http::register",
        surface: Some(SpecSurface::ALL_TCL),
        arity: Arity::new(3, 6),
        arity_windows: const {
            &[tcl_registry::arity::ArityWindow {
                lifecycle: tcl_registry::lifecycle::Lifecycle::UNSPECIFIED.retired_from("2.10"),
                arity: Arity::exact(3),
            }]
        },
        hover: Some(HoverSnippet {
            summary: "Register a protocol handler (e.g. https) with the http package.",
            synopsis: &["http::register proto defaultport command"],
            snippet: "Registers a handler for *proto* (e.g. ``https``).  When ``http::geturl`` encounters this protocol, it opens a socket via *command* on *defaultport*.",
            source: "Tcl stdlib http package",
            examples: "",
            return_value: "",
        }),
        required_package: Some("http"),
        ..CommandSpec::DEFAULT
    }
}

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

use tcl_registry::prelude::*;

/// A `struct::*` container creator command.  The package name is the command

/// name (matching the `struct::list` / `struct::queue` convention).

fn creator(
    name: &'static str,
    synopsis: &'static [&'static str],
    summary: &'static str,
) -> CommandSpec {
    CommandSpec {
        name,
        arity: Arity::any(),
        // Successful creation returns the object's command handle.
        return_type: Some(TclType::Object),
        hover: Some(HoverSnippet::brief(
            summary,
            synopsis,
            "tcllib struct package",
        )),
        tcllib_package: Some(name),
        required_package: Some(name),
        ..CommandSpec::DEFAULT
    }
}

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(vec![creator(
        "struct::matrix",
        &["struct::matrix ?name? ?=|:=|as|deserialize source?"],
        "Create a two-dimensional matrix object command.",
    )]);
    specs
}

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

/// The `soundex` package — a single `soundex::knuth` command.

fn soundex_cmd() -> CommandSpec {
    CommandSpec {
        name: "soundex::knuth",
        arity: Arity::exact(1),
        hover: Some(HoverSnippet {
            summary: "Compute the Knuth-variant Soundex code of a string.",
            synopsis: &["soundex::knuth string"],
            snippet: "",
            source: "tcllib soundex package",
            examples: "",
            return_value: "The four-character Soundex code.",
        }),
        tcllib_package: Some("soundex"),
        required_package: Some("soundex"),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::ROUTE_UNAUTHORED,
        ),
        ..CommandSpec::DEFAULT
    }
}

pub fn specs() -> Vec<CommandSpec> {
    let specs = vec![soundex_cmd()];
    specs
}

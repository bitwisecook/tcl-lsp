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

//! `getfield` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "getfield",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Splits a string on a character or string.",
            synopsis: &["getfield STRING SEPARATOR FIELD_NUMBER"],
            snippet: "A custom iRule function which splits a string on a character or\nstring, and returns the string corresponding to the specific field.",
            source: "https://clouddocs.f5.com/api/irules/getfield.html",
            examples: "when HTTP_REQUEST {\n  set hostname [getfield [HTTP::host] \":\" 1]\n}",
            return_value: "",
        }),
        forms: &[FormSpec {
            synopsis: "getfield STRING SEPARATOR FIELD_NUMBER",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            reads: true,
            connection_side: ConnectionSide::Global,
            ..SideEffect::DEFAULT
        }]),
        semantics: SemanticsDeclaration::Declared(&crate::value_transfer::GETFIELD),
        ..CommandSpec::DEFAULT
    }
}

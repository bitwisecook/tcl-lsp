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

//! `b64encode` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "b64encode",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Returns a string that is base-64 encoded, or if an error occurs, an empty string.",
            synopsis: &["b64encode ANY_CHARS"],
            snippet: "Returns a string that is base-64 encoded, or if an error occurs, an empty string.",
            source: "https://clouddocs.f5.com/api/irules/b64encode.html",
            examples: "when RULE_INIT {\n    set ::key [AES::key]\n}",
            return_value: "b64encode <string> Returns a string that is base-64 encoded, or if an error occurs, an empty string.",
        }),
        forms: &[FormSpec {
            synopsis: "b64encode ANY_CHARS",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            reads: true,
            connection_side: ConnectionSide::Global,
            ..SideEffect::DEFAULT
        }]),
        semantics: SemanticsDeclaration::Declared(&crate::value_transfer::B64ENCODE),
        ..CommandSpec::DEFAULT
    }
}

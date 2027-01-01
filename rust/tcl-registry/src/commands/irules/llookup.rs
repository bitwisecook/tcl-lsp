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

//! `llookup` iRules command.
use crate::prelude::*;
use tcl_dialect::model::SpecSurface;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "llookup",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::exact(2),
        hover: Some(HoverSnippet {
            summary: "Looks up a key in a multimap.",
            synopsis: &["llookup MMAP KEY"],
            snippet: "A multimap is a Tcl list of two-element lists, each holding a key and a value. Keys match byte for byte. The command requires an existing list representation for the multimap and each pair. An invalid pair anywhere in the multimap makes the result empty.",
            source: "https://clouddocs.f5.com/api/irules/llookup.html",
            examples: "set mmap [list [list key {two words}]]\nset value [llookup $mmap key]\n# The single match has the string form \"two words\".",
            return_value: "An empty string for no matches or malformed input, the original value for one match, or a Tcl list of values in input order for multiple matches.",
        }),
        forms: &[FormSpec {
            synopsis: "llookup MMAP KEY",
            ..FormSpec::DEFAULT
        }],
        side_effects: &[SideEffect {
            reads: true,
            connection_side: ConnectionSide::Global,
            ..SideEffect::DEFAULT
        }],
        ..CommandSpec::DEFAULT
    }
}

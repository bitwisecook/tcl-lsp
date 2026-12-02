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

//! `CACHE::age` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "CACHE::age",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Returns the age of the document in the cache.",
            synopsis: &["CACHE::age"],
            snippet: "Returns the age of the document in the cache, in seconds.\n\nCACHE::age\n\n     * Returns the age of the document in the cache, in seconds.",
            source: "https://clouddocs.f5.com/api/irules/CACHE__age.html",
            examples: "when CACHE_REQUEST {\n  if { [CACHE::age] > 60 } {\n    CACHE::expire\n    log local0. \"Expiring content: Age > 60 seconds\"\n   }\n}",
            return_value: "Returns the age of the document in the cache, in seconds.",
        }),
        forms: &[FormSpec {
            synopsis: "CACHE::age",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::StreamProfile,
            reads: true,
            connection_side: ConnectionSide::Both,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}

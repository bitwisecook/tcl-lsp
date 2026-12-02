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

//! `COMPRESS::method` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "COMPRESS::method",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Specifies the preferred compression algorithm.",
            synopsis: &["COMPRESS::method (request | response)? prefer ('gzip' | 'deflate')"],
            snippet: "Specifies the preferred compression algorithm.\n\nCOMPRESS::method prefer [ ’gzip’ | ’deflate’ ]\n    Specifies the preferred compression algorithm, either gzip or deflate.",
            source: "https://clouddocs.f5.com/api/irules/COMPRESS__method.html",
            examples: "when HTTP_REQUEST_SEND {\n COMPRESS::method prefer gzip\n}",
            return_value: "",
        }),
        event_requires: Some(EventRequires {
            client_side: false,
            server_side: false,
            transport: None,
            profiles: &["HTTP"],
            also_in: &[],
            flow: false,
        }),
        forms: &[FormSpec {
            synopsis: "COMPRESS::method (request | response)? prefer ('gzip' | 'deflate')",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::StreamProfile,
            writes: true,
            connection_side: ConnectionSide::Both,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}

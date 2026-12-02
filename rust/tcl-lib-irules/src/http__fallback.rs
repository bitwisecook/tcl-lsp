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

//! `HTTP::fallback` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "HTTP::fallback",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::exact(1),
        hover: Some(HoverSnippet {
            summary: "Specifies or overrides a fallback host specified in the HTTP profile.",
            synopsis: &["HTTP::fallback <host>"],
            snippet: "Specifies or overrides the fallback host specified in the HTTP profile.",
            source: "https://clouddocs.f5.com/api/irules/HTTP__fallback.html",
            examples: "when LB_FAILED {\n  HTTP::fallback \"http://siteunavailable.mysite.com/\"\n}",
            return_value: "",
        }),
        event_requires: Some(EventRequires {
            client_side: false,
            server_side: false,
            transport: Some("tcp"),
            profiles: &["FASTHTTP", "HTTP"],
            also_in: &["LB_FAILED", "MR_FAILED"],
            flow: false,
        }),
        forms: &[FormSpec {
            kind: FormKind::Setter,
            synopsis: "HTTP::fallback <host>",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::HttpHeader,
            reads: true,
            writes: true,
            connection_side: ConnectionSide::Both,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}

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

//! `TCP::proxybufferlow` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "TCP::proxybufferlow",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Gets proxy buffer low threshold.",
            synopsis: &["TCP::proxybufferlow"],
            snippet: "Gets the threshold at which the proxy buffer starts sending new data, in bytes.",
            source: "https://clouddocs.f5.com/api/irules/TCP__proxybufferlow.html",
            examples: "when SERVER_CONNECTED {\n    log local0.debug \"[TCP::proxybufferlow]\"\n}",
            return_value: "The proxy buffer low threshold.",
        }),
        event_requires: Some(EventRequires {
            client_side: false,
            server_side: true,
            transport: Some("tcp"),
            profiles: &[],
            also_in: &[],
            flow: false,
        }),
        forms: &[FormSpec {
            synopsis: "TCP::proxybufferlow",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::TcpState,
            reads: true,
            writes: true,
            connection_side: ConnectionSide::Both,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}

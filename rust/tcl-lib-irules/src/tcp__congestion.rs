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

//! `TCP::congestion` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "TCP::congestion",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Sets the TCP congestion control algorithm.",
            synopsis: &["TCP::congestion (none |"],
            snippet: "Changes the TCP congestion control algorithm and initializes any state variables unique to the new algorithm.",
            source: "https://clouddocs.f5.com/api/irules/TCP__congestion.html",
            examples: "when SERVER_CONNECTED {\n    log local0. \"Client: [client_addr]:[client_port] - Server: [server_addr]:[server_port].\"\n    # Set client-side congestion control to Woodside.\n    clientside {\n        log local0. \"Client: congestion [TCP::congestion] to woodside\"\n        TCP::congestion woodside\n    }\n    # Set server-side congestion control to High-Speed.\n    serverside {\n        log local0. \"Server: congestion [TCP::congestion] to highspeed\"\n        TCP::congestion highspeed\n    }\n}",
            return_value: "TCP::congestion returns the current congestion control algorithm.",
        }),
        forms: &[FormSpec {
            synopsis: "TCP::congestion (none |",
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

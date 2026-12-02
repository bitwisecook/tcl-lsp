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

//! `ip_tos` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "ip_tos",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Returns the ToS level of a packet.",
            synopsis: &["ip_tos"],
            snippet: "Returns the ToS level of a packet. The Type of Service (ToS) standard\nis a means by which network equipment can identify and treat traffic\ndifferently based on an identifier. As traffic enters the site, the\nBIG-IP system can apply a rule that sends the traffic to different\npools of servers based on the ToS level within a packet.\nThis is a BIG-IP version 4.X variable, provided for\nbackward-compatibility. You can use the equivalent 9.X command\nIP::tos instead.",
            source: "https://clouddocs.f5.com/api/irules/ip_tos.html",
            examples: "",
            return_value: "",
        }),
        forms: &[FormSpec {
            synopsis: "ip_tos",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::TcpState,
            reads: true,
            writes: true,
            connection_side: ConnectionSide::Both,
            ..SideEffect::DEFAULT
        }]),
        deprecated_replacement: Some("IP::tos"),
        deprecated_replacement_drop_in: true,
        ..CommandSpec::DEFAULT
    }
}

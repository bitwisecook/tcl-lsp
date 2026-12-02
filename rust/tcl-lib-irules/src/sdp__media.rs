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

//! `SDP::media` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "SDP::media",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Get or set SDP media information.",
            synopsis: &[
                "SDP::media (count | MEDIA_INDEX)?",
                "SDP::media (type | transport) (MEDIA_INDEX)?",
                "SDP::media attr (MEDIA_INDEX (ATTR_INDEX)?)?",
                "SDP::media port (MEDIA_INDEX (NEW_PORT)?)?",
            ],
            snippet: "This command allows you to get or set different aspects of the media\ninformation for your SDP connection.",
            source: "https://clouddocs.f5.com/api/irules/SDP__media.html",
            examples: "when SIP_REQUEST {\n    log local0. \"SDP media count: [SDP::media count]\"\n    log local0. \"SDP media transport: [SDP::media transport 0]\"\n    log local0. \"SDP media port: [SDP::media port 0]\"\n    log local0. \"SDP media connection: [SDP::media conn 0]\"\n}",
            return_value: "",
        }),
        forms: &[FormSpec {
            synopsis: "SDP::media (count | MEDIA_INDEX)?",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::NetworkIo,
            reads: true,
            connection_side: ConnectionSide::Both,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}

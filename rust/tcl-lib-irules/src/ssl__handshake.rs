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

//! `SSL::handshake` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "SSL::handshake",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Halts or resumes SSL activity.",
            synopsis: &["SSL::handshake (hold | resume)"],
            snippet: "Halts or resumes SSL activity. This is useful for suspending SSL activity while authentication is in progress.",
            source: "https://clouddocs.f5.com/api/irules/SSL__handshake.html",
            examples: "when AUTH_ERROR {\n    if {$auth_ldap_sid eq [AUTH::last_event_session_id]} {\n        reject\n    }\n}",
            return_value: "SSL::handshake hold Halts any SSL activity. Typically used when an authentication request is made.",
        }),
        forms: &[FormSpec {
            synopsis: "SSL::handshake (hold | resume)",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::SslState,
            writes: true,
            connection_side: ConnectionSide::Both,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}

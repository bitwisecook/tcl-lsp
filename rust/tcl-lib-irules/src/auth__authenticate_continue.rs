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

//! `AUTH::authenticate_continue` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "AUTH::authenticate_continue",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Continues an authentication operation.",
            synopsis: &["AUTH::authenticate_continue AUTH_ID RESPONSE"],
            snippet: "Continues an authentication operation by providing the specified string\nas the credential response for the most recent authorization prompt.\nThis command is only available when the event AUTH_WANTCREDENTIAL is\nthe most recent event generated, and no AUTH::credential commands have\nbeen issued since the event, for the specified authentication ID.\nUnlike the AUTH::credential commands, the string credential provided by\nthis command does not get cached, even if the desired credential type\nhad been identified (see the AUTH::wantcredential_type command).",
            source: "https://clouddocs.f5.com/api/irules/AUTH__authenticate_continue.html",
            examples: "when CLIENT_ACCEPTED {\n    set auth_stage 0\n}",
            return_value: "",
        }),
        forms: &[FormSpec {
            synopsis: "AUTH::authenticate_continue AUTH_ID RESPONSE",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::ApmState,
            writes: true,
            connection_side: ConnectionSide::Both,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}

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

//! `wideip` iRules command, for GTM rules.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "wideip",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::exact(1),
        hover: Some(HoverSnippet {
            summary: "Returns information about the wide IP that the request arrived on.",
            synopsis: &["wideip ('name' | 'type' | 'query_level')"],
            snippet: "Only a GTM (BIG-IP DNS) rule has this command. Before BIG-IP 12.0, 'name' is the only choice.",
            source: "https://clouddocs.f5.com/api/irules/wideip.html",
            examples: "when DNS_REQUEST {\n    if { [wideip name] ends_with \".com\" } {\n        cname www.example.org\n    }\n}",
            return_value: "",
        }),
        forms: &[FormSpec {
            synopsis: "wideip ('name' | 'type' | 'query_level')",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::DnsState,
            reads: true,
            connection_side: ConnectionSide::Both,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}

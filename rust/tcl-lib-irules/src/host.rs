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

//! `host` iRules command, for GTM rules.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "host",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::new(1, 2),
        hover: Some(HoverSnippet {
            summary: "Answers with the given server and bypasses load balancing.",
            synopsis: &["host NAME", "host IP_ADDR (PORT)?"],
            snippet: "Only a GTM (BIG-IP DNS) rule has this command.",
            source: "https://clouddocs.f5.com/api/irules/host.html",
            examples: "when DNS_REQUEST {\n    if { [wideip name] ends_with \".com\" } {\n        host 192.0.2.10 80\n    }\n}",
            return_value: "",
        }),
        forms: &[
            FormSpec {
                synopsis: "host NAME",
                ..FormSpec::DEFAULT
            },
            FormSpec {
                synopsis: "host IP_ADDR (PORT)?",
                ..FormSpec::DEFAULT
            },
        ],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::DnsState,
            writes: true,
            connection_side: ConnectionSide::Both,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}

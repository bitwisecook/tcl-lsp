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

//! `node` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "node",
        traits: Traits::CSE_CANDIDATE.union(Traits::DIAGRAM_ACTION),
        surface: Some(SpecSurface::IRULES),
        arity: Arity::new(1, 2),
        hover: Some(HoverSnippet {
            summary: "Route traffic directly to a specific node.",
            synopsis: &["node ip_addr ?service_port?", "node ip_addr:service_port"],
            snippet: "Bypasses pool selection and targets an explicit backend endpoint.",
            source: "https://clouddocs.f5.com/api/irules/node.html",
            examples: "",
            return_value: "",
        }),
        event_requires: Some(EventRequires {
            client_side: true,
            server_side: false,
            transport: None,
            profiles: &[],
            also_in: &["PERSIST_DOWN"],
            flow: false,
        }),
        forms: &[
            FormSpec {
                synopsis: "node ip_addr ?service_port?",
                ..FormSpec::DEFAULT
            },
            FormSpec {
                synopsis: "node ip_addr:service_port",
                ..FormSpec::DEFAULT
            },
        ],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::NodeSelection,
            writes: true,
            connection_side: ConnectionSide::Server,
            ..SideEffect::DEFAULT
        }]),
        semantics: SemanticsDeclaration::Declared(
            &tcl_registry::value_transfer::builtins::STATE_DECIDED,
        ),
        // A negative port is refused at load (BIG-IP 21.1.0.1, `evidence/tcl/bigip-node-and-pool-member-negative-port-refused.md`).
        arg_domains: &[(1, IntegerDomain::Port)],
        ..CommandSpec::DEFAULT
    }
}

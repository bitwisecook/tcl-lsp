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

//! `LB::up` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;

/// The command's subcommands.
const SUBCOMMANDS: &[SubCommand] = &[
    SubCommand {
        name: "node",
        arity: Arity::exact(1),
        detail: "Mark node as up.",
        synopsis: "LB::up node <address>",
        mutator: true,
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::PoolSelection,
            reads: true,
            writes: true,
            connection_side: ConnectionSide::Server,
            ..SideEffect::DEFAULT
        }]),
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "pool",
        // Four operand words after `pool`: the pool name, the literal
        // `member` keyword, the address and the port.  The keyword is an
        // ordinary word to the arity count, exactly as it is to TMM.
        arity: Arity::exact(4),
        detail: "Mark pool member as up.",
        synopsis: "LB::up pool <pool> member <address> <port>",
        mutator: true,
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::PoolSelection,
            reads: true,
            writes: true,
            connection_side: ConnectionSide::Server,
            ..SideEffect::DEFAULT
        }]),
        ..SubCommand::DEFAULT
    },
];

pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "LB::up",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Sets the status of a node or pool member as being up.",
            synopsis: &[
                "LB::up",
                "LB::up node <address>",
                "LB::up pool <pool> member <address> <port>",
            ],
            snippet: "Sets the status of the specified node or pool member as being up. If you specify no arguments, the status of the currently-selected node is modified.",
            source: "https://clouddocs.f5.com/api/irules/LB__up.html",
            examples: "",
            return_value: "",
        }),
        forms: &[FormSpec {
            synopsis: "LB::up ?node <addr> | pool <pool> member <addr> <port>?",
            ..FormSpec::DEFAULT
        }],
        subcommands: SUBCOMMANDS,
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::PoolSelection,
            reads: true,
            connection_side: ConnectionSide::Server,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}

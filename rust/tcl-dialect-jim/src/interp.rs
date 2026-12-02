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

//! Jim interp command.

use tcl_dialect::model::SpecSurface;
use tcl_dialect::surface;
use tcl_registry::prelude::*;

fn jim_interp_create_transitions(arguments: InvocationArguments<'_>) -> StateTransitions {
    let mut transitions = StateTransitions::default();
    if arguments.exact_argv_len() == Some(0) {
        transitions.push(StateTransition::Interpreter(
            InterpreterTransition::Create {
                interpreter: None,
                safety: ChildInterpreterSafety::Inherited,
            },
        ));
    }
    transitions
}

/// Jim's interpreter command is a factory, rather than the C ensemble.
pub fn jim_spec() -> CommandSpec {
    let base = tcl_dialect_tcl::jim_base::interp();
    CommandSpec {
        native_compilation: base.native_compilation,
        name: "interp",
        surface: Some(surface![SpecSurface::core_in(
            tcl_dialect::model::Family::Jim,
            &[("0.84", None)]
        )]),
        arity: Arity::exact(0),
        traits: Traits::NOT_PROC_FACTORY | Traits::REFLECTS_COMMAND_NAMES,
        forms: &[FormSpec {
            synopsis: "interp",
            ..FormSpec::DEFAULT
        }],
        side_effects: base.side_effects,
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(StateTransitionDescriptor {
            logical_source_resolver: None,
            success_resolver: None,
            resolver: Some(jim_interp_create_transitions),
            ..StateTransitionDescriptor::EMPTY
        }),
        ..CommandSpec::DEFAULT
    }
}

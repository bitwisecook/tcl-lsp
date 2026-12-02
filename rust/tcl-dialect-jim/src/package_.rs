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

//! Jim package command.

use tcl_dialect::model::{Family, SpecSurface};
use tcl_dialect::surface;
use tcl_registry::prelude::*;

use tcl_dialect_tcl::jim_base::{forget_transitions, package_descriptor, package_transition};
use tcl_registry::model::binding::PackageTransition;

fn jim_provide_transitions(arguments: InvocationArguments<'_>) -> StateTransitions {
    if !(2..=3).contains(&arguments.len()) {
        return StateTransitions::default();
    }
    let Some(package) = TransitionSubject::from_argument(arguments, 1) else {
        return StateTransitions::default();
    };
    package_transition(PackageTransition::Provide {
        package,
        version: Some(TransitionSubject::Literal("1.0".to_owned())),
    })
}

fn jim_require_transitions(arguments: InvocationArguments<'_>) -> StateTransitions {
    if !(2..=3).contains(&arguments.len()) {
        return StateTransitions::default();
    }
    let Some(package) = TransitionSubject::from_argument(arguments, 1) else {
        return StateTransitions::default();
    };
    package_transition(PackageTransition::Require {
        package,
        requirements: Vec::new(),
        exact: false,
    })
}

const JIM_SUBCOMMANDS: &[SubCommand] = &[
    SubCommand {
        name: "forget",
        arity: Arity::at_least(1),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(package_descriptor(
            forget_transitions,
        )),
        synopsis: "package forget package ?package ...?",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "provide",
        arity: Arity::new(1, 2),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(package_descriptor(
            jim_provide_transitions,
        )),
        synopsis: "package provide name ?version?",
        detail: "Provides the package at version 1.0; the optional version word is ignored. Repeated provide is an error.",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "require",
        arity: Arity::new(1, 2),
        state_transitions: tcl_registry::knowledge::Knowledge::Partial(package_descriptor(
            jim_require_transitions,
        )),
        traits: Traits::LOADS_EXTERNAL_UNIT,
        synopsis: "package require name ?version?",
        detail: "Loads a package by file lookup; the optional version word is ignored.",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "names",
        arity: Arity::exact(0),
        return_type: Some(TclType::List),
        synopsis: "package names",
        ..SubCommand::DEFAULT
    },
    SubCommand {
        name: "list",
        arity: Arity::exact(0),
        return_type: Some(TclType::List),
        synopsis: "package list",
        ..SubCommand::DEFAULT
    },
];

/// Jim's package surface and protocol, measured on the current 0.84 core.
pub fn jim_spec() -> CommandSpec {
    CommandSpec {
        name: "package",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec::CALLER),
        // Jim's package handler always uses direct command dispatch.
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Inherit,
        }),
        surface: Some(surface![SpecSurface::core_in(
            Family::Jim,
            &[("0.84", None)]
        )]),
        arity: Arity::at_least(1),
        subcommands: JIM_SUBCOMMANDS,
        ..CommandSpec::DEFAULT
    }
}

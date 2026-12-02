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

//! Jim's original `exists` selector grammar and variable-name roles.
use tcl_registry::prelude::*;

use tcl_registry::native_jim_exists::{NativeJimExistsKind, NativeJimExistsProtocol};

fn argument_roles(arguments: &[&str]) -> Vec<(u8, ArgRole)> {
    if arguments.len() == 1 {
        return vec![(0, ArgRole::VarRead)];
    }
    if let [option, _] = arguments {
        let protocol = NativeJimExistsProtocol;
        if let Ok(cache) = tcl_native_model::native_jim_enum::NativeJimEnumProtocol.lookup(
            option.as_bytes(),
            &protocol.table(),
            tcl_native_model::native_jim_enum::NativeJimEnumFlags::options(false),
            None,
        ) {
            let tcl_core_types::NativeJimOptionCache::Enum { entry, .. } = cache else {
                return Vec::new();
            };
            return vec![(
                1,
                if protocol.selected(entry.index()) == Some(NativeJimExistsKind::Variable) {
                    ArgRole::VarRead
                } else {
                    ArgRole::Name
                },
            )];
        }
    }
    Vec::new()
}

pub(super) fn spec() -> CommandSpec {
    CommandSpec {
        name: "exists",
        evaluation_contexts: Some(tcl_registry::evaluation_context::EvaluationContextSpec::CALLER),
        hover: Some(HoverSnippet {
            summary: "Check whether a Jim variable, command, procedure, alias or channel exists.",
            synopsis: &["exists ?-command|-proc|-alias|-channel|-var? name"],
            snippet: "Returns whether the selected kind of name exists. With no selector, checks a variable. Jim accepts an unambiguous abbreviation of the selector.",
            source: "Jim 0.84 command reference: exists; Jim_ExistsCoreCommand (jim.c)",
            examples: "set present value\nexists present\nexists -command puts",
            return_value: "1 if the selected name exists, otherwise 0.",
        }),
        surface: Some(tcl_dialect::surface![
            tcl_dialect::model::SpecSurface::core_in(
                tcl_dialect::model::Family::Jim,
                &[("0.84", None)]
            )
        ]),
        arity: Arity::new(1, 2),
        arg_role_resolver: Some(argument_roles),
        arg_role_resolver_roles: &[ArgRole::VarRead, ArgRole::Name],
        return_type: Some(TclType::Boolean),
        traits: Traits::REFLECTS_COMMAND_NAMES,
        runtime_backing: RuntimeBacking::shipped("exists"),
        native_compilation: Some(tcl_registry::native_compilation::NativeCompilationSpec {
            grammar: tcl_registry::native_compilation::NativeCompilationGrammar::NoHook,
            operation: tcl_registry::SemanticOperationId::Invoke,
            body: tcl_registry::native_compilation::NativeBodyCompilation::Direct,
        }),
        forms: &[FormSpec {
            synopsis: "exists ?-command|-proc|-alias|-channel|-var? name",
            ..FormSpec::DEFAULT
        }],
        ..CommandSpec::DEFAULT
    }
}

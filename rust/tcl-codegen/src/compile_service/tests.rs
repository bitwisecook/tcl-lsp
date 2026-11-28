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

use super::*;

mod command_plans;
mod entry_policy;

fn policy_entry(
    profile: &'static DialectProfile,
    point: tcl_dialect::model::DialectPoint,
) -> tcl_runtime_api::NativeCompilationEntry {
    use tcl_runtime_api::native_compilation::{
        NativeCompilationEntry, NativeCompilationFrame, NativeInterpreterIdentity,
    };
    NativeCompilationEntry {
        interpreter: NativeInterpreterIdentity {
            owner: 31,
            interpreter: 0,
        },
        epoch: 4,
        profile: profile.cache_key(),
        invocation_policy: Some(profile.cache_key()),
        expression_policy:
            tcl_registry::native_expression_program::native_expression_evaluation_policy(
                profile, point,
            ),
        execution_point: Some(point),
        execution_name_policy: None,
        name_protocol: tcl_syntax::naming::NamePolicyProtocol::for_native_point(point),
        compiled_variable_protocol:
            tcl_syntax::naming::NativeCompiledVariableProtocol::for_native_point(point),
        compiled_local_layout: None,
        oo_classes: None,
        ensemble_target_objects: None,
        source_string_protocol: tcl_native_model::InvocationDialect::of_profile(profile)
            .native_source_string_protocol(),
        lexer_grammar: None,
        inline_compilation_disabled: false,
        direct_evaluation: false,
        authored_tmm_static: None,
        namespace_variable_tables: None,
        empty_literal_world: None,
        compiler_pass_environment: None,
        command_resolvers: None,
        variable_observers:
            tcl_runtime_api::native_compilation::NativeVariableObserverPresence::Unknown,
        math_functions: None,
        closed: false,
        commands: Vec::new().into(),
        namespaces: Vec::new(),
        current_namespace: 0,
        frame: NativeCompilationFrame::Unknown,
    }
}

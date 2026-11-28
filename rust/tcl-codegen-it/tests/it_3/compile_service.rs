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

use crate::body_identity::{fixture_id, fixture_id_if_present};

#[allow(unused_imports)]
use std::sync::{Arc, Mutex};
#[allow(unused_imports)]
use tcl_codegen::codegen::codegen_module;
use tcl_codegen::compile_service::*;
#[allow(unused_imports)]
use tcl_compiler::cfg_builder::build_cfg_codegen_with_registry;
#[allow(unused_imports)]
use tcl_compiler::cfg_builder::{
    build_cfg_codegen_with_registry_and_context, prepare_cfg_context_bundle,
};
#[allow(unused_imports)]
use tcl_compiler::lowering::{
    lower_original_procedure_bytes_module_for_bytecode_with_options,
    lower_procedure_bytes_module_for_bytecode_with_options,
    lower_procedure_target_module_for_bytecode_with_options,
    lower_script_bytes_module_for_bytecode_with_options,
    lower_script_module_for_bytecode_with_options,
};
use tcl_compiler::lowering::{
    lower_proc_body_module_for_bytecode, lower_to_ir_for_bytecode_with_dialect,
};
#[allow(unused_imports)]
use tcl_dialect::{DialectProfile, DialectProfileKey};
#[allow(unused_imports)]
use tcl_lexer::LexerConfig;
#[allow(unused_imports)]
use tcl_registry::CommandRegistry;
#[allow(unused_imports)]
use tcl_registry::model::{KeyedVersions, OverlayMiss};
#[allow(unused_imports)]
use tcl_runtime_api::SourceImage;
#[allow(unused_imports)]
use tcl_runtime_api::{
    CommandEvaluation, CompileError, CompileService, FatalTail, ProcedureCompileTarget,
    ProcedureCompileTargetBytes, ProcedureDispatch, ScriptCommandPlan, ScriptCompileTarget,
    ScriptCompileTargetBytes,
};

mod application_input;
mod command_boundaries;
mod command_plans;
mod dispatch_modes;
mod entered_source;
mod entry_policy;
mod procedure_targets;
mod profiles;
mod retained_bindings;
mod word_compilation;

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

/// The registry a profile-backed service compiles `profile` against: the
/// profile's static context, as `BytecodeCompileService::for_profile` reads it.
fn profile_registry(profile: &'static DialectProfile) -> &'static CommandRegistry {
    tcl_registry::model::ingress::static_context_for_profile(profile).commands()
}

/// The fresh analysis input a document compile would build for `profile`.
fn fresh_document_input(
    registry: &CommandRegistry,
    config: LexerConfig,
    profile: &'static DialectProfile,
) -> Option<tcl_compiler::analyser::ResolvedAnalysisInput> {
    let environment = tcl_registry::model::ingress::resolve_environment(profile.name);
    let mut context = environment.default_context_registry();
    if context.commands().snapshot().semantic_key() != registry.snapshot().semantic_key() {
        context = Arc::new(
            tcl_registry::model::ingress::static_context_for_profile(profile)
                .with_command_store(registry.snapshot().shared_registry()),
        );
    }
    let input =
        tcl_compiler::analyser::ResolvedAnalysisInput::new(profile, profile, context, config);
    tcl_compiler::registry_invocation::InvocationMetadataContext::for_source_input(
        registry,
        &input,
        config,
        Some(profile),
    )?;
    Some(input)
}

/// The native engine a profile-less module runs under: the permissive
/// fallback profile pins its modules to its runtime release's interpreter,
/// whose fresh command world the module is compiled for.

fn instructions_without_source_spans(
    instructions: &[tcl_bytecode::Instruction],
) -> Vec<tcl_bytecode::Instruction> {
    // Direct procedure targets start at zero; enclosing modules use source
    // coordinates. All other codegen facts must remain equivalent.
    let mut instructions = instructions.to_vec();
    for instruction in &mut instructions {
        instruction.source_span = None;
        for operation in &mut instruction.native_operation_selections {
            operation.span = tcl_lexer::Span::new(0, operation.span.len());
        }
    }
    instructions
}

const PROCEDURE_TARGET_MATRIX_BODY: &str = "namespace import ::source::*\n\
                    namespace export exposed\n\
                    interp alias {} mirror {} append\n\
                    mirror value $suffix\n\
                    rename mirror appended\n\
                    appended value !\n\
                    set child_body {return child}\n\
                    proc child {} $child_body\n\
                    return $value";

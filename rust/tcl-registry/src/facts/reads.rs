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

//! The read surface of a [`FactView`]: each method answers what the adapted
//! registry answers, under the view's selection.

use super::FactView;
use crate::AppendedArity;
use crate::ArgRole;
use crate::BytePayloadSpec;
use crate::CallbackTaintInput;
use crate::CommandSpec;
use crate::DataCollectionOperation;
use crate::DataCollectionProtocol;
use crate::EffectiveRegistrySemantics;
use crate::EventHandlerPriority;
use crate::FormatStringArg;
use crate::InvocationArguments;
use crate::InvocationWord;
use crate::InvocationWords;
use crate::MethodDispatchKind;
use crate::ProcedureWords;
use crate::RegistrySnapshot;
use crate::ResolvedCall;
use crate::ResolvedInvocation;
use crate::ResolvedTerminator;
use crate::RoleOperandAlternatives;
use crate::StateTransitions;
use crate::StructuredInvocationResolution;
use crate::SubCommand;
use crate::Traits;
use crate::TryControlInvocation;
use crate::VariableReadProjection;
use crate::VariableWriteProjection;
use crate::arity::Arity;
use crate::mathfunc::NativeMathFunctionDispatch;
use crate::mathfunc::NativeScalarMathProtocol;
use crate::native_compiler_words::NativeCompilerWords;
use crate::prelude::DefinitionBodyGrammar;
use crate::registry::ControlArmSemantics;
use crate::registry::ExactInvocationCompletion;
use crate::registry::InstanceMethodContextUnavailable;
use crate::registry::InvocationCompletion;
use crate::registry::NativeCompilerHooks;
use crate::source_name_ownership::NominalSourceCommandNameHazard;
use crate::value_transfer::completion::ReturnDecoding;
use std::collections::HashMap;
use std::sync::Arc;
use tcl_dialect::DialectProfile;
use tcl_dialect::model::SurfaceQuery;

impl<'g> FactView<'g> {
    /// [`crate::CommandRegistry::arg_domain`] under this view.
    #[must_use]
    pub fn arg_domain(
        self,
        name: &str,
        args: &[&str],
        index: usize,
    ) -> Option<crate::hover::IntegerDomain> {
        self.registry.arg_domain(name, args, index)
    }

    /// [`crate::CommandRegistry::arg_indices_evaluated_in_frame`] under this view.
    #[must_use]
    pub fn arg_indices_evaluated_in_frame(self, name: &str, args: &[&str]) -> Vec<usize> {
        self.registry.arg_indices_evaluated_in_frame(name, args)
    }

    /// [`crate::CommandRegistry::arg_indices_for_role`] under this view.
    #[must_use]
    pub fn arg_indices_for_role(self, name: &str, args: &[&str], role: ArgRole) -> Vec<usize> {
        self.registry.arg_indices_for_role(name, args, role)
    }

    /// [`crate::CommandRegistry::call_traits`] under this view.
    #[must_use]
    pub fn call_traits(self, name: &str, args: &[&str]) -> crate::Traits {
        self.registry.call_traits(name, args)
    }

    /// [`crate::CommandRegistry::needs_its_target_set`] under this view.
    #[must_use]
    pub fn needs_its_target_set(self, name: &str, args: &[&str]) -> bool {
        self.registry.needs_its_target_set(name, args)
    }

    /// [`crate::CommandRegistry::arg_indices_for_role_words`] under this view.
    #[must_use]
    pub fn arg_indices_for_role_words(
        self,
        name: &str,
        args: InvocationArguments<'_>,
        role: ArgRole,
    ) -> Option<Vec<usize>> {
        self.registry.arg_indices_for_role_words(name, args, role)
    }

    /// [`crate::CommandRegistry::arg_role_assignments_consensus`] under this view.
    #[must_use]
    pub fn arg_role_assignments_consensus(
        self,
        name: &str,
        arguments: InvocationArguments<'_>,
        alternatives: &[RoleOperandAlternatives<'_>],
        wanted: &[ArgRole],
    ) -> Option<Vec<(usize, ArgRole)>> {
        self.registry
            .arg_role_assignments_consensus(name, arguments, alternatives, wanted)
    }

    /// [`crate::CommandRegistry::authored_source_semantics_in_context`] under this view.
    #[must_use]
    pub fn authored_source_semantics_in_context(
        self,
        context: &crate::model::ResolvedContext,
        realm: tcl_dialect::model::InvocationRealm,
    ) -> Arc<EffectiveRegistrySemantics> {
        self.registry
            .authored_source_semantics_in_context(context, realm)
    }

    /// [`crate::CommandRegistry::bpf_command_for`] under this view.
    #[must_use]
    pub fn bpf_command_for(self, kind: crate::bpf_op::BpfOpKind) -> Option<&'static str> {
        self.registry.bpf_command_for(kind)
    }

    /// [`crate::CommandRegistry::byte_array_payload_layouts`] under this view.
    #[must_use]
    pub fn byte_array_payload_layouts(self) -> HashMap<&'static str, BytePayloadSpec> {
        self.registry.byte_array_payload_layouts()
    }

    /// [`crate::CommandRegistry::callback_script_indices`] under this view.
    #[must_use]
    pub fn callback_script_indices(
        self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Vec<usize> {
        self.registry.callback_script_indices(name, args, dialect)
    }

    /// [`crate::CommandRegistry::callback_taint_inputs`] under this view.
    #[must_use]
    pub fn callback_taint_inputs(
        self,
        name: &str,
        args: &[&str],
        index: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> &'static [CallbackTaintInput] {
        self.registry
            .callback_taint_inputs(name, args, index, dialect)
    }

    /// [`crate::CommandRegistry::callback_taint_inputs_words`] under this view.
    #[must_use]
    pub fn callback_taint_inputs_words(
        self,
        words: InvocationWords<'_>,
        index: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> &'static [CallbackTaintInput] {
        self.registry
            .callback_taint_inputs_words(words, index, dialect)
    }

    /// [`crate::CommandRegistry::case_invocation`] under this view.
    #[must_use]
    pub fn case_invocation(
        self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<(crate::spec::CaseListSpec, crate::spec::CaseInvocation)> {
        self.registry.case_invocation(name, args, dialect)
    }

    /// [`crate::CommandRegistry::character_model`] under this view.
    #[must_use]
    pub fn character_model(self) -> Option<tcl_dialect::StringCharacterModel> {
        self.registry.character_model()
    }

    /// [`crate::CommandRegistry::class_object_receiver`] under this view.
    #[must_use]
    pub fn class_object_receiver(
        self,
        cmd: &str,
        args: &[&str],
    ) -> Option<crate::ClassObjectReceiver> {
        self.registry.class_object_receiver(cmd, args)
    }

    /// [`crate::CommandRegistry::member_definition_grammar`] under this view.
    #[must_use]
    pub fn member_definition_grammar(
        self,
        cmd: &str,
    ) -> Option<&'static crate::definer::DefinitionBodyGrammar> {
        self.registry.member_definition_grammar(cmd)
    }

    /// [`crate::CommandRegistry::object_definition_grammar`] under this view.
    #[must_use]
    pub fn object_definition_grammar(
        self,
        cmd: &str,
    ) -> Option<&'static crate::definer::DefinitionBodyGrammar> {
        self.registry.object_definition_grammar(cmd)
    }

    /// [`crate::CommandRegistry::clause_plan`] under this view.
    #[must_use]
    pub fn clause_plan(self, name: &str, args: &[&str]) -> Option<crate::ClausePlan> {
        self.registry.clause_plan(name, args)
    }

    /// [`crate::CommandRegistry::command_binding_transitions`] under this view.
    #[must_use]
    pub fn command_binding_transitions(self, words: InvocationWords<'_>) -> StateTransitions {
        self.registry.command_binding_transitions(words)
    }

    /// [`crate::CommandRegistry::command_descriptor_keys`] under this view.
    pub fn command_descriptor_keys(
        self,
    ) -> impl Iterator<Item = crate::CanonicalCommandDescriptorKey<'g>> {
        self.registry.command_descriptor_keys()
    }

    /// [`crate::CommandRegistry::command_names`] under this view.
    pub fn command_names(self) -> impl Iterator<Item = &'g str> {
        self.registry.command_names()
    }

    /// [`crate::CommandRegistry::command_names_for_semantic_operation`] under this view.
    pub fn command_names_for_semantic_operation(
        self,
        operation: crate::SemanticOperationId,
    ) -> impl Iterator<Item = &'g str> {
        self.registry
            .command_names_for_semantic_operation(operation)
    }

    /// [`crate::CommandRegistry::command_prefixes`] under this view.
    #[must_use]
    pub fn command_prefixes(self, name: &str, args: &[&str]) -> Vec<(usize, AppendedArity)> {
        self.registry.command_prefixes(name, args)
    }

    /// [`crate::CommandRegistry::commands_with_trait`] under this view.
    #[must_use]
    pub fn commands_with_trait(self, t: Traits) -> Vec<&'g str> {
        self.registry.commands_with_trait(t)
    }

    /// [`crate::CommandRegistry::data_collection_collect_command`] under this view.
    #[must_use]
    pub fn data_collection_collect_command(self, protocol: &str) -> Option<&'static CommandSpec> {
        self.registry.data_collection_collect_command(protocol)
    }

    /// [`crate::CommandRegistry::data_collection_protocol`] under this view.
    #[must_use]
    pub fn data_collection_protocol(self, protocol: &str) -> Option<DataCollectionProtocol> {
        self.registry.data_collection_protocol(protocol)
    }

    /// [`crate::CommandRegistry::defines_symbol`] under this view.
    #[must_use]
    pub fn defines_symbol(
        self,
        name: &str,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<&'g crate::symbol_def::SymbolDef> {
        self.registry.defines_symbol(name, dialect)
    }

    /// [`crate::CommandRegistry::effective_semantics`] under this view.
    #[must_use]
    pub fn effective_semantics(self) -> Arc<EffectiveRegistrySemantics> {
        self.registry.effective_semantics()
    }

    /// [`crate::CommandRegistry::effective_semantics_for_dialect_in_realm`] under this view.
    #[must_use]
    pub fn effective_semantics_for_dialect_in_realm(
        self,
        dialect: tcl_native_model::InvocationDialect,
        realm: tcl_dialect::model::InvocationRealm,
    ) -> Arc<EffectiveRegistrySemantics> {
        self.registry
            .effective_semantics_for_dialect_in_realm(dialect, realm)
    }

    /// [`crate::CommandRegistry::exact_invocation_completion_words`] under this view.
    #[must_use]
    pub fn exact_invocation_completion_words(
        self,
        name: &str,
        args: crate::invocation_words::InvocationArguments<'_>,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<ExactInvocationCompletion> {
        self.registry
            .exact_invocation_completion_words(name, args, dialect)
    }

    /// [`crate::CommandRegistry::exported_manufacturer_method`] under this view.
    #[must_use]
    pub fn exported_manufacturer_method(
        self,
        head: &str,
        word: &str,
    ) -> Option<&'static crate::definer::ManufacturerMethod> {
        self.registry.exported_manufacturer_method(head, word)
    }

    /// [`crate::CommandRegistry::fixed_scalar_math_protocol`] under this view.
    #[must_use]
    pub fn fixed_scalar_math_protocol(
        self,
        dialect: tcl_native_model::InvocationDialect,
        registry_identity: &str,
        registered_arity: Option<usize>,
        call_arity: usize,
    ) -> Option<NativeScalarMathProtocol> {
        self.registry.fixed_scalar_math_protocol(
            dialect,
            registry_identity,
            registered_arity,
            call_arity,
        )
    }

    /// [`crate::CommandRegistry::format_string_args`] under this view.
    #[must_use]
    pub fn format_string_args(self, name: &str, args: &[&str]) -> Vec<FormatStringArg> {
        self.registry.format_string_args(name, args)
    }

    /// [`crate::CommandRegistry::frame_effect`] under this view.
    #[must_use]
    pub fn frame_effect(self, name: &str) -> Option<crate::frame_effect::FrameEffectSpec> {
        self.registry.frame_effect(name)
    }

    /// [`crate::CommandRegistry::get`] under this view.
    #[must_use]
    pub fn get(self, name: &str) -> Option<&'static CommandSpec> {
        self.registry.get(name)
    }

    /// [`crate::CommandRegistry::get_for_surface`] under this view.
    #[must_use]
    pub fn get_for_surface(
        self,
        name: &str,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<&'static CommandSpec> {
        self.registry.get_for_surface(name, dialect)
    }

    /// [`crate::CommandRegistry::instance_callback_taint_inputs`] under this view.
    #[must_use]
    pub fn instance_callback_taint_inputs(
        self,
        class_name: &str,
        receiver: &str,
        args: &[&str],
        index: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> &'static [CallbackTaintInput] {
        self.registry
            .instance_callback_taint_inputs(class_name, receiver, args, index, dialect)
    }

    /// [`crate::CommandRegistry::instance_method_command_prefixes_structured`] under this view.
    #[must_use]
    pub fn instance_method_command_prefixes_structured<'w>(
        self,
        class_name: &str,
        method: &str,
        spellings: &'w [&'w str],
        words: &'w [InvocationWord<'w>],
    ) -> Vec<(usize, AppendedArity)> {
        self.registry
            .instance_method_command_prefixes_structured(class_name, method, spellings, words)
    }

    /// [`crate::CommandRegistry::invocation_completion_route`] under this view.
    #[must_use]
    pub fn invocation_completion_route(
        self,
        name: &str,
        args: crate::invocation_words::InvocationArguments<'_>,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<crate::completion_route::InvocationCompletionRoute> {
        self.registry
            .invocation_completion_route(name, args, dialect)
    }

    /// [`crate::CommandRegistry::invocation_completion_route_in_frame`] under this view.
    #[must_use]
    pub fn invocation_completion_route_in_frame(
        self,
        name: &str,
        args: crate::InvocationArguments<'_>,
        dialect: Option<SurfaceQuery<'_>>,
        frame: crate::VariableAliasFrame,
    ) -> Option<crate::completion_route::InvocationCompletionRoute> {
        self.registry
            .invocation_completion_route_in_frame(name, args, dialect, frame)
    }

    /// [`crate::CommandRegistry::invocation_traits`] under this view.
    #[must_use]
    pub fn invocation_traits(
        self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Traits {
        self.registry.invocation_traits(name, args, dialect)
    }

    /// [`crate::CommandRegistry::irules_command_placement`] under this view.
    #[must_use]
    pub fn irules_command_placement(
        self,
        name: &str,
        context: crate::events::IrulesExecutionContext,
    ) -> crate::events::IrulesCommandPlacement {
        self.registry.irules_command_placement(name, context)
    }

    /// [`crate::CommandRegistry::irules_top_level_declaration_shape`] under this view.
    #[must_use]
    pub fn irules_top_level_declaration_shape(
        self,
        name: &str,
        arguments: crate::events::IrulesDeclarationArguments<'_>,
    ) -> Option<crate::events::IrulesTopLevelDeclaration> {
        self.registry
            .irules_top_level_declaration_shape(name, arguments)
    }

    /// [`crate::CommandRegistry::irules_top_level_effect`] under this view.
    #[must_use]
    pub fn irules_top_level_effect(
        self,
        name: &str,
        args: &[&str],
    ) -> Option<crate::events::IrulesTopLevelDeclaration> {
        self.registry.irules_top_level_effect(name, args)
    }

    /// [`crate::CommandRegistry::is_externally_read`] under this view.
    #[must_use]
    pub fn is_externally_read(self, name: &str, dialect: Option<SurfaceQuery<'_>>) -> bool {
        self.registry.is_externally_read(name, dialect)
    }

    /// [`crate::CommandRegistry::is_irules_top_level_only`] under this view.
    #[must_use]
    pub fn is_irules_top_level_only(self, name: &str) -> bool {
        self.registry.is_irules_top_level_only(name)
    }

    /// [`crate::CommandRegistry::is_manufacturer_method`] under this view.
    #[must_use]
    pub fn is_manufacturer_method(self, word: &str) -> bool {
        self.registry.is_manufacturer_method(word)
    }

    /// The declaration behind [`Self::is_manufacturer_method`].
    #[must_use]
    pub fn manufacturer_method(
        self,
        word: &str,
    ) -> Option<&'static crate::definer::ManufacturerMethod> {
        self.registry
            .manufacturer_methods(word)
            .find(|method| method.visibility == crate::definer::MemberVisibility::Exported)
    }

    /// [`crate::CommandRegistry::is_not_proc_factory`] under this view.
    #[must_use]
    pub fn is_not_proc_factory(self, name: &str) -> bool {
        self.registry.is_not_proc_factory(name)
    }

    /// [`crate::CommandRegistry::is_possible_class_construction_word`] under this view.
    #[must_use]
    pub fn is_possible_class_construction_word(self, word: &str) -> bool {
        self.registry.is_possible_class_construction_word(word)
    }

    /// [`crate::CommandRegistry::is_self_receiver_call`] under this view.
    #[must_use]
    pub fn is_self_receiver_call(self, cmd: &str, arg: Option<&str>) -> bool {
        self.registry.is_self_receiver_call(cmd, arg)
    }

    /// [`crate::CommandRegistry::known_in_any_dialect`] under this view.
    #[must_use]
    pub fn known_in_any_dialect(self, name: &str) -> bool {
        self.registry.known_in_any_dialect(name)
    }

    /// [`crate::CommandRegistry::math_function_spec`] under this view.
    #[must_use]
    pub fn math_function_spec(
        self,
        bare: &str,
        profile: &'static DialectProfile,
    ) -> Option<&'g CommandSpec> {
        self.registry.math_function_spec(bare, profile)
    }

    /// [`crate::CommandRegistry::method_dispatch_keyword`] under this view.
    #[must_use]
    pub fn method_dispatch_keyword(self, head: &str) -> Option<MethodDispatchKind> {
        self.registry.method_dispatch_keyword(head)
    }

    /// [`crate::CommandRegistry::native_class_factory_recipe`] under this view.
    #[must_use]
    pub fn native_class_factory_recipe(
        self,
        command: &str,
        dialect: tcl_native_model::InvocationDialect,
        realm: tcl_dialect::model::InvocationRealm,
    ) -> Option<crate::native_tcloo_bootstrap::NativeClassFactoryRecipe> {
        self.registry
            .native_class_factory_recipe(command, dialect, realm)
    }

    /// [`crate::CommandRegistry::native_compilation_for_registration`] under this view.
    #[must_use]
    pub fn native_compilation_for_registration(
        self,
        identity: &str,
        dialect: tcl_native_model::InvocationDialect,
    ) -> Option<crate::native_compilation::NativeCompilationSpec> {
        self.registry
            .native_compilation_for_registration(identity, dialect)
    }

    /// [`crate::CommandRegistry::native_compiler_hooks`] under this view.
    #[must_use]
    pub fn native_compiler_hooks(
        self,
        words: crate::InvocationWords<'_>,
    ) -> Option<NativeCompilerHooks> {
        self.registry.native_compiler_hooks(words)
    }

    /// [`crate::CommandRegistry::native_default_construction_grammar`] under this view.
    #[must_use]
    pub fn native_default_construction_grammar(
        self,
        command: &str,
        dialect: tcl_native_model::InvocationDialect,
        realm: tcl_dialect::model::InvocationRealm,
    ) -> Option<&'static crate::definer::DefinitionBodyGrammar> {
        self.registry
            .native_default_construction_grammar(command, dialect, realm)
    }

    /// [`crate::CommandRegistry::native_lowering_for_descriptor`] under this view.
    #[must_use]
    pub fn native_lowering_for_descriptor(
        self,
        key: crate::CanonicalCommandDescriptorKey<'_>,
        query: Option<&SurfaceQuery<'_>>,
    ) -> Option<crate::NativeLowering> {
        self.registry.native_lowering_for_descriptor(key, query)
    }

    /// [`crate::CommandRegistry::native_registration_completion_route`] under this view.
    #[must_use]
    pub fn native_registration_completion_route(
        self,
        words: crate::InvocationWords<'_>,
        frame: crate::VariableAliasFrame,
    ) -> Option<crate::completion_route::InvocationCompletionRoute> {
        self.registry
            .native_registration_completion_route(words, frame)
    }

    /// [`crate::CommandRegistry::native_registration_invocation_facts`] under this view.
    #[must_use]
    pub fn native_registration_invocation_facts(
        self,
        words: crate::InvocationWords<'_>,
    ) -> Option<crate::InvocationFacts> {
        self.registry.native_registration_invocation_facts(words)
    }

    /// [`crate::CommandRegistry::native_registration_operand_prefix`] under this view.
    #[must_use]
    pub fn native_registration_operand_prefix(
        self,
        identity: &str,
        dialect: tcl_native_model::InvocationDialect,
    ) -> Option<&'static [&'static str]> {
        self.registry
            .native_registration_operand_prefix(identity, dialect)
    }

    /// [`crate::CommandRegistry::native_registration_source_descriptor`] under this view.
    #[must_use]
    pub fn native_registration_source_descriptor(
        self,
        identity: &str,
        dialect: tcl_native_model::InvocationDialect,
        realm: tcl_dialect::model::InvocationRealm,
    ) -> Option<&'static CommandSpec> {
        self.registry
            .native_registration_source_descriptor(identity, dialect, realm)
    }

    /// [`crate::CommandRegistry::native_registration_success_facts`] under this view.
    #[must_use]
    pub fn native_registration_success_facts(
        self,
        words: crate::InvocationWords<'_>,
    ) -> Option<crate::InvocationFacts> {
        self.registry.native_registration_success_facts(words)
    }

    /// [`crate::CommandRegistry::numbers`] under this view.
    #[must_use]
    pub fn numbers(self) -> tcl_dialect::NumberSyntax {
        self.registry.numbers()
    }

    /// [`crate::CommandRegistry::object_class`] under this view.
    #[must_use]
    pub fn object_class(self, class_name: &str) -> Option<&'g crate::spec::ObjectClassSpec> {
        self.registry.object_class(class_name)
    }

    /// [`crate::CommandRegistry::octal_fold_policy`] under this view.
    #[must_use]
    pub fn octal_fold_policy(self) -> Option<bool> {
        self.registry.octal_fold_policy()
    }

    /// [`crate::CommandRegistry::option_variable_scope`] under this view.
    #[must_use]
    pub fn option_variable_scope(
        self,
        name: &str,
        args: &[&str],
        index: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<crate::hover::VariableScope> {
        self.registry
            .option_variable_scope(name, args, index, dialect)
    }

    /// [`crate::CommandRegistry::own_surface_query`] under this view.
    #[must_use]
    pub fn own_surface_query(self) -> Option<SurfaceQuery<'g>> {
        self.registry.own_surface_query()
    }

    /// [`crate::CommandRegistry::pack_origin`] under this view.
    #[must_use]
    pub fn pack_origin(self, spec: &CommandSpec) -> Option<&'g crate::pack_origin::PackOrigin> {
        self.registry.pack_origin(spec)
    }

    /// [`crate::CommandRegistry::plain_body_arg_indices`] under this view.
    #[must_use]
    pub fn plain_body_arg_indices(self, name: &str, args: &[&str]) -> Vec<usize> {
        self.registry.plain_body_arg_indices(name, args)
    }

    /// [`crate::CommandRegistry::possible_pattern_argument_indices_words`] under this view.
    #[must_use]
    pub fn possible_pattern_argument_indices_words(
        self,
        name: &str,
        arguments: InvocationArguments<'_>,
    ) -> Option<Vec<usize>> {
        self.registry
            .possible_pattern_argument_indices_words(name, arguments)
    }

    /// [`crate::CommandRegistry::profile`] under this view.
    #[must_use]
    pub fn profile(self) -> Option<&'static tcl_dialect::DialectProfile> {
        self.registry.profile()
    }

    /// [`crate::CommandRegistry::property_accessor_methods`] under this view.
    #[must_use]
    pub fn property_accessor_methods(self) -> Vec<&'static str> {
        self.registry.property_accessor_methods()
    }

    /// [`crate::CommandRegistry::release_arity`] under this view.
    #[must_use]
    pub fn release_arity(self, spec: &CommandSpec) -> Arity {
        self.registry.release_arity(spec)
    }

    /// [`crate::CommandRegistry::resolve_call`] under this view.
    #[must_use]
    pub fn resolve_call(
        self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'g>>,
    ) -> Option<ResolvedCall<'g>> {
        self.registry.resolve_call(name, args, dialect)
    }

    /// [`crate::CommandRegistry::resolve_instance_invocation`] under this view.
    #[must_use]
    pub fn resolve_instance_invocation<'w>(
        self,
        class_name: &str,
        receiver: &'w str,
        args: &'w [&'w str],
        dialect: Option<SurfaceQuery<'w>>,
    ) -> Option<ResolvedInvocation<'g, 'w>> {
        self.registry
            .resolve_instance_invocation(class_name, receiver, args, dialect)
    }

    /// [`crate::CommandRegistry::resolve_invocation`] under this view.
    #[must_use]
    pub fn resolve_invocation<'w>(
        self,
        name: &'w str,
        args: &'w [&'w str],
        dialect: Option<SurfaceQuery<'w>>,
    ) -> Option<ResolvedInvocation<'g, 'w>>
    where
        'g: 'w,
    {
        self.registry.resolve_invocation(name, args, dialect)
    }

    /// [`crate::CommandRegistry::resolve_option_terminator`] under this view.
    #[must_use]
    pub fn resolve_option_terminator(
        self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<ResolvedTerminator> {
        self.registry.resolve_option_terminator(name, args, dialect)
    }

    /// [`crate::CommandRegistry::resolve_structured_instance_invocation`] under this view.
    #[must_use]
    pub fn resolve_structured_instance_invocation<'w>(
        self,
        class_name: &str,
        words: InvocationWords<'w>,
        dialect: Option<SurfaceQuery<'w>>,
    ) -> Option<ResolvedInvocation<'g, 'w>> {
        self.registry
            .resolve_structured_instance_invocation(class_name, words, dialect)
    }

    /// [`crate::CommandRegistry::resolve_structured_invocation`] under this view.
    #[must_use]
    pub fn resolve_structured_invocation<'w>(
        self,
        words: InvocationWords<'w>,
        dialect: Option<SurfaceQuery<'w>>,
    ) -> StructuredInvocationResolution<'g, 'w> {
        self.registry.resolve_structured_invocation(words, dialect)
    }

    /// [`crate::CommandRegistry::return_completion`] under this view.
    #[must_use]
    pub fn return_completion(self, args: InvocationArguments<'_>) -> ReturnDecoding {
        self.registry.return_completion(args)
    }

    /// [`crate::CommandRegistry::runtime_version`] under this view.
    #[must_use]
    pub fn runtime_version(self) -> Option<tcl_dialect::TclVersion> {
        self.registry.runtime_version()
    }

    /// [`crate::CommandRegistry::script_timing`] under this view.
    #[must_use]
    pub fn script_timing(
        self,
        name: &str,
        args: &[&str],
        index: usize,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<crate::hover::ScriptTiming> {
        self.registry.script_timing(name, args, index, dialect)
    }

    /// [`crate::CommandRegistry::selected_math_function_spec`] under this view.
    #[must_use]
    pub fn selected_math_function_spec(
        self,
        identity: &str,
        dispatch: NativeMathFunctionDispatch,
    ) -> Option<&'g CommandSpec> {
        self.registry
            .selected_math_function_spec(identity, dispatch)
    }

    /// [`crate::CommandRegistry::snapshot`] under this view.
    #[must_use]
    pub fn snapshot(self) -> RegistrySnapshot {
        self.registry.snapshot()
    }

    /// [`crate::CommandRegistry::special_var_in_dialect`] under this view.
    #[must_use]
    pub fn special_var_in_dialect(
        self,
        name: &str,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<&'static crate::special_vars::SpecialVarSpec> {
        self.registry.special_var_in_dialect(name, dialect)
    }

    /// [`crate::CommandRegistry::special_vars_for_dialect`] under this view.
    pub fn special_vars_for_dialect<'a>(
        self,
        dialect: Option<SurfaceQuery<'a>>,
    ) -> impl Iterator<Item = &'static crate::special_vars::SpecialVarSpec> + 'a
    where
        'g: 'a,
    {
        self.registry.special_vars_for_dialect(dialect)
    }

    /// [`crate::CommandRegistry::startup_existence`] under this view.
    #[must_use]
    pub fn startup_existence(
        self,
        name: &str,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> crate::special_vars::StartupExistence {
        self.registry.startup_existence(name, dialect)
    }

    /// [`crate::CommandRegistry::subcommands_with_trait`] under this view.
    #[must_use]
    pub fn subcommands_with_trait(self, command: &str, t: Traits) -> Vec<&'g str> {
        self.registry.subcommands_with_trait(command, t)
    }

    /// [`crate::CommandRegistry::substitutions_performed`] under this view.
    #[must_use]
    pub fn substitutions_performed(
        self,
        name: &str,
        args: &[&str],
    ) -> Option<crate::substitution::SubstitutionKinds> {
        self.registry.substitutions_performed(name, args)
    }

    /// [`crate::CommandRegistry::uniform_manufacturer_names_instance_at`] under this view.
    #[must_use]
    pub fn uniform_manufacturer_names_instance_at(self, word: &str) -> Option<usize> {
        self.registry.uniform_manufacturer_names_instance_at(word)
    }

    /// [`crate::CommandRegistry::variable_read_projection`] under this view.
    #[must_use]
    pub fn variable_read_projection(self, words: InvocationWords<'_>) -> VariableReadProjection {
        self.registry.variable_read_projection(words)
    }

    /// [`crate::CommandRegistry::variable_read_projection_in_resolved_context`] under this view.
    #[must_use]
    pub fn variable_read_projection_in_resolved_context(
        self,
        context: &crate::model::ResolvedContext,
        words: InvocationWords<'_>,
        realm: tcl_dialect::model::InvocationRealm,
    ) -> VariableReadProjection {
        self.registry
            .variable_read_projection_in_resolved_context(context, words, realm)
    }

    /// [`crate::CommandRegistry::variable_write_projection`] under this view.
    #[must_use]
    pub fn variable_write_projection(self, words: InvocationWords<'_>) -> VariableWriteProjection {
        self.registry.variable_write_projection(words)
    }

    /// [`crate::CommandRegistry::variable_write_projection_for_source_words`] under this view.
    #[must_use]
    pub fn variable_write_projection_for_source_words(
        self,
        words: InvocationWords<'_>,
    ) -> VariableWriteProjection {
        self.registry
            .variable_write_projection_for_source_words(words)
    }

    /// [`crate::CommandRegistry::variable_write_projection_in_resolved_context`] under this view.
    #[must_use]
    pub fn variable_write_projection_in_resolved_context(
        self,
        context: &crate::model::ResolvedContext,
        words: InvocationWords<'_>,
        realm: tcl_dialect::model::InvocationRealm,
    ) -> VariableWriteProjection {
        self.registry
            .variable_write_projection_in_resolved_context(context, words, realm)
    }

    /// [`crate::CommandRegistry::generation`] under this view.
    #[must_use]
    pub fn generation(self) -> u64 {
        self.registry.generation()
    }

    /// [`crate::CommandRegistry::native_compilation_for_original_registration`] under this view.
    #[must_use]
    pub fn native_compilation_for_original_registration(
        self,
        identity: &str,
        words: &NativeCompilerWords<'_>,
        operand_from: usize,
        dialect: tcl_native_model::InvocationDialect,
    ) -> Option<crate::native_compilation::NativeCompilationSpec> {
        self.registry.native_compilation_for_original_registration(
            identity,
            words,
            operand_from,
            dialect,
        )
    }

    /// [`crate::CommandRegistry::overlay_generation`] under this view.
    #[must_use]
    pub fn overlay_generation(self) -> Option<u64> {
        self.registry.overlay_generation()
    }

    /// A registry for `profile`'s selection over the same commands, which
    /// the caller views with [`crate::CommandRegistry::facts`].
    #[must_use]
    pub fn project_for_profile(self, profile: &'static DialectProfile) -> crate::CommandRegistry {
        self.registry.project_for_profile(profile)
    }

    /// [`crate::CommandRegistry::manufacturer_method_for_descriptor`]: a
    /// fact of `spec` alone, the same under every view.
    #[must_use]
    pub fn manufacturer_method_for_descriptor(
        spec: &CommandSpec,
        word: &str,
    ) -> Option<&'static crate::definer::ManufacturerMethod> {
        crate::CommandRegistry::manufacturer_method_for_descriptor(spec, word)
    }

    /// [`crate::CommandRegistry::variable_write_projection_for_selected_source`]:
    /// a fact of the resolved invocation alone, the same under every view.
    #[must_use]
    pub fn variable_write_projection_for_selected_source(
        invocation: &ResolvedInvocation<'_, '_>,
    ) -> VariableWriteProjection {
        crate::CommandRegistry::variable_write_projection_for_selected_source(invocation)
    }

    /// [`crate::CommandRegistry::spec_may_have_arg_role`]: a fact of `spec`
    /// alone, the same under every view.
    #[must_use]
    pub fn spec_may_have_arg_role(spec: &CommandSpec, role: ArgRole) -> bool {
        crate::CommandRegistry::spec_may_have_arg_role(spec, role)
    }

    /// [`crate::CommandRegistry::authored_document_member_descriptor`] under this view.
    #[must_use]
    pub fn authored_document_member_descriptor(
        self,
        current: &DefinitionBodyGrammar,
        keyword: &str,
    ) -> Option<&'static CommandSpec> {
        self.registry
            .authored_document_member_descriptor(current, keyword)
    }

    /// [`crate::CommandRegistry::command_names_in_any_dialect`] under this view.
    pub fn command_names_in_any_dialect(self) -> impl Iterator<Item = &'static str> {
        self.registry.command_names_in_any_dialect()
    }

    /// [`crate::CommandRegistry::command_names_in_any_dialect_where`] under
    /// this view.
    pub fn command_names_in_any_dialect_where(
        self,
        keep: impl Fn(&str) -> bool,
    ) -> impl Iterator<Item = &'static str> {
        self.registry.command_names_in_any_dialect_where(keep)
    }

    /// [`crate::CommandRegistry::control_arm_semantics`] under this view.
    #[must_use]
    pub fn control_arm_semantics(
        self,
        name: &str,
        args: &[&str],
        body_index: usize,
    ) -> Option<ControlArmSemantics> {
        self.registry.control_arm_semantics(name, args, body_index)
    }

    /// [`crate::CommandRegistry::control_invocation_valid`] under this view.
    #[must_use]
    pub fn control_invocation_valid(
        self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<bool> {
        self.registry.control_invocation_valid(name, args, dialect)
    }

    /// [`crate::CommandRegistry::event_handler_priority`] under this view.
    #[must_use]
    pub fn event_handler_priority(self, name: &str) -> Option<EventHandlerPriority> {
        self.registry.event_handler_priority(name)
    }

    /// [`crate::CommandRegistry::instance_method_providers_for_descriptor_in_context`] under this view.
    pub fn instance_method_providers_for_descriptor_in_context(
        self,
        class_spec: &CommandSpec,
        context: &crate::model::ContextRegistry,
    ) -> Result<Vec<(&'static CommandSpec, &'static SubCommand)>, InstanceMethodContextUnavailable>
    {
        self.registry
            .instance_method_providers_for_descriptor_in_context(class_spec, context)
    }

    /// [`crate::CommandRegistry::instance_method_selection_for_descriptor_in_context`] under this view.
    pub fn instance_method_selection_for_descriptor_in_context(
        self,
        class_spec: &CommandSpec,
        method: &str,
        context: &crate::model::ContextRegistry,
    ) -> Result<crate::abbrev::KeywordMatch<'static>, InstanceMethodContextUnavailable> {
        self.registry
            .instance_method_selection_for_descriptor_in_context(class_spec, method, context)
    }

    /// [`crate::CommandRegistry::invocation_completion`] under this view.
    #[must_use]
    pub fn invocation_completion(
        self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> InvocationCompletion {
        self.registry.invocation_completion(name, args, dialect)
    }

    /// [`crate::CommandRegistry::invocation_completion_words`] under this view.
    #[must_use]
    pub fn invocation_completion_words(
        self,
        name: &str,
        args: InvocationArguments<'_>,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> InvocationCompletion {
        self.registry
            .invocation_completion_words(name, args, dialect)
    }

    /// [`crate::CommandRegistry::irules_events_for_call`] under this view.
    #[must_use]
    pub fn irules_events_for_call<'a>(
        self,
        command: &str,
        args: &[&str],
        events: &'a crate::events::EventRegistry,
        profiles: &crate::profiles::ProfileRegistry,
    ) -> Vec<&'a str> {
        self.registry
            .irules_events_for_call(command, args, events, profiles)
    }

    /// [`crate::CommandRegistry::irules_top_level_declaration`] under this view.
    #[must_use]
    pub fn irules_top_level_declaration(
        self,
        name: &str,
        arguments: crate::events::IrulesDeclarationArguments<'_>,
        events: &crate::events::EventRegistry,
    ) -> Option<crate::events::IrulesTopLevelDeclaration> {
        self.registry
            .irules_top_level_declaration(name, arguments, events)
    }

    /// [`crate::CommandRegistry::is_irules_call_legal_in_event`] under this view.
    #[must_use]
    pub fn is_irules_call_legal_in_event(
        self,
        command: &str,
        args: &[&str],
        event: &str,
        events: &crate::events::EventRegistry,
        profiles: &crate::profiles::ProfileRegistry,
    ) -> bool {
        self.registry
            .is_irules_call_legal_in_event(command, args, event, events, profiles)
    }

    /// [`crate::CommandRegistry::is_unsafe`] under this view.
    #[must_use]
    pub fn is_unsafe(self, name: &str) -> bool {
        self.registry.is_unsafe(name)
    }

    /// [`crate::CommandRegistry::nominal_source_command_name_hazards`] under this view.
    #[must_use]
    pub fn nominal_source_command_name_hazards(
        self,
        words: crate::InvocationWords<'_>,
    ) -> Vec<NominalSourceCommandNameHazard> {
        self.registry.nominal_source_command_name_hazards(words)
    }

    /// [`crate::CommandRegistry::procedure_definition_words`] under this view.
    #[must_use]
    pub fn procedure_definition_words(self, head: &str, args: &[&str]) -> Option<ProcedureWords> {
        self.registry.procedure_definition_words(head, args)
    }

    /// [`crate::CommandRegistry::read_irules_event_declaration`] under this view.
    #[must_use]
    pub fn read_irules_event_declaration(
        self,
        arguments: crate::events::IrulesDeclarationArguments<'_>,
    ) -> Option<Result<crate::events::IrulesTopLevelDeclaration, usize>> {
        self.registry.read_irules_event_declaration(arguments)
    }

    /// [`crate::CommandRegistry::resolve_structured_instance_invocation_for_descriptor_in_context`] under this view.
    pub fn resolve_structured_instance_invocation_for_descriptor_in_context<'w>(
        self,
        class_spec: &'g CommandSpec,
        words: InvocationWords<'w>,
        context: &'w crate::model::ContextRegistry,
    ) -> Result<Option<ResolvedInvocation<'g, 'w>>, InstanceMethodContextUnavailable> {
        self.registry
            .resolve_structured_instance_invocation_for_descriptor_in_context(
                class_spec, words, context,
            )
    }

    /// [`crate::CommandRegistry::source_descriptor_availability`] under this view.
    #[must_use]
    pub fn source_descriptor_availability<'q>(
        self,
        spec: &CommandSpec,
        query: Option<SurfaceQuery<'q>>,
    ) -> crate::resolved_invocation::InvocationAvailability<'q> {
        self.registry.source_descriptor_availability(spec, query)
    }

    /// [`crate::CommandRegistry::arg_role_assignments_words`] under this view.
    #[must_use]
    pub fn arg_role_assignments_words(
        self,
        name: &str,
        args: InvocationArguments<'_>,
        wanted: &[ArgRole],
    ) -> Option<Vec<(usize, ArgRole)>> {
        self.registry.arg_role_assignments_words(name, args, wanted)
    }

    /// [`crate::CommandRegistry::authored_document_member_grammar`] under this view.
    #[must_use]
    pub fn authored_document_member_grammar(
        self,
        current: &DefinitionBodyGrammar,
        keyword: &str,
    ) -> Option<&'static DefinitionBodyGrammar> {
        self.registry
            .authored_document_member_grammar(current, keyword)
    }

    /// [`crate::CommandRegistry::data_collection_operation`] under this view.
    #[must_use]
    pub fn data_collection_operation(self, name: &str) -> Option<DataCollectionOperation> {
        self.registry.data_collection_operation(name)
    }

    /// [`crate::CommandRegistry::declares_command_at_rooted_key`] under this view.
    #[must_use]
    pub fn declares_command_at_rooted_key(self, key: &str) -> bool {
        self.registry.declares_command_at_rooted_key(key)
    }

    /// [`crate::CommandRegistry::document_grammar`] under this view.
    #[must_use]
    pub fn document_grammar(self) -> Option<&'static DefinitionBodyGrammar> {
        self.registry.document_grammar()
    }

    /// [`crate::CommandRegistry::facts`] under this view.
    #[must_use]
    pub fn facts(self) -> FactView<'g> {
        self.registry.facts()
    }

    /// [`crate::CommandRegistry::instance_method_at`] under this view.
    #[must_use]
    pub fn instance_method_at(
        self,
        class_name: &str,
        method: &str,
        package_version: Option<&str>,
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<&'g crate::spec::SubCommand> {
        self.registry
            .instance_method_at(class_name, method, package_version, dialect)
    }

    /// [`crate::CommandRegistry::irules_event_declaration`] under this view.
    #[must_use]
    pub fn irules_event_declaration(
        self,
        arguments: crate::events::IrulesDeclarationArguments<'_>,
        events: &crate::events::EventRegistry,
    ) -> Option<crate::events::IrulesTopLevelDeclaration> {
        self.registry.irules_event_declaration(arguments, events)
    }

    /// [`crate::CommandRegistry::irules_event_declaration_slot`] under this view.
    #[must_use]
    pub fn irules_event_declaration_slot(
        self,
        spec: &CommandSpec,
        written: &[Option<&str>],
        active: usize,
        package_version: Option<&str>,
    ) -> Option<crate::events::IrulesDeclarationSlot> {
        self.registry
            .irules_event_declaration_slot(spec, written, active, package_version)
    }

    /// [`crate::CommandRegistry::math_function_names`] under this view.
    #[must_use]
    pub fn math_function_names(self, profile: &'static DialectProfile) -> Vec<&'g str> {
        self.registry.math_function_names(profile)
    }

    /// [`crate::CommandRegistry::is_destructive_object_method`] under this view.
    #[must_use]
    pub fn is_destructive_object_method(self, word: &str) -> bool {
        self.registry.is_destructive_object_method(word)
    }

    /// [`crate::CommandRegistry::outer_definition_body_grammar`] under this view.
    #[must_use]
    pub fn outer_definition_body_grammar(
        self,
        command: &str,
        args: &[&str],
    ) -> Option<&'static DefinitionBodyGrammar> {
        self.registry.outer_definition_body_grammar(command, args)
    }

    /// [`crate::CommandRegistry::pattern_args_words`] under this view.
    #[must_use]
    pub fn pattern_args_words(
        self,
        name: &str,
        args: InvocationArguments<'_>,
    ) -> Vec<crate::patterns::PatternArg> {
        self.registry.pattern_args_words(name, args)
    }

    /// [`crate::CommandRegistry::reference_bodies`] under this view.
    pub fn reference_bodies(self) -> impl Iterator<Item = (&'static CommandSpec, &'g str)> {
        self.registry.reference_bodies()
    }

    /// [`crate::CommandRegistry::try_control_invocation`] under this view.
    #[must_use]
    pub fn try_control_invocation(
        self,
        name: &str,
        args: &[&str],
        dialect: Option<SurfaceQuery<'_>>,
    ) -> Option<TryControlInvocation> {
        self.registry.try_control_invocation(name, args, dialect)
    }

    /// [`crate::CommandRegistry::instance_method_providers_for_descriptor_at`] under this view.
    #[must_use]
    pub fn instance_method_providers_for_descriptor_at<'v>(
        self,
        class_spec: &CommandSpec,
        dialect: Option<SurfaceQuery<'_>>,
        provider_floor: impl FnMut(&CommandSpec) -> Option<Option<&'v str>>,
    ) -> Vec<(&'static CommandSpec, &'static SubCommand)> {
        self.registry.instance_method_providers_for_descriptor_at(
            class_spec,
            dialect,
            provider_floor,
        )
    }

    /// [`crate::CommandRegistry::is_ambient_package`] under this view.
    #[must_use]
    pub fn is_ambient_package(self, package: &str) -> bool {
        self.registry.is_ambient_package(package)
    }

    /// [`crate::CommandRegistry::remote_method_commands`] under this view.
    #[must_use]
    pub fn remote_method_commands(self) -> Vec<&'static str> {
        self.registry.remote_method_commands()
    }

    /// [`crate::CommandRegistry::is_xc_never_translatable`] under this view.
    #[must_use]
    pub fn is_xc_never_translatable(self, name: &str) -> bool {
        self.registry.is_xc_never_translatable(name)
    }

    /// [`crate::CommandRegistry::is_xc_translatable_override`] under this view.
    #[must_use]
    pub fn is_xc_translatable_override(self, name: &str) -> bool {
        self.registry.is_xc_translatable_override(name)
    }
}

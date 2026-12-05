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

//! Source correspondence for analysis data without an execution licence.

use super::{Arc, BodyProofScope, ModuleCommandBindings, Script, SourceInvocationBinding};
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::command_binding::ir_facts::ModuleBinding;
use crate::registry_invocation::{OwnedInvocationMetadataContext, RegistryInvocationShape};
use tcl_names::origin::SourceOriginId;
use tcl_registry::facts::FactView;
use tcl_registry::world_effect::{CallbackKinds, WorldStateDomain};

#[derive(Debug, Clone, PartialEq, Eq)]
struct OriginalRegistryDependency {
    offset: u32,
    namespace: tcl_names::namespace::SourceNamespaceKey,
    dialect: tcl_native_model::InvocationDialect,
    realm: tcl_dialect::model::InvocationRealm,
    targets: Vec<super::SourceCommandTarget>,
    shapes: Vec<RegistryInvocationShape>,
    native_source_uncertainty: Option<(bool, bool, bool, bool)>,
    native_observers: Option<Arc<super::command_observers::SourceCommandObservers>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum AnalyticalCommandDependency {
    Positioned(OriginalRegistryDependency),
    NativeSchema(NativeSourceSchemaDependency),
    AuthoredSchema(AuthoredSourceSchemaDependency),
}
impl AnalyticalCommandDependency {
    fn offset(&self) -> u32 {
        match self {
            Self::Positioned(value) => value.offset,
            Self::NativeSchema(value) => value.offset,
            Self::AuthoredSchema(value) => value.offset,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NativeSourceSchemaDependency {
    offset: u32,
    command: String,
    dialect: tcl_native_model::InvocationDialect,
    arguments: Vec<crate::registry_invocation::EffectiveInvocationWord>,
    origins: Vec<crate::registry_invocation::InvocationWordOrigin>,
    roles: Vec<(usize, tcl_registry::ArgRole)>,
    namespace: Option<tcl_core_types::ByteNamespacePath>,
    path: Option<Vec<tcl_core_types::ByteNamespacePath>>,
    obligations: Vec<super::SourceCommandTransitionObligation>,
    uncertain_operations: Vec<Vec<(tcl_lexer::Span, Arc<[u8]>)>>,
    observers: Arc<super::command_observers::SourceCommandObservers>,
    source_step_observed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AuthoredSourceSchemaDependency {
    offset: u32,
    namespace: tcl_names::namespace::SourceNamespaceKey,
    dialect: tcl_native_model::InvocationDialect,
    realm: tcl_dialect::model::InvocationRealm,
    targets: Vec<super::SourceCommandTarget>,
    command: String,
    roles: Vec<(usize, tcl_registry::ArgRole)>,
    original: Vec<(tcl_lexer::Span, Arc<[u8]>)>,
    observers: Arc<super::command_observers::SourceCommandObservers>,
    source_step_observed: bool,
}

#[derive(Clone, Copy)]
enum ReadonlySourceBodyKind {
    Native,
    Authored,
}

#[derive(Clone, Copy)]
struct ReadonlySourceBody<'a> {
    module: &'a crate::command_binding::ir::Module,
    id: crate::command_binding::ir::ProcedureId,
    kind: ReadonlySourceBodyKind,
}

/// A private comparison value; its rewritten carriers never leave this owner.
#[derive(Debug, Clone)]
pub struct AnalyticalBodyCorrespondence {
    pub body: Script,
    pub relocation: crate::var_resolve::VariableProofRelocation,
    // Authentic carriers stay separate from the closed comparison projection.
    original_body: Script,
    original_body_offset: u32,
    dependencies: Vec<AnalyticalCommandDependency>,
    purpose: CorrespondencePurpose,
}

impl AnalyticalBodyCorrespondence {
    #[must_use]
    pub fn semantic_source_bodies(&self, target: &Self) -> Option<(Script, Script, i64)> {
        if self != target {
            return None;
        }
        self.relocation.inverse()?;
        target.relocation.inverse()?;
        let mut original = self.original_body.clone();
        let mut target_body = target.original_body.clone();
        tcl_ir::rebase::rebase_script(&mut original, i64::from(self.original_body_offset));
        tcl_ir::rebase::rebase_script(&mut target_body, i64::from(target.original_body_offset));
        Some((
            original,
            target_body,
            i64::from(target.original_body_offset) - i64::from(self.original_body_offset),
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CorrespondencePurpose {
    Logical,
    AuthoredSource {
        entry: super::SourceAnalysisEntry,
        config: tcl_lexer::LexerConfig,
    },
    NativeSource {
        input: tcl_model::input::ResolvedAnalysisInput,
        entry: super::SourceAnalysisEntry,
    },
}

impl PartialEq for AnalyticalBodyCorrespondence {
    fn eq(&self, other: &Self) -> bool {
        self.purpose == other.purpose
            && self.body == other.body
            && self.dependencies == other.dependencies
    }
}

impl ModuleCommandBindings {
    #[must_use]
    pub fn prepare_analytical_body_correspondence(
        &self,
        body: &Script,
        scope: BodyProofScope<'_>,
        registry: FactView<'_>,
    ) -> Option<AnalyticalBodyCorrespondence> {
        let OwnedInvocationMetadataContext::SuppliedSource(input) = &self.baseline.metadata_context
        else {
            return None;
        };
        let OwnedInvocationMetadataContext::SuppliedSource(request) = scope.metadata.retain()
        else {
            return None;
        };
        if request.as_ref() != input.as_ref() && request.as_ref() != &input.for_nested_source() {
            return None;
        }
        if self.baseline.logical_source_input.as_ref() != Some(input.as_ref())
            || self.baseline.vendor_source_input.is_some()
            || self.baseline.registry_snapshot.as_ref() != Some(&registry.snapshot().semantic_key())
            || scope.config.nested().normalized() != request.lexer_config().nested().normalized()
        {
            return None;
        }
        let source = body.executed_source.as_ref()?;
        if source.try_text().ok()? != scope.body_source
            || !matches!(source.origin.kind(), tcl_names::origin::SourceOriginKind::Authored(image) if image.bytes() == scope.source.as_bytes())
            || self.current_source_origin.as_ref() != Some(&source.origin)
        {
            return None;
        }
        let start = usize::try_from(scope.executable_body_offset).ok()?;
        let end = start.checked_add(scope.body_source.len())?;
        if scope.source.get(start..end) != Some(scope.body_source) {
            return None;
        }
        let mut projection = body.clone();
        let mut relocation = crate::var_resolve::VariableProofRelocation::default();
        let mut dependencies = std::collections::BTreeMap::new();
        let mut valid = collect_analytical_projection_dependencies(
            &mut projection,
            scope,
            self,
            registry,
            &mut dependencies,
            &mut relocation,
        );
        if !valid || relocation.activations.len() > 1 || relocation.inverse().is_none() {
            return None;
        }
        let prefix = usize::try_from(
            scope
                .executable_body_offset
                .checked_sub(scope.original_body_offset)?,
        )
        .ok()?;
        let mut text = " ".repeat(prefix);
        text.push_str(scope.body_source);
        let origin = Arc::new(SourceOriginId::authored(&Arc::from(text)));
        relocation.source_origins.insert(
            Arc::new(SourceOriginId::authored(&Arc::from(scope.source))),
            Arc::clone(&origin),
        );
        crate::command_binding::ir::for_each_script_mut(&mut projection, &mut |script| {
            valid &=
                super::body_template::normalize_script_source(script, scope, &origin).is_some();
            for site in script.command_binding_sites.iter_mut() {
                site.variable_frame = site
                    .variable_frame
                    .as_ref()
                    .map(|frame| relocation.frame(frame));
                site.variable_context = site
                    .variable_context
                    .as_ref()
                    .map(|context| Arc::new(context.relocated(&relocation)));
                if let Some(tokens) = &mut site.source_tokens {
                    normalize_analysis_tokens(tokens, scope, &origin, &relocation);
                }
            }
            for statement in &mut script.statements {
                if let Some(tokens) = statement.tokens_mut() {
                    normalize_analysis_tokens(tokens, scope, &origin, &relocation);
                }
            }
        });
        valid.then(|| AnalyticalBodyCorrespondence {
            original_body: body.clone(),
            original_body_offset: scope.original_body_offset,
            body: projection,
            relocation,
            dependencies: dependencies.into_values().collect(),
            purpose: CorrespondencePurpose::Logical,
        })
    }
    #[must_use]
    pub fn prepare_native_source_body_correspondence(
        &self,
        body: &Script,
        scope: BodyProofScope<'_>,
        module: &crate::command_binding::ir::Module,
        id: crate::command_binding::ir::ProcedureId,
        registry: FactView<'_>,
    ) -> Option<AnalyticalBodyCorrespondence> {
        let input = module.source_metadata_input.as_ref()?;
        let card = module
            .facts
            .original_native_declaration_body_units
            .get(&id)?;
        let procedure = module.body_units.get(&id)?;
        let request = scope.metadata.retain();
        let OwnedInvocationMetadataContext::SuppliedSource(request) = request else {
            return None;
        };
        if !module.procedure_ids.owns(id)
            || !card.matches_procedure(module, procedure)
            || scope.source != module.source.try_text().ok()?
            || scope.body_source != card.body_text()?
            || scope.original_body_offset != procedure.span.start()
            || scope.executable_body_offset != procedure.body_offset
            || request.as_ref() != input && request.as_ref() != &input.for_nested_source()
            || self.baseline.metadata_context.source_analysis_input() != Some(input)
            || self.baseline.logical_source_input.is_some()
            || self.baseline.vendor_source_input.is_some()
            || self.baseline.native_entry.is_some()
            || self.baseline.registry_snapshot.as_ref() != Some(&registry.snapshot().semantic_key())
            || scope.config.nested().normalized() != request.lexer_config().nested().normalized()
            || body.executed_source.is_some()
            || body.facts.native_compilation_admission.is_some()
        {
            return None;
        }
        let mut current = procedure.body.clone();
        tcl_ir::rebase::rebase_script(&mut current, -i64::from(scope.original_body_offset));
        if &current != body {
            return None;
        }
        self.prepare_readonly_source_body_projection(
            body,
            scope,
            ReadonlySourceBody {
                module,
                id,
                kind: ReadonlySourceBodyKind::Native,
            },
            registry,
            CorrespondencePurpose::NativeSource {
                input: input.clone(),
                entry: module.source_entry().clone(),
            },
        )
    }

    #[must_use]
    pub fn prepare_authored_source_body_correspondence(
        &self,
        body: &Script,
        scope: BodyProofScope<'_>,
        module: &crate::command_binding::ir::Module,
        id: crate::command_binding::ir::ProcedureId,
        registry: FactView<'_>,
    ) -> Option<AnalyticalBodyCorrespondence> {
        let card = module
            .facts
            .original_authored_declaration_body_units
            .get(&id)?;
        let procedure = module.body_units.get(&id)?;
        let retained = module.facts.retained_source_bindings.as_ref()?;
        retained.positioned_for_module(module, registry)?;
        if !module.procedure_ids.owns(id)
            || !card.matches_procedure(module, procedure)
            || !retained.matches_original_procedure_summary(id, procedure)
            || !self.baseline.metadata_context.is_standalone()
            || !scope.metadata.retain().is_standalone()
            || !module.source_entry().metadata_context.is_standalone()
            || module.source_metadata_input.is_some()
            || self.baseline.native_entry.is_some()
            || self.baseline.logical_source_input.is_some()
            || self.baseline.vendor_source_input.is_some()
            || self.baseline.hosted_execution_context.is_some()
            || self.baseline.unknown_entry
            || self.baseline.registry_snapshot.as_ref() != Some(&registry.snapshot().semantic_key())
            || self.current_source_origin.as_ref() != Some(&card.site().source)
            || scope.source != module.source.try_text().ok()?
            || Some(scope.body_source) != procedure.body_source.as_deref()
            || scope.original_body_offset != procedure.span.start()
            || scope.executable_body_offset != procedure.body_offset
            || scope.config != module.native_lexer_config().nested().normalized()
            || body.executed_source.is_some()
            || body.facts.native_compilation_admission.is_some()
        {
            return None;
        }
        let mut current = procedure.body.clone();
        tcl_ir::rebase::rebase_script(&mut current, -i64::from(scope.original_body_offset));
        if &current != body {
            return None;
        }
        self.prepare_readonly_source_body_projection(
            body,
            scope,
            ReadonlySourceBody {
                module,
                id,
                kind: ReadonlySourceBodyKind::Authored,
            },
            registry,
            CorrespondencePurpose::AuthoredSource {
                entry: module.source_entry().clone(),
                config: scope.config,
            },
        )
    }

    fn prepare_readonly_source_body_projection(
        &self,
        body: &Script,
        scope: BodyProofScope<'_>,
        owner: ReadonlySourceBody<'_>,
        registry: FactView<'_>,
        purpose: CorrespondencePurpose,
    ) -> Option<AnalyticalBodyCorrespondence> {
        let mut projection = body.clone();
        let mut relocation = crate::var_resolve::VariableProofRelocation::default();
        let mut dependencies = std::collections::BTreeMap::new();
        let mut valid = collect_readonly_projection_dependencies(
            &mut projection,
            scope,
            self,
            owner,
            registry,
            &mut dependencies,
            &mut relocation,
        );
        if !valid || relocation.activations.len() > 1 || relocation.inverse().is_none() {
            return None;
        }
        let prefix = usize::try_from(
            scope
                .executable_body_offset
                .checked_sub(scope.original_body_offset)?,
        )
        .ok()?;
        let mut text = " ".repeat(prefix);
        text.push_str(scope.body_source);
        let origin = Arc::new(SourceOriginId::authored(&Arc::from(text)));
        relocation.source_origins.insert(
            Arc::new(SourceOriginId::authored(&Arc::from(scope.source))),
            Arc::clone(&origin),
        );
        crate::command_binding::ir::for_each_script_mut(&mut projection, &mut |script| {
            valid &= script.executed_source.is_none()
                && script.facts.native_compilation_admission.is_none();
            for site in script.command_binding_sites.iter_mut() {
                site.variable_frame = site
                    .variable_frame
                    .as_ref()
                    .map(|frame| relocation.frame(frame));
                site.variable_context = site
                    .variable_context
                    .as_ref()
                    .map(|context| Arc::new(context.relocated(&relocation)));
                if let Some(tokens) = &mut site.source_tokens {
                    normalize_readonly_source_tokens(
                        tokens,
                        scope,
                        &origin,
                        &relocation,
                        owner.kind,
                    );
                }
            }
            for statement in &mut script.statements {
                if let Some(tokens) = statement.tokens_mut() {
                    normalize_readonly_source_tokens(
                        tokens,
                        scope,
                        &origin,
                        &relocation,
                        owner.kind,
                    );
                }
            }
        });
        valid.then(|| AnalyticalBodyCorrespondence {
            original_body: body.clone(),
            original_body_offset: scope.original_body_offset,
            body: projection,
            relocation,
            dependencies: dependencies.into_values().collect(),
            purpose,
        })
    }
}

fn collect_registry_dependencies(
    tokens: &crate::command_binding::ir::CommandTokens,
    scope: BodyProofScope<'_>,
    bindings: &ModuleCommandBindings,
    registry: FactView<'_>,
    dependencies: &mut std::collections::BTreeMap<u32, AnalyticalCommandDependency>,
    relocation: &mut crate::var_resolve::VariableProofRelocation,
) -> Option<()> {
    let mut original = tokens.clone();
    tcl_ir::rebase::rebase_command_tokens(&mut original, i64::from(scope.original_body_offset));
    let mut calls = vec![original.clone()];
    let children = crate::word_subst::checked_original_lifted_calls_with_metadata_context(
        &original,
        scope.config,
        registry,
        bindings
            .baseline
            .metadata_context
            .metadata_context(registry)?
            .context()?,
    )?;
    for child in children {
        calls.push(child.tokens?);
    }
    for (_, proof) in original.nested_bindings() {
        let (_, mut recorded) = proof.original_recorded_command()?;
        recorded.facts.source_binding = Some(proof.clone());
        calls.push(recorded);
    }
    for call in calls {
        let dependency = AnalyticalCommandDependency::Positioned(original_registry_dependency(
            &call, scope, bindings, registry,
        )?);
        let offset = dependency.offset();
        if dependencies
            .get(&offset)
            .is_some_and(|old| old != &dependency)
        {
            return None;
        }
        dependencies.insert(offset, dependency);
        super::body_template::collect_token_activations(relocation, &call);
        super::body_template::collect_body_offset(relocation, scope, offset);
    }
    Some(())
}

fn collect_analytical_projection_dependencies(
    projection: &mut Script,
    scope: BodyProofScope<'_>,
    bindings: &ModuleCommandBindings,
    registry: FactView<'_>,
    dependencies: &mut std::collections::BTreeMap<u32, AnalyticalCommandDependency>,
    relocation: &mut crate::var_resolve::VariableProofRelocation,
) -> bool {
    let mut valid = true;
    crate::command_binding::ir::for_each_script_mut(projection, &mut |script| {
        valid &= script.facts.implicit_math_invocations.is_empty()
            && script.facts.expression_preparations.is_empty()
            && script.facts.native_compilation_failure.is_none();
        for statement in &script.statements {
            let tokens = statement.tokens().or_else(|| {
                script
                    .command_binding_sites
                    .iter()
                    .find(|site| site.span.start() == statement.span().start())
                    .and_then(|site| site.source_tokens.as_deref())
            });
            let Some(tokens) = tokens else {
                valid = false;
                continue;
            };
            valid &= collect_registry_dependencies(
                tokens,
                scope,
                bindings,
                registry,
                dependencies,
                relocation,
            )
            .is_some();
        }
        for site in script.command_binding_sites.iter() {
            if let Some(tokens) = &site.source_tokens {
                valid &= collect_registry_dependencies(
                    tokens,
                    scope,
                    bindings,
                    registry,
                    dependencies,
                    relocation,
                )
                .is_some();
            } else {
                valid = false;
            }
            super::body_template::collect_body_offset(relocation, scope, site.span.start());
            if let Some(context) = &site.variable_context {
                super::body_template::collect_body_activation(relocation, context);
            }
        }
    });
    valid
}

fn collect_readonly_projection_dependencies(
    projection: &mut Script,
    scope: BodyProofScope<'_>,
    bindings: &ModuleCommandBindings,
    owner: ReadonlySourceBody<'_>,
    registry: FactView<'_>,
    dependencies: &mut std::collections::BTreeMap<u32, AnalyticalCommandDependency>,
    relocation: &mut crate::var_resolve::VariableProofRelocation,
) -> bool {
    let mut valid = true;
    crate::command_binding::ir::for_each_script_mut(projection, &mut |script| {
        valid &= script.facts.implicit_math_invocations.is_empty()
            && script.facts.expression_preparations.is_empty()
            && script.facts.native_compilation_failure.is_none();
        for statement in &script.statements {
            let tokens = statement.tokens().or_else(|| {
                script
                    .command_binding_sites
                    .iter()
                    .find(|site| site.span.start() == statement.span().start())
                    .and_then(|site| site.source_tokens.as_deref())
            });
            let Some(tokens) = tokens else {
                valid = false;
                continue;
            };
            valid &= collect_readonly_source_registry_dependencies(
                tokens,
                scope,
                bindings,
                owner,
                registry,
                dependencies,
                relocation,
            )
            .is_some();
        }
        for site in script.command_binding_sites.iter() {
            if let Some(tokens) = &site.source_tokens {
                valid &= collect_readonly_source_registry_dependencies(
                    tokens,
                    scope,
                    bindings,
                    owner,
                    registry,
                    dependencies,
                    relocation,
                )
                .is_some();
            } else {
                valid = false;
            }
            super::body_template::collect_body_offset(relocation, scope, site.span.start());
            if let Some(context) = &site.variable_context {
                super::body_template::collect_body_activation(relocation, context);
            }
        }
    });
    valid
}

fn supported_dependency_world_domain(domain: WorldStateDomain) -> bool {
    matches!(
        domain,
        WorldStateDomain::VariableStore
            | WorldStateDomain::VariableTraces
            | WorldStateDomain::InterpreterResult
            | WorldStateDomain::CompletionState
            | WorldStateDomain::LegacyExternal(
                tcl_registry::side_effects::SideEffectTarget::ChannelIo
                    | tcl_registry::side_effects::SideEffectTarget::FileIo
                    | tcl_registry::side_effects::SideEffectTarget::LogIo
            )
    )
}

fn original_registry_dependency(
    tokens: &crate::command_binding::ir::CommandTokens,
    scope: BodyProofScope<'_>,
    bindings: &ModuleCommandBindings,
    registry: FactView<'_>,
) -> Option<OriginalRegistryDependency> {
    let proof = tokens.source_binding()?;
    let site = proof.invocation_site()?;
    let end =
        u64::from(scope.executable_body_offset) + u64::try_from(scope.body_source.len()).ok()?;
    if !matches!(site.source.kind(), tcl_names::origin::SourceOriginKind::Authored(image) if image.bytes() == scope.source.as_bytes())
        || site.offset < scope.executable_body_offset
        || end <= u64::from(site.offset)
    {
        return None;
    }
    if !analysis_carriers_supported(proof)
        || tokens.facts.evaluated_body.is_some()
        || tokens.synthetic.is_some()
    {
        return None;
    }
    let metadata = proof
        .original_invocation_metadata_for_owner(
            tokens,
            &bindings.baseline.metadata_context,
            registry,
        )
        .ok()??;
    let advice = proof.original_conditional_operand_layout_advice(tokens, registry)?;
    if !advice.closed_logical_source_lookup()
        || advice.has_opaque_handler_alternatives()
        || advice.snapshot.state.baseline.as_ref() != bindings.baseline.as_ref()
        || !advice.snapshot.state.command_observers.is_quiet()
        || advice.snapshot.state.source_step_observed()
        || advice.targets().iter().any(|target| {
            !target.registry_backed
                || !target.prepended.is_empty()
                || target.implementation_allocation.is_some()
                || target
                    .identity
                    .as_ref()
                    .is_some_and(|identity| identity.allocation.is_some())
        })
    {
        return None;
    }
    let mut assistance =
        crate::registry_invocation::original_registry_invocation_assistance_with_metadata_context(
            registry,
            Some(metadata),
            tokens,
        )?;
    assistance.unanimous_command_words()?;
    let source_dialect = advice.dialect();
    for shape in &mut assistance.candidates {
        shape.with_source_schema(registry, metadata, tokens, |schema| {
            let (effects, transitions) =
                schema.authored_source_effects_and_state_transitions(source_dialect);
            let callbacks = effects.callback().kinds;
            let trace_free = !proof.variable_context.dynamic_traces
                && proof.variable_context.traced.is_empty()
                && proof.variable_context.trace_registrations.is_empty()
                && proof.variable_context.untracked_traces.is_empty();
            let permitted = (callbacks == CallbackKinds::NONE
                || (callbacks == CallbackKinds::TRACE && trace_free))
                && schema.semantics.body_execution.is_none()
                && schema.semantics.frame_effect.is_none()
                && transitions.facts().is_empty()
                && effects
                    .accesses()
                    .iter()
                    .all(|access| supported_dependency_world_domain(access.domain));
            permitted.then_some(())
        })?;
        let mut effective = tokens.clone();
        effective.word_exprs.clone_from(&shape.effective.words);
        tcl_ir::rebase::rebase_command_tokens(
            &mut effective,
            -i64::from(scope.original_body_offset),
        );
        shape.effective.words = effective.word_exprs;
    }
    Some(OriginalRegistryDependency {
        offset: proof
            .invocation_site()?
            .offset
            .checked_sub(scope.original_body_offset)?,
        namespace: advice.namespace().clone(),
        dialect: advice.dialect(),
        realm: advice.realm(),
        targets: advice.targets().to_vec(),
        shapes: assistance.candidates,
        native_source_uncertainty: None,
        native_observers: None,
    })
}

fn analysis_carriers_supported(proof: &SourceInvocationBinding) -> bool {
    proof.compiled_candidates.is_empty()
        && proof.compiled_named_candidates.is_empty()
        && proof.native_compilation_admission.is_none()
        && proof.native_compiler_admission.is_none()
        && proof.native_structured_preparation.is_none()
        && proof.native_switch_preparation.is_none()
        && proof.native_operand_layout.is_none()
        && proof.frozen_head_object.is_none()
        && proof.method_prefix_arguments.is_empty()
        && !proof.original_argument_completion.is_normal()
        && proof.normal_result_observations.is_none()
        && proof.rhs_read_store_observations.is_none()
        && proof.original_variable_operands.is_none()
        && proof.object_callback_effects.is_none()
        && proof.conditional_expression_evaluations.is_none()
}

fn normalize_analysis_tokens(
    tokens: &mut crate::command_binding::ir::CommandTokens,
    scope: BodyProofScope<'_>,
    origin: &Arc<SourceOriginId>,
    relocation: &crate::var_resolve::VariableProofRelocation,
) {
    super::body_template::normalize_native_tokens(tokens, scope, origin, relocation);
    for proof in tokens.facts.source_binding.iter_mut().chain(
        std::sync::Arc::make_mut(&mut tokens.facts.nested_bindings)
            .iter_mut()
            .map(|(_, proof)| proof),
    ) {
        // Exact conditional lookup, source vectors and complete metadata are
        // retained in the private dependency value before these issuers move.
        proof.declaration_layout_observations = None;
        proof.declaration_flow_inventory = None;
        proof.original_logical_declaration_targets = None;
        proof.original_written_words = None;
        proof.original_compiler_words = None;
        proof.original_native_source_command = None;
    }
}

fn normalize_readonly_source_tokens(
    tokens: &mut crate::command_binding::ir::CommandTokens,
    scope: BodyProofScope<'_>,
    origin: &Arc<SourceOriginId>,
    relocation: &crate::var_resolve::VariableProofRelocation,
    kind: ReadonlySourceBodyKind,
) {
    normalize_analysis_tokens(tokens, scope, origin, relocation);
    if matches!(kind, ReadonlySourceBodyKind::Authored) {
        for proof in tokens.facts.source_binding.iter_mut().chain(
            std::sync::Arc::make_mut(&mut tokens.facts.nested_bindings)
                .iter_mut()
                .map(|(_, proof)| proof),
        ) {
            proof.original_authored_source_body_scope = None;
        }
    }
}

fn collect_readonly_source_registry_dependencies(
    tokens: &crate::command_binding::ir::CommandTokens,
    scope: BodyProofScope<'_>,
    bindings: &ModuleCommandBindings,
    owner: ReadonlySourceBody<'_>,
    registry: FactView<'_>,
    dependencies: &mut std::collections::BTreeMap<u32, AnalyticalCommandDependency>,
    relocation: &mut crate::var_resolve::VariableProofRelocation,
) -> Option<()> {
    let mut original = tokens.clone();
    tcl_ir::rebase::rebase_command_tokens(&mut original, i64::from(scope.original_body_offset));
    let mut calls = vec![original.clone()];
    let children = if matches!(owner.kind, ReadonlySourceBodyKind::Authored) {
        let proof = original.source_binding()?;
        let authored_scope = proof.original_authored_scalar_body_scope(&original, registry)?;
        if authored_scope
            .original_words(&original, registry)?
            .iter()
            .any(|word| {
                word.executable_parts()
                    .all_parts()
                    .any(|part| matches!(part.part, tcl_lexer::ExecutablePart::Command { .. }))
            })
        {
            return None;
        }
        Vec::new()
    } else {
        crate::word_subst::checked_original_lifted_calls_with_metadata_context(
            &original,
            scope.config,
            registry,
            bindings
                .baseline
                .metadata_context
                .metadata_context(registry)?
                .context()?,
        )?
    };
    for child in children {
        calls.push(child.tokens?);
    }
    for (_, proof) in original.nested_bindings() {
        let (_, mut recorded) = proof.original_recorded_command()?;
        recorded.facts.source_binding = Some(proof.clone());
        calls.push(recorded);
    }
    for call in calls {
        let dependency = if matches!(owner.kind, ReadonlySourceBodyKind::Authored) {
            AnalyticalCommandDependency::AuthoredSchema(original_authored_source_schema_dependency(
                &call,
                scope,
                bindings,
                owner.module,
                owner.id,
                registry,
            )?)
        } else if call.source_binding()?.has_original_native_source_command() {
            AnalyticalCommandDependency::NativeSchema(original_native_source_schema_dependency(
                &call,
                scope,
                bindings,
                owner.module,
                owner.id,
                registry,
            )?)
        } else {
            AnalyticalCommandDependency::Positioned(original_native_source_registry_dependency(
                &call, scope, bindings, registry,
            )?)
        };
        let offset = dependency.offset();
        if dependencies
            .get(&offset)
            .is_some_and(|old| old != &dependency)
        {
            return None;
        }
        dependencies.insert(offset, dependency);
        super::body_template::collect_token_activations(relocation, &call);
        super::body_template::collect_body_offset(relocation, scope, offset);
    }
    Some(())
}

fn original_native_source_registry_dependency(
    tokens: &crate::command_binding::ir::CommandTokens,
    scope: BodyProofScope<'_>,
    bindings: &ModuleCommandBindings,
    registry: FactView<'_>,
) -> Option<OriginalRegistryDependency> {
    let proof = tokens.source_binding()?;
    let site = proof.invocation_site()?;
    let end =
        u64::from(scope.executable_body_offset) + u64::try_from(scope.body_source.len()).ok()?;
    if !matches!(site.source.kind(), tcl_names::origin::SourceOriginKind::Authored(image) if image.bytes() == scope.source.as_bytes())
        || site.offset < scope.executable_body_offset
        || end <= u64::from(site.offset)
    {
        return None;
    }
    if !analysis_carriers_supported(proof)
        || tokens.facts.evaluated_body.is_some()
        || tokens.synthetic.is_some()
    {
        return None;
    }
    let metadata = proof
        .original_invocation_metadata_for_owner(
            tokens,
            &bindings.baseline.metadata_context,
            registry,
        )
        .ok()??;
    let advice = proof.original_conditional_operand_layout_advice(tokens, registry)?;
    if proof.original_source_advice_purpose(tokens, metadata, registry)?
        != super::OriginalInvocationSourcePurpose::AuthoredSimulation
        || advice.snapshot.state.baseline.as_ref() != bindings.baseline.as_ref()
        || advice.snapshot.state.source_step_observed()
        || advice.targets().iter().any(|target| {
            !target.registry_backed
                || !target.prepended.is_empty()
                || target.implementation_allocation.is_some()
                || target
                    .identity
                    .as_ref()
                    .is_some_and(|identity| identity.allocation.is_some())
        })
    {
        return None;
    }
    let mut assistance =
        crate::registry_invocation::original_registry_invocation_assistance_with_metadata_context(
            registry,
            Some(metadata),
            tokens,
        )?;
    assistance.unanimous_command_words()?;
    let source_dialect = advice.dialect();
    for shape in &mut assistance.candidates {
        shape.with_source_schema(registry, metadata, tokens, |schema| {
            let (effects, transitions) =
                schema.authored_source_effects_and_state_transitions(source_dialect);
            let callbacks = effects.callback().kinds;
            let trace_inventory_empty = proof.variable_context.traced.is_empty()
                && proof.variable_context.trace_registrations.is_empty()
                && proof.variable_context.untracked_traces.is_empty();
            let permitted = (callbacks == CallbackKinds::NONE
                || (callbacks == CallbackKinds::TRACE && trace_inventory_empty))
                && schema.semantics.body_execution.is_none()
                && schema.semantics.frame_effect.is_none()
                && transitions.facts().is_empty()
                && effects
                    .accesses()
                    .iter()
                    .all(|access| supported_dependency_world_domain(access.domain));
            permitted.then_some(())
        })?;
        let mut effective = tokens.clone();
        effective.word_exprs.clone_from(&shape.effective.words);
        tcl_ir::rebase::rebase_command_tokens(
            &mut effective,
            -i64::from(scope.original_body_offset),
        );
        shape.effective.words = effective.word_exprs;
    }
    Some(OriginalRegistryDependency {
        offset: proof
            .invocation_site()?
            .offset
            .checked_sub(scope.original_body_offset)?,
        namespace: advice.namespace().clone(),
        dialect: advice.dialect(),
        realm: advice.realm(),
        targets: advice.targets().to_vec(),
        shapes: assistance.candidates,
        native_observers: Some(Arc::clone(&advice.snapshot.state.command_observers)),
        native_source_uncertainty: Some((
            advice.unknown,
            advice.may_be_absent,
            advice.has_opaque_handler_alternatives(),
            proof.variable_context.dynamic_traces,
        )),
    })
}

fn original_native_source_schema_dependency(
    tokens: &crate::command_binding::ir::CommandTokens,
    scope: BodyProofScope<'_>,
    bindings: &ModuleCommandBindings,
    module: &crate::command_binding::ir::Module,
    body: crate::command_binding::ir::ProcedureId,
    registry: FactView<'_>,
) -> Option<NativeSourceSchemaDependency> {
    let proof = tokens.source_binding()?;
    if !proof.original_native_source_owner_for_body(tokens, module, body, registry)
        || !analysis_carriers_supported(proof)
        || tokens.facts.evaluated_body.is_some()
        || tokens.synthetic.is_some()
    {
        return None;
    }
    let input = module.source_metadata_input.as_ref()?;
    let words = proof.original_native_source_words(tokens, input, registry)?;
    let crate::registry_invocation::source_structure::OriginalRegistrySource::SourceTransitions(
        advice,
    ) = words.source()
    else {
        return None;
    };
    let offset = advice.site().offset;
    let end =
        u64::from(scope.executable_body_offset) + u64::try_from(scope.body_source.len()).ok()?;
    if advice.site().source.source_image() != &module.source
        || offset < scope.executable_body_offset
        || u64::from(offset) >= end
        || !advice.lineage().is_empty()
        || advice
            .original_words()
            .iter()
            .any(|word| word.group().expand)
        || words.origins().iter().enumerate().any(|(index, origin)| {
            *origin != crate::registry_invocation::InvocationWordOrigin::Written(index)
        })
    {
        return None;
    }
    let uncertain_operations = advice
        .uncertain_operations()
        .iter()
        .map(|operation| {
            operation
                .iter()
                .map(|word| {
                    let span = word.span();
                    if word.image() != &module.source
                        || word.config() != input.lexer_config()
                        || span.start() < scope.executable_body_offset
                        || u64::from(span.end()) > end
                    {
                        return None;
                    }
                    Some((
                        tcl_lexer::Span::new(
                            span.start().checked_sub(scope.original_body_offset)?,
                            span.end().checked_sub(scope.original_body_offset)?,
                        ),
                        Arc::from(word.image().bytes().get(span.as_range())?),
                    ))
                })
                .collect::<Option<Vec<_>>>()
        })
        .collect::<Option<Vec<_>>>()?;
    words.with_source_schema(input.borrowed_context_registry(), |schema| {
        use tcl_registry::world_effect::CallbackKinds;
        let (effects, transitions) =
            schema.authored_source_effects_and_state_transitions(words.dialect()?);
        let callbacks = effects.callback().kinds;
        let trace_inventory_empty = proof.variable_context.traced.is_empty()
            && proof.variable_context.trace_registrations.is_empty()
            && proof.variable_context.untracked_traces.is_empty();
        ((callbacks == CallbackKinds::NONE
            || (callbacks == CallbackKinds::TRACE && trace_inventory_empty))
            && schema.semantics.body_execution.is_none()
            && schema.semantics.frame_effect.is_none()
            && transitions.facts().is_empty()
            && effects
                .accesses()
                .iter()
                .all(|access| supported_dependency_world_domain(access.domain)))
        .then_some(())
    })??;
    Some(NativeSourceSchemaDependency {
        offset: offset.checked_sub(scope.original_body_offset)?,
        command: words.command().to_owned(),
        dialect: words.dialect()?,
        arguments: words.arguments().to_vec(),
        origins: words.origins().to_vec(),
        roles: words.roles()?.to_vec(),
        namespace: advice.conditional_c_source_namespace().cloned(),
        path: advice.conditional_c_source_path().map(<[_]>::to_vec),
        obligations: advice.obligations().to_vec(),
        uncertain_operations,
        observers: Arc::clone(&bindings.command_observers),
        source_step_observed: bindings.source_step_observed(),
    })
}

fn original_authored_source_schema_dependency(
    tokens: &crate::command_binding::ir::CommandTokens,
    scope: BodyProofScope<'_>,
    bindings: &ModuleCommandBindings,
    module: &crate::command_binding::ir::Module,
    body: crate::command_binding::ir::ProcedureId,
    registry: FactView<'_>,
) -> Option<AuthoredSourceSchemaDependency> {
    let proof = tokens.source_binding()?;
    let card = module
        .facts
        .original_authored_declaration_body_units
        .get(&body)?;
    let procedure = module.body_units.get(&body)?;
    let retained = module.facts.retained_source_bindings.as_ref()?;
    if !card.matches_procedure(module, procedure)
        || !analysis_carriers_supported(proof)
        || !retained.owns_original_analysis_attachment(tokens)
        || tokens.facts.evaluated_body.is_some()
        || tokens.synthetic.is_some()
    {
        return None;
    }
    let source_scope = proof.original_authored_scalar_body_scope(tokens, registry)?;
    if !source_scope.matches_module(module) || !card.owns_original_source_scope(source_scope) {
        return None;
    }
    let advice = proof.original_authored_declaration_scalar_layout(tokens, registry)?;
    if advice.snapshot.state.baseline.as_ref() != bindings.baseline.as_ref()
        || !advice.snapshot.state.command_observers.is_quiet()
        || advice.snapshot.state.source_step_observed()
        || advice.targets().iter().any(|target| {
            !target.registry_backed
                || !target.prepended.is_empty()
                || target.implementation_allocation.is_some()
                || target
                    .identity
                    .as_ref()
                    .is_some_and(|identity| identity.allocation.is_some())
        })
    {
        return None;
    }
    let dialect = source_scope.original_word_dialect()?;
    let original = source_scope.original_words(tokens, registry)?;
    if original.iter().any(|word| word.group().expand) {
        return None;
    }
    let end =
        u64::from(scope.executable_body_offset) + u64::try_from(scope.body_source.len()).ok()?;
    let original = original
        .iter()
        .map(|word| {
            let span = word.span();
            if word.image() != &module.source
                || word.config() != module.native_lexer_config()
                || span.start() < scope.executable_body_offset
                || u64::from(span.end()) > end
            {
                return None;
            }
            Some((
                tcl_lexer::Span::new(
                    span.start().checked_sub(scope.original_body_offset)?,
                    span.end().checked_sub(scope.original_body_offset)?,
                ),
                Arc::from(word.image().bytes().get(span.as_range())?),
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    let (command, roles) = source_scope.with_source_schema(tokens, registry, |schema| {
        let roles = authored_source_dependency_roles(schema, dialect, proof)?;
        Some((schema.canonical_command.to_owned(), roles))
    })?;
    Some(AuthoredSourceSchemaDependency {
        offset: proof
            .invocation_site()?
            .offset
            .checked_sub(scope.original_body_offset)?,
        namespace: advice.namespace().clone(),
        dialect,
        realm: advice.realm(),
        targets: advice.targets().to_vec(),
        command,
        roles,
        original,
        observers: Arc::clone(&advice.snapshot.state.command_observers),
        source_step_observed: advice.snapshot.state.source_step_observed(),
    })
}

fn authored_source_dependency_roles(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
    dialect: tcl_native_model::InvocationDialect,
    proof: &SourceInvocationBinding,
) -> Option<Vec<(usize, tcl_registry::ArgRole)>> {
    use tcl_registry::world_effect::{CallbackKinds, WorldStateDomain};
    let (roles, complete) = schema.authored_source_argument_roles();
    let (effects, transitions) = schema.authored_source_effects_and_state_transitions(dialect);
    let trace_free = !proof.variable_context.dynamic_traces
        && proof.variable_context.traced.is_empty()
        && proof.variable_context.trace_registrations.is_empty()
        && proof.variable_context.untracked_traces.is_empty();
    let callbacks = effects.callback().kinds;
    if !complete
        || schema.facts().arity_accepts_frozen_arguments() != Some(true)
        || schema.facts().argument_offset != 0
        || (callbacks != CallbackKinds::NONE && !(callbacks == CallbackKinds::TRACE && trace_free))
        || schema.semantics.body_execution.is_some()
        || schema.semantics.frame_effect.is_some()
        || !transitions.facts().is_empty()
        || effects.accesses().iter().any(|access| {
            !matches!(
                access.domain,
                WorldStateDomain::VariableStore
                    | WorldStateDomain::VariableTraces
                    | WorldStateDomain::InterpreterResult
                    | WorldStateDomain::CompletionState
            )
        })
    {
        return None;
    }
    Some(
        roles
            .into_iter()
            .map(|(argument, role)| (usize::from(argument), role))
            .collect(),
    )
}

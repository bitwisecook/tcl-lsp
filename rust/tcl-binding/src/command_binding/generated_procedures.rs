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

//! Original procedure body coverage, independently of callable IR registration.

use super::{DeferredImplementationId, MayBinding, SourceCommandBindings, SourceCommandTarget};
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::command_binding::ir_facts::ModuleBinding;
use tcl_names::command::{AllocationIncarnation, BindingKind, CommandAllocation};
use tcl_names::origin::ExecutedScriptSource;

/// Original body of one exact retained procedure implementation. The caller
/// independently proves that implementation is selected at its use site.
/// This inventory supplies no body-entry, completion or compiler authority.
#[derive(Debug, Clone, Copy)]
pub struct SourceProcedureImplementationBody<'a> {
    /// Full implementation allocation, including its incarnation.
    pub allocation: &'a CommandAllocation,
    /// Original namespace presentation, with no native lookup authority.
    pub namespace: &'a str,
    /// Exact original namespace allocation or native incarnation.
    pub namespace_key: &'a tcl_names::namespace::SourceNamespaceKey,
    /// Original native formal binding plan.
    pub parameters: &'a [tcl_syntax::formal_params::FormalParameter],
    /// Original byte-valued formal topology, independent of presentation.
    pub original_parameters: Option<&'a super::formal_topology::OriginalFormalTopology>,
    /// Original evaluated body source and provenance.
    pub source: &'a ExecutedScriptSource,
}

/// Original body metadata retained for analysis coverage. The issuing query
/// independently selects original declarations or currently installed bodies.
/// This supplies no callable, body-entry or compilation authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceInstalledProcedureBody {
    /// Exact native definition allocation, including its source instance.
    pub allocation: CommandAllocation,
    /// Command presentation; native slot identity is retained independently.
    pub command: String,
    /// Namespace presentation selected by the issuing original-body query.
    pub namespace: String,
    /// Exact namespace context, independent of its display spelling.
    pub namespace_key: tcl_names::namespace::SourceNamespaceKey,
    /// Formals decoded by the selected native definition grammar.
    pub parameters: Vec<tcl_syntax::formal_params::FormalParameter>,
    /// Authentic original formal producer and selected binding grammar.
    pub original_parameters: Option<super::formal_topology::OriginalFormalTopology>,
    /// Exact evaluated body and its retained source origin.
    pub source: ExecutedScriptSource,
}

impl SourceInstalledProcedureBody {
    /// Match the named body's formal-list text to the original definition.
    /// A one-field Jim specifier keeps its spelling as its actual storage name.
    #[must_use]
    pub fn matches_named_parameter_text(
        &self,
        raw: &str,
        dialect: Option<tcl_native_model::InvocationDialect>,
    ) -> bool {
        let original = self.original_parameters.as_ref();
        if original.is_some_and(|formals| {
            tcl_syntax::word_rules::original_static_word_unicode_value(
                formals.original_input().original_word(),
            )
            .as_deref()
                == Some(raw.as_bytes())
        }) {
            return true;
        }
        // Outside ASCII the named Unicode display need not be the native
        // string representation. Only the original grouped word above can
        // establish correspondence in that case.
        if !raw.is_ascii() || raw.as_bytes().contains(&0) {
            return false;
        }
        let protocol = original
            .map(|formals| formals.original_input().policy().recipe())
            .or_else(|| dialect?.native_name_protocol());
        let Some(parsed) = protocol.and_then(|protocol| {
            super::formal_topology::native_formal_parameters(raw.as_bytes(), protocol)
        }) else {
            return false;
        };
        if let Some(formals) = original {
            return parsed == formals.parameters();
        }
        parsed
            .iter()
            .map(|p| (p.name.as_slice(), p.default.as_deref()))
            .eq(self
                .parameters
                .iter()
                .map(|p| (p.name.as_bytes(), p.default.as_ref().map(String::as_bytes))))
    }
}

impl SourceCommandBindings {
    /// Original procedure implementations retained for body analysis. This
    /// includes replaced declarations and does not select a callable at any site.
    /// Consumers match a separately proved current implementation allocation.
    pub fn procedure_implementation_bodies(
        &self,
    ) -> impl Iterator<Item = SourceProcedureImplementationBody<'_>> {
        self.deferred.values().filter_map(|root| {
            if root.receiver_method || root.event.is_some() || root.statics.is_some() {
                return None;
            }
            let allocation = root.implementation_allocation.as_ref()?;
            if allocation.incarnation == AllocationIncarnation::RepeatedFresh {
                return None;
            }
            let (_, _, source) = root.executed_script.as_ref()?;
            Some(SourceProcedureImplementationBody {
                allocation,
                namespace: &root.namespace,
                namespace_key: &root.namespace_key,
                parameters: &root.parameters,
                original_parameters: root.original_parameters.as_ref(),
                source,
            })
        })
    }

    /// Original inventory for this exact implementation, including replaced
    /// declarations. Current dispatch must come from a separate positioned receipt;
    /// final command names and future declarations cannot select this body.
    #[must_use]
    pub fn procedure_implementation_body(
        &self,
        target: &SourceCommandTarget,
    ) -> Option<SourceProcedureImplementationBody<'_>> {
        if target.kind != BindingKind::Proc {
            return None;
        }
        let allocation = target.implementation_allocation.as_ref()?;
        if allocation.incarnation == AllocationIncarnation::RepeatedFresh {
            return None;
        }
        let root = self.deferred.get(&target.implementation_id())?;
        if root.receiver_method || root.event.is_some() || root.statics.is_some() {
            return None;
        }
        let allocation = root
            .implementation_allocation
            .as_ref()
            .filter(|retained| *retained == allocation)?;
        let (_, _, source) = root.executed_script.as_ref()?;
        Some(SourceProcedureImplementationBody {
            allocation,
            namespace: &root.namespace,
            namespace_key: &root.namespace_key,
            parameters: &root.parameters,
            original_parameters: root.original_parameters.as_ref(),
            source,
        })
    }

    /// Retain every original declaration body with its exact site, source and
    /// namespace key. Final callable state is independent: deletion, replacement
    /// and an opaque continuation cannot erase original declaration coverage.
    /// This inventory never proves that a body entered or remains callable.
    #[must_use]
    pub fn original_declaration_body_units(&self) -> Vec<SourceInstalledProcedureBody> {
        let mut seen = std::collections::HashSet::new();
        let mut bodies = self
            .procedure_implementation_bodies()
            .filter(|body| {
                seen.insert((
                    body.allocation.clone(),
                    body.namespace_key.clone(),
                    body.source.clone(),
                ))
            })
            .map(|body| SourceInstalledProcedureBody {
                allocation: body.allocation.clone(),
                command: body.allocation.command.clone(),
                namespace: body.namespace.to_owned(),
                namespace_key: body.namespace_key.clone(),
                parameters: body.parameters.to_vec(),
                original_parameters: body.original_parameters.cloned(),
                source: body.source.clone(),
            })
            .collect::<Vec<_>>();
        bodies.sort_by(|left, right| {
            left.allocation
                .cmp(&right.allocation)
                .then_with(|| left.namespace_key.cmp(&right.namespace_key))
        });
        bodies
    }

    /// Recover only singleton procedure implementations still installed at the
    /// document boundary. Retired/replaced, opaque, repeated and static-bound
    /// implementations decline; future-only declarations grant no evidence.
    #[must_use]
    pub fn installed_procedure_body_units(&self) -> Vec<SourceInstalledProcedureBody> {
        let state = &self.final_state;
        if state.has_opaque_domain() {
            return Vec::new();
        }
        let mut bodies = Vec::new();
        for (slot, bindings) in state.bindings.iter() {
            if bindings.len() != 1 {
                continue;
            }
            let Some(MayBinding::Target(target)) = bindings.first() else {
                continue;
            };
            if !target.terminal || target.kind != BindingKind::Proc || !target.prepended.is_empty()
            {
                continue;
            }
            let Some(allocation) = target
                .implementation_allocation
                .as_ref()
                .filter(|allocation| {
                    allocation.incarnation != AllocationIncarnation::RepeatedFresh
                })
            else {
                continue;
            };
            let Some(identity) = target.token.as_ref() else {
                continue;
            };
            let key = DeferredImplementationId {
                command: identity.origin.clone(),
                generation: target.implementation_generation,
                allocation: Some(allocation.clone()),
            };
            let Some(root) = self.deferred.get(&key).filter(|root| {
                root.event.is_none() && !root.receiver_method && root.statics.is_none()
            }) else {
                continue;
            };
            let Some(command) =
                crate::command_binding::ModuleCommandBindings::command_key_label(slot)
            else {
                continue;
            };
            let namespace_key = slot.holder().into_owned();
            let namespace = namespace_key.display().unwrap_or_default();
            let Some((_, _, source)) = &root.executed_script else {
                continue;
            };
            bodies.push(SourceInstalledProcedureBody {
                allocation: allocation.clone(),
                command,
                namespace,
                namespace_key,
                parameters: root.parameters.clone(),
                original_parameters: root.original_parameters.clone(),
                source: source.clone(),
            });
        }
        bodies.sort_by(|left, right| left.allocation.cmp(&right.allocation));
        bodies.dedup_by(|left, right| left.allocation == right.allocation);
        bodies
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
enum OriginalNativeProcedureRecipe {
    ReadFlow(Box<OriginalNativeProcedureReadFlow>),
    Source(std::sync::Arc<super::source_transition_advice::OriginalNativeSourceDeclaration>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OriginalNativeProcedureReadFlow {
    analysis_owner: std::sync::Arc<super::OriginalSourceAnalysisOwner>,
    declaration: super::declaration_preview::DeclaredProcedureBody,
    read_flow: super::declaration_preview::OriginalProcedureReadFlowEntry,
}

/// Original Native-name procedure syntax under its authentic source body owner.
/// A read-flow recipe and a frame-free source recipe remain separate purposes;
/// neither supplies an implementation allocation or an entered body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalNativeProcedureBody {
    recipe: OriginalNativeProcedureRecipe,
    input: tcl_model::input::ResolvedAnalysisInput,
    lowered_body: Option<std::sync::Arc<crate::command_binding::ir::Script>>,
    module_entry: Option<super::SourceAnalysisEntry>,
}
impl OriginalNativeProcedureBody {
    #[must_use]
    pub fn site(&self) -> &tcl_names::command::CommandAllocationSite {
        match &self.recipe {
            OriginalNativeProcedureRecipe::ReadFlow(flow) => flow.declaration.declaration_site(),
            OriginalNativeProcedureRecipe::Source(source) => source.site(),
        }
    }
    #[must_use]
    pub fn namespace(&self) -> Option<&tcl_names::namespace::SourceNamespaceKey> {
        match &self.recipe {
            OriginalNativeProcedureRecipe::ReadFlow(flow) => Some(&flow.read_flow.header.namespace),
            OriginalNativeProcedureRecipe::Source(source) => source.namespace(),
        }
    }
    #[must_use]
    pub fn source_slot(&self) -> &tcl_core_types::ByteCommandSlot {
        match &self.recipe {
            OriginalNativeProcedureRecipe::ReadFlow(flow) => &flow.read_flow.header.source_slot,
            OriginalNativeProcedureRecipe::Source(source) => source.declaration_slot(),
        }
    }
    #[must_use]
    pub fn original_name_input(&self) -> &crate::signature_scan::scope::SignatureSourceNameInput {
        match &self.recipe {
            OriginalNativeProcedureRecipe::ReadFlow(flow) => &flow.read_flow.header.name_input,
            OriginalNativeProcedureRecipe::Source(source) => source.name_input(),
        }
    }
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        std::str::from_utf8(self.original_name_input().bytes()).ok()
    }
    #[must_use]
    pub fn reporting_label(&self) -> Option<String> {
        match &self.recipe {
            OriginalNativeProcedureRecipe::ReadFlow(flow) => flow.declaration.command_label(),
            OriginalNativeProcedureRecipe::Source(source) => source.label(),
        }
    }
    #[must_use]
    pub fn parameters(&self) -> &[tcl_syntax::formal_params::FormalParameter] {
        match &self.recipe {
            OriginalNativeProcedureRecipe::ReadFlow(flow) => &flow.read_flow.header.parameters,
            OriginalNativeProcedureRecipe::Source(source) => source.parameters(),
        }
    }
    #[must_use]
    pub fn parameters_text(&self) -> Option<&str> {
        match &self.recipe {
            OriginalNativeProcedureRecipe::ReadFlow(flow) => flow.read_flow.read.parameters_text(),
            OriginalNativeProcedureRecipe::Source(source) => source.parameters_text(),
        }
    }
    pub(crate) fn source_declaration_span(&self) -> Option<tcl_lexer::Span> {
        match &self.recipe {
            OriginalNativeProcedureRecipe::Source(source) => source.declaration_span(),
            OriginalNativeProcedureRecipe::ReadFlow(_) => None,
        }
    }
    #[must_use]
    pub fn body_span(&self) -> Option<tcl_lexer::Span> {
        match &self.recipe {
            OriginalNativeProcedureRecipe::ReadFlow(flow) => {
                flow.read_flow.read.original_body_span()
            }
            OriginalNativeProcedureRecipe::Source(source) => Some(source.body_span()),
        }
    }
    #[must_use]
    pub fn body_text(&self) -> Option<&str> {
        match &self.recipe {
            OriginalNativeProcedureRecipe::ReadFlow(flow) => {
                flow.read_flow.read.original_body_text()
            }
            OriginalNativeProcedureRecipe::Source(source) => source.body_text(),
        }
    }
    pub fn source_children(
        &self,
        bindings: &SourceCommandBindings,
    ) -> Option<std::sync::Arc<super::source_transition_advice::OriginalNativeSourceBodyChildren>>
    {
        match &self.recipe {
            OriginalNativeProcedureRecipe::Source(source) => source.children(bindings, &self.input),
            OriginalNativeProcedureRecipe::ReadFlow(_) => None,
        }
    }
    pub(crate) fn owns_source_declaration(
        &self,
        declaration: &std::sync::Arc<
            super::source_transition_advice::OriginalNativeSourceDeclaration,
        >,
    ) -> bool {
        matches!(&self.recipe, OriginalNativeProcedureRecipe::Source(source) if std::sync::Arc::ptr_eq(source, declaration))
    }
    /// Original read-flow syntax and analysis owner; the caller retains current body membership.
    pub(crate) fn owns_original_read_tokens(
        &self,
        tokens: &crate::command_binding::ir::CommandTokens,
        input: &tcl_model::input::ResolvedAnalysisInput,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        self.original_read_tokens(tokens, input, registry).is_some()
    }

    fn original_read_tokens(
        &self,
        tokens: &crate::command_binding::ir::CommandTokens,
        input: &tcl_model::input::ResolvedAnalysisInput,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<()> {
        let OriginalNativeProcedureRecipe::ReadFlow(flow) = &self.recipe else {
            return None;
        };
        self.matches_source(self.site().source.source_image(), input, registry)
            .then_some(())?;
        let binding = tokens.source_binding()?;
        std::sync::Arc::ptr_eq(
            binding.original_analysis_owner.as_ref()?,
            &flow.analysis_owner,
        )
        .then_some(())?;
        binding.original_invocation_metadata_for_input(tokens, input, registry)?;
        let site = binding.invocation_site()?;
        let (command, original) = binding.original_recorded_command()?;
        let snapshot = &flow.read_flow.snapshot.state;
        let snapshot_input = snapshot.baseline.metadata_context.source_analysis_input()?;
        (tokens.synthetic.is_none()
            && original.words() == tokens.words()
            && original.words().first()?.source().span.start() == site.offset
            && command.span.start() == site.offset
            && !command.is_partial
            && std::sync::Arc::ptr_eq(&site.source, &flow.read_flow.header.declaration.source)
            && flow.read_flow.read.owns_original_read(command.span)
            && snapshot.current_source_origin.as_ref()
                == Some(&flow.read_flow.header.declaration.source)
            && snapshot.variable_frame == flow.read_flow.header.frame
            && (snapshot_input == input || snapshot_input == &input.for_nested_source()))
            .then_some(())
    }

    #[must_use]
    pub fn retain_lowered_body(
        mut self,
        body: &crate::command_binding::ir::Script,
        entry: &super::SourceAnalysisEntry,
    ) -> Self {
        self.lowered_body = Some(std::sync::Arc::new(body.clone()));
        self.module_entry = Some(entry.clone());
        self
    }
    #[must_use]
    pub fn matches_source(
        &self,
        image: &tcl_lexer::SourceImage,
        input: &tcl_model::input::ResolvedAnalysisInput,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        if &self.input != input
            || input.has_logical_source_name_context()
            || input.has_hosted_source_name_context()
            || tcl_native_model::InvocationDialect::of_profile(input.unit_profile())
                .native_name_protocol()
                .is_none()
            || input
                .borrowed_context_registry()
                .commands()
                .facts()
                .snapshot()
                .semantic_key()
                != registry.snapshot().semantic_key()
            || self.site().source.source_image() != image
        {
            return false;
        }
        match &self.recipe {
            OriginalNativeProcedureRecipe::Source(source) => source.matches_source(image, input),
            OriginalNativeProcedureRecipe::ReadFlow(flow) => {
                flow.read_flow.read.original_image() == image
                    && flow.read_flow.header.declaration == *self.site()
                    && flow.read_flow.header.namespace == flow.declaration.namespace
                    && flow.read_flow.header.parameters == flow.declaration.parameters
                    && flow.read_flow.header.original_parameters
                        == flow.declaration.original_parameters
                    && flow.read_flow.header.frame == flow.declaration.frame
                    && flow.declaration.source.origin == self.site().source
                    && self.body_span().is_some_and(|span| {
                        flow.read_flow.read.owns_original_read(span)
                            && image.bytes().get(span.as_range()).is_some()
                    })
            }
        }
    }
    pub fn matches_procedure(
        &self,
        module: &crate::command_binding::ir::Module,
        procedure: &crate::command_binding::ir::Procedure,
    ) -> bool {
        let Some(input) = module.source_metadata_input.as_ref() else {
            return false;
        };
        self.module_entry.as_ref() == Some(&module.facts.source_entry)
            && module.native_lexer_config() == input.lexer_config()
            && module
                .source_entry()
                .metadata_context
                .source_analysis_input()
                == Some(input)
            && self.matches_source(&module.source, input, module.resolved_registry())
            && module.registry_snapshot.as_ref().is_some_and(|snapshot| {
                snapshot.semantic_key()
                    == input
                        .borrowed_context_registry()
                        .commands()
                        .facts()
                        .snapshot()
                        .semantic_key()
            })
            && procedure.body_kind
                == crate::command_binding::ir::ProcedureBodyKind::OriginalDeclaration
            && procedure.publication.is_none()
            && procedure.declaration_site.as_ref() == Some(self.site())
            && self.name() == Some(procedure.name.as_str())
            && procedure.span.start() == self.site().offset
            && self.body_span().is_some_and(|span| {
                procedure.body_offset == span.start() && procedure.span.end() == span.end()
            })
            && procedure.body_source.as_deref() == self.body_text()
            && self.parameters_text() == Some(procedure.params_raw.as_str())
            && procedure
                .params
                .iter()
                .map(String::as_str)
                .eq(self.parameters().iter().map(|p| p.name.as_str()))
            && self.namespace().is_some()
            && procedure.body.namespace_context.as_deref() == self.namespace()
            && procedure.body.executed_source.is_none()
            && procedure.body.facts.native_compilation_failure.is_none()
            && procedure.body.facts.native_compilation_admission.is_none()
            && self.lowered_body.as_deref() == Some(&procedure.body)
    }
}

impl SourceCommandBindings {
    /// Retain unanimous original Native declaration/read-flow recipes without
    /// selecting successful publication, an implementation or a runtime frame.
    pub fn original_native_procedure_body_cards(
        &self,
        input: &tcl_model::input::ResolvedAnalysisInput,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Vec<std::sync::Arc<OriginalNativeProcedureBody>> {
        if input.has_logical_source_name_context()
            || input.has_hosted_source_name_context()
            || tcl_native_model::InvocationDialect::of_profile(input.unit_profile())
                .native_name_protocol()
                .is_none()
            || input
                .borrowed_context_registry()
                .commands()
                .facts()
                .snapshot()
                .semantic_key()
                != registry.snapshot().semantic_key()
        {
            return Vec::new();
        }
        let Some(origin) = self.source_origin() else {
            return Vec::new();
        };
        if !self.matches_original_source_image(origin.source_image(), input.lexer_config()) {
            return Vec::new();
        }
        let mut cards = self
            .declaration_layouts
            .keys()
            .filter_map(|site| {
                if &site.source != origin {
                    return None;
                }
                let analysis_owner = self.original_analysis_owner()?;
                analysis_owner.matches(self, input).then_some(())?;
                let declaration = self.original_declared_procedure_at(site, registry)?;
                declaration.original_parameters.as_ref()?;
                let binding = self.invocation_at_source("", site.offset);
                if binding.invocation_site() != Some(site) {
                    return None;
                }
                let (_, mut tokens) = binding.original_recorded_command()?;
                tokens.facts.source_binding = Some(binding);
                let read_flow =
                    self.original_procedure_read_flow_entry(&tokens, registry, input)?;
                let card = OriginalNativeProcedureBody {
                    recipe: OriginalNativeProcedureRecipe::ReadFlow(Box::new(
                        OriginalNativeProcedureReadFlow {
                            analysis_owner: std::sync::Arc::clone(analysis_owner),
                            declaration,
                            read_flow,
                        },
                    )),
                    input: input.clone(),
                    lowered_body: None,
                    module_entry: None,
                };
                (card.matches_source(origin.source_image(), input, registry)
                    && card.name().is_some()
                    && card.reporting_label().is_some()
                    && card.parameters_text().is_some()
                    && card.body_text().is_some())
                .then(|| std::sync::Arc::new(card))
            })
            .collect::<Vec<_>>();
        if let Some(declarations) = self.original_native_source_declarations(input) {
            for declaration in declarations {
                if cards.iter().any(|card| card.site() == declaration.site()) {
                    continue;
                }
                let card = OriginalNativeProcedureBody {
                    recipe: OriginalNativeProcedureRecipe::Source(declaration),
                    input: input.clone(),
                    lowered_body: None,
                    module_entry: None,
                };
                if card.matches_source(origin.source_image(), input, registry)
                    && card.name().is_some()
                    && card.reporting_label().is_some()
                    && card.parameters_text().is_some()
                    && card.body_text().is_some()
                {
                    cards.push(std::sync::Arc::new(card));
                }
            }
        }
        cards.sort_by(|a, b| a.site().cmp(b.site()));
        cards
    }
}

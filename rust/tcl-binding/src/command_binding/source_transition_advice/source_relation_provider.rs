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

//! Original class operands read the existing source walk at their own parent.

use super::{
    AdviceCell, AdviceGraph, AdviceInvocation, AdviceInvocationContext, AdviceNamingPolicy,
    OriginalSourceCataloguePurpose, OriginalSourceClassDeclaration,
    OriginalSourceCommandTransitionAdvice,
};
use crate::registry_invocation::OriginalSourceScriptBody;
use crate::registry_invocation::source_structure::OriginalRegistrySource;
use crate::signature_scan::scope::{SignatureSourceLookup, SignatureSourceNameInput};
use std::{cell::RefCell, collections::HashMap, sync::Arc};
use tcl_core_types::ByteCommandSlot;
use tcl_lexer::NativeWord;
use tcl_names::namespace::SignatureNamespaceScope;
use tcl_registry::model::ContextRegistry;
use tcl_syntax::naming::NativeNameProtocol;

#[derive(Debug, Clone, PartialEq, Eq)]
enum ClassProvider {
    Source(Arc<OriginalSourceClassDeclaration>),
    Registry(String),
}

/// Conditional provider selected by the actual source graph at one original
/// definition parent. This supplies no class object, method dispatch or entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalSourceClassRelationProvider {
    body: OriginalSourceScriptBody,
    parent: Arc<OriginalSourceCommandTransitionAdvice>,
    member: Arc<[NativeWord]>,
    input: SignatureSourceNameInput,
    lookup: SignatureSourceLookup,
    slot: ByteCommandSlot,
    provider: ClassProvider,
    receiver: Option<Arc<OriginalSourceClassDeclaration>>,
}

impl OriginalSourceClassRelationProvider {
    /// Exact original operand and caller source recipe, without rendered-name joins.
    #[must_use]
    pub fn matches_relation(
        &self,
        input: &SignatureSourceNameInput,
        lookup: &SignatureSourceLookup,
    ) -> bool {
        &self.input == input && &self.lookup == lookup
    }

    /// Current whole analysis input and retained source allocation agree.
    /// This does not establish a class object or entered definition worker.
    #[must_use]
    pub fn matches_analysis(&self, analysis: &dyn crate::command_binding::BodyReport) -> bool {
        let Some(input) = analysis.resolved_input() else {
            return false;
        };
        let Some(seed) = analysis.retained_command_realm().and_then(|realm| {
            realm
                .source_bindings_ref()
                .original_source_transition_seed()
        }) else {
            return false;
        };
        let image = self.body.original_container().image();
        seed.origin == self.parent.site().source
            && seed.config == input.lexer_config()
            && seed.logical_input.as_ref() == self.parent.logical_source_input()
            && self.body.matches_source(image, input.lexer_config())
            && self.parent.matches_source(image, input.lexer_config())
            && self.parent.matches_context(&input.context_registry())
            && analysis.matches_original_source_image(image, input.lexer_config())
    }

    /// Actual selected source declaration; aliases cannot supply a class object.
    #[must_use]
    pub fn source_class(&self) -> Option<&OriginalSourceClassDeclaration> {
        match &self.provider {
            ClassProvider::Source(class) => Some(class),
            ClassProvider::Registry(_) => None,
        }
    }

    /// Registry metadata is reborrowed under the same actual source context.
    #[must_use]
    pub fn registry_descriptor(
        &self,
        context: &ContextRegistry,
    ) -> Option<&'static tcl_registry::CommandSpec> {
        self.body.matches_context(context).then_some(())?;
        self.parent.matches_context(context).then_some(())?;
        let ClassProvider::Registry(command) = &self.provider else {
            return None;
        };
        let descriptor = context
            .context()
            .resolve_spec(context.commands().facts(), command)?;
        is_registry_class_root(descriptor).then_some(descriptor)
    }

    /// Conditional source coordinate selected at this parent horizon.
    #[must_use]
    pub const fn source_slot(&self) -> &ByteCommandSlot {
        &self.slot
    }

    /// Independently selected source naming recipe, never a physical cell policy.
    #[must_use]
    pub fn policy(&self) -> tcl_syntax::naming::NamePolicyProtocol {
        self.input.policy()
    }

    pub(crate) fn matches_definition_parent(&self, body: &OriginalSourceScriptBody) -> bool {
        &self.body == body
    }

    pub(crate) fn contains_definition_site(
        &self,
        site: &tcl_names::command::CommandAllocationSite,
    ) -> bool {
        let content = self.body.content_span();
        site.source == self.parent.site().source
            && content.start() <= site.offset
            && site.offset < content.end()
    }

    /// Exact fresh declaration/header/body correspondence. Configuration
    /// parents need their own target association before supplying this view.
    #[must_use]
    pub fn matches_class_definition(&self, class: &crate::declarations::ClassDef) -> bool {
        let Some(receiver) = &self.receiver else {
            return false;
        };
        !class.source_name_ambiguous.is_observed()
            && class.metaclass_provenance == tcl_model::class_def::MetaclassProvenance::Observed
            && receiver.factory().site() == self.parent.site()
            && receiver
                .name_input()
                .original_word()
                .and_then(|word| word.tokens().first())
                .is_some_and(|token| token.span == class.name_span)
            && self
                .body
                .original_container()
                .tokens()
                .first()
                .is_some_and(|token| token.span == class.body_span)
            && receiver
                .factory()
                .arguments()
                .iter()
                .any(|argument| &argument.original == self.body.original_container())
            && class.source_name.as_ref().is_none_or(|name| {
                name.slot() == receiver.source_slot() && name.policy() == self.policy()
            })
    }
}

fn is_registry_class_root(descriptor: &tcl_registry::CommandSpec) -> bool {
    descriptor
        .traits
        .contains(tcl_registry::Traits::IS_OO_METACLASS)
        && descriptor
            .definition_body
            .is_some_and(|grammar| grammar.profile.has_native_definition_workers())
}

/// A class query has either not visited its parent, refused that visit, or
/// retained a unanimous provider. A later conflicting visit stays refused.
enum ClassRelationObservation<T> {
    Unobserved,
    Refused,
    Available(T),
}

impl<T: PartialEq> ClassRelationObservation<T> {
    fn retain(&mut self, receipt: Option<T>) {
        match (&*self, receipt) {
            (Self::Unobserved, Some(receipt)) => *self = Self::Available(receipt),
            (Self::Available(previous), Some(current)) if previous == &current => {}
            _ => *self = Self::Refused,
        }
    }

    fn into_provider(self) -> Option<T> {
        match self {
            Self::Available(provider) => Some(provider),
            Self::Unobserved | Self::Refused => None,
        }
    }
}

struct ClassRelationRequest {
    body: OriginalSourceScriptBody,
    parent: Arc<OriginalSourceCommandTransitionAdvice>,
    member: Arc<[NativeWord]>,
    input: SignatureSourceNameInput,
    lookup: SignatureSourceLookup,
}

impl ClassRelationRequest {
    fn capture(
        body: &OriginalSourceScriptBody,
        member: &[NativeWord],
        input: &SignatureSourceNameInput,
        lookup: &SignatureSourceLookup,
        context: &ContextRegistry,
    ) -> Option<Self> {
        let OriginalRegistrySource::SourceTransitions(parent) = body.source_words().source() else {
            // Geometry alone cannot supply the parent's source allocation.
            return None;
        };
        if lookup.original_name_input() != Some(input)
            || !matches!(input.policy().recipe(), NativeNameProtocol::C(_))
            || !body.matches_context(context)
            || !body.matches_source(parent.site().source.source_image(), parent.config)
        {
            return None;
        }
        let original = input.original_word_key()?.original_word();
        let region = body.definition_member_region(context, body.content_span())?;
        if region.original_command_words_at(member.first()?.span().start())? != member
            || !region.references(member)?.iter().any(|reference| {
                reference.kind() == tcl_registry::definer::MemberRefKind::Class
                    && reference.original_word() == original
                    && reference.value() == input.bytes()
            })
        {
            return None;
        }
        Some(Self {
            body: body.clone(),
            parent: Arc::clone(parent),
            member: Arc::from(member),
            input: input.clone(),
            lookup: lookup.clone(),
        })
    }
}

/// What the source walk held when it reached one definition command.
struct ClassDefinitionVisit {
    current: OriginalSourceCommandTransitionAdvice,
    receiver: Option<Arc<OriginalSourceClassDeclaration>>,
    graph: AdviceGraph,
}

/// Every visit of a source walk by the offset of its command. `None` where the
/// visit defines no body or its class is not certain.
type ClassDefinitionVisits = HashMap<u32, Vec<Option<ClassDefinitionVisit>>>;

#[derive(Clone, Copy)]
pub(super) struct ClassDefinitionQuery<'a>(&'a RefCell<ClassDefinitionVisits>);

struct ClassDefinitionWalk {
    seed: super::tape_preparation::OriginalSourceTransitionSeed,
    /// `None` where the source has no walk.
    visits: Option<ClassDefinitionVisits>,
}

/// One source walk shared by the class operands of an analysis. A walk of
/// another source replaces it.
#[derive(Default)]
pub struct ClassDefinitionWalkMemo(RefCell<Option<Arc<ClassDefinitionWalk>>>);

impl std::fmt::Debug for ClassDefinitionWalkMemo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClassDefinitionWalkMemo")
            .finish_non_exhaustive()
    }
}

impl ClassDefinitionWalkMemo {
    fn walk(
        &self,
        seed: super::tape_preparation::OriginalSourceTransitionSeed,
        context: &ContextRegistry,
    ) -> Arc<ClassDefinitionWalk> {
        if let Some(walk) = self.0.borrow().as_ref()
            && walk.seed.analysis_owner == seed.analysis_owner
            && walk.seed == seed
        {
            return Arc::clone(walk);
        }
        let visits = RefCell::default();
        let read = seed.prepare_for_query(
            context,
            OriginalSourceCataloguePurpose::CompletePrefix,
            Some(super::SourceAdviceQuery::ClassDefinitions(
                ClassDefinitionQuery(&visits),
            )),
        );
        let walk = Arc::new(ClassDefinitionWalk {
            seed,
            visits: read.map(|_| visits.into_inner()),
        });
        *self.0.borrow_mut() = Some(Arc::clone(&walk));
        walk
    }
}

impl super::super::SourceCommandBindings {
    /// Read one genuine class-reference operand at its retained definition
    /// parent's source horizon. Missing or unrepresented providers refuse.
    #[must_use]
    pub fn original_class_relation_provider(
        &self,
        walks: &ClassDefinitionWalkMemo,
        body: &OriginalSourceScriptBody,
        member: &[NativeWord],
        input: &SignatureSourceNameInput,
        lookup: &SignatureSourceLookup,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<OriginalSourceClassRelationProvider> {
        let seed = self.original_source_transition_seed()?;
        let context = seed.source_context(registry)?;
        let request = ClassRelationRequest::capture(body, member, input, lookup, &context)?;
        if request.parent.site().source != seed.origin || request.parent.config != seed.config {
            return None;
        }
        let walk = walks.walk(seed, &context);
        let mut observed = ClassRelationObservation::Unobserved;
        for visit in walk
            .visits
            .as_ref()?
            .get(&request.parent.site().offset)
            .into_iter()
            .flatten()
        {
            observed.retain(
                visit
                    .as_ref()
                    .and_then(|visit| visit.class_relation_provider(&request, &context)),
            );
        }
        observed.into_provider()
    }
}

impl AdviceInvocationContext<'_> {
    pub(super) fn retain_requested_class_relation(
        &self,
        invocation: AdviceInvocation<'_>,
        graph: &AdviceGraph,
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
    ) {
        self.retain_requested_logical_class_relation(invocation, graph, schema);
        self.retain_requested_logical_class_relation_candidates(invocation, graph, schema);
        self.retain_requested_class_relation_with(invocation, graph, schema, None, |_| {});
    }

    /// As [`Self::retain_requested_class_relation`], for a parent retained
    /// inside an entered body: `retained` applies the same body ownership the
    /// walk records on that parent's advice.
    pub(super) fn retain_requested_class_relation_with(
        &self,
        invocation: AdviceInvocation<'_>,
        graph: &AdviceGraph,
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
        owner: Option<super::source_class::SourceClassDeclarationOwner<'_>>,
        retained: impl FnOnce(&mut OriginalSourceCommandTransitionAdvice),
    ) {
        let Some(super::SourceAdviceQuery::ClassDefinitions(query)) = self.query else {
            return;
        };
        let Some(command) = invocation.native.first() else {
            return;
        };
        let visit = (|| {
            schema.authored_source_definition_body_grammar()?;
            let mut current = self.schema_advice(invocation, graph, schema)?;
            retained(&mut current);
            if !graph.uncertain_operations.is_empty()
                || !super::body_effects::original_operand_effects(invocation.native).is_empty()
            {
                return None;
            }
            Some(ClassDefinitionVisit {
                current,
                receiver: self.source_class_declaration_owned(graph, invocation, schema, owner),
                graph: graph.clone(),
            })
        })();
        query
            .0
            .borrow_mut()
            .entry(command.span().start())
            .or_default()
            .push(visit);
    }
}

impl ClassDefinitionVisit {
    fn class_relation_provider(
        &self,
        request: &ClassRelationRequest,
        context: &ContextRegistry,
    ) -> Option<OriginalSourceClassRelationProvider> {
        let graph = &self.graph;
        if self.current != *request.parent
            && self
                .receiver
                .as_ref()
                .is_none_or(|declaration| declaration.factory() != request.parent.as_ref())
        {
            return None;
        }
        let policy = request.input.policy();
        match &graph.policy {
            AdviceNamingPolicy::Native(selected) => (*selected == policy).then_some(())?,
            AdviceNamingPolicy::Logical(input) => {
                (tcl_native_model::InvocationDialect::of_profile(input.unit_profile())
                    .authored_name_policy()
                    == Some(policy))
                .then_some(())?;
            }
        }
        let namespace = if graph.c_source_namespace.is_some()
            && !graph.native_baseline
            && graph.procedure_namespace.is_none()
        {
            graph.c_source_namespace.clone()?
        } else {
            graph
                .procedure_namespace
                .as_ref()
                .or(graph.logical_namespace.as_ref())
                .cloned()
                .unwrap_or_else(tcl_core_types::ByteNamespacePath::root)
        };
        let selected_lookup = SignatureSourceLookup::from_input(
            SignatureNamespaceScope::C(namespace),
            &request.input,
        )?;
        (selected_lookup == request.lookup).then_some(())?;
        let slot = graph.selected_head_key(request.input.bytes())?;
        let provider = class_provider_at(graph, &slot, context)?;
        Some(OriginalSourceClassRelationProvider {
            body: request.body.clone(),
            parent: Arc::clone(&request.parent),
            member: Arc::clone(&request.member),
            input: request.input.clone(),
            lookup: request.lookup.clone(),
            slot,
            provider,
            receiver: self.receiver.clone(),
        })
    }
}

fn class_provider_at(
    graph: &AdviceGraph,
    slot: &ByteCommandSlot,
    context: &ContextRegistry,
) -> Option<ClassProvider> {
    match graph.cells.get(slot)? {
        AdviceCell::SourceClass(class) => Some(ClassProvider::Source(Arc::clone(class))),
        AdviceCell::Descriptor(command, _) => {
            let descriptor = context
                .context()
                .resolve_spec(context.commands().facts(), command)?;
            is_registry_class_root(descriptor).then(|| ClassProvider::Registry(command.clone()))
        }
        _ => None,
    }
}

/// A readonly Logical relation selected by the actual conditional source graph.
/// The original parent and whole member vector remain independent obligations;
/// this is neither a Native lookup nor an entered definition-worker receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalSourceClassRelationProvider {
    body: OriginalSourceScriptBody,
    parent: Arc<OriginalSourceCommandTransitionAdvice>,
    member: Arc<[NativeWord]>,
    input: tcl_model::input::ResolvedAnalysisInput,
    operand: NativeWord,
    namespace: tcl_core_types::ByteNamespacePath,
    slot: ByteCommandSlot,
    provider: ClassProvider,
    receiver: Arc<OriginalSourceClassDeclaration>,
}
impl LogicalSourceClassRelationProvider {
    #[must_use]
    pub fn operand(&self) -> &NativeWord {
        &self.operand
    }
    #[must_use]
    pub fn source_slot(&self) -> &ByteCommandSlot {
        match &self.provider {
            ClassProvider::Source(class) => class.source_slot(),
            ClassProvider::Registry(_) => &self.slot,
        }
    }
    pub fn matches_receiver(
        &self,
        analysis: &dyn crate::command_binding::BodyReport,
        class: &crate::declarations::ClassDef,
    ) -> bool {
        let Some(realm) = analysis.retained_command_realm() else {
            return false;
        };
        let Some(registry) = analysis.resolved_registry() else {
            return false;
        };
        let Some(current) = realm.source_bindings_ref().logical_class_relation_provider(
            &self.body,
            &self.member,
            &self.operand,
            &self.input,
            registry,
        ) else {
            return false;
        };
        current.namespace == self.namespace
            && current.slot == self.slot
            && current.provider == self.provider
            && analysis.resolved_input() == Some(&self.input)
            && self.input.has_logical_source_name_context()
            && self.parent.logical_source_input() == Some(&self.input)
            && self
                .parent
                .matches_source(self.operand.image(), self.input.lexer_config())
            && self.parent.matches_context(&self.input.context_registry())
            && self
                .body
                .matches_source(self.operand.image(), self.input.lexer_config())
            && analysis
                .matches_original_source_image(self.operand.image(), self.input.lexer_config())
            && self
                .receiver
                .logical_source_class(analysis)
                .is_some_and(|selected| std::ptr::eq(selected, class))
    }
    pub fn source_target<'a>(
        &self,
        analysis: &'a dyn crate::command_binding::BodyReport,
    ) -> Option<LogicalSourceClassRelationTarget<'a>> {
        match &self.provider {
            ClassProvider::Source(class) => class
                .logical_source_class(analysis)
                .map(LogicalSourceClassRelationTarget::Source),
            ClassProvider::Registry(_) => Some(LogicalSourceClassRelationTarget::Registry),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct LogicalClassRelationRequest {
    body: OriginalSourceScriptBody,
    parent: Arc<OriginalSourceCommandTransitionAdvice>,
    member: Arc<[NativeWord]>,
    input: tcl_model::input::ResolvedAnalysisInput,
    operand: NativeWord,
    value: Vec<u8>,
}
impl LogicalClassRelationRequest {
    fn capture(
        body: &OriginalSourceScriptBody,
        member: &[NativeWord],
        operand: &NativeWord,
        input: &tcl_model::input::ResolvedAnalysisInput,
    ) -> Option<Self> {
        input.has_logical_source_name_context().then_some(())?;
        let context = input.context_registry();
        let OriginalRegistrySource::SourceTransitions(parent) = body.source_words().source() else {
            return None;
        };
        if parent.logical_source_input() != Some(input)
            || !parent.matches_source(operand.image(), input.lexer_config())
            || !parent.matches_context(&context)
            || !body.matches_context(&context)
            || !body.matches_source(operand.image(), input.lexer_config())
        {
            return None;
        }
        let region = body.definition_member_region(&context, body.content_span())?;
        for command in region.complete_original_commands()? {
            region.checked_references(&command)?;
            if !super::body_effects::original_operand_effects(&command).is_empty() {
                return None;
            }
        }
        if region.original_command_words_at(member.first()?.span().start())? != member {
            return None;
        }
        let references = region.checked_references(member)?;
        let mut selected = references.iter().filter(|reference| {
            reference.kind() == tcl_registry::definer::MemberRefKind::Class
                && reference.original_word() == operand
        });
        let reference = selected.next()?;
        selected.next().is_none().then_some(())?;
        let value = tcl_syntax::word_rules::original_static_word_unicode_value(operand)?;
        (value.as_slice() == reference.value() && !value.contains(&0)).then_some(())?;
        Some(Self {
            body: body.clone(),
            parent: Arc::clone(parent),
            member: Arc::from(member),
            input: input.clone(),
            operand: operand.clone(),
            value,
        })
    }
}
#[derive(Clone, Copy)]
pub(super) struct LogicalClassRelationQuery<'a> {
    request: &'a LogicalClassRelationRequest,
    reply: &'a RefCell<ClassRelationObservation<LogicalSourceClassRelationProvider>>,
}
impl super::super::SourceCommandBindings {
    pub fn logical_class_relation_provider(
        &self,
        body: &OriginalSourceScriptBody,
        member: &[NativeWord],
        operand: &NativeWord,
        input: &tcl_model::input::ResolvedAnalysisInput,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<LogicalSourceClassRelationProvider> {
        let seed = self.original_source_transition_seed()?;
        let context = seed.source_context(registry)?;
        let request = LogicalClassRelationRequest::capture(body, member, operand, input)?;
        if request.parent.site().source != seed.origin || request.parent.config != seed.config {
            return None;
        }
        let reply = RefCell::new(ClassRelationObservation::Unobserved);
        seed.prepare_for_query(
            &context,
            OriginalSourceCataloguePurpose::CompletePrefix,
            Some(super::SourceAdviceQuery::LogicalClassRelation(
                LogicalClassRelationQuery {
                    request: &request,
                    reply: &reply,
                },
            )),
        )?;
        reply.into_inner().into_provider()
    }
}
impl AdviceInvocationContext<'_> {
    fn retain_requested_logical_class_relation(
        &self,
        invocation: AdviceInvocation<'_>,
        graph: &AdviceGraph,
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
    ) {
        let Some(super::SourceAdviceQuery::LogicalClassRelation(query)) = self.query else {
            return;
        };
        if invocation
            .native
            .first()
            .map(NativeWord::span)
            .map(tcl_lexer::Span::start)
            != Some(query.request.parent.site().offset)
        {
            return;
        }
        let receipt = (|| {
            let current = self.schema_advice(invocation, graph, schema)?;
            if current != *query.request.parent
                || !graph.uncertain_operations.is_empty()
                || !super::body_effects::original_operand_effects(invocation.native).is_empty()
            {
                return None;
            }
            let AdviceNamingPolicy::Logical(input) = &graph.policy else {
                return None;
            };
            if input != &query.request.input {
                return None;
            }
            let namespace = graph.logical_namespace.clone()?;
            let slot = graph.selected_head_key(&query.request.value)?;
            let provider = class_provider_at(graph, &slot, self.context)?;
            let receiver = self.source_class_declaration(graph, invocation, schema)?;
            Some(LogicalSourceClassRelationProvider {
                body: query.request.body.clone(),
                parent: Arc::clone(&query.request.parent),
                member: Arc::clone(&query.request.member),
                input: query.request.input.clone(),
                operand: query.request.operand.clone(),
                namespace,
                slot,
                provider,
                receiver,
            })
        })();
        query.reply.borrow_mut().retain(receipt);
    }
}

/// Conditional class-reference navigation at its genuine factory parent.
/// Source debts remain attached; external coordinates prove no loaded class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalSourceClassRelationCandidates {
    request: LogicalClassRelationRequest,
    namespace: tcl_core_types::ByteNamespacePath,
    provider: Option<ClassProvider>,
    external: Option<Vec<ByteCommandSlot>>,
    receiver: Arc<OriginalSourceClassDeclaration>,
    earlier_unknown_mutations: bool,
}

/// Source-only alternatives retained by the original relation lookup owner.
#[derive(Debug, Clone, Copy)]
pub enum LogicalSourceClassRelationTarget<'a> {
    /// One actual current source declaration selected in the parent document.
    Source(&'a crate::declarations::ClassDef),
    /// The genuine Registry class root has no source declaration target.
    Registry,
    /// Ordered external header coordinates, without source-loading authority.
    External(&'a [ByteCommandSlot]),
}

impl LogicalSourceClassRelationCandidates {
    /// Exact original Registry-class operand, independently of its display label.
    #[must_use]
    pub fn operand(&self) -> &NativeWord {
        &self.request.operand
    }

    /// Earlier unknown operations remain conditional source applicability debt.
    #[must_use]
    pub const fn has_earlier_unknown_mutations(&self) -> bool {
        self.earlier_unknown_mutations
    }

    /// Reissue the original lookup and reborrow its actual receiver/provider.
    /// A missing external inventory cannot become a known absent class.
    #[must_use]
    pub fn target<'a>(
        &'a self,
        analysis: &'a dyn crate::command_binding::BodyReport,
        receiver: &crate::declarations::ClassDef,
    ) -> Option<LogicalSourceClassRelationTarget<'a>> {
        analysis.logical_source_class_declaration(receiver)?;
        let realm = analysis.retained_command_realm()?;
        let registry = analysis.resolved_registry()?;
        let current =
            crate::command_binding::SourceCommandBindings::logical_class_relation_candidates(
                realm.source_bindings_ref(),
                &self.request.body,
                &self.request.member,
                &self.request.operand,
                &self.request.input,
                registry,
            )?;
        if current != *self
            || analysis.resolved_input() != Some(&self.request.input)
            || !analysis.matches_original_source_image(
                self.request.operand.image(),
                self.request.input.lexer_config(),
            )
            || !self
                .receiver
                .logical_source_class(analysis)
                .is_some_and(|class| std::ptr::eq(class, receiver))
        {
            return None;
        }
        match &self.provider {
            Some(ClassProvider::Source(class)) => {
                let class = class.logical_source_class(analysis)?;
                analysis.logical_source_class_declaration(class)?;
                Some(LogicalSourceClassRelationTarget::Source(class))
            }
            Some(ClassProvider::Registry(_)) => Some(LogicalSourceClassRelationTarget::Registry),
            None => self
                .external
                .as_deref()
                .map(LogicalSourceClassRelationTarget::External),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct LogicalClassRelationCandidatesQuery<'a> {
    request: &'a LogicalClassRelationRequest,
    reply: &'a RefCell<ClassRelationObservation<LogicalSourceClassRelationCandidates>>,
}

impl super::super::SourceCommandBindings {
    pub fn logical_class_relation_candidates(
        &self,
        body: &OriginalSourceScriptBody,
        member: &[NativeWord],
        operand: &NativeWord,
        input: &tcl_model::input::ResolvedAnalysisInput,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<LogicalSourceClassRelationCandidates> {
        let seed = self.original_source_transition_seed()?;
        let context = seed.source_context(registry)?;
        let request = LogicalClassRelationRequest::capture(body, member, operand, input)?;
        if request.parent.site().source != seed.origin || request.parent.config != seed.config {
            return None;
        }
        let reply = RefCell::new(ClassRelationObservation::Unobserved);
        seed.prepare_for_query(
            &context,
            OriginalSourceCataloguePurpose::CompletePrefix,
            Some(super::SourceAdviceQuery::LogicalClassRelationCandidates(
                LogicalClassRelationCandidatesQuery {
                    request: &request,
                    reply: &reply,
                },
            )),
        )?;
        reply.into_inner().into_provider()
    }
}

impl AdviceInvocationContext<'_> {
    fn retain_requested_logical_class_relation_candidates(
        &self,
        invocation: AdviceInvocation<'_>,
        graph: &AdviceGraph,
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
    ) {
        let Some(super::SourceAdviceQuery::LogicalClassRelationCandidates(query)) = self.query
        else {
            return;
        };
        if invocation
            .native
            .first()
            .map(NativeWord::span)
            .map(tcl_lexer::Span::start)
            != Some(query.request.parent.site().offset)
        {
            return;
        }
        let receipt = (|| {
            let current = self.schema_advice(invocation, graph, schema)?;
            if current != *query.request.parent
                || !super::body_effects::original_operand_effects(invocation.native).is_empty()
            {
                return None;
            }
            let AdviceNamingPolicy::Logical(input) = &graph.policy else {
                return None;
            };
            if input != &query.request.input {
                return None;
            }
            let namespace = graph.logical_namespace.clone()?;
            let provider = graph
                .selected_head_key(&query.request.value)
                .and_then(|slot| class_provider_at(graph, &slot, self.context));
            let external = if provider.is_none() {
                let coordinates = super::logical_navigation::logical_coordinates(
                    graph,
                    &namespace,
                    &query.request.value,
                )?;
                Some(super::logical_navigation::external_header_candidates(
                    graph,
                    &query.request.value,
                    &coordinates,
                )?)
            } else {
                None
            };
            Some(LogicalSourceClassRelationCandidates {
                request: query.request.clone(),
                namespace,
                provider,
                external,
                receiver: self.source_class_declaration(graph, invocation, schema)?,
                earlier_unknown_mutations: !graph.uncertain_operations.is_empty(),
            })
        })();
        query.reply.borrow_mut().retain(receipt);
    }
}

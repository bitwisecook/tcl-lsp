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

//! Shared original source interpretation and its complete reuse boundary.

use crate::command_binding::SourceOriginLexical;
use std::sync::Arc;
use tcl_registry::facts::FactView;

use super::{
    ModuleCommandBindings, SourceAnalysisEntry, SourceAnalysisOptions, SourceCommandBindings,
};
use crate::command_binding::ir::{Module, Procedure, TopLevelKind};
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::command_binding::ir_facts::ModuleBinding;
use tcl_names::variable::VariableExecutionFrame;
use tcl_registry::RegistrySemanticKey;

impl SourceCommandBindings {
    /// Match only this collector's genuine original analysis-owner attachment.
    pub(crate) fn owns_original_analysis_attachment(
        &self,
        tokens: &crate::command_binding::ir::CommandTokens,
    ) -> bool {
        tokens
            .source_binding()
            .and_then(|binding| binding.original_analysis_owner.as_ref())
            .zip(self.original_analysis_owner.as_ref())
            .is_some_and(|(actual, original)| Arc::ptr_eq(actual, original))
    }
}

/// Borrowed report-only evidence; it supplies no source or execution permission.
pub struct InheritedEmptyInstalledReportCustody<'a> {
    _body: &'a Procedure,
}

/// Immutable command-effect projection of the interpretation used by lowering.
/// Changing any original input withdraws reuse and reaches the same source owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetainedSourceModuleBindings {
    source: tcl_lexer::SourceImage,
    entry: SourceAnalysisEntry,
    supplied_source: Option<SuppliedSourceAnalysisIssuance>,
    grammar: tcl_lexer::LexerConfig,
    namespace: String,
    native_namespace: Option<tcl_core_types::ByteNamespacePath>,
    namespace_context: Option<tcl_names::namespace::SourceNamespaceKey>,
    kind: TopLevelKind,
    registry: RegistrySemanticKey,
    observed: ModuleCommandBindings,
    pub(super) positioned: Arc<SourceCommandBindings>,
    procedures: std::collections::BTreeMap<
        crate::command_binding::ir::ProcedureId,
        OriginalProcedureSource,
    >,
    installed_procedures: std::collections::BTreeMap<
        crate::command_binding::ir::ProcedureId,
        OriginalProcedureSource,
    >,
    methods:
        std::collections::BTreeMap<crate::command_binding::ir::ProcedureId, OriginalMethodSource>,
    realms: ModuleRealmMemo,
}

type ModuleRealmMemoEntry = (
    RegistrySemanticKey,
    Option<tcl_model::input::ResolvedAnalysisInput>,
    Arc<crate::realm::CommandBindingRealm>,
);

/// The document realm over `positioned`, built once per command store and
/// metadata input instead of once per query: a fresh realm starts with empty
/// advice caches, so rebuilding it re-prepared the whole-program advice tape
/// for every command. Derived state only; not part of the identity.
#[derive(Clone, Default)]
pub(crate) struct ModuleRealmMemo(Arc<std::sync::Mutex<Vec<ModuleRealmMemoEntry>>>);

impl std::fmt::Debug for ModuleRealmMemo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ModuleRealmMemo")
    }
}

impl PartialEq for ModuleRealmMemo {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for ModuleRealmMemo {}

impl RetainedSourceModuleBindings {
    /// The analyser settings that the source was compiled with.
    #[must_use]
    pub fn analyser_source_settings(
        &self,
    ) -> Option<&tcl_model::input::OriginalAnalyserSourceSettings> {
        self.entry.analyser_source_settings.as_deref()
    }

    /// Whether `name` reaches only a document-declared command in the
    /// module's observed command world
    /// ([`ModuleCommandBindings::names_only_a_declared_command`]).
    #[must_use]
    pub fn names_only_a_declared_command(
        &self,
        name: &str,
        namespace: &tcl_names::namespace::SourceNamespaceKey,
    ) -> bool {
        self.observed.names_only_a_declared_command(name, namespace)
    }

    /// A representation observer can see changes to any producer that reaches
    /// it, including through aliases or shared objects in other bodies.
    #[must_use]
    pub fn observes_value_representation(&self, module: &Module, registry: FactView<'_>) -> bool {
        let observes = |name: &str| {
            registry.get(name).is_some_and(|spec| {
                spec.representation_effect == Some(tcl_registry::RepresentationEffect::ObserveValue)
            })
        };
        let recorded_observer =
            self.positioned_for_module(module, registry)
                .is_some_and(|bindings| {
                    bindings.origin_points.values().flatten().any(|point| {
                        point.dispatch
                            && point
                                .original_dispatch_binding()
                                .proved_handler_target()
                                .is_some_and(|target| {
                                    target.registry_backed && observes(&target.command)
                                })
                    })
                });
        if recorded_observer {
            return true;
        }

        // An original point can be unavailable inside a conditional or
        // interpolated command. A written observer is sufficient to withhold
        // source rewrites without claiming that the invocation will run.
        let bodies = std::iter::once(&module.top_level)
            .chain(module.procedures.values().map(|p| &p.body))
            .chain(module.body_lowerings().map(|(_, p)| &p.body))
            .chain(module.methods.values().map(|m| &m.body));
        bodies.into_iter().any(|body| {
            let mut found = false;
            crate::command_binding::ir::for_each_statement(body, &mut |statement| {
                if found {
                    return;
                }
                if let Some(tokens) = statement.tokens() {
                    let config = tokens.native_lexer_config(module.lexer_config.nested());
                    found = tokens.argv_texts.first().is_some_and(|head| observes(head))
                        || crate::word_subst::lifted_calls(Some(tokens), config)
                            .iter()
                            .any(|call| observes(&call.command));
                }
            });
            found
        })
    }

    /// Whether every declaration-time walk of the procedure `identity` left
    /// the command world unchanged ([`SourceCommandBindings::procedure_preserves_command_world`]).
    #[must_use]
    pub fn procedure_preserves_command_world(&self, identity: &str) -> Option<bool> {
        self.positioned.procedure_preserves_command_world(identity)
    }

    /// Every world-preserving procedure with its formals
    /// ([`SourceCommandBindings::world_preserving_procedures`]).
    pub fn world_preserving_procedures(
        &self,
    ) -> impl Iterator<Item = (&str, &[tcl_syntax::formal_params::FormalParameter])> {
        self.positioned.world_preserving_procedures()
    }

    /// The shared document realm for `module`, validated exactly as
    /// [`Self::positioned_for_module`] validates the bindings it wraps.
    pub(crate) fn document_realm_for_module(
        &self,
        module: &Module,
        registry: FactView<'_>,
        build: impl FnOnce(&SourceCommandBindings) -> crate::realm::CommandBindingRealm,
    ) -> Option<Arc<crate::realm::CommandBindingRealm>> {
        let bindings = self.positioned_for_module(module, registry)?;
        let key = registry.snapshot().semantic_key();
        let input = &module.source_metadata_input;
        let find = |entries: &[(
            RegistrySemanticKey,
            Option<tcl_model::input::ResolvedAnalysisInput>,
            Arc<crate::realm::CommandBindingRealm>,
        )]| {
            entries
                .iter()
                .find(|(owned, owned_input, _)| owned == &key && owned_input == input)
                .map(|(_, _, realm)| Arc::clone(realm))
        };
        if let Some(realm) = find(
            &self
                .realms
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        ) {
            return Some(realm);
        }
        let realm = Arc::new(build(bindings));
        let mut entries = self
            .realms
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(retained) = find(&entries) {
            return Some(retained);
        }
        if entries.len() < 4 {
            entries.push((key, input.clone(), Arc::clone(&realm)));
        }
        Some(realm)
    }
}

/// Original header and body coordinates retained by the real Module producer.
/// This source signature supplies no entered procedure or native frame.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OriginalProcedureSource {
    body_kind: crate::command_binding::ir::ProcedureBodyKind,
    publication: Option<crate::signature_scan::scope::SignatureSourceCommand>,
    declaration_site: Option<tcl_names::command::CommandAllocationSite>,
    name: String,
    qualified_name: String,
    parameters: Vec<String>,
    parameters_text: String,
    declaration: tcl_lexer::Span,
    body_offset: u32,
    body_text: Option<String>,
    namespace: Option<Box<tcl_names::namespace::SourceNamespaceKey>>,
    body_source: Option<Arc<tcl_names::origin::ExecutedScriptSource>>,
    statements: Vec<tcl_lexer::Span>,
}

impl OriginalProcedureSource {
    fn retain(procedure: &Procedure) -> Self {
        Self {
            body_kind: procedure.body_kind,
            publication: procedure.publication.clone(),
            declaration_site: procedure.declaration_site.clone(),
            name: procedure.name.clone(),
            qualified_name: procedure.qualified_name.clone(),
            parameters: procedure.params.clone(),
            parameters_text: procedure.params_raw.clone(),
            declaration: procedure.span,
            body_offset: procedure.body_offset,
            body_text: procedure.body_source.clone(),
            namespace: procedure.body.namespace_context.clone(),
            body_source: procedure.body.executed_source.clone(),
            statements: procedure
                .body
                .statements
                .iter()
                .map(crate::command_binding::ir::Statement::span)
                .collect(),
        }
    }

    fn matches(&self, procedure: &Procedure) -> bool {
        self.qualified_name == procedure.qualified_name && self.matches_summary(procedure)
    }

    fn matches_summary(&self, procedure: &Procedure) -> bool {
        self.body_kind == procedure.body_kind
            && self.publication == procedure.publication
            && self.declaration_site == procedure.declaration_site
            && self.name == procedure.name
            && self.parameters == procedure.params
            && self.parameters_text == procedure.params_raw
            && self.declaration == procedure.span
            && self.body_offset == procedure.body_offset
            && self.body_text == procedure.body_source
            && self.namespace == procedure.body.namespace_context
            && self.body_source == procedure.body.executed_source
            && self.statements.iter().copied().eq(procedure
                .body
                .statements
                .iter()
                .map(crate::command_binding::ir::Statement::span))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OriginalMethodSource {
    definition_scope: Option<crate::command_binding::ir::ProcedureId>,
    kind: crate::command_binding::ir::MethodKind,
    declaration: Option<tcl_lexer::Span>,
    parameters: Vec<String>,
    execution_namespace: crate::command_binding::ir::ExecutionNamespace,
    body: Arc<crate::command_binding::ir::Script>,
    receiver_context:
        Option<Arc<super::original_receiver_body_context::OriginalReceiverBodyContext>>,
    original_parameters: Option<Arc<super::formal_topology::OriginalFormalTopology>>,
}

impl OriginalMethodSource {
    fn retain(method: &crate::command_binding::ir::MethodDef) -> Self {
        Self {
            definition_scope: method.definition_scope,
            kind: method.kind,
            declaration: method.span,
            parameters: method.params.clone(),
            execution_namespace: method.execution_namespace.clone(),
            body: Arc::new(method.body.clone()),
            receiver_context: method.facts.original_receiver_context.clone(),
            original_parameters: method.facts.original_parameters.clone(),
        }
    }

    fn matches(&self, method: &crate::command_binding::ir::MethodDef) -> bool {
        self.definition_scope == method.definition_scope
            && self.kind == method.kind
            && self.declaration == method.span
            && self.parameters == method.params
            && self.execution_namespace == method.execution_namespace
            && self.body.as_ref() == &method.body
            && self.receiver_context == method.facts.original_receiver_context
            && self.original_parameters == method.facts.original_parameters
    }
}

/// Issued only when lowering chooses the supplied-document factory itself.
/// An equal explicit entry is not an issuance of this source-analysis intent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuppliedSourceAnalysisIssuance {
    input: tcl_model::input::ResolvedAnalysisInput,
    entry: SourceAnalysisEntry,
    grammar: tcl_lexer::LexerConfig,
    registry: RegistrySemanticKey,
}

impl SuppliedSourceAnalysisIssuance {
    #[must_use]
    pub fn issue(
        registry: FactView<'_>,
        input: &tcl_model::input::ResolvedAnalysisInput,
        config: tcl_lexer::LexerConfig,
        profile: Option<&tcl_dialect::DialectProfile>,
        settings: Option<&Arc<tcl_model::input::OriginalAnalyserSourceSettings>>,
        declared_commands: Option<&tcl_registry::model::DeclaredSurface>,
    ) -> (SourceAnalysisEntry, Self) {
        let mut entry = SourceAnalysisEntry::for_supplied_source(registry, input, config, profile);
        entry.analyser_source_settings = settings.cloned();
        entry.declared_commands = declared_commands.cloned();
        let options = entry.options();
        let grammar = options.native_lexer_config(config);
        let dialect = options.source_invocation_dialect(grammar);
        let policy = options.execution_name_policy();
        let mut effective = entry.clone();
        effective.invocation_dialect = dialect;
        effective.execution_name_policy = policy;
        let issued = Self {
            input: input.clone(),
            entry: effective,
            grammar,
            registry: registry.snapshot().semantic_key(),
        };
        (entry, issued)
    }

    fn matches(&self, module: &Module, registry: FactView<'_>) -> bool {
        self.registry == registry.snapshot().semantic_key()
            && self.grammar == module.native_lexer_config()
            && self.entry == module.facts.source_entry
            && module.source_metadata_input.as_ref() == Some(&self.input)
            && self.entry.metadata_context.source_analysis_input() == Some(&self.input)
    }
}

/// Conditional fresh Native source analysis under its original interpreter.
/// This grants no runtime entry, physical store or completed invocation.
pub struct FreshNativeSourceAnalysis<'a> {
    retained: &'a RetainedSourceModuleBindings,
    input: &'a tcl_model::input::ResolvedAnalysisInput,
    registry: FactView<'a>,
}

impl FreshNativeSourceAnalysis<'_> {
    #[must_use]
    pub fn matches_tokens(
        &self,
        tokens: &crate::command_binding::ir::CommandTokens,
        metadata: crate::registry_invocation::InvocationMetadataContext<'_>,
    ) -> bool {
        self.retained.owns_original_analysis_attachment(tokens)
            && metadata.matches_registry(self.registry)
            && metadata.source_analysis_input().is_some_and(|input| {
                input == self.input || input == &self.input.for_nested_source()
            })
    }
}

impl RetainedSourceModuleBindings {
    /// Project the original fresh-document source contract, never an execution entry.
    #[must_use]
    pub fn fresh_native_source_analysis<'a>(
        &'a self,
        module: &'a Module,
        registry: FactView<'a>,
    ) -> Option<FreshNativeSourceAnalysis<'a>> {
        let positioned = self.positioned_for_module(module, registry)?;
        let input = self.entry.metadata_context.source_analysis_input()?;
        if self.kind != TopLevelKind::Script
            || positioned.original_analysis_owner.is_none()
            || input.has_logical_source_name_context()
            || input.has_hosted_source_name_context()
            || tcl_native_model::InvocationDialect::of_profile(input.unit_profile())
                .native_name_protocol()
                .is_none()
            || self.entry.native_entry.is_some()
            || self.entry.source_point_entry.is_some()
            || self.entry.unknown_entry
            || self.entry.logical_source_input.is_some()
            || self.entry.vendor_source_input.is_some()
        {
            return None;
        }
        self.supplied_source
            .as_ref()?
            .matches(module, registry)
            .then_some(())?;
        Some(FreshNativeSourceAnalysis {
            retained: self,
            input,
            registry,
        })
    }

    /// Reborrow the actual immutable CU-side attachment for full-report
    /// capture only. This grants no module, body, lookup or runtime authority.
    #[must_use]
    pub fn matches_full_report_capture_owner(
        &self,
        image: &tcl_lexer::SourceImage,
        input: &tcl_model::input::ResolvedAnalysisInput,
        registry: FactView<'_>,
        owner: &Arc<super::OriginalSourceAnalysisOwner>,
    ) -> bool {
        self.source == *image
            && self.grammar == input.lexer_config()
            && self.entry.metadata_context.source_analysis_input() == Some(input)
            && self.registry == registry.snapshot().semantic_key()
            && self
                .positioned
                .original_analysis_owner()
                .is_some_and(|actual| Arc::ptr_eq(actual, owner))
            && owner.matches(&self.positioned, input)
            && self
                .positioned
                .matches_original_source_image(image, input.lexer_config())
    }

    pub fn retain(
        bindings: &SourceCommandBindings,
        module: &Module,
        registry: FactView<'_>,
        supplied_source: Option<&SuppliedSourceAnalysisIssuance>,
    ) -> Option<Arc<Self>> {
        if bindings.root_origin.as_ref()?.source_image() != &module.source
            || bindings.lexer_config != Some(module.native_lexer_config())
            || bindings.compilation_scope != module.source_entry().compilation_scope
        {
            return None;
        }
        Some(Arc::new(Self {
            source: module.source.clone(),
            entry: module.source_entry().clone(),
            supplied_source: supplied_source
                .filter(|issued| issued.matches(module, registry))
                .cloned(),
            grammar: module.native_lexer_config(),
            namespace: module.top_level_namespace.clone(),
            native_namespace: module.native_namespace.clone(),
            namespace_context: module.top_level_namespace_context.clone(),
            kind: module.top_level_kind,
            registry: registry.snapshot().semantic_key(),
            observed: bindings.module_projection(module),
            positioned: Arc::new(bindings.clone()),
            procedures: module
                .original_source_procedure_bodies()
                .map(|(name, procedure)| (*name, OriginalProcedureSource::retain(procedure)))
                .collect(),
            installed_procedures: module
                .installed_procedure_body_units
                .keys()
                .filter(|id| module.procedure_ids.owns(**id))
                .filter_map(|id| {
                    module
                        .body_lowering(id)
                        .map(|procedure| (*id, OriginalProcedureSource::retain(procedure)))
                })
                .collect(),
            methods: module
                .methods
                .iter()
                .filter(|(id, _)| module.procedure_ids.owns(**id))
                .map(|(id, method)| (*id, OriginalMethodSource::retain(method)))
                .collect(),
            realms: ModuleRealmMemo::default(),
        }))
    }

    /// Check the same exact original Module inputs without deriving a clone.
    /// This is a source-owner join, independently of any reached dispatch.
    #[must_use]
    pub fn matches_module(&self, module: &Module, registry: FactView<'_>) -> bool {
        self.source == module.source
            && self.entry == module.facts.source_entry
            && self.entry.metadata_context.source_analysis_input()
                == module.source_metadata_input.as_ref()
            && self.grammar == module.native_lexer_config()
            && self.namespace == module.top_level_namespace
            && self.native_namespace == module.native_namespace
            && self.namespace_context == module.top_level_namespace_context
            && self.kind == module.top_level_kind
            && self.registry == registry.snapshot().semantic_key()
    }

    /// Original top-level source namespace for artifact geometry. Reporting
    /// labels cannot select it; runtime admission remains independent.
    #[must_use]
    pub fn original_top_namespace_for_module(
        &self,
        module: &Module,
        registry: FactView<'_>,
    ) -> Option<&tcl_names::namespace::SourceNamespaceKey> {
        (self.source == module.own_source()
            && self.entry == module.facts.source_entry
            && self.entry.metadata_context.source_analysis_input()
                == module.source_metadata_input.as_ref()
            && self.grammar == module.native_lexer_config()
            && self.native_namespace == module.native_namespace
            && self.namespace_context == module.top_level_namespace_context
            && self.kind == module.top_level_kind
            && self.registry == registry.snapshot().semantic_key()
            && module.registry_snapshot.as_ref()?.semantic_key() == self.registry
            && self
                .positioned
                .matches_original_source_image(&self.source, self.grammar))
        .then_some(())?;
        self.namespace_context.as_ref()
    }

    /// Borrow the exact positioned interpretation from the original Lowerer.
    /// An absent or changed Module input is terminal for this projection;
    /// independent source interpretation has its own explicit ingress.
    pub fn positioned_for_module(
        &self,
        module: &Module,
        registry: FactView<'_>,
    ) -> Option<&SourceCommandBindings> {
        self.positioned_owner_for_module(module, registry)
            .map(Arc::as_ref)
    }

    /// Whether every run of the command `tokens` fails in evaluating its words
    /// (`list $unset`), so that the command itself never runs.
    #[must_use]
    pub fn words_always_fail(
        &self,
        module: &Module,
        registry: FactView<'_>,
        tokens: &crate::command_binding::ir::CommandTokens,
    ) -> bool {
        self.positioned_for_module(module, registry)
            .is_some_and(|bindings| bindings.original_arguments_rejected_before_handler(tokens))
    }

    /// Borrow the same validated immutable owner for a non-owning read receipt.
    #[must_use]
    pub fn positioned_owner_for_module(
        &self,
        module: &Module,
        registry: FactView<'_>,
    ) -> Option<&Arc<SourceCommandBindings>> {
        // naming.source.retained-positioned-command-realm
        // docs/design/analysis/name-resolution-proofs/retained-positioned-command-realm.md
        if !self.matches_module(module, registry)
            || module.registry_snapshot.as_ref()?.semantic_key() != self.registry
            || !self
                .positioned
                .matches_original_source_image(&module.source, self.grammar)
        {
            return None;
        }
        Some(&self.positioned)
    }

    /// Report-only custody of an allocated declaration in this exact inherited
    /// child. Generic authored/loaded body membership and runtime entry remain
    /// independent; equal text cannot replace the sealed incoming point.
    #[must_use]
    pub fn matches_inherited_point_report_body(
        &self,
        module: &Module,
        registry: FactView<'_>,
        id: crate::command_binding::ir::ProcedureId,
        body: &Procedure,
    ) -> bool {
        let Some(positioned) = self.positioned_for_module(module, registry) else {
            return false;
        };
        let Some(input) = module.source_metadata_input.as_ref() else {
            return false;
        };
        let Some(point) = positioned.original_inherited_source_entry() else {
            return false;
        };
        let Some(root) = positioned.source_origin() else {
            return false;
        };
        let Some(allocation) = module.original_declaration_body_units.get(&id) else {
            return false;
        };
        if point.conditional_region().is_some()
            || module.source_entry().source_point_entry.as_ref() != Some(point)
            || point.input() != input
            || module.source_entry().native_entry.is_some()
            || input.has_hosted_source_name_context()
            || !positioned
                .original_analysis_owner()
                .is_some_and(|owner| owner.matches(positioned, input))
            || !matches!(root.kind(), tcl_names::origin::SourceOriginKind::InheritedPoint { parent, source }
                if parent == &point.source_origin() && source == &module.source)
            || !module.procedure_ids.owns(id)
            || body.body_kind != crate::command_binding::ir::ProcedureBodyKind::OriginalDeclaration
            || !module
                .body_units
                .get(&id)
                .is_some_and(|held| std::ptr::eq(held, body))
            || body.declaration_site.as_ref() != Some(&allocation.site)
            || !Arc::ptr_eq(&allocation.site.source, root)
            || body.publication.is_some()
        {
            return false;
        }
        let Some(source) = body.body.executed_source.as_ref() else {
            return false;
        };
        let mut matching = positioned.procedure_implementation_bodies().filter(|card| {
            card.allocation == allocation
                && card.allocation.command == body.name
                && card.source == source.as_ref()
                && Arc::ptr_eq(&card.source.origin, &source.origin)
                && body.body.namespace_context.as_deref() == Some(card.namespace_key)
                && body.body_offset == card.source.base()
                && body.body_source.as_deref() == card.source.try_text().ok()
                && body.span.start() == card.source.base()
                && body
                    .span
                    .end()
                    .checked_sub(body.span.start())
                    .and_then(|length| usize::try_from(length).ok())
                    == Some(card.source.text.len())
                && card
                    .parameters
                    .iter()
                    .map(|parameter| parameter.name.as_str())
                    .eq(body.params.iter().map(String::as_str))
                && body.params_raw
                    == tcl_syntax::formal_params::canonical_formal_list(card.parameters)
        });
        matching.next().is_some() && matching.next().is_none()
    }

    /// Issue custody only for an empty installed body in this exact inherited child.
    /// The current singleton card and retained summary remain independently required.
    #[must_use]
    pub fn inherited_empty_installed_report_custody<'a>(
        &'a self,
        module: &'a Module,
        registry: FactView<'_>,
        id: crate::command_binding::ir::ProcedureId,
        body: &'a Procedure,
    ) -> Option<InheritedEmptyInstalledReportCustody<'a>> {
        let positioned = self.positioned_for_module(module, registry)?;
        let input = module.source_metadata_input.as_ref()?;
        let point = positioned.original_inherited_source_entry()?;
        let root = positioned.source_origin()?;
        let allocation = module.installed_procedure_body_units.get(&id)?;
        if point.conditional_region().is_some()
            || module.source_entry().source_point_entry.as_ref() != Some(point)
            || point.input() != input
            || module.source_entry().native_entry.is_some()
            || input.has_hosted_source_name_context()
            || !positioned
                .original_analysis_owner()
                .is_some_and(|owner| owner.matches(positioned, input))
            || !matches!(root.kind(), tcl_names::origin::SourceOriginKind::InheritedPoint { parent, source }
                if parent == &point.source_origin() && source == &module.source)
            || !module.procedure_ids.owns(id)
            || body.body_kind != crate::command_binding::ir::ProcedureBodyKind::Installed
            || !module
                .body_units
                .get(&id)
                .is_some_and(|held| std::ptr::eq(held, body))
            || body.declaration_site.as_ref() != Some(&allocation.site)
            || !Arc::ptr_eq(&allocation.site.source, root)
            || !body.span.is_empty()
            || !self.matches_installed_procedure_summary(id, body)
        {
            return None;
        }
        let source = body.body.executed_source.as_ref()?;
        if !source.text.bytes().is_empty() {
            return None;
        }
        let cards = positioned.installed_procedure_body_units();
        let mut matching = cards.iter().filter(|card| {
            &card.allocation == allocation
                && card.allocation.command == body.name
                && &card.source == source.as_ref()
                && Arc::ptr_eq(&card.source.origin, &source.origin)
                && body.body.namespace_context.as_deref() == Some(&card.namespace_key)
                && body.body_offset == card.source.base()
                && body.body_source.as_deref() == card.source.try_text().ok()
                && body.span.start() == card.source.base()
                && body
                    .span
                    .end()
                    .checked_sub(body.span.start())
                    .and_then(|length| usize::try_from(length).ok())
                    == Some(card.source.text.len())
                && card
                    .parameters
                    .iter()
                    .map(|parameter| parameter.name.as_str())
                    .eq(body.params.iter().map(String::as_str))
                && body.params_raw
                    == tcl_syntax::formal_params::canonical_formal_list(&card.parameters)
        });
        (matching.next().is_some() && matching.next().is_none())
            .then_some(InheritedEmptyInstalledReportCustody { _body: body })
    }

    /// Reborrow the selected source `ParamList` topology for one procedure
    /// still owned by this exact Module. Report names and raw parameter text
    /// never substitute for the original selected declaration layout.
    pub(crate) fn original_procedure_formals_for_module(
        &self,
        module: &Module,
        body_id: crate::command_binding::ir::ProcedureId,
        registry: FactView<'_>,
    ) -> Option<crate::signature_scan::formal_parameters::SourceProcedureFormalTopology> {
        let positioned = self.positioned_for_module(module, registry)?;
        let (_, procedure) = module
            .original_source_procedure_bodies()
            .find(|(id, _)| **id == body_id)?;
        let retained = self.procedures.get(&body_id)?;
        if !retained.matches(procedure)
            || !matches!(
                procedure.body_kind,
                crate::command_binding::ir::ProcedureBodyKind::Named
                    | crate::command_binding::ir::ProcedureBodyKind::OriginalDeclaration
            )
        {
            return None;
        }
        let site = procedure.declaration_site.as_ref()?;
        if site.source.source_image() != &module.source {
            return None;
        }
        if let Some(input) = module
            .source_metadata_input
            .as_ref()
            .filter(|input| input.has_logical_source_name_context())
        {
            return positioned
                .original_logical_formal_topology_at(site, registry, input)
                .map(crate::signature_scan::formal_parameters::SourceProcedureFormalTopology::Logical);
        }
        positioned
            .original_procedure_formals_at(site, registry)
            .map(crate::signature_scan::formal_parameters::SourceProcedureFormalTopology::Native)
    }

    /// Exact Module-issued source body for MAY summaries. Reporting labels
    /// do not change the retained original header, body or statement geometry.
    #[must_use]
    pub fn matches_original_procedure_summary(
        &self,
        id: crate::command_binding::ir::ProcedureId,
        procedure: &Procedure,
    ) -> bool {
        let Some(original) = self.procedures.get(&id) else {
            return false;
        };
        original.matches_summary(procedure)
    }

    /// Whether a summary body still matches the source issued under its ID,
    /// as an original procedure or as an installed recovered body.
    #[must_use]
    pub fn matches_summary_body(
        &self,
        id: crate::command_binding::ir::ProcedureId,
        procedure: &Procedure,
    ) -> bool {
        self.matches_original_procedure_summary(id, procedure)
            || self.matches_installed_procedure_summary(id, procedure)
    }

    /// Installed analysis source under its separately issued body ID.
    #[must_use]
    pub fn matches_installed_procedure_summary(
        &self,
        id: crate::command_binding::ir::ProcedureId,
        procedure: &Procedure,
    ) -> bool {
        procedure.body_kind == crate::command_binding::ir::ProcedureBodyKind::Installed
            && self
                .installed_procedures
                .get(&id)
                .is_some_and(|original| original.matches(procedure))
    }

    /// Original issued method header and body coordinates, without a receiver entry.
    #[must_use]
    pub fn matches_original_method_summary(
        &self,
        id: crate::command_binding::ir::ProcedureId,
        method: &crate::command_binding::ir::MethodDef,
    ) -> bool {
        self.methods
            .get(&id)
            .is_some_and(|original| original.matches(method))
    }

    /// Conditional Logical declaration coordinate under this exact issued body.
    /// This source slot supplies no Native publication or entered invocation.
    #[must_use]
    pub fn original_logical_source_slot_for_body(
        &self,
        module: &Module,
        body: crate::command_binding::ir::ProcedureId,
        registry: FactView<'_>,
    ) -> Option<tcl_names::command::SourceCommandKey> {
        if !module.procedure_ids.owns(body) {
            return None;
        }
        let positioned = self.positioned_for_module(module, registry)?;
        let input = module.source_metadata_input.as_ref()?;
        input.has_logical_source_name_context().then_some(())?;
        let (_, procedure) = module
            .original_source_procedure_bodies()
            .find(|(id, _)| **id == body)?;
        self.matches_original_procedure_summary(body, procedure)
            .then_some(())?;
        let original_slot = |id, procedure: &Procedure| {
            let site = procedure.declaration_site.as_ref()?;
            Arc::ptr_eq(&site.source, positioned.root_origin.as_ref()?).then_some(())?;
            if let Some(card) = module
                .facts
                .original_logical_declaration_body_units
                .get(&id)
            {
                card.matches_procedure(module, procedure).then_some(())?;
                Some(tcl_names::command::SourceCommandKey::authored(
                    tcl_syntax::naming::authored_source_command_spelling(
                        card.summary_coordinate(),
                    )?,
                ))
            } else {
                positioned.original_logical_procedure_source_slot(procedure, registry, input)
            }
        };
        let slot = original_slot(body, procedure)?;
        let count = module
            .original_source_procedure_bodies()
            .filter(|(id, candidate)| original_slot(**id, candidate).as_ref() == Some(&slot))
            .count();
        (count == 1).then_some(slot)
    }

    #[must_use]
    pub fn owns_original_analysis_attachment(
        &self,
        tokens: &crate::command_binding::ir::CommandTokens,
    ) -> bool {
        tokens
            .source_binding()
            .and_then(|binding| binding.original_analysis_owner.as_ref())
            .zip(self.positioned.original_analysis_owner.as_ref())
            .is_some_and(|(actual, original)| Arc::ptr_eq(actual, original))
    }

    #[cfg(debug_assertions)]
    pub(crate) fn trace_original_body_compiler_census(
        &self,
        body: crate::command_binding::ir::ProcedureId,
        span: tcl_lexer::Span,
        input: &tcl_model::input::ResolvedAnalysisInput,
        registry: FactView<'_>,
    ) {
        self.positioned
            .trace_original_body_compiler_census(body, span, input, registry);
    }

    /// Independent source-syntax observations from the original compiler.
    /// Runtime and Native attachment remain unchanged and may be unavailable.
    pub(crate) fn original_compiler_syntax_alternatives<'a>(
        &'a self,
        tokens: &crate::command_binding::ir::CommandTokens,
        input: &tcl_model::input::ResolvedAnalysisInput,
        registry: FactView<'_>,
    ) -> Option<Vec<super::compiler_inventory::OriginalCompilerArgumentSyntax<'a>>> {
        if !self.owns_original_analysis_attachment(tokens)
            || self.grammar != input.lexer_config()
            || self.registry != registry.snapshot().semantic_key()
            || self.entry.metadata_context.source_analysis_input() != Some(input)
            || !self
                .positioned
                .matches_original_source_image(&self.source, self.grammar)
        {
            return None;
        }
        self.positioned
            .original_compiler_syntax_alternatives(tokens, input, registry)
    }

    /// Authenticate the complete written source carrier under this Module's
    /// original interpretation. This supplies source ownership independently of
    /// compiler visitation, Native handler admission and read/store receipts.
    #[must_use]
    pub fn owns_original_tokens(&self, tokens: &crate::command_binding::ir::CommandTokens) -> bool {
        // naming.source.original-direct-token-owner
        // docs/design/analysis/name-resolution-proofs/original-direct-token-owner.md
        let Some(binding) = tokens.source_binding() else {
            return false;
        };
        if !self.owns_original_analysis_attachment(tokens)
            || binding.original_written_words.is_none()
            || !tokens.original_words_match_argv_text()
        {
            return false;
        }
        let Some(config) = binding.original_lexer_config_for_tokens(tokens) else {
            return false;
        };
        let Some(site) = binding.invocation_site() else {
            return false;
        };
        let Some(snapshot) = binding.lookup_state.as_ref() else {
            return false;
        };
        config == self.grammar
            && site.source.source_image() == &self.source
            && self.positioned.root_origin.as_ref() == Some(&site.source)
            && snapshot.state.current_source_origin.as_ref() == Some(&site.source)
            && snapshot.state.baseline == self.observed.baseline
    }

    /// Exact original declaration geometry in this current issued body. Its
    /// source preview supplies no reached invocation, frame or stored value.
    #[must_use]
    pub fn owns_original_body_tokens(
        &self,
        module: &Module,
        body: crate::command_binding::ir::ProcedureId,
        tokens: &crate::command_binding::ir::CommandTokens,
        registry: FactView<'_>,
    ) -> bool {
        let Some(input) = module.source_metadata_input.as_ref() else {
            return false;
        };
        let Some((_, procedure)) = module
            .original_source_procedure_bodies()
            .find(|(id, _)| **id == body)
        else {
            return false;
        };
        let Some(binding) = tokens.source_binding() else {
            return false;
        };
        if !self.matches_module(module, registry)
            || !self.matches_original_procedure_summary(body, procedure)
            || !self.owns_original_analysis_attachment(tokens)
            || !input.has_logical_source_name_context()
            || tokens.synthetic.is_some()
            || !tokens.original_words_match_argv_text()
            || binding.lookup_state.is_some()
            || binding.has_original_native_source_command()
        {
            return false;
        }
        if binding.has_original_logical_source_advice() {
            let Some(card) = module
                .facts
                .original_logical_declaration_body_units
                .get(&body)
            else {
                return false;
            };
            if !card.matches_procedure(module, procedure) {
                return false;
            }
            let Some(words) = binding.original_logical_source_words(tokens, input, registry) else {
                return false;
            };
            let crate::registry_invocation::source_structure::OriginalRegistrySource::SourceTransitions(advice) = words.source() else {
                return false;
            };
            let Some(scope) = advice.logical_source_scope() else {
                return false;
            };
            return Arc::ptr_eq(&advice.site().source, &card.site().source)
                && std::ptr::eq(scope.scope_body(), card.scope().scope_body())
                && scope.matches_input(input)
                && scope.owns_words(advice.original_words());
        }
        let Some(metadata) = binding.original_declaration_metadata_for_source(tokens, registry)
        else {
            return false;
        };
        if metadata
            .source_analysis_input()
            .is_none_or(|held| held != input && held != &input.for_nested_source())
        {
            return false;
        }
        let Some(site) = binding.invocation_site() else {
            return false;
        };
        let Some(observations) = binding.declaration_layout_observations.as_deref() else {
            return false;
        };
        let Some(rows) = super::declaration_layout::original_declaration_layouts(observations)
        else {
            return false;
        };
        let mut seen = false;
        for row in rows {
            seen = true;
            let source_matches = match row.entry.as_ref() {
                super::declaration_layout::OriginalDiagnosticFrameEntry::DeclaredProcedure(
                    declared,
                ) => declared.matches_original_procedure_source(procedure, &module.source),
                super::declaration_layout::OriginalDiagnosticFrameEntry::Body(_) => {
                    procedure.body.executed_source.as_deref() == Some(row.entry.source())
                }
                _ => false,
            };
            if !source_matches
                || !row.entry.owns_source(&site.source, site.offset)
                || row.words.as_ref() != tokens.words()
                || row.snapshot.state.current_source_origin.as_ref() != Some(&site.source)
                || row.snapshot.state.baseline != self.observed.baseline
                || row.config.nested().normalized() != self.grammar.nested().normalized()
                || site
                    .source
                    .original_lexical_command(tokens.words(), site.offset, row.config)
                    .is_none()
            {
                return false;
            }
        }
        seen
    }

    pub(super) fn projection(
        &self,
        module: &Module,
        registry: FactView<'_>,
        options: SourceAnalysisOptions<'_>,
    ) -> Option<ModuleCommandBindings> {
        if !self.matches_module(module, registry) || self.entry.options() != options {
            return None;
        }
        let mut observed = self.observed.clone();
        observed.has_redefined_procedures = !module.redefined_procedures.is_empty();
        Some(observed)
    }
}

impl SourceCommandBindings {
    pub(super) fn module_projection(&self, module: &Module) -> ModuleCommandBindings {
        let mut observed = self.module_projection_memo.get_or_join(self, || {
            let mut observed = self.final_state.as_ref().clone();
            for point in &self.points {
                observed.join(&point.state);
            }
            for future in &self.deferred_outcomes {
                observed.join(&future.state);
            }
            observed.root_boundary_bindings = Arc::clone(&self.final_state.bindings);
            observed
        });
        observed.has_redefined_procedures = !module.redefined_procedures.is_empty();
        observed
    }
}

/// The last whole-module join with the exact inventories it read. The memo
/// holds those handles, so any later write detaches them and no longer
/// matches; clones share it, and equality never consults it.
#[derive(Default, Clone)]
pub(super) struct ModuleProjectionMemo(Arc<std::sync::Mutex<Option<ModuleProjectionEntry>>>);

struct ModuleProjectionEntry {
    points: super::SharedSourceInventory<Vec<super::SourceBindingPoint>>,
    deferred: super::SharedSourceInventory<Vec<super::SourceDeferredOutcome>>,
    final_state: Arc<ModuleCommandBindings>,
    observed: ModuleCommandBindings,
}

impl std::fmt::Debug for ModuleProjectionMemo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModuleProjectionMemo")
            .finish_non_exhaustive()
    }
}

impl ModuleProjectionMemo {
    fn get_or_join(
        &self,
        bindings: &SourceCommandBindings,
        join: impl FnOnce() -> ModuleCommandBindings,
    ) -> ModuleCommandBindings {
        let matches = |entry: &ModuleProjectionEntry| {
            entry.points.shares(&bindings.points)
                && entry.deferred.shares(&bindings.deferred_outcomes)
                && Arc::ptr_eq(&entry.final_state, &bindings.final_state)
        };
        if let Some(entry) = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .filter(|entry| matches(entry))
        {
            return entry.observed.clone();
        }
        let observed = join();
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(ModuleProjectionEntry {
            points: bindings.points.clone(),
            deferred: bindings.deferred_outcomes.clone(),
            final_state: Arc::clone(&bindings.final_state),
            observed: observed.clone(),
        });
        observed
    }
}

/// Actual entry frame shared by lowering and later original-source queries.
pub fn source_analysis_frame(
    entry: Option<&tcl_runtime_api::NativeCompilationEntry>,
    namespace: &str,
    kind: TopLevelKind,
) -> VariableExecutionFrame {
    use tcl_runtime_api::native_compilation::NativeCompilationFrame;
    if let Some(entry) = entry {
        let selected = entry
            .namespaces
            .iter()
            .find(|row| row.token == entry.current_namespace);
        let Some(selected) = selected.filter(|selected| {
            entry.closed
                && (!selected.visible
                    || entry
                        .namespaces
                        .iter()
                        .filter(|row| row.visible && row.path == selected.path)
                        .count()
                        == 1)
        }) else {
            return VariableExecutionFrame::Unknown;
        };
        let Ok(namespace_key) = entry
            .retained_namespace_context(selected.token)
            .map(tcl_names::namespace::SourceNamespaceKey::Native)
        else {
            return VariableExecutionFrame::Unknown;
        };
        let namespace = namespace_key.display().unwrap_or_default();
        let identity = format!(
            "runtime:{}:{}:{}:{}",
            entry.interpreter.owner,
            entry.interpreter.interpreter,
            entry.epoch,
            entry.current_namespace
        );
        let frame = match entry.frame {
            NativeCompilationFrame::Global => VariableExecutionFrame::Global,
            NativeCompilationFrame::Namespace => VariableExecutionFrame::NamespaceActivation {
                namespace,
                identity,
            },
            NativeCompilationFrame::Procedure => VariableExecutionFrame::Procedure {
                namespace,
                identity,
            },
            NativeCompilationFrame::Unknown => VariableExecutionFrame::Unknown,
        };
        return frame.with_namespace_identity(namespace_key);
    }
    if kind == TopLevelKind::ProcedureBody {
        VariableExecutionFrame::Procedure {
            namespace: namespace.to_owned(),
            identity: "::top".to_owned(),
        }
    } else if namespace == "::" {
        VariableExecutionFrame::Global
    } else {
        VariableExecutionFrame::Namespace(namespace.to_owned())
    }
}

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

//! Source-only child ingress from one authentic current-interpreter load point.

use super::{OriginalSourceAnalysisOwner, SourceCommandBindings, SourceLookupSnapshot};
use crate::analyser::{AnalysisResult, ResolvedAnalysisInput};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use tcl_lexer::NativeWord;
use tcl_names::command::CommandAllocationSite;
use tcl_names::namespace::SourceNamespaceKey;
use tcl_names::origin::OriginalSourcePointOrigin;

/// Opaque source-point owner. Its host must independently retain the current
/// parent URI/path/publication. This receipt grants no loading or Native entry.
#[derive(Debug, Clone)]
pub struct OriginalSourcePointEntry {
    payload: Arc<SourcePointPayload>,
    key: u64,
}

/// Unresolved applicability of a source-only file association.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginalSourcePointObligation {
    /// The original selected source handler may not be the entered handler.
    HandlerSelection,
    /// Workspace image/decoding is not an attested native file read.
    FileReadAndDecode,
    /// The containing source frame/body remains conditionally applicable.
    ContainingBody,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct SourcePointPayload {
    settings: Arc<crate::analyser::source_settings::OriginalAnalyserSourceSettings>,
    owner: Arc<OriginalSourceAnalysisOwner>,
    input: ResolvedAnalysisInput,
    site: CommandAllocationSite,
    words: Arc<[NativeWord]>,
    path: usize,
    snapshot: Arc<SourceLookupSnapshot>,
    namespace: SourceNamespaceKey,
    compilation_scope: tcl_runtime_api::SourceCompilationScope,
    region: Option<super::conditional_source::SourceConditionalRegionEntry>,
}

// Full issuer payload comparison precedes key issuance. Keys are never reused;
// strong receipts keep their complete payload alive. No public key constructor.
#[derive(Default)]
struct SourcePointInterner {
    buckets: HashMap<u64, Vec<(Weak<SourcePointPayload>, u64)>>,
    next_key: u64,
}
impl SourcePointInterner {
    fn issue(&mut self, payload: SourcePointPayload) -> Option<OriginalSourcePointEntry> {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        payload.hash(&mut hasher);
        self.issue_in_bucket(payload, hasher.finish())
    }

    fn issue_in_bucket(
        &mut self,
        payload: SourcePointPayload,
        fingerprint: u64,
    ) -> Option<OriginalSourcePointEntry> {
        if self.next_key.is_multiple_of(64) {
            self.buckets.retain(|_, bucket| {
                bucket.retain(|(payload, _)| payload.strong_count() != 0);
                !bucket.is_empty()
            });
        }
        let bucket = self.buckets.entry(fingerprint).or_default();
        bucket.retain(|(retained, _)| retained.strong_count() != 0);
        if let Some((payload, key)) = bucket.iter().find_map(|(candidate, key)| {
            let candidate = candidate.upgrade()?;
            (candidate.as_ref() == &payload).then_some((candidate, *key))
        }) {
            return Some(OriginalSourcePointEntry { payload, key });
        }
        self.next_key = self.next_key.checked_add(1)?;
        let key = self.next_key;
        let payload = Arc::new(payload);
        bucket.push((Arc::downgrade(&payload), key));
        Some(OriginalSourcePointEntry { payload, key })
    }
}
fn issue_source_point(payload: SourcePointPayload) -> Option<OriginalSourcePointEntry> {
    static INTERNER: OnceLock<Mutex<SourcePointInterner>> = OnceLock::new();
    INTERNER
        .get_or_init(|| Mutex::new(SourcePointInterner::default()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .issue(payload)
}

impl PartialEq for OriginalSourcePointEntry {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}
impl Eq for OriginalSourcePointEntry {}
impl Hash for OriginalSourcePointEntry {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}
impl PartialOrd for OriginalSourcePointEntry {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for OriginalSourcePointEntry {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key.cmp(&other.key)
    }
}

#[derive(Default)]
struct SourcePointGraphMemo {
    graph: OnceLock<Option<Arc<super::source_transition_advice::OriginalSourcePointAdviceGraph>>>,
}
impl OriginalSourcePointEntry {
    // The history token has exactly this entry's existing private issued-key Eq.
    // Matching it supplies neither a live payload nor permission to serve facts.
    pub(super) fn matches_origin_token(&self, origin: &OriginalSourcePointOrigin) -> bool {
        origin.matches_issued_key(self.key)
    }

    /// Source association never establishes native loading or decoding.
    #[must_use]
    pub const fn obligations(&self) -> &'static [OriginalSourcePointObligation] {
        &[
            OriginalSourcePointObligation::HandlerSelection,
            OriginalSourcePointObligation::FileReadAndDecode,
            OriginalSourcePointObligation::ContainingBody,
        ]
    }

    pub(crate) fn source_origin(&self) -> OriginalSourcePointOrigin {
        OriginalSourcePointOrigin::from_issued_key(self.key)
    }

    /// Rejoin the actual retained analysis, not another byte-equal analysis.
    /// Host publication retirement remains an independent currentness check.
    #[must_use]
    pub fn matches_parent_analysis(&self, parent: &AnalysisResult) -> bool {
        let Some(input) = parent.resolved_input.as_ref() else {
            return false;
        };
        let Some(realm) = parent.retained_command_realm() else {
            return false;
        };
        let bindings = realm.source_bindings_ref();
        parent.matches_original_source_image(
            self.payload.site.source.source_image(),
            input.lexer_config(),
        ) && input == &self.payload.input
            && self.payload.words.first().is_some_and(|head| {
                head.image() == self.payload.site.source.source_image()
                    && head.config() == input.lexer_config()
                    && head.span().start() == self.payload.site.offset
            })
            && self
                .payload
                .path
                .checked_add(1)
                .and_then(|path| self.payload.words.get(path))
                .is_some_and(|path| {
                    path.image() == self.payload.site.source.source_image()
                        && path.config() == input.lexer_config()
                })
            && realm.matches_resolved_analysis_input(input)
            && bindings
                .original_analysis_owner()
                .is_some_and(|owner| Arc::ptr_eq(owner, &self.payload.owner))
            && self.payload.owner.matches(bindings, input)
            && bindings.analyser_source_settings.as_ref() == Some(&self.payload.settings)
            && realm.matches_original_source_image(
                self.payload.site.source.source_image(),
                input.lexer_config(),
            )
    }

    /// Rejoin the same child source-only entry and complete current analysis.
    /// Physical child/parent publication currency remains the host's obligation.
    #[must_use]
    pub fn matches_child_analysis(&self, child: &AnalysisResult) -> bool {
        let Some(input) = child.resolved_input.as_ref() else {
            return false;
        };
        let Some(realm) = child.retained_command_realm() else {
            return false;
        };
        let Some(image) = realm.original_source_image() else {
            return false;
        };
        self.payload.region.is_none()
            && input == self.input()
            && child.matches_original_source_image(image, input.lexer_config())
            && realm.matches_resolved_analysis_input(input)
            && realm
                .source_bindings_ref()
                .analyser_source_settings
                .as_ref()
                == Some(&self.payload.settings)
            && realm
                .source_bindings_ref()
                .original_inherited_source_entry()
                == Some(self)
    }

    pub(super) fn source_advice_graph(
        &self,
        context: &tcl_registry::model::ContextRegistry,
    ) -> Option<Arc<super::source_transition_advice::OriginalSourcePointAdviceGraph>> {
        static MEMOS: OnceLock<
            Mutex<super::AllocationMemoTable<SourcePointPayload, SourcePointGraphMemo>>,
        > = OnceLock::new();
        let retained = self.input().borrowed_context_registry();
        if context.context() != retained.context()
            || context.commands().facts().snapshot().semantic_key()
                != retained.commands().facts().snapshot().semantic_key()
        {
            return None;
        }
        if let Some(region) = &self.payload.region {
            return region.incoming_graph(context);
        }
        // This cache is attached to the actual live payload, outside its full
        // Eq/Hash. The mutex is released before recursive source preparation.
        let memo = {
            MEMOS
                .get_or_init(|| Mutex::new(super::AllocationMemoTable::default()))
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get_or_init(&self.payload)
        };
        memo.graph
            .get_or_init(|| {
                let state = &self.payload.snapshot.state;
                let seed = super::source_transition_advice::OriginalSourceTransitionSeed {
                    analysis_owner: Some(Arc::clone(&self.payload.owner)),
                    origin: Arc::clone(&self.payload.site.source),
                    config: self.input().lexer_config(),
                    baseline: Arc::clone(&state.baseline),
                    logical_input: state.logical_source_name_advice_input().cloned(),
                    stock_source_effects: Vec::new(),
                };
                seed.source_point_graph(
                    context,
                    &self.payload.site,
                    &self.payload.words,
                    self.payload.path,
                    &self.payload.namespace,
                )
            })
            .clone()
    }

    pub(crate) fn source_analysis_entry(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        input: &ResolvedAnalysisInput,
    ) -> Option<super::SourceAnalysisEntry> {
        if self.payload.region.is_some()
            || input != self.input()
            || registry.snapshot().semantic_key()
                != input
                    .borrowed_context_registry()
                    .commands()
                    .facts()
                    .snapshot()
                    .semantic_key()
        {
            return None;
        }
        self.source_advice_graph(input.borrowed_context_registry())?;
        Some(self.minted_entry(registry, input))
    }

    fn minted_entry(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        input: &ResolvedAnalysisInput,
    ) -> super::SourceAnalysisEntry {
        let mut entry = super::SourceAnalysisEntry::for_supplied_source(
            registry,
            input,
            input.lexer_config(),
            Some(input.unit_profile()),
        );
        entry.declared_commands = self
            .payload
            .snapshot
            .state
            .baseline
            .declared_surface
            .as_ref()
            .map(|contracts| contracts.owned_surface());
        entry.trusted_package_loaders = self
            .payload
            .snapshot
            .state
            .baseline
            .trusted_loaders
            .values()
            .cloned()
            .collect();
        entry
            .trusted_source_modules
            .clone_from(&self.payload.snapshot.state.baseline.trusted_source_modules);
        let baseline = &self.payload.snapshot.state.baseline;
        entry.invocation_realm = self.payload.snapshot.realm;
        entry.execution_name_policy = baseline.execution_name_policy;
        entry.expression_parser = baseline.expression_parser;
        entry
            .logical_source_input
            .clone_from(&baseline.logical_source_input);
        entry
            .vendor_source_input
            .clone_from(&baseline.vendor_source_input);
        entry.invocation_dialect = baseline.dialect;
        entry.compilation_scope = self.payload.compilation_scope;
        entry.source_point_entry = Some(self.clone());
        entry.native_entry = None;
        entry.stock_tclsh_stdout = None;
        entry.compiled_variable_provider = None;
        entry.native_compilation =
            tcl_registry::native_compilation::NativeCompilationContext::default();
        entry
    }

    pub(crate) fn accepts_child_contracts(
        &self,
        options: super::SourceAnalysisOptions<'_>,
    ) -> bool {
        options
            .analyser_source_settings
            .is_none_or(|settings| settings == &self.payload.settings)
            && options.retained_declared_command_contracts()
                == self.payload.snapshot.state.baseline.declared_surface
            && !options.unknown_entry
            && options.incoming_formals.is_empty()
            && options.trusted_source_modules
                == self
                    .payload
                    .snapshot
                    .state
                    .baseline
                    .trusted_source_modules
                    .as_slice()
            && options
                .trusted_package_loaders
                .iter()
                .map(|loader| (&loader.package, loader))
                .collect::<std::collections::BTreeMap<_, _>>()
                == self
                    .payload
                    .snapshot
                    .state
                    .baseline
                    .trusted_loaders
                    .iter()
                    .collect()
    }

    pub(super) fn is_source_only_interpretation(
        &self,
        state: &super::ModuleCommandBindings,
        context: super::SourceExecutionContext<'_>,
    ) -> bool {
        state.baseline.source_point_entry.as_ref() == Some(self)
            && state.current_source_origin.as_ref().is_some_and(|origin| {
                matches!(origin.kind(), tcl_names::origin::SourceOriginKind::InheritedPoint { parent, .. }
                    if parent == &self.source_origin())
            })
            && state.baseline.metadata_context.source_analysis_input() == Some(self.input())
            && context.config == self.input().lexer_config()
            && context.registry.snapshot().semantic_key()
                == self
                    .input()
                    .borrowed_context_registry()
                    .commands()
                    .facts().snapshot()
                    .semantic_key()
            && state.baseline.invocation_realm == self.payload.snapshot.realm
            && context.realm() == self.payload.snapshot.realm
            && context.body_entry() == super::SourceBodyEntryPurpose::Conditional
            && context.compilation()
                == tcl_registry::native_compilation::NativeCompilationContext::default()
            && context.compilation_snapshot.is_none()
            && context.selected_compilation.is_none()
            && context.original_variable_compilation.is_none()
            && state.baseline.native_compilation
                == tcl_registry::native_compilation::NativeCompilationContext::default()
            && state.baseline.native_entry.is_none()
            && state.baseline.hosted_execution_context.is_none()
            && state.baseline.compiled_variable_provider.is_none()
            && !state.baseline.unknown_entry
    }

    pub(crate) fn child_state(
        &self,
        registry: tcl_registry::facts::FactView<'_>,
        options: super::SourceAnalysisOptions<'_>,
        config: Option<tcl_lexer::LexerConfig>,
    ) -> Option<super::ModuleCommandBindings> {
        let expected = self.minted_entry(registry, self.input());
        if options.retained_metadata_context() != expected.metadata_context
            || options.source_point_entry != Some(self)
            || options.invocation_realm != expected.invocation_realm
            || options.execution_name_policy != expected.execution_name_policy
            || options.logical_source_input != expected.logical_source_input.as_ref()
            || options.vendor_source_input != expected.vendor_source_input.as_ref()
            || options.invocation_dialect != expected.invocation_dialect
            || options.compilation_scope != expected.compilation_scope
            || options.retained_metadata_context().source_analysis_input() != Some(self.input())
            || config != Some(self.input().lexer_config())
            || registry.snapshot().semantic_key()
                != self
                    .input()
                    .borrowed_context_registry()
                    .commands()
                    .facts()
                    .snapshot()
                    .semantic_key()
            || options.native_entry.is_some()
            || options.hosted_execution_context.is_some()
            || options.native_compilation
                != tcl_registry::native_compilation::NativeCompilationContext::default()
            || options.compiled_variable_provider.is_some()
            || !self.accepts_child_contracts(options)
        {
            return None;
        }
        let mut state = self.payload.snapshot.state.clone();
        let mut baseline = (*state.baseline).clone();
        baseline.source_point_entry = Some(self.clone());
        baseline.stock_tclsh_stdout = false;
        baseline.invocation_realm = self.payload.snapshot.realm;
        baseline.semantics = match baseline.logical_source_input.as_ref() {
            Some(input) => registry.authored_source_semantics_in_context(
                input.context_registry().context(),
                baseline.invocation_realm,
            ),
            None => registry.effective_semantics_for_dialect_in_realm(
                baseline.dialect?,
                baseline.invocation_realm,
            ),
        };
        baseline.native_entry = None;
        baseline.native_compilation =
            tcl_registry::native_compilation::NativeCompilationContext::default();
        baseline.compiled_variable_provider = None;
        baseline.refresh_fingerprint();
        state.baseline = Arc::new(baseline);
        Some(state)
    }

    pub(crate) fn namespace_scope(&self) -> Option<tcl_names::namespace::SignatureNamespaceScope> {
        use tcl_names::namespace::SignatureNamespaceScope;
        match self.namespace() {
            SourceNamespaceKey::Authored(key) if self.input().has_logical_source_name_context() => {
                Some(SignatureNamespaceScope::Symbolic(key.clone()))
            }
            namespace => {
                let policy = self
                    .payload
                    .snapshot
                    .state
                    .baseline
                    .execution_name_policy?
                    .native_recipe()?;
                if !matches!(
                    policy.recipe(),
                    tcl_syntax::naming::NativeNameProtocol::C(_)
                ) {
                    return None;
                }
                Some(SignatureNamespaceScope::C(
                    namespace.source_artifact_path()?,
                ))
            }
        }
    }

    pub(super) fn owns_ancestor_origin(&self, origin: &tcl_names::origin::SourceOriginId) -> bool {
        let mut entry = Some(self);
        while let Some(point) = entry {
            if point.payload.site.source.as_ref() == origin {
                return true;
            }
            entry = point
                .payload
                .snapshot
                .state
                .baseline
                .source_point_entry
                .as_ref();
        }
        false
    }

    pub(super) fn matches_ancestor_analysis(&self, parent: &AnalysisResult) -> bool {
        let mut entry = Some(self);
        while let Some(point) = entry {
            if point.matches_parent_analysis(parent) {
                return true;
            }
            entry = point
                .payload
                .snapshot
                .state
                .baseline
                .source_point_entry
                .as_ref();
        }
        false
    }

    pub(super) fn for_conditional_region(
        &self,
        region: super::conditional_source::SourceConditionalRegionEntry,
        state: super::ModuleCommandBindings,
        namespace: SourceNamespaceKey,
    ) -> Option<Self> {
        if !region.matches_predecessor(self, &state, &namespace) {
            return None;
        }
        let mut payload = (*self.payload).clone();
        payload.snapshot = Arc::new(SourceLookupSnapshot::in_realm(
            state,
            self.payload.snapshot.realm,
        ));
        payload.namespace = namespace;
        payload.region = Some(region);
        issue_source_point(payload)
    }

    pub(super) fn original_region_plan(
        &self,
        origin: &Arc<tcl_names::origin::SourceOriginId>,
        config: tcl_lexer::LexerConfig,
    ) -> Option<tcl_lexer::NativeScriptWordsPlan> {
        if !matches!(origin.kind(), tcl_names::origin::SourceOriginKind::InheritedPoint { parent, source }
            if parent == &self.source_origin()
            && source == self.payload.site.source.source_image())
        {
            return None;
        }
        self.payload.region.as_ref()?.original_plan(origin, config)
    }

    pub(super) fn conditional_region(
        &self,
    ) -> Option<&super::conditional_source::SourceConditionalRegionEntry> {
        self.payload.region.as_ref()
    }

    /// The issuing source's own state when `origin` is that source continuing
    /// past one of its conditional regions. A child view of another file, or
    /// any other origin, inherits naming state only and receives no issuer.
    pub(super) fn issuing_continuation_state(
        &self,
        origin: &tcl_names::origin::SourceOriginId,
    ) -> Option<&super::ModuleCommandBindings> {
        let issuer = self.payload.region.as_ref()?.issuing_point();
        (issuer.payload.site == self.payload.site
            && matches!(origin.kind(), tcl_names::origin::SourceOriginKind::InheritedPoint { parent, source }
                if parent == &self.source_origin()
                && source == self.payload.site.source.source_image()))
        .then_some(&issuer.payload.snapshot.state)
    }

    pub(super) fn internal_region_entry(&self) -> Option<super::SourceAnalysisEntry> {
        self.payload.region.as_ref()?;
        Some(self.minted_entry(
            self.input().borrowed_context_registry().commands().facts(),
            self.input(),
        ))
    }

    pub(super) fn allocation_site(&self) -> &CommandAllocationSite {
        &self.payload.site
    }

    pub(super) fn source_file_dialect(&self) -> Option<tcl_native_model::InvocationDialect> {
        self.payload.snapshot.state.baseline.dialect
    }

    /// Restore the actual parent's naming settings onto a fresh child driver.
    /// Physical child path/publication and diagnostic policy remain independent.
    pub fn configure_analyser(
        &self,
        parent: &AnalysisResult,
        analyser: &mut crate::analyser::Analyser,
    ) -> bool {
        if !self.matches_parent_analysis(parent) {
            return false;
        }
        self.payload.settings.apply(analyser);
        true
    }

    pub(super) fn analyser_source_settings(
        &self,
    ) -> Arc<crate::analyser::source_settings::OriginalAnalyserSourceSettings> {
        Arc::clone(&self.payload.settings)
    }

    pub(crate) fn accepts_analyser_source_settings(
        &self,
        analyser: &crate::analyser::Analyser,
    ) -> bool {
        self.payload.settings.as_ref()
            == &crate::analyser::source_settings::OriginalAnalyserSourceSettings::capture(analyser)
    }

    pub(crate) fn input(&self) -> &ResolvedAnalysisInput {
        &self.payload.input
    }

    pub(crate) fn frame(&self) -> &tcl_names::variable::VariableExecutionFrame {
        &self.payload.snapshot.state.variable_frame
    }

    pub(crate) fn namespace(&self) -> &SourceNamespaceKey {
        &self.payload.namespace
    }
}

impl SourceCommandBindings {
    pub(crate) fn original_inherited_source_entry(&self) -> Option<&OriginalSourcePointEntry> {
        let point = self.final_state.baseline.source_point_entry.as_ref()?;
        let origin = self.root_origin.as_ref()?;
        if self.analyser_source_settings.as_ref() != Some(&point.payload.settings)
            || self.source_metadata_owner().source_analysis_input() != Some(point.input())
            || !matches!(origin.kind(), tcl_names::origin::SourceOriginKind::InheritedPoint { parent, .. } if parent == &point.source_origin())
        {
            return None;
        }
        Some(point)
    }

    pub(crate) fn matches_inherited_source_origin(
        &self,
        origin: &tcl_names::origin::SourceOriginId,
    ) -> bool {
        self.original_inherited_source_entry().is_some()
            && self.root_origin.as_deref() == Some(origin)
    }

    /// Exact original words at a unanimous post-argv/pre-handler point.
    /// Compiler-only previews cannot substitute for that point inventory.
    pub(crate) fn original_source_point_entry(
        &self,
        input: &ResolvedAnalysisInput,
        original: &[NativeWord],
        path: usize,
    ) -> Option<OriginalSourcePointEntry> {
        macro_rules! refuse_point {
            ($stage:literal) => {{
                return None;
            }};
        }
        let Some(owner) = self.original_analysis_owner() else {
            refuse_point!("owner-missing");
        };
        if !owner.matches(self, input) {
            refuse_point!("owner-input");
        }
        let head = original.first()?;
        let offset = head.span().start();
        let config = input.lexer_config();
        if self.lexer_config != Some(config)
            || self.source_metadata_owner().source_analysis_input() != Some(input)
            || original.iter().any(|word| {
                word.image() != head.image() || word.config() != config || word.group().expand
            })
            || original.get(path.checked_add(1)?).is_none()
        {
            refuse_point!("vector-metadata");
        }
        let mut points = self
            .dispatch_points_at(offset)
            .filter(|point| !point.declaration_preview);
        let Some(first) = points.next() else {
            refuse_point!("no-dispatch-point");
        };
        let state = &first.state;
        if !first.original_arguments_complete_normally
            || state.baseline.native_entry.is_some()
            || state.baseline.hosted_execution_context.is_some()
            || state.has_opaque_domain()
            || state.unclosed_command_world
            || state.source_step_observed()
            || !state.command_observers.is_quiet()
            || matches!(
                state.variable_frame.layout(),
                tcl_names::variable::VariableExecutionFrame::Unknown
                    | tcl_names::variable::VariableExecutionFrame::Selected { .. }
                    | tcl_names::variable::VariableExecutionFrame::ReceiverMethod { .. }
            )
            || points.any(|point| point != first)
            || first
                .original_dispatch_binding()
                .proved_target()
                .is_none_or(|target| !target.registry_backed)
        {
            refuse_point!("state-or-alternatives");
        }
        let origin = state.current_source_origin.as_ref()?;
        let written = first.original_written_words.as_ref()?;
        if written.site().source != *origin || !written.matches_native_words(original) {
            refuse_point!("written-origin-vector");
        }
        let payload = SourcePointPayload {
            settings: Arc::clone(self.analyser_source_settings.as_ref()?),
            owner: Arc::clone(owner),
            input: input.clone(),
            site: CommandAllocationSite {
                source: Arc::clone(origin),
                offset,
            },
            words: Arc::from(original),
            path,
            snapshot: Arc::new(SourceLookupSnapshot::in_realm(state.clone(), first.realm)),
            namespace: first.namespace_key.clone(),
            compilation_scope: self.compilation_scope,
            region: None,
        };
        issue_source_point(payload)
    }
}

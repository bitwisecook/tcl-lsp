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

//! A derived source graph at the same parent point as the entry issuer.

use super::{
    AdviceGraph, AdviceInvocationContext, AdviceNamingPolicy, OriginalSourceCataloguePurpose,
    OriginalSourceTransitionSeed, SourceAdviceQuery,
};
use std::cell::{Cell, RefCell};
use std::sync::{Arc, atomic::AtomicUsize};
use tcl_lexer::NativeWord;
use tcl_names::command::CommandAllocationSite;
use tcl_names::namespace::SourceNamespaceKey;
use tcl_registry::model::ContextRegistry;

/// Derived source-only lookup seed, never a Native/runtime command table.
#[derive(Clone)]
pub(in crate::command_binding) struct OriginalSourcePointAdviceGraph {
    graph: AdviceGraph,
}
impl std::fmt::Debug for OriginalSourcePointAdviceGraph {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OriginalSourcePointAdviceGraph")
    }
}
impl OriginalSourcePointAdviceGraph {
    pub(in crate::command_binding) fn owns_procedure_declaration(
        &self,
        declaration: &Arc<super::OriginalSourceCommandTransitionAdvice>,
    ) -> bool {
        self.graph.cells.values().any(|cell| {
            matches!(cell, super::AdviceCell::SourceProcedure(body)
                if Arc::ptr_eq(&body.declaration, declaration))
        })
    }

    /// Only a retained conditional frame/selected restoration may call this.
    /// Naming coordinates remain source advice, never an entered Native frame.
    pub(in crate::command_binding) fn in_conditional_namespace(
        &self,
        namespace: &SourceNamespaceKey,
    ) -> Option<Arc<Self>> {
        let path = namespace.source_artifact_path()?;
        if self.graph.native_baseline
            || !self.graph.namespaces.contains(&path)
            || self.graph.unknown_paths.contains(&path)
        {
            return None;
        }
        let mut graph = self.child_graph(&self.graph.policy)?;
        match &graph.policy {
            AdviceNamingPolicy::Native(policy)
                if matches!(
                    policy.recipe(),
                    tcl_syntax::naming::NativeNameProtocol::C(_)
                ) =>
            {
                graph.c_source_namespace = Some(path);
            }
            AdviceNamingPolicy::Logical(_) => graph.logical_namespace = Some(path),
            AdviceNamingPolicy::Native(_) => return None,
        }
        Some(Arc::new(Self { graph }))
    }

    pub(super) fn child_graph(&self, policy: &AdviceNamingPolicy) -> Option<AdviceGraph> {
        match (&self.graph.policy, policy) {
            (AdviceNamingPolicy::Native(a), AdviceNamingPolicy::Native(b)) if a == b => {}
            (AdviceNamingPolicy::Logical(a), AdviceNamingPolicy::Logical(b)) if a == b => {}
            _ => return None,
        }
        let mut graph = self.graph.clone();
        // Parent cells/path/imports retain their original producers. They do
        // not become child declarations or a borrowed containing script body.
        graph.stock_source_effects.clear();
        graph.procedure_declarations.clear();
        graph.class_declarations.clear();
        graph.procedure_body = None;
        if let Some(namespace) = graph.procedure_namespace.take() {
            graph.c_source_namespace = Some(namespace);
        }
        graph.procedure_path.clear();
        graph.future_procedure_source = false;
        graph.handles.clear();
        graph.class_handles.clear();
        graph.procedure_steps = Arc::new(AtomicUsize::new(0));
        graph.decoded_phase_steps = Arc::new(AtomicUsize::new(0));
        Some(graph)
    }
}

// Internal terminal result: refused graphs never escape this module.
// The public source-point API preserves its existing Option projection.
enum SourcePointGraphOutcome {
    Available(Arc<OriginalSourcePointAdviceGraph>),
    RefusedAfterEligible,
    Unavailable,
}

impl SourcePointGraphOutcome {
    fn into_graph(self) -> Option<Arc<OriginalSourcePointAdviceGraph>> {
        match self {
            Self::Available(graph) => Some(graph),
            Self::RefusedAfterEligible | Self::Unavailable => None,
        }
    }
}

pub(super) struct SourcePointQuery<'a> {
    site: &'a CommandAllocationSite,
    original: &'a [NativeWord],
    path: usize,
    namespace: &'a SourceNamespaceKey,
    seen: Cell<bool>,
    refused: Cell<bool>,
    graph: RefCell<Option<OriginalSourcePointAdviceGraph>>,
}

#[cfg(test)]
thread_local! {
    static SOURCE_POINT_BODY_WALKS: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

impl AdviceInvocationContext<'_> {
    #[cfg(test)]
    pub(super) fn note_source_point_body_walk(&self, original: &[NativeWord], catalogue: bool) {
        let Some(SourceAdviceQuery::SourcePoint(query)) = self.query else {
            return;
        };
        if self.origin != &query.site.source || original != query.original {
            return;
        }
        SOURCE_POINT_BODY_WALKS.update(|(catalogue_count, entered_count)| {
            if catalogue {
                (catalogue_count + 1, entered_count)
            } else {
                (catalogue_count, entered_count + 1)
            }
        });
    }

    pub(super) fn observe_source_point(
        &self,
        graph: &AdviceGraph,
        original: &[NativeWord],
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
    ) {
        let Some(SourceAdviceQuery::SourcePoint(query)) = self.query else {
            return;
        };
        if self.origin != &query.site.source || original != query.original {
            return;
        }
        if query.seen.replace(true) {
            query.refused.set(true);
            return;
        }
        let actual_namespace = graph
            .c_source_lookup_namespace()
            .or(graph.logical_namespace.as_ref());
        let expected_namespace = query.namespace.source_artifact_path();
        let load_paths = schema
            .state_transitions()
            .facts()
            .iter()
            .filter_map(|fact| match &fact.transition {
                tcl_registry::StateTransition::Package(
                    tcl_registry::model::binding::PackageTransition::SourceLoad { path },
                ) => path.argument_index(),
                _ => None,
            })
            .collect::<Vec<_>>();
        if graph.native_baseline
            || !graph.uncertain_operations.is_empty()
            || !graph.arity_debts.is_empty()
            || actual_namespace != expected_namespace.as_ref()
            || expected_namespace
                .as_ref()
                .is_none_or(|namespace| graph.unknown_paths.contains(namespace))
            || schema.semantics.body_interpreter != tcl_registry::BodyInterpreter::Current
            || load_paths.is_empty()
            || load_paths.iter().any(|path| *path != query.path)
        {
            query.refused.set(true);
            return;
        }
        *query.graph.borrow_mut() = Some(OriginalSourcePointAdviceGraph {
            graph: graph.clone(),
        });
    }
}

impl OriginalSourceTransitionSeed {
    pub(in crate::command_binding) fn source_point_graph(
        &self,
        context: &ContextRegistry,
        site: &CommandAllocationSite,
        original: &[NativeWord],
        path: usize,
        namespace: &SourceNamespaceKey,
    ) -> Option<Arc<OriginalSourcePointAdviceGraph>> {
        self.source_point_graph_outcome(context, site, original, path, namespace)
            .into_graph()
    }

    fn source_point_graph_outcome(
        &self,
        context: &ContextRegistry,
        site: &CommandAllocationSite,
        original: &[NativeWord],
        path: usize,
        namespace: &SourceNamespaceKey,
    ) -> SourcePointGraphOutcome {
        if self.origin != site.source || !self.matches_registry(context.commands().facts()) {
            return SourcePointGraphOutcome::Unavailable;
        }
        let query = SourcePointQuery {
            site,
            original,
            path,
            namespace,
            seen: Cell::new(false),
            refused: Cell::new(false),
            graph: RefCell::new(None),
        };
        if self
            .prepare_for_query(
                context,
                OriginalSourceCataloguePurpose::CompletePrefix,
                Some(SourceAdviceQuery::SourcePoint(&query)),
            )
            .is_none()
        {
            return SourcePointGraphOutcome::Unavailable;
        }
        if query.refused.get() {
            // The first ineligible observation never stores a graph. Once a
            // graph is stored, only the duplicate branch can set refusal.
            return if query.graph.borrow().is_some() {
                SourcePointGraphOutcome::RefusedAfterEligible
            } else {
                SourcePointGraphOutcome::Unavailable
            };
        }
        query
            .graph
            .into_inner()
            .map_or(SourcePointGraphOutcome::Unavailable, |graph| {
                SourcePointGraphOutcome::Available(Arc::new(graph))
            })
    }
}

/// Separate genuine root-graph result, sealed before future-body surveys.
pub(super) struct NormalSourceOutcomeQuery<'a> {
    bindings: &'a crate::command_binding::SourceCommandBindings,
    pending: Cell<usize>,
    sealed: Cell<bool>,
    refused: Cell<bool>,
    graph: RefCell<Option<OriginalSourcePointAdviceGraph>>,
}

fn normal_source_variable_effects_bounded(facts: &tcl_registry::InvocationFacts) -> bool {
    use tcl_registry::world_effect::{
        CallbackKinds, EffectAccessMode, InterpreterScope, Reentrancy, WorldStateDomain,
    };
    !(facts.arity_accepts_frozen_arguments() != Some(true)
        || !facts.arg_roles_complete
        || facts.argument_offset != 0
        || facts.arg_roles.as_slice() != [(0, tcl_registry::ArgRole::VarWrite)]
        || facts.frame_effect.is_some()
        || !matches!(
            facts.effects.callback().kinds,
            CallbackKinds::NONE | CallbackKinds::TRACE
        )
        || facts.effects.callback().reentrancy == Reentrancy::AnyInterpreter
        || !facts.effects.accesses().iter().any(|access| {
            access.domain == WorldStateDomain::VariableStore
                && access.mode == EffectAccessMode::Write
        })
        || facts.effects.accesses().iter().any(|access| {
            access.interpreter != InterpreterScope::Current
                || match access.domain {
                    WorldStateDomain::VariableStore => access.mode != EffectAccessMode::Write,
                    WorldStateDomain::VariableTraces | WorldStateDomain::InterpreterPolicy => {
                        access.mode != EffectAccessMode::Read
                    }
                    _ => true,
                }
        }))
}

fn normal_source_variable_point_is_closed(
    point: &crate::command_binding::SourceBindingPoint,
    native: &[NativeWord],
    origin: &Arc<tcl_names::origin::SourceOriginId>,
    operands: &crate::variable_bindings::OriginalVariableInvocation,
    registry: tcl_registry::facts::FactView<'_>,
    canonical: &str,
) -> bool {
    let state = &point.state;
    if point.declaration_preview
        || !point.original_arguments_complete_normally
        || point.observer_execution.observed()
        || point
            .original_written_words
            .as_ref()
            .is_none_or(|words| !words.matches_native_words(native))
        || state
            .current_source_origin
            .as_ref()
            .is_none_or(|current| !Arc::ptr_eq(current, origin))
        || state.has_opaque_domain()
        || state.baseline.unknown_entry
        || state.source_step_observed()
        || state.source_variables.dynamic_bindings
        || state.source_variables.dynamic_traces
    {
        return false;
    }
    let selected = crate::command_binding::SourceCommandBindings::query_dispatch_points(
        std::iter::once(point),
    );
    let [target] = selected.targets.as_slice() else {
        return false;
    };
    if selected.unknown
        || selected.may_be_absent
        || !target.registry_backed
        || !target.prepended.is_empty()
        || !tcl_registry::command_descriptor_labels_match(&target.command, canonical)
        || target
            .identity
            .as_ref()
            .is_none_or(|identity| state.source_execution_observed(Some(identity)))
    {
        return false;
    }
    let receiver = operands.access(
        0,
        &state.source_variables,
        registry,
        tcl_registry::TraceOperation::Write,
        false,
    );
    !(receiver.dynamic
        || receiver.observed
        || receiver.kind != tcl_names::place::PlaceKind::Scalar
        || receiver.index.is_some()
        || state
            .source_variables
            .original_normal_value_write(&receiver, registry)
            .is_none())
}

impl crate::command_binding::SourceCommandBindings {
    /// Source coverage borrows the original quiet-store kernel at every actual
    /// retained point. This creates neither a Normal query nor a new outcome.
    pub(crate) fn original_quiet_scalar_store_for_source_coverage(
        &self,
        native: &[NativeWord],
        facts: &tcl_registry::InvocationFacts,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> bool {
        if !normal_source_variable_effects_bounded(facts)
            || !native.iter().all(|word| {
                tcl_syntax::word_rules::original_static_word_unicode_value(word).is_some()
            })
        {
            return false;
        }
        let (Some(origin), Some(first)) = (self.source_origin(), native.first()) else {
            return false;
        };
        let site = CommandAllocationSite {
            source: Arc::clone(origin),
            offset: first.span().start(),
        };
        let Some(operands) = self
            .original_variable_invocations
            .get(&site)
            .and_then(Option::as_deref)
        else {
            return false;
        };
        let mut seen = false;
        for point in self.dispatch_points_at(site.offset) {
            seen = true;
            if !normal_source_variable_point_is_closed(
                point,
                native,
                origin,
                operands,
                registry,
                &facts.canonical_command,
            ) {
                return false;
            }
        }
        seen
    }
}

impl AdviceInvocationContext<'_> {
    /// Refine an otherwise unknown identity transition only for this genuine
    /// normal-outcome query. The existing quiet-write owner closes callbacks;
    /// descriptor callback-retention absence alone never does so.
    pub(super) fn normal_source_variable_effects_closed(
        &self,
        invocation: super::AdviceInvocation<'_>,
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
    ) -> bool {
        let Some(SourceAdviceQuery::NormalSourceOutcome(query)) = self.query else {
            return false;
        };
        let facts = schema.facts();
        if query.sealed.get()
            || !invocation.lineage.is_empty()
            || !normal_source_variable_effects_bounded(&facts)
            || !invocation.native.iter().all(|word| {
                tcl_syntax::word_rules::original_static_word_unicode_value(word).is_some()
            })
        {
            return false;
        }
        let Some(first) = invocation.native.first() else {
            return false;
        };
        let bindings = query.bindings;
        let site = CommandAllocationSite {
            source: Arc::clone(self.origin),
            offset: first.span().start(),
        };
        let Some(operands) = bindings
            .original_variable_invocations
            .get(&site)
            .and_then(Option::as_deref)
        else {
            return false;
        };
        let mut seen = false;
        for point in bindings.dispatch_points_at(site.offset) {
            seen = true;
            if !normal_source_variable_point_is_closed(
                point,
                invocation.native,
                self.origin,
                operands,
                self.context.commands().facts(),
                &facts.canonical_command,
            ) {
                return false;
            }
        }
        seen
    }

    pub(super) fn begin_normal_source_invocation(&self) {
        let Some(SourceAdviceQuery::NormalSourceOutcome(query)) = self.query else {
            return;
        };
        if query.sealed.get() {
            return;
        }
        match query.pending.get().checked_add(1) {
            Some(pending) => query.pending.set(pending),
            None => query.refused.set(true),
        }
    }

    pub(super) fn observe_normal_source_operation(
        &self,
        _graph: &AdviceGraph,
        schema: &tcl_registry::ResolvedInvocation<'_, '_>,
    ) {
        let Some(SourceAdviceQuery::NormalSourceOutcome(query)) = self.query else {
            return;
        };
        if query.sealed.get() {
            return;
        }
        match query.pending.get().checked_sub(1) {
            Some(pending) => query.pending.set(pending),
            None => query.refused.set(true),
        }
        let facts = schema.facts();
        if schema.authored_source_invocation_completion()
            != tcl_registry::registry::InvocationCompletion::FallsThrough
            || facts.arity_accepts_frozen_arguments() != Some(true)
            || !facts.arg_roles_complete
            || facts.source_callback_retention()
                != tcl_registry::resolved_invocation::SourceCallbackRetention::Absent
        {
            query.refused.set(true);
        }
    }

    pub(super) fn finish_normal_source_graph(&self, graph: &AdviceGraph) {
        let Some(SourceAdviceQuery::NormalSourceOutcome(query)) = self.query else {
            return;
        };
        query.sealed.set(true);
        if matches!(option_env!("TCL_LSP_TRACE_COARSE_SOURCE"), Some("1")) {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static RECORDS: AtomicUsize = AtomicUsize::new(0);
            if RECORDS.fetch_add(1, Ordering::Relaxed) < 64 {
                eprintln!(
                    "HOST_PROC_EFFECTS graph source={:p} bytes={} pending={} refused={} native={} uncertain={} arity_debts={}",
                    Arc::as_ptr(self.origin),
                    self.origin.source_image().bytes().len(),
                    query.pending.get(),
                    query.refused.get(),
                    graph.native_baseline,
                    graph.uncertain_operations.len(),
                    graph.arity_debts.len(),
                );
            }
        }
        if query.refused.get()
            || query.pending.get() != 0
            || graph.native_baseline
            || !graph.uncertain_operations.is_empty()
            || !graph.arity_debts.is_empty()
        {
            query.refused.set(true);
            return;
        }
        *query.graph.borrow_mut() = Some(OriginalSourcePointAdviceGraph {
            graph: graph.clone(),
        });
    }
}

impl OriginalSourceTransitionSeed {
    pub(in crate::command_binding) fn normal_source_outcome_graph(
        &self,
        context: &ContextRegistry,
        bindings: &crate::command_binding::SourceCommandBindings,
    ) -> Option<Arc<OriginalSourcePointAdviceGraph>> {
        self.normal_source_outcome_advice(context, bindings)
            .map(|(graph, _)| graph)
    }

    pub(in crate::command_binding) fn normal_source_outcome_advice(
        &self,
        context: &ContextRegistry,
        bindings: &crate::command_binding::SourceCommandBindings,
    ) -> Option<(
        Arc<OriginalSourcePointAdviceGraph>,
        super::OriginalSourceTransitionAdviceTape,
    )> {
        self.source_outcome_advice(context, bindings, None)
    }

    fn source_outcome_advice(
        &self,
        context: &ContextRegistry,
        bindings: &crate::command_binding::SourceCommandBindings,
        purpose_override: Option<OriginalSourceCataloguePurpose>,
    ) -> Option<(
        Arc<OriginalSourcePointAdviceGraph>,
        super::OriginalSourceTransitionAdviceTape,
    )> {
        // Equal-source memo reuse has a distinct analysis attachment even when
        // the original source origin and baseline allocations are shared.
        if self
            .analysis_owner
            .as_ref()
            .zip(bindings.original_analysis_owner())
            .is_none_or(|(expected, actual)| !Arc::ptr_eq(expected, actual))
            || bindings
                .source_origin()
                .is_none_or(|origin| !Arc::ptr_eq(origin, &self.origin))
            || !Arc::ptr_eq(&bindings.final_state.baseline, &self.baseline)
            || !bindings.matches_original_source_image(self.origin.source_image(), self.config)
        {
            return None;
        }
        let query = NormalSourceOutcomeQuery {
            bindings,
            pending: Cell::new(0),
            sealed: Cell::new(false),
            refused: Cell::new(false),
            graph: RefCell::new(None),
        };
        let purpose = purpose_override.unwrap_or_else(|| {
            if self
                .baseline
                .source_point_entry
                .as_ref()
                .is_some_and(|entry| entry.conditional_region().is_some())
            {
                OriginalSourceCataloguePurpose::ConditionalRegion
            } else {
                OriginalSourceCataloguePurpose::CompleteProgram
            }
        });
        let tape = self.prepare_for_query(
            context,
            purpose,
            Some(SourceAdviceQuery::NormalSourceOutcome(&query)),
        )?;
        (!query.refused.get() && query.sealed.get()).then_some(())?;
        query
            .graph
            .into_inner()
            .map(|graph| (Arc::new(graph), tape))
    }
}

impl crate::command_binding::SourceCommandBindings {
    pub(crate) fn original_closed_prefix_expression_span(
        &self,
        input: &tcl_model::input::ResolvedAnalysisInput,
    ) -> Option<tcl_lexer::Span> {
        if self.source_metadata_owner().source_analysis_input() != Some(input) {
            return None;
        }
        let seed = self.original_source_transition_seed()?;
        let (_, tape) = seed.source_outcome_advice(
            input.borrowed_context_registry(),
            self,
            Some(OriginalSourceCataloguePurpose::CompletePrefix),
        )?;
        tape.partial_expression_span
    }
}

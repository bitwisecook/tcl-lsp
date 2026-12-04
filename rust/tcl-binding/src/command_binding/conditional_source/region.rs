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

//! Conditional suffixes consume the genuine preceding outcome in stack order.

use super::{
    Arc, ModuleCommandBindings, OriginalSourceConditionalContinuation,
    SourceConditionalContinuationPayload, SourceConditionalScriptFrame, SourceOutcomes,
};
use crate::command_binding::SourceOriginLexical;
use crate::command_binding::{OriginalSourcePointEntry, SourceCommandBindings};
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock, Weak};
use tcl_names::namespace::SourceNamespaceKey;
use tcl_names::origin::{SourceOriginId, SourceOriginKind};
use tcl_registry::model::ContextRegistry;

type AdviceGraph = crate::command_binding::source_transition_advice::OriginalSourcePointAdviceGraph;

mod closed_publication;
pub use closed_publication::OriginalClosedSourceCutPublication;

/// An actual region entry retains its immediate predecessor, never a fresh
/// analysis of the prefix. Equality is the identity of this issued attachment.
#[derive(Clone)]
pub(in crate::command_binding) struct SourceConditionalRegionEntry(Arc<RegionEntryPayload>);
struct RegionEntryPayload {
    continuation: Arc<SourceConditionalContinuationPayload>,
    predecessor: Option<OriginalSourceConditionalRegion>,
    frame_index: usize,
    incoming: Arc<SourceOutcomes>,
    graph: Arc<AdviceGraph>,
}
impl std::fmt::Debug for SourceConditionalRegionEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SourceConditionalRegionEntry")
            .field("frame_index", &self.0.frame_index)
            .field("has_predecessor", &self.0.predecessor.is_some())
            .finish_non_exhaustive()
    }
}
impl PartialEq for SourceConditionalRegionEntry {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for SourceConditionalRegionEntry {}
impl Hash for SourceConditionalRegionEntry {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).hash(state);
    }
}
impl SourceConditionalRegionEntry {
    pub(in crate::command_binding) fn owns_procedure_declaration(
        &self,
        declaration: &Arc<
            crate::command_binding::source_transition_advice::OriginalSourceCommandTransitionAdvice,
        >,
    ) -> bool {
        self.0.graph.owns_procedure_declaration(declaration)
    }

    fn frame(&self) -> &SourceConditionalScriptFrame {
        &self.0.continuation.plan.frames[self.0.frame_index]
    }

    /// The source point whose issuing source this region continues.
    pub(in crate::command_binding) fn issuing_point(&self) -> &OriginalSourcePointEntry {
        &self.0.continuation.point
    }

    pub(in crate::command_binding) fn matches_predecessor(
        &self,
        point: &OriginalSourcePointEntry,
        incoming: &ModuleCommandBindings,
        namespace: &SourceNamespaceKey,
    ) -> bool {
        point == &self.0.continuation.point
            && namespace == &self.frame().context.namespace_key
            && self.0.incoming.normal.as_deref() == Some(incoming)
            && self.0.incoming.normal_completion.is_some()
            && self.0.incoming.abrupt.is_empty()
            && incoming.variable_frame == self.frame().context.frame
    }

    pub(in crate::command_binding) fn incoming_graph(
        &self,
        context: &ContextRegistry,
    ) -> Option<Arc<AdviceGraph>> {
        let expected = self
            .0
            .continuation
            .point
            .input()
            .borrowed_context_registry();
        (context.context() == expected.context()
            && context.commands().facts().snapshot() == expected.commands().facts().snapshot())
        .then(|| Arc::clone(&self.0.graph))
    }

    /// Parse only the actual captured script frame; select only its retained
    /// remaining commands. The image or an arbitrary span cannot issue this plan.
    pub(in crate::command_binding) fn original_plan(
        &self,
        origin: &Arc<SourceOriginId>,
        config: tcl_lexer::LexerConfig,
    ) -> Option<tcl_lexer::NativeScriptWordsPlan> {
        let frame = self.frame();
        if config != frame.context.config {
            return None;
        }
        let end = frame
            .base
            .checked_add(u32::try_from(frame.image.bytes().len()).ok()?)?;
        let mut plan = origin
            .original_script_words_in(
                tcl_lexer::Span::new(frame.base, end),
                config,
                frame.context.source_purpose,
            )
            .ok()?;
        if plan.fatal_tail.is_some() {
            return None;
        }
        let commands = frame.commands.get(frame.next..)?;
        let mut selected = Vec::with_capacity(commands.len());
        for command in commands {
            if command.is_partial {
                return None;
            }
            let mut matches = plan.commands.iter().filter(|original| {
                original
                    .words
                    .first()
                    .is_some_and(|word| word.span().start() == command.span.start())
                    && original.span == command.span
            });
            let original = matches.next()?.clone();
            if matches.next().is_some() {
                return None;
            }
            selected.push(original);
        }
        plan.commands = selected;
        Some(plan)
    }
}

/// One issuer-owned conditional region. This carrier deliberately exposes no
/// whole-document analysis/CU or Native/compiler-purpose conversion.
#[derive(Clone)]
pub struct OriginalSourceConditionalRegion(Arc<RegionPayload>);
struct RegionPayload {
    point: OriginalSourcePointEntry,
    entry: SourceConditionalRegionEntry,
    bindings: Arc<SourceCommandBindings>,
    outcomes: Arc<SourceOutcomes>,
    graph: Option<Arc<AdviceGraph>>,
    normal_call_advice: Option<Arc<crate::command_binding::OriginalSourceTransitionAdviceTape>>,
}
impl std::fmt::Debug for OriginalSourceConditionalRegion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OriginalSourceConditionalRegion")
            .field("frame_index", &self.0.entry.0.frame_index)
            .finish_non_exhaustive()
    }
}
impl PartialEq for OriginalSourceConditionalRegion {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for OriginalSourceConditionalRegion {}

/// A retained ordered chain. Unavailable successors stay explicit: a produced
/// inner prefix never certifies an unproduced outer suffix or whole file.
#[derive(Clone)]
pub struct OriginalSourceConditionalRegionSet(Arc<RegionSetPayload>);
struct RegionSetPayload {
    continuation: Arc<SourceConditionalContinuationPayload>,
    regions: Vec<OriginalSourceConditionalRegion>,
    complete: bool,
    normal: Option<(Arc<SourceOutcomes>, Arc<AdviceGraph>)>,
}
impl std::fmt::Debug for OriginalSourceConditionalRegionSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OriginalSourceConditionalRegionSet")
            .field("region_count", &self.0.regions.len())
            .field("complete", &self.0.complete)
            .finish_non_exhaustive()
    }
}
impl PartialEq for OriginalSourceConditionalRegionSet {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for OriginalSourceConditionalRegionSet {}
impl OriginalSourceConditionalRegionSet {
    /// Actual issued views in inner-to-outer continuation order. An incomplete
    /// set retains only produced views, without a whole-file inventory.
    #[must_use]
    pub fn regions(&self) -> &[OriginalSourceConditionalRegion] {
        &self.0.regions
    }
    /// Whether every saved continuation frame has a normal conditional outcome.
    /// This does not assert physical source-load completion or whole-file entry.
    #[must_use]
    pub fn complete(&self) -> bool {
        self.0.complete
    }
    /// Normal conditional result of this exact ordered chain, not the prefix's
    /// original root result or a physical source-load completion.
    #[must_use]
    pub fn normal_outcome(&self) -> Option<OriginalSourceConditionalOutcome> {
        self.0.normal.as_ref()?;
        Some(OriginalSourceConditionalOutcome(
            ConditionalOutcomeKind::Regions(Arc::clone(&self.0)),
        ))
    }
}

/// Source-only normal outcome of one exact retained continuation chain.
/// Its predecessor and region owners supply no physical source-load completion,
/// runtime entry or compiler visit.
#[derive(Clone)]
pub struct OriginalSourceConditionalOutcome(ConditionalOutcomeKind);
#[derive(Clone)]
enum ConditionalOutcomeKind {
    Regions(Arc<RegionSetPayload>),
    ThroughRegion(Arc<ThroughRegionOutcome>),
}
struct ThroughRegionOutcome {
    region: OriginalSourceConditionalRegion,
    completed: OriginalSourceConditionalOutcome,
    outcomes: Arc<SourceOutcomes>,
    graph: Arc<AdviceGraph>,
}
impl std::fmt::Debug for OriginalSourceConditionalOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OriginalSourceConditionalOutcome")
            .field(
                "through_region",
                &matches!(self.0, ConditionalOutcomeKind::ThroughRegion(_)),
            )
            .finish_non_exhaustive()
    }
}
impl PartialEq for OriginalSourceConditionalOutcome {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (ConditionalOutcomeKind::Regions(a), ConditionalOutcomeKind::Regions(b)) => {
                Arc::ptr_eq(a, b)
            }
            (
                ConditionalOutcomeKind::ThroughRegion(a),
                ConditionalOutcomeKind::ThroughRegion(b),
            ) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}
impl Eq for OriginalSourceConditionalOutcome {}

/// Two genuine owners for conditional body syntax: the exact incoming source
/// entry and the completed caller world from the very same single-cut outcome.
/// Neither owner becomes an entered procedure frame or a Native body receipt.
pub(crate) struct OriginalSourceCutBodyEntryProjection {
    world: super::super::OriginalCompletedCommandWorld,
    owner: Arc<super::super::OriginalSourceAnalysisOwner>,
    baseline: Arc<super::super::BindingBaseline>,
    entry: OriginalSourcePointEntry,
    config: tcl_lexer::LexerConfig,
    realm: tcl_dialect::model::InvocationRealm,
}

impl OriginalSourceCutBodyEntryProjection {
    pub(in crate::command_binding) fn matches_analysis_owner(
        &self,
        actual: &Arc<super::super::OriginalSourceAnalysisOwner>,
    ) -> bool {
        Arc::ptr_eq(&self.owner, actual)
    }

    pub(in crate::command_binding) fn completed_world(
        &self,
    ) -> &super::super::OriginalCompletedCommandWorld {
        &self.world
    }

    /// Project only after the full nominal entry/owner/frame correspondence.
    /// The resulting snapshot remains private to conditional syntax retention.
    pub(in crate::command_binding) fn snapshot(
        &self,
        parent: &super::super::declaration_layout::DeclarationLayoutObservation,
        site: &tcl_names::command::CommandAllocationSite,
        namespace: &SourceNamespaceKey,
    ) -> Option<super::super::SourceLookupSnapshot> {
        let original = &parent.snapshot.state;
        let completed = self.world.source_cut_body_state();
        if parent.config != self.config
            || parent.snapshot.realm != self.realm
            || original.baseline.as_ref() != self.baseline.as_ref()
            || original.baseline.source_point_entry.as_ref() != Some(&self.entry)
            || !Arc::ptr_eq(&site.source, &self.owner.source)
            || original
                .current_source_origin
                .as_ref()
                .is_none_or(|origin| !Arc::ptr_eq(origin, &self.owner.source))
            || !parent.entry.owns_source(&site.source, site.offset)
            || !parent
                .entry
                .owns_original_context(&original.source_variables)
            || original.variable_frame != *parent.entry.frame()
            || !completed.namespaces.contains(namespace)
            || completed.baseline.metadata_context.source_analysis_input()
                != Some(self.entry.input())
            || completed.baseline.registry_snapshot != self.baseline.registry_snapshot
            || completed.baseline.dialect != self.baseline.dialect
            || completed.baseline.execution_name_policy != self.baseline.execution_name_policy
            || completed.baseline.invocation_realm != self.realm
        {
            return None;
        }
        // This is the sole checked metadata projection. The two owners above
        // stay distinct: completed command/observer state, genuine conditional
        // source metadata. No Native/physical entry is copied from the root.
        let mut state = (**completed).clone();
        state.baseline = Arc::clone(&self.baseline);
        Some(super::super::SourceLookupSnapshot::in_realm(
            state, self.realm,
        ))
    }
}

/// Exact finite source survey for one resolved whole-input load cut. This
/// borrows three genuine analysis owners, without physical load or Native entry.
pub struct OriginalSingleSourceCutSurvey<'a> {
    prefix: &'a dyn crate::command_binding::BodyReport,
    child: &'a dyn crate::command_binding::BodyReport,
    suffix: &'a dyn crate::command_binding::BodyReport,
    outcome: &'a OriginalSourceConditionalOutcome,
    point: &'a OriginalSourcePointEntry,
    prefix_commands: &'a [tcl_source::segment::SegmentedCommand],
    region: &'a OriginalSourceConditionalRegion,
    body_world: std::sync::OnceLock<Option<super::super::OriginalCompletedCommandWorld>>,
}

impl<'a> OriginalSingleSourceCutSurvey<'a> {
    /// Memoize only this same outcome's authenticated whole-root Normal world.
    pub(crate) fn completed_body_world(
        &self,
    ) -> Option<&super::super::OriginalCompletedCommandWorld> {
        self.body_world
            .get_or_init(|| self.outcome.original_completed_command_world(self.prefix))
            .as_ref()
    }

    pub(crate) fn conditional_body_projection(
        &self,
        analysis: &dyn crate::command_binding::BodyReport,
    ) -> Option<OriginalSourceCutBodyEntryProjection> {
        let entry = if std::ptr::addr_eq(analysis, self.child)
            && self.point.matches_child_analysis(analysis)
        {
            self.point
        } else if std::ptr::addr_eq(analysis, self.suffix)
            && self.region.matches_region_analysis(analysis)
            && self.region.matches_dependencies(self.prefix, self.child)
        {
            &self.region.0.point
        } else {
            return None;
        };
        self.outcome
            .matches_prefix_analysis(self.prefix)
            .then_some(())?;
        let bindings = analysis.retained_command_realm()?.source_bindings_ref();
        let owner = bindings.original_analysis_owner()?;
        let baseline = &bindings.final_state.baseline;
        if bindings.original_inherited_source_entry() != Some(entry)
            || baseline.source_point_entry.as_ref() != Some(entry)
            || baseline.metadata_context.source_analysis_input() != Some(entry.input())
            || baseline.native_entry.is_some()
            || baseline.hosted_execution_context.is_some()
            || baseline.compiled_variable_provider.is_some()
            || baseline.unknown_entry
            || baseline.native_compilation
                != tcl_registry::native_compilation::NativeCompilationContext::default()
            || owner.metadata != baseline.metadata_context
            || owner.config != entry.input().lexer_config()
        {
            return None;
        }
        Some(OriginalSourceCutBodyEntryProjection {
            world: self.completed_body_world()?.clone(),
            owner: Arc::clone(owner),
            baseline: Arc::clone(baseline),
            entry: entry.clone(),
            config: entry.input().lexer_config(),
            realm: baseline.invocation_realm,
        })
    }

    /// Original prefix commands, including the source operation exactly once.
    #[must_use]
    pub const fn prefix_commands(&self) -> &'a [tcl_source::segment::SegmentedCommand] {
        self.prefix_commands
    }
    /// Same actual whole-input child, never another equal source analysis.
    #[must_use]
    pub const fn child_analysis(&self) -> &'a dyn crate::command_binding::BodyReport {
        self.child
    }
    /// Same actual issued suffix owner.
    #[must_use]
    pub const fn suffix_analysis(&self) -> &'a dyn crate::command_binding::BodyReport {
        self.suffix
    }
    /// The exact issued region, independently joined to the suffix analysis.
    #[must_use]
    pub const fn region(&self) -> &'a OriginalSourceConditionalRegion {
        self.region
    }
    /// Issuer-owned remaining commands, not a range inferred from source bytes.
    #[must_use]
    pub fn suffix_commands(&self) -> &'a [tcl_source::segment::SegmentedCommand] {
        self.region.commands()
    }

    pub(crate) fn owns_declaration_command(
        &self,
        analysis: &dyn crate::command_binding::BodyReport,
        command: &tcl_source::segment::SegmentedCommand,
    ) -> bool {
        if std::ptr::addr_eq(analysis, self.suffix) {
            return self.suffix_commands().contains(command);
        }
        if !std::ptr::addr_eq(analysis, self.child) {
            return false;
        }
        let Some(realm) = analysis.retained_command_realm() else {
            return false;
        };
        let bindings = realm.source_bindings_ref();
        let Some(source) = bindings.source_origin() else {
            return false;
        };
        let site = super::CommandAllocationSite {
            source: Arc::clone(source),
            offset: command.span.start(),
        };
        let Some(Some(plan)) = bindings.conditional_source.plans.get(&site) else {
            return false;
        };
        if plan.frames.len() != 1 {
            return false;
        }
        let frame = &plan.frames[0];
        frame.base == 0
            && frame.ordinal_start == 0
            && frame.exit.is_none()
            && frame.context.source_purpose == tcl_lexer::SourceSegmentationPurpose::WholeInput
            && analysis.body_lexer_config() == Some(frame.context.config)
            && frame.image == *source.source_image()
            && Arc::ptr_eq(&frame.source, source)
            && frame
                .next
                .checked_sub(1)
                .and_then(|index| frame.commands.get(index))
                == Some(command)
    }

    pub(crate) const fn outcome(&self) -> &'a OriginalSourceConditionalOutcome {
        self.outcome
    }
    pub(crate) fn matches_load(
        &self,
        analysis: &dyn crate::command_binding::BodyReport,
        load: &crate::registry_invocation::source_structure::OriginalProjectSourceLoad,
    ) -> bool {
        std::ptr::addr_eq(self.prefix, analysis)
            && load
                .source_point_entry(analysis)
                .is_some_and(|point| &point == self.point)
    }
}

fn unique_source_survey_analysis<'a>(
    candidates: &[&'a dyn crate::command_binding::BodyReport],
    matches: impl Fn(&dyn crate::command_binding::BodyReport) -> bool,
) -> Option<&'a dyn crate::command_binding::BodyReport> {
    let mut selected = candidates
        .iter()
        .copied()
        .filter(|analysis| matches(*analysis));
    let first = selected.next()?;
    selected.next().is_none().then_some(first)
}
fn has_other_source_cut(
    analysis: &dyn crate::command_binding::BodyReport,
    allowed: Option<&OriginalSourcePointEntry>,
) -> bool {
    analysis.source_targets().iter().any(|target| {
        target.original_interpreter_source_load.is_some()
            || target
                .original_project_source_load
                .as_ref()
                .is_some_and(|load| {
                    allowed.is_none_or(|point| {
                        load.source_point_entry(analysis).as_ref() != Some(point)
                    })
                })
    })
}

impl OriginalSourceConditionalOutcome {
    /// Authenticate complete membership for a single whole-input source cut.
    /// Nested/extra cuts and namespace-frame chains retain their refusals. The
    /// host separately owns physical publication, ancestry and edit projection.
    #[must_use]
    pub fn single_source_cut_survey<'a>(
        &'a self,
        prefix: &'a dyn crate::command_binding::BodyReport,
        candidates: &[&'a dyn crate::command_binding::BodyReport],
    ) -> Option<OriginalSingleSourceCutSurvey<'a>> {
        let ConditionalOutcomeKind::Regions(set) = &self.0 else {
            return None;
        };
        if candidates.len() > 4096
            || !set.complete
            || set.normal.is_none()
            || set.regions.len() != 1
            || set.continuation.plan.frames.len() != 1
            || set.continuation.conditional_outcome.is_some()
            || prefix.original_source_region().is_some()
            || prefix
                .retained_command_realm()?
                .source_bindings_ref()
                .original_inherited_source_entry()
                .is_some()
        {
            return None;
        }
        let frame = &set.continuation.plan.frames[0];
        let point = &set.continuation.point;
        if frame.base != 0
            || frame.ordinal_start != 0
            || frame.next == 0
            || frame.context.source_purpose != tcl_lexer::SourceSegmentationPurpose::WholeInput
            || frame.exit.is_some()
            || frame.image != *point.allocation_site().source.source_image()
            || !Arc::ptr_eq(&frame.source, &point.allocation_site().source)
            || frame
                .commands
                .get(frame.next.checked_sub(1)?)?
                .argv
                .first()?
                .span
                .start()
                != point.allocation_site().offset
        {
            return None;
        }
        self.original_completed_command_world(prefix)?;
        let continuation = OriginalSourceConditionalContinuation(Arc::clone(&set.continuation));
        let child = unique_source_survey_analysis(candidates, |analysis| {
            analysis.original_source_region().is_none()
                && continuation.matches_child_analysis(analysis)
        })?;
        let region = &set.regions[0];
        let suffix = unique_source_survey_analysis(candidates, |analysis| {
            region.matches_region_analysis(analysis)
        })?;
        if !region.matches_dependencies(prefix, child)
            || !set.continuation.point.matches_parent_analysis(prefix)
            || set.continuation.child_outcomes.normal.is_none()
            || set.continuation.child_outcomes.normal_completion.is_none()
            || !set.continuation.child_outcomes.abrupt.is_empty()
            || has_other_source_cut(prefix, Some(point))
            || has_other_source_cut(child, None)
            || has_other_source_cut(suffix, None)
            || frame
                .commands
                .get(..frame.next)?
                .iter()
                .filter(|command| {
                    command
                        .argv
                        .first()
                        .is_some_and(|word| word.span.start() == point.allocation_site().offset)
                })
                .count()
                != 1
        {
            return None;
        }
        let origin = region.bindings().source_origin()?;
        region
            .0
            .point
            .original_region_plan(origin, region.input().lexer_config())?;
        Some(OriginalSingleSourceCutSurvey {
            prefix,
            child,
            suffix,
            outcome: self,
            point,
            prefix_commands: frame.commands.get(..frame.next)?,
            region,
            body_world: std::sync::OnceLock::new(),
        })
    }

    fn prefix_point(&self) -> &OriginalSourcePointEntry {
        match &self.0 {
            ConditionalOutcomeKind::Regions(set) => &set.continuation.point,
            ConditionalOutcomeKind::ThroughRegion(outcome) => {
                &outcome.region.0.entry.0.continuation.point
            }
        }
    }
    fn entry_plan(&self) -> &super::SourceConditionalPlan {
        match &self.0 {
            ConditionalOutcomeKind::Regions(set) => &set.continuation.plan,
            ConditionalOutcomeKind::ThroughRegion(outcome) => {
                &outcome.region.0.entry.0.continuation.plan
            }
        }
    }
    /// Rejoin this outcome to the same still-current original prefix analysis.
    /// Host publication and ancestor retirement checks remain independent.
    #[must_use]
    pub fn matches_prefix_analysis(&self, prefix: &dyn crate::command_binding::BodyReport) -> bool {
        self.prefix_point().matches_parent_analysis(prefix)
            && match &self.0 {
                ConditionalOutcomeKind::Regions(set) => set.complete && set.normal.is_some(),
                ConditionalOutcomeKind::ThroughRegion(_) => true,
            }
    }
    /// Completed source publication advice from this exact whole-root Normal
    /// continuation. This grants no physical load, Native entry or execution.
    #[must_use]
    pub fn original_completed_command_world(
        &self,
        prefix: &dyn crate::command_binding::BodyReport,
    ) -> Option<super::super::OriginalCompletedCommandWorld> {
        let outcomes = self.outcomes_for(prefix)?;
        self.graph_for(prefix)?;
        let first = self.entry_plan().frames.first()?;
        if first.base != 0
            || first.context.source_purpose != tcl_lexer::SourceSegmentationPurpose::WholeInput
            || first.exit.is_some()
            || outcomes.normal_completion.is_none()
            || !outcomes.abrupt.is_empty()
        {
            return None;
        }
        let bindings = prefix.retained_command_realm()?.source_bindings_ref();
        let origin = bindings.source_origin()?;
        let state = outcomes.normal.as_ref()?;
        if !Arc::ptr_eq(origin, &first.source)
            || state.variable_frame != first.context.frame
            || state
                .current_source_origin
                .as_ref()
                .is_none_or(|current| !Arc::ptr_eq(current, origin))
        {
            return None;
        }
        bindings.completed_original_world_from_normal_state(Arc::new((**state).clone()))
    }

    pub(super) fn outcomes_for(
        &self,
        prefix: &dyn crate::command_binding::BodyReport,
    ) -> Option<Arc<SourceOutcomes>> {
        self.matches_prefix_analysis(prefix).then_some(())?;
        Some(match &self.0 {
            ConditionalOutcomeKind::Regions(set) => Arc::clone(&set.normal.as_ref()?.0),
            ConditionalOutcomeKind::ThroughRegion(outcome) => Arc::clone(&outcome.outcomes),
        })
    }
    pub(super) fn graph_for(
        &self,
        prefix: &dyn crate::command_binding::BodyReport,
    ) -> Option<Arc<AdviceGraph>> {
        self.matches_prefix_analysis(prefix).then_some(())?;
        Some(match &self.0 {
            ConditionalOutcomeKind::Regions(set) => Arc::clone(&set.normal.as_ref()?.1),
            ConditionalOutcomeKind::ThroughRegion(outcome) => Arc::clone(&outcome.graph),
        })
    }
}

impl OriginalSourceConditionalContinuation {
    /// Continue only the kernel's authentic remaining root/namespace stack.
    /// Host publication/decode applicability remains separate and conditional.
    pub fn source_regions(
        &self,
        parent: &dyn crate::command_binding::BodyReport,
        child: &dyn crate::command_binding::BodyReport,
    ) -> Option<OriginalSourceConditionalRegionSet> {
        static MEMO: OnceLock<Mutex<Vec<Weak<RegionSetPayload>>>> = OnceLock::new();
        if !self.matches_parent_analysis(parent) || !self.matches_child_analysis(child) {
            return None;
        }
        let memo = MEMO.get_or_init(|| Mutex::new(Vec::new()));
        let find = |entries: &mut Vec<Weak<RegionSetPayload>>| {
            entries.retain(|entry| entry.strong_count() != 0);
            entries
                .iter()
                .filter_map(Weak::upgrade)
                .find(|entry| Arc::ptr_eq(&entry.continuation, &self.0))
        };
        if let Some(retained) = find(
            &mut memo
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        ) {
            return Some(OriginalSourceConditionalRegionSet(retained));
        }
        // Never hold the interner lock while running the shared source kernel.
        let result = Arc::new(self.replay_region_chain()?);
        let mut memo = memo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(retained) = find(&mut memo) {
            return Some(OriginalSourceConditionalRegionSet(retained));
        }
        memo.push(Arc::downgrade(&result));
        Some(OriginalSourceConditionalRegionSet(result))
    }

    fn replay_region_chain(&self) -> Option<RegionSetPayload> {
        let context = self.0.point.input().borrowed_context_registry();
        let mut incoming = Arc::clone(&self.0.child_outcomes);
        let mut graph = Arc::clone(&self.0.child_graph);
        let mut regions = Vec::<OriginalSourceConditionalRegion>::new();
        for index in (0..self.0.plan.frames.len()).rev() {
            let frame = &self.0.plan.frames[index];
            if incoming.normal_completion.is_none() || !incoming.abrupt.is_empty() {
                return Some(RegionSetPayload {
                    continuation: Arc::clone(&self.0),
                    regions,
                    complete: false,
                    normal: None,
                });
            }
            let state = incoming.normal.as_deref()?.clone();
            // Each selected child exits in the same source frame as its load.
            // An outer frame is entered only after the previous restoration.
            if state.variable_frame != frame.context.frame {
                return None;
            }
            graph = graph.in_conditional_namespace(&frame.context.namespace_key)?;
            let entry = SourceConditionalRegionEntry(Arc::new(RegionEntryPayload {
                continuation: Arc::clone(&self.0),
                predecessor: regions.last().cloned(),
                frame_index: index,
                incoming: Arc::clone(&incoming),
                graph: Arc::clone(&graph),
            }));
            let walked = walk_region(&entry, context);
            drop(entry);
            let RegionWalk {
                region,
                mut outcomes,
                graph: normal_graph,
            } = walked?;
            regions.push(region);
            // Completion remains conditional. Restore only this captured,
            // positively selected namespace's real parent activation, in order.
            if outcomes.normal_completion.is_none()
                || outcomes.normal.is_none()
                || !outcomes.abrupt.is_empty()
                || normal_graph.is_none()
            {
                return Some(RegionSetPayload {
                    continuation: Arc::clone(&self.0),
                    regions,
                    complete: false,
                    normal: None,
                });
            }
            if let Some(exit) = &frame.exit {
                if outcomes.normal.as_ref()?.variable_frame != exit.entered {
                    return None;
                }
                outcomes.restore_frame(&exit.parent_variables, &exit.parent);
            } else if index != 0 {
                return None;
            }
            incoming = Arc::new(outcomes);
            graph = normal_graph?;
        }
        let mut normal = (*incoming).clone();
        normal.restore_source_origin(Some(&self.0.point.allocation_site().source));
        Some(RegionSetPayload {
            continuation: Arc::clone(&self.0),
            regions,
            complete: true,
            normal: Some((Arc::new(normal), graph)),
        })
    }
}

struct RegionWalk {
    region: OriginalSourceConditionalRegion,
    outcomes: SourceOutcomes,
    graph: Option<Arc<AdviceGraph>>,
}
fn walk_region(
    entry: &SourceConditionalRegionEntry,
    context: &ContextRegistry,
) -> Option<RegionWalk> {
    static MEMO: OnceLock<Mutex<Vec<Weak<RegionPayload>>>> = OnceLock::new();
    let memo = MEMO.get_or_init(|| Mutex::new(Vec::new()));
    let find = |entries: &mut Vec<Weak<RegionPayload>>| {
        entries.retain(|candidate| candidate.strong_count() != 0);
        entries.iter().filter_map(Weak::upgrade).find(|candidate| {
            let previous = &candidate.entry.0;
            Arc::ptr_eq(&previous.continuation, &entry.0.continuation)
                && previous.predecessor == entry.0.predecessor
                && previous.frame_index == entry.0.frame_index
                && previous.incoming == entry.0.incoming
        })
    };
    if let Some(retained) = find(
        &mut memo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    ) {
        return Some(region_walk(retained));
    }
    let result = Arc::new(walk_region_uncached(entry.clone(), context)?);
    let mut memo = memo
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(retained) = find(&mut memo) {
        return Some(region_walk(retained));
    }
    memo.push(Arc::downgrade(&result));
    Some(region_walk(result))
}

fn region_walk(region: Arc<RegionPayload>) -> RegionWalk {
    RegionWalk {
        outcomes: (*region.outcomes).clone(),
        graph: region.graph.clone(),
        region: OriginalSourceConditionalRegion(region),
    }
}

fn trace_source_procedure_region(
    origin: &Arc<SourceOriginId>,
    entry: &SourceConditionalRegionEntry,
    frame: &SourceConditionalScriptFrame,
    outcomes: &SourceOutcomes,
    bindings: &SourceCommandBindings,
) {
    if matches!(option_env!("TCL_LSP_TRACE_COARSE_SOURCE"), Some("1")) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static RECORDS: AtomicUsize = AtomicUsize::new(0);
        if RECORDS.fetch_add(1, Ordering::Relaxed) < 64 {
            eprintln!(
                "HOST_PROC_EFFECTS region source={:p} bytes={} frame_index={} next={} commands={} normal={} complete={} abrupt={} deferred={} observations={} opaque={:?} unclosed={:?}",
                Arc::as_ptr(origin),
                origin.source_image().bytes().len(),
                entry.0.frame_index,
                frame.next,
                frame.commands.len(),
                outcomes.normal.is_some(),
                outcomes.normal_completion.is_some(),
                outcomes.abrupt.len(),
                bindings.deferred.len(),
                bindings.invocation_normal_results.len(),
                outcomes
                    .normal
                    .as_ref()
                    .map(|state| state.has_opaque_domain()),
                outcomes
                    .normal
                    .as_ref()
                    .map(|state| state.unclosed_command_world),
            );
        }
    }
}

fn walk_region_uncached(
    entry: SourceConditionalRegionEntry,
    context: &ContextRegistry,
) -> Option<RegionPayload> {
    let frame = entry.frame().clone();
    let point = entry.0.continuation.point.for_conditional_region(
        entry.clone(),
        (**entry.0.incoming.normal.as_ref()?).clone(),
        frame.context.namespace_key.clone(),
    )?;
    let supplied = point.internal_region_entry()?;
    let options = supplied.options();
    let mut state = point.child_state(
        context.commands().facts(),
        options,
        Some(frame.context.config),
    )?;
    let origin = Arc::new(SourceOriginId::from_kind(
        SourceOriginKind::InheritedPoint {
            parent: point.source_origin(),
            source: entry
                .0
                .continuation
                .point
                .allocation_site()
                .source
                .source_image()
                .clone(),
        },
    ));
    state.current_source_origin = Some(Arc::clone(&origin));
    let mut bindings = SourceCommandBindings {
        lexer_config: Some(frame.context.config),
        compilation_scope: supplied.compilation_scope,
        analyser_source_settings: Some(point.analyser_source_settings()),
        root_origin: Some(Arc::clone(&origin)),
        original_analysis_owner: Some(Arc::new(
            crate::command_binding::OriginalSourceAnalysisOwner {
                source_arguments_empty: false,
                source: Arc::clone(&origin),
                metadata: state.baseline.metadata_context.clone(),
                config: frame.context.config,
            },
        )),
        ..SourceCommandBindings::default()
    };
    // Reinstall the actual outer stack and exact ordinal; no whole-file
    // source preparation or byte-equivalent prefix reanalysis occurs.
    bindings.conditional_source.frames = entry.0.continuation.plan.frames[..entry.0.frame_index]
        .iter()
        .cloned()
        .map(|mut saved| {
            saved.source = Arc::clone(&origin);
            Some(saved)
        })
        .collect();
    let mut current = frame.clone();
    current.source = Arc::clone(&origin);
    current.ordinal_start = frame.next;
    bindings.conditional_source.resume = Some(current);
    let outcomes = bindings.walk_source_segments(
        &frame.image,
        frame.base,
        frame.commands.get(frame.next..)?,
        &mut state,
        &frame.context.borrowed(context.commands().facts()),
        None,
    );
    trace_source_procedure_region(&origin, &entry, &frame, &outcomes, &bindings);
    bindings.conditional_source.root_outcomes = Some(Arc::new(outcomes.clone()));
    bindings.original_completed_root_state = None;
    if let Some(normal) = &outcomes.normal {
        state = (**normal).clone();
    }
    bindings.final_state = Arc::new(state);
    bindings.invalidate_unpositioned_projections();
    let (normal_graph, normal_call_advice) = bindings
        .original_source_transition_seed()?
        .normal_source_outcome_advice(context, &bindings)
        .map_or((None, None), |(graph, tape)| {
            (Some(graph), Some(Arc::new(tape)))
        });
    Some(RegionPayload {
        point,
        entry,
        bindings: Arc::new(bindings),
        outcomes: Arc::new(outcomes),
        graph: normal_graph,
        normal_call_advice,
    })
}

impl OriginalSourceConditionalRegion {
    /// Positive original calls from this exact issued region. This supplies no
    /// whole-file catalogue or absence outside its authenticated commands.
    #[must_use]
    pub fn original_procedure_calls(
        &self,
        analysis: &dyn crate::command_binding::BodyReport,
    ) -> Option<Vec<crate::command_binding::OriginalSourceProcedureCall>> {
        self.matches_region_analysis(analysis).then_some(())?;
        let bindings = self.bindings();
        let owner = bindings.original_analysis_owner()?;
        owner.matches(bindings, self.input()).then_some(())?;
        let context = self.input().context_registry();
        let fallback = if self.0.normal_call_advice.is_none() {
            bindings.original_source_transition_advice_tape_for(
                &context,
                crate::command_binding::source_transition_advice::OriginalSourceCataloguePurpose::ConditionalRegion,
            )
        } else {
            None
        };
        let tape = self.0.normal_call_advice.as_deref().or(fallback.as_ref())?;
        Some(
            tape.native_procedure_calls()
                .filter_map(|call| {
                    let call = call.clone().with_input(
                        self.input(),
                        Arc::clone(owner),
                        bindings.original_inherited_source_entry(),
                    );
                    (self.owns_original_procedure_call(analysis, &call)
                        && call.matches_source_context(
                            self.source_image(),
                            self.input().lexer_config(),
                            &context,
                        ))
                    .then_some(call)
                })
                .collect(),
        )
    }

    pub(in crate::command_binding) fn matches_declaration_dependency(
        &self,
        analysis: &dyn crate::command_binding::BodyReport,
    ) -> bool {
        enum Dependency<'a> {
            Region(&'a OriginalSourceConditionalRegion),
            Continuation(&'a Arc<SourceConditionalContinuationPayload>),
            Outcome(&'a OriginalSourceConditionalOutcome),
        }
        let mut pending = vec![Dependency::Region(self)];
        for _ in 0..4096 {
            let Some(dependency) = pending.pop() else {
                return false;
            };
            match dependency {
                Dependency::Region(region) => {
                    if region.matches_region_analysis(analysis) {
                        return true;
                    }
                    pending.push(Dependency::Continuation(&region.0.entry.0.continuation));
                    if let Some(predecessor) = &region.0.entry.0.predecessor {
                        pending.push(Dependency::Region(predecessor));
                    }
                }
                Dependency::Continuation(payload) => {
                    let continuation = OriginalSourceConditionalContinuation(Arc::clone(payload));
                    if payload.point.matches_ancestor_analysis(analysis)
                        || continuation.matches_child_analysis(analysis)
                    {
                        return true;
                    }
                    if let Some(outcome) = &payload.conditional_outcome {
                        pending.push(Dependency::Outcome(outcome));
                    }
                }
                Dependency::Outcome(outcome) => match &outcome.0 {
                    ConditionalOutcomeKind::Regions(set) => {
                        pending.push(Dependency::Continuation(&set.continuation));
                        pending.extend(set.regions.iter().map(Dependency::Region));
                    }
                    ConditionalOutcomeKind::ThroughRegion(completed) => {
                        pending.push(Dependency::Region(&completed.region));
                        pending.push(Dependency::Outcome(&completed.completed));
                    }
                },
            }
        }
        false
    }

    /// Rejoin the exact parent and opaque child prefix retained by this region.
    /// The host must separately validate physical document and publication leases.
    #[must_use]
    pub fn matches_dependencies(
        &self,
        parent: &dyn crate::command_binding::BodyReport,
        child_prefix: &dyn crate::command_binding::BodyReport,
    ) -> bool {
        let continuation =
            OriginalSourceConditionalContinuation(Arc::clone(&self.0.entry.0.continuation));
        continuation.matches_parent_analysis(parent)
            && continuation.matches_child_analysis(child_prefix)
    }
    /// Exact same issuer-owned partial analysis. Host publication and ancestor
    /// leases remain separate; equal bytes or a whole-image match cannot renew it.
    #[must_use]
    pub fn matches_region_analysis(
        &self,
        analysis: &dyn crate::command_binding::BodyReport,
    ) -> bool {
        if analysis.retained_source_region() != Some(self)
            || analysis.analysis_context_unavailable()
            || analysis.resolved_input() != Some(self.input())
            || analysis.body_lexer_config() != Some(self.input().lexer_config())
        {
            return false;
        }
        let Some(realm) = analysis.retained_command_realm() else {
            return false;
        };
        let bindings = realm.source_bindings_ref();
        realm.matches_resolved_analysis_input(self.input())
            && realm.matches_original_source_image(self.source_image(), self.input().lexer_config())
            && bindings
                .original_analysis_owner()
                .zip(self.0.bindings.original_analysis_owner())
                .is_some_and(|(actual, expected)| Arc::ptr_eq(actual, expected))
            && bindings.original_inherited_source_entry() == Some(&self.0.point)
    }
    #[must_use]
    pub fn input(&self) -> &tcl_model::input::ResolvedAnalysisInput {
        self.0.point.input()
    }
    #[must_use]
    pub fn source_image(&self) -> &tcl_lexer::SourceImage {
        self.0
            .entry
            .0
            .continuation
            .point
            .allocation_site()
            .source
            .source_image()
    }
    #[must_use]
    pub fn commands(&self) -> &[tcl_source::segment::SegmentedCommand] {
        let frame = self.0.entry.frame();
        &frame.commands[frame.next..]
    }
    pub(crate) fn bindings(&self) -> &SourceCommandBindings {
        &self.0.bindings
    }
    #[must_use]
    pub fn entry(&self) -> Option<crate::command_binding::SourceAnalysisEntry> {
        self.0.point.internal_region_entry()
    }
    #[must_use]
    pub fn analyser_source_settings(
        &self,
    ) -> std::sync::Arc<tcl_model::input::OriginalAnalyserSourceSettings> {
        self.0.point.analyser_source_settings()
    }
    #[must_use]
    pub fn accepts_source_settings(
        &self,
        settings: &tcl_model::input::OriginalAnalyserSourceSettings,
    ) -> bool {
        self.0.point.accepts_source_settings(settings)
    }
}

impl OriginalSourceConditionalRegion {
    /// Original captured segments for this exact frame, not a whole-image scan.
    pub fn original_path_commands(
        &self,
        analysis: &dyn crate::command_binding::BodyReport,
    ) -> Option<(
        Vec<tcl_source::segment::SegmentedCommand>,
        SourceNamespaceKey,
    )> {
        self.matches_region_analysis(analysis).then_some(())?;
        let frame = self.0.entry.frame();
        let origin = self.0.bindings.source_origin()?;
        self.0
            .entry
            .original_plan(origin, self.input().lexer_config())?;
        Some((
            frame.commands.get(frame.next..)?.to_vec(),
            frame.context.namespace_key.clone(),
        ))
    }

    /// A replay join retains the exact immediate prefix and the actual issued
    /// frame inventory. A dependency ancestor or matching image is insufficient.
    pub(crate) fn reissues_original_source_command(
        &self,
        prefix: &dyn crate::command_binding::BodyReport,
        analysis: &dyn crate::command_binding::BodyReport,
        words: &[tcl_lexer::NativeWord],
    ) -> bool {
        let continuation =
            OriginalSourceConditionalContinuation(Arc::clone(&self.0.entry.0.continuation));
        if !continuation.matches_parent_analysis(prefix) || !self.matches_region_analysis(analysis)
        {
            return false;
        }
        let Some(head) = words.first() else {
            return false;
        };
        self.original_vectors().is_some_and(|vectors| {
            vectors.get(&head.span().start()).and_then(Option::as_deref) == Some(words)
        })
    }
}

impl OriginalSourceConditionalRegion {
    /// A current call can use its genuine selected procedure-body owner. This
    /// does not add the body command to generic region execution membership.
    #[must_use]
    pub fn owns_original_procedure_call(
        &self,
        analysis: &dyn crate::command_binding::BodyReport,
        call: &crate::command_binding::OriginalSourceProcedureCall,
    ) -> bool {
        if !self.matches_region_analysis(analysis) || !call.matches_region_call(self, analysis) {
            return false;
        }
        let Some(head) = call.original_words().first() else {
            return false;
        };
        if self.owns_original_command_at(analysis, head.span().start()) {
            return true;
        }
        call.caller_command_site().is_some_and(|site| {
            self.bindings()
                .source_origin()
                .is_some_and(|origin| Arc::ptr_eq(origin, &site.source))
                && self.owns_original_command_at(analysis, site.offset)
        })
    }

    /// Actual command-vector membership, not span containment. Quoted/braced
    /// data cannot create an executable vector. Script-body owners remain a
    /// separate registry-selected purpose and are not inferred from braces.
    #[must_use]
    pub fn owns_original_command_at(
        &self,
        analysis: &dyn crate::command_binding::BodyReport,
        offset: u32,
    ) -> bool {
        if !self.matches_region_analysis(analysis) {
            return false;
        }
        // Actual selected body descent has its own private kernel point owner;
        // lexical braces alone never supply this alternative.
        let binding = self.0.bindings.invocation_at_source("", offset);
        let selected_body_point = binding.invocation_site().is_some_and(|site| {
            self.0.bindings.source_origin() == Some(&site.source) && site.offset == offset
        }) && self
            .0
            .bindings
            .dispatch_points_at(offset)
            .any(|point| !point.declaration_preview)
            && binding.original_recorded_command().is_some();
        selected_body_point
            || self
                .original_vectors()
                .is_some_and(|vectors| vectors.get(&offset).is_some_and(Option::is_some))
    }

    fn original_vectors(
        &self,
    ) -> Option<std::collections::BTreeMap<u32, Option<Vec<tcl_lexer::NativeWord>>>> {
        let origin = self.0.bindings.source_origin()?;
        let plan = self
            .0
            .point
            .original_region_plan(origin, self.input().lexer_config())?;
        let mut vectors = std::collections::BTreeMap::new();
        retain_original_vectors(&plan, 0, &mut vectors)?;
        Some(vectors)
    }
}

fn retain_original_vectors(
    plan: &tcl_lexer::NativeScriptWordsPlan,
    depth: u32,
    vectors: &mut std::collections::BTreeMap<u32, Option<Vec<tcl_lexer::NativeWord>>>,
) -> Option<()> {
    if tcl_source::limits::MAX_SOURCE_NEST_DEPTH.exceeded(depth) || plan.fatal_tail.is_some() {
        return None;
    }
    for command in &plan.commands {
        let offset = command.words.first()?.span().start();
        vectors
            .entry(offset)
            .and_modify(|previous| {
                if previous.as_ref() != Some(&command.words) {
                    *previous = None;
                }
            })
            .or_insert_with(|| Some(command.words.clone()));
        for word in &command.words {
            for part in word.executable_parts().all_parts() {
                if let tcl_lexer::ExecutablePart::Command { body } = part.part {
                    let nested = plan.reborrow_command_substitution_plan(word, body).ok()?;
                    retain_original_vectors(&nested, depth.checked_add(1)?, vectors)?;
                }
            }
        }
    }
    Some(())
}

impl OriginalSourceConditionalRegion {
    /// Rejoin a completed sequential tail with its original unchanged prefix.
    /// The exact issued region and saved outer frames remain in the receipt;
    /// neither a fresh prefix nor URI/text equality can supply this join.
    pub fn return_outcome(
        &self,
        parent_prefix: &dyn crate::command_binding::BodyReport,
        first_child_prefix: &dyn crate::command_binding::BodyReport,
        region_analysis: &dyn crate::command_binding::BodyReport,
        completed: &OriginalSourceConditionalOutcome,
    ) -> Option<OriginalSourceConditionalOutcome> {
        static MEMO: OnceLock<Mutex<Vec<Weak<ThroughRegionOutcome>>>> = OnceLock::new();
        if !self.matches_dependencies(parent_prefix, first_child_prefix)
            || !self.matches_region_analysis(region_analysis)
            || !completed.matches_prefix_analysis(region_analysis)
            || !self.matches_remaining_stack(completed.entry_plan())
        {
            return None;
        }
        let memo = MEMO.get_or_init(|| Mutex::new(Vec::new()));
        let find = |entries: &mut Vec<Weak<ThroughRegionOutcome>>| {
            entries.retain(|entry| entry.strong_count() != 0);
            entries
                .iter()
                .filter_map(Weak::upgrade)
                .find(|entry| entry.region == *self && entry.completed == *completed)
        };
        if let Some(retained) = find(
            &mut memo
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        ) {
            return Some(OriginalSourceConditionalOutcome(
                ConditionalOutcomeKind::ThroughRegion(retained),
            ));
        }
        let outcome = Arc::new(self.project_completed_tail(region_analysis, completed)?);
        let mut memo = memo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(retained) = find(&mut memo) {
            return Some(OriginalSourceConditionalOutcome(
                ConditionalOutcomeKind::ThroughRegion(retained),
            ));
        }
        memo.push(Arc::downgrade(&outcome));
        Some(OriginalSourceConditionalOutcome(
            ConditionalOutcomeKind::ThroughRegion(outcome),
        ))
    }

    fn matches_remaining_stack(&self, actual: &super::SourceConditionalPlan) -> bool {
        let entry = &self.0.entry.0;
        let prefix = &entry.continuation.plan.frames[..entry.frame_index];
        let Some(current) = actual.frames.get(entry.frame_index) else {
            return false;
        };
        let Some(origin) = self.0.bindings.source_origin() else {
            return false;
        };
        for (expected, actual) in prefix.iter().zip(actual.frames.iter()) {
            let mut expected = expected.clone();
            expected.source = Arc::clone(origin);
            if &expected != actual {
                return false;
            }
        }
        let mut expected = self.0.entry.frame().clone();
        if current.next <= expected.next || current.next > expected.commands.len() {
            return false;
        }
        expected.source = Arc::clone(origin);
        expected.ordinal_start = expected.next;
        expected.next = current.next;
        &expected == current
    }

    fn project_completed_tail(
        &self,
        region_analysis: &dyn crate::command_binding::BodyReport,
        completed: &OriginalSourceConditionalOutcome,
    ) -> Option<ThroughRegionOutcome> {
        let mut outcomes = (*completed.outcomes_for(region_analysis)?).clone();
        let root = self.0.entry.0.continuation.plan.frames.first()?;
        let normal = outcomes.normal.as_ref()?;
        if outcomes.normal_completion.is_none()
            || !outcomes.abrupt.is_empty()
            || outcomes.native_normal_completion.is_some()
            || normal.variable_frame != root.context.frame
        {
            return None;
        }
        let graph = completed
            .graph_for(region_analysis)?
            .in_conditional_namespace(&root.context.namespace_key)?;
        outcomes.restore_source_origin(Some(
            &self.0.entry.0.continuation.point.allocation_site().source,
        ));
        Some(ThroughRegionOutcome {
            region: self.clone(),
            completed: completed.clone(),
            outcomes: Arc::new(outcomes),
            graph,
        })
    }
}

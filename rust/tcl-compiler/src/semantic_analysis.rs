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

//! Target-neutral semantic analysis facts owned by one function unit.
//!
//! This is an ownership and availability boundary, not an optimiser or a
//! backend plan.  The existing scalar SSA remains owned by
//! [`crate::compilation_unit::FunctionUnit`], and the existing optional
//! memory SSA remains opt-in.  This bundle adds the facts that can be built
//! faithfully from the current narrow executable-IR compatibility layer:
//! structured registry invocation outcomes, completion and effect inputs, and
//! executable world-state SSA. Source shapes outside that compatibility layer
//! retain a typed decline. Independently owned original source occurrences may
//! retain partial conditional registry metadata without entering executable IR.

mod source_metadata;

pub use source_metadata::{ConditionalSourceInvocationMetadata, ConditionalSourceMetadata};

use tcl_registry::facts::FactView;
use tcl_registry::model::semantic::SemanticContext;
use tcl_registry::{EffectFootprint, RegistrySemanticKey};

use crate::dispatch_proof::DispatchEntryAssumption;
use crate::executable_ir::{
    EvaluatedRegionCompletion, ExecutableFunction, ExecutableFunctionId,
    ExecutableMetadataBuildDecline, GenericInvoke, InvocationResolution, LoweredOperation,
    OpaqueRegion, SourceCompatibilityDecline, StructuredRegion,
    build_linear_executable_ir_with_metadata_context,
};
use crate::mixed_region_plan::{MixedPlanBuildError, MixedRegionPlan};
use tcl_model::semantic_optimisation::{SemanticOptimisationConfig, SemanticOptimisationPassId};
use crate::world_state_ssa::{
    ExecutableWorldStateSsa, WorldStateSsaDecline, build_executable_world_state_ssa,
};
use tcl_binding::command_binding::ir::Script;
use tcl_binding::registry_invocation::InvocationMetadataContext;
use tcl_model::completion::CompletionObligations;

/// Unforgeable authority carried by evidence produced inside common analysis.
///
/// Backend-facing proof constructors accept this token but cannot construct it:
/// the private field is owned by this module.  Future common passes should
/// create proof-bearing plans through focused methods here after establishing
/// their semantic obligations; merely being a backend is never authority to
/// assert that an obligation is absent or satisfied.
#[derive(Debug)]
pub struct CommonAnalysisProvenance {
    _private: (),
}

/// Static registry gates shared by every GVN candidate class.
///
/// An empty effect vector on its own is not enough: transition coverage can
/// remove a write from the ordinary footprint.  Reuse requires the explicit
/// pure/CSE registry traits, a closed and empty transition set, no direct
/// state accesses, and no callback barrier.  Result stability is judged by
/// the per-class predicates below; live dispatch stability is a separate
/// per-site proof ([`crate::dispatch_proof::SiteDispatchProof`]).
fn resolved_invocation_static_gvn_gates(resolved: &tcl_registry::InvocationFacts) -> bool {
    // Effect-free, not pure: a versioned-world result is effect-free with a
    // result that depends on the world; the referentially transparent gate
    // checks its own stability.
    if !(resolved.is_effect_free() && resolved.traits.contains(tcl_registry::Traits::CSE_CANDIDATE)) {
        return false;
    }
    if !resolved.effects.accesses().is_empty() || resolved.effects.requires_world_barrier() {
        return false;
    }
    if resolved.effects.legacy().command_table_mutation
        || !resolved.effects.legacy().frame_effects.is_empty()
        || !resolved.effects.legacy().side_effects.is_empty()
    {
        return false;
    }
    matches!(
        &resolved.state_transitions,
        tcl_registry::StateTransitionKnowledge::Declared(transitions) if transitions.facts().is_empty()
    )
}

/// Return whether one resolved registry invocation is a static GVN candidate
/// whose result depends only on its evaluated argument values.
pub fn resolved_invocation_is_gvn_candidate(
    resolved: &tcl_registry::InvocationFacts,
) -> bool {
    resolved.result_stability == tcl_registry::ResultStability::ReferentiallyTransparent
        && resolved_invocation_static_gvn_gates(resolved)
}

/// Return whether one resolved registry invocation is a static GVN candidate
/// whose result additionally reads registry-declared versioned world-state
/// domains.
///
/// Such a call is reusable only when the expression key includes the
/// world-state versions of every declared domain — which the semantic path
/// supplies from the dispatch-stability analysis.  Volatile and undeclared
/// results are never candidates.
pub fn resolved_invocation_is_versioned_world_gvn_candidate(
    resolved: &tcl_registry::InvocationFacts,
) -> bool {
    matches!(
        resolved.result_stability,
        tcl_registry::ResultStability::ReadsVersionedWorld(_)
    ) && resolved_invocation_static_gvn_gates(resolved)
}

#[cfg(test)]
pub(crate) const fn test_common_analysis_provenance() -> CommonAnalysisProvenance {
    CommonAnalysisProvenance { _private: () }
}

/// Target-neutral semantic facts attached to one
/// [`crate::compilation_unit::FunctionUnit`].
///
/// Source analyses retain their actual metadata owner independently of the
/// dispatch entry contract. Explicit standalone callers may supply their own
/// [`SemanticContext`]. A function with no retained source IR records a typed
/// unavailable state; unsupported source records its exact decline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticAnalysisBundle {
    context: Option<SemanticContext>,
    metadata_context: Option<RetainedSemanticMetadataContext>,
    registry_key: Option<RegistrySemanticKey>,
    executable: ExecutableAnalysisAvailability,
    source_metadata: ConditionalSourceMetadata,
    entry_assumption: DispatchEntryAssumption,
}

/// Retain a source driver's shared context without rebuilding its profile.
/// Explicitly borrowed metadata callers retain a complete availability view.
#[derive(Debug, Clone, PartialEq, Eq)]
enum RetainedSemanticMetadataContext {
    Source(tcl_model::input::ResolvedAnalysisInput),
    Borrowed(std::sync::Arc<tcl_registry::model::ResolvedContext>),
}
impl RetainedSemanticMetadataContext {
    fn from_supplied(context: InvocationMetadataContext<'_>) -> Self {
        context.source_analysis_input().map_or_else(
            || Self::Borrowed(std::sync::Arc::new(context.context().clone())),
            |input| Self::Source(input.clone()),
        )
    }
    fn context(&self) -> &tcl_registry::model::ResolvedContext {
        match self {
            Self::Source(input) => input.borrowed_context_registry().context(),
            Self::Borrowed(context) => context,
        }
    }
}

/// Source carrier rewrites remain private to the complete-bundle comparison.
struct BodySemanticSourceTransport {
    statements: Vec<(
        tcl_binding::command_binding::ir::Statement,
        tcl_binding::command_binding::ir::Statement,
    )>,
    tokens: std::collections::BTreeMap<
        u32,
        (
            tcl_binding::command_binding::ir::CommandTokens,
            tcl_binding::command_binding::ir::CommandTokens,
        ),
    >,
}

impl BodySemanticSourceTransport {
    fn new(mut original: Script, mut target_body: Script, delta: i64) -> Option<Self> {
        let original_tokens =
            tcl_binding::command_binding::BodySourceProofs::from_body(&original).tokens;
        let target_tokens =
            tcl_binding::command_binding::BodySourceProofs::from_body(&target_body).tokens;
        if original_tokens.len() != target_tokens.len() {
            return None;
        }
        let tokens = original_tokens
            .into_iter()
            .map(|(offset, original)| {
                let selected = u32::try_from(i64::from(offset) + delta).ok()?;
                Some((offset, (original, target_tokens.get(&selected)?.clone())))
            })
            .collect::<Option<std::collections::BTreeMap<_, _>>>()?;
        let mut original_statements = Vec::new();
        let mut target_statements = Vec::new();
        tcl_binding::command_binding::ir::for_each_script_mut(&mut original, &mut |script| {
            original_statements.extend(script.statements.iter().cloned());
        });
        tcl_binding::command_binding::ir::for_each_script_mut(&mut target_body, &mut |script| {
            target_statements.extend(script.statements.iter().cloned());
        });
        if original_statements.len() != target_statements.len() {
            return None;
        }
        let statements = original_statements
            .into_iter()
            .zip(target_statements)
            .collect::<Vec<_>>();
        for (index, (source, selected)) in statements.iter().enumerate() {
            if statements[..index]
                .iter()
                .any(|(other_source, other_target)| {
                    (source == other_source) != (selected == other_target)
                })
            {
                return None;
            }
        }
        Some(Self { statements, tokens })
    }
}

impl BodySemanticSourceTransport {
    fn rebind_lowered_operation(
        &self,
        operation: &mut crate::executable_ir::LoweredOperation,
    ) -> Option<()> {
        if operation.source != tcl_source::words::SourceSite::source(operation.statement.span()) {
            return None;
        }
        let mut statements = self
            .statements
            .iter()
            .filter_map(|(original, target)| (original == &operation.statement).then_some(target));
        let statement = statements.next()?;
        if statements.any(|other| other != statement) {
            return None;
        }
        let original = operation.original_tokens.as_ref()?;
        let (source, selected) = self.tokens.get(&operation.statement.span().start())?;
        if source != original.as_ref() {
            return None;
        }
        operation.original_tokens = Some(std::sync::Arc::new(selected.clone()));
        operation.statement = statement.clone();
        operation.source.span = statement.span();
        Some(())
    }
}

impl SemanticAnalysisBundle {
    /// Compare complete facts after a private owner transports authentic source carriers.
    /// The rebound value is never returned as execution or analysis authority.
    pub(crate) fn matches_rebound_source(
        &self,
        target: &Self,
        source: &tcl_binding::command_binding::AnalyticalBodyCorrespondence,
        target_source: &tcl_binding::command_binding::AnalyticalBodyCorrespondence,
    ) -> bool {
        let Some((source, target_body, delta)) = source.semantic_source_bodies(target_source)
        else {
            return false;
        };
        let Some(transport) = BodySemanticSourceTransport::new(source, target_body, delta) else {
            return false;
        };
        let mut rebound = self.clone();
        let function = match &mut rebound.executable {
            ExecutableAnalysisAvailability::Available(facts) => Some(&mut facts.function),
            ExecutableAnalysisAvailability::WorldStateDeclined { function, .. }
            | ExecutableAnalysisAvailability::WorldStateNotRequired { function } => Some(function),
            ExecutableAnalysisAvailability::ContextUnavailable
            | ExecutableAnalysisAvailability::SourceDeclined(_)
            | ExecutableAnalysisAvailability::SourceUnavailable => None,
        };
        if let Some(function) = function {
            if function.native_compilation_admission.is_some() {
                return false;
            }
            for instruction in function
                .blocks
                .iter_mut()
                .flat_map(|block| &mut block.instructions)
            {
                let crate::executable_ir::ExecutableInstruction::ExecuteLowered(operation) =
                    instruction
                else {
                    return false;
                };
                if transport.rebind_lowered_operation(operation).is_none() {
                    return false;
                }
            }
        }
        if rebound.source_metadata.rebind(&transport).is_none() {
            return false;
        }
        rebound == *target
    }

    /// Build facts from source-faithful IR under the explicitly resolved
    /// semantic context and dispatch entry contract.
    #[must_use]
    pub fn build(
        registry: FactView<'_>,
        context: Option<SemanticContext>,
        script: &Script,
        entry_assumption: DispatchEntryAssumption,
    ) -> Self {
        let mut bundle = Self::build_with_metadata_context(
            registry,
            context.map(Into::into),
            script,
            entry_assumption,
        );
        bundle.context = context;
        bundle.metadata_context = None;
        bundle
    }

    /// Build full semantic facts with the exact supplied metadata owner.
    /// Missing or foreign availability remains unavailable; source metadata
    /// supplies no entered Native command, frame or compiler admission.
    #[must_use]
    pub fn build_with_metadata_context(
        registry: FactView<'_>,
        context: Option<InvocationMetadataContext<'_>>,
        script: &Script,
        entry_assumption: DispatchEntryAssumption,
    ) -> Self {
        let context = context.filter(|context| context.matches_registry(registry));
        if context.is_none() {
            return Self::from_executable(
                None,
                ExecutableAnalysisAvailability::ContextUnavailable,
                entry_assumption,
            );
        }
        let executable = match build_linear_executable_ir_with_metadata_context(
            registry,
            context,
            ExecutableFunctionId::new(0),
            script,
        ) {
            Ok(function) => match build_executable_world_state_ssa(&function) {
                Ok(world_state_ssa) => {
                    ExecutableAnalysisAvailability::Available(ExecutableSemanticFacts {
                        function,
                        world_state_ssa,
                    })
                }
                Err(decline) => {
                    ExecutableAnalysisAvailability::WorldStateDeclined { function, decline }
                }
            },
            Err(ExecutableMetadataBuildDecline::Source(decline)) => {
                ExecutableAnalysisAvailability::SourceDeclined(decline)
            }
            Err(ExecutableMetadataBuildDecline::ContextUnavailable) => {
                ExecutableAnalysisAvailability::ContextUnavailable
            }
        };
        let mut bundle = Self::from_executable(None, executable, entry_assumption);
        bundle.registry_key = context.map(|_| registry.snapshot().semantic_key());
        bundle.metadata_context = context.map(RetainedSemanticMetadataContext::from_supplied);
        bundle.source_metadata = ConditionalSourceMetadata::build(registry, context, script);
        bundle
    }

    /// Build the executable invocation facts used by interactive GVN, and
    /// materialise world-state SSA only when an invocation can actually enter
    /// GVN's reusable-value domain.
    ///
    /// The full [`Self::build`] path remains available to backends and deep
    /// analyses that consume world-state versions directly. Ordinary LSP
    /// indexing must not pay that graph cost merely to discover that every
    /// invocation fails GVN's closed-world eligibility predicate.
    #[must_use]
    pub fn build_for_interactive_analysis(
        registry: FactView<'_>,
        context: Option<SemanticContext>,
        script: &Script,
        entry_assumption: DispatchEntryAssumption,
    ) -> Self {
        let mut bundle = Self::build_for_interactive_analysis_with_metadata_context(
            registry,
            context.map(Into::into),
            script,
            entry_assumption,
        );
        bundle.context = context;
        bundle.metadata_context = None;
        bundle
    }

    /// Interactive facts under the supplied source availability, with no
    /// profile-context fallback. Retained source grammar stays independent.
    #[must_use]
    pub fn build_for_interactive_analysis_with_metadata_context(
        registry: FactView<'_>,
        context: Option<InvocationMetadataContext<'_>>,
        script: &Script,
        entry_assumption: DispatchEntryAssumption,
    ) -> Self {
        let context = context.filter(|context| context.matches_registry(registry));
        if context.is_none() {
            return Self::from_executable(
                None,
                ExecutableAnalysisAvailability::ContextUnavailable,
                entry_assumption,
            );
        }
        // A unit whose dispatch entry contract is `UnknownWorld` starts at the
        // contents lattice's top element, and widening is absorbing, so no
        // site proof it could produce would ever succeed. Building its world
        // graph would materialise a structure whose only interactive consumer
        // is that proof. The deep [`Self::build`] path is unaffected: code
        // generation and auditing consume the graph directly.
        let proof_can_succeed = entry_assumption != DispatchEntryAssumption::UnknownWorld;
        let executable = match build_linear_executable_ir_with_metadata_context(
            registry,
            context,
            ExecutableFunctionId::new(0),
            script,
        ) {
            Ok(function) if proof_can_succeed && interactive_gvn_needs_world_state(&function) => {
                match build_executable_world_state_ssa(&function) {
                    Ok(world_state_ssa) => {
                        ExecutableAnalysisAvailability::Available(ExecutableSemanticFacts {
                            function,
                            world_state_ssa,
                        })
                    }
                    Err(decline) => {
                        ExecutableAnalysisAvailability::WorldStateDeclined { function, decline }
                    }
                }
            }
            Ok(function) => ExecutableAnalysisAvailability::WorldStateNotRequired { function },
            Err(ExecutableMetadataBuildDecline::Source(decline)) => {
                ExecutableAnalysisAvailability::SourceDeclined(decline)
            }
            Err(ExecutableMetadataBuildDecline::ContextUnavailable) => {
                ExecutableAnalysisAvailability::ContextUnavailable
            }
        };
        let mut bundle = Self::from_executable(None, executable, entry_assumption);
        bundle.registry_key = context.map(|_| registry.snapshot().semantic_key());
        bundle.metadata_context = context.map(RetainedSemanticMetadataContext::from_supplied);
        bundle.source_metadata = ConditionalSourceMetadata::build(registry, context, script);
        bundle
    }

    /// Build an explicit unavailable bundle for a function build that did not
    /// retain a source script.
    #[must_use]
    pub fn unavailable(context: Option<SemanticContext>) -> Self {
        Self::from_executable(
            context,
            if context.is_some() {
                ExecutableAnalysisAvailability::SourceUnavailable
            } else {
                ExecutableAnalysisAvailability::ContextUnavailable
            },
            DispatchEntryAssumption::UnknownWorld,
        )
    }

    /// Record missing source independently of supplied metadata availability.
    /// A valid retained owner remains visible without creating invocation,
    /// frame or execution facts; missing or foreign input stays unavailable.
    #[must_use]
    pub fn unavailable_with_metadata_context(
        registry: FactView<'_>,
        context: Option<InvocationMetadataContext<'_>>,
    ) -> Self {
        let context = context.filter(|context| context.matches_registry(registry));
        let executable = if context.is_some() {
            ExecutableAnalysisAvailability::SourceUnavailable
        } else {
            ExecutableAnalysisAvailability::ContextUnavailable
        };
        let mut bundle =
            Self::from_executable(None, executable, DispatchEntryAssumption::UnknownWorld);
        bundle.registry_key = context.map(|_| registry.snapshot().semantic_key());
        bundle.metadata_context = context.map(RetainedSemanticMetadataContext::from_supplied);
        bundle
    }

    /// The explicit standalone context, when this bundle used that ingress.
    /// Supplied source analyses expose their actual [`Self::metadata_context`]
    /// instead of constructing a default environment handle.
    #[must_use]
    pub const fn context(&self) -> Option<SemanticContext> {
        self.context
    }

    /// Exact retained availability used to select this bundle's invocation
    /// metadata. This is independent of source grammar and Native execution.
    #[must_use]
    pub fn metadata_context(&self) -> Option<&tcl_registry::model::ResolvedContext> {
        self.metadata_context
            .as_ref()
            .map(RetainedSemanticMetadataContext::context)
            .or_else(|| self.context.map(SemanticContext::context))
    }

    /// Whether this store has the same complete semantic identity as the
    /// registry that selected this bundle's invocation facts.
    #[must_use]
    pub fn matches_registry(&self, registry: FactView<'_>) -> bool {
        self.registry_key
            .as_ref()
            .is_some_and(|key| *key == registry.snapshot().semantic_key())
    }

    /// The executable-IR availability, including every typed decline.
    #[must_use]
    pub const fn executable(&self) -> &ExecutableAnalysisAvailability {
        &self.executable
    }

    /// Conditional registry metadata over represented original source occurrences.
    /// This partial inventory is independent of executable invocation availability.
    #[must_use]
    pub const fn conditional_source_metadata(&self) -> &ConditionalSourceMetadata {
        &self.source_metadata
    }

    /// The mixed per-region plan for this bundle, or why no faithful plan was
    /// available.
    ///
    /// Built on demand rather than retained.  Interactive analysis constructs a
    /// bundle for every procedure on every keystroke and never reads this plan,
    /// whereas its consumers — the WASM pipeline and Explorer — ask for it once
    /// per compile.  Retaining it would put a whole-function plan build and its
    /// validation on the per-keystroke path for no consumer.
    #[must_use]
    pub fn mixed_plan(&self) -> MixedRegionPlanAvailability {
        match self.executable.function() {
            Some(function) => match MixedRegionPlan::build(function) {
                Ok(plan) => MixedRegionPlanAvailability::Available(plan),
                Err(decline) => MixedRegionPlanAvailability::Declined(decline),
            },
            None => MixedRegionPlanAvailability::ExecutableUnavailable,
        }
    }

    /// Return mixed-region evidence after explicitly enabled common semantic
    /// optimisation passes have run.
    ///
    /// The retained bundle remains the conservative, pass-disabled baseline.
    /// Provenance for guard and representation proofs is created only inside
    /// this semantic-analysis boundary.
    #[must_use]
    pub fn mixed_plan_with_optimisations(
        &self,
        config: SemanticOptimisationConfig,
    ) -> MixedRegionPlanAvailability {
        let baseline = self.mixed_plan();
        if !config.is_enabled(SemanticOptimisationPassId::GuardedIntrinsic) {
            return baseline;
        }
        let (function, plan) = match (self.executable.function(), baseline) {
            (Some(function), MixedRegionPlanAvailability::Available(plan)) => (function, plan),
            (_, baseline) => return baseline,
        };
        let provenance = CommonAnalysisProvenance { _private: () };
        let runtime_version = self
            .metadata_context()
            .or_else(|| self.context.map(SemanticContext::context))
            .and_then(|context| context.environment.point())
            .and_then(tcl_dialect::model::DialectPoint::tcl_version);
        match plan.select_guarded_boxed_intrinsics(function, runtime_version, &provenance) {
            Ok(plan) => MixedRegionPlanAvailability::Available(plan),
            Err(error) => {
                MixedRegionPlanAvailability::Declined(MixedPlanBuildError::InvalidPlan(error))
            }
        }
    }

    /// The dispatch entry contract this unit's world proofs are made under.
    #[must_use]
    pub const fn dispatch_entry_assumption(&self) -> DispatchEntryAssumption {
        self.entry_assumption
    }

    const fn from_executable(
        context: Option<SemanticContext>,
        executable: ExecutableAnalysisAvailability,
        entry_assumption: DispatchEntryAssumption,
    ) -> Self {
        Self {
            context,
            metadata_context: None,
            registry_key: None,
            executable,
            source_metadata: ConditionalSourceMetadata::unavailable(),
            entry_assumption,
        }
    }
}

/// Availability of the target-neutral mixed per-region execution plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MixedRegionPlanAvailability {
    /// Every executable region has retained selection and decline evidence.
    Available(MixedRegionPlan),
    /// No executable function was available; its precise reason remains in
    /// [`ExecutableAnalysisAvailability`].
    ExecutableUnavailable,
    /// Executable IR existed, but mixed planning declined without guessing.
    Declined(MixedPlanBuildError),
}

impl MixedRegionPlanAvailability {
    /// Return the retained plan when construction succeeded.
    #[must_use]
    pub const fn plan(&self) -> Option<&MixedRegionPlan> {
        match self {
            Self::Available(plan) => Some(plan),
            Self::ExecutableUnavailable | Self::Declined(_) => None,
        }
    }
}

/// Availability of the target-neutral executable semantic facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutableAnalysisAvailability {
    /// The attachment carried no resolved environment. A per-document sidecar
    /// deliberately never invents one; the state is an absent
    /// [`SemanticContext`].
    ContextUnavailable,
    /// Executable IR and world-state SSA were both constructed and validated.
    Available(ExecutableSemanticFacts),
    /// Executable IR was constructed, but the world-state renamer declined it.
    ///
    /// Invocation, completion, and effect inputs remain available through the
    /// retained executable function; only the derived world SSA is absent.
    WorldStateDeclined {
        /// The validated executable semantic function.
        function: ExecutableFunction,
        /// Why the common world-state SSA builder declined it.
        decline: WorldStateSsaDecline,
    },
    /// Executable invocation facts were retained, but no invocation could
    /// enter interactive GVN's reusable-value domain, so no world-state graph
    /// was requested.
    WorldStateNotRequired {
        /// The validated executable semantic function.
        function: ExecutableFunction,
    },
    /// The source IR was outside the deliberately narrow executable subset.
    SourceDeclined(SourceCompatibilityDecline),
    /// No source script was supplied by this function-build entry point.
    SourceUnavailable,
}

impl ExecutableAnalysisAvailability {
    /// Return the executable IR when it was built, even if only the
    /// world-state derivation declined.
    #[must_use]
    pub const fn function(&self) -> Option<&ExecutableFunction> {
        match self {
            Self::Available(facts) => Some(&facts.function),
            Self::WorldStateDeclined { function, .. }
            | Self::WorldStateNotRequired { function } => Some(function),
            Self::ContextUnavailable | Self::SourceDeclined(_) | Self::SourceUnavailable => None,
        }
    }

    /// Return world-state SSA when its common renamer completed.
    #[must_use]
    pub const fn world_state_ssa(&self) -> Option<&ExecutableWorldStateSsa> {
        match self {
            Self::Available(facts) => Some(&facts.world_state_ssa),
            Self::WorldStateDeclined { .. }
            | Self::WorldStateNotRequired { .. }
            | Self::ContextUnavailable
            | Self::SourceDeclined(_)
            | Self::SourceUnavailable => None,
        }
    }

    /// Iterate generic invocations with their structured registry outcomes.
    ///
    /// A resolved outcome owns [`tcl_registry::InvocationFacts`]; an
    /// unresolved outcome preserves why no descriptor could safely be chosen.
    pub fn invocations(&self) -> impl Iterator<Item = &GenericInvoke> {
        self.function().into_iter().flat_map(|function| {
            function.blocks.iter().flat_map(|block| {
                block
                    .instructions
                    .iter()
                    .filter_map(|instruction| match instruction {
                        crate::executable_ir::ExecutableInstruction::Invoke(invoke) => Some(invoke),
                        crate::executable_ir::ExecutableInstruction::EvaluateWord { .. }
                        | crate::executable_ir::ExecutableInstruction::ExpandWord { .. }
                        | crate::executable_ir::ExecutableInstruction::BuildArgv { .. }
                        | crate::executable_ir::ExecutableInstruction::ExecuteLowered(_)
                        | crate::executable_ir::ExecutableInstruction::ExecuteOpaqueRegion(_)
                        | crate::executable_ir::ExecutableInstruction::EvaluateExpr { .. }
                        | crate::executable_ir::ExecutableInstruction::MatchPattern { .. }
                        | crate::executable_ir::ExecutableInstruction::IterateLists { .. }
                        | crate::executable_ir::ExecutableInstruction::JoinCompletion { .. }
                        | crate::executable_ir::ExecutableInstruction::WriteCompletionCell {
                            ..
                        }
                        | crate::executable_ir::ExecutableInstruction::CompleteStructuredRegion(
                            _,
                        )
                        | crate::executable_ir::ExecutableInstruction::CompleteEvaluatedRegion(_) => None,
                    })
            })
        })
    }

    /// Iterate already-lowered operations that retain a registry-owned
    /// structural descriptor but deliberately carry no forged command identity.
    pub fn lowered_operations(&self) -> impl Iterator<Item = &LoweredOperation> {
        self.function().into_iter().flat_map(|function| {
            function.blocks.iter().flat_map(|block| {
                block.instructions.iter().filter_map(|instruction| {
                    if let crate::executable_ir::ExecutableInstruction::ExecuteLowered(operation) =
                        instruction
                    {
                        Some(operation)
                    } else {
                        None
                    }
                })
            })
        })
    }

    /// Iterate structured compatibility regions that remain executable world
    /// barriers instead of declining the whole containing function.
    pub fn opaque_regions(&self) -> impl Iterator<Item = &OpaqueRegion> {
        self.function().into_iter().flat_map(|function| {
            function.blocks.iter().flat_map(|block| {
                block.instructions.iter().filter_map(|instruction| {
                    if let crate::executable_ir::ExecutableInstruction::ExecuteOpaqueRegion(
                        region,
                    ) = instruction
                    {
                        Some(region)
                    } else {
                        None
                    }
                })
            })
        })
    }

    /// Iterate structured control regions that now carry real executable
    /// edges instead of a conservative opaque barrier.
    pub fn structured_regions(&self) -> impl Iterator<Item = &StructuredRegion> {
        self.function().into_iter().flat_map(|function| {
            function.blocks.iter().flat_map(|block| {
                block.instructions.iter().filter_map(|instruction| {
                    if let crate::executable_ir::ExecutableInstruction::CompleteStructuredRegion(
                        region,
                    ) = instruction
                    {
                        Some(region)
                    } else {
                        None
                    }
                })
            })
        })
    }

    /// Iterate wrapper completions whose scripts already have executable edges.
    ///
    /// These are metadata for the residual wrapper, not a second invocation of
    /// its original source. Consumers must not replay the wrapper after its phases.
    ///
    /// ```
    /// use tcl_compiler::semantic_analysis::ExecutableAnalysisAvailability;
    /// let unavailable = ExecutableAnalysisAvailability::SourceUnavailable;
    /// assert_eq!(unavailable.evaluated_regions().count(), 0);
    /// ```
    pub fn evaluated_regions(&self) -> impl Iterator<Item = &EvaluatedRegionCompletion> {
        self.function().into_iter().flat_map(|function| {
            function.blocks.iter().flat_map(|block| {
                block.instructions.iter().filter_map(|instruction| {
                    if let crate::executable_ir::ExecutableInstruction::CompleteEvaluatedRegion(
                        region,
                    ) = instruction
                    {
                        Some(region)
                    } else {
                        None
                    }
                })
            })
        })
    }

    /// Iterate completion inputs for generic invocation sites.
    ///
    /// Unresolved heads are deliberately conservative, not assumed to have a
    /// successful or effect-free completion contract.
    pub fn completion_inputs(&self) -> impl Iterator<Item = CompletionObligations> + '_ {
        self.invocations()
            .map(|invoke| match &invoke.resolution {
                InvocationResolution::Resolved(facts) => {
                    CompletionObligations::from_descriptor(facts.completion)
                }
                InvocationResolution::Unresolved(_) => CompletionObligations::conservative(),
            })
            .chain(
                self.lowered_operations()
                    .map(|_| CompletionObligations::conservative()),
            )
            .chain(
                self.opaque_regions()
                    .map(|_| CompletionObligations::conservative()),
            )
            .chain(
                self.evaluated_regions()
                    .map(|_| CompletionObligations::conservative()),
            )
    }

    /// Iterate effect inputs without fabricating a closed footprint for an
    /// unresolved invocation.
    pub fn effect_inputs(&self) -> impl Iterator<Item = InvocationEffectInput<'_>> {
        self.invocations()
            .map(|invoke| match &invoke.resolution {
                InvocationResolution::Resolved(facts) => {
                    InvocationEffectInput::Resolved(facts.world_state_effects())
                }
                InvocationResolution::Unresolved(_) => InvocationEffectInput::ConservativeUnknown,
            })
            .chain(
                self.lowered_operations()
                    .map(|_| InvocationEffectInput::ConservativeUnknown),
            )
            .chain(
                self.opaque_regions()
                    .map(|_| InvocationEffectInput::ConservativeUnknown),
            )
            .chain(
                self.evaluated_regions()
                    .map(|_| InvocationEffectInput::ConservativeUnknown),
            )
    }
}

fn interactive_gvn_needs_world_state(function: &ExecutableFunction) -> bool {
    function.blocks.iter().any(|block| {
        block.instructions.iter().any(|instruction| {
            let crate::executable_ir::ExecutableInstruction::Invoke(invoke) = instruction else {
                return false;
            };
            matches!(
                &invoke.resolution,
                InvocationResolution::Resolved(facts)
                    if resolved_invocation_is_gvn_candidate(facts)
                        || resolved_invocation_is_versioned_world_gvn_candidate(facts)
            )
        })
    })
}

/// Executable semantic facts whose common derivations all succeeded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutableSemanticFacts {
    /// The source-faithful executable semantic IR.
    pub function: ExecutableFunction,
    /// CFG-aware SSA over registry-owned interpreter-world state.
    pub world_state_ssa: ExecutableWorldStateSsa,
}

/// One invocation's effect input for later common analyses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvocationEffectInput<'a> {
    /// The fully resolved registry-owned effect footprint.
    Resolved(&'a EffectFootprint),
    /// A computed or registry-unknown command head retains the generic Tcl
    /// all-world obligation; no precise footprint was manufactured.
    ConservativeUnknown,
}

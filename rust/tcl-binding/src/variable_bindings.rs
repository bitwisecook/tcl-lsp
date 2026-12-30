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

//! Program-point variable bindings. Registry transitions select the grammar;
//! this owner follows cell links and joins state along executable CFG edges.

use crate::command_binding::ir_facts::CommandTokensBinding;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use tcl_core_types::Shared;
use tcl_registry::facts::FactView;

#[cfg(test)]
use tcl_registry::FrameLevel;
use tcl_registry::{VariableAliasTarget, VariableCellAliasTransition};

use crate::command_binding::cfg::{BlockId, Function};
use crate::command_binding::ir::Statement;
use crate::var_resolve::{ResolveContext, cell_key, resolve_literal_access};
use tcl_names::place;
use tcl_names::place::{CellGeneration, CellOwner, Place, PlaceKind};

mod alias_binding;
mod alias_targets;
mod cell_lifetimes;
mod invocation_transfer;
mod namespace_cells;
mod namespace_retirement;
mod source_places;
mod variable_traces;

pub use alias_binding::{
    AliasBindingValidity, CallerReferenceBinding, alias_binding_validity, bind_caller_reference,
};
pub(crate) use alias_binding::{
    alias_destination_is_direct, alias_registration_is_closed, bind_entry_global_link,
};
pub(crate) use cell_lifetimes::destroy_captured_cell;
pub use cell_lifetimes::destroy_literal_binding;
pub use invocation_transfer::{
    SourceIterationBindingOutcome, transfer_source_iteration_bindings, transfer_statement,
};
pub(crate) use invocation_transfer::{
    transfer_captured_variable_outputs, transfer_finite_iteration_bindings,
    transfer_resolved_invocation,
};
pub(crate) use namespace_cells::{
    SourceNamespaceTransfer, source_increment_contents, transfer_source_namespace_cells_with_input,
};
pub use namespace_cells::{
    fresh_namespace_cells, transfer_source_namespace_cells,
    transfer_source_namespace_cells_with_output_order,
};
pub use namespace_retirement::namespace_destruction_places;
pub(crate) use namespace_retirement::{
    complete_pending_namespace_retirements, delete_namespace_cells_in_identity,
    namespace_destruction_places_with_metadata_context,
};
pub(crate) use source_places::{
    contents_write_operand, source_variable_definitions_with_original_operands,
    source_variable_read_places_with_original_operands,
    source_variable_write_places_with_original_operands,
    source_variable_write_places_with_output_order_and_original_operands,
    variable_output_operand_access, variable_output_operand_access_with_original_operands,
};
pub use source_places::{
    source_variable_read_places, source_variable_write_places,
    source_variable_write_places_with_output_order, uncertain_variable_output_addresses,
    variable_operand_access,
};
pub(crate) use variable_traces::variable_trace_registration_is_closed_with_original_operands;

/// Exact effective post-head operands retained by the original invocation
/// producer. A missing source facet never falls back to its logical display.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OriginalVariableInvocation {
    compiled_operands: Vec<
        Option<
            crate::command_binding::original_variable_compilation::OriginalCompiledVariableOperand,
        >,
    >,
    inputs: Vec<Option<crate::signature_scan::scope::SignatureSourceNameInput>>,
    compiled_locals: Vec<
        Option<
            crate::command_binding::original_variable_compilation::OriginalCompiledNamespaceLocal,
        >,
    >,
}

impl OriginalVariableInvocation {
    pub(crate) fn argument_count(&self) -> usize {
        self.inputs.len()
    }

    pub(crate) fn from_original_inputs(
        inputs: Vec<Option<crate::signature_scan::scope::SignatureSourceNameInput>>,
        compiled_locals: Vec<Option<crate::command_binding::original_variable_compilation::OriginalCompiledNamespaceLocal>>,
    ) -> Self {
        Self {
            inputs,
            compiled_locals,
            compiled_operands: Vec::new(),
        }
    }

    pub(crate) fn with_compiled_operands(
        mut self,
        operands: Vec<Option<crate::command_binding::original_variable_compilation::OriginalCompiledVariableOperand>>,
    ) -> Self {
        self.compiled_operands = operands;
        self
    }

    /// The first operand alone, in a command of `count` arguments.
    pub(crate) fn first_of(&self, count: usize) -> Self {
        fn first<T: Clone>(operands: &[Option<T>], count: usize) -> Vec<Option<T>> {
            let mut kept = operands.iter().take(1).cloned().collect::<Vec<_>>();
            kept.resize(count, None);
            kept
        }
        Self {
            compiled_operands: first(&self.compiled_operands, count),
            inputs: first(&self.inputs, count),
            compiled_locals: first(&self.compiled_locals, count),
        }
    }

    /// The activation the compiled words were read in.
    pub(crate) fn activation(&self) -> Option<&String> {
        self.compiled_operands
            .iter()
            .flatten()
            .find_map(|operand| operand.activation())
            .or_else(|| {
                let local = self.compiled_locals.iter().flatten().next()?;
                Some(local.activation())
            })
    }

    /// These operands in another activation of the body that holds the
    /// command. What a word names in its frame does not depend on the call.
    pub(crate) fn in_activation(&self, activation: &str) -> Self {
        Self {
            compiled_operands: self
                .compiled_operands
                .iter()
                .map(|operand| Some(operand.as_ref()?.in_activation(activation)))
                .collect(),
            inputs: self.inputs.clone(),
            compiled_locals: self
                .compiled_locals
                .iter()
                .map(|local| Some(local.as_ref()?.in_activation(activation)))
                .collect(),
        }
    }

    /// What two runs of one invocation agree on: an operand whose bytes differ
    /// between them, such as a value a loop changes, names no place, and the
    /// others keep theirs. `None` where the runs disagree on the operand count
    /// or on a compiled local.
    pub(crate) fn join(&self, other: &Self) -> Option<Self> {
        let aligned = self
            .activation()
            .filter(|own| other.activation().is_some_and(|other| other != *own))
            .map(|own| other.in_activation(own));
        let other = aligned.as_ref().unwrap_or(other);
        if self.inputs.len() != other.inputs.len()
            || self.compiled_operands.len() != other.compiled_operands.len()
            || self.compiled_locals != other.compiled_locals
        {
            return None;
        }
        let mut joined = self.clone();
        for (input, other) in joined.inputs.iter_mut().zip(&other.inputs) {
            if input != other {
                *input = None;
            }
        }
        for (index, other) in other.compiled_operands.iter().enumerate() {
            if &joined.compiled_operands[index] != other {
                joined.compiled_operands[index] = None;
                *joined.inputs.get_mut(index)? = None;
            }
        }
        Some(joined)
    }

    pub(crate) fn access(
        &self,
        argument_index: usize,
        context: &ResolveContext,
        registry: FactView<'_>,
        operation: tcl_registry::TraceOperation,
        whole_array: bool,
    ) -> Place {
        if let Some(Some(operand)) = self.compiled_operands.get(argument_index) {
            return operand.resolve(context, registry, whole_array, operation);
        }
        self.input(argument_index, context)
            .map_or_else(place::unknown_top, |input| {
                crate::var_resolve::resolve_original_name_input(
                    input,
                    context,
                    registry,
                    whole_array,
                    operation,
                )
            })
    }

    pub(crate) fn input(
        &self,
        argument_index: usize,
        context: &ResolveContext,
    ) -> Option<&crate::signature_scan::scope::SignatureSourceNameInput> {
        self.inputs
            .get(argument_index)?
            .as_ref()
            .filter(|input| input.is_current(context))
    }

    pub(crate) fn trace_subject_access(
        &self,
        argument_index: usize,
        context: &ResolveContext,
        registry: FactView<'_>,
    ) -> Place {
        let Some(input) = self.input(argument_index, context) else {
            return place::unknown_top();
        };
        let Ok(subject) = input
            .policy()
            .recipe()
            .trace_registration_input(input.bytes())
        else {
            return place::unknown_top();
        };
        crate::var_resolve::resolve_evaluated_variable_input(
            tcl_syntax::naming::NativeVariableInputForm::Combined(subject.selected()),
            context,
            false,
            registry,
            tcl_registry::TraceOperation::Read,
        )
    }

    /// Jim unset addresses the actual local table independently of its
    /// retained static fallback. Other engines cannot borrow this purpose.
    pub(crate) fn raw_unset_slot(
        &self,
        argument_index: usize,
        context: &ResolveContext,
        registry: FactView<'_>,
    ) -> Option<Place> {
        let input = self.input(argument_index, context)?;
        if context
            .execution_name_policy
            .and_then(tcl_syntax::naming::ExecutionNamePolicy::native_recipe)
            != Some(input.policy())
        {
            return None;
        }
        input.policy().recipe().is_jim084().then(|| {
            crate::var_resolve::resolve_original_alias_destination_bytes(
                input.bytes(),
                context,
                registry,
            )
        })
    }

    pub(crate) fn compiled_local(
        &self,
        argument_index: usize,
    ) -> Option<
        &crate::command_binding::original_variable_compilation::OriginalCompiledNamespaceLocal,
    > {
        self.compiled_locals.get(argument_index)?.as_ref()
    }

    fn subject_input(
        &self,
        subject: &tcl_registry::TransitionSubject,
        context: &ResolveContext,
    ) -> Option<&crate::signature_scan::scope::SignatureSourceNameInput> {
        self.input(subject.argument_index()?, context)
    }
}

/// A quiet, positioned scalar write in a positively selected Logical model.
/// Its contents and cell belong to source advice, independently of Native
/// allocation, handler completion, runtime effects and executable erasure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConditionalLogicalScalarStore {
    before: ResolveContext,
    after: ResolveContext,
    input: tcl_model::input::ResolvedAnalysisInput,
    words: std::sync::Arc<[tcl_source::words::WordExpr]>,
    site: tcl_names::command::CommandAllocationSite,
    name: String,
    /// The stored literal; `None` for a substituted value word, whose
    /// contents the store does not know.
    value: Option<String>,
}

impl ConditionalLogicalScalarStore {
    pub(crate) fn retain(
        before: &ResolveContext,
        after: &ResolveContext,
        input: &tcl_model::input::ResolvedAnalysisInput,
        words: std::sync::Arc<[tcl_source::words::WordExpr]>,
        site: tcl_names::command::CommandAllocationSite,
        (name, value): (String, Option<String>),
        registry: FactView<'_>,
    ) -> Option<Self> {
        let store = Self {
            before: before.clone(),
            after: after.clone(),
            input: input.clone(),
            words,
            site,
            name,
            value,
        };
        store.definition_place(registry)?;
        Some(store)
    }

    pub(crate) fn after(&self) -> &ResolveContext {
        &self.after
    }
    #[must_use]
    pub fn value(&self) -> Option<&str> {
        self.value.as_deref()
    }

    /// Original variable input retained by this conditional source store.
    /// This is readonly name advice, without an editable word or Native grant.
    #[must_use]
    pub fn source_name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn definition_place(&self, registry: FactView<'_>) -> Option<Place> {
        let after = &self.after;
        // A hosted F5 rule's advisory walk runs under its authored naming
        // simulation and handler context; the cell must still be the
        // handler's own.
        let hosted = self.input.has_hosted_source_name_context();
        if self.before.namespace_identity != after.namespace_identity
            || !matches!(
                after.namespace_identity,
                Some(tcl_names::namespace::SourceNamespaceKey::Authored(_))
            )
            || !(self.input.has_logical_source_name_context() || hosted)
            || self.before.interpreter.is_some()
            || self.before.execution.is_some()
            || after.interpreter.is_some()
            || after.execution.is_some()
            || (!hosted
                && (after.execution_name_policy.is_some()
                    || after.hosted_execution_context.is_some()))
            || self.before.dynamic_bindings
            || self.before.dynamic_traces
            || after.dynamic_bindings
            || after.dynamic_traces
        {
            return None;
        }
        let place = resolve_literal_access(
            &self.name,
            after,
            false,
            registry,
            tcl_registry::TraceOperation::Write,
        );
        let cell = place.cell.as_ref()?;
        if place.dynamic
            || place.observed
            || place.kind != PlaceKind::Scalar
            || place.index.is_some()
            || cell.interpreter.is_some()
            || cell.execution.is_some()
            || cell.generation == CellGeneration::Unknown
            || after
                .generations
                .get(&cell_key(&place))
                .copied()
                .unwrap_or_default()
                != cell.generation
            || !after.contents_have_source(&place, &self.site.source)
            || after.contents_origin(&place)
                != crate::var_resolve::ContentsOrigin::WrittenAt(self.site.offset)
            || after.literal_value(&self.name, registry) != self.value.as_deref()
        {
            return None;
        }
        let local = match &cell.owner {
            CellOwner::Activation(activation) => {
                after.activation.as_ref() == Some(activation) && cell.storage_domain.is_none()
            }
            CellOwner::NamespaceIdentity(_)
                if hosted && is_hosted_worker_namespace_cell(cell, after) =>
            {
                true
            }
            // A hosted handler's namespace cell is its own only at the global
            // level, where the handler has no activation (`RULE_INIT`).
            CellOwner::Namespace(_) | CellOwner::NamespaceIdentity(_)
                if hosted && after.activation.is_some() =>
            {
                false
            }
            CellOwner::Namespace(_) | CellOwner::NamespaceIdentity(_) => {
                after.namespace_footprint(&place) == after.namespace_identity
                    && matches!(
                        cell.storage_domain,
                        None | Some(tcl_registry::f5::VariableStorageDomain::InterpreterNamespace)
                    )
            }
            _ => false,
        };
        local.then_some(place)
    }
}

/// A hosted rule's worker-owned namespace cell (`::static` under TMM): the
/// hosted context's storage policy names the authored namespace the walk
/// resolved. Authored keys carry no native geometry, so the cell itself
/// holds no storage domain; a native or presentation owner never qualifies.
pub(crate) fn is_hosted_worker_namespace_cell(
    cell: &tcl_names::place::CellIdentity,
    context: &ResolveContext,
) -> bool {
    let (Some(hosted), CellOwner::NamespaceIdentity(identity)) =
        (context.hosted_execution_context, &cell.owner)
    else {
        return false;
    };
    let tcl_names::namespace::SourceNamespaceKey::Authored(namespace) = identity.as_ref() else {
        return false;
    };
    cell.storage_domain.is_none()
        && tcl_registry::f5::namespace_storage_domain(hosted, namespace)
            == tcl_registry::f5::VariableStorageDomain::WorkerNamespace
}

/// Reaching binding environment before every operation and terminator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointResolveContexts {
    entry: ResolveContext,
    statements: BTreeMap<(BlockId, usize), Shared<ResolveContext>>,
    terminators: BTreeMap<BlockId, Shared<ResolveContext>>,
    after: BTreeMap<(BlockId, usize), Shared<ResolveContext>>,
    reads: BTreeMap<(BlockId, usize), Vec<crate::command_binding::SourceVariableAccess>>,
    source_tokens: BTreeMap<(BlockId, usize), crate::command_binding::ir::CommandTokens>,
    metadata_context: crate::registry_invocation::OwnedInvocationMetadataContext,
    unknown_argument_points: BTreeSet<(BlockId, usize)>,
    logical_scalar_stores: BTreeMap<(BlockId, usize), ConditionalLogicalScalarStore>,
}

/// The contexts retained last. Most commands bind no variable, so a run of
/// points alternates between a few states and shares their records instead of
/// holding a copy each.
#[derive(Default)]
struct RetainedContext(VecDeque<Shared<ResolveContext>>);

impl RetainedContext {
    fn share(&mut self, state: &ResolveContext) -> Shared<ResolveContext> {
        const RECENT: usize = 4;
        if let Some(recent) = self.0.iter().find(|recent| recent.as_ref() == state) {
            return recent.clone();
        }
        self.0.truncate(RECENT - 1);
        self.0.push_front(state.clone().into());
        self.0[0].clone()
    }
}

/// The source tokens binding retained for a CFG function's statements.
pub trait FunctionSourceTokens {
    /// Borrow the original evaluated words for an exact statement or terminator.
    /// `usize::MAX` selects the terminator. Generated boundaries that do not
    /// evaluate original words and absent source projections yield no carrier.
    /// Transforms replacing an operation must invalidate its retained binding site.
    #[must_use]
    fn source_tokens_at(
        &self,
        block: BlockId,
        index: usize,
    ) -> Option<&crate::command_binding::ir::CommandTokens>;

    /// Borrow evaluated words or previously captured iteration value inputs.
    /// Iteration input carriers describe pre-loop values; they do not license
    /// invoking a command, reevaluating words or adding new variable reads.
    #[must_use]
    fn source_input_tokens_at(
        &self,
        block: BlockId,
        index: usize,
    ) -> Option<&crate::command_binding::ir::CommandTokens>;
}

impl FunctionSourceTokens for Function {
    fn source_tokens_at(
        &self,
        block: BlockId,
        index: usize,
    ) -> Option<&crate::command_binding::ir::CommandTokens> {
        self.source_input_tokens_at(block, index)
            .filter(|tokens| tokens.evaluates_words())
    }

    fn source_input_tokens_at(
        &self,
        block: BlockId,
        index: usize,
    ) -> Option<&crate::command_binding::ir::CommandTokens> {
        let block_data = self.blocks.get(&block)?;
        let tokens = if index == usize::MAX {
            match &block_data.terminator {
                Some(crate::command_binding::cfg::Terminator::Branch { .. })
                    if block_data.statements.iter().any(|statement| {
                        statement.tokens().is_some_and(|tokens| {
                            matches!(
                                tokens.synthetic,
                                Some(
                                    crate::command_binding::ir::SyntheticMarker::IterationBindings(
                                        _
                                    )
                                )
                            )
                        })
                    }) =>
                {
                    // The loop's own test reads nothing. A condition opening
                    // the body of a loop over a literal shares this block and
                    // retains its own site.
                    self.condition_binding_sites
                        .get(&block)
                        .and_then(|site| site.source_tokens.as_deref())
                }
                Some(crate::command_binding::cfg::Terminator::Branch { .. }) => self
                    .condition_binding_sites
                    .get(&block)
                    .or_else(|| self.command_boundary_sites.get(&block))
                    .and_then(|site| site.source_tokens.as_deref()),
                Some(crate::command_binding::cfg::Terminator::Return {
                    tokens: Some(tokens),
                    ..
                }) => Some(tokens.as_ref()),
                // An implicit function exit has no operand evaluation. An
                // observed Complete follows the retained original statement,
                // whose argv reads have already occurred. A stale structured
                // boundary must not create another read at either exit or at
                // a jump. Runtime replay ownership is independent of operand
                // evaluation; explicit argument markers own cached loop inputs.
                Some(
                    crate::command_binding::cfg::Terminator::Return { tokens: None, .. }
                    | crate::command_binding::cfg::Terminator::Complete { .. }
                    | crate::command_binding::cfg::Terminator::Goto { .. },
                ) => None,
                _ => self
                    .command_boundary_sites
                    .get(&block)
                    .and_then(|site| site.source_tokens.as_deref()),
            }
        } else {
            let statement = block_data.statements.get(index)?;
            crate::command_binding::ir::CommandBindingSites::unanimous_statement_source_tokens(
                self.command_binding_sites.at_span(statement.span()),
                statement,
            )
        };
        tokens.filter(|tokens| {
            !source_free_effect_marker(tokens)
                && (tokens.evaluates_words()
                    || matches!(
                        tokens.synthetic,
                        Some(crate::command_binding::ir::SyntheticMarker::IterationBindings(_))
                    ))
        })
    }
}

fn source_free_effect_marker(tokens: &crate::command_binding::ir::CommandTokens) -> bool {
    use crate::command_binding::ir::SyntheticMarker;
    match tokens.synthetic {
        Some(
            marker @ (SyntheticMarker::Condition
            | SyntheticMarker::EmptyClause
            | SyntheticMarker::UpvarInvalidate
            | SyntheticMarker::RegistryBarrier
            | SyntheticMarker::WordEffects(_)
            | SyntheticMarker::GlobalFrameScript
            | SyntheticMarker::CallerFrameOpaque
            | SyntheticMarker::UnseenCall
            | SyntheticMarker::ArmWrites),
        ) => tokens == &crate::command_binding::ir::CommandTokens::marker(marker),
        _ => false,
    }
}

impl PointResolveContexts {
    /// Actual CFG input owner. It does not authenticate a changed whole Module.
    #[must_use]
    pub fn source_metadata_owner(
        &self,
    ) -> &crate::registry_invocation::OwnedInvocationMetadataContext {
        &self.metadata_context
    }

    /// Reborrow only an exact current source-owned conditional store. Changing
    /// input, registry, written words or either point context withdraws it.
    pub fn conditional_logical_scalar_store_at(
        &self,
        block: BlockId,
        index: usize,
        registry: FactView<'_>,
    ) -> Option<&ConditionalLogicalScalarStore> {
        let store = self.logical_scalar_stores.get(&(block, index))?;
        let metadata = self
            .metadata_context
            .metadata_context(registry)
            .and_then(crate::registry_invocation::InvocationMetadataSelection::context)?;
        if metadata.source_analysis_input() != Some(&store.input)
            || self.context_before(block, index) != Some(&store.before)
            || self.after.get(&(block, index)).map(Shared::as_ref) != Some(&store.after)
        {
            return None;
        }
        let tokens = self.source_tokens_at(block, index)?;
        (tokens.words() == store.words.as_ref()).then_some(())?;
        let metadata = tokens
            .source_binding()?
            .original_invocation_metadata_for_input(tokens, &store.input, registry)?;
        let purpose = tokens
            .source_binding()?
            .original_invocation_source_purpose(tokens, metadata, registry)?;
        (purpose == crate::command_binding::OriginalInvocationSourcePurpose::Logical
            || (purpose
                == crate::command_binding::OriginalInvocationSourcePurpose::AuthoredSimulation
                && store.input.has_hosted_source_name_context()))
        .then_some(())?;
        store.definition_place(registry)?;
        Some(store)
    }

    #[must_use]
    pub fn has_unknown_source_arguments(&self) -> bool {
        !self.unknown_argument_points.is_empty()
    }

    /// [`Self::has_unknown_source_arguments`] over only the blocks `admit`
    /// accepts: a block that never runs evaluates no argument.
    pub fn has_unknown_source_arguments_in(&self, admit: &dyn Fn(BlockId) -> bool) -> bool {
        self.unknown_argument_points
            .iter()
            .any(|(block, _)| admit(*block))
    }

    #[must_use]
    pub fn source_arguments_unknown_at(
        &self,
        block: BlockId,
        index: usize,
        registry: FactView<'_>,
    ) -> bool {
        self.unknown_argument_points.contains(&(block, index))
            || self.source_tokens_at(block, index).is_some_and(|tokens| {
                crate::place_bridge::argument_calls(
                    tokens,
                    registry,
                    crate::place_bridge::ArgumentReadInput::for_owner(
                        &self.metadata_context,
                        registry,
                    ),
                )
                .is_none()
            })
    }

    #[must_use]
    pub fn source_token_inventory(
        &self,
    ) -> &BTreeMap<(BlockId, usize), crate::command_binding::ir::CommandTokens> {
        &self.source_tokens
    }

    /// Move retained lexical carriers with their CFG and SSA statement coordinates.
    /// Immutable source issuers and physical binding identities remain unchanged.
    pub fn rebase_source_tokens(&mut self, delta: i64) {
        for tokens in self.source_tokens.values_mut() {
            tcl_ir::rebase::rebase_command_tokens(tokens, delta);
        }
        for accesses in self.reads.values_mut() {
            for access in accesses {
                tcl_ir::rebase::rebase_span(&mut access.source.span, delta);
            }
        }
    }

    /// Replace template source ownership with exact carriers from the actual body.
    /// Lexical coordinates must already agree; missing sites decline the artifact.
    pub fn restore_source_tokens(
        &mut self,
        originals: &BTreeMap<u32, crate::command_binding::ir::CommandTokens>,
    ) -> bool {
        let mut replacements = BTreeMap::new();
        for (&point, tokens) in &self.source_tokens {
            let Some(offset) = tokens.argv.first().map(|span| span.start()) else {
                return false;
            };
            let Some(original) = originals.get(&offset) else {
                return false;
            };
            let mut restored = tokens.clone();
            restored.restore_source_proofs(original);
            replacements.insert(point, restored);
        }
        // Restoration changes the original carrier; it does not validate a
        // new source inventory under an absent current registry/input query.
        self.unknown_argument_points
            .extend(replacements.iter().filter_map(|(&point, tokens)| {
                crate::place_bridge::evaluates_arguments(tokens).then_some(point)
            }));
        self.source_tokens = replacements;
        self.logical_scalar_stores.clear();
        self.reads = self
            .source_tokens
            .iter()
            .filter(|(_, tokens)| tokens.evaluates_words())
            .map(|(&point, tokens)| (point, tokens.facts.variable_accesses.clone()))
            .collect();
        true
    }

    /// Relocate physical binding and contents worlds without changing lexical source coordinates.
    /// Source carriers are relocated by their owner before this projection is consumed.
    pub fn relocate_variable_proofs(
        &mut self,
        relocation: &crate::var_resolve::VariableProofRelocation,
    ) {
        self.entry = self.entry.relocated(relocation);
        let mut retained = RetainedContext::default();
        for context in self
            .statements
            .values_mut()
            .chain(self.terminators.values_mut())
            .chain(self.after.values_mut())
        {
            *context = retained.share(&context.relocated(relocation));
        }
        for accesses in self.reads.values_mut() {
            for access in accesses {
                *access = access.relocated_variables(relocation);
            }
        }
        for tokens in self.source_tokens.values_mut() {
            tokens.relocate_variable_proofs(relocation);
        }
    }

    /// The entry context is also the conservative answer for unreachable sites.
    #[must_use]
    pub fn before_statement(&self, block: BlockId, index: usize) -> &ResolveContext {
        self.statements
            .get(&(block, index))
            .map_or(&self.entry, Shared::as_ref)
    }

    /// Context on the successful continuation of a statement.
    #[must_use]
    pub fn after_statement(&self, block: BlockId, index: usize) -> &ResolveContext {
        self.after
            .get(&(block, index))
            .map_or(&self.entry, Shared::as_ref)
    }

    /// Retained contexts at each lexical substitution, before its own observer.
    #[must_use]
    pub fn source_reads_at(
        &self,
        block: BlockId,
        index: usize,
    ) -> &[crate::command_binding::SourceVariableAccess] {
        self.reads.get(&(block, index)).map_or(&[], Vec::as_slice)
    }

    /// Evaluated words or cached iteration value inputs retained for an exact operation.
    /// A cached input does not add a reached read or reevaluate its original words.
    /// Transforms that replace an operation must invalidate its retained binding site.
    #[must_use]
    pub fn source_tokens_at(
        &self,
        block: BlockId,
        index: usize,
    ) -> Option<&crate::command_binding::ir::CommandTokens> {
        self.source_tokens.get(&(block, index))
    }

    /// Exact retained boundary context; a missing point never selects entry facts.
    /// `usize::MAX` selects the terminator before condition evaluation.
    #[must_use]
    pub fn context_before(&self, block: BlockId, index: usize) -> Option<&ResolveContext> {
        if index == usize::MAX {
            self.terminators.get(&block)
        } else {
            self.statements.get(&(block, index))
        }
        .map(Shared::as_ref)
    }

    /// Context after the block's statements, before condition evaluation.
    #[must_use]
    pub fn before_terminator(&self, block: BlockId) -> &ResolveContext {
        self.terminators
            .get(&block)
            .map_or(&self.entry, Shared::as_ref)
    }
}

/// Solve point-specific cell bindings without assuming block creation order is
/// execution order. Exception edges retain partial mutations conservatively.
#[must_use]
pub fn build_point_resolve_contexts(
    cfg: &Function,
    fn_qname: &str,
    registry: FactView<'_>,
) -> PointResolveContexts {
    build_point_resolve_contexts_with_entry(cfg, ResolveContext::for_function(fn_qname), registry)
}

/// Solve bindings with an explicitly selected activation environment. Event,
/// namespace and method adapters supply their actual frame kind here.
#[must_use]
pub fn build_point_resolve_contexts_with_entry(
    cfg: &Function,
    entry: ResolveContext,
    registry: FactView<'_>,
) -> PointResolveContexts {
    let mut result = PointResolveContexts {
        entry: entry.clone(),
        statements: BTreeMap::new(),
        terminators: BTreeMap::new(),
        after: BTreeMap::new(),
        reads: BTreeMap::new(),
        source_tokens: BTreeMap::new(),
        metadata_context: cfg.facts.metadata_context.clone(),
        unknown_argument_points: BTreeSet::new(),
        logical_scalar_stores: BTreeMap::new(),
    };
    retain_source_tokens(&mut result, cfg, registry);
    let mut incoming = HashMap::from([(cfg.entry, entry)]);
    let mut queue = VecDeque::from([cfg.entry]);
    let mut retained = RetainedContext::default();
    while let Some(id) = queue.pop_front() {
        let Some(block) = cfg.blocks.get(&id) else {
            continue;
        };
        let mut state = incoming[&id].clone();
        let mut abrupt = state.clone();
        for (index, statement) in block.statements.iter().enumerate() {
            refresh_source_context(&mut state, statement, cfg);
            result
                .statements
                .insert((id, index), retained.share(&state));
            let logical_store = cfg
                .source_input_tokens_at(id, index)
                .and_then(|tokens| tokens.source_binding().zip(Some(tokens)))
                .and_then(|(binding, tokens)| {
                    let metadata = result
                        .metadata_context
                        .metadata_context(registry)
                        .and_then(
                            crate::registry_invocation::InvocationMetadataSelection::context,
                        )?;
                    binding.conditional_logical_scalar_store(tokens, &state, metadata, registry)
                });
            if let Some(store) = logical_store {
                state = store.after().clone();
                result.logical_scalar_stores.insert((id, index), store);
            } else {
                result.logical_scalar_stores.remove(&(id, index));
                transfer_statement(&mut state, statement, registry);
            }
            result.after.insert((id, index), retained.share(&state));
            abrupt.join(&state);
        }
        result.terminators.insert(id, retained.share(&state));
        for successor in block.successors() {
            propagate(&mut incoming, &mut queue, successor, &state);
        }
        for &(source, target) in &cfg.analysis_edges {
            if source == id {
                propagate(&mut incoming, &mut queue, target, &state);
            }
        }
        for &(source, handler) in &cfg.exception_edges {
            if source == id {
                propagate(&mut incoming, &mut queue, handler, &abrupt);
            }
        }
    }
    result
}

fn retain_source_tokens(result: &mut PointResolveContexts, cfg: &Function, registry: FactView<'_>) {
    for (&block_id, block) in &cfg.blocks {
        for index in (0..block.statements.len()).chain(std::iter::once(usize::MAX)) {
            if let Some(tokens) = cfg.source_input_tokens_at(block_id, index) {
                if crate::place_bridge::argument_calls(
                    tokens,
                    registry,
                    crate::place_bridge::ArgumentReadInput::for_owner(
                        &result.metadata_context,
                        registry,
                    ),
                )
                .is_none()
                {
                    result.unknown_argument_points.insert((block_id, index));
                }
                if tokens.evaluates_words() {
                    result
                        .reads
                        .insert((block_id, index), tokens.facts.variable_accesses.clone());
                }
                result
                    .source_tokens
                    .insert((block_id, index), tokens.clone());
            } else if !result.metadata_context.is_standalone() {
                let missing_arguments = if index == usize::MAX {
                    matches!(
                        block.terminator,
                        Some(
                            crate::command_binding::cfg::Terminator::Branch { .. }
                                | crate::command_binding::cfg::Terminator::Return {
                                    value: Some(_),
                                    ..
                                }
                                | crate::command_binding::cfg::Terminator::Return {
                                    expr: Some(_),
                                    ..
                                }
                        )
                    )
                } else {
                    let statement = &block.statements[index];
                    statement
                        .tokens()
                        .is_none_or(crate::place_bridge::evaluates_arguments)
                };
                if missing_arguments {
                    result.unknown_argument_points.insert((block_id, index));
                }
            }
        }
    }
}

fn refresh_source_context(state: &mut ResolveContext, statement: &Statement, cfg: &Function) {
    if statement.tokens().is_some_and(|tokens| {
        matches!(
            tokens.synthetic,
            Some(
                crate::command_binding::ir::SyntheticMarker::EvaluatedWrapper
                    | crate::command_binding::ir::SyntheticMarker::CapturedCatchOutputs
                    | crate::command_binding::ir::SyntheticMarker::DictionaryScopeWriteback(_)
            )
        )
    }) {
        return;
    }
    // The effects of a loop's condition sit at the condition, and its variables
    // resolve as they do for the loop command.
    let owner = cfg
        .condition_owners
        .get(&statement.span())
        .map_or_else(|| statement.span(), |owner| owner.command);
    let site = cfg.command_binding_sites.at_span(owner).next();
    if let Some(context) = site.and_then(|site| site.variable_context.as_ref()) {
        replace_source_context(state, context);
        return;
    }
    if let Some(binding) = statement
        .tokens()
        .and_then(|tokens| tokens.source_binding())
    {
        replace_source_context(state, &binding.variable_context);
        return;
    }
    if let Some(site) = site {
        if let Some(frame) = &site.variable_frame {
            *state = state.in_frame(frame);
        }
        if let Some(cells) = &site.existing_namespace_cells {
            state.namespace_cells.present = cells.clone();
        }
        if let Some(namespaces) = &site.known_namespaces {
            state.known_namespaces = namespaces.iter().cloned().collect();
            state.known_namespaces.insert("::".to_owned());
        }
    }
}

fn replace_source_context(state: &mut ResolveContext, source: &ResolveContext) {
    let mut context = source.clone();
    if context.execution_name_policy.is_none() {
        context
            .instance_vars
            .extend(state.instance_vars.iter().cloned());
        if context.instance_owner.is_empty() {
            context.instance_owner.clone_from(&state.instance_owner);
        }
        if context.execution.is_none() {
            context.execution = state.execution;
        }
        if context.interpreter.is_none() {
            context.interpreter.clone_from(&state.interpreter);
        }
    }
    *state = context;
}

fn propagate(
    incoming: &mut HashMap<BlockId, ResolveContext>,
    queue: &mut VecDeque<BlockId>,
    successor: BlockId,
    state: &ResolveContext,
) {
    if let Some(previous) = incoming.get_mut(&successor) {
        let before = previous.clone();
        previous.join(state);
        if before != *previous {
            queue.push_back(successor);
        }
    } else {
        incoming.insert(successor, state.clone());
        queue.push_back(successor);
    }
}

/// Values used to bind a cell link. A formal-reference link has no written
/// invocation, so this view deliberately carries no source-word ordinals.
#[derive(Clone, Copy)]
struct AliasBindingValues<'a> {
    destination: tcl_registry::VariableAliasDestination,
    local: &'a tcl_registry::TransitionSubject,
    target: &'a VariableAliasTarget,
}

impl<'a> From<&'a VariableCellAliasTransition> for AliasBindingValues<'a> {
    fn from(alias: &'a VariableCellAliasTransition) -> Self {
        Self {
            destination: alias.destination,
            local: &alias.local,
            target: &alias.target,
        }
    }
}

#[cfg(test)]
mod tests;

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

//! Successful paired-list iteration entry, independent of compiler admission.

use crate::native_compilation::NativeCompilationGrammar;
use crate::{InvocationArguments, InvocationFacts, SemanticOperationId};

/// Whether validated native list inputs require entry into an iteration body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IterationEntry {
    /// All iterator lists are empty; no body runs.
    Empty,
    /// At least one iterator list is nonempty after valid variable-list parsing.
    Required,
    /// A known cardinality or list operand is invalid; no body runs.
    Invalid,
    /// The selected protocol or an input needed for entry remains unknown.
    Unknown,
}

/// Original frozen paired-list inputs for a finite native iterator. Values
/// describe bytes only; object representation and store effects are independent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiniteIteration {
    groups: Vec<FiniteIterationGroup>,
    iterations: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FiniteIterationGroup {
    names: Vec<Vec<u8>>,
    values: Vec<Vec<u8>>,
}

impl FiniteIteration {
    /// Number of actual iterations, including padding of shorter groups.
    #[must_use]
    pub fn iterations(&self) -> usize {
        self.iterations
    }

    /// Native ordered stores for this iteration. Missing elements supply the
    /// empty value; an out-of-range iteration supplies no store plan.
    pub fn bindings(&self, iteration: usize) -> Option<Vec<(&[u8], &[u8])>> {
        if iteration >= self.iterations {
            return None;
        }
        let mut bindings = Vec::new();
        for group in &self.groups {
            let start = iteration.checked_mul(group.names.len())?;
            for (index, name) in group.names.iter().enumerate() {
                let value = group
                    .values
                    .get(start.checked_add(index)?)
                    .map_or(&[][..], Vec::as_slice);
                bindings.push((name.as_slice(), value));
            }
        }
        Some(bindings)
    }
}

/// Conditional cardinality of the selected paired-list source schema.
///
/// This assumes the original handler executes successfully with the supplied
/// original literal values and ordinary list parsing. It grants no Native
/// argv, reached body, completed stores, object identity or execution proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConditionalSourceFiniteIteration {
    iterations: usize,
}

impl ConditionalSourceFiniteIteration {
    /// Number of iterations under the retained source premises.
    #[must_use]
    pub const fn iterations(self) -> usize {
        self.iterations
    }
}

/// One original literal loop-variable-list element under a conditional
/// successful C Tcl foreach handler. This is not an entered or completed store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConditionalSourceSingleLoopBinding {
    operand: usize,
    name: Vec<u8>,
    receiver: crate::resolved_invocation::VariableReceiverOperandForm,
    direct_phase_lookup_unchanged: bool,
}

impl ConditionalSourceSingleLoopBinding {
    /// Whether the audited direct phase leaves lookup unchanged under the
    /// ordinary-list and unobserved-cell premises. The separately modelled
    /// body retains its own effects and lookup obligations.
    #[must_use]
    pub const fn direct_phase_preserves_lookup(&self) -> bool {
        self.direct_phase_lookup_unchanged
    }

    /// Original varlist operand in the selected source schema.
    #[must_use]
    pub const fn operand(&self) -> usize {
        self.operand
    }

    /// The one decoded list element, not an actual runtime name value.
    #[must_use]
    pub fn name(&self) -> &[u8] {
        &self.name
    }

    /// Conditional handler receiver for that single decoded element.
    #[must_use]
    pub const fn receiver_form(&self) -> crate::resolved_invocation::VariableReceiverOperandForm {
        self.receiver
    }
}

/// Audited aggregate legacy effect of the stock paired-list loop. The
/// conditional source phase treats its body separately; generic facts retain it.
pub const PAIRED_LOOP_LEGACY_EFFECTS: &[crate::side_effects::SideEffect] =
    &[crate::side_effects::SideEffect {
        reads: true,
        writes: true,
        ..crate::side_effects::SideEffect::DEFAULT
    }];

/// Registry-owned opt-in for the stock ordinary-object paired-list handler.
/// This carries no entered body, store, callback or execution permission.
#[derive(Debug, Clone, Copy)]
pub struct ConditionalSourcePairedLoopHandler {
    _private: (),
}

/// Empty stock Jim handler phase under original authored-source premises.
/// This describes no variable store or body evaluation and grants no Native
/// argv, object class, physical frame, compilation or handler completion.
#[derive(Debug, Clone, Copy)]
pub struct AuthoredSourceJimEmptyIteration {
    policy: tcl_syntax::naming::NamePolicyProtocol,
}

impl AuthoredSourceJimEmptyIteration {
    /// Exact authored Jim naming recipe; execution authority is independent.
    #[must_use]
    pub const fn policy(self) -> tcl_syntax::naming::NamePolicyProtocol {
        self.policy
    }
}

pub(crate) const CONDITIONAL_SOURCE_PAIRED_LOOP_HANDLER: ConditionalSourcePairedLoopHandler =
    ConditionalSourcePairedLoopHandler { _private: () };

impl crate::ResolvedInvocation<'_, '_> {
    /// No binder or script is selected by the stock Jim handler after valid,
    /// empty original list operands. The caller must retain the original
    /// source words, completed argument effects and independent observer guards.
    #[must_use]
    pub fn authored_source_jim_empty_iteration(&self) -> Option<AuthoredSourceJimEmptyIteration> {
        use crate::hooks::LoweringHookId;
        use crate::native_compilation::{NativeBodyCompilation, SuccessfulHandlerSpec};
        use tcl_syntax::naming::{NamePolicyAuthority, NativeNameProtocol};

        let arguments = self.words.arguments();
        let dialect = arguments.dialect()?;
        let policy = dialect.authored_name_policy()?;
        let semantics = &self.semantics;
        semantics
            .value
            .semantics()?
            .conditional_source_paired_loop_handler()?;
        let native = semantics.native_compilation?;
        let facts = self.facts();
        if dialect.family() != Some(tcl_dialect::model::Family::Jim)
            || policy.authority() != NamePolicyAuthority::AuthoredSimulation
            || policy.recipe() != NativeNameProtocol::Jim084
            || self.selected.sub.is_some()
            || self.selected.instance
            || self.selected.form.is_some()
            || semantics.argument_offset != 0
            || !facts.arg_roles_complete
            || facts.operation != SemanticOperationId::StructuredLowering(LoweringHookId::Foreach)
            || native.grammar != NativeCompilationGrammar::Foreach
            || native.operation != facts.operation
            || native.body != NativeBodyCompilation::Inherit
            || semantics.successful_handler != Some(SuccessfulHandlerSpec::PossibleBodies)
            || semantics.body_kind != crate::body_kind::BodyKind::Plain
            || semantics.body_interpreter != crate::body_kind::BodyInterpreter::Current
            || semantics.frame_effect.is_some()
            || semantics.body_execution.is_some()
            || semantics.state_transitions.is_declared()
            || semantics.world_effects.is_declared()
            || semantics.side_effects.lower_bound() != PAIRED_LOOP_LEGACY_EFFECTS
            || self.selected.spec.side_effects.lower_bound() != PAIRED_LOOP_LEGACY_EFFECTS
            || facts.arity_accepts_frozen_arguments() != Some(true)
            || facts.iteration_entry(arguments) != IterationEntry::Empty
            || facts.finite_iteration(arguments)?.iterations() != 0
        {
            return None;
        }
        Some(AuthoredSourceJimEmptyIteration { policy })
    }

    /// One source binder under the selected original handler, ordinary list,
    /// unobserved cell and separately modelled body premises.
    #[must_use]
    pub fn conditional_source_single_loop_binding(
        &self,
    ) -> Option<ConditionalSourceSingleLoopBinding> {
        use crate::hooks::LoweringHookId;
        use crate::native_compilation::{
            NativeBodyCompilation, NativeCompilationGrammar, SuccessfulHandlerSpec,
        };
        let arguments = self.words.arguments();
        let dialect = arguments.dialect()?;
        let semantics = &self.semantics;
        semantics
            .value
            .semantics()?
            .conditional_source_paired_loop_handler()?;
        let native = semantics.native_compilation?;
        if self.selected.spec.side_effects.lower_bound() != PAIRED_LOOP_LEGACY_EFFECTS
            || self.selected.sub.is_some()
            || self.selected.instance
            || self.selected.form.is_some()
            || dialect.family() != Some(tcl_dialect::model::Family::Tcl)
            || dialect.tcl_version.is_none()
            || self.facts().operation
                != SemanticOperationId::StructuredLowering(LoweringHookId::Foreach)
            || native.grammar != NativeCompilationGrammar::Foreach
            || native.operation != SemanticOperationId::StructuredLowering(LoweringHookId::Foreach)
            || native.body != NativeBodyCompilation::Inherit
            || semantics.successful_handler != Some(SuccessfulHandlerSpec::PossibleBodies)
            || semantics.body_kind != crate::body_kind::BodyKind::Plain
            || semantics.body_interpreter != crate::body_kind::BodyInterpreter::Current
            || semantics.frame_effect.is_some()
            || semantics.body_execution.is_some()
            || self.facts().arity_accepts_frozen_arguments() != Some(true)
            || semantics.state_transitions.is_declared()
            || semantics.world_effects.is_declared()
            || semantics.side_effects.lower_bound() != PAIRED_LOOP_LEGACY_EFFECTS
        {
            return None;
        }
        let shape = self.facts().finite_iteration_shape(arguments)?;
        let [group] = shape.groups.as_slice() else {
            return None;
        };
        let [name] = group.names.as_slice() else {
            return None;
        };
        Some(ConditionalSourceSingleLoopBinding {
            operand: semantics.argument_offset,
            name: name.clone(),
            receiver: crate::resolved_invocation::VariableReceiverOperandForm::Combined,
            direct_phase_lookup_unchanged: true,
        })
    }
}

impl InvocationFacts {
    /// Exact native paired-list rows from complete frozen literal operands.
    /// This uses the same selected contract as iteration entry, retaining
    /// native list parsing independently from word spelling and compiler hooks.
    #[must_use]
    pub fn finite_iteration(&self, arguments: InvocationArguments<'_>) -> Option<FiniteIteration> {
        self.finite_iteration_shape(arguments)
    }

    /// Paired-list cardinality only under the original-source premises.
    /// This conditional view cannot be converted to native iteration proof.
    #[must_use]
    pub fn conditional_source_finite_iteration(
        &self,
        arguments: InvocationArguments<'_>,
    ) -> Option<ConditionalSourceFiniteIteration> {
        self.finite_iteration_shape(arguments)
            .map(|shape| ConditionalSourceFiniteIteration {
                iterations: shape.iterations,
            })
    }

    fn finite_iteration_shape(
        &self,
        arguments: InvocationArguments<'_>,
    ) -> Option<FiniteIteration> {
        if !matches!(
            self.iteration_entry(arguments),
            IterationEntry::Empty | IterationEntry::Required
        ) {
            return None;
        }
        let dialect = arguments.dialect()?;
        let mut groups = Vec::new();
        let mut iterations = 0;
        let decode = |index| {
            tcl_syntax::list::split_list_bytes_in(
                arguments.literal_at(index)?.as_bytes(),
                dialect.word_values.list,
                dialect.lexer_grammar.escapes,
            )
            .ok()
            .map(|items| {
                items
                    .into_iter()
                    .map(std::borrow::Cow::into_owned)
                    .collect::<Vec<_>>()
            })
        };
        for variable in (self.argument_offset..arguments.len().checked_sub(1)?).step_by(2) {
            let names = decode(variable)?;
            let values = decode(variable + 1)?;
            if names.is_empty() {
                return None;
            }
            iterations = iterations.max(values.len().div_ceil(names.len()));
            groups.push(FiniteIterationGroup { names, values });
        }
        Some(FiniteIteration { groups, iterations })
    }

    /// Native paired-list entry proof from actual frozen operands. This proves
    /// no handler identity, variable-store success, observer freedom or opcode.
    #[must_use]
    pub fn iteration_entry(&self, arguments: InvocationArguments<'_>) -> IterationEntry {
        use crate::hooks::LoweringHookId;
        use IterationEntry::{Empty, Invalid, Required, Unknown};
        if !matches!(self.native_compilation, Some(contract)
            if contract.grammar == NativeCompilationGrammar::Foreach)
            || !matches!(
                self.operation,
                SemanticOperationId::StructuredLowering(
                    LoweringHookId::Foreach | LoweringHookId::Lmap
                )
            )
        {
            return Unknown;
        }
        let Some(dialect) = arguments.dialect() else {
            return Unknown;
        };
        let Some(count) = arguments.exact_argv_len() else {
            return Unknown;
        };
        let Some(count) = count.checked_sub(self.argument_offset) else {
            return Invalid;
        };
        if count < 3 || count % 2 == 0 {
            return Invalid;
        }
        if count + self.argument_offset != arguments.len() {
            return Unknown;
        }
        let mut values_unknown = false;
        let mut required = false;
        let mut variables_unknown = false;
        for variable in (self.argument_offset..arguments.len() - 1).step_by(2) {
            let list_length = |index| {
                arguments.literal_at(index).map(|text| {
                    tcl_syntax::list::split_list_bytes_in(
                        text.as_bytes(),
                        dialect.word_values.list,
                        dialect.lexer_grammar.escapes,
                    )
                    .map(|elements| elements.len())
                })
            };
            match list_length(variable) {
                Some(Ok(0) | Err(_)) => return Invalid,
                Some(Ok(_)) => {}
                None => variables_unknown = true,
            }
            match list_length(variable + 1) {
                Some(Err(_)) => return Invalid,
                Some(Ok(length)) => required |= length > 0,
                None => values_unknown = true,
            }
        }
        if variables_unknown {
            Unknown
        } else if required {
            Required
        } else if values_unknown {
            Unknown
        } else {
            Empty
        }
    }
}

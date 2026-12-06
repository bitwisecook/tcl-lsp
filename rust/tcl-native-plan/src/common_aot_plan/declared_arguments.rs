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

//! Proposed argument storage joined to exact reached incoming reads.

use tcl_analysis::emission::FunctionAnalysis;

use super::{
    AotMetadataSelection, EscapeTag, MaterialisableSlotDecline, MaterialisationGuardRequirements,
    MaterialisationRecipe, ModuleAnalysis, ProcEscapeSummary, ProcedureIdentity,
    SemanticOptimisationConfig, SemanticOptimisationPassId, SharingState, TypeLattice, TypeShape,
    VarStorage,
};
use crate::original_slots::DeclaredArgumentIncomingRead;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use tcl_binding::command_binding::argument_slots::OriginalDeclaredProcedureArgumentSlots;
use tcl_lowering::ssa::{SsaIncomingSlotRead, SsaSourceView};
use tcl_registry::facts::FactView;

/// A proposed argument position in one authentic source declaration.
/// This identity is independent of every reached physical SSA cell.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeclaredArgumentIdentity {
    /// Canonical original declaration and its complete source extent.
    pub procedure: ProcedureIdentity,
    /// Original fixed argument position in the proposed calling convention.
    pub ordinal: u32,
}

/// Original declaration storage and the exact reads that can consume it.
/// Physical cell alternatives remain distinct; this grants no borrowed frame,
/// object representation, coercion erasure or Native body admission.
#[derive(Debug, Clone, PartialEq)]
pub struct DeclaredArgumentEvidence {
    declaration: Arc<OriginalDeclaredProcedureArgumentSlots>,
    reads: Vec<SsaIncomingSlotRead>,
    shape: TypeShape,
}

impl DeclaredArgumentEvidence {
    /// Authenticated original declaration and proposed argument convention.
    #[must_use]
    pub fn declaration(&self) -> &OriginalDeclaredProcedureArgumentSlots {
        &self.declaration
    }

    /// Exact reached reads, each retaining its distinct physical activations.
    #[must_use]
    pub fn reads(&self) -> &[SsaIncomingSlotRead] {
        &self.reads
    }

    /// Singleton caller type joined across every selected calling site.
    #[must_use]
    pub const fn shape(&self) -> &TypeShape {
        &self.shape
    }

    /// Storage of the newly compiled argument, independently of existing SSA.
    #[must_use]
    pub const fn storage(&self) -> VarStorage {
        VarStorage::MaterializableSlot
    }

    /// Preserve the actual incoming Tcl object when materialising this argument.
    #[must_use]
    pub const fn recipe(&self) -> MaterialisationRecipe {
        MaterialisationRecipe::RetainOriginalTclObject {
            sharing: SharingState::Shared,
        }
    }

    /// Runtime observers remain independent of the original source proof.
    #[must_use]
    pub const fn runtime_guards(&self) -> MaterialisationGuardRequirements {
        MaterialisationGuardRequirements {
            variable_trace_epoch: true,
            interpreter_policy_epoch: true,
        }
    }
}

/// Selection for declared argument storage, never a synthetic SSA version.
#[derive(Debug, Clone, PartialEq)]
pub enum DeclaredArgumentDecision {
    /// Original declaration, closed incoming reads and caller type all agree.
    Selected(Box<DeclaredArgumentEvidence>),
    /// The proposed storage lacks one of its independent prerequisites.
    Declined(MaterialisableSlotDecline),
}

struct ArgumentInputs<'a> {
    unit: &'a dyn ModuleAnalysis,
    function: &'a dyn FunctionAnalysis,
    registry: FactView<'a>,
    declaration: &'a Arc<OriginalDeclaredProcedureArgumentSlots>,
    summary: Option<&'a ProcEscapeSummary>,
    propagated:
        &'a HashMap<(tcl_binding::command_binding::ir::ProcedureId, usize), Option<TypeLattice>>,
    metadata_available: bool,
    enabled: bool,
    body_id: tcl_binding::command_binding::ir::ProcedureId,
    ordinal: usize,
}

pub(super) fn collect(
    unit: &dyn ModuleAnalysis,
    registry: FactView<'_>,
    selection: AotMetadataSelection,
    escape: &HashMap<tcl_core_types::BodyFrameId, ProcEscapeSummary>,
    propagated: &HashMap<
        (tcl_binding::command_binding::ir::ProcedureId, usize),
        Option<TypeLattice>,
    >,
    config: SemanticOptimisationConfig,
) -> BTreeMap<DeclaredArgumentIdentity, DeclaredArgumentDecision> {
    let mut arguments = BTreeMap::new();
    for (qname, function) in unit.procedures() {
        let Some(procedure) = unit.ir_module().procedures.get(&qname) else {
            continue;
        };
        let Some(declaration) =
            OriginalDeclaredProcedureArgumentSlots::from_module(unit.ir_module(), procedure)
        else {
            continue;
        };
        let declaration = Arc::new(declaration);
        for ordinal in 0..declaration.arguments().names().len() {
            let identity = DeclaredArgumentIdentity {
                procedure: ProcedureIdentity {
                    id: qname,
                    qualified_name: procedure.qualified_name.clone(),
                    definition_start: procedure.span.start(),
                    definition_end: procedure.span.end(),
                },
                ordinal: u32::try_from(ordinal).expect("original argument count fits u32"),
            };
            arguments.insert(
                identity,
                decide(&ArgumentInputs {
                    unit,
                    function,
                    registry,
                    declaration: &declaration,
                    summary: escape.get(&tcl_core_types::BodyFrameId::Body(qname)),
                    propagated,
                    metadata_available: selection
                        .for_function(function, registry, unit.ir_module())
                        .is_some(),
                    enabled: config.is_enabled(SemanticOptimisationPassId::MaterialisableSlot),
                    body_id: qname,
                    ordinal,
                }),
            );
        }
    }
    arguments
}

fn decide(input: &ArgumentInputs<'_>) -> DeclaredArgumentDecision {
    use MaterialisableSlotDecline as Decline;
    let select = || -> Result<DeclaredArgumentEvidence, MaterialisableSlotDecline> {
        if !input.enabled {
            return Err(Decline::PassDisabled);
        }
        if !input.metadata_available {
            return Err(Decline::OriginalSlotUnavailable);
        }
        if input.function.requires_native_math_binding_validation() {
            return Err(Decline::MathBindingPrerequisiteRequired);
        }
        if !input.function.cfg().exception_edges.is_empty() {
            return Err(Decline::ExceptionalControlFlow);
        }
        let name = input.declaration.arguments().names()[input.ordinal]
            .try_utf8()
            .map_err(|_| Decline::OriginalSlotUnavailable)?;
        let summary = input.summary.ok_or(Decline::NoLocalSlot)?;
        if summary.tags.get(name) == Some(&EscapeTag::Frame) {
            return Err(Decline::EscapesToFrame);
        }
        if input.unit.ir_module().has_dynamic_variable_trace
            || input.unit.ir_module().traced_variables.contains(name)
        {
            return Err(Decline::VariableTrace);
        }
        let reads = original_reads(input, name).ok_or(Decline::OriginalSlotUnavailable)?;
        let shape = input
            .propagated
            .get(&(input.body_id, input.ordinal))
            .and_then(Option::as_ref)
            .and_then(TypeLattice::single_shape)
            .cloned()
            .ok_or(Decline::TypeNotSingleton)?;
        Ok(DeclaredArgumentEvidence {
            declaration: Arc::clone(input.declaration),
            reads,
            shape,
        })
    };
    match select() {
        Ok(evidence) => DeclaredArgumentDecision::Selected(Box::new(evidence)),
        Err(reason) => DeclaredArgumentDecision::Declined(reason),
    }
}

fn original_reads(input: &ArgumentInputs<'_>, name: &str) -> Option<Vec<SsaIncomingSlotRead>> {
    let mut reads = Vec::new();
    for (&block, data) in &input.function.ssa().blocks {
        for index in (0..data.statements.len()).chain(std::iter::once(usize::MAX)) {
            let view = SsaSourceView::at_statement(input.function.ssa(), block, index);
            let Some(tokens) = view.source_tokens() else {
                continue;
            };
            for access in &tokens.facts.variable_accesses {
                let dialect = access.variable_context.invocation_dialect?;
                if tcl_syntax::naming::var_reference_for_style(
                    &access.original_spelling,
                    dialect.lexer_grammar.braced_var,
                ) != name
                {
                    continue;
                }
                let read = input.declaration.incoming_source_read(
                    access,
                    input.ordinal,
                    input.registry,
                )?;
                if !reads.contains(&read) {
                    reads.push(read);
                }
            }
        }
    }
    (!reads.is_empty()).then_some(reads)
}

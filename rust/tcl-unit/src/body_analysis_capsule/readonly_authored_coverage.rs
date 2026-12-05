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

//! Readonly authored body units and the Installed lowerings they carry.
//!
//! C Tcl creates one command per evaluated `proc`. When a readonly authored
//! declaration body uniquely covers the Installed body of the same first
//! allocation, the two are lowerings of one analysis unit: the authored unit
//! stays in the body-unit stores and carries the Installed lowering, which
//! keeps its own body ID, function, prepared CFG and Source SSA summary.

use super::{CompilationUnit, ProcedureId};
use crate::compilation_unit::FunctionUnit;
use std::collections::{BTreeMap, BTreeSet};
use tcl_binding::command_binding::ir::{Module, Procedure, ProcedureBodyKind};
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_binding::command_binding::{RetainedSourceModuleBindings, SourceInstalledProcedureBody};
use tcl_names::command::{CommandAllocation, CommandAllocationSite};
use tcl_registry::facts::FactView;

/// A source coverage relation, never an installed implementation selection.
pub(super) struct ReadonlyAuthoredCoverage {
    installed_sources: BTreeMap<ProcedureId, ProcedureId>,
}

/// Which body lowerings a relation must account for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Inventory {
    /// Every body lowering is a readonly authored body or a covered Installed one.
    Complete,
    /// Other bodies remain separate units; only exact unique pairs are kept.
    Pairs,
}

/// Module-wide inputs computed once per relation, so classifying each
/// lowering costs no scan of the other bodies.
struct RelationInputs<'a> {
    retained: &'a RetainedSourceModuleBindings,
    /// Original source procedure bodies, as `original_source_procedure_bodies`.
    original: BTreeSet<ProcedureId>,
    /// Final installed source rows by full allocation.
    rows: BTreeMap<&'a CommandAllocation, Vec<&'a SourceInstalledProcedureBody>>,
    /// Readonly authored cards by declaration site.
    authored: BTreeMap<&'a CommandAllocationSite, Vec<ProcedureId>>,
}

/// What one body lowering is to the relation.
enum Lowering {
    Authored,
    Installed(ProcedureId),
    Other,
}

impl ReadonlyAuthoredCoverage {
    /// Complete readonly coverage of every body lowering, carried or not.
    pub(super) fn capture(unit: &CompilationUnit, registry: FactView<'_>) -> Option<Self> {
        Self::relate(unit, registry, Inventory::Complete)
    }

    /// The exact pairs a build carries. Only a unit that carries nothing yet
    /// is paired; other body units keep their own analyses.
    pub(super) fn pairs(unit: &CompilationUnit, registry: FactView<'_>) -> Option<Self> {
        let module = &unit.ir_module;
        (module.carried_installed_lowerings.is_empty()
            && !module.installed_procedure_body_units.is_empty()
            && !module
                .facts
                .original_authored_declaration_body_units
                .is_empty())
        .then_some(())?;
        Self::relate(unit, registry, Inventory::Pairs)
    }

    pub(super) fn source_for(&self, installed: ProcedureId) -> Option<ProcedureId> {
        self.installed_sources.get(&installed).copied()
    }

    /// Move each paired Installed lowering and its function out of the
    /// body-unit stores and into its authored unit, under its own body ID.
    pub(super) fn carry(self, unit: &mut CompilationUnit) {
        for (installed, authored) in self.installed_sources {
            if !unit.ir_module.body_units.contains_key(&authored)
                || !unit.body_units.contains_key(&authored)
                || !unit.ir_module.body_units.contains_key(&installed)
                || !unit.body_units.contains_key(&installed)
            {
                continue;
            }
            let (Some(procedure), Some(function)) = (
                unit.ir_module.body_units.remove(&installed),
                unit.body_units.remove(&installed),
            ) else {
                continue;
            };
            unit.ir_module
                .carried_installed_lowerings
                .insert(installed, authored, procedure);
            unit.carried_installed_lowerings.insert(installed, function);
        }
    }

    fn relate(
        unit: &CompilationUnit,
        registry: FactView<'_>,
        inventory: Inventory,
    ) -> Option<Self> {
        let module = &unit.ir_module;
        let retained = module.facts.retained_source_bindings.as_deref()?;
        let rows = retained
            .positioned_for_module(module, registry)?
            .installed_procedure_body_units();
        if unit.source.as_bytes() != module.source.bytes()
            || module
                .facts
                .original_authored_declaration_body_units
                .is_empty()
            || unit.body_units.len() != module.body_units.len()
            || unit.carried_installed_lowerings.len() != module.carried_installed_lowerings.len()
            || module
                .facts
                .original_authored_declaration_body_units
                .keys()
                .chain(module.installed_procedure_body_units.keys())
                .any(|id| unit.body_lowering_function(*id).is_none())
        {
            return None;
        }
        let mut by_allocation: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for row in &rows {
            by_allocation.entry(&row.allocation).or_default().push(row);
        }
        let mut by_site: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (&id, card) in &module.facts.original_authored_declaration_body_units {
            by_site.entry(card.site()).or_default().push(id);
        }
        let inputs = RelationInputs {
            retained,
            original: module
                .original_source_procedure_bodies()
                .map(|(&id, _)| id)
                .collect(),
            rows: by_allocation,
            authored: by_site,
        };
        let mut authored = BTreeSet::new();
        let mut installed_sources = BTreeMap::new();
        let mut sources = BTreeSet::new();
        let mut shared = BTreeSet::new();
        for (&id, function) in unit.body_lowering_functions() {
            match classify_lowering(unit, &inputs, id, function) {
                Some(Lowering::Authored) => {
                    authored.insert(id);
                }
                Some(Lowering::Installed(source)) => {
                    if !sources.insert(source) {
                        shared.insert(source);
                    }
                    installed_sources.insert(id, source);
                }
                Some(Lowering::Other) | None if inventory == Inventory::Pairs => {}
                Some(Lowering::Other) | None => return None,
            }
        }
        if inventory == Inventory::Complete && !shared.is_empty() {
            return None;
        }
        installed_sources
            .retain(|_, &mut source| authored.contains(&source) && !shared.contains(&source));
        if inventory == Inventory::Pairs {
            // Fail closed: carry only the sole Installed body at its declaration
            // site. Any other Installed body there, admitted or refused, could
            // be another lowering of the same evaluated `proc`.
            let mut at_site: BTreeMap<&CommandAllocationSite, usize> = BTreeMap::new();
            for allocation in module.installed_procedure_body_units.values() {
                *at_site.entry(&allocation.site).or_default() += 1;
            }
            installed_sources.retain(|installed, _| {
                module
                    .installed_procedure_body_units
                    .get(installed)
                    .is_some_and(|allocation| at_site.get(&allocation.site) == Some(&1))
            });
        }
        Some(Self { installed_sources })
    }
}

/// Classify one body lowering, or refuse it when its stores, prepared CFG,
/// retained summary or source row disagree.
fn classify_lowering(
    unit: &CompilationUnit,
    inputs: &RelationInputs<'_>,
    id: ProcedureId,
    function: &FunctionUnit,
) -> Option<Lowering> {
    let module = &unit.ir_module;
    let retained = inputs.retained;
    let procedure = module.body_lowering(&id)?;
    if !module.procedure_ids.owns(id)
        || !std::ptr::eq(unit.function_for_body(Some(id))?, function)
        || function.source_metadata_input() != module.source_metadata_input.as_ref()
        || function.body_id != Some(id)
    {
        return None;
    }
    if module
        .facts
        .original_native_declaration_body_units
        .contains_key(&id)
        || module
            .facts
            .original_logical_declaration_body_units
            .contains_key(&id)
        || module
            .facts
            .original_hosted_declaration_body_units
            .contains_key(&id)
        || module.original_declaration_body_units.contains_key(&id)
    {
        return Some(Lowering::Other);
    }
    if let Some(card) = module
        .facts
        .original_authored_declaration_body_units
        .get(&id)
    {
        return (!module.installed_procedure_body_units.contains_key(&id)
            && module.body_units.contains_key(&id)
            && unit.original_procedure_cfg_in(id, &inputs.original) == Some(&function.cfg)
            && retained.matches_original_procedure_summary(id, procedure)
            && card.matches_procedure(module, procedure))
        .then_some(Lowering::Authored);
    }
    let Some(allocation) = module.installed_procedure_body_units.get(&id) else {
        return Some(Lowering::Other);
    };
    // Installed lowerings retain their original full construction config;
    // only declaration units enter the separate rebased memo path.
    if function.source_lexer_config() != module.lexer_config
        || unit.installed_procedure_cfg_for_body(id) != Some(&function.cfg)
        || !retained.matches_installed_procedure_summary(id, procedure)
    {
        return None;
    }
    let [record] = inputs.rows.get(allocation)?.as_slice() else {
        return None;
    };
    if !matches_installed_row(procedure, record) {
        return None;
    }
    let source = unique_authored_source(module, inputs, record)?;
    if module
        .carried_installed_lowerings
        .unit_of(&id)
        .is_some_and(|carrier| carrier != source)
    {
        return None;
    }
    Some(Lowering::Installed(source))
}

fn matches_installed_row(procedure: &Procedure, installed: &SourceInstalledProcedureBody) -> bool {
    let Some(end) = u32::try_from(installed.source.text.len())
        .ok()
        .and_then(|length| installed.source.base().checked_add(length))
    else {
        return false;
    };
    let parameters = tcl_syntax::formal_params::canonical_formal_list(&installed.parameters);
    procedure.body_kind == ProcedureBodyKind::Installed
        && procedure.publication.is_none()
        && procedure.declaration_site.as_ref() == Some(&installed.allocation.site)
        && procedure.span == tcl_lexer::Span::new(installed.source.base(), end)
        && procedure.body_offset == installed.source.base()
        && procedure.body_source.as_deref() == installed.source.try_text().ok()
        && procedure.body.executed_source.as_deref() == Some(&installed.source)
        && procedure.body.namespace_context.as_deref() == Some(&installed.namespace_key)
        && procedure.params_raw == parameters
        && procedure.params.iter().map(String::as_str).eq(installed
            .parameters
            .iter()
            .map(|parameter| parameter.name.as_str()))
}

fn unique_authored_source(
    module: &Module,
    inputs: &RelationInputs<'_>,
    installed: &SourceInstalledProcedureBody,
) -> Option<ProcedureId> {
    // Coverage requires the card's own allocation site, so only the cards
    // declared at that site can cover this row.
    let mut candidates = inputs
        .authored
        .get(&installed.allocation.site)?
        .iter()
        .filter_map(|&id| {
            let card = module
                .facts
                .original_authored_declaration_body_units
                .get(&id)?;
            let procedure = module.body_units.get(&id)?;
            (module.procedure_ids.owns(id)
                && inputs
                    .retained
                    .matches_original_procedure_summary(id, procedure)
                && card.covers_installed_analysis_source(module, procedure, installed))
            .then_some(id)
        });
    let selected = candidates.next()?;
    candidates.next().is_none().then_some(selected)
}

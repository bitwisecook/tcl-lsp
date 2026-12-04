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

//! Original definition operands survive retirement of their created class.

use super::definition_method_references::SourceDefinitionMethodReferencePhase;
use super::{
    Arc, BTreeMap, SourceCommandBindings, SourceCommandTarget, SourceDefinitionMethodReference,
};
use tcl_names::command::{AllocationIncarnation, CommandAllocation, CommandAllocationSite};
use tcl_names::origin::SourceOriginId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DefinitionMethodReferenceCoverage {
    class: SourceCommandTarget,
    creation: Option<Vec<SourceDefinitionMethodReference>>,
    observations: BTreeMap<CommandAllocationSite, Option<Vec<SourceDefinitionMethodReference>>>,
    references: Option<Vec<SourceDefinitionMethodReference>>,
}

impl DefinitionMethodReferenceCoverage {
    fn refresh(&mut self) {
        self.references = self.creation.as_ref().and_then(|creation| {
            let mut references = creation.clone();
            for observation in self.observations.values() {
                references.extend(observation.as_ref()?.iter().cloned());
            }
            Some(references)
        });
    }

    fn known_references(&self) -> impl Iterator<Item = &SourceDefinitionMethodReference> {
        self.creation.iter().flatten().chain(
            self.observations
                .values()
                .filter_map(Option::as_ref)
                .flatten(),
        )
    }
}

pub(super) type DefinitionMethodReferences =
    BTreeMap<CommandAllocation, DefinitionMethodReferenceCoverage>;

impl SourceCommandBindings {
    /// Original class allocations and their definition-name coverage.
    /// `None` is conflicting or unsupported coverage; an empty slice is a
    /// complete observation with no such operands. Neither licenses dispatch.
    pub fn definition_method_reference_inventories(
        &self,
    ) -> impl Iterator<
        Item = (
            &SourceCommandTarget,
            Option<&[SourceDefinitionMethodReference]>,
        ),
    > {
        self.definition_method_references
            .values()
            .map(|coverage| (&coverage.class, coverage.references.as_deref()))
    }

    /// Complete original operand coverage for this exact class incarnation.
    /// Later same-name classes and missing observations cannot supply it.
    #[must_use]
    pub fn definition_method_references_for_class(
        &self,
        class: &SourceCommandTarget,
    ) -> Option<&[SourceDefinitionMethodReference]> {
        let allocation = class.identity.as_ref()?.allocation.as_ref()?;
        let coverage = self.definition_method_references.get(allocation)?;
        (coverage.class == *class)
            .then_some(coverage.references.as_deref())
            .flatten()
    }

    /// One unchanged original name operand in its actual source instance.
    /// Multiple class incarnations at the same written site remain unresolved.
    #[must_use]
    pub fn definition_method_reference_at(
        &self,
        origin: &Arc<SourceOriginId>,
        operand: &tcl_source::words::WordExpr,
    ) -> Option<&SourceDefinitionMethodReference> {
        let mut references = self
            .definition_method_references
            .values()
            .flat_map(DefinitionMethodReferenceCoverage::known_references)
            .filter(|reference| {
                &reference.invocation().source == origin && reference.operand() == operand
            });
        let reference = references.next()?;
        references.next().is_none().then_some(reference)
    }

    pub(super) fn record_definition_method_references(
        &mut self,
        class: &SourceCommandTarget,
        phases: Option<Vec<SourceDefinitionMethodReferencePhase>>,
    ) {
        let Some(allocation) = class
            .identity
            .as_ref()
            .and_then(|id| id.allocation.as_ref())
        else {
            return;
        };
        let references = (allocation.incarnation != AllocationIncarnation::RepeatedFresh)
            .then_some(phases)
            .flatten()
            .and_then(|phases| {
                phases
                    .into_iter()
                    .map(|phase| phase.with_created_class(class))
                    .collect::<Option<Vec<_>>>()
            });
        self.definition_method_references
            .entry(allocation.clone())
            .and_modify(|retained| {
                if retained.class != *class || retained.creation != references {
                    retained.creation = None;
                }
                retained.refresh();
            })
            .or_insert_with(|| DefinitionMethodReferenceCoverage {
                class: class.clone(),
                creation: references.clone(),
                observations: BTreeMap::new(),
                references,
            });
    }

    /// A standalone definition whose own observation a closer reading
    /// replaces: the methods a closed class configuration declares.
    pub(super) fn replace_standalone_definition_method_references(
        &mut self,
        class: &SourceCommandTarget,
        site: CommandAllocationSite,
        phases: Option<Vec<SourceDefinitionMethodReferencePhase>>,
    ) {
        if let Some(coverage) = class
            .identity
            .as_ref()
            .and_then(|id| id.allocation.as_ref())
            .and_then(|allocation| self.definition_method_references.get_mut(allocation))
        {
            coverage.observations.remove(&site);
        }
        self.record_standalone_definition_method_references(class, site, phases);
    }

    pub(super) fn record_standalone_definition_method_references(
        &mut self,
        class: &SourceCommandTarget,
        site: CommandAllocationSite,
        phases: Option<Vec<SourceDefinitionMethodReferencePhase>>,
    ) {
        let Some(allocation) = class
            .identity
            .as_ref()
            .and_then(|id| id.allocation.as_ref())
        else {
            return;
        };
        let Some(coverage) = self.definition_method_references.get_mut(allocation) else {
            return;
        };
        let same_implementation = coverage.class.identity == class.identity
            && coverage.class.kind == class.kind
            && coverage.class.implementation_allocation == class.implementation_allocation
            && coverage.class.implementation_generation == class.implementation_generation
            && class.prepended.is_empty();
        let references = same_implementation
            .then_some(phases)
            .flatten()
            .and_then(|phases| {
                phases
                    .into_iter()
                    .map(|phase| phase.with_created_class(&coverage.class))
                    .collect()
            });
        coverage
            .observations
            .entry(site)
            .and_modify(|retained| {
                if *retained != references {
                    *retained = None;
                }
            })
            .or_insert(references);
        coverage.refresh();
    }
}

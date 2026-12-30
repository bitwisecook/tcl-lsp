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

//! Inventories kept by invocation that are also asked for by the source
//! position their records name.
//!
//! The source walk itself asks, for each script it enters, which records
//! name that script. Each inventory therefore keeps, beside its records, the
//! invocations by position; the positions follow from the records and take
//! no part in equality.

use super::expression_preparation::SourceConditionalExpressionEvaluation;
use super::origin_inventory::EnteredScriptObservation;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use tcl_names::command::CommandAllocationSite;
use tcl_names::origin::{ExecutedScriptSource, SourceOriginId};

type InvocationsByPosition = BTreeMap<(Arc<SourceOriginId>, u32), BTreeSet<CommandAllocationSite>>;

/// The scripts each invocation entered or selected, by argument.
#[derive(Debug, Clone, Default)]
pub(super) struct EnteredScripts {
    by_invocation: BTreeMap<CommandAllocationSite, BTreeMap<usize, Vec<EnteredScriptObservation>>>,
    by_start: InvocationsByPosition,
}

impl EnteredScripts {
    pub(super) fn record(
        &mut self,
        invocation: CommandAllocationSite,
        argument: usize,
        observation: EnteredScriptObservation,
    ) {
        let source = &observation.source;
        let start = (Arc::clone(&source.origin), source.base());
        let scripts = self
            .by_invocation
            .entry(invocation.clone())
            .or_default()
            .entry(argument)
            .or_default();
        if !scripts.contains(&observation) {
            scripts.push(observation);
            self.by_start.entry(start).or_default().insert(invocation);
        }
    }

    /// Every observation of `argument`. A caller may complete or repeat one,
    /// but its source stays as recorded.
    pub(super) fn observations_mut(
        &mut self,
        invocation: &CommandAllocationSite,
        argument: usize,
    ) -> Option<&mut Vec<EnteredScriptObservation>> {
        self.by_invocation.get_mut(invocation)?.get_mut(&argument)
    }

    /// The observations of scripts that start at `base` in `origin`, in
    /// inventory order.
    pub(super) fn starting_at<'a>(
        &'a self,
        origin: &'a Arc<SourceOriginId>,
        base: u32,
    ) -> impl Iterator<Item = &'a EnteredScriptObservation> {
        self.by_start
            .get(&(Arc::clone(origin), base))
            .into_iter()
            .flatten()
            .filter_map(|invocation| self.by_invocation.get(invocation))
            .flat_map(|arguments| arguments.values().flatten())
            .filter(move |observation| {
                observation.source.base() == base && observation.source.origin == *origin
            })
    }

    /// The observations of exactly `source`, in inventory order.
    pub(super) fn of<'a>(
        &'a self,
        source: &'a ExecutedScriptSource,
    ) -> impl Iterator<Item = &'a EnteredScriptObservation> {
        self.starting_at(&source.origin, source.base())
            .filter(move |observation| &observation.source == source)
    }
}

impl std::ops::Deref for EnteredScripts {
    type Target = BTreeMap<CommandAllocationSite, BTreeMap<usize, Vec<EnteredScriptObservation>>>;

    fn deref(&self) -> &Self::Target {
        &self.by_invocation
    }
}

impl PartialEq for EnteredScripts {
    fn eq(&self, other: &Self) -> bool {
        self.by_invocation == other.by_invocation
    }
}

impl Eq for EnteredScripts {}

/// The conditional evaluations of each invocation's expressions.
#[derive(Debug, Clone, Default)]
pub(super) struct ConditionalExpressions {
    by_invocation: BTreeMap<CommandAllocationSite, Vec<SourceConditionalExpressionEvaluation>>,
    /// By each math function call of an invocation's first evaluation.
    by_function_call: InvocationsByPosition,
}

impl ConditionalExpressions {
    pub(super) fn record(
        &mut self,
        invocation: CommandAllocationSite,
        evaluation: SourceConditionalExpressionEvaluation,
    ) {
        let evaluations = self.by_invocation.entry(invocation.clone()).or_default();
        if evaluations.contains(&evaluation) {
            return;
        }
        if evaluations.is_empty() {
            let source = evaluation.source();
            for (_, start, _) in evaluation.tree().function_calls() {
                if let Some(site) = source.base().checked_add(start) {
                    self.by_function_call
                        .entry((Arc::clone(&source.origin), site))
                        .or_default()
                        .insert(invocation.clone());
                }
            }
        }
        evaluations.push(evaluation);
    }

    /// The evaluations of each invocation whose first evaluation calls a math
    /// function inside `script`, in inventory order.
    pub(super) fn calling_functions_in(
        &self,
        script: &ExecutedScriptSource,
    ) -> impl Iterator<Item = &Vec<SourceConditionalExpressionEvaluation>> {
        let end = u64::from(script.base()) + script.text.len() as u64;
        self.by_function_call
            .range((Arc::clone(&script.origin), script.base())..)
            .take_while(|((origin, site), _)| *origin == script.origin && u64::from(*site) < end)
            .flat_map(|(_, invocations)| invocations)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|invocation| self.by_invocation.get(invocation))
    }
}

impl std::ops::Deref for ConditionalExpressions {
    type Target = BTreeMap<CommandAllocationSite, Vec<SourceConditionalExpressionEvaluation>>;

    fn deref(&self) -> &Self::Target {
        &self.by_invocation
    }
}

impl PartialEq for ConditionalExpressions {
    fn eq(&self, other: &Self) -> bool {
        self.by_invocation == other.by_invocation
    }
}

impl Eq for ConditionalExpressions {}

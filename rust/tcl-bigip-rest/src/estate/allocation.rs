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

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::lifecycle::{Kind, ObjectId, Observation};

use super::plan::{Plan, PlanError, PlanStep, order};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WeightedTarget {
    pub target: ObjectId,
    pub basis_points: u16,
}

#[derive(Clone, Debug, Serialize)]
pub struct Allocation {
    pub ingress: ObjectId,
    pub before: Vec<WeightedTarget>,
    pub after: Vec<WeightedTarget>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(super) struct Baseline {
    ingress: ObjectId,
    value: Value,
}

impl Plan {
    /// Plan a fixture-backed allocation change on existing LTM site listeners.
    ///
    /// # Errors
    /// Rejects unknown ingress, target or invalid allocation weights.
    pub fn allocate(
        &self,
        revision: String,
        allocations: &[Allocation],
    ) -> Result<Self, PlanError> {
        if !self.baselines.is_empty() {
            return Err(invalid(
                "an allocation must be built from the full estate topology",
            ));
        }
        if revision.trim().is_empty()
            || revision == self.manifest.revision
            || allocations.is_empty()
        {
            return Err(invalid(
                "a new revision and at least one changed allocation are required",
            ));
        }
        let mut manifest = self.manifest.clone();
        manifest.revision = revision;
        let mut baselines = Vec::new();
        let mut requests = BTreeMap::new();
        for allocation in allocations {
            if requests.insert(&allocation.ingress, allocation).is_some() {
                return Err(invalid("duplicate allocation ingress"));
            }
        }

        let mut dependencies = BTreeSet::new();
        for step in self.steps.iter().rev() {
            let id = &step.object.id;
            if requests.contains_key(id) || dependencies.contains(id) {
                dependencies.extend(step.object.requires.iter().cloned());
            }
        }
        if requests.keys().any(|id| dependencies.contains(*id)) {
            return Err(invalid("a stage cannot change nested split points"));
        }

        manifest.objects.retain(|object| {
            requests.contains_key(&object.id) || dependencies.contains(&object.id)
        });
        for object in &mut manifest.objects {
            let Some(allocation) = requests.remove(&object.id) else {
                object.borrowed = true;
                continue;
            };
            if object.borrowed || !manifest.sites.iter().any(|site| site.listener == object.id) {
                return Err(invalid("allocation requires a managed site listener"));
            }
            let before = weights(&allocation.before, &object.id, &object.requires)?;
            let after = weights(&allocation.after, &object.id, &object.requires)?;
            if before.keys().ne(after.keys()) || before == after {
                return Err(invalid(
                    "a stage must change weights across the same deployments",
                ));
            }
            let mut baseline = object.desired.clone();
            baseline["traffic_allocation"] = weights_value(&before);
            object.desired["traffic_allocation"] = weights_value(&after);
            baselines.push(Baseline {
                ingress: object.id.clone(),
                value: baseline,
            });
        }
        if !requests.is_empty() {
            return Err(invalid("allocation ingress is outside the topology"));
        }
        let objects = manifest
            .objects
            .iter()
            .map(|obj| (obj.id.clone(), obj))
            .collect();
        let splits = baselines.iter().map(|baseline| &baseline.ingress).collect();
        let steps = order(&objects, &splits)?;
        Ok(Self {
            manifest,
            steps,
            baselines,
        })
    }

    pub(super) fn allocation_matches(&self, step: &PlanStep, observed: &Observation) -> bool {
        self.baselines
            .iter()
            .find(|baseline| baseline.ingress == step.object.id)
            .is_none_or(|baseline| {
                observed.matches(&baseline.value) || observed.matches(&step.object.desired)
            })
    }
}

fn weights<'a>(
    targets: &'a [WeightedTarget],
    ingress: &ObjectId,
    dependencies: &BTreeSet<ObjectId>,
) -> Result<BTreeMap<&'a ObjectId, u16>, PlanError> {
    let mut weights = BTreeMap::new();
    for target in targets {
        if target.target.kind != Kind::Pool
            || target.target.authority != ingress.authority
            || !dependencies.contains(&target.target)
            || weights
                .insert(&target.target, target.basis_points)
                .is_some()
        {
            return Err(invalid(
                "each deployment must be a distinct downstream pool on the ingress authority",
            ));
        }
    }
    if weights.len() < 2
        || weights
            .values()
            .map(|&weight| u64::from(weight))
            .sum::<u64>()
            != 10_000
    {
        return Err(invalid(
            "allocation must span two or more targets and total 10000 basis points",
        ));
    }
    Ok(weights)
}

fn weights_value(weights: &BTreeMap<&ObjectId, u16>) -> Value {
    Value::Array(
        weights
            .iter()
            .map(|(target, basis_points)| json!({"target": target, "basis_points": basis_points}))
            .collect(),
    )
}

fn invalid(message: &str) -> PlanError {
    PlanError::Invalid(message.into())
}

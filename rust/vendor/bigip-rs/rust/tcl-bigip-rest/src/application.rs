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

//! Offline blue/green and canary release planning over estate allocations.

mod rollout;

pub use rollout::{GateDecision, Progress, Rollout};

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::{
    estate::{Allocation, Manifest, Plan, PlanError, WeightedTarget},
    lifecycle::ObjectId,
};

const TOTAL: u16 = 10_000;

#[derive(Clone, Debug, Deserialize)]
pub struct Ingress {
    pub listener: ObjectId,
    pub blue: ObjectId,
    pub green: ObjectId,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "strategy", rename_all = "snake_case", deny_unknown_fields)]
pub enum Strategy {
    BlueGreen,
    Canary { stages: Vec<BTreeMap<String, u16>> },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub topology: Manifest,
    pub blue_revision: String,
    pub green_revision: String,
    pub ingress: BTreeMap<String, Ingress>,
    pub rollout: Strategy,
}

#[derive(Debug)]
pub struct Stage {
    pub number: usize,
    pub promotion: bool,
    pub allocations: BTreeMap<String, Allocation>,
    pub estate: Plan,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid application release: {0}")]
    Invalid(&'static str),
    #[error(transparent)]
    Estate(#[from] PlanError),
}

impl Release {
    /// Build every planned stage. Each estate journal holds the actual
    /// before-images required to roll back that stage.
    ///
    /// # Errors
    /// Rejects invalid scope, topology, revisions or rollout progression.
    pub fn plan(self) -> Result<Vec<Stage>, Error> {
        if self.blue_revision.trim().is_empty()
            || self.green_revision.trim().is_empty()
            || self.blue_revision == self.green_revision
            || self.ingress.is_empty()
            || self.ingress.keys().any(|scope| scope.trim().is_empty())
        {
            return Err(Error::Invalid(
                "distinct revisions and named ingress scopes are required",
            ));
        }
        let site_listeners: BTreeMap<_, _> = self
            .topology
            .sites
            .iter()
            .map(|site| (&site.name, &site.listener))
            .collect();
        let mut listeners = BTreeSet::new();
        for (scope, ingress) in &self.ingress {
            if site_listeners.get(scope) != Some(&&ingress.listener)
                || !listeners.insert(&ingress.listener)
            {
                return Err(Error::Invalid(
                    "each scope must name its own topology site and listener",
                ));
            }
        }
        let topology = Plan::build(self.topology.clone())?;
        let mut current: BTreeMap<_, _> = self.ingress.keys().map(|key| (key.clone(), 0)).collect();
        let stages = match self.rollout {
            Strategy::BlueGreen => vec![current.keys().map(|key| (key.clone(), TOTAL)).collect()],
            Strategy::Canary { stages } if stages.len() >= 2 => stages,
            Strategy::Canary { .. } => {
                return Err(Error::Invalid(
                    "canary requires a partial stage and promotion",
                ));
            }
        };
        let mut plan = Vec::new();
        let stage_count = stages.len();
        for (index, changes) in stages.into_iter().enumerate() {
            let number = index + 1;
            let mut allocations = BTreeMap::new();
            for (scope, next) in changes {
                let Some(before) = current.get_mut(&scope) else {
                    return Err(Error::Invalid("stage names an unknown ingress scope"));
                };
                if next <= *before || next > TOTAL {
                    return Err(Error::Invalid(
                        "green weights must increase within 10000 basis points",
                    ));
                }
                let ingress = &self.ingress[&scope];
                allocations.insert(
                    scope,
                    Allocation {
                        ingress: ingress.listener.clone(),
                        before: ingress.weights(*before),
                        after: ingress.weights(next),
                    },
                );
                *before = next;
            }
            let promotion = current.values().all(|&weight| weight == TOTAL);
            if allocations.is_empty() || promotion != (number == stage_count) {
                return Err(Error::Invalid(
                    "every stage must change allocation and only the final stage may promote",
                ));
            }
            let revision = format!(
                "{}/release/{}/{}/stage/{number}",
                self.topology.revision, self.blue_revision, self.green_revision
            );
            let changes = allocations.values().cloned().collect::<Vec<_>>();
            let estate = topology.allocate(revision, &changes)?;
            plan.push(Stage {
                number,
                promotion,
                allocations,
                estate,
            });
        }
        Ok(plan)
    }
}

impl Ingress {
    fn weights(&self, green: u16) -> Vec<WeightedTarget> {
        vec![
            WeightedTarget {
                target: self.blue.clone(),
                basis_points: TOTAL - green,
            },
            WeightedTarget {
                target: self.green.clone(),
                basis_points: green,
            },
        ]
    }
}

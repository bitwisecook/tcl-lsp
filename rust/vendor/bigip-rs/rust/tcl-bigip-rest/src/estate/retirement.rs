// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
// SPDX-License-Identifier: MIT

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::lifecycle::{Change, CheckedChange, ObjectId, Observation, WriteResult};

use super::{Authority, Backend};

#[derive(Clone, Debug)]
pub struct RetirementObject {
    pub observation: Observation,
    pub references: BTreeSet<ObjectId>,
    /// Unix time at which rollback retention and traffic drain have ended.
    pub eligible_after: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct RetirementInventory {
    pub complete: bool,
    pub roots: BTreeSet<ObjectId>,
    pub objects: BTreeMap<ObjectId, RetirementObject>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RetirementCandidate {
    pub object: ObjectId,
    pub owner: String,
    pub expected: Observation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SweepResult {
    AlreadyAbsent,
    Removed,
    Refused,
    Uncertain,
}

pub struct Retirement;

impl Retirement {
    /// Find eligible unreferenced dependents. Refresh the inventory after
    /// each deletion before considering its dependencies.
    #[must_use]
    pub fn preview(
        inventory: &RetirementInventory,
        owner: &str,
        now: u64,
    ) -> Vec<RetirementCandidate> {
        if owner.is_empty()
            || !inventory.complete
            || inventory.objects.values().any(|object| {
                !object.observation.usable()
                    || object.references.iter().any(|id| {
                        !inventory.objects.get(id).is_some_and(|target| {
                            matches!(target.observation, Observation::Present { .. })
                        })
                    })
            })
            || inventory
                .roots
                .iter()
                .any(|id| !inventory.objects.contains_key(id))
        {
            return Vec::new();
        }
        let referenced: BTreeSet<_> = inventory
            .objects
            .values()
            .flat_map(|object| object.references.iter())
            .chain(&inventory.roots)
            .collect();
        inventory
            .objects
            .iter()
            .filter(|&(id, object)| {
                object.observation.owned_by(owner)
                    && object.observation.usable()
                    && object
                        .eligible_after
                        .is_some_and(|deadline| deadline <= now)
                    && !referenced.contains(id)
            })
            .map(|(id, object)| RetirementCandidate {
                object: id.clone(),
                owner: owner.to_owned(),
                expected: object.observation.clone(),
            })
            .collect()
    }

    /// Check a candidate against a freshly collected, authority-wide view
    /// and submit once after persisting the intent. Reconcile an earlier
    /// intent separately by checking for verified absence.
    ///
    /// # Errors
    /// Returns an error when intent cannot be persisted.
    pub fn sweep_one(
        candidate: &RetirementCandidate,
        current: &RetirementInventory,
        now: u64,
        authority: &Authority,
        backend: &mut impl Backend,
        persist_intent: impl FnOnce(&RetirementCandidate) -> Result<(), String>,
    ) -> Result<SweepResult, String> {
        let object = &candidate.object;
        match backend.observe(authority, object) {
            Ok(observed) if observed.is_absent() && observed.usable() => {
                return Ok(SweepResult::AlreadyAbsent);
            }
            Ok(observed) if observed == candidate.expected => {}
            _ => return Ok(SweepResult::Refused),
        }
        if !Self::preview(current, &candidate.owner, now).contains(candidate) {
            return Ok(SweepResult::Refused);
        }
        let change = CheckedChange {
            object,
            expected: &candidate.expected,
            owner: &candidate.owner,
            change: Change::Delete,
        };
        if change.cooperative_fence().is_err() || backend.qualify(authority, change).is_err() {
            return Ok(SweepResult::Refused);
        }
        persist_intent(candidate)?;
        if matches!(backend.write(authority, change), WriteResult::Refused(_)) {
            return Ok(SweepResult::Refused);
        }
        Ok(
            if backend
                .observe(authority, object)
                .is_ok_and(|observed| observed.is_absent() && observed.usable())
            {
                SweepResult::Removed
            } else {
                SweepResult::Uncertain
            },
        )
    }
}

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

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::lifecycle::{Change, CheckedChange, ObjectId, Observation, WriteResult};

use super::allocation::Baseline;
use super::{Authority, Manifest, Plan, PlanStep};

/// Implementations must verify the designated writer, authority health and
/// commit-time protection. Readback and readiness include peer convergence.
pub trait Backend {
    /// # Errors
    /// Returns an error if the authority or its observation is unavailable.
    fn observe(&mut self, authority: &Authority, object: &ObjectId) -> Result<Observation, String>;

    /// # Errors
    /// Returns an error unless both this change and its required inverse
    /// are supported on the designated writer. `change.operations()` exposes
    /// the object operations to qualify. Verify that ordered fence
    /// creation and the protected mutation commit atomically on this build.
    fn qualify(&mut self, authority: &Authority, change: CheckedChange<'_>) -> Result<(), String>;

    /// Queue the fence creation before this mutation in the same transaction.
    /// Submit once, enforcing the baseline and retaining the committed fence.
    fn write(&mut self, authority: &Authority, change: CheckedChange<'_>) -> WriteResult;

    /// # Errors
    /// Returns an error until the expected object, peer state and serving path are ready.
    fn verify(&mut self, authority: &Authority, step: &PlanStep) -> Result<(), String>;

    /// # Errors
    /// Returns an error until the restored object and its peers have converged.
    fn verify_restored(
        &mut self,
        authority: &Authority,
        step: &PlanStep,
        expected: &Observation,
    ) -> Result<(), String>;

    /// # Errors
    /// Returns an error until restored publication has converged and traffic has drained.
    fn drained(&mut self, authority: &Authority, step: &PlanStep) -> Result<(), String>;
}

/// A session in durable, access-controlled storage holding exclusive
/// coordination rights for the plan and all its affected authorities.
pub trait JournalStore {
    /// Atomically persist this checkpoint before allowing another write.
    ///
    /// # Errors
    /// Returns an error on storage failure or loss of coordination rights.
    fn checkpoint(&mut self, journal: &Journal) -> Result<(), String>;
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Apply,
    Rollback,
    Complete,
    RolledBack,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum StepState {
    Pending,
    Ready {
        before: Observation,
    },
    Satisfied,
    Submitting {
        before: Observation,
    },
    Applied {
        before: Observation,
        after: Observation,
    },
    Refused,
    Compensating {
        before: Observation,
        after: Observation,
    },
    Restoring {
        before: Observation,
    },
    Restored,
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Journal {
    manifest: Manifest,
    mode: Mode,
    steps: Vec<StepState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    baselines: Vec<Baseline>,
}

impl Journal {
    #[must_use]
    pub fn new(plan: &Plan) -> Self {
        Self {
            manifest: plan.manifest.clone(),
            mode: Mode::Apply,
            steps: vec![StepState::Pending; plan.steps.len()],
            baselines: plan.baselines.clone(),
        }
    }

    /// Start a corrected revision after the former revision has reconciled.
    ///
    /// # Errors
    /// An unresolved journal or a different application cannot roll forward.
    pub fn roll_forward(&self, next: &Plan) -> Result<Self, Error> {
        if !matches!(self.mode, Mode::Complete | Mode::RolledBack)
            || self.manifest.application != next.manifest.application
            || self.manifest.revision == next.manifest.revision
        {
            return Err(Error::InvalidJournal);
        }
        Ok(Self::new(next))
    }

    pub(crate) fn matches_plan(&self, plan: &Plan) -> bool {
        self.manifest == plan.manifest
            && self.steps.len() == plan.steps.len()
            && self.baselines == plan.baselines
    }

    #[must_use]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    #[must_use]
    pub fn states(&self) -> &[StepState] {
        &self.steps
    }

    /// Keep resources belonging to any active, retained, or unresolved journal.
    #[must_use]
    pub fn protected_objects(&self) -> BTreeSet<ObjectId> {
        self.manifest
            .objects
            .iter()
            .map(|object| object.id.clone())
            .collect()
    }
}

#[derive(Debug, thiserror::Error, Eq, PartialEq)]
pub enum Error {
    #[error("journal is not for this exact plan or cannot perform the requested transition")]
    InvalidJournal,
    #[error("checkpoint failed: {0}")]
    Storage(String),
    #[error("{object:?}: {reason}")]
    Blocked {
        object: Box<ObjectId>,
        reason: String,
    },
    #[error("deployment failed: {cause}; rollback pending: {pending:?}")]
    ApplyFailed {
        cause: Box<Self>,
        pending: Vec<ObjectId>,
    },
}

/// A journalled transaction over an estate plan. Each backend controls its
/// local transaction boundary. On failure, restore verified changes in
/// reverse dependency order and preserve dependencies of unresolved steps.
pub struct VirtualTransaction<'a, B, S> {
    plan: &'a Plan,
    backend: &'a mut B,
    store: &'a mut S,
}

impl<'a, B: Backend, S: JournalStore> VirtualTransaction<'a, B, S> {
    pub fn new(plan: &'a Plan, backend: &'a mut B, store: &'a mut S) -> Self {
        Self {
            plan,
            backend,
            store,
        }
    }

    /// Check every proposed change and its inverse before any write or checkpoint.
    ///
    /// # Errors
    /// Returns all failed observations and qualifications in dependency order.
    pub fn check(&mut self) -> Result<(), Vec<Error>> {
        let errors: Vec<_> = self
            .plan
            .steps
            .iter()
            .filter_map(|step| self.prepare(step).err())
            .collect();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Reconcile previously submitted steps before applying outstanding work.
    /// On failure, switch to rollback and protect dependencies of unresolved steps.
    ///
    /// # Errors
    /// Returns plan, appliance or storage failure. A storage failure stops all writes.
    pub fn apply(&mut self, journal: &mut Journal) -> Result<(), Error> {
        self.validate(journal)?;
        match journal.mode {
            Mode::Apply | Mode::Complete => {}
            _ => return Err(Error::InvalidJournal),
        }
        if journal.mode == Mode::Apply
            && let Err(cause) = self.preflight(journal)
        {
            return self.failed(journal, cause);
        }
        for index in 0..self.plan.steps.len() {
            if let Err(cause) = self.advance(journal, index) {
                return self.failed(journal, cause);
            }
        }
        self.set_mode(journal, Mode::Complete)
    }

    /// Restore in reverse dependency order. A pending consumer protects all
    /// its dependencies while independent paths can still be restored.
    ///
    /// # Errors
    /// Returns an error if the journal does not match or persistence fails.
    /// Appliance failures are returned as pending object IDs.
    pub fn rollback(&mut self, journal: &mut Journal) -> Result<Vec<ObjectId>, Error> {
        self.validate(journal)?;
        if journal.mode == Mode::RolledBack {
            return Ok(Vec::new());
        }
        self.set_mode(journal, Mode::Rollback)?;
        let mut protected = BTreeSet::new();
        let mut pending = Vec::new();
        for index in (0..self.plan.steps.len()).rev() {
            let step = &self.plan.steps[index];
            let needs_restore = matches!(
                journal.steps[index],
                StepState::Submitting { .. }
                    | StepState::Applied { .. }
                    | StepState::Compensating { .. }
                    | StepState::Restoring { .. }
            );
            if protected.contains(&step.object.id) {
                if needs_restore {
                    pending.push(step.object.id.clone());
                }
                protected.extend(step.object.requires.iter().cloned());
            } else if needs_restore {
                match self.restore(journal, index) {
                    Ok(()) => {}
                    Err(error @ Error::Storage(_)) => return Err(error),
                    Err(_) => {
                        pending.push(step.object.id.clone());
                        protected.extend(step.object.requires.iter().cloned());
                    }
                }
            }
        }
        if pending.is_empty() {
            self.set_mode(journal, Mode::RolledBack)?;
        }
        Ok(pending)
    }

    fn failed(&mut self, journal: &mut Journal, cause: Error) -> Result<(), Error> {
        if matches!(cause, Error::Storage(_)) || journal.mode == Mode::Complete {
            return Err(cause);
        }
        let pending = self.rollback(journal)?;
        Err(Error::ApplyFailed {
            cause: Box::new(cause),
            pending,
        })
    }

    fn validate(&self, journal: &Journal) -> Result<(), Error> {
        if !journal.matches_plan(self.plan) {
            return Err(Error::InvalidJournal);
        }
        Ok(())
    }

    fn preflight(&mut self, journal: &mut Journal) -> Result<(), Error> {
        for (index, step) in self.plan.steps.iter().enumerate() {
            if journal.steps[index] != StepState::Pending {
                continue;
            }
            let observed = self.prepare(step)?;
            self.record(journal, index, StepState::Ready { before: observed })?;
        }
        Ok(())
    }

    fn prepare(&mut self, step: &PlanStep) -> Result<Observation, Error> {
        let observed = self
            .backend
            .observe(self.authority(step), &step.object.id)
            .map_err(|why| blocked(step, why))?;
        if !self.plan.allocation_matches(step, &observed) {
            return Err(blocked(
                step,
                "serving allocation differs from the stage baseline",
            ));
        }
        if !observed.usable() || !self.plan.matches(step, &observed) {
            self.qualify(step, &observed)?;
        }
        Ok(observed)
    }

    fn advance(&mut self, journal: &mut Journal, index: usize) -> Result<(), Error> {
        let step = &self.plan.steps[index];
        if step.activation {
            self.verify_barrier(journal, index)?;
        }
        let observed = self.read(step)?;
        match journal.steps[index].clone() {
            StepState::Ready { before } if journal.mode == Mode::Apply && observed == before => {
                if self.plan.matches(step, &observed) {
                    self.record(journal, index, StepState::Satisfied)?;
                } else {
                    return self.submit(journal, index, observed);
                }
            }
            StepState::Satisfied if self.plan.matches(step, &observed) => {}
            StepState::Applied { after, .. } if observed == after => {}
            StepState::Submitting { before } if self.owned_result(step, &observed) => {
                self.record(
                    journal,
                    index,
                    StepState::Applied {
                        before,
                        after: observed,
                    },
                )?;
            }
            _ => {
                return Err(blocked(
                    step,
                    "object changed or the prior submission remains uncertain",
                ));
            }
        }
        self.backend
            .verify(self.authority(step), step)
            .map_err(|why| blocked(step, why))
    }

    fn verify_barrier(&mut self, journal: &Journal, publication: usize) -> Result<(), Error> {
        for (index, step) in self.plan.steps[..publication].iter().enumerate() {
            let observed = self.read(step)?;
            let verified = match &journal.steps[index] {
                StepState::Satisfied => self.plan.matches(step, &observed),
                StepState::Applied { after, .. } => &observed == after,
                _ => false,
            };
            if !verified {
                return Err(blocked(
                    step,
                    "publication dependency changed after verification",
                ));
            }
            self.backend
                .verify(self.authority(step), step)
                .map_err(|why| blocked(step, why))?;
        }
        Ok(())
    }

    fn submit(
        &mut self,
        journal: &mut Journal,
        index: usize,
        before: Observation,
    ) -> Result<(), Error> {
        let step = &self.plan.steps[index];
        self.qualify(step, &before)?;
        self.record(
            journal,
            index,
            StepState::Submitting {
                before: before.clone(),
            },
        )?;
        let change = self.change(step, &before, Change::Ensure(&step.object.desired));
        if let WriteResult::Refused(reason) = self.backend.write(self.authority(step), change) {
            self.record(journal, index, StepState::Refused)?;
            return Err(blocked(step, reason));
        }
        let after = self.read(step)?;
        if !self.owned_result(step, &after) {
            return Err(blocked(
                step,
                "desired owned state could not be verified after submission",
            ));
        }
        self.record(journal, index, StepState::Applied { before, after })?;
        self.backend
            .verify(self.authority(step), step)
            .map_err(|why| blocked(step, why))
    }

    fn restore(&mut self, journal: &mut Journal, index: usize) -> Result<(), Error> {
        let step = &self.plan.steps[index];
        if let StepState::Restoring { before } = journal.steps[index].clone() {
            return self.finish_restore(journal, index, &before);
        }
        let observed = self.read(step)?;
        let (before, after) = match journal.steps[index].clone() {
            StepState::Submitting { before } if self.owned_result(step, &observed) => {
                (before, observed.clone())
            }
            StepState::Applied { before, after } if observed == after => (before, after),
            StepState::Compensating { before, .. } if observed.same_object(&before) => {
                return self.finish_restore(journal, index, &before);
            }
            _ => {
                return Err(blocked(
                    step,
                    "rollback baseline or write outcome remains uncertain",
                ));
            }
        };
        let operation = if before.is_absent() {
            Change::Delete
        } else {
            Change::Restore(&before)
        };
        let change = self.change(step, &after, operation);
        change
            .cooperative_fence()
            .map_err(|error| blocked(step, error.to_string()))?;
        self.backend
            .qualify(self.authority(step), change)
            .map_err(|why| blocked(step, why))?;
        self.record(
            journal,
            index,
            StepState::Compensating {
                before: before.clone(),
                after: after.clone(),
            },
        )?;
        if let WriteResult::Refused(reason) = self.backend.write(self.authority(step), change) {
            self.record(journal, index, StepState::Applied { before, after })?;
            return Err(blocked(step, reason));
        }
        if !self.read(step)?.same_object(&before) {
            return Err(blocked(step, "inverse write outcome remains uncertain"));
        }
        self.finish_restore(journal, index, &before)
    }

    fn finish_restore(
        &mut self,
        journal: &mut Journal,
        index: usize,
        before: &Observation,
    ) -> Result<(), Error> {
        let step = &self.plan.steps[index];
        if !self.read(step)?.same_object(before) {
            return Err(blocked(step, "restored object changed before verification"));
        }
        let authority = self.authority(step);
        if journal.steps[index]
            != (StepState::Restoring {
                before: before.clone(),
            })
        {
            self.record(
                journal,
                index,
                StepState::Restoring {
                    before: before.clone(),
                },
            )?;
        }
        self.backend
            .verify_restored(authority, step, before)
            .map_err(|why| blocked(step, why))?;
        if step.activation {
            self.backend
                .drained(authority, step)
                .map_err(|why| blocked(step, why))?;
        }
        self.record(journal, index, StepState::Restored)
    }

    fn qualify(&mut self, step: &PlanStep, before: &Observation) -> Result<(), Error> {
        if step.object.borrowed || !before.reversible(&self.plan.manifest.application) {
            return Err(blocked(
                step,
                "baseline is unknown, borrowed or cannot be restored",
            ));
        }
        let change = self.change(step, before, Change::Ensure(&step.object.desired));
        change
            .cooperative_fence()
            .map_err(|error| blocked(step, error.to_string()))?;
        self.backend
            .qualify(self.authority(step), change)
            .map_err(|why| blocked(step, why))
    }

    fn read(&mut self, step: &PlanStep) -> Result<Observation, Error> {
        let observation = self
            .backend
            .observe(self.authority(step), &step.object.id)
            .map_err(|why| blocked(step, why))?;
        if observation.usable() {
            Ok(observation)
        } else {
            Err(blocked(step, "object observation is incomplete"))
        }
    }

    fn owned_result(&self, step: &PlanStep, observed: &Observation) -> bool {
        !step.object.borrowed
            && self.plan.matches(step, observed)
            && observed.owned_by(&self.plan.manifest.application)
    }

    fn authority(&self, step: &PlanStep) -> &'a Authority {
        &self.plan.manifest.authorities[&step.object.id.authority]
    }

    fn change<'b>(
        &self,
        step: &'b PlanStep,
        before: &'b Observation,
        change: Change<'b>,
    ) -> CheckedChange<'b>
    where
        'a: 'b,
    {
        CheckedChange {
            object: &step.object.id,
            expected: before,
            owner: &self.plan.manifest.application,
            change,
        }
    }

    fn record(
        &mut self,
        journal: &mut Journal,
        index: usize,
        state: StepState,
    ) -> Result<(), Error> {
        let previous = std::mem::replace(&mut journal.steps[index], state);
        if let Err(error) = self.save(journal) {
            journal.steps[index] = previous;
            return Err(error);
        }
        Ok(())
    }

    fn set_mode(&mut self, journal: &mut Journal, mode: Mode) -> Result<(), Error> {
        let previous = std::mem::replace(&mut journal.mode, mode);
        if let Err(error) = self.save(journal) {
            journal.mode = previous;
            return Err(error);
        }
        Ok(())
    }

    fn save(&mut self, journal: &Journal) -> Result<(), Error> {
        self.store.checkpoint(journal).map_err(Error::Storage)
    }
}

fn blocked(step: &PlanStep, reason: impl Into<String>) -> Error {
    Error::Blocked {
        object: Box::new(step.object.id.clone()),
        reason: reason.into(),
    }
}

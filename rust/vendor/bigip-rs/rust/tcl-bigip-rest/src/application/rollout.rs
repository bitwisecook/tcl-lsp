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

use super::{Error, Release, Stage};
use crate::{
    estate::{self, Backend, Journal, JournalStore, Mode, VirtualTransaction},
    lifecycle::ObjectId,
};

/// The caller evaluates telemetry and approval for the current allocation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GateDecision {
    Hold,
    Approve,
    Reject,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Progress {
    Held,
    Verified,
    RollbackPending { objects: Vec<ObjectId> },
    RolledBack,
}

/// In-process rollout control with one checked estate transaction per stage.
pub struct Rollout {
    stages: Vec<Stage>,
    current: usize,
    journal: Journal,
}

impl Rollout {
    /// Plan and initialise a release.
    ///
    /// # Errors
    /// Returns an error if the release topology or stages are invalid.
    pub fn new(release: Release) -> Result<Self, Error> {
        let stages = release.plan()?;
        let initial = stages
            .first()
            .ok_or(Error::Invalid("release has no stages"))?;
        let journal = Journal::new(&initial.estate);
        Ok(Self {
            stages,
            current: 0,
            journal,
        })
    }

    /// Resume from a checkpoint held by the caller's release store.
    ///
    /// # Errors
    /// Rejects a checkpoint whose plan differs from every stage of this release.
    pub fn resume(mut self, journal: Journal) -> Result<Self, estate::Error> {
        self.current = self
            .stages
            .iter()
            .position(|stage| journal.matches_plan(&stage.estate))
            .ok_or(estate::Error::InvalidJournal)?;
        self.journal = journal;
        Ok(self)
    }

    #[must_use]
    pub fn journal(&self) -> &Journal {
        &self.journal
    }

    #[must_use]
    pub fn stages(&self) -> &[Stage] {
        &self.stages
    }

    #[must_use]
    pub fn current_stage(&self) -> &Stage {
        &self.stages[self.current]
    }

    #[must_use]
    pub fn mode(&self) -> Mode {
        self.journal.mode()
    }

    /// Start or resume a stage after approval. Approving a verified stage
    /// advances to the next stage. Rejecting requests compensation of the
    /// current stage to its prior verified allocation.
    ///
    /// # Errors
    /// Returns the estate error, including pending objects after a failed write.
    pub fn advance(
        &mut self,
        backend: &mut impl Backend,
        store: &mut impl JournalStore,
        decision: GateDecision,
    ) -> Result<Progress, estate::Error> {
        match decision {
            GateDecision::Hold => return Ok(Progress::Held),
            GateDecision::Reject => {
                let objects = self.rollback(backend, store)?;
                return Ok(if objects.is_empty() {
                    Progress::RolledBack
                } else {
                    Progress::RollbackPending { objects }
                });
            }
            GateDecision::Approve => {}
        }
        if self.mode() == Mode::Complete && self.current + 1 < self.stages.len() {
            VirtualTransaction::new(&self.stages[self.current].estate, backend, store)
                .apply(&mut self.journal)?;
            let next = self.current + 1;
            self.journal = self.journal.roll_forward(&self.stages[next].estate)?;
            self.current = next;
        }
        VirtualTransaction::new(&self.stages[self.current].estate, backend, store)
            .apply(&mut self.journal)?;
        Ok(Progress::Verified)
    }

    /// Compensate the current stage. Call again to recover pending objects.
    ///
    /// # Errors
    /// Returns a checkpoint or invalid journal error.
    pub fn rollback(
        &mut self,
        backend: &mut impl Backend,
        store: &mut impl JournalStore,
    ) -> Result<Vec<ObjectId>, estate::Error> {
        VirtualTransaction::new(&self.stages[self.current].estate, backend, store)
            .rollback(&mut self.journal)
    }
}

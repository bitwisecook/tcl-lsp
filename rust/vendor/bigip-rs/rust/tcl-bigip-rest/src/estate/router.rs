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

use std::collections::BTreeMap;

use crate::lifecycle::{CheckedChange, ObjectId, Observation, WriteResult};

use super::{Authority, Backend, PlanStep};

/// Route each configuration authority to its explicitly bound worker.
#[derive(Default)]
pub struct Router<'a> {
    workers: BTreeMap<String, (Authority, &'a mut dyn Backend)>,
}

impl<'a> Router<'a> {
    /// Adds an authority and its permitted writer configuration.
    ///
    /// # Errors
    /// Rejects duplicate authority bindings.
    pub fn bind(
        &mut self,
        id: String,
        authority: Authority,
        worker: &'a mut dyn Backend,
    ) -> Result<(), String> {
        use std::collections::btree_map::Entry;
        match self.workers.entry(id) {
            Entry::Vacant(entry) => {
                entry.insert((authority, worker));
                Ok(())
            }
            Entry::Occupied(entry) => Err(format!("worker already bound for {}", entry.key())),
        }
    }

    fn worker(
        &mut self,
        authority: &Authority,
        object: &ObjectId,
    ) -> Result<&mut dyn Backend, String> {
        let Some((bound, worker)) = self.workers.get_mut(&object.authority) else {
            return Err(format!("no worker for {}", object.authority));
        };
        if bound != authority {
            return Err(format!("worker authority changed for {}", object.authority));
        }
        Ok(&mut **worker)
    }
}

impl Backend for Router<'_> {
    fn observe(&mut self, authority: &Authority, object: &ObjectId) -> Result<Observation, String> {
        self.worker(authority, object)?.observe(authority, object)
    }

    fn qualify(&mut self, authority: &Authority, change: CheckedChange<'_>) -> Result<(), String> {
        self.worker(authority, change.object)?
            .qualify(authority, change)
    }

    fn write(&mut self, authority: &Authority, change: CheckedChange<'_>) -> WriteResult {
        match self.worker(authority, change.object) {
            Ok(worker) => worker.write(authority, change),
            Err(error) => WriteResult::Refused(error),
        }
    }

    fn verify(&mut self, authority: &Authority, step: &PlanStep) -> Result<(), String> {
        self.worker(authority, &step.object.id)?
            .verify(authority, step)
    }

    fn verify_restored(
        &mut self,
        authority: &Authority,
        step: &PlanStep,
        expected: &Observation,
    ) -> Result<(), String> {
        self.worker(authority, &step.object.id)?
            .verify_restored(authority, step, expected)
    }

    fn drained(&mut self, authority: &Authority, step: &PlanStep) -> Result<(), String> {
        self.worker(authority, &step.object.id)?
            .drained(authority, step)
    }
}
